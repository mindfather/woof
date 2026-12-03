use std::collections::BTreeSet;

use woof::schema::Schema;
use woof::{Contribution, Kind, RecordId, Relation};

use crate::store::{EXCERPT_SCHEMA, PREFERENCE_SCHEMA};

use super::types::{
  AdoptionProjection, ChatMessageView, ConversationProjection,
  ExcerptProjection, MarginItem, RecordBrief,
};
use super::{
  conversation_id_for, extract_frame_id, humanize_id, kind_plain, kind_str,
  matches_frame_filter, objection_plain, GraphIndex,
};

pub(super) fn project_excerpts<'a>(
  idx: &GraphIndex<'a>,
  artifact_id: &'a str,
  frame_filter: Option<&str>,
) -> Vec<ExcerptProjection> {
  let mut out = Vec::new();
  for &c in idx.by_subject(artifact_id) {
    if c.data().schema.as_str() != EXCERPT_SCHEMA {
      continue;
    }
    let eid = c.data().id.as_str();
    let Some(quote) = c.data().payload.get("quote").cloned() else {
      continue;
    };

    let mut seen = BTreeSet::new();
    let mut notes = Vec::new();
    let mut objections = Vec::new();

    for &oc in idx.by_subject(eid).iter().chain(idx.by_link_target(eid)) {
      let oc_id = oc.data().id.as_str();
      if oc_id == eid || !seen.insert(oc_id) {
        continue;
      }
      if let Some(ff) = frame_filter {
        if !matches_frame_filter(idx, oc, ff) {
          continue;
        }
      }
      match idx.decoded(oc_id) {
        Some(Schema::Objection(o)) if o.target.record.as_str() == eid => {
          objections.push(build_margin_item(
            idx,
            oc,
            eid,
            o.target.part.as_ref().map(|p| p.as_str().to_string()),
            1,
          ));
        }
        Some(Schema::Lineage(_) | Schema::Frame(_) | Schema::Adoption(_)) => {}
        _ => notes.push(build_margin_item(idx, oc, eid, None, 1)),
      }
    }

    out.push(ExcerptProjection {
      id: eid.to_string(),
      author: c.author().as_str().to_string(),
      artifact_id: artifact_id.to_string(),
      quote,
      status: idx.view_status(eid),
      notes,
      objections,
    });
  }
  out
}

pub(super) fn project_right_margin_items<'a>(
  idx: &GraphIndex<'a>,
  focus_id: &'a str,
  scope_ids: &BTreeSet<&'a str>,
  excerpt_ids: &BTreeSet<&str>,
  frame_filter: Option<&str>,
) -> (Vec<MarginItem>, Vec<MarginItem>, Vec<MarginItem>) {
  let mut commentary = Vec::new();
  let mut objections = Vec::new();
  let mut preferences = Vec::new();

  for &cid in scope_ids {
    if cid == focus_id {
      continue;
    }
    let Some(c) = idx.contribution(cid) else {
      continue;
    };
    if c.data().schema.as_str() == EXCERPT_SCHEMA
      || matches!(
        c.data().payload.get("role").map(String::as_str),
        Some("helper" | "case")
      )
      || excerpt_ids.contains(c.data().subject.as_str())
    {
      continue;
    }
    if let Some(ff) = frame_filter {
      if !matches_frame_filter(idx, c, ff) {
        continue;
      }
    }

    match idx.decoded(cid) {
      Some(Schema::Objection(o)) => {
        let tgt = o.target.record.as_str();
        if tgt == focus_id
          || (scope_ids.contains(tgt) && !excerpt_ids.contains(tgt))
        {
          objections.push(build_margin_item(
            idx,
            c,
            tgt,
            o.target.part.as_ref().map(|p| p.as_str().to_string()),
            1,
          ));
        }
      }
      Some(
        Schema::Lineage(_)
        | Schema::Frame(_)
        | Schema::Adoption(_)
        | Schema::Assessment(_),
      ) => {}
      _ => {
        if c.data().kind == Kind::Preference
          || c.data().schema.as_str() == PREFERENCE_SCHEMA
        {
          preferences.push(build_margin_item(idx, c, focus_id, None, 1));
        } else if !matches!(c.data().kind, Kind::Prediction | Kind::Outcome) {
          commentary.push(build_margin_item(
            idx,
            c,
            c.data().subject.as_str(),
            None,
            1,
          ));
        }
      }
    }
  }

  (commentary, objections, preferences)
}

pub(super) fn collect_objections_for(
  idx: &GraphIndex<'_>,
  target_id: &str,
  part_filter: Option<&str>,
  depth: usize,
) -> Vec<MarginItem> {
  idx
    .objections_for(target_id, part_filter)
    .iter()
    .map(|&c| {
      build_margin_item(
        idx,
        c,
        target_id,
        part_filter.map(str::to_string),
        depth,
      )
    })
    .collect()
}

