//! Agent tools: the runtime decides and performs every tool call
//! (docs/HARNESS_SECURITY.md §3-5).
//!
//! Default policy for Code conversations, before a sandbox exists (Phase 5):
//! - reading, listing and searching project files, Git status and diff: allow,
//!   confined to the project folder and never into likely secret files;
//! - editing or creating a file: approval, bound to that exact change
//!   (operation hash) and re-checked against the file before it is written;
//! - running commands, network, anything outside the project: not offered.
//!
//! Every call is recorded (execution, tool invocation, approval, audit) and
//! shown in the conversation as it happens.

use crate::api::EventSink;
use crate::error::{AppError, AppResult};
use crate::persistence::{Database, agent_work, events, orchestration};
use crate::provider::{ToolCall, ToolExecutor, ToolOutput, ToolSpec};
use crate::time::{format_rfc3339, new_id};
use crate::validation;
use crate::workspace::{self, Actor, DEFAULT_READ_LINES, ProjectFs, git, unified_diff};
use async_trait::async_trait;
use copilops_protocol::{
    ActivityStatus, AgentDefinition, Approval, ApprovalDecision, ApprovalStatus, EventEnvelope,
    FilesChangedPayload, MessageStatus, RiskLevel, ToolActivity, ToolActivityPayload,
    events as event_types,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::oneshot;

/// How long an approval waits for the user.
pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Largest tool result handed back to the model.
const MAX_RESULT_CHARS: usize = 100_000;
/// Largest diff kept for display in the conversation and approval.
const MAX_DISPLAY_DIFF: usize = 64 * 1024;
const MAX_LIST_ENTRIES: usize = 500;
const MAX_SEARCH_RESULTS: usize = 200;
pub const TOOL_NAMES: &[&str] = &[
    "project_list_files",
    "project_read_file",
    "project_search",
    "project_git_status",
    "project_git_diff",
    "project_edit_file",
    "project_create_file",
    "project_plan_tasks",
    "project_wait_for_tasks",
    "project_report_blocked",
];
/// Tools only the top-level agent of a conversation may have: delegated agents
/// cannot delegate further.
const DELEGATION_TOOLS: &[&str] = &["project_plan_tasks", "project_wait_for_tasks"];

pub fn tool_specs() -> Vec<ToolSpec> {
    let path = |description: &str| json!({ "type": "string", "description": description });
    vec![
        ToolSpec {
            name: "project_list_files",
            description: "List files and folders in the project (honours .gitignore).",
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": path("Folder relative to the project folder; omit for the top level."),
                    "depth": { "type": "integer", "minimum": 1, "maximum": 4, "description": "How many levels to list (default 2)." }
                }
            }),
        },
        ToolSpec {
            name: "project_read_file",
            description: "Read a text file of the project. Large files can be read in line ranges.",
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": path("File relative to the project folder."),
                    "start_line": { "type": "integer", "minimum": 1 },
                    "end_line": { "type": "integer", "minimum": 1 }
                },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "project_search",
            description: "Search the project's text files with a case-insensitive regular expression.",
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "path": path("Folder to search in; omit for the whole project."),
                    "max_results": { "type": "integer", "minimum": 1, "maximum": 200 }
                },
                "required": ["query"]
            }),
        },
        ToolSpec {
            name: "project_git_status",
            description: "Show the Git branch and the changed files of the project.",
            parameters: json!({ "type": "object", "properties": {} }),
        },
        ToolSpec {
            name: "project_git_diff",
            description: "Show the Git diff of the working tree, optionally for one file.",
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": path("File relative to the project folder."),
                    "staged": { "type": "boolean", "description": "Diff the index instead of the working tree." }
                }
            }),
        },
        ToolSpec {
            name: "project_edit_file",
            description: "Replace one exact, unique snippet of a text file. The user reviews the change before it is applied.",
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": path("File relative to the project folder."),
                    "old_text": { "type": "string", "description": "Exact text to replace; must occur exactly once." },
                    "new_text": { "type": "string", "description": "Replacement text." }
                },
                "required": ["path", "old_text", "new_text"]
            }),
        },
        ToolSpec {
            name: "project_create_file",
            description: "Create a new text file. The user reviews it before it is written.",
            parameters: json!({
                "type": "object",
                "properties": {
                    "path": path("New file relative to the project folder."),
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
        },
        ToolSpec {
            name: "project_plan_tasks",
            description: "Propose splitting larger work into tasks for specialized agents. The user reviews the plan; approved tasks start on their own as soon as their prerequisites are done. Use it only when the work really has separate parts.",
            parameters: json!({
                "type": "object",
                "properties": {
                    "goal": { "type": "string", "description": "One sentence: what the plan achieves." },
                    "tasks": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 12,
                        "items": {
                            "type": "object",
                            "properties": {
                                "key": { "type": "string", "description": "Short unique key, used in depends_on." },
                                "title": { "type": "string" },
                                "description": { "type": "string", "description": "Everything the agent needs: it does not see this conversation." },
                                "agent": {
                                    "type": "string",
                                    "enum": ["architect", "backend-engineer", "frontend-engineer", "database-engineer", "qa-engineer", "security-reviewer", "code-reviewer", "devops-engineer", "research-agent", "documentation-agent"]
                                },
                                "depends_on": { "type": "array", "items": { "type": "string" } },
                                "acceptance_criteria": { "type": "array", "items": { "type": "string" } }
                            },
                            "required": ["key", "title", "description", "agent"]
                        }
                    }
                },
                "required": ["goal", "tasks"]
            }),
        },
        ToolSpec {
            name: "project_wait_for_tasks",
            description: "Wait until the tasks planned in this conversation have finished and return each agent's report.",
            parameters: json!({ "type": "object", "properties": {} }),
        },
        ToolSpec {
            name: "project_report_blocked",
            description: "Report that the assigned task cannot be completed, and why. The task is marked as failed.",
            parameters: json!({
                "type": "object",
                "properties": { "reason": { "type": "string" } },
                "required": ["reason"]
            }),
        },
    ]
}

