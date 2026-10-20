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
