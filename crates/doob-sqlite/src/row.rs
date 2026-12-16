//! Shared row-value parsing for the SQLite adapters.
//!
//! Rule for this crate: a value that fails to parse (unknown status,
//! malformed JSON column, unparseable datetime) is a hard error, never
//! a silent default. The previous per-file helpers coerced corrupt
//! rows to `Pending` / epoch / empty vecs and `filter_map(|r| r.ok())`
//! dropped them entirely — losing data invisibly. Everything here
//! returns `rusqlite::Error` so failures propagate through
//! `query_map` collects to the caller.

use chrono::Utc;
use serde::de::DeserializeOwned;

/// Wrap a row-value problem as a rusqlite conversion failure.
pub(crate) fn conv_err(
    msg: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, msg.into())
}

/// Parse a JSON column strictly (no `unwrap_or_default`).
pub(crate) fn parse_json<T: DeserializeOwned>(s: &str) -> rusqlite::Result<T> {
    serde_json::from_str(s)
        .map_err(|e| conv_err(Box::new(e) as Box<dyn std::error::Error + Send + Sync>))
}

/// SQLite `datetime('now')` produces `"YYYY-MM-DD HH:MM:SS"` without a
/// timezone. Append `Z` after normalizing the separator so the value
/// parses as RFC 3339 (UTC, matching how the adapters write values).
pub(crate) fn normalize_datetime(s: &str) -> String {
    if s.contains('T') || s.ends_with('Z') || s.contains('+') {
        s.to_string()
    } else {
        format!("{}Z", s.replace(' ', "T"))
    }
}

/// Parse a required RFC 3339 datetime column, erroring on garbage.
pub(crate) fn parse_rfc3339(s: &str) -> rusqlite::Result<chrono::DateTime<Utc>> {
    chrono::DateTime::parse_from_rfc3339(&normalize_datetime(s))
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| conv_err(format!("invalid datetime {s:?}: {e}")))
}

/// Collapse a single-row query result to `Option`, propagating every
/// error except "no such row". Replaces the old blanket `.ok()`, which
/// also turned corrupt-row parse errors into a misleading `None`.
pub(crate) fn optional<T>(r: rusqlite::Result<T>) -> rusqlite::Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Parse an optional RFC 3339 datetime column: `None` stays `None`,
/// `Some(garbage)` is an error (not silently `None`).
pub(crate) fn parse_opt_rfc3339(
    s: Option<String>,
) -> rusqlite::Result<Option<chrono::DateTime<Utc>>> {
    match s {
        None => Ok(None),
        Some(v) => parse_rfc3339(&v).map(Some),
    }
}