/// The system instructions for a Code conversation.
pub fn code_instructions(
    project_name: &str,
    role: Option<&AgentDefinition>,
    user_instructions: Option<&str>,
) -> String {
    let mut text = format!(
        "You are working in the project \"{project_name}\" through CopilOps Desktop. Use the project_* tools to \
         explore and change it; paths are relative to the project folder. Read a file before you edit it. \
         project_edit_file replaces one exact, unique snippet. The user reviews every edit and new file before it \
         is applied, so say what you change and why. You cannot run commands or reach anything outside the project."
    );
    if let Some(role) = role {
        text.push_str(&format!(
            "\n\nYour role: {}. {}",
            role.name, role.instructions
        ));
    }
    if let Some(extra) = user_instructions.map(str::trim).filter(|s| !s.is_empty()) {
        text.push_str("\n\nInstructions from the user for this project:\n");
        text.push_str(extra);
    }
    text
}

struct TurnScope {
    project_id: String,
    turn_id: String,
    execution_id: String,
    agent_id: String,
    agent_name: String,
    /// Tools this agent may use; anything else is refused whatever the model asks.
    allowed: Vec<String>,
    fs: ProjectFs,
    activity: Vec<ToolActivity>,
    blocked: Option<String>,
}

/// What a turn runs as.
pub struct TurnStart<'a> {
    pub project_id: &'a str,
    pub conversation_id: &'a str,
    pub turn_id: &'a str,
    pub root: &'a Path,
    pub provider: &'a str,
    pub agent: &'a AgentDefinition,
    pub task_id: Option<&'a str>,
    pub parent_execution_id: Option<&'a str>,
}

/// What a finished turn leaves behind.
#[derive(Default)]
pub struct TurnEnd {
    pub activity: Vec<ToolActivity>,
    /// Set when the agent reported that it cannot complete its task.
    pub blocked: Option<String>,
}

/// Creates and tracks delegated tasks (implemented by the orchestrator).
#[async_trait]
pub trait TaskAuthority: Send + Sync {
    /// Validates a proposed plan and describes it for the user (Markdown).
    async fn check_plan(
        &self,
        project_id: &str,
        conversation_id: &str,
        plan: &Value,
    ) -> AppResult<String>;
    /// Creates the approved plan's tasks; returns the text for the agent.
    async fn accept_plan(
        &self,
        project_id: &str,
        conversation_id: &str,
        execution_id: &str,
        plan: &Value,
    ) -> AppResult<String>;
    /// Resolves when no task of the conversation can make progress any more.
    async fn wait_for_tasks(&self, conversation_id: &str) -> AppResult<String>;
}

/// The running turn a tool call belongs to.
#[derive(Clone)]
struct CallContext {
    invocation_id: String,
    project_id: String,
    execution_id: String,
    agent_id: String,
    agent_name: String,
    fs: ProjectFs,
}

/// An operation shown to the user for a decision.
struct Proposal {
    title: String,
    path: Option<String>,
    diff: Option<String>,
    details: Option<String>,
    operation_hash: String,
    risk: RiskLevel,
    arguments: Value,
}

enum Answer {
    Approved,
    Rejected,
    Cancelled,
    Expired,
}

struct Waiter {
    conversation_id: String,
    tx: oneshot::Sender<ApprovalDecision>,
}

#[derive(Default)]
struct State {
    turns: HashMap<String, TurnScope>,
    waiters: HashMap<String, Waiter>,
}

#[derive(Clone)]
pub struct ToolService {
    db: Database,
    sink: EventSink,
    state: Arc<Mutex<State>>,
    tasks: Arc<OnceLock<Arc<dyn TaskAuthority>>>,
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

fn arg_usize(args: &Value, key: &str) -> Option<usize> {
    args.get(key).and_then(Value::as_u64).map(|n| n as usize)
}

fn clip(text: String, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text;
    }
    let mut clipped: String = text.chars().take(limit).collect();
    clipped.push_str("\n… (truncated)");
    clipped
}

/// "1 line", "2 lines".
fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn fail(text: impl Into<String>) -> ToolOutput {
    ToolOutput {
        ok: false,
        text: text.into(),
    }
}

/// Title shown in the conversation for a tool call.
fn title_for(name: &str, args: &Value) -> String {
    let path = arg_str(args, "path").filter(|p| !p.is_empty() && *p != ".");
    match name {
        "project_list_files" => format!("List {}", path.unwrap_or("project files")),
        "project_read_file" => format!("Read {}", path.unwrap_or("a file")),
        "project_search" => format!(
            "Search for \u{201c}{}\u{201d}",
            arg_str(args, "query").unwrap_or_default()
        ),
        "project_git_status" => "Check Git status".into(),
        "project_git_diff" => match path {
            Some(p) => format!("View Git diff of {p}"),
            None => "View Git diff".into(),
        },
        "project_wait_for_tasks" => "Wait for delegated tasks".into(),
        "project_report_blocked" => "Report a blocker".into(),
        "project_edit_file" => format!("Edit {}", path.unwrap_or("a file")),
        "project_create_file" => format!("Create {}", path.unwrap_or("a file")),
        other => format!("Use {other}"),
    }
}

/// A proposed file change, prepared before asking the user.
struct Change {
    path: String,
    new_content: String,
    /// `None` for a new file (it must still not exist when written).
    original_sha: Option<String>,
    diff: String,
}

