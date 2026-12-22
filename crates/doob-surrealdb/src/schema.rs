//! SurrealDB schema initialization.
//!
//! Runs on every connection open. All definitions use
//! `IF NOT EXISTS`, so re-running is idempotent and doubles as a
//! lightweight migration mechanism for additive fields/indexes.
//! `todo`/`note`/`archive` are SCHEMAFULL (typed fields below);
//! `handoff_item` is deliberately SCHEMALESS because its datetime
//! fields are injected as raw `d"…"}` literals during sync (see
//! `commands/handoff/sync.rs`) and typed tables rejected the
//! resulting JSON payloads.

use anyhow::Result;
use surrealdb::Surreal;
use surrealdb::engine::local::Db;

pub async fn initialize(db: &Surreal<Db>) -> Result<()> {
    db.query(
        r#"
        DEFINE TABLE IF NOT EXISTS todo SCHEMAFULL;
        DEFINE FIELD IF NOT EXISTS uuid ON TABLE todo TYPE string;
        DEFINE FIELD IF NOT EXISTS content ON TABLE todo TYPE string;
        DEFINE FIELD IF NOT EXISTS status ON TABLE todo TYPE string
            DEFAULT 'pending';
        DEFINE FIELD IF NOT EXISTS priority ON TABLE todo TYPE int DEFAULT 0;
        DEFINE FIELD IF NOT EXISTS created_at ON TABLE todo TYPE datetime DEFAULT time::now();
        DEFINE FIELD IF NOT EXISTS updated_at ON TABLE todo TYPE datetime DEFAULT time::now();
        DEFINE FIELD IF NOT EXISTS completed_at ON TABLE todo TYPE option<datetime>;
        DEFINE FIELD IF NOT EXISTS due_date ON TABLE todo TYPE option<datetime>;
        DEFINE FIELD IF NOT EXISTS project ON TABLE todo TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS project_path ON TABLE todo TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS file_path ON TABLE todo TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS tags ON TABLE todo TYPE array<string> DEFAULT [];
        DEFINE FIELD IF NOT EXISTS metadata ON TABLE todo TYPE option<object>;
        DEFINE FIELD IF NOT EXISTS blocks ON TABLE todo TYPE array<string> DEFAULT [];
        DEFINE FIELD IF NOT EXISTS blocked_by ON TABLE todo TYPE array<string> DEFAULT [];

        DEFINE INDEX IF NOT EXISTS idx_status ON TABLE todo COLUMNS status;
        DEFINE INDEX IF NOT EXISTS idx_project ON TABLE todo COLUMNS project;

        DEFINE TABLE IF NOT EXISTS note SCHEMAFULL;
        DEFINE FIELD IF NOT EXISTS uuid       ON TABLE note TYPE string;
        DEFINE FIELD IF NOT EXISTS content    ON TABLE note TYPE string;
        DEFINE FIELD IF NOT EXISTS created_at ON TABLE note TYPE datetime DEFAULT time::now();
        DEFINE FIELD IF NOT EXISTS updated_at ON TABLE note TYPE datetime DEFAULT time::now();
        DEFINE FIELD IF NOT EXISTS project    ON TABLE note TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS file_path  ON TABLE note TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS tags       ON TABLE note TYPE array<string> DEFAULT [];
        DEFINE FIELD IF NOT EXISTS metadata   ON TABLE note TYPE option<object>;
        DEFINE INDEX IF NOT EXISTS idx_note_project ON TABLE note COLUMNS project;

        DEFINE TABLE IF NOT EXISTS archive SCHEMAFULL;
        DEFINE FIELD IF NOT EXISTS uuid         ON TABLE archive TYPE string;
        DEFINE FIELD IF NOT EXISTS content      ON TABLE archive TYPE string;
        DEFINE FIELD IF NOT EXISTS status       ON TABLE archive TYPE string;
        DEFINE FIELD IF NOT EXISTS priority     ON TABLE archive TYPE int DEFAULT 0;
        DEFINE FIELD IF NOT EXISTS created_at   ON TABLE archive TYPE datetime;
        DEFINE FIELD IF NOT EXISTS updated_at   ON TABLE archive TYPE datetime;
        DEFINE FIELD IF NOT EXISTS completed_at ON TABLE archive TYPE option<datetime>;
        DEFINE FIELD IF NOT EXISTS due_date     ON TABLE archive TYPE option<datetime>;
        DEFINE FIELD IF NOT EXISTS project      ON TABLE archive TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS project_path ON TABLE archive TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS file_path    ON TABLE archive TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS tags         ON TABLE archive TYPE array<string> DEFAULT [];
        DEFINE FIELD IF NOT EXISTS blocks       ON TABLE archive TYPE array<string> DEFAULT [];
        DEFINE FIELD IF NOT EXISTS blocked_by   ON TABLE archive TYPE array<string> DEFAULT [];
        DEFINE FIELD IF NOT EXISTS archived_at  ON TABLE archive TYPE datetime DEFAULT time::now();
        DEFINE INDEX IF NOT EXISTS idx_archive_project ON TABLE archive COLUMNS project;

        DEFINE TABLE IF NOT EXISTS handoff_item SCHEMALESS;
        DEFINE INDEX IF NOT EXISTS idx_handoff_project ON TABLE handoff_item COLUMNS project;
        DEFINE INDEX IF NOT EXISTS idx_handoff_id      ON TABLE handoff_item COLUMNS handoff_id UNIQUE;
    "#,
    )
    .await?
    // Without `check()`, a failing DEFINE statement would be silently
    // dropped and surface later as inexplicable missing-table errors.
    .check()?;

    Ok(())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::initialize;

    /// Guard test: schema initialization must apply cleanly against an
    /// empty in-memory database. (Statement-level failures of the
    /// DEFINE batch are covered by the `.check()?` call in
    /// `initialize` itself — a silent no-op schema would surface here
    /// as a missing-table error on the SELECT.)
    #[tokio::test]
    async fn initialize__applies_schema() {
        let db = surrealdb::Surreal::new::<surrealdb::engine::local::Mem>(())
            .await
            .expect("mem db");
        db.use_ns("doob").use_db("doob").await.expect("use db");
        initialize(&db).await.expect("schema initializes");
        let mut res = db
            .query("SELECT * FROM todo")
            .await
            .expect("todo table exists after init");
        let rows: Vec<serde_json::Value> =
            crate::take_json(&mut res, 0).expect("empty table reads");
        assert!(rows.is_empty());
    }

    /// Regression guard for the 3.x migration: the JSON bridge must
    /// produce natural JSON (plain strings/objects), not Value's
    /// tagged-enum serialization.
    #[tokio::test]
    async fn take_json__decodes_natural_json() {
        let db = surrealdb::Surreal::new::<surrealdb::engine::local::Mem>(())
            .await
            .expect("mem db");
        db.use_ns("doob").use_db("doob").await.expect("use db");
        initialize(&db).await.expect("schema initializes");
        let mut res = db
            .query("CREATE todo SET uuid = 'u1', content = 'c'")
            .await
            .expect("create runs");
        let rows: Vec<serde_json::Value> = crate::take_json(&mut res, 0).expect("rows decode");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["uuid"], "u1");
        assert_eq!(rows[0]["content"], "c");
        assert_eq!(rows[0]["status"], "pending");
        assert!(
            rows[0]["id"]
                .as_str()
                .is_some_and(|s| s.starts_with("todo:")),
            "record id must decode to a plain table:key string, got {:?}",
            rows[0]["id"]
        );
        assert!(rows[0]["created_at"].is_string());
    }
}
