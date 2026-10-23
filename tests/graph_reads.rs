#[path = "../examples/support/borrowed_graph.rs"]
mod borrowed;
use woof::{schema::*, *};

struct Principal(ActorId);
impl AuthenticatedPrincipal for Principal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn id(s: &str) -> RecordId {
    RecordId::new(s).unwrap()
}
fn anchor(s: &str, part: Option<&str>) -> Anchor {
    Anchor {
        record: id(s),
        part: part.map(|s| PartId::new(s).unwrap()),
    }
}
fn draft(name: &str) -> ContributionDraft {
    ContributionDraft {
        id: id(name),
        subject: id("artifact:a"),
        kind: Kind::Interpretation,
        schema: SchemaId::new("domain:claim/v1").unwrap(),
        context: Context {
            id: ContextId::new("context:a").unwrap(),
            conditions: Fields::from([("condition".into(), "constant".into())]),
        },
        payload: Fields::new(),
        rationale: "Synthetic fixture".into(),
        links: vec![],
        discussion: Some(DiscussionRef {
            system: "forum".into(),
            reference: "thread:a".into(),
        }),
    }
}
fn fixture() -> Graph {
    let p = Principal(ActorId::new("actor:a").unwrap());
    let mut graph = Graph::new();
    graph
        .add_artifact(
            &p,
            ArtifactDraft {
                id: id("artifact:a"),
                subject: SubjectId::new("subject:a").unwrap(),
                revision: "v1".into(),
                media_type: "text/plain".into(),
                location: Some("local:a".into()),
            },
        )
        .unwrap();
    for name in ["claim:a", "claim:b", "unknown:a"] {
        graph.contribute(&p, draft(name)).unwrap();
    }
    let reasoning = Schema::Reasoning(ReasoningV1 {
        conclusion: anchor("claim:a", None),
        method: id("artifact:a"),
        frame: None,
        clauses: vec![Clause {
            id: PartId::new("premise").unwrap(),
            role: ClauseRole::Premise,
            claim: anchor("claim:b", None),
        }],
    });
    let d = reasoning.apply_to(draft("reasoning:a")).unwrap();
    graph.contribute(&p, d).unwrap();
    let mut malformed = reasoning.apply_to(draft("malformed:a")).unwrap();
    malformed.payload.clear();
    graph.contribute(&p, malformed).unwrap();
    graph
        .change(
            &p,
            ChangeDraft {
                id: id("change:a"),
                target: id("claim:a"),
                kind: ChangeKind::Supersede {
                    replacement: id("claim:b"),
                },
                reason: "Test exact versions".into(),
            },
        )
        .unwrap();
    graph
        .change(
            &p,
            ChangeDraft {
                id: id("change:b"),
                target: id("claim:a"),
                kind: ChangeKind::Withdraw,
                reason: "Test structural presence".into(),
            },
        )
        .unwrap();
    graph
}
fn assert_resolution_contract(graph: &(impl GraphRead + ?Sized)) {
    for (name, part, expected) in [
        ("absent:a", None, Resolution::MissingRecord),
        ("artifact:a", None, Resolution::Present),
        ("artifact:a", Some("part"), Resolution::WrongRecordKind),
        ("change:a", Some("part"), Resolution::WrongRecordKind),
        ("unknown:a", Some("part"), Resolution::UnsupportedSchema),
        ("malformed:a", Some("part"), Resolution::MalformedSchema),
        ("malformed:a", None, Resolution::Present),
        ("reasoning:a", Some("premise"), Resolution::Present),
        ("reasoning:a", Some("conclusion"), Resolution::Present),
        ("reasoning:a", Some("missing"), Resolution::MissingPart),
        ("claim:a", None, Resolution::Present), // withdrawn/superseded but pinned
    ] {
        assert_eq!(
            resolve_anchor(graph, &anchor(name, part)),
            expected,
            "{name} {part:?}"
        );
    }
    for (target, clause, expected) in [
        ("reasoning:a", Some("premise"), Resolution::Present),
        ("reasoning:a", Some("conclusion"), Resolution::MissingPart),
        ("reasoning:a", Some("missing"), Resolution::MissingPart),
        ("reasoning:a", None, Resolution::Present),
        ("artifact:a", None, Resolution::WrongRecordKind),
        ("unknown:a", None, Resolution::UnsupportedSchema),
        ("malformed:a", None, Resolution::MalformedSchema),
    ] {
        let schema = Schema::Assessment(AssessmentV1 {
            question: SchemaId::new(if clause.is_some() {
                CONDITION_HOLDS
            } else {
                RULE_APPLICABLE
            })
            .unwrap(),
            target: AssessmentTarget::Application {
                reasoning: id(target),
                case: id("claim:a"),
                clause: clause.map(|s| PartId::new(s).unwrap()),
            },
            answer: Answer::Undetermined,
            method: id("artifact:a"),
            frame: None,
            basis: vec![],
        });
        let diagnostics = resolve_references(graph, &schema).unwrap();
        assert_eq!(
            diagnostics
                .iter()
                .find(|d| d.reference.field == "target.reasoning")
                .unwrap()
                .resolution,
            expected
        );
    }
    let schema = Schema::Reasoning(ReasoningV1 {
        conclusion: anchor("claim:a", None),
        method: id("absent:a"),
        frame: Some(id("reasoning:a")),
        clauses: vec![],
    });
    let diagnostics = resolve_references(graph, &schema).unwrap();
    assert_eq!(
        diagnostics.iter().map(|d| d.resolution).collect::<Vec<_>>(),
        [
            Resolution::Present,
            Resolution::MissingRecord,
            Resolution::WrongSchema
        ]
    );
}
#[test]
fn default_and_borrowed_flat_graphs_share_resolution_contract() {
    let graph = fixture();
    let flat = borrowed::BorrowedGraph::from_records(graph.records());
    assert_resolution_contract(&graph);
    assert_resolution_contract(&flat);
    assert_eq!(
        flat.record_views()
            .map(|r| r.id().to_owned())
            .collect::<Vec<_>>(),
        graph
            .records()
            .map(|r| r.id().as_str().to_owned())
            .collect::<Vec<_>>()
    );
    for owned in graph.records() {
        let projected = flat.get_record(owned.id()).unwrap();
        assert!(projected.semantically_eq(owned));
        assert_eq!(
            projected.reference_ids(),
            owned.references().into_iter().cloned().collect::<Vec<_>>()
        );
        for other in graph.records().filter(|r| r.id() != owned.id()) {
            assert!(!projected.semantically_eq(other));
        }
    }
}

