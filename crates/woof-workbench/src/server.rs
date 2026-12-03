//! Synchronous localhost HTTP server (`tiny_http`) exposing the web UI and
//! JSON/Markdown/static-HTML endpoints over the local `woof` store.
//!
//! No request handler panics on lock poison or header construction, and cross-origin
//! writes from arbitrary websites are rejected with HTTP 403.

use std::fs;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Deserialize;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::markdown::{render_focus_markdown, render_partition_markdown};
use crate::projections::{project_focus, project_partition, project_static_bundle};
use crate::store::{
    slugify, Command, CreateArtifactRequest, CreateNoteRequest, FrictionMoveRequest,
    PromoteMessageRequest, WorkbenchError, WorkbenchStore,
};

pub struct ServerConfig {
    pub bind_addr: String,
    pub web_dist_html: PathBuf,
}

pub fn run_server(
    store: Arc<Mutex<WorkbenchStore>>,
    config: ServerConfig,
) -> Result<(), WorkbenchError> {
    let server = Server::http(&config.bind_addr).map_err(|e| {
        WorkbenchError::Internal(format!("Failed to bind {}: {e}", config.bind_addr))
    })?;

    tracing::info!(
        addr = %config.bind_addr,
        ui_url = %format!("http://{}/", config.bind_addr),
        "woof-workbench listening"
    );

    for mut req in server.incoming_requests() {
        let response = handle_request(&mut req, &store, &config);
        let _ = req.respond(response);
    }
    Ok(())
}

pub(crate) fn handle_request(
    req: &mut Request,
    store: &Arc<Mutex<WorkbenchStore>>,
    config: &ServerConfig,
) -> Response<std::io::Cursor<Vec<u8>>> {
    let raw_url = req.url().to_string();
    let route_path = raw_url.split_once('?').map(|(p, _)| p).unwrap_or(&raw_url);
    let _span = tracing::info_span!(
        "http.request",
        method = %req.method(),
        path = route_path
    )
    .entered();

    let origin = request_origin(req);
    let allowed_origin = origin
        .as_deref()
        .filter(|o| is_allowed_local_origin(o, &config.bind_addr))
        .map(str::to_string);

    if req.method() == &Method::Options {
        tracing::debug!(status = 204u16, "preflight handled");
        return empty_cors(StatusCode(204), allowed_origin.as_deref());
    }

    // Reject cross-origin writes from arbitrary websites when an Origin header is present.
    if req.method() == &Method::Post && origin.is_some() && allowed_origin.is_none() {
        tracing::warn!(
            status = 403u16,
            error_kind = "cors_forbidden",
            "rejected cross-origin write"
        );
        return json_error(
            StatusCode(403),
            "Cross-origin write rejected by localhost workbench server.",
            None,
        );
    }

    let mut resp = match route_request(req, store, config) {
        Ok(resp) => {
            tracing::debug!(status = resp.status_code().0, "request completed");
            resp
        }
        Err(err) => {
            let status = match &err {
                WorkbenchError::NotFound(_) => StatusCode(404),
                WorkbenchError::Unavailable(_) => StatusCode(503),
                WorkbenchError::Internal(_) => StatusCode(500),
                _ => StatusCode(400),
            };
            if status.0 >= 500 {
                tracing::error!(
                    status = status.0,
                    error_kind = err.kind_code(),
                    "request failed"
                );
            } else {
                tracing::warn!(
                    status = status.0,
                    error_kind = err.kind_code(),
                    "request rejected"
                );
            }
            json_error(status, &err.to_string(), None)
        }
    };
    attach_cors_if_allowed(&mut resp, allowed_origin.as_deref());
    resp
}

fn lock_store(
    store: &Arc<Mutex<WorkbenchStore>>,
) -> Result<MutexGuard<'_, WorkbenchStore>, WorkbenchError> {
    store
        .lock()
        .map_err(|_| WorkbenchError::Internal("Workbench state lock was poisoned.".into()))
}

