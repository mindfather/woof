use std::sync::atomic::{AtomicU64, Ordering};

use woof::schema::{decode, Answer, AssessmentTarget, ObjectionKind, Schema};
use woof::{Error, Record, RecordId, Status};

use super::*;
use crate::markdown::render_focus_markdown;
use crate::projections::project_focus;
use crate::store::{
  CreateNoteRequest, FrictionMoveRequest, PromoteMessageRequest, WireAnswer,
};

const VOCAL: &str = "artifact:vocal-monitoring-guide";
const ROSTER: &str = "artifact:roster-defense-brief";
const RULE: &str = "reasoning:monitoring-rule-v1";
const NADIA_NOTE: &str = "note:nadia-buffer-v2";

pub(crate) struct TestDir(PathBuf);

impl TestDir {
  pub(crate) fn new() -> Self {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
      let id = NEXT.fetch_add(1, Ordering::Relaxed);
      let path =
        env::temp_dir().join(format!("woof-test-{}-{id}", std::process::id()));
      match fs::create_dir(&path) {
        Ok(()) => return Self(path),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
        Err(err) => panic!("create temporary workbench test directory: {err}"),
      }
    }
  }

  pub(crate) fn join(&self, name: &str) -> PathBuf {
    self.0.join(name)
  }
}

impl Drop for TestDir {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.0);
  }
}

fn seeded() -> WorkbenchStore {
  let mut store = WorkbenchStore::new_empty(None);
  seed::populate_seed_corpus(&mut store).unwrap();
  store
}

fn quote_note(rationale: String) -> CreateNoteRequest {
  CreateNoteRequest {
    actor: "actor:you".into(),
    target_id: VOCAL.into(),
    rationale,
    title: Some("Dry cue reflection".into()),
    kind: None,
    active_frame: Some("frame:tracking-v1".into()),
    quote: Some("leaves the performer hearing a dry signal".into()),
  }
}

fn revision(actor: &str, target: &str, reason: &str) -> FrictionMoveRequest {
  FrictionMoveRequest::UpdateEarlierTake {
    actor: actor.into(),
    target_id: target.into(),
    new_rationale: "The dry cue worked with one ear off-cup.".into(),
    reason: reason.into(),
  }
}

fn case_check(target: &str, answer: WireAnswer) -> FrictionMoveRequest {
  FrictionMoveRequest::DoesNotApply {
    actor: "actor:you".into(),
    target_id: target.into(),
    case_id: None,
    case_label: None,
    clause: None,
    answer: Some(answer),
    rationale: "Checked during the session.".into(),
  }
}

fn case_assessment(rationale: &str) -> FrictionMoveRequest {
  FrictionMoveRequest::DoesNotApply {
    actor: "actor:you".into(),
    target_id: RULE.into(),
    case_id: None,
    case_label: Some("Studio B with an external mixer".into()),
    clause: None,
    answer: Some(WireAnswer::Affirmed),
    rationale: rationale.into(),
  }
}

fn contribution<'a>(
  store: &'a WorkbenchStore,
  id: &str,
) -> &'a woof::Contribution {
  let Record::Contribution(c) =
    store.graph.get(&RecordId::new(id).unwrap()).unwrap()
  else {
    panic!("expected contribution: {id}");
  };
  c
}

#[test]
fn seed_projects_three_reports_as_one_origin() {
  let focus = project_focus(&seeded(), VOCAL, None).unwrap();
  let lineage = focus.left_margin.lineage;
  let [origin] = lineage.collapsed_origins.as_slice() else {
    panic!("expected one shared origin");
  };
  assert_eq!(origin.origin_id, "obs:loopback-7ms");
  assert_eq!(origin.collapsed_reports.len(), 3);
  assert!(!lineage.cycle_detected);
}

#[test]
fn frame_options_in_focus_do_not_include_unrelated_artifacts() {
  let store = seeded();
  let vocal = project_focus(&store, VOCAL, None).unwrap();
  assert_eq!(vocal.left_margin.frames.len(), 2);
  let roster = project_focus(&store, ROSTER, None).unwrap();
  assert!(roster.left_margin.frames.is_empty());
  assert_eq!(project_partition(&store).frames.len(), 2);
}

#[test]
fn frame_filter_excludes_rules_from_other_goals() {
  let focus =
    project_focus(&seeded(), VOCAL, Some("frame:mix-review-v1")).unwrap();
  assert!(focus.left_margin.reasoning_views.is_empty());
}

