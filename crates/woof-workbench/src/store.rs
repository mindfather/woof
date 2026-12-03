use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use woof::schema::{
    contribute_checked, Anchor, Answer, AssessmentTarget, AssessmentV1, LineageV1, ObjectionKind,
    ObjectionV1, PartId, Schema, SchemaError, SourceRole, SourceUse,
};
use woof::{
    ActorId, ArtifactDraft, AuthenticatedPrincipal, ChangeDraft, ChangeKind, Context, ContextId,
    ContributionDraft, Conversation, ConversationId, DiscussionRef, Error as KernelError, Fields,
    Graph, Inserted, Kind, Link, MessageDraft, MessageId, Record, RecordId, Relation, SchemaId,
    SubjectId,
};

pub const EXCERPT_SCHEMA: &str = "woof-host:excerpt/v1";
pub const NOTE_SCHEMA: &str = "woof-host:note/v1";
pub const PREFERENCE_SCHEMA: &str = "woof-host:preference/v1";
pub const DOMAIN_SCHEMA: &str = "woof-host:domain/v1";

/// Local workbench principal wrapper. Because this is a single-user local test workbench,
/// persona switching is explicit and clearly labeled as a local testing harness, never remote auth.
#[derive(Clone, Debug)]
pub struct LocalPrincipal(pub ActorId);

