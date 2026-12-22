//! SurrealDB adapter crate (backend implementation behind the
//! `doob-core` ports).

pub mod archive;
pub mod db;
pub mod handoff;
mod schema;
pub mod todo;

pub use archive::ArchiveRepositoryImpl;
pub use db::{DbConnection, create_connection};
pub use handoff::HandoffRepositoryImpl;
pub use todo::TodoRepositoryImpl;

/// Decode statement `index` of a query result into a serde type.
///
/// SurrealDB 3.x narrowed `take` to types implementing its own
/// `SurrealValue` trait, but the domain models in `doob-core` are
/// deliberately backend-agnostic (serde only). Bridge through the
/// generic `Value` type: it is serde-serializable, so any
/// `DeserializeOwned` type can be decoded without pulling SurrealDB
/// types into the domain crate.
pub fn take_json<T: serde::de::DeserializeOwned>(
    result: &mut surrealdb::IndexedResults,
    index: usize,
) -> anyhow::Result<T> {
    let value: surrealdb::types::Value = result.take(index)?;
    // `into_json_value` is the crate's total, stable conversion:
    // RecordId → "table:key", Datetime → RFC3339 string, Object →
    // JSON object, … Do NOT use serde_json::to_value(value) (Value's
    // Serialize emits the tagged enum shape {"String": …}) nor
    // into_t::<serde_json::Value> (its SurrealValue impl encodes
    // RecordId as {"table": …, "key": …}).
    let json = value.into_json_value();
    serde_json::from_value(json).map_err(Into::into)
}

/// Typed `SELECT * FROM <table>` for serde-only models.
///
/// `DbConnection::select` in 3.x also requires `SurrealValue`; this
/// helper uses the same JSON bridge as [`take_json`] so callers can
/// stay on the backend-agnostic domain types.
pub async fn select_json<T: serde::de::DeserializeOwned>(
    db: &DbConnection,
    table: &str,
) -> anyhow::Result<Vec<T>> {
    let mut res = db.query(format!("SELECT * FROM {table}")).await?;
    take_json(&mut res, 0)
}
