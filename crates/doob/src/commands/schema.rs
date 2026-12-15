//! Machine-readable CLI manifest printed by `doob schema`.
//!
//! Agents use this for discovery, so it must mirror `cli.rs`
//! exactly: every subcommand, every parameter, positional params
//! with an empty `flag`, and `json_output` matching what `main.rs`
//! actually honors. The drift test at the bottom of this file
//! guards the command set; when adding a clap command/flag, update
//! this manifest in the same commit.

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct CliManifest {
    pub name: String,
    pub version: String,
    pub commands: Vec<CommandSchema>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CommandSchema {
    /// Flat command name, e.g. "todo list", "todo add", "note add"
    pub name: String,
    pub description: String,
    pub params: Vec<ParamSchema>,
    /// true if the command supports --json output
    pub json_output: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ParamSchema {
    pub name: String,
    pub flag: String,
    pub required: bool,
    pub description: String,
    #[serde(rename = "type")]
    pub ty: String,
}

pub fn build_manifest() -> CliManifest {
    // Compact constructor for the entries added after the original
    // hand-written list; keeps new commands one line per param.
    let p = |name: &str, flag: &str, required: bool, description: &str, ty: &str| ParamSchema {
        name: name.to_string(),
        flag: flag.to_string(),
        required,
        description: description.to_string(),
        ty: ty.to_string(),
    };
    CliManifest {
        name: "doob".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        commands: vec![
            CommandSchema {
                name: "todo add".to_string(),
                description: "Add one or more todos".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "content".to_string(),
                        flag: "".to_string(),
                        required: true,
                        description: "Task description(s)".to_string(),
                        ty: "array".to_string(),
                    },
                    ParamSchema {
                        name: "priority".to_string(),
                        flag: "--priority".to_string(),
                        required: false,
                        description: "Priority level".to_string(),
                        ty: "string".to_string(),
                    },
                    ParamSchema {
                        name: "project".to_string(),
                        flag: "--project".to_string(),
                        required: false,
                        description: "Project name".to_string(),
                        ty: "string".to_string(),
                    },
                    p("file", "--file", false, "File path", "string"),
                    ParamSchema {
                        name: "tags".to_string(),
                        flag: "--tags".to_string(),
                        required: false,
                        description: "Comma-separated tags".to_string(),
                        ty: "string".to_string(),
                    },
                    ParamSchema {
                        name: "blocks".to_string(),
                        flag: "--blocks".to_string(),
                        required: false,
                        description: "UUIDs this todo blocks".to_string(),
                        ty: "string".to_string(),
                    },
                    ParamSchema {
                        name: "blocked_by".to_string(),
                        flag: "--blocked-by".to_string(),
                        required: false,
                        description: "UUIDs that block this todo".to_string(),
                        ty: "string".to_string(),
                    },
                ],
            },
            CommandSchema {
                name: "todo list".to_string(),
                description: "List todos".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "status".to_string(),
                        flag: "--status".to_string(),
                        required: false,
                        description: "Filter by status".to_string(),
                        ty: "string".to_string(),
                    },
                    ParamSchema {
                        name: "project".to_string(),
                        flag: "--project".to_string(),
                        required: false,
                        description: "Filter by project".to_string(),
                        ty: "string".to_string(),
                    },
                    ParamSchema {
                        name: "limit".to_string(),
                        flag: "--limit".to_string(),
                        required: false,
                        description: "Max results".to_string(),
                        ty: "integer".to_string(),
                    },
                ],
            },
            CommandSchema {
                name: "todo complete".to_string(),
                description: "Complete one or more todos".to_string(),
                json_output: true,
                params: vec![ParamSchema {
                    name: "ids".to_string(),
                    flag: "".to_string(),
                    required: true,
                    description: "Todo ID(s)".to_string(),
                    ty: "array".to_string(),
                }],
            },
            CommandSchema {
                name: "todo undo".to_string(),
                description: "Undo completion — mark todos as pending".to_string(),
                json_output: true,
                params: vec![ParamSchema {
                    name: "ids".to_string(),
                    flag: "".to_string(),
                    required: true,
                    description: "Todo ID(s)".to_string(),
                    ty: "array".to_string(),
                }],
            },
            CommandSchema {
                name: "todo remove".to_string(),
                description: "Remove todos".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "ids".to_string(),
                        flag: "".to_string(),
                        required: true,
                        description: "Todo ID(s)".to_string(),
                        ty: "array".to_string(),
                    },
                    p("yes", "--yes", false, "Skip confirmation prompt", "boolean"),
                ],
            },
            CommandSchema {
                name: "todo due".to_string(),
                description: "Set or clear due date for a todo".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "id".to_string(),
                        flag: "".to_string(),
                        required: true,
                        description: "Todo ID".to_string(),
                        ty: "string".to_string(),
                    },
                    ParamSchema {
                        name: "date".to_string(),
                        flag: "".to_string(),
                        required: false,
                        description: "Due date (YYYY-MM-DD or 'clear')".to_string(),
                        ty: "string".to_string(),
                    },
                ],
            },
            CommandSchema {
                name: "todo deps".to_string(),
                description: "Show dependency chain for a todo".to_string(),
                json_output: true,
                params: vec![ParamSchema {
                    name: "id".to_string(),
                    flag: "".to_string(),
                    required: true,
                    description: "Todo UUID".to_string(),
                    ty: "string".to_string(),
                }],
            },
            CommandSchema {
                name: "note add".to_string(),
                description: "Add one or more notes".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "content".to_string(),
                        flag: "".to_string(),
                        required: true,
                        description: "Note content".to_string(),
                        ty: "array".to_string(),
                    },
                    ParamSchema {
                        name: "project".to_string(),
                        flag: "--project".to_string(),
                        required: false,
                        description: "Project name".to_string(),
                        ty: "string".to_string(),
                    },
                    p("file", "--file", false, "File path", "string"),
                    ParamSchema {
                        name: "tags".to_string(),
                        flag: "--tags".to_string(),
                        required: false,
                        description: "Comma-separated tags".to_string(),
                        ty: "string".to_string(),
                    },
                ],
            },
            CommandSchema {
                name: "note list".to_string(),
                description: "List notes".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "project".to_string(),
                        flag: "--project".to_string(),
                        required: false,
                        description: "Filter by project".to_string(),
                        ty: "string".to_string(),
                    },
                    p("limit", "--limit", false, "Max results", "integer"),
                ],
            },
            CommandSchema {
                name: "note remove".to_string(),
                description: "Remove notes".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "ids".to_string(),
                        flag: "".to_string(),
                        required: true,
                        description: "Note ID(s)".to_string(),
                        ty: "array".to_string(),
                    },
                    p("yes", "--yes", false, "Skip confirmation prompt", "boolean"),
                ],
            },
            CommandSchema {
                name: "search".to_string(),
                description: "Full-text search across todos and notes".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "query".to_string(),
                        flag: "".to_string(),
                        required: true,
                        description: "Search query".to_string(),
                        ty: "string".to_string(),
                    },
                    ParamSchema {
                        name: "type".to_string(),
                        flag: "--type".to_string(),
                        required: false,
                        description: "Filter by type: todo, note, or all".to_string(),
                        ty: "string".to_string(),
                    },
                    ParamSchema {
                        name: "project".to_string(),
                        flag: "--project".to_string(),
                        required: false,
                        description: "Filter by project".to_string(),
                        ty: "string".to_string(),
                    },
                ],
            },
            CommandSchema {
                name: "stats".to_string(),
                description: "Analytics and statistics".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "project".to_string(),
                        flag: "--project".to_string(),
                        required: false,
                        description: "Filter by project".to_string(),
                        ty: "string".to_string(),
                    },
                    ParamSchema {
                        name: "window".to_string(),
                        flag: "--window".to_string(),
                        required: false,
                        description: "Time window in days".to_string(),
                        ty: "integer".to_string(),
                    },
                ],
            },
            CommandSchema {
                name: "handoff list".to_string(),
                description: "List handoff items".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "project".to_string(),
                        flag: "--project".to_string(),
                        required: false,
                        description: "Filter by project".to_string(),
                        ty: "string".to_string(),
                    },
                    ParamSchema {
                        name: "status".to_string(),
                        flag: "--status".to_string(),
                        required: false,
                        description: "Filter by status".to_string(),
                        ty: "string".to_string(),
                    },
                ],
            },
            CommandSchema {
                name: "handoff sync".to_string(),
                description: "Bidirectional sync with HANDOFF.yaml".to_string(),
                json_output: true,
                params: vec![ParamSchema {
                    name: "file".to_string(),
                    flag: "--file".to_string(),
                    required: true,
                    description: "Path to HANDOFF.yaml".to_string(),
                    ty: "string".to_string(),
                }],
            },
            CommandSchema {
                name: "archive list".to_string(),
                description: "List archived todos".to_string(),
                json_output: true,
                params: vec![
                    ParamSchema {
                        name: "project".to_string(),
                        flag: "--project".to_string(),
                        required: false,
                        description: "Filter by project".to_string(),
                        ty: "string".to_string(),
                    },
                    p("limit", "--limit", false, "Max results", "integer"),
                ],
            },
            CommandSchema {
                name: "todo update".to_string(),
                description: "Update fields of an existing todo in place".to_string(),
                json_output: true,
                params: vec![
                    p("id", "", true, "Todo UUID or todo:<id> format", "string"),
                    p("priority", "--priority", false, "Priority (0-5)", "integer"),
                    p(
                        "status",
                        "--status",
                        false,
                        "Status: pending | in_progress | completed | cancelled",
                        "string",
                    ),
                    p("project", "--project", false, "Project name", "string"),
                    p(
                        "tags",
                        "--tags",
                        false,
                        "Comma-separated tags (replaces existing tags)",
                        "string",
                    ),
                    p(
                        "content",
                        "--content",
                        false,
                        "New todo description",
                        "string",
                    ),
                ],
            },
            CommandSchema {
                name: "todo gh-sync".to_string(),
                description: "Sync todos to GitHub issues".to_string(),
                json_output: true,
                params: vec![
                    p(
                        "uuid",
                        "--uuid",
                        false,
                        "Sync a single todo by UUID",
                        "string",
                    ),
                    p(
                        "execute",
                        "--execute",
                        false,
                        "Actually perform the sync (default is dry-run preview)",
                        "boolean",
                    ),
                    p(
                        "force",
                        "--force",
                        false,
                        "Re-sync todos already in state file",
                        "boolean",
                    ),
                    p(
                        "action",
                        "--action",
                        false,
                        "Action hint: add, complete, or remove",
                        "string",
                    ),
                ],
            },
            CommandSchema {
                name: "kan".to_string(),
                description: "Visual kanban board of todos".to_string(),
                json_output: false,
                params: vec![
                    p("project", "--project", false, "Filter by project", "string"),
                    p(
                        "status",
                        "--status",
                        false,
                        "Filter by status (comma-separated)",
                        "string",
                    ),
                ],
            },
            CommandSchema {
                name: "archive run".to_string(),
                description: "Move old completed/cancelled todos to archive".to_string(),
                json_output: true,
                params: vec![
                    p(
                        "older_than",
                        "--older-than",
                        false,
                        "Archive todos older than N days",
                        "integer",
                    ),
                    p(
                        "apply",
                        "--apply",
                        false,
                        "Actually perform the move (default is dry-run preview)",
                        "boolean",
                    ),
                    p("project", "--project", false, "Filter by project", "string"),
                ],
            },
            CommandSchema {
                name: "handoff add-extra".to_string(),
                description: "Append an extra entry to a handoff item".to_string(),
                json_output: true,
                params: vec![
                    p(
                        "handoff_id",
                        "",
                        true,
                        "Handoff item ID (e.g. cci-7)",
                        "string",
                    ),
                    p(
                        "type",
                        "--type",
                        true,
                        "Entry type: note, blocker, decision, discovery, escalation",
                        "string",
                    ),
                    p("note", "--note", true, "Note text", "string"),
                ],
            },
            CommandSchema {
                name: "handoff update-status".to_string(),
                description: "Update the status of a handoff item".to_string(),
                json_output: true,
                params: vec![
                    p(
                        "handoff_id",
                        "",
                        true,
                        "Handoff item ID (e.g. doob-1)",
                        "string",
                    ),
                    p(
                        "status",
                        "",
                        true,
                        "New status: open, done, parked, blocked",
                        "string",
                    ),
                ],
            },
            CommandSchema {
                name: "watch".to_string(),
                description: "Live-updating kanban board".to_string(),
                json_output: false,
                params: vec![
                    p("project", "--project", false, "Filter by project", "string"),
                    p(
                        "status",
                        "--status",
                        false,
                        "Filter by status (comma-separated)",
                        "string",
                    ),
                    p(
                        "interval",
                        "--interval",
                        false,
                        "Refresh interval in seconds",
                        "integer",
                    ),
                ],
            },
            CommandSchema {
                name: "tui".to_string(),
                description: "Launch the doobdash TUI dashboard".to_string(),
                json_output: false,
                params: vec![p(
                    "file",
                    "--file",
                    false,
                    "Path to HANDOFF.yaml (auto-detected if omitted)",
                    "string",
                )],
            },
            CommandSchema {
                name: "schema".to_string(),
                description: "Print machine-readable JSON manifest of all commands and params"
                    .to_string(),
                json_output: false,
                params: vec![],
            },
        ],
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[test]
    fn manifest_serializes_to_json() {
        let manifest = build_manifest();
        let json = serde_json::to_string(&manifest).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["name"], "doob");
        assert!(v["commands"].as_array().unwrap().len() > 5);
    }

    #[test]
    fn todo_list_command_present() {
        let manifest = build_manifest();
        let cmd = manifest
            .commands
            .iter()
            .find(|c| c.name == "todo list")
            .unwrap();
        assert!(cmd.params.iter().any(|p| p.name == "status"));
        assert!(cmd.params.iter().any(|p| p.name == "project"));
    }

    #[test]
    fn manifest__covers_all_commands_and_params() {
        let m = build_manifest();
        let names: Vec<&str> = m.commands.iter().map(|c| c.name.as_str()).collect();
        for expected in [
            "todo add",
            "todo list",
            "todo complete",
            "todo undo",
            "todo remove",
            "todo due",
            "todo update",
            "todo deps",
            "todo gh-sync",
            "note add",
            "note list",
            "note remove",
            "kan",
            "search",
            "stats",
            "archive run",
            "archive list",
            "handoff sync",
            "handoff list",
            "handoff add-extra",
            "handoff update-status",
            "watch",
            "tui",
            "schema",
        ] {
            assert!(
                names.contains(&expected),
                "manifest missing command {expected}"
            );
        }
        let add = m.commands.iter().find(|c| c.name == "todo add").unwrap();
        assert!(
            add.params.iter().any(|p| p.name == "file"),
            "todo add must list --file"
        );
        assert!(
            add.params
                .iter()
                .all(|p| p.name != "content" || p.flag.is_empty()),
            "content is positional, flag must be empty"
        );
    }

    #[test]
    fn schema_command_outputs_valid_json() {
        let manifest = build_manifest();
        let json = serde_json::to_string_pretty(&manifest).unwrap();
        let back: CliManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(back.name, "doob");
        assert!(!back.version.is_empty());
    }
}
