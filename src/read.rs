//! Storage-independent graph projections and exact-version lookup.
use crate::{
  Artifact, Change, ChangeKind, Contribution, ContributionRead, Record,
  RecordId,
};
use alloc::vec::Vec;

/// Complete borrowed artifact record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArtifactView<'a> {
  /// Exact graph record ID.
  pub id: &'a str,
  /// Actor who submitted the record.
  pub submitted_by: &'a str,
  /// Domain subject ID.
  pub subject: &'a str,
  /// Host-assigned revision label.
  pub revision: &'a str,
  /// Media type label.
  pub media_type: &'a str,
  /// Optional artifact locator.
  pub location: Option<&'a str>,
}

/// Borrowed contribution lifecycle action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKindView<'a> {
  /// Withdraw the contribution.
  Withdraw,
  /// Supersede the contribution with another.
  Supersede {
    /// Exact replacement contribution ID.
    replacement: &'a str,
  },
}

/// Complete borrowed contribution lifecycle record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeView<'a> {
  /// Exact graph record ID.
  pub id: &'a str,
  /// Actor who authorized the change.
  pub author: &'a str,
  /// Exact ID of the affected contribution.
  pub target: &'a str,
  /// Recorded action.
  pub kind: ChangeKindView<'a>,
  /// Author's explanation of the change.
  pub reason: &'a str,
}

/// A semantic record projection. Contributions may be borrowed handles into an
/// arena, database page or packed representation, rather than owned records.
#[derive(Clone, Copy, Debug)]
pub enum RecordView<'a, C: ContributionRead> {
  /// Borrowed artifact.
  Artifact(ArtifactView<'a>),
  /// Read handle for an accepted contribution.
  Contribution(C),
  /// Borrowed lifecycle change.
  Change(ChangeView<'a>),
}
impl<C: ContributionRead> RecordView<'_, C> {
  /// Exact graph record ID, in its original textual form.
  pub fn id(&self) -> &str {
    match self {
      Self::Artifact(a) => a.id,
      Self::Contribution(c) => c.contribution_view().id,
      Self::Change(c) => c.id,
    }
  }

  /// Compare every semantic field against an authenticated owned command.
  /// Field order and link multiplicity remain significant.
  pub fn semantically_eq(&self, record: &Record) -> bool {
    match (self, record) {
      (Self::Artifact(a), Record::Artifact(b)) => *a == b.view(),
      (Self::Contribution(a), Record::Contribution(b)) => {
        a.contribution_view() == b.contribution_view()
          && a.context_fields().eq(b.context_fields())
          && a.payload_fields().eq(b.payload_fields())
          && a.links().eq(b.links())
      }
      (Self::Change(a), Record::Change(b)) => *a == b.view(),
      _ => false,
    }
  }

  /// Sorted unique outgoing ID strings, borrowing text rather than cloning it.
  /// The returned vector allocates pointers only.
  pub fn reference_strs(&self) -> Vec<&str> {
    let mut refs = Vec::new();
    match self {
      Self::Artifact(_) => {}
      Self::Contribution(c) => {
        refs.push(c.contribution_view().subject);
        refs.extend(c.links().map(|link| link.target));
      }
      Self::Change(c) => {
        refs.push(c.target);
        if let ChangeKindView::Supersede { replacement } = c.kind {
          refs.push(replacement);
        }
      }
    }
    refs.sort();
    refs.dedup();
    refs
  }

  /// Sorted unique outgoing IDs, including unresolved references.
  ///
  /// # Panics
  ///
  /// Panics if a custom backend violates the [`GraphRead`] ID invariant.
  pub fn reference_ids(&self) -> Vec<RecordId> {
    self
      .reference_strs()
      .into_iter()
      .map(|id| id.parse().expect("GraphRead must preserve valid IDs"))
      .collect()
  }
}

/// Read a coherent snapshot independent of its storage representation.
///
/// Lookups and iteration must project the same records with all their semantic
/// fields. Iteration must be finite, with each record appearing once, in
/// ascending Rust `str` ID order. IDs in projections must satisfy their
/// corresponding owned ID type's grammar.
///
/// Views must remain stable for the duration of their borrow. Contribution
/// projections also follow [`ContributionRead`]'s invariants. See the
/// [trust boundary](crate#trust-boundary-and-limits).
pub trait GraphRead {
  /// Type used to project contributions in a snapshot.
  type Contribution<'a>: ContributionRead
  where
    Self: 'a;

  /// Find a record by exact text ID; missing or invalid IDs return `None`.
  fn get_record(
    &self,
    id: &str,
  ) -> Option<RecordView<'_, Self::Contribution<'_>>>;
  /// Iterate through the snapshot in ascending ID order.
  fn record_views(
    &self,
  ) -> impl Iterator<Item = RecordView<'_, Self::Contribution<'_>>>;
}

impl Record {
  /// Borrow this owned record through the representation-independent view.
  pub fn record_view(&self) -> RecordView<'_, &Contribution> {
    match self {
      Self::Artifact(a) => RecordView::Artifact(a.view()),
      Self::Contribution(c) => RecordView::Contribution(c),
      Self::Change(c) => RecordView::Change(c.view()),
    }
  }
}

impl Artifact {
  /// Borrow the complete record without allocating or cloning.
  pub fn view(&self) -> ArtifactView<'_> {
    let data = self.data();
    ArtifactView {
      id: data.id.as_str(),
      submitted_by: self.submitted_by().as_str(),
      subject: data.subject.as_str(),
      revision: &data.revision,
      media_type: &data.media_type,
      location: data.location.as_deref(),
    }
  }
}

impl Change {
  /// Borrow the complete record without allocating or cloning.
  pub fn view(&self) -> ChangeView<'_> {
    let data = self.data();
    ChangeView {
      id: data.id.as_str(),
      author: self.author().as_str(),
      target: data.target.as_str(),
      reason: &data.reason,
      kind: match &data.kind {
        ChangeKind::Withdraw => ChangeKindView::Withdraw,
        ChangeKind::Supersede { replacement } => ChangeKindView::Supersede {
          replacement: replacement.as_str(),
        },
      },
    }
  }
}
