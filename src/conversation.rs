//! Plain conversation, separate from evidence and judgments.
use crate::model::text;
use crate::{ActorId, AuthenticatedPrincipal, ConversationId, Error, Inserted, MessageId};
use alloc::{boxed::Box, collections::BTreeMap, string::String, vec::Vec};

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
pub struct MessageChangeReceipt {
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
pub struct MessagePage<'a, M = Message> {
    pub messages: &'a [M],
    pub has_more: bool,
}
impl<M: crate::MessageRead> MessagePage<'_, M> {
    /// Project this page without cloning bodies; preserves order and tombstones.
    pub fn views(&self) -> impl Iterator<Item = crate::MessageView<'_>> {
        crate::message_views(self.messages)
    }
}

/// Borrowed lifecycle state used by the shared transition engine.
/// A custom representation must report exactly the state it accepted at commit.
#[derive(Clone, Copy, Debug)]
pub struct MessageState<'a> {
    pub id: &'a MessageId,
    pub author: &'a ActorId,
    pub body: Option<&'a str>,
    pub reply_to: Option<&'a MessageId>,
    pub revision: u64,
    pub last_change: Option<&'a MessageChangeReceipt>,
}
/// Trusted storage projection, distinct from a public display-only MessageRead.
/// Receipts must be preserved verbatim; they have no public constructor.
/// The public MessageRead projection must agree with this lifecycle projection.
pub trait MessageStateRead: crate::MessageRead {
    fn message_state(&self) -> MessageState<'_>;
}
impl MessageStateRead for Message {
    fn message_state(&self) -> MessageState<'_> {
        MessageState {
            id: &self.data.id,
            author: &self.author,
            body: self.data.body.as_deref(),
            reply_to: self.data.reply_to.as_ref(),
            revision: self.revision,
            last_change: self.last_change.as_ref(),
        }
    }
}
/// Owned accepted state for conversion to a custom storage representation.
/// This is not a constructor for an accepted Message or a conversation import API.
pub struct MessageParts {
    pub data: MessageData,
    pub author: ActorId,
    pub revision: u64,
    pub last_change: Option<MessageChangeReceipt>,
}
impl Message {
    pub fn into_parts(self) -> MessageParts {
        MessageParts {
            data: self.data,
            author: self.author,
            revision: self.revision,
            last_change: self.last_change,
        }
    }
}
/// Exclusive, synchronous in-memory storage for the shared conversation engine.
///
/// Laws: indices 0..len are dense acceptance order; position is the exact inverse
/// of message identity and returns None for absent IDs. Reads stay consistent and
/// cannot change via external aliases. Append adds exactly the accepted state at
/// the end; replace changes only that index, faithfully retaining every field.
/// Neither operation may reject, silently drop state, or expose partial commits.
/// Mutation is called only after all lifecycle checks. Panic/OOM is outside the
/// returned-error atomicity guarantee. This is not a transactional database API.
/// Violating these trusted adapter laws can panic or break domain invariants, but
/// this safe trait grants no Rust memory-safety privileges.
pub trait ConversationStore {
    type Message: MessageStateRead;
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn message(&self, index: usize) -> &Self::Message;
    fn position(&self, id: &MessageId) -> Option<usize>;
    fn append(&mut self, message: Message);
    fn replace(&mut self, index: usize, message: Message);
}
/// Default contiguous rows and logarithmic identifier index.
#[derive(Clone, Debug, Default)]
pub struct VecMessageStore {
    pub(crate) messages: Vec<Message>,
    pub(crate) positions: BTreeMap<MessageId, usize>,
}
impl ConversationStore for VecMessageStore {
    type Message = Message;
    fn len(&self) -> usize {
        self.messages.len()
    }
    fn message(&self, index: usize) -> &Message {
        &self.messages[index]
    }
    fn position(&self, id: &MessageId) -> Option<usize> {
        self.positions.get(id).copied()
    }
    fn append(&mut self, message: Message) {
        self.positions
            .insert(message.data.id.clone(), self.messages.len());
        self.messages.push(message);
    }
    fn replace(&mut self, index: usize, message: Message) {
        self.messages[index] = message;
    }
}
/// A different row representation: bodies carry no spare String capacity.
#[derive(Clone, Debug)]
pub struct CompactMessage {
    id: MessageId,
    author: ActorId,
    body: Option<Box<str>>,
    reply_to: Option<MessageId>,
    revision: u64,
    last_change: Option<MessageChangeReceipt>,
}
impl From<Message> for CompactMessage {
    fn from(message: Message) -> Self {
        let p = message.into_parts();
        Self {
            id: p.data.id,
            author: p.author,
            body: p.data.body.map(String::into_boxed_str),
            reply_to: p.data.reply_to,
            revision: p.revision,
            last_change: p.last_change,
        }
    }
}
impl MessageStateRead for CompactMessage {
    fn message_state(&self) -> MessageState<'_> {
        MessageState {
            id: &self.id,
            author: &self.author,
            body: self.body.as_deref(),
            reply_to: self.reply_to.as_ref(),
            revision: self.revision,
            last_change: self.last_change.as_ref(),
        }
    }
}
impl crate::MessageRead for CompactMessage {
    fn message_view(&self) -> crate::MessageView<'_> {
        crate::MessageView {
            id: self.id.as_str(),
            author: self.author.as_str(),
            body: self.body.as_deref(),
            reply_to: self.reply_to.as_ref().map(MessageId::as_str),
            revision: self.revision,
        }
    }
}
/// Non-contiguous deque rows, boxed bodies, and a sorted-vector identifier index.
/// Index insertion is O(n); lookups O(log n), ordered access O(1). No speed claim.
#[derive(Clone, Debug, Default)]
pub struct CompactMessageStore {
    messages: alloc::collections::VecDeque<CompactMessage>,
    positions: Vec<(MessageId, usize)>,
}
impl ConversationStore for CompactMessageStore {
    type Message = CompactMessage;
    fn len(&self) -> usize {
        self.messages.len()
    }
    fn message(&self, index: usize) -> &CompactMessage {
        &self.messages[index]
    }
    fn position(&self, id: &MessageId) -> Option<usize> {
        self.positions
            .binary_search_by(|(key, _)| key.cmp(id))
            .ok()
            .map(|i| self.positions[i].1)
    }
    fn append(&mut self, message: Message) {
        let index = self
            .positions
            .binary_search_by(|(key, _)| key.cmp(&message.data.id))
            .unwrap_err();
        self.positions
            .insert(index, (message.data.id.clone(), self.messages.len()));
        self.messages.push_back(message.into());
    }
    fn replace(&mut self, index: usize, message: Message) {
        self.messages[index] = message.into();
    }
}
/// Borrowed bounded range; does not require contiguous storage or allocate.
pub struct MessageRange<'a, S: ConversationStore> {
    store: &'a S,
    start: usize,
    end: usize,
}
impl<S: ConversationStore> Clone for MessageRange<'_, S> {
    fn clone(&self) -> Self {
        Self {
            store: self.store,
            start: self.start,
            end: self.end,
        }
    }
}
impl<'a, S: ConversationStore> Iterator for MessageRange<'a, S> {
    type Item = &'a S::Message;
    fn next(&mut self) -> Option<Self::Item> {
        if self.start == self.end {
            return None;
        }
        let index = self.start;
        self.start += 1;
        Some(self.store.message(index))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.end - self.start;
        (n, Some(n))
    }
}
impl<S: ConversationStore> ExactSizeIterator for MessageRange<'_, S> {}
/// Backend-neutral page. The iterator yields ascending acceptance order.
pub struct StoreMessagePage<'a, S: ConversationStore> {
    pub messages: MessageRange<'a, S>,
    pub has_more: bool,
}
impl<S: ConversationStore> StoreMessagePage<'_, S> {
    pub fn views(&self) -> impl Iterator<Item = crate::MessageView<'_>> {
        crate::message_views(self.messages.clone())
    }
}

