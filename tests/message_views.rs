use woof::*;

struct Principal(ActorId);
impl AuthenticatedPrincipal for Principal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}

// A distinct read representation uses borrowed pooled text and integer indices.
// It deliberately owns no strings and implements no mutation/lifecycle methods.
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
// A generic export consumer selects only live text while retaining its attribution.
fn live_text<'a, M: MessageRead + ?Sized + 'a>(
    messages: impl IntoIterator<Item = &'a M>,
) -> Vec<(&'a str, &'a str, &'a str)> {
    message_views(messages)
        .filter_map(|m| m.body.map(|body| (m.id, m.author, body)))
        .collect()
}
fn assert_projection<'a, M: MessageRead + 'a>(records: &'a [M], expected: &[MessageView<'_>]) {
    assert_eq!(message_views(records).collect::<Vec<_>>(), expected);
    assert_eq!(
        message_views(records.iter().rev()).collect::<Vec<_>>(),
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
    let p = Principal(ActorId::new("actor:a").unwrap());
    let a = MessageId::new("message:a").unwrap();
    let b = MessageId::new("message:b").unwrap();
    let mut c = Conversation::new(ConversationId::new("conversation:a").unwrap());
    c.append(
        &p,
        MessageDraft {
            id: a.clone(),
            body: "first".into(),
            reply_to: None,
        },
    )
    .unwrap();
    c.append(
        &p,
        MessageDraft {
            id: b.clone(),
            body: "second".into(),
            reply_to: Some(a.clone()),
        },
    )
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
    let page = c.messages_after(None, 10).unwrap();
    assert_projection(page.messages, &expected);
    assert_projection(&pooled, &expected);
    assert_projection(&expected, &expected);
    assert_eq!(page.views().collect::<Vec<_>>(), expected);
    assert_eq!(
        c.messages_before(None, 1)
            .unwrap()
            .views()
            .collect::<Vec<_>>(),
        expected[1..]
    );
    assert_eq!(
        page.messages[0].message_view().body.unwrap().as_ptr(),
        page.messages[0].data().body.as_ref().unwrap().as_ptr()
    );
    assert_eq!(
        pooled[0].message_view().body.unwrap().as_ptr(),
        pool[3].as_ptr()
    );
    let dynamic: [&dyn MessageRead; 2] = [&pooled[0], &pooled[1]];
    assert_eq!(message_views(dynamic).collect::<Vec<_>>(), expected);
}

#[test]
fn projection_preserves_empty_stream_and_does_not_claim_validation() {
    assert!(message_views(core::iter::empty::<&Message>())
        .next()
        .is_none());
    // An adapter is a read contract, not a trusted construction/authentication API.
    let unchecked = MessageView {
        id: "not a validated ID",
        author: "not an authenticated actor",
        body: None,
        reply_to: Some("missing parent"),
        revision: 0,
    };
    assert_eq!(unchecked.message_view(), unchecked);
    assert_eq!(message_views([&unchecked]).next(), Some(unchecked));
}
