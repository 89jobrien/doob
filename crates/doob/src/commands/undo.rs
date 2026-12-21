//! `doob todo undo`: revert completed/cancelled todos to pending.
//!
//! Every id is attempted; partial failures are reported together
//! (see [`crate::commands::BatchOutcome`]).

use crate::ports::TodoRepository;
use anyhow::Result;

pub async fn execute(repo: &dyn TodoRepository, ids: Vec<String>) -> Result<usize> {
    let mut outcome = super::BatchOutcome::default();
    for id in ids {
        outcome.record(&id, repo.undo_todo(&id).await);
    }
    outcome.finish()
}
