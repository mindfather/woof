//! Schemas for source lineage, evaluation frames, and adoption decisions.
use super::{validate_names, Codec, Encoder, PartId, Reader, SchemaError};
use crate::limits::MAX_SCHEMA_ADOPTION_REFERENCES;
use crate::{Kind, RecordId};
use alloc::{format, vec::Vec};

/// Role attributed to a source in a lineage record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceRole {
  /// The output restates the source.
  ReportedFrom,
  /// The output was derived by transforming the source.
  TransformedFrom,
  /// The output was observed using the source.
  ObservedFrom,
}
impl SourceRole {
  fn token(self) -> &'static str {
    match self {
      Self::ReportedFrom => "reported_from",
      Self::TransformedFrom => "transformed_from",
      Self::ObservedFrom => "observed_from",
    }
  }
  fn parse(s: &str) -> Result<Self, SchemaError> {
    match s {
      "reported_from" => Ok(Self::ReportedFrom),
      "transformed_from" => Ok(Self::TransformedFrom),
      "observed_from" => Ok(Self::ObservedFrom),
      _ => Err(SchemaError::Invalid("source_role")),
    }
  }
}
/// Named use of a source record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceUse {
  /// Unique local name within the lineage.
  pub id: PartId,
  /// Exact ID of the source record.
  pub source: RecordId,
  /// Role assigned to the source.
  pub role: SourceRole,
}
/// Version one of an author's claimed sources for an output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineageV1 {
  /// Exact record whose sources are described.
  pub output: RecordId,
  /// Inputs in unique local ID order, from one through
  /// [`crate::limits::MAX_SCHEMA_SLOTS`]. A source may appear more than once.
  pub inputs: Vec<SourceUse>,
  /// Optional record describing the method used to produce the output.
  pub method: Option<RecordId>,
}
impl Codec for LineageV1 {
  const ID: &'static str = "woof:lineage/v1";
  const FAMILY: &'static str = "lineage";
  const KIND: Kind = Kind::Interpretation;
  fn write(&self, e: &mut Encoder) -> Result<(), SchemaError> {
    validate_names(self.inputs.iter().map(|x| &x.id), &[], 1)?;
    e.record("output.record", &self.output, "output")?;
    e.optional_record("method.record", self.method.as_ref(), "method")?;
    for input in &self.inputs {
      e.record(
        format!("input.{}.record", input.id.as_str()),
        &input.source,
        input.role.token(),
      )?;
      e.put(
        format!("input.{}.role", input.id.as_str()),
        input.role.token(),
      )?;
    }
    Ok(())
  }
  fn read(r: &mut Reader) -> Result<Self, SchemaError> {
    let output = r.record("output.record")?;
    let method = r.optional_record("method.record")?;
    let inputs = r
      .names("input")?
      .into_iter()
      .map(|id| {
        let source = r.record(&format!("input.{}.record", id.as_str()))?;
        let role =
          SourceRole::parse(&r.take(&format!("input.{}.role", id.as_str()))?)?;
        Ok(SourceUse { id, source, role })
      })
      .collect::<Result<_, SchemaError>>()?;
    Ok(Self {
      output,
      inputs,
      method,
    })
  }
}