fn route_request(
    req: &mut Request,
    store: &Arc<Mutex<WorkbenchStore>>,
    config: &ServerConfig,
) -> Result<Response<std::io::Cursor<Vec<u8>>>, WorkbenchError> {
    let raw_url = req.url().to_string();
    let (path, query_str) = raw_url.split_once('?').unwrap_or((&raw_url, ""));
    let query = parse_query(query_str);

    match (req.method(), path) {
        (&Method::Get, "/") | (&Method::Get, "/index.html") => {
            Ok(html_response(load_index_html(&config.web_dist_html)))
        }
        (&Method::Get, "/api/v1/health") => {
            json_ok(&serde_json::json!({ "ok": true, "engine": "woof/v1" }))
        }
        (&Method::Get, "/api/v1/partition.json") => {
            let guard = lock_store(store)?;
            let proj = project_partition(&guard);
            json_ok(&proj)
        }
        (&Method::Get, "/api/v1/partition.md") => {
            let guard = lock_store(store)?;
            let proj = project_partition(&guard);
            Ok(text_response(
                render_partition_markdown(&proj),
                "text/markdown; charset=utf-8",
            ))
        }
        (&Method::Get, "/api/v1/focus.json") => {
            let guard = lock_store(store)?;
            let id = query.get("id").cloned().unwrap_or_default();
            let frame = query
                .get("frame")
                .map(String::as_str)
                .filter(|s| !s.is_empty());
            match project_focus(&guard, &id, frame) {
                Some(proj) => json_ok(&proj),
                None => Err(WorkbenchError::NotFound(format!(
                    "Record '{id}' not found."
                ))),
            }
        }
        (&Method::Get, "/api/v1/focus.md") => {
            let guard = lock_store(store)?;
            let id = query.get("id").cloned().unwrap_or_default();
            let frame = query
                .get("frame")
                .map(String::as_str)
                .filter(|s| !s.is_empty());
            match project_focus(&guard, &id, frame) {
                Some(proj) => Ok(text_response(
                    render_focus_markdown(&proj),
                    "text/markdown; charset=utf-8",
                )),
                None => Err(WorkbenchError::NotFound(format!(
                    "Record '{id}' not found."
                ))),
            }
        }
        (&Method::Get, "/api/v1/export.html") => {
            let guard = lock_store(store)?;
            let html = build_static_export_html(&guard, &config.web_dist_html)?;
            let mut resp = text_response(html, "text/html; charset=utf-8");
            push_header(
                &mut resp,
                "Content-Disposition",
                "attachment; filename=\"woof-partition.html\"",
            );
            Ok(resp)
        }
        (&Method::Get, "/api/v1/log.jsonl") => {
            let guard = lock_store(store)?;
            let log = guard.read_raw_jsonl()?;
            Ok(text_response(log, "application/x-ndjson; charset=utf-8"))
        }
        (&Method::Post, "/api/v1/artifacts") => {
            let body: CreateArtifactRequest = read_json_body(req)?;
            if body.title.trim().is_empty() || body.body_markdown.trim().is_empty() {
                return Err(WorkbenchError::InvalidRequest(
                    "Both title and text content are required for an artifact.".into(),
                ));
            }
            let mut guard = lock_store(store)?;
            let slug = slugify(&body.title);
            let mut id = format!("artifact:{slug}");
            if woof::RecordId::new(&id)
                .ok()
                .and_then(|rid| guard.graph.get(&rid))
                .is_some()
            {
                id = guard.next_id(&format!("artifact:{slug}"));
            }
            let subject = body
                .subject
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("subject:{slug}"));
            let revision = body
                .revision
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("local-v1")
                .to_string();
            let location = body
                .location
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let outcome = guard.apply(
                Command::AddArtifact {
                    actor: body.actor,
                    id,
                    subject,
                    title: body.title.trim().to_string(),
                    revision,
                    media_type: "text/markdown".into(),
                    location,
                    body_markdown: body.body_markdown,
                    source_note: body.source_note,
                },
                true,
            )?;
            json_ok(&outcome)
        }
        (&Method::Post, "/api/v1/notes") => {
            let body: CreateNoteRequest = read_json_body(req)?;
            let mut guard = lock_store(store)?;
            let outcome = guard.create_note(body)?;
            json_ok(&outcome)
        }
        (&Method::Post, "/api/v1/friction") => {
            let body: FrictionMoveRequest = read_json_body(req)?;
            let mut guard = lock_store(store)?;
            let outcome = guard.apply_friction_move(body)?;
            json_ok(&outcome)
        }
        (&Method::Post, "/api/v1/messages") => {
            #[derive(Deserialize)]
            struct Req {
                actor: String,
                conversation_id: String,
                body: String,
                reply_to: Option<String>,
            }
            let body: Req = read_json_body(req)?;
            let mut guard = lock_store(store)?;
            let id = guard.next_id("msg");
            let outcome = guard.apply(
                Command::AppendMessage {
                    actor: body.actor,
                    conversation_id: body.conversation_id,
                    id,
                    body: body.body,
                    reply_to: body.reply_to,
                },
                true,
            )?;
            json_ok(&outcome)
        }
        (&Method::Post, "/api/v1/messages/edit") => {
            #[derive(Deserialize)]
            struct Req {
                actor: String,
                conversation_id: String,
                id: String,
                expected_revision: u64,
                body: String,
            }
            let body: Req = read_json_body(req)?;
            let mut guard = lock_store(store)?;
            let outcome = guard.apply(
                Command::EditMessage {
                    actor: body.actor,
                    conversation_id: body.conversation_id,
                    id: body.id,
                    expected_revision: body.expected_revision,
                    body: body.body,
                },
                true,
            )?;
            json_ok(&outcome)
        }
        (&Method::Post, "/api/v1/messages/remove") => {
            #[derive(Deserialize)]
            struct Req {
                actor: String,
                conversation_id: String,
                id: String,
                expected_revision: u64,
            }
            let body: Req = read_json_body(req)?;
            let mut guard = lock_store(store)?;
            let outcome = guard.apply(
                Command::RemoveMessage {
                    actor: body.actor,
                    conversation_id: body.conversation_id,
                    id: body.id,
                    expected_revision: body.expected_revision,
                },
                true,
            )?;
            json_ok(&outcome)
        }
        (&Method::Post, "/api/v1/messages/promote") => {
            let body: PromoteMessageRequest = read_json_body(req)?;
            let mut guard = lock_store(store)?;
            let outcome = guard.promote_message(body)?;
            json_ok(&outcome)
        }
        (&Method::Post, "/api/v1/reset-seed") => {
            let mut guard = lock_store(store)?;
            guard.reset_to_seed()?;
            json_ok(&serde_json::json!({ "ok": true }))
        }
        _ => Err(WorkbenchError::NotFound(format!(
            "No route for {} {}",
            req.method(),
            path
        ))),
    }
}

