#[path = "support/borrowed_graph.rs"]
mod borrowed;
use woof::{schema::*, *};

struct Principal(ActorId);
impl AuthenticatedPrincipal for Principal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn main() {
    let actor = Principal(ActorId::new("actor:example").unwrap());
    let mut graph = Graph::new();
    let id = RecordId::new("artifact:example").unwrap();
    graph
        .add_artifact(
            &actor,
            ArtifactDraft {
                id: id.clone(),
                subject: SubjectId::new("subject:example").unwrap(),
                revision: "version-1".into(),
                media_type: "text/plain".into(),
                location: None,
            },
        )
        .unwrap();
    let flat = borrowed::BorrowedGraph::from_records(graph.records());
    let anchor = Anchor {
        record: id,
        part: None,
    };
    assert_eq!(resolve_anchor(&graph, &anchor), Resolution::Present);
    assert_eq!(resolve_anchor(&flat, &anchor), Resolution::Present);
    println!("Default and borrowed flat-row graphs resolve the same exact version.");
}