/// Role of a definition within an evaluation frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameRole {
  /// Goal of the evaluation.
  Objective,
  /// Criterion used to assess a result.
  Criterion,
  /// Convention shared by the evaluators.
  Convention,
  /// Procedure used to conduct the evaluation.
  Procedure,
}
impl FrameRole {
  fn token(self) -> &'static str {
    match self {
      Self::Objective => "objective",
      Self::Criterion => "criterion",
      Self::Convention => "convention",
      Self::Procedure => "procedure",
    }
  }
  fn parse(s: &str) -> Result<Self, SchemaError> {
    match s {
      "objective" => Ok(Self::Objective),
      "criterion" => Ok(Self::Criterion),
      "convention" => Ok(Self::Convention),
      "procedure" => Ok(Self::Procedure),
      _ => Err(SchemaError::Invalid("frame_role")),
    }
  }
}
/// A named definition in an evaluation frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameEntry {
  /// Unique local name within the frame.
  pub id: PartId,
  /// Role assigned to this definition.
  pub role: FrameRole,
  /// Exact ID of the record defining the entry.
  pub definition: RecordId,
}
/// Version one of a fixed evaluation frame for a community.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvaluationFrameV1 {
  /// Exact record identifying the community.
  pub community: RecordId,
  /// Entries in unique local ID order, from one through
  /// [`crate::limits::MAX_SCHEMA_SLOTS`].
  pub entries: Vec<FrameEntry>,
}
impl Codec for EvaluationFrameV1 {
  const ID: &'static str = "woof:frame/v1";
  const FAMILY: &'static str = "frame";
  const KIND: Kind = Kind::Interpretation;
  fn write(&self, e: &mut Encoder) -> Result<(), SchemaError> {
    validate_names(self.entries.iter().map(|x| &x.id), &[], 1)?;
    e.record("community.record", &self.community, "community")?;
    for entry in &self.entries {
      e.put(
        format!("entry.{}.role", entry.id.as_str()),
        entry.role.token(),
      )?;
      e.record(
        format!("entry.{}.record", entry.id.as_str()),
        &entry.definition,
        entry.role.token(),
      )?;
    }
    Ok(())
  }
  fn read(r: &mut Reader) -> Result<Self, SchemaError> {
    let community = r.record("community.record")?;
    let entries = r
      .names("entry")?
      .into_iter()
      .map(|id| {
        let role =
          FrameRole::parse(&r.take(&format!("entry.{}.role", id.as_str()))?)?;
        let definition = r.record(&format!("entry.{}.record", id.as_str()))?;
        Ok(FrameEntry {
          id,
          role,
          definition,
        })
      })
      .collect::<Result<_, SchemaError>>()?;
    Ok(Self { community, entries })
  }
}

/// Version one of a decision to adopt an option.
///
/// The order and multiplicity of the references in each list are preserved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdoptionV1 {
  /// Exact record describing the selected option.
  pub selected: RecordId,
  /// Exact record describing the decision process.
  pub process: RecordId,
  /// Optional evaluation frame used to make the choice.
  pub frame: Option<RecordId>,
  /// Options considered, bounded by [`MAX_SCHEMA_ADOPTION_REFERENCES`].
  pub considered: Vec<RecordId>,
  /// Dissenting records, bounded by [`MAX_SCHEMA_ADOPTION_REFERENCES`].
  pub dissent: Vec<RecordId>,
  /// Conditions for review, bounded by [`MAX_SCHEMA_ADOPTION_REFERENCES`].
  pub review_when: Vec<RecordId>,
}
impl Codec for AdoptionV1 {
  const ID: &'static str = "woof:adoption/v1";
  const FAMILY: &'static str = "adoption";
  const KIND: Kind = Kind::Decision;
  fn write(&self, e: &mut Encoder) -> Result<(), SchemaError> {
    e.record("selected.record", &self.selected, "selected")?;
    e.record("process.record", &self.process, "process")?;
    e.optional_record("frame.record", self.frame.as_ref(), "frame")?;
    let max = MAX_SCHEMA_ADOPTION_REFERENCES;
    e.list("considered", &self.considered, max, "considered")?;
    e.list("dissent", &self.dissent, max, "dissent")?;
    e.list("review", &self.review_when, max, "review")?;
    Ok(())
  }
  fn read(r: &mut Reader) -> Result<Self, SchemaError> {
    let max = MAX_SCHEMA_ADOPTION_REFERENCES;
    Ok(Self {
      selected: r.record("selected.record")?,
      process: r.record("process.record")?,
      frame: r.optional_record("frame.record")?,
      considered: r.list("considered", max)?,
      dissent: r.list("dissent", max)?,
      review_when: r.list("review", max)?,
    })
  }
}
