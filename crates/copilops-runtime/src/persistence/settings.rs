//! Settings repository (global or per-project key/value pairs).

use crate::error::AppResult;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

pub fn get(conn: &Connection, scope: &str, key: &str) -> AppResult<Option<Value>> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value_json FROM setting WHERE scope = ?1 AND key = ?2",
            params![scope, key],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match raw {
        Some(text) => Some(serde_json::from_str(&text)?),
        None => None,
    })
}

pub fn set(conn: &Connection, scope: &str, key: &str, value: &Value, now: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO setting (scope, key, value_json, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (scope, key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        params![scope, key, serde_json::to_string(value)?, now],
    )?;
    Ok(())
}
