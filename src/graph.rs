use crate::model::{fields, text};
use crate::*;
use alloc::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    vec,
    vec::Vec,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inserted {
    New,
    AlreadyPresent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Active,
    Withdrawn,
    Superseded,
    WithdrawnAndSuperseded,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Traversal {
    pub visited: Vec<RecordId>,
    pub unresolved: Vec<RecordId>,
    pub truncated: bool,
}
/// Physical in-memory storage used by the shared graph transition engine.
///
/// Implementations are trusted: reads must be stable, complete and ID-sorted,
/// `len` must agree with iteration, and insertion must preserve every semantic
/// field exactly without replacing an existing ID. No independently mutable
/// aliases may exist while the engine owns the store. Commit is infallible;
/// allocator failure/panic recovery and external I/O transactions are not covered.
pub trait GraphStore: GraphRead {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Called once after all validation, and only for a previously absent ID.
    fn insert_validated(&mut self, record: Record);
}

/// Default ordered-map storage, retaining the owned model records.
#[derive(Clone, Debug, Default)]
pub struct BTreeGraphStore {
    records: BTreeMap<RecordId, Record>,
}
impl GraphRead for BTreeGraphStore {
    type Contribution<'a> = &'a Contribution;
    fn get_record(&self, id: &RecordId) -> Option<RecordView<'_, Self::Contribution<'_>>> {
        self.records.get(id).map(Record::record_view)
    }
    fn record_views(&self) -> impl Iterator<Item = RecordView<'_, Self::Contribution<'_>>> {
        self.records.values().map(Record::record_view)
    }
}
impl GraphStore for BTreeGraphStore {
    fn len(&self) -> usize {
        self.records.len()
    }
    fn insert_validated(&mut self, record: Record) {
        self.records.entry(record.id().clone()).or_insert(record);
    }
}

/// One host-controlled visibility partition. All read methods expose everything
/// in this graph. Hosts MUST restrict access or use separate graphs; this is not
/// an ACL implementation. IDs are caller-assigned and immutable once inserted.
/// Validation and lifecycle policy are shared across all storage implementations.
#[derive(Clone, Debug)]
pub struct Graph<S = BTreeGraphStore> {
    store: S,
}
impl Default for Graph {
    fn default() -> Self {
        Self {
            store: BTreeGraphStore::default(),
        }
    }
}
impl Graph {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn get(&self, id: &RecordId) -> Option<&Record> {
        self.store.records.get(id)
    }
    pub fn records(&self) -> impl Iterator<Item = &Record> {
        self.store.records.values()
    }
    pub fn changes_to<'a>(&'a self, target: &RecordId) -> Vec<&'a Change> {
        self.records()
            .filter_map(|r| match r {
                Record::Change(c) if &c.data().target == target => Some(c),
                _ => None,
            })
            .collect()
    }
    pub fn replacements<'a>(&'a self, target: &RecordId) -> Vec<&'a RecordId> {
        self.changes_to(target)
            .into_iter()
            .filter_map(|c| match &c.data().kind {
                ChangeKind::Supersede { replacement } => Some(replacement),
                _ => None,
            })
            .collect()
    }
}
impl<S: GraphRead> GraphRead for Graph<S> {
    type Contribution<'a>
        = S::Contribution<'a>
    where
        S: 'a;
    fn get_record(&self, id: &RecordId) -> Option<RecordView<'_, Self::Contribution<'_>>> {
        self.store.get_record(id)
    }
    fn record_views(&self) -> impl Iterator<Item = RecordView<'_, Self::Contribution<'_>>> {
        self.store.record_views()
    }
}
impl<S: GraphStore> Graph<S> {
    /// Accept only an empty store. Populated state is not an authenticated import.
    pub fn from_empty_store(store: S) -> Result<Self, Error> {
        if store.len() != 0 || store.record_views().next().is_some() {
            return Err(Error::InvalidField("graph_store_not_empty"));
        }
        Ok(Self { store })
    }
    pub fn into_store(self) -> S {
        self.store
    }
    pub fn len(&self) -> usize {
        self.store.len()
    }
    pub fn is_empty(&self) -> bool {
        self.store.is_empty()
    }

