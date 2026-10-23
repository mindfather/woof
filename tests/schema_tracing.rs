use woof::{schema::*, *};
fn id(s: &str) -> RecordId {
    RecordId::new(s).unwrap()
}
fn anchor(s: &str) -> Anchor {
    Anchor {
        record: id(s),
        part: None,
    }
}
fn reasoning() -> Schema {
    Schema::Reasoning(ReasoningV1 {
        conclusion: anchor("claim:result"),
        method: id("method:inference"),
        clauses: vec![],
        frame: None,
    })
}

#[test]
fn schema_tracing_contains_only_structural_outcome() {
    check_decode_and_resolve();
    use tracing_mock::{expect, field::ExpectedFields, subscriber};
    for valid in [true, false] {
        let span = expect::span().named("woof.schema_encode");
        let (subscriber, handle) = subscriber::mock()
            .new_span(span.clone().with_fields(ExpectedFields::default().only()))
            .enter(span.clone())
            .event(
                expect::event()
                    .with_fields(
                        expect::field("outcome")
                            .with_value(&if valid { "ok" } else { "rejected" })
                            .only(),
                    )
                    .with_ancestry(expect::has_contextual_parent(span.clone())),
            )
            .exit(span.clone())
            .drop_span(span)
            .only()
            .run_with_handle();
        let mut body = match reasoning() {
            Schema::Reasoning(r) => r,
            _ => unreachable!(),
        };
        if !valid {
            body.clauses = vec![Clause {
                id: PartId::new("method").unwrap(),
                role: ClauseRole::Defeater,
                claim: anchor("private:secret"),
            }];
        }
        tracing::subscriber::with_default(subscriber, || {
            assert_eq!(Schema::Reasoning(body).encode().is_ok(), valid)
        });
        handle.assert_finished();
    }
}

struct Read(EncodedSchema);
impl ContributionRead for Read {
    fn contribution_view(&self) -> ContributionView<'_> {
        ContributionView {
            id: "private:id",
            author: "private:author",
            subject: "private:subject",
            kind: self.0.kind,
            schema: self.0.schema.as_str(),
            context_id: "private:context",
            rationale: "private",
            discussion: None,
        }
    }
    fn context_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        std::iter::empty()
    }
    fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.payload.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
    fn links(&self) -> impl Iterator<Item = LinkView<'_>> {
        self.0.links.iter().map(|l| LinkView {
            target: l.target.as_str(),
            relation: RelationView::from(&l.relation),
        })
    }
}
fn check_decode_and_resolve() {
    use tracing_mock::{expect, field::ExpectedFields, subscriber};
    for operation in ["woof.schema_decode", "woof.schema_resolve"] {
        for valid in [true, false] {
            let mut body = reasoning();
            let mut reader = Read(body.encode().unwrap());
            if !valid {
                reader.0.links.clear();
            }
            if !valid && operation.ends_with("resolve") {
                let Schema::Reasoning(r) = &mut body else {
                    unreachable!()
                };
                r.clauses.push(Clause {
                    id: PartId::new("method").unwrap(),
                    role: ClauseRole::Premise,
                    claim: anchor("private:claim"),
                });
            }
            let outer = expect::span().named(operation);
            let inner = expect::span().named("woof.schema_encode");
            let mut fields = expect::field("outcome")
                .with_value(&if valid { "ok" } else { "rejected" })
                .only();
            if operation.ends_with("resolve") {
                fields = fields.and(expect::field("references").with_value(&if valid {
                    2usize
                } else {
                    0usize
                }));
            }
            let (sub, handle) = subscriber::mock()
                .new_span(outer.clone().with_fields(ExpectedFields::default().only()))
                .enter(outer.clone())
                .new_span(inner.clone().with_fields(ExpectedFields::default().only()))
                .enter(inner.clone())
                .event(
                    expect::event()
                        .with_fields(
                            expect::field("outcome")
                                .with_value(&if !valid && operation.ends_with("resolve") {
                                    "rejected"
                                } else {
                                    "ok"
                                })
                                .only(),
                        )
                        .with_ancestry(expect::has_contextual_parent(inner.clone())),
                )
                .exit(inner.clone())
                .drop_span(inner)
                .event(
                    expect::event()
                        .with_fields(fields)
                        .with_ancestry(expect::has_contextual_parent(outer.clone())),
                )
                .exit(outer.clone())
                .drop_span(outer)
                .only()
                .run_with_handle();
            tracing::subscriber::with_default(sub, || {
                if operation.ends_with("decode") {
                    assert_eq!(decode(&reader).is_ok(), valid);
                } else {
                    assert_eq!(resolve_references(&Graph::new(), &body).is_ok(), valid);
                }
            });
            handle.assert_finished();
        }
    }
    for unknown in [false, true] {
        let mut reader = Read(reasoning().encode().unwrap());
        if unknown {
            reader.0.schema = SchemaId::new("private:unknown").unwrap();
        } else {
            reader.0.payload.clear();
        }
        let span = expect::span().named("woof.schema_decode");
        let (sub, handle) = subscriber::mock()
            .new_span(span.clone().with_fields(ExpectedFields::default().only()))
            .enter(span.clone())
            .event(
                expect::event()
                    .with_fields(
                        expect::field("outcome")
                            .with_value(&if unknown { "unsupported" } else { "rejected" })
                            .only(),
                    )
                    .with_ancestry(expect::has_contextual_parent(span.clone())),
            )
            .exit(span.clone())
            .drop_span(span)
            .only()
            .run_with_handle();
        tracing::subscriber::with_default(sub, || assert!(decode(&reader).is_err()));
        handle.assert_finished();
    }
}
