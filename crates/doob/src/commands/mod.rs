pub mod add;
pub mod archive;
pub mod complete;
pub mod deps;
pub mod due;
pub mod gh_sync;
pub mod handoff;
pub mod kan;
pub mod list;
pub mod note;
pub mod remove;
pub mod schema;
pub mod search;
pub mod stats;
pub mod undo;
pub mod update;
pub mod watch;

/// Aggregates per-id results for batch mutations (complete, remove,
/// undo, note remove).
///
/// Why not fail-fast (`for id { op(id).await? }`)? With `[bad, good]`
/// the old loops aborted at `bad`, never attempted `good`, and
/// returned an error that said nothing about what had already been
/// applied. Callers could not tell a no-op failure from a half-done
/// one. This records every outcome, always attempts every id, and
/// returns an error that names each failure plus the success count.
#[derive(Debug, Default)]
pub struct BatchOutcome {
    succeeded: usize,
    failures: Vec<(String, anyhow::Error)>,
}

impl BatchOutcome {
    /// Record the result of one id's operation.
    pub fn record(&mut self, id: &str, result: anyhow::Result<()>) {
        match result {
            Ok(()) => self.succeeded += 1,
            Err(e) => self.failures.push((id.to_string(), e)),
        }
    }

    /// Success count if everything worked; otherwise one error
    /// summarizing the partial application.
    ///
    /// The returned error keeps the *first* failure as its typed
    /// cause (so `ExitCode::from_error` and the `--json` error kind
    /// still see e.g. `TodoNotFound`) and carries every failure in
    /// the context message.
    pub fn finish(mut self) -> anyhow::Result<usize> {
        if self.failures.is_empty() {
            return Ok(self.succeeded);
        }
        let (first_id, first_err) = self.failures.remove(0);
        let mut detail = format!("{first_id}: {first_err}");
        for (id, e) in &self.failures {
            detail.push_str(&format!("\n  {id}: {e}"));
        }
        let total_failed = self.failures.len() + 1;
        Err(first_err.context(format!(
            "{} succeeded, {total_failed} failed:\n  {detail}",
            self.succeeded
        )))
    }
}

/// Normalize a todo ID to the `todo:<id>` record format.
pub fn normalize_id(id: String) -> String {
    if id.contains(':') {
        id
    } else {
        format!("todo:{}", id)
    }
}

/// Quote a normalized record ID for use in raw SurrealDB queries.
///
/// SurrealDB parses `todo:<id>` differently depending on the ID format:
/// - Alphanumeric IDs (e.g. `todo:abc123`) — no quoting needed
/// - UUID-format IDs with hyphens (e.g. `todo:006d7f55-3159-...`) — must be
///   backtick-wrapped as `` `todo:006d7f55-3159-...` `` or the parser chokes
///   on the hyphens/letters following numeric segments
pub fn quote_record_id(record_id: &str) -> String {
    let id_part = record_id.split_once(':').map(|x| x.1).unwrap_or(record_id);
    if id_part.contains('-') {
        format!("`{}`", record_id)
    } else {
        record_id.to_string()
    }
}

/// `now` minus `days`, as a fallible computation.
///
/// `Utc::now() - chrono::Duration::days(n)` panics when the result
/// leaves chrono's representable range (e.g. `--window 4294967295`),
/// turning a bad CLI argument into a crash. Both `stats --window`
/// and `archive --older-than` go through this instead.
pub fn days_before(
    now: chrono::DateTime<chrono::Utc>,
    days: u32,
) -> anyhow::Result<chrono::DateTime<chrono::Utc>> {
    chrono::Duration::try_days(i64::from(days))
        .and_then(|d| now.checked_sub_signed(d))
        .ok_or_else(|| {
            crate::error::DoobError::InvalidInput {
                message: format!("{days} days is out of range for a date window"),
            }
            .into()
        })
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::normalize_id;

    #[test]
    fn normalize_id__passes_through_namespaced_id() {
        assert_eq!(normalize_id("todo:abc123".to_string()), "todo:abc123");
    }

    #[test]
    fn normalize_id__prefixes_bare_id() {
        assert_eq!(normalize_id("abc123".to_string()), "todo:abc123");
    }

    #[test]
    fn normalize_id__handles_other_namespaces() {
        // Any ID containing ':' passes through unchanged
        assert_eq!(normalize_id("note:xyz".to_string()), "note:xyz");
    }
}
