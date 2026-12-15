//! Agent definitions, tasks with their dependencies, and execution listings.

use crate::error::AppResult;
use crate::time::now_rfc3339;
use copilops_protocol::{AgentDefinition, Execution, ExecutionStatus, Task, TaskStatus};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::Value;

// ---------------------------------------------------------------- Agents

fn agent_from_row(r: &Row<'_>) -> rusqlite::Result<AgentDefinition> {
    let policy: String = r.get(6)?;
    let policy: Value = serde_json::from_str(&policy).unwrap_or(Value::Null);
    Ok(AgentDefinition {
        id: r.get(0)?,
        version: r.get(1)?,
        name: r.get(2)?,
        description: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
        instructions: r.get(4)?,
        model: r.get(5)?,
        // An unreadable policy allows nothing.
        tools: policy
            .get("tools")
            .and_then(Value::as_array)
            .map(|t| {
                t.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        enabled: r.get::<_, i64>(7)? != 0,
    })
}

const AGENT_COLUMNS: &str =
    "a.id, a.version, a.name, a.description, a.instructions, a.model_preference,
     a.tool_policy_json, a.enabled";
const LATEST_AGENT: &str =
    "a.version = (SELECT MAX(version) FROM agent_definition b WHERE b.id = a.id)";

/// The latest version of every agent definition, in creation order.
pub fn agents(conn: &Connection) -> AppResult<Vec<AgentDefinition>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {AGENT_COLUMNS} FROM agent_definition a WHERE {LATEST_AGENT} ORDER BY a.rowid"
    ))?;
    Ok(stmt
        .query_map([], agent_from_row)?
        .collect::<Result<Vec<_>, _>>()?)
}

pub fn agent(conn: &Connection, id: &str) -> AppResult<Option<AgentDefinition>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {AGENT_COLUMNS} FROM agent_definition a WHERE a.id = ?1 AND {LATEST_AGENT}"
            ),
            [id],
            agent_from_row,
        )
        .optional()?)
}

// ---------------------------------------------------------------- Tasks

pub fn status_str(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Backlog => "backlog",
        TaskStatus::Ready => "ready",
        TaskStatus::InProgress => "in_progress",
        TaskStatus::Review => "review",
        TaskStatus::Testing => "testing",
        TaskStatus::Approval => "approval",
        TaskStatus::Done => "done",
        TaskStatus::Failed => "failed",
        TaskStatus::Cancelled => "cancelled",
    }
}

fn parse_status(text: &str) -> TaskStatus {
    match text {
        "ready" => TaskStatus::Ready,
        "in_progress" => TaskStatus::InProgress,
        "review" => TaskStatus::Review,
        "testing" => TaskStatus::Testing,
        "approval" => TaskStatus::Approval,
        "done" => TaskStatus::Done,
        "failed" => TaskStatus::Failed,
        "cancelled" => TaskStatus::Cancelled,
        _ => TaskStatus::Backlog,
    }
}

const TASK_COLUMNS: &str = "t.id, t.project_id, t.title, t.description, t.status, t.priority,
     COALESCE(t.agent_definition_id, 'copilot-chat'),
     COALESCE((SELECT name FROM agent_definition a WHERE a.id = t.agent_definition_id
               ORDER BY version DESC LIMIT 1), 'GitHub Copilot'),
     t.acceptance_criteria_json,
     (SELECT json_group_array(depends_on_task_id) FROM task_dependency d WHERE d.task_id = t.id),
     t.auto_start, t.parent_conversation_id, t.conversation_id, t.attempts, t.result, t.error,
     t.created_at, t.updated_at, t.started_at, t.completed_at";

fn strings(json: Option<String>) -> Vec<String> {
    json.and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn task_from_row(r: &Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        project_id: r.get(1)?,
        title: r.get(2)?,
        description: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
        status: parse_status(&r.get::<_, String>(4)?),
        priority: r.get(5)?,
        agent_id: r.get(6)?,
        agent_name: r.get(7)?,
        acceptance_criteria: strings(r.get(8)?),
        depends_on: strings(r.get(9)?),
        auto_start: r.get::<_, i64>(10)? != 0,
        parent_conversation_id: r.get(11)?,
        conversation_id: r.get(12)?,
        attempts: r.get(13)?,
        result: r.get(14)?,
        error: r.get(15)?,
        created_at: r.get(16)?,
        updated_at: r.get(17)?,
        started_at: r.get(18)?,
        completed_at: r.get(19)?,
    })
}

