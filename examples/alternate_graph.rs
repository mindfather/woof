//! Store a synthetic observation in a sorted graph with packed rows.

#[path = "support/sorted_graph.rs"]
mod sorted_graph;

use sorted_graph::SortedGraphStore;
use woof::{
  ActorId, AuthenticatedPrincipal, Context, ContextId, ContributionDraft,
  ContributionRead, Error, Graph, GraphRead, Kind, RecordId, RecordView,
  SchemaId, Status,
};

struct Session(ActorId);

impl AuthenticatedPrincipal for Session {
  fn actor(&self) -> &ActorId {
    &self.0
  }
}

// Consumers can borrow fields without depending on the row layout.
fn payload_value<'a>(
  contribution: &'a impl ContributionRead,
  key: &str,
) -> Option<&'a str> {
  contribution
    .payload_fields()
    .find(|(k, _)| *k == key)
    .map(|(_, value)| value)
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
      rationale: "On these headphones, the bass masks the kick drum.".into(),
      links: vec![],
      discussion: None,
    },
  )?;
  let RecordView::Contribution(contribution) =
    graph.get_record(claim.as_str()).unwrap()
  else {
    unreachable!()
  };
  let result = payload_value(&contribution, "result");
  assert_eq!(result, Some("bass masks kick"));
  assert_eq!(graph.status(&claim)?, Status::Active);
  assert_eq!(graph.unresolved().len(), 1);
  println!(
    "{}: {}",
    contribution.contribution_view().id,
    result.unwrap()
  );
  Ok(())
}
