//! Plain conversation, separate from evidence and judgments.
use crate::model::text;
use crate::{ActorId, AuthenticatedPrincipal, ConversationId, Error, Inserted, MessageId};
use alloc::{collections::BTreeMap, string::String, vec::Vec};

/// Input for a new plain-text message. A reply is not endorsement or evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageDraft {
    pub id: MessageId,
    pub body: String,
    pub reply_to: Option<MessageId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub(crate) data: MessageData,
    pub(crate) author: ActorId,
    pub(crate) revision: u64,
    pub(crate) last_change: Option<MessageChangeReceipt>,
}
/// Current content only. `None` is a terminal body-removal tombstone, not hiding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageData {
    pub id: MessageId,
    pub body: Option<String>,
    pub reply_to: Option<MessageId>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MessageChangeKind {
    Edit,
    AuthorRemove,
    ModeratedRemove,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MessageChangeReceipt {
    pub(crate) actor: ActorId,
    pub(crate) kind: MessageChangeKind,
}
/// A host-implemented authorization adapter, scoped to this operation and target.
/// Never implement on an untrusted request body. This is not cryptographic proof.
/// The host must recheck current permissions, including when retrying a removal.
pub trait ConversationModerator: AuthenticatedPrincipal {
    fn can_remove(&self, conversation: &ConversationId, message: &MessageId) -> bool;
}
impl Message {
    pub fn data(&self) -> &MessageData {
        &self.data
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn author(&self) -> &ActorId {
        &self.author
    }
}

/// A borrowed, bounded slice in local acceptance order, not causal/global time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessagePage<'a> {
    pub messages: &'a [Message],
    pub has_more: bool,
}
impl MessagePage<'_> {
    /// Project this page without cloning bodies; preserves order and tombstones.
    pub fn views(&self) -> impl Iterator<Item = crate::MessageView<'_>> {
        crate::message_views(self.messages)
    }
}

