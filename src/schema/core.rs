use super::*;
use crate::ActorId;

/// Stable local name within an exact record; never a text offset or latest-version pointer.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartId(String);
impl PartId {
    pub fn new(value: impl Into<String>) -> Result<Self, SchemaError> {
        let value = value.into();
        let bytes = value.as_bytes();
        if bytes.is_empty()
            || bytes.len() > 32
            || !bytes[0].is_ascii_lowercase()
            || !bytes
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
        {
            return Err(SchemaError::Invalid("part_id"));
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub record: RecordId,
    pub part: Option<PartId>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClauseRole {
    Premise,
    Prerequisite,
    Defeater,
}
impl ClauseRole {
    fn token(self) -> &'static str {
        match self {
            Self::Premise => "premise",
            Self::Prerequisite => "prerequisite",
            Self::Defeater => "defeater",
        }
    }
    fn parse(s: &str) -> Result<Self, SchemaError> {
        match s {
            "premise" => Ok(Self::Premise),
            "prerequisite" => Ok(Self::Prerequisite),
            "defeater" => Ok(Self::Defeater),
            _ => Err(SchemaError::Invalid("clause_role")),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    pub id: PartId,
    pub role: ClauseRole,
    pub claim: Anchor,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReasoningV1 {
    pub conclusion: Anchor,
    pub method: RecordId,
    pub clauses: Vec<Clause>,
    pub frame: Option<RecordId>,
}
impl Codec for ReasoningV1 {
    const ID: &'static str = "woof:reasoning/v1";
    const KIND: Kind = Kind::Interpretation;
    fn write(&self, e: &mut Encoder) -> Result<(), SchemaError> {
        validate_names(
            self.clauses.iter().map(|c| &c.id),
            &["conclusion", "method"],
            0,
        )?;
        e.anchor("conclusion", &self.conclusion, "conclusion")?;
        e.record("method.record", &self.method, "method")?;
        e.optional_record("frame.record", self.frame.as_ref(), "frame")?;
        for c in &self.clauses {
            let prefix = format!("slot.{}", c.id.as_str());
            e.put(format!("{prefix}.role"), c.role.token())?;
            e.anchor(&prefix, &c.claim, c.role.token())?;
        }
        Ok(())
    }
    fn read(r: &mut Reader) -> Result<Self, SchemaError> {
        let conclusion = r.anchor("conclusion")?;
        let method = r.record("method.record")?;
        let frame = r.optional_record("frame.record")?;
        let mut clauses = Vec::new();
        for id in r.names("slot")? {
            let prefix = format!("slot.{}", id.as_str());
            let role = ClauseRole::parse(&r.take(&format!("{prefix}.role"))?)?;
            let claim = r.anchor(&prefix)?;
            clauses.push(Clause { id, role, claim });
        }
        Ok(Self {
            conclusion,
            method,
            frame,
            clauses,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Affirmed,
    Denied,
    Undetermined,
    OutsideScope,
}
impl Answer {
    fn token(self) -> &'static str {
        match self {
            Self::Affirmed => "affirmed",
            Self::Denied => "denied",
            Self::Undetermined => "undetermined",
            Self::OutsideScope => "outside_scope",
        }
    }
    fn parse(s: &str) -> Result<Self, SchemaError> {
        match s {
            "affirmed" => Ok(Self::Affirmed),
            "denied" => Ok(Self::Denied),
            "undetermined" => Ok(Self::Undetermined),
            "outside_scope" => Ok(Self::OutsideScope),
            _ => Err(SchemaError::Invalid("answer")),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssessmentTarget {
    Record(Anchor),
    Application {
        reasoning: RecordId,
        case: RecordId,
        clause: Option<PartId>,
    },
    Dependence {
        left: RecordId,
        right: RecordId,
        for_claim: RecordId,
    },
    Capability {
        actor: ActorId,
        task: RecordId,
    },
}
pub const CONDITION_HOLDS: &str = "woof:condition-holds/v1";
pub const RULE_APPLICABLE: &str = "woof:rule-applicable/v1";
pub const INDEPENDENT_FOR: &str = "woof:independent-for/v1";
pub const CAPABLE_UNDER: &str = "woof:capable-under/v1";
/// Supported distinguishes known question semantics from merely well-formed opaque questions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionSemantics {
    Supported,
    Unsupported,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssessmentV1 {
    pub question: SchemaId,
    pub target: AssessmentTarget,
    pub answer: Answer,
    pub method: RecordId,
    pub frame: Option<RecordId>,
    pub basis: Vec<RecordId>,
}
impl AssessmentV1 {
    pub fn question_semantics(&self) -> Result<QuestionSemantics, SchemaError> {
        let matches = match self.question.as_str() {
            CONDITION_HOLDS => matches!(
                self.target,
                AssessmentTarget::Application {
                    clause: Some(_),
                    ..
                }
            ),
            RULE_APPLICABLE => matches!(
                self.target,
                AssessmentTarget::Application { clause: None, .. }
            ),
            INDEPENDENT_FOR => matches!(self.target, AssessmentTarget::Dependence { .. }),
            CAPABLE_UNDER => matches!(self.target, AssessmentTarget::Capability { .. }),
            _ => return Ok(QuestionSemantics::Unsupported),
        };
        if matches {
            Ok(QuestionSemantics::Supported)
        } else {
            Err(SchemaError::Invalid("question_target"))
        }
    }
    /// Choose the registered question for a supported target, preserving answer and scope.
    pub fn new(
        target: AssessmentTarget,
        answer: Answer,
        method: RecordId,
    ) -> Result<Self, SchemaError> {
        let q = match &target {
            AssessmentTarget::Application {
                clause: Some(_), ..
            } => CONDITION_HOLDS,
            AssessmentTarget::Application { clause: None, .. } => RULE_APPLICABLE,
            AssessmentTarget::Dependence { .. } => INDEPENDENT_FOR,
            AssessmentTarget::Capability { .. } => CAPABLE_UNDER,
            AssessmentTarget::Record(_) => {
                return Err(SchemaError::Invalid("unregistered_question"))
            }
        };
        Ok(Self {
            question: SchemaId::new(q)?,
            target,
            answer,
            method,
            frame: None,
            basis: Vec::new(),
        })
    }
}
impl Codec for AssessmentV1 {
    const ID: &'static str = "woof:assessment/v1";
    const KIND: Kind = Kind::Assessment;
    fn write(&self, e: &mut Encoder) -> Result<(), SchemaError> {
        self.question_semantics()?;
        e.put("question", self.question.as_str())?;
        e.put("answer", self.answer.token())?;
        e.record("method.record", &self.method, "method")?;
        e.optional_record("frame.record", self.frame.as_ref(), "frame")?;
        e.list("basis", &self.basis, 8, "basis")?;
        match &self.target {
            AssessmentTarget::Record(a) => {
                e.put("target.kind", "record")?;
                e.anchor("target", a, "target")?;
            }
            AssessmentTarget::Application {
                reasoning,
                case,
                clause,
            } => {
                e.put("target.kind", "application")?;
                e.record("target.reasoning", reasoning, "reasoning")?;
                e.record("target.case", case, "case")?;
                if let Some(p) = clause {
                    e.put("target.clause", p.as_str())?;
                }
            }
            AssessmentTarget::Dependence {
                left,
                right,
                for_claim,
            } => {
                e.put("target.kind", "dependence")?;
                e.record("target.left", left, "left")?;
                e.record("target.right", right, "right")?;
                e.record("target.for_claim", for_claim, "for_claim")?;
            }
            AssessmentTarget::Capability { actor, task } => {
                e.put("target.kind", "capability")?;
                e.put("target.actor", actor.as_str())?;
                e.record("target.task", task, "task")?;
            }
        }
        Ok(())
    }
    fn read(r: &mut Reader) -> Result<Self, SchemaError> {
        let question = SchemaId::new(r.take("question")?)?;
        let answer = Answer::parse(&r.take("answer")?)?;
        let method = r.record("method.record")?;
        let frame = r.optional_record("frame.record")?;
        let basis = r.list("basis", 8)?;
        let target = match r.take("target.kind")?.as_str() {
            "record" => AssessmentTarget::Record(r.anchor("target")?),
            "application" => AssessmentTarget::Application {
                reasoning: r.record("target.reasoning")?,
                case: r.record("target.case")?,
                clause: r.optional("target.clause").map(PartId::new).transpose()?,
            },
            "dependence" => AssessmentTarget::Dependence {
                left: r.record("target.left")?,
                right: r.record("target.right")?,
                for_claim: r.record("target.for_claim")?,
            },
            "capability" => AssessmentTarget::Capability {
                actor: ActorId::new(r.take("target.actor")?)?,
                task: r.record("target.task")?,
            },
            _ => return Err(SchemaError::Invalid("target_kind")),
        };
        Ok(Self {
            question,
            target,
            answer,
            method,
            frame,
            basis,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectionKind {
    PremiseNotEstablished,
    InferenceUnsupported,
    Inapplicable,
    Misattributed,
    CounterEvidence,
    Other(SchemaId),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectionV1 {
    pub target: Anchor,
    pub issue: ObjectionKind,
    pub counter: Option<Anchor>,
    pub basis: Vec<RecordId>,
}
impl Codec for ObjectionV1 {
    const ID: &'static str = "woof:objection/v1";
    const KIND: Kind = Kind::Assessment;
    fn write(&self, e: &mut Encoder) -> Result<(), SchemaError> {
        e.anchor("target", &self.target, "target")?;
        let token = match &self.issue {
            ObjectionKind::PremiseNotEstablished => "premise_not_established",
            ObjectionKind::InferenceUnsupported => "inference_unsupported",
            ObjectionKind::Inapplicable => "inapplicable",
            ObjectionKind::Misattributed => "misattributed",
            ObjectionKind::CounterEvidence => "counter_evidence",
            ObjectionKind::Other(id) => {
                e.put("issue.schema", id.as_str())?;
                "other"
            }
        };
        e.put("issue.kind", token)?;
        if let Some(a) = &self.counter {
            e.anchor("counter", a, "counter")?;
        }
        e.list("basis", &self.basis, 8, "basis")?;
        Ok(())
    }
    fn read(r: &mut Reader) -> Result<Self, SchemaError> {
        let target = r.anchor("target")?;
        let issue = match r.take("issue.kind")?.as_str() {
            "premise_not_established" => ObjectionKind::PremiseNotEstablished,
            "inference_unsupported" => ObjectionKind::InferenceUnsupported,
            "inapplicable" => ObjectionKind::Inapplicable,
            "misattributed" => ObjectionKind::Misattributed,
            "counter_evidence" => ObjectionKind::CounterEvidence,
            "other" => ObjectionKind::Other(SchemaId::new(r.take("issue.schema")?)?),
            _ => return Err(SchemaError::Invalid("objection_kind")),
        };
        let counter = r.optional_anchor("counter")?;
        let basis = r.list("basis", 8)?;
        Ok(Self {
            target,
            issue,
            counter,
            basis,
        })
    }
}
