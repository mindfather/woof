//! Exhaustive finite-state refinement of the actual Conversation API.
use std::collections::{BTreeSet, VecDeque};
use woof::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Value {
    actor: usize,
    body: usize,
    parent: Option<usize>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Model {
    slots: [Option<Value>; 3],
    order: Vec<usize>,
}
impl Model {
    fn step(&mut self, id: usize, value: Value) -> Result<Inserted, Error> {
        if let Some(old) = self.slots[id] {
            return if old == value {
                Ok(Inserted::AlreadyPresent)
            } else {
                Err(Error::IdConflict)
            };
        }
        if value
            .parent
            .is_some_and(|p| p >= 3 || self.slots[p].is_none())
        {
            return Err(Error::MissingTarget);
        }
        self.slots[id] = Some(value);
        self.order.push(id);
        Ok(Inserted::New)
    }
}
struct Session(ActorId);
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn mid(id: usize) -> MessageId {
    MessageId::new(format!("message:{id}")).unwrap()
}
fn check<S: ConversationStore>(model: &Model, actual: &Conversation<S>) {
    assert_eq!(actual.len(), model.order.len());
    assert_eq!(actual.is_empty(), model.order.is_empty());
    for id in 0..4 {
        match model.slots.get(id).copied().flatten() {
            None => assert!(actual.get(&mid(id)).is_none()),
            Some(value) => {
                let message = actual.get(&mid(id)).unwrap().message_state();
                assert_eq!(message.id, &mid(id));
                assert_eq!(message.author.as_str(), format!("actor:{}", value.actor));
                assert_eq!(message.body, Some(format!("body{}", value.body).as_str()));
                assert_eq!(message.reply_to, value.parent.map(mid).as_ref());
                if let Some(parent) = value.parent {
                    assert!(
                        model.order.iter().position(|&x| x == parent).unwrap()
                            < model.order.iter().position(|&x| x == id).unwrap()
                    );
                }
            }
        }
    }
    for cursor in [None, Some(0), Some(1), Some(2), Some(3)] {
        for limit in 1..=4 {
            let cursor_id = cursor.map(mid);
            let page = actual.page_after(cursor_id.as_ref(), limit);
            let offset = match cursor {
                None => Some(0),
                Some(id) => model.order.iter().position(|&x| x == id).map(|n| n + 1),
            };
            let backward = actual.page_before(cursor_id.as_ref(), limit);
            let endpoint = match cursor {
                None => Some(model.order.len()),
                Some(id) => model.order.iter().position(|&x| x == id),
            };
            match endpoint {
                None => assert!(matches!(backward, Err(Error::MissingTarget))),
                Some(end) => {
                    let page = backward.unwrap();
                    // Independent iterator oracle: take the prefix, reverse, bound,
                    // then restore ascending presentation order.
                    let mut expected: Vec<_> = model
                        .order
                        .iter()
                        .take(end)
                        .rev()
                        .take(limit)
                        .copied()
                        .map(mid)
                        .collect();
                    expected.reverse();
                    assert_eq!(
                        page.messages
                            .map(|m| m.message_state().id.clone())
                            .collect::<Vec<_>>(),
                        expected
                    );
                    assert_eq!(page.has_more, end > expected.len());
                }
            }
            match offset {
                None => assert!(matches!(page, Err(Error::MissingTarget))),
                Some(offset) => {
                    let page = page.unwrap();
                    let expected: Vec<_> = model
                        .order
                        .iter()
                        .skip(offset)
                        .take(limit)
                        .copied()
                        .map(mid)
                        .collect();
                    assert_eq!(
                        page.messages
                            .map(|m| m.message_state().id.clone())
                            .collect::<Vec<_>>(),
                        expected
                    );
                    assert_eq!(page.has_more, offset + expected.len() < model.order.len());
                }
            }
        }
    }
}
fn exhaust<S: ConversationStore + Default + Clone>() {
    let model = Model::default();
    let actual = Conversation::from_empty_store(
        ConversationId::new("conversation:test").unwrap(),
        S::default(),
    )
    .unwrap();
    let mut seen = BTreeSet::from([model.clone()]);
    let mut pending = VecDeque::from([(model, actual)]);
    let mut transitions = 0;
    let mut replays = 0;
    let mut conflicts = 0;
    let mut missing = 0;
    while let Some((model, actual)) = pending.pop_front() {
        check(&model, &actual);
        for id in 0..3 {
            for actor in 0..2 {
                for body in 0..2 {
                    for parent in [None, Some(0), Some(1), Some(2), Some(3)] {
                        let value = Value {
                            actor,
                            body,
                            parent,
                        };
                        let mut next = model.clone();
                        let expected = next.step(id, value);
                        let mut implementation = actual.clone();
                        let observed = implementation.append(
                            &Session(ActorId::new(format!("actor:{actor}")).unwrap()),
                            MessageDraft {
                                id: mid(id),
                                body: format!("body{body}"),
                                reply_to: parent.map(mid),
                            },
                        );
                        assert_eq!(observed, expected);
                        // Check all public projections after every rejected/replayed/successful transition.
                        check(&next, &implementation);
                        transitions += 1;
                        match expected {
                            Ok(Inserted::AlreadyPresent) => replays += 1,
                            Err(Error::IdConflict) => conflicts += 1,
                            Err(Error::MissingTarget) => missing += 1,
                            _ => {}
                        }
                        if seen.insert(next.clone()) {
                            pending.push_back((next, implementation));
                        }
                    }
                }
            }
        }
    }
    assert!(replays > 0 && conflicts > 0 && missing > 0);
    println!("conversation: {} states, {transitions} transitions; {replays} replays, {conflicts} conflicts, {missing} missing dependencies",seen.len());
    // Counts also derive from all ordered subsets: 1 + 3*4 + 6*4^2*2 + 6*4^3*6.
    assert_eq!(seen.len(), 2509);
    assert_eq!(transitions, 150540);
}

#[test]
fn exhaust_default_store() {
    exhaust::<VecMessageStore>();
}
#[test]
fn exhaust_compact_store() {
    exhaust::<CompactMessageStore>();
}
