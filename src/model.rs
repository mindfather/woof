use crate::limits::{
  MAX_FIELDS, MAX_FIELD_BYTES, MAX_FIELD_KEY_BYTES, MAX_FIELD_VALUE_BYTES,
  MAX_ID_BYTES, MAX_LINKS, MAX_PAGE, MAX_TRAVERSAL_DEPTH, MAX_TRAVERSAL_NODES,
};
use alloc::{collections::BTreeMap, string::String, vec, vec::Vec};
use core::fmt;

/// A rejected graph or conversation operation.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
  /// A field violates its structural bounds; the token is in `snake_case`.
  InvalidField(&'static str),
  /// A contribution exceeds [`MAX_LINKS`].
  TooManyLinks,
  /// The identifier already names state that differs from the command.
  IdConflict,
  /// The required record or message does not exist.
  MissingTarget,
  /// The target exists but has the wrong record variant.
  WrongTargetType,
  /// The actor lacks permission to change the target.
  UnauthorizedChange,
  /// The replacement is the target itself or has a different subject.
  InvalidReplacement,
  /// A supersession would introduce a cycle.
  SupersessionCycle,
  /// The requested traversal or page limit is outside the supported range.
  InvalidLimit,
  /// The supplied store already contains data.
  StoreNotEmpty,
  /// The expected message revision differs from its current revision.
  RevisionConflict,
  /// The message revision cannot be incremented.
  RevisionExhausted,
  /// The message has already had its body removed.
  MessageRemoved,
}
impl fmt::Display for Error {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::InvalidField(field) => {
        write!(f, "invalid or out-of-bounds field: {field}")
      }
      Self::TooManyLinks => {
        write!(f, "contribution exceeds the {MAX_LINKS}-link limit")
      }
      Self::IdConflict => {
        f.write_str("record identifier already exists with different content")
      }
      Self::MissingTarget => {
        f.write_str("referenced target record or message was not found")
      }
      Self::WrongTargetType => {
        f.write_str("target record has an incompatible kind")
      }
      Self::UnauthorizedChange => {
        f.write_str("authenticated principal is not authorized for this change")
      }
      Self::InvalidReplacement => f.write_str(
        "replacement must differ from target and share its author and subject",
      ),
      Self::SupersessionCycle => {
        f.write_str("supersession would introduce a cycle")
      }
      Self::InvalidLimit => write!(
        f,
        "limit out of range: page size 1..={MAX_PAGE}, \
         traversal nodes 1..={MAX_TRAVERSAL_NODES}, \
         traversal depth 0..={MAX_TRAVERSAL_DEPTH}"
      ),
      Self::StoreNotEmpty => f.write_str("storage must be empty when supplied"),
      Self::RevisionConflict => {
        f.write_str("expected revision does not match current state")
      }
      Self::RevisionExhausted => {
        f.write_str("message revision counter reached its maximum")
      }
      Self::MessageRemoved => {
        f.write_str("message body was already terminally removed")
      }
    }
  }
}
impl core::error::Error for Error {}

macro_rules! id {
  ($(#[$doc:meta])* $name:ident, $token:literal) => {
    $(#[$doc])*
    #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct $name(String);
    impl $name {
      /// Construct a `namespace:local` identifier. Both parts must be
      /// nonempty. The first colon separates the parts; the local part may
      /// contain additional colons.
      ///
      /// # Errors
      ///
      /// Returns [`Error::InvalidField`] if either part is empty or missing,
      /// the value contains Unicode whitespace or control characters, or
      /// its UTF-8 byte length exceeds [`MAX_ID_BYTES`].
      pub fn new(value: impl Into<String>) -> Result<Self, Error> {
        let value = value.into();
        validate_id(&value, $token)?;
        Ok(Self(value))
      }
      /// Borrow the original identifier string.
      pub fn as_str(&self) -> &str {
        &self.0
      }
    }
    impl core::borrow::Borrow<str> for $name {
      fn borrow(&self) -> &str {
        self.as_str()
      }
    }
    impl AsRef<str> for $name {
      fn as_ref(&self) -> &str {
        self.as_str()
      }
    }
    impl core::str::FromStr for $name {
      type Err = Error;

      fn from_str(value: &str) -> Result<Self, Self::Err> {
        validate_id(value, $token)?;
        Ok(Self(String::from(value)))
      }
    }
    impl TryFrom<String> for $name {
      type Error = Error;

      fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
      }
    }
    impl fmt::Display for $name {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
      }
    }
  };
}

