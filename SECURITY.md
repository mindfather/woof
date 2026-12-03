# Security policy

## Supported versions

Only the latest commit on `master` is supported. I review private reports and
respond on a best-effort basis, with no guaranteed response time.

## Reporting a vulnerability

Use [GitHub private vulnerability reporting][report] for `mindfather/woof`.
Include the affected commit, the impact, and enough detail to reproduce the
problem. Keep vulnerability reports out of public issues and pull requests.

[report]: https://github.com/mindfather/woof/security/advisories/new

## Trust boundaries

- Implement `AuthenticatedPrincipal` and `ConversationModerator` on trusted
  host session types, not on untrusted client request data.
- A `Graph` or `Conversation` exposes all of its records to callers with read
  access. The host must enforce permissions and isolate private data in separate
  partitions.
- Pass bytes to `woof::snapshot::decode_snapshot` or `load_snapshot` only
  from trusted storage. The host verifies provenance and prevents rollback.
- The workbench binds to `127.0.0.1`. It rejects browser writes from untrusted
  origins and does not fetch remote URLs. The local persona switcher simulates
  different authors; it does not authenticate users.
