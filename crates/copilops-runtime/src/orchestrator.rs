//! Task orchestration (docs/AGENT_ORCHESTRATION.md): validates plans, schedules
//! tasks under a global limit, and runs each one as its agent in
//! a working conversation of its own.
//!
//! Agents only propose. The user approves a plan, this module decides what may
//! start, and the tool service decides what a running agent may do. Delegated
//! agents cannot delegate further.

use crate::api::EventSink;
use crate::conversations::{ConversationService, TurnOptions, TurnOutcome};
use crate::error::{AppError, AppResult};
use crate::persistence::agent_work::{self, CHAT_AGENT_ID};
use crate::persistence::orchestration::{self as repo, NewTask};
use crate::persistence::{Database, events, projects, settings};
use crate::time::new_id;
use crate::tools::TaskAuthority;
use crate::validation;
use async_trait::async_trait;
use copilops_protocol::{
    AgentDefinition, Execution, ExecutionMode, MessageStatus, SendMessageRequest, Task,
    TaskCreateRequest, TaskStatus, events as event_types,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{Notify, oneshot, watch};

/// Global setting: how many delegated agents may work at the same time.
pub const MAX_CONCURRENT_KEY: &str = "orchestration.max_concurrent";
const DEFAULT_CONCURRENT: usize = 3;
const MAX_CONCURRENT: u64 = 8;
pub const MAX_PLAN_TASKS: usize = 12;
/// Unfinished tasks one conversation may have delegated.
const MAX_OPEN_TASKS: usize = 24;
const MAX_TITLE_CHARS: usize = 200;
const MAX_DESCRIPTION_CHARS: usize = 8000;
/// A task that runs longer than this (reviews included) is stopped.
const TASK_TIMEOUT: Duration = Duration::from_secs(2 * 60 * 60);
const MAX_PROMPT_CHARS: usize = 31_000;
/// Introduces the reports of prerequisite tasks at the end of a task prompt.
pub const EARLIER_RESULTS: &str = "Reports of the tasks this one builds on:";

#[derive(Debug, Deserialize)]
struct PlanTask {
    key: String,
    title: String,
    description: String,
    agent: String,
    #[serde(default)]
    depends_on: Vec<String>,
    #[serde(default)]
    acceptance_criteria: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Plan {
    goal: String,
    tasks: Vec<PlanTask>,
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError::validation("tasks", message)
}

/// Agents that can be given a task.
fn assignable(agent: &AgentDefinition) -> bool {
    agent.enabled && agent.id != CHAT_AGENT_ID
}

fn check_text(title: &str, description: &str) -> AppResult<()> {
    if title.trim().is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return Err(AppError::validation(
            "title",
            format!("must have 1 to {MAX_TITLE_CHARS} characters"),
        ));
    }
    if description.chars().count() > MAX_DESCRIPTION_CHARS {
        return Err(AppError::validation(
            "description",
            format!("must be at most {MAX_DESCRIPTION_CHARS} characters"),
        ));
    }
    Ok(())
}

fn parse_plan(value: &Value, agents: &[AgentDefinition]) -> AppResult<Plan> {
    let plan: Plan = serde_json::from_value(value.clone())
        .map_err(|e| invalid(format!("the plan is malformed: {e}")))?;
    if plan.tasks.is_empty() || plan.tasks.len() > MAX_PLAN_TASKS {
        return Err(invalid(format!("a plan has 1 to {MAX_PLAN_TASKS} tasks")));
    }
    let mut keys = HashSet::new();
    for task in &plan.tasks {
        check_text(&task.title, &task.description)?;
        if task.key.trim().is_empty() || !keys.insert(task.key.as_str()) {
            return Err(invalid(format!(
                "every task needs its own key ('{}')",
                task.key
            )));
        }
        if !agents.iter().any(|a| a.id == task.agent && assignable(a)) {
            return Err(invalid(format!("there is no agent '{}'", task.agent)));
        }
    }
    for task in &plan.tasks {
        if let Some(missing) = task.depends_on.iter().find(|d| !keys.contains(d.as_str())) {
            return Err(invalid(format!(
                "'{}' depends on unknown task '{missing}'",
                task.key
            )));
        }
    }
    // Whatever cannot be reached by completing prerequisites is part of a cycle.
    let mut done: HashSet<&str> = HashSet::new();
    loop {
        let before = done.len();
        for task in &plan.tasks {
            if task.depends_on.iter().all(|d| done.contains(d.as_str())) {
                done.insert(&task.key);
            }
        }
        if done.len() == plan.tasks.len() {
            return Ok(plan);
        }
        if done.len() == before {
            return Err(invalid("the tasks depend on each other in a circle"));
        }
    }
}

/// The plan as the user reviews it.
fn describe_plan(plan: &Plan, agents: &[AgentDefinition]) -> String {
    let mut text = format!("**Goal:** {}\n", plan.goal.trim());
    for (index, task) in plan.tasks.iter().enumerate() {
        let agent = agents.iter().find(|a| a.id == task.agent);
        text.push_str(&format!(
            "\n{}. **{}** — {}",
            index + 1,
            task.title.trim(),
            agent.map_or(task.agent.as_str(), |a| a.name.as_str())
        ));
        if !task.depends_on.is_empty() {
            let after: Vec<String> = plan
                .tasks
                .iter()
                .enumerate()
                .filter(|(_, t)| task.depends_on.contains(&t.key))
                .map(|(i, _)| (i + 1).to_string())
                .collect();
            text.push_str(&format!(" (after {})", after.join(", ")));
        }
        text.push_str(&format!(
            "\n\n   {}\n",
            task.description.trim().replace('\n', "\n   ")
        ));
        for criterion in &task.acceptance_criteria {
            text.push_str(&format!("\n   - {}", criterion.trim()));
        }
    }
    text
}

fn clip(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(limit).collect::<String>())
    }
}

