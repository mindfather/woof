//! Resolve the same synthetic artifact through owned and borrowed graphs.

#[path = "support/borrowed_graph.rs"]
mod borrowed;

use borrowed::BorrowedGraph;
use woof::{
  schema::{resolve_anchor, Anchor, Resolution},
  ActorId, ArtifactDraft, AuthenticatedPrincipal, Error, Graph, RecordId,
  SubjectId,
};

struct Session(ActorId);

impl AuthenticatedPrincipal for Session {
  fn actor(&self) -> &ActorId {
    &self.0
  }
}

fn main() -> Result<(), Error> {
  let actor = Session(ActorId::new("actor:example")?);
  let mut graph = Graph::new();
  let id = RecordId::new("artifact:example")?;
  graph.add_artifact(
    &actor,
    ArtifactDraft {
      id: id.clone(),
      subject: SubjectId::new("subject:example")?,
      revision: "version-1".into(),
      media_type: "text/plain".into(),
      location: None,
    },
  )?;

  let flat = BorrowedGraph::from_records(graph.records());
  let anchor = Anchor {
    record: id,
    part: None,
  };
  assert_eq!(resolve_anchor(&graph, &anchor), Resolution::Present);
  assert_eq!(resolve_anchor(&flat, &anchor), Resolution::Present);
  println!(
    "Default and borrowed flat-row graphs resolve the same exact version."
  );
  Ok(())
}
