//! Bounded, independently specified schema laws. This is not an unbounded proof.
use std::collections::BTreeSet;
use woof::{schema::*, *};

struct Principal(ActorId);
impl AuthenticatedPrincipal for Principal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn principal() -> Principal {
    Principal(ActorId::new("actor:author").unwrap())
}
fn id(s: &str) -> RecordId {
    RecordId::new(s).unwrap()
}
fn anchor(s: &str, part: Option<&str>) -> Anchor {
    Anchor {
        record: id(s),
        part: part.map(|s| PartId::new(s).unwrap()),
    }
}
fn draft(name: &str) -> ContributionDraft {
    ContributionDraft {
        id: id(name),
        subject: id("topic:shared"),
        kind: Kind::Interpretation,
        schema: SchemaId::new("domain:claim/v1").unwrap(),
        context: Context {
            id: ContextId::new("context:shared").unwrap(),
            conditions: Fields::new(),
        },
        payload: Fields::new(),
        rationale: "Synthetic schema-law fixture".into(),
        links: vec![],
        discussion: None,
    }
}
fn contribution<'a>(graph: &'a Graph, name: &str) -> &'a Contribution {
    match graph.get(&id(name)).unwrap() {
        Record::Contribution(c) => c,
        _ => panic!("expected contribution"),
    }
}
fn link(role: &str, target: &str) -> Link {
    Link {
        relation: Relation::Custom(SchemaId::new(format!("woof:reasoning/{role}/v1")).unwrap()),
        target: id(target),
    }
}
fn key(link: &Link) -> (&str, &str) {
    let Relation::Custom(relation) = &link.relation else {
        panic!("custom link")
    };
    (relation.as_str(), link.target.as_str())
}

#[test]
fn bounded_reasoning_codec_and_visible_references_match_independent_specification() {
    // Domain: 0..=2 slots, each one of 3 roles x 2 targets x 2 part states.
    // Thus 1 + 12 + 12^2 = 157 distinct typed bodies, including repeated targets.
    let mut shapes = 0;
    let mut rejected_mutations = 0;
    for count in 0u32..=2 {
        for mut code in 0..12usize.pow(count) {
            let mut clauses = Vec::new();
            let mut expected = Fields::from([
                ("conclusion.record".into(), "claim:conclusion".into()),
                ("method.record".into(), "method:test".into()),
            ]);
            let mut expected_links = vec![
                link("conclusion", "claim:conclusion"),
                link("method", "method:test"),
            ];
            for slot in 0..count {
                let choice = code % 12;
                code /= 12;
                let (role, token) = match choice % 3 {
                    0 => (ClauseRole::Premise, "premise"),
                    1 => (ClauseRole::Prerequisite, "prerequisite"),
                    _ => (ClauseRole::Defeater, "defeater"),
                };
                let target = ["claim:left", "claim:right"][(choice / 3) % 2];
                let part = (choice / 6 == 1).then_some("detail");
                let name = ["a", "b"][slot as usize];
                clauses.push(Clause {
                    id: PartId::new(name).unwrap(),
                    role,
                    claim: anchor(target, part),
                });
                expected.insert(format!("slot.{name}.role"), token.into());
                expected.insert(format!("slot.{name}.record"), target.into());
                if let Some(part) = part {
                    expected.insert(format!("slot.{name}.part"), part.into());
                }
                expected_links.push(link(token, target));
            }
            // This oracle derives fields/links directly from the finite case, not
            // from any codec helper or implementation reference extraction.
            expected_links.sort_by(|a, b| key(a).cmp(&key(b)));
            let body = Schema::Reasoning(ReasoningV1 {
                conclusion: anchor("claim:conclusion", None),
                method: id("method:test"),
                clauses,
                frame: None,
            });
            let encoded = body.encode().unwrap();
            assert_eq!(encoded.payload, expected);
            assert_eq!(encoded.links, expected_links);
            let original = body.apply_to(draft("reasoning:model")).unwrap();
            let mut graph = Graph::new();
            contribute_checked(&mut graph, &principal(), original.clone()).unwrap();
            assert_eq!(
                decode(contribution(&graph, "reasoning:model")).unwrap(),
                body
            );
            let mut expected_refs: BTreeSet<_> = expected_links.iter().map(|l| &l.target).collect();
            expected_refs.insert(&original.subject);
            assert_eq!(
                graph
                    .get(&original.id)
                    .unwrap()
                    .references()
                    .into_iter()
                    .collect::<BTreeSet<_>>(),
                expected_refs
            );
            assert_eq!(
                graph.unresolved(),
                expected_refs.into_iter().cloned().collect()
            );

            let mut mutations = Vec::new();
            let mut missing = original.clone();
            missing.links.pop();
            mutations.push(missing);
            let mut extra = original.clone();
            extra.links.push(link("method", "method:alien"));
            mutations.push(extra);
            let mut changed = original.clone();
            changed
                .payload
                .insert("conclusion.record".into(), "claim:alien".into());
            mutations.push(changed);
            let mut unknown = original.clone();
            unknown.payload.insert("unknown".into(), "extra".into());
            mutations.push(unknown);
            let mut reordered = original.clone();
            reordered.links.swap(0, 1);
            mutations.push(reordered);
            for mutated in mutations {
                let before = graph.records().cloned().collect::<Vec<_>>();
                assert!(contribute_checked(&mut graph, &principal(), mutated.clone()).is_err());
                assert_eq!(graph.records().cloned().collect::<Vec<_>>(), before);
                // Raw graph intentionally remains opaque, but cannot trick decode.
                let mut raw = Graph::new();
                raw.contribute(&principal(), mutated).unwrap();
                assert!(decode(contribution(&raw, "reasoning:model")).is_err());
                rejected_mutations += 1;
            }
            shapes += 1;
        }
    }
    assert_eq!(shapes, 157);
    assert_eq!(rejected_mutations, 785);
    eprintln!("schema reasoning model: {shapes} shapes, {rejected_mutations} malformed variants");
}

