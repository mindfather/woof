//! Synthetic workshops, not observations about real characters or audio sessions.
use woof::schema::*;
use woof::*;

struct Session(ActorId);
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn id(s: &str) -> RecordId {
    RecordId::new(s).unwrap()
}
fn part(s: &str) -> PartId {
    PartId::new(s).unwrap()
}
fn anchor(s: &str) -> Anchor {
    Anchor {
        record: id(s),
        part: None,
    }
}
fn draft(name: &str, kind: Kind, rationale: &str) -> ContributionDraft {
    ContributionDraft {
        id: id(name),
        subject: id("task:workshop"),
        kind,
        schema: SchemaId::new("fixture:domain/v1").unwrap(),
        context: Context {
            id: ContextId::new("fixture:controlled-case").unwrap(),
            conditions: Fields::from([("synthetic".into(), "true".into())]),
        },
        payload: Fields::new(),
        rationale: rationale.into(),
        links: vec![],
        discussion: None,
    }
}
fn insert(graph: &mut Graph, actor: &Session, name: &str, schema: Schema) {
    // Encoding is explicit; apply_to replaces only kind/schema/payload/links.
    let encoded = schema.encode().unwrap();
    let d = schema
        .apply_to(draft(
            name,
            Kind::Interpretation,
            "Synthetic attributed claim.",
        ))
        .unwrap();
    assert_eq!(d.payload, encoded.payload);
    contribute_checked(graph, actor, d).unwrap();
    let Some(Record::Contribution(c)) = graph.get(&id(name)) else {
        panic!("missing fixture")
    };
    assert_eq!(decode(c).unwrap(), schema);
}
fn workshop(label: &str, measurement: &str, condition: &str, blocker: &str) {
    let mut graph = Graph::new();
    // Real hosts must derive these principals from their authentication layer.
    let alice = Session(ActorId::new("fixture:alice").unwrap());
    let bob = Session(ActorId::new("fixture:bob").unwrap());
    graph
        .add_artifact(
            &alice,
            ArtifactDraft {
                id: id("task:workshop"),
                subject: SubjectId::new("fixture:workshop").unwrap(),
                revision: "synthetic-v1".into(),
                media_type: "text/plain".into(),
                location: None,
            },
        )
        .unwrap();
    for (name, kind, text) in [
        ("claim:measurement", Kind::Observation, measurement),
        ("claim:condition", Kind::Interpretation, condition),
        ("claim:blocker", Kind::Interpretation, blocker),
        (
            "claim:recommendation",
            Kind::Recommendation,
            "Try candidate B under this frame.",
        ),
        (
            "claim:alternative",
            Kind::Recommendation,
            "Keep candidate A under another objective.",
        ),
        (
            "case:controlled",
            Kind::Observation,
            "Synthetic controlled case.",
        ),
        (
            "case:other",
            Kind::Observation,
            "Synthetic case without the prerequisite.",
        ),
        (
            "method:evaluation",
            Kind::Interpretation,
            "Fixture evaluation procedure.",
        ),
        (
            "community:workshop",
            Kind::Interpretation,
            "Fixture community.",
        ),
        (
            "goal:reliability",
            Kind::Preference,
            "Prefer repeatable performance.",
        ),
        (
            "goal:expression",
            Kind::Preference,
            "Prefer expressive variation.",
        ),
        (
            "source:run",
            Kind::Observation,
            "One synthetic underlying run.",
        ),
        (
            "report:left",
            Kind::Observation,
            "First report of that run.",
        ),
        (
            "report:right",
            Kind::Observation,
            "Second report of the same run.",
        ),
        (
            "claim:prediction",
            Kind::Prediction,
            "B may fail when the prerequisite changes.",
        ),
        (
            "claim:review",
            Kind::Interpretation,
            "Review after a changed-condition trial.",
        ),
        (
            "claim:outcome",
            Kind::Outcome,
            "Synthetic trial only: the prerequisite changed; reassess.",
        ),
    ] {
        graph.contribute(&alice, draft(name, kind, text)).unwrap();
    }
    for (name, goal) in [
        ("frame:reliability", "goal:reliability"),
        ("frame:expression", "goal:expression"),
    ] {
        insert(
            &mut graph,
            &alice,
            name,
            Schema::Frame(EvaluationFrameV1 {
                community: id("community:workshop"),
                entries: vec![FrameEntry {
                    id: part("objective"),
                    role: FrameRole::Objective,
                    definition: id(goal),
                }],
            }),
        );
    }
    let reasoning = Schema::Reasoning(ReasoningV1 {
        conclusion: anchor("claim:recommendation"),
        method: id("method:evaluation"),
        frame: Some(id("frame:reliability")),
        clauses: vec![
            Clause {
                id: part("blocker"),
                role: ClauseRole::Defeater,
                claim: anchor("claim:blocker"),
            },
            Clause {
                id: part("condition"),
                role: ClauseRole::Prerequisite,
                claim: anchor("claim:condition"),
            },
            Clause {
                id: part("measurement"),
                role: ClauseRole::Premise,
                claim: anchor("claim:measurement"),
            },
        ],
    });
    insert(&mut graph, &alice, "reasoning:v1", reasoning.clone());
    // Presence, condition truth, and overall applicability are distinct questions.
    for (name, case, clause, answer) in [
        (
            "assessment:condition",
            "case:controlled",
            Some("condition"),
            Answer::Affirmed,
        ),
        (
            "assessment:blocker",
            "case:controlled",
            Some("blocker"),
            Answer::Undetermined,
        ),
        (
            "assessment:other",
            "case:other",
            Some("condition"),
            Answer::Denied,
        ),
        (
            "assessment:applicable",
            "case:controlled",
            None,
            Answer::Undetermined,
        ),
    ] {
        insert(
            &mut graph,
            &alice,
            name,
            Schema::Assessment(
                AssessmentV1::new(
                    AssessmentTarget::Application {
                        reasoning: id("reasoning:v1"),
                        case: id(case),
                        clause: clause.map(part),
                    },
                    answer,
                    id("method:evaluation"),
                )
                .unwrap(),
            ),
        );
    }
    let exact = Anchor {
        record: id("reasoning:v1"),
        part: Some(part("measurement")),
    };
    insert(
        &mut graph,
        &bob,
        "objection:extrapolation",
        Schema::Objection(ObjectionV1 {
            target: exact.clone(),
            issue: ObjectionKind::InferenceUnsupported,
            counter: Some(anchor("claim:alternative")),
            basis: vec![id("claim:measurement")],
        }),
    );
    for (name, output) in [
        ("lineage:left", "report:left"),
        ("lineage:right", "report:right"),
    ] {
        insert(
            &mut graph,
            &alice,
            name,
            Schema::Lineage(LineageV1 {
                output: id(output),
                inputs: vec![SourceUse {
                    id: part("source"),
                    source: id("source:run"),
                    role: SourceRole::ReportedFrom,
                }],
                method: None,
            }),
        );
    }
    // This is Bob's dependence judgment, not an automatic independence calculation.
    insert(
        &mut graph,
        &bob,
        "assessment:independence",
        Schema::Assessment(
            AssessmentV1::new(
                AssessmentTarget::Dependence {
                    left: id("report:left"),
                    right: id("report:right"),
                    for_claim: id("claim:measurement"),
                },
                Answer::Denied,
                id("method:evaluation"),
            )
            .unwrap(),
        ),
    );
    insert(
        &mut graph,
        &alice,
        "assessment:capability",
        Schema::Assessment(
            AssessmentV1::new(
                AssessmentTarget::Capability {
                    actor: bob.actor().clone(),
                    task: id("task:workshop"),
                },
                Answer::Affirmed,
                id("method:evaluation"),
            )
            .unwrap(),
        ),
    );
    graph.contribute(&bob, draft("preference:bob", Kind::Preference,
        "I prefer A's character; this is not an assertion of incompetence or measurement error.")).unwrap();
    insert(
        &mut graph,
        &alice,
        "decision:trial",
        Schema::Adoption(AdoptionV1 {
            selected: id("claim:recommendation"),
            process: id("method:evaluation"),
            frame: Some(id("frame:reliability")),
            considered: vec![id("claim:alternative")],
            dissent: vec![id("claim:prediction"), id("objection:extrapolation")],
            review_when: vec![id("claim:review")],
        }),
    );
    assert_eq!(graph.status(&id("preference:bob")).unwrap(), Status::Active);
    assert_eq!(
        graph.status(&id("claim:alternative")).unwrap(),
        Status::Active
    );
    // No host execution follows: an adoption is a recorded choice, not authority.
    let missing = anchor("claim:later-import");
    assert_eq!(resolve_anchor(&graph, &missing), Resolution::MissingRecord);
    graph
        .contribute(
            &alice,
            draft(
                "claim:later-import",
                Kind::Observation,
                "Synthetic late import.",
            ),
        )
        .unwrap();
    assert_eq!(resolve_anchor(&graph, &missing), Resolution::Present);
    insert(&mut graph, &alice, "reasoning:v2", reasoning.clone());
    graph
        .change(
            &alice,
            ChangeDraft {
                id: id("change:reasoning"),
                target: id("reasoning:v1"),
                kind: ChangeKind::Supersede {
                    replacement: id("reasoning:v2"),
                },
                reason: "Synthetic revision; do not retarget prior objections.".into(),
            },
        )
        .unwrap();
    assert_eq!(resolve_anchor(&graph, &exact), Resolution::Present);
    assert_eq!(exact.record, id("reasoning:v1"));
    assert!(resolve_references(&graph, &reasoning)
        .unwrap()
        .iter()
        .all(|d| d.resolution == Resolution::Present));
    assert!(graph.unresolved().is_empty());
    println!("{label}: {} synthetic records; scoped reasoning, dissent, source dependence, taste and exact revision anchors coexist. No host action executed.", graph.len());
}
fn main() {
    workshop(
        "Automugen",
        "Fixture: B blocks 70 of 100 attacks in one fixed matchup.",
        "The matchup and harness version match the trial.",
        "The rival can exploit a different timing pattern.",
    );
    workshop(
        "Ableton",
        "Fixture: B adds 7 ms latency at the chosen sample rate and buffer.",
        "The task is an offline render rather than live monitoring.",
        "Latency makes the live-monitoring task unsuitable.",
    );
}
