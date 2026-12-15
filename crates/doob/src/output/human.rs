use crate::models::{Todo, TodoStatus};

pub fn format_todos(todos: &[Todo]) -> String {
    if todos.is_empty() {
        return "No todos found".to_string();
    }

    let mut output = String::new();
    for todo in todos {
        // Show the usable id (not a positional ordinal — `1.` cannot
        // be passed to complete/remove), and only show priority when
        // set: `(priority: 0)` on every default row is pure noise.
        let prio = if todo.priority > 0 {
            format!(" (priority: {})", todo.priority)
        } else {
            String::new()
        };
        output.push_str(&format!(
            "{} [{}] {}{}\n",
            super::display_id(todo.id.as_ref(), &todo.uuid),
            status_str(&todo.status),
            todo.content,
            prio
        ));

        if let Some(proj) = &todo.project {
            output.push_str(&format!("   Project: {}\n", proj));
        }

        if let Some(due) = super::due_line(todo) {
            output.push_str(&due);
        }

        if let Some(file) = &todo.file_path {
            output.push_str(&format!("   File: {}\n", file));
        }

        if !todo.tags.is_empty() {
            output.push_str(&format!("   Tags: {}\n", todo.tags.join(", ")));
        }
    }

    output
}

fn status_str(status: &TodoStatus) -> &str {
    status.as_str()
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::format_todos;
    use chrono::Utc;
    use doob_core::models::Todo;

    #[test]
    fn format_todos__shows_id_and_due_not_bare_priority_zero() {
        let t = Todo {
            id: Some("todo:abc12345".into()),
            uuid: "11111111-2222-3333-4444-555555555555".into(),
            content: "Task".into(),
            status: crate::models::TodoStatus::Pending,
            priority: 0,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            completed_at: None,
            due_date: Some(Utc::now() - chrono::Duration::days(1)),
            project: None,
            project_path: None,
            file_path: None,
            tags: vec![],
            metadata: None,
            blocks: vec![],
            blocked_by: vec![],
        };
        let out = format_todos(&[t]);
        assert!(out.contains("abc12345"), "must show usable id:\n{out}");
        assert!(out.contains("OVERDUE"), "must flag overdue:\n{out}");
        assert!(
            !out.contains("priority: 0"),
            "zero priority is noise:\n{out}"
        );
    }
}
