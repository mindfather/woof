//! Domain-neutral, in-memory contribution graph.
//!
//! The host authenticates principals and enforces visibility. This crate is not an
//! authentication service or an access-controlled database. IDs are host-assigned,
//! not content hashes. Versioned conversation snapshots are available separately;
//! the knowledge graph has no persistence adapter.
mod conversation;
mod graph;
mod model;
pub use conversation::*;
pub use graph::*;
pub use model::*;
/// Versioned current-state snapshots and a single-writer Unix file adapter.
pub mod snapshot;
