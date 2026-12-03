//! Synchronous HTTP server for the local workbench and its exports.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};
use woof::Error as KernelError;

use crate::markdown::{render_focus_markdown, render_partition_markdown};
use crate::projections::{
  project_focus, project_partition, project_static_bundle,
};
use crate::store::{Command, WorkbenchError, WorkbenchStore};

type HttpResponse = Response<Cursor<Vec<u8>>>;
type RouteResult = Result<HttpResponse, WorkbenchError>;
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
const MARKDOWN: &str = "text/markdown; charset=utf-8";
const JSON: &str = "application/json; charset=utf-8";
const HTML: &str = "text/html; charset=utf-8";

pub struct ServerConfig {
  pub port: u16,
  pub web_dist_html: PathBuf,
  pub dev_origin: Option<String>,
}

pub fn run_server(
  store: &mut WorkbenchStore,
  config: ServerConfig,
) -> Result<(), WorkbenchError> {
  let bind_addr = (std::net::Ipv4Addr::LOCALHOST, config.port);
  let server = Server::http(bind_addr).map_err(|err| {
    WorkbenchError::Internal(format!("Failed to bind localhost: {err}"))
  })?;
  let addr = server.server_addr().to_ip().expect("TCP listener address");
  let access = LocalAccess::new(addr.port(), config.dev_origin);
  tracing::info!(%addr, "woof-workbench listening at http://{addr}/");

  for mut request in server.incoming_requests() {
    let response =
      handle_request(&mut request, store, &config.web_dist_html, &access);
    let _ = request.respond(response);
  }
  Ok(())
}

struct LocalAccess {
  hosts: [String; 2],
  origins: [String; 2],
  dev_origin: Option<String>,
}

impl LocalAccess {
  fn new(port: u16, dev_origin: Option<String>) -> Self {
    let hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let origins = hosts.each_ref().map(|host| format!("http://{host}"));
    Self {
      hosts,
      origins,
      dev_origin,
    }
  }

  fn allows_host(&self, host: &str) -> bool {
    self
      .hosts
      .iter()
      .any(|allowed| host.eq_ignore_ascii_case(allowed))
  }

  fn allows_origin(&self, origin: &str) -> bool {
    self.origins.iter().any(|allowed| allowed == origin)
      || self.dev_origin.as_deref() == Some(origin)
  }
}

fn handle_request(
  req: &mut Request,
  store: &mut WorkbenchStore,
  web_dist: &Path,
  access: &LocalAccess,
) -> HttpResponse {
  let url = req.url().to_owned();
  let (path, query) = url.split_once('?').unwrap_or((&url, ""));
  let _span =
    tracing::info_span!("http.request", method = %req.method(), path).entered();

  let host = header_value(req, "Host").ok().flatten();
  if !host.is_some_and(|host| access.allows_host(host)) {
    return json_error(421, "Host must identify this localhost listener.");
  }
  let origin = match header_value(req, "Origin") {
    Ok(origin) => origin,
    Err(()) => {
      return json_error(403, "Multiple Origin headers are not allowed.")
    }
  };
  let allowed_origin = origin
    .filter(|value| access.allows_origin(value))
    .map(str::to_owned);
  if req.method() == &Method::Post
    && origin.is_some()
    && allowed_origin.is_none()
  {
    return json_error(403, "Cross-origin write rejected.");
  }

  let mut response = if req.method() == &Method::Options {
    response(204, String::new(), "text/plain; charset=utf-8")
  } else {
    match route_request(req, path, query, store, web_dist) {
      Ok(response) => response,
      Err(err) => {
        let status = error_status(&err);
        if status >= 500 {
          tracing::error!(
            status,
            error_kind = err.kind_code(),
            "request failed"
          );
        } else {
          tracing::debug!(
            status,
            error_kind = err.kind_code(),
            "request rejected"
          );
        }
        json_error(status, &err.to_string())
      }
    }
  };
  if let Some(origin) = allowed_origin {
    push_header(&mut response, "Access-Control-Allow-Origin", &origin);
    push_header(&mut response, "Vary", "Origin");
    push_header(
      &mut response,
      "Access-Control-Allow-Methods",
      "GET, POST, OPTIONS",
    );
    push_header(
      &mut response,
      "Access-Control-Allow-Headers",
      "Content-Type",
    );
  }
  response
}