/// One host-controlled conversation and visibility partition.
///
/// All readers see every message. The host authenticates principals, checks room
/// membership and limits total memory/request rates. No federation or moderation
/// policy is provided. Removal drops the owned current body, not external copies. Message IDs must be unique within this
/// conversation; a portable reference must include the conversation ID too.
#[derive(Clone, Debug)]
pub struct Conversation {
    pub(crate) id: ConversationId,
    pub(crate) messages: Vec<Message>,
    pub(crate) positions: BTreeMap<MessageId, usize>,
}
impl Conversation {
    pub fn new(id: ConversationId) -> Self {
        Self {
            id,
            messages: Vec::new(),
            positions: BTreeMap::new(),
        }
    }
    pub fn id(&self) -> &ConversationId {
        &self.id
    }
    pub fn len(&self) -> usize {
        self.messages.len()
    }
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }
    pub fn get(&self, id: &MessageId) -> Option<&Message> {
        self.positions.get(id).map(|&index| &self.messages[index])
    }

    /// Append a bounded message, or accept an identical replay without reordering.
    /// Replies require an already present target in this conversation. This makes
    /// the reply relation acyclic by construction; hosts buffer out-of-order imports.
    /// No operation changes state on a returned error.
    pub fn append(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        draft: MessageDraft,
    ) -> Result<Inserted, Error> {
        let span = tracing::debug_span!("woof.append_message");
        span.in_scope(|| {
            let result = self.append_inner(principal, draft);
            crate::graph::trace_insert(&result);
            result
        })
    }
    fn append_inner(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        draft: MessageDraft,
    ) -> Result<Inserted, Error> {
        text(&draft.body, "message_body", 32768)?;
        if let Some(existing) = self.get(&draft.id) {
            return if existing.revision == 0
                && existing.data.id == draft.id
                && existing.data.body.as_ref() == Some(&draft.body)
                && existing.data.reply_to == draft.reply_to
                && existing.author() == principal.actor()
            {
                Ok(Inserted::AlreadyPresent)
            } else {
                Err(Error::IdConflict)
            };
        }
        if draft
            .reply_to
            .as_ref()
            .is_some_and(|id| !self.positions.contains_key(id))
        {
            return Err(Error::MissingTarget);
        }
        self.positions.insert(draft.id.clone(), self.messages.len());
        self.messages.push(Message {
            data: MessageData {
                id: draft.id,
                body: Some(draft.body),
                reply_to: draft.reply_to,
            },
            author: principal.actor().clone(),
            revision: 0,
            last_change: None,
        });
        Ok(Inserted::New)
    }

    /// Replace the author's current body with optimistic revision checking.
    /// The old body is dropped, not retained as edit history. An identical current-
    /// revision edit is a no-op. Only the immediately preceding change can be retried
    /// with its old revision; older retries conflict rather than overwriting changes.
    pub fn edit(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        id: &MessageId,
        expected_revision: u64,
        body: String,
    ) -> Result<Inserted, Error> {
        self.change(
            principal,
            id,
            expected_revision,
            Some(body),
            MessageChangeKind::Edit,
            false,
        )
    }

    /// Remove the author's owned current body, preserving identity/order/replies.
    /// Terminal: no edit or re-append can restore the body. Not secure memory erase
    /// and not deletion from prior clones, storage, backups or other applications.
    pub fn remove(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        id: &MessageId,
        expected_revision: u64,
    ) -> Result<Inserted, Error> {
        self.change(
            principal,
            id,
            expected_revision,
            None,
            MessageChangeKind::AuthorRemove,
            false,
        )
    }

    /// Remove a body after the host's target-scoped moderation authorization.
    /// The host supplies policy; this method does not infer roles from actor IDs.
    pub fn moderate_remove(
        &mut self,
        moderator: &impl ConversationModerator,
        id: &MessageId,
        expected_revision: u64,
    ) -> Result<Inserted, Error> {
        // Authorization is evaluated inside the span, and even for exact retries.
        let span = tracing::debug_span!("woof.change_message", operation = "moderated_remove");
        span.in_scope(|| {
            let result = if moderator.can_remove(&self.id, id) {
                self.change_inner(
                    moderator,
                    id,
                    expected_revision,
                    None,
                    MessageChangeKind::ModeratedRemove,
                    true,
                )
            } else {
                Err(Error::UnauthorizedChange)
            };
            crate::graph::trace_insert(&result);
            result
        })
    }

    fn change(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        id: &MessageId,
        expected: u64,
        body: Option<String>,
        kind: MessageChangeKind,
        moderated: bool,
    ) -> Result<Inserted, Error> {
        let operation = match kind {
            MessageChangeKind::Edit => "edit",
            MessageChangeKind::AuthorRemove => "author_remove",
            MessageChangeKind::ModeratedRemove => "moderated_remove",
        };
        let span = tracing::debug_span!("woof.change_message", operation);
        span.in_scope(|| {
            let result = self.change_inner(principal, id, expected, body, kind, moderated);
            crate::graph::trace_insert(&result);
            result
        })
    }
    fn change_inner(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        id: &MessageId,
        expected: u64,
        body: Option<String>,
        kind: MessageChangeKind,
        moderated: bool,
    ) -> Result<Inserted, Error> {
        let index = *self.positions.get(id).ok_or(Error::MissingTarget)?;
        let message = &mut self.messages[index];
        if !moderated && message.author() != principal.actor() {
            return Err(Error::UnauthorizedChange);
        }
        if let Some(body) = &body {
            text(body, "message_body", 32768)?;
        }
        let receipt = MessageChangeReceipt {
            actor: principal.actor().clone(),
            kind,
        };
        if expected.checked_add(1) == Some(message.revision)
            && message.last_change.as_ref() == Some(&receipt)
            && message.data.body == body
        {
            return Ok(Inserted::AlreadyPresent);
        }
        if message.data.body.is_none() {
            return Err(Error::MessageRemoved);
        }
        if expected != message.revision {
            return Err(Error::RevisionConflict);
        }
        if body == message.data.body {
            return Ok(Inserted::AlreadyPresent);
        }
        let revision = message
            .revision
            .checked_add(1)
            .ok_or(Error::RevisionExhausted)?;
        message.data.body = body;
        message.revision = revision;
        message.last_change = Some(receipt);
        Ok(Inserted::New)
    }

    /// Exclusive forward pagination, at most 1,000 messages, with no clones.
    /// `None` starts at the beginning; `has_more` means newer messages remain.
    /// Unknown cursors reject. Appends preserve existing message cursor positions.
    pub fn messages_after(
        &self,
        after: Option<&MessageId>,
        limit: usize,
    ) -> Result<MessagePage<'_>, Error> {
        self.page(after, limit, false)
    }

    /// Exclusive backward pagination for latest history and older backscroll.
    /// `None` returns the last `limit` messages. The returned slice is always in
    /// ascending acceptance order; `has_more` means older messages remain.
    /// This is local presentation order, not a distributed convergence protocol.
    pub fn messages_before(
        &self,
        before: Option<&MessageId>,
        limit: usize,
    ) -> Result<MessagePage<'_>, Error> {
        self.page(before, limit, true)
    }

    fn page(
        &self,
        cursor: Option<&MessageId>,
        limit: usize,
        backwards: bool,
    ) -> Result<MessagePage<'_>, Error> {
        let span = tracing::debug_span!("woof.message_page", limit, backwards);
        span.in_scope(|| {
            let result = self.page_inner(cursor, limit, backwards);
            match &result {
                Ok(page) => tracing::debug!(
                    outcome = "ok",
                    returned = page.messages.len(),
                    has_more = page.has_more
                ),
                Err(error) => tracing::debug!(
                    outcome = "rejected",
                    error = crate::graph::error_code(error)
                ),
            }
            result
        })
    }
    fn page_inner(
        &self,
        cursor: Option<&MessageId>,
        limit: usize,
        backwards: bool,
    ) -> Result<MessagePage<'_>, Error> {
        if limit == 0 || limit > 1000 {
            return Err(Error::InvalidField("message_page_limit"));
        }
        let position = cursor
            .map(|id| self.positions.get(id).copied().ok_or(Error::MissingTarget))
            .transpose()?;
        let (start, end, has_more) = if backwards {
            let end = position.unwrap_or(self.messages.len());
            let start = end.saturating_sub(limit);
            (start, end, start > 0)
        } else {
            let start = position.map_or(0, |index| index + 1);
            let end = start + limit.min(self.messages.len() - start);
            (start, end, end < self.messages.len())
        };
        Ok(MessagePage {
            messages: &self.messages[start..end],
            has_more,
        })
    }
}