#[test]
fn application_results_and_objections_stay_with_their_clause() {
  let focus = project_focus(&seeded(), VOCAL, None).unwrap();
  let cases = &focus.left_margin.reasoning_views[0].cases;
  let studio = cases
    .iter()
    .find(|c| c.case_id == "case:studio-a-tonight")
    .unwrap();
  let portable = cases
    .iter()
    .find(|c| c.case_id == "case:laptop-usb-rig")
    .unwrap();
  let clause = |case: usize, slot_id| {
    [studio, portable][case]
      .clauses
      .iter()
      .find(|c| c.slot_id == slot_id)
      .unwrap()
  };
  assert_eq!(clause(0, "driver").state_summary, "affirmed");
  assert_eq!(clause(0, "lookahead").state_summary, "undetermined");
  assert_eq!(clause(1, "driver").state_summary, "denied");
  assert_eq!(
    clause(0, "measurement").objections[0].id,
    "objection:loopback-adc-stage"
  );
}

#[test]
fn markdown_brief_preserves_dissent() {
  let focus = project_focus(&seeded(), VOCAL, None).unwrap();
  let markdown = render_focus_markdown(&focus);
  assert!(markdown.contains("Preserved dissent"));
  assert!(markdown.contains("pred:deesser-artifact-risk"));
}

#[test]
fn non_rules_reject_case_results_other_than_denied() {
  let mut store = seeded();
  let records = store.graph.len();
  for answer in [
    WireAnswer::Affirmed,
    WireAnswer::Undetermined,
    WireAnswer::OutsideScope,
  ] {
    assert!(matches!(
      store.apply_friction_move(case_check(VOCAL, answer)),
      Err(WorkbenchError::InvalidRequest(_))
    ));
  }
  assert_eq!(store.graph.len(), records);
}

#[test]
fn denied_non_rule_result_is_an_inapplicability_objection() {
  let mut store = seeded();
  let result = store
    .apply_friction_move(case_check(VOCAL, WireAnswer::Denied))
    .unwrap();
  let Schema::Objection(objection) =
    decode(contribution(&store, &result.record_id)).unwrap()
  else {
    panic!("expected an objection");
  };
  assert_eq!(objection.issue, ObjectionKind::Inapplicable);
  assert_eq!(objection.target.record.as_str(), VOCAL);
}

#[test]
fn rule_assessment_names_its_case_and_scopes_its_method() {
  let mut store = seeded();
  let outcome = store
    .apply_friction_move(case_assessment("The rule holds."))
    .unwrap();
  let Schema::Assessment(assessment) =
    decode(contribution(&store, &outcome.record_id)).unwrap()
  else {
    panic!("expected an assessment");
  };
  let AssessmentTarget::Application { case, .. } = assessment.target else {
    panic!("expected a case assessment");
  };
  assert_eq!(assessment.answer, Answer::Affirmed);
  let case = contribution(&store, case.as_str()).data();
  assert_eq!(case.payload["title"], "Studio B with an external mixer");
  let method = contribution(&store, assessment.method.as_str()).data();
  assert_eq!(method.subject.as_str(), VOCAL);
  assert_eq!(method.payload["role"], "helper");
  let focus = project_focus(&store, RULE, None).unwrap();
  assert!(render_focus_markdown(&focus).contains("The rule holds."));
}

#[test]
fn failed_rule_assessment_does_not_leave_a_case_or_method() {
  let dir = TestDir::new();
  let mut store =
    WorkbenchStore::open_or_seed(dir.join("partition.jsonl")).unwrap();
  let before = store.read_raw_jsonl().unwrap();
  let records = store.graph.len();
  assert!(store.apply_friction_move(case_assessment("")).is_err());
  assert_eq!(store.graph.len(), records);
  assert_eq!(store.read_raw_jsonl().unwrap(), before);
}

#[test]
fn failed_note_does_not_leave_an_excerpt() {
  let dir = TestDir::new();
  let mut store =
    WorkbenchStore::open_or_seed(dir.join("partition.jsonl")).unwrap();
  let before = store.read_raw_jsonl().unwrap();
  let excerpts = project_focus(&store, VOCAL, None)
    .unwrap()
    .right_margin
    .excerpts
    .len();
  for rationale in [String::new(), "X".repeat(65_537)] {
    assert!(store.create_note(quote_note(rationale)).is_err());
  }
  assert_eq!(store.read_raw_jsonl().unwrap(), before);
  assert_eq!(
    project_focus(&store, VOCAL, None)
      .unwrap()
      .right_margin
      .excerpts
      .len(),
    excerpts
  );
}