pub struct NewTask<'a> {
    pub id: &'a str,
    pub project_id: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    pub agent_id: &'a str,
    pub agent_version: u32,
    pub acceptance_criteria: &'a [String],
    pub auto_start: bool,
    pub parent_conversation_id: Option<&'a str>,
    pub parent_execution_id: Option<&'a str>,
}

pub fn insert_task(conn: &Connection, t: &NewTask<'_>) -> AppResult<()> {
    let now = now_rfc3339();
    conn.execute(
        "INSERT INTO task (id, project_id, title, description, status, acceptance_criteria_json, created_at,
                           updated_at, agent_definition_id, agent_definition_version, auto_start,
                           parent_conversation_id, parent_execution_id)
         VALUES (?1, ?2, ?3, ?4, 'backlog', ?5, ?6, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            t.id,
            t.project_id,
            t.title,
            t.description,
            serde_json::to_string(t.acceptance_criteria)?,
            now,
            t.agent_id,
            t.agent_version,
            t.auto_start,
            t.parent_conversation_id,
            t.parent_execution_id
        ],
    )?;
    Ok(())
}

pub fn add_dependency(conn: &Connection, task_id: &str, depends_on: &str) -> AppResult<()> {
    conn.execute(
        "INSERT OR IGNORE INTO task_dependency (task_id, depends_on_task_id) VALUES (?1, ?2)",
        params![task_id, depends_on],
    )?;
    Ok(())
}

pub fn task(conn: &Connection, id: &str) -> AppResult<Option<Task>> {
    Ok(conn
        .query_row(
            &format!("SELECT {TASK_COLUMNS} FROM task t WHERE t.id = ?1"),
            [id],
            task_from_row,
        )
        .optional()?)
}

pub fn tasks(conn: &Connection, project_id: Option<&str>) -> AppResult<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {TASK_COLUMNS} FROM task t WHERE (?1 IS NULL OR t.project_id = ?1)
         ORDER BY t.created_at DESC, t.id DESC LIMIT 500"
    ))?;
    Ok(stmt
        .query_map([project_id], task_from_row)?
        .collect::<Result<Vec<_>, _>>()?)
}

pub fn tasks_of_conversation(conn: &Connection, conversation_id: &str) -> AppResult<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {TASK_COLUMNS} FROM task t WHERE t.parent_conversation_id = ?1 ORDER BY t.created_at, t.id"
    ))?;
    Ok(stmt
        .query_map([conversation_id], task_from_row)?
        .collect::<Result<Vec<_>, _>>()?)
}

/// Tasks waiting for a free slot: highest priority first, then oldest.
pub fn ready_tasks(conn: &Connection) -> AppResult<Vec<Task>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {TASK_COLUMNS} FROM task t WHERE t.status = 'ready'
         ORDER BY t.priority DESC, t.created_at, t.id"
    ))?;
    Ok(stmt
        .query_map([], task_from_row)?
        .collect::<Result<Vec<_>, _>>()?)
}

/// Moves automatic tasks whose prerequisites are all done from backlog to
/// ready; returns their ids.
pub fn promote_unblocked(conn: &Connection) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "UPDATE task SET status = 'ready', updated_at = ?1
         WHERE status = 'backlog' AND auto_start = 1 AND NOT EXISTS (
           SELECT 1 FROM task_dependency d JOIN task p ON p.id = d.depends_on_task_id
           WHERE d.task_id = task.id AND p.status <> 'done')
         RETURNING id",
    )?;
    Ok(stmt
        .query_map([now_rfc3339()], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?)
}

/// Ready → in progress; false if the task changed meanwhile.
pub fn start_task(conn: &Connection, id: &str, conversation_id: &str) -> AppResult<bool> {
    Ok(conn.execute(
        "UPDATE task SET status = 'in_progress', conversation_id = ?2, started_at = ?3, updated_at = ?3,
                attempts = attempts + 1, result = NULL, error = NULL, completed_at = NULL
         WHERE id = ?1 AND status = 'ready'",
        params![id, conversation_id, now_rfc3339()],
    )? == 1)
}

