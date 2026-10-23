//! Domain-neutral, in-memory contribution graph.
//!
//! The host authenticates principals and enforces visibility. This crate is not an
//! authentication service or an access-controlled database. IDs are host-assigned,
//! not content hashes. Versioned conversation snapshots are available separately;
//! the knowledge graph has no persistence adapter.
#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;
#[cfg(all(test, not(feature = "std")))]
extern crate std;

mod contribution_view;
mod conversation;
mod graph;
mod model;
mod read;
mod sorted_graph;
mod view;
pub use contribution_view::*;
pub use conversation::*;
pub use graph::*;
pub use model::*;
pub use read::*;
pub use sorted_graph::*;
pub use view::*;
/// Versioned snapshots; file APIs require `std` and replacement requires Unix.
pub mod snapshot;

/// Typed epistemic schemas; structure validation is not truth evaluation.
pub mod schema;
