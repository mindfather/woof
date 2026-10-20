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
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut graph = Graph::new();
    let a = Session(ActorId::new("studio:alice")?);
    let b = Session(ActorId::new("studio:bob")?);
    graph.add_artifact(
        &a,
        ArtifactDraft {
            id: id("audio:chain-b"),
            subject: SubjectId::new("project:drums")?,
            revision: "fixture-chain-b".into(),
            media_type: "audio/wav".into(),
            location: None,
        },
    )?;
    for (actor, name, kind, rationale) in [
        (&a, "note:measurement", Kind::Observation, "Fixture: chain B reduces measured transient peaks on source S."),
        (&a, "note:taste-a", Kind::Preference, "For this mix I prefer B's controlled transients."),
        (&b, "note:taste-b", Kind::Preference, "For this mix I prefer A's punch."),
        (&b, "note:prediction", Kind::Prediction, "At the specified input gain, B's render will remain below the sample peak ceiling."),
        (&a, "note:outcome", Kind::Outcome, "Fixture: the render remains below that ceiling; this does not establish true-peak behavior or sound quality."),
    ] {
        graph.contribute(actor, ContributionDraft {
            id: id(name), subject: id("audio:chain-b"), kind,
            schema: SchemaId::new("studio:comparison/v1")?,
            context: Context { id: ContextId::new("session:source-s-fixed-gain")?,
                conditions: Fields::from([("source".into(), "fixture-s".into()), ("input_gain_db".into(), "0".into()), ("sample_peak_ceiling_dbfs".into(), "-1".into())]) },
            payload: match kind {
                Kind::Prediction => Fields::from([("metric".into(), "sample_peak_dbfs".into()), ("expected_upper_bound".into(), "-1".into())]),
                Kind::Outcome => Fields::from([("sample_peak_dbfs".into(), "-1.2".into()), ("fixture".into(), "true".into())]),
                _ => Fields::from([("fixture".into(), "true".into())]),
            },
            rationale: rationale.into(),
            links: match kind {
                Kind::Outcome => vec![Link { relation: Relation::RespondsTo, target: id("note:prediction") }, Link { relation: Relation::Cites, target: id("audio:measurement") }],
                Kind::Prediction => vec![Link { relation: Relation::Cites, target: id("note:measurement") }],
                _ => vec![],
            }, discussion: None,
        })?;
    }
    graph.add_artifact(
        &a,
        ArtifactDraft {
            id: id("audio:measurement"),
            subject: SubjectId::new("project:drums")?,
            revision: "fixture-render-measurement-1".into(),
            media_type: "text/plain".into(),
            location: None,
        },
    )?;
    assert!(graph.unresolved().is_empty());
    assert_eq!(
        graph
            .related(&id("note:prediction"), &Relation::RespondsTo)
            .len(),
        1
    );
    assert_eq!(graph.status(&id("note:taste-a"))?, Status::Active);
    assert_eq!(graph.status(&id("note:taste-b"))?, Status::Active);
    println!(
        "Ableton: {} records; shared observation and different tastes coexist without a score.",
        graph.len()
    );
    Ok(())
}
