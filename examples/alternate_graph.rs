//! Run with `cargo run --example alternate_graph`.
//! The same authenticated engine operates on a different stored field layout.
use woof::*;

struct Session(ActorId);
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}

// Consumers take the read contract, not a particular storage representation.
fn payload_value<C: ContributionRead>(contribution: &C, key: &str) -> Option<String> {
    contribution
        .payload_fields()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.to_owned())
}

fn main() -> Result<(), Error> {
    let session = Session(ActorId::new("host:alice")?);
    let mut graph = Graph::from_empty_store(SortedGraphStore::default())?;
    let claim = RecordId::new("claim:mix")?;
    graph.contribute(
        &session,
        ContributionDraft {
            id: claim.clone(),
            subject: RecordId::new("artifact:mix-v1")?,
            kind: Kind::Observation,
            schema: SchemaId::new("studio:observation/v1")?,
            context: Context {
                id: ContextId::new("studio:session")?,
                conditions: [("monitoring".into(), "headphones".into())].into(),
            },
            payload: [("result".into(), "bass masks kick".into())].into(),
            rationale: "Observed in this monitoring context, not a universal taste judgment."
                .into(),
            links: vec![],
            discussion: None,
        },
    )?;
    let RecordView::Contribution(contribution) = graph.get_record(&claim).unwrap() else {
        unreachable!()
    };
    assert_eq!(
        payload_value(&contribution, "result").as_deref(),
        Some("bass masks kick")
    );
    assert_eq!(graph.status(&claim)?, Status::Active);
    assert_eq!(graph.unresolved().len(), 1);
    println!(
        "{}: {}",
        contribution.contribution_view().id,
        payload_value(&contribution, "result").unwrap()
    );
    Ok(())
}
