//! Status cache: `~/.cache/doob/status.json`, rewritten after every
//! mutation.
//!
//! Downstream consumers (Starship, Nu hooks) read this file to
//! display overdue counts without shelling out to doob, so writes
//! must be atomic (temp sibling + rename, same pattern as gh-sync
//! state): a reader must never observe a half-written JSON document.
//! Writes are always best-effort — a failure must never fail the
//! CLI command that triggered the refresh.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use chrono::Utc;
use serde::Serialize;

use crate::models::{Todo, TodoStatus};
use crate::ports::TodoRepository;

#[derive(Serialize)]
pub struct StatusCache {
    pub updated_at: String,
    pub pending_total: usize,
    pub overdue_total: usize,
    pub overdue_by_repo: HashMap<String, usize>,
}

pub fn cache_path() -> PathBuf {
    // Fall back to the platform temp dir (not a hardcoded "/tmp"
    // sibling of $HOME) when HOME is unset.
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    home.join(".cache/doob/status.json")
}

/// Write the cache to `path` atomically: serialize to a `.json.tmp`
/// sibling, then rename over the destination. Readers (prompt
/// hooks) either see the whole old file or the whole new one.
pub fn write_status_cache_to(path: &Path, cache: &StatusCache) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(cache)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &json)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn write_status_cache(cache: &StatusCache) -> Result<()> {
    write_status_cache_to(&cache_path(), cache)
}

pub async fn build_status_cache(repo: &dyn TodoRepository) -> Result<StatusCache> {
    let todos: Vec<Todo> = repo.list_active_todos().await?;

    let now = Utc::now();
    let mut pending_total = 0usize;
    let mut overdue_total = 0usize;
    let mut overdue_by_repo: HashMap<String, usize> = HashMap::new();

    for todo in &todos {
        if matches!(todo.status, TodoStatus::Pending | TodoStatus::InProgress) {
            pending_total += 1;
            if let Some(due) = todo.due_date {
                if due < now {
                    overdue_total += 1;
                    if let Some(ref repo_name) = todo.project {
                        *overdue_by_repo.entry(repo_name.clone()).or_insert(0) += 1;
                    }
                }
            }
        }
    }

    Ok(StatusCache {
        updated_at: now.to_rfc3339(),
        pending_total,
        overdue_total,
        overdue_by_repo,
    })
}

/// Rebuild and write the cache. Best-effort -- logs to stderr on failure.
pub async fn refresh(repo: &dyn TodoRepository) {
    match build_status_cache(repo).await {
        Ok(cache) => {
            if let Err(e) = write_status_cache(&cache) {
                eprintln!("[doob cache] write failed: {e}");
            }
        }
        Err(e) => eprintln!("[doob cache] build failed: {e}"),
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn write_status_cache__writes_atomically_and_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("status.json");
        write_status_cache_to(
            &path,
            &StatusCache {
                updated_at: "t".into(),
                pending_total: 1,
                overdue_total: 0,
                overdue_by_repo: Default::default(),
            },
        )
        .unwrap();
        let v: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["pending_total"], 1);
        assert!(
            !path.with_extension("json.tmp").exists(),
            "temp file must be renamed away, not left behind"
        );
    }
}
