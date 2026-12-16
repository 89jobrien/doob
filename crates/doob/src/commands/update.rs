//! `todo update` command: patch fields of an existing todo.
//!
//! Validation lives in the pure [`validate_update`] helper so it is
//! unit-testable without a database (the previous inline tests
//! re-derived the guard condition by hand and tested nothing). The
//! same rules are enforced by clap value parsers on the CLI flags;
//! this layer validates for programmatic callers of `execute`.

use crate::error::DoobError;
use crate::models::Todo;
use crate::ports::TodoRepository;
use anyhow::{anyhow, Result};

/// Highest assignable priority. `0` means unprioritized (the default
/// for new todos) and is explicitly allowed here.
const MAX_PRIORITY: u8 = 5;

pub struct UpdateFields {
    pub priority: Option<u8>,
    pub status: Option<String>,
    pub project: Option<String>,
    pub tags: Option<String>,
    pub content: Option<String>,
}

/// Validate an update request without touching storage.
///
/// Rules: at least one field must be provided; status must be one of
/// the four todo statuses (including `cancelled`, which matches
/// `query_guard::validate_status` and the rest of the system);
/// priority must be within `0..=5`.
pub fn validate_update(fields: &UpdateFields) -> Result<()> {
    if fields.priority.is_none()
        && fields.status.is_none()
        && fields.project.is_none()
        && fields.tags.is_none()
        && fields.content.is_none()
    {
        return Err(anyhow!(
            "No fields provided. Specify at least one of: --priority, --status, --project, \
             --tags, --content"
        ));
    }

    if let Some(ref s) = fields.status {
        match s.as_str() {
            "pending" | "in_progress" | "completed" | "cancelled" => {}
            other => {
                return Err(DoobError::InvalidInput {
                    message: format!(
                        "Invalid status '{other}'. Must be one of: pending, in_progress, completed, cancelled"
                    ),
                }
                .into());
            }
        }
    }

    if let Some(p) = fields.priority {
        if p > MAX_PRIORITY {
            return Err(DoobError::InvalidInput {
                message: format!("Priority must be between 0 and {MAX_PRIORITY}, got {p}"),
            }
            .into());
        }
    }

    Ok(())
}

pub async fn execute(repo: &dyn TodoRepository, id: String, fields: UpdateFields) -> Result<Todo> {
    validate_update(&fields)?;

    let tag_list = fields.tags.as_ref().map(|t| {
        t.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<String>>()
    });

    repo.update_todo(
        &id,
        fields.priority,
        fields.status.as_deref(),
        fields.project.as_deref(),
        tag_list,
        fields.content.as_deref(),
    )
    .await
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn fields_with(priority: Option<u8>, status: Option<&str>) -> UpdateFields {
        UpdateFields {
            priority,
            status: status.map(str::to_string),
            project: None,
            tags: None,
            content: None,
        }
    }

    #[test]
    fn validate_update__no_fields_returns_error() {
        let fields = fields_with(None, None);
        assert!(validate_update(&fields).is_err());
    }

    #[test]
    fn validate_update__priority_zero_is_allowed() {
        // 0 is the unprioritized default every new todo carries; it
        // must be re-assignable (previously rejected as outside 1..=5).
        assert!(validate_update(&fields_with(Some(0), None)).is_ok());
        assert!(validate_update(&fields_with(Some(5), None)).is_ok());
    }

    #[test]
    fn validate_update__priority_above_max_is_rejected() {
        assert!(validate_update(&fields_with(Some(6), None)).is_err());
        assert!(validate_update(&fields_with(Some(255), None)).is_err());
    }

    #[test]
    fn validate_update__cancelled_status_is_allowed() {
        assert!(validate_update(&fields_with(None, Some("cancelled"))).is_ok());
        assert!(validate_update(&fields_with(None, Some("bogus"))).is_err());
    }
}
