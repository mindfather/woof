use super::*;
use crate::{GraphRead, RecordView};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedTarget {
    Any,
    Reasoning,
    Frame,
    Clause,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Present,
    MissingRecord,
    WrongRecordKind,
    UnsupportedSchema,
    MalformedSchema,
    MissingPart,
    WrongSchema,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceRequirement {
    pub field: String,
    pub anchor: Anchor,
    pub expected: ExpectedTarget,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceDiagnostic {
    pub reference: ReferenceRequirement,
    pub resolution: Resolution,
}

/// Resolve an exact immutable anchor without consulting lifecycle or following revisions.
/// Presence is structural only; withdrawn records remain addressable.
pub fn resolve_anchor(graph: &(impl GraphRead + ?Sized), anchor: &Anchor) -> Resolution {
    resolve(graph, anchor, ExpectedTarget::Any)
}
fn resolve(
    graph: &(impl GraphRead + ?Sized),
    anchor: &Anchor,
    expected: ExpectedTarget,
) -> Resolution {
    let Some(record) = graph.get_record(&anchor.record) else {
        return Resolution::MissingRecord;
    };
    if anchor.part.is_none() && expected == ExpectedTarget::Any {
        return Resolution::Present;
    }
    let RecordView::Contribution(c) = record else {
        return Resolution::WrongRecordKind;
    };
    let body = match decode(&c) {
        Ok(body) => body,
        Err(SchemaError::UnknownSchema) => return Resolution::UnsupportedSchema,
        Err(_) => return Resolution::MalformedSchema,
    };
    match expected {
        ExpectedTarget::Reasoning | ExpectedTarget::Clause
            if !matches!(body, Schema::Reasoning(_)) =>
        {
            return Resolution::WrongSchema
        }
        ExpectedTarget::Frame if !matches!(body, Schema::Frame(_)) => {
            return Resolution::WrongSchema
        }
        _ => {}
    }
    let Some(part) = anchor.part.as_ref() else {
        return if expected == ExpectedTarget::Clause {
            Resolution::MissingPart
        } else {
            Resolution::Present
        };
    };
    let found = match &body {
        Schema::Reasoning(r) => {
            r.clauses.iter().any(|c| &c.id == part)
                || (expected != ExpectedTarget::Clause
                    && ["conclusion", "method"].contains(&part.as_str()))
        }
        Schema::Frame(f) => f.entries.iter().any(|e| &e.id == part),
        Schema::Lineage(l) => l.inputs.iter().any(|i| &i.id == part),
        _ => false,
    };
    if found {
        Resolution::Present
    } else {
        Resolution::MissingPart
    }
}

impl Schema {
    /// Derive all references, retaining named roles and duplicate target uses.
    /// This validates the schema shape before returning any requirements.
    pub fn references(&self) -> Result<Vec<ReferenceRequirement>, SchemaError> {
        self.encode()?;
        let mut out = Vec::new();
        let mut add = |field: String, anchor: Anchor, expected: ExpectedTarget| {
            out.push(ReferenceRequirement {
                field,
                anchor,
                expected,
            })
        };
        let whole = |id: &RecordId| Anchor {
            record: id.clone(),
            part: None,
        };
        match self {
            Self::Reasoning(x) => {
                add(
                    "conclusion".into(),
                    x.conclusion.clone(),
                    ExpectedTarget::Any,
                );
                add("method".into(), whole(&x.method), ExpectedTarget::Any);
                if let Some(f) = &x.frame {
                    add("frame".into(), whole(f), ExpectedTarget::Frame);
                }
                for c in &x.clauses {
                    add(
                        format!("slot.{}", c.id.as_str()),
                        c.claim.clone(),
                        ExpectedTarget::Any,
                    );
                }
            }
            Self::Assessment(x) => {
                add("method".into(), whole(&x.method), ExpectedTarget::Any);
                if let Some(f) = &x.frame {
                    add("frame".into(), whole(f), ExpectedTarget::Frame);
                }
                for (i, id) in x.basis.iter().enumerate() {
                    add(format!("basis.{i:02}"), whole(id), ExpectedTarget::Any);
                }
                match &x.target {
                    AssessmentTarget::Record(a) => {
                        add("target".into(), a.clone(), ExpectedTarget::Any)
                    }
                    AssessmentTarget::Application {
                        reasoning,
                        case,
                        clause,
                    } => {
                        add(
                            "target.reasoning".into(),
                            Anchor {
                                record: reasoning.clone(),
                                part: clause.clone(),
                            },
                            if clause.is_some() {
                                ExpectedTarget::Clause
                            } else {
                                ExpectedTarget::Reasoning
                            },
                        );
                        add("target.case".into(), whole(case), ExpectedTarget::Any);
                    }
                    AssessmentTarget::Dependence {
                        left,
                        right,
                        for_claim,
                    } => {
                        add("target.left".into(), whole(left), ExpectedTarget::Any);
                        add("target.right".into(), whole(right), ExpectedTarget::Any);
                        add(
                            "target.for_claim".into(),
                            whole(for_claim),
                            ExpectedTarget::Any,
                        );
                    }
                    AssessmentTarget::Capability { task, .. } => {
                        add("target.task".into(), whole(task), ExpectedTarget::Any)
                    }
                }
            }
            Self::Objection(x) => {
                add("target".into(), x.target.clone(), ExpectedTarget::Any);
                if let Some(a) = &x.counter {
                    add("counter".into(), a.clone(), ExpectedTarget::Any);
                }
                for (i, id) in x.basis.iter().enumerate() {
                    add(format!("basis.{i:02}"), whole(id), ExpectedTarget::Any);
                }
            }
            Self::Lineage(x) => {
                add("output".into(), whole(&x.output), ExpectedTarget::Any);
                if let Some(id) = &x.method {
                    add("method".into(), whole(id), ExpectedTarget::Any);
                }
                for i in &x.inputs {
                    add(
                        format!("input.{}", i.id.as_str()),
                        whole(&i.source),
                        ExpectedTarget::Any,
                    );
                }
            }
            Self::Frame(x) => {
                add("community".into(), whole(&x.community), ExpectedTarget::Any);
                for e in &x.entries {
                    add(
                        format!("entry.{}", e.id.as_str()),
                        whole(&e.definition),
                        ExpectedTarget::Any,
                    );
                }
            }
            Self::Adoption(x) => {
                add("selected".into(), whole(&x.selected), ExpectedTarget::Any);
                add("process".into(), whole(&x.process), ExpectedTarget::Any);
                if let Some(id) = &x.frame {
                    add("frame".into(), whole(id), ExpectedTarget::Frame);
                }
                for (prefix, list) in [
                    ("considered", &x.considered),
                    ("dissent", &x.dissent),
                    ("review", &x.review_when),
                ] {
                    for (i, id) in list.iter().enumerate() {
                        add(format!("{prefix}.{i:02}"), whole(id), ExpectedTarget::Any);
                    }
                }
            }
        };
        Ok(out)
    }
}
/// Bounded direct-reference diagnostics. No graph traversal, inference, or truth aggregation.
/// Unknown domains are valid whole-record targets but cannot expose named parts.
pub fn resolve_references(
    graph: &(impl GraphRead + ?Sized),
    schema: &Schema,
) -> Result<Vec<ReferenceDiagnostic>, SchemaError> {
    tracing::debug_span!("woof.schema_resolve").in_scope(|| {
        let references = match schema.references() {
            Ok(references) => references,
            Err(error) => {
                tracing::debug!(outcome = "rejected", references = 0usize);
                return Err(error);
            }
        };
        let diagnostics: Vec<_> = references
            .into_iter()
            .map(|reference| {
                let resolution = resolve(graph, &reference.anchor, reference.expected);
                ReferenceDiagnostic {
                    reference,
                    resolution,
                }
            })
            .collect();
        tracing::debug!(outcome = "ok", references = diagnostics.len());
        Ok(diagnostics)
    })
}
