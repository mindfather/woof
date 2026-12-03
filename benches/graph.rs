//! Report in-memory operation timings on a synthetic contribution chain.
//! Read timings include dropping each result.

use std::{hint::black_box, time::Instant};
use woof::{
  ActorId, ArtifactDraft, AuthenticatedPrincipal, Context, ContextId,
  ContributionDraft, Fields, Graph, Kind, Link, RecordId, Relation, SchemaId,
  SubjectId,
};

const SAMPLES: usize = 9;
const READS_PER_SAMPLE: u128 = 50;
const WALK_NODES: usize = 128;
const WALK_DEPTH: usize = 64;

struct Session(ActorId);

impl AuthenticatedPrincipal for Session {
  fn actor(&self) -> &ActorId {
    &self.0
  }
}

fn record_id(value: impl Into<String>) -> RecordId {
  RecordId::new(value).unwrap()
}

fn linked_drafts(count: usize, artifact: &RecordId) -> Vec<ContributionDraft> {
  let schema = SchemaId::new("bench:observation/v1").unwrap();
  let context = Context {
    id: ContextId::new("bench:context").unwrap(),
    conditions: Fields::new(),
  };
  let mut previous = artifact.clone();
  (1..=count)
    .map(|n| {
      let id = record_id(format!("claim:{n}"));
      let mut links = vec![Link {
        relation: Relation::Cites,
        target: std::mem::replace(&mut previous, id.clone()),
      }];
      if n % 10 == 0 {
        links.push(Link {
          relation: Relation::Cites,
          target: record_id(format!("evidence:missing-{n}")),
        });
      }
      ContributionDraft {
        id,
        subject: artifact.clone(),
        kind: Kind::Observation,
        schema: schema.clone(),
        context: context.clone(),
        payload: Fields::new(),
        rationale: "Synthetic observation.".into(),
        links,
        discussion: None,
      }
    })
    .collect()
}

fn time_contributions(
  session: &Session,
  artifact: &ArtifactDraft,
  drafts: Vec<ContributionDraft>,
) -> (Graph, u128) {
  let mut graph = Graph::new();
  graph.add_artifact(session, artifact.clone()).unwrap();
  let count = drafts.len() as u128;

  let start = Instant::now();
  for draft in drafts {
    black_box(graph.contribute(session, draft).unwrap());
  }
  let ns_per_contribution = start.elapsed().as_nanos() / count;
  (graph, ns_per_contribution)
}

fn time_reads<T>(mut read: impl FnMut() -> T) -> [u128; SAMPLES] {
  std::array::from_fn(|_| {
    let start = Instant::now();
    for _ in 0..READS_PER_SAMPLE {
      drop(black_box(read()));
    }
    start.elapsed().as_nanos() / READS_PER_SAMPLE
  })
}

fn report(operation: &str, count: usize, mut samples: [u128; SAMPLES]) {
  samples.sort_unstable();
  let median = samples[SAMPLES / 2];
  let min = samples[0];
  let max = samples[SAMPLES - 1];
  println!(
    "{operation} contributions={count} ns/op: median={median} \
     min={min} max={max}"
  );
}

fn main() {
  let session = Session(ActorId::new("actor:bench").unwrap());
  let artifact = ArtifactDraft {
    id: record_id("artifact:bench"),
    subject: SubjectId::new("subject:bench").unwrap(),
    revision: "1".into(),
    media_type: "text/plain".into(),
    location: None,
  };
  for count in [100, 1000] {
    let drafts = linked_drafts(count, &artifact.id);
    let root = &drafts.last().unwrap().id;

    // Warm up each operation and check that the fixture exercises the chain.
    let (graph, _) = time_contributions(&session, &artifact, drafts.clone());
    let traverse = || graph.traverse(root, WALK_NODES, WALK_DEPTH).unwrap();
    let walk = traverse();
    // One claim per depth level, plus the artifact every claim names as its
    // subject.
    assert_eq!(walk.visited.len(), WALK_DEPTH + 2);
    assert!(!walk.unresolved.is_empty());
    assert!(walk.truncated);
    assert_eq!(graph.unresolved().len(), count / 10);

    let contribution_samples = std::array::from_fn(|_| {
      time_contributions(&session, &artifact, drafts.clone()).1
    });
    report("contribute", count, contribution_samples);
    let walk_label = format!("traverse(depth={WALK_DEPTH},nodes={WALK_NODES})");
    report(&walk_label, count, time_reads(traverse));
    report("unresolved", count, time_reads(|| graph.unresolved()));
  }
}
