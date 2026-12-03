//! Bounded current-state snapshots for trusted, single-writer storage.
//!
//! The byte codec works without `std`; loading requires `std`, and atomic
//! replacement requires `std` on Unix. See the
//! [trust boundary](crate#trust-boundary-and-limits) before restoring data.
use crate::conversation::{
  Message, MessageChangeKind, MessageChangeReceipt, MessageData,
};
use crate::limits::{
  MAX_ID_BYTES, MAX_MESSAGE_BODY_BYTES, MAX_SNAPSHOT_BYTES,
  MAX_SNAPSHOT_MESSAGES,
};
use crate::{
  ActorId, Conversation, ConversationId, ConversationStore, Error, MessageId,
  MessageStateRead, VecMessageStore,
};
use alloc::{borrow::ToOwned, collections::BTreeMap, vec::Vec};
use core::fmt;
#[cfg(feature = "std")]
use std::{
  fs::File,
  io::{self, Read},
  path::Path,
};

const MAGIC: &[u8; 8] = b"WOOFCV01";

/// Per-operation caps for encoded bytes and retained messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotLimits {
  /// Maximum bytes, from one through [`MAX_SNAPSHOT_BYTES`].
  pub max_bytes: usize,
  /// Maximum retained rows, up to [`MAX_SNAPSHOT_MESSAGES`].
  pub max_messages: usize,
}
impl Default for SnapshotLimits {
  fn default() -> Self {
    Self {
      max_bytes: MAX_SNAPSHOT_BYTES,
      max_messages: MAX_SNAPSHOT_MESSAGES,
    }
  }
}
impl SnapshotLimits {
  fn validate(self) -> Result<Self, SnapshotError> {
    if self.max_bytes == 0
      || self.max_bytes > MAX_SNAPSHOT_BYTES
      || self.max_messages > MAX_SNAPSHOT_MESSAGES
    {
      Err(SnapshotError::InvalidLimits)
    } else {
      Ok(self)
    }
  }
}
/// An invalid snapshot, storage destination, or resource limit.
#[derive(Debug)]
#[non_exhaustive]
pub enum SnapshotError {
  /// A configured cap is outside the supported range.
  InvalidLimits,
  /// The snapshot exceeds a configured cap.
  LimitExceeded,
  /// A structural invariant failed; the token is in `snake_case`.
  InvalidFormat(&'static str),
  /// Graph or message field validation rejected a snapshot record.
  InvalidRecord(Error),
  /// Restore was given a nonempty destination store.
  StoreNotEmpty,
  /// Loading failed while accessing the filesystem.
  #[cfg(feature = "std")]
  Io(io::Error),
}
impl fmt::Display for SnapshotError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::InvalidLimits => {
        write!(
          f,
          "snapshot limits must be 1..={MAX_SNAPSHOT_BYTES} bytes \
           and 0..={MAX_SNAPSHOT_MESSAGES} messages"
        )
      }
      Self::LimitExceeded => {
        f.write_str("snapshot exceeds configured byte or message limits")
      }
      Self::InvalidFormat(reason) => {
        write!(f, "invalid snapshot format: {reason}")
      }
      Self::InvalidRecord(err) => {
        write!(f, "invalid record in snapshot: {err}")
      }
      Self::StoreNotEmpty => f.write_str("restore requires an empty store"),
      #[cfg(feature = "std")]
      Self::Io(err) => write!(f, "snapshot I/O error: {err}"),
    }
  }
}
impl core::error::Error for SnapshotError {
  fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
    match self {
      Self::InvalidRecord(err) => Some(err),
      #[cfg(feature = "std")]
      Self::Io(err) => Some(err),
      _ => None,
    }
  }
}
#[cfg(feature = "std")]
impl From<io::Error> for SnapshotError {
  fn from(e: io::Error) -> Self {
    Self::Io(e)
  }
}
impl From<Error> for SnapshotError {
  fn from(e: Error) -> Self {
    Self::InvalidRecord(e)
  }
}

