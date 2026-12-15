//! Executions, tool invocations, approvals and the append-only audit trail.

use crate::error::AppResult;
use crate::time::{new_id, now_rfc3339};
use copilops_protocol::{Approval, ApprovalStatus, RiskLevel};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};

/// The built-in conversation agent (seeded by migration 0004).
pub const CHAT_AGENT_ID: &str = "copilot-chat";

pub struct NewExecution {
    pub id: String,
    pub project_id: String,
    pub conversation_id: String,
    pub agent_id: String,
    pub agent_version: u32,
    pub task_id: Option<String>,
    pub parent_execution_id: Option<String>,
    pub provider: String,
    pub scope: Value,
}

pub fn insert_execution(conn: &Connection, e: &NewExecution) -> AppResult<()> {
    let now = now_rfc3339();
    conn.execute(
        "INSERT INTO execution (id, project_id, conversation_id, agent_definition_id, agent_definition_version,
                                task_id, parent_execution_id, provider, status, scope_json, started_at, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'running', ?9, ?10, ?10)",
        params![
            e.id,
            e.project_id,
            e.conversation_id,
            e.agent_id,
            e.agent_version,
            e.task_id,
            e.parent_execution_id,
            e.provider,
            e.scope.to_string(),
            now
        ],
    )?;
    Ok(())
}

/// `status`: succeeded, failed or cancelled.
pub fn finish_execution(
    conn: &Connection,
    id: &str,
    status: &str,
    error: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE execution SET status = ?2, finished_at = ?3, error_message_redacted = ?4 WHERE id = ?1",
        params![id, status, now_rfc3339(), error],
    )?;
    Ok(())
}

pub fn set_execution_status(conn: &Connection, id: &str, status: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE execution SET status = ?2 WHERE id = ?1",
        params![id, status],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn insert_tool_invocation(
    conn: &Connection,
    id: &str,
    execution_id: &str,
    tool: &str,
    arguments_redacted: &Value,
    operation_hash: &str,
    status: &str,
    decision: &str,
) -> AppResult<()> {
    let now = now_rfc3339();
    conn.execute(
        "INSERT INTO tool_invocation (id, execution_id, tool_name, arguments_redacted_json, operation_hash,
                                      status, authorization_decision, started_at, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![id, execution_id, tool, arguments_redacted.to_string(), operation_hash, status, decision, now],
    )?;
    Ok(())
}

pub fn finish_tool_invocation(
    conn: &Connection,
    id: &str,
    status: &str,
    summary: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE tool_invocation SET status = ?2, finished_at = ?3, result_summary = ?4 WHERE id = ?1",
        params![id, status, now_rfc3339(), summary],
    )?;
    Ok(())
}

pub struct NewApproval<'a> {
    pub id: &'a str,
    pub project_id: &'a str,
    pub conversation_id: &'a str,
    pub execution_id: &'a str,
    pub tool_invocation_id: &'a str,
    pub operation_hash: &'a str,
    pub tool: &'a str,
    pub title: &'a str,
    pub path: Option<&'a str>,
    pub diff: Option<&'a str>,
    pub details: Option<&'a str>,
    pub agent_name: &'a str,
    pub risk: RiskLevel,
    pub expires_at: &'a str,
}

fn risk_str(risk: RiskLevel) -> &'static str {
    match risk {
        RiskLevel::Low => "low",
        RiskLevel::Medium => "medium",
        RiskLevel::High => "high",
        RiskLevel::Critical => "critical",
    }
}

fn status_str(status: ApprovalStatus) -> &'static str {
    match status {
        ApprovalStatus::Pending => "pending",
        ApprovalStatus::Approved => "approved",
        ApprovalStatus::Rejected => "rejected",
        ApprovalStatus::Expired => "expired",
        ApprovalStatus::Cancelled => "cancelled",
    }
}

pub fn insert_approval(conn: &Connection, a: &NewApproval<'_>) -> AppResult<Approval> {
    let request = json!({
        "tool": a.tool, "title": a.title, "path": a.path, "diff": a.diff,
        "details": a.details, "agent": a.agent_name
    });
    conn.execute(
        "INSERT INTO approval (id, project_id, execution_id, tool_invocation_id, operation_hash, request_json_redacted,
                               risk_level, status, created_at, expires_at, conversation_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8, ?9, ?10)",
        params![
            a.id,
            a.project_id,
            a.execution_id,
            a.tool_invocation_id,
            a.operation_hash,
            request.to_string(),
            risk_str(a.risk),
            now_rfc3339(),
            a.expires_at,
            a.conversation_id
        ],
    )?;
    Ok(get_approval(conn, a.id)?.expect("approval just inserted"))
}

const APPROVAL_COLUMNS: &str =
    "id, project_id, conversation_id, execution_id, request_json_redacted, risk_level,
     status, created_at, expires_at, decided_at";

