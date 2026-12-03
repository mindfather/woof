use alloc::{collections::BTreeMap, string::String, vec, vec::Vec};
use core::fmt;

/// A structural or graph operation failure. No operation mutates on failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidField(&'static str),
    TooManyLinks,
    IdConflict,
    MissingTarget,
    WrongTargetType,
    UnauthorizedChange,
    InvalidReplacement,
    SupersessionCycle,
    InvalidTraversalLimit,
    RevisionConflict,
    RevisionExhausted,
    MessageRemoved,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField(field) => write!(f, "invalid or out-of-bounds field: {field}"),
            Self::TooManyLinks => f.write_str("contribution exceeds the 128-link limit"),
            Self::IdConflict => {
                f.write_str("record identifier already exists with different content")
            }
            Self::MissingTarget => f.write_str("referenced target record or message was not found"),
            Self::WrongTargetType => f.write_str("target record has an incompatible kind"),
            Self::UnauthorizedChange => {
                f.write_str("authenticated principal is not authorized for this change")
            }
            Self::InvalidReplacement => {
                f.write_str("replacement must differ from target and share its author and subject")
            }
            Self::SupersessionCycle => f.write_str("supersession would introduce a cycle"),
            Self::InvalidTraversalLimit => {
                f.write_str("traversal node or depth limit is out of bounds")
            }
            Self::RevisionConflict => f.write_str("expected revision does not match current state"),
            Self::RevisionExhausted => f.write_str("message revision counter reached its maximum"),
            Self::MessageRemoved => f.write_str("message body was already terminally removed"),
        }
    }
}
impl core::error::Error for Error {}

macro_rules! id {
    ($name:ident) => {
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);
        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, Error> {
                let value = value.into();
                let Some((namespace, local)) = value.split_once(':') else {
                    return Err(Error::InvalidField(stringify!($name)));
                };
                if value.len() > 256
                    || namespace.is_empty()
                    || local.is_empty()
                    || value.chars().any(|c| c.is_whitespace() || c.is_control())
                {
                    return Err(Error::InvalidField(stringify!($name)));
                }
                Ok(Self(value))
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl core::borrow::Borrow<str> for $name {
            fn borrow(&self) -> &str {
                self.as_str()
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}
id!(RecordId);
id!(ConversationId);
id!(MessageId);
id!(ActorId);
id!(SubjectId);
id!(ContextId);
id!(SchemaId);

/// Implemented by the embedding application's trusted authentication adapter.
/// Never implement this on a deserialized request body or accept its actor from
/// an untrusted client. This trait expresses a trust boundary, not cryptographic proof.
pub trait AuthenticatedPrincipal {
    fn actor(&self) -> &ActorId;
}

/// A location or opaque revision identifier is NOT a verified content digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtifactDraft {
    pub id: RecordId,
    pub subject: SubjectId,
    pub revision: String,
    pub media_type: String,
    pub location: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    pub(crate) draft: ArtifactDraft,
    pub(crate) submitted_by: ActorId,
}
impl Artifact {
    /// Consume accepted state for a custom storage representation without cloning.
    /// This is not a constructor or an authenticated import operation.
    pub fn into_parts(self) -> (ArtifactDraft, ActorId) {
        (self.draft, self.submitted_by)
    }
    pub fn data(&self) -> &ArtifactDraft {
        &self.draft
    }
    /// Submission does not imply authorship of the referenced artifact.
    pub fn submitted_by(&self) -> &ActorId {
        &self.submitted_by
    }
}

/// Kinds are semantic labels, not inferred truth, ranking, or credibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Observation,
    Interpretation,
    Preference,
    Recommendation,
    Decision,
    Prediction,
    Outcome,
    Assessment,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Relation {
    Cites,
    Supports,
    Challenges,
    RespondsTo,
    DerivedFrom,
    EvaluatedUnder,
    /// Stored opaquely. The kernel does not interpret custom semantics.
    Custom(SchemaId),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub relation: Relation,
    pub target: RecordId,
}
/// A host-owned reference. Rationale must not depend on the continued existence
/// of the referenced chat message. No remote URL is fetched by this crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscussionRef {
    pub system: String,
    pub reference: String,
}
/// Domain data remains opaque to the kernel. String values avoid implicit
/// numeric interpretation; the named host schema defines units and semantics.
pub type Fields = BTreeMap<String, String>;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub id: ContextId,
    /// Embedded snapshot of the conditions, not a lookup into mutable host state.
    pub conditions: Fields,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContributionDraft {
    pub id: RecordId,
    pub subject: RecordId,
    pub kind: Kind,
    /// Applications version schemas in their names, e.g. `workshop:claim/v1`.
    /// Unknown schemas are stored as opaque data, not semantically validated.
    pub schema: SchemaId,
    pub context: Context,
    /// Bounded schema-specific result/claim data, structurally validated only.
    pub payload: Fields,
    pub rationale: String,
    pub links: Vec<Link>,
    pub discussion: Option<DiscussionRef>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contribution {
    pub(crate) draft: ContributionDraft,
    pub(crate) author: ActorId,
}
impl Contribution {
    /// Consume accepted state for a custom storage representation without cloning.
    /// This is not a constructor or an authenticated import operation.
    pub fn into_parts(self) -> (ContributionDraft, ActorId) {
        (self.draft, self.author)
    }
    pub fn data(&self) -> &ContributionDraft {
        &self.draft
    }
    pub fn author(&self) -> &ActorId {
        &self.author
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Withdraw,
    Supersede { replacement: RecordId },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeDraft {
    pub id: RecordId,
    pub target: RecordId,
    pub kind: ChangeKind,
    pub reason: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub(crate) draft: ChangeDraft,
    pub(crate) author: ActorId,
}
impl Change {
    /// Consume accepted state for a custom storage representation without cloning.
    /// This is not a constructor or an authenticated import operation.
    pub fn into_parts(self) -> (ChangeDraft, ActorId) {
        (self.draft, self.author)
    }
    pub fn data(&self) -> &ChangeDraft {
        &self.draft
    }
    pub fn author(&self) -> &ActorId {
        &self.author
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    Artifact(Artifact),
    Contribution(Contribution),
    Change(Change),
}
impl Record {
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
pub(crate) fn text(value: &str, field: &'static str, max: usize) -> Result<(), Error> {
    if value.trim().is_empty() || value.len() > max || value.contains('\0') {
        Err(Error::InvalidField(field))
    } else {
        Ok(())
    }
}

pub(crate) fn fields(values: &Fields) -> Result<(), Error> {
    if values.len() > 32 {
        return Err(Error::InvalidField("field_count"));
    }
    let mut total = 0;
    for (key, value) in values {
        text(key, "field_key", 128)?;
        text(value, "field_value", 4096)?;
        total += key.len() + value.len();
    }
    if total > 32768 {
        return Err(Error::InvalidField("field_bytes"));
    }
    Ok(())
}
