//! Render synthetic message rows backed by a string pool using `MessageRead`.

use woof::{message_views, MessageRead, MessageView};

// The host stores integer handles into its own pool.
struct PooledMessage<'a> {
  pool: &'a [&'a str],
  id: usize,
  author: usize,
  body: Option<usize>,
  reply: Option<usize>,
  revision: u64,
}

impl MessageRead for PooledMessage<'_> {
  fn message_view(&self) -> MessageView<'_> {
    MessageView {
      id: self.pool[self.id],
      author: self.pool[self.author],
      body: self.body.map(|i| self.pool[i]),
      reply_to: self.reply.map(|i| self.pool[i]),
      revision: self.revision,
    }
  }
}

fn main() {
  let pool = [
    "message:idea",
    "actor:alice",
    "A tentative idea",
    "message:reply",
    "actor:bob",
  ];
  let records = [
    PooledMessage {
      pool: &pool,
      id: 0,
      author: 1,
      body: Some(2),
      reply: None,
      revision: 0,
    },
    PooledMessage {
      pool: &pool,
      id: 3,
      author: 4,
      body: None,
      reply: Some(0),
      revision: 1,
    },
  ];

  // The renderer uses the same view for these rows and owned messages.
  for message in message_views(&records) {
    let body = message.body.unwrap_or("[removed]");
    if let Some(parent) = message.reply_to {
      println!("{} to {parent}: {body}", message.author);
    } else {
      println!("{}: {body}", message.author);
    }
  }
}
