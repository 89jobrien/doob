//! Error taxonomy for doob.
//!
//! Why typed errors instead of string matching: exit codes used to be
//! derived by substring-matching the top anyhow message, which misses
//! wrapped causes (`.context()` hides the source from `to_string()`).
//! [`DoobError`] variants implement `miette::Diagnostic`, so the CLI can
//! render a fancy report (error code, help text, source chain) via
//! `miette::Report`, and [`ExitCode`] is derived from the variant found
//! anywhere in the anyhow chain. The string walk remains only as a
//! fallback for third-party errors (rusqlite, surrealdb, std::io) that
//! were wrapped with `.context()` and carry no variant.

/// Typed domain errors. Adapters and commands return these (converted
/// into `anyhow::Error` at port boundaries, preserving downcast-ability)
/// instead of formatting sentinel strings.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum DoobError {
    /// A referenced todo record does not exist.
    #[error("todo not found: {id}")]
    #[diagnostic(
        code(doob::todo_not_found),
        help("run `doob todo list --json` to find valid todo ids")
    )]
    TodoNotFound {
        /// Record id or uuid the caller asked for.
        id: String,
    },

    /// A referenced note record does not exist.
    #[error("note not found: {id}")]
    #[diagnostic(
        code(doob::note_not_found),
        help("run `doob note list --json` to find valid note ids")
    )]
    NoteNotFound {
        /// Record id or uuid the caller asked for.
        id: String,
    },

    /// A referenced handoff item does not exist.
    #[error("handoff item not found: {id}")]
    #[diagnostic(code(doob::handoff_not_found))]
    HandoffNotFound {
        /// Handoff id (e.g. `doob-1`) the caller asked for.
        id: String,
    },

    /// User-supplied input failed validation.
    #[error("invalid input: {message}")]
    #[diagnostic(code(doob::invalid_input))]
    InvalidInput {
        /// Human-readable explanation of what is wrong with the input.
        message: String,
    },

    /// The storage backend failed (query error, constraint, lock, …).
    #[error("database error: {message}")]
    #[diagnostic(code(doob::database_error))]
    DatabaseError {
        /// Backend error message, preserved for diagnostics.
        message: String,
    },

    /// Input file failed to parse (YAML/TOML/JSON).
    #[error("failed to parse {path}: {message}")]
    #[diagnostic(code(doob::parse_error))]
    Parse {
        /// Path (or logical name) of the file that failed to parse.
        path: String,
        /// Parser error message.
        message: String,
    },

    /// Wrapper for std::io errors (missing files, permissions). The
    /// inner error stays in the source chain for the fancy report.
    #[error(transparent)]
    #[diagnostic(code(doob::io_error))]
    Io(#[from] std::io::Error),
}

impl DoobError {
    /// Stable machine-readable kind (kebab-case), used in `--json`
    /// error payloads. Part of the CLI contract: agents branch on
    /// these strings, so rename only with a documented breaking change.
    pub fn kind(&self) -> &'static str {
        match self {
            DoobError::TodoNotFound { .. } => "todo_not_found",
            DoobError::NoteNotFound { .. } => "note_not_found",
            DoobError::HandoffNotFound { .. } => "handoff_not_found",
            DoobError::InvalidInput { .. } => "invalid_input",
            DoobError::DatabaseError { .. } => "database_error",
            DoobError::Parse { .. } => "parse_error",
            DoobError::Io(_) => "io_error",
        }
    }

    /// Process exit code for this variant. This mapping is the single
    /// source of truth — `ExitCode::from_error` prefers it over strings.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            DoobError::TodoNotFound { .. }
            | DoobError::NoteNotFound { .. }
            | DoobError::HandoffNotFound { .. } => ExitCode::TodoNotFound,
            DoobError::InvalidInput { .. } => ExitCode::InvalidInput,
            DoobError::DatabaseError { .. } => ExitCode::DatabaseError,
            DoobError::Parse { .. } => ExitCode::ParseError,
            DoobError::Io(_) => ExitCode::IoError,
        }
    }
}

/// Bridge wrapper for anyhow chains that contain no typed [`DoobError`]
/// (e.g. a raw rusqlite/surrealdb error). Carries the full
/// colon-joined chain (`{err:#}`) so no context is lost in the report.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
#[error("{0}")]
#[diagnostic(code(doob::error))]
pub struct ChainedError(String);

