use woof::{message_views, MessageRead, MessageView};

// A host-owned intern pool and integer handles, not Woof's owned String fields.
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
    let pool = ["message:a", "actor:a", "A tentative idea", "message:b"];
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
            author: 1,
            body: None,
            reply: Some(0),
            revision: 1,
        },
    ];
    // The same consumer works on a Woof Message sequence or an arbitrary iterator
    // of pooled records. Neither trait implementation nor printing validates them.
    for message in message_views(&records) {
        println!("{}: {}", message.id, message.body.unwrap_or("[removed]"));
    }
}
