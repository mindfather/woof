//! Shared message read contract across owned and pooled representations.
mod common;
use common::{conversation, message, message_id, Principal};
use woof::*;

// Pooled text uses integer indices into borrowed strings.
struct Pooled<'a> {
  pool: &'a [&'a str],
  id: usize,
  author: usize,
  body: Option<usize>,
  reply: Option<usize>,
  revision: u64,
}
impl MessageRead for Pooled<'_> {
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
// A generic export selects live text with its attribution.
fn live_text<'a, M: MessageRead + ?Sized + 'a>(
  messages: impl IntoIterator<Item = &'a M>,
) -> Vec<(&'a str, &'a str, &'a str)> {
  message_views(messages)
    .filter_map(|m| m.body.map(|body| (m.id, m.author, body)))
    .collect()
}
fn assert_projection<'a, M: MessageRead + 'a>(
  records: impl DoubleEndedIterator<Item = &'a M> + Clone,
  expected: &[MessageView<'_>],
) {
  assert_eq!(message_views(records.clone()).collect::<Vec<_>>(), expected);
  assert_eq!(
    message_views(records.clone().rev()).collect::<Vec<_>>(),
    expected.iter().rev().copied().collect::<Vec<_>>()
  );
  assert_eq!(
    live_text(records),
    expected
      .iter()
      .filter_map(|m| m.body.map(|body| (m.id, m.author, body)))
      .collect::<Vec<_>>()
  );
}

#[test]
fn same_read_contract_for_owned_and_pooled_messages() {
  let p = Principal::new("actor:a");
  let a = message_id("a");
  let b = message_id("b");
  let mut c = conversation("conversation:a");
  c.append(&p, message(a.clone(), "first", None)).unwrap();
  c.append(&p, message(b.clone(), "second", Some(a.clone())))
    .unwrap();
  c.edit(&p, &a, 0, "revised".into()).unwrap();
  c.remove(&p, &b, 0).unwrap();
  let expected = [
    MessageView {
      id: "message:a",
      author: "actor:a",
      body: Some("revised"),
      reply_to: None,
      revision: 1,
    },
    MessageView {
      id: "message:b",
      author: "actor:a",
      body: None,
      reply_to: Some("message:a"),
      revision: 1,
    },
  ];
  let pool = ["message:a", "message:b", "actor:a", "revised"];
  let pooled = [
    Pooled {
      pool: &pool,
      id: 0,
      author: 2,
      body: Some(3),
      reply: None,
      revision: 1,
    },
    Pooled {
      pool: &pool,
      id: 1,
      author: 2,
      body: None,
      reply: Some(0),
      revision: 1,
    },
  ];
  let page = c.page_after(None, 10).unwrap();
  let owned = page.messages.clone().collect::<Vec<_>>();
  assert_projection(owned.iter().copied(), &expected);
  assert_projection(pooled.iter(), &expected);
  assert_eq!(page.views().collect::<Vec<_>>(), expected);
  assert_eq!(
    c.page_before(None, 1).unwrap().views().collect::<Vec<_>>(),
    expected[1..]
  );
  assert_eq!(
    owned[0].message_view().body.unwrap().as_ptr(),
    owned[0].data().body.as_ref().unwrap().as_ptr()
  );
  assert_eq!(
    pooled[0].message_view().body.unwrap().as_ptr(),
    pool[3].as_ptr()
  );
  let dynamic: [&dyn MessageRead; 2] = [&pooled[0], &pooled[1]];
  assert_eq!(message_views(dynamic).collect::<Vec<_>>(), expected);
}