/// Convert an anyhow error chain into a miette report for fancy printing.
///
/// Why not `Report::new(anyhow_err)` / `Report::from_err`? `anyhow::Error`
/// implements neither `miette::Diagnostic` nor `std::error::Error`, so
/// miette cannot wrap it directly. Instead: if the chain contains a
/// typed [`DoobError`], rebuild an owned copy of it (preserving its
/// diagnostic code/help) and re-attach each surrounding context layer
/// with `wrap_err`, innermost-first. The IO variant holds a
/// non-cloneable `std::io::Error`, so chains whose only typed cause is
/// IO fall through to the [`ChainedError`] bridge like untyped errors.
pub fn report(err: anyhow::Error) -> miette::Report {
    // Cloneable typed causes only; Io(_) is intentionally excluded.
    let clone_typed = |e: &DoobError| match e {
        DoobError::TodoNotFound { id } => Some(DoobError::TodoNotFound { id: id.clone() }),
        DoobError::NoteNotFound { id } => Some(DoobError::NoteNotFound { id: id.clone() }),
        DoobError::HandoffNotFound { id } => Some(DoobError::HandoffNotFound { id: id.clone() }),
        DoobError::InvalidInput { message } => Some(DoobError::InvalidInput {
            message: message.clone(),
        }),
        DoobError::DatabaseError { message } => Some(DoobError::DatabaseError {
            message: message.clone(),
        }),
        DoobError::Parse { path, message } => Some(DoobError::Parse {
            path: path.clone(),
            message: message.clone(),
        }),
        DoobError::Io(_) => None,
    };

    let chain: Vec<_> = err.chain().collect();
    let messages: Vec<String> = chain.iter().map(|cause| cause.to_string()).collect();
    let typed: Option<(usize, DoobError)> = chain.iter().enumerate().find_map(|(idx, cause)| {
        cause
            .downcast_ref::<DoobError>()
            .and_then(&clone_typed)
            .map(|owned| (idx, owned))
    });

    match typed {
        Some((idx, owned)) => {
            let mut report = miette::Report::new(owned);
            // Re-attach contexts inside-out so the outermost context
            // ends up as the outermost report layer.
            for ctx in messages[..idx].iter().rev() {
                report = report.wrap_err(ctx.clone());
            }
            report
        }
        None => miette::Report::new(ChainedError(format!("{err:#}"))),
    }
}

/// Process exit codes. Values are part of the CLI contract (agents and
/// shell scripts branch on them), so variants are numbered explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCode {
    Success = 0,
    TodoNotFound = 1,
    InvalidInput = 2,
    DatabaseError = 3,
    ContextError = 4,
    IoError = 5,
    ParseError = 6,
}