/// One host-controlled conversation and visibility partition.
///
/// All readers see every message. The host authenticates principals, checks room
/// membership and limits total memory/request rates. No federation or moderation
/// policy is provided. Removal drops the owned current body, not external copies. Message IDs must be unique within this
/// conversation; a portable reference must include the conversation ID too.
#[derive(Clone, Debug)]
pub struct Conversation<S = VecMessageStore> {
    pub(crate) id: ConversationId,
    pub(crate) store: S,
}
impl Conversation<VecMessageStore> {
    pub fn new(id: ConversationId) -> Self {
        Self {
            id,
            store: VecMessageStore::default(),
        }
    }
}
impl<S: ConversationStore> Conversation<S> {
    /// Adopt an empty, exclusively owned store. Populated stores are not an import
    /// boundary: restore trusted snapshots through the validating snapshot codec.
    pub fn from_empty_store(id: ConversationId, store: S) -> Result<Self, Error> {
        if !store.is_empty() {
            return Err(Error::InvalidField("nonempty_conversation_store"));
        }
        Ok(Self { id, store })
    }
    pub fn id(&self) -> &ConversationId {
        &self.id
    }
    pub fn len(&self) -> usize {
        self.store.len()
    }
    pub fn is_empty(&self) -> bool {
        self.store.is_empty()
    }
    pub fn get(&self, id: &MessageId) -> Option<&S::Message> {
        self.store
            .position(id)
            .map(|index| self.store.message(index))
    }
    /// Current immutable storage representation. No mutable storage escape exists.
    pub fn messages(&self) -> MessageRange<'_, S> {
        MessageRange {
            store: &self.store,
            start: 0,
            end: self.len(),
        }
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
            let existing = existing.message_state();
            return if existing.revision == 0
                && existing.id == &draft.id
                && existing.body == Some(draft.body.as_str())
                && existing.reply_to == draft.reply_to.as_ref()
                && existing.author == principal.actor()
            {
                Ok(Inserted::AlreadyPresent)
            } else {
                Err(Error::IdConflict)
            };
        }
        if draft
            .reply_to
            .as_ref()
            .is_some_and(|id| self.store.position(id).is_none())
        {
            return Err(Error::MissingTarget);
        }
        self.store.append(Message {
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
        let index = self.store.position(id).ok_or(Error::MissingTarget)?;
        let message = self.store.message(index).message_state();
        if !moderated && message.author != principal.actor() {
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
            && message.last_change == Some(&receipt)
            && message.body == body.as_deref()
        {
            return Ok(Inserted::AlreadyPresent);
        }
        if message.body.is_none() {
            return Err(Error::MessageRemoved);
        }
        if expected != message.revision {
            return Err(Error::RevisionConflict);
        }
        if body.as_deref() == message.body {
            return Ok(Inserted::AlreadyPresent);
        }
        let revision = message
            .revision
            .checked_add(1)
            .ok_or(Error::RevisionExhausted)?;
        let replacement = Message {
            data: MessageData {
                id: message.id.clone(),
                body,
                reply_to: message.reply_to.cloned(),
            },
            author: message.author.clone(),
            revision,
            last_change: Some(receipt),
        };
        self.store.replace(index, replacement);
        Ok(Inserted::New)
    }

    /// Exclusive forward pagination, at most 1,000 messages, without allocating or cloning.
    /// `None` starts at the beginning; `has_more` means newer messages remain.
    /// Unknown cursors reject. Appends preserve existing message cursor positions.
    pub fn page_after(
        &self,
        after: Option<&MessageId>,
        limit: usize,
    ) -> Result<StoreMessagePage<'_, S>, Error> {
        self.page(after, limit, false)
    }

    /// Exclusive backward pagination for latest history and older backscroll.
    /// `None` returns the last `limit` messages. The returned iterator is always in
    /// ascending acceptance order; `has_more` means older messages remain.
    /// This is local presentation order, not a distributed convergence protocol.
    pub fn page_before(
        &self,
        before: Option<&MessageId>,
        limit: usize,
    ) -> Result<StoreMessagePage<'_, S>, Error> {
        self.page(before, limit, true)
    }

    fn page(
        &self,
        cursor: Option<&MessageId>,
        limit: usize,
        backwards: bool,
    ) -> Result<StoreMessagePage<'_, S>, Error> {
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
    ) -> Result<StoreMessagePage<'_, S>, Error> {
        if limit == 0 || limit > 1000 {
            return Err(Error::InvalidField("message_page_limit"));
        }
        let position = cursor
            .map(|id| self.store.position(id).ok_or(Error::MissingTarget))
            .transpose()?;
        let (start, end, has_more) = if backwards {
            let end = position.unwrap_or(self.store.len());
            let start = end.saturating_sub(limit);
            (start, end, start > 0)
        } else {
            let start = position.map_or(0, |index| index + 1);
            let end = start + limit.min(self.store.len() - start);
            (start, end, end < self.store.len())
        };
        Ok(StoreMessagePage {
            messages: MessageRange {
                store: &self.store,
                start,
                end,
            },
            has_more,
        })
    }
}