fn task_prompt(task: &Task, earlier: &[Task]) -> String {
    let mut text = format!("Task: {}\n\n{}", task.title, task.description.trim());
    if !task.acceptance_criteria.is_empty() {
        text.push_str("\n\nAcceptance criteria:");
        for criterion in &task.acceptance_criteria {
            text.push_str(&format!("\n- {criterion}"));
        }
    }
    text.push_str(
        "\n\nWork on this task only. Finish with a short report: what you did, which files changed, and \
         anything unresolved or unverified. If you cannot complete it, call project_report_blocked.",
    );
    if !earlier.is_empty() {
        text.push_str(&format!("\n\n{EARLIER_RESULTS}"));
        for task in earlier {
            text.push_str(&format!(
                "\n\n## {} ({})\n{}",
                task.title,
                task.agent_name,
                clip(task.result.as_deref().unwrap_or("(no report)"), 4000)
            ));
        }
    }
    clip(&text, MAX_PROMPT_CHARS)
}

/// Whether some task can still move without the user.
fn can_progress(tasks: &[Task]) -> bool {
    let done: HashSet<&str> = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Done)
        .map(|t| t.id.as_str())
        .collect();
    tasks.iter().any(|t| match t.status {
        TaskStatus::Ready | TaskStatus::InProgress => true,
        TaskStatus::Backlog => {
            t.auto_start && t.depends_on.iter().all(|d| done.contains(d.as_str()))
        }
        _ => false,
    })
}

fn report(tasks: &[Task]) -> String {
    if tasks.is_empty() {
        return "No tasks were delegated from this conversation.".into();
    }
    let mut text = String::new();
    for task in tasks {
        let outcome = match task.status {
            TaskStatus::Done => "done",
            TaskStatus::Failed => "FAILED",
            TaskStatus::Cancelled => "cancelled by the user",
            TaskStatus::Backlog => "NOT STARTED: a prerequisite did not finish",
            _ => "open",
        };
        text.push_str(&format!(
            "## {} ({}): {outcome}\n",
            task.title, task.agent_name
        ));
        if let Some(body) = task.error.as_deref().or(task.result.as_deref()) {
            text.push_str(&clip(body, 6000));
            text.push('\n');
        }
        text.push('\n');
    }
    text
}

