use tracing_mock::{expect, field::ExpectedFields, subscriber};
use woof::*;
struct Session(ActorId);
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn check(operation: &str, outcome: &str, error: Option<&str>, run: impl FnOnce()) {
    let span = expect::span()
        .named(operation)
        .at_level(tracing::Level::DEBUG);
    let mut fields = expect::field("outcome").with_value(&outcome).only();
    if let Some(error) = error {
        fields = fields.and(expect::field("error").with_value(&error));
    }
    let (subscriber, handle) = subscriber::mock()
        .new_span(span.clone().with_fields(ExpectedFields::default().only()))
        .enter(span.clone())
        .event(
            expect::event()
                .at_level(tracing::Level::DEBUG)
                .with_fields(fields)
                .with_ancestry(expect::has_contextual_parent(span.clone())),
        )
        .exit(span.clone())
        .drop_span(span)
        .only()
        .run_with_handle();
    tracing::subscriber::with_default(subscriber, run);
    handle.assert_finished();
}
#[test]
fn writes_emit_only_structural_fields_and_correct_outcomes() {
    let session = Session(ActorId::new("actor:PRIVATE").unwrap());
    let mut graph = Graph::new();
    let draft = ArtifactDraft {
        id: RecordId::new("artifact:PRIVATE").unwrap(),
        subject: SubjectId::new("subject:PRIVATE").unwrap(),
        revision: "PRIVATE".into(),
        media_type: "PRIVATE".into(),
        location: Some("PRIVATE".into()),
    };
    check("woof.add_artifact", "new", None, || {
        graph.add_artifact(&session, draft.clone()).unwrap();
    });
    check("woof.add_artifact", "already_present", None, || {
        graph.add_artifact(&session, draft.clone()).unwrap();
    });
    let mut conflict = draft.clone();
    conflict.revision = "OTHER_PRIVATE".into();
    check("woof.add_artifact", "rejected", Some("id_conflict"), || {
        assert_eq!(
            graph.add_artifact(&session, conflict),
            Err(Error::IdConflict)
        );
    });
    let contribution = ContributionDraft {
        id: RecordId::new("claim:PRIVATE").unwrap(),
        subject: draft.id,
        kind: Kind::Interpretation,
        schema: SchemaId::new("schema:PRIVATE").unwrap(),
        context: Context {
            id: ContextId::new("context:PRIVATE").unwrap(),
            conditions: Fields::from([("secret".into(), "PRIVATE".into())]),
        },
        payload: Fields::from([("secret".into(), "PRIVATE".into())]),
        rationale: "PRIVATE".into(),
        links: vec![],
        discussion: None,
    };
    check("woof.contribute", "new", None, || {
        graph.contribute(&session, contribution.clone()).unwrap();
    });
    let change = ChangeDraft {
        id: RecordId::new("change:PRIVATE").unwrap(),
        target: contribution.id,
        kind: ChangeKind::Withdraw,
        reason: "PRIVATE".into(),
    };
    let other = Session(ActorId::new("actor:OTHER_PRIVATE").unwrap());
    check(
        "woof.change",
        "rejected",
        Some("unauthorized_change"),
        || {
            assert_eq!(
                graph.change(&other, change.clone()),
                Err(Error::UnauthorizedChange)
            );
        },
    );
    check("woof.change", "new", None, || {
        graph.change(&session, change).unwrap();
    });
}
#[test]
fn traversal_emits_budgets_counts_and_no_root() {
    let span = expect::span().named("woof.traverse");
    let (subscriber, handle) = subscriber::mock()
        .new_span(
            span.clone().with_fields(
                expect::field("max_nodes")
                    .with_value(&2usize)
                    .and(expect::field("max_depth").with_value(&0usize))
                    .only(),
            ),
        )
        .enter(span.clone())
        .event(
            expect::event()
                .with_fields(
                    expect::field("outcome")
                        .with_value(&"ok")
                        .and(expect::field("visited").with_value(&0usize))
                        .and(expect::field("unresolved").with_value(&1usize))
                        .and(expect::field("truncated").with_value(&false))
                        .only(),
                )
                .with_ancestry(expect::has_contextual_parent(span.clone())),
        )
        .exit(span.clone())
        .drop_span(span)
        .only()
        .run_with_handle();
    tracing::subscriber::with_default(subscriber, || {
        Graph::new()
            .traverse(&RecordId::new("private:root").unwrap(), 2, 0)
            .unwrap();
    });
    handle.assert_finished();
}

