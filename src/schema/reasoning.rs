use super::{validate_names, Codec, Encoder, Reader, SchemaError};
use crate::limits::{MAX_PART_ID_BYTES, MAX_SCHEMA_BASIS};
use crate::{ActorId, Kind, RecordId, SchemaId};
use alloc::{format, string::String, vec::Vec};

/// Stable local name within an exact record.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartId(String);
impl PartId {
  /// Construct a name from lowercase ASCII letters, digits, `_`, and `-`,
  /// starting with a letter.
  ///
  /// # Errors
  ///
  /// Returns [`SchemaError::Invalid`] for an empty or malformed name or a
  /// name longer than [`MAX_PART_ID_BYTES`].
  pub fn new(value: impl Into<String>) -> Result<Self, SchemaError> {
    let value = value.into();
    validate_part(&value)?;
    Ok(Self(value))
  }
  /// Borrow the original local name.
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

impl core::borrow::Borrow<str> for PartId {
  fn borrow(&self) -> &str {
    self.as_str()
  }
}

impl AsRef<str> for PartId {
  fn as_ref(&self) -> &str {
    self.as_str()
  }
}

impl core::str::FromStr for PartId {
  type Err = SchemaError;

  fn from_str(value: &str) -> Result<Self, Self::Err> {
    validate_part(value)?;
    Ok(Self(value.into()))
  }
}

impl TryFrom<String> for PartId {
  type Error = SchemaError;

