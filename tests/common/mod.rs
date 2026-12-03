#![allow(dead_code)]

use std::{fmt::Display, format, string::String, vec, vec::Vec};
use woof::schema::{Anchor, PartId};
use woof::{
  ActorId, AuthenticatedPrincipal, ChangeDraft, ChangeKind, Context, ContextId,
  ContributionDraft, ContributionRead, Conversation, ConversationId,
  ConversationModerator, Fields, GraphRead, Kind, MessageDraft, MessageId,
  RecordId, RecordView, SchemaId,
};

#[derive(Clone)]
pub struct Principal {
  actor: ActorId,
  can_moderate: bool,
  target: Option<(&'static str, &'static str)>,
}

impl Principal {
  pub fn new(id: impl Into<String>) -> Self {
    Self {
      actor: ActorId::new(id).unwrap(),
      can_moderate: false,
      target: None,
    }
  }

  pub fn with_moderation(mut self, allowed: bool) -> Self {
    self.can_moderate = allowed;
    self
  }

  pub fn for_target(
    mut self,
    room: &'static str,
    message: &'static str,
  ) -> Self {
    self.target = Some((room, message));
    self
  }
}

impl AuthenticatedPrincipal for Principal {
  fn actor(&self) -> &ActorId {
    &self.actor
  }
}

impl ConversationModerator for Principal {
  fn can_remove(&self, room: &ConversationId, message: &MessageId) -> bool {
    self.can_moderate
      && self
        .target
        .map_or(true, |target| target == (room.as_str(), message.as_str()))
  }
}

pub fn numbered_actor(n: impl Display) -> Principal {
  Principal::new(format!("actor:{n}"))
}

pub fn id(s: &str) -> RecordId {
  s.parse().unwrap()
}

pub fn numbered_id(prefix: &str, n: impl Display) -> RecordId {
  RecordId::new(format!("{prefix}:{n}")).unwrap()
}

pub fn part(s: &str) -> PartId {
  PartId::new(s).unwrap()
}

pub fn anchor(record: &str) -> Anchor {
  part_anchor(record, None)
}

pub fn part_anchor(record: &str, name: Option<&str>) -> Anchor {
  Anchor {
    record: id(record),
    part: name.map(part),
  }
}

pub fn contribution(record: RecordId, subject: RecordId) -> ContributionDraft {
  ContributionDraft {
    id: record,
    subject,
    kind: Kind::Interpretation,
    schema: SchemaId::new("fixture:opaque/v1").unwrap(),
    context: Context {
      id: ContextId::new("context:fixture").unwrap(),
      conditions: Fields::new(),
    },
    payload: Fields::new(),
    rationale: "A retained rationale.".into(),
    links: vec![],
    discussion: None,
  }
}

pub fn change(
  name: &str,
  target: &str,
  replacement: Option<&str>,
) -> ChangeDraft {
  ChangeDraft {
    id: id(name),
    target: id(target),
    reason: "Reconsidered with evidence.".into(),
    kind: replacement.map_or(ChangeKind::Withdraw, |record| {
      ChangeKind::Supersede {
        replacement: id(record),
      }
    }),
  }
}

pub fn message_id(n: impl Display) -> MessageId {
  MessageId::new(format!("message:{n}")).unwrap()
}

pub fn message(
  id: MessageId,
  body: impl Into<String>,
  reply_to: Option<MessageId>,
) -> MessageDraft {
  MessageDraft {
    id,
    body: body.into(),
    reply_to,
  }
}

pub fn conversation(name: impl Into<String>) -> Conversation {
  Conversation::new(ConversationId::new(name).unwrap())
}

// Capture every semantic field, independent of backing representation.
#[derive(Debug, PartialEq, Eq)]
pub struct RecordSnapshot {
  metadata: String,
  context: Vec<(String, String)>,
  payload: Vec<(String, String)>,
  links: Vec<(String, String)>,
}

pub fn snapshot(graph: &impl GraphRead) -> Vec<RecordSnapshot> {
  graph
    .record_views()
    .map(|record| match record {
      RecordView::Artifact(a) => RecordSnapshot {
        metadata: format!("artifact:{a:?}"),
        context: vec![],
        payload: vec![],
        links: vec![],
      },
      RecordView::Change(c) => RecordSnapshot {
        metadata: format!("change:{c:?}"),
        context: vec![],
        payload: vec![],
        links: vec![],
      },
      RecordView::Contribution(c) => RecordSnapshot {
        metadata: format!("contribution:{:?}", c.contribution_view()),
        context: c
          .context_fields()
          .map(|(k, v)| (k.into(), v.into()))
          .collect(),
        payload: c
          .payload_fields()
          .map(|(k, v)| (k.into(), v.into()))
          .collect(),
        links: c
          .links()
          .map(|l| (format!("{:?}", l.relation), l.target.into()))
          .collect(),
      },
    })
    .collect()
}

#[cfg(all(feature = "std", unix))]
pub struct TempDir(std::path::PathBuf);

#[cfg(all(feature = "std", unix))]
impl TempDir {
  pub fn new() -> Self {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
      "woof-snapshot-{}-{}",
      std::process::id(),
      NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::create_dir(&path).unwrap();
    Self(path)
  }

  pub fn path(&self) -> &std::path::Path {
    &self.0
  }
}

#[cfg(all(feature = "std", unix))]
impl Drop for TempDir {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}
