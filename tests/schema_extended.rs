use woof::{schema::*, *};

struct Principal(ActorId);
impl AuthenticatedPrincipal for Principal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn principal() -> Principal {
    Principal(ActorId::new("actor:test").unwrap())
}
fn id(s: &str) -> RecordId {
    RecordId::new(s).unwrap()
}
fn part(s: &str) -> PartId {
    PartId::new(s).unwrap()
}
fn draft(name: &str) -> ContributionDraft {
    ContributionDraft {
        id: id(name),
        subject: id("topic:test"),
        kind: Kind::Interpretation,
        schema: SchemaId::new("fixture:opaque/v1").unwrap(),
        context: Context {
            id: ContextId::new("context:fixture").unwrap(),
            conditions: Fields::new(),
        },
        payload: Fields::new(),
        rationale: "Synthetic schema test, not a truth assessment.".into(),
        links: vec![],
        discussion: None,
    }
}
fn decode_draft(draft: ContributionDraft) -> Result<Schema, SchemaError> {
    let key = draft.id.clone();
    let mut graph = Graph::new();
    graph.contribute(&principal(), draft).unwrap();
    let Record::Contribution(c) = graph.get(&key).unwrap() else {
        panic!()
    };
    decode(c)
}
fn roundtrip(schema: Schema) {
    let encoded = schema.encode().unwrap();
    let restored = decode_draft(schema.apply_to(draft("test:roundtrip")).unwrap()).unwrap();
    assert_eq!(restored, schema);
    assert_eq!(restored.encode().unwrap(), encoded);
}
fn lineage() -> LineageV1 {
    LineageV1 {
        output: id("claim:output"),
        method: Some(id("method:source-check")),
        inputs: vec![
            SourceUse {
                id: part("a"),
                source: id("source:shared"),
                role: SourceRole::ReportedFrom,
            },
            SourceUse {
                id: part("b"),
                source: id("source:shared"),
                role: SourceRole::ReportedFrom,
            },
            SourceUse {
                id: part("c"),
                source: id("source:shared"),
                role: SourceRole::TransformedFrom,
            },
            SourceUse {
                id: part("d"),
                source: id("source:other"),
                role: SourceRole::ObservedFrom,
            },
        ],
    }
}
fn frame() -> EvaluationFrameV1 {
    EvaluationFrameV1 {
        community: id("community:studio"),
        entries: vec![
            FrameEntry {
                id: part("a"),
                role: FrameRole::Objective,
                definition: id("definition:same"),
            },
            FrameEntry {
                id: part("b"),
                role: FrameRole::Criterion,
                definition: id("definition:same"),
            },
            FrameEntry {
                id: part("c"),
                role: FrameRole::Convention,
                definition: id("definition:style"),
            },
            FrameEntry {
                id: part("d"),
                role: FrameRole::Procedure,
                definition: id("definition:method"),
            },
        ],
    }
}
fn adoption() -> AdoptionV1 {
    AdoptionV1 {
        selected: id("proposal:b"),
        process: id("process:review"),
        frame: Some(id("frame:v1")),
        considered: vec![id("proposal:a"), id("proposal:c"), id("proposal:a")],
        dissent: vec![id("prediction:failure")],
        review_when: vec![id("condition:failure")],
    }
}

#[test]
fn extended_roundtrips_preserve_roles_and_list_multiplicity() {
    let l = Schema::Lineage(lineage());
    let encoded = l.encode().unwrap();
    let repeated = encoded
        .links
        .iter()
        .filter(|l| {
            matches!(&l.relation,
        Relation::Custom(s) if s.as_str() == "woof:lineage/reported_from/v1")
                && l.target == id("source:shared")
        })
        .count();
    assert_eq!(repeated, 2);
    roundtrip(l);
    roundtrip(Schema::Frame(frame()));
    roundtrip(Schema::Adoption(adoption()));
    let minimal = AdoptionV1 {
        frame: None,
        considered: vec![],
        dissent: vec![],
        review_when: vec![],
        ..adoption()
    };
    roundtrip(Schema::Adoption(minimal));
}

