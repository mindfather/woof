use woof::*;
struct Session(ActorId);
impl AuthenticatedPrincipal for Session {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn actor(s: &str) -> Session {
    Session(ActorId::new(s).unwrap())
}
fn id(s: &str) -> RecordId {
    RecordId::new(s).unwrap()
}
fn draft(name: &str) -> ContributionDraft {
    ContributionDraft {
        id: id(name),
        subject: id("artifact:b"),
        kind: Kind::Interpretation,
        schema: SchemaId::new("example:claim/v1").unwrap(),
        context: Context {
            id: ContextId::new("context:test").unwrap(),
            conditions: Fields::new(),
        },
        payload: Fields::new(),
        rationale: "A test interpretation.".into(),
        links: vec![],
        discussion: None,
    }
}
fn change(name: &str, target: &str, replacement: Option<&str>) -> ChangeDraft {
    ChangeDraft {
        id: id(name),
        target: id(target),
        reason: "Reconsidered with evidence.".into(),
        kind: replacement.map_or(ChangeKind::Withdraw, |r| ChangeKind::Supersede {
            replacement: id(r),
        }),
    }
}
#[test]
fn ids_reject_bad_inputs() {
    for bad in ["", "no_namespace", ":x", "x:", "x:with space", "x:\n"] {
        assert!(RecordId::new(bad).is_err());
    }
    assert!(ActorId::new("host:alice").is_ok());
}
#[test]
fn submission_binds_author_from_host_principal() {
    let mut g = Graph::new();
    g.contribute(&actor("host:alice"), draft("claim:a"))
        .unwrap();
    let Record::Contribution(c) = g.get(&id("claim:a")).unwrap() else {
        panic!()
    };
    assert_eq!(c.author().as_str(), "host:alice");
}
#[test]
fn insertion_is_idempotent_and_conflicts_are_atomic() {
    let mut g = Graph::new();
    let p = actor("host:a");
    assert_eq!(g.contribute(&p, draft("claim:a")), Ok(Inserted::New));
    assert_eq!(
        g.contribute(&p, draft("claim:a")),
        Ok(Inserted::AlreadyPresent)
    );
    let mut other = draft("claim:a");
    other.rationale = "Changed".into();
    assert_eq!(g.contribute(&p, other), Err(Error::IdConflict));
    assert_eq!(
        g.contribute(&actor("host:b"), draft("claim:a")),
        Err(Error::IdConflict)
    );
    assert_eq!(g.len(), 1);
}
#[test]
fn only_original_author_can_withdraw() {
    let mut g = Graph::new();
    g.contribute(&actor("host:a"), draft("claim:a")).unwrap();
    assert_eq!(
        g.change(&actor("host:b"), change("change:x", "claim:a", None)),
        Err(Error::UnauthorizedChange)
    );
    assert_eq!(g.status(&id("claim:a")), Ok(Status::Active));
    g.change(&actor("host:a"), change("change:x", "claim:a", None))
        .unwrap();
    assert_eq!(g.status(&id("claim:a")), Ok(Status::Withdrawn));
    assert_eq!(g.len(), 2);
}
#[test]
fn changes_are_idempotent() {
    let mut g = Graph::new();
    let p = actor("host:a");
    g.contribute(&p, draft("claim:a")).unwrap();
    let c = change("change:x", "claim:a", None);
    assert_eq!(g.change(&p, c.clone()), Ok(Inserted::New));
    assert_eq!(g.change(&p, c), Ok(Inserted::AlreadyPresent));
}
#[test]
fn concurrent_supersessions_are_retained() {
    let mut g = Graph::new();
    let p = actor("host:a");
    for n in ["claim:a", "claim:b", "claim:c"] {
        g.contribute(&p, draft(n)).unwrap();
    }
    g.change(&p, change("change:b", "claim:a", Some("claim:b")))
        .unwrap();
    g.change(&p, change("change:c", "claim:a", Some("claim:c")))
        .unwrap();
    assert_eq!(g.status(&id("claim:a")), Ok(Status::Superseded));
    assert_eq!(g.replacements(&id("claim:a")).len(), 2);
    assert_eq!(g.status(&id("claim:b")), Ok(Status::Active));
    assert_eq!(g.status(&id("claim:c")), Ok(Status::Active));
}
#[test]
fn supersession_cycles_rejected() {
    let mut g = Graph::new();
    let p = actor("host:a");
    for n in ["claim:a", "claim:b"] {
        g.contribute(&p, draft(n)).unwrap();
    }
    g.change(&p, change("change:b", "claim:a", Some("claim:b")))
        .unwrap();
    assert_eq!(
        g.change(&p, change("change:a", "claim:b", Some("claim:a"))),
        Err(Error::SupersessionCycle)
    );
}
#[test]
fn replacement_must_match_author_and_subject() {
    let mut g = Graph::new();
    let p = actor("host:a");
    g.contribute(&p, draft("claim:a")).unwrap();
    g.contribute(&actor("host:b"), draft("claim:b")).unwrap();
    assert_eq!(
        g.change(&p, change("change:b", "claim:a", Some("claim:b"))),
        Err(Error::UnauthorizedChange)
    );
    let mut d = draft("claim:c");
    d.subject = id("artifact:other");
    g.contribute(&p, d).unwrap();
    assert_eq!(
        g.change(&p, change("change:c", "claim:a", Some("claim:c"))),
        Err(Error::InvalidReplacement)
    );
}
#[test]
fn unresolved_references_resolve_when_dependencies_arrive() {
    let mut g = Graph::new();
    let p = actor("host:a");
    g.contribute(&p, draft("claim:a")).unwrap();
    assert!(g.unresolved().contains(&id("artifact:b")));
    g.add_artifact(
        &p,
        ArtifactDraft {
            id: id("artifact:b"),
            subject: SubjectId::new("project:x").unwrap(),
            revision: "v2".into(),
            media_type: "text/plain".into(),
            location: None,
        },
    )
    .unwrap();
    assert!(g.unresolved().is_empty());
}
#[test]
fn changes_require_dependencies_to_authorize() {
    let mut g = Graph::new();
    assert_eq!(
        g.change(&actor("host:a"), change("change:x", "claim:a", None)),
        Err(Error::MissingTarget)
    );
    assert!(g.is_empty());
}
#[test]
fn decisions_outcomes_and_preferences_do_not_resolve_judgments() {
    let mut g = Graph::new();
    let p = actor("host:a");
    for (n, k) in [
        ("claim:dissent", Kind::Prediction),
        ("claim:choice", Kind::Decision),
        ("claim:result", Kind::Outcome),
        ("claim:taste1", Kind::Preference),
        ("claim:taste2", Kind::Preference),
    ] {
        let mut d = draft(n);
        d.kind = k;
        g.contribute(&p, d).unwrap();
    }
    assert_eq!(g.contributions_about(&id("artifact:b")).len(), 5);
    for n in ["claim:dissent", "claim:taste1", "claim:taste2"] {
        assert_eq!(g.status(&id(n)), Ok(Status::Active));
    }
    assert_eq!(g.changes_to(&id("claim:dissent")).len(), 0);
}
#[test]
fn withdrawing_claim_does_not_withdraw_anothers_support() {
    let mut g = Graph::new();
    let p = actor("host:a");
    g.contribute(&p, draft("claim:a")).unwrap();
    let mut d = draft("claim:support");
    d.links.push(Link {
        relation: Relation::Supports,
        target: id("claim:a"),
    });
    g.contribute(&actor("host:b"), d).unwrap();
    g.change(&p, change("change:x", "claim:a", None)).unwrap();
    assert_eq!(g.status(&id("claim:support")), Ok(Status::Active));
    assert_eq!(g.related(&id("claim:a"), &Relation::Supports).len(), 1);
}
#[test]
fn unknown_schema_is_opaque_and_retained() {
    let mut g = Graph::new();
    let mut d = draft("claim:a");
    d.schema = SchemaId::new("future:unknown/v900").unwrap();
    g.contribute(&actor("host:a"), d.clone()).unwrap();
    let Record::Contribution(c) = g.get(&id("claim:a")).unwrap() else {
        panic!()
    };
    assert_eq!(c.data(), &d);
}
#[test]
fn structural_errors_do_not_mutate_graph() {
    let mut g = Graph::new();
    let mut d = draft("claim:a");
    d.rationale = " ".into();
    assert_eq!(
        g.contribute(&actor("host:a"), d),
        Err(Error::InvalidField("rationale"))
    );
    let mut d = draft("claim:a");
    d.links = vec![
        Link {
            relation: Relation::Cites,
            target: id("source:x")
        };
        129
    ];
    assert_eq!(g.contribute(&actor("host:a"), d), Err(Error::TooManyLinks));
    assert!(g.is_empty());
}
#[test]
fn traversal_bounds_cycles_and_missing_nodes() {
    let mut g = Graph::new();
    let p = actor("host:a");
    let mut a = draft("claim:a");
    a.subject = id("claim:b");
    let mut b = draft("claim:b");
    b.subject = id("claim:a");
    b.links.push(Link {
        relation: Relation::Cites,
        target: id("missing:x"),
    });
    g.contribute(&p, a).unwrap();
    g.contribute(&p, b).unwrap();
    let t = g.traverse(&id("claim:a"), 10, 10).unwrap();
    assert_eq!(t.visited.len(), 2);
    assert_eq!(t.unresolved, vec![id("missing:x")]);
    assert!(!t.truncated);
    let t = g.traverse(&id("claim:a"), 1, 10).unwrap();
    assert_eq!(t.visited.len(), 1);
    assert!(t.truncated);
    let t = g.traverse(&id("claim:a"), 10, 0).unwrap();
    assert!(t.truncated);
    assert_eq!(
        g.traverse(&id("claim:a"), 0, 1),
        Err(Error::InvalidTraversalLimit)
    );
}
#[test]
fn missing_discussion_does_not_affect_retained_rationale() {
    let mut g = Graph::new();
    let mut d = draft("claim:a");
    d.discussion = Some(DiscussionRef {
        system: "chat".into(),
        reference: "expired-message".into(),
    });
    g.contribute(&actor("host:a"), d).unwrap();
    assert_eq!(g.len(), 1);
}
#[test]
fn insertion_order_preserves_graph_queries() {
    let p = actor("host:a");
    let mut a = Graph::new();
    let mut b = Graph::new();
    for n in ["claim:a", "claim:b"] {
        a.contribute(&p, draft(n)).unwrap();
    }
    for n in ["claim:b", "claim:a"] {
        b.contribute(&p, draft(n)).unwrap();
    }
    assert_eq!(
        a.records().collect::<Vec<_>>(),
        b.records().collect::<Vec<_>>()
    );
    assert_eq!(a.unresolved(), b.unresolved());
}

#[test]
fn structured_context_and_payload_survive_without_domain_interpretation() {
    let mut g = Graph::new();
    let mut d = draft("claim:a");
    d.context
        .conditions
        .insert("roster_version".into(), "r1".into());
    d.payload
        .insert("punish_rate_percent".into(), "14.5".into());
    g.contribute(&actor("host:a"), d.clone()).unwrap();
    let Record::Contribution(c) = g.get(&id("claim:a")).unwrap() else {
        panic!()
    };
    assert_eq!(c.data().context.conditions["roster_version"], "r1");
    assert_eq!(c.data().payload["punish_rate_percent"], "14.5");
    d.context
        .conditions
        .insert("roster_version".into(), "r2".into());
    assert_eq!(g.contribute(&actor("host:a"), d), Err(Error::IdConflict));
}

#[test]
fn structured_fields_are_bounded() {
    let mut g = Graph::new();
    let mut d = draft("claim:a");
    for n in 0..33 {
        d.payload.insert(format!("key{n}"), "value".into());
    }
    assert_eq!(
        g.contribute(&actor("host:a"), d),
        Err(Error::InvalidField("field_count"))
    );
    let mut d = draft("claim:a");
    d.context.conditions.insert("gain".into(), "x".repeat(4097));
    assert_eq!(
        g.contribute(&actor("host:a"), d),
        Err(Error::InvalidField("field_value"))
    );
    let mut d = draft("claim:a");
    for n in 0..9 {
        d.payload.insert(format!("key{n}"), "x".repeat(4096));
    }
    assert_eq!(
        g.contribute(&actor("host:a"), d),
        Err(Error::InvalidField("field_bytes"))
    );
    assert!(g.is_empty());
}

#[test]
fn error_display_and_source_chains_work_in_both_feature_modes() {
    use core::error::Error as CoreError;
    use woof::schema::SchemaError;
    use woof::snapshot::SnapshotError;

    let kernel = Error::SupersessionCycle;
    assert!(kernel.to_string().contains("cycle"));
    assert!(kernel.source().is_none());

    let schema_err = SchemaError::from(Error::UnauthorizedChange);
    assert!(schema_err.to_string().contains("not authorized"));
    assert_eq!(
        schema_err.source().map(ToString::to_string),
        Some(Error::UnauthorizedChange.to_string())
    );

    let snap_err = SnapshotError::from(Error::MissingTarget);
    assert!(snap_err.to_string().contains("not found"));
    assert_eq!(
        snap_err.source().map(ToString::to_string),
        Some(Error::MissingTarget.to_string())
    );
}
