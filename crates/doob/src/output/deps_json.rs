use crate::commands::deps::DepsView;
use serde_json::json;

pub fn format_deps(view: &DepsView) -> Result<String, serde_json::Error> {
    let output = json!({
        "root": view.root,
        "blockers": view.blockers,
        "dependents": view.dependents,
    });
    serde_json::to_string_pretty(&output)
}
