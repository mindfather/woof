//! An allocation-backed alternative to the default tree graph store.
//!
//! Records occupy an ID-sorted vector, with binary-search lookup and linear
//! insertion shifts. Contribution fields are sorted vectors of owned pairs, not
//! tree maps. Conversion consumes validated commands without cloning their text.
//! This is a compact-layout example, not a claim of universal speed advantage.
use crate::*;
use alloc::{string::String, vec::Vec};

/// A stored contribution whose fields use contiguous sorted pairs.
///
/// Private fields keep the semantic projection immutable outside its store.
#[derive(Clone, Debug)]
pub struct PackedContribution {
    id: RecordId,
    author: ActorId,
    subject: RecordId,
    kind: Kind,
    schema: SchemaId,
    context_id: ContextId,
    conditions: Vec<(String, String)>,
    payload: Vec<(String, String)>,
    rationale: String,
    links: Vec<Link>,
    discussion: Option<DiscussionRef>,
}
impl From<Contribution> for PackedContribution {
    fn from(value: Contribution) -> Self {
        let (draft, author) = value.into_parts();
        Self {
            id: draft.id,
            author,
            subject: draft.subject,
            kind: draft.kind,
            schema: draft.schema,
            context_id: draft.context.id,
            conditions: draft.context.conditions.into_iter().collect(),
            payload: draft.payload.into_iter().collect(),
            rationale: draft.rationale,
            links: draft.links,
            discussion: draft.discussion,
        }
    }
}
impl ContributionRead for PackedContribution {
    fn contribution_view(&self) -> ContributionView<'_> {
        ContributionView {
            id: self.id.as_str(),
            author: self.author.as_str(),
            subject: self.subject.as_str(),
            kind: self.kind,
            schema: self.schema.as_str(),
            context_id: self.context_id.as_str(),
            rationale: &self.rationale,
            discussion: self.discussion.as_ref().map(|d| DiscussionView {
                system: &d.system,
                reference: &d.reference,
            }),
        }
    }
    fn context_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.conditions
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
    }
    fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.payload.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
    fn links(&self) -> impl Iterator<Item = LinkView<'_>> {
        self.links.iter().map(|link| LinkView {
            relation: (&link.relation).into(),
            target: link.target.as_str(),
        })
    }
}
#[derive(Clone, Debug)]
enum PackedRecord {
    Artifact(Artifact),
    Contribution(PackedContribution),
    Change(Change),
}
impl PackedRecord {
    fn id(&self) -> &RecordId {
        match self {
            Self::Artifact(a) => &a.data().id,
            Self::Contribution(c) => &c.id,
            Self::Change(c) => &c.data().id,
        }
    }
    fn view(&self) -> RecordView<'_, &PackedContribution> {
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
                    ChangeKind::Withdraw => ChangeKindView::Withdraw,
                    ChangeKind::Supersede { replacement } => ChangeKindView::Supersede {
                        replacement: replacement.as_str(),
                    },
                },
            }),
        }
    }
}

/// Sorted-vector storage for the shared [`Graph`] engine.
///
/// Lookup is O(log n), insertion shifts O(n) records, and field iteration is
/// linear. This store performs no semantic validation of its own; use
/// [`Graph::from_empty_store`] and the engine's authenticated write operations.
#[derive(Clone, Debug, Default)]
pub struct SortedGraphStore {
    records: Vec<PackedRecord>,
}
impl GraphRead for SortedGraphStore {
    type Contribution<'a> = &'a PackedContribution;
    fn get_record(&self, id: &RecordId) -> Option<RecordView<'_, Self::Contribution<'_>>> {
        self.records
            .binary_search_by(|record| record.id().cmp(id))
            .ok()
            .map(|index| self.records[index].view())
    }
    fn record_views(&self) -> impl Iterator<Item = RecordView<'_, Self::Contribution<'_>>> {
        self.records.iter().map(PackedRecord::view)
    }
}
impl GraphStore for SortedGraphStore {
    fn len(&self) -> usize {
        self.records.len()
    }
    fn insert_validated(&mut self, record: Record) {
        // The engine checks absence before commit. Refuse overwrite even if a
        // direct caller violates that precondition.
        let Err(index) = self
            .records
            .binary_search_by(|stored| stored.id().cmp(record.id()))
        else {
            return;
        };
        let packed = match record {
            Record::Artifact(a) => PackedRecord::Artifact(a),
            Record::Contribution(c) => PackedRecord::Contribution(c.into()),
            Record::Change(c) => PackedRecord::Change(c),
        };
        self.records.insert(index, packed);
    }
}
