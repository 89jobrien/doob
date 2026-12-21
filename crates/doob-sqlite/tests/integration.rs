#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use doob_core::models::handoff::HandoffState;
use doob_core::ports::{HandoffRepository, HandoffSessionRepository, NewTodo, TodoRepository};
use doob_sqlite::{
    HandoffRepositoryImpl, HandoffSessionRepositoryImpl, TodoRepositoryImpl, create_connection,
};
use tempfile::tempdir;

fn test_conn() -> doob_sqlite::SqliteConnection {
    let tmp = tempdir().expect("tempdir");
    let db_path = tmp.keep().join("test.db");
    create_connection(Some(db_path.to_str().unwrap())).expect("create_connection")
}

#[tokio::test]
async fn todo_crud_round_trip() {
    let conn = test_conn();
    let repo = TodoRepositoryImpl::new(conn);

    // Create
    let todos = repo
        .create_todos(vec![NewTodo {
            uuid: "11111111-2222-3333-4444-555555555555".into(),
            content: "Test todo".into(),
            priority: 3,
            project: Some("test-project".into()),
            file_path: None,
            tags: vec!["tag1".into()],
        }])
        .await
        .expect("create");
    assert_eq!(todos.len(), 1);
    assert_eq!(todos[0].uuid, "11111111-2222-3333-4444-555555555555");
    assert_eq!(todos[0].content, "Test todo");
    assert_eq!(todos[0].priority, 3);

    let record_id = todos[0].id.as_ref().unwrap().clone();

    // Read
    let fetched = repo.get_todo(&record_id).await.expect("get");
    assert!(fetched.is_some());
    assert_eq!(fetched.unwrap().content, "Test todo");

    // List
    let all = repo.list_todos(None, None, None).await.expect("list");
    assert_eq!(all.len(), 1);

    // Complete
    repo.complete_todo(&record_id).await.expect("complete");
    let completed = repo.get_todo(&record_id).await.expect("get").unwrap();
    assert_eq!(
        completed.status,
        doob_core::models::todo::TodoStatus::Completed
    );

    // Undo
    repo.undo_todo(&record_id).await.expect("undo");
    let undone = repo.get_todo(&record_id).await.expect("get").unwrap();
    assert_eq!(undone.status, doob_core::models::todo::TodoStatus::Pending);

    // Delete
    repo.delete_todo(&record_id).await.expect("delete");
    let gone = repo.get_todo(&record_id).await.expect("get");
    assert!(gone.is_none());
}

#[tokio::test]
async fn handoff_status_update() {
    let conn = test_conn();
    let repo = HandoffRepositoryImpl::new(conn.clone());

    // Insert a handoff item directly via SQL
    conn.with_conn(|c| {
        c.execute(
            "INSERT INTO handoff_item (uuid, handoff_id, project, title, priority, status)
             VALUES ('test-uuid', 'hj-1', 'test', 'Test item', 'P1', 'open')",
            [],
        )?;
        Ok(())
    })
    .expect("insert");

    // Verify it exists
    let item = repo
        .get_by_handoff_id("hj-1")
        .await
        .expect("get")
        .expect("should exist");
    assert_eq!(item.status, "open");

    // Update status
    repo.update_handoff_status("hj-1", "blocked")
        .await
        .expect("update");
    let updated = repo
        .get_by_handoff_id("hj-1")
        .await
        .expect("get")
        .expect("should exist");
    assert_eq!(updated.status, "blocked");

    // Complete
    repo.update_handoff_status("hj-1", "done")
        .await
        .expect("done");
    let done = repo
        .get_by_handoff_id("hj-1")
        .await
        .expect("get")
        .expect("should exist");
    assert_eq!(done.status, "done");
    assert!(done.completed_at.is_some());
}

#[tokio::test]
async fn handoff_list_filters() {
    let conn = test_conn();
    let repo = HandoffRepositoryImpl::new(conn.clone());

    conn.with_conn(|c| {
        c.execute_batch(
            "INSERT INTO handoff_item (uuid, handoff_id, project, title, priority, status)
             VALUES ('u1', 'hj-1', 'alpha', 'Item 1', 'P1', 'open');
             INSERT INTO handoff_item (uuid, handoff_id, project, title, priority, status)
             VALUES ('u2', 'hj-2', 'alpha', 'Item 2', 'P2', 'blocked');
             INSERT INTO handoff_item (uuid, handoff_id, project, title, priority, status)
             VALUES ('u3', 'hj-3', 'beta', 'Item 3', 'P1', 'open');",
        )?;
        Ok(())
    })
    .expect("insert");

    let all = repo.list_handoff_items(None, None).await.expect("list all");
    assert_eq!(all.len(), 3);

    let alpha = repo
        .list_handoff_items(Some("alpha"), None)
        .await
        .expect("list alpha");
    assert_eq!(alpha.len(), 2);

    let open = repo
        .list_handoff_items(None, Some("open"))
        .await
        .expect("list open");
    assert_eq!(open.len(), 2);
}

