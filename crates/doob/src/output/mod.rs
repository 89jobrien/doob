//! Human/JSON rendering for CLI output.
//!
//! Formatters are pure `&[Todo]`/`&[Note]` → `String` functions with
//! no I/O, so they are unit-testable without a database. Two rules
//! for anything added here: (1) never byte-slice user text — use
//! [`truncate_chars`]/[`short_id`], which count chars; (2) JSON
//! formatters must not `unwrap()` (see the remaining call sites —
//! serialize infallibly-known types only).

pub mod archive_human;
pub mod archive_json;
pub mod deps_human;
pub mod deps_json;
pub mod handoff_human;
pub mod handoff_json;
pub mod human;
pub mod json;
pub mod kanban;
pub mod note_human;
pub mod note_json;
pub mod search_human;
pub mod search_json;
pub mod stats_human;
pub mod stats_json;

pub use deps_human::format_deps as deps_human;
pub use deps_json::format_deps as deps_json;
pub use human::format_todos as format_human;
pub use json::format_todos as format_json;
/// First 8 characters of an id/uuid, for compact row display.
///
/// Char-based on purpose: byte indexing (`&uuid[..8]`) panics when
/// the cut lands inside a multi-byte codepoint — ids are normally
/// ASCII, but content-derived values reaching this helper may not be.
pub fn short_id(s: &str) -> String {
    s.chars().take(8).collect()
}

/// Truncate to at most `max` characters, appending `"..."` when cut.
///
/// Char-based for the same reason as [`short_id`]: todo/note content
/// is arbitrary user text (accents, emoji), and byte slicing it at a
/// fixed offset panics roughly half the time on multi-byte text.
pub fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!(
            "{}...",
            s.chars().take(max.saturating_sub(3)).collect::<String>()
        )
    }
}

/// Usable identifier for a row: the record-id suffix when the backend
/// assigned one (`todo:abc123` → `abc123`, which `complete`/`remove`
/// accept via normalization), else the first 8 chars of the uuid.
/// Human list/search output must always show this — an ordinal
/// (`1.`, `2.`, …) looks actionable but completes nothing.
pub fn display_id(id: Option<&String>, uuid: &str) -> String {
    match id {
        Some(full) => full.split(':').next_back().unwrap_or(full).to_string(),
        None => short_id(uuid),
    }
}

/// Indented `Due:` line for a todo, with an `OVERDUE` flag for active
/// items past their due date. Returns `None` when no due date is set.
pub fn due_line(todo: &crate::models::Todo) -> Option<String> {
    let due = todo.due_date?;
    let overdue = matches!(
        todo.status,
        crate::models::TodoStatus::Pending | crate::models::TodoStatus::InProgress
    ) && due < chrono::Utc::now();
    Some(format!(
        "   Due: {}{}\n",
        due.format("%Y-%m-%d"),
        if overdue { " OVERDUE" } else { "" }
    ))
}

pub use note_human::format_notes as format_notes_human;
pub use note_json::format_notes as format_notes_json;

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::{short_id, truncate_chars};

    #[test]
    fn short_id__unicode_uuid_does_not_panic() {
        assert_eq!(short_id("éééééééééé"), "éééééééé");
        assert_eq!(short_id("abc"), "abc");
    }

    #[test]
    fn truncate_chars__never_splits_codepoint() {
        // 20 × 'é' = 40 bytes; byte-based truncation at 10 would cut
        // mid-codepoint and panic. Char-based: 7 chars + "...".
        assert_eq!(
            truncate_chars(&"é".repeat(20), 10),
            format!("{}...", "é".repeat(7))
        );
        assert_eq!(truncate_chars("short", 10), "short");
    }
}
