//! Plain-text kanban board grouped by project, then status.
//!
//! Layout is fixed-cell (24 chars) regardless of terminal width —
//! the board *header* and cell-text truncation adapt via
//! [`render_board_with_width`], but columns never reflow. Width
//! comes from `$COLUMNS` (set by interactive shells) in
//! [`render_board`], falling back to 70.

use crate::models::{Todo, TodoStatus};
use std::collections::BTreeMap;

const CELL_WIDTH: usize = 24;
const DEFAULT_BOARD_WIDTH: usize = 70;

/// Board width for interactive use: `$COLUMNS` when it parses to a
/// sane value (≥ 40), else the historical default of 70. No
/// ioctl/terminal-size dependency — shells export COLUMNS reliably
/// enough for a text board, and a wrong guess only affects padding.
fn resolve_width() -> usize {
    std::env::var("COLUMNS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|w| *w >= 40)
        .unwrap_or(DEFAULT_BOARD_WIDTH)
}

// qual:allow(iosp) reason: "output formatter — complex board layout with conditionals"
pub fn render_board(todos: &[Todo], status_filter: Option<&[TodoStatus]>) -> String {
    render_board_with_width(todos, status_filter, resolve_width())
}

// qual:allow(iosp) reason: "output formatter — complex board layout with conditionals"
pub fn render_board_with_width(
    todos: &[Todo],
    status_filter: Option<&[TodoStatus]>,
    width: usize,
) -> String {
    // Group: project -> status -> todos
    let mut board: BTreeMap<String, BTreeMap<TodoStatus, Vec<&Todo>>> = BTreeMap::new();

    for todo in todos {
        let project_key = todo
            .project
            .clone()
            .unwrap_or_else(|| "(no project)".to_string());
        let entry = board.entry(project_key).or_default();
        entry.entry(todo.status.clone()).or_default().push(todo);
    }

    if board.is_empty() {
        return "No todos found".to_string();
    }

    let all_statuses = [
        TodoStatus::Pending,
        TodoStatus::InProgress,
        TodoStatus::Completed,
        TodoStatus::Cancelled,
    ];

    let active_statuses: Vec<&TodoStatus> = match status_filter {
        Some(filter) => all_statuses.iter().filter(|s| filter.contains(s)).collect(),
        None => all_statuses.iter().collect(),
    };

    let mut output = String::new();

    for (project, status_map) in &board {
        // Project header
        let header = format!("== project: {} ", project);
        let padding = width.saturating_sub(header.chars().count());
        output.push_str(&format!("{}{}\n", header, "=".repeat(padding)));
        output.push('\n');

        // Determine which columns have data (after filter)
        let columns: Vec<(&TodoStatus, &Vec<&Todo>)> = active_statuses
            .iter()
            .filter_map(|s| status_map.get(s).map(|v| (*s, v)))
            .collect();

        if columns.is_empty() {
            output.push_str("  (no matching todos)\n\n");
            continue;
        }

        // Column headers
        let mut header_row = String::from("  ");
        for (status, todos) in &columns {
            let label = format!("[ {} ({}) ]", status_label(status), todos.len());
            header_row.push_str(&pad_cell(&label));
            header_row.push_str("  ");
        }
        output.push_str(header_row.trim_end());
        output.push('\n');

        // Dividers
        let mut divider_row = String::from("  ");
        for _ in &columns {
            divider_row.push_str(&"\u{2500}".repeat(CELL_WIDTH));
            divider_row.push_str("  ");
        }
        output.push_str(divider_row.trim_end());
        output.push('\n');

        // Rows
        let max_rows = columns.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
        for row in 0..max_rows {
            let mut line = String::from("  ");
            for (_, col_todos) in &columns {
                if let Some(todo) = col_todos.get(row) {
                    let short_id = todo
                        .id
                        .as_ref()
                        .map(|t| {
                            let s = t.split(':').next_back().unwrap_or(t);
                            s.chars().take(6).collect::<String>()
                        })
                        .unwrap_or_else(|| todo.uuid.chars().take(6).collect::<String>());
                    let is_blocked = !todo.blocked_by.is_empty()
                        && todo.blocked_by.iter().any(|uid| {
                            todos.iter().any(|t| {
                                t.uuid == *uid
                                    && t.status != TodoStatus::Completed
                                    && t.status != TodoStatus::Cancelled
                            })
                        });
                    // Cell text budget scales with board width
                    // (16 chars at the default 70, less on narrow
                    // terminals); blocked cells surrender 6 chars
                    // to the `[BLK] ` prefix.
                    let cell_text_max = (width / 4).clamp(8, 16);
                    let cell = if is_blocked {
                        format!(
                            "[BLK] {}  {}",
                            short_id,
                            super::truncate_chars(&todo.content, (cell_text_max - 6).max(1))
                        )
                    } else {
                        format!(
                            "{}  {}",
                            short_id,
                            super::truncate_chars(&todo.content, cell_text_max)
                        )
                    };
                    line.push_str(&pad_cell(&cell));
                } else {
                    line.push_str(&" ".repeat(CELL_WIDTH));
                }
                line.push_str("  ");
            } // end for col_todos
            output.push_str(line.trim_end());
            output.push('\n');
        }

        output.push('\n');
    }

    output
}

fn status_label(status: &TodoStatus) -> &str {
    match status {
        TodoStatus::Pending => "Pending",
        TodoStatus::InProgress => "In Progress",
        TodoStatus::Completed => "Completed",
        TodoStatus::Cancelled => "Cancelled",
    }
}

// (truncation now lives in `output::truncate_chars` — char-safe)

/// Pad (or cut) a cell to exactly `CELL_WIDTH` characters.
/// Char-counted, not bytes: multi-byte content must neither panic
/// on slicing nor skew the column alignment math.
fn pad_cell(s: &str) -> String {
    let n = s.chars().count();
    if n >= CELL_WIDTH {
        s.chars().take(CELL_WIDTH).collect()
    } else {
        format!("{}{}", s, " ".repeat(CELL_WIDTH - n))
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::render_board;
    use crate::models::{Todo, TodoStatus};
    use chrono::Utc;

    fn unicode_todo(content: String) -> Todo {
        Todo {
            id: Some("todo:éééééééé".to_string()),
            uuid: "éééééééééé".to_string(),
            content,
            status: TodoStatus::Pending,
            priority: 1,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            completed_at: None,
            due_date: None,
            project: Some("p".to_string()),
            project_path: None,
            file_path: None,
            tags: vec![],
            metadata: None,
            blocks: vec![],
            blocked_by: vec![],
        }
    }

    #[test]
    fn render_board_with_width__respects_width() {
        use super::render_board_with_width;
        let board = render_board_with_width(&[unicode_todo("x".repeat(100))], None, 40);
        for line in board.lines() {
            assert!(
                line.chars().count() <= 40,
                "line exceeds width 40 ({} chars): {line:?}",
                line.chars().count()
            );
        }
    }

    #[test]
    fn render_board__unicode_content_does_not_panic() {
        // Every byte-slicing site (short id, truncate, pad) used to
        // panic when a cut landed inside a multi-byte codepoint.
        let board = render_board(&[unicode_todo("é".repeat(30))], None);
        assert!(board.contains("Pending"));
    }
}
