//! In-memory store with deque rows, boxed bodies, and a sorted ID index.
use std::{boxed::Box, collections::VecDeque, string::String, vec::Vec};
use woof::{
  ActorId, ConversationStore, Message, MessageChangeReceipt, MessageId,
  MessageRead, MessageState, MessageStateRead, MessageView,
};

/// A message row whose current body has no spare string capacity.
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
    let parts = message.into_parts();
    Self {
      id: parts.data.id,
      author: parts.author,
      body: parts.data.body.map(String::into_boxed_str),
      reply_to: parts.data.reply_to,
      revision: parts.revision,
      last_change: parts.last_change,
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

impl MessageRead for CompactMessage {
  fn message_view(&self) -> MessageView<'_> {
    MessageView {
      id: self.id.as_str(),
      author: self.author.as_str(),
      body: self.body.as_deref(),
      reply_to: self.reply_to.as_ref().map(MessageId::as_str),
      revision: self.revision,
    }
  }
}

/// Logarithmic ID lookups and constant-time access by acceptance position.
#[derive(Clone, Debug, Default)]
pub struct CompactMessageStore {
  messages: VecDeque<CompactMessage>,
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
    self
      .positions
      .binary_search_by(|(key, _)| key.cmp(id))
      .ok()
      .map(|i| self.positions[i].1)
  }

  fn append(&mut self, message: Message) {
    let row = CompactMessage::from(message);
    let index = self
      .positions
      .binary_search_by(|(key, _)| key.cmp(&row.id))
      .expect_err("append requires an unused message ID");
    self
      .positions
      .insert(index, (row.id.clone(), self.messages.len()));
    self.messages.push_back(row);
  }

  fn replace(&mut self, index: usize, message: Message) {
    self.messages[index] = message.into();
  }
}