/// Replacement error indicating whether the destination was changed.
#[cfg(all(feature = "std", unix))]
#[derive(Debug)]
pub enum SnapshotSaveError {
  /// Replacement was not performed. A private staging file may remain.
  BeforeReplace(SnapshotError),
  /// New bytes were renamed into place, but directory synchronization failed.
  AfterReplace(io::Error),
}
#[cfg(all(feature = "std", unix))]
impl fmt::Display for SnapshotSaveError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::BeforeReplace(err) => {
        write!(f, "snapshot save failed before replace: {err}")
      }
      Self::AfterReplace(err) => {
        write!(
          f,
          "snapshot replaced on disk but directory sync failed: {err}"
        )
      }
    }
  }
}
#[cfg(all(feature = "std", unix))]
impl core::error::Error for SnapshotSaveError {
  fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
    match self {
      Self::BeforeReplace(err) => Some(err),
      Self::AfterReplace(err) => Some(err),
    }
  }
}

struct Encoder {
  bytes: Vec<u8>,
  limit: usize,
}
impl Encoder {
  fn put(&mut self, bytes: &[u8]) -> Result<(), SnapshotError> {
    if bytes.len() > self.limit.saturating_sub(self.bytes.len()) {
      return Err(SnapshotError::LimitExceeded);
    }
    self.bytes.extend_from_slice(bytes);
    Ok(())
  }
  fn string(&mut self, s: &str) -> Result<(), SnapshotError> {
    self.put(&(s.len() as u32).to_le_bytes())?;
    self.put(s.as_bytes())
  }
}
/// Encode the conversation's current bodies, tombstones and retry receipts.
///
/// # Errors
///
/// Returns [`SnapshotError::InvalidLimits`] or
/// [`SnapshotError::LimitExceeded`] if the configured bounds cannot be met.
pub fn encode_snapshot<S: ConversationStore>(
  conversation: &Conversation<S>,
  limits: SnapshotLimits,
) -> Result<Vec<u8>, SnapshotError> {
  tracing::debug_span!("woof.snapshot_encode").in_scope(|| {
    let result = encode(conversation, limits);
    tracing::debug!(outcome = if result.is_ok() { "ok" } else { "rejected" });
    result
  })
}
fn encode<S: ConversationStore>(
  c: &Conversation<S>,
  limits: SnapshotLimits,
) -> Result<Vec<u8>, SnapshotError> {
  let limits = limits.validate()?;
  if c.len() > limits.max_messages {
    return Err(SnapshotError::LimitExceeded);
  }
  let mut e = Encoder {
    bytes: Vec::new(),
    limit: limits.max_bytes,
  };
  e.put(MAGIC)?;
  e.string(c.id().as_str())?;
  e.put(&(c.len() as u32).to_le_bytes())?;
  for row in c.messages() {
    let m = row.message_state();
    e.string(m.id.as_str())?;
    e.string(m.author.as_str())?;
    e.put(&m.revision.to_le_bytes())?;
    match m.reply_to {
      None => e.put(&[0])?,
      Some(id) => {
        e.put(&[1])?;
        e.string(id.as_str())?;
      }
    }
    match m.body {
      None => e.put(&[0])?,
      Some(body) => {
        e.put(&[1])?;
        e.string(body)?;
      }
    }
    match m.last_change {
      None => e.put(&[0])?,
      Some(receipt) => {
        e.put(&[match receipt.kind {
          MessageChangeKind::Edit => 1,
          MessageChangeKind::AuthorRemove => 2,
          MessageChangeKind::ModeratedRemove => 3,
        }])?;
        e.string(receipt.actor.as_str())?;
      }
    }
  }
  Ok(e.bytes)
}
struct Decoder<'a> {
  bytes: &'a [u8],
}
impl<'a> Decoder<'a> {
  fn take(&mut self, n: usize) -> Result<&'a [u8], SnapshotError> {
    if n > self.bytes.len() {
      return Err(SnapshotError::InvalidFormat("truncated"));
    }
    let (value, rest) = self.bytes.split_at(n);
    self.bytes = rest;
    Ok(value)
  }
  fn byte(&mut self) -> Result<u8, SnapshotError> {
    Ok(self.take(1)?[0])
  }
  fn u32(&mut self) -> Result<u32, SnapshotError> {
    Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
  }
  fn u64(&mut self) -> Result<u64, SnapshotError> {
    Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
  }
  fn string(&mut self, max: usize) -> Result<&'a str, SnapshotError> {
    let n = self.u32()? as usize;
    if n > max {
      return Err(SnapshotError::LimitExceeded);
    }
    core::str::from_utf8(self.take(n)?)
      .map_err(|_| SnapshotError::InvalidFormat("utf8"))
  }
  fn optional_string(
    &mut self,
    max: usize,
  ) -> Result<Option<&'a str>, SnapshotError> {
    match self.byte()? {
      0 => Ok(None),
      1 => self.string(max).map(Some),
      _ => Err(SnapshotError::InvalidFormat("option_tag")),
    }
  }
}
/// Restore a versioned conversation snapshot from trusted storage.
///
/// # Errors
///
/// Rejects unsupported formats, corrupt data, invalid records and snapshots
/// outside the configured limits.
pub fn decode_snapshot(
  bytes: &[u8],
  limits: SnapshotLimits,
) -> Result<Conversation, SnapshotError> {
  tracing::debug_span!("woof.snapshot_decode").in_scope(|| {
    let result = decode(bytes, limits);
    tracing::debug!(outcome = if result.is_ok() { "ok" } else { "rejected" });
    result
  })
}
fn decode(
  bytes: &[u8],
  limits: SnapshotLimits,
) -> Result<Conversation, SnapshotError> {
  let limits = limits.validate()?;
  if bytes.len() > limits.max_bytes {
    return Err(SnapshotError::LimitExceeded);
  }
  let mut d = Decoder { bytes };
  if d.take(MAGIC.len())? != MAGIC {
    return Err(SnapshotError::InvalidFormat("version"));
  }
  let id = ConversationId::new(d.string(MAX_ID_BYTES)?)?;
  let count = d.u32()? as usize;
  if count > limits.max_messages {
    return Err(SnapshotError::LimitExceeded);
  }
  // Do not reserve count-derived memory before actual records are validated.
  let mut messages = Vec::new();
  let mut positions = BTreeMap::new();
  for index in 0..count {
    let id = MessageId::new(d.string(MAX_ID_BYTES)?)?;
    if positions.contains_key(&id) {
      return Err(SnapshotError::InvalidFormat("duplicate_id"));
    }
    let author = ActorId::new(d.string(MAX_ID_BYTES)?)?;
    let revision = d.u64()?;
    let reply_to = d
      .optional_string(MAX_ID_BYTES)?
      .map(MessageId::new)
      .transpose()?;
    if reply_to
      .as_ref()
      .is_some_and(|parent| !positions.contains_key(parent))
    {
      return Err(SnapshotError::InvalidFormat("reply_order"));
    }
    let body = d.optional_string(MAX_MESSAGE_BODY_BYTES)?;
    if let Some(body) = body {
      crate::model::text(body, "message_body", MAX_MESSAGE_BODY_BYTES)?;
    }
    let body = body.map(str::to_owned);
    let kind = match d.byte()? {
      0 => None,
      1 => Some(MessageChangeKind::Edit),
      2 => Some(MessageChangeKind::AuthorRemove),
      3 => Some(MessageChangeKind::ModeratedRemove),
      _ => return Err(SnapshotError::InvalidFormat("change_tag")),
    };
    let last_change = kind
      .map(|kind| -> Result<_, SnapshotError> {
        let actor = ActorId::new(d.string(MAX_ID_BYTES)?)?;
        Ok(MessageChangeReceipt { actor, kind })
      })
      .transpose()?;
    let valid = match &last_change {
      None => revision == 0 && body.is_some(),
      Some(receipt) => {
        revision > 0
          && match receipt.kind {
            MessageChangeKind::Edit => {
              body.is_some() && receipt.actor == author
            }
            MessageChangeKind::AuthorRemove => {
              body.is_none() && receipt.actor == author
            }
            MessageChangeKind::ModeratedRemove => body.is_none(),
          }
      }
    };
    if !valid {
      return Err(SnapshotError::InvalidFormat("lifecycle"));
    }
    positions.insert(id.clone(), index);
    messages.push(Message {
      data: MessageData { id, body, reply_to },
      author,
      revision,
      last_change,
    });
  }
  if !d.bytes.is_empty() {
    return Err(SnapshotError::InvalidFormat("trailing_bytes"));
  }
  Ok(Conversation {
    id,
    store: VecMessageStore {
      messages,
      positions,
    },
  })
}
/// Restore into an exclusively owned empty custom store. The codec stages
/// validated rows in a temporary store and moves them into the destination.
///
/// # Errors
///
/// Returns [`SnapshotError::StoreNotEmpty`] for a nonempty destination, or
/// a decoding error from [`decode_snapshot`].
pub fn decode_snapshot_with_store<S: ConversationStore>(
  bytes: &[u8],
  limits: SnapshotLimits,
  store: S,
) -> Result<Conversation<S>, SnapshotError> {
  if !store.is_empty() {
    return Err(SnapshotError::StoreNotEmpty);
  }
  let decoded = decode_snapshot(bytes, limits)?;
  let mut result = Conversation {
    id: decoded.id,
    store,
  };
  for message in decoded.store.messages {
    result.store.append(message);
  }
  Ok(result)
}
/// Load a bounded conversation snapshot from trusted storage.
///
/// # Errors
///
/// Returns [`SnapshotError::Io`] for filesystem errors or a decoding error
/// from [`decode_snapshot`].
#[cfg(feature = "std")]
pub fn load_snapshot(
  path: impl AsRef<Path>,
  limits: SnapshotLimits,
) -> Result<Conversation, SnapshotError> {
  tracing::debug_span!("woof.snapshot_load").in_scope(|| {
    let result = (|| {
      let limits = limits.validate()?;
      let mut bytes = Vec::new();
      File::open(path)?
        .take(limits.max_bytes as u64 + 1)
        .read_to_end(&mut bytes)?;
      decode_snapshot(&bytes, limits)
    })();
    tracing::debug!(outcome = if result.is_ok() { "ok" } else { "rejected" });
    result
  })
}

