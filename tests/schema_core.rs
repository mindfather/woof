use std::cell::Cell;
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
struct View {
    encoded: EncodedSchema,
    field_reads: Cell<usize>,
    link_reads: Cell<usize>,
    infinite_links: bool,
}
impl View {
    fn new(s: &Schema) -> Self {
        Self {
            encoded: s.encode().unwrap(),
            field_reads: Cell::new(0),
            link_reads: Cell::new(0),
            infinite_links: false,
        }
    }
}
impl ContributionRead for View {
    fn contribution_view(&self) -> ContributionView<'_> {
        ContributionView {
            id: "record:private",
            author: "actor:private",
            subject: "topic:private",
            kind: self.encoded.kind,
            schema: self.encoded.schema.as_str(),
            context_id: "context:private",
            rationale: "private",
            discussion: None,
        }
    }
    fn context_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        std::iter::empty()
    }
    fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.encoded.payload.iter().map(|(k, v)| {
            self.field_reads.set(self.field_reads.get() + 1);
            (k.as_str(), v.as_str())
        })
    }
    fn links(&self) -> impl Iterator<Item = LinkView<'_>> {
        self.encoded
            .links
            .iter()
            .map(|l| LinkView {
                relation: RelationView::from(&l.relation),
                target: l.target.as_str(),
            })
            .chain(
                (0..if self.infinite_links { usize::MAX } else { 0 }).map(|_| LinkView {
                    relation: RelationView::Cites,
                    target: "record:private",
                }),
            )
            .inspect(|_| self.link_reads.set(self.link_reads.get() + 1))
    }
}
#[test]
fn bounded_capture_rejects_size_count_aggregate_and_unknown_without_reading() {
    let mut v = View::new(&reasoning());
    v.encoded.payload = (0..33).map(|i| (format!("a{i:02}"), "x".into())).collect();
    assert_eq!(decode(&v), Err(SchemaError::Invalid("field_limit")));
    assert_eq!(v.field_reads.get(), 33);
    v.encoded.payload = Fields::from([("x".into(), "x".repeat(4097))]);
    assert_eq!(decode(&v), Err(SchemaError::Invalid("field_size")));
    v.encoded.payload = (0..8)
        .map(|i| (format!("a{i}"), "x".repeat(4096)))
        .collect();
    assert_eq!(decode(&v), Err(SchemaError::Invalid("field_bytes")));
    v.encoded.schema = SchemaId::new("application:unknown/v1").unwrap();
    v.field_reads.set(0);
    assert_eq!(decode(&v), Err(SchemaError::UnknownSchema));
    assert_eq!(v.field_reads.get(), 0);
    let mut v = View::new(&reasoning());
    v.infinite_links = true;
    assert_eq!(decode(&v), Err(SchemaError::Noncanonical));
    assert_eq!(v.link_reads.get(), 3);
}
#[test]
fn question_pairing_is_explicit_and_unknown_is_not_false() {
    let method = id("method:test");
    let app = AssessmentTarget::Application {
        reasoning: id("reasoning:test"),
        case: id("case:test"),
        clause: Some(PartId::new("condition").unwrap()),
    };
    let mut assessment = AssessmentV1::new(app, Answer::Undetermined, method).unwrap();
    assert_eq!(assessment.question.as_str(), CONDITION_HOLDS);
    assert_eq!(
        assessment.question_semantics().unwrap(),
        QuestionSemantics::Supported
    );
    assessment.question = SchemaId::new(RULE_APPLICABLE).unwrap();
    assert!(Schema::Assessment(assessment.clone()).encode().is_err());
    assessment.question = SchemaId::new("application:novel-question/v1").unwrap();
    assert_eq!(
        assessment.question_semantics().unwrap(),
        QuestionSemantics::Unsupported
    );
    let schema = Schema::Assessment(assessment);
    assert_eq!(decode(&View::new(&schema)).unwrap(), schema);
}
#[test]
fn maximum_core_shapes_and_canonical_mutations() {
    let mut r = match reasoning() {
        Schema::Reasoning(r) => r,
        _ => unreachable!(),
    };
    r.conclusion.part = Some(PartId::new("result").unwrap());
    r.frame = Some(id("frame:test"));
    r.clauses = (0..8)
        .map(|i| Clause {
            id: PartId::new(format!("a{i}")).unwrap(),
            role: ClauseRole::Prerequisite,
            claim: Anchor {
                record: id("claim:same"),
                part: Some(PartId::new("detail").unwrap()),
            },
        })
        .collect();
    let schema = Schema::Reasoning(r.clone());
    let v = View::new(&schema);
    assert_eq!(v.encoded.payload.len(), 28);
    assert_eq!(v.encoded.links.len(), 11);
    assert_eq!(decode(&v).unwrap(), schema);
    for mutation in 0..5 {
        let mut v = View::new(&schema);
        match mutation {
            0 => {
                v.encoded.links.remove(0);
            }
            1 => v.encoded.links.push(v.encoded.links[0].clone()),
            2 => v.encoded.links.reverse(),
            3 => v.encoded.kind = Kind::Assessment,
            _ => {
                v.encoded.payload.insert("extra".into(), "x".into());
            }
        };
        assert!(decode(&v).is_err());
    }
    r.clauses[0].id = PartId::new("method").unwrap();
    assert!(Schema::Reasoning(r).encode().is_err());
    let assessment = Schema::Assessment(AssessmentV1 {
        question: SchemaId::new(INDEPENDENT_FOR).unwrap(),
        target: AssessmentTarget::Dependence {
            left: id("record:left"),
            right: id("record:right"),
            for_claim: id("claim:scope"),
        },
        answer: Answer::Undetermined,
        method: id("method:test"),
        frame: Some(id("frame:test")),
        basis: (0..8).map(|_| id("basis:same")).collect(),
    });
    let v = View::new(&assessment);
    assert_eq!(v.encoded.payload.len(), 16);
    assert_eq!(v.encoded.links.len(), 13);
    assert_eq!(decode(&v).unwrap(), assessment);
    let objection = Schema::Objection(ObjectionV1 {
        target: Anchor {
            record: id("record:target"),
            part: Some(PartId::new("part").unwrap()),
        },
        issue: ObjectionKind::Other(SchemaId::new("issue:custom").unwrap()),
        counter: Some(Anchor {
            record: id("record:counter"),
            part: Some(PartId::new("part").unwrap()),
        }),
        basis: (0..8).map(|_| id("basis:same")).collect(),
    });
    let v = View::new(&objection);
    assert_eq!(v.encoded.payload.len(), 14);
    assert_eq!(v.encoded.links.len(), 10);
    assert_eq!(decode(&v).unwrap(), objection);
}