#[test]
fn maximum_extended_records_fit_exact_field_and_link_bounds() {
    let mut l = lineage();
    l.inputs = (0..8)
        .map(|i| SourceUse {
            id: part(&format!("slot{i}")),
            source: id(&format!("source:{i}")),
            role: SourceRole::ObservedFrom,
        })
        .collect();
    let encoded = Schema::Lineage(l.clone()).encode().unwrap();
    assert_eq!((encoded.payload.len(), encoded.links.len()), (18, 10));
    roundtrip(Schema::Lineage(l.clone()));
    l.inputs.push(SourceUse {
        id: part("slot8"),
        source: id("source:8"),
        role: SourceRole::ObservedFrom,
    });
    assert!(Schema::Lineage(l).encode().is_err());
    let mut f = frame();
    f.entries = (0..8)
        .map(|i| FrameEntry {
            id: part(&format!("slot{i}")),
            role: FrameRole::Criterion,
            definition: id(&format!("criterion:{i}")),
        })
        .collect();
    let encoded = Schema::Frame(f.clone()).encode().unwrap();
    assert_eq!((encoded.payload.len(), encoded.links.len()), (17, 9));
    roundtrip(Schema::Frame(f.clone()));
    f.entries.push(FrameEntry {
        id: part("slot8"),
        role: FrameRole::Criterion,
        definition: id("criterion:8"),
    });
    assert!(Schema::Frame(f).encode().is_err());
    let mut a = adoption();
    a.considered = (0..4).map(|i| id(&format!("proposal:{i}"))).collect();
    a.dissent = (0..4).map(|i| id(&format!("prediction:{i}"))).collect();
    a.review_when = (0..4).map(|i| id(&format!("condition:{i}"))).collect();
    let encoded = Schema::Adoption(a.clone()).encode().unwrap();
    assert_eq!((encoded.payload.len(), encoded.links.len()), (15, 15));
    roundtrip(Schema::Adoption(a.clone()));
    for which in 0..3 {
        let mut invalid = a.clone();
        match which {
            0 => &mut invalid.considered,
            1 => &mut invalid.dissent,
            _ => &mut invalid.review_when,
        }
        .push(id("extra:record"));
        assert!(Schema::Adoption(invalid).encode().is_err());
    }
}

#[test]
fn invalid_slot_shapes_and_unknown_or_gapped_fields_reject() {
    let mut l = lineage();
    l.inputs.clear();
    assert!(Schema::Lineage(l).encode().is_err());
    let mut l = lineage();
    l.inputs.swap(0, 1);
    assert!(Schema::Lineage(l).encode().is_err());
    let mut f = frame();
    f.entries[1].id = f.entries[0].id.clone();
    assert!(Schema::Frame(f).encode().is_err());
    let mut f = frame();
    f.entries.clear();
    assert!(Schema::Frame(f).encode().is_err());

    let cases = [
        (Schema::Lineage(lineage()), "input.a.role", Some("invalid")),
        (Schema::Lineage(lineage()), "input.a.record", None),
        (
            Schema::Lineage(lineage()),
            "input.bad.name.role",
            Some("observed_from"),
        ),
        (Schema::Frame(frame()), "entry.a.role", Some("invalid")),
        (Schema::Frame(frame()), "entry.a.record", None),
        (
            Schema::Frame(frame()),
            "entry.Upper.role",
            Some("objective"),
        ),
        (Schema::Adoption(adoption()), "considered.00", None),
        (
            Schema::Adoption(adoption()),
            "dissent.04",
            Some("prediction:extra"),
        ),
        (
            Schema::Adoption(adoption()),
            "review.0",
            Some("condition:extra"),
        ),
        (Schema::Adoption(adoption()), "unknown", Some("unknown")),
    ];
    for (schema, key, value) in cases {
        let mut d = schema.apply_to(draft("test:malformed")).unwrap();
        match value {
            Some(value) => {
                d.payload.insert(key.into(), value.into());
            }
            None => {
                d.payload.remove(key);
            }
        }
        assert!(decode_draft(d.clone()).is_err(), "accepted {key}");
        let mut graph = Graph::new();
        assert!(contribute_checked(&mut graph, &principal(), d).is_err());
        assert!(graph.is_empty());
    }
}