impl AuthenticatedPrincipal for LocalPrincipal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersonaInfo {
    pub id: String,
    pub label: String,
    pub role_hint: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArtifactDoc {
    pub id: String,
    pub title: String,
    pub body_markdown: String,
    pub source_note: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireKind {
    Observation,
    Interpretation,
    Preference,
    Recommendation,
    Decision,
    Prediction,
    Outcome,
    Assessment,
}

impl From<WireKind> for Kind {
    fn from(value: WireKind) -> Self {
        match value {
            WireKind::Observation => Kind::Observation,
            WireKind::Interpretation => Kind::Interpretation,
            WireKind::Preference => Kind::Preference,
            WireKind::Recommendation => Kind::Recommendation,
            WireKind::Decision => Kind::Decision,
            WireKind::Prediction => Kind::Prediction,
            WireKind::Outcome => Kind::Outcome,
            WireKind::Assessment => Kind::Assessment,
        }
    }
}

impl From<Kind> for WireKind {
    fn from(value: Kind) -> Self {
        match value {
            Kind::Observation => WireKind::Observation,
            Kind::Interpretation => WireKind::Interpretation,
            Kind::Preference => WireKind::Preference,
            Kind::Recommendation => WireKind::Recommendation,
            Kind::Decision => WireKind::Decision,
            Kind::Prediction => WireKind::Prediction,
            Kind::Outcome => WireKind::Outcome,
            Kind::Assessment => WireKind::Assessment,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WireRelation {
    Cites,
    Supports,
    Challenges,
    RespondsTo,
    DerivedFrom,
    EvaluatedUnder,
    Custom { schema: String },
}

impl WireRelation {
    pub fn to_kernel(&self) -> Result<Relation, WorkbenchError> {
        Ok(match self {
            WireRelation::Cites => Relation::Cites,
            WireRelation::Supports => Relation::Supports,
            WireRelation::Challenges => Relation::Challenges,
            WireRelation::RespondsTo => Relation::RespondsTo,
            WireRelation::DerivedFrom => Relation::DerivedFrom,
            WireRelation::EvaluatedUnder => Relation::EvaluatedUnder,
            WireRelation::Custom { schema } => Relation::Custom(SchemaId::new(schema.clone())?),
        })
    }

    pub fn from_kernel(rel: &Relation) -> Self {
        match rel {
            Relation::Cites => WireRelation::Cites,
            Relation::Supports => WireRelation::Supports,
            Relation::Challenges => WireRelation::Challenges,
            Relation::RespondsTo => WireRelation::RespondsTo,
            Relation::DerivedFrom => WireRelation::DerivedFrom,
            Relation::EvaluatedUnder => WireRelation::EvaluatedUnder,
            Relation::Custom(id) => WireRelation::Custom {
                schema: id.as_str().to_string(),
            },
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireLink {
    pub relation: WireRelation,
    pub target: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WireDiscussionRef {
    pub system: String,
    pub reference: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WireChangeKind {
    Withdraw,
    Supersede { replacement: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Command {
    AddArtifact {
        actor: String,
        id: String,
        subject: String,
        title: String,
        revision: String,
        media_type: String,
        location: Option<String>,
        body_markdown: String,
        source_note: Option<String>,
    },
    Contribute {
        actor: String,
        id: String,
        subject: String,
        kind: WireKind,
        schema: String,
        context_id: String,
        #[serde(default)]
        conditions: BTreeMap<String, String>,
        #[serde(default)]
        payload: BTreeMap<String, String>,
        rationale: String,
        #[serde(default)]
        links: Vec<WireLink>,
        discussion: Option<WireDiscussionRef>,
    },
    Change {
        actor: String,
        id: String,
        target: String,
        change: WireChangeKind,
        reason: String,
    },
    AppendMessage {
        actor: String,
        conversation_id: String,
        id: String,
        body: String,
        reply_to: Option<String>,
    },
    EditMessage {
        actor: String,
        conversation_id: String,
        id: String,
        expected_revision: u64,
        body: String,
    },
    RemoveMessage {
        actor: String,
        conversation_id: String,
        id: String,
        expected_revision: u64,
    },
}

#[derive(Debug)]
pub enum WorkbenchError {
    Kernel(KernelError),
    Schema(SchemaError),
    Io(std::io::Error),
    Json(serde_json::Error),
    InvalidRequest(String),
    NotFound(String),
    Unavailable(String),
    Internal(String),
}

impl std::fmt::Display for WorkbenchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorkbenchError::Kernel(e) => write!(f, "{}", friendly_kernel_error(e)),
            WorkbenchError::Schema(e) => write!(f, "Schema validation rejected: {e}"),
            WorkbenchError::Io(e) => write!(f, "I/O error: {e}"),
            WorkbenchError::Json(e) => write!(f, "JSON error: {e}"),
            WorkbenchError::InvalidRequest(msg) => write!(f, "{msg}"),
            WorkbenchError::NotFound(msg) => write!(f, "{msg}"),
            WorkbenchError::Unavailable(msg) => write!(f, "{msg}"),
            WorkbenchError::Internal(msg) => write!(f, "{msg}"),
        }
    }
}

impl WorkbenchError {
    pub fn kind_code(&self) -> &'static str {
        match self {
            WorkbenchError::Kernel(_) => "kernel",
            WorkbenchError::Schema(_) => "schema",
            WorkbenchError::Io(_) => "io",
            WorkbenchError::Json(_) => "json",
            WorkbenchError::InvalidRequest(_) => "invalid_request",
            WorkbenchError::NotFound(_) => "not_found",
            WorkbenchError::Unavailable(_) => "unavailable",
            WorkbenchError::Internal(_) => "internal",
        }
    }
}

impl std::error::Error for WorkbenchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WorkbenchError::Kernel(err) => Some(err),
            WorkbenchError::Schema(err) => Some(err),
            WorkbenchError::Io(err) => Some(err),
            WorkbenchError::Json(err) => Some(err),
            WorkbenchError::InvalidRequest(_)
            | WorkbenchError::NotFound(_)
            | WorkbenchError::Unavailable(_)
            | WorkbenchError::Internal(_) => None,
        }
    }
}

impl From<KernelError> for WorkbenchError {
    fn from(value: KernelError) -> Self {
        WorkbenchError::Kernel(value)
    }
}

impl From<SchemaError> for WorkbenchError {
    fn from(value: SchemaError) -> Self {
        WorkbenchError::Schema(value)
    }
}

impl From<std::io::Error> for WorkbenchError {
    fn from(value: std::io::Error) -> Self {
        WorkbenchError::Io(value)
    }
}

impl From<serde_json::Error> for WorkbenchError {
    fn from(value: serde_json::Error) -> Self {
        WorkbenchError::Json(value)
    }
}

fn friendly_kernel_error(err: &KernelError) -> String {
    match err {
        KernelError::UnauthorizedChange => {
            "Only the original author can revise or withdraw their own note. Switch to that persona to test revision, or publish a separate objection instead.".into()
        }
        KernelError::SupersessionCycle => {
            "Revision cycle rejected: a note cannot supersede something that already supersedes it.".into()
        }
        KernelError::InvalidReplacement => {
            "Invalid revision: replacement must share the same author and subject, and cannot point to itself.".into()
        }
        KernelError::MissingTarget => "Referenced record or message was not found.".into(),
        KernelError::WrongTargetType => "That operation only applies to a contribution record.".into(),
        KernelError::IdConflict => "An existing record already uses that ID with different content.".into(),
        KernelError::MessageRemoved => "This message body was already removed and cannot be edited.".into(),
        KernelError::RevisionConflict => "Message revision mismatch—refresh and try again.".into(),
        KernelError::InvalidField(name) => format!("Field '{name}' is empty, malformed, or exceeds bounds."),
        other => format!("Kernel rejected operation: {other:?}"),
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ApplyOutcome {
    pub record_id: String,
    pub inserted: &'static str,
}

pub struct WorkbenchStore {
    pub graph: Graph,
    pub conversations: BTreeMap<String, Conversation>,
    pub artifact_docs: BTreeMap<String, ArtifactDoc>,
    pub personas: Vec<PersonaInfo>,
    pub log_path: Option<PathBuf>,
    pub seq: u64,
}

impl WorkbenchStore {
    pub fn new_empty(log_path: Option<PathBuf>) -> Self {
        Self {
            graph: Graph::new(),
            conversations: BTreeMap::new(),
            artifact_docs: BTreeMap::new(),
            personas: default_personas(),
            log_path,
            seq: 100,
        }
    }

    pub fn open_or_seed(log_path: PathBuf) -> Result<Self, WorkbenchError> {
        let _span = tracing::info_span!("workbench.store_open").entered();
        if log_path.exists() {
            let meta = fs::metadata(&log_path)?;
            if meta.len() > 0 {
                let mut store = Self::new_empty(Some(log_path.clone()));
                let file = fs::File::open(&log_path)?;
                let reader = BufReader::new(file);
                let mut replayed = 0usize;
                for (line_no, line) in reader.lines().enumerate() {
                    let line = line?;
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let cmd: Command = serde_json::from_str(trimmed).map_err(|e| {
                        WorkbenchError::InvalidRequest(format!(
                            "Invalid JSONL command at line {}: {e}",
                            line_no + 1
                        ))
                    })?;
                    store.apply(cmd, false)?;
                    replayed += 1;
                }
                store.seq = (store.graph.len() as u64) + 200;
                tracing::info!(
                    mode = "replay",
                    replayed_commands = replayed,
                    records = store.graph.len(),
                    conversations = store.conversations.len(),
                    "loaded workbench partition"
                );
                return Ok(store);
            }
        }
        let mut store = Self::new_empty(Some(log_path));
        crate::seed::populate_seed_corpus(&mut store)?;
        tracing::info!(
            mode = "seeded",
            records = store.graph.len(),
            conversations = store.conversations.len(),
            "initialized sample workbench partition"
        );
        Ok(store)
    }

    pub fn reset_to_seed(&mut self) -> Result<(), WorkbenchError> {
        let log_path = self.log_path.clone();
        if let Some(path) = &log_path {
            if path.exists() {
                fs::remove_file(path)?;
            }
        }
        *self = Self::new_empty(log_path);
        crate::seed::populate_seed_corpus(self)?;
        Ok(())
    }

    pub fn next_id(&mut self, prefix: &str) -> String {
        self.seq += 1;
        loop {
            let candidate = format!("{prefix}:n{:04}", self.seq);
            let exists_graph = RecordId::new(&candidate)
                .ok()
                .and_then(|rid| self.graph.get(&rid))
                .is_some();
            let exists_msg = MessageId::new(&candidate)
                .ok()
                .is_some_and(|mid| self.conversations.values().any(|c| c.get(&mid).is_some()));
            if !exists_graph && !exists_msg {
                return candidate;
            }
            self.seq += 1;
        }
    }

    pub fn ensure_persona(&mut self, actor_id: &str) {
        if !self.personas.iter().any(|p| p.id == actor_id) {
            let label = actor_id
                .split_once(':')
                .map(|(_, local)| local)
                .unwrap_or(actor_id)
                .to_string();
            self.personas.push(PersonaInfo {
                id: actor_id.to_string(),
                label,
                role_hint: "Local participant".into(),
            });
        }
    }

    pub fn apply(&mut self, cmd: Command, persist: bool) -> Result<ApplyOutcome, WorkbenchError> {
        let outcome = match &cmd {
            Command::AddArtifact {
                actor,
                id,
                subject,
                title,
                revision,
                media_type,
                location,
                body_markdown,
                source_note,
            } => {
                let principal = LocalPrincipal(ActorId::new(actor.clone())?);
                let rid = RecordId::new(id.clone())?;
                let sid = SubjectId::new(subject.clone())?;
                let inserted = self.graph.add_artifact(
                    &principal,
                    ArtifactDraft {
                        id: rid,
                        subject: sid,
                        revision: revision.clone(),
                        media_type: media_type.clone(),
                        location: location.clone(),
                    },
                )?;
                self.artifact_docs.insert(
                    id.clone(),
                    ArtifactDoc {
                        id: id.clone(),
                        title: title.clone(),
                        body_markdown: body_markdown.clone(),
                        source_note: source_note.clone(),
                    },
                );
                self.ensure_persona(actor);
                ApplyOutcome {
                    record_id: id.clone(),
                    inserted: inserted_str(inserted),
                }
            }
            Command::Contribute {
                actor,
                id,
                subject,
                kind,
                schema,
                context_id,
                conditions,
                payload,
                rationale,
                links,
                discussion,
            } => {
                let principal = LocalPrincipal(ActorId::new(actor.clone())?);
                let mut kernel_links = Vec::with_capacity(links.len());
                for link in links {
                    kernel_links.push(Link {
                        relation: link.relation.to_kernel()?,
                        target: RecordId::new(link.target.clone())?,
                    });
                }
                let draft = ContributionDraft {
                    id: RecordId::new(id.clone())?,
                    subject: RecordId::new(subject.clone())?,
                    kind: kind.clone().into(),
                    schema: SchemaId::new(schema.clone())?,
                    context: Context {
                        id: ContextId::new(context_id.clone())?,
                        conditions: conditions.clone(),
                    },
                    payload: payload.clone(),
                    rationale: rationale.clone(),
                    links: kernel_links,
                    discussion: discussion.as_ref().map(|d| DiscussionRef {
                        system: d.system.clone(),
                        reference: d.reference.clone(),
                    }),
                };
                let inserted = contribute_checked(&mut self.graph, &principal, draft)?;
                self.ensure_persona(actor);
                ApplyOutcome {
                    record_id: id.clone(),
                    inserted: inserted_str(inserted),
                }
            }
            Command::Change {
                actor,
                id,
                target,
                change,
                reason,
            } => {
                let principal = LocalPrincipal(ActorId::new(actor.clone())?);
                let kind = match change {
                    WireChangeKind::Withdraw => ChangeKind::Withdraw,
                    WireChangeKind::Supersede { replacement } => ChangeKind::Supersede {
                        replacement: RecordId::new(replacement.clone())?,
                    },
                };
                let inserted = self.graph.change(
                    &principal,
                    ChangeDraft {
                        id: RecordId::new(id.clone())?,
                        target: RecordId::new(target.clone())?,
                        kind,
                        reason: reason.clone(),
                    },
                )?;
                self.ensure_persona(actor);
                ApplyOutcome {
                    record_id: id.clone(),
                    inserted: inserted_str(inserted),
                }
            }
            Command::AppendMessage {
                actor,
                conversation_id,
                id,
                body,
                reply_to,
            } => {
                let principal = LocalPrincipal(ActorId::new(actor.clone())?);
                let cid = ConversationId::new(conversation_id.clone())?;
                let conv = self
                    .conversations
                    .entry(conversation_id.clone())
                    .or_insert_with(|| Conversation::new(cid));
                let reply_id = reply_to
                    .as_ref()
                    .map(|r| MessageId::new(r.clone()))
                    .transpose()?;
                let inserted = conv.append(
                    &principal,
                    MessageDraft {
                        id: MessageId::new(id.clone())?,
                        body: body.clone(),
                        reply_to: reply_id,
                    },
                )?;
                self.ensure_persona(actor);
                ApplyOutcome {
                    record_id: id.clone(),
                    inserted: inserted_str(inserted),
                }
            }
            Command::EditMessage {
                actor,
                conversation_id,
                id,
                expected_revision,
                body,
            } => {
                let principal = LocalPrincipal(ActorId::new(actor.clone())?);
                let conv = self
                    .conversations
                    .get_mut(conversation_id)
                    .ok_or_else(|| WorkbenchError::NotFound("Conversation not found".into()))?;
                let inserted = conv.edit(
                    &principal,
                    &MessageId::new(id.clone())?,
                    *expected_revision,
                    body.clone(),
                )?;
                ApplyOutcome {
                    record_id: id.clone(),
                    inserted: inserted_str(inserted),
                }
            }
            Command::RemoveMessage {
                actor,
                conversation_id,
                id,
                expected_revision,
            } => {
                let principal = LocalPrincipal(ActorId::new(actor.clone())?);
                let conv = self
                    .conversations
                    .get_mut(conversation_id)
                    .ok_or_else(|| WorkbenchError::NotFound("Conversation not found".into()))?;
                let inserted =
                    conv.remove(&principal, &MessageId::new(id.clone())?, *expected_revision)?;
                ApplyOutcome {
                    record_id: id.clone(),
                    inserted: inserted_str(inserted),
                }
            }
        };

        if persist && outcome.inserted == "new" {
            if let Some(path) = &self.log_path {
                append_jsonl(path, &cmd)?;
            }
        }
        Ok(outcome)
    }

    /// Helper to encode a typed `woof::schema::Schema` and commit it via `Command::Contribute`.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_schema_contribution(
        &mut self,
        actor: String,
        id: String,
        subject: String,
        context_id: String,
        conditions: Fields,
        rationale: String,
        discussion: Option<WireDiscussionRef>,
        schema: Schema,
        persist: bool,
    ) -> Result<ApplyOutcome, WorkbenchError> {
        let encoded = schema.encode()?;
        let links = encoded
            .links
            .iter()
            .map(|l| WireLink {
                relation: WireRelation::from_kernel(&l.relation),
                target: l.target.as_str().to_string(),
            })
            .collect();
        self.apply(
            Command::Contribute {
                actor,
                id,
                subject,
                kind: encoded.kind.into(),
                schema: encoded.schema.as_str().to_string(),
                context_id,
                conditions,
                payload: encoded.payload,
                rationale,
                links,
                discussion,
            },
            persist,
        )
    }

    pub fn read_raw_jsonl(&self) -> Result<String, WorkbenchError> {
        if let Some(path) = &self.log_path {
            if path.exists() {
                return Ok(fs::read_to_string(path)?);
            }
        }
        Ok(String::new())
    }

    /// Add a plain-English note, optionally minting an attributed excerpt record pinned to the artifact.
    pub fn create_note(&mut self, req: CreateNoteRequest) -> Result<ApplyOutcome, WorkbenchError> {
        let target_id = req.target_id.trim().to_string();
        if target_id.is_empty() {
            return Err(WorkbenchError::InvalidRequest("Missing target_id".into()));
        }
        let target_rid = RecordId::new(target_id.clone())?;
        if self.graph.get(&target_rid).is_none() {
            return Err(WorkbenchError::NotFound(format!(
                "Target record '{target_id}' does not exist."
            )));
        }

        // Silent context capture: populate active frame / reading surface automatically.
        let mut conditions = BTreeMap::new();
        conditions.insert("surface".into(), "woof-workbench/reading-page".into());
        conditions.insert("captured_on".into(), target_id.clone());
        if let Some(frame) = req.active_frame.as_deref().filter(|s| !s.trim().is_empty()) {
            conditions.insert("active_frame".into(), frame.trim().to_string());
        }
        if let Some(section) = req.section.as_deref().filter(|s| !s.trim().is_empty()) {
            conditions.insert("section".into(), section.trim().to_string());
        }
        let context_id = format!("ctx:reading-{}", slugify(&target_id));

        let mut note_subject = target_id.clone();
        let mut links = Vec::new();
        if let Some(quote) = req
            .quote
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            // Mint an attributed excerpt record pinned to the parent Artifact.
            let excerpt_id = self.next_id("excerpt");
            let mut excerpt_payload = BTreeMap::new();
            excerpt_payload.insert("quote".into(), truncate_bytes(quote, 3800));
            if let Some(prefix) = req
                .prefix
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                excerpt_payload.insert("prefix".into(), truncate_bytes(prefix, 240));
            }
            if let Some(suffix) = req
                .suffix
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                excerpt_payload.insert("suffix".into(), truncate_bytes(suffix, 240));
            }
            if let Some(section) = req
                .section
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                excerpt_payload.insert("section".into(), truncate_bytes(section, 200));
            }
            self.apply(
                Command::Contribute {
                    actor: req.actor.clone(),
                    id: excerpt_id.clone(),
                    subject: target_id.clone(),
                    kind: WireKind::Observation,
                    schema: EXCERPT_SCHEMA.into(),
                    context_id: context_id.clone(),
                    conditions: conditions.clone(),
                    payload: excerpt_payload,
                    rationale: format!("Pinned excerpt from {target_id}."),
                    links: vec![WireLink {
                        relation: WireRelation::Cites,
                        target: target_id.clone(),
                    }],
                    discussion: None,
                },
                true,
            )?;
            note_subject = excerpt_id.clone();
            links.push(WireLink {
                relation: WireRelation::Cites,
                target: excerpt_id,
            });
        } else {
            links.push(WireLink {
                relation: WireRelation::RespondsTo,
                target: target_id.clone(),
            });
        }

        if let Some(frame) = req.active_frame.as_deref().filter(|s| !s.trim().is_empty()) {
            links.push(WireLink {
                relation: WireRelation::EvaluatedUnder,
                target: frame.trim().to_string(),
            });
        }

        let mut payload = BTreeMap::new();
        if let Some(title) = req
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            payload.insert("title".into(), truncate_bytes(title, 240));
        }

        let note_id = self.next_id("note");
        self.apply(
            Command::Contribute {
                actor: req.actor,
                id: note_id,
                subject: note_subject,
                kind: req.kind.unwrap_or(WireKind::Interpretation),
                schema: NOTE_SCHEMA.into(),
                context_id,
                conditions,
                payload,
                rationale: req.rationale,
                links,
                discussion: None,
            },
            true,
        )
    }

    /// Execute one of the plain-English "friction moves" (progressive formalization).
    pub fn apply_friction_move(
        &mut self,
        req: FrictionMoveRequest,
    ) -> Result<ApplyOutcome, WorkbenchError> {
        let mut conditions = BTreeMap::new();
        conditions.insert("surface".into(), "woof-workbench/friction-move".into());
        let ctx_id = "ctx:workbench-review".to_string();

        match req {
            FrictionMoveRequest::SameSource {
                actor,
                target_id,
                source_id,
                role,
                rationale,
            } => {
                let id = self.next_id("lineage");
                let source_role = match role.as_deref().unwrap_or("reported_from") {
                    "transformed_from" => SourceRole::TransformedFrom,
                    "observed_from" => SourceRole::ObservedFrom,
                    _ => SourceRole::ReportedFrom,
                };
                let schema = Schema::Lineage(LineageV1 {
                    output: RecordId::new(target_id.clone())?,
                    inputs: vec![SourceUse {
                        id: PartId::new("origin")?,
                        source: RecordId::new(source_id)?,
                        role: source_role,
                    }],
                    method: None,
                });
                self.apply_schema_contribution(
                    actor, id, target_id, ctx_id, conditions, rationale, None, schema, true,
                )
            }
            FrictionMoveRequest::ChallengePoint {
                actor,
                target_id,
                target_part,
                issue,
                counter_id,
                rationale,
            } => {
                let id = self.next_id("objection");
                let issue_kind = match issue.as_str() {
                    "premise_not_established" => ObjectionKind::PremiseNotEstablished,
                    "inference_unsupported" => ObjectionKind::InferenceUnsupported,
                    "inapplicable" => ObjectionKind::Inapplicable,
                    "misattributed" => ObjectionKind::Misattributed,
                    "counter_evidence" => ObjectionKind::CounterEvidence,
                    other => ObjectionKind::Other(SchemaId::new(other.to_string())?),
                };
                let part = target_part
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PartId::new)
                    .transpose()?;
                let counter = counter_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|c| {
                        Ok::<_, WorkbenchError>(Anchor {
                            record: RecordId::new(c.to_string())?,
                            part: None,
                        })
                    })
                    .transpose()?;
                let schema = Schema::Objection(ObjectionV1 {
                    target: Anchor {
                        record: RecordId::new(target_id.clone())?,
                        part,
                    },
                    issue: issue_kind,
                    counter,
                    basis: vec![],
                });
                self.apply_schema_contribution(
                    actor, id, target_id, ctx_id, conditions, rationale, None, schema, true,
                )
            }
            FrictionMoveRequest::DoesNotApply {
                actor,
                target_id,
                case_id,
                clause,
                answer,
                rationale,
            } => {
                // If target is a ReasoningV1 and a case_id is supplied, emit a typed Application AssessmentV1;
                // otherwise emit a clean Inapplicable ObjectionV1 targeting the exact record.
                let target_rid = RecordId::new(target_id.clone())?;
                let is_reasoning = self.graph.get(&target_rid).is_some_and(|r| match r {
                    Record::Contribution(c) => {
                        matches!(woof::schema::decode(c), Ok(Schema::Reasoning(_)))
                    }
                    _ => false,
                });

                if is_reasoning {
                    let id = self.next_id("assessment");
                    let case_rid = if let Some(cid) =
                        case_id.as_deref().map(str::trim).filter(|s| !s.is_empty())
                    {
                        RecordId::new(cid.to_string())?
                    } else {
                        // Create a concrete case observation record if the user described a new case inline.
                        let new_case_id = self.next_id("case");
                        self.apply(
                            Command::Contribute {
                                actor: actor.clone(),
                                id: new_case_id.clone(),
                                subject: target_id.clone(),
                                kind: WireKind::Observation,
                                schema: DOMAIN_SCHEMA.into(),
                                context_id: ctx_id.clone(),
                                conditions: conditions.clone(),
                                payload: BTreeMap::from([("role".into(), "case".into())]),
                                rationale: format!("Case raised during review of {target_id}."),
                                links: vec![WireLink {
                                    relation: WireRelation::Cites,
                                    target: target_id.clone(),
                                }],
                                discussion: None,
                            },
                            true,
                        )?;
                        RecordId::new(new_case_id)?
                    };
                    let part = clause
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(PartId::new)
                        .transpose()?;
                    let ans = match answer.as_deref().unwrap_or("denied") {
                        "affirmed" => Answer::Affirmed,
                        "undetermined" => Answer::Undetermined,
                        "outside_scope" => Answer::OutsideScope,
                        _ => Answer::Denied,
                    };
                    let method_id = self.find_or_create_review_method(&actor)?;
                    let assessment = AssessmentV1::new(
                        AssessmentTarget::Application {
                            reasoning: target_rid,
                            case: case_rid,
                            clause: part,
                        },
                        ans,
                        method_id,
                    )?;
                    self.apply_schema_contribution(
                        actor,
                        id,
                        target_id,
                        ctx_id,
                        conditions,
                        rationale,
                        None,
                        Schema::Assessment(assessment),
                        true,
                    )
                } else {
                    let id = self.next_id("objection");
                    let schema = Schema::Objection(ObjectionV1 {
                        target: Anchor {
                            record: target_rid,
                            part: None,
                        },
                        issue: ObjectionKind::Inapplicable,
                        counter: None,
                        basis: vec![],
                    });
                    self.apply_schema_contribution(
                        actor, id, target_id, ctx_id, conditions, rationale, None, schema, true,
                    )
                }
            }
            FrictionMoveRequest::DifferentGoal {
                actor,
                target_id,
                frame_id,
                goal_label,
                rationale,
            } => {
                let id = self.next_id("pref");
                let mut links = vec![WireLink {
                    relation: WireRelation::RespondsTo,
                    target: target_id.clone(),
                }];
                let mut payload = BTreeMap::new();
                if let Some(goal) = goal_label
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    payload.insert("goal".into(), truncate_bytes(goal, 240));
                }
                if let Some(frame) = frame_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    payload.insert("frame".into(), frame.to_string());
                    links.push(WireLink {
                        relation: WireRelation::EvaluatedUnder,
                        target: frame.to_string(),
                    });
                }
                self.apply(
                    Command::Contribute {
                        actor,
                        id,
                        subject: target_id,
                        kind: WireKind::Preference,
                        schema: PREFERENCE_SCHEMA.into(),
                        context_id: ctx_id,
                        conditions,
                        payload,
                        rationale,
                        links,
                        discussion: None,
                    },
                    true,
                )
            }
            FrictionMoveRequest::UpdateEarlierTake {
                actor,
                target_id,
                new_rationale,
                reason,
            } => {
                let target_rid = RecordId::new(target_id.clone())?;
                let existing = match self.graph.get(&target_rid) {
                    Some(Record::Contribution(c)) => c.clone(),
                    Some(_) => return Err(WorkbenchError::Kernel(KernelError::WrongTargetType)),
                    None => return Err(WorkbenchError::Kernel(KernelError::MissingTarget)),
                };
                // Enforce author match early so we don't leave an orphan replacement before Change rejects!
                if existing.author().as_str() != actor {
                    return Err(WorkbenchError::Kernel(KernelError::UnauthorizedChange));
                }
                let replacement_id = self.next_id("note");
                let mut next_conditions = existing.data().context.conditions.clone();
                next_conditions.insert("revised_from".into(), target_id.clone());
                let links = existing
                    .data()
                    .links
                    .iter()
                    .map(|l| WireLink {
                        relation: WireRelation::from_kernel(&l.relation),
                        target: l.target.as_str().to_string(),
                    })
                    .collect();
                self.apply(
                    Command::Contribute {
                        actor: actor.clone(),
                        id: replacement_id.clone(),
                        subject: existing.data().subject.as_str().to_string(),
                        kind: existing.data().kind.into(),
                        schema: existing.data().schema.as_str().to_string(),
                        context_id: existing.data().context.id.as_str().to_string(),
                        conditions: next_conditions,
                        payload: existing.data().payload.clone(),
                        rationale: new_rationale,
                        links,
                        discussion: existing.data().discussion.as_ref().map(|d| {
                            WireDiscussionRef {
                                system: d.system.clone(),
                                reference: d.reference.clone(),
                            }
                        }),
                    },
                    true,
                )?;
                let change_id = self.next_id("change");
                self.apply(
                    Command::Change {
                        actor,
                        id: change_id,
                        target: target_id,
                        change: WireChangeKind::Supersede {
                            replacement: replacement_id.clone(),
                        },
                        reason,
                    },
                    true,
                )?;
                Ok(ApplyOutcome {
                    record_id: replacement_id,
                    inserted: "new",
                })
            }
            FrictionMoveRequest::Withdraw {
                actor,
                target_id,
                reason,
            } => {
                let change_id = self.next_id("change");
                self.apply(
                    Command::Change {
                        actor,
                        id: change_id,
                        target: target_id,
                        change: WireChangeKind::Withdraw,
                        reason,
                    },
                    true,
                )
            }
        }
    }

    pub fn promote_message(
        &mut self,
        req: PromoteMessageRequest,
    ) -> Result<ApplyOutcome, WorkbenchError> {
        let conv = self
            .conversations
            .get(&req.conversation_id)
            .ok_or_else(|| WorkbenchError::NotFound("Conversation not found".into()))?;
        let mid = MessageId::new(req.message_id.clone())?;
        let msg = conv
            .get(&mid)
            .ok_or_else(|| WorkbenchError::NotFound("Message not found".into()))?;
        let original_author = msg.author().as_str().to_string();
        let body_snippet = msg.data().body.clone().unwrap_or_default();

        let id = self.next_id("note");
        let mut conditions = BTreeMap::new();
        conditions.insert("surface".into(), "woof-workbench/promoted-from-chat".into());
        conditions.insert("source_chat_author".into(), original_author);

        let mut payload = BTreeMap::new();
        if let Some(title) = req
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            payload.insert("title".into(), truncate_bytes(title, 240));
        }
        if !body_snippet.is_empty() {
            payload.insert("chat_excerpt".into(), truncate_bytes(&body_snippet, 500));
        }

        self.apply(
            Command::Contribute {
                actor: req.actor,
                id,
                subject: req.target_id.clone(),
                kind: req.kind.unwrap_or(WireKind::Interpretation),
                schema: NOTE_SCHEMA.into(),
                context_id: format!("ctx:promoted-{}", slugify(&req.target_id)),
                conditions,
                payload,
                rationale: req.rationale,
                links: vec![WireLink {
                    relation: WireRelation::Cites,
                    target: req.target_id,
                }],
                discussion: Some(WireDiscussionRef {
                    system: "woof-workbench".into(),
                    reference: format!("{}/{}", req.conversation_id, req.message_id),
                }),
            },
            true,
        )
    }

    fn find_or_create_review_method(&mut self, actor: &str) -> Result<RecordId, WorkbenchError> {
        let id = "method:case-review-v1";
        let rid = RecordId::new(id)?;
        if self.graph.get(&rid).is_none() {
            let subject = self
                .artifact_docs
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| "artifact:vocal-monitoring-guide".into());
            self.apply(
                Command::Contribute {
                    actor: actor.to_string(),
                    id: id.into(),
                    subject,
                    kind: WireKind::Interpretation,
                    schema: DOMAIN_SCHEMA.into(),
                    context_id: "ctx:workbench-method".into(),
                    conditions: BTreeMap::from([("method".into(), "case-applicability".into())]),
                    payload: BTreeMap::from([("title".into(), "Direct Case Inspection".into())]),
                    rationale: "Checking whether each prerequisite and blocker of a rule actually holds in a concrete case.".into(),
                    links: vec![],
                    discussion: None,
                },
                true,
            )?;
        }
        Ok(rid)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct CreateArtifactRequest {
    pub actor: String,
    pub title: String,
    pub body_markdown: String,
    pub revision: Option<String>,
    pub location: Option<String>,
    pub source_note: Option<String>,
    pub subject: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CreateNoteRequest {
    pub actor: String,
    pub target_id: String,
    pub rationale: String,
    pub title: Option<String>,
    pub kind: Option<WireKind>,
    pub active_frame: Option<String>,
    pub quote: Option<String>,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub section: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "move", rename_all = "snake_case")]
