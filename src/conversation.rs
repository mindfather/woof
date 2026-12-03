//! Plain conversation, separate from evidence and judgments.
use crate::graph::{error_code, trace_insert};
use crate::limits::{MAX_MESSAGE_BODY_BYTES, MAX_PAGE};
use crate::model::text;
use crate::{
  ActorId, AuthenticatedPrincipal, ConversationId, Error, Inserted, MessageId,
};
use alloc::{collections::BTreeMap, string::String, vec::Vec};
use core::fmt;

/// Input for appending a plain-text message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageDraft {
  /// New message ID, unique within the conversation.
  pub id: MessageId,
  /// Plain text, bounded by [`MAX_MESSAGE_BODY_BYTES`].
  pub body: String,
  /// Optional ID of an earlier message in the same conversation.
  pub reply_to: Option<MessageId>,
}

/// Accepted message with its current content and lifecycle metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
  pub(crate) data: MessageData,
  pub(crate) author: ActorId,
  pub(crate) revision: u64,
  pub(crate) last_change: Option<MessageChangeReceipt>,
}
/// Current message content and immutable identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageData {
  /// Message ID within the conversation.
  pub id: MessageId,
  /// Current body, or `None` for terminal removal.
  pub body: Option<String>,
  /// Optional ID of the earlier message being replied to.
  pub reply_to: Option<MessageId>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MessageChangeKind {
  Edit,
  AuthorRemove,
  ModeratedRemove,
}
/// Opaque metadata used to recognize a retry of the last applied change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageChangeReceipt {
  pub(crate) actor: ActorId,
  pub(crate) kind: MessageChangeKind,
}
/// Host authorization for removal, scoped to a conversation and message.
///
/// The host rechecks permissions for every request, including retries.
pub trait ConversationModerator: AuthenticatedPrincipal {
  /// Whether this principal may remove the specified message's body.
  fn can_remove(
    &self,
    conversation: &ConversationId,
    message: &MessageId,
  ) -> bool;
}
impl Message {
  /// Current content and immutable identity.
  pub fn data(&self) -> &MessageData {
    &self.data
  }
  /// Revision of the current state; zero denotes the initial append.
  pub fn revision(&self) -> u64 {
    self.revision
  }
  /// Actor who appended the message.
  pub fn author(&self) -> &ActorId {
    &self.author
  }
}

/// Result of editing or removing a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageChange {
  /// The change was applied and advanced the revision.
  Applied,
  /// A successful no-op or an exact retry of the most recent change.
  Unchanged,
}