impl Conversation<VecMessageStore> {
    /// Contiguous default-backend compatibility wrapper; generic stores use page_after.
    pub fn messages_after(
        &self,
        cursor: Option<&MessageId>,
        limit: usize,
    ) -> Result<MessagePage<'_>, Error> {
        let page = self.page_after(cursor, limit)?;
        Ok(MessagePage {
            messages: &self.store.messages[page.messages.start..page.messages.end],
            has_more: page.has_more,
        })
    }
    /// Contiguous default-backend compatibility wrapper; generic stores use page_before.
    pub fn messages_before(
        &self,
        cursor: Option<&MessageId>,
        limit: usize,
    ) -> Result<MessagePage<'_>, Error> {
        let page = self.page_before(cursor, limit)?;
        Ok(MessagePage {
            messages: &self.store.messages[page.messages.start..page.messages.end],
            has_more: page.has_more,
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
        c.store.messages[0].revision = u64::MAX;
        c.store.messages[0].last_change = Some(MessageChangeReceipt {
            actor: owner.0.clone(),
            kind: MessageChangeKind::Edit,
        });
        let bytes =
            crate::snapshot::encode_snapshot(&c, crate::snapshot::SnapshotLimits::default())
                .unwrap();
        let mut compact = crate::snapshot::decode_snapshot_with_store(
            &bytes,
            crate::snapshot::SnapshotLimits::default(),
            CompactMessageStore::default(),
        )
        .unwrap();
        assert_eq!(
            compact.edit(&owner, &id, u64::MAX, "next".into()),
            Err(Error::RevisionExhausted)
        );
        assert_eq!(
            compact.remove(&owner, &id, u64::MAX),
            Err(Error::RevisionExhausted)
        );
        assert_eq!(
            crate::snapshot::encode_snapshot(&compact, crate::snapshot::SnapshotLimits::default())
                .unwrap(),
            bytes
        );
        assert_eq!(
            compact.edit(&owner, &id, u64::MAX - 1, "current".into()),
            Ok(Inserted::AlreadyPresent)
        );
        let before = c.store.messages.clone();
        assert_eq!(
            c.edit(&owner, &id, u64::MAX, "next".into()),
            Err(Error::RevisionExhausted)
        );
        assert_eq!(
            c.remove(&owner, &id, u64::MAX),
            Err(Error::RevisionExhausted)
        );
        assert_eq!(c.store.messages, before);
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