#[cfg(test)]
mod lifecycle_boundaries {
    use super::*;
    struct Session(ActorId);
    impl AuthenticatedPrincipal for Session {
        fn actor(&self) -> &ActorId {
            &self.0
        }
    }
    #[test]
    fn revision_overflow_rejects_without_mutation() {
        let owner = Session(ActorId::new("actor:test").unwrap());
        let id = MessageId::new("message:test").unwrap();
        let mut c = Conversation::new(ConversationId::new("conversation:test").unwrap());
        c.append(
            &owner,
            MessageDraft {
                id: id.clone(),
                body: "current".into(),
                reply_to: None,
            },
        )
        .unwrap();
        // Synthetic near-boundary state; iterating 2^64 edits is infeasible.
        c.messages[0].revision = u64::MAX;
        c.messages[0].last_change = Some(MessageChangeReceipt {
            actor: owner.0.clone(),
            kind: MessageChangeKind::Edit,
        });
        let before = c.messages.clone();
        assert_eq!(
            c.edit(&owner, &id, u64::MAX, "next".into()),
            Err(Error::RevisionExhausted)
        );
        assert_eq!(
            c.remove(&owner, &id, u64::MAX),
            Err(Error::RevisionExhausted)
        );
        assert_eq!(c.messages, before);
        assert_eq!(
            c.edit(&owner, &id, u64::MAX - 1, "current".into()),
            Ok(Inserted::AlreadyPresent)
        );
        assert_eq!(
            c.edit(&owner, &id, u64::MAX, "current".into()),
            Ok(Inserted::AlreadyPresent)
        );
    }
}
