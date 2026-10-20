use woof::*;

// Stand-in for an identity obtained from the application's authenticated session.
struct Session(ActorId);
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn id(s: &str) -> RecordId {
    RecordId::new(s).unwrap()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut graph = Graph::new();
    let alice = Session(ActorId::new("automugen:alice")?);
    let bob = Session(ActorId::new("automugen:bob")?);
    graph.add_artifact(
        &alice,
        ArtifactDraft {
            id: id("ai:revision-b"),
            subject: SubjectId::new("character:example")?,
            revision: "git:example-revision-b (fixture, not a verified digest)".into(),
            media_type: "application/octet-stream".into(),
            location: None,
        },
    )?;
    let mut add = |actor: &Session, name: &str, kind, rationale: &str, links: Vec<Link>| {
        graph.contribute(
            actor,
            ContributionDraft {
                id: id(name),
                subject: id("ai:revision-b"),
                kind,
                schema: SchemaId::new("automugen:workshop/v1").unwrap(),
                context: Context {
                    id: ContextId::new("evaluation:roster-r-defensive-opponents").unwrap(),
                    conditions: Fields::from([
                        ("roster".into(), "fixture-r".into()),
                        ("opponents".into(), "defensive subset".into()),
                        ("seeds".into(), "1,2,3".into()),
                    ]),
                },
                payload: match kind {
                    Kind::Prediction => Fields::from([
                        ("metric".into(), "punished_overcommit_count".into()),
                        ("expected_direction".into(), "increase_vs_a".into()),
                    ]),
                    Kind::Outcome => Fields::from([
                        ("a_count".into(), "3".into()),
                        ("b_count".into(), "7".into()),
                        ("fixture".into(), "true".into()),
                    ]),
                    _ => Fields::from([("fixture".into(), "true".into())]),
                },
                rationale: rationale.into(),
                links,
                discussion: None,
            },
        )
    };
    add(
        &alice,
        "claim:recommend",
        Kind::Recommendation,
        "Try B for its stronger pressure.",
        vec![],
    )?;
    add(&bob, "claim:prediction", Kind::Prediction,
        "Before deployment: B will overcommit against defensive opponents in roster R; compare punish frequency over the same seeds.",
        vec![Link { relation: Relation::Challenges, target: id("claim:recommend") }])?;
    add(
        &alice,
        "claim:decision",
        Kind::Decision,
        "Deploy B for this evaluation, with Bob's dissent retained.",
        vec![],
    )?;
    add(&alice, "claim:outcome", Kind::Outcome, "Fixture: more punishes observed against defensive opponents; other matchups not evaluated.",
        vec![Link { relation: Relation::RespondsTo, target: id("claim:prediction") }, Link { relation: Relation::Cites, target: id("evaluation:result") }])?;
    add(&bob, "claim:assessment", Kind::Assessment, "These observations support the narrow prediction, not a claim that B is universally worse.",
        vec![Link { relation: Relation::Cites, target: id("claim:outcome") }])?;
    graph.add_artifact(
        &alice,
        ArtifactDraft {
            id: id("evaluation:result"),
            subject: SubjectId::new("evaluation:fixture-r")?,
            revision: "fixture-result-1".into(),
            media_type: "application/json".into(),
            location: None,
        },
    )?;
    assert!(graph.unresolved().is_empty());
    assert_eq!(graph.status(&id("claim:prediction"))?, Status::Active);
    assert_eq!(
        graph
            .related(&id("claim:recommend"), &Relation::Challenges)
            .len(),
        1
    );
    println!(
        "Automugen: {} records; decision, dissent, outcome and assessment coexist.",
        graph.len()
    );
    Ok(())
}
