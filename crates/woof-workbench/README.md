# woof-workbench

The workbench is a local app for reviewing documents. Put the source text in
the center, follow evidence and objections in the margins, and keep decisions
and a scratch chat below. Quote a passage to discuss it, or open a note in the
center to read its sources and replies.

![The workbench shows a document, two margins, and decisions](assets/workbench.png)

## Quickstart

From the repository root, with Rust, Node.js, and pnpm installed:

```sh
pnpm --dir crates/woof-workbench/web install --frozen-lockfile
pnpm --dir crates/woof-workbench/web run build
cargo run --locked -p woof-workbench
```

Open <http://127.0.0.1:3847>. A new log starts with two fictional sample docs.
To start fresh with the samples, use **Reset**. This replaces the existing log.
The persona menu switches between local authors so you can try replying to and
revising notes. It is not authentication.

Use `scripts/check.sh workbench` to verify the server and
`scripts/check.sh web` to verify the frontend. Set `RUST_LOG=info,woof=debug`
to enable debug events from the kernel; the workbench installs its tracing
subscriber whether or not the variable is set.

### Flags

| Flag | Meaning |
| --- | --- |
| `--port <port>` | Port on `127.0.0.1`. Defaults to `3847`. |
| `--data <path>` | JSONL log. Defaults to `.woof-workbench/partition.jsonl` in the working directory. |
| `--web-dist <path>` | Built `index.html`. Defaults to `crates/woof-workbench/web/dist/index.html` relative to the working directory. Set this when launching from elsewhere. |
| `--dev-origin <origin>` | Allow one additional browser origin, such as `http://localhost:5173` for Vite. No development origin is allowed by default. |
| `--export-static <path>` | Write one read-only HTML file containing the app, the partition, and unfiltered focus briefs, then exit. Requires built frontend HTML. |
| `--export-md <path>` | Write the partition's Markdown brief, then exit. |

The export flags are mutually exclusive and do not start the server. Exports
read the existing log or use the sample records in memory if the log is missing
or empty. They create parent directories and replace the named output file.
The destination must not be the `--data` path, even if the log is missing.
This includes paths that refer to the same log through a symbolic or hard link.

For live frontend development, run the server with
`--dev-origin http://localhost:5173` and start Vite with
`pnpm --dir crates/woof-workbench/web run dev`. Vite proxies API requests to
port `3847`.

## How it fits together

The Rust server passes writes through `woof`'s graph, schema, and conversation
APIs. The read index gathers records, links, and decoded schemas in one pass;
the views then traverse that index to assemble the relevant records for each
document. The HTML export embeds those views and their server-rendered
Markdown, so the same briefs are available without a network connection.

The listener accepts only `127.0.0.1:<port>` and `localhost:<port>` as `Host`
headers. Browser writes with an `Origin` header must come from one of those
HTTP origins or the explicitly configured development origin. POST bodies may
be at most 2 MiB. The workbench never fetches remote document URLs.

## JSONL command log

Each nonblank line is a JSON object. A single command has an `op` field:
`add_artifact`, `contribute`, `change`, `append_message`, `edit_message`, or
`remove_message`. A write that creates several records, such as a note with
an excerpt or a replacement with its revision, uses one line of the form
`{"batch":[...]}` with the commands in order. Each whole write is validated
before appending; it is published to the live store only after the append
succeeds. Startup replays the lines in order through the same `woof` APIs.

For example, an artifact entry looks like this (on one line):

```json
{"op":"add_artifact","actor":"actor:you","id":"artifact:notes","subject":"subject:review","title":"Session notes","revision":"v1","media_type":"text/markdown","body_markdown":"A short note."}
```

This log includes original and edited chat text. Removing a message hides its
body in the app; it does not erase earlier commands from the log. Back up the
log before resetting. Do not point multiple running workbenches at the same log.

## HTTP endpoints

For POST requests, send JSON. The fields below are required unless marked
optional. `actor` is the local author ID; `target_id` is a graph record ID.

| Method | Path | Purpose or request fields |
| --- | --- | --- |
| GET | `/`, `/index.html` | Workbench app. |
| GET | `/api/v1/health` | Returns `{"ok":true,"engine":"woof/v1"}`. |
| GET | `/api/v1/partition.json` | List of artifacts, goals, and records. |
| GET | `/api/v1/partition.md` | Partition Markdown brief. |
| GET | `/api/v1/focus.json?id=<id>` | One record with its reading layout. Optional `frame` query parameter. |
| GET | `/api/v1/focus.md?id=<id>` | The focused record's Markdown brief. Optional `frame` query parameter. |
| GET | `/api/v1/export.html` | Offline HTML download; `503` if the frontend is not built. |
| GET | `/api/v1/log.jsonl` | Raw JSONL command log. |
| POST | `/api/v1/artifacts` | `actor`, `title`, `body_markdown`; optional `subject`, `revision`, `location`, `source_note`. |
| POST | `/api/v1/notes` | `actor`, `target_id`, `rationale`; optional `title`, `kind`, `active_frame`, `quote`. |
| POST | `/api/v1/friction` | `actor`, `target_id`, `move`, and fields from the table below. |
| POST | `/api/v1/messages` | `actor`, `conversation_id`, `body`; optional `reply_to`. |
| POST | `/api/v1/messages/edit` | `actor`, `conversation_id`, `id`, `expected_revision`, `body`. |
| POST | `/api/v1/messages/remove` | `actor`, `conversation_id`, `id`, `expected_revision`. |
| POST | `/api/v1/messages/promote` | `actor`, `conversation_id`, `message_id`, `target_id`, `rationale`; optional `title`, `kind`. |
| POST | `/api/v1/reset-seed` | Replace the log with sample data. No fields. |
| OPTIONS | Any path | Browser preflight; returns CORS headers only to an allowed origin. |

| `move` | Additional fields |
| --- | --- |
| `same_source` | `source_id`, `rationale`; optional `role` (`reported_from`, `transformed_from`, `observed_from`). |
| `challenge_point` | `issue`, `rationale`; optional `target_part`, `counter_id`. |
| `does_not_apply` | `rationale`; for rules, provide either `case_id` or `case_label`, plus optional `clause` and `answer`. For other records, omit the case and clause and omit `answer` or use `denied`. |
| `different_goal` | `rationale`; optional `frame_id`, `goal_label`. |
| `update_earlier_take` | `new_rationale`, `reason`. |
| `withdraw` | `reason`. |

Valid `issue` values are `premise_not_established`, `inference_unsupported`,
`inapplicable`, `misattributed`, and `counter_evidence`. Valid `answer` values
are `affirmed`, `denied` (the default), `undetermined`, and `outside_scope`.
Successful mutations that create or update a record return its `record_id`
and insertion outcome. Errors return an `error` message; missing targets use
`404`, revision conflicts use `409`, and large bodies use `413`.