/// Borrowed message state, including the metadata needed for change retries.
#[derive(Clone, Copy, Debug)]
pub struct MessageState<'a> {
  /// Message ID within the conversation.
  pub id: &'a MessageId,
  /// Actor who appended the message.
  pub author: &'a ActorId,
  /// Current body, or `None` for terminal removal.
  pub body: Option<&'a str>,
  /// Optional ID of the earlier message being replied to.
  pub reply_to: Option<&'a MessageId>,
  /// Current revision.
  pub revision: u64,
  /// Receipt for the last applied change, if any.
  pub last_change: Option<&'a MessageChangeReceipt>,
}
/// Storage projection that agrees with the public [`crate::MessageRead`] view.
/// Implementations must preserve the full accepted state, including receipts.
pub trait MessageStateRead: crate::MessageRead {
  /// Borrow the state used by the conversation transition engine.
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageParts {
  /// Current content and immutable identity.
  pub data: MessageData,
  /// Actor who appended the message.
  pub author: ActorId,
  /// Current revision.
  pub revision: u64,
  /// Receipt for the last applied change, if any.
  pub last_change: Option<MessageChangeReceipt>,
}
impl Message {
  /// Consume the message without cloning any of its fields.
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
/// Indices in `0..len` are dense and ordered by acceptance. An ID's position
/// is the index that returns that message, or `None` if absent. Reads must be
/// stable and agree; commits must finish synchronously and preserve every
/// field. See the [trust boundary](crate#trust-boundary-and-limits).
pub trait ConversationStore {
  /// Stored row type for the backend.
  type Message: MessageStateRead;
  /// Number of accepted messages, including tombstones.
  fn len(&self) -> usize;
  /// Whether the store contains zero messages.
  fn is_empty(&self) -> bool {
    self.len() == 0
  }
  /// Look up a message by its acceptance index.
  ///
  /// # Panics
  ///
  /// May panic if `index` is outside `0..len`.
  fn message(&self, index: usize) -> &Self::Message;
  /// Look up the acceptance index of an exact ID.
  fn position(&self, id: &MessageId) -> Option<usize>;
  /// Commit an accepted message with a previously unused ID at index `len`.
  fn append(&mut self, message: Message);
  /// Commit an update to an existing message at its current index.
  ///
  /// # Panics
  ///
  /// May panic if `index` is outside `0..len`.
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
    self
      .positions
      .insert(message.data.id.clone(), self.messages.len());
    self.messages.push(message);
  }
  fn replace(&mut self, index: usize, message: Message) {
    self.messages[index] = message;
  }
}
/// Allocation-free iterator over a bounded range in acceptance order.
pub struct MessageRange<'a, S: ConversationStore> {
  store: &'a S,
  start: usize,
  end: usize,
}
impl<S: ConversationStore> fmt::Debug for MessageRange<'_, S> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("MessageRange")
      .field("start", &self.start)
      .field("end", &self.end)
      .finish_non_exhaustive()
  }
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
  /// Borrowed messages in ascending acceptance order.
  pub messages: MessageRange<'a, S>,
  /// Whether messages remain in the direction requested.
  pub has_more: bool,
}
impl<S: ConversationStore> fmt::Debug for StoreMessagePage<'_, S> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("StoreMessagePage")
      .field("messages", &self.messages)
      .field("has_more", &self.has_more)
      .finish()
  }
}
impl<S: ConversationStore> StoreMessagePage<'_, S> {
  /// Project this page, preserving order and tombstones.
  pub fn views(&self) -> impl Iterator<Item = crate::MessageView<'_>> {
    crate::message_views(self.messages.clone())
  }
}

