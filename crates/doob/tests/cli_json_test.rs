use assert_cmd::Command;

fn run(db: &std::path::Path, args: &[&str]) -> (String, bool) {
    let mut cmd = Command::cargo_bin("doob").expect("doob binary");
    cmd.arg("--db").arg(db).args(args);
    let assert = cmd.assert();
    let success = assert.get_output().status.success();
    (
        String::from_utf8_lossy(&assert.get_output().stdout).into_owned(),
        success,
    )
}

#[test]
fn cli_json_add_returns_created_todos_with_uuid() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("db");
    let (out, ok) = run(&db, &["--json", "todo", "add", "JSON task"]);
    assert!(ok, "add failed, stdout: {out}");
    let v: serde_json::Value =
        serde_json::from_str(&out).expect("stdout must be JSON, not human checkmarks");
    assert_eq!(v["todos"][0]["content"], "JSON task");
    let uuid = v["todos"][0]["uuid"].as_str().expect("uuid present");
    assert_eq!(uuid.len(), 36, "uuid must be a full UUID: {uuid}");
}

#[test]
fn cli_json_complete_returns_count() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("db");
    let (out, ok) = run(&db, &["--json", "todo", "add", "To complete"]);
    assert!(ok, "add failed: {out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let id = v["todos"][0]["id"]
        .as_str()
        .expect("id present")
        .to_string();

    let (out, ok) = run(&db, &["--json", "todo", "complete", &id]);
    assert!(ok, "complete failed: {out}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("complete --json must emit JSON");
    assert_eq!(v["count"], 1);
}
