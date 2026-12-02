//! Explicit-state refinement checks against a small independent transition system.
//! Exhaustive bounded transition checks over the finite domains defined below.
use std::collections::{BTreeSet, VecDeque};
use woof::*;

struct Principal(ActorId);
impl AuthenticatedPrincipal for Principal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn principal(a: usize) -> Principal {
    Principal(ActorId::new(format!("actor:{a}")).unwrap())
}
fn id(prefix: &str, n: usize) -> RecordId {
    RecordId::new(format!("{prefix}:{n}")).unwrap()
}
fn contribution(n: usize, subject: usize, variant: usize) -> ContributionDraft {
    ContributionDraft {
        id: id("claim", n),
        subject: id("subject", subject),
        kind: Kind::Interpretation,
        schema: SchemaId::new("model:claim/v1").unwrap(),
        context: Context {
            id: ContextId::new("model:context").unwrap(),
            conditions: Fields::new(),
        },
        payload: Fields::new(),
        rationale: format!("variant {variant}"),
        links: vec![],
        discussion: None,
    }
}
// Owned test-only semantic snapshots retain every observable field, independent
// of the backing representation. Debug is used only for scalar projection types
// with derived, deterministic Debug, never for an implementation's storage.
#[derive(Debug, PartialEq, Eq)]
struct RecordSnapshot {
    metadata: String,
    context: Vec<(String, String)>,
    payload: Vec<(String, String)>,
    links: Vec<(String, String)>,
}
fn snapshot(g: &impl GraphRead) -> Vec<RecordSnapshot> {
    g.record_views()
        .map(|record| match record {
            RecordView::Artifact(a) => RecordSnapshot {
                metadata: format!("artifact:{a:?}"),
                context: vec![],
                payload: vec![],
                links: vec![],
            },
            RecordView::Change(c) => RecordSnapshot {
                metadata: format!("change:{c:?}"),
                context: vec![],
                payload: vec![],
                links: vec![],
            },
            RecordView::Contribution(c) => RecordSnapshot {
                metadata: format!("contribution:{:?}", c.contribution_view()),
                context: c
                    .context_fields()
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .collect(),
                payload: c
                    .payload_fields()
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .collect(),
                links: c
                    .links()
                    .map(|l| (format!("{:?}", l.relation), l.target.to_owned()))
                    .collect(),
            },
        })
        .collect()
}
fn assert_contribution(c: &impl ContributionRead, expected: ContributionDraft, author: usize) {
    let view = c.contribution_view();
    assert_eq!(view.id, expected.id.as_str());
    assert_eq!(view.author, principal(author).actor().as_str());
    assert_eq!(view.subject, expected.subject.as_str());
    assert_eq!(view.kind, expected.kind);
    assert_eq!(view.schema, expected.schema.as_str());
    assert_eq!(view.context_id, expected.context.id.as_str());
    assert_eq!(view.rationale, expected.rationale);
    assert_eq!(view.discussion, None);
    assert!(c.context_fields().eq(expected
        .context
        .conditions
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))));
    assert!(c.payload_fields().eq(expected
        .payload
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))));
    assert!(c.links().eq(expected.links.iter().map(|l| LinkView {
        relation: (&l.relation).into(),
        target: l.target.as_str()
    })));
}