#[test]
fn emitted_references_are_complete_and_noncanonical_links_reject() {
    for schema in [
        Schema::Lineage(lineage()),
        Schema::Frame(frame()),
        Schema::Adoption(adoption()),
    ] {
        let d = schema.apply_to(draft("test:refs")).unwrap();
        let expected: std::collections::BTreeSet<_> = d
            .payload
            .iter()
            .filter(|(key, _)| {
                key.ends_with(".record")
                    || key.starts_with("considered.")
                    || key.starts_with("dissent.")
                    || key.starts_with("review.")
            })
            .map(|(_, value)| value.as_str())
            .collect();
        let actual: std::collections::BTreeSet<_> =
            d.links.iter().map(|link| link.target.as_str()).collect();
        assert_eq!(actual, expected);
        let mut graph = Graph::new();
        contribute_checked(&mut graph, &principal(), d.clone()).unwrap();
        assert_eq!(graph.unresolved().len(), expected.len() + 1);
        for variant in 0..4 {
            let mut invalid = d.clone();
            match variant {
                0 => {
                    invalid.links.pop();
                }
                1 => invalid.links.push(invalid.links[0].clone()),
                2 => invalid.links.reverse(),
                _ => invalid.links[0].target = id("unexpected:record"),
            }
            assert!(decode_draft(invalid).is_err());
        }
    }
}

#[test]
fn adoption_preserves_existing_evidence_dissent_and_exact_frame_versions() {
    let mut graph = Graph::new();
    let p = principal();
    let old_frame = Schema::Frame(frame()).apply_to(draft("frame:v1")).unwrap();
    contribute_checked(&mut graph, &p, old_frame.clone()).unwrap();
    let dissent = draft("prediction:failure");
    graph.contribute(&p, dissent.clone()).unwrap();
    let evidence_before = graph.get(&id("prediction:failure")).unwrap().clone();
    let f = frame();
    let new_frame = Schema::Frame(EvaluationFrameV1 {
        community: id("community:new"),
        ..f
    })
    .apply_to(draft("frame:v2"))
    .unwrap();
    contribute_checked(&mut graph, &p, new_frame).unwrap();
    graph
        .change(
            &p,
            ChangeDraft {
                id: id("change:frame"),
                target: id("frame:v1"),
                kind: ChangeKind::Supersede {
                    replacement: id("frame:v2"),
                },
                reason: "New frame, not a retarget of prior records.".into(),
            },
        )
        .unwrap();
    let choice = Schema::Adoption(adoption());
    contribute_checked(
        &mut graph,
        &p,
        choice.apply_to(draft("decision:b")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        graph.get(&id("prediction:failure")).unwrap(),
        &evidence_before
    );
    assert_eq!(
        graph.status(&id("prediction:failure")).unwrap(),
        Status::Active
    );
    let Record::Contribution(record) = graph.get(&id("decision:b")).unwrap() else {
        panic!()
    };
    let Schema::Adoption(decoded) = decode(record).unwrap() else {
        panic!()
    };
    assert_eq!(decoded.frame, Some(id("frame:v1")));
    assert_eq!(decoded.dissent, vec![id("prediction:failure")]);
    assert_eq!(graph.get(&id("frame:v1")).unwrap().id(), &old_frame.id);
}

#[test]
fn lineage_cycles_remain_claims_and_named_parts_resolve_exactly() {
    let mut graph = Graph::new();
    for (name, source) in [("lineage:a", "lineage:b"), ("lineage:b", "lineage:a")] {
        let body = Schema::Lineage(LineageV1 {
            output: id("claim:output"),
            method: None,
            inputs: vec![SourceUse {
                id: part("source"),
                source: id(source),
                role: SourceRole::ReportedFrom,
            }],
        });
        contribute_checked(
            &mut graph,
            &principal(),
            body.apply_to(draft(name)).unwrap(),
        )
        .unwrap();
    }
    for name in ["lineage:a", "lineage:b"] {
        assert_eq!(graph.status(&id(name)).unwrap(), Status::Active);
        assert_eq!(
            resolve_anchor(
                &graph,
                &Anchor {
                    record: id(name),
                    part: Some(part("source"))
                }
            ),
            Resolution::Present
        );
        assert_eq!(
            resolve_anchor(
                &graph,
                &Anchor {
                    record: id(name),
                    part: Some(part("absent"))
                }
            ),
            Resolution::MissingPart
        );
    }
    let frame = Schema::Frame(frame());
    contribute_checked(
        &mut graph,
        &principal(),
        frame.apply_to(draft("frame:slots")).unwrap(),
    )
    .unwrap();
    for name in ["a", "b", "c", "d"] {
        assert_eq!(
            resolve_anchor(
                &graph,
                &Anchor {
                    record: id("frame:slots"),
                    part: Some(part(name))
                }
            ),
            Resolution::Present
        );
    }
}
