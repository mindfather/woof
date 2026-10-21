//! Plain conversation, separate from evidence and judgments.
use crate::model::text;
use crate::{ActorId, AuthenticatedPrincipal, ConversationId, Error, Inserted, MessageId};
use std::collections::BTreeMap;

/// An immutable plain-text message. A reply is not an endorsement or evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageDraft {
    pub id: MessageId,
    pub body: String,
    pub reply_to: Option<MessageId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    draft: MessageDraft,
    author: ActorId,
}
impl Message {
    pub fn data(&self) -> &MessageDraft {
        &self.draft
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

/// One host-controlled conversation and visibility partition.
///
/// All readers see every message. The host authenticates principals, checks room
/// membership and limits total memory/request rates. No persistence, federation,
/// moderation or removal is provided. Message IDs must be unique within this
/// conversation; a portable reference must include the conversation ID too.
#[derive(Clone, Debug)]
pub struct Conversation {
    id: ConversationId,
    messages: Vec<Message>,
    positions: BTreeMap<MessageId, usize>,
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
            return if existing.data() == &draft && existing.author() == principal.actor() {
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
            draft,
            author: principal.actor().clone(),
        });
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