fn validate_id(value: &str, field: &'static str) -> Result<(), Error> {
  if value.len() > MAX_ID_BYTES
    || !value.split_once(':').is_some_and(|(namespace, local)| {
      !namespace.is_empty() && !local.is_empty()
    })
    || value.chars().any(|c| c.is_whitespace() || c.is_control())
  {
    return Err(Error::InvalidField(field));
  }
  Ok(())
}

id! {
  /// Identifies an immutable graph record.
  RecordId, "record_id"
}
id! {
  /// Identifies a host-owned conversation.
  ConversationId, "conversation_id"
}
id! {
  /// Identifies a message within a conversation.
  MessageId, "message_id"
}
id! {
  /// Identifies an actor in the host's identity system.
  ActorId, "actor_id"
}
id! {
  /// Identifies the domain subject of an artifact.
  SubjectId, "subject_id"
}
id! {
  /// Identifies the context of a contribution.
  ContextId, "context_id"
}
id! {
  /// Identifies a contribution or custom relation schema.
  SchemaId, "schema_id"
}

/// A principal supplied by the host's trusted authentication adapter.
pub trait AuthenticatedPrincipal {
  /// Actor binding established by the host.
  fn actor(&self) -> &ActorId;
}

/// Input for recording an artifact revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtifactDraft {
  /// Identifier for this immutable record.
  pub id: RecordId,
  /// Domain subject of the artifact.
  pub subject: SubjectId,
  /// Host-assigned revision label, bounded by
  /// [`crate::limits::MAX_ARTIFACT_REVISION_BYTES`].
  pub revision: String,
  /// Media type label, bounded by [`crate::limits::MAX_MEDIA_TYPE_BYTES`].
  pub media_type: String,
  /// Optional locator bounded by
  /// [`crate::limits::MAX_ARTIFACT_LOCATION_BYTES`].
  pub location: Option<String>,
}
/// An accepted record for an artifact revision and its submitter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
  pub(crate) draft: ArtifactDraft,
  pub(crate) submitted_by: ActorId,
}
impl Artifact {
  /// Consume the artifact to recover its draft and submitter without cloning.
  pub fn into_parts(self) -> (ArtifactDraft, ActorId) {
    (self.draft, self.submitted_by)
  }
  /// Immutable data recorded for this artifact revision.
  pub fn data(&self) -> &ArtifactDraft {
    &self.draft
  }
  /// Actor who submitted this record.
  pub fn submitted_by(&self) -> &ActorId {
    &self.submitted_by
  }
}

