//! An in-memory graph of attributable contributions and a separate conversation
//! engine.
//!
//! # Trust boundary and limits
//!
//! The host authenticates actors, authorizes moderation, and controls access to
//! each graph or conversation. Reads expose all records in that partition. IDs
//! are host-assigned names rather than content digests. Graph and schema data
//! describe what participants assert, independently of truth or endorsement.
//!
//! Storage and read adapters must uphold their documented invariants. Snapshot
//! restore trusts the storage origin; the host protects integrity and prevents
//! rollback. Message removal drops the current owned body; copies and backups
//! are the host's responsibility.
//!
//! The [`limits`] module defines per-record, traversal, page, and snapshot
//! limits. The host sets memory quotas and rate limits for live state.
//! Returned errors leave graph and conversation state unchanged. That guarantee
//! does not cover allocator failure, panics, or externally mutable adapters.
//!
//! # Example: Artifacts, Typed Objections, and Reference Resolution
//!
//! ```
//! use woof::schema::{
//!   contribute_checked, resolve_references, Anchor, ObjectionKind,
//!   ObjectionV1, Resolution, Schema,
//! };
//! use woof::{
//!   ActorId, ArtifactDraft, AuthenticatedPrincipal, Context, ContextId,
//!   ContributionDraft, Fields, Graph, Kind, RecordId, SchemaId, SubjectId,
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
//!   ActorId, AuthenticatedPrincipal, Conversation, ConversationId,
//!   MessageDraft, MessageId,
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
//! let id = ConversationId::new("room:general").unwrap();
//! let mut room = Conversation::new(id);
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
#![warn(missing_docs, missing_debug_implementations)]
#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;
#[cfg(all(test, not(feature = "std")))]
extern crate std;

#[cfg(test)]
extern crate self as woof;
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;
#[cfg(test)]
#[path = "../examples/support/compact_messages.rs"]
mod compact_messages;

mod contribution_view;
mod conversation;
mod graph;
mod model;
mod read;
mod view;

pub mod limits;
pub mod schema;
pub mod snapshot;

pub use contribution_view::{
  ContributionRead, ContributionView, DiscussionView, LinkView, RelationView,
};
pub use conversation::{
  Conversation, ConversationModerator, ConversationStore, Message,
  MessageChange, MessageChangeReceipt, MessageData, MessageDraft, MessageParts,
  MessageRange, MessageState, MessageStateRead, StoreMessagePage,
  VecMessageStore,
};
pub use graph::{
  BTreeGraphStore, Graph, GraphStore, Inserted, Status, Traversal,
};
pub use model::{
  ActorId, Artifact, ArtifactDraft, AuthenticatedPrincipal, Change,
  ChangeDraft, ChangeKind, Context, ContextId, Contribution, ContributionDraft,
  ConversationId, DiscussionRef, Error, Fields, Kind, Link, MessageId, Record,
  RecordId, Relation, SchemaId, SubjectId,
};
pub use read::{
  ArtifactView, ChangeKindView, ChangeView, GraphRead, RecordView,
};
pub use view::{message_views, MessageRead, MessageView};
