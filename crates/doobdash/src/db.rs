//! DB-tab data source: todos read straight from the SurrealKV store.
//!
//! MUST stay in sync with the `doob` binary's storage: same default
//! path (`~/.ctx/doob/db`), same namespace/db (`doob`/`doob`), same
//! `todo` table shape. The previous version of this module selected
//! db `main` (which `doob` never writes) and parsed an invented
//! schema (`title`/`open`/`"P1"`/`notes`), so the DB tab was empty
//! or garbage. Rows are now deserialized through the canonical
//! `doob_core::models::Todo` — one schema definition, in the domain
//! crate, shared by every reader.
//!
//! Loading happens on a dedicated background thread (its own
//! current-thread tokio runtime) and the result arrives over a
//! channel: the TUI event loop polls `try_recv` and never blocks on
//! the database. The old adapter used `block_in_place` +
//! `Handle::current().block_on(..)` from inside the render loop,
//! which froze the UI for the whole query.

use anyhow::Result;
use std::sync::mpsc::Receiver;

/// A load finished (or failed): the channel payload.
pub type LoadResult = Result<Vec<DbTodo>>;

/// Domain type — doobdash's view of a todo from the DB.
/// Deliberately separate from doob's internal Todo model.
#[derive(Debug, Clone)]
pub struct DbTodo {
    #[allow(dead_code)]
    pub id: String,
    pub title: String,
    pub status: String,
    pub project: String,
    #[allow(dead_code)]
    pub priority: String,
    #[allow(dead_code)]
    pub notes: Vec<String>,
}

// ---------------------------------------------------------------------------
// SurrealKV adapter
// ---------------------------------------------------------------------------

pub struct SurrealKvAdapter {
    db_path: std::path::PathBuf,
}

impl SurrealKvAdapter {
    /// Use default path: ~/.ctx/doob/db/
    pub fn default_path() -> Result<Self> {
        let home = dirs_next::home_dir()
            .ok_or_else(|| anyhow::anyhow!("cannot determine home directory"))?;
        Ok(SurrealKvAdapter {
            db_path: home.join(".ctx/doob/db"),
        })
    }

    /// Start loading todos on a background thread and return the
    /// receiver. The caller polls `try_recv` from its event loop and
    /// hands the payload to `App::accept_db_result`.
    pub fn spawn_load(&self) -> Receiver<LoadResult> {
        let db_path = self.db_path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // The thread owns its runtime: SurrealKV is async and
            // must not borrow the UI's runtime, and blocking a
            // worker thread is exactly what froze the TUI before.
            let result = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt.block_on(list_todos_async(&db_path)),
                Err(e) => Err(e.into()),
            };
            // Receiver dropped (app quit) is fine: nobody to tell.
            let _ = tx.send(result);
        });
        rx
    }
}

#[allow(dead_code)]
async fn list_todos_async(db_path: &std::path::Path) -> Result<Vec<DbTodo>> {
    use surrealdb::Surreal;
    use surrealdb::engine::local::SurrealKv;

    let db = Surreal::new::<SurrealKv>(db_path).await?;
    // Must match the doob binary's selection in
    // doob-surrealdb/src/db.rs (`use_ns("doob").use_db("doob")`) —
    // "main" here previously pointed at an always-empty database.
    db.use_ns("doob").use_db("doob").await?;

    // Parameterized queries silently no-op in SurrealDB 2.x (issue #6271).
    // Always use raw SQL strings.
    let mut res = db.query("SELECT * FROM todo").await?;
    let rows: Vec<serde_json::Value> = res.take(0)?;

    let todos = rows.into_iter().filter_map(parse_todo).collect();

    Ok(todos)
}

/// Extract a displayable record id from a row's `id` value, which
/// arrives as a plain string (`"todo:abc"`) or as a Thing-shaped
/// object (`{"tb": "todo", "id": "abc"}`) depending on how the row
/// was serialized out of SurrealDB.
fn record_id_string(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Object(map) => {
            let tb = map.get("tb")?.as_str()?;
            let id = map.get("id")?;
            let id_str = match id {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Number(n) => n.to_string(),
                other => other.to_string(),
            };
            Some(format!("{tb}:{id_str}"))
        }
        _ => None,
    }
}

#[allow(dead_code)]
fn parse_todo(mut v: serde_json::Value) -> Option<DbTodo> {
    // Deserialize through the canonical domain model so this reader
    // can never drift from the writer's schema again. The `id` field
    // is peeled off first because its JSON encoding varies (string
    // vs Thing object) while `Todo::id` expects the native form.
    let id = v.get("id").and_then(record_id_string);
    if let Some(obj) = v.as_object_mut() {
        obj.remove("id");
    }
    let t: doob_core::models::Todo = serde_json::from_value(v).ok()?;

    Some(DbTodo {
        id: id.unwrap_or_else(|| format!("todo:{}", t.uuid)),
        title: t.content,
        status: t.status.as_str().to_string(),
        project: t.project.unwrap_or_default(),
        priority: t.priority.to_string(),
        notes: t.tags,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_todo_missing_id_returns_none() {
        let v = serde_json::json!({ "title": "No ID todo" });
        assert!(parse_todo(v).is_none());
    }

    #[test]
    fn test_parse_todo_real_schema() {
        // The actual `todo` table shape (see doob-surrealdb schema.rs):
        // content (not title), snake_case status, numeric priority,
        // tags (not notes). The old parser invented title/P0/open/notes
        // fields that never exist in DB rows.
        let v = serde_json::json!({
            "id": "todo:abc123",
            "uuid": "u1",
            "content": "Ship feature",
            "status": "completed",
            "priority": 0,
            "created_at": "2026-01-01T00:00:00Z",
            "updated_at": "2026-01-01T00:00:00Z",
            "completed_at": null,
            "due_date": null,
            "project": "doob",
            "tags": ["First note", "Second note"]
        });
        let t = parse_todo(v).expect("real schema row must parse");
        assert_eq!(t.id, "todo:abc123");
        assert_eq!(t.title, "Ship feature");
        assert_eq!(t.status, "completed");
        assert_eq!(t.priority, "0");
        assert_eq!(t.project, "doob");
        assert_eq!(
            t.notes,
            vec!["First note".to_string(), "Second note".to_string()]
        );
    }
}
