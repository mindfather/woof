//! Dependency-free timing smoke test, not a statistically rigorous regression gate.
use std::{hint::black_box, time::Instant};
use woof::*;
struct Session(ActorId);
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn main() {
    let session = Session(ActorId::new("actor:bench").unwrap());
    for size in [100, 1000] {
        let drafts: Vec<_> = (0..size)
            .map(|n| ArtifactDraft {
                id: RecordId::new(format!("artifact:{n}")).unwrap(),
                subject: SubjectId::new("subject:bench").unwrap(),
                revision: "1".into(),
                media_type: "text/plain".into(),
                location: None,
            })
            .collect();
        let mut samples = Vec::new();
        for _ in 0..9 {
            let start = Instant::now();
            for _ in 0..100 {
                let mut graph = Graph::new();
                for draft in &drafts {
                    black_box(graph.add_artifact(&session, draft.clone()).unwrap());
                }
                black_box(graph.traverse(&drafts[0].id, 128, 8).unwrap());
                black_box(graph.unresolved());
            }
            samples.push(start.elapsed().as_nanos() / 100);
        }
        samples.sort_unstable();
        println!(
            "insert_clone_traverse_unresolved size={size} median_ns={} min_ns={} max_ns={}",
            samples[4], samples[0], samples[8]
        );
    }
}
