//! Link a contribution to a synthetic chat without copying the message body.

use woof::{
  ActorId, ArtifactDraft, AuthenticatedPrincipal, Context, ContextId,
  ContributionDraft, Conversation, ConversationId, DiscussionRef, Error,
  Fields, Graph, Kind, MessageDraft, MessageId, RecordId, SchemaId, SubjectId,
};

struct Session(ActorId);

impl AuthenticatedPrincipal for Session {
  fn actor(&self) -> &ActorId {
    &self.0
  }
}

fn main() -> Result<(), Error> {
  let alice = Session(ActorId::new("actor:alice")?);
  let bob = Session(ActorId::new("actor:bob")?);
  let mut conversation =
    Conversation::new(ConversationId::new("workshop:mixing")?);
  let question = MessageId::new("message:question")?;
  let reply = MessageId::new("message:reply")?;
  conversation.append(
    &alice,
    MessageDraft {
      id: question.clone(),
      body: "What did you change in this revision?".into(),
      reply_to: None,
    },
  )?;
  let reply_body = "I lowered the bass. I like it better, but we should \
                    compare at matched loudness.";
  conversation.append(
    &bob,
    MessageDraft {
      id: reply.clone(),
      body: reply_body.into(),
      reply_to: Some(question),
    },
  )?;

  // Backscroll yields the latest messages in acceptance order.
  let page = conversation.page_before(None, 20)?;
  assert_eq!(page.messages.len(), 2);
  assert_eq!(page.messages.last().unwrap().author(), bob.actor());

  // Alice can write her own recommendation and link back to Bob's reply.
  let mut graph = Graph::new();
  let artifact = RecordId::new("audio:mix-revision-2")?;
  graph.add_artifact(
    &alice,
    ArtifactDraft {
      id: artifact.clone(),
      subject: SubjectId::new("track:demo")?,
      revision: "2".into(),
      media_type: "audio/wav".into(),
      location: None,
    },
  )?;
  let rationale = "Compare revisions at matched loudness before attributing \
                   a preference to the bass change.";
  graph.contribute(
    &alice,
    ContributionDraft {
      id: RecordId::new("recommendation:matched-comparison")?,
      subject: artifact.clone(),
      kind: Kind::Recommendation,
      schema: SchemaId::new("workshop:comparison/v1")?,
      context: Context {
        id: ContextId::new("context:demo-revision-2")?,
        conditions: Fields::from([("revision".into(), "2".into())]),
      },
      payload: Fields::from([(
        "proposed_test".into(),
        "loudness-matched comparison".into(),
      )]),
      rationale: rationale.into(),
      links: vec![],
      // The host chooses the reference format.
      discussion: Some(DiscussionRef {
        system: "example-workshop".into(),
        reference: format!("{} / {}", conversation.id(), reply),
      }),
    },
  )?;

  // Edit and removal check the message revision; the rationale is independent.
  conversation.edit(
    &bob,
    &reply,
    0,
    "We should compare at matched loudness.".into(),
  )?;
  conversation.remove(&bob, &reply, 1)?;
  let removed = conversation.get(&reply).unwrap();
  assert!(removed.data().body.is_none());
  assert_eq!(removed.revision(), 2);
  let recommendations = graph.contributions_about(&artifact);
  assert_eq!(recommendations.len(), 1);
  assert_eq!(recommendations[0].data().rationale, rationale);
  assert_eq!(recommendations[0].author(), alice.actor());
  println!(
    "{} plain messages; {} separately attributable knowledge records",
    conversation.len(),
    graph.len()
  );
  Ok(())
}
