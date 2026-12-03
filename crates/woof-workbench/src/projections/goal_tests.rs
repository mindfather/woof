use super::{project_focus, WorkbenchStore};
use crate::{seed::populate_seed_corpus, store::CreateNoteRequest};

const ROSTER: &str = "artifact:roster-defense-brief";
const TRACKING: &str = "frame:tracking-v1";
const MIX: &str = "frame:mix-review-v1";

fn seeded() -> WorkbenchStore {
  let mut store = WorkbenchStore::new_empty(None);
  populate_seed_corpus(&mut store).unwrap();
  store
}

#[test]
fn focused_reply_keeps_its_document_goals() {
  let store = seeded();
  let focus = project_focus(&store, "note:nadia-buffer-v2", Some(MIX)).unwrap();

  assert_eq!(focus.active_frame_filter.as_deref(), Some(MIX));
  for goal in [TRACKING, MIX] {
    assert!(focus
      .left_margin
      .frames
      .iter()
      .any(|frame| frame.id == goal));
  }
}

#[test]
fn foreign_goal_leaves_document_commentary_unfiltered() {
  let mut store = seeded();
  let mut add_note = |active_frame: Option<&str>| {
    store
      .create_note(CreateNoteRequest {
        actor: "actor:you".into(),
        target_id: ROSTER.into(),
        rationale: "Check how input jitter affects the timing.".into(),
        title: None,
        kind: None,
        active_frame: active_frame.map(str::to_owned),
        quote: None,
      })
      .unwrap()
      .record_id
  };
  let plain = add_note(None);
  let linked = add_note(Some(TRACKING));

  let focus = project_focus(&store, ROSTER, Some(TRACKING)).unwrap();
  assert!(focus.active_frame_filter.is_none());
  assert!(focus
    .right_margin
    .commentary
    .iter()
    .any(|note| note.id == plain));

  // A pre-existing foreign frame link on a reply is not a local goal.
  let focus = project_focus(&store, &linked, Some(TRACKING)).unwrap();
  assert!(focus.active_frame_filter.is_none());
  assert!(focus.left_margin.frames.is_empty());
}
