use crate::error::DoobError;
use crate::gh_sync::{self, SyncPlan};
use crate::models::TodoStatus;
use crate::ports::TodoRepository;
use anyhow::Result;
use colored::Colorize;
use std::collections::BTreeMap;

pub struct GhSyncOptions {
    pub uuid: Option<String>,
    pub dry_run: bool,
    pub force: bool,
    pub action: Option<String>,
    pub json: bool,
}

// qual:allow(iosp) reason: "command handler — orchestrates sync logic with I/O"
pub async fn execute(repo: &dyn TodoRepository, opts: GhSyncOptions) -> Result<()> {
    let mut plans: Vec<SyncPlan> = Vec::new();

    if let Some(uuid) = opts.uuid {
        // Single-todo sync by UUID
        if !uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
            return Err(DoobError::InvalidInput {
                message: format!("gh-sync: invalid UUID format: {uuid}"),
            }
            .into());
        }
        let todo = match repo.get_todo_by_uuid(&uuid).await? {
            Some(t) => t,
            None => {
                return Err(DoobError::TodoNotFound { id: uuid }.into());
            }
        };
        let action = match todo.status {
            TodoStatus::Completed => "complete",
            TodoStatus::Cancelled => "remove",
            _ => "add",
        };
        if let Some(plan) = gh_sync::sync_todo(&todo, action, opts.dry_run)? {
            plans.push(plan);
        }
    } else {
        // Bulk sync -- query status based on action hint
        let cfg = match crate::gh_sync::config::load()? {
            Some(c) => c,
            None => {
                return Err(DoobError::InvalidInput {
                    message: "gh-sync: no config at ~/.config/doob/gh-sync.toml — create it with:\n[github]\nowner = \"<you>\""
                        .to_string(),
                }
                .into());
            }
        };

        let action_hint = opts.action.as_deref().unwrap_or("add");

        let status_filter = match action_hint {
            "complete" => "completed",
            "remove" => "cancelled",
            _ => "pending",
        };

        let todos = repo.list_todos(Some(status_filter), None, None).await?;

        let state = crate::gh_sync::state::load()?;

        for todo in todos {
            let project = match &todo.project {
                Some(p) => p.clone(),
                None => continue,
            };
            if crate::gh_sync::mapper::resolve(&project, &cfg).is_none() {
                continue;
            }
            match action_hint {
                "add" => {
                    if !opts.force && crate::gh_sync::state::has_issue(&state, &todo.uuid) {
                        continue;
                    }
                }
                _ => {
                    if !crate::gh_sync::state::has_issue(&state, &todo.uuid) {
                        continue;
                    }
                }
            }
            if let Some(plan) = gh_sync::sync_todo(&todo, action_hint, opts.dry_run)? {
                plans.push(plan);
            }
        }
    }

    render(&plans, opts.dry_run, opts.json)?;
    Ok(())
}

const TITLE_MAX_WIDTH: usize = 72;

// qual:allow(iosp) reason: "CLI render function — output formatting with conditionals"
fn render(plans: &[SyncPlan], dry_run: bool, json: bool) -> Result<()> {
    if json {
        // Propagate serialization failures instead of printing an
        // empty line under `--json` (which agents would parse as
        // "nothing synced" rather than an error).
        println!("{}", serde_json::to_string_pretty(plans)?);
        return Ok(());
    }

    if plans.is_empty() {
        println!("{}", "Nothing to sync.".dimmed());
        return Ok(());
    }

    // Group by repo (BTreeMap for stable sort order)
    let mut by_repo: BTreeMap<&str, Vec<&SyncPlan>> = BTreeMap::new();
    for plan in plans {
        by_repo.entry(&plan.repo).or_default().push(plan);
    }

    let header = if dry_run {
        format!("Dry run -- {} issue(s) would be affected", plans.len())
    } else {
        format!("{} issue(s) synced", plans.len())
    };
    println!("\n{}\n", header.bold());

    for (repo, items) in &by_repo {
        println!(
            "  {} ({})",
            repo.cyan().bold(),
            items.len().to_string().dimmed()
        );
        for plan in items {
            let (symbol, title_colored) = match plan.action.as_str() {
                "create" => (
                    "+".green().bold(),
                    truncate(&plan.title, TITLE_MAX_WIDTH).green(),
                ),
                "close" => (
                    "-".yellow().bold(),
                    truncate(&plan.title, TITLE_MAX_WIDTH).yellow(),
                ),
                "tombstone" => (
                    "~".dimmed(),
                    truncate(&plan.title, TITLE_MAX_WIDTH).dimmed(),
                ),
                _ => (
                    "+".normal(),
                    truncate(&plan.title, TITLE_MAX_WIDTH).normal(),
                ),
            };
            let issue_str = match plan.issue_number {
                Some(n) => format!(" #{}", n).dimmed().to_string(),
                None => String::new(),
            };
            println!("    {} {}{}", symbol, title_colored, issue_str);
        }
        println!();
    }

    if dry_run {
        println!("{}", "Run with --execute to apply.".dimmed());
    }
    Ok(())
}

fn truncate(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    }
}