fn error_status(err: &WorkbenchError) -> u16 {
  match err {
    WorkbenchError::BodyTooLarge => 413,
    WorkbenchError::NotFound(_)
    | WorkbenchError::Kernel(KernelError::MissingTarget) => 404,
    WorkbenchError::Kernel(KernelError::UnauthorizedChange) => 403,
    WorkbenchError::Kernel(
      KernelError::RevisionConflict
      | KernelError::IdConflict
      | KernelError::MessageRemoved
      | KernelError::RevisionExhausted,
    ) => 409,
    WorkbenchError::InvalidRequest(_)
    | WorkbenchError::Schema(_)
    | WorkbenchError::Kernel(
      KernelError::InvalidField(_)
      | KernelError::TooManyLinks
      | KernelError::WrongTargetType
      | KernelError::InvalidReplacement
      | KernelError::SupersessionCycle
      | KernelError::InvalidLimit,
    ) => 400,
    WorkbenchError::Unavailable(_) => 503,
    // `StoreNotEmpty` and variants added later to the non-exhaustive kernel
    // error are host faults, not client mistakes.
    WorkbenchError::Internal(_)
    | WorkbenchError::Io(_)
    | WorkbenchError::Json(_)
    | WorkbenchError::Kernel(_) => 500,
  }
}

fn route_request(
  req: &mut Request,
  path: &str,
  query: &str,
  store: &mut WorkbenchStore,
  web_dist: &Path,
) -> RouteResult {
  if req.method() == &Method::Post
    && req.body_length().is_some_and(|n| n > MAX_BODY_BYTES)
  {
    return Err(WorkbenchError::BodyTooLarge);
  }
  match (req.method(), path) {
    (&Method::Get, "/" | "/index.html") => {
      Ok(response(200, load_index_html(web_dist)?, HTML))
    }
    (&Method::Get, "/api/v1/health") => {
      json_ok(&serde_json::json!({ "ok": true, "engine": "woof/v1" }))
    }
    (&Method::Get, "/api/v1/partition.json") => {
      json_ok(&project_partition(store))
    }
    (&Method::Get, "/api/v1/partition.md") => Ok(response(
      200,
      render_partition_markdown(&project_partition(store)),
      MARKDOWN,
    )),
    (&Method::Get, "/api/v1/focus.json" | "/api/v1/focus.md") => {
      focus_response(store, query, path.ends_with(".md"))
    }
    (&Method::Get, "/api/v1/export.html") => {
      let mut result =
        response(200, build_static_export_html(store, web_dist)?, HTML);
      push_header(
        &mut result,
        "Content-Disposition",
        "attachment; filename=\"woof-partition.html\"",
      );
      Ok(result)
    }
    (&Method::Get, "/api/v1/log.jsonl") => Ok(response(
      200,
      store.read_raw_jsonl()?,
      "application/x-ndjson; charset=utf-8",
    )),
    (&Method::Post, "/api/v1/artifacts") => {
      json_ok(&store.create_artifact(read_json_body(req)?)?)
    }
    (&Method::Post, "/api/v1/notes") => {
      json_ok(&store.create_note(read_json_body(req)?)?)
    }
    (&Method::Post, "/api/v1/friction") => {
      json_ok(&store.apply_friction_move(read_json_body(req)?)?)
    }
    (
      &Method::Post,
      "/api/v1/messages" | "/api/v1/messages/edit" | "/api/v1/messages/remove",
    ) => message_response(req, store, path),
    (&Method::Post, "/api/v1/messages/promote") => {
      json_ok(&store.promote_message(read_json_body(req)?)?)
    }
    (&Method::Post, "/api/v1/reset-seed") => {
      read_body(req)?;
      store.reset_to_seed()?;
      json_ok(&serde_json::json!({ "ok": true }))
    }
    _ => Err(WorkbenchError::NotFound(format!(
      "No route for {} {path}",
      req.method()
    ))),
  }
}

fn focus_response(
  store: &WorkbenchStore,
  query: &str,
  markdown: bool,
) -> RouteResult {
  let query = parse_query(query);
  let id = query.get("id").map_or("", String::as_str);
  let frame = query
    .get("frame")
    .map(String::as_str)
    .filter(|s| !s.is_empty());
  let focus = project_focus(store, id, frame).ok_or_else(|| {
    WorkbenchError::NotFound(format!("Record '{id}' not found."))
  })?;
  if markdown {
    Ok(response(200, render_focus_markdown(&focus), MARKDOWN))
  } else {
    json_ok(&focus)
  }
}

fn message_response(
  req: &mut Request,
  store: &mut WorkbenchStore,
  path: &str,
) -> RouteResult {
  #[derive(Deserialize)]
  struct Append {
    actor: String,
    conversation_id: String,
    body: String,
    reply_to: Option<String>,
  }

  #[derive(Deserialize)]
  struct Revision {
    actor: String,
    conversation_id: String,
    id: String,
    expected_revision: u64,
  }

  #[derive(Deserialize)]
  struct Edit {
    #[serde(flatten)]
    revision: Revision,
    body: String,
  }

  let cmd = if path.ends_with("/edit") {
    let Edit { revision, body } = read_json_body(req)?;
    Command::EditMessage {
      actor: revision.actor,
      conversation_id: revision.conversation_id,
      id: revision.id,
      expected_revision: revision.expected_revision,
      body,
    }
  } else if path.ends_with("/remove") {
    let revision: Revision = read_json_body(req)?;
    Command::RemoveMessage {
      actor: revision.actor,
      conversation_id: revision.conversation_id,
      id: revision.id,
      expected_revision: revision.expected_revision,
    }
  } else {
    let body: Append = read_json_body(req)?;
    Command::AppendMessage {
      actor: body.actor,
      conversation_id: body.conversation_id,
      id: store.next_id("msg"),
      body: body.body,
      reply_to: body.reply_to,
    }
  };
  json_ok(&store.apply(cmd, true)?)
}

