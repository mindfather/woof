//! Evidence origins, evaluation frames, and action choices remain attributed claims.
use super::{validate_names, Codec, Encoder, PartId, Reader, SchemaError};
use crate::{Kind, RecordId};
use alloc::{format, vec::Vec};

/// A claimed source relationship, not a certification of independent evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceRole {
    ReportedFrom,
    TransformedFrom,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceUse {
    pub id: PartId,
    pub source: RecordId,
    pub role: SourceRole,
}
/// Current source assertions; cycles and shared origins do not compute a verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineageV1 {
    pub output: RecordId,
    /// One to eight inputs, sorted by unique local ID. Repeated sources are allowed.
    pub inputs: Vec<SourceUse>,
    pub method: Option<RecordId>,
}
impl Codec for LineageV1 {
    const ID: &'static str = "woof:lineage/v1";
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
                let role = SourceRole::parse(&r.take(&format!("input.{}.role", id.as_str()))?)?;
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

/// Evaluation objectives, measurements/criteria, conventions and methods differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameRole {
    Objective,
    Criterion,
    Convention,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameEntry {
    pub id: PartId,
    pub role: FrameRole,
    pub definition: RecordId,
}
/// An explicitly versioned evaluative frame, never a mutable global default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvaluationFrameV1 {
    pub community: RecordId,
    /// One to eight entries, sorted by unique local ID.
    pub entries: Vec<FrameEntry>,
}
impl Codec for EvaluationFrameV1 {
    const ID: &'static str = "woof:frame/v1";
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
                let role = FrameRole::parse(&r.take(&format!("entry.{}.role", id.as_str()))?)?;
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

/// A choice for action, not authority to execute or an assertion of consensus/truth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdoptionV1 {
    pub selected: RecordId,
    pub process: RecordId,
    pub frame: Option<RecordId>,
    /// At most four records per list, with supplied order and multiplicity retained.
    pub considered: Vec<RecordId>,
    pub dissent: Vec<RecordId>,
    pub review_when: Vec<RecordId>,
}
impl Codec for AdoptionV1 {
    const ID: &'static str = "woof:adoption/v1";
    const KIND: Kind = Kind::Decision;
    fn write(&self, e: &mut Encoder) -> Result<(), SchemaError> {
        e.record("selected.record", &self.selected, "selected")?;
        e.record("process.record", &self.process, "process")?;
        e.optional_record("frame.record", self.frame.as_ref(), "frame")?;
        e.list("considered", &self.considered, 4, "considered")?;
        e.list("dissent", &self.dissent, 4, "dissent")?;
        e.list("review", &self.review_when, 4, "review")?;
        Ok(())
    }
    fn read(r: &mut Reader) -> Result<Self, SchemaError> {
        Ok(Self {
            selected: r.record("selected.record")?,
            process: r.record("process.record")?,
            frame: r.optional_record("frame.record")?,
            considered: r.list("considered", 4)?,
            dissent: r.list("dissent", 4)?,
            review_when: r.list("review", 4)?,
        })
    }
}
