//! Storage conformance for snapshot and pagination behavior.
mod common;
#[path = "../examples/support/compact_messages.rs"]
mod compact_messages;
use common::{message, message_id as id, Principal};
use compact_messages::CompactMessageStore;
use woof::snapshot::{
  decode_snapshot, decode_snapshot_with_store, encode_snapshot, SnapshotError,
  SnapshotLimits,
};
use woof::*;
fn exercise<S: ConversationStore>(c: &mut Conversation<S>) {
  let owner = Principal::new("actor:owner");
  let moderator = Principal::new("actor:moderator").with_moderation(true);
  for n in 0usize..70 {
    c.append(
      &owner,
      message(id(n), format!("body {n}"), n.checked_sub(1).map(id)),
    )
    .unwrap();
  }
  c.edit(&owner, &id(0), 0, "edited".into()).unwrap();
  c.remove(&owner, &id(1), 0).unwrap();
  c.moderate_remove(&moderator, &id(2), 0).unwrap();
  assert_eq!(
    c.edit(&owner, &id(0), 0, "edited".into()),
    Ok(MessageChange::Unchanged)
  );
  assert_eq!(c.remove(&owner, &id(1), 0), Ok(MessageChange::Unchanged));
  assert_eq!(
    c.moderate_remove(&moderator, &id(2), 0),
    Ok(MessageChange::Unchanged)
  );
  for limit in [0, 1001] {
    assert!(matches!(
      c.page_after(None, limit),
      Err(Error::InvalidLimit)
    ));
    assert!(matches!(
      c.page_before(None, limit),
      Err(Error::InvalidLimit)
    ));
  }
}
#[test]
fn alternate_representation_has_identical_snapshots_and_pages() {
  let cid = ConversationId::new("conversation:storage").unwrap();
  let mut default = Conversation::new(cid.clone());
  let mut compact =
    Conversation::from_empty_store(cid, CompactMessageStore::default())
      .unwrap();
  exercise(&mut default);
  exercise(&mut compact);
  let limits = SnapshotLimits::default();
  let bytes = encode_snapshot(&default, limits).unwrap();
  assert_eq!(bytes, encode_snapshot(&compact, limits).unwrap());
  let restored =
    decode_snapshot_with_store(&bytes, limits, CompactMessageStore::default())
      .unwrap();
  assert_eq!(bytes, encode_snapshot(&restored, limits).unwrap());
  assert_eq!(
    bytes,
    encode_snapshot(&decode_snapshot(&bytes, limits).unwrap(), limits).unwrap()
  );
  for cursor in [None, Some(id(0)), Some(id(33)), Some(id(69))] {
    for limit in [1, 20, 1000] {
      for backwards in [false, true] {
        let contiguous = if backwards {
          default.page_before(cursor.as_ref(), limit)
        } else {
          default.page_after(cursor.as_ref(), limit)
        }
        .unwrap();
        let indexed = if backwards {
          compact.page_before(cursor.as_ref(), limit)
        } else {
          compact.page_after(cursor.as_ref(), limit)
        }
        .unwrap();
        assert_eq!(
          contiguous.views().collect::<Vec<_>>(),
          indexed.views().collect::<Vec<_>>()
        );
        assert_eq!(contiguous.has_more, indexed.has_more);
      }
    }
  }
}
#[test]
fn populated_backends_cannot_bypass_checked_import() {
  let cid = ConversationId::new("conversation:storage").unwrap();
  let mut c = Conversation::new(cid.clone());
  exercise(&mut c);
  let mut store = VecMessageStore::default();
  store.append(c.get(&id(0)).unwrap().clone());
  assert!(matches!(
    Conversation::from_empty_store(cid, store.clone()),
    Err(Error::StoreNotEmpty)
  ));
  let bytes = encode_snapshot(&c, SnapshotLimits::default()).unwrap();
  assert!(matches!(
    decode_snapshot_with_store(&bytes, SnapshotLimits::default(), store),
    Err(SnapshotError::StoreNotEmpty),
  ));
}
