#[path = "../examples/support/pooled_contribution.rs"]
mod pooled;
use woof::*;

struct Principal(ActorId);
impl AuthenticatedPrincipal for Principal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn contribution(
    context: Fields,
    payload: Fields,
    links: Vec<Link>,
    discussion: Option<DiscussionRef>,
) -> Contribution {
    let p = Principal(ActorId::new("actor:a").unwrap());
    let mut graph = Graph::new();
    let id = RecordId::new("claim:a").unwrap();
    graph
        .contribute(
            &p,
            ContributionDraft {
                id: id.clone(),
                subject: RecordId::new("artifact:a").unwrap(),
                kind: Kind::Observation,
                schema: SchemaId::new("test:v1").unwrap(),
                context: Context {
                    id: ContextId::new("context:a").unwrap(),
                    conditions: context,
                },
                payload,
                rationale: "Measured, not ranked.".into(),
                links,
                discussion,
            },
        )
        .unwrap();
    match graph.get(&id).unwrap() {
        Record::Contribution(c) => c.clone(),
        _ => unreachable!(),
    }
}
#[derive(Debug, PartialEq, Eq)]
struct Projection<'a> {
    metadata: ContributionView<'a>,
    context: Vec<(&'a str, &'a str)>,
    payload: Vec<(&'a str, &'a str)>,
    links: Vec<LinkView<'a>>,
}
fn projection(c: &impl ContributionRead) -> Projection<'_> {
    Projection {
        metadata: c.contribution_view(),
        context: c.context_fields().collect(),
        payload: c.payload_fields().collect(),
        links: c.links().collect(),
    }
}
fn assert_contract(c: &impl ContributionRead) {
    let conditions: Vec<_> = c.context_fields().collect();
    let payload: Vec<_> = c.payload_fields().collect();
    for fields in [&conditions, &payload] {
        assert!(fields.windows(2).all(|w| w[0].0 < w[1].0));
    }
    assert_eq!(
        conditions,
        [("a", "context value"), ("z", "last condition")]
    );
    assert_eq!(payload, [("a", "payload value")]);
    assert_eq!(
        c.links().map(|l| l.target).collect::<Vec<_>>(),
        ["record:z", "record:a", "record:z"]
    );
}
#[test]
fn owned_and_pooled_reads_share_contract_and_consumer() {
    let owned = contribution(
        Fields::from([
            ("z".into(), "last condition".into()),
            ("a".into(), "context value".into()),
        ]),
        Fields::from([("a".into(), "payload value".into())]),
        vec![
            Link {
                relation: Relation::Cites,
                target: RecordId::new("record:z").unwrap(),
            },
            Link {
                relation: Relation::Custom(SchemaId::new("relation:test/v1").unwrap()),
                target: RecordId::new("record:a").unwrap(),
            },
            Link {
                relation: Relation::Cites,
                target: RecordId::new("record:z").unwrap(),
            },
        ],
        Some(DiscussionRef {
            system: "forum".into(),
            reference: "topic:1/message:2".into(),
        }),
    );
    let pool = [
        "claim:a",
        "actor:a",
        "artifact:a",
        "test:v1",
        "context:a",
        "Measured, not ranked.",
        "a",
        "context value",
        "z",
        "last condition",
        "payload value",
        "record:z",
        "record:a",
        "forum",
        "topic:1/message:2",
    ];
    let borrowed = pooled::Pooled {
        pool: &pool,
        metadata: [0, 1, 2, 3, 4, 5],
        kind: Kind::Observation,
        context: &[(6, 7), (8, 9)],
        payload: &[(6, 10)],
        links: &[
            (RelationView::Cites, 11),
            (RelationView::Custom("relation:test/v1"), 12),
            (RelationView::Cites, 11),
        ],
        discussion: Some((13, 14)),
    };
    assert_contract(&owned);
    assert_contract(&borrowed);
    assert_eq!(projection(&owned), projection(&borrowed));
    assert_eq!(pooled::report(&owned), pooled::report(&borrowed));
    assert_eq!(
        owned.payload_fields().next().unwrap().1.as_ptr(),
        owned.data().payload["a"].as_ptr()
    );
    assert_eq!(
        borrowed.payload_fields().next().unwrap().1.as_ptr(),
        pool[10].as_ptr()
    );
    assert_eq!(
        owned.contribution_view().rationale.as_ptr(),
        owned.data().rationale.as_ptr()
    );
}
#[test]
fn empty_collections_and_every_relation_remain_distinct() {
    let empty = contribution(Fields::new(), Fields::new(), vec![], None);
    assert!(empty.context_fields().next().is_none());
    assert!(empty.payload_fields().next().is_none());
    assert!(empty.links().next().is_none());
    assert_eq!(empty.contribution_view().discussion, None);
    let relations = [
        Relation::Cites,
        Relation::Supports,
        Relation::Challenges,
        Relation::RespondsTo,
        Relation::DerivedFrom,
        Relation::EvaluatedUnder,
        Relation::Custom(SchemaId::new("custom:v1").unwrap()),
    ];
    let record = contribution(
        Fields::new(),
        Fields::new(),
        relations
            .into_iter()
            .map(|relation| Link {
                relation,
                target: RecordId::new("target:a").unwrap(),
            })
            .collect(),
        None,
    );
    assert_eq!(
        record.links().map(|l| l.relation).collect::<Vec<_>>(),
        [
            RelationView::Cites,
            RelationView::Supports,
            RelationView::Challenges,
            RelationView::RespondsTo,
            RelationView::DerivedFrom,
            RelationView::EvaluatedUnder,
            RelationView::Custom("custom:v1")
        ]
    );
}