/// Semantic label assigned by the author to a contribution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
  /// Reports something observed.
  Observation,
  /// Offers an interpretation of evidence.
  Interpretation,
  /// States a preference.
  Preference,
  /// Recommends an action or option.
  Recommendation,
  /// Records a choice.
  Decision,
  /// States an expected result.
  Prediction,
  /// Records an observed result.
  Outcome,
  /// Evaluates a subject under stated conditions.
  Assessment,
}
/// Relationship asserted by the author of a contribution.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Relation {
  /// References a source.
  Cites,
  /// Offers support for the target.
  Supports,
  /// Challenges the target.
  Challenges,
  /// Responds to the target.
  RespondsTo,
  /// Identifies an input used to derive the contribution.
  DerivedFrom,
  /// Identifies an evaluation context.
  EvaluatedUnder,
  /// Application-defined relation identified by its schema.
  Custom(SchemaId),
}
/// An outgoing contribution reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
  /// Relation asserted by the contribution.
  pub relation: Relation,
  /// Exact target record ID; it may resolve later.
  pub target: RecordId,
}
/// A locator for host-owned discussion associated with a contribution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscussionRef {
  /// Owning system, bounded by [`crate::limits::MAX_DISCUSSION_SYSTEM_BYTES`].
  pub system: String,
  /// Locator, bounded by [`crate::limits::MAX_DISCUSSION_REFERENCE_BYTES`].
  pub reference: String,
}
/// Ordered string fields interpreted by the application schema.
///
/// A map is bounded by [`MAX_FIELDS`], [`MAX_FIELD_KEY_BYTES`],
/// [`MAX_FIELD_VALUE_BYTES`], and [`MAX_FIELD_BYTES`].
pub type Fields = BTreeMap<String, String>;
/// Identified conditions under which a contribution was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
  /// Host-assigned context ID.
  pub id: ContextId,
  /// Embedded conditions preserved with this contribution.
  pub conditions: Fields,
}
/// Input for an attributable contribution about a graph record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContributionDraft {
  /// Identifier for the new immutable record.
  pub id: RecordId,
  /// Record discussed by the contribution; it may resolve later.
  pub subject: RecordId,
  /// Author-assigned semantic label.
  pub kind: Kind,
  /// Schema identifier, typically versioned (for example `workshop:claim/v1`).
  pub schema: SchemaId,
  /// Context preserved with the contribution.
  pub context: Context,
  /// Schema-specific data, stored as bounded string fields.
  pub payload: Fields,
  /// Standalone rationale, bounded by [`crate::limits::MAX_RATIONALE_BYTES`].
  pub rationale: String,
  /// Ordered outgoing references, bounded by [`MAX_LINKS`].
  pub links: Vec<Link>,
  /// Optional navigation to related discussion.
  pub discussion: Option<DiscussionRef>,
}
/// An immutable, accepted contribution with its authenticated author.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contribution {
  pub(crate) draft: ContributionDraft,
  pub(crate) author: ActorId,
}
impl Contribution {
  /// Consume the contribution to recover its draft and author without cloning.
  pub fn into_parts(self) -> (ContributionDraft, ActorId) {
    (self.draft, self.author)
  }
  /// Immutable fields of this contribution.
  pub fn data(&self) -> &ContributionDraft {
    &self.draft
  }
  /// Actor who authored this contribution.
  pub fn author(&self) -> &ActorId {
    &self.author
  }
}
/// The lifecycle action applied to a contribution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeKind {
  /// Withdraw the contribution from active use.
  Withdraw,
  /// Identify a replacement while retaining the original contribution.
  Supersede {
    /// Exact ID of the replacement contribution.
    replacement: RecordId,
  },
}
/// Input for recording a withdrawal or supersession.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeDraft {
  /// Identifier for the new immutable change record.
  pub id: RecordId,
  /// Exact contribution affected by the change.
  pub target: RecordId,
  /// Action to apply to the target.
  pub kind: ChangeKind,
  /// Explanation bounded by [`crate::limits::MAX_CHANGE_REASON_BYTES`].
  pub reason: String,
}
/// An accepted lifecycle change with its authenticated author.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
  pub(crate) draft: ChangeDraft,
  pub(crate) author: ActorId,
}
impl Change {
  /// Consume the change to recover its draft and author without cloning.
  pub fn into_parts(self) -> (ChangeDraft, ActorId) {
    (self.draft, self.author)
  }
  /// Immutable fields of this change.
  pub fn data(&self) -> &ChangeDraft {
    &self.draft
  }
  /// Actor who authorized the change as author of its target.
  pub fn author(&self) -> &ActorId {
    &self.author
  }
}
/// One immutable, accepted graph record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
  /// An artifact revision.
  Artifact(Artifact),
  /// An attributable contribution.
  Contribution(Contribution),
  /// A contribution lifecycle change.
  Change(Change),
}
impl Record {
  /// Exact record identifier shared across record variants.
  pub fn id(&self) -> &RecordId {
    match self {
      Self::Artifact(a) => &a.draft.id,
      Self::Contribution(c) => &c.draft.id,
      Self::Change(c) => &c.draft.id,
    }
  }
  /// Referenced graph nodes, including unresolved ones, in deterministic order.
  pub fn references(&self) -> Vec<&RecordId> {
    let mut refs = match self {
      Self::Artifact(_) => vec![],
      Self::Contribution(c) => {
        let mut refs = vec![&c.draft.subject];
        refs.extend(c.draft.links.iter().map(|l| &l.target));
        refs
      }
      Self::Change(c) => {
        let mut refs = vec![&c.draft.target];
        if let ChangeKind::Supersede { replacement } = &c.draft.kind {
          refs.push(replacement);
        }
        refs
      }
    };
    refs.sort();
    refs.dedup();
    refs
  }
}
pub(crate) fn text(
  value: &str,
  field: &'static str,
  max: usize,
) -> Result<(), Error> {
  if value.trim().is_empty() || value.len() > max || value.contains('\0') {
    Err(Error::InvalidField(field))
  } else {
    Ok(())
  }
}

pub(crate) fn fields(values: &Fields) -> Result<(), Error> {
  if values.len() > MAX_FIELDS {
    return Err(Error::InvalidField("field_count"));
  }
  let mut total = 0;
  for (key, value) in values {
    text(key, "field_key", MAX_FIELD_KEY_BYTES)?;
    text(value, "field_value", MAX_FIELD_VALUE_BYTES)?;
    total += key.len() + value.len();
  }
  if total > MAX_FIELD_BYTES {
    return Err(Error::InvalidField("field_bytes"));
  }
  Ok(())
}
