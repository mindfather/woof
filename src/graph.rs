use crate::limits::{
  MAX_ARTIFACT_LOCATION_BYTES, MAX_ARTIFACT_REVISION_BYTES,
  MAX_CHANGE_REASON_BYTES, MAX_DISCUSSION_REFERENCE_BYTES,
  MAX_DISCUSSION_SYSTEM_BYTES, MAX_LINKS, MAX_MEDIA_TYPE_BYTES,
  MAX_RATIONALE_BYTES, MAX_TRAVERSAL_DEPTH, MAX_TRAVERSAL_NODES,
};
use crate::model::{fields, text};
use crate::{
  Artifact, ArtifactDraft, AuthenticatedPrincipal, Change, ChangeDraft,
  ChangeKind, ChangeKindView, ChangeView, Contribution, ContributionDraft,
  ContributionRead, Error, GraphRead, Record, RecordId, RecordView, Relation,
  RelationView,
};
use alloc::{
  collections::{BTreeMap, BTreeSet, VecDeque},
  vec,
  vec::Vec,
};

/// Result of inserting an immutable record or appending a new message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inserted {
  /// The record or message was inserted.
  New,
  /// Identical state already exists.
  AlreadyPresent,
}
/// Structural lifecycle state of a contribution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
  /// The contribution has no recorded withdrawal or supersession.
  Active,
  /// The author has withdrawn the contribution.
  Withdrawn,
  /// The author has recorded at least one replacement.
  Superseded,
  /// The author has both withdrawn and superseded the contribution.
  WithdrawnAndSuperseded,
}
/// Result of a bounded breadth-first traversal of outgoing references.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Traversal {
  /// Present nodes in discovery order.
  pub visited: Vec<RecordId>,
  /// Missing nodes in discovery order.
  pub unresolved: Vec<RecordId>,
  /// At least one new node was omitted because a limit was reached.
  pub truncated: bool,
}
/// Exclusively owned in-memory storage for the graph transition engine.
///
/// Reads must be stable and satisfy [`GraphRead`]; the length must agree with
/// iteration. Insertion must preserve every field exactly and finish
/// synchronously. See the [trust boundary](crate#trust-boundary-and-limits).
pub trait GraphStore: GraphRead {
  /// Number of records exposed by [`GraphRead::record_views`].
  fn len(&self) -> usize;
  /// Whether the store contains zero records.
  fn is_empty(&self) -> bool {
    self.len() == 0
  }
  /// Commit an accepted record whose ID is absent from the store.
  fn insert_validated(&mut self, record: Record);
}

/// Default ordered-map storage, retaining the owned model records.
#[derive(Clone, Debug, Default)]
pub struct BTreeGraphStore {
  records: BTreeMap<RecordId, Record>,
}
impl GraphRead for BTreeGraphStore {
  type Contribution<'a> = &'a Contribution;
  fn get_record(
    &self,
    id: &str,
  ) -> Option<RecordView<'_, Self::Contribution<'_>>> {
    self.records.get(id).map(Record::record_view)
  }
  fn record_views(
    &self,
  ) -> impl Iterator<Item = RecordView<'_, Self::Contribution<'_>>> {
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

/// An in-memory contribution graph and visibility partition.
///
/// Records are immutable. The engine applies the same validation and
/// lifecycle rules across storage backends.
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
  /// Create an empty graph using the default ordered-map store.
  pub fn new() -> Self {
    Self::default()
  }
  /// Look up an immutable record in the default store by exact ID.
  pub fn get(&self, id: &RecordId) -> Option<&Record> {
    self.store.records.get(id)
  }
  /// Read the default store's immutable records in ascending ID order.
  pub fn records(&self) -> impl Iterator<Item = &Record> {
    self.store.records.values()
  }
}
impl<S: GraphRead> GraphRead for Graph<S> {
  type Contribution<'a>
    = S::Contribution<'a>
  where
    S: 'a;
  fn get_record(
    &self,
    id: &str,
  ) -> Option<RecordView<'_, Self::Contribution<'_>>> {
    self.store.get_record(id)
  }
  fn record_views(
    &self,
  ) -> impl Iterator<Item = RecordView<'_, Self::Contribution<'_>>> {
    self.store.record_views()
  }
}
impl<S: GraphStore> Graph<S> {
  /// Adopt an empty, exclusively owned store.
  ///
  /// # Errors
  ///
  /// Returns [`Error::StoreNotEmpty`] if the store contains any records.
  pub fn from_empty_store(store: S) -> Result<Self, Error> {
    if !store.is_empty() {
      return Err(Error::StoreNotEmpty);
    }
    Ok(Self { store })
  }
  /// Consume the graph and return its store.
  pub fn into_store(self) -> S {
    self.store
  }
  /// Number of immutable records in the graph.
  pub fn len(&self) -> usize {
    self.store.len()
  }
  /// Whether the graph contains zero records.
  pub fn is_empty(&self) -> bool {
    self.store.is_empty()
  }

