use woof::*;
struct Session(ActorId);
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn session(n: usize) -> Session {
    Session(ActorId::new(format!("actor:{n}")).unwrap())
}
fn mid(n: usize) -> MessageId {
    MessageId::new(format!("message:{n}")).unwrap()
}
fn conversation(n: usize) -> Conversation {
    Conversation::new(ConversationId::new(format!("conversation:{n}")).unwrap())
}
fn draft(n: usize, body: &str, parent: Option<usize>) -> MessageDraft {
    MessageDraft {
        id: mid(n),
        body: body.into(),
        reply_to: parent.map(mid),
    }
}
#[test]
fn plain_messages_are_attributed_and_ordered_by_acceptance_not_id() {
    let mut c = conversation(0);
    c.append(&session(0), draft(9, "hello", None)).unwrap();
    c.append(&session(1), draft(1, "reply", Some(9))).unwrap();
    assert_eq!(c.get(&mid(1)).unwrap().author(), session(1).actor());
    let first = c.messages_after(None, 1).unwrap();
    assert_eq!(first.messages[0].data().id, mid(9));
    assert!(first.has_more);
    c.append(&session(0), draft(4, "later", None)).unwrap();
    assert_eq!(
        c.append(&session(0), draft(9, "hello", None)),
        Ok(Inserted::AlreadyPresent)
    );
    let page = c.messages_after(Some(&mid(9)), 1000).unwrap();
    assert_eq!(
        page.messages
            .iter()
            .map(|m| m.data().id.clone())
            .collect::<Vec<_>>(),
        vec![mid(1), mid(4)]
    );
    assert!(!page.has_more);
    assert!(c
        .messages_after(Some(&mid(4)), 1)
        .unwrap()
        .messages
        .is_empty());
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
    let before = c.messages_after(None, 1000).unwrap().messages.to_vec();
    for (actor, message) in [
        (1, draft(0, "original", None)),
        (0, draft(0, "changed", None)),
        (0, draft(0, "original", Some(0))),
    ] {
        assert_eq!(c.append(&session(actor), message), Err(Error::IdConflict));
        assert_eq!(c.messages_after(None, 1000).unwrap().messages, before);
    }
    assert_eq!(
        c.messages_after(Some(&mid(9)), 1),
        Err(Error::MissingTarget)
    );
    for limit in [0, 1001, usize::MAX] {
        assert_eq!(
            c.messages_after(None, limit),
            Err(Error::InvalidField("message_page_limit"))
        );
    }
    c.append(&session(0), draft(1, &"é".repeat(16384), None))
        .unwrap();
    assert_eq!(c.len(), 2);
}

#[test]
fn newest_window_and_older_backscroll_are_bounded_and_stable() {
    let mut c = conversation(0);
    assert!(c.messages_before(None, 1).unwrap().messages.is_empty());
    for id in [9, 2, 7, 1] {
        c.append(&session(0), draft(id, "message", None)).unwrap();
    }
    let ids = |page: MessagePage<'_>| {
        page.messages
            .iter()
            .map(|m| m.data().id.clone())
            .collect::<Vec<_>>()
    };
    let newest = c.messages_before(None, 2).unwrap();
    assert!(newest.has_more);
    assert_eq!(ids(newest), vec![mid(7), mid(1)]);
    c.append(&session(0), draft(5, "new", None)).unwrap();
    let older = c.messages_before(Some(&mid(7)), 2).unwrap();
    assert!(!older.has_more);
    assert_eq!(ids(older), vec![mid(9), mid(2)]);
    assert!(c
        .messages_before(Some(&mid(9)), 1)
        .unwrap()
        .messages
        .is_empty());
    assert_eq!(
        c.messages_before(Some(&mid(8)), 1),
        Err(Error::MissingTarget)
    );
    for limit in [0, 1001, usize::MAX] {
        assert_eq!(
            c.messages_before(None, limit),
            Err(Error::InvalidField("message_page_limit"))
        );
    }
    assert_eq!(
        ids(c.messages_before(None, 1000).unwrap()),
        vec![mid(9), mid(2), mid(7), mid(1), mid(5)]
    );
}
