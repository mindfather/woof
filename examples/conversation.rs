//! Plain chat and an explicit, separately attributable knowledge contribution.
use woof::*;
struct Session(ActorId);
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let alice = Session(ActorId::new("actor:alice")?);
    let bob = Session(ActorId::new("actor:bob")?);
    let mut conversation = Conversation::new(ConversationId::new("workshop:mixing")?);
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
    conversation.append(
        &bob,
        MessageDraft {
            id: reply.clone(),
            body:
                "I lowered the bass. I like it better, but we should compare at matched loudness."
                    .into(),
            reply_to: Some(question),
        },
    )?;
    // A forum renders reply_to as a thread. A chat renders this local timeline.
    let page = conversation.messages_before(None, 20)?;
    assert_eq!(page.messages.len(), 2);
    assert_eq!(page.messages[1].author(), bob.actor());
    // Promotion is a new explicit assertion by Alice, not an automatic conversion
    // of Bob's words into evidence, nor a claim that Bob authored Alice's rationale.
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
    graph.contribute(&alice,ContributionDraft {
        id:RecordId::new("recommendation:matched-comparison")?,subject:artifact,kind:Kind::Recommendation,
        schema:SchemaId::new("workshop:comparison/v1")?,
        context:Context {id:ContextId::new("context:demo-revision-2")?,conditions:Fields::from([("revision".into(),"2".into())])},
        payload:Fields::from([("proposed_test".into(),"loudness-matched comparison".into())]),
        rationale:"Compare revisions at matched loudness before attributing a preference to the bass change; this conversation has not established a measured improvement.".into(),links:vec![],
        // This addressing convention is host-owned, not a parser or canonical URI
        // supplied by woof. Both conversation and message IDs are retained.
        discussion:Some(DiscussionRef {system:"example-workshop".into(),reference:format!("{} / {}",conversation.id(),reply)}),
    })?;
    // The conversational body can change or disappear independently of Alice's
    // durable rationale. Revision checks prevent stale clients overwriting edits.
    conversation.edit(
        &bob,
        &reply,
        0,
        "We should compare at matched loudness.".into(),
    )?;
    conversation.remove(&bob, &reply, 1)?;
    assert!(conversation.get(&reply).unwrap().data().body.is_none());
    assert_eq!(conversation.get(&reply).unwrap().revision(), 2);
    println!(
        "{} plain messages; {} separately attributable knowledge records",
        conversation.len(),
        graph.len()
    );
    Ok(())
}
