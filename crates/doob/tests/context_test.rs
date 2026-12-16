#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::env;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .status()
        .expect("git command")
        .success();
    assert!(ok, "git {args:?} failed in {dir:?}");
}

fn init_repo(path: &Path, remote_url: &str) {
    std::fs::create_dir_all(path).unwrap();
    git(path, &["init", "-q"]);
    git(path, &["remote", "add", "origin", remote_url]);
}

#[tokio::test]
#[serial_test::serial]
async fn test_detect_project_from_git() {
    let temp_dir = TempDir::new().unwrap();
    let repo_path = temp_dir.path();

    init_repo(repo_path, "git@github.com:user/test-project.git");

    let original_dir = env::current_dir().unwrap();
    env::set_current_dir(repo_path).unwrap();
    let project = doob::context::detect_project();
    // Restore cwd BEFORE asserting: a failed assert must not strand
    // the whole test binary in a deleted temp dir.
    env::set_current_dir(original_dir).unwrap();

    assert_eq!(project.as_deref(), Some("test-project"));
}
