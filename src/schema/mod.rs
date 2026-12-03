//! Bounded codecs for typed contributions on top of the opaque graph.
mod provenance;
mod reasoning;
mod resolve;
use crate::limits::{
  MAX_FIELDS, MAX_FIELD_BYTES, MAX_FIELD_KEY_BYTES, MAX_FIELD_VALUE_BYTES,
  MAX_LINKS, MAX_SCHEMA_SLOTS,
};
use crate::{
  ContributionDraft, ContributionRead, Fields, Kind, Link, RecordId, Relation,
  SchemaId,
};
use alloc::{
  collections::BTreeSet,
  format,
  string::{String, ToString},
  vec::Vec,
};
use core::{error, fmt};

pub use provenance::{
  AdoptionV1, EvaluationFrameV1, FrameEntry, FrameRole, LineageV1, SourceRole,
  SourceUse,
};
pub use reasoning::{
  Anchor, Answer, AssessmentTarget, AssessmentV1, Clause, ClauseRole,
  ObjectionKind, ObjectionV1, PartId, QuestionSemantics, ReasoningV1,
  CAPABLE_UNDER, CONDITION_HOLDS, INDEPENDENT_FOR, RULE_APPLICABLE,
};
pub use resolve::{
  resolve_anchor, resolve_references, ExpectedTarget, ReferenceDiagnostic,
  ReferenceRequirement, Resolution,
};

/// A rejected typed schema encode, decode, or contribution.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SchemaError {
  /// The schema ID is outside the built-in registry.
  UnknownSchema,
  /// A schema-specific field or value is invalid; the token is in `snake_case`.
  Invalid(&'static str),
  /// The contribution's kind disagrees with the built-in schema.
  WrongKind,
  /// The fields or links differ from their canonical representation.
  Noncanonical,
  /// Graph or field validation rejected the data.
  Kernel(crate::Error),
}
impl From<crate::Error> for SchemaError {
  fn from(e: crate::Error) -> Self {
    Self::Kernel(e)
  }
}
impl fmt::Display for SchemaError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::UnknownSchema => f.write_str("unrecognized schema identifier"),
      Self::Invalid(reason) => {
        write!(f, "invalid schema field or value: {reason}")
      }
      Self::WrongKind => f.write_str("contribution kind does not match schema"),
      Self::Noncanonical => f.write_str(
        "contribution fields or links are not in canonical schema order",
      ),
      Self::Kernel(err) => write!(f, "kernel rejected contribution: {err}"),
    }
  }
}
impl error::Error for SchemaError {
  fn source(&self) -> Option<&(dyn error::Error + 'static)> {
    match self {
      Self::Kernel(err) => Some(err),
      _ => None,
    }
  }
}

