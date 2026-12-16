//! Record-ID helpers for the SurrealDB adapter.
//!
//! SurrealDB 2.x parameterized queries are unreliable (issue #6271), so
//! adapters interpolate record IDs and string literals into raw queries.
//! Everything in this module exists to make that interpolation safe:
//! [`quote_record_id`] strips every character that could break out of a
//! record reference, and [`escape_sql_string`] escapes values destined
//! for single-quoted string literals. New query code must go through
//! these helpers — never interpolate user input directly.

/// Normalize a todo ID to the `todo:<id>` record format.
///
/// Any id already containing `:` (an existing `todo:…`/`note:…`
/// namespaced record id) passes through unchanged; a bare id is
/// assumed to be a todo record suffix. Namespace-agnostic on purpose:
/// callers pass note ids through the same helper.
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
    // Strip everything that cannot appear in a legitimate record id
    // (letters, digits, and the `: - _ .` separators). A crafted id
    // such as "todo:x`; DROP …" collapses to a harmless nonexistent
    // record instead of breaking out of the backtick quoting below.
    let safe: String = record_id
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ':' | '-' | '_' | '.'))
        .collect();
    let id_part = safe.split_once(':').map(|x| x.1).unwrap_or(&safe);
    if id_part.contains('-') {
        format!("`{}`", safe)
    } else {
        safe
    }
}

/// Escape a value for interpolation into a SurrealQL single-quoted
/// string literal (`'…'`).
///
/// Order matters: backslashes are escaped *first*, so an input ending
/// in `\` cannot consume the escape of a following quote and terminate
/// the literal early (`\'` in the input must become `\\\'`, not `\\'`
/// sitting next to a real terminator).
pub fn escape_sql_string(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::{escape_sql_string, normalize_id, quote_record_id};

    #[test]
    fn escape_sql_string__escapes_backslash_then_quote() {
        // Backslash must be escaped first: input `a\'b` (backslash+quote)
        // becomes `a\\\'b` inside a SurrealQL single-quoted literal — the
        // escaped backslash cannot "use up" the quote escape and break out.
        assert_eq!(escape_sql_string("a\\'b"), "a\\\\\\'b");
        assert_eq!(escape_sql_string("it's"), "it\\'s");
        assert_eq!(escape_sql_string("plain"), "plain");
    }

    #[test]
    fn quote_record_id__strips_injection_chars() {
        let q = quote_record_id("todo:x`; DROP TABLE todo; --");
        assert!(!q.contains(';'), "semicolons must be stripped: {q}");
        assert!(!q.contains(' '), "spaces must be stripped: {q}");
        assert_eq!(q.matches('`').count(), 2, "exactly the wrapping pair: {q}");
    }

    #[test]
    fn quote_record_id__uuid_ids_are_backtick_wrapped() {
        assert_eq!(
            quote_record_id("todo:006d7f55-3159-4a00-9000-000000000001"),
            "`todo:006d7f55-3159-4a00-9000-000000000001`"
        );
        assert_eq!(quote_record_id("todo:abc123"), "todo:abc123");
    }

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
        assert_eq!(normalize_id("note:xyz".to_string()), "note:xyz");
    }
}
