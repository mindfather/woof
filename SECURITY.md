# Security Policy

## Trust Boundaries

`woof` is a small, in-memory library—not an authentication service, access-control
layer, or production database. Keep these explicit boundaries in mind:

- **`AuthenticatedPrincipal` and `ConversationModerator`** are trusted host
  contracts. Never implement them directly on untrusted client request data.
- **Visibility partitions:** Every `Graph` and `Conversation` exposes all of its
  records to callers with read access. Hosts must enforce access control outside
  the engine or isolate tenants into separate partitions.
- **Snapshots:** `woof::snapshot::decode_snapshot` and `load_snapshot` are
  trusted-storage restore APIs, not untrusted network import or signature
  verification APIs.
- **Local workbench (`crates/woof-workbench`):** Binds to `127.0.0.1` only,
  rejects cross-origin `POST` writes from non-local origins with HTTP `403`, and
  never fetches remote URLs. Its persona switcher is a local testing harness, not
  authentication.

## Reporting a Vulnerability

Please report security issues privately via GitHub's private vulnerability
reporting (Security Advisories) on `mindfather/woof`, or open a minimal issue
without exploit details if private reporting is unavailable.