pub fn build_static_export_html(
    store: &WorkbenchStore,
    web_dist_html: &Path,
) -> Result<String, WorkbenchError> {
    let base_html = fs::read_to_string(web_dist_html).map_err(|_| {
        WorkbenchError::Unavailable(
            "Frontend bundle not built yet. Run `pnpm --dir crates/woof-workbench/web build` first."
                .into(),
        )
    })?;
    let bundle = project_static_bundle(store);
    let json = serde_json::to_string(&bundle)?
        .replace('<', "\\u003c")
        .replace('>', "\\u003e");
    let injection = format!("<script>window.__WOOF_STATIC_BUNDLE__ = {json};</script>\n</head>");
    if base_html.contains("</head>") {
        Ok(base_html.replacen("</head>", &injection, 1))
    } else {
        Ok(format!("{injection}\n{base_html}"))
    }
}

fn load_index_html(path: &Path) -> String {
    if let Ok(html) = fs::read_to_string(path) {
        return html;
    }
    r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>woof</title></head>
<body style="font-family: Georgia, serif; max-width: 42rem; margin: 4rem auto; padding: 0 1.5rem; line-height: 1.6;">
  <h1>woof-workbench frontend not built yet</h1>
  <p>Run <code>pnpm --dir crates/woof-workbench/web build</code> and reload this page.</p>
  <p>Machine-readable endpoints are live:</p>
  <ul>
    <li><a href="/api/v1/partition.json">/api/v1/partition.json</a></li>
    <li><a href="/api/v1/partition.md">/api/v1/partition.md</a></li>
  </ul>
</body>
</html>"#
        .to_string()
}

