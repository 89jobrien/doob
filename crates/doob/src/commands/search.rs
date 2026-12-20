//! `doob search`: full-text search across todos and notes.
//!
//! `search_type` is validated against an allowlist rather than treated
//! as free text: the old `search_type != "note"` / `!= "todo"` checks
//! made every typo (`"todos"`, `"ALL"`, `""`) silently mean "search
//! everything", so an agent filtering for one type could not tell it
//! had been ignored. Matching is case-insensitive.

use crate::error::DoobError;
use crate::models::{Note, Todo};
use crate::ports::TodoRepository;
use anyhow::Result;

/// Valid `--type` values (lowercase).
const SEARCH_TYPES: &[&str] = &["all", "todo", "note"];

#[derive(Debug)]
pub struct SearchResults {
    pub todos: Vec<Todo>,
    pub notes: Vec<Note>,
    pub query: String,
}

pub async fn execute(
    repo: &dyn TodoRepository,
    query: String,
    search_type: String,
    project: Option<String>,
) -> Result<SearchResults> {
    let search_type = search_type.trim().to_lowercase();
    if !SEARCH_TYPES.contains(&search_type.as_str()) {
        return Err(DoobError::InvalidInput {
            message: format!(
                "invalid --type {search_type:?} — must be one of: {}",
                SEARCH_TYPES.join(", ")
            ),
        }
        .into());
    }

    let todos = if search_type != "note" {
        repo.search_todos(&query, project.as_deref()).await?
    } else {
        vec![]
    };

    let notes = if search_type != "todo" {
        repo.search_notes(&query, project.as_deref()).await?
    } else {
        vec![]
    };

    Ok(SearchResults {
        todos,
        notes,
        query,
    })
}
