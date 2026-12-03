//! Allocation-free projections of current messages.
use crate::Message;

/// Current public message state, borrowed from a reader's representation.
///
/// A portable reference pairs its message ID with its conversation ID.
/// Snapshots also preserve retry metadata that this projection omits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MessageView<'a> {
  /// Exact message ID within its conversation.
  pub id: &'a str,
  /// Actor who appended the message.
  pub author: &'a str,
  /// Current plain-text body, or `None` for a terminal removal tombstone.
  pub body: Option<&'a str>,
  /// Optional exact ID of the earlier message being replied to.
  pub reply_to: Option<&'a str>,
  /// Current revision, beginning at zero on append.
  pub revision: u64,
}

/// A read-only projection into current message state.
///
/// Implementations expose their actual current state and use a `None` body
/// for removal. See the [trust boundary](crate#trust-boundary-and-limits).
pub trait MessageRead {
  /// Borrow the message's display data.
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

/// Lazily project readable messages in their existing order, including
/// tombstones.
pub fn message_views<'a, M: MessageRead + ?Sized + 'a>(
  messages: impl IntoIterator<Item = &'a M>,
) -> impl Iterator<Item = MessageView<'a>> {
  messages.into_iter().map(MessageRead::message_view)
}
