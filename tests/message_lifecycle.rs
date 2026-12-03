//! Message edits, terminal removal, and scoped moderator authorization.
mod common;
use common::{message, message_id as id, numbered_actor, Principal};
use woof::*;

fn session(n: usize, allowed: bool) -> Principal {
  numbered_actor(n)
    .with_moderation(allowed)
    .for_target("conversation:test", "message:0")
}

fn draft(n: usize, body: &str) -> MessageDraft {
  message(id(n), body, None)
}
fn conversation() -> Conversation {
  let mut c = common::conversation("conversation:test");
  c.append(&session(0, false), draft(0, "original")).unwrap();
  c
}
#[test]
fn edits_are_cas_checked_and_retries_do_not_revert_later_changes() {
  let owner = session(0, false);
  let mut c = conversation();
  assert_eq!(
    c.edit(&session(1, false), &id(0), 0, "wrong".into()),
    Err(Error::UnauthorizedChange)
  );
  for body in ["", " \n", "a\0b"] {
    assert_eq!(
      c.edit(&owner, &id(0), 0, body.into()),
      Err(Error::InvalidField("message_body"))
    );
  }
  assert_eq!(c.get(&id(0)).unwrap().revision(), 0);
  assert_eq!(
    c.edit(&owner, &id(0), 0, "original".into()),
    Ok(MessageChange::Unchanged)
  );
  assert_eq!(
    c.edit(&owner, &id(0), 0, "changed".into()),
    Ok(MessageChange::Applied)
  );
  assert_eq!(
    c.edit(&owner, &id(0), 0, "changed".into()),
    Ok(MessageChange::Unchanged)
  );
  assert_eq!(
    c.edit(&owner, &id(0), 1, "changed".into()),
    Ok(MessageChange::Unchanged)
  );
  // The no-op did not erase the previous successful operation's retry receipt.
  assert_eq!(
    c.edit(&owner, &id(0), 0, "changed".into()),
    Ok(MessageChange::Unchanged)
  );
  assert_eq!(
    c.append(&owner, draft(0, "original")),
    Err(Error::IdConflict)
  );
  assert_eq!(
    c.append(&owner, draft(0, "changed")),
    Err(Error::IdConflict)
  );
  assert_eq!(
    c.edit(&owner, &id(0), 1, "original".into()),
    Ok(MessageChange::Applied)
  );
  assert_eq!(
    c.edit(&owner, &id(0), 0, "changed".into()),
    Err(Error::RevisionConflict)
  );
  assert_eq!(
    c.edit(&owner, &id(0), 0, "original".into()),
    Err(Error::RevisionConflict)
  );
  assert_eq!(c.get(&id(0)).unwrap().revision(), 2);
  assert_eq!(
    c.get(&id(0)).unwrap().data().body.as_deref(),
    Some("original")
  );
}
#[test]
fn tombstones_preserve_replies_cursors_and_do_not_resurrect() {
  let owner = session(0, false);
  let mut c = conversation();
  c.append(&owner, message(id(1), "child", Some(id(0))))
    .unwrap();
  let before = c.get(&id(0)).unwrap().clone();
  assert_eq!(c.remove(&owner, &id(0), 0), Ok(MessageChange::Applied));
  assert_eq!(c.remove(&owner, &id(0), 0), Ok(MessageChange::Unchanged));
  assert_eq!(c.get(&id(0)).unwrap().data().body, None);
  assert_eq!(c.get(&id(1)).unwrap().data().reply_to, Some(id(0)));
  assert_eq!(
    c.page_before(Some(&id(1)), 1)
      .unwrap()
      .messages
      .next()
      .unwrap()
      .data()
      .id,
    id(0)
  );
  assert_eq!(
    c.page_after(Some(&id(0)), 1)
      .unwrap()
      .messages
      .next()
      .unwrap()
      .data()
      .id,
    id(1)
  );
  assert_eq!(
    c.edit(&owner, &id(0), 1, "restore".into()),
    Err(Error::MessageRemoved)
  );
  assert_eq!(c.remove(&owner, &id(0), 1), Err(Error::MessageRemoved));
  assert_eq!(
    c.append(&owner, draft(0, "original")),
    Err(Error::IdConflict)
  );
  c.append(&owner, message(id(2), "later reply", Some(id(0))))
    .unwrap();
  assert_eq!(c.len(), 3);
  // Removal is not a promise to erase other owners' prior clones.
  assert_eq!(before.data().body.as_deref(), Some("original"));
}
#[test]
fn moderation_is_target_scoped_and_rechecks_authorization_on_retry() {
  let mut c = conversation();
  let moderator = session(1, true);
  assert_eq!(
    c.moderate_remove(&session(1, false), &id(0), 0),
    Err(Error::UnauthorizedChange)
  );
  assert_eq!(
    c.remove(&moderator, &id(0), 0),
    Err(Error::UnauthorizedChange)
  );
  assert_eq!(
    c.moderate_remove(&moderator, &id(0), 0),
    Ok(MessageChange::Applied)
  );
  assert_eq!(
    c.moderate_remove(&moderator, &id(0), 0),
    Ok(MessageChange::Unchanged)
  );
  assert_eq!(
    c.moderate_remove(&session(1, false), &id(0), 0),
    Err(Error::UnauthorizedChange)
  );
  assert_eq!(
    c.moderate_remove(&session(2, true), &id(0), 0),
    Err(Error::MessageRemoved)
  );
  assert_eq!(
    c.remove(&session(0, false), &id(0), 0),
    Err(Error::MessageRemoved)
  );
  assert_eq!(
    c.moderate_remove(&moderator, &id(9), 0),
    Err(Error::UnauthorizedChange)
  );
}

#[test]
fn interleaved_messages_have_independent_receipts_and_drop_old_debug_content() {
  let owner = session(0, false);
  let mut c = conversation();
  c.append(&owner, draft(1, "unique removed sentinel"))
    .unwrap();
  c.edit(&owner, &id(0), 0, "first replacement".into())
    .unwrap();
  c.edit(&owner, &id(1), 0, "second replacement sentinel".into())
    .unwrap();
  assert!(!format!("{c:?}").contains("unique removed sentinel"));
  assert_eq!(
    c.edit(&owner, &id(0), 0, "first replacement".into()),
    Ok(MessageChange::Unchanged)
  );
  c.remove(&owner, &id(1), 1).unwrap();
  assert!(!format!("{c:?}").contains("second replacement sentinel"));
  assert_eq!(c.get(&id(0)).unwrap().revision(), 1);
  assert_eq!(c.get(&id(1)).unwrap().revision(), 2);
  assert_eq!(
    c.edit(&owner, &id(0), 0, "first replacement".into()),
    Ok(MessageChange::Unchanged)
  );
  assert_eq!(
    c.append(&owner, draft(1, "unique removed sentinel")),
    Err(Error::IdConflict)
  );
  assert_eq!(
    c.page_after(Some(&id(0)), 1)
      .unwrap()
      .messages
      .next()
      .unwrap()
      .data()
      .id,
    id(1)
  );
}