fn read_json_body<T: for<'de> Deserialize<'de>>(req: &mut Request) -> Result<T, WorkbenchError> {
    let mut buf = Vec::new();
    req.as_reader()
        .take(2 * 1024 * 1024)
        .read_to_end(&mut buf)?;
    serde_json::from_slice(&buf).map_err(Into::into)
}

fn json_ok<T: serde::Serialize>(
    value: &T,
) -> Result<Response<std::io::Cursor<Vec<u8>>>, WorkbenchError> {
    let body = serde_json::to_string(value)?;
    Ok(text_response(body, "application/json; charset=utf-8"))
}

fn json_error(
    status: StatusCode,
    msg: &str,
    allowed_origin: Option<&str>,
) -> Response<std::io::Cursor<Vec<u8>>> {
    let body = serde_json::json!({ "error": msg }).to_string();
    let mut resp = Response::from_string(body).with_status_code(status);
    add_common_headers(&mut resp, "application/json; charset=utf-8");
    attach_cors_if_allowed(&mut resp, allowed_origin);
    resp
}

fn html_response(html: String) -> Response<std::io::Cursor<Vec<u8>>> {
    text_response(html, "text/html; charset=utf-8")
}

fn text_response(body: String, content_type: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut resp = Response::from_string(body).with_status_code(StatusCode(200));
    add_common_headers(&mut resp, content_type);
    resp
}

fn empty_cors(
    status: StatusCode,
    allowed_origin: Option<&str>,
) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut resp = Response::from_string(String::new()).with_status_code(status);
    add_common_headers(&mut resp, "text/plain; charset=utf-8");
    attach_cors_if_allowed(&mut resp, allowed_origin);
    resp
}

fn push_header(resp: &mut Response<std::io::Cursor<Vec<u8>>>, name: &str, value: &str) {
    if let Ok(h) = Header::from_bytes(name.as_bytes(), value.as_bytes()) {
        resp.add_header(h);
    }
}

fn add_common_headers(resp: &mut Response<std::io::Cursor<Vec<u8>>>, content_type: &str) {
    push_header(resp, "Content-Type", content_type);
    push_header(resp, "Cache-Control", "no-store");
}

fn attach_cors_if_allowed(
    resp: &mut Response<std::io::Cursor<Vec<u8>>>,
    allowed_origin: Option<&str>,
) {
    let Some(origin) = allowed_origin else {
        return;
    };
    push_header(resp, "Access-Control-Allow-Origin", origin);
    push_header(resp, "Vary", "Origin");
    push_header(resp, "Access-Control-Allow-Methods", "GET, POST, OPTIONS");
    push_header(resp, "Access-Control-Allow-Headers", "Content-Type");
}

fn request_origin(req: &Request) -> Option<String> {
    req.headers()
        .iter()
        .find(|h| h.field.equiv("Origin"))
        .map(|h| h.value.as_str().trim().to_string())
}

fn is_allowed_local_origin(origin: &str, bind_addr: &str) -> bool {
    let self_http = format!("http://{bind_addr}");
    let localhost_same_port = bind_addr
        .split_once(':')
        .map(|(_, port)| format!("http://localhost:{port}"));
    origin == self_http
        || localhost_same_port.as_deref() == Some(origin)
        || origin == "http://127.0.0.1:5173"
        || origin == "http://localhost:5173"
}

