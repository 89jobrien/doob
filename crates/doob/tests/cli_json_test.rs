#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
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

#[test]
fn json_error_is_machine_readable() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("db");

    // Under --json, failures must be parseable too: agents branch on
    // `error.kind` and `error.exit_code`, not on prose.
    let assert = Command::cargo_bin("doob")
        .expect("doob binary")
        .arg("--db")
        .arg(&db)
        .args(["--json", "todo", "complete", "todo:999999"])
        .assert()
        .code(1);

    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    let v: serde_json::Value =
        serde_json::from_str(stderr.trim()).expect("stderr must be JSON under --json");
    assert_eq!(v["error"]["kind"], "todo_not_found");
    assert_eq!(v["error"]["exit_code"], 1);
    assert!(
        v["error"]["message"].as_str().unwrap().contains("999999"),
        "message must carry the failing id: {v}"
    );
    assert_eq!(
        assert.get_output().stdout.len(),
        0,
        "stdout stays clean on errors"
    );
}

#[test]
fn schema_works_without_a_working_database() {
    // Discovery must not depend on storage: a bogus --db path would
    // fail connection setup, but `schema` is static data.
    let (out, ok) = run(
        std::path::Path::new("/nonexistent-dir-doob-test/db"),
        &["schema"],
    );
    assert!(ok, "schema must not need a DB connection: {out}");
    let v: serde_json::Value = serde_json::from_str(&out).expect("schema emits JSON");
    let names: Vec<&str> = v["commands"]
        .as_array()
        .expect("commands array")
        .iter()
        .filter_map(|c| c["name"].as_str())
        .collect();
    assert!(names.contains(&"todo update"), "commands: {names:?}");
}

#[test]
fn add_with_bad_blocks_still_reports_created() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("db");

    // Dep linking fails (no such uuid) but the todo IS created. The
    // command must still report the creation, then exit non-zero.
    let assert = Command::cargo_bin("doob")
        .expect("doob binary")
        .arg("--db")
        .arg(&db)
        .args(["todo", "add", "Kept", "--blocks", "no-such-uuid"])
        .assert()
        .failure();
    let stdout = String::from_utf8_lossy(&assert.get_output().stdout).into_owned();
    assert!(
        stdout.contains("Created todo: Kept"),
        "creation must be reported even when dep linking fails:\n{stdout}"
    );

    // …and the todo really exists.
    let (out, ok) = run(&db, &["--json", "todo", "list"]);
    assert!(ok);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["count"], 1);
}

#[test]
fn gh_sync_invalid_uuid_fails() {
    use predicates::prelude::*;

    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("db");
    Command::cargo_bin("doob")
        .expect("doob binary")
        .arg("--db")
        .arg(&db)
        .args(["todo", "gh-sync", "--uuid", "not-a-uuid!!"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid UUID"));
}

#[test]
fn cli_exit_code_not_found_is_1() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("db");
    Command::cargo_bin("doob")
        .expect("doob binary")
        .arg("--db")
        .arg(&db)
        .args(["todo", "complete", "todo:doesnotexist123"])
        .assert()
        .code(1);
}

#[test]
fn cli_exit_code_invalid_due_date_is_2() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("db");
    let (out, ok) = run(&db, &["--json", "todo", "add", "Dated"]);
    assert!(ok, "add failed: {out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let id = v["todos"][0]["id"].as_str().expect("id").to_string();

    Command::cargo_bin("doob")
        .expect("doob binary")
        .arg("--db")
        .arg(&db)
        .args(["todo", "due", &id, "not-a-date"])
        .assert()
        .code(2);
}

#[test]
fn remove_without_yes_refuses_non_interactively() {
    use predicates::prelude::*;

    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("db");
    let (out, ok) = run(&db, &["--json", "todo", "add", "Doomed"]);
    assert!(ok, "add failed: {out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let id = v["todos"][0]["id"].as_str().expect("id").to_string();

    // assert_cmd runs with piped (non-tty) stdin: removal must refuse
    // and tell the user about --yes instead of deleting silently.
    Command::cargo_bin("doob")
        .expect("doob binary")
        .arg("--db")
        .arg(&db)
        .args(["todo", "remove", &id])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--yes"));

    // Todo must still exist.
    let (out, ok) = run(&db, &["--json", "todo", "list"]);
    assert!(ok);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["count"], 1, "todo must survive refused remove");

    // --yes performs the removal.
    let (out, ok) = run(&db, &["--json", "todo", "remove", "--yes", &id]);
    assert!(ok, "remove --yes failed: {out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["count"], 1);
}
