//! Domain models shared by every backend.
//!
//! These types are deliberately backend-agnostic: plain serde only,
//! no SurrealDB or SQLite types. The SurrealDB adapter bridges its
//! native `Value` into natural JSON (`doob_surrealdb::take_json`)
//! before deserializing into them, so record ids arrive here as the
//! plain `"table:key"` strings the `id: Option<String>` fields hold
//! (SurrealDB 2.x needed a `Thing` conversion for this; 3.x does not).

pub mod archive;
pub mod handoff;
pub mod handoff_item;
pub mod note;
pub mod todo;
pub use archive::ArchivedTodo;
pub use note::Note;
pub use todo::{Todo, TodoStatus};
