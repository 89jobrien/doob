use crate::commands::search::SearchResults;
use crate::models::TodoStatus;

pub fn format_results(results: &SearchResults) -> String {
    if results.todos.is_empty() && results.notes.is_empty() {
        return format!("No results for \"{}\"", results.query);
    }

    let mut out = String::new();

    // Sections with no hits are omitted entirely: `--type todo`
    // printing an empty Notes section (or vice versa) is pure noise.
    if !results.todos.is_empty() {
        out.push_str(&format!("=== Todos ({}) ===\n", results.todos.len()));
        for todo in &results.todos {
            out.push_str(&format!(
                "{} [{}] {}\n",
                super::display_id(todo.id.as_ref(), &todo.uuid),
                status_str(&todo.status),
                todo.content
            ));
            if let Some(proj) = &todo.project {
                out.push_str(&format!("   Project: {}\n", proj));
            }
            if let Some(due) = super::due_line(todo) {
                out.push_str(&due);
            }
            if !todo.tags.is_empty() {
                out.push_str(&format!("   Tags: {}\n", todo.tags.join(", ")));
            }
        }
    }

    if !results.notes.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("=== Notes ({}) ===\n", results.notes.len()));
        for note in &results.notes {
            out.push_str(&format!(
                "  {}  {}\n",
                super::display_id(note.id.as_ref(), &note.uuid),
                note.content
            ));
            if let Some(proj) = &note.project {
                out.push_str(&format!("         Project: {}\n", proj));
            }
        }
    }

    out
}

fn status_str(status: &TodoStatus) -> &str {
    status.as_str()
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::format_results;
    use crate::commands::search::SearchResults;
    use crate::models::{Todo, TodoStatus};
    use chrono::Utc;

    #[test]
    fn format_results__omits_empty_notes_section() {
        let todo = Todo {
            id: Some("todo:abc12345".into()),
            uuid: "11111111-2222-3333-4444-555555555555".into(),
            content: "Hit".into(),
            status: TodoStatus::Pending,
            priority: 0,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            completed_at: None,
            due_date: None,
            project: None,
            project_path: None,
            file_path: None,
            tags: vec![],
            metadata: None,
            blocks: vec![],
            blocked_by: vec![],
        };
        let results = SearchResults {
            todos: vec![todo],
            notes: vec![],
            query: "Hit".to_string(),
        };
        let out = format_results(&results);
        assert!(out.contains("abc12345"), "todo id must show:\n{out}");
        assert!(
            !out.contains("Notes (0)"),
            "empty section must be omitted:\n{out}"
        );
    }
}