struct Running {
    conversation_id: Option<String>,
    cancelled: bool,
}

struct Inner {
    db: Database,
    sink: EventSink,
    conversations: ConversationService,
    running: Mutex<HashMap<String, Running>>,
    wake: Notify,
    /// Bumped whenever a task changes; `wait_for_tasks` listens to it.
    changed: watch::Sender<u64>,
    stopped: watch::Sender<bool>,
}

#[derive(Clone)]
pub struct Orchestrator {
    inner: Arc<Inner>,
}

impl Orchestrator {
    /// Creates the orchestrator and starts its scheduling loop.
    pub fn start(db: Database, sink: EventSink, conversations: ConversationService) -> Self {
        let inner = Arc::new(Inner {
            db,
            sink,
            conversations,
            running: Mutex::new(HashMap::new()),
            wake: Notify::new(),
            changed: watch::channel(0).0,
            stopped: watch::channel(false).0,
        });
        let scheduler = Arc::clone(&inner);
        tokio::spawn(async move {
            let mut stopped = scheduler.stopped.subscribe();
            loop {
                tokio::select! {
                    () = scheduler.wake.notified() => {
                        if let Err(e) = Inner::dispatch(&scheduler).await {
                            tracing::error!(error = %e, "could not schedule tasks");
                        }
                    }
                    () = async { let _ = stopped.wait_for(|s| *s).await; } => break,
                }
            }
        });
        Self { inner }
    }

    /// Ends scheduling (runtime shutdown).
    pub fn stop(&self) {
        self.inner.stopped.send_replace(true);
    }

    /// The delegation interface for the tool service. It holds no strong
    /// reference, so the services can be dropped.
    pub fn authority(&self) -> Arc<dyn TaskAuthority> {
        Arc::new(Authority(Arc::downgrade(&self.inner)))
    }

    pub async fn agents(&self) -> AppResult<Vec<AgentDefinition>> {
        self.inner.db.call(|conn| repo::agents(conn)).await
    }

    pub async fn tasks(&self, project_id: Option<String>) -> AppResult<Vec<Task>> {
        if let Some(id) = &project_id {
            validation::uuid("project_id", id)?;
        }
        self.inner
            .db
            .call(move |conn| repo::tasks(conn, project_id.as_deref()))
            .await
    }

    pub async fn executions(
        &self,
        project_id: Option<String>,
        limit: Option<u32>,
    ) -> AppResult<Vec<Execution>> {
        if let Some(id) = &project_id {
            validation::uuid("project_id", id)?;
        }
        let limit = limit.unwrap_or(50).clamp(1, 200);
        self.inner
            .db
            .call(move |conn| repo::executions(conn, project_id.as_deref(), limit))
            .await
    }

    /// A task the user creates by hand.
    pub async fn create(&self, request: TaskCreateRequest) -> AppResult<Task> {
        validation::uuid("project_id", &request.project_id)?;
        check_text(&request.title, &request.description)?;
        let id = new_id();
        {
            let id = id.clone();
            self.inner
                .db
                .call(move |conn| {
                    let tx = conn.transaction()?;
                    if projects::get(&tx, &request.project_id)?.is_none() {
                        return Err(AppError::not_found(
                            "project.not_found",
                            "Project not found",
                        ));
                    }
                    let agent = repo::agent(&tx, &request.agent_id)?
                        .filter(assignable)
                        .ok_or_else(|| {
                            AppError::validation("agent_id", "is not an available agent")
                        })?;
                    for dependency in &request.depends_on {
                        let known = repo::task(&tx, dependency)?;
                        if known.is_none_or(|t| t.project_id != request.project_id) {
                            return Err(AppError::validation(
                                "depends_on",
                                "must name tasks of the same project",
                            ));
                        }
                    }
                    repo::insert_task(
                        &tx,
                        &NewTask {
                            id: &id,
                            project_id: &request.project_id,
                            title: request.title.trim(),
                            description: request.description.trim(),
                            agent_id: &agent.id,
                            agent_version: agent.version,
                            acceptance_criteria: &request.acceptance_criteria,
                            auto_start: request.start,
                            parent_conversation_id: None,
                            parent_execution_id: None,
                        },
                    )?;
                    for dependency in &request.depends_on {
                        repo::add_dependency(&tx, &id, dependency)?;
                    }
                    tx.commit()?;
                    Ok(())
                })
                .await?;
        }
        self.inner.advance(std::slice::from_ref(&id)).await?;
        self.inner.task(&id).await
    }

