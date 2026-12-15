//! Conversation and message repository.

use crate::error::AppResult;
use copilops_protocol::{
    Conversation, ExecutionMode, Message, MessageRole, MessageStatus, SessionType, ToolActivity,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};

const CONVERSATION_COLUMNS: &str =
    "id, project_id, title, session_type, model, created_at, updated_at,
     COALESCE(agent_definition_id, 'copilot-chat'), task_id";

pub fn session_type_str(session_type: SessionType) -> &'static str {
    match session_type {
        SessionType::Work => "work",
        SessionType::Code => "code",
    }
}

fn conversation_from_row(r: &Row<'_>) -> rusqlite::Result<Conversation> {
    let session_type: String = r.get(3)?;
    Ok(Conversation {
        id: r.get(0)?,
        project_id: r.get(1)?,
        title: r.get(2)?,
        session_type: if session_type == "work" {
            SessionType::Work
        } else {
            SessionType::Code
        },
        model: r.get(4)?,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
        agent_id: r.get(7)?,
        task_id: r.get(8)?,
    })
}

pub fn insert(conn: &Connection, c: &Conversation, provider: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO conversation (id, project_id, title, session_type, model, provider, created_at, updated_at,
                                   agent_definition_id, task_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            c.id,
            c.project_id,
            c.title,
            session_type_str(c.session_type),
            c.model,
            provider,
            c.created_at,
            c.updated_at,
            c.agent_id,
            c.task_id
        ],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Option<Conversation>> {
    Ok(conn
        .query_row(
            &format!("SELECT {CONVERSATION_COLUMNS} FROM conversation WHERE id = ?1"),
            [id],
            conversation_from_row,
        )
        .optional()?)
}

/// Conversations matching the optional project and mode filters, most recently
/// updated first.
pub fn list(
    conn: &Connection,
    project_id: Option<&str>,
    session_type: Option<SessionType>,
    limit: u32,
) -> AppResult<Vec<Conversation>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {CONVERSATION_COLUMNS} FROM conversation
         WHERE archived_at IS NULL AND task_id IS NULL
           AND (?1 IS NULL OR project_id = ?1)
           AND (?2 IS NULL OR session_type = ?2)
         ORDER BY updated_at DESC, id DESC LIMIT ?3"
    ))?;
    Ok(stmt
        .query_map(
            params![project_id, session_type.map(session_type_str), limit],
            conversation_from_row,
        )?
        .collect::<Result<Vec<_>, _>>()?)
}

pub fn provider_session_id(conn: &Connection, id: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT provider_session_id FROM conversation WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

pub fn set_provider_session_id(conn: &Connection, id: &str, session_id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversation SET provider_session_id = ?2 WHERE id = ?1",
        params![id, session_id],
    )?;
    Ok(())
}

pub fn touch(conn: &Connection, id: &str, title: &str, model: &str, now: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversation SET title = ?2, model = ?3, updated_at = ?4 WHERE id = ?1",
        params![id, title, model, now],
    )?;
    Ok(())
}

fn role_str(role: MessageRole) -> &'static str {
    match role {
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
    }
}

fn status_str(status: MessageStatus) -> &'static str {
    match status {
        MessageStatus::Complete => "complete",
        MessageStatus::Cancelled => "cancelled",
        MessageStatus::Failed => "failed",
    }
}

fn message_from_row(r: &Row<'_>) -> rusqlite::Result<Message> {
    let role: String = r.get(3)?;
    let metadata: String = r.get(5)?;
    let meta: Value = serde_json::from_str(&metadata).unwrap_or(Value::Null);
    let status = match meta.get("status").and_then(Value::as_str) {
        Some("cancelled") => MessageStatus::Cancelled,
        Some("failed") => MessageStatus::Failed,
        _ => MessageStatus::Complete,
    };
    let sequence: i64 = r.get(2)?;
    Ok(Message {
        id: r.get(0)?,
        conversation_id: r.get(1)?,
        sequence: u64::try_from(sequence).unwrap_or(0),
        role: if role == "assistant" {
            MessageRole::Assistant
        } else {
            MessageRole::User
        },
        content: r.get(4)?,
        status,
        error: meta
            .get("error")
            .and_then(Value::as_str)
            .map(str::to_string),
        model: meta
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_string),
        attachments: meta
            .get("attachments")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        execution_mode: match meta.get("execution_mode").and_then(Value::as_str) {
            Some("plan") => Some(ExecutionMode::Plan),
            Some("ask") => Some(ExecutionMode::Ask),
            _ => None,
        },
        activity: meta
            .get("activity")
            .and_then(|v| serde_json::from_value::<Vec<ToolActivity>>(v.clone()).ok())
            .unwrap_or_default(),
        created_at: r.get(6)?,
    })
}

/// Appends a message with the next sequence number of its conversation.
pub fn append_message(conn: &Connection, message: &mut Message) -> AppResult<()> {
    let next: i64 = conn.query_row(
        "SELECT COALESCE(MAX(sequence), 0) + 1 FROM message WHERE conversation_id = ?1",
        [&message.conversation_id],
        |r| r.get(0),
    )?;
    message.sequence = u64::try_from(next).unwrap_or(0);
    let metadata = json!({
        "status": status_str(message.status),
        "error": message.error,
        "model": message.model,
        "attachments": message.attachments,
        "execution_mode": message.execution_mode,
        "activity": message.activity,
    });
    conn.execute(
        "INSERT INTO message (id, conversation_id, sequence, role, content, content_format, metadata_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'markdown', ?6, ?7)",
        params![
            message.id,
            message.conversation_id,
            next,
            role_str(message.role),
            message.content,
            metadata.to_string(),
            message.created_at
        ],
    )?;
    Ok(())
}

pub fn messages(conn: &Connection, conversation_id: &str) -> AppResult<Vec<Message>> {
    let mut stmt = conn.prepare(
        "SELECT id, conversation_id, sequence, role, content, metadata_json, created_at
         FROM message WHERE conversation_id = ?1 ORDER BY sequence",
    )?;
    Ok(stmt
        .query_map([conversation_id], message_from_row)?
        .collect::<Result<Vec<_>, _>>()?)
}