#[test]
fn rejected_traversal_emits_only_static_error() {
    let span = expect::span().named("woof.traverse");
    let (subscriber, handle) = subscriber::mock()
        .new_span(
            span.clone().with_fields(
                expect::field("max_nodes")
                    .with_value(&0usize)
                    .and(expect::field("max_depth").with_value(&0usize))
                    .only(),
            ),
        )
        .enter(span.clone())
        .event(
            expect::event()
                .with_fields(
                    expect::field("outcome")
                        .with_value(&"rejected")
                        .and(expect::field("error").with_value(&"invalid_traversal_limit"))
                        .only(),
                )
                .with_ancestry(expect::has_contextual_parent(span.clone())),
        )
        .exit(span.clone())
        .drop_span(span)
        .only()
        .run_with_handle();
    tracing::subscriber::with_default(subscriber, || {
        assert_eq!(
            Graph::new().traverse(&RecordId::new("private:root").unwrap(), 0, 0),
            Err(Error::InvalidTraversalLimit)
        );
    });
    handle.assert_finished();
}

#[test]
fn messages_emit_only_static_outcomes() {
    let mut conversation = Conversation::new(ConversationId::new("conversation:PRIVATE").unwrap());
    let session = Session(ActorId::new("actor:PRIVATE").unwrap());
    let draft = MessageDraft {
        id: MessageId::new("message:PRIVATE").unwrap(),
        body: "PRIVATE".into(),
        reply_to: None,
    };
    check("woof.append_message", "new", None, || {
        conversation.append(&session, draft.clone()).unwrap();
    });
    check("woof.append_message", "already_present", None, || {
        conversation.append(&session, draft.clone()).unwrap();
    });
    let other = Session(ActorId::new("actor:OTHER_PRIVATE").unwrap());
    check(
        "woof.append_message",
        "rejected",
        Some("id_conflict"),
        || {
            assert_eq!(
                conversation.append(&other, draft.clone()),
                Err(Error::IdConflict)
            );
        },
    );
    let missing = MessageDraft {
        id: MessageId::new("message:OTHER_PRIVATE").unwrap(),
        body: "PRIVATE".into(),
        reply_to: Some(MessageId::new("message:MISSING_PRIVATE").unwrap()),
    };
    check(
        "woof.append_message",
        "rejected",
        Some("missing_target"),
        || {
            assert_eq!(
                conversation.append(&session, missing),
                Err(Error::MissingTarget)
            );
        },
    );
    let invalid = MessageDraft {
        body: "".into(),
        ..draft
    };
    check(
        "woof.append_message",
        "rejected",
        Some("invalid_field"),
        || {
            assert_eq!(
                conversation.append(&session, invalid),
                Err(Error::InvalidField("message_body"))
            );
        },
    );
}

#[test]
fn message_pages_emit_only_limits_and_counts() {
    let conversation = Conversation::new(ConversationId::new("conversation:PRIVATE").unwrap());
    for backwards in [false, true] {
        for (limit, error) in [
            (1, None),
            (0, Some("invalid_field")),
            (2, Some("missing_target")),
        ] {
            let span = expect::span()
                .named("woof.message_page")
                .at_level(tracing::Level::DEBUG);
            let fields = match error {
                None => expect::field("outcome")
                    .with_value(&"ok")
                    .and(expect::field("returned").with_value(&0usize))
                    .and(expect::field("has_more").with_value(&false))
                    .only(),
                Some(error) => expect::field("outcome")
                    .with_value(&"rejected")
                    .and(expect::field("error").with_value(&error))
                    .only(),
            };
            let (subscriber, handle) = subscriber::mock()
                .new_span(
                    span.clone().with_fields(
                        expect::field("limit")
                            .with_value(&limit)
                            .and(expect::field("backwards").with_value(&backwards))
                            .only(),
                    ),
                )
                .enter(span.clone())
                .event(
                    expect::event()
                        .at_level(tracing::Level::DEBUG)
                        .with_fields(fields)
                        .with_ancestry(expect::has_contextual_parent(span.clone())),
                )
                .exit(span.clone())
                .drop_span(span)
                .only()
                .run_with_handle();
            tracing::subscriber::with_default(subscriber, || {
                let missing = MessageId::new("message:PRIVATE").unwrap();
                let cursor = if limit == 2 { Some(&missing) } else { None };
                let result = if backwards {
                    conversation.messages_before(cursor, limit)
                } else {
                    conversation.messages_after(cursor, limit)
                };
                assert_eq!(result.is_err(), error.is_some());
            });
            handle.assert_finished();
        }
    }
}