fn insertion_refinement<S: GraphStore + Default + Clone>() {
    // Each of three IDs is absent or binds one of four (author, payload) pairs.
    type State = [Option<(usize, usize)>; 3];
    let empty: State = [None; 3];
    let mut seen = BTreeSet::from([empty]);
    let mut pending = VecDeque::from([(empty, Graph::from_empty_store(S::default()).unwrap())]);
    let mut transitions = 0;
    while let Some((state, graph)) = pending.pop_front() {
        for n in 0..3 {
            for author in 0..2 {
                for variant in 0..2 {
                    let expected = match state[n] {
                        None => Ok(Inserted::New),
                        Some(pair) if pair == (author, variant) => Ok(Inserted::AlreadyPresent),
                        Some(_) => Err(Error::IdConflict),
                    };
                    let mut next = graph.clone();
                    let result = next.contribute(&principal(author), contribution(n, 0, variant));
                    assert_eq!(
                        result, expected,
                        "state={state:?} insert=({n},{author},{variant})"
                    );
                    transitions += 1;
                    let mut new_state = state;
                    if result == Ok(Inserted::New) {
                        new_state[n] = Some((author, variant));
                    } else {
                        assert_eq!(snapshot(&next), snapshot(&graph));
                    }
                    assert_eq!(next.len(), new_state.iter().flatten().count());
                    for (i, entry) in new_state.iter().enumerate() {
                        if let Some((actor, payload)) = entry {
                            let Some(RecordView::Contribution(c)) =
                                next.get_record(&id("claim", i))
                            else {
                                panic!("missing contribution")
                            };
                            assert_contribution(&c, contribution(i, 0, *payload), *actor);
                        }
                    }
                    if seen.insert(new_state) {
                        pending.push_back((new_state, next));
                    }
                }
            }
        }
    }
    assert_eq!(seen.len(), 125);
    assert_eq!(transitions, 1500);
    println!(
        "insertion model: {} states, {transitions} transitions",
        seen.len()
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Action {
    actor: usize,
    target: usize,
    replacement: Option<usize>,
}
type State = [Option<Action>; 3];

// Mathematically compute transitive closure, independent of Graph's DFS routine.
fn closure(state: &State) -> [[bool; 3]; 3] {
    let mut edges = [[false; 3]; 3];
    for a in state.iter().flatten() {
        if let Some(r) = a.replacement {
            edges[a.target][r] = true;
        }
    }
    for k in 0..3 {
        for i in 0..3 {
            for j in 0..3 {
                edges[i][j] |= edges[i][k] && edges[k][j];
            }
        }
    }
    edges
}
fn transition(
    state: &State,
    slot: usize,
    action: Action,
    authors: &[usize; 3],
    subjects: &[usize; 3],
) -> Result<Inserted, Error> {
    if let Some(old) = state[slot] {
        return if old == action {
            Ok(Inserted::AlreadyPresent)
        } else {
            Err(Error::IdConflict)
        };
    }
    // Target 3 is a real artifact, target 4 is absent.
    if action.target == 3 {
        return Err(Error::WrongTargetType);
    }
    if action.target == 4 {
        return Err(Error::MissingTarget);
    }
    if authors[action.target] != action.actor {
        return Err(Error::UnauthorizedChange);
    }
    if let Some(r) = action.replacement {
        if r == 3 {
            return Err(Error::WrongTargetType);
        }
        if r == 4 {
            return Err(Error::MissingTarget);
        }
        if authors[r] != action.actor {
            return Err(Error::UnauthorizedChange);
        }
        if r == action.target || subjects[r] != subjects[action.target] {
            return Err(Error::InvalidReplacement);
        }
        if closure(state)[r][action.target] {
            return Err(Error::SupersessionCycle);
        }
    }
    Ok(Inserted::New)
}
fn target(n: usize) -> RecordId {
    if n == 3 {
        id("artifact", 0)
    } else {
        id("claim", n)
    }
}
fn draft(slot: usize, action: Action) -> ChangeDraft {
    ChangeDraft {
        id: id("change", slot),
        target: target(action.target),
        reason: "model transition".into(),
        kind: action
            .replacement
            .map_or(ChangeKind::Withdraw, |r| ChangeKind::Supersede {
                replacement: target(r),
            }),
    }
}
fn assert_projection<S: GraphStore>(
    graph: &Graph<S>,
    state: &State,
    authors: &[usize; 3],
    subjects: &[usize; 3],
) {
    assert_eq!(graph.len(), 4 + state.iter().flatten().count());
    let reachable = closure(state);
    for n in 0..3 {
        assert!(!reachable[n][n], "supersession must be acyclic");
        let Some(RecordView::Contribution(c)) = graph.get_record(&id("claim", n)) else {
            panic!("original lost")
        };
        assert_contribution(&c, contribution(n, subjects[n], 0), authors[n]);
        let mut withdrawn = false;
        let mut replacements = Vec::new();
        for a in state.iter().flatten().filter(|a| a.target == n) {
            assert_eq!(a.actor, authors[n]);
            if let Some(r) = a.replacement {
                replacements.push(id("claim", r));
            } else {
                withdrawn = true;
            }
        }
        let expected = match (withdrawn, replacements.is_empty()) {
            (false, true) => Status::Active,
            (true, true) => Status::Withdrawn,
            (false, false) => Status::Superseded,
            (true, false) => Status::WithdrawnAndSuperseded,
        };
        assert_eq!(graph.status(&id("claim", n)), Ok(expected));
        assert_eq!(graph.replacement_ids(&id("claim", n)), replacements);
    }
    for (slot, a) in state.iter().enumerate() {
        if let Some(a) = a {
            let Some(RecordView::Change(c)) = graph.get_record(&id("change", slot)) else {
                panic!("change lost")
            };
            let expected = draft(slot, *a);
            assert_eq!(c.id, expected.id.as_str());
            assert_eq!(c.target, expected.target.as_str());
            assert_eq!(c.reason, expected.reason);
            assert_eq!(c.author, principal(a.actor).actor().as_str());
            assert_eq!(
                c.kind,
                match &expected.kind {
                    ChangeKind::Withdraw => ChangeKindView::Withdraw,
                    ChangeKind::Supersede { replacement } => ChangeKindView::Supersede {
                        replacement: replacement.as_str()
                    },
                }
            );
        }
    }
}

fn change_refinement<S: GraphStore + Default + Clone>() {
    // Normalize claim 0 to actor/subject 0. The remaining 16 configurations cover
    // every equality pattern of three claims over two actors and two subjects.
    let mut states = 0;
    let mut transitions = 0;
    let mut cycle_rejections = 0;
    let mut three_node_cycle = false;
    let mut concurrent = false;
    let mut combined_status = false;
    for config in 0..16 {
        let authors = [0, config & 1, (config >> 1) & 1];
        let subjects = [0, (config >> 2) & 1, (config >> 3) & 1];
        let mut base = Graph::from_empty_store(S::default()).unwrap();
        base.add_artifact(
            &principal(0),
            ArtifactDraft {
                id: id("artifact", 0),
                subject: SubjectId::new("subject:artifact").unwrap(),
                revision: "v1".into(),
                media_type: "text/plain".into(),
                location: None,
            },
        )
        .unwrap();
        for n in 0..3 {
            base.contribute(&principal(authors[n]), contribution(n, subjects[n], 0))
                .unwrap();
        }
        let initial: State = [None; 3];
        let mut seen = BTreeSet::from([initial]);
        let mut pending = VecDeque::from([(initial, base)]);
        while let Some((state, graph)) = pending.pop_front() {
            assert_projection(&graph, &state, &authors, &subjects);
            for n in 0..3 {
                let distinct: BTreeSet<_> = state
                    .iter()
                    .flatten()
                    .filter(|a| a.target == n)
                    .filter_map(|a| a.replacement)
                    .collect();
                concurrent |= distinct.len() == 2;
                combined_status |=
                    graph.status(&id("claim", n)) == Ok(Status::WithdrawnAndSuperseded);
            }
            for slot in 0..3 {
                for actor in 0..2 {
                    for target in 0..5 {
                        for replacement_code in 0..6 {
                            let action = Action {
                                actor,
                                target,
                                replacement: if replacement_code == 0 {
                                    None
                                } else {
                                    Some(replacement_code - 1)
                                },
                            };
                            let expected = transition(&state, slot, action, &authors, &subjects);
                            let mut next = graph.clone();
                            let result = next.change(&principal(actor), draft(slot, action));
                            assert_eq!(
                                result, expected,
                                "config={config} state={state:?} slot={slot} action={action:?}"
                            );
                            transitions += 1;
                            cycle_rejections +=
                                usize::from(result == Err(Error::SupersessionCycle));
                            if result == Err(Error::SupersessionCycle) {
                                let replacement = action.replacement.unwrap();
                                // No direct reverse edge: closure found a two-edge
                                // return path, so this attempt closes a three-node cycle.
                                three_node_cycle |= !state.iter().flatten().any(|a| {
                                    a.target == replacement && a.replacement == Some(action.target)
                                });
                            }
                            let mut next_state = state;
                            if result == Ok(Inserted::New) {
                                next_state[slot] = Some(action);
                            } else {
                                assert_eq!(
                                    snapshot(&next),
                                    snapshot(&graph),
                                    "rejection/replay mutated graph"
                                );
                            }
                            assert_projection(&next, &next_state, &authors, &subjects);
                            if seen.insert(next_state) {
                                pending.push_back((next_state, next));
                            }
                        }
                    }
                }
            }
        }
        states += seen.len();
    }
    assert_eq!(states, 2884, "finite domain coverage changed");
    assert_eq!(transitions, 519120, "finite domain coverage changed");
    assert!(cycle_rejections > 0, "cycle-check branch must be exercised");
    assert!(
        three_node_cycle,
        "three-node cycle rejection must be exercised"
    );
    assert!(concurrent, "concurrent alternatives must be reachable");
    assert!(combined_status, "withdrawn+superseded must be reachable");
    println!("change model: {states} states, {transitions} transitions, {cycle_rejections} cycle rejections");
}

#[test]
fn exhaustive_immutable_insertion_refinement() {
    insertion_refinement::<BTreeGraphStore>();
}
#[test]
fn exhaustive_sorted_insertion_refinement() {
    insertion_refinement::<SortedGraphStore>();
}
#[test]
fn exhaustive_change_transition_refinement() {
    change_refinement::<BTreeGraphStore>();
}
#[test]
fn exhaustive_sorted_change_transition_refinement() {
    change_refinement::<SortedGraphStore>();
}
