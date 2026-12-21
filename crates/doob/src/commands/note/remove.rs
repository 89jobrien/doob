//! `doob note remove`: permanently delete one or more notes.
//!
//! Every id is attempted; partial failures are reported together
//! (see [`crate::commands::BatchOutcome`]). Gated behind
//! `--yes`/TTY confirmation at the CLI layer.

use crate::commands::note::normalize_note_id;
use crate::ports::TodoRepository;
use anyhow::Result;

pub async fn execute(repo: &dyn TodoRepository, ids: Vec<String>) -> Result<usize> {
    let mut outcome = crate::commands::BatchOutcome::default();
    for id in ids {
        let record_id = normalize_note_id(id.clone());
        outcome.record(&id, repo.delete_note(&record_id).await);
    }
    outcome.finish()
}
