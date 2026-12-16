pub mod config;
pub mod github;
pub mod mapper;
pub mod state;

use anyhow::Result;
use doob_core::error::DoobError;
use doob_core::models::Todo;
use serde::Serialize;

/// A planned or completed sync action — returned by sync_todo for rendering.
#[derive(Debug, Serialize)]
pub struct SyncPlan {
    pub repo: String,
    pub action: String,
    pub title: String,
    pub uuid: String,
    /// Set after execution; None in dry-run.
    pub issue_number: Option<u64>,
}

/// Build the GitHub issue body for a todo.
pub fn issue_body(todo: &Todo) -> String {
    format!(
        "{}\n\n---\n_Synced from doob — uuid: {}_",
        todo.content, todo.uuid
    )
}

/// Sync a single todo to GitHub. Idempotent — skips if already in state.
/// `action` is "add", "complete", or "remove".
/// Returns `Some(SyncPlan)` if an action was taken or planned, `None` if skipped.
pub fn sync_todo(todo: &Todo, action: &str, dry_run: bool) -> Result<Option<SyncPlan>> {
    // Validate before touching config/state: an unknown action is a
    // caller bug and must error deterministically (it used to
    // eprintln + Ok(None) *after* loading config, so automation saw
    // exit 0 whether or not a config even existed).
    if !matches!(action, "add" | "complete" | "remove") {
        return Err(DoobError::InvalidInput {
            message: format!(
                "unknown gh-sync action '{action}' (expected add, complete, or remove)"
            ),
        }
        .into());
    }

    let cfg = match config::load()? {
        Some(c) => c,
        None => {
            return Err(DoobError::InvalidInput {
                message: "no gh-sync config at ~/.config/doob/gh-sync.toml — create it with:\n[github]\nowner = \"<you>\""
                    .to_string(),
            }
            .into());
        }
    };

    let project = match &todo.project {
        Some(p) => p.as_str(),
        None => return Ok(None),
    };

    let repo = match mapper::resolve(project, &cfg) {
        Some(r) => r,
        None => return Ok(None),
    };

    let mut state = state::load()?;

    if !dry_run {
        github::check_gh_available()?;
    }

    match action {
        "add" => {
            if state::has_issue(&state, &todo.uuid) {
                return Ok(None);
            }
            if dry_run {
                return Ok(Some(SyncPlan {
                    repo,
                    action: "create".into(),
                    title: todo.content.clone(),
                    uuid: todo.uuid.clone(),
                    issue_number: None,
                }));
            }
            let body = issue_body(todo);
            let issue_number = github::create_issue(&repo, &todo.content, &body)?;
            state::upsert(&mut state, &todo.uuid, &repo, issue_number);
            state::save(&state)?;
            Ok(Some(SyncPlan {
                repo,
                action: "create".into(),
                title: todo.content.clone(),
                uuid: todo.uuid.clone(),
                issue_number: Some(issue_number),
            }))
        }
        "complete" => {
            let entry = match state.get(&todo.uuid) {
                Some(e) => e.clone(),
                None => return Ok(None),
            };
            if !cfg.sync.close_on_complete {
                return Ok(None);
            }
            if dry_run {
                return Ok(Some(SyncPlan {
                    repo: entry.repo,
                    action: "close".into(),
                    title: todo.content.clone(),
                    uuid: todo.uuid.clone(),
                    issue_number: Some(entry.issue_number),
                }));
            }
            github::close_issue(&entry.repo, entry.issue_number)?;
            // The issue is closed; drop the stale state entry so it
            // is not re-closed (and `has_issue` stays truthful) on the
            // next sync. If this save fails the close already
            // happened remotely — the error propagates so the caller
            // knows state may be stale.
            state::remove(&mut state, &todo.uuid);
            state::save(&state)?;
            Ok(Some(SyncPlan {
                repo: entry.repo,
                action: "close".into(),
                title: todo.content.clone(),
                uuid: todo.uuid.clone(),
                issue_number: Some(entry.issue_number),
            }))
        }
        "remove" => {
            let entry = match state.get(&todo.uuid) {
                Some(e) => e.clone(),
                None => return Ok(None),
            };
            if !cfg.sync.tombstone_on_remove {
                return Ok(None);
            }
            if dry_run {
                return Ok(Some(SyncPlan {
                    repo: entry.repo,
                    action: "tombstone".into(),
                    title: todo.content.clone(),
                    uuid: todo.uuid.clone(),
                    issue_number: Some(entry.issue_number),
                }));
            }
            github::add_comment(
                &entry.repo,
                entry.issue_number,
                "This todo was removed from doob without being completed.",
            )?;
            state::remove(&mut state, &todo.uuid);
            state::save(&state)?;
            Ok(Some(SyncPlan {
                repo: entry.repo,
                action: "tombstone".into(),
                title: todo.content.clone(),
                uuid: todo.uuid.clone(),
                issue_number: Some(entry.issue_number),
            }))
        }
        // Unreachable: action is validated at function entry.
        _ => unreachable!("action validated at sync_todo entry"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use doob_core::models::{Todo, TodoStatus};

    fn fake_todo(uuid: &str, content: &str) -> Todo {
        Todo {
            id: None,
            uuid: uuid.to_string(),
            content: content.to_string(),
            status: TodoStatus::Pending,
            priority: 3,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            completed_at: None,
            due_date: None,
            project: Some("dev/minibox".to_string()),
            project_path: None,
            file_path: None,
            tags: vec![],
            metadata: None,
            blocks: vec![],
            blocked_by: vec![],
        }
    }

    #[test]
    fn sync_todo_unknown_action_bails() {
        // Unknown actions used to eprintln + Ok(None) after loading
        // config — hooks/automation saw success. Validation now
        // happens first and errors regardless of local config state.
        let todo = fake_todo("11111111-2222-3333-4444-555555555555", "Task");
        let result = sync_todo(&todo, "bogus", true);
        assert!(
            result.is_err(),
            "unknown action must error, got: {result:?}"
        );
    }

    #[test]
    fn issue_body_contains_content_and_uuid() {
        let todo = fake_todo("test-uuid", "Fix the thing");
        let body = issue_body(&todo);
        assert!(body.contains("Fix the thing"));
        assert!(body.contains("test-uuid"));
    }
}
