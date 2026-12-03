//! Domain-neutral, in-memory contribution graph.
//!
//! The host authenticates principals and enforces visibility. This crate is not an
//! authentication service or an access-controlled database. IDs are host-assigned,
//! not content hashes. Versioned conversation snapshots are available separately;
//! the knowledge graph has no persistence adapter.
//!
//! # Example: Artifacts, Typed Objections, and Reference Resolution
//!
//! ```
//! use woof::schema::{
//!     contribute_checked, resolve_references, Anchor, ObjectionKind, ObjectionV1, Resolution,
//!     Schema,
//! };
//! use woof::{
//!     ActorId, ArtifactDraft, AuthenticatedPrincipal, Context, ContextId, ContributionDraft,
//!     Fields, Graph, Kind, RecordId, SchemaId, SubjectId,
//! };
//!
//! struct Session(ActorId);
//! impl AuthenticatedPrincipal for Session {
//!     fn actor(&self) -> &ActorId {
//!         &self.0
//!     }
//! }
//!
//! let alice = Session(ActorId::new("actor:alice").unwrap());
//! let bob = Session(ActorId::new("actor:bob").unwrap());
//! let mut graph = Graph::new();
//!
//! let artifact_id = RecordId::new("artifact:bench-1").unwrap();
//! graph
//!     .add_artifact(
//!         &alice,
//!         ArtifactDraft {
//!             id: artifact_id.clone(),
//!             subject: SubjectId::new("subject:latency").unwrap(),
//!             revision: "rev-1".into(),
//!             media_type: "text/plain".into(),
//!             location: None,
//!         },
//!     )
//!     .unwrap();
//!
//! let objection = Schema::Objection(ObjectionV1 {
//!     target: Anchor {
//!         record: artifact_id.clone(),
//!         part: None,
//!     },
//!     issue: ObjectionKind::PremiseNotEstablished,
//!     counter: None,
//!     basis: vec![],
//! });
//! let draft = objection
//!     .apply_to(ContributionDraft {
//!         id: RecordId::new("objection:1").unwrap(),
//!         subject: artifact_id,
//!         kind: Kind::Assessment,
//!         schema: SchemaId::new("placeholder:replaced").unwrap(),
//!         context: Context {
//!             id: ContextId::new("ctx:review").unwrap(),
//!             conditions: Fields::new(),
//!         },
//!         payload: Fields::new(),
//!         rationale: "Measurement omits buffer settings.".into(),
//!         links: vec![],
//!         discussion: None,
//!     })
//!     .unwrap();
//! contribute_checked(&mut graph, &bob, draft).unwrap();
//!
//! let diags = resolve_references(&graph, &objection).unwrap();
//! assert_eq!(diags.len(), 1);
//! assert_eq!(diags[0].resolution, Resolution::Present);
//! ```
//!
//! # Example: Ephemeral Conversations with Terminal Body Removal
//!
//! ```
//! use woof::{
//!     ActorId, AuthenticatedPrincipal, Conversation, ConversationId, MessageDraft, MessageId,
//! };
//!
//! struct Session(ActorId);
//! impl AuthenticatedPrincipal for Session {
//!     fn actor(&self) -> &ActorId {
//!         &self.0
//!     }
//! }
//!
//! let alice = Session(ActorId::new("actor:alice").unwrap());
//! let mut room = Conversation::new(ConversationId::new("room:general").unwrap());
//! let msg_id = MessageId::new("msg:1").unwrap();
//! room.append(
//!     &alice,
//!     MessageDraft {
//!         id: msg_id.clone(),
//!         body: "Quick note before checking logs.".into(),
//!         reply_to: None,
//!     },
//! )
//! .unwrap();
//! room.remove(&alice, &msg_id, 0).unwrap();
//! assert_eq!(room.get(&msg_id).unwrap().data().body, None);
//! ```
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