  fn try_from(value: String) -> Result<Self, Self::Error> {
    Self::new(value)
  }
}

fn validate_part(value: &str) -> Result<(), SchemaError> {
  let bytes = value.as_bytes();
  if bytes.is_empty()
    || bytes.len() > MAX_PART_ID_BYTES
    || !bytes[0].is_ascii_lowercase()
    || !bytes.iter().all(|b| {
      b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-'
    })
  {
    return Err(SchemaError::Invalid("part_id"));
  }
  Ok(())
}
/// Reference to an exact record or a named part in that record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
  /// Exact record ID.
  pub record: RecordId,
  /// Local name, or `None` to reference the entire record.
  pub part: Option<PartId>,
}
/// Role a clause plays in a reasoning contribution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClauseRole {
  /// Claim offered in support of the conclusion.
  Premise,
  /// Condition that must hold for the inference to apply.
  Prerequisite,
  /// Condition that defeats the inference if established.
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
/// One named clause of an authored inference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
  /// Unique name within the reasoning record.
  pub id: PartId,
  /// Role assigned by the author.
  pub role: ClauseRole,
  /// Exact record or part referenced by this clause.
  pub claim: Anchor,
}
/// Version one of an authored inference and its supporting structure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReasoningV1 {
  /// Conclusion that the inference proposes.
  pub conclusion: Anchor,
  /// Record describing the inference method.
  pub method: RecordId,
  /// Named clauses sorted by unique ID, bounded by
  /// [`crate::limits::MAX_SCHEMA_SLOTS`].
  pub clauses: Vec<Clause>,
  /// Optional evaluation frame used for this inference.
  pub frame: Option<RecordId>,
}
impl Codec for ReasoningV1 {
  const ID: &'static str = "woof:reasoning/v1";
  const FAMILY: &'static str = "reasoning";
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
/// Answer asserted by an assessment author.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
  /// The author answers yes.
  Affirmed,
  /// The author answers no.
  Denied,
  /// The author could not determine an answer.
  Undetermined,
  /// The question falls outside the scope of the assessment.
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
/// What the assessment asks about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssessmentTarget {
  /// An exact record or part addressed by a custom question.
  Record(Anchor),
  /// Applicability of an inference or one of its clauses to a case.
  Application {
    /// Exact reasoning record ID.
    reasoning: RecordId,
    /// Case being evaluated.
    case: RecordId,
    /// Optional clause whose condition is being assessed.
    clause: Option<PartId>,
  },
  /// Independence of two records for a particular claim.
  Dependence {
    /// First record being compared.
    left: RecordId,
    /// Second record being compared.
    right: RecordId,
    /// Claim for which independence is assessed.
    for_claim: RecordId,
  },
  /// Capability of an actor to perform a task.
  Capability {
    /// Actor being assessed.
    actor: ActorId,
    /// Exact task record ID.
    task: RecordId,
  },
}
/// Registered question about whether a clause's condition holds for a case.
pub const CONDITION_HOLDS: &str = "woof:condition-holds/v1";
/// Registered question about whether reasoning applies to a case.
pub const RULE_APPLICABLE: &str = "woof:rule-applicable/v1";
/// Registered independence question for two records and a specific claim.
pub const INDEPENDENT_FOR: &str = "woof:independent-for/v1";
/// Registered question about an actor's capability for a specified task.
pub const CAPABLE_UNDER: &str = "woof:capable-under/v1";
/// Whether the assessment's question is built in or application-defined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionSemantics {
  /// A built-in question whose target matches its registered shape.
  Supported,
  /// An application-defined question stored by ID.
  Unsupported,
}
/// Version one of an attributed answer under a specified method and scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssessmentV1 {
  /// Registered or application-defined question ID.
  pub question: SchemaId,
  /// Exact subject of the question.
  pub target: AssessmentTarget,
  /// Answer attributed to the author.
  pub answer: Answer,
  /// Record describing how the assessment was made.
  pub method: RecordId,
  /// Optional evaluation frame used for the assessment.
  pub frame: Option<RecordId>,
  /// Ordered supporting references, bounded by [`MAX_SCHEMA_BASIS`].
  pub basis: Vec<RecordId>,
}
impl AssessmentV1 {
  /// Identify the semantics of the declared question.
  ///
  /// # Errors
  ///
  /// Returns [`SchemaError::Invalid`] if a registered question has an
  /// incompatible target.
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
      INDEPENDENT_FOR => {
        matches!(self.target, AssessmentTarget::Dependence { .. })
      }
      CAPABLE_UNDER => {
        matches!(self.target, AssessmentTarget::Capability { .. })
      }
      _ => return Ok(QuestionSemantics::Unsupported),
    };
    if matches {
      Ok(QuestionSemantics::Supported)
    } else {
      Err(SchemaError::Invalid("question_target"))
    }
  }
  /// Construct an assessment using the registered question for the target.
  ///
  /// # Errors
  ///
  /// Returns [`SchemaError::Invalid`] for a plain record anchor, which
  /// requires an application-defined question.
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
  const FAMILY: &'static str = "assessment";
  const KIND: Kind = Kind::Assessment;
  fn write(&self, e: &mut Encoder) -> Result<(), SchemaError> {
    self.question_semantics()?;
    e.put("question", self.question.as_str())?;
    e.put("answer", self.answer.token())?;
    e.record("method.record", &self.method, "method")?;
    e.optional_record("frame.record", self.frame.as_ref(), "frame")?;
    e.list("basis", &self.basis, MAX_SCHEMA_BASIS, "basis")?;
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
    let basis = r.list("basis", MAX_SCHEMA_BASIS)?;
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
/// Issue alleged by the objection's author.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjectionKind {
  /// A premise has not been established.
  PremiseNotEstablished,
  /// The inference does not follow from its support.
  InferenceUnsupported,
  /// The inference does not apply to the case.
  Inapplicable,
  /// The source attribution is disputed.
  Misattributed,
  /// Evidence weighs against the target.
  CounterEvidence,
  /// Application-defined issue identified by its schema.
  Other(SchemaId),
}
/// Version one of an objection against an exact record or part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectionV1 {
  /// Contested record or named part.
  pub target: Anchor,
  /// Issue raised by the objection.
  pub issue: ObjectionKind,
  /// Optional record or part offered in response.
  pub counter: Option<Anchor>,
  /// Ordered supporting references, bounded by [`MAX_SCHEMA_BASIS`].
  pub basis: Vec<RecordId>,
}
impl Codec for ObjectionV1 {
  const ID: &'static str = "woof:objection/v1";
  const FAMILY: &'static str = "objection";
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
    e.list("basis", &self.basis, MAX_SCHEMA_BASIS, "basis")?;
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
    let basis = r.list("basis", MAX_SCHEMA_BASIS)?;
    Ok(Self {
      target,
      issue,
      counter,
      basis,
    })
  }
}