#[test]
fn bounded_question_target_answer_matrix_preserves_question_meaning() {
    let questions = [
        CONDITION_HOLDS,
        RULE_APPLICABLE,
        INDEPENDENT_FOR,
        CAPABLE_UNDER,
        "domain:unknown-question/v1",
    ];
    let targets = [
        AssessmentTarget::Application {
            reasoning: id("reasoning:r"),
            case: id("case:c"),
            clause: Some(PartId::new("condition").unwrap()),
        },
        AssessmentTarget::Application {
            reasoning: id("reasoning:r"),
            case: id("case:c"),
            clause: None,
        },
        AssessmentTarget::Dependence {
            left: id("evidence:l"),
            right: id("evidence:r"),
            for_claim: id("claim:scope"),
        },
        AssessmentTarget::Capability {
            actor: ActorId::new("actor:subject").unwrap(),
            task: id("task:measure"),
        },
        AssessmentTarget::Record(anchor("claim:target", None)),
    ];
    let answers = [
        Answer::Affirmed,
        Answer::Denied,
        Answer::Undetermined,
        Answer::OutsideScope,
    ];
    let mut accepted = 0;
    let mut rejected = 0;
    let mut encodings = BTreeSet::new();
    for (q, question) in questions.iter().enumerate() {
        for (t, target) in targets.iter().enumerate() {
            for (a, answer) in answers.iter().enumerate() {
                let assessment = AssessmentV1 {
                    question: SchemaId::new(*question).unwrap(),
                    target: target.clone(),
                    answer: *answer,
                    method: id("method:assessment"),
                    frame: None,
                    basis: vec![],
                };
                // Independent finite registry: each of the first four questions
                // accepts the target at the same index; the fifth is opaque.
                let valid = q == 4 || q == t;
                let schema = Schema::Assessment(assessment.clone());
                let result = schema.encode();
                assert_eq!(
                    result.is_ok(),
                    valid,
                    "question {q}, target {t}, answer {a}"
                );
                if !valid {
                    rejected += 1;
                    continue;
                }
                assert_eq!(
                    assessment.question_semantics().unwrap(),
                    if q == 4 {
                        QuestionSemantics::Unsupported
                    } else {
                        QuestionSemantics::Supported
                    }
                );
                let encoded = result.unwrap();
                assert_eq!(
                    encoded.payload.get("answer").unwrap(),
                    ["affirmed", "denied", "undetermined", "outside_scope"][a]
                );
                encodings.insert(encoded.payload.clone());
                let targets: BTreeSet<_> =
                    encoded.links.iter().map(|l| l.target.as_str()).collect();
                assert!(!targets.contains("actor:subject"));
                if t == 2 {
                    assert_eq!(
                        targets,
                        BTreeSet::from([
                            "evidence:l",
                            "evidence:r",
                            "claim:scope",
                            "method:assessment"
                        ])
                    );
                    assert_eq!(
                        encoded.payload.get("target.for_claim").unwrap(),
                        "claim:scope"
                    );
                }
                let mut graph = Graph::new();
                contribute_checked(
                    &mut graph,
                    &principal(),
                    schema.apply_to(draft("assessment:model")).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    decode(contribution(&graph, "assessment:model")).unwrap(),
                    schema
                );
                accepted += 1;
            }
        }
    }
    assert_eq!((accepted, rejected), (36, 64));
    assert_eq!(
        encodings.len(),
        accepted,
        "distinct questions and answers must not collapse"
    );
    eprintln!("schema question model: 100 combinations, {accepted} valid and {rejected} invalid");
}

