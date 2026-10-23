//! Borrowed knowledge-contribution reads without prescribing field/link storage.
use crate::{Contribution, Kind, Relation};

/// A borrowed semantic relation, including an uninterpreted custom schema ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationView<'a> {
    Cites,
    Supports,
    Challenges,
    RespondsTo,
    DerivedFrom,
    EvaluatedUnder,
    Custom(&'a str),
}
impl<'a> From<&'a Relation> for RelationView<'a> {
    fn from(relation: &'a Relation) -> Self {
        match relation {
            Relation::Cites => Self::Cites,
            Relation::Supports => Self::Supports,
            Relation::Challenges => Self::Challenges,
            Relation::RespondsTo => Self::RespondsTo,
            Relation::DerivedFrom => Self::DerivedFrom,
            Relation::EvaluatedUnder => Self::EvaluatedUnder,
            Relation::Custom(schema) => Self::Custom(schema.as_str()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkView<'a> {
    pub relation: RelationView<'a>,
    pub target: &'a str,
}

/// Navigation/provenance only; not independently durable evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiscussionView<'a> {
    pub system: &'a str,
    pub reference: &'a str,
}

/// Borrowed scalar contribution metadata. Fields and links are read separately.
///
/// This is a projection, not validated construction, authentication, or a verdict
/// about whether this contribution is active, true, or superseded. Textual IDs
/// retain their existing meaning; no opaque numeric-ID protocol is introduced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContributionView<'a> {
    pub id: &'a str,
    pub author: &'a str,
    pub subject: &'a str,
    pub kind: Kind,
    pub schema: &'a str,
    pub context_id: &'a str,
    pub rationale: &'a str,
    pub discussion: Option<DiscussionView<'a>>,
}

/// Representation-independent, read-only access to one contribution.
///
/// Each iterator must be finite and project the same current record as its
/// metadata. Context and payload fields must have unique keys in ascending Rust
/// `str` order, matching the default field map; links retain stored order and
/// duplicates. Context conditions and payload values are deliberately separate.
///
/// These laws are implementer obligations, not runtime validation. The trait
/// grants no authority to insert or mutate records and does not certify the
/// default graph's size bounds, authenticated authorship or lifecycle invariants.
/// Consumers of untrusted implementations must impose their own work limits.
/// Implementations may borrow pooled strings or materialized database records.
///
/// Returned iterators use static dispatch (return-position `impl Trait`, stable
/// since Rust 1.75). This trait is not dyn-compatible. No boxing, field collection
/// or text cloning is required by the interface or the default implementation.
pub trait ContributionRead {
    fn contribution_view(&self) -> ContributionView<'_>;
    fn context_fields(&self) -> impl Iterator<Item = (&str, &str)>;
    fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)>;
    fn links(&self) -> impl Iterator<Item = LinkView<'_>>;
}

impl ContributionRead for Contribution {
    fn contribution_view(&self) -> ContributionView<'_> {
        let data = self.data();
        ContributionView {
            id: data.id.as_str(),
            author: self.author().as_str(),
            subject: data.subject.as_str(),
            kind: data.kind,
            schema: data.schema.as_str(),
            context_id: data.context.id.as_str(),
            rationale: &data.rationale,
            discussion: data.discussion.as_ref().map(|d| DiscussionView {
                system: &d.system,
                reference: &d.reference,
            }),
        }
    }
    fn context_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.data()
            .context
            .conditions
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }
    fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.data()
            .payload
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }
    fn links(&self) -> impl Iterator<Item = LinkView<'_>> {
        self.data().links.iter().map(|link| LinkView {
            relation: (&link.relation).into(),
            target: link.target.as_str(),
        })
    }
}

/// Borrowed handles preserve the underlying reader's projection and laws.
impl<T: ContributionRead + ?Sized> ContributionRead for &T {
    fn contribution_view(&self) -> ContributionView<'_> {
        (**self).contribution_view()
    }
    fn context_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        (**self).context_fields()
    }
    fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        (**self).payload_fields()
    }
    fn links(&self) -> impl Iterator<Item = LinkView<'_>> {
        (**self).links()
    }
}
