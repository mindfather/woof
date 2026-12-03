//! Bounded current-state snapshots for trusted, single-writer storage.
use crate::conversation::{Message, MessageChangeKind, MessageChangeReceipt, MessageData};
use crate::{
    ActorId, Conversation, ConversationId, ConversationStore, Error, MessageId, MessageStateRead,
    VecMessageStore,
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
const MAX_BYTES: usize = 64 * 1024 * 1024;
const MAX_MESSAGES: usize = 100_000;

/// Resource caps, checked before decoding allocations. These are not storage quotas.
#[derive(Clone, Copy, Debug)]
pub struct SnapshotLimits {
    pub max_bytes: usize,
    pub max_messages: usize,
}
impl Default for SnapshotLimits {
    fn default() -> Self {
        Self {
            max_bytes: MAX_BYTES,
            max_messages: MAX_MESSAGES,
        }
    }
}
impl SnapshotLimits {
    fn validate(self) -> Result<Self, SnapshotError> {
        if self.max_bytes == 0 || self.max_bytes > MAX_BYTES || self.max_messages > MAX_MESSAGES {
            Err(SnapshotError::InvalidLimits)
        } else {
            Ok(self)
        }
    }
}
#[derive(Debug)]
pub enum SnapshotError {
    InvalidLimits,
    LimitExceeded,
    InvalidFormat(&'static str),
    InvalidRecord(Error),
    #[cfg(feature = "std")]
    Io(io::Error),
}
impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLimits => f.write_str("snapshot limits are zero or exceed hard ceilings"),
            Self::LimitExceeded => {
                f.write_str("snapshot exceeds configured byte or message limits")
            }
            Self::InvalidFormat(reason) => write!(f, "invalid snapshot format: {reason}"),
            Self::InvalidRecord(err) => write!(f, "invalid record in snapshot: {err}"),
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

/// Replacement errors distinguish an unchanged destination from uncertain durability.
#[cfg(feature = "std")]
#[derive(Debug)]
pub enum SnapshotSaveError {
    /// Replacement was not performed by this call. A private staging file may remain.
    BeforeReplace(SnapshotError),
    /// New bytes were renamed into place, but directory synchronization failed.
    /// Do not assume the old snapshot is still current, or blindly retry stale data.
    AfterReplace(io::Error),
}
#[cfg(feature = "std")]
impl fmt::Display for SnapshotSaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BeforeReplace(err) => write!(f, "snapshot save failed before replace: {err}"),
            Self::AfterReplace(err) => {
                write!(
                    f,
                    "snapshot replaced on disk but directory sync failed: {err}"
                )
            }
        }
    }
}
#[cfg(feature = "std")]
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
/// Encodes only current bodies and tombstones; no previous body or command payload.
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
        core::str::from_utf8(self.take(n)?).map_err(|_| SnapshotError::InvalidFormat("utf8"))
    }
    fn optional_string(&mut self, max: usize) -> Result<Option<&'a str>, SnapshotError> {
        match self.byte()? {
            0 => Ok(None),
            1 => self.string(max).map(Some),
            _ => Err(SnapshotError::InvalidFormat("option_tag")),
        }
    }
}
/// Restore a complete snapshot from **trusted storage**. This authenticates nobody.
/// Host storage integrity and anti-rollback checks are mandatory; do not expose as
/// a client import endpoint. Invalid input never modifies an existing conversation.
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
fn decode(bytes: &[u8], limits: SnapshotLimits) -> Result<Conversation, SnapshotError> {
    let limits = limits.validate()?;
    if bytes.len() > limits.max_bytes {
        return Err(SnapshotError::LimitExceeded);
    }
    let mut d = Decoder { bytes };
    if d.take(MAGIC.len())? != MAGIC {
        return Err(SnapshotError::InvalidFormat("version"));
    }
    let id = ConversationId::new(d.string(256)?)?;
    let count = d.u32()? as usize;
    if count > limits.max_messages {
        return Err(SnapshotError::LimitExceeded);
    }
    // Do not reserve count-derived memory before actual records are validated.
    let mut messages = Vec::new();
    let mut positions = BTreeMap::new();
    for index in 0..count {
        let id = MessageId::new(d.string(256)?)?;
        if positions.contains_key(&id) {
            return Err(SnapshotError::InvalidFormat("duplicate_id"));
        }
        let author = ActorId::new(d.string(256)?)?;
        let revision = d.u64()?;
        let reply_to = d.optional_string(256)?.map(MessageId::new).transpose()?;
        if reply_to
            .as_ref()
            .is_some_and(|parent| !positions.contains_key(parent))
        {
            return Err(SnapshotError::InvalidFormat("reply_order"));
        }
        let body = d.optional_string(32768)?.map(str::to_owned);
        if let Some(body) = &body {
            crate::model::text(body, "message_body", 32768)?;
        }
        let kind = match d.byte()? {
            0 => None,
            1 => Some(MessageChangeKind::Edit),
            2 => Some(MessageChangeKind::AuthorRemove),
            3 => Some(MessageChangeKind::ModeratedRemove),
            _ => return Err(SnapshotError::InvalidFormat("change_tag")),
        };
        let last_change = kind
            .map(|kind| -> Result<_, SnapshotError> {
                let actor = ActorId::new(d.string(256)?)?;
                Ok(MessageChangeReceipt { actor, kind })
            })
            .transpose()?;
        let valid = match &last_change {
            None => revision == 0 && body.is_some(),
            Some(receipt) => {
                revision > 0
                    && match receipt.kind {
                        MessageChangeKind::Edit => body.is_some() && receipt.actor == author,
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
/// Restore into an exclusively owned empty custom store after validating the whole
/// snapshot. Temporary default rows are moved, not cloned, into the new backend.
/// The bounded temporary representation may increase peak memory during conversion.
/// This is the same trusted-storage boundary as [`decode_snapshot`].
pub fn decode_snapshot_with_store<S: ConversationStore>(
    bytes: &[u8],
    limits: SnapshotLimits,
    store: S,
) -> Result<Conversation<S>, SnapshotError> {
    if !store.is_empty() {
        return Err(Error::InvalidField("nonempty_conversation_store").into());
    }
    let decoded = decode_snapshot(bytes, limits)?;
    let mut result = Conversation::from_empty_store(decoded.id, store)?;
    for message in decoded.store.messages {
        result.store.append(message);
    }
    Ok(result)
}
/// Bounded loading, no fallback to older snapshots on corruption.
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

/// Atomically replace one trusted snapshot path on Unix, then sync its directory.
/// Requires a trusted local filesystem and directory, without hostile symlink or
/// directory mutation. Single writer only; no locking or stale-write detection.
/// Prepare a candidate, save it, then publish the in-memory
/// candidate; mutating a live Conversation followed by save is not a transaction.
/// Does not erase old disk blocks, backups, snapshots, or process-held clones.
#[cfg(feature = "std")]
pub fn save_snapshot<S: ConversationStore>(
    path: impl AsRef<Path>,
    conversation: &Conversation<S>,
    limits: SnapshotLimits,
) -> Result<(), SnapshotSaveError> {
    let bytes = encode_snapshot(conversation, limits).map_err(SnapshotSaveError::BeforeReplace)?;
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
#[cfg(all(feature = "std", not(unix)))]
fn replace(_: &Path, _: &[u8]) -> Result<(), SnapshotSaveError> {
    Err(SnapshotSaveError::BeforeReplace(SnapshotError::Io(
        io::Error::new(
            io::ErrorKind::Unsupported,
            "snapshot replacement currently requires Unix",
        ),
    )))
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
    use super::*;
    use crate::{AuthenticatedPrincipal, Inserted, MessageDraft};
    struct Principal(ActorId);
    impl AuthenticatedPrincipal for Principal {
        fn actor(&self) -> &ActorId {
            &self.0
        }
    }
    fn sample() -> (Conversation, Principal, MessageId) {
        let p = Principal(ActorId::new("actor:a").unwrap());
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
        let mut restored = decode_snapshot(&encoded, SnapshotLimits::default()).unwrap();
        assert_eq!(
            restored.edit(&p, &id, 0, "replacement text".into()),
            Ok(Inserted::AlreadyPresent)
        );
        restored.remove(&p, &id, 1).unwrap();
        let encoded = encode_snapshot(&restored, SnapshotLimits::default()).unwrap();
        assert!(!encoded.windows(16).any(|s| s == b"replacement text"));
        let mut restored = decode_snapshot(&encoded, SnapshotLimits::default()).unwrap();
        assert_eq!(restored.remove(&p, &id, 1), Ok(Inserted::AlreadyPresent));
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
                                actor: ActorId::new(if same_actor { "actor:a" } else { "actor:b" })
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
                max_bytes: MAX_BYTES,
                max_messages: 0
            }
        )
        .is_err());
        assert!(decode_snapshot(
            &bytes,
            SnapshotLimits {
                max_bytes: MAX_BYTES + 1,
                max_messages: 1
            }
        )
        .is_err());
        for index in 0..bytes.len() {
            for value in 0..=255 {
                let mut mutation = bytes.clone();
                mutation[index] = value;
                if let Ok(decoded) = decode_snapshot(&mutation, SnapshotLimits::default()) {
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
        let path =
            std::path::PathBuf::from(format!("woof-relative-snapshot-{}.tmp", std::process::id()));
        // Refuse to touch an existing path; this test owns only its synthetic file.
        let owned = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        drop(owned);
        let (c, _, _) = sample();
        save_snapshot(&path, &c, SnapshotLimits::default()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(matches!(
            load_snapshot(
                &path,
                SnapshotLimits {
                    max_bytes: bytes.len() - 1,
                    max_messages: 1
                }
            ),
            Err(SnapshotError::LimitExceeded)
        ));
        assert_eq!(
            load_snapshot(&path, SnapshotLimits::default())
                .unwrap()
                .len(),
            1
        );
        std::fs::remove_file(path).unwrap();
    }
    #[cfg(all(feature = "std", unix))]
    #[test]
    fn replacement_failure_stages_preserve_or_publish_exactly() {
        use std::{
            fs,
            sync::atomic::{AtomicU64, Ordering},
        };
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "woof-snapshot-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("state");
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
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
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
        fs::remove_dir_all(&dir).unwrap();
    }
}
