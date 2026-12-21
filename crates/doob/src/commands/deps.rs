use crate::error::DoobError;
use crate::models::Todo;
use crate::ports::TodoRepository;
use anyhow::Result;

/// Link deps to the first todo only from a batch-add result.
///
/// When multiple todos are created in one `add` invocation and `--blocks` /
/// `--blocked-by` are also specified, the intent is ambiguous. This function
/// enforces a clear rule: only the first todo gets the dep links. If the
/// caller passes an empty `todos` slice nothing is done.
///
/// Every referenced uuid is verified to exist first: a typo'd uuid used to
/// be stored verbatim, leaving a dangling dependency that silently never
/// resolves to a todo.
pub async fn apply_batch_deps(
    repo: &dyn TodoRepository,
    todos: &[Todo],
    blocks: &[String],
    blocked_by: &[String],
) -> Result<()> {
    if blocks.is_empty() && blocked_by.is_empty() {
        return Ok(());
    }
    for uuid in blocks.iter().chain(blocked_by) {
        if repo.get_todo_by_uuid(uuid).await?.is_none() {
            return Err(DoobError::TodoNotFound { id: uuid.clone() }.into());
        }
    }
    if let Some(first) = todos.first() {
        repo.link_deps(&first.uuid, blocks, blocked_by).await?;
    }
    Ok(())
}

pub struct DepsView {
    pub root: Todo,
    /// Todos that block this one (from blocked_by list)
    pub blockers: Vec<Todo>,
    /// Todos that this one blocks (from blocks list)
    pub dependents: Vec<Todo>,
}

pub async fn execute(repo: &dyn TodoRepository, id: String) -> Result<DepsView> {
    // Try UUID first, then record ID
    let root = match repo.get_todo_by_uuid(&id).await? {
        Some(t) => t,
        None => repo
            .get_todo(&id)
            .await?
            .ok_or_else(|| anyhow::Error::from(DoobError::TodoNotFound { id }))?,
    };

    let blockers = repo.get_todos_by_uuids(&root.blocked_by).await?;
    let dependents = repo.get_todos_by_uuids(&root.blocks).await?;

    Ok(DepsView {
        root,
        blockers,
        dependents,
    })
}