  fn insert(&mut self, record: Record) -> Result<Inserted, Error> {
    if let Some(existing) = self.get_record(record.id().as_str()) {
      return if existing.semantically_eq(&record) {
        Ok(Inserted::AlreadyPresent)
      } else {
        Err(Error::IdConflict)
      };
    }
    self.store.insert_validated(record);
    Ok(Inserted::New)
  }
  /// Record an artifact revision attributed to the authenticated submitter.
  ///
  /// # Errors
  ///
  /// Returns [`Error::InvalidField`] for invalid or oversized text and
  /// [`Error::IdConflict`] when the ID names a different record.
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
    text(&draft.revision, "revision", MAX_ARTIFACT_REVISION_BYTES)?;
    text(&draft.media_type, "media_type", MAX_MEDIA_TYPE_BYTES)?;
    if let Some(location) = &draft.location {
      text(location, "location", MAX_ARTIFACT_LOCATION_BYTES)?;
    }
    self.insert(Record::Artifact(Artifact {
      draft,
      submitted_by: principal.actor().clone(),
    }))
  }
  /// Record a contribution attributed to the authenticated author.
  ///
  /// Subjects and link targets may arrive later. The application interprets
  /// the schema payload.
  ///
  /// # Errors
  ///
  /// Returns [`Error::InvalidField`] or [`Error::TooManyLinks`] when data
  /// violates its bounds, or [`Error::IdConflict`] for a different record
  /// with the same ID.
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
    text(&draft.rationale, "rationale", MAX_RATIONALE_BYTES)?;
    fields(&draft.context.conditions)?;
    fields(&draft.payload)?;
    if draft.links.len() > MAX_LINKS {
      return Err(Error::TooManyLinks);
    }
    if let Some(discussion) = &draft.discussion {
      text(
        &discussion.system,
        "discussion_system",
        MAX_DISCUSSION_SYSTEM_BYTES,
      )?;
      text(
        &discussion.reference,
        "discussion_reference",
        MAX_DISCUSSION_REFERENCE_BYTES,
      )?;
    }
    self.insert(Record::Contribution(Contribution {
      draft,
      author: principal.actor().clone(),
    }))
  }
  /// Record a withdrawal or a supersession authorized by the target author.
  ///
  /// Both targets must already exist. Supersession retains the original
  /// contribution and requires a distinct replacement by the same author
  /// about the same subject.
  ///
  /// # Errors
  ///
  /// Returns an error for invalid text, a conflicting ID, missing or
  /// incompatible targets, mismatched authorship or subject, self
  /// replacement, or a supersession cycle.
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
    text(&draft.reason, "reason", MAX_CHANGE_REASON_BYTES)?;
    let author = principal.actor();
    if let Some(existing) = self.get_record(draft.id.as_str()) {
      let candidate = Record::Change(Change {
        draft,
        author: author.clone(),
      });
      return if existing.semantically_eq(&candidate) {
        Ok(Inserted::AlreadyPresent)
      } else {
        Err(Error::IdConflict)
      };
    }
    let prior = match self.get_record(draft.target.as_str()) {
      Some(RecordView::Contribution(c)) => c,
      Some(_) => return Err(Error::WrongTargetType),
      None => return Err(Error::MissingTarget),
    };
    if prior.contribution_view().author != author.as_str() {
      return Err(Error::UnauthorizedChange);
    }
    if let ChangeKind::Supersede { replacement } = &draft.kind {
      let next = match self.get_record(replacement.as_str()) {
        Some(RecordView::Contribution(c)) => c,
        Some(_) => return Err(Error::WrongTargetType),
        None => return Err(Error::MissingTarget),
      };
      if next.contribution_view().author != author.as_str() {
        return Err(Error::UnauthorizedChange);
      }
      if replacement == &draft.target
        || next.contribution_view().subject != prior.contribution_view().subject
      {
        return Err(Error::InvalidReplacement);
      }
      if self.supersession_reaches(replacement.as_str(), draft.target.as_str())
      {
        return Err(Error::SupersessionCycle);
      }
    }
    // Release the read handle before mutating the backing store.
    drop(prior);
    self.store.insert_validated(Record::Change(Change {
      draft,
      author: author.clone(),
    }));
    Ok(Inserted::New)
  }

  fn supersession_reaches<'a>(&'a self, start: &'a str, target: &str) -> bool {
    let mut pending = vec![start];
    let mut seen = BTreeSet::new();
    while let Some(id) = pending.pop() {
      if id == target {
        return true;
      }
      if !seen.insert(id) {
        continue;
      }
      pending.extend(self.replacements_for(id));
    }
    false
  }
  /// Contributions naming the given subject, in ascending record ID order.
  pub fn contributions_about<'a>(
    &'a self,
    target: &RecordId,
  ) -> Vec<S::Contribution<'a>> {
    self
      .record_views()
      .filter_map(|r| match r {
        RecordView::Contribution(c)
          if c.contribution_view().subject == target.as_str() =>
        {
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
    let relation = RelationView::from(relation);
    self
      .record_views()
      .filter_map(|r| match r {
        RecordView::Contribution(c)
          if c
            .links()
            .any(|l| l.target == target.as_str() && l.relation == relation) =>
        {
          Some(c)
        }
        _ => None,
      })
      .collect()
  }
  /// Changes to the target, in ascending change record ID order.
  pub fn change_views<'a>(&'a self, target: &RecordId) -> Vec<ChangeView<'a>> {
    self.changes_for(target.as_str()).collect()
  }

  fn changes_for<'a, 'query>(
    &'a self,
    target: &'query str,
  ) -> impl Iterator<Item = ChangeView<'a>> + 'query
  where
    'a: 'query,
  {
    self.record_views().filter_map(move |r| match r {
      RecordView::Change(c) if c.target == target => Some(c),
      _ => None,
    })
  }

  fn replacements_for<'a>(
    &'a self,
    target: &'a str,
  ) -> impl Iterator<Item = &'a str> + 'a {
    self.changes_for(target).filter_map(|c| match c.kind {
      ChangeKindView::Supersede { replacement } => Some(replacement),
      ChangeKindView::Withdraw => None,
    })
  }
  /// Replacement IDs in ascending order of their supersession records.
  ///
  /// # Panics
  ///
  /// Panics if a custom backend violates the [`GraphRead`] ID invariant.
  pub fn replacement_ids(&self, target: &RecordId) -> Vec<RecordId> {
    self
      .replacements_for(target.as_str())
      .map(|id| id.parse().expect("GraphRead must preserve valid IDs"))
      .collect()
  }
  /// Report the recorded withdrawal and supersession of a contribution.
  ///
  /// # Errors
  ///
  /// Returns [`Error::MissingTarget`] for an absent ID or
  /// [`Error::WrongTargetType`] for an artifact or change record.
  pub fn status(&self, target: &RecordId) -> Result<Status, Error> {
    match self.get_record(target.as_str()) {
      Some(RecordView::Contribution(_)) => {}
      Some(_) => return Err(Error::WrongTargetType),
      None => return Err(Error::MissingTarget),
    }
    let mut withdrawn = false;
    let mut superseded = false;
    for c in self.changes_for(target.as_str()) {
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
  /// Find the distinct IDs referenced by records that are currently absent.
  ///
  /// # Panics
  ///
  /// Panics if a custom backend provides a malformed unresolved ID, violating
  /// the [`GraphRead`] ID invariant.
  pub fn unresolved(&self) -> BTreeSet<RecordId> {
    let mut unresolved = BTreeSet::<RecordId>::new();
    for record in self.record_views() {
      for id in record.reference_strs() {
        if !unresolved.contains(id) && self.get_record(id).is_none() {
          unresolved
            .insert(id.parse().expect("GraphRead must preserve valid IDs"));
        }
      }
    }
    unresolved
  }
  /// Follow outgoing references breadth-first, with each node's references
  /// considered in ascending ID order. The node budget includes missing
  /// records. Depth zero visits only the root.
  ///
  /// # Errors
  ///
  /// Returns [`Error::InvalidLimit`] unless the node budget lies in
  /// `1..=`[`MAX_TRAVERSAL_NODES`] and depth is at most
  /// [`MAX_TRAVERSAL_DEPTH`]. Also returns [`Error::InvalidField`] if a
  /// custom reader supplies a malformed reference ID.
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
        Err(error) => {
          tracing::debug!(outcome = "rejected", error = error_code(error))
        }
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
    if !(1..=MAX_TRAVERSAL_NODES).contains(&max_nodes)
      || max_depth > MAX_TRAVERSAL_DEPTH
    {
      return Err(Error::InvalidLimit);
    }
    let mut queue = VecDeque::from([(root.clone(), 0)]);
    let mut discovered = BTreeSet::from([root.clone()]);
    let mut result = Traversal {
      visited: vec![],
      unresolved: vec![],
      truncated: false,
    };
    while let Some((id, depth)) = queue.pop_front() {
      match self.get_record(id.as_str()) {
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
            let next: RecordId = next.parse()?;
            discovered.insert(next.clone());
            queue.push_back((next, depth + 1));
          }
        }
      }
    }
    Ok(result)
  }
}

// Trace structural codes only; caller-owned text stays private.
pub(crate) fn trace_insert(result: &Result<Inserted, Error>) {
  match result {
    Ok(Inserted::New) => tracing::debug!(outcome = "new"),
    Ok(Inserted::AlreadyPresent) => {
      tracing::debug!(outcome = "already_present")
    }
    Err(error) => {
      tracing::debug!(outcome = "rejected", error = error_code(error))
    }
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
    Error::InvalidLimit => "invalid_limit",
    Error::StoreNotEmpty => "store_not_empty",
    Error::RevisionConflict => "revision_conflict",
    Error::RevisionExhausted => "revision_exhausted",
    Error::MessageRemoved => "message_removed",
  }
}