#[test]
fn replay_comparison_checks_every_contribution_field_and_duplicate_link() {
    let principal = Principal(ActorId::new("actor:a").unwrap());
    let mut baseline = draft("claim:same");
    baseline.payload.insert("result".into(), "one".into());
    baseline.links.push(Link {
        relation: Relation::Cites,
        target: id("artifact:a"),
    });
    let mut graph = Graph::new();
    graph.contribute(&principal, baseline.clone()).unwrap();
    let flat = borrowed::BorrowedGraph::from_records(graph.records());
    let projected = flat.get_record(&baseline.id).unwrap();
    for field in 0..14 {
        let mut changed = baseline.clone();
        let mut actor = Principal(principal.0.clone());
        match field {
            0 => changed.id = id("claim:other"),
            1 => actor.0 = ActorId::new("actor:other").unwrap(),
            2 => changed.subject = id("artifact:other"),
            3 => changed.kind = Kind::Preference,
            4 => changed.schema = SchemaId::new("domain:other/v1").unwrap(),
            5 => changed.context.id = ContextId::new("context:other").unwrap(),
            6 => {
                changed
                    .context
                    .conditions
                    .insert("condition".into(), "different".into());
            }
            7 => {
                changed.payload.insert("result".into(), "different".into());
            }
            8 => changed.rationale = "Different rationale".into(),
            9 => changed.discussion.as_mut().unwrap().system = "chat".into(),
            10 => changed.discussion.as_mut().unwrap().reference = "thread:other".into(),
            11 => changed.links[0].relation = Relation::Supports,
            12 => changed.links[0].target = id("artifact:other"),
            13 => changed.links.push(changed.links[0].clone()),
            _ => unreachable!(),
        }
        let mut other = Graph::new();
        let other_id = changed.id.clone();
        other.contribute(&actor, changed).unwrap();
        assert!(
            !projected.semantically_eq(other.get(&other_id).unwrap()),
            "field {field}"
        );
    }
}
