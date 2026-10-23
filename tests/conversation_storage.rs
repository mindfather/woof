//! Storage conformance and compatibility in addition to the shared finite models.
use woof::snapshot::{
    decode_snapshot, decode_snapshot_with_store, encode_snapshot, SnapshotLimits,
};
use woof::*;
struct Session(ActorId);
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
impl ConversationModerator for Session {
    fn can_remove(&self, _: &ConversationId, _: &MessageId) -> bool {
        true
    }
}
fn id(n: usize) -> MessageId {
    MessageId::new(format!("message:{n}")).unwrap()
}
fn exercise<S: ConversationStore>(c: &mut Conversation<S>) {
    let owner = Session(ActorId::new("actor:owner").unwrap());
    let moderator = Session(ActorId::new("actor:moderator").unwrap());
    for n in 0..70 {
        c.append(
            &owner,
            MessageDraft {
                id: id(n),
                body: format!("body {n}"),
                reply_to: n.checked_sub(1).map(id),
            },
        )
        .unwrap();
    }
    c.edit(&owner, &id(0), 0, "edited".into()).unwrap();
    c.remove(&owner, &id(1), 0).unwrap();
    c.moderate_remove(&moderator, &id(2), 0).unwrap();
    assert_eq!(
        c.edit(&owner, &id(0), 0, "edited".into()),
        Ok(Inserted::AlreadyPresent)
    );
    assert_eq!(c.remove(&owner, &id(1), 0), Ok(Inserted::AlreadyPresent));
    assert_eq!(
        c.moderate_remove(&moderator, &id(2), 0),
        Ok(Inserted::AlreadyPresent)
    );
    for limit in [0, 1001] {
        assert!(matches!(
            c.page_after(None, limit),
            Err(Error::InvalidField("message_page_limit"))
        ));
        assert!(matches!(
            c.page_before(None, limit),
            Err(Error::InvalidField("message_page_limit"))
        ));
    }
}
#[test]
fn alternate_representation_has_identical_snapshots_and_pages() {
    let cid = ConversationId::new("conversation:storage").unwrap();
    let mut default = Conversation::new(cid.clone());
    let mut compact = Conversation::from_empty_store(cid, CompactMessageStore::default()).unwrap();
    exercise(&mut default);
    exercise(&mut compact);
    let limits = SnapshotLimits::default();
    let bytes = encode_snapshot(&default, limits).unwrap();
    assert_eq!(bytes, encode_snapshot(&compact, limits).unwrap());
    let restored =
        decode_snapshot_with_store(&bytes, limits, CompactMessageStore::default()).unwrap();
    assert_eq!(bytes, encode_snapshot(&restored, limits).unwrap());
    assert_eq!(
        bytes,
        encode_snapshot(&decode_snapshot(&bytes, limits).unwrap(), limits).unwrap()
    );
    for cursor in [None, Some(id(0)), Some(id(33)), Some(id(69))] {
        for limit in [1, 20, 1000] {
            for backwards in [false, true] {
                let slice = if backwards {
                    default.messages_before(cursor.as_ref(), limit)
                } else {
                    default.messages_after(cursor.as_ref(), limit)
                }
                .unwrap();
                let indexed = if backwards {
                    compact.page_before(cursor.as_ref(), limit)
                } else {
                    compact.page_after(cursor.as_ref(), limit)
                }
                .unwrap();
                assert_eq!(
                    slice.views().collect::<Vec<_>>(),
                    indexed.views().collect::<Vec<_>>()
                );
                assert_eq!(slice.has_more, indexed.has_more);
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
        Err(Error::InvalidField("nonempty_conversation_store"))
    ));
    let bytes = encode_snapshot(&c, SnapshotLimits::default()).unwrap();
    assert!(decode_snapshot_with_store(&bytes, SnapshotLimits::default(), store).is_err());
}