impl ExitCode {
    /// Coarse machine-readable kind for untyped errors (`--json`
    /// payloads); a typed [`DoobError`] in the chain wins over this.
    pub fn kind(&self) -> &'static str {
        match self {
            ExitCode::Success => "ok",
            ExitCode::TodoNotFound => "not_found",
            ExitCode::InvalidInput => "invalid_input",
            ExitCode::DatabaseError => "database_error",
            ExitCode::ContextError => "context_error",
            ExitCode::IoError => "io_error",
            ExitCode::ParseError => "parse_error",
        }
    }

    /// Derive the exit code for an anyhow error chain.
    ///
    /// Precedence: a [`DoobError`] variant anywhere in the chain wins
    /// (typed, unambiguous). Otherwise the whole chain's messages are
    /// substring-matched (legacy fallback for third-party errors).
    pub fn from_error(err: &anyhow::Error) -> Self {
        if let Some(typed) = err
            .chain()
            .find_map(|cause| cause.downcast_ref::<DoobError>())
        {
            return typed.exit_code();
        }

        let chain: Vec<String> = err.chain().map(|e| e.to_string().to_lowercase()).collect();
        let any = |needle: &str| chain.iter().any(|m| m.contains(needle));

        if any("permission denied") || any("no such file") || any("os error") {
            ExitCode::IoError
        } else if any("failed to parse") || any("unexpected token") {
            ExitCode::ParseError
        } else if any("not found") {
            ExitCode::TodoNotFound
        } else if any("invalid") {
            ExitCode::InvalidInput
        } else if any("context") {
            ExitCode::ContextError
        } else {
            // Covers database/connection/surreal errors and unknown errors
            ExitCode::DatabaseError
        }
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::ExitCode;
    use anyhow::anyhow;

    #[test]
    fn exit_code__from_not_found_error() {
        let err = anyhow!("Todo not found: todo:abc");
        assert!(matches!(ExitCode::from_error(&err), ExitCode::TodoNotFound));
    }

    #[test]
    fn exit_code__from_invalid_error() {
        let err = anyhow!("Invalid date format: 'foo'");
        assert!(matches!(ExitCode::from_error(&err), ExitCode::InvalidInput));
    }

    #[test]
    fn exit_code__from_generic_error_falls_back_to_database_error() {
        let err = anyhow!("connection refused");
        assert!(matches!(
            ExitCode::from_error(&err),
            ExitCode::DatabaseError
        ));
    }

    #[test]
    fn exit_code__io_error_is_not_database_error() {
        let err = anyhow!("No such file or directory (os error 2)");
        assert!(matches!(ExitCode::from_error(&err), ExitCode::IoError));
    }

    #[test]
    fn exit_code__parse_error_is_not_database_error() {
        let err = anyhow!("failed to parse yaml: unexpected token at line 3");
        assert!(matches!(ExitCode::from_error(&err), ExitCode::ParseError));
    }

    #[test]
    fn exit_code__permission_denied_is_io_error() {
        let err = anyhow!("permission denied on /foo");
        assert!(matches!(ExitCode::from_error(&err), ExitCode::IoError));
    }

    #[test]
    fn exit_code__parse_error_is_parse_error() {
        let err = anyhow!("failed to parse yaml");
        assert!(matches!(ExitCode::from_error(&err), ExitCode::ParseError));
    }

    #[test]
    fn exit_code__wrapped_io_error_is_io_error() {
        let err = anyhow::anyhow!("No such file or directory (os error 2)")
            .context("Cannot read HANDOFF.yaml");
        assert!(matches!(ExitCode::from_error(&err), ExitCode::IoError));
    }

    #[test]
    fn exit_code__from_doob_error_variant() {
        use super::DoobError;
        let err: anyhow::Error = DoobError::TodoNotFound {
            id: "todo:abc".to_string(),
        }
        .into();
        assert!(matches!(ExitCode::from_error(&err), ExitCode::TodoNotFound));
    }

    #[test]
    fn doob_error__renders_diagnostic_code() {
        use super::DoobError;
        let report = miette::Report::new(DoobError::TodoNotFound {
            id: "todo:x".to_string(),
        });
        let rendered = format!("{report:?}");
        assert!(
            rendered.contains("doob::todo_not_found"),
            "fancy report must carry the diagnostic code:\n{rendered}"
        );
    }

    #[test]
    fn report__preserves_context_and_diagnostic_code() {
        use super::{DoobError, report};
        let err: anyhow::Error = DoobError::TodoNotFound {
            id: "todo:abc".to_string(),
        }
        .into();
        let err = err.context("completing todo");
        let rendered = format!("{:?}", report(err));
        assert!(
            rendered.contains("completing todo"),
            "context kept:\n{rendered}"
        );
        assert!(
            rendered.contains("doob::todo_not_found"),
            "code kept:\n{rendered}"
        );
    }

    #[test]
    fn report__untyped_chain_falls_back_to_chained_error() {
        use super::report;
        let err = anyhow::anyhow!("boom").context("while doing a thing");
        let rendered = format!("{:?}", report(err));
        assert!(
            rendered.contains("while doing a thing"),
            "outer:\n{rendered}"
        );
        assert!(rendered.contains("boom"), "inner:\n{rendered}");
        assert!(rendered.contains("doob::error"), "bridge code:\n{rendered}");
    }

    #[test]
    fn exit_code__os_error_is_io_error() {
        let err = anyhow!("No such file (os error 2)");
        assert!(matches!(ExitCode::from_error(&err), ExitCode::IoError));
    }
}