pub fn finish_task(
    conn: &Connection,
    id: &str,
    status: TaskStatus,
    result: Option<&str>,
    error: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE task SET status = ?2, result = ?3, error = ?4, completed_at = ?5, updated_at = ?5
         WHERE id = ?1",
        params![id, status_str(status), result, error, now_rfc3339()],
    )?;
    Ok(())
}

/// Back to the backlog, to start once its prerequisites are done.
pub fn queue_task(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE task SET status = 'backlog', auto_start = 1, error = NULL, completed_at = NULL, updated_at = ?2
         WHERE id = ?1",
        params![id, now_rfc3339()],
    )?;
    Ok(())
}

/// The execution that delegated a task (its run is a child of that execution).
pub fn parent_execution(conn: &Connection, task_id: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT parent_execution_id FROM task WHERE id = ?1",
            [task_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

/// After a restart: interrupted tasks fail, queued ones return to the backlog.
/// Work never starts by itself when the app opens.
pub fn recover_tasks(conn: &Connection) -> AppResult<usize> {
    let now = now_rfc3339();
    let failed = conn.execute(
        "UPDATE task SET status = 'failed', error = 'CopilOps was closed while the agent was working.',
                completed_at = ?1, updated_at = ?1 WHERE status = 'in_progress'",
        [&now],
    )?;
    conn.execute(
        "UPDATE task SET status = 'backlog', auto_start = 0, updated_at = ?1
         WHERE status = 'ready' OR (status = 'backlog' AND auto_start = 1)",
        [&now],
    )?;
    Ok(failed)
}

// ---------------------------------------------------------------- Executions

fn execution_from_row(r: &Row<'_>) -> rusqlite::Result<Execution> {
    let status: String = r.get(8)?;
    Ok(Execution {
        id: r.get(0)?,
        project_id: r.get(1)?,
        conversation_id: r.get(2)?,
        title: r.get(3)?,
        task_id: r.get(4)?,
        parent_execution_id: r.get(5)?,
        agent_id: r.get(6)?,
        agent_name: r.get(7)?,
        status: match status.as_str() {
            "created" => ExecutionStatus::Created,
            "queued" => ExecutionStatus::Queued,
            "starting" => ExecutionStatus::Starting,
            "running" => ExecutionStatus::Running,
            "waiting_for_approval" => ExecutionStatus::WaitingForApproval,
            "paused" => ExecutionStatus::Paused,
            "validating" => ExecutionStatus::Validating,
            "succeeded" => ExecutionStatus::Succeeded,
            "cancelled" => ExecutionStatus::Cancelled,
            "timed_out" => ExecutionStatus::TimedOut,
            _ => ExecutionStatus::Failed,
        },
        provider: r.get(9)?,
        tool_calls: r.get(10)?,
        started_at: r.get(11)?,
        finished_at: r.get(12)?,
        error: r.get(13)?,
    })
}

const EXECUTION_SELECT: &str = "SELECT e.id, e.project_id, e.conversation_id,
       COALESCE((SELECT title FROM task WHERE id = e.task_id),
                (SELECT title FROM conversation WHERE id = e.conversation_id), ''),
       e.task_id, e.parent_execution_id, e.agent_definition_id,
       (SELECT name FROM agent_definition a WHERE a.id = e.agent_definition_id AND a.version = e.agent_definition_version),
       e.status, e.provider,
       (SELECT COUNT(*) FROM tool_invocation i WHERE i.execution_id = e.id),
       e.started_at, e.finished_at, e.error_message_redacted
     FROM execution e";

pub fn execution(conn: &Connection, id: &str) -> AppResult<Option<Execution>> {
    Ok(conn
        .query_row(
            &format!("{EXECUTION_SELECT} WHERE e.id = ?1"),
            [id],
            execution_from_row,
        )
        .optional()?)
}

pub fn executions(
    conn: &Connection,
    project_id: Option<&str>,
    limit: u32,
) -> AppResult<Vec<Execution>> {
    let mut stmt = conn.prepare(&format!(
        "{EXECUTION_SELECT} WHERE (?1 IS NULL OR e.project_id = ?1) ORDER BY e.created_at DESC, e.id DESC LIMIT ?2"
    ))?;
    Ok(stmt
        .query_map(params![project_id, limit], execution_from_row)?
        .collect::<Result<Vec<_>, _>>()?)
}
