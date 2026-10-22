//! Allocation-free read projections, independent of owned message representation.
use crate::Message;

/// Current public message state, borrowed from a reader's representation.
///
/// IDs are opaque namespaced strings by convention, not authenticated identities.
/// A user-provided projection is not validated by this type. In particular, it is
/// not proof of reply integrity or authorized lifecycle transitions. A portable
/// message reference still requires its conversation ID.
///
/// This projection deliberately omits private retry receipts. It is not a
/// persistence snapshot and cannot faithfully reconstruct mutable state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageView<'a> {
    pub id: &'a str,
    pub author: &'a str,
    /// `None` denotes a body-removal tombstone, not hidden or unloaded content.
    pub body: Option<&'a str>,
    pub reply_to: Option<&'a str>,
    pub revision: u64,
}

/// A read-only projection into current message state.
///
/// Implementations may borrow strings, use an intern pool, or own their content.
/// They must expose their actual current state and use `None` only for a removed
/// body. The trait supplies no authorization, validation, mutation or I/O contract.
/// It does not require a database to provide borrowed access: an adapter may first
/// materialize a record, then implement this trait on that record.
///
/// Consumers can use static dispatch without allocating or cloning text. A trait
/// implementation alone does not establish the lifecycle laws checked for Woof's
/// concrete [`Message`] and [`crate::Conversation`].
pub trait MessageRead {
    fn message_view(&self) -> MessageView<'_>;
}
impl MessageRead for Message {
    fn message_view(&self) -> MessageView<'_> {
        MessageView {
            id: self.data().id.as_str(),
            author: self.author().as_str(),
            body: self.data().body.as_deref(),
            reply_to: self.data().reply_to.as_ref().map(|id| id.as_str()),
            revision: self.revision(),
        }
    }
}
impl MessageRead for MessageView<'_> {
    fn message_view(&self) -> MessageView<'_> {
        *self
    }
}

/// Lazily project any borrowed sequence of readable messages, without requiring
/// contiguous storage or allocating a result collection. Input order and length
/// are preserved; this adapter does not sort, validate, or filter tombstones.
pub fn message_views<'a, M: MessageRead + ?Sized + 'a>(
    messages: impl IntoIterator<Item = &'a M>,
) -> impl Iterator<Item = MessageView<'a>> {
    messages.into_iter().map(MessageRead::message_view)
}