fn parse_query(query: &str) -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        out.insert(percent_decode(k), percent_decode(v));
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpStream;
    use std::thread;

    fn spawn_test_server(web_dist_html: PathBuf) -> (String, thread::JoinHandle<()>) {
        let mut store = WorkbenchStore::new_empty(None);
        crate::seed::populate_seed_corpus(&mut store).expect("seed");
        let shared = Arc::new(Mutex::new(store));
        let server = Server::http("127.0.0.1:0").expect("ephemeral bind");
        let addr = server.server_addr().to_ip().expect("ip").to_string();
        let config = ServerConfig {
            bind_addr: addr.clone(),
            web_dist_html,
        };
        let handle = thread::spawn(move || {
            for mut req in server.incoming_requests() {
                let stop = req.url() == "/__test_stop";
                let resp = if stop {
                    text_response("bye".into(), "text/plain")
                } else {
                    handle_request(&mut req, &shared, &config)
                };
                let _ = req.respond(resp);
                if stop {
                    break;
                }
            }
        });
        (addr, handle)
    }

    fn raw_http(addr: &str, request: &str) -> (u16, String, String) {
        let mut stream = TcpStream::connect(addr).expect("connect");
        stream.write_all(request.as_bytes()).expect("write");
        let mut buf = String::new();
        stream.read_to_string(&mut buf).expect("read");
        let (head, body) = buf.split_once("\r\n\r\n").expect("http split");
        let status = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse::<u16>().ok())
            .expect("status");
        (status, head.to_string(), body.to_string())
    }

    #[test]
    fn http_routes_cors_and_static_export_enforced() {
        let missing_dist = std::env::temp_dir().join("woof-nonexistent-dist-index.html");
        let _ = fs::remove_file(&missing_dist);
        let (addr, handle) = spawn_test_server(missing_dist.clone());

        // Live partition.json omits focus_views to stay O(R).
        let (status, _, body) = raw_http(
            &addr,
            "GET /api/v1/partition.json HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        );
        assert_eq!(status, 200);
        let json: serde_json::Value = serde_json::from_str(&body).expect("valid json");
        assert!(json.get("focus_views").is_none());
        assert_eq!(json["artifacts"].as_array().unwrap().len(), 2);

        // Allowed dev origin gets explicit CORS echo on OPTIONS.
        let (status, head, _) = raw_http(
            &addr,
            "OPTIONS /api/v1/notes HTTP/1.1\r\nHost: localhost\r\nOrigin: http://127.0.0.1:5173\r\nConnection: close\r\n\r\n",
        );
        assert_eq!(status, 204);
        assert!(head.contains("Access-Control-Allow-Origin: http://127.0.0.1:5173"));

        // Arbitrary remote website POST is rejected with 403 and no CORS header.
        let payload = r#"{"actor":"actor:you","title":"Evil","body_markdown":"xss"}"#;
        let (status, head, _) = raw_http(
            &addr,
            &format!(
                "POST /api/v1/artifacts HTTP/1.1\r\nHost: localhost\r\nOrigin: https://evil.example\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                payload.len(),
                payload
            ),
        );
        assert_eq!(status, 403);
        assert!(!head.contains("Access-Control-Allow-Origin"));

        // Remote GET does not receive CORS access either.
        let (status, head, _) = raw_http(
            &addr,
            "GET /api/v1/health HTTP/1.1\r\nHost: localhost\r\nOrigin: https://evil.example\r\nConnection: close\r\n\r\n",
        );
        assert_eq!(status, 200);
        assert!(!head.contains("Access-Control-Allow-Origin"));

        // Missing record returns 404 JSON error.
        let (status, _, _) = raw_http(
            &addr,
            "GET /api/v1/focus.json?id=artifact%3Adoes-not-exist HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        );
        assert_eq!(status, 404);

        // Static export returns 503 when dist/index.html is absent.
        let (status, _, _) = raw_http(
            &addr,
            "GET /api/v1/export.html HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        );
        assert_eq!(status, 503);

        // Once dist HTML exists, export embeds escaped bundle JSON cleanly.
        fs::write(&missing_dist, "<html><head></head><body>ok</body></html>").expect("write dist");
        let (status, _, body) = raw_http(
            &addr,
            "GET /api/v1/export.html HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        );
        assert_eq!(status, 200);
        assert!(body.contains("window.__WOOF_STATIC_BUNDLE__"));
        assert!(body.contains("\"focus_views\""));
        let _ = fs::remove_file(&missing_dist);

        // Same-origin local POST works and rejects malformed input with 400.
        let bad = r#"{"actor":"actor:you","title":"   ","body_markdown":"x"}"#;
        let (status, _, _) = raw_http(
            &addr,
            &format!(
                "POST /api/v1/artifacts HTTP/1.1\r\nHost: localhost\r\nOrigin: http://{addr}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                bad.len(),
                bad
            ),
        );
        assert_eq!(status, 400);

        let _ = raw_http(
            &addr,
            "GET /__test_stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        );
        handle.join().expect("server thread exit");
    }
}