#[test]
fn opaque_schema_and_malformed_known_schema_are_not_confused() {
    let mut graph = Graph::new();
    let opaque = draft("claim:opaque");
    assert_eq!(
        contribute_checked(&mut graph, &principal(), opaque),
        Ok(Inserted::New)
    );
    assert_eq!(
        decode(contribution(&graph, "claim:opaque")),
        Err(SchemaError::UnknownSchema)
    );
    let mut malformed = draft("claim:malformed");
    malformed.schema = SchemaId::new("woof:reasoning/v1").unwrap();
    let before = graph.records().cloned().collect::<Vec<_>>();
    assert!(contribute_checked(&mut graph, &principal(), malformed.clone()).is_err());
    assert_eq!(graph.records().cloned().collect::<Vec<_>>(), before);
    graph.contribute(&principal(), malformed).unwrap();
    assert!(matches!(
        decode(contribution(&graph, "claim:malformed")),
        Err(SchemaError::Invalid(_))
    ));
}

fn reasoning() -> Schema {
    Schema::Reasoning(ReasoningV1 {
        conclusion: anchor("claim:shared", None),
        method: id("claim:shared"),
        frame: None,
        clauses: vec![Clause {
            id: PartId::new("condition").unwrap(),
            role: ClauseRole::Prerequisite,
            claim: anchor("claim:shared", None),
        }],
    })
}
fn frame(definition: &str) -> Schema {
    Schema::Frame(EvaluationFrameV1 {
        community: id("community:test"),
        entries: vec![FrameEntry {
            id: PartId::new("quality").unwrap(),
            role: FrameRole::Criterion,
            definition: id(definition),
        }],
    })
}
fn insert(graph: &mut Graph, name: &str, body: &Schema) {
    contribute_checked(graph, &principal(), body.apply_to(draft(name)).unwrap()).unwrap();
}

#[test]
fn every_reference_arrival_subset_has_exact_local_diagnostics() {
    let body = Schema::Assessment(
        AssessmentV1::new(
            AssessmentTarget::Dependence {
                left: id("claim:left"),
                right: id("claim:right"),
                for_claim: id("claim:scope"),
            },
            Answer::Undetermined,
            id("method:test"),
        )
        .unwrap(),
    );
    let targets = ["claim:left", "claim:right", "claim:scope", "method:test"];
    for mask in 0..16u8 {
        let mut graph = Graph::new();
        insert(&mut graph, "assessment:test", &body);
        let original = graph.get(&id("assessment:test")).unwrap().clone();
        for (bit, target) in targets.iter().enumerate() {
            if mask & (1 << bit) != 0 {
                graph.contribute(&principal(), draft(target)).unwrap();
            }
        }
        let diagnostics = resolve_references(&graph, &body).unwrap();
        assert_eq!(diagnostics.len(), 4);
        for diagnostic in diagnostics {
            let bit = targets
                .iter()
                .position(|s| *s == diagnostic.reference.anchor.record.as_str())
                .unwrap();
            assert_eq!(
                diagnostic.resolution,
                if mask & (1 << bit) != 0 {
                    Resolution::Present
                } else {
                    Resolution::MissingRecord
                }
            );
        }
        assert_eq!(graph.get(&id("assessment:test")), Some(&original));
    }
}

#[test]
fn resolution_distinguishes_presence_shape_and_named_part_failures() {
    let mut graph = Graph::new();
    insert(&mut graph, "reasoning:test", &reasoning());
    insert(&mut graph, "frame:test", &frame("definition:one"));
    graph
        .contribute(&principal(), draft("opaque:test"))
        .unwrap();
    let mut malformed = draft("malformed:test");
    malformed.schema = SchemaId::new("woof:reasoning/v1").unwrap();
    graph.contribute(&principal(), malformed).unwrap();
    graph
        .change(
            &principal(),
            ChangeDraft {
                id: id("change:test"),
                target: id("reasoning:test"),
                kind: ChangeKind::Withdraw,
                reason: "fixture".into(),
            },
        )
        .unwrap();
    let cases = [
        ("missing:test", None, Resolution::MissingRecord),
        ("opaque:test", None, Resolution::Present),
        ("opaque:test", Some("part"), Resolution::UnsupportedSchema),
        ("malformed:test", Some("part"), Resolution::MalformedSchema),
        ("change:test", Some("part"), Resolution::WrongRecordKind),
        ("reasoning:test", Some("absent"), Resolution::MissingPart),
        ("reasoning:test", Some("condition"), Resolution::Present),
        ("reasoning:test", Some("conclusion"), Resolution::Present),
        ("reasoning:test", Some("method"), Resolution::Present),
    ];
    for (record, part, expected) in cases {
        assert_eq!(resolve_anchor(&graph, &anchor(record, part)), expected);
    }
    for (target, part, expected) in [
        ("frame:test", None, Resolution::WrongSchema),
        ("opaque:test", None, Resolution::UnsupportedSchema),
        ("malformed:test", None, Resolution::MalformedSchema),
        ("change:test", None, Resolution::WrongRecordKind),
        (
            "reasoning:test",
            Some("conclusion"),
            Resolution::MissingPart,
        ),
        ("reasoning:test", Some("condition"), Resolution::Present),
    ] {
        let assessment = Schema::Assessment(
            AssessmentV1::new(
                AssessmentTarget::Application {
                    reasoning: id(target),
                    case: id("case:test"),
                    clause: part.map(|p| PartId::new(p).unwrap()),
                },
                Answer::Affirmed,
                id("method:test"),
            )
            .unwrap(),
        );
        let result = resolve_references(&graph, &assessment)
            .unwrap()
            .into_iter()
            .find(|d| d.reference.field == "target.reasoning")
            .unwrap();
        assert_eq!(result.resolution, expected);
    }
}

