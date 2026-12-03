use std::io::Write;
use std::net::TcpStream;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{json, Value};

use super::*;
use crate::tests::TestDir;

const VOCAL: &str = "artifact%3Avocal-monitoring-guide";
const ROOM: &str = "room:vocal-monitoring-guide";
const DEV: &str = "http://localhost:5173";

struct TestServer {
  addr: std::net::SocketAddr,
  handle: Option<JoinHandle<()>>,
}

impl TestServer {
  fn start(web_dist: PathBuf, dev: Option<&str>) -> Self {
    let server = Server::http("127.0.0.1:0").unwrap();
    let addr = server.server_addr().to_ip().unwrap();
    let access = LocalAccess::new(addr.port(), dev.map(str::to_owned));
    let mut store = WorkbenchStore::new_empty(None);
    crate::seed::populate_seed_corpus(&mut store).unwrap();
    let handle = thread::spawn(move || {
      for mut req in server.incoming_requests() {
        if req.url() == "/__test_stop" {
          let _ = req.respond(response(204, String::new(), JSON));
          break;
        }
        let result = handle_request(&mut req, &mut store, &web_dist, &access);
        let _ = req.respond(result);
      }
    });
    Self {
      addr,
      handle: Some(handle),
    }
  }

  fn request(
    &self,
    request_line: &str,
    headers: &str,
    body: &str,
  ) -> (u16, String, String) {
    let limit = Duration::from_secs(3);
    let mut stream = TcpStream::connect_timeout(&self.addr, limit).unwrap();
    stream.set_read_timeout(Some(limit)).unwrap();
    stream.set_write_timeout(Some(limit)).unwrap();
    let host = if headers.contains("Host:") {
      String::new()
    } else {
      format!("Host: {}\r\n", self.addr)
    };
    write!(
      stream,
      "{request_line} HTTP/1.1\r\n{host}Connection: close\r\n\
       {headers}\r\n{body}"
    )
    .unwrap();
    let mut result = Vec::new();
    stream.read_to_end(&mut result).unwrap();
    let end = result.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = std::str::from_utf8(&result[..end]).unwrap();
    let body = &result[end + 4..];
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body = if head
      .lines()
      .any(|line| line.eq_ignore_ascii_case("Transfer-Encoding: chunked"))
    {
      Self::decode_chunks(body)
    } else {
      std::str::from_utf8(body).unwrap().to_owned()
    };
    (status, head.into(), body)
  }

  fn decode_chunks(mut body: &[u8]) -> String {
    let mut data = Vec::new();
    loop {
      let end = body.windows(2).position(|w| w == b"\r\n").unwrap();
      let size = std::str::from_utf8(&body[..end]).unwrap();
      let len = usize::from_str_radix(size, 16).unwrap();
      if len == 0 {
        return String::from_utf8(data).unwrap();
      }
      data.extend_from_slice(&body[end + 2..end + 2 + len]);
      body = &body[end + 4 + len..];
    }
  }
  fn get(&self, path: &str) -> (u16, String, String) {
    self.request(&format!("GET {path}"), "", "")
  }

  fn post(&self, path: &str, body: &Value) -> (u16, Value) {
    let body = body.to_string();
    let (status, _, reply) = self.request(
      &format!("POST {path}"),
      &format!("Content-Length: {}\r\n", body.len()),
      &body,
    );
    (status, serde_json::from_str(&reply).unwrap())
  }
}

impl Drop for TestServer {
  fn drop(&mut self) {
    self.get("/__test_stop");
    self.handle.take().unwrap().join().unwrap();
  }
}

#[test]
fn foreign_host_cannot_read_the_log() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), None);
  let host = format!("Host: other.example:{}\r\n", server.addr.port());
  let (status, _, _) = server.request("GET /api/v1/log.jsonl", &host, "");
  assert_eq!(status, 421);
}

#[test]
fn health_accepts_localhost_with_the_listener_port() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), None);
  let host = format!("Host: localhost:{}\r\n", server.addr.port());
  let (status, _, body) = server.request("GET /api/v1/health", &host, "");
  assert_eq!(status, 200);
  assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["ok"], true);
}

#[test]
fn dev_origin_is_allowed_only_when_configured() {
  let dir = TestDir::new();
  for configured in [None, Some(DEV)] {
    let server = TestServer::start(dir.join("missing.html"), configured);
    let (status, headers, _) = server.request(
      "OPTIONS /api/v1/notes",
      &format!("Origin: {DEV}\r\n"),
      "",
    );
    assert_eq!(status, 204);
    assert_eq!(
      headers.contains(&format!("Access-Control-Allow-Origin: {DEV}")),
      configured.is_some()
    );
  }
}

#[test]
fn cross_origin_post_is_forbidden_even_if_host_is_local() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), Some(DEV));
  let (status, head, _) = server.request(
    "POST /api/v1/reset-seed",
    "Origin: https://untrusted.example\r\n",
    "",
  );
  assert_eq!(status, 403);
  assert!(!head.contains("Access-Control-Allow-Origin"));
}