    /// Queues a task the user wants started (or tried again).
    pub async fn queue(&self, task_id: &str) -> AppResult<Task> {
        validation::uuid("task_id", task_id)?;
        let task = self.inner.task(task_id).await?;
        if !matches!(
            task.status,
            TaskStatus::Backlog | TaskStatus::Failed | TaskStatus::Cancelled
        ) {
            return Err(AppError::conflict(
                "task.not_startable",
                "This task is already queued, running or finished",
            ));
        }
        let id = task.id.clone();
        self.inner
            .db
            .call(move |conn| repo::queue_task(conn, &id))
            .await?;
        self.inner.advance(std::slice::from_ref(&task.id)).await?;
        self.inner.task(task_id).await
    }

    pub async fn cancel(&self, task_id: &str) -> AppResult<Task> {
        validation::uuid("task_id", task_id)?;
        self.inner.cancel(task_id).await?;
        self.inner.task(task_id).await
    }

    /// Stops everything a conversation delegated that is not finished yet.
    pub async fn cancel_delegated(&self, conversation_id: &str) -> AppResult<()> {
        for task in self.inner.delegated(conversation_id).await? {
            if matches!(
                task.status,
                TaskStatus::Backlog | TaskStatus::Ready | TaskStatus::InProgress
            ) {
                self.inner.cancel(&task.id).await?;
            }
        }
        Ok(())
    }
}

impl Inner {
    fn running(&self) -> std::sync::MutexGuard<'_, HashMap<String, Running>> {
        self.running
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    async fn task(&self, id: &str) -> AppResult<Task> {
        let id = id.to_string();
        self.db
            .call(move |conn| repo::task(conn, &id))
            .await?
            .ok_or_else(|| AppError::not_found("task.not_found", "Task not found"))
    }

    async fn delegated(&self, conversation_id: &str) -> AppResult<Vec<Task>> {
        let id = conversation_id.to_string();
        self.db
            .call(move |conn| repo::tasks_of_conversation(conn, &id))
            .await
    }

