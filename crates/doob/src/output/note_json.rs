use crate::models::Note;
use serde_json::json;

pub fn format_notes(notes: &[Note]) -> Result<String, serde_json::Error> {
    let output = json!({
        "count": notes.len(),
        "notes": notes
    });

    serde_json::to_string_pretty(&output)
}
