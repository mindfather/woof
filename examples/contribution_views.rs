#[path = "support/pooled_contribution.rs"]
mod pooled;
use woof::{Kind, RelationView};
fn main() {
    let pool = [
        "claim:latency",
        "actor:engineer",
        "artifact:chain",
        "audio:measurement/v1",
        "context:session",
        "Measured round-trip latency, not sound quality.",
        "buffer",
        "128",
        "latency_ms",
        "8.5",
        "evidence:run",
        "forum",
        "topic:7/message:2",
    ];
    let c = pooled::Pooled {
        pool: &pool,
        metadata: [0, 1, 2, 3, 4, 5],
        kind: Kind::Observation,
        context: &[(6, 7)],
        payload: &[(8, 9)],
        links: &[(RelationView::Cites, 10)],
        discussion: Some((11, 12)),
    };
    print!("{}", pooled::report(&c));
}
