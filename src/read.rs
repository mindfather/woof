//! Storage-independent graph projections and exact-version lookup.
use crate::{ContributionRead, Record, RecordId};
use alloc::vec::Vec;

/// Complete artifact data. Submission does not imply authorship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArtifactView<'a> {
    pub id: &'a str,
    pub submitted_by: &'a str,
    pub subject: &'a str,
    pub revision: &'a str,
    pub media_type: &'a str,
    pub location: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKindView<'a> {
    Withdraw,
    Supersede { replacement: &'a str },
}

/// Complete immutable lifecycle command, not permission to execute one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChangeView<'a> {
    pub id: &'a str,
    pub author: &'a str,
    pub target: &'a str,
    pub kind: ChangeKindView<'a>,
    pub reason: &'a str,
}

/// A semantic record projection. Contributions may be borrowed handles into an
/// arena, database page or packed representation, rather than owned records.
#[derive(Clone, Copy, Debug)]
pub enum RecordView<'a, C: ContributionRead> {
    Artifact(ArtifactView<'a>),
    Contribution(C),
    Change(ChangeView<'a>),
}
impl<C: ContributionRead> RecordView<'_, C> {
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
            (Self::Artifact(a), Record::Artifact(b)) => {
                a.id == b.data().id.as_str()
                    && a.submitted_by == b.submitted_by().as_str()
                    && a.subject == b.data().subject.as_str()
                    && a.revision == b.data().revision
                    && a.media_type == b.data().media_type
                    && a.location == b.data().location.as_deref()
            }
            (Self::Contribution(a), Record::Contribution(b)) => {
                a.contribution_view() == b.contribution_view()
                    && a.context_fields().eq(b.context_fields())
                    && a.payload_fields().eq(b.payload_fields())
                    && a.links().eq(b.links())
            }
            (Self::Change(a), Record::Change(b)) => {
                let kind_equal = match (a.kind, &b.data().kind) {
                    (ChangeKindView::Withdraw, crate::ChangeKind::Withdraw) => true,
                    (
                        ChangeKindView::Supersede { replacement: a },
                        crate::ChangeKind::Supersede { replacement: b },
                    ) => a == b.as_str(),
                    _ => false,
                };
                a.id == b.data().id.as_str()
                    && a.author == b.author().as_str()
                    && a.target == b.data().target.as_str()
                    && a.reason == b.data().reason
                    && kind_equal
            }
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
    /// This allocates owned IDs. A malformed custom reader that breaks the valid
    /// ID law may panic; it is not an untrusted input validation interface.
    pub fn reference_ids(&self) -> Vec<RecordId> {
        self.reference_strs()
            .into_iter()
            .map(|text| RecordId::new(text).expect("GraphRead must preserve valid IDs"))
            .collect()
    }
}

/// Read a coherent snapshot without prescribing record or collection storage.
///
/// Lookup is by exact immutable ID, never by latest revision or lifecycle state.
/// Iteration must be finite, unique and in ascending Rust `str` ID order; lookup
/// and iteration must describe the same records. All projections must preserve
/// their complete semantics, including authorship, context and link ordering.
/// All ID strings must satisfy the corresponding owned ID type's validation.
/// Returned views remain stable for their borrow. Implementations must also
/// satisfy [`ContributionRead`]'s field and link laws.
///
/// These are implementer obligations, not authentication, validation or an ACL.
/// Untrusted implementations can violate them. Consumers must bound their own
/// work. The interface needs no allocation, boxing or text cloning, but a
/// consumer (such as typed schema decoding) may allocate bounded owned results.
/// This statically dispatched trait is not dyn-compatible.
pub trait GraphRead {
    type Contribution<'a>: ContributionRead
    where
        Self: 'a;

    fn get_record(&self, id: &RecordId) -> Option<RecordView<'_, Self::Contribution<'_>>>;
    fn record_views(&self) -> impl Iterator<Item = RecordView<'_, Self::Contribution<'_>>>;
}

impl Record {
    /// Borrow this owned record through the representation-independent view.
    pub fn record_view(&self) -> RecordView<'_, &crate::Contribution> {
        match self {
            Self::Artifact(a) => RecordView::Artifact(ArtifactView {
                id: a.data().id.as_str(),
                submitted_by: a.submitted_by().as_str(),
                subject: a.data().subject.as_str(),
                revision: &a.data().revision,
                media_type: &a.data().media_type,
                location: a.data().location.as_deref(),
            }),
            Self::Contribution(c) => RecordView::Contribution(c),
            Self::Change(c) => RecordView::Change(ChangeView {
                id: c.data().id.as_str(),
                author: c.author().as_str(),
                target: c.data().target.as_str(),
                reason: &c.data().reason,
                kind: match &c.data().kind {
                    crate::ChangeKind::Withdraw => ChangeKindView::Withdraw,
                    crate::ChangeKind::Supersede { replacement } => ChangeKindView::Supersede {
                        replacement: replacement.as_str(),
                    },
                },
            }),
        }
    }
}
