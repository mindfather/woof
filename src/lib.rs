//! Domain-neutral, in-memory contribution graph.
//!
//! The host authenticates principals and enforces visibility. This crate is not an
//! authentication service or an access-controlled database. IDs are host-assigned,
//! not content hashes; no stable serialization is promised by this first slice.
mod conversation;
mod graph;
mod model;
pub use conversation::*;
pub use graph::*;
pub use model::*;
