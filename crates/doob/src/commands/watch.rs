//! `doob watch`: live-refreshing kanban board.
//!
//! Renders into the alternate screen (scrollback is preserved and
//! the board fully replaces itself each tick). Transient DB errors
//! are reported on stderr and retried next tick instead of killing
//! watch mode — a lock hiccup or a half-applied migration should
//! not dump the user out of the board they were reading.

use crate::commands::kan;
use crate::error::DoobError;
use crate::models::TodoStatus;
use crate::output::kanban;
use crate::ports::TodoRepository;
use anyhow::Result;
use std::io::Write;
use tokio::signal;
use tokio::time::{interval, Duration};

/// Interval floor: 0 would spin the render loop (and hammer the DB)
/// as fast as ticks complete.
pub fn validate_interval(secs: u64) -> Result<()> {
    if secs == 0 {
        return Err(DoobError::InvalidInput {
            message: "--interval must be at least 1 second".to_string(),
        }
        .into());
    }
    Ok(())
}

pub async fn execute(
    repo: &dyn TodoRepository,
    project: Option<String>,
    status_filter: Option<Vec<TodoStatus>>,
    interval_secs: u64,
) -> Result<()> {
    validate_interval(interval_secs)?;
    let mut ticker = interval(Duration::from_secs(interval_secs));

    // Alternate screen: each frame fully replaces the previous one
    // and the user's scrollback survives watch mode.
    print!("\x1b[?1049h");
    std::io::stdout().flush()?;

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                match kan::execute(repo, project.clone(), status_filter.clone()).await {
                    Ok((todos, filter)) => {
                        let board = kanban::render_board(&todos, filter.as_deref());
                        // Home + clear-below redraws in place without
                        // the full-screen-clear flicker; the header
                        // timestamp proves the frame is fresh.
                        print!("\x1b[H\x1b[J");
                        print!("updated {}\n\n", chrono::Utc::now().format("%H:%M:%S"));
                        print!("{}", board);
                        std::io::stdout().flush()?;
                    }
                    Err(e) => {
                        eprintln!("[watch] {e:#} — retrying next tick");
                    }
                }
            }
            _ = signal::ctrl_c() => {
                print!("\x1b[?1049l");
                println!("\nExiting watch mode.");
                break;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::validate_interval;

    #[test]
    fn validate_interval__zero_is_rejected() {
        assert!(validate_interval(0).is_err());
        assert!(validate_interval(1).is_ok());
        assert!(validate_interval(5).is_ok());
    }
}
