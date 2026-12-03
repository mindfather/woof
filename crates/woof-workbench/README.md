# woof-workbench

A thin local HTTP server and Svelte 5 frontend over `woof` for experimenting with
wrapping-commentary layouts, excerpt anchoring, structured pushback, and
machine-readable exports.

![woof-workbench three-column layout](assets/workbench.png)

## Architecture

- **Single-pass read index (`src/projections/`):** Builds a borrowed
  `GraphIndex` in one O(R + E) pass over `woof::Graph` so lineage collapse,
  case-scoped applicability, margins, and static exports avoid repeated full-graph
  scans.
- **Append-only JSONL command log (`src/store.rs`):** Every write runs through
  `woof`'s real `Graph`, `schema::contribute_checked`, and `Conversation` APIs
  before appending one JSON line to `.woof-workbench/partition.jsonl`, replayed
  through `woof` on startup.
- **Localhost-only server (`src/server.rs`):** Synchronous `tiny_http` server
  bound to `127.0.0.1`, restricting CORS to explicit localhost origins and
  rejecting cross-origin `POST` writes with HTTP `403`. Never fetches remote URLs.
- **Minimal Svelte 5 UI (`web/`):** Builds via `vite-plugin-singlefile` into one
  self-contained `web/dist/index.html` (~41 kB gzipped). Static HTML exports
  inject `window.__WOOF_STATIC_BUNDLE__` into the same bundle so snapshots work
  offline from `file://`.

## HTTP Endpoints

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/` | Serves the Svelte 5 workbench UI |
| `GET` | `/api/v1/health` | Health check (`{"ok": true, "engine": "woof/v1"}`) |
| `GET` | `/api/v1/partition.json` | Lightweight partition overview (omits `focus_views`) |
| `GET` | `/api/v1/partition.md` | Deterministic Markdown brief of the partition |
| `GET` | `/api/v1/focus.json?id=<id>&frame=<optional>` | Focused record view (left/center/right/bottom bands) |
| `GET` | `/api/v1/focus.md?id=<id>&frame=<optional>` | Deterministic Markdown brief for the focused record |
| `GET` | `/api/v1/export.html` | Self-contained offline HTML export (`503` if UI unbuilt) |
| `GET` | `/api/v1/log.jsonl` | Raw append-only JSONL command log |
| `POST` | `/api/v1/artifacts` | Add a local Markdown/text OP |
| `POST` | `/api/v1/notes` | Add a plain note (optionally minting an excerpt anchor) |
| `POST` | `/api/v1/friction` | Record lineage, objection, case check, goal, revision, or withdrawal |
| `POST` | `/api/v1/messages` | Post a message to the shoutbox (`Conversation`) |
| `POST` | `/api/v1/messages/edit` | Author edit with checked revision |
| `POST` | `/api/v1/messages/remove` | Author terminal body removal |
| `POST` | `/api/v1/messages/promote` | Promote a shoutbox remark to a durable `Contribution` |
| `POST` | `/api/v1/reset-seed` | Reset the local JSONL log back to the sample corpus |

## Quickstart

```sh
pnpm --dir crates/woof-workbench/web install --frozen-lockfile
node --test crates/woof-workbench/web/src/lib/markdown.test.js
pnpm --dir crates/woof-workbench/web build
RUST_LOG=info,woof=debug cargo run --locked -p woof-workbench -- --port 3847
```

Setting `RUST_LOG=info,woof=debug` installs the host `tracing-subscriber` with
nested `http.request` -> `woof.*` spans without logging user payloads or IDs.
