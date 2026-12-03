use std::collections::BTreeMap;

use serde::Serialize;
use woof::{schema::Answer, Status};

use crate::store::PersonaInfo;

/// Live partition overview returned by `GET /api/v1/partition.json`.
/// Per-record focus views are built only for the offline bundle.
#[derive(Clone, Debug, Serialize)]
pub struct PartitionProjection {
  pub schema_version: &'static str,
  pub stats: PartitionStats,
  pub personas: Vec<PersonaInfo>,
  pub artifacts: Vec<ArtifactSummary>,
  pub frames: Vec<FrameProjection>,
  pub unresolved_references: Vec<String>,
  pub records: Vec<RecordBrief>,
}

/// Offline single-file bundle embedded in `GET /api/v1/export.html`.
#[derive(Clone, Debug, Serialize)]
pub struct StaticBundleProjection {
  #[serde(flatten)]
  pub partition: PartitionProjection,
  pub focus_views: BTreeMap<String, StaticFocusView>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StaticFocusView {
  #[serde(flatten)]
  pub focus: FocusProjection,
  pub markdown: String,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(transparent)]
pub struct StatusView(#[serde(serialize_with = "serialize_status")] pub Status);

impl std::fmt::Display for StatusView {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(status_name(self.0))
  }
}

fn status_name(status: Status) -> &'static str {
  match status {
    Status::Active => "active",
    Status::Withdrawn => "withdrawn",
    Status::Superseded => "superseded",
    Status::WithdrawnAndSuperseded => "withdrawn_and_superseded",
  }
}

fn serialize_status<S: serde::Serializer>(
  status: &Status,
  s: S,
) -> Result<S::Ok, S::Error> {
  s.serialize_str(status_name(*status))
}

fn serialize_answer<S: serde::Serializer>(
  answer: &Answer,
  s: S,
) -> Result<S::Ok, S::Error> {
  s.serialize_str(super::answer_token(*answer))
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
  pub status: Option<StatusView>,
  pub is_case: bool,
  pub is_reasoning: bool,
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
  pub status: Option<StatusView>,
  pub body_markdown: Option<String>,
  pub quote: Option<String>,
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
  pub status: StatusView,
}

#[derive(Clone, Debug, Serialize)]
pub struct LineageProjection {
  pub collapsed_origins: Vec<CollapsedOriginGroup>,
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
  pub status: StatusView,
  pub entries: Vec<FrameEntryView>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ClauseAssessmentEntry {
  pub id: String,
  pub author: String,
  #[serde(serialize_with = "serialize_answer")]
  pub answer: Answer,
  pub answer_plain: &'static str,
  pub frame_id: Option<String>,
  pub rationale: String,
  pub status: StatusView,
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
  pub status: StatusView,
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
  pub status: StatusView,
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
  pub status: StatusView,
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
  pub status: StatusView,
  pub notes: Vec<MarginItem>,
  pub objections: Vec<MarginItem>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AdoptionProjection {
  pub id: String,
  pub author: String,
  pub status: StatusView,
  pub rationale: String,
  pub selected: RecordBrief,
  pub process: RecordBrief,
  pub frame: Option<RecordBrief>,
  pub considered: Vec<RecordBrief>,
  pub dissent: Vec<RecordBrief>,
  pub review_when: Vec<RecordBrief>,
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
  pub conversation: ConversationProjection,
}
