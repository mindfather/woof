//! Hard limits enforced by the kernel and built-in codecs.

/// Maximum UTF-8 byte length of a namespaced identifier.
pub const MAX_ID_BYTES: usize = 256;
/// Maximum UTF-8 byte length of an artifact revision label.
pub const MAX_ARTIFACT_REVISION_BYTES: usize = 4096;
/// Maximum UTF-8 byte length of an artifact media type.
pub const MAX_MEDIA_TYPE_BYTES: usize = 256;
/// Maximum UTF-8 byte length of an artifact location.
pub const MAX_ARTIFACT_LOCATION_BYTES: usize = 4096;
/// Maximum UTF-8 byte length of a contribution rationale.
pub const MAX_RATIONALE_BYTES: usize = 65_536;
/// Maximum UTF-8 byte length of a lifecycle change reason.
pub const MAX_CHANGE_REASON_BYTES: usize = 65_536;
/// Maximum UTF-8 byte length of a discussion system label.
pub const MAX_DISCUSSION_SYSTEM_BYTES: usize = 256;
/// Maximum UTF-8 byte length of a discussion locator.
pub const MAX_DISCUSSION_REFERENCE_BYTES: usize = 4096;
/// Maximum entries per context or payload field map.
pub const MAX_FIELDS: usize = 32;
/// Maximum UTF-8 byte length of a field key.
pub const MAX_FIELD_KEY_BYTES: usize = 128;
/// Maximum UTF-8 byte length of a field value.
pub const MAX_FIELD_VALUE_BYTES: usize = 4096;
/// Maximum summed UTF-8 byte lengths of keys and values per field map.
pub const MAX_FIELD_BYTES: usize = 32_768;
/// Maximum links per contribution, including duplicates.
pub const MAX_LINKS: usize = 128;
/// Maximum nodes admitted to a graph traversal, including absent nodes.
pub const MAX_TRAVERSAL_NODES: usize = 10_000;
/// Maximum graph traversal depth, counting the root as depth zero.
pub const MAX_TRAVERSAL_DEPTH: usize = 128;
/// Maximum UTF-8 byte length of a message body.
pub const MAX_MESSAGE_BODY_BYTES: usize = 32_768;
/// Maximum messages requested per page.
pub const MAX_PAGE: usize = 1000;
/// Maximum encoded bytes in a conversation snapshot.
pub const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;
/// Maximum message rows in a conversation snapshot.
pub const MAX_SNAPSHOT_MESSAGES: usize = 100_000;
/// Maximum byte length of an ASCII schema part identifier.
pub const MAX_PART_ID_BYTES: usize = 32;
/// Maximum named slots in a built-in schema list.
pub const MAX_SCHEMA_SLOTS: usize = 8;
/// Maximum basis references in a built-in assessment or objection.
pub const MAX_SCHEMA_BASIS: usize = 8;
/// Maximum references per list in the built-in adoption schema.
pub const MAX_SCHEMA_ADOPTION_REFERENCES: usize = 4;
