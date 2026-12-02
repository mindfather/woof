//! Pure Tier-2 read-side epistemic projections over `woof::Graph` (`GraphRead`).
//! Never mutates graph state, never invents truth verdicts, and keeps uncertainty,
//! conflict, lineage limits, and taste-vs-competence distinctions explicit.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::Serialize;
use woof::schema::{
    decode, resolve_references, Answer, AssessmentTarget, ClauseRole, FrameRole, ObjectionKind,
    Resolution, Schema, SourceRole,
};
use woof::{ChangeKind, Contribution, Graph, Kind, Record, RecordId, Relation, Status};

use crate::store::{ArtifactDoc, PersonaInfo, WorkbenchStore, EXCERPT_SCHEMA, PREFERENCE_SCHEMA};

#[derive(Clone, Debug, Serialize)]
pub struct PartitionProjection {
    pub schema_version: &'static str,
    pub stats: PartitionStats,
    pub personas: Vec<PersonaInfo>,
    pub artifacts: Vec<ArtifactSummary>,
    pub frames: Vec<FrameProjection>,
    pub unresolved_references: Vec<String>,
    pub records: Vec<RecordBrief>,
    pub focus_views: BTreeMap<String, FocusProjection>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartitionStats {
    pub total_records: usize,
    pub artifacts: usize,
    pub contributions: usize,
    pub changes: usize,
    pub conversations: usize,
    pub unresolved_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct ArtifactSummary {
    pub id: String,
    pub title: String,
    pub subject: String,
    pub revision: String,
    pub media_type: String,
    pub location: Option<String>,
    pub submitted_by: String,
    pub source_note: Option<String>,
    pub excerpt_count: usize,
    pub commentary_count: usize,
    pub open_objections: usize,
    pub active_chat_messages: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct RecordBrief {
    pub id: String,
    pub record_type: &'static str,
    pub kind: Option<String>,
    pub schema: Option<String>,
    pub author: String,
    pub subject: String,
    pub title: String,
    pub summary: String,
    pub status: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Breadcrumb {
    pub id: String,
    pub label: String,
    pub record_type: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct RevisionEvent {
    pub change_id: String,
    pub author: String,
    pub kind: &'static str,
    pub reason: String,
    pub related_id: Option<String>,
    pub related_summary: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiagnosticView {
    pub field: String,
    pub target_record: String,
    pub target_part: Option<String>,
    pub resolution: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct CenterView {
    pub id: String,
    pub record_type: &'static str,
    pub plain_role: String,
    pub title: String,
    pub author: String,
    pub subject: String,
    pub revision: Option<String>,
    pub location: Option<String>,
    pub source_note: Option<String>,
    pub status: Option<String>,
    pub body_markdown: Option<String>,
    pub quote: Option<String>,
    pub quote_section: Option<String>,
    pub rationale: Option<String>,
    pub context_id: Option<String>,
    pub context_conditions: BTreeMap<String, String>,
    pub schema_id: Option<String>,
    pub kind: Option<String>,
    pub reasoning: Option<ReasoningProjection>,
    pub superseded_by: Vec<RevisionEvent>,
    pub supersedes: Vec<RevisionEvent>,
    pub withdrawals: Vec<RevisionEvent>,
    pub diagnostics: Vec<DiagnosticView>,
    pub discussion_ref: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LineageEdgeView {
    pub claim_id: String,
    pub claimed_by: String,
    pub output_id: String,
    pub output_label: String,
    pub source_id: String,
    pub source_label: String,
    pub role: &'static str,
    pub role_plain: &'static str,
    pub rationale: String,
    pub status: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CollapsedOriginGroup {
    pub origin_id: String,
    pub origin_label: String,
    pub origin_summary: String,
    pub origin_author: Option<String>,
    pub collapsed_reports: Vec<RecordBrief>,
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct DependenceView {
    pub id: String,
    pub author: String,
    pub left_id: String,
    pub left_label: String,
    pub right_id: String,
    pub right_label: String,
    pub for_claim_id: String,
    pub for_claim_label: String,
    pub answer: &'static str,
    pub answer_plain: &'static str,
    pub rationale: String,
    pub status: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct LineageProjection {
    pub collapsed_origins: Vec<CollapsedOriginGroup>,
    pub edges: Vec<LineageEdgeView>,
    pub dependence_assessments: Vec<DependenceView>,
    pub cycle_detected: bool,
    pub truncated: bool,
    pub unresolved_sources: Vec<String>,
    pub epistemic_note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ContextSnapshotView {
    pub context_id: String,
    pub conditions: BTreeMap<String, String>,
    pub record_ids: Vec<String>,
    pub shares_id_with_different_conditions: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct FrameEntryView {
    pub id: String,
    pub role: &'static str,
    pub role_plain: &'static str,
    pub definition_id: String,
    pub definition_label: String,
    pub definition_text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct FrameProjection {
    pub id: String,
    pub title: String,
    pub author: String,
    pub community_id: String,
    pub community_label: String,
    pub rationale: String,
    pub status: String,
    pub entries: Vec<FrameEntryView>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ClauseAssessmentEntry {
    pub id: String,
    pub author: String,
    pub answer: &'static str,
    pub answer_plain: &'static str,
    pub frame_id: Option<String>,
    pub rationale: String,
    pub status: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CaseClauseStatus {
    pub slot_id: String,
    pub role: &'static str,
    pub role_plain: &'static str,
    pub claim_id: String,
    pub claim_label: String,
    pub claim_text: String,
    pub state_summary: &'static str,
    pub assessments: Vec<ClauseAssessmentEntry>,
    pub objections: Vec<MarginItem>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CaseApplicabilityView {
    pub case_id: String,
    pub case_label: String,
    pub case_summary: String,
    pub whole_rule_assessments: Vec<ClauseAssessmentEntry>,
    pub clauses: Vec<CaseClauseStatus>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReasoningProjection {
    pub id: String,
    pub title: String,
    pub author: String,
    pub status: String,
    pub rationale: String,
    pub conclusion_id: String,
    pub conclusion_label: String,
    pub conclusion_text: String,
    pub method_id: String,
    pub method_label: String,
    pub frame_id: Option<String>,
    pub frame_label: Option<String>,
    pub cases: Vec<CaseApplicabilityView>,
    pub objections: Vec<MarginItem>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CapabilityProjection {
    pub id: String,
    pub assessor: String,
    pub assessed_actor: String,
    pub task_id: String,
    pub task_label: String,
    pub answer: &'static str,
    pub answer_plain: &'static str,
    pub method_label: String,
    pub rationale: String,
    pub status: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct MarginItem {
    pub id: String,
    pub plain_badge: String,
    pub category: &'static str,
    pub kind: String,
    pub schema: String,
    pub author: String,
    pub subject: String,
    pub target_id: String,
    pub target_part: Option<String>,
    pub title: String,
    pub rationale: String,
    pub issue_plain: Option<String>,
    pub frame_id: Option<String>,
    pub frame_label: Option<String>,
    pub goal_label: Option<String>,
    pub status: String,
    pub context_id: String,
    pub context_conditions: BTreeMap<String, String>,
    pub discussion_ref: Option<String>,
    pub superseded_by: Vec<RevisionEvent>,
    pub withdrawals: Vec<RevisionEvent>,
    pub nested_items: Vec<MarginItem>,
    pub deeper_count: usize,
    pub lineage_root_count: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExcerptProjection {
    pub id: String,
    pub author: String,
    pub artifact_id: String,
    pub quote: String,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub section: Option<String>,
    pub status: String,
    pub notes: Vec<MarginItem>,
    pub objections: Vec<MarginItem>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AdoptionProjection {
    pub id: String,
    pub author: String,
    pub status: String,
    pub rationale: String,
    pub selected: RecordBrief,
    pub process: RecordBrief,
    pub frame: Option<RecordBrief>,
    pub considered: Vec<RecordBrief>,
    pub dissent: Vec<RecordBrief>,
    pub review_when: Vec<RecordBrief>,
    pub related_predictions: Vec<RecordBrief>,
    pub related_outcomes: Vec<RecordBrief>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ChatMessageView {
    pub id: String,
    pub author: String,
    pub body: Option<String>,
    pub reply_to: Option<String>,
    pub revision: u64,
    pub promoted_to: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ConversationProjection {
    pub conversation_id: String,
    pub messages: Vec<ChatMessageView>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RawKernelDump {
    pub record_id: String,
    pub schema: Option<String>,
    pub kind: Option<String>,
    pub context_id: Option<String>,
    pub conditions: BTreeMap<String, String>,
    pub payload: BTreeMap<String, String>,
    pub links: Vec<(String, String)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FocusProjection {
    pub focus_id: String,
    pub active_frame_filter: Option<String>,
    pub breadcrumbs: Vec<Breadcrumb>,
    pub center: CenterView,
    pub left_margin: LeftMarginProjection,
    pub right_margin: RightMarginProjection,
    pub bottom_band: BottomBandProjection,
    pub raw_kernel: RawKernelDump,
}

#[derive(Clone, Debug, Serialize)]
pub struct LeftMarginProjection {
    pub lineage: LineageProjection,
    pub contexts: Vec<ContextSnapshotView>,
    pub frames: Vec<FrameProjection>,
    pub reasoning_views: Vec<ReasoningProjection>,
    pub capabilities: Vec<CapabilityProjection>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RightMarginProjection {
    pub excerpts: Vec<ExcerptProjection>,
    pub commentary: Vec<MarginItem>,
    pub objections: Vec<MarginItem>,
    pub preferences: Vec<MarginItem>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BottomBandProjection {
    pub adoptions: Vec<AdoptionProjection>,
    pub predictions_and_outcomes: Vec<RecordBrief>,
    pub conversation: ConversationProjection,
}

pub fn project_partition(store: &WorkbenchStore) -> PartitionProjection {
    let mut artifacts = Vec::new();
    let mut artifact_ids = Vec::new();
    let mut contributions_count = 0;
    let mut changes_count = 0;
    let mut records = Vec::new();

    for rec in store.graph.records() {
        records.push(record_brief(store, rec));
        match rec {
            Record::Artifact(a) => {
                artifact_ids.push(a.data().id.as_str().to_string());
                let aid = a.data().id.as_str();
                let doc = store.artifact_docs.get(aid);
                let conv_id = conversation_id_for(aid);
                let active_chat_messages = store
                    .conversations
                    .get(&conv_id)
                    .map(|c| c.len())
                    .unwrap_or(0);
                let scope_ids = collect_artifact_scope_ids(&store.graph, aid);
                let excerpt_count = store
                    .graph
                    .records()
                    .filter(|r| matches!(r, Record::Contribution(c) if c.data().schema.as_str() == EXCERPT_SCHEMA && c.data().subject.as_str() == aid))
                    .count();
                let open_objections = store
                    .graph
                    .records()
                    .filter(|r| match r {
                        Record::Contribution(c) => {
                            let is_active = store.graph.status(&c.data().id) == Ok(Status::Active);
                            is_active
                                && matches!(decode(c), Ok(Schema::Objection(o)) if scope_ids.contains(o.target.record.as_str()))
                        }
                        _ => false,
                    })
                    .count();
                let commentary_count = scope_ids.len().saturating_sub(1);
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
                    commentary_count,
                    open_objections,
                    active_chat_messages,
                });
            }
            Record::Contribution(_) => contributions_count += 1,
            Record::Change(_) => changes_count += 1,
        }
    }

    let frames = project_all_frames(store);
    let unresolved_references = store
        .graph
        .unresolved()
        .into_iter()
        .map(|id| id.as_str().to_string())
        .collect::<Vec<_>>();

    // Pre-build focus views for every artifact AND every contribution so static HTML exports work offline
    // even when the reader clicks "Center this note" on any margin note!
    let mut focus_views = BTreeMap::new();
    for rec in store.graph.records() {
        if matches!(rec, Record::Artifact(_) | Record::Contribution(_)) {
            let id = rec.id().as_str();
            if let Some(view) = project_focus(store, id, None) {
                focus_views.insert(id.to_string(), view);
            }
        }
    }

    PartitionProjection {
        schema_version: "woof-workbench/v1",
        stats: PartitionStats {
            total_records: store.graph.len(),
            artifacts: artifacts.len(),
            contributions: contributions_count,
            changes: changes_count,
            conversations: store.conversations.len(),
            unresolved_count: unresolved_references.len(),
        },
        personas: store.personas.clone(),
        artifacts,
        frames,
        unresolved_references,
        records,
        focus_views,
    }
}

pub fn project_focus(
    store: &WorkbenchStore,
    focus_id: &str,
    frame_filter: Option<&str>,
) -> Option<FocusProjection> {
    let rid = RecordId::new(focus_id).ok()?;
    let record = store.graph.get(&rid)?;

    let scope_ids = match record {
        Record::Artifact(_) => collect_artifact_scope_ids(&store.graph, focus_id),
        _ => collect_contribution_scope_ids(&store.graph, focus_id),
    };

    let breadcrumbs = build_breadcrumbs(store, focus_id);
    let center = build_center_view(store, record);
    let lineage = project_lineage(store, focus_id, &scope_ids);
    let contexts = project_contexts(store, &scope_ids);
    let frames = project_relevant_frames(store, &scope_ids);
    let reasoning_views = project_reasonings(store, &scope_ids, frame_filter);
    let capabilities = project_capabilities(store, &scope_ids);

    let excerpts = if matches!(record, Record::Artifact(_)) {
        project_excerpts(store, focus_id, frame_filter)
    } else {
        vec![]
    };

    let excerpt_ids: BTreeSet<String> = excerpts.iter().map(|e| e.id.clone()).collect();
    let (commentary, objections, preferences) =
        project_right_margin_items(store, focus_id, &scope_ids, &excerpt_ids, frame_filter);

    let adoptions = project_adoptions(store, &scope_ids);
    let predictions_and_outcomes = project_predictions_and_outcomes(store, &scope_ids);

    // Pick the parent artifact's ephemeral conversation room when centered on a child note.
    let root_artifact_id = breadcrumbs
        .first()
        .map(|b| b.id.as_str())
        .unwrap_or(focus_id);
    let conversation = project_conversation(store, root_artifact_id);
    let raw_kernel = build_raw_dump(record);

    Some(FocusProjection {
        focus_id: focus_id.to_string(),
        active_frame_filter: frame_filter.map(str::to_string),
        breadcrumbs,
        center,
        left_margin: LeftMarginProjection {
            lineage,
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
        raw_kernel,
    })
}

fn collect_artifact_scope_ids(graph: &Graph, artifact_id: &str) -> BTreeSet<String> {
    let mut scope = BTreeSet::new();
    scope.insert(artifact_id.to_string());
    // Fixed-point expansion over direct subject/link membership within this artifact's workspace.
    let mut changed = true;
    let mut passes = 0;
    while changed && passes < 6 {
        changed = false;
        passes += 1;
        for rec in graph.records() {
            if let Record::Contribution(c) = rec {
                let id = c.data().id.as_str();
                if scope.contains(id) {
                    continue;
                }
                let subject_in = scope.contains(c.data().subject.as_str());
                let links_in = c
                    .data()
                    .links
                    .iter()
                    .any(|l| scope.contains(l.target.as_str()));
                if subject_in || links_in {
                    scope.insert(id.to_string());
                    changed = true;
                }
            }
        }
    }
    scope
}

fn collect_contribution_scope_ids(graph: &Graph, focus_id: &str) -> BTreeSet<String> {
    let mut scope = BTreeSet::new();
    scope.insert(focus_id.to_string());
    if let Ok(rid) = RecordId::new(focus_id) {
        if let Some(Record::Contribution(c)) = graph.get(&rid) {
            scope.insert(c.data().subject.as_str().to_string());
            for link in &c.data().links {
                scope.insert(link.target.as_str().to_string());
            }
        }
    }
    for rec in graph.records() {
        if let Record::Contribution(c) = rec {
            let hits_focus = c.data().subject.as_str() == focus_id
                || c.data().links.iter().any(|l| l.target.as_str() == focus_id);
            if hits_focus {
                scope.insert(c.data().id.as_str().to_string());
            }
        }
    }
    scope
}

fn build_breadcrumbs(store: &WorkbenchStore, focus_id: &str) -> Vec<Breadcrumb> {
    let mut chain = Vec::new();
    let mut current = focus_id.to_string();
    let mut seen = BTreeSet::new();
    while seen.insert(current.clone()) {
        let Ok(rid) = RecordId::new(&current) else {
            break;
        };
        let Some(rec) = store.graph.get(&rid) else {
            break;
        };
        chain.push(Breadcrumb {
            id: current.clone(),
            label: display_title(store, rec),
            record_type: record_type_str(rec),
        });
        match rec {
            Record::Artifact(_) => break,
            Record::Contribution(c) => {
                let next = c.data().subject.as_str().to_string();
                if next == current {
                    break;
                }
                current = next;
            }
            Record::Change(ch) => {
                current = ch.data().target.as_str().to_string();
            }
        }
        if chain.len() >= 8 {
            break;
        }
    }
    chain.reverse();
    chain
}

fn build_center_view(store: &WorkbenchStore, record: &Record) -> CenterView {
    match record {
        Record::Artifact(a) => {
            let aid = a.data().id.as_str();
            let doc = store.artifact_docs.get(aid);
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
            let status = store.graph.status(&c.data().id).ok().map(status_str);
            let decoded = decode(c).ok();
            let diagnostics = decoded
                .as_ref()
                .and_then(|s| resolve_references(&store.graph, s).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|d| DiagnosticView {
                    field: d.reference.field,
                    target_record: d.reference.anchor.record.as_str().to_string(),
                    target_part: d.reference.anchor.part.map(|p| p.as_str().to_string()),
                    resolution: resolution_str(d.resolution),
                })
                .collect();

            let (superseded_by, withdrawals) = outgoing_changes_for(store, &c.data().id);
            let supersedes = incoming_supersessions_for(store, cid);
            let reasoning = if matches!(decoded, Some(Schema::Reasoning(_))) {
                project_single_reasoning(store, c, None)
            } else {
                None
            };

            CenterView {
                id: cid.to_string(),
                record_type: "contribution",
                plain_role: plain_role_for_contribution(c, decoded.as_ref()),
                title: display_title(store, record),
                author: c.author().as_str().to_string(),
                subject: c.data().subject.as_str().to_string(),
                revision: None,
                location: None,
                source_note: None,
                status,
                body_markdown: None,
                quote: c.data().payload.get("quote").cloned(),
                quote_section: c.data().payload.get("section").cloned(),
                rationale: Some(c.data().rationale.clone()),
                context_id: Some(c.data().context.id.as_str().to_string()),
                context_conditions: c.data().context.conditions.clone(),
                schema_id: Some(c.data().schema.as_str().to_string()),
                kind: Some(kind_str(c.data().kind).to_string()),
                reasoning,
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
            title: display_title(store, record),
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

/// Bounded lineage collapse: traces LineageV1 claims and DerivedFrom edges
/// back to upstream origins without ever inferring statistical independence from missing paths.
fn project_lineage(
    store: &WorkbenchStore,
    focus_id: &str,
    scope_ids: &BTreeSet<String>,
) -> LineageProjection {
    let mut edges = Vec::new();
    let mut outgoing_sources: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut dependence_assessments = Vec::new();

    for rec in store.graph.records() {
        let Record::Contribution(c) = rec else {
            continue;
        };
        let status = store
            .graph
            .status(&c.data().id)
            .ok()
            .map(status_str)
            .unwrap_or_else(|| "active".into());
        match decode(c) {
            Ok(Schema::Lineage(lin)) => {
                let output = lin.output.as_str().to_string();
                let relevant = scope_ids.contains(&output)
                    || scope_ids.contains(c.data().id.as_str())
                    || lin
                        .inputs
                        .iter()
                        .any(|i| scope_ids.contains(i.source.as_str()));
                if !relevant {
                    continue;
                }
                for input in &lin.inputs {
                    let src = input.source.as_str().to_string();
                    outgoing_sources
                        .entry(output.clone())
                        .or_default()
                        .push(src.clone());
                    edges.push(LineageEdgeView {
                        claim_id: c.data().id.as_str().to_string(),
                        claimed_by: c.author().as_str().to_string(),
                        output_id: output.clone(),
                        output_label: label_by_id(store, &output),
                        source_id: src.clone(),
                        source_label: label_by_id(store, &src),
                        role: source_role_token(input.role),
                        role_plain: source_role_plain(input.role),
                        rationale: c.data().rationale.clone(),
                        status: status.clone(),
                    });
                }
            }
            Ok(Schema::Assessment(ass)) => {
                if let AssessmentTarget::Dependence {
                    left,
                    right,
                    for_claim,
                } = &ass.target
                {
                    let relevant = scope_ids.contains(left.as_str())
                        || scope_ids.contains(right.as_str())
                        || scope_ids.contains(for_claim.as_str());
                    if relevant {
                        dependence_assessments.push(DependenceView {
                            id: c.data().id.as_str().to_string(),
                            author: c.author().as_str().to_string(),
                            left_id: left.as_str().to_string(),
                            left_label: label_by_id(store, left.as_str()),
                            right_id: right.as_str().to_string(),
                            right_label: label_by_id(store, right.as_str()),
                            for_claim_id: for_claim.as_str().to_string(),
                            for_claim_label: label_by_id(store, for_claim.as_str()),
                            answer: answer_token(ass.answer),
                            answer_plain: answer_plain(ass.answer),
                            rationale: c.data().rationale.clone(),
                            status: status.clone(),
                        });
                    }
                }
            }
            _ => {
                for link in &c.data().links {
                    if link.relation == Relation::DerivedFrom {
                        let out = c.data().id.as_str().to_string();
                        let src = link.target.as_str().to_string();
                        if scope_ids.contains(&out) || scope_ids.contains(&src) {
                            outgoing_sources
                                .entry(out.clone())
                                .or_default()
                                .push(src.clone());
                            edges.push(LineageEdgeView {
                                claim_id: out.clone(),
                                claimed_by: c.author().as_str().to_string(),
                                output_id: out.clone(),
                                output_label: label_by_id(store, &out),
                                source_id: src.clone(),
                                source_label: label_by_id(store, &src),
                                role: "derived_from",
                                role_plain: "derived from",
                                rationale: c.data().rationale.clone(),
                                status: status.clone(),
                            });
                        }
                    }
                }
            }
        }
    }

    // Walk bounded upstream chains for every output in the lineage graph to collapse shared roots.
    let mut cycle_detected = false;
    let mut truncated = false;
    let mut unresolved_sources = BTreeSet::new();
    let mut root_to_reports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    const MAX_DEPTH: usize = 8;
    const MAX_VISITS: usize = 128;

    let candidate_outputs: BTreeSet<String> = outgoing_sources
        .keys()
        .cloned()
        .chain(std::iter::once(focus_id.to_string()))
        .collect();

    for output in candidate_outputs {
        if !outgoing_sources.contains_key(&output) {
            continue;
        }
        let mut queue = VecDeque::from([(output.clone(), 0usize)]);
        let mut visited = BTreeSet::from([output.clone()]);
        let mut steps = 0usize;

        while let Some((node, depth)) = queue.pop_front() {
            steps += 1;
            if steps > MAX_VISITS {
                truncated = true;
                break;
            }
            if let Some(parents) = outgoing_sources.get(&node) {
                if depth >= MAX_DEPTH {
                    truncated = true;
                    continue;
                }
                for parent in parents {
                    if parent == &node || visited.contains(parent) {
                        cycle_detected = true;
                        continue;
                    }
                    visited.insert(parent.clone());
                    if RecordId::new(parent)
                        .ok()
                        .and_then(|rid| store.graph.get(&rid))
                        .is_none()
                    {
                        unresolved_sources.insert(parent.clone());
                    }
                    queue.push_back((parent.clone(), depth + 1));
                }
            } else if node != output {
                root_to_reports
                    .entry(node)
                    .or_default()
                    .insert(output.clone());
            }
        }
    }

    let mut collapsed_origins = Vec::new();
    for (origin_id, reports) in root_to_reports {
        let origin_rec = RecordId::new(&origin_id)
            .ok()
            .and_then(|rid| store.graph.get(&rid));
        let collapsed_reports: Vec<RecordBrief> = reports
            .iter()
            .filter_map(|id| {
                RecordId::new(id)
                    .ok()
                    .and_then(|rid| store.graph.get(&rid))
                    .map(|r| record_brief(store, r))
            })
            .collect();
        let count = collapsed_reports.len();
        let note = if count > 1 {
            format!("{count} posts all trace back to this one source.")
        } else {
            "1 post traces back here.".into()
        };
        collapsed_origins.push(CollapsedOriginGroup {
            origin_label: label_by_id(store, &origin_id),
            origin_summary: origin_rec
                .map(|r| record_summary(store, r))
                .unwrap_or_else(|| "Unresolved external record".into()),
            origin_author: origin_rec.map(record_author),
            origin_id,
            collapsed_reports,
            note,
        });
    }

    let epistemic_note = if cycle_detected {
        "Circular source claims detected — conflicting provenance, not automatic proof of error."
            .into()
    } else if truncated || !unresolved_sources.is_empty() {
        "Source trail is incomplete. Missing links don't prove independence.".into()
    } else if collapsed_origins.is_empty() {
        "No source links yet. Unlinked doesn't mean independent.".into()
    } else {
        "Source links are user claims, not verified proof.".into()
    };

    LineageProjection {
        collapsed_origins,
        edges,
        dependence_assessments,
        cycle_detected,
        truncated,
        unresolved_sources: unresolved_sources.into_iter().collect(),
        epistemic_note,
    }
}

fn project_contexts(
    store: &WorkbenchStore,
    scope_ids: &BTreeSet<String>,
) -> Vec<ContextSnapshotView> {
    let mut by_id_and_map: BTreeMap<(String, BTreeMap<String, String>), Vec<String>> =
        BTreeMap::new();
    let mut distinct_maps_per_id: BTreeMap<String, usize> = BTreeMap::new();

    for rec in store.graph.records() {
        if let Record::Contribution(c) = rec {
            if !scope_ids.contains(c.data().id.as_str()) {
                continue;
            }
            let key = (
                c.data().context.id.as_str().to_string(),
                c.data().context.conditions.clone(),
            );
            let is_new = !by_id_and_map.contains_key(&key);
            by_id_and_map
                .entry(key.clone())
                .or_default()
                .push(c.data().id.as_str().to_string());
            if is_new {
                *distinct_maps_per_id.entry(key.0).or_default() += 1;
            }
        }
    }

    by_id_and_map
        .into_iter()
        .map(|((context_id, conditions), record_ids)| {
            let shares_id_with_different_conditions =
                distinct_maps_per_id.get(&context_id).copied().unwrap_or(0) > 1;
            ContextSnapshotView {
                context_id,
                conditions,
                record_ids,
                shares_id_with_different_conditions,
            }
        })
        .collect()
}

fn project_all_frames(store: &WorkbenchStore) -> Vec<FrameProjection> {
    let mut out = Vec::new();
    for rec in store.graph.records() {
        if let Record::Contribution(c) = rec {
            if let Ok(Schema::Frame(f)) = decode(c) {
                let entries = f
                    .entries
                    .iter()
                    .map(|e| {
                        let def_id = e.definition.as_str().to_string();
                        FrameEntryView {
                            id: e.id.as_str().to_string(),
                            role: frame_role_token(e.role),
                            role_plain: frame_role_plain(e.role),
                            definition_label: label_by_id(store, &def_id),
                            definition_text: summary_by_id(store, &def_id),
                            definition_id: def_id,
                        }
                    })
                    .collect();
                out.push(FrameProjection {
                    id: c.data().id.as_str().to_string(),
                    title: display_title(store, rec),
                    author: c.author().as_str().to_string(),
                    community_id: f.community.as_str().to_string(),
                    community_label: label_by_id(store, f.community.as_str()),
                    rationale: c.data().rationale.clone(),
                    status: store
                        .graph
                        .status(&c.data().id)
                        .ok()
                        .map(status_str)
                        .unwrap_or_else(|| "active".into()),
                    entries,
                });
            }
        }
    }
    out
}

fn project_relevant_frames(
    store: &WorkbenchStore,
    scope_ids: &BTreeSet<String>,
) -> Vec<FrameProjection> {
    let all = project_all_frames(store);
    let filtered: Vec<_> = all
        .iter()
        .filter(|f| scope_ids.contains(&f.id))
        .cloned()
        .collect();
    if filtered.is_empty() {
        all
    } else {
        filtered
    }
}

fn project_reasonings(
    store: &WorkbenchStore,
    scope_ids: &BTreeSet<String>,
    frame_filter: Option<&str>,
) -> Vec<ReasoningProjection> {
    let mut out = Vec::new();
    for rec in store.graph.records() {
        if let Record::Contribution(c) = rec {
            if !scope_ids.contains(c.data().id.as_str()) {
                continue;
            }
            if let Some(rp) = project_single_reasoning(store, c, frame_filter) {
                out.push(rp);
            }
        }
    }
    out
}

fn project_single_reasoning(
    store: &WorkbenchStore,
    c: &Contribution,
    frame_filter: Option<&str>,
) -> Option<ReasoningProjection> {
    let Ok(Schema::Reasoning(r)) = decode(c) else {
        return None;
    };
    if let Some(ff) = frame_filter {
        if r.frame.as_ref().map(|id| id.as_str()) != Some(ff) {
            // Keep reasoning visible even under another frame if an assessment under that frame exists.
            let has_matching_assessment = store.graph.records().any(|rec| match rec {
                Record::Contribution(ac) => matches!(
                    decode(ac),
                    Ok(Schema::Assessment(a))
                        if a.frame.as_ref().map(|f| f.as_str()) == Some(ff)
                        && matches!(&a.target, AssessmentTarget::Application { reasoning, .. } if reasoning == &c.data().id)
                ),
                _ => false,
            });
            if !has_matching_assessment && r.frame.is_some() {
                return None;
            }
        }
    }

    let rid_str = c.data().id.as_str();
    let mut cases_set: BTreeSet<String> = BTreeSet::new();
    let mut whole_rule: BTreeMap<String, Vec<ClauseAssessmentEntry>> = BTreeMap::new();
    let mut per_case_slot: BTreeMap<(String, String), Vec<ClauseAssessmentEntry>> = BTreeMap::new();

    for rec in store.graph.records() {
        let Record::Contribution(ac) = rec else {
            continue;
        };
        let Ok(Schema::Assessment(ass)) = decode(ac) else {
            continue;
        };
        if let AssessmentTarget::Application {
            reasoning,
            case,
            clause,
        } = &ass.target
        {
            if reasoning.as_str() != rid_str {
                continue;
            }
            let case_id = case.as_str().to_string();
            cases_set.insert(case_id.clone());
            let entry = ClauseAssessmentEntry {
                id: ac.data().id.as_str().to_string(),
                author: ac.author().as_str().to_string(),
                answer: answer_token(ass.answer),
                answer_plain: answer_plain(ass.answer),
                frame_id: ass.frame.as_ref().map(|f| f.as_str().to_string()),
                rationale: ac.data().rationale.clone(),
                status: store
                    .graph
                    .status(&ac.data().id)
                    .ok()
                    .map(status_str)
                    .unwrap_or_else(|| "active".into()),
            };
            match clause {
                None => whole_rule.entry(case_id).or_default().push(entry),
                Some(slot) => per_case_slot
                    .entry((case_id, slot.as_str().to_string()))
                    .or_default()
                    .push(entry),
            }
        }
    }

    // Even if no case assessments exist yet, project the clauses under a "General rule" placeholder.
    if cases_set.is_empty() {
        cases_set.insert("general:unapplied".into());
    }

    let mut cases = Vec::new();
    for case_id in cases_set {
        let mut clauses = Vec::new();
        for clause in &r.clauses {
            let slot_id = clause.id.as_str().to_string();
            let assessments = per_case_slot
                .get(&(case_id.clone(), slot_id.clone()))
                .cloned()
                .unwrap_or_default();
            let state_summary = summarize_clause_answers(&assessments);
            let slot_objections = collect_objections_for(store, rid_str, Some(&slot_id), 1);
            clauses.push(CaseClauseStatus {
                slot_id,
                role: clause_role_token(clause.role),
                role_plain: clause_role_plain(clause.role),
                claim_id: clause.claim.record.as_str().to_string(),
                claim_label: label_by_id(store, clause.claim.record.as_str()),
                claim_text: summary_by_id(store, clause.claim.record.as_str()),
                state_summary,
                assessments,
                objections: slot_objections,
            });
        }
        cases.push(CaseApplicabilityView {
            case_label: if case_id == "general:unapplied" {
                "General Rule (no case assessments yet)".into()
            } else {
                label_by_id(store, &case_id)
            },
            case_summary: if case_id == "general:unapplied" {
                "Apply this rule to a specific case to check prerequisites and blockers.".into()
            } else {
                summary_by_id(store, &case_id)
            },
            whole_rule_assessments: whole_rule.get(&case_id).cloned().unwrap_or_default(),
            case_id,
            clauses,
        });
    }

    let objections = collect_objections_for(store, rid_str, None, 1);

    Some(ReasoningProjection {
        id: rid_str.to_string(),
        title: display_title(store, &Record::Contribution(c.clone())),
        author: c.author().as_str().to_string(),
        status: store
            .graph
            .status(&c.data().id)
            .ok()
            .map(status_str)
            .unwrap_or_else(|| "active".into()),
        rationale: c.data().rationale.clone(),
        conclusion_id: r.conclusion.record.as_str().to_string(),
        conclusion_label: label_by_id(store, r.conclusion.record.as_str()),
        conclusion_text: summary_by_id(store, r.conclusion.record.as_str()),
        method_id: r.method.as_str().to_string(),
        method_label: label_by_id(store, r.method.as_str()),
        frame_label: r.frame.as_ref().map(|f| label_by_id(store, f.as_str())),
        frame_id: r.frame.as_ref().map(|f| f.as_str().to_string()),
        cases,
        objections,
    })
}

fn summarize_clause_answers(entries: &[ClauseAssessmentEntry]) -> &'static str {
    let active: Vec<&str> = entries
        .iter()
        .filter(|e| e.status == "active")
        .map(|e| e.answer)
        .collect();
    if active.is_empty() {
        return "unassessed";
    }
    let has_affirmed = active.contains(&"affirmed");
    let has_denied = active.contains(&"denied");
    if has_affirmed && has_denied {
        return "conflicting";
    }
    if has_denied {
        return "denied";
    }
    if active.contains(&"undetermined") {
        return "undetermined";
    }
    if has_affirmed {
        return "affirmed";
    }
    if active.contains(&"outside_scope") {
        return "outside_scope";
    }
    "unassessed"
}

fn project_capabilities(
    store: &WorkbenchStore,
    scope_ids: &BTreeSet<String>,
) -> Vec<CapabilityProjection> {
    let mut out = Vec::new();
    for rec in store.graph.records() {
        let Record::Contribution(c) = rec else {
            continue;
        };
        let Ok(Schema::Assessment(ass)) = decode(c) else {
            continue;
        };
        if let AssessmentTarget::Capability { actor, task } = &ass.target {
            if scope_ids.contains(task.as_str()) || scope_ids.contains(c.data().id.as_str()) {
                out.push(CapabilityProjection {
                    id: c.data().id.as_str().to_string(),
                    assessor: c.author().as_str().to_string(),
                    assessed_actor: actor.as_str().to_string(),
                    task_id: task.as_str().to_string(),
                    task_label: label_by_id(store, task.as_str()),
                    answer: answer_token(ass.answer),
                    answer_plain: answer_plain(ass.answer),
                    method_label: label_by_id(store, ass.method.as_str()),
                    rationale: c.data().rationale.clone(),
                    status: store
                        .graph
                        .status(&c.data().id)
                        .ok()
                        .map(status_str)
                        .unwrap_or_else(|| "active".into()),
                });
            }
        }
    }
    out
}

fn project_excerpts(
    store: &WorkbenchStore,
    artifact_id: &str,
    frame_filter: Option<&str>,
) -> Vec<ExcerptProjection> {
    let mut out = Vec::new();
    for rec in store.graph.records() {
        let Record::Contribution(c) = rec else {
            continue;
        };
        if c.data().schema.as_str() != EXCERPT_SCHEMA || c.data().subject.as_str() != artifact_id {
            continue;
        }
        let eid = c.data().id.as_str();
        let Some(quote) = c.data().payload.get("quote").cloned() else {
            continue;
        };
        let mut notes = Vec::new();
        let mut objections = Vec::new();

        for other in store.graph.records() {
            let Record::Contribution(oc) = other else {
                continue;
            };
            if oc.data().id.as_str() == eid {
                continue;
            }
            if let Some(ff) = frame_filter {
                if !matches_frame_filter(oc, ff) {
                    continue;
                }
            }
            match decode(oc) {
                Ok(Schema::Objection(o)) if o.target.record.as_str() == eid => {
                    objections.push(build_margin_item(
                        store,
                        oc,
                        eid,
                        o.target.part.as_ref().map(|p| p.as_str().to_string()),
                        1,
                    ));
                }
                Ok(Schema::Lineage(_)) | Ok(Schema::Frame(_)) | Ok(Schema::Adoption(_)) => {}
                _ => {
                    let targets_excerpt = oc.data().subject.as_str() == eid
                        || oc.data().links.iter().any(|l| l.target.as_str() == eid);
                    if targets_excerpt {
                        notes.push(build_margin_item(store, oc, eid, None, 1));
                    }
                }
            }
        }

        out.push(ExcerptProjection {
            id: eid.to_string(),
            author: c.author().as_str().to_string(),
            artifact_id: artifact_id.to_string(),
            quote,
            prefix: c.data().payload.get("prefix").cloned(),
            suffix: c.data().payload.get("suffix").cloned(),
            section: c.data().payload.get("section").cloned(),
            status: store
                .graph
                .status(&c.data().id)
                .ok()
                .map(status_str)
                .unwrap_or_else(|| "active".into()),
            notes,
            objections,
        });
    }
    out
}

fn project_right_margin_items(
    store: &WorkbenchStore,
    focus_id: &str,
    scope_ids: &BTreeSet<String>,
    excerpt_ids: &BTreeSet<String>,
    frame_filter: Option<&str>,
) -> (Vec<MarginItem>, Vec<MarginItem>, Vec<MarginItem>) {
    let mut commentary = Vec::new();
    let mut objections = Vec::new();
    let mut preferences = Vec::new();

    for rec in store.graph.records() {
        let Record::Contribution(c) = rec else {
            continue;
        };
        let cid = c.data().id.as_str();
        if cid == focus_id || !scope_ids.contains(cid) {
            continue;
        }
        // Excerpts are shown in their dedicated anchored excerpt group; internal helper records stay clean.
        if c.data().schema.as_str() == EXCERPT_SCHEMA {
            continue;
        }
        if c.data().payload.get("role").map(String::as_str) == Some("helper") {
            continue;
        }
        // Skip items already directly nested under an excerpt when viewing the parent artifact.
        if excerpt_ids.contains(c.data().subject.as_str()) {
            continue;
        }
        if let Some(ff) = frame_filter {
            if !matches_frame_filter(c, ff) {
                continue;
            }
        }

        match decode(c) {
            Ok(Schema::Objection(o)) => {
                // Show objections targeting the focus or anything in scope that isn't already nested under an excerpt.
                let tgt = o.target.record.as_str();
                if tgt == focus_id || (scope_ids.contains(tgt) && !excerpt_ids.contains(tgt)) {
                    objections.push(build_margin_item(
                        store,
                        c,
                        tgt,
                        o.target.part.as_ref().map(|p| p.as_str().to_string()),
                        1,
                    ));
                }
            }
            Ok(Schema::Lineage(_))
            | Ok(Schema::Frame(_))
            | Ok(Schema::Adoption(_))
            | Ok(Schema::Assessment(_)) => {
                // Rendered in Left Margin (Sources/Scope/Applicability) or Bottom Band (Decisions).
            }
            _ => {
                if c.data().kind == Kind::Preference
                    || c.data().schema.as_str() == PREFERENCE_SCHEMA
                {
                    preferences.push(build_margin_item(store, c, focus_id, None, 1));
                } else if matches!(c.data().kind, Kind::Prediction | Kind::Outcome) {
                    // Rendered in Bottom Band alongside Decisions.
                } else {
                    commentary.push(build_margin_item(
                        store,
                        c,
                        c.data().subject.as_str(),
                        None,
                        1,
                    ));
                }
            }
        }
    }

    (commentary, objections, preferences)
}

fn collect_objections_for(
    store: &WorkbenchStore,
    target_id: &str,
    part_filter: Option<&str>,
    depth: usize,
) -> Vec<MarginItem> {
    let mut out = Vec::new();
    for rec in store.graph.records() {
        let Record::Contribution(c) = rec else {
            continue;
        };
        if let Ok(Schema::Objection(o)) = decode(c) {
            if o.target.record.as_str() == target_id
                && o.target.part.as_ref().map(|p| p.as_str()) == part_filter
            {
                out.push(build_margin_item(
                    store,
                    c,
                    target_id,
                    o.target.part.as_ref().map(|p| p.as_str().to_string()),
                    depth,
                ));
            }
        }
    }
    out
}

fn build_margin_item(
    store: &WorkbenchStore,
    c: &Contribution,
    target_id: &str,
    target_part: Option<String>,
    depth: usize,
) -> MarginItem {
    let cid = c.data().id.as_str();
    let decoded = decode(c).ok();
    let status = store
        .graph
        .status(&c.data().id)
        .ok()
        .map(status_str)
        .unwrap_or_else(|| "active".into());
    let (superseded_by, withdrawals) = outgoing_changes_for(store, &c.data().id);

    let (category, plain_badge, issue_plain) = match &decoded {
        Some(Schema::Objection(o)) => (
            "objection",
            objection_plain(&o.issue).to_string(),
            Some(objection_plain(&o.issue).to_string()),
        ),
        Some(Schema::Reasoning(_)) => ("reasoning", "Argument".into(), None),
        _ if c.data().kind == Kind::Preference || c.data().schema.as_str() == PREFERENCE_SCHEMA => {
            ("preference", "Different Goal".into(), None)
        }
        _ => ("note", kind_plain(c.data().kind).to_string(), None),
    };

    let frame_id = extract_frame_id(c, decoded.as_ref());
    let frame_label = frame_id.as_deref().map(|f| label_by_id(store, f));
    let goal_label = c.data().payload.get("goal").cloned();

    // Collect nested commentary/objections targeting this margin note (up to depth 2 inline).
    let mut nested_items = Vec::new();
    let mut deeper_count = 0usize;
    for other in store.graph.records() {
        let Record::Contribution(oc) = other else {
            continue;
        };
        if oc.data().id.as_str() == cid {
            continue;
        }
        let targets_me = match decode(oc) {
            Ok(Schema::Objection(o)) => o.target.record.as_str() == cid,
            Ok(Schema::Lineage(_)) | Ok(Schema::Frame(_)) | Ok(Schema::Adoption(_)) => false,
            _ => {
                oc.data().subject.as_str() == cid
                    || oc.data().links.iter().any(|l| {
                        l.target.as_str() == cid
                            && matches!(l.relation, Relation::RespondsTo | Relation::Challenges)
                    })
            }
        };
        if targets_me {
            deeper_count += 1;
            if depth > 0 {
                let part = match decode(oc) {
                    Ok(Schema::Objection(o)) => o.target.part.map(|p| p.as_str().to_string()),
                    _ => None,
                };
                nested_items.push(build_margin_item(store, oc, cid, part, depth - 1));
            }
        }
    }

    let lineage_root_count = store
        .graph
        .records()
        .filter(|r| match r {
            Record::Contribution(lc) => matches!(
                decode(lc),
                Ok(Schema::Lineage(l)) if l.output.as_str() == cid
            ),
            _ => false,
        })
        .count();

    MarginItem {
        id: cid.to_string(),
        plain_badge,
        category,
        kind: kind_str(c.data().kind).to_string(),
        schema: c.data().schema.as_str().to_string(),
        author: c.author().as_str().to_string(),
        subject: c.data().subject.as_str().to_string(),
        target_id: target_id.to_string(),
        target_part,
        title: display_title(store, &Record::Contribution(c.clone())),
        rationale: c.data().rationale.clone(),
        issue_plain,
        frame_id,
        frame_label,
        goal_label,
        status,
        context_id: c.data().context.id.as_str().to_string(),
        context_conditions: c.data().context.conditions.clone(),
        discussion_ref: c
            .data()
            .discussion
            .as_ref()
            .map(|d| format!("{}:{}", d.system, d.reference)),
        superseded_by,
        withdrawals,
        nested_items,
        deeper_count,
        lineage_root_count,
    }
}

fn project_adoptions(
    store: &WorkbenchStore,
    scope_ids: &BTreeSet<String>,
) -> Vec<AdoptionProjection> {
    let mut out = Vec::new();
    for rec in store.graph.records() {
        let Record::Contribution(c) = rec else {
            continue;
        };
        if !scope_ids.contains(c.data().id.as_str()) {
            continue;
        }
        let Ok(Schema::Adoption(a)) = decode(c) else {
            continue;
        };
        let aid = c.data().id.as_str();
        let brief_or_missing = |id: &RecordId| {
            store
                .graph
                .get(id)
                .map(|r| record_brief(store, r))
                .unwrap_or_else(|| RecordBrief {
                    id: id.as_str().to_string(),
                    record_type: "missing",
                    kind: None,
                    schema: None,
                    author: "unresolved".into(),
                    subject: String::new(),
                    title: humanize_id(id.as_str()),
                    summary: "Unresolved record reference".into(),
                    status: None,
                })
        };
        let mut related_predictions = Vec::new();
        let mut related_outcomes = Vec::new();
        for other in store.graph.records() {
            if let Record::Contribution(oc) = other {
                let touches = oc.data().subject.as_str() == aid
                    || oc.data().links.iter().any(|l| l.target.as_str() == aid)
                    || a.dissent.iter().any(|d| d == &oc.data().id);
                if touches && oc.data().kind == Kind::Prediction {
                    related_predictions.push(record_brief(store, other));
                } else if touches && oc.data().kind == Kind::Outcome {
                    related_outcomes.push(record_brief(store, other));
                }
            }
        }
        out.push(AdoptionProjection {
            id: aid.to_string(),
            author: c.author().as_str().to_string(),
            status: store
                .graph
                .status(&c.data().id)
                .ok()
                .map(status_str)
                .unwrap_or_else(|| "active".into()),
            rationale: c.data().rationale.clone(),
            selected: brief_or_missing(&a.selected),
            process: brief_or_missing(&a.process),
            frame: a.frame.as_ref().map(brief_or_missing),
            considered: a.considered.iter().map(brief_or_missing).collect(),
            dissent: a.dissent.iter().map(brief_or_missing).collect(),
            review_when: a.review_when.iter().map(brief_or_missing).collect(),
            related_predictions,
            related_outcomes,
        });
    }
    out
}

fn project_predictions_and_outcomes(
    store: &WorkbenchStore,
    scope_ids: &BTreeSet<String>,
) -> Vec<RecordBrief> {
    store
        .graph
        .records()
        .filter_map(|rec| match rec {
            Record::Contribution(c)
                if scope_ids.contains(c.data().id.as_str())
                    && matches!(c.data().kind, Kind::Prediction | Kind::Outcome) =>
            {
                Some(record_brief(store, rec))
            }
            _ => None,
        })
        .collect()
}

fn project_conversation(store: &WorkbenchStore, artifact_id: &str) -> ConversationProjection {
    let conv_id = conversation_id_for(artifact_id);
    let mut promoted_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for rec in store.graph.records() {
        if let Record::Contribution(c) = rec {
            if let Some(d) = &c.data().discussion {
                promoted_map
                    .entry(d.reference.clone())
                    .or_default()
                    .push(c.data().id.as_str().to_string());
            }
        }
    }

    let messages = store
        .conversations
        .get(&conv_id)
        .map(|conv| {
            conv.messages()
                .map(|m| {
                    let mid = m.data().id.as_str().to_string();
                    let key = format!("{conv_id}/{mid}");
                    ChatMessageView {
                        id: mid,
                        author: m.author().as_str().to_string(),
                        body: m.data().body.clone(),
                        reply_to: m.data().reply_to.as_ref().map(|r| r.as_str().to_string()),
                        revision: m.revision(),
                        promoted_to: promoted_map.get(&key).cloned().unwrap_or_default(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    ConversationProjection {
        conversation_id: conv_id,
        messages,
    }
}

pub fn conversation_id_for(artifact_id: &str) -> String {
    let suffix = artifact_id
        .split_once(':')
        .map(|(_, local)| local)
        .unwrap_or(artifact_id);
    format!("room:{suffix}")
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

fn outgoing_changes_for(
    store: &WorkbenchStore,
    target: &RecordId,
) -> (Vec<RevisionEvent>, Vec<RevisionEvent>) {
    let mut superseded_by = Vec::new();
    let mut withdrawals = Vec::new();
    for ch in store.graph.changes_to(target) {
        match &ch.data().kind {
            ChangeKind::Supersede { replacement } => {
                superseded_by.push(RevisionEvent {
                    change_id: ch.data().id.as_str().to_string(),
                    author: ch.author().as_str().to_string(),
                    kind: "superseded",
                    reason: ch.data().reason.clone(),
                    related_summary: Some(summary_by_id(store, replacement.as_str())),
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
    (superseded_by, withdrawals)
}

fn incoming_supersessions_for(store: &WorkbenchStore, replacement_id: &str) -> Vec<RevisionEvent> {
    let mut out = Vec::new();
    for rec in store.graph.records() {
        if let Record::Change(ch) = rec {
            if let ChangeKind::Supersede { replacement } = &ch.data().kind {
                if replacement.as_str() == replacement_id {
                    let prev = ch.data().target.as_str().to_string();
                    out.push(RevisionEvent {
                        change_id: ch.data().id.as_str().to_string(),
                        author: ch.author().as_str().to_string(),
                        kind: "supersedes",
                        reason: ch.data().reason.clone(),
                        related_summary: Some(summary_by_id(store, &prev)),
                        related_id: Some(prev),
                    });
                }
            }
        }
    }
    out
}

fn matches_frame_filter(c: &Contribution, frame_id: &str) -> bool {
    let decoded = decode(c).ok();
    if extract_frame_id(c, decoded.as_ref()).as_deref() == Some(frame_id) {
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
    // Keep frame-neutral observations and objections visible across frames so shared facts never disappear!
    c.data().kind == Kind::Observation || matches!(decoded, Some(Schema::Objection(_)))
}

fn extract_frame_id(c: &Contribution, decoded: Option<&Schema>) -> Option<String> {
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

fn record_brief(store: &WorkbenchStore, rec: &Record) -> RecordBrief {
    match rec {
        Record::Artifact(a) => RecordBrief {
            id: a.data().id.as_str().to_string(),
            record_type: "artifact",
            kind: None,
            schema: None,
            author: a.submitted_by().as_str().to_string(),
            subject: a.data().subject.as_str().to_string(),
            title: display_title(store, rec),
            summary: record_summary(store, rec),
            status: None,
        },
        Record::Contribution(c) => RecordBrief {
            id: c.data().id.as_str().to_string(),
            record_type: "contribution",
            kind: Some(kind_str(c.data().kind).to_string()),
            schema: Some(c.data().schema.as_str().to_string()),
            author: c.author().as_str().to_string(),
            subject: c.data().subject.as_str().to_string(),
            title: display_title(store, rec),
            summary: record_summary(store, rec),
            status: store.graph.status(&c.data().id).ok().map(status_str),
        },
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
            title: display_title(store, rec),
            summary: ch.data().reason.clone(),
            status: None,
        },
    }
}

fn display_title(store: &WorkbenchStore, rec: &Record) -> String {
    match rec {
        Record::Artifact(a) => store
            .artifact_docs
            .get(a.data().id.as_str())
            .map(|d: &ArtifactDoc| d.title.clone())
            .unwrap_or_else(|| humanize_id(a.data().id.as_str())),
        Record::Contribution(c) => {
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

fn record_summary(store: &WorkbenchStore, rec: &Record) -> String {
    match rec {
        Record::Artifact(a) => store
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

fn record_author(rec: &Record) -> String {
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

fn label_by_id(store: &WorkbenchStore, id: &str) -> String {
    RecordId::new(id)
        .ok()
        .and_then(|rid| store.graph.get(&rid))
        .map(|r| display_title(store, r))
        .unwrap_or_else(|| humanize_id(id))
}

fn summary_by_id(store: &WorkbenchStore, id: &str) -> String {
    RecordId::new(id)
        .ok()
        .and_then(|rid| store.graph.get(&rid))
        .map(|r| record_summary(store, r))
        .unwrap_or_else(|| "Unresolved reference".into())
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

fn status_str(s: Status) -> String {
    match s {
        Status::Active => "active".into(),
        Status::Withdrawn => "withdrawn".into(),
        Status::Superseded => "superseded".into(),
        Status::WithdrawnAndSuperseded => "withdrawn_and_superseded".into(),
    }
}

fn kind_str(k: Kind) -> &'static str {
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

fn kind_plain(k: Kind) -> &'static str {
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

fn clause_role_token(r: ClauseRole) -> &'static str {
    match r {
        ClauseRole::Premise => "premise",
        ClauseRole::Prerequisite => "prerequisite",
        ClauseRole::Defeater => "defeater",
    }
}

fn clause_role_plain(r: ClauseRole) -> &'static str {
    match r {
        ClauseRole::Premise => "Basis",
        ClauseRole::Prerequisite => "Requires",
        ClauseRole::Defeater => "Blocker",
    }
}

fn answer_token(a: Answer) -> &'static str {
    match a {
        Answer::Affirmed => "affirmed",
        Answer::Denied => "denied",
        Answer::Undetermined => "undetermined",
        Answer::OutsideScope => "outside_scope",
    }
}

fn answer_plain(a: Answer) -> &'static str {
    match a {
        Answer::Affirmed => "Holds",
        Answer::Denied => "No",
        Answer::Undetermined => "Unknown",
        Answer::OutsideScope => "Out of scope",
    }
}

fn objection_plain(k: &ObjectionKind) -> &'static str {
    match k {
        ObjectionKind::PremiseNotEstablished => "Unproven",
        ObjectionKind::InferenceUnsupported => "Doesn't follow",
        ObjectionKind::Inapplicable => "Doesn't apply",
        ObjectionKind::Misattributed => "Wrong source",
        ObjectionKind::CounterEvidence => "Counter-evidence",
        ObjectionKind::Other(_) => "Objection",
    }
}

fn source_role_token(r: SourceRole) -> &'static str {
    match r {
        SourceRole::ReportedFrom => "reported_from",
        SourceRole::TransformedFrom => "transformed_from",
        SourceRole::ObservedFrom => "observed_from",
    }
}

fn source_role_plain(r: SourceRole) -> &'static str {
    match r {
        SourceRole::ReportedFrom => "repeats / summarizes",
        SourceRole::TransformedFrom => "derived / adapted from",
        SourceRole::ObservedFrom => "directly measured from",
    }
}

fn frame_role_token(r: FrameRole) -> &'static str {
    match r {
        FrameRole::Objective => "objective",
        FrameRole::Criterion => "criterion",
        FrameRole::Convention => "convention",
        FrameRole::Procedure => "procedure",
    }
}

fn frame_role_plain(r: FrameRole) -> &'static str {
    match r {
        FrameRole::Objective => "Goal",
        FrameRole::Criterion => "Measure",
        FrameRole::Convention => "Convention",
        FrameRole::Procedure => "Method",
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