pub fn build_static_export_html(
  store: &WorkbenchStore,
  web_dist: &Path,
) -> Result<String, WorkbenchError> {
  let base_html = match fs::read_to_string(web_dist) {
    Ok(html) => html,
    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
      return Err(WorkbenchError::Unavailable(format!(
        "Frontend bundle not found at {}. Build the web app or set --web-dist.",
        web_dist.display(),
      )));
    }
    Err(err) => return Err(err.into()),
  };
  let bundle = project_static_bundle(store);
  let json = serde_json::to_string(&bundle)?
    .replace('<', "\\u003c")
    .replace('>', "\\u003e");
  let script =
    format!("<script>window.__WOOF_STATIC_BUNDLE__ = {json};</script>\n");
  let mut html = base_html;
  html.insert_str(html.find("</head>").unwrap_or(0), &script);
  Ok(html)
}

fn load_index_html(path: &Path) -> Result<String, WorkbenchError> {
  match fs::read_to_string(path) {
    Ok(html) => Ok(html),
    Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::from(
      r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>woof</title></head>
<body>
  <h1>Build the workbench frontend</h1>
  <p>Run <code>pnpm --dir crates/woof-workbench/web build</code>, then
    reload.</p>
  <ul>
    <li><a href="/api/v1/partition.json">Browse partition JSON</a></li>
    <li><a href="/api/v1/partition.md">Read the Markdown brief</a></li>
  </ul>
</body>
</html>"#,
    )),
    Err(err) => Err(err.into()),
  }
}

fn read_body(req: &mut Request) -> Result<Vec<u8>, WorkbenchError> {
  let mut body = Vec::new();
  req
    .as_reader()
    .take((MAX_BODY_BYTES + 1) as u64)
    .read_to_end(&mut body)?;
  if body.len() > MAX_BODY_BYTES {
    return Err(WorkbenchError::BodyTooLarge);
  }
  Ok(body)
}

fn read_json_body<T: for<'de> Deserialize<'de>>(
  req: &mut Request,
) -> Result<T, WorkbenchError> {
  serde_json::from_slice(&read_body(req)?).map_err(|err| {
    WorkbenchError::InvalidRequest(format!("Invalid request JSON: {err}"))
  })
}

fn json_ok<T: serde::Serialize>(value: &T) -> RouteResult {
  Ok(response(200, serde_json::to_string(value)?, JSON))
}

fn json_error(status: u16, message: &str) -> HttpResponse {
  response(
    status,
    serde_json::json!({ "error": message }).to_string(),
    JSON,
  )
}

fn response(status: u16, body: String, content_type: &str) -> HttpResponse {
  let mut response =
    Response::from_string(body).with_status_code(StatusCode(status));
  push_header(&mut response, "Content-Type", content_type);
  push_header(&mut response, "Cache-Control", "no-store");
  response
}

fn push_header(response: &mut HttpResponse, name: &str, value: &str) {
  if let Ok(header) = Header::from_bytes(name, value) {
    response.add_header(header);
  }
}

fn header_value<'a>(
  req: &'a Request,
  name: &'static str,
) -> Result<Option<&'a str>, ()> {
  let mut headers = req.headers().iter().filter(|h| h.field.equiv(name));
  let value = headers.next().map(|h| h.value.as_str());
  if headers.next().is_some() {
    return Err(());
  }
  Ok(value)
}

fn parse_query(query: &str) -> BTreeMap<String, String> {
  query
    .split('&')
    .filter(|pair| !pair.is_empty())
    .map(|pair| {
      let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
      (percent_decode(key), percent_decode(value))
    })
    .collect()
}

fn percent_decode(input: &str) -> String {
  let mut rest = input.as_bytes();
  let mut decoded = Vec::with_capacity(rest.len());
  while let Some((&first, tail)) = rest.split_first() {
    rest = tail;
    match first {
      b'+' => decoded.push(b' '),
      b'%' => {
        if let [hi, lo, tail @ ..] = rest {
          if let Some((hi, lo)) = hex_value(*hi).zip(hex_value(*lo)) {
            decoded.push((hi << 4) | lo);
            rest = tail;
            continue;
          }
        }
        decoded.push(first);
      }
      byte => decoded.push(byte),
    }
  }
  String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
  match byte {
    b'0'..=b'9' => Some(byte - b'0'),
    b'a'..=b'f' => Some(byte - b'a' + 10),
    b'A'..=b'F' => Some(byte - b'A' + 10),
    _ => None,
  }
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
