//! Single-pass, read-only projections over `woof::Graph`.
//!
//! `GraphIndex` builds borrowed adjacency and decoded-schema tables in one O(R + E)
//! pass so every downstream projection (lineage, applicability, margins, static
//! bundle) runs in local time without repeated full-graph scans or re-decoding.

mod lineage;
mod margin;
mod reasoning;
pub mod types;

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use woof::schema::{
    decode, resolve_references, Answer, AssessmentTarget, ObjectionKind, Resolution, Schema,
};
use woof::{Change, ChangeKind, Contribution, Kind, Record, Relation, Status};

use crate::store::{ArtifactDoc, WorkbenchStore, EXCERPT_SCHEMA};

pub use types::*;

/// Borrowed single-pass index over one snapshot of `WorkbenchStore`.
pub(super) struct GraphIndex<'a> {
    pub(super) store: &'a WorkbenchStore,
    records_by_id: HashMap<&'a str, &'a Record>,
    decoded: HashMap<&'a str, Schema>,
    by_subject: HashMap<&'a str, Vec<&'a Contribution>>,
    by_link_target: HashMap<&'a str, Vec<&'a Contribution>>,
    objections_by_target: HashMap<&'a str, Vec<(&'a Contribution, Option<&'a str>)>>,
    pub(super) lineage_claims: Vec<&'a Contribution>,
    lineage_output_counts: HashMap<&'a str, usize>,
    pub(super) applications_by_reasoning: HashMap<&'a str, Vec<&'a Contribution>>,
    pub(super) dependence_assessments: Vec<&'a Contribution>,
    pub(super) capabilities: Vec<&'a Contribution>,
    pub(super) frames: Vec<&'a Contribution>,
    pub(super) adoptions: Vec<&'a Contribution>,
    changes_by_target: HashMap<&'a str, Vec<&'a Change>>,
    supersedes_by_replacement: HashMap<&'a str, Vec<&'a Change>>,
    statuses: HashMap<&'a str, Status>,
    pub(super) promoted_by_chat_ref: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> GraphIndex<'a> {
    pub(super) fn build(store: &'a WorkbenchStore) -> Self {
        let cap = store.graph.len();
        let mut records_by_id = HashMap::with_capacity(cap);
        let mut decoded = HashMap::new();
        let mut by_subject: HashMap<&'a str, Vec<&'a Contribution>> = HashMap::new();
        let mut by_link_target: HashMap<&'a str, Vec<&'a Contribution>> = HashMap::new();
        let mut objections_by_target: HashMap<&'a str, Vec<(&'a Contribution, Option<&'a str>)>> =
            HashMap::new();
        let mut lineage_claims = Vec::new();
        let mut lineage_output_counts: HashMap<&'a str, usize> = HashMap::new();
        let mut applications_by_reasoning: HashMap<&'a str, Vec<&'a Contribution>> = HashMap::new();
        let mut dependence_assessments = Vec::new();
        let mut capabilities = Vec::new();
        let mut frames = Vec::new();
        let mut adoptions = Vec::new();
        let mut changes_by_target: HashMap<&'a str, Vec<&'a Change>> = HashMap::new();
        let mut supersedes_by_replacement: HashMap<&'a str, Vec<&'a Change>> = HashMap::new();
        let mut promoted_by_chat_ref: HashMap<&'a str, Vec<&'a str>> = HashMap::new();

        for rec in store.graph.records() {
            let id = rec.id().as_str();
            records_by_id.insert(id, rec);

            match rec {
                Record::Artifact(_) => {}
                Record::Contribution(c) => {
                    by_subject
                        .entry(c.data().subject.as_str())
                        .or_default()
                        .push(c);
                    for link in &c.data().links {
                        by_link_target
                            .entry(link.target.as_str())
                            .or_default()
                            .push(c);
                    }
                    if let Some(d) = &c.data().discussion {
                        promoted_by_chat_ref
                            .entry(d.reference.as_str())
                            .or_default()
                            .push(id);
                    }
                    if let Ok(schema) = decode(c) {
                        match &schema {
                            Schema::Objection(_) => {
                                let target_str = c
                                    .data()
                                    .payload
                                    .get("target.record")
                                    .map(String::as_str)
                                    .unwrap_or(c.data().subject.as_str());
                                let part_str =
                                    c.data().payload.get("target.part").map(String::as_str);
                                objections_by_target
                                    .entry(target_str)
                                    .or_default()
                                    .push((c, part_str));
                            }
                            Schema::Lineage(_) => {
                                lineage_claims.push(c);
                                if let Some(out) = c.data().payload.get("output.record") {
                                    *lineage_output_counts.entry(out.as_str()).or_default() += 1;
                                }
                            }
                            Schema::Assessment(ass) => match &ass.target {
                                AssessmentTarget::Application { .. } => {
                                    if let Some(r_str) = c.data().payload.get("target.reasoning") {
                                        applications_by_reasoning
                                            .entry(r_str.as_str())
                                            .or_default()
                                            .push(c);
                                    }
                                }
                                AssessmentTarget::Dependence { .. } => {
                                    dependence_assessments.push(c);
                                }
                                AssessmentTarget::Capability { .. } => {
                                    capabilities.push(c);
                                }
                                AssessmentTarget::Record(_) => {}
                            },
                            Schema::Frame(_) => frames.push(c),
                            Schema::Adoption(_) => adoptions.push(c),
                            Schema::Reasoning(_) => {}
                        }
                        decoded.insert(id, schema);
                    }
                }
                Record::Change(ch) => {
                    changes_by_target
                        .entry(ch.data().target.as_str())
                        .or_default()
                        .push(ch);
                    if let ChangeKind::Supersede { replacement } = &ch.data().kind {
                        supersedes_by_replacement
                            .entry(replacement.as_str())
                            .or_default()
                            .push(ch);
                    }
                }
            }
        }

        let mut statuses = HashMap::with_capacity(cap);
        for (&id, &rec) in &records_by_id {
            if matches!(rec, Record::Contribution(_)) {
                let mut withdrawn = false;
                let mut superseded = false;
                if let Some(changes) = changes_by_target.get(id) {
                    for ch in changes {
                        match ch.data().kind {
                            ChangeKind::Withdraw => withdrawn = true,
                            ChangeKind::Supersede { .. } => superseded = true,
                        }
                    }
                }
                let st = match (withdrawn, superseded) {
                    (false, false) => Status::Active,
                    (true, false) => Status::Withdrawn,
                    (false, true) => Status::Superseded,
                    (true, true) => Status::WithdrawnAndSuperseded,
                };
                statuses.insert(id, st);
            }
        }

        Self {
            store,
            records_by_id,
            decoded,
            by_subject,
            by_link_target,
            objections_by_target,
            lineage_claims,
            lineage_output_counts,
            applications_by_reasoning,
            dependence_assessments,
            capabilities,
            frames,
            adoptions,
            changes_by_target,
            supersedes_by_replacement,
            statuses,
            promoted_by_chat_ref,
        }
    }

    pub(super) fn record(&self, id: &str) -> Option<&'a Record> {
        self.records_by_id.get(id).copied()
    }

    pub(super) fn contribution(&self, id: &str) -> Option<&'a Contribution> {
        match self.record(id)? {
            Record::Contribution(c) => Some(c),
            _ => None,
        }
    }

    pub(super) fn decoded(&self, id: &str) -> Option<&Schema> {
        self.decoded.get(id)
    }

    pub(super) fn by_subject(&self, id: &str) -> &[&'a Contribution] {
        self.by_subject.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    pub(super) fn by_link_target(&self, id: &str) -> &[&'a Contribution] {
        self.by_link_target
            .get(id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub(super) fn objections_for(
        &self,
        target_id: &str,
        part: Option<&str>,
    ) -> Vec<&'a Contribution> {
        self.objections_by_target
            .get(target_id)
            .map(|list| {
                list.iter()
                    .filter_map(|&(c, p)| (p == part).then_some(c))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn lineage_output_count(&self, id: &str) -> usize {
        self.lineage_output_counts.get(id).copied().unwrap_or(0)
    }

    pub(super) fn status(&self, id: &str) -> Option<Status> {
        self.statuses.get(id).copied()
    }

    pub(super) fn status_str(&self, id: &str) -> String {
        self.status(id)
            .map(status_to_string)
            .unwrap_or_else(|| "active".into())
    }

    pub(super) fn outgoing_changes(
        &self,
        target_id: &str,
    ) -> (Vec<RevisionEvent>, Vec<RevisionEvent>) {
        let mut superseded_by = Vec::new();
        let mut withdrawals = Vec::new();
        if let Some(changes) = self.changes_by_target.get(target_id) {
            for ch in changes {
                match &ch.data().kind {
                    ChangeKind::Supersede { replacement } => {
                        superseded_by.push(RevisionEvent {
                            change_id: ch.data().id.as_str().to_string(),
                            author: ch.author().as_str().to_string(),
                            kind: "superseded",
                            reason: ch.data().reason.clone(),
                            related_summary: Some(self.summary_by_id(replacement.as_str())),
                            related_id: Some(replacement.as_str().to_string()),
                        });
                    }
                    ChangeKind::Withdraw => {
                        withdrawals.push(RevisionEvent {
                            change_id: ch.data().id.as_str().to_string(),
                            author: ch.author().as_str().to_string(),
                            kind: "withdrawn",
                            reason: ch.data().reason.clone(),
                            related_id: None,
                            related_summary: None,
                        });
                    }
                }
            }
        }
        (superseded_by, withdrawals)
    }

    pub(super) fn incoming_supersessions(&self, replacement_id: &str) -> Vec<RevisionEvent> {
        self.supersedes_by_replacement
            .get(replacement_id)
            .map(|changes| {
                changes
                    .iter()
                    .map(|ch| {
                        let prev = ch.data().target.as_str();
                        RevisionEvent {
                            change_id: ch.data().id.as_str().to_string(),
                            author: ch.author().as_str().to_string(),
                            kind: "supersedes",
                            reason: ch.data().reason.clone(),
                            related_summary: Some(self.summary_by_id(prev)),
                            related_id: Some(prev.to_string()),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Single-pass BFS over `by_subject` and `by_link_target` up to depth 6.
    pub(super) fn artifact_scope(&self, artifact_id: &'a str) -> BTreeSet<&'a str> {
        let mut scope = BTreeSet::from([artifact_id]);
        let mut queue = VecDeque::from([(artifact_id, 0usize)]);
        while let Some((curr, depth)) = queue.pop_front() {
            if depth >= 6 {
                continue;
            }
            for &c in self
                .by_subject(curr)
                .iter()
                .chain(self.by_link_target(curr))
            {
                let cid = c.data().id.as_str();
                if scope.insert(cid) {
                    queue.push_back((cid, depth + 1));
                }
            }
        }
        scope
    }

    pub(super) fn contribution_scope(&self, focus_id: &'a str) -> BTreeSet<&'a str> {
        let mut scope = BTreeSet::from([focus_id]);
        if let Some(c) = self.contribution(focus_id) {
            scope.insert(c.data().subject.as_str());
            for link in &c.data().links {
                scope.insert(link.target.as_str());
            }
        }
        for &c in self
            .by_subject(focus_id)
            .iter()
            .chain(self.by_link_target(focus_id))
        {
            scope.insert(c.data().id.as_str());
        }
        scope
    }

    pub(super) fn label_by_id(&self, id: &str) -> String {
        self.record(id)
            .map(|r| self.display_title(r))
            .unwrap_or_else(|| humanize_id(id))
    }

    pub(super) fn summary_by_id(&self, id: &str) -> String {
        self.record(id)
            .map(|r| self.record_summary(r))
            .unwrap_or_else(|| "Unresolved reference".into())
    }

    pub(super) fn display_title(&self, rec: &Record) -> String {
        match rec {
            Record::Artifact(a) => self
                .store
                .artifact_docs
                .get(a.data().id.as_str())
                .map(|d: &ArtifactDoc| d.title.clone())
                .unwrap_or_else(|| humanize_id(a.data().id.as_str())),
            Record::Contribution(c) => self.display_title_for_contribution(c),
            Record::Change(ch) => match &ch.data().kind {
                ChangeKind::Withdraw => {
                    format!("Withdrawal of {}", humanize_id(ch.data().target.as_str()))
                }
                ChangeKind::Supersede { .. } => {
                    format!("Revision of {}", humanize_id(ch.data().target.as_str()))
                }
            },
        }
    }

    pub(super) fn display_title_for_contribution(&self, c: &Contribution) -> String {
        if let Some(title) = c.data().payload.get("title") {
            return title.clone();
        }
        if let Some(quote) = c.data().payload.get("quote") {
            let short: String = quote.chars().take(54).collect();
            return if quote.chars().count() > 54 {
                format!("“{short}…”")
            } else {
                format!("“{short}”")
            };
        }
        humanize_id(c.data().id.as_str())
    }

    pub(super) fn record_summary(&self, rec: &Record) -> String {
        match rec {
            Record::Artifact(a) => self
                .store
                .artifact_docs
                .get(a.data().id.as_str())
                .and_then(|d| {
                    d.body_markdown
                        .lines()
                        .find(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
                        .map(|l| l.trim().to_string())
                })
                .unwrap_or_else(|| format!("Artifact revision {}", a.data().revision)),
            Record::Contribution(c) => c.data().rationale.clone(),
            Record::Change(ch) => ch.data().reason.clone(),
        }
    }

    pub(super) fn record_brief(&self, rec: &Record) -> RecordBrief {
        match rec {
            Record::Artifact(a) => RecordBrief {
                id: a.data().id.as_str().to_string(),
                record_type: "artifact",
                kind: None,
                schema: None,
                author: a.submitted_by().as_str().to_string(),
                subject: a.data().subject.as_str().to_string(),
                title: self.display_title(rec),
                summary: self.record_summary(rec),
                status: None,
            },
            Record::Contribution(c) => self.record_brief_for_contribution(c),
            Record::Change(ch) => RecordBrief {
                id: ch.data().id.as_str().to_string(),
                record_type: "change",
                kind: Some(match ch.data().kind {
                    ChangeKind::Withdraw => "withdraw".into(),
                    ChangeKind::Supersede { .. } => "supersede".into(),
                }),
                schema: None,
                author: ch.author().as_str().to_string(),
                subject: ch.data().target.as_str().to_string(),
                title: self.display_title(rec),
                summary: ch.data().reason.clone(),
                status: None,
            },
        }
    }

    pub(super) fn record_brief_for_contribution(&self, c: &Contribution) -> RecordBrief {
        let cid = c.data().id.as_str();
        RecordBrief {
            id: cid.to_string(),
            record_type: "contribution",
            kind: Some(kind_str(c.data().kind).to_string()),
            schema: Some(c.data().schema.as_str().to_string()),
            author: c.author().as_str().to_string(),
            subject: c.data().subject.as_str().to_string(),
            title: self.display_title_for_contribution(c),
            summary: c.data().rationale.clone(),
            status: self.status(cid).map(status_to_string),
        }
    }
}

pub fn project_partition(store: &WorkbenchStore) -> PartitionProjection {
    let idx = GraphIndex::build(store);
    project_partition_with_index(&idx)
}

pub fn project_static_bundle(store: &WorkbenchStore) -> StaticBundleProjection {
    let idx = GraphIndex::build(store);
    let partition = project_partition_with_index(&idx);
    let mut focus_views = BTreeMap::new();
    for rec in store.graph.records() {
        if matches!(rec, Record::Artifact(_) | Record::Contribution(_)) {
            let id = rec.id().as_str();
            if let Some(view) = project_focus_with_index(&idx, id, None) {
                focus_views.insert(id.to_string(), view);
            }
        }
    }
    StaticBundleProjection {
        partition,
        focus_views,
    }
}

pub fn project_focus(
    store: &WorkbenchStore,
    focus_id: &str,
    frame_filter: Option<&str>,
) -> Option<FocusProjection> {
    let idx = GraphIndex::build(store);
    project_focus_with_index(&idx, focus_id, frame_filter)
}

fn project_partition_with_index(idx: &GraphIndex<'_>) -> PartitionProjection {
    let mut artifacts = Vec::new();
    let mut contributions_count = 0;
    let mut changes_count = 0;
    let mut records = Vec::with_capacity(idx.store.graph.len());

    for rec in idx.store.graph.records() {
        records.push(idx.record_brief(rec));
        match rec {
            Record::Artifact(a) => {
                let aid = a.data().id.as_str();
                let doc = idx.store.artifact_docs.get(aid);
                let conv_id = conversation_id_for(aid);
                let active_chat_messages = idx
                    .store
                    .conversations
                    .get(&conv_id)
                    .map(|c| c.len())
                    .unwrap_or(0);
                let scope_ids = idx.artifact_scope(aid);
                let excerpt_count = idx
                    .by_subject(aid)
                    .iter()
                    .filter(|c| c.data().schema.as_str() == EXCERPT_SCHEMA)
                    .count();
                let open_objections = scope_ids
                    .iter()
                    .filter(|&&id| {
                        idx.status(id) == Some(Status::Active)
                            && matches!(idx.decoded(id), Some(Schema::Objection(_)))
                    })
                    .count();
                artifacts.push(ArtifactSummary {
                    id: aid.to_string(),
                    title: doc
                        .map(|d| d.title.clone())
                        .unwrap_or_else(|| humanize_id(aid)),
                    subject: a.data().subject.as_str().to_string(),
                    revision: a.data().revision.clone(),
                    media_type: a.data().media_type.clone(),
                    location: a.data().location.clone(),
                    submitted_by: a.submitted_by().as_str().to_string(),
                    source_note: doc.and_then(|d| d.source_note.clone()),
                    excerpt_count,
                    commentary_count: scope_ids.len().saturating_sub(1),
                    open_objections,
                    active_chat_messages,
                });
            }
            Record::Contribution(_) => contributions_count += 1,
            Record::Change(_) => changes_count += 1,
        }
    }

    let unresolved_references = idx
        .store
        .graph
        .unresolved()
        .into_iter()
        .map(|id| id.as_str().to_string())
        .collect::<Vec<_>>();

    PartitionProjection {
        schema_version: "woof-workbench/v1",
        stats: PartitionStats {
            total_records: idx.store.graph.len(),
            artifacts: artifacts.len(),
            contributions: contributions_count,
            changes: changes_count,
            conversations: idx.store.conversations.len(),
            unresolved_count: unresolved_references.len(),
        },
        personas: idx.store.personas.clone(),
        artifacts,
        frames: reasoning::project_all_frames(idx),
        unresolved_references,
        records,
    }
}

fn project_focus_with_index<'a>(
    idx: &GraphIndex<'a>,
    focus_id: &str,
    frame_filter: Option<&str>,
) -> Option<FocusProjection> {
    let record = idx.record(focus_id)?;
    let focus_key = record.id().as_str();

    let scope_ids = match record {
        Record::Artifact(_) => idx.artifact_scope(focus_key),
        _ => idx.contribution_scope(focus_key),
    };

    let breadcrumbs = build_breadcrumbs(idx, focus_key);
    let center = build_center_view(idx, record);
    let lineage_view = lineage::project_lineage(idx, focus_key, &scope_ids);
    let contexts = reasoning::project_contexts(idx, &scope_ids);
    let frames = reasoning::project_relevant_frames(idx, &scope_ids);
    let reasoning_views = reasoning::project_reasonings(idx, &scope_ids, frame_filter);
    let capabilities = reasoning::project_capabilities(idx, &scope_ids);

    let excerpts = if matches!(record, Record::Artifact(_)) {
        margin::project_excerpts(idx, focus_key, frame_filter)
    } else {
        vec![]
    };

    let excerpt_ids: BTreeSet<&str> = excerpts.iter().map(|e| e.id.as_str()).collect();
    let (commentary, objections, preferences) =
        margin::project_right_margin_items(idx, focus_key, &scope_ids, &excerpt_ids, frame_filter);

    let adoptions = margin::project_adoptions(idx, &scope_ids);
    let predictions_and_outcomes = margin::project_predictions_and_outcomes(idx, &scope_ids);

    let root_artifact_id = breadcrumbs
        .first()
        .map(|b| b.id.as_str())
        .unwrap_or(focus_key);
    let conversation = margin::project_conversation(idx, root_artifact_id);

    Some(FocusProjection {
        focus_id: focus_key.to_string(),
        active_frame_filter: frame_filter.map(str::to_string),
        breadcrumbs,
        center,
        left_margin: LeftMarginProjection {
            lineage: lineage_view,
            contexts,
            frames,
            reasoning_views,
            capabilities,
        },
        right_margin: RightMarginProjection {
            excerpts,
            commentary,
            objections,
            preferences,
        },
        bottom_band: BottomBandProjection {
            adoptions,
            predictions_and_outcomes,
            conversation,
        },
        raw_kernel: build_raw_dump(record),
    })
}

fn build_breadcrumbs(idx: &GraphIndex<'_>, focus_id: &str) -> Vec<Breadcrumb> {
    let mut chain = Vec::new();
    let mut current = focus_id;
    let mut seen = BTreeSet::new();
    while seen.insert(current) {
        let Some(rec) = idx.record(current) else {
            break;
        };
        chain.push(Breadcrumb {
            id: current.to_string(),
            label: idx.display_title(rec),
            record_type: record_type_str(rec),
        });
        match rec {
            Record::Artifact(_) => break,
            Record::Contribution(c) => {
                let next = c.data().subject.as_str();
                if next == current {
                    break;
                }
                current = next;
            }
            Record::Change(ch) => current = ch.data().target.as_str(),
        }
        if chain.len() >= 8 {
            break;
        }
    }
    chain.reverse();
    chain
}

fn build_center_view(idx: &GraphIndex<'_>, record: &Record) -> CenterView {
    match record {
        Record::Artifact(a) => {
            let aid = a.data().id.as_str();
            let doc = idx.store.artifact_docs.get(aid);
            CenterView {
                id: aid.to_string(),
                record_type: "artifact",
                plain_role: "OP".into(),
                title: doc
                    .map(|d| d.title.clone())
                    .unwrap_or_else(|| humanize_id(aid)),
                author: a.submitted_by().as_str().to_string(),
                subject: a.data().subject.as_str().to_string(),
                revision: Some(a.data().revision.clone()),
                location: a.data().location.clone(),
                source_note: doc.and_then(|d| d.source_note.clone()),
                status: None,
                body_markdown: doc.map(|d| d.body_markdown.clone()),
                quote: None,
                quote_section: None,
                rationale: None,
                context_id: None,
                context_conditions: BTreeMap::new(),
                schema_id: None,
                kind: None,
                reasoning: None,
                superseded_by: vec![],
                supersedes: vec![],
                withdrawals: vec![],
                diagnostics: vec![],
                discussion_ref: None,
            }
        }
        Record::Contribution(c) => {
            let cid = c.data().id.as_str();
            let decoded = idx.decoded(cid);
            let diagnostics = decoded
                .and_then(|s| resolve_references(&idx.store.graph, s).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|d| DiagnosticView {
                    field: d.reference.field,
                    target_record: d.reference.anchor.record.as_str().to_string(),
                    target_part: d.reference.anchor.part.map(|p| p.as_str().to_string()),
                    resolution: resolution_str(d.resolution),
                })
                .collect();

            let (superseded_by, withdrawals) = idx.outgoing_changes(cid);
            let supersedes = idx.incoming_supersessions(cid);
            let reasoning_view = if matches!(decoded, Some(Schema::Reasoning(_))) {
                reasoning::project_single_reasoning(idx, c, None)
            } else {
                None
            };

            CenterView {
                id: cid.to_string(),
                record_type: "contribution",
                plain_role: plain_role_for_contribution(c, decoded),
                title: idx.display_title_for_contribution(c),
                author: c.author().as_str().to_string(),
                subject: c.data().subject.as_str().to_string(),
                revision: None,
                location: None,
                source_note: None,
                status: idx.status(cid).map(status_to_string),
                body_markdown: None,
                quote: c.data().payload.get("quote").cloned(),
                quote_section: c.data().payload.get("section").cloned(),
                rationale: Some(c.data().rationale.clone()),
                context_id: Some(c.data().context.id.as_str().to_string()),
                context_conditions: c.data().context.conditions.clone(),
                schema_id: Some(c.data().schema.as_str().to_string()),
                kind: Some(kind_str(c.data().kind).to_string()),
                reasoning: reasoning_view,
                superseded_by,
                supersedes,
                withdrawals,
                diagnostics,
                discussion_ref: c
                    .data()
                    .discussion
                    .as_ref()
                    .map(|d| format!("{}:{}", d.system, d.reference)),
            }
        }
        Record::Change(ch) => CenterView {
            id: ch.data().id.as_str().to_string(),
            record_type: "change",
            plain_role: "Revision".into(),
            title: idx.display_title(record),
            author: ch.author().as_str().to_string(),
            subject: ch.data().target.as_str().to_string(),
            revision: None,
            location: None,
            source_note: None,
            status: None,
            body_markdown: None,
            quote: None,
            quote_section: None,
            rationale: Some(ch.data().reason.clone()),
            context_id: None,
            context_conditions: BTreeMap::new(),
            schema_id: None,
            kind: None,
            reasoning: None,
            superseded_by: vec![],
            supersedes: vec![],
            withdrawals: vec![],
            diagnostics: vec![],
            discussion_ref: None,
        },
    }
}

fn build_raw_dump(rec: &Record) -> RawKernelDump {
    match rec {
        Record::Artifact(a) => RawKernelDump {
            record_id: a.data().id.as_str().to_string(),
            schema: None,
            kind: Some("artifact".into()),
            context_id: None,
            conditions: BTreeMap::new(),
            payload: BTreeMap::from([
                ("subject".into(), a.data().subject.as_str().to_string()),
                ("revision".into(), a.data().revision.clone()),
                ("media_type".into(), a.data().media_type.clone()),
            ]),
            links: vec![],
        },
        Record::Contribution(c) => RawKernelDump {
            record_id: c.data().id.as_str().to_string(),
            schema: Some(c.data().schema.as_str().to_string()),
            kind: Some(kind_str(c.data().kind).to_string()),
            context_id: Some(c.data().context.id.as_str().to_string()),
            conditions: c.data().context.conditions.clone(),
            payload: c.data().payload.clone(),
            links: c
                .data()
                .links
                .iter()
                .map(|l| (format!("{:?}", l.relation), l.target.as_str().to_string()))
                .collect(),
        },
        Record::Change(ch) => RawKernelDump {
            record_id: ch.data().id.as_str().to_string(),
            schema: None,
            kind: Some("change".into()),
            context_id: None,
            conditions: BTreeMap::new(),
            payload: BTreeMap::from([
                ("target".into(), ch.data().target.as_str().to_string()),
                ("kind".into(), format!("{:?}", ch.data().kind)),
            ]),
            links: vec![],
        },
    }
}

pub fn conversation_id_for(artifact_id: &str) -> String {
    let suffix = artifact_id
        .split_once(':')
        .map(|(_, local)| local)
        .unwrap_or(artifact_id);
    format!("room:{suffix}")
}

pub(super) fn matches_frame_filter(idx: &GraphIndex<'_>, c: &Contribution, frame_id: &str) -> bool {
    let decoded = idx.decoded(c.data().id.as_str());
    if extract_frame_id(c, decoded).as_deref() == Some(frame_id) {
        return true;
    }
    if c.data()
        .context
        .conditions
        .get("active_frame")
        .map(String::as_str)
        == Some(frame_id)
    {
        return true;
    }
    c.data().kind == Kind::Observation || matches!(decoded, Some(Schema::Objection(_)))
}

pub(super) fn extract_frame_id(c: &Contribution, decoded: Option<&Schema>) -> Option<String> {
    match decoded {
        Some(Schema::Reasoning(r)) => r.frame.as_ref().map(|f| f.as_str().to_string()),
        Some(Schema::Assessment(a)) => a.frame.as_ref().map(|f| f.as_str().to_string()),
        Some(Schema::Adoption(a)) => a.frame.as_ref().map(|f| f.as_str().to_string()),
        _ => {
            if let Some(f) = c.data().payload.get("frame") {
                return Some(f.clone());
            }
            c.data()
                .links
                .iter()
                .find(|l| l.relation == Relation::EvaluatedUnder)
                .map(|l| l.target.as_str().to_string())
        }
    }
}

pub(super) fn record_author(rec: &Record) -> String {
    match rec {
        Record::Artifact(a) => a.submitted_by().as_str().to_string(),
        Record::Contribution(c) => c.author().as_str().to_string(),
        Record::Change(ch) => ch.author().as_str().to_string(),
    }
}

fn record_type_str(rec: &Record) -> &'static str {
    match rec {
        Record::Artifact(_) => "artifact",
        Record::Contribution(_) => "contribution",
        Record::Change(_) => "change",
    }
}

pub fn humanize_id(id: &str) -> String {
    let local = id.split_once(':').map(|(_, r)| r).unwrap_or(id);
    local
        .replace(['-', '_', '/'], " ")
        .split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn plain_role_for_contribution(c: &Contribution, decoded: Option<&Schema>) -> String {
    if c.data().schema.as_str() == EXCERPT_SCHEMA {
        return "Quote".into();
    }
    match decoded {
        Some(Schema::Reasoning(_)) => "Argument".into(),
        Some(Schema::Assessment(_)) => "Check".into(),
        Some(Schema::Objection(o)) => format!("Objection — {}", objection_plain(&o.issue)),
        Some(Schema::Lineage(_)) => "Source Link".into(),
        Some(Schema::Frame(_)) => "Standard".into(),
        Some(Schema::Adoption(_)) => "Decision".into(),
        None => kind_plain(c.data().kind).to_string(),
    }
}

fn status_to_string(s: Status) -> String {
    match s {
        Status::Active => "active".into(),
        Status::Withdrawn => "withdrawn".into(),
        Status::Superseded => "superseded".into(),
        Status::WithdrawnAndSuperseded => "withdrawn_and_superseded".into(),
    }
}

pub(super) fn kind_str(k: Kind) -> &'static str {
    match k {
        Kind::Observation => "observation",
        Kind::Interpretation => "interpretation",
        Kind::Preference => "preference",
        Kind::Recommendation => "recommendation",
        Kind::Decision => "decision",
        Kind::Prediction => "prediction",
        Kind::Outcome => "outcome",
        Kind::Assessment => "assessment",
    }
}

pub(super) fn kind_plain(k: Kind) -> &'static str {
    match k {
        Kind::Observation => "Observation",
        Kind::Interpretation => "Note",
        Kind::Preference => "Taste / Goal",
        Kind::Recommendation => "Take",
        Kind::Decision => "Decision",
        Kind::Prediction => "Prediction",
        Kind::Outcome => "Outcome",
        Kind::Assessment => "Check",
    }
}

pub(super) fn answer_token(a: Answer) -> &'static str {
    match a {
        Answer::Affirmed => "affirmed",
        Answer::Denied => "denied",
        Answer::Undetermined => "undetermined",
        Answer::OutsideScope => "outside_scope",
    }
}

pub(super) fn answer_plain(a: Answer) -> &'static str {
    match a {
        Answer::Affirmed => "Holds",
        Answer::Denied => "No",
        Answer::Undetermined => "Unknown",
        Answer::OutsideScope => "Out of scope",
    }
}

pub(super) fn objection_plain(k: &ObjectionKind) -> &'static str {
    match k {
        ObjectionKind::PremiseNotEstablished => "Unproven",
        ObjectionKind::InferenceUnsupported => "Doesn't follow",
        ObjectionKind::Inapplicable => "Doesn't apply",
        ObjectionKind::Misattributed => "Wrong source",
        ObjectionKind::CounterEvidence => "Counter-evidence",
        ObjectionKind::Other(_) => "Objection",
    }
}

fn resolution_str(r: Resolution) -> &'static str {
    match r {
        Resolution::Present => "present",
        Resolution::MissingRecord => "missing_record",
        Resolution::WrongRecordKind => "wrong_record_kind",
        Resolution::UnsupportedSchema => "unsupported_schema",
        Resolution::MalformedSchema => "malformed_schema",
        Resolution::MissingPart => "missing_part",
        Resolution::WrongSchema => "wrong_schema",
    }
}
