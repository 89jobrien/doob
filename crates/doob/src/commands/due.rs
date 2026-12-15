//! `todo due` command: set or clear a todo's due date.
//!
//! UX contract: omitting the date is an *error*, never an implicit
//! clear — forgetting an argument must not silently wipe a due date
//! (the previous behavior). Clearing requires the explicit `clear`
//! keyword. Dates are validated here, at the command layer, so both
//! backends get identical errors (the adapters also validate).

use crate::error::DoobError;
use crate::ports::TodoRepository;
use anyhow::Result;
use chrono::NaiveDate;

pub async fn execute(
    repo: &dyn TodoRepository,
    id: String,
    due_date: Option<String>,
) -> Result<()> {
    match &due_date {
        None => Err(DoobError::InvalidInput {
            message: "due requires a date (YYYY-MM-DD) or 'clear'".to_string(),
        }
        .into()),
        Some(d) if d.to_lowercase() == "clear" => repo.set_due_date(&id, None).await,
        Some(d) => {
            NaiveDate::parse_from_str(d, "%Y-%m-%d").map_err(|_| DoobError::InvalidInput {
                message: format!("Invalid date format: '{d}'. Expected YYYY-MM-DD"),
            })?;
            repo.set_due_date(&id, Some(d.as_str())).await
        }
    }
}
