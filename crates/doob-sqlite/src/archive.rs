//! SQLite `ArchiveRepository` adapter.
//!
//! Archiving is a *move*: insert into `archive`, delete from `todo`,
//! in one transaction so a crash cannot duplicate or lose a row.
//! Datetime comparisons happen in SQL via `datetime(...)` because
//! stored timestamps mix formats (`+00:00` offsets from
//! `to_rfc3339()`, `Z` suffixes, space separators from SQLite
//! defaults) that do not compare chronologically as plain strings.

use anyhow::Result;
use async_trait::async_trait;
use rusqlite::params;

use doob_core::error::DoobError;
use doob_core::models::todo::TodoStatus;
use doob_core::models::{ArchivedTodo, Todo};
use doob_core::ports::ArchiveRepository;

use crate::db::SqliteConnection;
use crate::row::{parse_json, parse_opt_rfc3339, parse_rfc3339};

/// Column list shared by every `todo` read in this module (must match
/// `row_to_todo` in `todo.rs`).
const TODO_COLS: &str = "id, uuid, content, status, priority, created_at, updated_at,
     completed_at, due_date, project, project_path, file_path,
     tags, metadata, blocks, blocked_by";

pub struct ArchiveRepositoryImpl {
    db: SqliteConnection,
}

impl ArchiveRepositoryImpl {
    pub fn new(db: SqliteConnection) -> Self {
        Self { db }
    }
}

fn row_to_archived(row: &rusqlite::Row<'_>) -> rusqlite::Result<ArchivedTodo> {
    let id_val: Option<i64> = row.get("id")?;
    let tags_json: String = row.get("tags")?;
    let blocks_json: String = row.get("blocks")?;
    let blocked_by_json: String = row.get("blocked_by")?;
    let created_at: String = row.get("created_at")?;
    let updated_at: String = row.get("updated_at")?;
    let completed_at: Option<String> = row.get("completed_at")?;
    let due_date: Option<String> = row.get("due_date")?;
    let archived_at: String = row.get("archived_at")?;

    Ok(ArchivedTodo {
        id: id_val.map(|v| format!("archive:{v}")),
        uuid: row.get("uuid")?,
        content: row.get("content")?,
        status: row.get("status")?,
        priority: row.get("priority")?,
        created_at: parse_rfc3339(&created_at)?,
        updated_at: parse_rfc3339(&updated_at)?,
        completed_at: parse_opt_rfc3339(completed_at)?,
        due_date: parse_opt_rfc3339(due_date)?,
        project: row.get("project")?,
        project_path: row.get("project_path")?,
        file_path: row.get("file_path")?,
        tags: parse_json(&tags_json)?,
        archived_at: parse_rfc3339(&archived_at)?,
        blocks: parse_json(&blocks_json)?,
        blocked_by: parse_json(&blocked_by_json)?,
    })
}

#[async_trait]
impl ArchiveRepository for ArchiveRepositoryImpl {
    async fn find_archive_candidates(
        &self,
        cutoff_iso: &str,
        project: Option<&str>,
    ) -> Result<Vec<Todo>> {
        self.db.with_conn(|conn| {
            let mut sql = format!(
                "SELECT {TODO_COLS} FROM todo
                 WHERE status IN ('completed', 'cancelled')
                   AND datetime(updated_at) < datetime(?1)"
            );
            let mut values: Vec<Box<dyn rusqlite::types::ToSql>> =
                vec![Box::new(cutoff_iso.to_string())];
            if let Some(p) = project {
                sql.push_str(" AND project = ?2");
                values.push(Box::new(p.to_string()));
            }
            sql.push_str(" ORDER BY updated_at ASC");

            let mut stmt = conn.prepare(&sql)?;
            let refs: Vec<&dyn rusqlite::types::ToSql> =
                values.iter().map(|v| v.as_ref()).collect();
            let rows = stmt
                .query_map(refs.as_slice(), super::todo::row_to_todo)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
    }

    async fn archive_todo(&self, todo: &Todo) -> Result<()> {
        // Only completed/cancelled todos are archivable; anything
        // else is a caller bug, not a silent no-op (the SurrealDB
        // adapter returns Ok here, but silent is exactly what this
        // crate is moving away from).
        if !matches!(todo.status, TodoStatus::Completed | TodoStatus::Cancelled) {
            return Err(DoobError::InvalidInput {
                message: format!(
                    "only completed/cancelled todos can be archived (status: {})",
                    todo.status.as_str()
                ),
            }
            .into());
        }
        let record_id = todo.id.clone().ok_or_else(|| DoobError::InvalidInput {
            message: "cannot archive a todo without a record id".to_string(),
        })?;
        let numeric_id = record_id
            .strip_prefix("todo:")
            .unwrap_or(&record_id)
            .parse::<i64>()
            .map_err(|_| DoobError::InvalidInput {
                message: format!("invalid record id: {record_id}"),
            })?;

        self.db.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute(
                "INSERT INTO archive
                    (uuid, content, status, priority, created_at, updated_at,
                     completed_at, due_date, project, project_path, file_path,
                     tags, blocks, blocked_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                params![
                    todo.uuid,
                    todo.content,
                    todo.status.as_str(),
                    todo.priority,
                    todo.created_at.to_rfc3339(),
                    todo.updated_at.to_rfc3339(),
                    todo.completed_at.map(|d| d.to_rfc3339()),
                    todo.due_date.map(|d| d.to_rfc3339()),
                    todo.project,
                    todo.project_path,
                    todo.file_path,
                    serde_json::to_string(&todo.tags)?,
                    serde_json::to_string(&todo.blocks)?,
                    serde_json::to_string(&todo.blocked_by)?,
                ],
            )?;
            let deleted = tx.execute("DELETE FROM todo WHERE id = ?1", params![numeric_id])?;
            if deleted == 0 {
                return Err(DoobError::TodoNotFound { id: record_id }.into());
            }
            tx.commit()?;
            Ok(())
        })
    }

    async fn list_archived(
        &self,
        project: Option<&str>,
        limit: Option<usize>,
    ) -> Result<Vec<ArchivedTodo>> {
        self.db.with_conn(|conn| {
            let mut sql = String::from(
                "SELECT id, uuid, content, status, priority, created_at, updated_at,
                        completed_at, due_date, project, project_path, file_path,
                        tags, blocks, blocked_by, archived_at
                 FROM archive",
            );
            if project.is_some() {
                sql.push_str(" WHERE project = ?1");
            }
            sql.push_str(" ORDER BY archived_at DESC");
            if let Some(l) = limit {
                sql.push_str(&format!(" LIMIT {l}"));
            }

            let mut stmt = conn.prepare(&sql)?;
            let rows = if let Some(p) = project {
                stmt.query_map(params![p], row_to_archived)?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            } else {
                stmt.query_map([], row_to_archived)?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            };
            Ok(rows)
        })
    }
}
