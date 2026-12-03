//! Message appends and cursor pagination.
mod common;
use common::{message, message_id as mid, numbered_actor as session};
use woof::*;
fn conversation(n: usize) -> Conversation {
  common::conversation(format!("conversation:{n}"))
}
fn draft(n: usize, body: &str, parent: Option<usize>) -> MessageDraft {
  message(mid(n), body, parent.map(mid))
}
#[test]
fn plain_messages_are_attributed_and_ordered_by_acceptance_not_id() {
  let mut c = conversation(0);
  c.append(&session(0), draft(9, "hello", None)).unwrap();
  c.append(&session(1), draft(1, "reply", Some(9))).unwrap();
  assert_eq!(c.get(&mid(1)).unwrap().author(), session(1).actor());
  let mut first = c.page_after(None, 1).unwrap();
  assert_eq!(first.messages.next().unwrap().data().id, mid(9));
  assert!(first.has_more);
  c.append(&session(0), draft(4, "later", None)).unwrap();
  assert_eq!(
    c.append(&session(0), draft(9, "hello", None)),
    Ok(Inserted::AlreadyPresent)
  );
  let page = c.page_after(Some(&mid(9)), 1000).unwrap();
  assert_eq!(
    page
      .messages
      .map(|m| m.data().id.clone())
      .collect::<Vec<_>>(),
    vec![mid(1), mid(4)]
  );
  assert!(!page.has_more);
  assert_eq!(c.page_after(Some(&mid(4)), 1).unwrap().messages.len(), 0);
}
#[test]
fn malformed_missing_cross_conversation_and_conflicting_messages_are_atomic() {
  let mut c = conversation(0);
  let mut other = conversation(1);
  other
    .append(&session(0), draft(9, "not here", None))
    .unwrap();
  for body in ["", " \n\t", "a\0b"] {
    assert_eq!(
      c.append(&session(0), draft(0, body, None)),
      Err(Error::InvalidField("message_body"))
    );
  }
  assert!(c
    .append(&session(0), draft(0, &"é".repeat(16385), None))
    .is_err());
  assert!(c.is_empty());
  for parent in [0, 9] {
    assert_eq!(
      c.append(&session(0), draft(0, "reply", Some(parent))),
      Err(Error::MissingTarget)
    );
    assert!(c.is_empty());
  }
  c.append(&session(0), draft(0, "original", None)).unwrap();
  let before: Vec<_> = c.messages().cloned().collect();
  for (actor, message) in [
    (1, draft(0, "original", None)),
    (0, draft(0, "changed", None)),
    (0, draft(0, "original", Some(0))),
  ] {
    assert_eq!(c.append(&session(actor), message), Err(Error::IdConflict));
    assert!(c.messages().eq(&before));
  }
  assert!(matches!(
    c.page_after(Some(&mid(9)), 1),
    Err(Error::MissingTarget)
  ));
  for limit in [0, 1001, usize::MAX] {
    assert!(matches!(
      c.page_after(None, limit),
      Err(Error::InvalidLimit)
    ));
  }
  c.append(&session(0), draft(1, &"é".repeat(16384), None))
    .unwrap();
  assert_eq!(c.len(), 2);
}

#[test]
fn newest_window_and_older_backscroll_are_bounded_and_stable() {
  let mut c = conversation(0);
  assert_eq!(c.page_before(None, 1).unwrap().messages.len(), 0);
  for id in [9, 2, 7, 1] {
    c.append(&session(0), draft(id, "message", None)).unwrap();
  }
  let ids = |page: StoreMessagePage<'_, VecMessageStore>| {
    page
      .messages
      .map(|m| m.data().id.clone())
      .collect::<Vec<_>>()
  };
  let newest = c.page_before(None, 2).unwrap();
  assert!(newest.has_more);
  assert_eq!(ids(newest), vec![mid(7), mid(1)]);
  c.append(&session(0), draft(5, "new", None)).unwrap();
  let older = c.page_before(Some(&mid(7)), 2).unwrap();
  assert!(!older.has_more);
  assert_eq!(ids(older), vec![mid(9), mid(2)]);
  assert_eq!(c.page_before(Some(&mid(9)), 1).unwrap().messages.len(), 0);
  assert!(matches!(
    c.page_before(Some(&mid(8)), 1),
    Err(Error::MissingTarget)
  ));
  for limit in [0, 1001, usize::MAX] {
    assert!(matches!(
      c.page_before(None, limit),
      Err(Error::InvalidLimit)
    ));
  }
  assert_eq!(
    ids(c.page_before(None, 1000).unwrap()),
    vec![mid(9), mid(2), mid(7), mid(1), mid(5)]
  );
}
