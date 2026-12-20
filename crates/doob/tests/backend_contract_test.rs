#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;

use common::setup_test_db;

#[tokio::test]
async fn add_execute_preserves_uuid_and_content() {
    let db = setup_test_db().await;

    let created = doob::commands::add::execute(
        &db,
        vec!["Contract task".to_string()],
        None,
        Some("proj".to_string()),
        None,
        None,
    )
    .await
    .expect("add should succeed");

    assert_eq!(created.len(), 1);
    assert_eq!(created[0].content, "Contract task");
    assert!(
        uuid::Uuid::parse_str(&created[0].uuid).is_ok(),
        "uuid field must hold a UUID, got: {}",
        created[0].uuid
    );
}
