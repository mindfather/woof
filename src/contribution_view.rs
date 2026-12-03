//! Borrowed contribution reads independent of field and link storage.
use crate::{Contribution, Kind, Relation};

/// A borrowed semantic relation, including an uninterpreted custom schema ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationView<'a> {
  /// See [`Relation::Cites`].
  Cites,
  /// See [`Relation::Supports`].
  Supports,
  /// See [`Relation::Challenges`].
  Challenges,
  /// See [`Relation::RespondsTo`].
  RespondsTo,
  /// See [`Relation::DerivedFrom`].
  DerivedFrom,
  /// See [`Relation::EvaluatedUnder`].
  EvaluatedUnder,
  /// Application-defined relation schema ID.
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

/// A borrowed outgoing reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkView<'a> {
  /// Asserted relationship.
  pub relation: RelationView<'a>,
  /// Exact target ID.
  pub target: &'a str,
}

/// Borrowed locator for host-owned discussion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiscussionView<'a> {
  /// Owning system.
  pub system: &'a str,
  /// Discussion reference in that system.
  pub reference: &'a str,
}

/// Borrowed scalar contribution metadata. Fields and links are read separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContributionView<'a> {
  /// Exact contribution record ID.
  pub id: &'a str,
  /// Actor who authored the contribution.
  pub author: &'a str,
  /// Exact subject record ID.
  pub subject: &'a str,
  /// Semantic label assigned by the author.
  pub kind: Kind,
  /// Schema ID for the payload and links.
  pub schema: &'a str,
  /// Context ID accompanying the recorded conditions.
  pub context_id: &'a str,
  /// Standalone rationale.
  pub rationale: &'a str,
  /// Optional discussion locator.
  pub discussion: Option<DiscussionView<'a>>,
}

/// Representation-independent, read-only access to one contribution.
///
/// Each iterator must be finite and project the same current record as its
/// metadata. Context and payload fields must have unique keys in ascending Rust
/// `str` order, matching the default field map; links retain stored order and
/// duplicates. See the [trust boundary](crate#trust-boundary-and-limits).
pub trait ContributionRead {
  /// Borrow the scalar metadata.
  fn contribution_view(&self) -> ContributionView<'_>;
  /// Iterate over the recorded context conditions in ascending key order.
  fn context_fields(&self) -> impl Iterator<Item = (&str, &str)>;
  /// Iterate over the schema payload in ascending key order.
  fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)>;
  /// Iterate over links in the author's stored order.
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
    self
      .data()
      .context
      .conditions
      .iter()
      .map(|(key, value)| (key.as_str(), value.as_str()))
  }
  fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
    self
      .data()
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