    /// Persists and sends `task.updated` for a task.
    async fn announce(&self, task_id: &str) {
        let id = task_id.to_string();
        let event = self
            .db
            .call(move |conn| {
                let Some(task) = repo::task(conn, &id)? else {
                    return Ok(None);
                };
                Ok(Some(events::append(
                    conn,
                    event_types::TASK_UPDATED,
                    Some(&task.project_id),
                    json!({ "task": &task }),
                )?))
            })
            .await;
        match event {
            Ok(Some(event)) => self.sink.emit(&event).await,
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "could not announce a task change"),
        }
        self.changed.send_modify(|n| *n += 1);
    }

    /// Announces changed tasks, queues those whose prerequisites are met and
    /// wakes the scheduler.
    async fn advance(&self, changed: &[String]) -> AppResult<()> {
        let promoted = self.db.call(|conn| repo::promote_unblocked(conn)).await?;
        for id in changed
            .iter()
            .chain(promoted.iter().filter(|id| !changed.contains(id)))
        {
            self.announce(id).await;
        }
        self.wake.notify_one();
        Ok(())
    }

    /// Starts ready tasks while there are free slots.
    async fn dispatch(self: &Arc<Self>) -> AppResult<()> {
        let (ready, limit) = self
            .db
            .call(|conn| {
                let limit = settings::get(conn, "global", MAX_CONCURRENT_KEY)?
                    .and_then(|v| v.as_u64())
                    .map_or(DEFAULT_CONCURRENT, |n| n.clamp(1, MAX_CONCURRENT) as usize);
                Ok((repo::ready_tasks(conn)?, limit))
            })
            .await?;
        for task in ready {
            {
                let mut running = self.running();
                if running.len() >= limit {
                    break;
                }
                if running.contains_key(&task.id) {
                    continue;
                }
                running.insert(
                    task.id.clone(),
                    Running {
                        conversation_id: None,
                        cancelled: false,
                    },
                );
            }
            let inner = Arc::clone(self);
            tokio::spawn(async move { inner.run(task).await });
        }
        Ok(())
    }

    async fn run(self: Arc<Self>, task: Task) {
        let id = task.id.clone();
        let (status, result, error) = match self.work(&task).await {
            Ok(outcome) => match (outcome.status, outcome.blocked) {
                (MessageStatus::Complete, None) => (TaskStatus::Done, Some(outcome.content), None),
                (MessageStatus::Complete, Some(reason)) => {
                    (TaskStatus::Failed, Some(outcome.content), Some(reason))
                }
                (MessageStatus::Cancelled, _) => (TaskStatus::Cancelled, None, outcome.error),
                (MessageStatus::Failed, _) => (
                    TaskStatus::Failed,
                    Some(outcome.content).filter(|c| !c.is_empty()),
                    Some(
                        outcome
                            .error
                            .unwrap_or_else(|| "The agent failed.".to_string()),
                    ),
                ),
            },
            Err(e) => (TaskStatus::Failed, None, Some(e.message)),
        };
        {
            let (id, project_id) = (id.clone(), task.project_id.clone());
            let saved = self
                .db
                .call(move |conn| {
                    repo::finish_task(conn, &id, status, result.as_deref(), error.as_deref())?;
                    agent_work::audit(
                        conn,
                        Some(&project_id),
                        None,
                        "task.finished",
                        "runtime",
                        None,
                        &json!({ "task_id": id, "status": status }),
                    )
                })
                .await;
            if let Err(e) = saved {
                tracing::error!(error = %e, "could not store a task result");
            }
        }
        let conversation_id = self.running().remove(&id).and_then(|r| r.conversation_id);
        if let Some(conversation_id) = conversation_id {
            self.conversations.release(&conversation_id).await;
        }
        if let Err(e) = self.advance(std::slice::from_ref(&id)).await {
            tracing::error!(error = %e, "could not advance the task queue");
        }
    }

    /// Runs the agent of a task in its own conversation until it finishes.
    async fn work(&self, task: &Task) -> AppResult<TurnOutcome> {
        let (agent, earlier, parent_execution_id) = {
            let task = task.clone();
            self.db
                .call(move |conn| {
                    let agent = repo::agent(conn, &task.agent_id)?.filter(assignable);
                    let mut earlier = Vec::new();
                    for id in &task.depends_on {
                        earlier.extend(repo::task(conn, id)?);
                    }
                    Ok((agent, earlier, repo::parent_execution(conn, &task.id)?))
                })
                .await?
        };
        let agent = agent.ok_or_else(|| {
            AppError::conflict(
                "agent.unavailable",
                "The agent of this task is not available any more",
            )
        })?;
        let (conversation, created) = self
            .conversations
            .create_for_task(task, agent.model.clone())
            .await?;
        self.sink.emit(&created).await;
        let started = {
            let (id, conversation_id) = (task.id.clone(), conversation.id.clone());
            self.db
                .call(move |conn| repo::start_task(conn, &id, &conversation_id))
                .await?
        };
        if !started {
            return Err(AppError::conflict(
                "task.changed",
                "The task changed before it could start",
            ));
        }
        if let Some(running) = self.running().get_mut(&task.id) {
            running.conversation_id = Some(conversation.id.clone());
        }
        self.announce(&task.id).await;

        let (done, mut finished) = oneshot::channel();
        let (_, events) = self
            .conversations
            .send_turn(
                SendMessageRequest {
                    conversation_id: conversation.id.clone(),
                    content: task_prompt(task, &earlier),
                    model: agent.model,
                    execution_mode: Some(ExecutionMode::Ask),
                    attachments: Vec::new(),
                },
                TurnOptions {
                    parent_execution_id,
                    done: Some(done),
                },
            )
            .await?;
        for event in &events {
            self.sink.emit(event).await;
        }
        // A stop that came in before the turn existed could not reach it.
        if self.running().get(&task.id).is_some_and(|r| r.cancelled) {
            self.conversations.cancel(&conversation.id).await?;
        }
        let lost = || AppError::internal("task", "the turn ended without an outcome");
        match tokio::time::timeout(TASK_TIMEOUT, &mut finished).await {
            Ok(outcome) => outcome.map_err(|_| lost()),
            Err(_) => {
                self.conversations.cancel(&conversation.id).await?;
                let mut outcome = finished.await.map_err(|_| lost())?;
                outcome.status = MessageStatus::Failed;
                outcome.error = Some("The task took too long and was stopped.".into());
                Ok(outcome)
            }
        }
    }

    async fn cancel(&self, task_id: &str) -> AppResult<()> {
        let task = self.task(task_id).await?;
        if matches!(
            task.status,
            TaskStatus::Done | TaskStatus::Failed | TaskStatus::Cancelled
        ) {
            return Ok(());
        }
        // Running, or picked by the scheduler a moment ago.
        let conversation_id = {
            let mut running = self.running();
            match running.get_mut(task_id) {
                Some(run) => {
                    run.cancelled = true;
                    Some(run.conversation_id.clone())
                }
                None => None,
            }
        };
        match conversation_id {
            Some(Some(conversation_id)) => self.conversations.cancel(&conversation_id).await,
            Some(None) => Ok(()),
            None => {
                let id = task.id.clone();
                self.db
                    .call(move |conn| {
                        repo::finish_task(conn, &id, TaskStatus::Cancelled, None, None)
                    })
                    .await?;
                self.advance(&[task.id]).await
            }
        }
    }
}

