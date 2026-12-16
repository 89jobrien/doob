//! Git-based context detection (project name, repo-relative path).
//!
//! Deliberately shells out to the `git` binary instead of using
//! git2/libgit2: the two queries needed here (remote URL, repo
//! toplevel) do not justify a C dependency subtree — libgit2-sys
//! builds C code and git2 0.19 carried multiple unsoundness
//! advisories (RUSTSEC-2026-0008/0183/0184). Anyone using doob in a
//! git repo has `git` on PATH by definition. All failures degrade
//! to `None` (auto-detection is best-effort context, never fatal).

use std::env;
use std::path::Path;
use std::process::Command;

/// Run `git <args>` in `dir`, returning trimmed stdout on success.
fn git_output(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Project name from the `origin` remote URL, e.g.
/// `git@github.com:user/project.git` → `project`.
/// A trailing-slash URL yields an empty final segment → `None`
/// (the old git2 code returned `Some("")`, which then won over
/// "no project" in callers).
pub fn detect_project() -> Option<String> {
    let cwd = env::current_dir().ok()?;
    let url = git_output(&cwd, &["config", "--get", "remote.origin.url"])?;
    let name = url.split('/').next_back()?.trim_end_matches(".git");
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// Current directory relative to the repo toplevel, or `None` at
/// the repo root / outside a repo. (Despite the name this is a
/// directory, not a file — preserved semantics from the git2 version;
/// display in list output labels it `File:` as the containing path.)
pub fn detect_file_path() -> Option<String> {
    let cwd = env::current_dir().ok()?;
    let top = git_output(&cwd, &["rev-parse", "--show-toplevel"])?;
    let rel = cwd.strip_prefix(Path::new(&top)).ok()?;

    if rel.as_os_str().is_empty() {
        None
    } else {
        Some(rel.to_string_lossy().to_string())
    }
}
