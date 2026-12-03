# woof

[![CI][ci-badge]][ci] [![License: BSD-3-Clause][license-badge]](LICENSE)

woof is a Rust library for recording attributed contributions about artifacts
and the relationships between them. Each contribution has an author, a kind
(observation, interpretation, preference, recommendation, decision,
prediction, outcome, or assessment), the context it was made in, a rationale,
and typed links to other records. Records are immutable: authors withdraw or
supersede them with explicit changes, so the full history of a position stays
readable. Plain-text conversations are kept separately and can be cited from
the graph by reference.

The core crate holds all state in memory, depends only on `tracing`, and
builds for `no_std` targets with an allocator. The host application supplies
authentication, access control, and persistence.

## Features

- An append-only contribution graph with withdrawal, supersession, status
  queries, bounded traversal, and detection of unresolved references.
- Optional typed schemas for reasoning, assessments, objections, source
  lineage, evaluation frames, and adopted decisions, with exact reference
  resolution against the graph.
- Conversations with checked revisions, author and moderator removal, cursor
  pagination, and versioned snapshots.
- Storage traits for both the graph and conversations, so alternative layouts
  enforce the same validation and lifecycle rules.
- Structural `tracing` spans that omit IDs, actors, and user text.
- Exhaustive model tests over small finite domains of the public API.

## Usage

The core library requires Rust 1.81 or later.

```toml
[dependencies]
woof = { git = "https://github.com/mindfather/woof" }
```

Register an artifact revision, record a review note about it, and query the
revision for its notes. The graph takes the author from the host's authenticated
session, not from the note.

```rust
use woof::{
  ActorId, ArtifactDraft, AuthenticatedPrincipal, Context, ContextId,
  ContributionDraft, ContributionRead, Fields, Graph, Kind, RecordId, SchemaId,
  SubjectId,
};

struct Session(ActorId);

impl AuthenticatedPrincipal for Session {
  fn actor(&self) -> &ActorId {
    &self.0
  }
}

fn main() -> Result<(), woof::Error> {
  let alice = Session(ActorId::new("actor:alice")?);
  let mut graph = Graph::new();
  let spec = RecordId::new("artifact:api-spec-v1")?;
  graph.add_artifact(
    &alice,
    ArtifactDraft {
      id: spec.clone(),
      subject: SubjectId::new("subject:api-spec")?,
      revision: "v1".into(),
      media_type: "text/markdown".into(),
      location: None,
    },
  )?;
  graph.contribute(
    &alice,
    ContributionDraft {
      id: RecordId::new("note:timeout-units")?,
      subject: spec.clone(),
      kind: Kind::Observation,
      schema: SchemaId::new("review:note/v1")?,
      context: Context {
        id: ContextId::new("context:api-review")?,
        conditions: Fields::new(),
      },
      rationale: "The timeout parameter has no unit.".into(),
      payload: Fields::new(),
      links: vec![],
      discussion: None,
    },
  )?;

  let notes = graph.contributions_about(&spec);
  let note = notes[0].contribution_view();
  assert_eq!(note.author, alice.actor().as_str());
  assert_eq!(note.rationale, "The timeout parameter has no unit.");
  Ok(())
}
```

For typed schemas and reference resolution, see the crate documentation
(`cargo doc --open`). For chat beside a graph, see the
[conversation example](examples/conversation.rs).

## Examples

Run any example with `cargo run --example <name>`.

| Example | Demonstrates |
| --- | --- |
| `conversation` | A conversation beside a graph, cited from a contribution |
| `epistemic` | All six typed schemas in one review |
| `mix_review` | Measurements and preferences kept as separate records |
| `game_ai_review` | A recommendation, dissent, decision, and later assessment |
| `alternate_graph` | A custom graph storage layout |
| `graph_reads` | Reference resolution over borrowed graph rows |
| `contribution_views` | Contributions read from a pooled string store |
| `message_views` | Messages rendered without copying their text |

## Workbench

![The workbench with a document, two margins, and decisions][shot]

`crates/woof-workbench` is a local web application built on the library. It
shows a source document in the center, evidence and objections in the
margins, and decisions and a scratch chat below. Changes are written to a local
append-only log, and the current state can be exported as a standalone HTML
file or Markdown. See the [workbench README][workbench] for setup, flags, and
the HTTP API.

## Status and limits

The project is early and its API may change. The graph has no persistence
layer; conversations support versioned snapshots for trusted storage. Each
graph or conversation is a single visibility partition, and the host enforces
memory quotas and rate limits. The workbench is intended for a single local
user. See [SECURITY.md](SECURITY.md) for the trust boundaries.

## Contributing

Run `scripts/check.sh` to verify a checkout. Prerequisites and conventions are
in [CONTRIBUTING.md][contributing].

## License

[BSD 3-Clause](LICENSE).

[ci]: https://github.com/mindfather/woof/actions/workflows/ci.yml
[ci-badge]: https://github.com/mindfather/woof/actions/workflows/ci.yml/badge.svg
[contributing]: CONTRIBUTING.md
[license-badge]: https://img.shields.io/badge/license-BSD--3--Clause-blue.svg
[shot]: crates/woof-workbench/assets/workbench.png
[workbench]: crates/woof-workbench/README.md