fn prepare_change(fs: &ProjectFs, name: &str, args: &Value) -> AppResult<Change> {
    let path = arg_str(args, "path").ok_or_else(|| AppError::validation("path", "is required"))?;
    if name == "project_create_file" {
        let content = arg_str(args, "content")
            .ok_or_else(|| AppError::validation("content", "is required"))?;
        let (target, relative) = fs.resolve_new(path, Actor::Agent)?;
        if target.exists() {
            return Err(AppError::conflict(
                "file.exists",
                format!("'{relative}' already exists; use project_edit_file to change it"),
            ));
        }
        return Ok(Change {
            diff: unified_diff(&relative, "", content),
            path: relative,
            new_content: content.to_string(),
            original_sha: None,
        });
    }
    let old_text =
        arg_str(args, "old_text").ok_or_else(|| AppError::validation("old_text", "is required"))?;
    let new_text =
        arg_str(args, "new_text").ok_or_else(|| AppError::validation("new_text", "is required"))?;
    if old_text.is_empty() {
        return Err(AppError::validation("old_text", "must not be empty"));
    }
    let (relative, content, sha) = fs.read_text(path, Actor::Agent)?;
    let occurrences = content.matches(old_text).count();
    if occurrences != 1 {
        return Err(AppError::validation(
            "old_text",
            format!("occurs {occurrences} times in '{relative}'; it must occur exactly once"),
        ));
    }
    let new_content = content.replacen(old_text, new_text, 1);
    Ok(Change {
        diff: unified_diff(&relative, &content, &new_content),
        path: relative,
        new_content,
        original_sha: Some(sha),
    })
}

/// Runs a read-only tool; returns (text for the model, short detail for the UI).
async fn run_read_tool(fs: &ProjectFs, name: &str, args: &Value) -> AppResult<(String, String)> {
    match name {
        "project_list_files" => {
            let path = arg_str(args, "path").unwrap_or("").to_string();
            let depth = arg_usize(args, "depth").unwrap_or(2).clamp(1, 4);
            let fs = fs.clone();
            let (dir, entries, truncated) =
                tokio::task::spawn_blocking(move || fs.list(&path, depth, MAX_LIST_ENTRIES))
                    .await
                    .map_err(|e| AppError::internal("list files", e))??;
            let mut text = format!(
                "Contents of {}:\n",
                if dir.is_empty() {
                    "the project folder"
                } else {
                    &dir
                }
            );
            for entry in &entries {
                match entry.kind {
                    copilops_protocol::FileKind::Directory => {
                        text.push_str(&format!("{}/\n", entry.path))
                    }
                    copilops_protocol::FileKind::File => {
                        text.push_str(&format!(
                            "{} ({} bytes)\n",
                            entry.path,
                            entry.size.unwrap_or(0)
                        ));
                    }
                }
            }
            if truncated {
                text.push_str("… more entries not shown\n");
            }
            Ok((text, counted(entries.len(), "entry", "entries")))
        }
        "project_read_file" => {
            let path = arg_str(args, "path")
                .ok_or_else(|| AppError::validation("path", "is required"))?
                .to_string();
            let fs = fs.clone();
            let (relative, content, _) =
                tokio::task::spawn_blocking(move || fs.read_text(&path, Actor::Agent))
                    .await
                    .map_err(|e| AppError::internal("read file", e))??;
            let lines: Vec<&str> = content.lines().collect();
            let start = arg_usize(args, "start_line").unwrap_or(1).max(1);
            let end = arg_usize(args, "end_line")
                .unwrap_or(start + DEFAULT_READ_LINES - 1)
                .min(lines.len())
                .max(start.saturating_sub(1));
            let body = lines
                .get(start.saturating_sub(1)..end)
                .unwrap_or_default()
                .join("\n");
            let header = if start == 1 && end == lines.len() {
                format!(
                    "File {relative} ({}):\n",
                    counted(lines.len(), "line", "lines")
                )
            } else {
                format!("File {relative}, lines {start}-{end} of {}:\n", lines.len())
            };
            Ok((
                format!("{header}{body}"),
                counted(end + 1 - start.min(end + 1), "line", "lines"),
            ))
        }
        "project_search" => {
            let query = arg_str(args, "query")
                .ok_or_else(|| AppError::validation("query", "is required"))?
                .to_string();
            let path = arg_str(args, "path").unwrap_or("").to_string();
            let limit = arg_usize(args, "max_results")
                .unwrap_or(50)
                .clamp(1, MAX_SEARCH_RESULTS);
            let fs = fs.clone();
            let (matches, truncated) =
                tokio::task::spawn_blocking(move || fs.search(&query, &path, limit, Actor::Agent))
                    .await
                    .map_err(|e| AppError::internal("search", e))??;
            let mut text = matches
                .iter()
                .map(|m| format!("{}:{}: {}", m.path, m.line, m.text))
                .collect::<Vec<_>>()
                .join("\n");
            if matches.is_empty() {
                text = "No matches.".into();
            } else if truncated {
                text.push_str("\n… more matches not shown");
            }
            Ok((text, counted(matches.len(), "match", "matches")))
        }
        "project_git_status" => {
            let status = git::status(fs).await;
            if !status.is_repository {
                let message = status
                    .message
                    .unwrap_or_else(|| "Not a Git repository.".into());
                return Ok((message.clone(), message));
            }
            let mut text = format!(
                "Branch: {}{}\n",
                status.branch.as_deref().unwrap_or("(detached HEAD)"),
                status
                    .upstream
                    .as_deref()
                    .map(|u| format!(
                        " (tracking {u}, ahead {}, behind {})",
                        status.ahead, status.behind
                    ))
                    .unwrap_or_default()
            );
            if status.changes.is_empty() {
                text.push_str("Working tree clean.");
            }
            for change in &status.changes {
                text.push_str(&format!(
                    "{:?}{}: {}\n",
                    change.status,
                    if change.staged { " (staged)" } else { "" },
                    change.path
                ));
            }
            Ok((text, counted(status.changes.len(), "change", "changes")))
        }
        "project_git_diff" => {
            let staged = args.get("staged").and_then(Value::as_bool).unwrap_or(false);
            let result = git::diff(fs, arg_str(args, "path"), staged).await?;
            let lines = result.diff.lines().count();
            let text = if result.diff.is_empty() {
                "No differences.".to_string()
            } else {
                result.diff
            };
            Ok((text, counted(lines, "line", "lines")))
        }
        other => Err(AppError::validation(
            "tool",
            format!("'{other}' is not a CopilOps tool"),
        )),
    }
}

