//! Exhaustive state exploration with at most three accepted mutations per message.
//! Every outgoing operation at that boundary is checked, but revision-four states
//! are not expanded. This is a bounded model, not an unbounded proof.
use std::collections::{BTreeSet, VecDeque};
use woof::snapshot::{decode_snapshot_with_store, encode_snapshot, SnapshotLimits};
use woof::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Op {
    Edit(u8),
    Remove,
    Moderate,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Model {
    body: Option<u8>,
    revision: u64,
    last: Option<(u8, Op)>,
}
impl Model {
    fn step(&mut self, actor: u8, allowed: bool, expected: u64, op: Op) -> Result<Inserted, Error> {
        let authorized = match op {
            Op::Moderate => allowed,
            _ => actor == 0,
        };
        if !authorized {
            return Err(Error::UnauthorizedChange);
        }
        let requested = match op {
            Op::Edit(body) => Some(body),
            _ => None,
        };
        // A receipt denotes a successful transition from r-1 to r. Editing stores
        // only the current body in this independent scalar state, never old text.
        let retry =
            self.revision > 0 && expected == self.revision - 1 && self.last == Some((actor, op));
        if retry {
            return Ok(Inserted::AlreadyPresent);
        }
        if self.body.is_none() {
            return Err(Error::MessageRemoved);
        }
        if expected != self.revision {
            return Err(Error::RevisionConflict);
        }
        if self.body == requested {
            return Ok(Inserted::AlreadyPresent);
        }
        self.revision += 1;
        self.body = requested;
        self.last = Some((actor, op));
        Ok(Inserted::New)
    }
}
struct Session {
    actor: ActorId,
    allowed: bool,
}
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.actor
    }
}
impl ConversationModerator for Session {
    fn can_remove(&self, _: &ConversationId, _: &MessageId) -> bool {
        self.allowed
    }
}
fn actor(n: u8, allowed: bool) -> Session {
    Session {
        actor: ActorId::new(format!("actor:{n}")).unwrap(),
        allowed,
    }
}
fn id(n: u8) -> MessageId {
    MessageId::new(format!("message:{n}")).unwrap()
}
fn body(n: u8) -> String {
    format!("body{n}")
}
fn check<S: ConversationStore + Clone>(m: &Model, c: &Conversation<S>) {
    let message = c.get(&id(0)).unwrap().message_state();
    assert_eq!(message.body, m.body.map(body).as_deref());
    assert_eq!(message.revision, m.revision);
    assert_eq!(message.author.as_str(), "actor:0");
    assert_eq!(message.reply_to, None);
    assert_eq!(c.len(), 2);
    assert_eq!(
        c.get(&id(1)).unwrap().message_state().reply_to,
        Some(&id(0))
    );
    assert_eq!(
        c.page_before(Some(&id(1)), 1)
            .unwrap()
            .messages
            .next()
            .unwrap()
            .message_state()
            .id,
        &id(0)
    );
    assert_eq!(
        c.page_after(Some(&id(0)), 1)
            .unwrap()
            .messages
            .next()
            .unwrap()
            .message_state()
            .id,
        &id(1)
    );
    assert_eq!(c.page_before(None, 2).unwrap().messages.len(), 2);
    // Neither original nor current-body append retries may resurrect or alter a
    // mutated record, even if its current text happens to equal the initial text.
    for n in 0..2 {
        let mut clone = c.clone();
        let expected = if m.revision == 0 && n == 0 {
            Ok(Inserted::AlreadyPresent)
        } else {
            Err(Error::IdConflict)
        };
        assert_eq!(
            clone.append(
                &actor(0, false),
                MessageDraft {
                    id: id(0),
                    body: body(n),
                    reply_to: None
                }
            ),
            expected
        );
        assert_eq!(
            clone.get(&id(0)).unwrap().message_view(),
            c.get(&id(0)).unwrap().message_view()
        );
    }
}
fn exhaust<S: ConversationStore + Default + Clone>() {
    let model = Model {
        body: Some(0),
        revision: 0,
        last: None,
    };
    let mut actual = Conversation::from_empty_store(
        ConversationId::new("conversation:model").unwrap(),
        S::default(),
    )
    .unwrap();
    actual
        .append(
            &actor(0, false),
            MessageDraft {
                id: id(0),
                body: body(0),
                reply_to: None,
            },
        )
        .unwrap();
    actual
        .append(
            &actor(1, false),
            MessageDraft {
                id: id(1),
                body: "child".into(),
                reply_to: Some(id(0)),
            },
        )
        .unwrap();
    let mut seen = BTreeSet::from([model.clone()]);
    let mut queue = VecDeque::from([(model, actual)]);
    let mut transitions = 0;
    let mut rejected = 0;
    let mut replays = 0;
    let mut boundary = 0;
    while let Some((model, actual)) = queue.pop_front() {
        check(&model, &actual);
        for a in 0..2 {
            for allowed in [false, true] {
                for expected in [0, 1, 2, 3, 4, u64::MAX] {
                    for op in [Op::Edit(0), Op::Edit(1), Op::Remove, Op::Moderate] {
                        let mut next = model.clone();
                        let result = next.step(a, allowed, expected, op);
                        let encoded = encode_snapshot(&actual, SnapshotLimits::default()).unwrap();
                        let mut c = decode_snapshot_with_store(
                            &encoded,
                            SnapshotLimits::default(),
                            S::default(),
                        )
                        .unwrap();
                        assert_eq!(
                            encode_snapshot(&c, SnapshotLimits::default()).unwrap(),
                            encoded
                        );
                        let session = actor(a, allowed);
                        let observed = match op {
                            Op::Edit(n) => c.edit(&session, &id(0), expected, body(n)),
                            Op::Remove => c.remove(&session, &id(0), expected),
                            Op::Moderate => c.moderate_remove(&session, &id(0), expected),
                        };
                        assert_eq!(observed,result,"state={model:?}, op={op:?},actor={a},allowed={allowed},expected={expected}");
                        check(&next, &c);
                        transitions += 1;
                        if result.is_err() {
                            rejected += 1;
                            assert_eq!(
                                encode_snapshot(&c, SnapshotLimits::default()).unwrap(),
                                encode_snapshot(&actual, SnapshotLimits::default()).unwrap()
                            );
                        }
                        if result == Ok(Inserted::AlreadyPresent) {
                            replays += 1;
                        }
                        if next.revision > 3 {
                            boundary += 1;
                        } else if seen.insert(next.clone()) {
                            queue.push_back((next, c));
                        }
                    }
                }
            }
        }
    }
    assert!(rejected > 0 && replays > 0 && boundary > 0);
    assert_eq!(seen.len(), 13);
    assert_eq!(transitions, 1248);
    println!("message lifecycle: {} expanded states, {transitions} attempts, {rejected} rejected, {replays} idempotent, {boundary} checked boundary exits",seen.len());
}

#[test]
fn exhaust_default_store() {
    exhaust::<VecMessageStore>();
}
#[test]
fn exhaust_compact_store() {
    exhaust::<CompactMessageStore>();
}
