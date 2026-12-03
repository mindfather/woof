//! Bounded typed epistemic schemas over the opaque contribution graph.
//! These codecs validate representation, never the truth of an assessment.
mod core;
mod extended;
mod resolve;
use crate::{
    ContributionDraft, ContributionRead, Fields, Kind, Link, RecordId, Relation, SchemaId,
};
use alloc::{
    collections::BTreeSet,
    format,
    string::{String, ToString},
    vec::Vec,
};
pub use core::*;
pub use extended::*;
pub use resolve::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SchemaError {
    UnknownSchema,
    Invalid(&'static str),
    WrongKind,
    Noncanonical,
    Kernel(crate::Error),
}
impl From<crate::Error> for SchemaError {
    fn from(e: crate::Error) -> Self {
        Self::Kernel(e)
    }
}
impl ::core::fmt::Display for SchemaError {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        match self {
            Self::UnknownSchema => f.write_str("unrecognized schema identifier"),
            Self::Invalid(reason) => write!(f, "invalid schema field or value: {reason}"),
            Self::WrongKind => f.write_str("contribution kind does not match schema"),
            Self::Noncanonical => {
                f.write_str("contribution fields or links are not in canonical schema order")
            }
            Self::Kernel(err) => write!(f, "kernel rejected contribution: {err}"),
        }
    }
}
impl ::core::error::Error for SchemaError {
    fn source(&self) -> Option<&(dyn ::core::error::Error + 'static)> {
        match self {
            Self::Kernel(err) => Some(err),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedSchema {
    pub schema: SchemaId,
    pub kind: Kind,
    pub payload: Fields,
    pub links: Vec<Link>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Schema {
    Reasoning(ReasoningV1),
    Assessment(AssessmentV1),
    Objection(ObjectionV1),
    Lineage(LineageV1),
    Frame(EvaluationFrameV1),
    Adoption(AdoptionV1),
}
impl Schema {
    pub fn encode(&self) -> Result<EncodedSchema, SchemaError> {
        tracing::debug_span!("woof.schema_encode").in_scope(|| {
            let result = match self {
                Self::Reasoning(x) => encode(x),
                Self::Assessment(x) => encode(x),
                Self::Objection(x) => encode(x),
                Self::Lineage(x) => encode(x),
                Self::Frame(x) => encode(x),
                Self::Adoption(x) => encode(x),
            };
            tracing::debug!(outcome = if result.is_ok() { "ok" } else { "rejected" });
            result
        })
    }
    /// Validates structure and replaces the draft's kind/schema/payload/links.
    /// Other envelope fields and authorship remain the caller/Graph responsibility.
    pub fn apply_to(&self, mut draft: ContributionDraft) -> Result<ContributionDraft, SchemaError> {
        let e = self.encode()?;
        draft.kind = e.kind;
        draft.schema = e.schema;
        draft.payload = e.payload;
        draft.links = e.links;
        Ok(draft)
    }
}

pub(crate) trait Codec: Sized {
    const ID: &'static str;
    const KIND: Kind;
    fn write(&self, e: &mut Encoder) -> Result<(), SchemaError>;
    fn read(r: &mut Reader) -> Result<Self, SchemaError>;
}
pub(crate) struct Encoder {
    fields: Fields,
    links: Vec<Link>,
    family: &'static str,
}
impl Encoder {
    fn new(family: &'static str) -> Self {
        Self {
            fields: Fields::new(),
            links: Vec::new(),
            family,
        }
    }
    pub(crate) fn put(
        &mut self,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<(), SchemaError> {
        if self.fields.insert(key.into(), value.into()).is_some() {
            return Err(SchemaError::Invalid("duplicate_field"));
        }
        Ok(())
    }
    pub(crate) fn record(
        &mut self,
        key: impl Into<String>,
        id: &RecordId,
        role: &str,
    ) -> Result<(), SchemaError> {
        self.put(key, id.as_str())?;
        self.links.push(Link {
            relation: Relation::Custom(SchemaId::new(format!("woof:{}/{role}/v1", self.family))?),
            target: id.clone(),
        });
        Ok(())
    }
    pub(crate) fn optional_record(
        &mut self,
        key: &str,
        id: Option<&RecordId>,
        role: &str,
    ) -> Result<(), SchemaError> {
        if let Some(id) = id {
            self.record(key, id, role)?;
        }
        Ok(())
    }
    pub(crate) fn anchor(
        &mut self,
        prefix: &str,
        a: &Anchor,
        role: &str,
    ) -> Result<(), SchemaError> {
        self.record(format!("{prefix}.record"), &a.record, role)?;
        if let Some(p) = &a.part {
            self.put(format!("{prefix}.part"), p.as_str())?;
        }
        Ok(())
    }
    pub(crate) fn list(
        &mut self,
        prefix: &str,
        ids: &[RecordId],
        max: usize,
        role: &str,
    ) -> Result<(), SchemaError> {
        if ids.len() > max {
            return Err(SchemaError::Invalid("list_limit"));
        }
        for (i, id) in ids.iter().enumerate() {
            self.record(format!("{prefix}.{i:02}"), id, role)?;
        }
        Ok(())
    }
}
pub(crate) fn encode<T: Codec>(value: &T) -> Result<EncodedSchema, SchemaError> {
    let family = T::ID
        .strip_prefix("woof:")
        .unwrap()
        .strip_suffix("/v1")
        .unwrap();
    let mut e = Encoder::new(family);
    value.write(&mut e)?;
    crate::model::fields(&e.fields)?;
    e.links.sort_by(|a, b| link_key(a).cmp(&link_key(b)));
    Ok(EncodedSchema {
        schema: SchemaId::new(T::ID)?,
        kind: T::KIND,
        payload: e.fields,
        links: e.links,
    })
}
fn link_key(link: &Link) -> (&str, &str) {
    match &link.relation {
        Relation::Custom(id) => (id.as_str(), link.target.as_str()),
        _ => ("", link.target.as_str()),
    }
}

pub(crate) struct Reader {
    fields: Fields,
}
impl Reader {
    pub(crate) fn take(&mut self, key: &str) -> Result<String, SchemaError> {
        self.fields
            .remove(key)
            .ok_or(SchemaError::Invalid("missing_field"))
    }
    pub(crate) fn optional(&mut self, key: &str) -> Option<String> {
        self.fields.remove(key)
    }
    pub(crate) fn record(&mut self, key: &str) -> Result<RecordId, SchemaError> {
        Ok(RecordId::new(self.take(key)?)?)
    }
    pub(crate) fn optional_record(&mut self, key: &str) -> Result<Option<RecordId>, SchemaError> {
        self.optional(key)
            .map(RecordId::new)
            .transpose()
            .map_err(Into::into)
    }
    pub(crate) fn anchor(&mut self, prefix: &str) -> Result<Anchor, SchemaError> {
        Ok(Anchor {
            record: self.record(&format!("{prefix}.record"))?,
            part: self
                .optional(&format!("{prefix}.part"))
                .map(PartId::new)
                .transpose()?,
        })
    }
    pub(crate) fn optional_anchor(&mut self, prefix: &str) -> Result<Option<Anchor>, SchemaError> {
        if self.fields.contains_key(&format!("{prefix}.record")) {
            Ok(Some(self.anchor(prefix)?))
        } else {
            Ok(None)
        }
    }
    pub(crate) fn list(&mut self, prefix: &str, max: usize) -> Result<Vec<RecordId>, SchemaError> {
        let mut out = Vec::new();
        for i in 0..max {
            let key = format!("{prefix}.{i:02}");
            match self.optional_record(&key)? {
                Some(id) => out.push(id),
                None => break,
            }
        }
        Ok(out)
    }
    pub(crate) fn names(&self, prefix: &str) -> Result<Vec<PartId>, SchemaError> {
        let mut names = BTreeSet::new();
        let prefix = format!("{prefix}.");
        for key in self.fields.keys() {
            if let Some(rest) = key.strip_prefix(&prefix) {
                let (name, _) = rest
                    .split_once('.')
                    .ok_or(SchemaError::Invalid("slot_key"))?;
                names.insert(PartId::new(name)?);
            }
        }
        if names.len() > 8 {
            return Err(SchemaError::Invalid("slot_limit"));
        }
        Ok(names.into_iter().collect())
    }
}

/// Bounded owned decoding from any read representation. Unknown schemas remain opaque.
/// The decoder reads at most 33 fields / 129 links, and validates their order and bounds.
/// It does not authenticate a custom reader or validate the surrounding context.
pub fn decode(reader: &impl ContributionRead) -> Result<Schema, SchemaError> {
    tracing::debug_span!("woof.schema_decode").in_scope(|| {
        let result = decode_inner(reader);
        let outcome = match &result {
            Ok(_) => "ok",
            Err(SchemaError::UnknownSchema) => "unsupported",
            Err(_) => "rejected",
        };
        tracing::debug!(outcome);
        result
    })
}
fn decode_inner(reader: &impl ContributionRead) -> Result<Schema, SchemaError> {
    let v = reader.contribution_view();
    if ![
        ReasoningV1::ID,
        AssessmentV1::ID,
        ObjectionV1::ID,
        LineageV1::ID,
        EvaluationFrameV1::ID,
        AdoptionV1::ID,
    ]
    .contains(&v.schema)
    {
        return Err(SchemaError::UnknownSchema);
    }
    let mut fields = Fields::new();
    let mut previous: Option<&str> = None;
    let mut total = 0usize;
    for (index, (key, value)) in reader.payload_fields().enumerate() {
        if index >= 32 {
            return Err(SchemaError::Invalid("field_limit"));
        }
        if key.len() > 128 || value.len() > 4096 {
            return Err(SchemaError::Invalid("field_size"));
        }
        if previous.is_some_and(|p| p >= key) {
            return Err(SchemaError::Noncanonical);
        }
        total += key.len() + value.len();
        if total > 32768 {
            return Err(SchemaError::Invalid("field_bytes"));
        }
        previous = Some(key);
        fields.insert(key.to_string(), value.to_string());
    }
    crate::model::fields(&fields)?;
    let original = fields.clone();
    let mut r = Reader { fields };
    let body = match v.schema {
        ReasoningV1::ID => Schema::Reasoning(ReasoningV1::read(&mut r)?),
        AssessmentV1::ID => Schema::Assessment(AssessmentV1::read(&mut r)?),
        ObjectionV1::ID => Schema::Objection(ObjectionV1::read(&mut r)?),
        LineageV1::ID => Schema::Lineage(LineageV1::read(&mut r)?),
        EvaluationFrameV1::ID => Schema::Frame(EvaluationFrameV1::read(&mut r)?),
        AdoptionV1::ID => Schema::Adoption(AdoptionV1::read(&mut r)?),
        _ => unreachable!(),
    };
    if !r.fields.is_empty() {
        return Err(SchemaError::Invalid("unknown_field"));
    }
    let encoded = body.encode()?;
    if v.kind != encoded.kind {
        return Err(SchemaError::WrongKind);
    }
    if original != encoded.payload {
        return Err(SchemaError::Noncanonical);
    }
    let mut count = 0;
    for link in reader.links() {
        if count >= 128 {
            return Err(SchemaError::Invalid("link_limit"));
        }
        let Some(expected) = encoded.links.get(count) else {
            return Err(SchemaError::Noncanonical);
        };
        if link.target != expected.target.as_str()
            || link.relation != crate::RelationView::from(&expected.relation)
        {
            return Err(SchemaError::Noncanonical);
        }
        count += 1;
    }
    if count != encoded.links.len() {
        return Err(SchemaError::Noncanonical);
    }
    Ok(body)
}

struct DraftRead<'a>(&'a ContributionDraft);
impl ContributionRead for DraftRead<'_> {
    fn contribution_view(&self) -> crate::ContributionView<'_> {
        let d = self.0;
        crate::ContributionView {
            id: d.id.as_str(),
            author: "schema:unchecked",
            subject: d.subject.as_str(),
            kind: d.kind,
            schema: d.schema.as_str(),
            context_id: d.context.id.as_str(),
            rationale: &d.rationale,
            discussion: d.discussion.as_ref().map(|x| crate::DiscussionView {
                system: &x.system,
                reference: &x.reference,
            }),
        }
    }
    fn context_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .context
            .conditions
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
    }
    fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.payload.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
    fn links(&self) -> impl Iterator<Item = crate::LinkView<'_>> {
        self.0.links.iter().map(|l| crate::LinkView {
            relation: crate::RelationView::from(&l.relation),
            target: l.target.as_str(),
        })
    }
}
/// Validate recognized schemas before Graph insertion; unknown application schemas
/// remain opaque. Reference resolution is separate and never a truth judgment.
pub fn contribute_checked<S: crate::GraphStore>(
    graph: &mut crate::Graph<S>,
    principal: &impl crate::AuthenticatedPrincipal,
    draft: ContributionDraft,
) -> Result<crate::Inserted, SchemaError> {
    match decode(&DraftRead(&draft)) {
        Ok(_) | Err(SchemaError::UnknownSchema) => {}
        Err(e) => return Err(e),
    }
    Ok(graph.contribute(principal, draft)?)
}

pub(crate) fn validate_names<'a>(
    names: impl Iterator<Item = &'a PartId>,
    reserved: &[&str],
    minimum: usize,
) -> Result<(), SchemaError> {
    let mut previous: Option<&PartId> = None;
    let mut count = 0;
    for name in names {
        if count >= 8 || reserved.contains(&name.as_str()) || previous.is_some_and(|p| p >= name) {
            return Err(SchemaError::Invalid("slot_order_or_name"));
        }
        previous = Some(name);
        count += 1;
    }
    if count < minimum {
        return Err(SchemaError::Invalid("slot_minimum"));
    }
    Ok(())
}