struct Unordered<'a>(&'a View, bool);
impl ContributionRead for Unordered<'_> {
    fn contribution_view(&self) -> ContributionView<'_> {
        self.0.contribution_view()
    }
    fn context_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        std::iter::empty()
    }
    fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.encoded.payload.iter().map(|(k, v)| {
            (
                if self.1 || k == "conclusion.record" {
                    "method.record"
                } else {
                    "conclusion.record"
                },
                v.as_str(),
            )
        })
    }
    fn links(&self) -> impl Iterator<Item = LinkView<'_>> {
        self.0.links()
    }
}
#[test]
fn untrusted_duplicate_and_unsorted_fields_and_unscoped_dependence_reject() {
    let v = View::new(&reasoning());
    for duplicate in [false, true] {
        assert_eq!(
            decode(&Unordered(&v, duplicate)),
            Err(SchemaError::Noncanonical)
        );
    }
    let schema = Schema::Assessment(
        AssessmentV1::new(
            AssessmentTarget::Dependence {
                left: id("record:left"),
                right: id("record:right"),
                for_claim: id("claim:scope"),
            },
            Answer::Denied,
            id("method:test"),
        )
        .unwrap(),
    );
    let mut v = View::new(&schema);
    assert!(v.encoded.payload.remove("target.for_claim").is_some());
    assert!(decode(&v).is_err());
}