#[test]
fn message_lifecycle_traces_only_operation_and_outcome() {
    fn check_change(
        operation: &'static str,
        outcome: &'static str,
        error: Option<&'static str>,
        f: impl FnOnce(),
    ) {
        let span = expect::span()
            .named("woof.change_message")
            .at_level(tracing::Level::DEBUG);
        let fields = match error {
            None => expect::field("outcome").with_value(&outcome).only(),
            Some(error) => expect::field("outcome")
                .with_value(&outcome)
                .and(expect::field("error").with_value(&error))
                .only(),
        };
        let (subscriber, handle) = subscriber::mock()
            .new_span(
                span.clone()
                    .with_fields(expect::field("operation").with_value(&operation).only()),
            )
            .enter(span.clone())
            .event(
                expect::event()
                    .at_level(tracing::Level::DEBUG)
                    .with_fields(fields)
                    .with_ancestry(expect::has_contextual_parent(span.clone())),
            )
            .exit(span.clone())
            .drop_span(span)
            .only()
            .run_with_handle();
        tracing::subscriber::with_default(subscriber, f);
        handle.assert_finished();
    }
    struct Moderator(Session, bool);
    impl AuthenticatedPrincipal for Moderator {
        fn actor(&self) -> &ActorId {
            self.0.actor()
        }
    }
    impl ConversationModerator for Moderator {
        fn can_remove(&self, _: &ConversationId, _: &MessageId) -> bool {
            self.1
        }
    }
    let owner = Session(ActorId::new("actor:PRIVATE").unwrap());
    let id = MessageId::new("message:PRIVATE").unwrap();
    let mut c = Conversation::new(ConversationId::new("conversation:PRIVATE").unwrap());
    c.append(
        &owner,
        MessageDraft {
            id: id.clone(),
            body: "PRIVATE original".into(),
            reply_to: None,
        },
    )
    .unwrap();
    check_change("edit", "new", None, || {
        c.edit(&owner, &id, 0, "PRIVATE changed".into()).unwrap();
    });
    check_change("edit", "already_present", None, || {
        c.edit(&owner, &id, 0, "PRIVATE changed".into()).unwrap();
    });
    check_change("edit", "rejected", Some("revision_conflict"), || {
        assert_eq!(
            c.edit(&owner, &id, 0, "PRIVATE other".into()),
            Err(Error::RevisionConflict)
        );
    });
    let moderator = Moderator(
        Session(ActorId::new("actor:MODERATOR_PRIVATE").unwrap()),
        false,
    );
    check_change(
        "moderated_remove",
        "rejected",
        Some("unauthorized_change"),
        || {
            assert_eq!(
                c.moderate_remove(&moderator, &id, 1),
                Err(Error::UnauthorizedChange)
            );
        },
    );
    check_change("author_remove", "new", None, || {
        c.remove(&owner, &id, 1).unwrap();
    });
    check_change("author_remove", "already_present", None, || {
        c.remove(&owner, &id, 1).unwrap();
    });
    check_change("edit", "rejected", Some("message_removed"), || {
        assert_eq!(
            c.edit(&owner, &id, 2, "PRIVATE resurrect".into()),
            Err(Error::MessageRemoved)
        );
    });
}
