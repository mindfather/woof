//! Compare a synthetic drum mix using separate measurements and preferences.

use woof::{
  ActorId, ArtifactDraft, AuthenticatedPrincipal, Context, ContextId,
  ContributionDraft, Error, Fields, Graph, Kind, Link, RecordId, Relation,
  SchemaId, Status, SubjectId,
};

struct Session(ActorId);

impl AuthenticatedPrincipal for Session {
  fn actor(&self) -> &ActorId {
    &self.0
  }
}

fn id(value: &str) -> RecordId {
  RecordId::new(value).unwrap()
}

fn link(relation: Relation, target: &str) -> Link {
  Link {
    relation,
    target: id(target),
  }
}

fn main() -> Result<(), Error> {
  let mut graph = Graph::new();
  let alice = Session(ActorId::new("studio:alice")?);
  let bob = Session(ActorId::new("studio:bob")?);
  let render = id("audio:chain-b");
  let track = SubjectId::new("project:drums")?;
  graph.add_artifact(
    &alice,
    ArtifactDraft {
      id: render.clone(),
      subject: track.clone(),
      revision: "fixture-chain-b".into(),
      media_type: "audio/wav".into(),
      location: None,
    },
  )?;

  let schema = SchemaId::new("studio:comparison/v1")?;
  let context = Context {
    id: ContextId::new("session:fixed-gain")?,
    conditions: Fields::from([
      ("source".into(), "fixture-s".into()),
      ("input_gain_db".into(), "0".into()),
      ("sample_peak_ceiling_dbfs".into(), "-1".into()),
    ]),
  };
  for (actor, name, kind, rationale) in [
    (
      &alice,
      "note:measurement",
      Kind::Observation,
      "Chain B reduces transient peaks on this drum source.",
    ),
    (
      &alice,
      "note:alice-preference",
      Kind::Preference,
      "I prefer B's controlled transients in this mix.",
    ),
    (
      &bob,
      "note:bob-preference",
      Kind::Preference,
      "I prefer A's punch in this mix.",
    ),
    (
      &bob,
      "note:prediction",
      Kind::Prediction,
      "At this input gain, B's render will stay below the sample peak ceiling.",
    ),
    (
      &alice,
      "note:outcome",
      Kind::Outcome,
      "The render meets the sample peak ceiling at this input gain.",
    ),
  ] {
    let (payload, links) = match kind {
      Kind::Prediction => (
        Fields::from([
          ("metric".into(), "sample_peak_dbfs".into()),
          ("expected_upper_bound".into(), "-1".into()),
        ]),
        vec![link(Relation::Cites, "note:measurement")],
      ),
      Kind::Outcome => (
        Fields::from([("sample_peak_dbfs".into(), "-1.2".into())]),
        vec![
          link(Relation::RespondsTo, "note:prediction"),
          link(Relation::Cites, "audio:measurement"),
        ],
      ),
      _ => (Fields::new(), vec![]),
    };
    graph.contribute(
      actor,
      ContributionDraft {
        id: id(name),
        subject: render.clone(),
        kind,
        schema: schema.clone(),
        context: context.clone(),
        payload,
        rationale: rationale.into(),
        links,
        discussion: None,
      },
    )?;
  }

  // The outcome can cite a measurement artifact imported later.
  let measurement = id("audio:measurement");
  assert!(graph.unresolved().contains(&measurement));
  graph.add_artifact(
    &alice,
    ArtifactDraft {
      id: measurement,
      subject: track,
      revision: "fixture-render-measurement-1".into(),
      media_type: "text/plain".into(),
      location: None,
    },
  )?;
  assert!(graph.unresolved().is_empty());
  assert_eq!(
    graph
      .related(&id("note:prediction"), &Relation::RespondsTo)
      .len(),
    1
  );
  assert_eq!(graph.status(&id("note:alice-preference"))?, Status::Active);
  assert_eq!(graph.status(&id("note:bob-preference"))?, Status::Active);
  println!(
    "Mix review: {} records, with both preferences retained.",
    graph.len()
  );
  Ok(())
}
