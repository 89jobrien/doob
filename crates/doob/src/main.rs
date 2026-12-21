//! `doob` binary — composition root.
//!
//! The only place that knows about concrete adapters: it selects the
//! backend (compile-time features), wires it behind the `doob-core`
//! ports, and dispatches each CLI command to a handler in
//! `doob::commands`. Errors propagate as `anyhow` chains into
//! `miette` reports (see `install_report_hook`); exit codes come from
//! `doob_core::error::ExitCode`. Handlers must honor `--json` on
//! *every* command, mutating ones included — agents parse stdout.

mod error;

use doob::cache;
use error::ExitCode;
use std::io::IsTerminal;
use std::process;

use anyhow::{Context, Result};
use clap::Parser;
use doob::cli::{ArchiveAction, Cli, Commands, HandoffAction, NoteAction, TodoAction};
use doob::{commands, output};

/// Install the miette graphical handler theme.
///
/// Fancy unicode/box-drawing output is for interactive terminals only:
/// when stderr is piped (scripts, agents, CI logs) or `NO_COLOR` is set,
/// fall back to the plain unicode-no-color theme so logs stay parseable
/// and paste cleanly. The default (tty, no NO_COLOR) keeps colors.
fn install_report_hook() {
    if !std::io::stderr().is_terminal() || std::env::var_os("NO_COLOR").is_some() {
        let _ = miette::set_hook(Box::new(|_| {
            Box::new(miette::GraphicalReportHandler::new_themed(
                miette::GraphicalTheme::unicode_nocolor(),
            ))
        }));
    }
}

/// Guard for destructive removals.
///
/// Removal is permanent (no trash, no undo), so it requires either
/// `--yes` or an interactive confirmation. Non-interactive callers
/// (scripts, agents, pipes) without `--yes` are refused with a
/// diagnostic pointing at the flag — silently deleting on a
/// mistyped id list is the failure this prevents.
fn confirm_destructive(count: usize, yes: bool, label: &str) -> Result<()> {
    if yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        return Err(doob::error::DoobError::InvalidInput {
            message: format!(
                "refusing to remove {count} {label}(s) without --yes in non-interactive mode"
            ),
        }
        .into());
    }
    eprint!("Remove {count} {label}(s)? [y/N] ");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    if matches!(line.trim().to_lowercase().as_str(), "y" | "yes") {
        Ok(())
    } else {
        Err(doob::error::DoobError::InvalidInput {
            message: "aborted by user".to_string(),
        }
        .into())
    }
}

