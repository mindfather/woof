//! Example adapter: sorted flat rows borrowing strings, with no Record storage.
use woof::*;

pub struct BorrowedGraph<'a> {
    rows: Vec<Row<'a>>,
}
enum Row<'a> {
    Artifact(ArtifactView<'a>),
    Contribution {
        metadata: ContributionView<'a>,
        context: Vec<(&'a str, &'a str)>,
        payload: Vec<(&'a str, &'a str)>,
        links: Vec<LinkView<'a>>,
    },
    Change(ChangeView<'a>),
}
pub struct FlatContribution<'a>(&'a Row<'a>);
impl ContributionRead for FlatContribution<'_> {
    fn contribution_view(&self) -> ContributionView<'_> {
        let Row::Contribution { metadata, .. } = self.0 else {
            unreachable!()
        };
        *metadata
    }
    fn context_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        let Row::Contribution { context, .. } = self.0 else {
            unreachable!()
        };
        context.iter().copied()
    }
    fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        let Row::Contribution { payload, .. } = self.0 else {
            unreachable!()
        };
        payload.iter().copied()
    }
    fn links(&self) -> impl Iterator<Item = LinkView<'_>> {
        let Row::Contribution { links, .. } = self.0 else {
            unreachable!()
        };
        links.iter().copied()
    }
}
impl Row<'_> {
    fn view(&self) -> RecordView<'_, FlatContribution<'_>> {
        match self {
            Self::Artifact(a) => RecordView::Artifact(*a),
            Self::Contribution { .. } => RecordView::Contribution(FlatContribution(self)),
            Self::Change(c) => RecordView::Change(*c),
        }
    }
}
impl<'a> BorrowedGraph<'a> {
    /// Reindex validated default records without copying any text. This fixture
    /// materializes field/link vectors once; lookup and projection allocate nothing.
    pub fn from_records(records: impl Iterator<Item = &'a Record>) -> Self {
        let mut rows: Vec<_> = records
            .map(|record| match record {
                Record::Artifact(a) => Row::Artifact(ArtifactView {
                    id: a.data().id.as_str(),
                    submitted_by: a.submitted_by().as_str(),
                    subject: a.data().subject.as_str(),
                    revision: &a.data().revision,
                    media_type: &a.data().media_type,
                    location: a.data().location.as_deref(),
                }),
                Record::Contribution(c) => Row::Contribution {
                    metadata: c.contribution_view(),
                    context: c.context_fields().collect(),
                    payload: c.payload_fields().collect(),
                    links: c.links().collect(),
                },
                Record::Change(c) => Row::Change(ChangeView {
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
            })
            .collect();
        rows.sort_by(|a, b| a.view().id().cmp(b.view().id()));
        assert!(rows
            .windows(2)
            .all(|w| w[0].view().id() != w[1].view().id()));
        Self { rows }
    }
}
impl GraphRead for BorrowedGraph<'_> {
    type Contribution<'a>
        = FlatContribution<'a>
    where
        Self: 'a;
    fn get_record(&self, id: &RecordId) -> Option<RecordView<'_, Self::Contribution<'_>>> {
        self.rows
            .binary_search_by(|row| row.view().id().cmp(id.as_str()))
            .ok()
            .map(|index| self.rows[index].view())
    }
    fn record_views(&self) -> impl Iterator<Item = RecordView<'_, Self::Contribution<'_>>> {
        self.rows.iter().map(Row::view)
    }
}
