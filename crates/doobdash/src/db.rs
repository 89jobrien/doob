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
//! `SurrealKvAdapter` blocks the UI thread on a `block_on` while the
//! DB loads; acceptable for a lazy one-shot load behind the DB tab,
//! but this must not be called from the render loop.

use anyhow::Result;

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

/// Port: anything that can supply a list of todos.
#[allow(dead_code)]
pub trait TodoStore: Send + Sync {
    fn list_todos(&self) -> Result<Vec<DbTodo>>;
}

// ---------------------------------------------------------------------------
// SurrealKV adapter
// ---------------------------------------------------------------------------

#[allow(dead_code)]
pub struct SurrealKvAdapter {
    db_path: std::path::PathBuf,
}

impl SurrealKvAdapter {
    /// Use default path: ~/.ctx/doob/db/
    #[allow(dead_code)]
    pub fn default_path() -> Result<Self> {
        let home = dirs_next::home_dir()
            .ok_or_else(|| anyhow::anyhow!("cannot determine home directory"))?;
        Ok(SurrealKvAdapter {
            db_path: home.join(".ctx/doob/db"),
        })
    }
}

impl TodoStore for SurrealKvAdapter {
    fn list_todos(&self) -> Result<Vec<DbTodo>> {
        // SurrealDB requires a tokio runtime — use block_in_place since doobdash
        // runs inside a tokio::main context.
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current()
                .block_on(async { list_todos_async(&self.db_path).await })
        })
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

// ---------------------------------------------------------------------------
// In-memory test double
// ---------------------------------------------------------------------------

#[cfg(test)]
pub struct InMemoryStore {
    pub todos: Vec<DbTodo>,
}

#[cfg(test)]
impl TodoStore for InMemoryStore {
    fn list_todos(&self) -> Result<Vec<DbTodo>> {
        Ok(self.todos.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_in_memory_store_returns_todos() {
        let store = InMemoryStore {
            todos: vec![DbTodo {
                id: "todo:abc".into(),
                title: "Write tests".into(),
                status: "open".into(),
                project: "doob".into(),
                priority: "P1".into(),
                notes: vec![],
            }],
        };
        let result = store.list_todos().unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].title, "Write tests");
    }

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
