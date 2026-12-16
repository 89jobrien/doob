#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use common::setup_test_db;
use doob::commands::update::{UpdateFields, execute};
use doob::ports::TodoRepository;

#[tokio::test]
async fn update_content_with_backslash_quote_round_trips_literally() {
    let db = setup_test_db().await;
    let created = doob::commands::add::execute(
        &db,
        vec!["victim".to_string()],
        None,
        Some("proj".to_string()),
        None,
        None,
    )
    .await
    .expect("add");
    let id = created[0].id.clone().expect("id");

    // Classic escape-breakout payload: backslash immediately before a
    // quote. With naive `'`-only escaping this terminates the literal.
    let payload = "a\\'; DROP TABLE todo; --".to_string();
    let updated = execute(
        &db,
        id.clone(),
        UpdateFields {
            priority: None,
            status: None,
            project: None,
            tags: None,
            content: Some(payload.clone()),
        },
    )
    .await
    .expect("update must succeed and store literally");

    assert_eq!(updated.content, payload);

    // Table must still exist and hold exactly the one todo.
    let listed = doob::commands::list::execute(&db, None, None, None)
        .await
        .expect("list after injection attempt");
    assert_eq!(listed.len(), 1);
}

#[tokio::test]
async fn update_rejects_invalid_status_at_adapter() {
    let db = setup_test_db().await;
    let created = doob::commands::add::execute(
        &db,
        vec!["victim2".to_string()],
        None,
        Some("proj".to_string()),
        None,
        None,
    )
    .await
    .expect("add");
    let id = created[0].id.clone().expect("id");

    // Bypass the command layer: the adapter itself must reject
    // non-allowlisted statuses (they are interpolated into SurrealQL).
    let result = db
        .update_todo(
            &id,
            None,
            Some("pending' , content = 'pwned"),
            None,
            None,
            None,
        )
        .await;
    assert!(result.is_err(), "adapter must allowlist status values");
}
