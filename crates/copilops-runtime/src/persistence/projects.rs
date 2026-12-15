//! Project repository.

use crate::error::AppResult;
use copilops_protocol::{Project, ProjectStatus};
use rusqlite::{Connection, OptionalExtension, Row, params};

const COLUMNS: &str =
    "id, name, description, repository_path, default_branch, status, created_at, updated_at";
const SELECT_COLUMNS: &str = "id, name, description, repository_path, default_branch, status, created_at, updated_at, pinned_at";

fn status_to_str(s: ProjectStatus) -> &'static str {
    match s {
        ProjectStatus::Active => "active",
        ProjectStatus::Archived => "archived",
    }
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Project> {
    let status: String = r.get(5)?;
    Ok(Project {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        repository_path: r.get(3)?,
        default_branch: r.get(4)?,
        status: if status == "archived" {
            ProjectStatus::Archived
        } else {
            ProjectStatus::Active
        },
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
        pinned: r.get::<_, Option<String>>(8)?.is_some(),
    })
}

/// Active projects, oldest first.
pub fn list(conn: &Connection) -> AppResult<Vec<Project>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_COLUMNS} FROM project WHERE status = 'active' ORDER BY created_at, id"
    ))?;
    let projects = stmt
        .query_map([], from_row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(projects)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Option<Project>> {
    Ok(conn
        .query_row(
            &format!("SELECT {SELECT_COLUMNS} FROM project WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?)
}

/// Case-insensitive lookup, matching Windows path semantics.
pub fn find_by_path(conn: &Connection, repository_path: &str) -> AppResult<Option<Project>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {SELECT_COLUMNS} FROM project WHERE repository_path = ?1 COLLATE NOCASE"
            ),
            [repository_path],
            from_row,
        )
        .optional()?)
}

pub fn insert(conn: &Connection, p: &Project) -> AppResult<()> {
    conn.execute(
        &format!("INSERT INTO project ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
        params![
            p.id,
            p.name,
            p.description,
            p.repository_path,
            p.default_branch,
            status_to_str(p.status),
            p.created_at,
            p.updated_at
        ],
    )?;
    Ok(())
}

/// Pins (`pinned_at` set) or unpins a project and bumps `updated_at`.
pub fn set_pinned(conn: &Connection, id: &str, pinned: bool, now: &str) -> AppResult<()> {
    let pinned_at = pinned.then_some(now);
    conn.execute(
        "UPDATE project SET pinned_at = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, pinned_at, now],
    )?;
    Ok(())
}

pub fn count_active(conn: &Connection) -> AppResult<u64> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM project WHERE status = 'active'",
        [],
        |r| r.get(0),
    )?;
    Ok(u64::try_from(count).unwrap_or(0))
}
