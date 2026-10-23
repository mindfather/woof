//! One command stream, one engine, two genuinely different stored layouts.
use woof::*;
struct Principal(ActorId);
impl AuthenticatedPrincipal for Principal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn id(s: &str) -> RecordId {
    RecordId::new(s).unwrap()
}
fn draft(name: &str) -> ContributionDraft {
    ContributionDraft {
        id: id(name),
        subject: id("artifact:subject"),
        kind: Kind::Interpretation,
        schema: SchemaId::new("test:claim/v1").unwrap(),
        context: Context {
            id: ContextId::new("test:context").unwrap(),
            conditions: [("z".into(), "last".into()), ("a".into(), "first".into())].into(),
        },
        payload: [
            ("result".into(), "yes".into()),
            ("detail".into(), "bounded".into()),
        ]
        .into(),
        rationale: "A concrete rationale.".into(),
        links: vec![
            Link {
                relation: Relation::Cites,
                target: id("missing:source"),
            },
            Link {
                relation: Relation::Cites,
                target: id("missing:source"),
            },
            Link {
                relation: Relation::Custom(SchemaId::new("test:relation/v1").unwrap()),
                target: id("claim:a"),
            },
        ],
        discussion: Some(DiscussionRef {
            system: "chat".into(),
            reference: "thread:42".into(),
        }),
    }
}
#[derive(Clone)]
enum Command {
    Artifact(ArtifactDraft),
    Contribution(ContributionDraft),
    Change(ChangeDraft),
}
fn apply<S: GraphStore>(g: &mut Graph<S>, p: &Principal, c: Command) -> Result<Inserted, Error> {
    match c {
        Command::Artifact(a) => g.add_artifact(p, a),
        Command::Contribution(c) => g.contribute(p, c),
        Command::Change(c) => g.change(p, c),
    }
}
fn change(name: &str, target: &str, replacement: Option<&str>) -> Command {
    Command::Change(ChangeDraft {
        id: id(name),
        target: id(target),
        reason: "Reconsidered".into(),
        kind: replacement.map_or(ChangeKind::Withdraw, |r| ChangeKind::Supersede {
            replacement: id(r),
        }),
    })
}
fn ids(cs: impl IntoIterator<Item = impl ContributionRead>) -> Vec<String> {
    cs.into_iter()
        .map(|c| c.contribution_view().id.to_owned())
        .collect()
}
fn equivalent(a: &Graph, b: &Graph<SortedGraphStore>) {
    assert_eq!(a.len(), b.len());
    assert_eq!(a.is_empty(), b.is_empty());
    assert_eq!(a.unresolved(), b.unresolved());
    let originals: Vec<_> = a.records().collect();
    let projected: Vec<_> = b.record_views().collect();
    assert_eq!(originals.len(), projected.len());
    for (original, projected) in originals.iter().zip(&projected) {
        assert!(projected.semantically_eq(original));
        assert_eq!(projected.id(), original.id().as_str());
        assert_eq!(
            projected.reference_ids(),
            original
                .references()
                .into_iter()
                .cloned()
                .collect::<Vec<_>>()
        );
        assert!(b
            .get_record(original.id())
            .unwrap()
            .semantically_eq(original));
    }
    for target in [
        "artifact:subject",
        "claim:a",
        "claim:b",
        "claim:c",
        "change:ab",
        "missing:source",
        "missing:unknown",
    ] {
        let target = id(target);
        assert_eq!(
            a.get_record(&target).is_some(),
            b.get_record(&target).is_some()
        );
        assert_eq!(a.status(&target), b.status(&target));
        assert_eq!(a.change_views(&target), b.change_views(&target));
        assert_eq!(a.replacement_ids(&target), b.replacement_ids(&target));
        assert_eq!(
            ids(a.contributions_about(&target)),
            ids(b.contributions_about(&target))
        );
        for relation in [
            Relation::Cites,
            Relation::Challenges,
            Relation::Custom(SchemaId::new("test:relation/v1").unwrap()),
        ] {
            assert_eq!(
                ids(a.related(&target, &relation)),
                ids(b.related(&target, &relation))
            );
        }
        for budget in 0..=5 {
            for depth in 0..=3 {
                assert_eq!(
                    a.traverse(&target, budget, depth),
                    b.traverse(&target, budget, depth)
                );
            }
        }
    }
}
#[test]
fn every_read_and_write_agrees_after_each_command() {
    let mut a = Graph::new();
    let mut b = Graph::from_empty_store(SortedGraphStore::default()).unwrap();
    equivalent(&a, &b);
    let artifact = Command::Artifact(ArtifactDraft {
        id: id("artifact:subject"),
        subject: SubjectId::new("subject:character").unwrap(),
        revision: "v1".into(),
        media_type: "text/plain".into(),
        location: Some("urn:test:source".into()),
    });
    let mut conflict = draft("claim:a");
    conflict.payload.insert("result".into(), "no".into());
    let mut invalid = draft("claim:invalid");
    invalid.rationale.clear();
    let mut foreign_subject = draft("claim:other");
    foreign_subject.subject = id("artifact:other");
    let commands = vec![
        (0, Command::Contribution(draft("claim:c"))),
        (0, Command::Contribution(draft("claim:a"))),
        (0, Command::Contribution(draft("claim:b"))),
        (0, artifact.clone()),
        (0, artifact),
        (0, Command::Contribution(draft("claim:a"))),
        (1, Command::Contribution(draft("claim:a"))),
        (0, Command::Contribution(conflict)),
        (0, Command::Contribution(invalid)),
        (0, Command::Contribution(foreign_subject)),
        (
            0,
            change("change:missing", "claim:a", Some("missing:source")),
        ),
        (1, change("change:denied", "claim:a", None)),
        (0, change("change:mismatch", "claim:a", Some("claim:other"))),
        (0, change("change:self", "claim:a", Some("claim:a"))),
        (0, change("change:ab", "claim:a", Some("claim:b"))),
        (0, change("change:ab", "claim:a", Some("claim:b"))),
        (0, change("change:bc", "claim:b", Some("claim:c"))),
        (0, change("change:cycle", "claim:c", Some("claim:a"))),
        (0, change("change:withdraw", "claim:a", None)),
        (0, change("change:ac", "claim:a", Some("claim:c"))),
        (0, change("change:artifact", "artifact:subject", None)),
    ];
    let mut rejected = 0;
    for (actor, command) in commands {
        let p = Principal(ActorId::new(format!("actor:{actor}")).unwrap());
        let before: Vec<_> = a.records().cloned().collect();
        let left = apply(&mut a, &p, command.clone());
        let right = apply(&mut b, &p, command);
        assert_eq!(left, right);
        if left.is_err() {
            rejected += 1;
            assert_eq!(a.records().cloned().collect::<Vec<_>>(), before);
        }
        equivalent(&a, &b);
    }
    assert!(rejected >= 8);
    // A populated physical store cannot bypass construction invariants.
    assert!(Graph::from_empty_store(b.into_store()).is_err());
}
