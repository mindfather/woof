use std::collections::{btree_map::Entry, BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use woof::schema::{
  contribute_checked, Anchor, Answer, AssessmentTarget, AssessmentV1,
  LineageV1, ObjectionKind, ObjectionV1, PartId, Schema, SchemaError,
  SourceRole, SourceUse,
};
use woof::{
  ActorId, ArtifactDraft, AuthenticatedPrincipal, ChangeDraft, ChangeKind,
  Context, ContextId, ContributionDraft, Conversation, ConversationId,
  DiscussionRef, Error as KernelError, Fields, Graph, Inserted, Kind, Link,
  MessageChange, MessageDraft, MessageId, Record, RecordId, Relation, SchemaId,
  SubjectId,
};

pub const EXCERPT_SCHEMA: &str = "woof-host:excerpt/v1";
pub const NOTE_SCHEMA: &str = "woof-host:note/v1";
pub const PREFERENCE_SCHEMA: &str = "woof-host:preference/v1";
pub const DOMAIN_SCHEMA: &str = "woof-host:domain/v1";

/// Personas identify local authors; they do not authenticate remote users.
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

#[derive(Clone, Debug)]
pub struct ArtifactDoc {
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
  fn into_kernel(self) -> Result<Relation, WorkbenchError> {
    Ok(match self {
      WireRelation::Cites => Relation::Cites,
      WireRelation::Supports => Relation::Supports,
      WireRelation::Challenges => Relation::Challenges,
      WireRelation::RespondsTo => Relation::RespondsTo,
      WireRelation::DerivedFrom => Relation::DerivedFrom,
      WireRelation::EvaluatedUnder => Relation::EvaluatedUnder,
      WireRelation::Custom { schema } => {
        Relation::Custom(SchemaId::new(schema)?)
      }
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

impl Command {
  fn conversation_id(&self) -> Option<&str> {
    match self {
      Self::AppendMessage {
        conversation_id, ..
      }
      | Self::EditMessage {
        conversation_id, ..
      }
      | Self::RemoveMessage {
        conversation_id, ..
      } => Some(conversation_id),
      Self::AddArtifact { .. }
      | Self::Contribute { .. }
      | Self::Change { .. } => None,
    }
  }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LogEntry {
  Single(Box<Command>),
  Batch(Batch<Vec<Command>>),
}

#[derive(Deserialize, Serialize)]
struct Batch<T> {
  batch: T,
}

#[derive(Debug)]
pub enum WorkbenchError {
  Kernel(KernelError),
  Schema(SchemaError),
  Io(std::io::Error),
  Json(serde_json::Error),
  InvalidRequest(String),
  BodyTooLarge,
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
      WorkbenchError::BodyTooLarge => write!(f, "Request body exceeds 2 MiB"),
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
      WorkbenchError::BodyTooLarge => "body_too_large",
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
      | WorkbenchError::BodyTooLarge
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
      "Only the original author can revise or withdraw a note. \
       Switch personas or publish a separate objection."
        .into()
    }
    KernelError::InvalidReplacement => {
      "The replacement must have the same author and subject as the target \
       and cannot point to itself."
        .into()
    }
    _ => err.to_string(),
  }
}

/// Result of one applied command.
///
/// `changed` is false for an exact retry that left all state untouched.
#[derive(Clone, Debug, Serialize)]
pub struct ApplyOutcome {
  pub record_id: String,
  pub changed: bool,
}

pub struct WorkbenchStore {
  pub graph: Graph,
  pub conversations: BTreeMap<String, Conversation>,
  pub artifact_docs: BTreeMap<String, ArtifactDoc>,
  pub personas: Vec<PersonaInfo>,
  log_path: Option<PathBuf>,
  seed_log: Option<Vec<u8>>,
  seq: u64,
}

impl WorkbenchStore {
  pub fn new_empty(log_path: Option<PathBuf>) -> Self {
    Self {
      graph: Graph::new(),
      conversations: BTreeMap::new(),
      artifact_docs: BTreeMap::new(),
      personas: default_personas(),
      log_path,
      seed_log: None,
      seq: 0,
    }
  }

  pub fn open_or_seed(path: PathBuf) -> Result<Self, WorkbenchError> {
    Self::load_or_seed(path, true)
  }

  pub fn open_for_export(path: PathBuf) -> Result<Self, WorkbenchError> {
    Self::load_or_seed(path, false)
  }

  fn load_or_seed(
    path: PathBuf,
    persist_seed: bool,
  ) -> Result<Self, WorkbenchError> {
    let file = match fs::File::open(&path) {
      Ok(file) => Some(file),
      Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
      Err(err) => return Err(err.into()),
    };
    if let Some(file) = file {
      if file.metadata()?.len() > 0 {
        let mut store = Self::new_empty(Some(path));
        for (line_no, line) in BufReader::new(file).lines().enumerate() {
          let line = line?;
          if line.trim().is_empty() {
            continue;
          }
          let entry = serde_json::from_str(&line).map_err(|err| {
            WorkbenchError::InvalidRequest(format!(
              "Invalid JSONL command at line {}: {err}",
              line_no + 1
            ))
          })?;
          match entry {
            LogEntry::Single(cmd) => {
              store.apply_inner(*cmd)?;
            }
            LogEntry::Batch(batch) => {
              for cmd in batch.batch {
                store.apply_inner(cmd)?;
              }
            }
          }
        }
        tracing::info!(
          records = store.graph.len(),
          conversations = store.conversations.len(),
          "loaded workbench partition"
        );
        return Ok(store);
      }
    }
    Self::seed(persist_seed.then_some(path))
  }

  fn seed(path: Option<PathBuf>) -> Result<Self, WorkbenchError> {
    let mut store = Self::new_empty(path);
    store.seed_log = store.log_path.as_ref().map(|_| Vec::new());
    crate::seed::populate_seed_corpus(&mut store)?;
    if let Some((path, log)) =
      store.log_path.as_deref().zip(store.seed_log.take())
    {
      replace_jsonl(path, &log)?;
    }
    tracing::info!(
      records = store.graph.len(),
      conversations = store.conversations.len(),
      "initialized sample workbench partition"
    );
    Ok(store)
  }

  pub fn reset_to_seed(&mut self) -> Result<(), WorkbenchError> {
    *self = Self::seed(self.log_path.clone())?;
    Ok(())
  }

  pub fn next_id(&mut self, prefix: &str) -> String {
    // Replayed IDs are checked against their namespaces before reuse.
    loop {
      self.seq += 1;
      let candidate = format!("{prefix}:n{:04}", self.seq);
      let exists_graph = RecordId::new(&candidate)
        .ok()
        .and_then(|rid| self.graph.get(&rid))
        .is_some();
      let exists_msg = MessageId::new(&candidate).ok().is_some_and(|mid| {
        self.conversations.values().any(|c| c.get(&mid).is_some())
      });
      if !exists_graph && !exists_msg {
        return candidate;
      }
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

  pub fn apply(
    &mut self,
    cmd: Command,
    persist: bool,
  ) -> Result<ApplyOutcome, WorkbenchError> {
    if !persist {
      return self.apply_inner(cmd);
    }
    if let Some(log) = &mut self.seed_log {
      // Seed writes are published only after the entire seed validates.
      serde_json::to_writer(&mut *log, &cmd)?;
      log.push(b'\n');
      return self.apply_inner(cmd);
    }
    self.apply_transaction([cmd])
  }

  fn apply_transaction<C>(
    &mut self,
    commands: C,
  ) -> Result<ApplyOutcome, WorkbenchError>
  where
    C: AsRef<[Command]> + IntoIterator<Item = Command>,
  {
    let drafts = commands.as_ref();
    let single = (drafts.len() == 1).then(|| &drafts[0]);
    if self.log_path.is_none() && single.is_some() {
      return self.apply_inner(commands.into_iter().next().unwrap());
    }
    let log = self
      .log_path
      .as_ref()
      .map(|_| {
        if let Some(cmd) = single {
          serde_json::to_vec(cmd)
        } else {
          serde_json::to_vec(&Batch { batch: drafts })
        }
      })
      .transpose()?;

    // Graph batches can refer to records created earlier in the same batch.
    // Message commands touch only one conversation.
    let room = single.and_then(Command::conversation_id).map(str::to_owned);
    let mut staged = Self {
      graph: if room.is_none() {
        self.graph.clone()
      } else {
        Graph::new()
      },
      conversations: room
        .as_ref()
        .and_then(|id| {
          self.conversations.get(id).map(|c| (id.clone(), c.clone()))
        })
        .into_iter()
        .collect(),
      artifact_docs: BTreeMap::new(),
      personas: Vec::new(),
      log_path: None,
      seed_log: None,
      seq: 0,
    };
    let mut changed = false;
    let mut last = None;
    for cmd in commands {
      let outcome = staged.apply_inner(cmd)?;
      changed |= outcome.changed;
      last = Some(outcome);
    }
    let outcome = last.expect("transaction has at least one command");
    if !changed {
      return Ok(outcome);
    }
    if let Some((path, mut log)) = self.log_path.as_deref().zip(log) {
      log.push(b'\n');
      append_jsonl(path, &log)?;
    }
    if let Some(room) = room {
      self.conversations.append(&mut staged.conversations);
      debug_assert!(self.conversations.contains_key(&room));
    } else {
      self.graph = staged.graph;
      self.artifact_docs.append(&mut staged.artifact_docs);
    }
    for persona in staged.personas {
      if !self.personas.iter().any(|p| p.id == persona.id) {
        self.personas.push(persona);
      }
    }
    Ok(outcome)
  }

  fn apply_inner(
    &mut self,
    cmd: Command,
  ) -> Result<ApplyOutcome, WorkbenchError> {
    let outcome = match cmd {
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
        let sid = SubjectId::new(subject)?;
        let inserted = self.graph.add_artifact(
          &principal,
          ArtifactDraft {
            id: rid,
            subject: sid,
            revision,
            media_type,
            location,
          },
        )?;
        if inserted == Inserted::New {
          self.artifact_docs.insert(
            id.clone(),
            ArtifactDoc {
              title,
              body_markdown,
              source_note,
            },
          );
        }
        self.ensure_persona(&actor);
        ApplyOutcome {
          record_id: id,
          changed: inserted == Inserted::New,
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
            relation: link.relation.into_kernel()?,
            target: RecordId::new(link.target)?,
          });
        }
        let draft = ContributionDraft {
          id: RecordId::new(id.clone())?,
          subject: RecordId::new(subject)?,
          kind: kind.into(),
          schema: SchemaId::new(schema)?,
          context: Context {
            id: ContextId::new(context_id)?,
            conditions,
          },
          payload,
          rationale,
          links: kernel_links,
          discussion: discussion.map(|d| DiscussionRef {
            system: d.system,
            reference: d.reference,
          }),
        };
        let inserted = contribute_checked(&mut self.graph, &principal, draft)?;
        self.ensure_persona(&actor);
        ApplyOutcome {
          record_id: id,
          changed: inserted == Inserted::New,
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
            replacement: RecordId::new(replacement)?,
          },
        };
        let inserted = self.graph.change(
          &principal,
          ChangeDraft {
            id: RecordId::new(id.clone())?,
            target: RecordId::new(target)?,
            kind,
            reason,
          },
        )?;
        self.ensure_persona(&actor);
        ApplyOutcome {
          record_id: id,
          changed: inserted == Inserted::New,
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
        let draft = MessageDraft {
          id: MessageId::new(id.clone())?,
          body,
          reply_to: reply_to.map(MessageId::new).transpose()?,
        };
        let inserted = match self.conversations.entry(conversation_id) {
          Entry::Occupied(mut entry) => {
            entry.get_mut().append(&principal, draft)?
          }
          Entry::Vacant(entry) => {
            let mut conv = Conversation::new(ConversationId::new(entry.key())?);
            let inserted = conv.append(&principal, draft)?;
            entry.insert(conv);
            inserted
          }
        };
        self.ensure_persona(&actor);
        ApplyOutcome {
          record_id: id,
          changed: inserted == Inserted::New,
        }
      }
      Command::EditMessage {
        actor,
        conversation_id,
        id,
        expected_revision,
        body,
      } => {
        let principal = LocalPrincipal(ActorId::new(actor)?);
        let conv =
          self
            .conversations
            .get_mut(&conversation_id)
            .ok_or_else(|| {
              WorkbenchError::NotFound("Conversation not found".into())
            })?;
        let change = conv.edit(
          &principal,
          &MessageId::new(&id)?,
          expected_revision,
          body,
        )?;
        ApplyOutcome {
          record_id: id,
          changed: change == MessageChange::Applied,
        }
      }
      Command::RemoveMessage {
        actor,
        conversation_id,
        id,
        expected_revision,
      } => {
        let principal = LocalPrincipal(ActorId::new(actor)?);
        let conv =
          self
            .conversations
            .get_mut(&conversation_id)
            .ok_or_else(|| {
              WorkbenchError::NotFound("Conversation not found".into())
            })?;
        let change =
          conv.remove(&principal, &MessageId::new(&id)?, expected_revision)?;
        ApplyOutcome {
          record_id: id,
          changed: change == MessageChange::Applied,
        }
      }
    };

    Ok(outcome)
  }

  /// Encode a typed schema and apply it through the command log.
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
    let cmd = schema_command(
      actor, id, subject, context_id, conditions, rationale, discussion, schema,
    )?;
    self.apply(cmd, persist)
  }

  pub fn create_artifact(
    &mut self,
    req: CreateArtifactRequest,
  ) -> Result<ApplyOutcome, WorkbenchError> {
    let title = req.title.trim();
    if title.is_empty() || req.body_markdown.trim().is_empty() {
      return Err(WorkbenchError::InvalidRequest(
        "Both title and text content are required for an artifact.".into(),
      ));
    }
    let slug = slugify(title);
    let mut id = format!("artifact:{slug}");
    if self.graph.get(&RecordId::new(&id)?).is_some() {
      id = self.next_id(&id);
    }
    self.apply(
      Command::AddArtifact {
        actor: req.actor,
        id,
        subject: nonempty(req.subject.as_deref())
          .map_or_else(|| format!("subject:{slug}"), str::to_owned),
        title: title.into(),
        revision: nonempty(req.revision.as_deref())
          .unwrap_or("local-v1")
          .into(),
        media_type: "text/markdown".into(),
        location: nonempty(req.location.as_deref()).map(str::to_owned),
        body_markdown: req.body_markdown,
        source_note: req.source_note,
      },
      true,
    )
  }

  pub fn read_raw_jsonl(&self) -> Result<String, WorkbenchError> {
    if let Some(path) = &self.log_path {
      match fs::read_to_string(path) {
        Ok(log) => return Ok(log),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
      }
    }
    Ok(String::new())
  }

  /// Add a note, optionally creating an excerpt on the parent artifact.
  pub fn create_note(
    &mut self,
    req: CreateNoteRequest,
  ) -> Result<ApplyOutcome, WorkbenchError> {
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

    let frame = nonempty(req.active_frame.as_deref());
    let mut conditions = BTreeMap::new();
    conditions.insert("surface".into(), "woof-workbench/reading-page".into());
    conditions.insert("captured_on".into(), target_id.clone());
    if let Some(frame) = frame {
      conditions.insert("active_frame".into(), frame.into());
    }
    let context_id = format!("ctx:reading-{}", slugify(&target_id));

    let mut links = Vec::new();
    let mut commands = Vec::new();
    let note_subject = if let Some(quote) = nonempty(req.quote.as_deref()) {
      let excerpt_id = self.next_id("excerpt");
      commands.push(Command::Contribute {
        actor: req.actor.clone(),
        id: excerpt_id.clone(),
        subject: target_id.clone(),
        kind: WireKind::Observation,
        schema: EXCERPT_SCHEMA.into(),
        context_id: context_id.clone(),
        conditions: conditions.clone(),
        payload: BTreeMap::from([(
          "quote".into(),
          truncate_bytes(quote, 3800),
        )]),
        rationale: format!("Pinned excerpt from {target_id}."),
        links: vec![WireLink {
          relation: WireRelation::Cites,
          target: target_id,
        }],
        discussion: None,
      });
      links.push(WireLink {
        relation: WireRelation::Cites,
        target: excerpt_id.clone(),
      });
      excerpt_id
    } else {
      links.push(WireLink {
        relation: WireRelation::RespondsTo,
        target: target_id.clone(),
      });
      target_id
    };

    if let Some(frame) = frame {
      links.push(WireLink {
        relation: WireRelation::EvaluatedUnder,
        target: frame.into(),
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
    commands.push(Command::Contribute {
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
    });
    self.apply_transaction(commands)
  }

  /// Record a structured reply or a revision.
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
        let source_role = role.unwrap_or(WireSourceRole::Reported).into();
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
          actor, id, target_id, ctx_id, conditions, rationale, None, schema,
          true,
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
        let issue_kind = issue.into();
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
          actor, id, target_id, ctx_id, conditions, rationale, None, schema,
          true,
        )
      }
      FrictionMoveRequest::DoesNotApply {
        actor,
        target_id,
        case_id,
        case_label,
        clause,
        answer,
        rationale,
      } => {
        let target_rid = RecordId::new(&target_id)?;
        let target = self
          .graph
          .get(&target_rid)
          .ok_or(KernelError::MissingTarget)?;
        let is_reasoning = matches!(target, Record::Contribution(c)
          if matches!(woof::schema::decode(c), Ok(Schema::Reasoning(_))));
        let answer = answer.unwrap_or(WireAnswer::Denied);

        // Rules receive a case assessment; other records receive an objection.
        if is_reasoning {
          self.assess_case(
            actor, target_rid, case_id, case_label, clause, answer, rationale,
            ctx_id, conditions,
          )
        } else {
          if answer != WireAnswer::Denied
            || nonempty(case_id.as_deref()).is_some()
            || nonempty(case_label.as_deref()).is_some()
            || nonempty(clause.as_deref()).is_some()
          {
            return Err(WorkbenchError::InvalidRequest(
              "A case, clause, or result other than denied requires a rule."
                .into(),
            ));
          }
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
            actor, id, target_id, ctx_id, conditions, rationale, None, schema,
            true,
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
        if let Some(frame) =
          frame_id.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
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
          Some(_) => {
            return Err(WorkbenchError::Kernel(KernelError::WrongTargetType))
          }
          None => {
            return Err(WorkbenchError::Kernel(KernelError::MissingTarget))
          }
        };
        // Reject an unauthorized revision before drafting the replacement.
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
        let replacement = Command::Contribute {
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
        };
        let change_id = self.next_id("change");
        let change = Command::Change {
          actor,
          id: change_id,
          target: target_id,
          change: WireChangeKind::Supersede {
            replacement: replacement_id.clone(),
          },
          reason,
        };
        let outcome = self.apply_transaction([replacement, change])?;
        Ok(ApplyOutcome {
          record_id: replacement_id,
          changed: outcome.changed,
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
    let conv =
      self
        .conversations
        .get(&req.conversation_id)
        .ok_or_else(|| {
          WorkbenchError::NotFound("Conversation not found".into())
        })?;
    let mid = MessageId::new(req.message_id.clone())?;
    let msg = conv
      .get(&mid)
      .ok_or_else(|| WorkbenchError::NotFound("Message not found".into()))?;
    let original_author = msg.author().as_str().to_string();
    let body_snippet = msg.data().body.clone().unwrap_or_default();

    let id = self.next_id("note");
    let mut conditions = BTreeMap::new();
    conditions
      .insert("surface".into(), "woof-workbench/promoted-from-chat".into());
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

  #[allow(clippy::too_many_arguments)]
  fn assess_case(
    &mut self,
    actor: String,
    target: RecordId,
    case_id: Option<String>,
    case_label: Option<String>,
    clause: Option<String>,
    answer: WireAnswer,
    rationale: String,
    context_id: String,
    conditions: Fields,
  ) -> Result<ApplyOutcome, WorkbenchError> {
    let subject = self
      .artifact_for(&target)
      .ok_or_else(|| {
        WorkbenchError::InvalidRequest(
          "The rule is not attached to an artifact.".into(),
        )
      })?
      .as_str()
      .to_owned();
    let part = nonempty(clause.as_deref()).map(PartId::new).transpose()?;
    let mut commands = Vec::new();
    let case = match (
      nonempty(case_id.as_deref()),
      nonempty(case_label.as_deref()),
    ) {
      (Some(id), None) => {
        let id = RecordId::new(id)?;
        match self.graph.get(&id) {
          Some(Record::Contribution(c))
            if is_case(c) || self.has_case_assessment(id.as_str()) =>
          {
            id
          }
          Some(_) => {
            return Err(WorkbenchError::InvalidRequest(
              "Select a case record.".into(),
            ))
          }
          None => return Err(KernelError::MissingTarget.into()),
        }
      }
      (None, Some(label)) => {
        let id = self.next_id("case");
        commands.push(Command::Contribute {
          actor: actor.clone(),
          id: id.clone(),
          subject: subject.clone(),
          kind: WireKind::Observation,
          schema: DOMAIN_SCHEMA.into(),
          context_id: context_id.clone(),
          conditions: conditions.clone(),
          payload: BTreeMap::from([
            ("role".into(), "case".into()),
            ("title".into(), truncate_bytes(label, 240)),
          ]),
          rationale: label.into(),
          links: vec![WireLink {
            relation: WireRelation::Cites,
            target: target.as_str().into(),
          }],
          discussion: None,
        });
        RecordId::new(id)?
      }
      _ => {
        return Err(WorkbenchError::InvalidRequest(
          "Select an existing case or name a new one.".into(),
        ))
      }
    };
    let method = self.review_method(&actor, subject, &mut commands)?;
    let target_id = target.as_str().to_owned();
    let assessment = AssessmentV1::new(
      AssessmentTarget::Application {
        reasoning: target,
        case,
        clause: part,
      },
      answer.into(),
      method,
    )?;
    let id = self.next_id("assessment");
    commands.push(schema_command(
      actor,
      id,
      target_id,
      context_id,
      conditions,
      rationale,
      None,
      Schema::Assessment(assessment),
    )?);
    self.apply_transaction(commands)
  }

  fn has_case_assessment(&self, id: &str) -> bool {
    self.graph.records().any(|record| {
      let Record::Contribution(c) = record else {
        return false;
      };
      c.data()
        .payload
        .get("target.case")
        .is_some_and(|case| case == id)
        && matches!(
          woof::schema::decode(c),
          Ok(Schema::Assessment(AssessmentV1 {
            target: AssessmentTarget::Application { .. },
            ..
          }))
        )
    })
  }

  fn artifact_for<'a>(&'a self, mut id: &'a RecordId) -> Option<&'a RecordId> {
    let mut seen = BTreeSet::new();
    while seen.insert(id) {
      match self.graph.get(id)? {
        Record::Artifact(a) => return Some(&a.data().id),
        Record::Contribution(c) => id = &c.data().subject,
        Record::Change(c) => id = &c.data().target,
      }
    }
    None
  }

  fn review_method(
    &mut self,
    actor: &str,
    subject: String,
    commands: &mut Vec<Command>,
  ) -> Result<RecordId, WorkbenchError> {
    const CONTEXT: &str = "ctx:workbench-method";
    for record in self.graph.records() {
      if let Record::Contribution(c) = record {
        let data = c.data();
        if data.subject.as_str() == subject
          && data.context.id.as_str() == CONTEXT
          && data.payload.get("role").is_some_and(|r| r == "helper")
        {
          return Ok(data.id.clone());
        }
      }
    }
    let id = self.next_id("method:case-review");
    commands.push(Command::Contribute {
      actor: actor.into(),
      id: id.clone(),
      subject,
      kind: WireKind::Interpretation,
      schema: DOMAIN_SCHEMA.into(),
      context_id: CONTEXT.into(),
      conditions: BTreeMap::new(),
      payload: BTreeMap::from([
        ("role".into(), "helper".into()),
        ("title".into(), "Direct Case Inspection".into()),
      ]),
      rationale: "Check the rule's prerequisites and blockers \
                  in a concrete case."
        .into(),
      links: vec![],
      discussion: None,
    });
    Ok(RecordId::new(id)?)
  }
}

pub fn is_case(c: &woof::Contribution) -> bool {
  let data = c.data();
  data.schema.as_str() == DOMAIN_SCHEMA
    && data.payload.get("role").is_some_and(|role| role == "case")
}

#[allow(clippy::too_many_arguments)]
fn schema_command(
  actor: String,
  id: String,
  subject: String,
  context_id: String,
  conditions: Fields,
  rationale: String,
  discussion: Option<WireDiscussionRef>,
  schema: Schema,
) -> Result<Command, WorkbenchError> {
  let encoded = schema.encode()?;
  let links = encoded
    .links
    .iter()
    .map(|l| WireLink {
      relation: WireRelation::from_kernel(&l.relation),
      target: l.target.as_str().into(),
    })
    .collect();
  Ok(Command::Contribute {
    actor,
    id,
    subject,
    kind: encoded.kind.into(),
    schema: encoded.schema.as_str().into(),
    context_id,
    conditions,
    payload: encoded.payload,
    rationale,
    links,
    discussion,
  })
}

fn nonempty(value: Option<&str>) -> Option<&str> {
  value.map(str::trim).filter(|s| !s.is_empty())
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub enum WireSourceRole {
  #[serde(rename = "reported_from")]
  Reported,
  #[serde(rename = "transformed_from")]
  Transformed,
  #[serde(rename = "observed_from")]
  Observed,
}

impl From<WireSourceRole> for SourceRole {
  fn from(role: WireSourceRole) -> Self {
    match role {
      WireSourceRole::Reported => Self::ReportedFrom,
      WireSourceRole::Transformed => Self::TransformedFrom,
      WireSourceRole::Observed => Self::ObservedFrom,
    }
  }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WireAnswer {
  Affirmed,
  Denied,
  Undetermined,
  OutsideScope,
}

impl From<WireAnswer> for Answer {
  fn from(answer: WireAnswer) -> Self {
    match answer {
      WireAnswer::Affirmed => Self::Affirmed,
      WireAnswer::Denied => Self::Denied,
      WireAnswer::Undetermined => Self::Undetermined,
      WireAnswer::OutsideScope => Self::OutsideScope,
    }
  }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireIssue {
  PremiseNotEstablished,
  InferenceUnsupported,
  Inapplicable,
  Misattributed,
  CounterEvidence,
}

impl From<WireIssue> for ObjectionKind {
  fn from(issue: WireIssue) -> Self {
    match issue {
      WireIssue::PremiseNotEstablished => Self::PremiseNotEstablished,
      WireIssue::InferenceUnsupported => Self::InferenceUnsupported,
      WireIssue::Inapplicable => Self::Inapplicable,
      WireIssue::Misattributed => Self::Misattributed,
      WireIssue::CounterEvidence => Self::CounterEvidence,
    }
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
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "move", rename_all = "snake_case")]
pub enum FrictionMoveRequest {
  SameSource {
    actor: String,
    target_id: String,
    source_id: String,
    role: Option<WireSourceRole>,
    rationale: String,
  },
  ChallengePoint {
    actor: String,
    target_id: String,
    target_part: Option<String>,
    issue: WireIssue,
    counter_id: Option<String>,
    rationale: String,
  },
  DoesNotApply {
    actor: String,
    target_id: String,
    case_id: Option<String>,
    case_label: Option<String>,
    clause: Option<String>,
    answer: Option<WireAnswer>,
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

fn create_log_parent(path: &Path) -> std::io::Result<()> {
  if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
    fs::create_dir_all(parent)?;
  }
  Ok(())
}

fn append_jsonl(path: &Path, line: &[u8]) -> Result<(), WorkbenchError> {
  create_log_parent(path)?;
  let mut file = OpenOptions::new().create(true).append(true).open(path)?;
  let len = file.metadata()?.len();
  if let Err(err) = file.write_all(line).and_then(|()| file.sync_data()) {
    file.set_len(len)?;
    return Err(err.into());
  }
  Ok(())
}

fn replace_jsonl(path: &Path, log: &[u8]) -> std::io::Result<()> {
  static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);
  create_log_parent(path)?;
  let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
  let mut temp = path.as_os_str().to_os_string();
  temp.push(format!(".seed-{}-{id}", std::process::id()));
  let temp = PathBuf::from(temp);
  let mut file = OpenOptions::new()
    .write(true)
    .create_new(true)
    .open(&temp)?;
  let result = file
    .write_all(log)
    .and_then(|()| file.sync_data())
    .and_then(|()| fs::rename(&temp, path));
  if result.is_err() {
    let _ = fs::remove_file(temp);
  }
  result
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