/// Validated kind, payload, and links for a built-in schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedSchema {
  /// Identifier of the encoded schema version.
  pub schema: SchemaId,
  /// Contribution kind required by the schema.
  pub kind: Kind,
  /// Canonical string fields.
  pub payload: Fields,
  /// Canonical links in role and target order.
  pub links: Vec<Link>,
}
/// An instance of one of the built-in contribution schemas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Schema {
  /// An authored inference.
  Reasoning(ReasoningV1),
  /// An attributed answer under a specified method and scope.
  Assessment(AssessmentV1),
  /// An objection to a record or named part.
  Objection(ObjectionV1),
  /// A claim about the sources of an output.
  Lineage(LineageV1),
  /// A community's evaluation frame.
  Frame(EvaluationFrameV1),
  /// A decision to adopt an option.
  Adoption(AdoptionV1),
}
impl Schema {
  /// Validate and encode the schema as canonical contribution data.
  ///
  /// # Errors
  ///
  /// Rejects invalid field values, references, slot order, or size limits.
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
  /// Encode the schema and replace the draft's kind, schema ID, payload and
  /// links, preserving the rest of the draft.
  ///
  /// # Errors
  ///
  /// Returns the same structural errors as [`Self::encode`].
  pub fn apply_to(
    &self,
    mut draft: ContributionDraft,
  ) -> Result<ContributionDraft, SchemaError> {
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
  const FAMILY: &'static str;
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
      relation: Relation::Custom(SchemaId::new(format!(
        "woof:{}/{role}/v1",
        self.family
      ))?),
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
pub(crate) fn encode<T: Codec>(
  value: &T,
) -> Result<EncodedSchema, SchemaError> {
  let mut e = Encoder::new(T::FAMILY);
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
    self
      .fields
      .remove(key)
      .ok_or(SchemaError::Invalid("missing_field"))
  }
  pub(crate) fn optional(&mut self, key: &str) -> Option<String> {
    self.fields.remove(key)
  }
  pub(crate) fn record(&mut self, key: &str) -> Result<RecordId, SchemaError> {
    Ok(RecordId::new(self.take(key)?)?)
  }
  pub(crate) fn optional_record(
    &mut self,
    key: &str,
  ) -> Result<Option<RecordId>, SchemaError> {
    self
      .optional(key)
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
  pub(crate) fn optional_anchor(
    &mut self,
    prefix: &str,
  ) -> Result<Option<Anchor>, SchemaError> {
    if self.fields.contains_key(&format!("{prefix}.record")) {
      Ok(Some(self.anchor(prefix)?))
    } else {
      Ok(None)
    }
  }
  pub(crate) fn list(
    &mut self,
    prefix: &str,
    max: usize,
  ) -> Result<Vec<RecordId>, SchemaError> {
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
    if names.len() > MAX_SCHEMA_SLOTS {
      return Err(SchemaError::Invalid("slot_limit"));
    }
    Ok(names.into_iter().collect())
  }
}

/// Decode built-in schemas from a contribution projection.
///
/// The decoder inspects at most [`MAX_FIELDS`] plus one payload fields and
/// [`MAX_LINKS`] plus one links. The surrounding context is passed through
/// the graph's independent validation when submitted.
///
/// # Errors
///
/// Returns [`SchemaError::UnknownSchema`] for an unregistered ID. Rejects
/// invalid or oversized fields, a mismatched kind, or noncanonical data.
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
  let read: fn(&mut Reader) -> Result<Schema, SchemaError> = match v.schema {
    ReasoningV1::ID => |r| ReasoningV1::read(r).map(Schema::Reasoning),
    AssessmentV1::ID => |r| AssessmentV1::read(r).map(Schema::Assessment),
    ObjectionV1::ID => |r| ObjectionV1::read(r).map(Schema::Objection),
    LineageV1::ID => |r| LineageV1::read(r).map(Schema::Lineage),
    EvaluationFrameV1::ID => |r| EvaluationFrameV1::read(r).map(Schema::Frame),
    AdoptionV1::ID => |r| AdoptionV1::read(r).map(Schema::Adoption),
    _ => return Err(SchemaError::UnknownSchema),
  };
  let mut fields = Fields::new();
  let mut previous: Option<&str> = None;
  let mut total = 0usize;
  for (index, (key, value)) in reader.payload_fields().enumerate() {
    if index >= MAX_FIELDS {
      return Err(SchemaError::Invalid("field_limit"));
    }
    if key.len() > MAX_FIELD_KEY_BYTES || value.len() > MAX_FIELD_VALUE_BYTES {
      return Err(SchemaError::Invalid("field_size"));
    }
    if previous.is_some_and(|p| p >= key) {
      return Err(SchemaError::Noncanonical);
    }
    total += key.len() + value.len();
    if total > MAX_FIELD_BYTES {
      return Err(SchemaError::Invalid("field_bytes"));
    }
    previous = Some(key);
    fields.insert(key.to_string(), value.to_string());
  }
  crate::model::fields(&fields)?;
  let original = fields.clone();
  let mut r = Reader { fields };
  let body = read(&mut r)?;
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
    if count >= MAX_LINKS {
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
    self
      .0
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
/// Validate built-in schemas before insertion. Application schemas pass
/// through as opaque data subject to the graph's structural checks.
///
/// # Errors
///
/// Returns a schema error for an invalid built-in contribution or a wrapped
/// graph error when insertion fails.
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
    if count >= MAX_SCHEMA_SLOTS
      || reserved.contains(&name.as_str())
      || previous.is_some_and(|p| p >= name)
    {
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
