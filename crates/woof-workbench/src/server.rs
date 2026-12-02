//! Thin synchronous HTTP server (`tiny_http`) exposing the web UI and
//! AI-interpretable JSON/Markdown/static-HTML endpoints over the local `woof` store.

use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::markdown::{render_focus_markdown, render_partition_markdown};
use crate::projections::{project_focus, project_partition};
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
) -> Result<(), Box<dyn std::error::Error>> {
    let server = Server::http(&config.bind_addr)
        .map_err(|e| format!("Failed to bind {}: {e}", config.bind_addr))?;

    println!("woof-workbench listening on http://{}", config.bind_addr);
    println!("  UI:            http://{}/", config.bind_addr);
    println!(
        "  Partition JSON http://{}/api/v1/partition.json",
        config.bind_addr
    );
    println!(
        "  Partition MD:  http://{}/api/v1/partition.md",
        config.bind_addr
    );
    println!(
        "  Static Export: http://{}/api/v1/export.html",
        config.bind_addr
    );

    for mut req in server.incoming_requests() {
        let response = handle_request(&mut req, &store, &config);
        let _ = req.respond(response);
    }
    Ok(())
}

fn handle_request(
    req: &mut Request,
    store: &Arc<Mutex<WorkbenchStore>>,
    config: &ServerConfig,
) -> Response<std::io::Cursor<Vec<u8>>> {
    let origin = request_origin(req);
    let allowed_origin = origin
        .as_deref()
        .filter(|o| is_allowed_local_origin(o, &config.bind_addr))
        .map(str::to_string);

    if req.method() == &Method::Options {
        return empty_cors(StatusCode(204), allowed_origin.as_deref());
    }

    // Reject cross-origin writes from arbitrary websites when an Origin header is present.
    if req.method() == &Method::Post && origin.is_some() && allowed_origin.is_none() {
        return json_error(
            StatusCode(403),
            "Cross-origin write rejected by localhost workbench server.",
            None,
        );
    }

    let mut resp = match route_request(req, store, config) {
        Ok(resp) => resp,
        Err(WorkbenchError::NotFound(msg)) => json_error(StatusCode(404), &msg, None),
        Err(err) => json_error(StatusCode(400), &err.to_string(), None),
    };
    attach_cors_if_allowed(&mut resp, allowed_origin.as_deref());
    resp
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
            let guard = store.lock().expect("store lock");
            let proj = project_partition(&guard);
            json_ok(&proj)
        }
        (&Method::Get, "/api/v1/partition.md") => {
            let guard = store.lock().expect("store lock");
            let proj = project_partition(&guard);
            Ok(text_response(
                render_partition_markdown(&proj),
                "text/markdown; charset=utf-8",
            ))
        }
        (&Method::Get, "/api/v1/focus.json") => {
            let guard = store.lock().expect("store lock");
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
            let guard = store.lock().expect("store lock");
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
            let guard = store.lock().expect("store lock");
            let html = build_static_export_html(&guard, &config.web_dist_html)?;
            let mut resp = text_response(html, "text/html; charset=utf-8");
            resp.add_header(
                Header::from_bytes(
                    &b"Content-Disposition"[..],
                    &b"attachment; filename=\"woof-partition.html\""[..],
                )
                .unwrap(),
            );
            Ok(resp)
        }
        (&Method::Get, "/api/v1/log.jsonl") => {
            let guard = store.lock().expect("store lock");
            let log = guard.read_raw_jsonl()?;
            Ok(text_response(log, "application/x-ndjson; charset=utf-8"))
        }
        (&Method::Post, "/api/v1/artifacts") => {
            let body: CreateArtifactRequest = read_json_body(req)?;
            let mut guard = store.lock().expect("store lock");
            if body.title.trim().is_empty() || body.body_markdown.trim().is_empty() {
                return Err(WorkbenchError::InvalidRequest(
                    "Both title and text content are required for an artifact.".into(),
                ));
            }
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
            let mut guard = store.lock().expect("store lock");
            let outcome = guard.create_note(body)?;
            json_ok(&outcome)
        }
        (&Method::Post, "/api/v1/friction") => {
            let body: FrictionMoveRequest = read_json_body(req)?;
            let mut guard = store.lock().expect("store lock");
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
            let mut guard = store.lock().expect("store lock");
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
            let mut guard = store.lock().expect("store lock");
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
            let mut guard = store.lock().expect("store lock");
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
            let mut guard = store.lock().expect("store lock");
            let outcome = guard.promote_message(body)?;
            json_ok(&outcome)
        }
        (&Method::Post, "/api/v1/reset-seed") => {
            let mut guard = store.lock().expect("store lock");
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
    web_dist_html: &PathBuf,
) -> Result<String, WorkbenchError> {
    let base_html = load_index_html(web_dist_html);
    let partition = project_partition(store);
    let json = serde_json::to_string(&partition)?.replace("</script>", "<\\/script>");
    let injection = format!("<script>window.__WOOF_STATIC_BUNDLE__ = {json};</script>\n</head>");
    if base_html.contains("</head>") {
        Ok(base_html.replacen("</head>", &injection, 1))
    } else {
        Ok(format!("{injection}\n{base_html}"))
    }
}

fn load_index_html(path: &PathBuf) -> String {
    if let Ok(html) = fs::read_to_string(path) {
        return html;
    }
    r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>woof-workbench</title></head>
<body style="font-family: Georgia, serif; max-width: 42rem; margin: 4rem auto; padding: 0 1.5rem; line-height: 1.6;">
  <h1>woof-workbench frontend not built yet</h1>
  <p>Run <code>pnpm --dir crates/woof-workbench/web build</code> (or <code>npm --prefix crates/woof-workbench/web run build</code>) and reload this page.</p>
  <p>Meanwhile, the machine-readable endpoints are live:</p>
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

fn add_common_headers(resp: &mut Response<std::io::Cursor<Vec<u8>>>, content_type: &str) {
    resp.add_header(Header::from_bytes(&b"Content-Type"[..], content_type.as_bytes()).unwrap());
    resp.add_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap());
}

fn attach_cors_if_allowed(
    resp: &mut Response<std::io::Cursor<Vec<u8>>>,
    allowed_origin: Option<&str>,
) {
    let Some(origin) = allowed_origin else {
        return;
    };
    resp.add_header(
        Header::from_bytes(&b"Access-Control-Allow-Origin"[..], origin.as_bytes()).unwrap(),
    );
    resp.add_header(Header::from_bytes(&b"Vary"[..], &b"Origin"[..]).unwrap());
    resp.add_header(
        Header::from_bytes(
            &b"Access-Control-Allow-Methods"[..],
            &b"GET, POST, OPTIONS"[..],
        )
        .unwrap(),
    );
    resp.add_header(
        Header::from_bytes(&b"Access-Control-Allow-Headers"[..], &b"Content-Type"[..]).unwrap(),
    );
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