impl ToolService {
    pub fn new(db: Database, sink: EventSink) -> Self {
        Self {
            db,
            sink,
            state: Arc::new(Mutex::new(State::default())),
            tasks: Arc::new(OnceLock::new()),
        }
    }

    /// Connects the orchestrator (created after this service).
    pub fn set_task_authority(&self, authority: Arc<dyn TaskAuthority>) {
        let _ = self.tasks.set(authority);
    }

    /// The tools an agent may use in a turn. A delegated agent loses the
    /// delegation tools, whatever its definition says, and can report a blocker.
    pub fn allowed_tools(agent: &AgentDefinition, delegated: bool) -> Vec<String> {
        TOOL_NAMES
            .iter()
            .filter(|name| match **name {
                "project_report_blocked" => delegated,
                name if DELEGATION_TOOLS.contains(&name) && delegated => false,
                name => agent.tools.iter().any(|t| t == name),
            })
            .map(|name| (*name).to_string())
            .collect()
    }

    /// The tool set handed to the provider for one turn.
    pub fn scoped(&self, allowed: Vec<String>) -> Arc<dyn ToolExecutor> {
        Arc::new(ScopedTools {
            service: self.clone(),
            allowed,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts recording a Code turn; returns the execution id.
    pub async fn begin_turn(&self, start: TurnStart<'_>) -> AppResult<String> {
        let fs = ProjectFs::open(start.root)?;
        let execution_id = new_id();
        let allowed = Self::allowed_tools(start.agent, start.task_id.is_some());
        let scope = json!({ "project_root": fs.root().display().to_string(), "tools": allowed });
        let new = agent_work::NewExecution {
            id: execution_id.clone(),
            project_id: start.project_id.to_string(),
            conversation_id: start.conversation_id.to_string(),
            agent_id: start.agent.id.clone(),
            agent_version: start.agent.version,
            task_id: start.task_id.map(str::to_string),
            parent_execution_id: start.parent_execution_id.map(str::to_string),
            provider: start.provider.to_string(),
            scope,
        };
        self.db
            .call(move |conn| agent_work::insert_execution(conn, &new))
            .await?;
        self.lock().turns.insert(
            start.conversation_id.to_string(),
            TurnScope {
                project_id: start.project_id.to_string(),
                turn_id: start.turn_id.to_string(),
                execution_id: execution_id.clone(),
                agent_id: start.agent.id.clone(),
                agent_name: start.agent.name.clone(),
                allowed,
                fs,
                activity: Vec::new(),
                blocked: None,
            },
        );
        self.emit_execution(&execution_id).await;
        Ok(execution_id)
    }

    /// Announces the current state of an execution.
    async fn emit_execution(&self, execution_id: &str) {
        let id = execution_id.to_string();
        if let Ok(Some(execution)) = self
            .db
            .call(move |conn| orchestration::execution(conn, &id))
            .await
        {
            let project = execution.project_id.clone();
            self.sink
                .emit(&events::ephemeral(
                    event_types::EXECUTION_UPDATED,
                    Some(&project),
                    json!({ "execution": execution }),
                ))
                .await;
        }
    }

    /// Ends a turn: cancels its pending approvals, closes the execution and
    /// returns the tool activity to store with the assistant message.
    pub async fn end_turn(
        &self,
        conversation_id: &str,
        status: MessageStatus,
        error: Option<&str>,
    ) -> TurnEnd {
        self.cancel_pending(conversation_id).await;
        let scope = self.lock().turns.remove(conversation_id);
        let Some(scope) = scope else {
            return TurnEnd::default();
        };
        let execution_status = match status {
            MessageStatus::Complete => "succeeded",
            MessageStatus::Cancelled => "cancelled",
            MessageStatus::Failed => "failed",
        };
        let (id, error) = (scope.execution_id.clone(), error.map(str::to_string));
        if let Err(e) = self
            .db
            .call(move |conn| {
                agent_work::finish_execution(conn, &id, execution_status, error.as_deref())
            })
            .await
        {
            tracing::warn!(error = %e, "could not finish execution");
        }
        self.emit_execution(&scope.execution_id).await;
        TurnEnd {
            activity: scope.activity,
            blocked: scope.blocked,
        }
    }

    /// Cancels the conversation's pending approvals; the waiting tool calls
    /// return to the agent as cancelled (used by Stop and at the end of a turn).
    pub async fn cancel_pending(&self, conversation_id: &str) {
        let waiting: Vec<String> = {
            let mut state = self.lock();
            let ids: Vec<String> = state
                .waiters
                .iter()
                .filter(|(_, w)| w.conversation_id == conversation_id)
                .map(|(id, _)| id.clone())
                .collect();
            for id in &ids {
                state.waiters.remove(id);
            }
            ids
        };
        for approval_id in waiting {
            self.close_approval(&approval_id, ApprovalStatus::Cancelled)
                .await;
        }
    }

    /// Tool activity of the turn in progress (for `conversation.get`).
    pub fn activity_of(&self, conversation_id: &str) -> Vec<ToolActivity> {
        self.lock()
            .turns
            .get(conversation_id)
            .map(|s| s.activity.clone())
            .unwrap_or_default()
    }

    async fn emit_activity(&self, conversation_id: &str, activity: ToolActivity) {
        let event = {
            let mut state = self.lock();
            let Some(scope) = state.turns.get_mut(conversation_id) else {
                return;
            };
            match scope.activity.iter_mut().find(|a| a.id == activity.id) {
                Some(existing) => *existing = activity.clone(),
                None => scope.activity.push(activity.clone()),
            }
            events::ephemeral(
                event_types::CONVERSATION_TOOL_ACTIVITY,
                Some(&scope.project_id),
                serde_json::to_value(ToolActivityPayload {
                    conversation_id: conversation_id.to_string(),
                    turn_id: scope.turn_id.clone(),
                    activity,
                })
                .unwrap_or_default(),
            )
        };
        self.sink.emit(&event).await;
    }

    async fn record(
        &self,
        f: impl FnOnce(&mut rusqlite::Connection) -> AppResult<()> + Send + 'static,
    ) {
        if let Err(e) = self.db.call(f).await {
            tracing::warn!(error = %e, "could not record tool activity");
        }
    }

    async fn close_approval(&self, approval_id: &str, status: ApprovalStatus) {
        let id = approval_id.to_string();
        let result = self
            .db
            .call(move |conn| {
                let tx = conn.transaction()?;
                if !agent_work::close_approval(&tx, &id, status)? {
                    return Ok(None);
                }
                let approval = agent_work::get_approval(&tx, &id)?;
                let event = match &approval {
                    Some(a) => Some(events::append(
                        &tx,
                        event_types::APPROVAL_DECIDED,
                        Some(&a.project_id),
                        json!({ "approval": a }),
                    )?),
                    None => None,
                };
                tx.commit()?;
                Ok(event)
            })
            .await;
        match result {
            Ok(Some(event)) => self.sink.emit(&event).await,
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "could not close approval"),
        }
    }

    pub async fn list(
        &self,
        project_id: Option<String>,
        status: Option<ApprovalStatus>,
    ) -> AppResult<Vec<Approval>> {
        if let Some(id) = &project_id {
            validation::uuid("project_id", id)?;
        }
        self.db
            .call(move |conn| agent_work::list_approvals(conn, project_id.as_deref(), status))
            .await
    }

    /// The user's decision on a pending approval (allow-once: it covers only
    /// that exact operation).
    pub async fn decide(
        &self,
        approval_id: &str,
        decision: ApprovalDecision,
    ) -> AppResult<(Approval, EventEnvelope)> {
        validation::uuid("approval_id", approval_id)?;
        let id = approval_id.to_string();
        let status = match decision {
            ApprovalDecision::Approve => ApprovalStatus::Approved,
            ApprovalDecision::Reject => ApprovalStatus::Rejected,
        };
        let (approval, event) = self
            .db
            .call(move |conn| {
                let tx = conn.transaction()?;
                if !agent_work::decide_approval(&tx, &id, status, "local-user")? {
                    return match agent_work::get_approval(&tx, &id)? {
                        None => Err(AppError::not_found("approval.not_found", "Approval not found")),
                        Some(_) => Err(AppError::conflict(
                            "approval.not_pending",
                            "This request was already decided or is no longer waiting",
                        )),
                    };
                }
                let approval = agent_work::get_approval(&tx, &id)?
                    .ok_or_else(|| AppError::not_found("approval.not_found", "Approval not found"))?;
                agent_work::audit(
                    &tx,
                    Some(&approval.project_id),
                    Some(&approval.execution_id),
                    "approval.decided",
                    "user",
                    Some("local-user"),
                    &json!({ "approval_id": approval.id, "decision": status, "tool": approval.tool, "path": approval.path }),
                )?;
                let event = events::append(
                    &tx,
                    event_types::APPROVAL_DECIDED,
                    Some(&approval.project_id),
                    json!({ "approval": &approval }),
                )?;
                tx.commit()?;
                Ok((approval, event))
            })
            .await?;
        if let Some(waiter) = self.lock().waiters.remove(approval_id) {
            let _ = waiter.tx.send(decision);
        }
        Ok((approval, event))
    }

    /// Asks the user to decide on `proposal` and waits for the answer.
    async fn ask(
        &self,
        call: &ToolCall,
        ctx: &CallContext,
        proposal: Proposal,
    ) -> Result<(Answer, ToolActivity), ToolOutput> {
        let approval_id = new_id();
        let expires_at = format_rfc3339(std::time::SystemTime::now() + APPROVAL_TIMEOUT);
        let mut activity = ToolActivity {
            id: ctx.invocation_id.clone(),
            tool: call.name.clone(),
            title: proposal.title.clone(),
            status: ActivityStatus::AwaitingApproval,
            detail: Some("Waiting for your review".into()),
            approval_id: Some(approval_id.clone()),
            diff: proposal.diff.clone(),
            details: proposal.details.clone(),
        };
        let (tx, rx) = oneshot::channel();
        self.lock().waiters.insert(
            approval_id.clone(),
            Waiter {
                conversation_id: call.conversation_id.clone(),
                tx,
            },
        );
        let stored = {
            let (ctx, approval_id) = (ctx.clone(), approval_id.clone());
            let (conversation_id, tool) = (call.conversation_id.clone(), call.name.clone());
            self.db
                .call(move |conn| {
                    let tx = conn.transaction()?;
                    agent_work::insert_tool_invocation(
                        &tx,
                        &ctx.invocation_id,
                        &ctx.execution_id,
                        &tool,
                        &proposal.arguments,
                        &proposal.operation_hash,
                        "awaiting_approval",
                        "approval_required",
                    )?;
                    let approval = agent_work::insert_approval(
                        &tx,
                        &agent_work::NewApproval {
                            id: &approval_id,
                            project_id: &ctx.project_id,
                            conversation_id: &conversation_id,
                            execution_id: &ctx.execution_id,
                            tool_invocation_id: &ctx.invocation_id,
                            operation_hash: &proposal.operation_hash,
                            tool: &tool,
                            title: &proposal.title,
                            path: proposal.path.as_deref(),
                            diff: proposal.diff.as_deref(),
                            details: proposal.details.as_deref(),
                            agent_name: &ctx.agent_name,
                            risk: proposal.risk,
                            expires_at: &expires_at,
                        },
                    )?;
                    agent_work::set_execution_status(
                        &tx,
                        &ctx.execution_id,
                        "waiting_for_approval",
                    )?;
                    agent_work::audit(
                        &tx,
                        Some(&ctx.project_id),
                        Some(&ctx.execution_id),
                        "approval.requested",
                        "agent",
                        Some(&ctx.agent_id),
                        &json!({
                            "approval_id": approval_id, "tool": tool, "path": proposal.path,
                            "operation_hash": proposal.operation_hash
                        }),
                    )?;
                    let event = events::append(
                        &tx,
                        event_types::APPROVAL_REQUESTED,
                        Some(&ctx.project_id),
                        json!({ "approval": &approval }),
                    )?;
                    tx.commit()?;
                    Ok(event)
                })
                .await
        };
        match stored {
            Ok(event) => self.sink.emit(&event).await,
            Err(e) => {
                self.lock().waiters.remove(&approval_id);
                return Err(fail(format!(
                    "CopilOps could not record the request: {}",
                    e.message
                )));
            }
        }
        self.emit_activity(&call.conversation_id, activity.clone())
            .await;
        self.emit_execution(&ctx.execution_id).await;

        let answer = match tokio::time::timeout(APPROVAL_TIMEOUT, rx).await {
            Ok(Ok(ApprovalDecision::Approve)) => Answer::Approved,
            Ok(Ok(ApprovalDecision::Reject)) => {
                activity.detail = Some("Rejected by you".into());
                Answer::Rejected
            }
            Ok(Err(_)) => {
                activity.detail = Some("Cancelled".into());
                Answer::Cancelled
            }
            Err(_) => {
                self.lock().waiters.remove(&approval_id);
                self.close_approval(&approval_id, ApprovalStatus::Expired)
                    .await;
                activity.detail = Some("Expired without a decision".into());
                Answer::Expired
            }
        };
        activity.status = match answer {
            Answer::Approved => ActivityStatus::Running,
            _ => ActivityStatus::Denied,
        };
        Ok((answer, activity))
    }

    /// Records how an approved or refused operation ended.
    async fn settle(
        &self,
        call: &ToolCall,
        ctx: &CallContext,
        activity: ToolActivity,
        invocation_status: &'static str,
        audit: Option<(&'static str, Value)>,
    ) {
        let (ctx2, summary) = (ctx.clone(), activity.detail.clone());
        self.record(move |conn| {
            agent_work::finish_tool_invocation(
                conn,
                &ctx2.invocation_id,
                invocation_status,
                summary.as_deref(),
            )?;
            agent_work::set_execution_status(conn, &ctx2.execution_id, "running")?;
            if let Some((event_type, payload)) = audit {
                agent_work::audit(
                    conn,
                    Some(&ctx2.project_id),
                    Some(&ctx2.execution_id),
                    event_type,
                    "agent",
                    Some(&ctx2.agent_id),
                    &payload,
                )?;
            }
            Ok(())
        })
        .await;
        self.emit_activity(&call.conversation_id, activity).await;
        self.emit_execution(&ctx.execution_id).await;
    }

    /// Edits or creates a file after the user approved exactly that change.
    async fn run_change(&self, call: &ToolCall, ctx: CallContext, title: String) -> ToolOutput {
        let prepared = {
            let (fs, name, args) = (ctx.fs.clone(), call.name.clone(), call.arguments.clone());
            tokio::task::spawn_blocking(move || prepare_change(&fs, &name, &args)).await
        };
        let change = match prepared {
            Ok(Ok(change)) => change,
            Ok(Err(e)) => return self.refuse(call, &ctx, &title, e.message).await,
            Err(e) => return self.refuse(call, &ctx, &title, e.to_string()).await,
        };
        let new_sha = workspace::sha256_hex(change.new_content.as_bytes());
        let original = change.original_sha.as_deref().unwrap_or("new");
        let proposal = Proposal {
            title,
            path: Some(change.path.clone()),
            diff: Some(clip(change.diff.clone(), MAX_DISPLAY_DIFF)),
            details: None,
            operation_hash: workspace::sha256_hex(
                format!("{}\n{}\n{original}\n{new_sha}", call.name, change.path).as_bytes(),
            ),
            risk: RiskLevel::Medium,
            arguments: json!({ "path": change.path }),
        };
        let (answer, mut activity) = match self.ask(call, &ctx, proposal).await {
            Ok(answered) => answered,
            Err(output) => return output,
        };
        match answer {
            Answer::Approved => {}
            Answer::Rejected => {
                self.settle(call, &ctx, activity, "denied", None).await;
                return fail(format!(
                    "The user rejected this change to {}. Do not make it again unless the user asks.",
                    change.path
                ));
            }
            Answer::Cancelled => {
                self.settle(call, &ctx, activity, "cancelled", None).await;
                return fail("The request was cancelled before the user decided.");
            }
            Answer::Expired => {
                self.settle(call, &ctx, activity, "cancelled", None).await;
                return fail("The user did not review the change in time; it was not applied.");
            }
        }
        let written = {
            let (fs, path) = (ctx.fs.clone(), change.path.clone());
            let (content, expected) = (change.new_content, change.original_sha);
            tokio::task::spawn_blocking(move || {
                fs.write_text(&path, &content, Some(expected.as_deref()), Actor::Agent)
            })
            .await
            .unwrap_or_else(|e| Err(AppError::internal("write file", e)))
        };
        match written {
            Ok(_) => {
                activity.status = ActivityStatus::Succeeded;
                activity.detail = Some("Approved and applied".into());
                let payload = FilesChangedPayload {
                    project_id: ctx.project_id.clone(),
                    paths: vec![change.path.clone()],
                };
                self.sink
                    .emit(&events::ephemeral(
                        event_types::PROJECT_FILES_CHANGED,
                        Some(&ctx.project_id),
                        serde_json::to_value(payload).unwrap_or_default(),
                    ))
                    .await;
                let audit = json!({ "path": change.path, "sha256": new_sha });
                self.settle(
                    call,
                    &ctx,
                    activity,
                    "succeeded",
                    Some(("file.written", audit)),
                )
                .await;
                ToolOutput {
                    ok: true,
                    text: format!("The user approved the change; {} was updated.", change.path),
                }
            }
            Err(e) => {
                activity.status = ActivityStatus::Failed;
                activity.detail = Some(e.message.clone());
                self.settle(call, &ctx, activity, "failed", None).await;
                fail(format!(
                    "The change was approved but could not be applied: {}",
                    e.message
                ))
            }
        }
    }

    /// Proposes a task plan; creates the tasks once the user approved it.
    async fn run_plan(&self, call: &ToolCall, ctx: CallContext) -> ToolOutput {
        let title = "Plan tasks for other agents".to_string();
        let Some(authority) = self.tasks.get().cloned() else {
            return self
                .refuse(
                    call,
                    &ctx,
                    &title,
                    "Task delegation is not available.".into(),
                )
                .await;
        };
        let plan = &call.arguments;
        let details = match authority
            .check_plan(&ctx.project_id, &call.conversation_id, plan)
            .await
        {
            Ok(details) => details,
            Err(e) => return self.refuse(call, &ctx, &title, e.message).await,
        };
        let count = plan["tasks"].as_array().map_or(0, Vec::len);
        let proposal = Proposal {
            title: format!("Start {}", counted(count, "task", "tasks")),
            path: None,
            diff: None,
            details: Some(details),
            operation_hash: workspace::sha256_hex(plan.to_string().as_bytes()),
            risk: RiskLevel::Medium,
            arguments: json!({ "goal": plan["goal"], "tasks": count }),
        };
        let (answer, mut activity) = match self.ask(call, &ctx, proposal).await {
            Ok(answered) => answered,
            Err(output) => return output,
        };
        match answer {
            Answer::Approved => {}
            Answer::Rejected => {
                self.settle(call, &ctx, activity, "denied", None).await;
                return fail(
                    "The user rejected the plan. Ask what should change instead of proposing it again.",
                );
            }
            Answer::Cancelled | Answer::Expired => {
                self.settle(call, &ctx, activity, "cancelled", None).await;
                return fail("The plan was not approved; no task was created.");
            }
        }
        match authority
            .accept_plan(
                &ctx.project_id,
                &call.conversation_id,
                &ctx.execution_id,
                plan,
            )
            .await
        {
            Ok(text) => {
                activity.status = ActivityStatus::Succeeded;
                activity.detail = Some("Approved and started".into());
                let audit = json!({ "goal": plan["goal"], "tasks": count });
                self.settle(
                    call,
                    &ctx,
                    activity,
                    "succeeded",
                    Some(("task.delegated", audit)),
                )
                .await;
                ToolOutput { ok: true, text }
            }
            Err(e) => {
                activity.status = ActivityStatus::Failed;
                activity.detail = Some(e.message.clone());
                self.settle(call, &ctx, activity, "failed", None).await;
                fail(e.message)
            }
        }
    }

    async fn refuse(
        &self,
        call: &ToolCall,
        ctx: &CallContext,
        title: &str,
        reason: String,
    ) -> ToolOutput {
        {
            let (ctx, tool, why) = (ctx.clone(), call.name.clone(), reason.clone());
            let args = redact_arguments(&call.arguments);
            self.record(move |conn| {
                let id = &ctx.invocation_id;
                agent_work::insert_tool_invocation(
                    conn,
                    id,
                    &ctx.execution_id,
                    &tool,
                    &args,
                    "",
                    "failed",
                    "deny",
                )?;
                agent_work::finish_tool_invocation(conn, id, "failed", Some(&why))
            })
            .await;
        }
        self.emit_activity(
            &call.conversation_id,
            ToolActivity {
                id: ctx.invocation_id.clone(),
                tool: call.name.clone(),
                title: title.to_string(),
                status: ActivityStatus::Failed,
                detail: Some(reason.clone()),
                approval_id: None,
                diff: None,
                details: None,
            },
        )
        .await;
        fail(reason)
    }

    /// Tools that run at once: reads, waiting for tasks, reporting a blocker.
    async fn run_allowed(&self, call: &ToolCall, ctx: CallContext, title: String) -> ToolOutput {
        let arguments = redact_arguments(&call.arguments);
        {
            let (ctx, tool, args) = (ctx.clone(), call.name.clone(), arguments.clone());
            self.record(move |conn| {
                agent_work::insert_tool_invocation(
                    conn,
                    &ctx.invocation_id,
                    &ctx.execution_id,
                    &tool,
                    &args,
                    "",
                    "running",
                    "allow",
                )
            })
            .await;
        }
        let mut activity = ToolActivity {
            id: ctx.invocation_id.clone(),
            tool: call.name.clone(),
            title,
            status: ActivityStatus::Running,
            detail: None,
            approval_id: None,
            diff: None,
            details: None,
        };
        self.emit_activity(&call.conversation_id, activity.clone())
            .await;
        let result = match call.name.as_str() {
            "project_wait_for_tasks" => match self.tasks.get().cloned() {
                Some(authority) => authority
                    .wait_for_tasks(&call.conversation_id)
                    .await
                    .map(|text| (text, "Finished".to_string())),
                None => Err(AppError::validation(
                    "tool",
                    "Task delegation is not available.",
                )),
            },
            "project_report_blocked" => {
                let reason = arg_str(&call.arguments, "reason")
                    .map(str::trim)
                    .filter(|r| !r.is_empty())
                    .unwrap_or("The agent gave no reason.");
                let reason = clip(reason.to_string(), 2000);
                if let Some(scope) = self.lock().turns.get_mut(&call.conversation_id) {
                    scope.blocked = Some(reason.clone());
                }
                Ok((
                    "Recorded. Finish with a short report of what you found.".to_string(),
                    reason,
                ))
            }
            name => run_read_tool(&ctx.fs, name, &call.arguments).await,
        };
        let (output, status) = match result {
            Ok((text, detail)) => {
                activity.status = ActivityStatus::Succeeded;
                activity.detail = Some(detail);
                let text = clip(text, MAX_RESULT_CHARS);
                (ToolOutput { ok: true, text }, "succeeded")
            }
            Err(e) => {
                activity.status = ActivityStatus::Failed;
                activity.detail = Some(e.message.clone());
                (fail(e.message), "failed")
            }
        };
        let audit = json!({ "tool": call.name, "arguments": arguments, "status": status });
        let (ctx2, summary) = (ctx.clone(), activity.detail.clone());
        self.record(move |conn| {
            agent_work::finish_tool_invocation(
                conn,
                &ctx2.invocation_id,
                status,
                summary.as_deref(),
            )?;
            agent_work::audit(
                conn,
                Some(&ctx2.project_id),
                Some(&ctx2.execution_id),
                "tool.completed",
                "agent",
                Some(&ctx2.agent_id),
                &audit,
            )
        })
        .await;
        self.emit_activity(&call.conversation_id, activity).await;
        output
    }

    /// Authorizes and runs one tool call of a running turn.
    async fn execute_call(&self, call: ToolCall) -> ToolOutput {
        let scope = {
            let state = self.lock();
            state.turns.get(&call.conversation_id).map(|s| {
                (
                    CallContext {
                        invocation_id: new_id(),
                        project_id: s.project_id.clone(),
                        execution_id: s.execution_id.clone(),
                        agent_id: s.agent_id.clone(),
                        agent_name: s.agent_name.clone(),
                        fs: s.fs.clone(),
                    },
                    s.allowed.contains(&call.name),
                )
            })
        };
        let Some((ctx, allowed)) = scope else {
            return fail("This conversation has no project turn in progress.");
        };
        if !allowed {
            let (ctx2, tool) = (ctx.clone(), call.name.clone());
            self.record(move |conn| {
                agent_work::insert_tool_invocation(
                    conn,
                    &ctx2.invocation_id,
                    &ctx2.execution_id,
                    &tool,
                    &json!({}),
                    "",
                    "denied",
                    "deny",
                )?;
                agent_work::audit(
                    conn,
                    Some(&ctx2.project_id),
                    Some(&ctx2.execution_id),
                    "tool.denied",
                    "runtime",
                    None,
                    &json!({ "tool": tool, "agent": ctx2.agent_id }),
                )
            })
            .await;
            return fail(format!(
                "'{}' is not available to the {} agent.",
                call.name, ctx.agent_name
            ));
        }
        let title = title_for(&call.name, &call.arguments);
        match call.name.as_str() {
            "project_edit_file" | "project_create_file" => self.run_change(&call, ctx, title).await,
            "project_plan_tasks" => self.run_plan(&call, ctx).await,
            _ => self.run_allowed(&call, ctx, title).await,
        }
    }
}

/// Arguments as stored in the audit trail: file contents are reduced to their size.
fn redact_arguments(args: &Value) -> Value {
    let mut redacted = serde_json::Map::new();
    if let Some(map) = args.as_object() {
        for (key, value) in map {
            let kept = match (key.as_str(), value) {
                ("content" | "old_text" | "new_text", Value::String(s)) => {
                    json!(format!("<{} characters>", s.chars().count()))
                }
                (_, Value::String(s)) if s.len() > 300 => {
                    json!(format!("{}…", s.chars().take(300).collect::<String>()))
                }
                _ => value.clone(),
            };
            redacted.insert(key.clone(), kept);
        }
    }
    Value::Object(redacted)
}

/// The tools of one turn as the provider sees them. The runtime checks every
/// call again against the turn's own list.
struct ScopedTools {
    service: ToolService,
    allowed: Vec<String>,
}

#[async_trait]
impl ToolExecutor for ScopedTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
            .into_iter()
            .filter(|spec| self.allowed.iter().any(|name| name == spec.name))
            .collect()
    }

    async fn execute(&self, call: ToolCall) -> ToolOutput {
        self.service.execute_call(call).await
    }
}