pub enum FrictionMoveRequest {
    SameSource {
        actor: String,
        target_id: String,
        source_id: String,
        role: Option<String>,
        rationale: String,
    },
    ChallengePoint {
        actor: String,
        target_id: String,
        target_part: Option<String>,
        issue: String,
        counter_id: Option<String>,
        rationale: String,
    },
    DoesNotApply {
        actor: String,
        target_id: String,
        case_id: Option<String>,
        clause: Option<String>,
        answer: Option<String>,
        rationale: String,
    },
    DifferentGoal {
        actor: String,
        target_id: String,
        frame_id: Option<String>,
        goal_label: Option<String>,
        rationale: String,
    },
    UpdateEarlierTake {
        actor: String,
        target_id: String,
        new_rationale: String,
        reason: String,
    },
    Withdraw {
        actor: String,
        target_id: String,
        reason: String,
    },
}

#[derive(Clone, Debug, Deserialize)]
pub struct PromoteMessageRequest {
    pub actor: String,
    pub conversation_id: String,
    pub message_id: String,
    pub target_id: String,
    pub title: Option<String>,
    pub rationale: String,
    pub kind: Option<WireKind>,
}

fn inserted_str(i: Inserted) -> &'static str {
    match i {
        Inserted::New => "new",
        Inserted::AlreadyPresent => "already_present",
    }
}

fn append_jsonl(path: &Path, cmd: &Command) -> Result<(), WorkbenchError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    let line = serde_json::to_string(cmd)?;
    writeln!(file, "{line}")?;
    file.flush()?;
    Ok(())
}

pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "item".into()
    } else {
        trimmed
    }
}

fn truncate_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

fn default_personas() -> Vec<PersonaInfo> {
    vec![
        PersonaInfo {
            id: "actor:you".into(),
            label: "You (Local Reader)".into(),
            role_hint: "Primary researcher".into(),
        },
        PersonaInfo {
            id: "actor:nadia".into(),
            label: "Nadia".into(),
            role_hint: "Audio & signal engineer".into(),
        },
        PersonaInfo {
            id: "actor:tariq".into(),
            label: "Tariq".into(),
            role_hint: "Mix engineer & reviewer".into(),
        },
        PersonaInfo {
            id: "actor:samira".into(),
            label: "Samira".into(),
            role_hint: "Systems & testing skeptic".into(),
        },
    ]
}
