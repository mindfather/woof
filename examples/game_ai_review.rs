//! Review a synthetic fighting-game AI revision, from dissent to assessment.

use woof::{
  ActorId, ArtifactDraft, AuthenticatedPrincipal, Context, ContextId,
  ContributionDraft, ContributionRead, Error, Fields, Graph, Kind, Link,
  RecordId, Relation, SchemaId, Status, SubjectId,
};

// A host supplies this identity from its authenticated session.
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
  let alice = Session(ActorId::new("team:alice")?);
  let bob = Session(ActorId::new("team:bob")?);
  let revision = id("ai:revision-b");
  graph.add_artifact(
    &alice,
    ArtifactDraft {
      id: revision.clone(),
      subject: SubjectId::new("character:example")?,
      revision: "fixture-revision-b".into(),
      media_type: "application/octet-stream".into(),
      location: None,
    },
  )?;

  let schema = SchemaId::new("team:evaluation/v1")?;
  let context = Context {
    id: ContextId::new("evaluation:defensive-opponents")?,
    conditions: Fields::from([
      ("roster".into(), "fixture-r".into()),
      ("opponents".into(), "defensive subset".into()),
      ("seeds".into(), "1,2,3".into()),
    ]),
  };
  let mut add =
    |actor: &Session, name, kind, rationale: &str, payload, links| {
      graph.contribute(
        actor,
        ContributionDraft {
          id: id(name),
          subject: revision.clone(),
          kind,
          schema: schema.clone(),
          context: context.clone(),
          payload,
          rationale: rationale.into(),
          links,
          discussion: None,
        },
      )
    };

  add(
    &alice,
    "claim:recommendation",
    Kind::Recommendation,
    "Try B for its stronger pressure.",
    Fields::new(),
    vec![],
  )?;
  let prediction = "B will overcommit more often against defensive opponents \
                    than A when tested over the same seeds.";
  add(
    &bob,
    "claim:prediction",
    Kind::Prediction,
    prediction,
    Fields::from([
      ("metric".into(), "punished_overcommit_count".into()),
      ("expected_direction".into(), "increase_vs_a".into()),
    ]),
    vec![link(Relation::Challenges, "claim:recommendation")],
  )?;
  add(
    &alice,
    "claim:decision",
    Kind::Decision,
    "Use B for the trial and keep Bob's prediction in the review.",
    Fields::new(),
    vec![link(Relation::Cites, "claim:recommendation")],
  )?;
  add(
    &alice,
    "claim:outcome",
    Kind::Outcome,
    "Defensive opponents punished B's overcommitments more often than A's.",
    Fields::from([
      ("a_count".into(), "3".into()),
      ("b_count".into(), "7".into()),
    ]),
    vec![link(Relation::RespondsTo, "claim:prediction")],
  )?;
  add(
    &bob,
    "claim:assessment",
    Kind::Assessment,
    "The outcome supports the prediction for this subset of the roster.",
    Fields::new(),
    vec![link(Relation::Cites, "claim:outcome")],
  )?;

  let challenges =
    graph.related(&id("claim:recommendation"), &Relation::Challenges);
  assert_eq!(challenges.len(), 1);
  assert_eq!(
    challenges[0].contribution_view().author,
    bob.actor().as_str()
  );
  assert_eq!(graph.status(&id("claim:prediction"))?, Status::Active);
  let responses = graph.related(&id("claim:prediction"), &Relation::RespondsTo);
  assert_eq!(responses.len(), 1);
  assert_eq!(responses[0].contribution_view().kind, Kind::Outcome);
  println!(
    "Game AI review: {} records, from recommendation to scoped assessment.",
    graph.len()
  );
  Ok(())
}