/// Atomically replace a snapshot file and synchronize its parent directory.
///
/// Requires a trusted local directory and a single writer. To coordinate a
/// durable update, save a candidate before publishing it in memory.
///
/// # Errors
///
/// [`SnapshotSaveError::BeforeReplace`] leaves the old destination in place.
/// [`SnapshotSaveError::AfterReplace`] means the new name is visible but
/// its durability is uncertain.
#[cfg(all(feature = "std", unix))]
pub fn save_snapshot<S: ConversationStore>(
  path: impl AsRef<Path>,
  conversation: &Conversation<S>,
  limits: SnapshotLimits,
) -> Result<(), SnapshotSaveError> {
  let bytes = encode_snapshot(conversation, limits)
    .map_err(SnapshotSaveError::BeforeReplace)?;
  tracing::debug_span!("woof.snapshot_save").in_scope(|| {
    let result = replace(path.as_ref(), &bytes);
    tracing::debug!(
      outcome = match &result {
        Ok(()) => "ok",
        Err(SnapshotSaveError::BeforeReplace(_)) => "before_replace",
        Err(SnapshotSaveError::AfterReplace(_)) => "after_replace",
      }
    );
    result
  })
}
#[cfg(all(feature = "std", unix))]
fn replace(path: &Path, bytes: &[u8]) -> Result<(), SnapshotSaveError> {
  replace_with(path, bytes, |_| Ok(()))
}
#[cfg(all(feature = "std", unix))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
  Write,
  FileSync,
  Rename,
  DirectorySync,
}
#[cfg(all(feature = "std", unix))]
fn replace_with(
  path: &Path,
  bytes: &[u8],
  mut hook: impl FnMut(Stage) -> io::Result<()>,
) -> Result<(), SnapshotSaveError> {
  use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    sync::atomic::{AtomicU64, Ordering},
  };
  static NEXT: AtomicU64 = AtomicU64::new(0);
  let before = |e| SnapshotSaveError::BeforeReplace(SnapshotError::Io(e));
  let parent = path
    .parent()
    .filter(|p| !p.as_os_str().is_empty())
    .unwrap_or_else(|| Path::new("."));
  let name = path.file_name().ok_or_else(|| {
    before(io::Error::new(
      io::ErrorKind::InvalidInput,
      "snapshot file name required",
    ))
  })?;
  let directory = File::open(parent).map_err(before)?;
  let mut staging = None;
  for _ in 0..128 {
    let mut temp_name = name.to_os_string();
    temp_name.push(format!(
      ".woof-{}-{}.tmp",
      std::process::id(),
      NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let temp = parent.join(temp_name);
    match OpenOptions::new()
      .write(true)
      .create_new(true)
      .mode(0o600)
      .open(&temp)
    {
      Ok(file) => {
        staging = Some((temp, file));
        break;
      }
      Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
      Err(e) => return Err(before(e)),
    }
  }
  let (temp, mut file) = staging.ok_or_else(|| {
    before(io::Error::new(
      io::ErrorKind::AlreadyExists,
      "staging name collisions",
    ))
  })?;
  let prepared = (|| {
    hook(Stage::Write)?;
    file.write_all(bytes)?;
    hook(Stage::FileSync)?;
    file.sync_all()?;
    hook(Stage::Rename)?;
    fs::rename(&temp, path)
  })();
  if let Err(e) = prepared {
    let _ = fs::remove_file(&temp);
    return Err(before(e));
  }
  hook(Stage::DirectorySync)
    .and_then(|()| directory.sync_all())
    .map_err(SnapshotSaveError::AfterReplace)
}

#[cfg(test)]
mod tests {
  use super::{
    decode_snapshot, encode_snapshot, SnapshotError, SnapshotLimits,
  };
  #[cfg(all(feature = "std", unix))]
  use super::{
    io, load_snapshot, replace_with, save_snapshot, SnapshotSaveError, Stage,
  };
  use crate::common::Principal;
  use crate::conversation::{MessageChangeKind, MessageChangeReceipt};
  use crate::limits::MAX_SNAPSHOT_BYTES;
  use crate::{
    ActorId, Conversation, ConversationId, MessageChange, MessageDraft,
    MessageId,
  };
  fn sample() -> (Conversation, Principal, MessageId) {
    let p = Principal::new("actor:a");
    let id = MessageId::new("message:a").unwrap();
    let mut c = Conversation::new(ConversationId::new("room:a").unwrap());
    c.append(
      &p,
      MessageDraft {
        id: id.clone(),
        body: "secret original text".into(),
        reply_to: None,
      },
    )
    .unwrap();
    (c, p, id)
  }
  #[test]
  fn roundtrip_tombstones_preserve_retries_without_old_text() {
    let (mut c, p, id) = sample();
    c.edit(&p, &id, 0, "replacement text".into()).unwrap();
    let encoded = encode_snapshot(&c, SnapshotLimits::default()).unwrap();
    assert!(!encoded.windows(20).any(|s| s == b"secret original text"));
    let mut restored =
      decode_snapshot(&encoded, SnapshotLimits::default()).unwrap();
    assert_eq!(
      restored.edit(&p, &id, 0, "replacement text".into()),
      Ok(MessageChange::Unchanged)
    );
    restored.remove(&p, &id, 1).unwrap();
    let encoded =
      encode_snapshot(&restored, SnapshotLimits::default()).unwrap();
    assert!(!encoded.windows(16).any(|s| s == b"replacement text"));
    let mut restored =
      decode_snapshot(&encoded, SnapshotLimits::default()).unwrap();
    assert_eq!(restored.remove(&p, &id, 1), Ok(MessageChange::Unchanged));
    assert!(restored.edit(&p, &id, 2, "resurrect".into()).is_err());
    assert!(restored
      .append(
        &p,
        MessageDraft {
          id: id.clone(),
          body: "resurrect".into(),
          reply_to: None
        }
      )
      .is_err());
    assert_eq!(
      encoded,
      encode_snapshot(&restored, SnapshotLimits::default()).unwrap()
    );
  }
  #[test]
  fn lifecycle_schema_exhaustive_combinations() {
    for revision in [0, 1, u64::MAX] {
      for present in [false, true] {
        for tag in 0..4 {
          for same_actor in [false, true] {
            let (mut c, _, _) = sample();
            let m = &mut c.store.messages[0];
            m.revision = revision;
            m.data.body = present.then(|| "text".into());
            m.last_change = match tag {
              0 => None,
              _ => Some(MessageChangeReceipt {
                actor: ActorId::new(if same_actor {
                  "actor:a"
                } else {
                  "actor:b"
                })
                .unwrap(),
                kind: match tag {
                  1 => MessageChangeKind::Edit,
                  2 => MessageChangeKind::AuthorRemove,
                  _ => MessageChangeKind::ModeratedRemove,
                },
              }),
            };
            let valid = if tag == 0 {
              revision == 0 && present
            } else {
              revision > 0
                && match tag {
                  1 => present && same_actor,
                  2 => !present && same_actor,
                  _ => !present,
                }
            };
            let bytes = encode_snapshot(&c, SnapshotLimits::default()).unwrap();
            assert_eq!(
              decode_snapshot(&bytes, SnapshotLimits::default()).is_ok(),
              valid,
              "{revision}/{present}/{tag}/{same_actor}"
            );
          }
        }
      }
    }
  }
  #[test]
  fn parser_bounds_corruption_and_canonical_single_byte_mutations() {
    let (c, _, _) = sample();
    let bytes = encode_snapshot(&c, SnapshotLimits::default()).unwrap();
    for n in 0..bytes.len() {
      assert!(decode_snapshot(&bytes[..n], SnapshotLimits::default()).is_err());
    }
    let mut extra = bytes.clone();
    extra.push(0);
    assert!(decode_snapshot(&extra, SnapshotLimits::default()).is_err());
    assert!(decode_snapshot(
      &bytes,
      SnapshotLimits {
        max_bytes: bytes.len() - 1,
        max_messages: 1
      }
    )
    .is_err());
    assert!(encode_snapshot(
      &c,
      SnapshotLimits {
        max_bytes: bytes.len() - 1,
        max_messages: 1
      }
    )
    .is_err());
    assert!(decode_snapshot(
      &bytes,
      SnapshotLimits {
        max_bytes: MAX_SNAPSHOT_BYTES,
        max_messages: 0
      }
    )
    .is_err());
    assert!(decode_snapshot(
      &bytes,
      SnapshotLimits {
        max_bytes: MAX_SNAPSHOT_BYTES + 1,
        max_messages: 1
      }
    )
    .is_err());
    for index in 0..bytes.len() {
      for value in 0..=255 {
        let mut mutation = bytes.clone();
        mutation[index] = value;
        if let Ok(decoded) =
          decode_snapshot(&mutation, SnapshotLimits::default())
        {
          assert_eq!(
            mutation,
            encode_snapshot(&decoded, SnapshotLimits::default()).unwrap()
          );
        }
      }
    }
    let mut oversized = bytes.clone();
    oversized[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
      decode_snapshot(&oversized, SnapshotLimits::default()),
      Err(SnapshotError::LimitExceeded)
    ));
    let mut huge_count = bytes.clone();
    huge_count[18..22].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
      decode_snapshot(&huge_count, SnapshotLimits::default()),
      Err(SnapshotError::LimitExceeded)
    ));
  }
  #[test]
  fn rejects_duplicate_ids_and_forward_replies() {
    let (mut c, _, id) = sample();
    c.store.messages.push(c.store.messages[0].clone());
    assert!(matches!(
      decode_snapshot(
        &encode_snapshot(&c, SnapshotLimits::default()).unwrap(),
        SnapshotLimits::default()
      ),
      Err(SnapshotError::InvalidFormat("duplicate_id"))
    ));
    c.store.messages.pop();
    c.store.messages[0].data.reply_to = Some(id);
    assert!(matches!(
      decode_snapshot(
        &encode_snapshot(&c, SnapshotLimits::default()).unwrap(),
        SnapshotLimits::default()
      ),
      Err(SnapshotError::InvalidFormat("reply_order"))
    ));
  }
  #[cfg(all(feature = "std", unix))]
  #[test]
  fn relative_filename_and_load_budget() {
    use crate::common::TempDir;
    use std::{env, path::Path, process::Command};

    const CHILD: &str = "WOOF_RELATIVE_SNAPSHOT_TEST_CHILD";
    if env::var_os(CHILD).is_none() {
      let dir = TempDir::new();
      let output = Command::new(env::current_exe().unwrap())
        .args([
          "--exact",
          "snapshot::tests::relative_filename_and_load_budget",
        ])
        .current_dir(dir.path())
        .env(CHILD, "1")
        .output()
        .unwrap();
      assert!(
        output.status.success() && dir.path().join("state").is_file(),
        "{}",
        std::string::String::from_utf8_lossy(&output.stdout),
      );
      return;
    }

    let path = Path::new("state");
    let (c, _, _) = sample();
    save_snapshot(path, &c, SnapshotLimits::default()).unwrap();
    let bytes = std::fs::read(path).unwrap();
    assert!(matches!(
      load_snapshot(
        path,
        SnapshotLimits {
          max_bytes: bytes.len() - 1,
          max_messages: 1
        }
      ),
      Err(SnapshotError::LimitExceeded)
    ));
    assert_eq!(
      load_snapshot(path, SnapshotLimits::default())
        .unwrap()
        .len(),
      1
    );
  }
  #[cfg(all(feature = "std", unix))]
  #[test]
  fn replacement_failure_stages_preserve_or_publish_exactly() {
    use crate::common::TempDir;
    use std::fs;

    let dir = TempDir::new();
    let path = dir.path().join("state");
    for fail in [
      Stage::Write,
      Stage::FileSync,
      Stage::Rename,
      Stage::DirectorySync,
    ] {
      fs::write(&path, b"old").unwrap();
      let result = replace_with(&path, b"new", |stage| {
        if stage == fail {
          Err(io::Error::other("injected"))
        } else {
          Ok(())
        }
      });
      if fail == Stage::DirectorySync {
        assert!(matches!(result, Err(SnapshotSaveError::AfterReplace(_))));
        assert_eq!(fs::read(&path).unwrap(), b"new");
      } else {
        assert!(matches!(result, Err(SnapshotSaveError::BeforeReplace(_))));
        assert_eq!(fs::read(&path).unwrap(), b"old");
      }
      assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
    let (mut c, p, id) = sample();
    save_snapshot(&path, &c, SnapshotLimits::default()).unwrap();
    assert_eq!(
      load_snapshot(&path, SnapshotLimits::default())
        .unwrap()
        .get(&id),
      c.get(&id)
    );
    c.remove(&p, &id, 0).unwrap();
    save_snapshot(&path, &c, SnapshotLimits::default()).unwrap();
    assert!(load_snapshot(&path, SnapshotLimits::default())
      .unwrap()
      .get(&id)
      .unwrap()
      .data()
      .body
      .is_none());
    fs::write(&path, b"bad").unwrap();
    assert!(load_snapshot(&path, SnapshotLimits::default()).is_err());
  }
}
