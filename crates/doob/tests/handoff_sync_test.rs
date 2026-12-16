#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use doob::adapters::HandoffRepositoryImpl;
use doob::db::create_connection;
use doob::ports::HandoffRepository;

async fn handoff_repo(dir: &tempfile::TempDir) -> HandoffRepositoryImpl {
    let path = dir.path().join("db").to_string_lossy().into_owned();
    let conn = create_connection(Some(&path))
        .await
        .expect("create_connection");
    HandoffRepositoryImpl::new(conn)
}

#[tokio::test]
async fn sync_preserves_issue_and_custom_fields() {
    let dir = tempfile::tempdir().unwrap();
    let repo = handoff_repo(&dir).await;
    let file = dir.path().join("HANDOFF.yaml");
    std::fs::write(
        &file,
        "- id: doob-1\n  priority: P1\n  status: open\n  title: Thing\n  issue: 42\n  owner: joe\n",
    )
    .unwrap();

    doob::commands::handoff::sync::execute(&repo, &file)
        .await
        .expect("sync succeeds");

    let out = std::fs::read_to_string(&file).unwrap();
    assert!(
        out.contains("issue: 42"),
        "issue: lost in sync round-trip:\n{out}"
    );
    assert!(out.contains("owner: joe"), "custom field lost:\n{out}");
}

#[tokio::test]
async fn sync_defaults_missing_priority_and_status() {
    let dir = tempfile::tempdir().unwrap();
    let repo = handoff_repo(&dir).await;
    let file = dir.path().join("HANDOFF.yaml");
    std::fs::write(&file, "- id: doob-2\n  title: Minimal item\n").unwrap();

    doob::commands::handoff::sync::execute(&repo, &file)
        .await
        .expect("items without priority/status must sync with defaults");

    let item = repo
        .get_by_handoff_id("doob-2")
        .await
        .expect("get")
        .expect("item stored");
    assert_eq!(item.priority, "P2");
    assert_eq!(item.status, "open");
}

#[tokio::test]
async fn sync_propagates_title_priority_and_description_edits() {
    let dir = tempfile::tempdir().unwrap();
    let repo = handoff_repo(&dir).await;
    let file = dir.path().join("HANDOFF.yaml");
    std::fs::write(
        &file,
        "- id: doob-3\n  priority: P2\n  status: open\n  title: Old title\n",
    )
    .unwrap();
    doob::commands::handoff::sync::execute(&repo, &file)
        .await
        .expect("first sync");

    std::fs::write(
        &file,
        "- id: doob-3\n  priority: P0\n  status: open\n  title: New title\n  description: Details here\n  files: [src/main.rs]\n",
    )
    .unwrap();
    doob::commands::handoff::sync::execute(&repo, &file)
        .await
        .expect("second sync");

    let item = repo
        .get_by_handoff_id("doob-3")
        .await
        .expect("get")
        .expect("item stored");
    assert_eq!(item.title, "New title");
    assert_eq!(item.priority, "P0");
    assert_eq!(item.description.as_deref(), Some("Details here"));
    assert_eq!(item.files, vec!["src/main.rs".to_string()]);
}
