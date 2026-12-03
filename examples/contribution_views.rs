//! Read a synthetic measurement from pooled strings via `ContributionRead`.

#[path = "support/pooled_contribution.rs"]
mod pooled;

use pooled::{report, Pooled};
use woof::{Kind, RelationView};

fn main() {
  let pool = [
    "claim:latency",
    "actor:engineer",
    "artifact:chain",
    "audio:measurement/v1",
    "context:session",
    "Measured round-trip latency for this buffer size.",
    "buffer",
    "128",
    "latency_ms",
    "8.5",
    "evidence:run",
    "forum",
    "topic:7/message:2",
  ];
  let measurement = Pooled {
    pool: &pool,
    metadata: [0, 1, 2, 3, 4, 5],
    kind: Kind::Observation,
    context: &[(6, 7)],
    payload: &[(8, 9)],
    links: &[(RelationView::Cites, 10)],
    discussion: Some((11, 12)),
  };
  print!("{}", report(&measurement));
}