pub(super) fn build_margin_item(
  idx: &GraphIndex<'_>,
  c: &Contribution,
  target_id: &str,
  target_part: Option<String>,
  depth: usize,
) -> MarginItem {
  let cid = c.data().id.as_str();
  let decoded = idx.decoded(cid);
  let status = idx.view_status(cid);
  let (superseded_by, withdrawals) = idx.outgoing_changes(cid);

  let (category, plain_badge, issue_plain) = match decoded {
    Some(Schema::Objection(o)) => (
      "objection",
      objection_plain(&o.issue).to_string(),
      Some(objection_plain(&o.issue).to_string()),
    ),
    Some(Schema::Reasoning(_)) => ("reasoning", "Argument".into(), None),
    _ if c.data().kind == Kind::Preference
      || c.data().schema.as_str() == PREFERENCE_SCHEMA =>
    {
      ("preference", "Different Goal".into(), None)
    }
    _ => ("note", kind_plain(c.data().kind).to_string(), None),
  };

  let frame_id = extract_frame_id(c, decoded);
  let frame_label = frame_id.as_deref().map(|f| idx.label_by_id(f));
  let goal_label = c.data().payload.get("goal").cloned();

  let mut nested_seen = BTreeSet::new();
  let mut nested_items = Vec::new();
  let mut deeper_count = 0usize;

  for &oc in idx.by_subject(cid).iter().chain(idx.by_link_target(cid)) {
    let oc_id = oc.data().id.as_str();
    if oc_id == cid || !nested_seen.insert(oc_id) {
      continue;
    }
    let targets_me = match idx.decoded(oc_id) {
      Some(Schema::Objection(o)) => o.target.record.as_str() == cid,
      Some(Schema::Lineage(_) | Schema::Frame(_) | Schema::Adoption(_)) => {
        false
      }
      _ => {
        oc.data().subject.as_str() == cid
          || oc.data().links.iter().any(|l| {
            l.target.as_str() == cid
              && matches!(
                l.relation,
                Relation::RespondsTo | Relation::Challenges
              )
          })
      }
    };
    if targets_me {
      deeper_count += 1;
      if depth > 0 {
        let part = match idx.decoded(oc_id) {
          Some(Schema::Objection(o)) => {
            o.target.part.as_ref().map(|p| p.as_str().to_string())
          }
          _ => None,
        };
        nested_items.push(build_margin_item(idx, oc, cid, part, depth - 1));
      }
    }
  }

  MarginItem {
    id: cid.to_string(),
    plain_badge,
    category,
    kind: kind_str(c.data().kind).to_string(),
    schema: c.data().schema.as_str().to_string(),
    author: c.author().as_str().to_string(),
    subject: c.data().subject.as_str().to_string(),
    target_id: target_id.to_string(),
    target_part,
    title: idx.display_title_for_contribution(c),
    rationale: c.data().rationale.clone(),
    issue_plain,
    frame_id,
    frame_label,
    goal_label,
    status,
    context_id: c.data().context.id.as_str().to_string(),
    context_conditions: c.data().context.conditions.clone(),
    discussion_ref: c
      .data()
      .discussion
      .as_ref()
      .map(|d| format!("{}:{}", d.system, d.reference)),
    superseded_by,
    withdrawals,
    nested_items,
    deeper_count,
    lineage_root_count: idx.lineage_output_count(cid),
  }
}

pub(super) fn project_adoptions<'a>(
  idx: &GraphIndex<'a>,
  scope_ids: &BTreeSet<&'a str>,
) -> Vec<AdoptionProjection> {
  idx
    .adoptions
    .iter()
    .filter_map(|&c| {
      let aid = c.data().id.as_str();
      if !scope_ids.contains(aid) {
        return None;
      }
      let Schema::Adoption(a) = idx.decoded(aid)? else {
        return None;
      };
      let brief_or_missing = |id: &RecordId| {
        idx
          .record(id.as_str())
          .map(|r| idx.record_brief(r))
          .unwrap_or_else(|| RecordBrief {
            id: id.as_str().to_string(),
            record_type: "missing",
            kind: None,
            schema: None,
            author: "unresolved".into(),
            subject: String::new(),
            title: humanize_id(id.as_str()),
            summary: "Unresolved record reference".into(),
            status: None,
            is_case: false,
            is_reasoning: false,
          })
      };

      Some(AdoptionProjection {
        id: aid.to_string(),
        author: c.author().as_str().to_string(),
        status: idx.view_status(aid),
        rationale: c.data().rationale.clone(),
        selected: brief_or_missing(&a.selected),
        process: brief_or_missing(&a.process),
        frame: a.frame.as_ref().map(brief_or_missing),
        considered: a.considered.iter().map(brief_or_missing).collect(),
        dissent: a.dissent.iter().map(brief_or_missing).collect(),
        review_when: a.review_when.iter().map(brief_or_missing).collect(),
      })
    })
    .collect()
}
pub(super) fn project_conversation(
  idx: &GraphIndex<'_>,
  artifact_id: &str,
) -> ConversationProjection {
  let conv_id = conversation_id_for(artifact_id);
  let messages = idx
    .store
    .conversations
    .get(&conv_id)
    .map(|conv| {
      conv
        .messages()
        .map(|m| {
          let mid = m.data().id.as_str().to_string();
          let key = format!("{conv_id}/{mid}");
          ChatMessageView {
            id: mid,
            author: m.author().as_str().to_string(),
            body: m.data().body.clone(),
            reply_to: m
              .data()
              .reply_to
              .as_ref()
              .map(|r| r.as_str().to_string()),
            revision: m.revision(),
            promoted_to: idx
              .promoted_by_chat_ref
              .get(key.as_str())
              .map(|v| v.iter().map(|s| (*s).to_string()).collect())
              .unwrap_or_default(),
          }
        })
        .collect()
    })
    .unwrap_or_default();

  ConversationProjection {
    conversation_id: conv_id,
    messages,
  }
}
