//! Persisted runtime events, used for UI resynchronization after reconnects.

use crate::error::AppResult;
use crate::time::{new_id, now_rfc3339};
use copilops_protocol::{EventEnvelope, PROTOCOL_VERSION};
use rusqlite::{Connection, Row, params};
use serde_json::Value;

/// Builds an ephemeral (not persisted) event.
pub fn ephemeral(event_type: &str, project_id: Option<&str>, payload: Value) -> EventEnvelope {
    EventEnvelope {
        protocol_version: PROTOCOL_VERSION,
        event_id: new_id(),
        seq: None,
        event_type: event_type.to_string(),
        occurred_at: now_rfc3339(),
        project_id: project_id.map(str::to_string),
        conversation_id: None,
        execution_id: None,
        payload,
    }
}

/// Persists an event and returns it with its sequence number.
pub fn append(
    conn: &Connection,
    event_type: &str,
    project_id: Option<&str>,
    payload: Value,
) -> AppResult<EventEnvelope> {
    let mut event = ephemeral(event_type, project_id, payload);
    conn.execute(
        "INSERT INTO runtime_event (id, project_id, conversation_id, execution_id, event_type, schema_version, payload_json, created_at)
         VALUES (?1, ?2, NULL, NULL, ?3, ?4, ?5, ?6)",
        params![
            event.event_id,
            event.project_id,
            event.event_type,
            PROTOCOL_VERSION,
            serde_json::to_string(&event.payload)?,
            event.occurred_at
        ],
    )?;
    event.seq = Some(u64::try_from(conn.last_insert_rowid()).unwrap_or(0));
    Ok(event)
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<(EventEnvelope, String)> {
    let seq: i64 = r.get(0)?;
    Ok((
        EventEnvelope {
            protocol_version: r.get(5)?,
            event_id: r.get(1)?,
            seq: Some(u64::try_from(seq).unwrap_or(0)),
            event_type: r.get(4)?,
            occurred_at: r.get(7)?,
            project_id: r.get(2)?,
            conversation_id: None,
            execution_id: r.get(3)?,
            payload: Value::Null,
        },
        r.get(6)?,
    ))
}

/// Events with `seq > after_seq`, oldest first, at most `limit`.
/// Returns the events and whether more remain.
pub fn since(
    conn: &Connection,
    after_seq: u64,
    limit: u32,
) -> AppResult<(Vec<EventEnvelope>, bool)> {
    let after = i64::try_from(after_seq).unwrap_or(i64::MAX);
    let mut stmt = conn.prepare(
        "SELECT seq, id, project_id, execution_id, event_type, schema_version, payload_json, created_at
         FROM runtime_event WHERE seq > ?1 ORDER BY seq LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(params![after, i64::from(limit) + 1], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    let has_more = rows.len() > limit as usize;
    let mut events = Vec::with_capacity(rows.len().min(limit as usize));
    for (mut event, payload) in rows.into_iter().take(limit as usize) {
        event.payload = serde_json::from_str(&payload)?;
        events.push(event);
    }
    Ok((events, has_more))
}

pub fn latest_seq(conn: &Connection) -> AppResult<u64> {
    let seq: i64 = conn.query_row("SELECT COALESCE(MAX(seq), 0) FROM runtime_event", [], |r| {
        r.get(0)
    })?;
    Ok(u64::try_from(seq).unwrap_or(0))
}