/// Print a value as pretty JSON on stdout (the `--json` contract:
/// stdout is machine-parseable whenever this is used).
fn print_json<T: serde::Serialize>(value: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

/// Machine-readable error payload for `--json` mode (stderr).
///
/// Contract for agents: `error.kind` is a stable kebab-case string,
/// `error.exit_code` mirrors the process exit code, `error.message`
/// is the full anyhow chain. Human (miette) rendering stays the
/// default when `--json` is not set.
fn json_error_payload(err: &anyhow::Error, code: &ExitCode) -> serde_json::Value {
    let kind = err
        .chain()
        .find_map(|cause| cause.downcast_ref::<doob::error::DoobError>())
        .map(|typed| typed.kind())
        .unwrap_or_else(|| code.kind());
    serde_json::json!({
        "error": {
            "kind": kind,
            "exit_code": *code as i32,
            "message": format!("{err:#}"),
        }
    })
}

#[tokio::main]
async fn main() {
    install_report_hook();
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli.command, json, cli.db).await {
        Ok(()) => process::exit(ExitCode::Success as i32),
        Err(e) => {
            let code = ExitCode::from_error(&e);
            if json {
                // Keep stdout clean (it may hold a partial JSON result)
                // and emit the error document on stderr.
                eprintln!(
                    "{}",
                    serde_json::to_string_pretty(&json_error_payload(&e, &code))
                        .unwrap_or_else(|_| format!(r#"{{"error":{{"message":"{e:#}"}}}}"#))
                );
            } else {
                // Preserve the full anyhow chain (contexts + typed
                // DoobError sources) instead of flattening it to a string:
                // miette renders each cause with its diagnostic code/help.
                // `error::report` bridges anyhow -> miette (see doob-core).
                eprintln!("{:?}", error::report(e));
            }
            process::exit(code as i32);
        }
    }
}

// qual:allow(iosp) reason: "CLI dispatch root — inherently mixes routing with calls"
async fn run(command: Commands, json: bool, db_path: Option<String>) -> Result<()> {
    // `schema` is pure static data — answer it before opening any
    // database. Agents use it for CLI discovery precisely when the
    // DB may be broken/unconfigured; requiring a working connection
    // first defeated the purpose.
    if matches!(command, Commands::Schema) {
        let manifest = doob::commands::schema::build_manifest();
        println!("{}", serde_json::to_string_pretty(&manifest)?);
        return Ok(());
    }

    // Backend selection: SQLite when compiled with --features sqlite,
    // SurrealDB when compiled with --features surrealdb (default).
    #[cfg(feature = "sqlite")]
    let (repo_box, handoff_repo_box, archive_repo_box) = {
        let conn = doob_sqlite::create_connection(db_path.as_deref())?;
        let repo = doob_sqlite::TodoRepositoryImpl::new(conn.clone());
        let handoff = doob_sqlite::HandoffRepositoryImpl::new(conn.clone());
        let archive = doob_sqlite::ArchiveRepositoryImpl::new(conn.clone());
        (
            Box::new(repo) as Box<dyn doob_core::ports::TodoRepository>,
            Box::new(handoff) as Box<dyn doob_core::ports::HandoffRepository>,
            Some(Box::new(archive) as Box<dyn doob_core::ports::ArchiveRepository>),
        )
    };

    #[cfg(all(feature = "surrealdb", not(feature = "sqlite")))]
    let (repo_box, handoff_repo_box, archive_repo_box) = {
        let db_conn = doob_surrealdb::create_connection(db_path.as_deref()).await?;
        let repo = doob_surrealdb::TodoRepositoryImpl::new(db_conn.clone());
        let handoff = doob_surrealdb::HandoffRepositoryImpl::new(db_conn.clone());
        let archive = doob_surrealdb::ArchiveRepositoryImpl::new(db_conn.clone());
        (
            Box::new(repo) as Box<dyn doob_core::ports::TodoRepository>,
            Box::new(handoff) as Box<dyn doob_core::ports::HandoffRepository>,
            Some(Box::new(archive) as Box<dyn doob_core::ports::ArchiveRepository>),
        )
    };

    #[cfg(not(any(feature = "sqlite", feature = "surrealdb")))]
    compile_error!("Enable either the 'sqlite' or 'surrealdb' feature");

    let repo: &dyn doob_core::ports::TodoRepository = repo_box.as_ref();
    let handoff_repo: &dyn doob_core::ports::HandoffRepository = handoff_repo_box.as_ref();

    match command {
        Commands::Todo { action } => match action {
            TodoAction::Add {
                content,
                priority,
                project,
                file,
                tags,
                blocks,
                blocked_by,
            } => {
                let todos =
                    commands::add::execute(repo, content, priority, project, file, tags).await?;

                let blocks_list = blocks.unwrap_or_default();
                let blocked_by_list = blocked_by.unwrap_or_default();
                // Link deps AFTER reporting: the todos already exist when
                // linking fails, so propagating the error first would
                // tell the user "add failed" about rows that were
                // created. Capture the result, report, then surface it.
                let deps_result =
                    commands::deps::apply_batch_deps(repo, &todos, &blocks_list, &blocked_by_list)
                        .await;

                if json {
                    // Agents need the created ids/uuids — the human
                    // checkmarks alone force a racy re-list to find them.
                    print_json(&serde_json::json!({
                        "count": todos.len(),
                        "todos": &todos,
                    }))?;
                } else {
                    for todo in &todos {
                        println!("✓ Created todo: {}", todo.content);
                    }
                }
                deps_result?;

                cache::refresh(repo).await;
                Ok(())
            }
            TodoAction::List {
                status,
                project,
                limit,
            } => {
                let todos = commands::list::execute(repo, status, project, limit).await?;

                if json {
                    println!("{}", output::format_json(&todos)?);
                } else {
                    println!("{}", output::format_human(&todos));
                }

                Ok(())
            }
            TodoAction::Complete { ids } => {
                let count = commands::complete::execute(repo, ids).await?;
                if json {
                    print_json(&serde_json::json!({ "count": count }))?;
                } else {
                    println!("✓ Completed {} todo(s)", count);
                }
                cache::refresh(repo).await;
                Ok(())
            }
            TodoAction::Remove { ids, yes } => {
                confirm_destructive(ids.len(), yes, "todo")?;
                let count = commands::remove::execute(repo, ids).await?;
                if json {
                    print_json(&serde_json::json!({ "count": count }))?;
                } else {
                    println!("✓ Removed {} todo(s)", count);
                }
                cache::refresh(repo).await;
                Ok(())
            }
            TodoAction::Due { id, date } => {
                commands::due::execute(repo, id.clone(), date.clone()).await?;
                if json {
                    print_json(&serde_json::json!({ "id": id, "due_date": date }))?;
                } else if let Some(d) = date {
                    if d.to_lowercase() == "clear" {
                        println!("✓ Cleared due date for todo: {}", id);
                    } else {
                        println!("✓ Set due date for todo {}: {}", id, d);
                    }
                } else {
                    println!("✓ Cleared due date for todo: {}", id);
                }
                cache::refresh(repo).await;
                Ok(())
            }
            TodoAction::Undo { ids } => {
                let count = commands::undo::execute(repo, ids).await?;
                if json {
                    print_json(&serde_json::json!({ "count": count }))?;
                } else {
                    println!("✓ Undid completion for {} todo(s)", count);
                }
                cache::refresh(repo).await;
                Ok(())
            }
            TodoAction::Update {
                id,
                priority,
                status,
                project,
                tags,
                content,
            } => {
                let fields = commands::update::UpdateFields {
                    priority,
                    status,
                    project,
                    tags,
                    content,
                };
                let todo = commands::update::execute(repo, id, fields).await?;
                if json {
                    print_json(&serde_json::json!({ "todo": &todo }))?;
                } else {
                    println!("✓ Updated todo: {}", todo.content);
                }
                cache::refresh(repo).await;
                Ok(())
            }
            TodoAction::Deps { id } => {
                let view = commands::deps::execute(repo, id).await?;
                if json {
                    println!("{}", output::deps_json(&view)?);
                } else {
                    println!("{}", output::deps_human(&view));
                }
                Ok(())
            }
            TodoAction::GhSync {
                uuid,
                execute: do_execute,
                force,
                action,
            } => {
                commands::gh_sync::execute(
                    repo,
                    commands::gh_sync::GhSyncOptions {
                        uuid,
                        dry_run: !do_execute,
                        force,
                        action,
                        json,
                    },
                )
                .await?;
                Ok(())
            }
        },

        Commands::Note { action } => match action {
            NoteAction::Add {
                content,
                project,
                file,
                tags,
            } => {
                let notes =
                    commands::note::add::execute(repo, content, project, file, tags).await?;

                if json {
                    print_json(&serde_json::json!({
                        "count": notes.len(),
                        "notes": &notes,
                    }))?;
                } else {
                    for note in &notes {
                        println!("✓ Created note: {}", note.content);
                    }
                }

                Ok(())
            }
            NoteAction::List { project, limit } => {
                let notes = commands::note::list::execute(repo, project, limit).await?;

                if json {
                    println!("{}", output::format_notes_json(&notes)?);
                } else {
                    println!("{}", output::format_notes_human(&notes));
                }

                Ok(())
            }
            NoteAction::Remove { ids, yes } => {
                confirm_destructive(ids.len(), yes, "note")?;
                let count = commands::note::remove::execute(repo, ids).await?;
                if json {
                    print_json(&serde_json::json!({ "count": count }))?;
                } else {
                    println!("✓ Removed {} note(s)", count);
                }
                Ok(())
            }
        },

        Commands::Kan { project, status } => {
            let status_filter = commands::kan::parse_statuses(&status.unwrap_or_default())?;

            let (todos, filter) = commands::kan::execute(repo, project, status_filter).await?;

            let board = output::kanban::render_board(&todos, filter.as_deref());
            print!("{}", board);

            Ok(())
        }

        Commands::Search {
            query,
            search_type,
            project,
        } => {
            let results =
                commands::search::execute(repo, query.clone(), search_type, project).await?;
            if json {
                println!("{}", output::search_json::format_results(&results, &query)?);
            } else {
                println!("{}", output::search_human::format_results(&results));
            }
            Ok(())
        }

        Commands::Stats { project, window } => {
            let stats = commands::stats::execute(repo, project, window).await?;
            if json {
                println!("{}", output::stats_json::format_stats(&stats)?);
            } else {
                println!("{}", output::stats_human::format_stats(&stats));
            }
            Ok(())
        }

        Commands::Archive { action } => {
            let archive_repo = archive_repo_box.as_ref().ok_or_else(|| {
                // Defensive: every compiled backend provides an archive repo.
                anyhow::anyhow!("archive backend unavailable in this build")
            })?;
            let archive_repo: &dyn doob_core::ports::ArchiveRepository = archive_repo.as_ref();
            match action {
                ArchiveAction::Run {
                    older_than,
                    apply,
                    project,
                } => {
                    let result =
                        commands::archive::run::execute(archive_repo, older_than, apply, project)
                            .await?;
                    if json {
                        println!("{}", output::archive_json::format_run_result(&result)?);
                    } else {
                        println!("{}", output::archive_human::format_run_result(&result));
                    }
                    Ok(())
                }
                ArchiveAction::List { project, limit } => {
                    let archived =
                        commands::archive::list::execute(archive_repo, project, limit).await?;
                    if json {
                        println!("{}", output::archive_json::format_list(&archived)?);
                    } else {
                        println!("{}", output::archive_human::format_list(&archived));
                    }
                    Ok(())
                }
            }
        }

        Commands::Handoff { action } => match action {
            HandoffAction::Sync { file } => {
                let summary = commands::handoff::sync::execute(handoff_repo, &file).await?;
                if json {
                    println!("{}", output::handoff_json::format_sync_summary(&summary));
                } else {
                    print!("{}", output::handoff_human::format_sync_summary(&summary));
                }
                Ok(())
            }
            HandoffAction::List { project, status } => {
                let items = commands::handoff::list::execute(handoff_repo, project, status).await?;
                if json {
                    println!("{}", output::handoff_json::format_list(&items));
                } else {
                    print!("{}", output::handoff_human::format_list(&items));
                }
                Ok(())
            }
            HandoffAction::AddExtra {
                handoff_id,
                entry_type,
                note,
            } => {
                commands::handoff::add_extra::execute(
                    handoff_repo,
                    handoff_id.clone(),
                    entry_type,
                    note,
                )
                .await?;
                if json {
                    print_json(&serde_json::json!({
                        "handoff_id": handoff_id,
                        "status": "extra-added",
                    }))?;
                } else {
                    println!("✓ Added extra to {}", handoff_id);
                }
                Ok(())
            }
            HandoffAction::UpdateStatus { handoff_id, status } => {
                commands::handoff::update_status::execute(
                    handoff_repo,
                    handoff_id.clone(),
                    status.clone(),
                )
                .await?;
                if json {
                    print_json(&serde_json::json!({
                        "handoff_id": handoff_id,
                        "status": status,
                    }))?;
                } else {
                    println!("✓ Updated {} status to {}", handoff_id, status);
                }
                Ok(())
            }
        },

        Commands::Watch {
            project,
            status,
            interval,
        } => {
            let status_filter = commands::kan::parse_statuses(&status.unwrap_or_default())?;
            commands::watch::execute(repo, project, status_filter, interval).await?;
            Ok(())
        }

        Commands::Tui { file } => {
            let mut cmd = std::process::Command::new("doobdash");
            if let Some(f) = file {
                cmd.arg(f);
            }
            let status = cmd
                .status()
                .context("Failed to launch doobdash — is it installed?")?;
            if !status.success() {
                anyhow::bail!("doobdash exited with: {}", status);
            }
            Ok(())
        }

        // `Commands::Schema` is handled before backend connection
        // setup above and never reaches this dispatch.
        Commands::Schema => unreachable!("schema handled before DB connection"),
    }
}