fn approval_from_row(r: &Row<'_>) -> rusqlite::Result<Approval> {
    let request: String = r.get(4)?;
    let request: Value = serde_json::from_str(&request).unwrap_or(Value::Null);
    let text = |key: &str| request.get(key).and_then(Value::as_str).map(str::to_string);
    let risk: String = r.get(5)?;
    let status: String = r.get(6)?;
    Ok(Approval {
        id: r.get(0)?,
        project_id: r.get(1)?,
        conversation_id: r.get(2)?,
        execution_id: r.get(3)?,
        tool: text("tool").unwrap_or_default(),
        title: text("title").unwrap_or_default(),
        path: text("path"),
        diff: text("diff"),
        details: text("details"),
        agent_name: text("agent").unwrap_or_else(|| "GitHub Copilot".into()),
        risk_level: match risk.as_str() {
            "low" => RiskLevel::Low,
            "high" => RiskLevel::High,
            "critical" => RiskLevel::Critical,
            _ => RiskLevel::Medium,
        },
        status: match status.as_str() {
            "approved" => ApprovalStatus::Approved,
            "rejected" => ApprovalStatus::Rejected,
            "expired" => ApprovalStatus::Expired,
            "cancelled" => ApprovalStatus::Cancelled,
            _ => ApprovalStatus::Pending,
        },
        created_at: r.get(7)?,
        expires_at: r.get(8)?,
        decided_at: r.get(9)?,
    })
}

pub fn get_approval(conn: &Connection, id: &str) -> AppResult<Option<Approval>> {
    Ok(conn
        .query_row(
            &format!("SELECT {APPROVAL_COLUMNS} FROM approval WHERE id = ?1"),
            [id],
            approval_from_row,
        )
        .optional()?)
}

pub fn list_approvals(
    conn: &Connection,
    project_id: Option<&str>,
    status: Option<ApprovalStatus>,
) -> AppResult<Vec<Approval>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {APPROVAL_COLUMNS} FROM approval
         WHERE (?1 IS NULL OR project_id = ?1) AND (?2 IS NULL OR status = ?2)
         ORDER BY created_at DESC LIMIT 200"
    ))?;
    Ok(stmt
        .query_map(
            params![project_id, status.map(status_str)],
            approval_from_row,
        )?
        .collect::<Result<Vec<_>, _>>()?)
}

/// Records a decision; returns false if the approval was no longer pending.
pub fn decide_approval(
    conn: &Connection,
    id: &str,
    status: ApprovalStatus,
    decided_by: &str,
) -> AppResult<bool> {
    let changed = conn.execute(
        "UPDATE approval SET status = ?2, decided_by = ?3, decision_channel = 'renderer', decided_at = ?4,
                decision_scope_json = '{\"scope\":\"once\"}'
         WHERE id = ?1 AND status = 'pending'",
        params![id, status_str(status), decided_by, now_rfc3339()],
    )?;
    Ok(changed == 1)
}

/// Closes a pending approval without a user decision (turn ended, runtime restarted).
pub fn close_approval(conn: &Connection, id: &str, status: ApprovalStatus) -> AppResult<bool> {
    let changed = conn.execute(
        "UPDATE approval SET status = ?2, decided_at = ?3 WHERE id = ?1 AND status = 'pending'",
        params![id, status_str(status), now_rfc3339()],
    )?;
    Ok(changed == 1)
}

pub fn audit(
    conn: &Connection,
    project_id: Option<&str>,
    execution_id: Option<&str>,
    event_type: &str,
    actor_type: &str,
    actor_id: Option<&str>,
    payload: &Value,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO audit_event (id, project_id, execution_id, event_type, actor_type, actor_id,
                                  payload_redacted_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            new_id(),
            project_id,
            execution_id,
            event_type,
            actor_type,
            actor_id,
            payload.to_string(),
            now_rfc3339()
        ],
    )?;
    Ok(())
}

/// After a restart nothing is waiting any more: pending approvals expire and
/// interrupted executions fail. Nothing dangerous is ever replayed.
pub fn recover_interrupted(conn: &Connection) -> AppResult<(usize, usize)> {
    let now = now_rfc3339();
    let approvals = conn.execute(
        "UPDATE approval SET status = 'expired', decided_at = ?1 WHERE status = 'pending'",
        [&now],
    )?;
    conn.execute(
        "UPDATE tool_invocation SET status = 'cancelled', finished_at = ?1
         WHERE status IN ('proposed','awaiting_approval','running')",
        [&now],
    )?;
    let executions = conn.execute(
        "UPDATE execution SET status = 'failed', finished_at = ?1, error_code = 'runtime.restarted',
                error_message_redacted = 'The runtime stopped during this execution.'
         WHERE status IN ('created','queued','starting','running','waiting_for_approval','paused','validating')",
        [&now],
    )?;
    if approvals + executions > 0 {
        audit(
            conn,
            None,
            None,
            "runtime.recovered",
            "runtime",
            None,
            &json!({ "expired_approvals": approvals, "failed_executions": executions }),
        )?;
    }
    Ok((approvals, executions))
}