    fn insert(&mut self, record: Record) -> Result<Inserted, Error> {
        if let Some(existing) = self.get_record(record.id()) {
            return if existing.semantically_eq(&record) {
                Ok(Inserted::AlreadyPresent)
            } else {
                Err(Error::IdConflict)
            };
        }
        self.store.insert_validated(record);
        Ok(Inserted::New)
    }
    pub fn add_artifact(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        draft: ArtifactDraft,
    ) -> Result<Inserted, Error> {
        let span = tracing::debug_span!("woof.add_artifact");
        span.in_scope(|| {
            let result = self.add_artifact_inner(principal, draft);
            trace_insert(&result);
            result
        })
    }
    fn add_artifact_inner(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        draft: ArtifactDraft,
    ) -> Result<Inserted, Error> {
        text(&draft.revision, "revision", 4096)?;
        text(&draft.media_type, "media_type", 256)?;
        if let Some(location) = &draft.location {
            text(location, "location", 4096)?;
        }
        self.insert(Record::Artifact(Artifact {
            draft,
            submitted_by: principal.actor().clone(),
        }))
    }
    pub fn contribute(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        draft: ContributionDraft,
    ) -> Result<Inserted, Error> {
        let span = tracing::debug_span!("woof.contribute");
        span.in_scope(|| {
            let result = self.contribute_inner(principal, draft);
            trace_insert(&result);
            result
        })
    }
    fn contribute_inner(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        draft: ContributionDraft,
    ) -> Result<Inserted, Error> {
        text(&draft.rationale, "rationale", 65536)?;
        fields(&draft.context.conditions)?;
        fields(&draft.payload)?;
        if draft.links.len() > 128 {
            return Err(Error::TooManyLinks);
        }
        if let Some(discussion) = &draft.discussion {
            text(&discussion.system, "discussion_system", 256)?;
            text(&discussion.reference, "discussion_reference", 4096)?;
        }
        // References may arrive later. Schema bodies deliberately remain opaque.
        self.insert(Record::Contribution(Contribution {
            draft,
            author: principal.actor().clone(),
        }))
    }
    /// Changes require present targets so authorship can be checked. A host
    /// importing out-of-order changes must retry after dependencies arrive.
    pub fn change(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        draft: ChangeDraft,
    ) -> Result<Inserted, Error> {
        let span = tracing::debug_span!("woof.change");
        span.in_scope(|| {
            let result = self.change_inner(principal, draft);
            trace_insert(&result);
            result
        })
    }
    fn change_inner(
        &mut self,
        principal: &impl AuthenticatedPrincipal,
        draft: ChangeDraft,
    ) -> Result<Inserted, Error> {
        text(&draft.reason, "reason", 65536)?;
        let candidate = Record::Change(Change {
            draft: draft.clone(),
            author: principal.actor().clone(),
        });
        if let Some(existing) = self.get_record(&draft.id) {
            return if existing.semantically_eq(&candidate) {
                Ok(Inserted::AlreadyPresent)
            } else {
                Err(Error::IdConflict)
            };
        }
        let prior = match self.get_record(&draft.target) {
            Some(RecordView::Contribution(c)) => c,
            Some(_) => return Err(Error::WrongTargetType),
            None => return Err(Error::MissingTarget),
        };
        if prior.contribution_view().author != principal.actor().as_str() {
            return Err(Error::UnauthorizedChange);
        }
        if let ChangeKind::Supersede { replacement } = &draft.kind {
            let next = match self.get_record(replacement) {
                Some(RecordView::Contribution(c)) => c,
                Some(_) => return Err(Error::WrongTargetType),
                None => return Err(Error::MissingTarget),
            };
            if next.contribution_view().author != principal.actor().as_str() {
                return Err(Error::UnauthorizedChange);
            }
            if replacement == &draft.target
                || next.contribution_view().subject != prior.contribution_view().subject
            {
                return Err(Error::InvalidReplacement);
            }
            if self.supersession_reaches(replacement, &draft.target) {
                return Err(Error::SupersessionCycle);
            }
        }
        drop(prior);
        self.insert(candidate)
    }
    fn supersession_reaches(&self, start: &RecordId, target: &RecordId) -> bool {
        let mut pending = vec![start.clone()];
        let mut seen = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if &id == target {
                return true;
            }
            if !seen.insert(id.clone()) {
                continue;
            }
            pending.extend(self.replacement_ids(&id));
        }
        false
    }
    pub fn contributions_about<'a>(&'a self, target: &RecordId) -> Vec<S::Contribution<'a>> {
        self.record_views()
            .filter_map(|r| match r {
                RecordView::Contribution(c) if c.contribution_view().subject == target.as_str() => {
                    Some(c)
                }
                _ => None,
            })
            .collect()
    }
    /// Statements asserting a given relation, preserving record ID order.
    pub fn related<'a>(
        &'a self,
        target: &RecordId,
        relation: &Relation,
    ) -> Vec<S::Contribution<'a>> {
        self.record_views()
            .filter_map(|r| match r {
                RecordView::Contribution(c)
                    if c.links().any(|l| {
                        l.target == target.as_str() && relation_matches(l.relation, relation)
                    }) =>
                {
                    Some(c)
                }
                _ => None,
            })
            .collect()
    }
    pub fn change_views<'a>(&'a self, target: &RecordId) -> Vec<ChangeView<'a>> {
        self.record_views()
            .filter_map(|r| match r {
                RecordView::Change(c) if c.target == target.as_str() => Some(c),
                _ => None,
            })
            .collect()
    }
    pub fn replacement_ids(&self, target: &RecordId) -> Vec<RecordId> {
        self.change_views(target)
            .into_iter()
            .filter_map(|c| match c.kind {
                ChangeKindView::Supersede { replacement } => {
                    Some(RecordId::new(replacement).expect("trusted backend ID"))
                }
                _ => None,
            })
            .collect()
    }
    /// Structural lifecycle only; Active is NOT an endorsement or truth judgment.
    pub fn status(&self, target: &RecordId) -> Result<Status, Error> {
        match self.get_record(target) {
            Some(RecordView::Contribution(_)) => {}
            Some(_) => return Err(Error::WrongTargetType),
            None => return Err(Error::MissingTarget),
        }
        let mut withdrawn = false;
        let mut superseded = false;
        for c in self.change_views(target) {
            match c.kind {
                ChangeKindView::Withdraw => withdrawn = true,
                ChangeKindView::Supersede { .. } => superseded = true,
            }
        }
        Ok(match (withdrawn, superseded) {
            (false, false) => Status::Active,
            (true, false) => Status::Withdrawn,
            (false, true) => Status::Superseded,
            (true, true) => Status::WithdrawnAndSuperseded,
        })
    }
    pub fn unresolved(&self) -> BTreeSet<RecordId> {
        self.record_views()
            .flat_map(|record| record.reference_ids())
            .filter(|id| self.get_record(id).is_none())
            .collect()
    }
    /// Breadth-first outgoing-reference traversal. The node budget includes
    /// missing nodes; max_depth=0 inspects only the root. Hard caps prevent
    /// accidental unbounded walks. References are returned in stable ID order.
    pub fn traverse(
        &self,
        root: &RecordId,
        max_nodes: usize,
        max_depth: usize,
    ) -> Result<Traversal, Error> {
        let span = tracing::debug_span!("woof.traverse", max_nodes, max_depth);
        span.in_scope(|| {
            let result = self.traverse_inner(root, max_nodes, max_depth);
            match &result {
                Ok(walk) => tracing::debug!(
                    outcome = "ok",
                    visited = walk.visited.len(),
                    unresolved = walk.unresolved.len(),
                    truncated = walk.truncated
                ),
                Err(error) => tracing::debug!(outcome = "rejected", error = error_code(error)),
            }
            result
        })
    }
    fn traverse_inner(
        &self,
        root: &RecordId,
        max_nodes: usize,
        max_depth: usize,
    ) -> Result<Traversal, Error> {
        if max_nodes == 0 || max_nodes > 10000 || max_depth > 128 {
            return Err(Error::InvalidTraversalLimit);
        }
        let mut queue = VecDeque::from([(root.clone(), 0)]);
        let mut discovered = BTreeSet::from([root.clone()]);
        let mut result = Traversal {
            visited: vec![],
            unresolved: vec![],
            truncated: false,
        };
        while let Some((id, depth)) = queue.pop_front() {
            if result.visited.len() + result.unresolved.len() >= max_nodes {
                result.truncated = true;
                break;
            }
            match self.get_record(&id) {
                None => result.unresolved.push(id),
                Some(record) => {
                    result.visited.push(id);
                    for next in record.reference_strs() {
                        if discovered.contains(next) {
                            continue;
                        }
                        if depth >= max_depth {
                            result.truncated = true;
                            continue;
                        }
                        // Bound the frontier as well as returned nodes.
                        if discovered.len() >= max_nodes {
                            result.truncated = true;
                            continue;
                        }
                        let next = RecordId::new(next).expect("trusted backend ID");
                        discovered.insert(next.clone());
                        queue.push_back((next, depth + 1));
                    }
                }
            }
        }
        Ok(result)
    }
}

