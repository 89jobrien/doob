#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use common::setup_test_db;
use doob::models::TodoStatus;
use doob::ports::TodoRepository;

#[tokio::test]
async fn test_complete_single_todo() {
    let db = setup_test_db().await;

    // Create a todo
    doob::commands::add::execute(&db, vec!["Test".to_string()], None, None, None, None)
        .await
        .unwrap();

    // Get the ID
    let todos: Vec<doob::models::Todo> = doob::db::select_json(&db, "todo").await.unwrap();
    let todo_id = todos[0].id.clone().unwrap();

    // Complete it
    let result = doob::commands::complete::execute(&db, vec![todo_id.clone()]).await;
    if let Err(e) = &result {
        eprintln!("Error completing todo: {}", e);
    }
    assert!(result.is_ok());

    // Verify status changed - use query instead of select
    let query = format!("SELECT * FROM {}", todo_id);
    let mut result = db.query(&query).await.unwrap();
    let updated: Vec<doob::models::Todo> = doob::db::take_json(&mut result, 0).unwrap();
    assert!(!updated.is_empty());
    let updated = &updated[0];
    assert_eq!(updated.status, TodoStatus::Completed);
    assert!(updated.completed_at.is_some());
}

#[tokio::test]
async fn test_complete_batch_todos() {
    let db = setup_test_db().await;

    // Create 3 todos
    doob::commands::add::execute(
        &db,
        vec!["T1".to_string(), "T2".to_string(), "T3".to_string()],
        None,
        None,
        None,
        None,
    )
    .await
    .unwrap();

    // Get IDs
    let todos: Vec<doob::models::Todo> = doob::db::select_json(&db, "todo").await.unwrap();
    let ids: Vec<String> = todos.iter().map(|t| t.id.clone().unwrap()).collect();

    // Complete all
    let result = doob::commands::complete::execute(&db, ids).await;
    assert!(result.is_ok());
    assert_eq!(result.unwrap(), 3);

    // Verify all completed
    let all: Vec<doob::models::Todo> = doob::db::select_json(&db, "todo").await.unwrap();
    assert!(all.iter().all(|t| t.status == TodoStatus::Completed));
}

#[tokio::test]
async fn test_complete_nonexistent_todo_errors() {
    let db = setup_test_db().await;

    let result = doob::commands::complete::execute(&db, vec!["nonexistent".to_string()]).await;

    assert!(result.is_err());
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("not found"));
}

#[tokio::test]
async fn batch_reports_partial_failure() {
    let db = setup_test_db().await;

    let created =
        doob::commands::add::execute(&db, vec!["Good".to_string()], None, None, None, None)
            .await
            .unwrap();
    let good = created.first().and_then(|t| t.id.clone()).expect("id");

    // Bad id FIRST: the old fail-fast loop aborted here and never
    // attempted the good id after it.
    let result =
        doob::commands::complete::execute(&db, vec!["todo:999999".to_string(), good.clone()]).await;

    let msg = match result {
        Err(e) => e.to_string(),
        Ok(n) => panic!("partial failure must be an error, got Ok({n})"),
    };
    assert!(
        msg.contains("todo:999999"),
        "must name the failed id: {msg}"
    );
    assert!(
        msg.contains("1 succeeded"),
        "must report what did succeed: {msg}"
    );

    // Later ids are still attempted despite the earlier failure.
    let after = db.get_todo(&good).await.unwrap().expect("still exists");
    assert_eq!(after.status, TodoStatus::Completed);
}