#[tokio::test]
async fn todo_search() {
    let conn = test_conn();
    let repo = TodoRepositoryImpl::new(conn);

    repo.create_todos(vec![
        NewTodo {
            uuid: uuid::Uuid::new_v4().to_string(),
            content: "Fix the build".into(),
            priority: 4,
            project: Some("proj".into()),
            file_path: None,
            tags: vec![],
        },
        NewTodo {
            uuid: uuid::Uuid::new_v4().to_string(),
            content: "Write docs".into(),
            priority: 2,
            project: Some("proj".into()),
            file_path: None,
            tags: vec![],
        },
    ])
    .await
    .expect("create");

    let results = repo.search_todos("build", None).await.expect("search");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].content, "Fix the build");
}

#[tokio::test]
async fn session_log_round_trip() {
    let conn = test_conn();
    let repo = HandoffSessionRepositoryImpl::new(conn);

    repo.log_append("proj", "2026-05-11", "did stuff", &["abc123".into()])
        .await
        .expect("append");
    repo.log_append("proj", "2026-05-12", "more stuff", &[])
        .await
        .expect("append");

    let entries = repo.log_query("proj").await.expect("query");
    assert_eq!(entries.len(), 2);
    // Most recent first
    assert_eq!(entries[0].date.as_deref(), Some("2026-05-12"));
    assert_eq!(entries[1].summary, "did stuff");
    assert_eq!(entries[1].commits.len(), 1);

    // Different project is isolated
    let empty = repo.log_query("other").await.expect("query");
    assert!(empty.is_empty());
}

#[tokio::test]
async fn session_state_save_load() {
    let conn = test_conn();
    let repo = HandoffSessionRepositoryImpl::new(conn);

    let state = HandoffState {
        branch: Some("main".into()),
        build: Some("clean".into()),
        tests: Some("passing".into()),
        notes: Some("all good".into()),
        ..HandoffState::default()
    };

    repo.save_state("proj", &state).await.expect("save");
    let loaded = repo
        .load_state("proj")
        .await
        .expect("load")
        .expect("exists");
    assert_eq!(loaded.branch.as_deref(), Some("main"));
    assert_eq!(loaded.build.as_deref(), Some("clean"));
    assert_eq!(loaded.notes.as_deref(), Some("all good"));

    // Upsert overwrites
    let state2 = HandoffState {
        branch: Some("feat/x".into()),
        build: Some("failing".into()),
        ..HandoffState::default()
    };
    repo.save_state("proj", &state2).await.expect("save");
    let loaded2 = repo
        .load_state("proj")
        .await
        .expect("load")
        .expect("exists");
    assert_eq!(loaded2.branch.as_deref(), Some("feat/x"));
    assert_eq!(loaded2.build.as_deref(), Some("failing"));

    // Missing project returns None
    let missing = repo.load_state("nope").await.expect("load");
    assert!(missing.is_none());
}

#[tokio::test]
async fn archive_round_trip() {
    use doob_core::ports::ArchiveRepository;
    use doob_sqlite::ArchiveRepositoryImpl;

    let conn = test_conn();
    let repo = TodoRepositoryImpl::new(conn.clone());
    let archive = ArchiveRepositoryImpl::new(conn.clone());

    let t = repo
        .create_todos(vec![NewTodo {
            uuid: uuid::Uuid::new_v4().to_string(),
            content: "Archive me".into(),
            priority: 2,
            project: Some("proj".into()),
            file_path: None,
            tags: vec!["tag".into()],
        }])
        .await
        .expect("create");
    let id = t[0].id.clone().expect("id");
    repo.complete_todo(&id).await.expect("complete");

    // Age the row so it falls before the cutoff.
    conn.with_conn(|c| {
        c.execute("UPDATE todo SET updated_at = '2020-01-01T00:00:00Z'", [])?;
        Ok(())
    })
    .expect("age row");

    let cutoff = chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string();
    let candidates = archive
        .find_archive_candidates(&cutoff, None)
        .await
        .expect("find candidates");
    assert_eq!(candidates.len(), 1, "completed + old row is a candidate");

    archive.archive_todo(&candidates[0]).await.expect("archive");

    // Moved, not copied: gone from todo, present in archive.
    assert!(repo.get_todo(&id).await.expect("get").is_none());
    let archived = archive.list_archived(None, None).await.expect("list");
    assert_eq!(archived.len(), 1);
    assert_eq!(archived[0].content, "Archive me");
    assert_eq!(archived[0].status, "completed");
    assert_eq!(archived[0].tags, vec!["tag".to_string()]);
    assert_eq!(archived[0].project.as_deref(), Some("proj"));
}