/// An in-memory conversation and visibility partition.
///
/// Message IDs are unique within their conversation. Acceptance order is local
/// to the store and is preserved by edits and removals.
#[derive(Clone, Debug)]
pub struct Conversation<S = VecMessageStore> {
  pub(crate) id: ConversationId,
  pub(crate) store: S,
}
impl Conversation<VecMessageStore> {
  /// Create an empty conversation using the default store.
  pub fn new(id: ConversationId) -> Self {
    Self {
      id,
      store: VecMessageStore::default(),
    }
  }
}
impl<S: ConversationStore> Conversation<S> {
  /// Adopt an empty, exclusively owned store.
  ///
  /// # Errors
  ///
  /// Returns [`Error::StoreNotEmpty`] if the store contains any messages.
  pub fn from_empty_store(id: ConversationId, store: S) -> Result<Self, Error> {
    if !store.is_empty() {
      return Err(Error::StoreNotEmpty);
    }
    Ok(Self { id, store })
  }
  /// Host-assigned conversation ID.
  pub fn id(&self) -> &ConversationId {
    &self.id
  }
  /// Number of accepted messages, including tombstones.
  pub fn len(&self) -> usize {
    self.store.len()
  }
  /// Whether the conversation contains zero messages.
  pub fn is_empty(&self) -> bool {
    self.store.is_empty()
  }
  /// Look up a current message or tombstone by exact ID.
  pub fn get(&self, id: &MessageId) -> Option<&S::Message> {
    self
      .store
      .position(id)
      .map(|index| self.store.message(index))
  }
  /// Iterate over all messages and tombstones in acceptance order.
  pub fn messages(&self) -> MessageRange<'_, S> {
    MessageRange {
      store: &self.store,
      start: 0,
      end: self.len(),
    }
  }

  /// Append a message or accept an identical replay of an unchanged message.
  ///
  /// A reply must name a previously accepted message in this conversation.
  ///
  /// # Errors
  ///
  /// Returns [`Error::InvalidField`] for invalid body text,
  /// [`Error::MissingTarget`] for an absent reply target, or
  /// [`Error::IdConflict`] for a conflicting message ID.
  pub fn append(
    &mut self,
    principal: &impl AuthenticatedPrincipal,
    draft: MessageDraft,
  ) -> Result<Inserted, Error> {
    let span = tracing::debug_span!("woof.append_message");
    span.in_scope(|| {
      let result = self.append_inner(principal, draft);
      trace_insert(&result);
      result
    })
  }
  fn append_inner(
    &mut self,
    principal: &impl AuthenticatedPrincipal,
    draft: MessageDraft,
  ) -> Result<Inserted, Error> {
    text(&draft.body, "message_body", MAX_MESSAGE_BODY_BYTES)?;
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

  /// Replace the author's current body at the expected revision.
  ///
  /// An identical edit at the current revision is a no-op. Only the last
  /// applied change can be retried with its original expected revision.
  ///
  /// # Errors
  ///
  /// Rejects an absent message, a different author, invalid body text,
  /// terminal removal, a conflicting revision, or revision overflow.
  pub fn edit(
    &mut self,
    principal: &impl AuthenticatedPrincipal,
    id: &MessageId,
    expected_revision: u64,
    body: String,
  ) -> Result<MessageChange, Error> {
    self.change(
      principal,
      id,
      expected_revision,
      Some(body),
      MessageChangeKind::Edit,
    )
  }

  /// Terminally remove the author's current body, retaining the message's
  /// identity, position, and reply references.
  ///
  /// # Errors
  ///
  /// Rejects an absent message, a different author, a non-retry request on
  /// a tombstone, a conflicting revision, or revision overflow.
  pub fn remove(
    &mut self,
    principal: &impl AuthenticatedPrincipal,
    id: &MessageId,
    expected_revision: u64,
  ) -> Result<MessageChange, Error> {
    self.change(
      principal,
      id,
      expected_revision,
      None,
      MessageChangeKind::AuthorRemove,
    )
  }

  /// Terminally remove a body with the host's target-scoped authorization.
  ///
  /// # Errors
  ///
  /// Rejects a denied removal, an absent message, a non-retry request on a
  /// tombstone, a conflicting revision, or revision overflow.
  pub fn moderate_remove(
    &mut self,
    moderator: &impl ConversationModerator,
    id: &MessageId,
    expected_revision: u64,
  ) -> Result<MessageChange, Error> {
    let span = tracing::debug_span!(
      "woof.change_message",
      operation = "moderated_remove"
    );
    span.in_scope(|| {
      let result = if moderator.can_remove(&self.id, id) {
        self.change_inner(
          moderator,
          id,
          expected_revision,
          None,
          MessageChangeKind::ModeratedRemove,
        )
      } else {
        Err(Error::UnauthorizedChange)
      };
      trace_change(&result);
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
  ) -> Result<MessageChange, Error> {
    let operation = match kind {
      MessageChangeKind::Edit => "edit",
      MessageChangeKind::AuthorRemove => "author_remove",
      MessageChangeKind::ModeratedRemove => "moderated_remove",
    };
    let span = tracing::debug_span!("woof.change_message", operation);
    span.in_scope(|| {
      let result = self.change_inner(principal, id, expected, body, kind);
      trace_change(&result);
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
  ) -> Result<MessageChange, Error> {
    let index = self.store.position(id).ok_or(Error::MissingTarget)?;
    let message = self.store.message(index).message_state();
    if kind != MessageChangeKind::ModeratedRemove
      && message.author != principal.actor()
    {
      return Err(Error::UnauthorizedChange);
    }
    if let Some(body) = &body {
      text(body, "message_body", MAX_MESSAGE_BODY_BYTES)?;
    }
    let receipt = MessageChangeReceipt {
      actor: principal.actor().clone(),
      kind,
    };
    if expected.checked_add(1) == Some(message.revision)
      && message.last_change == Some(&receipt)
      && message.body == body.as_deref()
    {
      return Ok(MessageChange::Unchanged);
    }
    if message.body.is_none() {
      return Err(Error::MessageRemoved);
    }
    if expected != message.revision {
      return Err(Error::RevisionConflict);
    }
    if body.as_deref() == message.body {
      return Ok(MessageChange::Unchanged);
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
    Ok(MessageChange::Applied)
  }

  /// Read the next page after an exclusive cursor, or from the beginning
  /// with `None`. `has_more` means newer messages remain.
  ///
  /// # Errors
  ///
  /// Returns [`Error::MissingTarget`] for an unknown cursor or
  /// [`Error::InvalidLimit`] for a limit outside `1..=`[`MAX_PAGE`].
  pub fn page_after(
    &self,
    after: Option<&MessageId>,
    limit: usize,
  ) -> Result<StoreMessagePage<'_, S>, Error> {
    self.page(after, limit, false)
  }

  /// Read the page before an exclusive cursor, or the newest page with
  /// `None`. `has_more` means older messages remain. The iterator still
  /// yields messages in ascending acceptance order.
  ///
  /// # Errors
  ///
  /// Returns [`Error::MissingTarget`] for an unknown cursor or
  /// [`Error::InvalidLimit`] for a limit outside `1..=`[`MAX_PAGE`].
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
        Err(error) => {
          tracing::debug!(outcome = "rejected", error = error_code(error))
        }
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
    if !(1..=MAX_PAGE).contains(&limit) {
      return Err(Error::InvalidLimit);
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

fn trace_change(result: &Result<MessageChange, Error>) {
  match result {
    Ok(MessageChange::Applied) => tracing::debug!(outcome = "applied"),
    Ok(MessageChange::Unchanged) => tracing::debug!(outcome = "unchanged"),
    Err(error) => {
      tracing::debug!(outcome = "rejected", error = error_code(error))
    }
  }
}

#[cfg(test)]
mod lifecycle_boundaries {
  use super::{
    Conversation, Error, MessageChange, MessageChangeKind, MessageChangeReceipt,
  };
  use crate::common::{conversation, message, message_id, Principal};
  use crate::compact_messages::CompactMessageStore;
  use crate::AuthenticatedPrincipal;
  #[test]
  fn revision_overflow_rejects_without_mutation() {
    let owner = Principal::new("actor:test");
    let id = message_id("test");
    let mut c: Conversation = conversation("conversation:test");
    c.append(&owner, message(id.clone(), "current", None))
      .unwrap();
    // Synthetic near-boundary state; iterating 2^64 edits is infeasible.
    c.store.messages[0].revision = u64::MAX;
    c.store.messages[0].last_change = Some(MessageChangeReceipt {
      actor: owner.actor().clone(),
      kind: MessageChangeKind::Edit,
    });
    let bytes = crate::snapshot::encode_snapshot(
      &c,
      crate::snapshot::SnapshotLimits::default(),
    )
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
      crate::snapshot::encode_snapshot(
        &compact,
        crate::snapshot::SnapshotLimits::default()
      )
      .unwrap(),
      bytes
    );
    assert_eq!(
      compact.edit(&owner, &id, u64::MAX - 1, "current".into()),
      Ok(MessageChange::Unchanged)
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
      Ok(MessageChange::Unchanged)
    );
    assert_eq!(
      c.edit(&owner, &id, u64::MAX, "current".into()),
      Ok(MessageChange::Unchanged)
    );
  }
}
