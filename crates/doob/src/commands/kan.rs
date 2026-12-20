//! `doob kan` / `doob watch`: render todos as a status board.
//!
//! Status filters are validated, not best-effort: the previous
//! `filter_map(parse_status)` silently dropped unknown values, so a
//! typo'd `--status done` rendered an *empty* board that looked like
//! "no todos" instead of "bad filter". [`parse_statuses`] now errors,
//! naming the bad value and the valid ones.

use crate::error::DoobError;
use crate::models::{Todo, TodoStatus};
use crate::ports::TodoRepository;
use anyhow::Result;

/// Valid `--status` values, in display order.
const VALID_STATUSES: &[&str] = &["pending", "in_progress", "completed", "cancelled"];

pub async fn execute(
    repo: &dyn TodoRepository,
    project: Option<String>,
    status_filter: Option<Vec<TodoStatus>>,
) -> Result<(Vec<Todo>, Option<Vec<TodoStatus>>)> {
    let todos = repo.list_all_todos(project.as_deref()).await?;
    Ok((todos, status_filter))
}

/// Parse a single status string (case-insensitive, `-`/`_` and
/// spacing variants accepted: `in-progress` == `in_progress`).
fn parse_status(s: &str) -> Option<TodoStatus> {
    let normalized = s.trim().to_lowercase().replace(['-', ' '], "_");
    match normalized.as_str() {
        "pending" => Some(TodoStatus::Pending),
        "in_progress" | "inprogress" => Some(TodoStatus::InProgress),
        "completed" => Some(TodoStatus::Completed),
        "cancelled" => Some(TodoStatus::Cancelled),
        _ => None,
    }
}

/// Parse every `--status` value or fail, naming invalid values.
/// Returns `None` for an empty input (no filter requested).
pub fn parse_statuses(values: &[String]) -> Result<Option<Vec<TodoStatus>>> {
    if values.is_empty() {
        return Ok(None);
    }
    let mut parsed = Vec::with_capacity(values.len());
    let mut invalid = Vec::new();
    for v in values {
        match parse_status(v) {
            Some(s) => parsed.push(s),
            None => invalid.push(v.as_str()),
        }
    }
    if !invalid.is_empty() {
        return Err(DoobError::InvalidInput {
            message: format!(
                "invalid --status value(s): {} — must be one of: {}",
                invalid.join(", "),
                VALID_STATUSES.join(", ")
            ),
        }
        .into());
    }
    Ok(Some(parsed))
}