#[test]
fn same_origin_post_creates_an_artifact() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), None);
  let body = json!({
    "actor": "actor:you",
    "title": "A session recap",
    "body_markdown": "Dry cue worked",
  })
  .to_string();
  let headers = format!(
    "Origin: http://{}\r\nContent-Length: {}\r\n",
    server.addr,
    body.len()
  );
  let (status, _, reply) =
    server.request("POST /api/v1/artifacts", &headers, &body);
  assert_eq!(status, 200);
  assert_eq!(
    serde_json::from_str::<Value>(&reply).unwrap()["record_id"],
    "artifact:a-session-recap"
  );
}

#[test]
fn oversize_chunked_body_is_distinguished_from_invalid_json() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), None);
  let payload = " ".repeat(MAX_BODY_BYTES + 1);
  let body = format!("{:x}\r\n{payload}\r\n0\r\n\r\n", payload.len());
  let (status, _, _) = server.request(
    "POST /api/v1/notes",
    "Transfer-Encoding: chunked\r\n",
    &body,
  );
  assert_eq!(status, 413);
}

#[test]
fn mistyped_friction_fields_are_bad_requests() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), None);
  let (status, _) = server.post(
    "/api/v1/friction",
    &json!({
      "move": "does_not_apply", "actor": "actor:you",
      "target_id": "artifact:vocal-monitoring-guide", "answer": "affirm",
      "rationale": "Checked the result"
    }),
  );
  assert_eq!(status, 400);
}

#[test]
fn missing_focus_record_is_not_found_in_either_format() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), None);
  for extension in ["json", "md"] {
    assert_eq!(
      server
        .get(&format!("/api/v1/focus.{extension}?id=artifact%3Amissing"))
        .0,
      404
    );
  }
}

#[test]
fn live_partition_does_not_include_static_focus_views() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), None);
  let (status, _, body) = server.get("/api/v1/partition.json");
  assert_eq!(status, 200);
  let partition: Value = serde_json::from_str(&body).unwrap();
  assert!(partition.get("focus_views").is_none());
  assert_eq!(partition["artifacts"].as_array().unwrap().len(), 2);
}

#[test]
fn static_export_reports_missing_frontend() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), None);
  assert_eq!(server.get("/api/v1/export.html").0, 503);
}

#[test]
fn static_export_embeds_safe_html_and_the_live_markdown_brief() {
  let dir = TestDir::new();
  let dist = dir.join("index.html");
  fs::write(&dist, "<html><head></head><body>workbench</body></html>").unwrap();
  let server = TestServer::start(dist, None);
  let (status, _) = server.post(
    "/api/v1/notes",
    &json!({
      "actor": "actor:you", "target_id": "artifact:vocal-monitoring-guide",
      "rationale": "Literal </script> text"
    }),
  );
  assert_eq!(status, 200);
  let (status, _, markdown) =
    server.get(&format!("/api/v1/focus.md?id={VOCAL}"));
  assert_eq!(status, 200);
  let (status, _, html) = server.get("/api/v1/export.html");
  assert_eq!(status, 200);
  let embedded = html
    .split_once("window.__WOOF_STATIC_BUNDLE__ = ")
    .unwrap()
    .1;
  let json = embedded.split_once(";</script>").unwrap().0;
  assert!(!json.contains('<'));
  let bundle: Value = serde_json::from_str(json).unwrap();
  assert_eq!(
    bundle["focus_views"]["artifact:vocal-monitoring-guide"]["markdown"],
    markdown
  );
}

#[test]
fn message_edit_changes_the_body_and_rejects_a_stale_revision() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), None);
  let update = json!({
    "actor": "actor:tariq", "conversation_id": ROOM, "id": "msg:vm-001",
    "expected_revision": 0, "body": "Edited question"
  });
  assert_eq!(server.post("/api/v1/messages/edit", &update).0, 200);
  let mut stale = update;
  stale["body"] = "stale edit".into();
  assert_eq!(server.post("/api/v1/messages/edit", &stale).0, 409);
  let (_, _, body) = server.get(&format!("/api/v1/focus.json?id={VOCAL}"));
  let focus: Value = serde_json::from_str(&body).unwrap();
  let msg = &focus["bottom_band"]["conversation"]["messages"][0];
  assert_eq!(msg["body"], "Edited question");
  assert_eq!(msg["revision"], 1);
}

#[test]
fn message_removal_retains_the_id_and_discards_the_body() {
  let dir = TestDir::new();
  let server = TestServer::start(dir.join("missing.html"), None);
  let remove = json!({
    "actor": "actor:tariq", "conversation_id": ROOM, "id": "msg:vm-001",
    "expected_revision": 0
  });
  assert_eq!(server.post("/api/v1/messages/remove", &remove).0, 200);
  let (_, _, body) = server.get(&format!("/api/v1/focus.json?id={VOCAL}"));
  let focus: Value = serde_json::from_str(&body).unwrap();
  let messages = &focus["bottom_band"]["conversation"]["messages"];
  assert_eq!(messages[0]["id"], "msg:vm-001");
  assert_eq!(messages[0]["body"], Value::Null);
  assert_eq!(messages[1]["reply_to"], "msg:vm-001");
}

#[test]
fn query_decoding_handles_utf8_and_preserves_invalid_escapes() {
  assert_eq!(
    percent_decode("scope%3aA+B+%E2%80%94+%oops%"),
    "scope:A B — %oops%"
  );
}