struct Authority(Weak<Inner>);

impl Authority {
    fn inner(&self) -> AppResult<Arc<Inner>> {
        self.0
            .upgrade()
            .ok_or_else(|| AppError::conflict("runtime.stopping", "CopilOps is closing"))
    }
}

#[async_trait]
impl TaskAuthority for Authority {
    async fn check_plan(
        &self,
        _project_id: &str,
        conversation_id: &str,
        plan: &Value,
    ) -> AppResult<String> {
        let inner = self.inner()?;
        let agents = inner.db.call(|conn| repo::agents(conn)).await?;
        let parsed = parse_plan(plan, &agents)?;
        let open = inner
            .delegated(conversation_id)
            .await?
            .iter()
            .filter(|t| {
                !matches!(
                    t.status,
                    TaskStatus::Done | TaskStatus::Failed | TaskStatus::Cancelled
                )
            })
            .count();
        if open + parsed.tasks.len() > MAX_OPEN_TASKS {
            return Err(invalid(format!(
                "this conversation already has {open} unfinished tasks (at most {MAX_OPEN_TASKS})"
            )));
        }
        Ok(describe_plan(&parsed, &agents))
    }

    async fn accept_plan(
        &self,
        project_id: &str,
        conversation_id: &str,
        execution_id: &str,
        plan: &Value,
    ) -> AppResult<String> {
        let inner = self.inner()?;
        let agents = inner.db.call(|conn| repo::agents(conn)).await?;
        let plan = parse_plan(plan, &agents)?;
        let count = plan.tasks.len();
        let (project_id, conversation_id, execution_id) = (
            project_id.to_string(),
            conversation_id.to_string(),
            execution_id.to_string(),
        );
        let created = inner
            .db
            .call(move |conn| {
                let tx = conn.transaction()?;
                let ids: HashMap<&str, String> = plan
                    .tasks
                    .iter()
                    .map(|t| (t.key.as_str(), new_id()))
                    .collect();
                let mut created = Vec::new();
                for task in &plan.tasks {
                    let id = &ids[task.key.as_str()];
                    let version = agents
                        .iter()
                        .find(|a| a.id == task.agent)
                        .map_or(1, |a| a.version);
                    repo::insert_task(
                        &tx,
                        &NewTask {
                            id,
                            project_id: &project_id,
                            title: task.title.trim(),
                            description: task.description.trim(),
                            agent_id: &task.agent,
                            agent_version: version,
                            acceptance_criteria: &task.acceptance_criteria,
                            auto_start: true,
                            parent_conversation_id: Some(&conversation_id),
                            parent_execution_id: Some(&execution_id),
                        },
                    )?;
                    created.push(id.clone());
                }
                for task in &plan.tasks {
                    for dependency in &task.depends_on {
                        repo::add_dependency(
                            &tx,
                            &ids[task.key.as_str()],
                            &ids[dependency.as_str()],
                        )?;
                    }
                }
                tx.commit()?;
                Ok(created)
            })
            .await?;
        inner.advance(&created).await?;
        Ok(format!(
            "The user approved the plan. {count} tasks were created and start on their own. \
             Call project_wait_for_tasks to get the agents' reports, then summarize the outcome for the user."
        ))
    }

