use crate::models::Todo;
use serde_json::json;

pub fn format_todos(todos: &[Todo]) -> Result<String, serde_json::Error> {
    let output = json!({
        "count": todos.len(),
        "todos": todos
    });

    serde_json::to_string_pretty(&output)
}
