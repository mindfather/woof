//! Compile the alternative backend outside the library's privacy boundary.
//! Including its source avoids a divergent duplicate implementation in fixtures.
extern crate alloc;
use woof::*;
#[path = "../src/sorted_graph.rs"]
mod external;

struct Principal(ActorId);
impl AuthenticatedPrincipal for Principal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
#[test]
fn packed_backend_needs_only_public_extension_contracts() {
    let mut graph = Graph::from_empty_store(external::SortedGraphStore::default()).unwrap();
    let id = RecordId::new("claim:external").unwrap();
    graph
        .contribute(
            &Principal(ActorId::new("host:owner").unwrap()),
            ContributionDraft {
                id: id.clone(),
                subject: RecordId::new("artifact:unresolved").unwrap(),
                kind: Kind::Observation,
                schema: SchemaId::new("test:claim/v1").unwrap(),
                context: Context {
                    id: ContextId::new("test:context").unwrap(),
                    conditions: Fields::new(),
                },
                payload: [("x".into(), "1".into())].into(),
                rationale: "External representation.".into(),
                links: vec![],
                discussion: None,
            },
        )
        .unwrap();
    let RecordView::Contribution(c) = graph.get_record(&id).unwrap() else {
        panic!()
    };
    assert_eq!(c.payload_fields().collect::<Vec<_>>(), vec![("x", "1")]);
    assert_eq!(graph.status(&id), Ok(Status::Active));
}