#[test]
fn failed_revision_does_not_leave_a_replacement() {
  let dir = TestDir::new();
  let mut store =
    WorkbenchStore::open_or_seed(dir.join("partition.jsonl")).unwrap();
  let records = store.graph.len();
  let before = store.read_raw_jsonl().unwrap();
  assert!(store
    .apply_friction_move(revision("actor:nadia", NADIA_NOTE, ""))
    .is_err());
  assert_eq!(store.graph.len(), records);
  assert_eq!(store.read_raw_jsonl().unwrap(), before);
}

#[test]
fn only_the_author_can_replace_a_note() {
  let result = seeded().apply_friction_move(revision(
    "actor:samira",
    NADIA_NOTE,
    "A reason",
  ));
  assert!(matches!(
    result,
    Err(WorkbenchError::Kernel(Error::UnauthorizedChange))
  ));
}

#[test]
fn excerpt_and_revision_survive_replay_with_their_relationships() {
  let dir = TestDir::new();
  let log = dir.join("partition.jsonl");
  let mut store = WorkbenchStore::open_or_seed(log.clone()).unwrap();
  let first = store
    .create_note(quote_note("Dry cue seemed distracting.".into()))
    .unwrap();
  let revised = store
    .apply_friction_move(revision(
      "actor:you",
      &first.record_id,
      "Tested again",
    ))
    .unwrap();
  let replayed = WorkbenchStore::open_or_seed(log).unwrap();
  assert_eq!(
    replayed
      .graph
      .status(&RecordId::new(&first.record_id).unwrap()),
    Ok(Status::Superseded)
  );
  let focus = project_focus(&replayed, VOCAL, None).unwrap();
  let excerpt = focus
    .right_margin
    .excerpts
    .iter()
    .find(|e| e.id.starts_with("excerpt:n"))
    .unwrap();
  assert!(excerpt.notes.iter().any(|n| n.id == revised.record_id));
  assert_eq!(excerpt.quote, "leaves the performer hearing a dry signal");
}

#[test]
fn promoting_chat_preserves_the_message_link_after_replay() {
  let dir = TestDir::new();
  let log = dir.join("partition.jsonl");
  let mut store = WorkbenchStore::open_or_seed(log.clone()).unwrap();
  let saved = store
    .promote_message(PromoteMessageRequest {
      actor: "actor:you".into(),
      conversation_id: "room:vocal-monitoring-guide".into(),
      message_id: "msg:vm-002".into(),
      target_id: VOCAL.into(),
      title: Some("Analog cue bus".into()),
      rationale: "Verify analog pass-through with a tap test.".into(),
      kind: None,
    })
    .unwrap();
  let replayed = WorkbenchStore::open_or_seed(log).unwrap();
  let focus = project_focus(&replayed, VOCAL, None).unwrap();
  let original = focus
    .bottom_band
    .conversation
    .messages
    .iter()
    .find(|m| m.id == "msg:vm-002")
    .unwrap();
  assert_eq!(original.promoted_to, [saved.record_id]);
}

#[test]
fn io_failure_does_not_publish_staged_records() {
  let dir = TestDir::new();
  let parent = dir.join("not-a-directory");
  fs::write(&parent, "keep this file").unwrap();
  let mut store = WorkbenchStore::new_empty(Some(parent.join("log.jsonl")));
  let result = store.create_artifact(crate::store::CreateArtifactRequest {
    actor: "actor:test".into(),
    title: "Unlogged".into(),
    body_markdown: "Text not saved".into(),
    revision: None,
    location: None,
    source_note: None,
    subject: None,
  });
  assert!(matches!(result, Err(WorkbenchError::Io(_))));
  let partition = project_partition(&store);
  assert!(partition.artifacts.is_empty());
  assert!(partition.personas.iter().all(|p| p.id != "actor:test"));
}

#[test]
fn reset_seed_replaces_the_log_and_live_state() {
  let dir = TestDir::new();
  let log = dir.join("partition.jsonl");
  let mut store = WorkbenchStore::open_or_seed(log.clone()).unwrap();
  let saved = store
    .create_note(quote_note("Temporary observation.".into()))
    .unwrap();
  store.reset_to_seed().unwrap();
  assert!(project_focus(&store, &saved.record_id, None).is_none());
  let replayed = WorkbenchStore::open_or_seed(log).unwrap();
  assert!(project_focus(&replayed, &saved.record_id, None).is_none());
  let focus = project_focus(&replayed, VOCAL, None).unwrap();
  assert_eq!(focus.bottom_band.conversation.messages[0].id, "msg:vm-001");
}

fn run_export(
  log: &Path,
  web_dist: &Path,
  export: Export,
) -> Result<(), WorkbenchError> {
  run(Options {
    port: DEFAULT_PORT,
    data: log.to_path_buf(),
    web_dist: web_dist.to_path_buf(),
    dev_origin: None,
    export: Some(export),
  })
}

