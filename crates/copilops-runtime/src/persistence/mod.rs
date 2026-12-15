//! SQLite persistence. The runtime is the only process that opens the database.

pub mod agent_work;
pub mod conversations;
pub mod events;
pub mod orchestration;
pub mod projects;
pub mod settings;

use crate::error::{AppError, AppResult};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};

struct Migration {
    version: u32,
    name: &'static str,
    sql: &'static str,
}

/// Ordered, embedded migrations. Never edit an applied migration: add a new one.
const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial",
        sql: include_str!("../../migrations/0001_initial.sql"),
    },
    Migration {
        version: 2,
        name: "conversation_provider",
        sql: include_str!("../../migrations/0002_conversation_provider.sql"),
    },
    Migration {
        version: 3,
        name: "workspace",
        sql: include_str!("../../migrations/0003_workspace.sql"),
    },
    Migration {
        version: 4,
        name: "agent_tools",
        sql: include_str!("../../migrations/0004_agent_tools.sql"),
    },
    Migration {
        version: 5,
        name: "orchestration",
        sql: include_str!("../../migrations/0005_orchestration.sql"),
    },
];

/// Highest schema version this build understands.
pub fn latest_schema_version() -> u32 {
    MIGRATIONS.last().map_or(0, |m| m.version)
}

/// Shared handle to the database connection.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> AppResult<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        // In-memory databases report "memory"; file databases switch to WAL.
        let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        migrate(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Runs `f` with exclusive access to the connection on a blocking thread.
    pub async fn call<T, F>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&mut Connection) -> AppResult<T> + Send + 'static,
        T: Send + 'static,
    {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let mut guard = conn
                .lock()
                .map_err(|_| AppError::internal("database", "connection mutex poisoned"))?;
            f(&mut guard)
        })
        .await
        .map_err(|e| AppError::internal("database task", e))?
    }

    /// Synchronous access for startup code and tests.
    pub fn with_conn<T>(&self, f: impl FnOnce(&mut Connection) -> AppResult<T>) -> AppResult<T> {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| AppError::internal("database", "connection mutex poisoned"))?;
        f(&mut guard)
    }
}

pub fn schema_version(conn: &Connection) -> AppResult<u32> {
    if !migration_table_exists(conn)? {
        return Ok(0);
    }
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migration",
        [],
        |r| r.get(0),
    )?)
}

fn migration_table_exists(conn: &Connection) -> AppResult<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_migration')",
        [],
        |r| r.get(0),
    )?)
}

/// FNV-1a 64 over the migration text with normalized line endings, so a CRLF
/// checkout does not look like drift.
fn checksum(sql: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in sql.replace("\r\n", "\n").bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("fnv1a64:{hash:016x}")
}

fn migrate(conn: &mut Connection) -> AppResult<()> {
    let current = schema_version(conn)?;
    if current > latest_schema_version() {
        return Err(AppError::internal(
            "migrate",
            format!(
                "database schema v{current} is newer than this runtime (v{}); refusing to open",
                latest_schema_version()
            ),
        ));
    }
    for m in MIGRATIONS {
        let expected = checksum(m.sql);
        let applied: Option<String> = if migration_table_exists(conn)? {
            conn.query_row(
                "SELECT checksum FROM schema_migration WHERE version = ?1",
                [m.version],
                |r| r.get(0),
            )
            .optional()?
        } else {
            None
        };
        match applied {
            Some(found) if found == expected => continue,
            Some(found) => {
                return Err(AppError::internal(
                    "migrate",
                    format!(
                        "migration {} checksum drift: expected {expected}, found {found}",
                        m.version
                    ),
                ));
            }
            None => {
                // One transaction per migration: an interrupted migration leaves no partial schema.
                let tx = conn.transaction()?;
                tx.execute_batch(m.sql)?;
                tx.execute(
                    "INSERT INTO schema_migration (version, name, checksum, applied_at) VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params![m.version, m.name, expected, crate::time::now_rfc3339()],
                )?;
                tx.commit()?;
                tracing::info!(version = m.version, name = m.name, "applied migration");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_database_reaches_latest_version() {
        let db = Database::open_in_memory().unwrap();
        let v = db.with_conn(|c| schema_version(c)).unwrap();
        assert_eq!(v, latest_schema_version());
    }

    #[test]
    fn migrations_are_idempotent_on_reopen() {
        let dir = std::env::temp_dir().join(format!("copilops-test-{}", crate::time::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("copilops.db");
        drop(Database::open(&path).unwrap());
        let db = Database::open(&path).unwrap();
        let rows: u32 = db
            .with_conn(|c| {
                Ok(c.query_row("SELECT COUNT(*) FROM schema_migration", [], |r| r.get(0))?)
            })
            .unwrap();
        assert_eq!(rows, MIGRATIONS.len() as u32);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checksum_drift_is_detected() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute(
            "UPDATE schema_migration SET checksum = 'tampered' WHERE version = 1",
            [],
        )
        .unwrap();
        assert!(migrate(&mut conn).is_err());
    }

    #[test]
    fn newer_schema_is_refused() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute(
            "INSERT INTO schema_migration VALUES (999, 'future', 'x', '2099-01-01T00:00:00.000Z')",
            [],
        )
        .unwrap();
        assert!(migrate(&mut conn).is_err());
    }

    #[test]
    fn checksum_ignores_line_endings() {
        assert_eq!(checksum("a;\r\nb;\r\n"), checksum("a;\nb;\n"));
    }
}
