//! `doob todo remove`: permanently delete one or more todos.
//!
//! Every id is attempted; partial failures are reported together
//! (see [`crate::commands::BatchOutcome`]). The CLI layer gates this
//! behind `--yes`/TTY confirmation because removal has no undo.

use crate::ports::TodoRepository;
use anyhow::Result;

pub async fn execute(repo: &dyn TodoRepository, ids: Vec<String>) -> Result<usize> {
    let mut outcome = super::BatchOutcome::default();
    for id in ids {
        outcome.record(&id, repo.delete_todo(&id).await);
    }
    outcome.finish()
}