    async fn wait_for_tasks(&self, conversation_id: &str) -> AppResult<String> {
        let inner = self.inner()?;
        let mut changed = inner.changed.subscribe();
        loop {
            changed.borrow_and_update();
            let tasks = inner.delegated(conversation_id).await?;
            if !can_progress(&tasks) {
                return Ok(report(&tasks));
            }
            if changed.changed().await.is_err() {
                return Err(AppError::conflict(
                    "runtime.stopping",
                    "CopilOps is closing",
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str) -> AgentDefinition {
        AgentDefinition {
            id: id.into(),
            version: 1,
            name: format!("Agent {id}"),
            description: String::new(),
            instructions: String::new(),
            model: None,
            tools: Vec::new(),
            enabled: true,
        }
    }

    fn plan(tasks: Value) -> AppResult<Plan> {
        parse_plan(
            &json!({ "goal": "g", "tasks": tasks }),
            &[agent("qa-engineer"), agent(CHAT_AGENT_ID)],
        )
    }

    #[test]
    fn plans_are_validated() {
        let task = |key: &str, after: &[&str]| json!({ "key": key, "title": "T", "description": "d", "agent": "qa-engineer", "depends_on": after });
        assert!(plan(json!([task("a", &[]), task("b", &["a"])])).is_ok());
        assert!(plan(json!([])).is_err());
        assert!(
            plan(json!([task("a", &[]), task("a", &[])])).is_err(),
            "duplicate key"
        );
        assert!(
            plan(json!([task("a", &["x"])])).is_err(),
            "unknown dependency"
        );
        assert!(
            plan(json!([task("a", &["b"]), task("b", &["a"])])).is_err(),
            "cycle"
        );
        assert!(plan(json!([task("a", &["a"])])).is_err(), "self dependency");
        for forbidden in [CHAT_AGENT_ID, "nobody"] {
            let refused =
                json!([{ "key": "a", "title": "T", "description": "d", "agent": forbidden }]);
            assert!(plan(refused).is_err(), "{forbidden} cannot be given a task");
        }
    }

    #[test]
    fn plan_descriptions_show_agents_and_order() {
        let agents = [agent("qa-engineer")];
        let plan = plan(json!([
            { "key": "a", "title": "Write tests", "description": "Cover add", "agent": "qa-engineer", "acceptance_criteria": ["Fails first"] },
            { "key": "b", "title": "Check", "description": "Look", "agent": "qa-engineer", "depends_on": ["a"] }
        ]))
        .unwrap();
        let text = describe_plan(&plan, &agents);
        assert!(
            text.contains("1. **Write tests** — Agent qa-engineer"),
            "{text}"
        );
        assert!(text.contains("   - Fails first"), "{text}");
        assert!(
            text.contains("2. **Check** — Agent qa-engineer (after 1)"),
            "{text}"
        );
    }
}