fn assert_export_rejects_log(dir: &TestDir, log: &Path, out: &Path) {
  let web_dist = dir.join("index.html");
  fs::write(&web_dist, "<head></head>").unwrap();
  for export in [
    Export::Html(out.to_path_buf()),
    Export::Markdown(out.to_path_buf()),
  ] {
    let result = run_export(log, &web_dist, export);
    let Err(WorkbenchError::InvalidRequest(message)) = &result else {
      panic!("expected the export to reject the data log: {result:?}");
    };
    assert!(message.contains("--data log"), "{message}");
  }
}

#[test]
fn exports_reject_the_log_and_its_hard_link_without_changing_bytes() {
  let dir = TestDir::new();
  let log = dir.join("data.jsonl");
  WorkbenchStore::open_or_seed(log.clone()).unwrap();
  let bytes = fs::read(&log).unwrap();
  let alias = dir.join("hard-link");
  fs::hard_link(&log, &alias).unwrap();

  assert_export_rejects_log(&dir, &log, &log);
  assert_eq!(fs::read(&log).unwrap(), bytes);
  assert_export_rejects_log(&dir, &log, &alias);
  assert_eq!(fs::read(&log).unwrap(), bytes);
  assert_eq!(fs::read(alias).unwrap(), bytes);
}

#[cfg(unix)]
#[test]
fn exports_reject_a_symlink_to_the_log_without_changing_bytes() {
  let dir = TestDir::new();
  let log = dir.join("data.jsonl");
  fs::write(&log, b"\n\n").unwrap();
  let alias = dir.join("symlink");
  std::os::unix::fs::symlink("data.jsonl", &alias).unwrap();

  assert_export_rejects_log(&dir, &log, &alias);
  assert_eq!(fs::read(log).unwrap(), b"\n\n");
  assert_eq!(fs::read_link(alias).unwrap(), Path::new("data.jsonl"));
}

#[test]
fn exports_do_not_create_a_missing_log_as_output() {
  let dir = TestDir::new();
  let log = dir.join("data/partition.jsonl");
  assert_export_rejects_log(&dir, &log, &log);
  assert!(!log.parent().unwrap().exists());
}

#[cfg(unix)]
#[test]
fn exports_do_not_create_the_missing_target_of_a_log_symlink() {
  let dir = TestDir::new();
  let log = dir.join("data.jsonl");
  let out = dir.join("missing.jsonl");
  std::os::unix::fs::symlink("missing.jsonl", &log).unwrap();

  assert_export_rejects_log(&dir, &log, &out);
  assert!(!out.exists());
  assert_eq!(fs::read_link(log).unwrap(), Path::new("missing.jsonl"));
}

#[test]
fn exports_replace_unrelated_existing_files() {
  let dir = TestDir::new();
  let log = dir.join("data.jsonl");
  fs::write(&log, b"\n\n").unwrap();
  let web_dist = dir.join("index.html");
  fs::write(&web_dist, "<head></head>").unwrap();
  let out = dir.join("export");
  for (export, marker) in [
    (Export::Html(out.clone()), "window.__WOOF_STATIC_BUNDLE__"),
    (Export::Markdown(out.clone()), "# Woof Partition Brief"),
  ] {
    fs::write(&out, "stale content\n".repeat(1024)).unwrap();
    run_export(&log, &web_dist, export).unwrap();
    let content = fs::read_to_string(&out).unwrap();
    assert!(content.contains(marker));
    assert!(!content.contains("stale content"));
    assert_eq!(fs::read(&log).unwrap(), b"\n\n");
  }
}

#[test]
fn markdown_export_uses_the_seed_without_creating_a_log() {
  let dir = TestDir::new();
  let log = dir.join("data/partition.jsonl");
  let out = dir.join("export/nested/brief.md");
  let web_dist = dir.join("unused.html");
  run_export(&log, &web_dist, Export::Markdown(out.clone())).unwrap();
  assert!(!log.parent().unwrap().exists());
  assert!(fs::read_to_string(out)
    .unwrap()
    .contains("`artifact:vocal-monitoring-guide`"));
}

#[test]
fn export_flags_are_mutually_exclusive() {
  let args = ["--export-md", "a.md", "--export-static", "b.html"];
  assert!(parse_args(args.into_iter().map(str::to_owned)).is_err());
}

#[test]
fn slugs_collapse_separators_and_bound_generated_ids() {
  use crate::store::slugify;
  assert_eq!(slugify("  Studio__A: recordings  "), "studio-a-recordings");
  assert_eq!(slugify("❄"), "item");
  assert_eq!(slugify(&"abcde".repeat(9)), "abcde".repeat(8));
}