#[tokio::test]
async fn archive_skips_pending_and_recent_todos() {
    use doob_core::ports::ArchiveRepository;
    use doob_sqlite::ArchiveRepositoryImpl;

    let conn = test_conn();
    let repo = TodoRepositoryImpl::new(conn.clone());
    let archive = ArchiveRepositoryImpl::new(conn);

    repo.create_todos(vec![
        NewTodo {
            uuid: uuid::Uuid::new_v4().to_string(),
            content: "still pending".into(),
            priority: 1,
            project: None,
            file_path: None,
            tags: vec![],
        },
        NewTodo {
            uuid: uuid::Uuid::new_v4().to_string(),
            content: "just completed".into(),
            priority: 1,
            project: None,
            file_path: None,
            tags: vec![],
        },
    ])
    .await
    .expect("create");
    let all = repo.list_todos(None, None, None).await.expect("list");
    repo.complete_todo(all[1].id.as_ref().expect("id"))
        .await
        .expect("complete");

    // Cutoff in the past: the just-completed row is newer than it.
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(1))
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string();
    let candidates = archive
        .find_archive_candidates(&cutoff, None)
        .await
        .expect("find candidates");
    assert!(
        candidates.is_empty(),
        "pending and recent rows must not be candidates"
    );
}

#[tokio::test]
async fn corrupt_status_surfaces_as_error() {
    let conn = test_conn();
    let repo = TodoRepositoryImpl::new(conn.clone());

    repo.create_todos(vec![NewTodo {
        uuid: uuid::Uuid::new_v4().to_string(),
        content: "x".into(),
        priority: 1,
        project: None,
        file_path: None,
        tags: vec![],
    }])
    .await
    .expect("create");

    conn.with_conn(|c| {
        c.execute("UPDATE todo SET status = 'bogus'", [])
            .expect("corrupt the row directly");
        Ok(())
    })
    .expect("with_conn");

    let result = repo.list_todos(None, None, None).await;
    assert!(
        result.is_err(),
        "corrupt rows must error, not be coerced to Pending"
    );
}

#[tokio::test]
async fn corrupt_tags_json_surfaces_as_error() {
    let conn = test_conn();
    let repo = TodoRepositoryImpl::new(conn.clone());

    repo.create_todos(vec![NewTodo {
        uuid: uuid::Uuid::new_v4().to_string(),
        content: "x".into(),
        priority: 1,
        project: None,
        file_path: None,
        tags: vec!["a".into()],
    }])
    .await
    .expect("create");

    conn.with_conn(|c| {
        c.execute("UPDATE todo SET tags = 'not json'", [])
            .expect("corrupt the row directly");
        Ok(())
    })
    .expect("with_conn");

    let result = repo.list_todos(None, None, None).await;
    assert!(
        result.is_err(),
        "corrupt JSON columns must error, not become empty vecs"
    );
}

#[tokio::test]
async fn parity_complete_nonexistent_errors() {
    let repo = TodoRepositoryImpl::new(test_conn());
    assert!(repo.complete_todo("todo:999999").await.is_err());
}

#[tokio::test]
async fn parity_delete_nonexistent_errors() {
    let repo = TodoRepositoryImpl::new(test_conn());
    assert!(repo.delete_todo("todo:999999").await.is_err());
}

#[tokio::test]
async fn parity_undo_pending_errors() {
    let repo = TodoRepositoryImpl::new(test_conn());
    let t = repo
        .create_todos(vec![NewTodo {
            uuid: uuid::Uuid::new_v4().to_string(),
            content: "x".into(),
            priority: 1,
            project: None,
            file_path: None,
            tags: vec![],
        }])
        .await
        .unwrap();
    assert!(repo.undo_todo(t[0].id.as_ref().unwrap()).await.is_err());
}

#[tokio::test]
async fn parity_due_rejects_garbage() {
    let repo = TodoRepositoryImpl::new(test_conn());
    let t = repo
        .create_todos(vec![NewTodo {
            uuid: uuid::Uuid::new_v4().to_string(),
            content: "x".into(),
            priority: 1,
            project: None,
            file_path: None,
            tags: vec![],
        }])
        .await
        .unwrap();
    assert!(
        repo.set_due_date(t[0].id.as_ref().unwrap(), Some("not-a-date"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn parity_link_deps_nonexistent_uuid_errors() {
    let repo = TodoRepositoryImpl::new(test_conn());
    assert!(repo.link_deps("no-such-uuid", &[], &[]).await.is_err());
}