// Only bounded structural codes are observable. Never format caller-owned data,
// principals, IDs, custom relations, schema names, payloads, or error contents.
pub(crate) fn trace_insert(result: &Result<Inserted, Error>) {
    match result {
        Ok(Inserted::New) => tracing::debug!(outcome = "new"),
        Ok(Inserted::AlreadyPresent) => tracing::debug!(outcome = "already_present"),
        Err(error) => tracing::debug!(outcome = "rejected", error = error_code(error)),
    }
}
pub(crate) fn error_code(error: &Error) -> &'static str {
    match error {
        Error::InvalidField(_) => "invalid_field",
        Error::TooManyLinks => "too_many_links",
        Error::IdConflict => "id_conflict",
        Error::MissingTarget => "missing_target",
        Error::WrongTargetType => "wrong_target_type",
        Error::UnauthorizedChange => "unauthorized_change",
        Error::InvalidReplacement => "invalid_replacement",
        Error::SupersessionCycle => "supersession_cycle",
        Error::InvalidTraversalLimit => "invalid_traversal_limit",
        Error::RevisionConflict => "revision_conflict",
        Error::RevisionExhausted => "revision_exhausted",
        Error::MessageRemoved => "message_removed",
    }
}

fn relation_matches(view: RelationView<'_>, owned: &Relation) -> bool {
    match (view, owned) {
        (RelationView::Cites, Relation::Cites)
        | (RelationView::Supports, Relation::Supports)
        | (RelationView::Challenges, Relation::Challenges)
        | (RelationView::RespondsTo, Relation::RespondsTo)
        | (RelationView::DerivedFrom, Relation::DerivedFrom)
        | (RelationView::EvaluatedUnder, Relation::EvaluatedUnder) => true,
        (RelationView::Custom(a), Relation::Custom(b)) => a == b.as_str(),
        _ => false,
    }
}