#[test]
fn revisions_and_action_choices_do_not_retarget_or_aggregate_evidence() {
    let mut graph = Graph::new();
    let old_frame = frame("definition:old");
    let new_frame = frame("definition:new");
    insert(&mut graph, "frame:old", &old_frame);
    insert(&mut graph, "frame:new", &new_frame);
    let mut old = match reasoning() {
        Schema::Reasoning(r) => r,
        _ => unreachable!(),
    };
    old.frame = Some(id("frame:old"));
    insert(&mut graph, "reasoning:old", &Schema::Reasoning(old.clone()));
    let mut new = old.clone();
    new.clauses[0].id = PartId::new("replacement").unwrap();
    new.frame = Some(id("frame:new"));
    insert(&mut graph, "reasoning:new", &Schema::Reasoning(new));
    for (name, answer) in [
        ("assessment:yes", Answer::Affirmed),
        ("assessment:no", Answer::Denied),
    ] {
        insert(
            &mut graph,
            name,
            &Schema::Assessment(
                AssessmentV1::new(
                    AssessmentTarget::Application {
                        reasoning: id("reasoning:old"),
                        case: id("case:test"),
                        clause: Some(PartId::new("condition").unwrap()),
                    },
                    answer,
                    id("method:test"),
                )
                .unwrap(),
            ),
        );
    }
    let before = graph.records().cloned().collect::<Vec<_>>();
    let diagnostics_before = resolve_references(&graph, &Schema::Reasoning(old.clone())).unwrap();
    for (name, target, replacement) in [
        ("change:reasoning", "reasoning:old", "reasoning:new"),
        ("change:frame", "frame:old", "frame:new"),
    ] {
        graph
            .change(
                &principal(),
                ChangeDraft {
                    id: id(name),
                    target: id(target),
                    kind: ChangeKind::Supersede {
                        replacement: id(replacement),
                    },
                    reason: "new revision".into(),
                },
            )
            .unwrap();
    }
    let decision = Schema::Adoption(AdoptionV1 {
        selected: id("reasoning:new"),
        process: id("process:test"),
        frame: Some(id("frame:new")),
        considered: vec![id("reasoning:old"), id("reasoning:new")],
        dissent: vec![id("assessment:no")],
        review_when: vec![id("claim:review")],
    });
    insert(&mut graph, "adoption:test", &decision);
    for record in before {
        assert_eq!(graph.get(record.id()), Some(&record));
    }
    assert_eq!(
        resolve_anchor(&graph, &anchor("reasoning:old", Some("condition"))),
        Resolution::Present
    );
    assert_eq!(
        resolve_anchor(&graph, &anchor("reasoning:old", Some("replacement"))),
        Resolution::MissingPart
    );
    assert_eq!(decode(contribution(&graph, "frame:old")), Ok(old_frame));
    assert_eq!(
        resolve_references(&graph, &Schema::Reasoning(old)).unwrap(),
        diagnostics_before
    );
    for name in ["assessment:yes", "assessment:no"] {
        assert_eq!(graph.status(&id(name)), Ok(Status::Active));
    }
    // Three semantically distinct uses of one target survive as three role links,
    // while the graph's adjacency view intentionally deduplicates the target.
    let shared = reasoning();
    assert_eq!(
        shared
            .references()
            .unwrap()
            .iter()
            .filter(|r| r.anchor.record == id("claim:shared"))
            .count(),
        3
    );
    assert_eq!(
        shared
            .encode()
            .unwrap()
            .links
            .iter()
            .filter(|l| l.target == id("claim:shared"))
            .count(),
        3
    );
}
