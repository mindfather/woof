use std::collections::{BTreeMap, BTreeSet};

use woof::schema::{AssessmentTarget, Schema};
use woof::Relation;

use super::types::{CollapsedOriginGroup, DependenceView, LineageProjection};
use super::{answer_plain, answer_token, GraphIndex};

/// Follow upstream claims without treating an incomplete trail as evidence
/// of independence.
pub(super) fn project_lineage<'a>(
  idx: &GraphIndex<'a>,
  scope_ids: &BTreeSet<&'a str>,
) -> LineageProjection {
  let mut outgoing_sources: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();

  for &c in &idx.lineage_claims {
    let Some(Schema::Lineage(lin)) = idx.decoded(c.data().id.as_str()) else {
      continue;
    };
    let output = lin.output.as_str();
    let relevant = scope_ids.contains(output)
      || scope_ids.contains(c.data().id.as_str())
      || lin
        .inputs
        .iter()
        .any(|i| scope_ids.contains(i.source.as_str()));
    if !relevant {
      continue;
    }
    outgoing_sources
      .entry(output)
      .or_default()
      .extend(lin.inputs.iter().map(|input| input.source.as_str()));
  }

  for &id in scope_ids {
    let Some(c) = idx.contribution(id) else {
      continue;
    };
    if idx.decoded(id).is_some() {
      continue;
    }
    for link in &c.data().links {
      if link.relation == Relation::DerivedFrom {
        outgoing_sources
          .entry(id)
          .or_default()
          .insert(link.target.as_str());
      }
    }
  }

  let mut dependence_assessments = Vec::new();
  for &c in &idx.dependence_assessments {
    let Some(Schema::Assessment(ass)) = idx.decoded(c.data().id.as_str())
    else {
      continue;
    };
    if let AssessmentTarget::Dependence {
      left,
      right,
      for_claim,
    } = &ass.target
    {
      if scope_ids.contains(left.as_str())
        || scope_ids.contains(right.as_str())
        || scope_ids.contains(for_claim.as_str())
      {
        dependence_assessments.push(DependenceView {
          id: c.data().id.as_str().to_string(),
          author: c.author().as_str().to_string(),
          left_id: left.as_str().to_string(),
          left_label: idx.label_by_id(left.as_str()),
          right_id: right.as_str().to_string(),
          right_label: idx.label_by_id(right.as_str()),
          for_claim_id: for_claim.as_str().to_string(),
          for_claim_label: idx.label_by_id(for_claim.as_str()),
          answer: answer_token(ass.answer),
          answer_plain: answer_plain(ass.answer),
          rationale: c.data().rationale.clone(),
          status: idx.view_status(c.data().id.as_str()),
        });
      }
    }
  }

  let mut walk = LineageWalk {
    sources: &outgoing_sources,
    index: idx,
    cycle_detected: false,
    truncated: false,
    unresolved_sources: BTreeSet::new(),
    root_to_reports: BTreeMap::new(),
  };
  for &output in outgoing_sources.keys() {
    let mut trail = Trail {
      output,
      path: Vec::new(),
      best_depth: BTreeMap::new(),
      visits_left: 128,
    };
    walk.visit(output, &mut trail);
  }
  let LineageWalk {
    cycle_detected,
    truncated,
    unresolved_sources,
    root_to_reports,
    ..
  } = walk;

  let collapsed_origins = root_to_reports
    .into_iter()
    .map(|(origin_id, reports)| {
      let origin_rec = idx.record(origin_id);
      let collapsed_reports = reports
        .into_iter()
        .filter_map(|id| idx.record(id).map(|r| idx.record_brief(r)))
        .collect::<Vec<_>>();
      let count = collapsed_reports.len();
      let note = if count > 1 {
        format!("{count} posts all trace back to this one source.")
      } else {
        "1 post traces back here.".into()
      };
      CollapsedOriginGroup {
        origin_label: idx.label_by_id(origin_id),
        origin_summary: origin_rec
          .map(|r| idx.record_summary(r))
          .unwrap_or_else(|| "Unresolved external record".into()),
        origin_author: origin_rec.map(super::record_author),
        origin_id: origin_id.to_string(),
        collapsed_reports,
        note,
      }
    })
    .collect::<Vec<_>>();

  let epistemic_note = if cycle_detected {
    "Circular source claims detected. A cycle is not proof of error.".into()
  } else if truncated || !unresolved_sources.is_empty() {
    "Source trail is incomplete. Missing links don't prove independence.".into()
  } else if collapsed_origins.is_empty() {
    "No source links yet. Unlinked doesn't mean independent.".into()
  } else {
    "Source links are user claims, not verified proof.".into()
  };

  LineageProjection {
    collapsed_origins,
    dependence_assessments,
    cycle_detected,
    truncated,
    unresolved_sources: unresolved_sources
      .into_iter()
      .map(str::to_string)
      .collect(),
    epistemic_note,
  }
}

struct LineageWalk<'a, 'b> {
  sources: &'b BTreeMap<&'a str, BTreeSet<&'a str>>,
  index: &'b GraphIndex<'a>,
  cycle_detected: bool,
  truncated: bool,
  unresolved_sources: BTreeSet<&'a str>,
  root_to_reports: BTreeMap<&'a str, BTreeSet<&'a str>>,
}

struct Trail<'a> {
  output: &'a str,
  path: Vec<&'a str>,
  best_depth: BTreeMap<&'a str, usize>,
  visits_left: usize,
}

impl<'a> LineageWalk<'a, '_> {
  fn visit(&mut self, node: &'a str, trail: &mut Trail<'a>) {
    const MAX_DEPTH: usize = 8;
    if trail.path.contains(&node) {
      self.cycle_detected = true;
      return;
    }
    let depth = trail.path.len();
    if trail
      .best_depth
      .get(node)
      .is_some_and(|&best| best <= depth)
    {
      return;
    }
    if trail.visits_left == 0 {
      self.truncated = true;
      return;
    }
    trail.visits_left -= 1;
    trail.best_depth.insert(node, depth);

    if self.index.record(node).is_none() {
      self.unresolved_sources.insert(node);
    }
    if let Some(sources) = self.sources.get(node) {
      if depth == MAX_DEPTH {
        self.truncated = true;
        return;
      }
      trail.path.push(node);
      for &source in sources {
        self.visit(source, trail);
      }
      trail.path.pop();
    } else {
      self
        .root_to_reports
        .entry(node)
        .or_default()
        .insert(trail.output);
    }
  }
}

#[cfg(test)]
mod tests {
  use crate::projections::project_focus;
  use crate::store::{
    Command, FrictionMoveRequest, WireKind, WorkbenchStore, DOMAIN_SCHEMA,
  };

  use super::LineageProjection;

  fn trail(nodes: &[&str], edges: &[(&str, &str)]) -> LineageProjection {
    let mut store = WorkbenchStore::new_empty(None);
    for node in nodes {
      store
        .apply(
          Command::Contribute {
            actor: "actor:reviewer".into(),
            id: (*node).into(),
            subject: "claim:focus".into(),
            kind: WireKind::Observation,
            schema: DOMAIN_SCHEMA.into(),
            context_id: "ctx:review".into(),
            conditions: Default::default(),
            payload: Default::default(),
            rationale: "Observation".into(),
            links: vec![],
            discussion: None,
          },
          false,
        )
        .unwrap();
    }
    for (output, source) in edges {
      store
        .apply_friction_move(FrictionMoveRequest::SameSource {
          actor: "actor:reviewer".into(),
          target_id: (*output).into(),
          source_id: (*source).into(),
          role: None,
          rationale: "Repeats that source".into(),
        })
        .unwrap();
    }
    project_focus(&store, "claim:focus", None)
      .unwrap()
      .left_margin
      .lineage
  }

  #[test]
  fn diamond_paths_share_one_origin_without_a_cycle() {
    let lineage = trail(
      &["claim:focus", "claim:left", "claim:right", "claim:origin"],
      &[
        ("claim:focus", "claim:left"),
        ("claim:focus", "claim:right"),
        ("claim:left", "claim:origin"),
        ("claim:right", "claim:origin"),
      ],
    );
    assert!(!lineage.cycle_detected);
    let [group] = lineage.collapsed_origins.as_slice() else {
      panic!("expected one shared origin");
    };
    assert_eq!(group.origin_id, "claim:origin");
    assert_eq!(group.collapsed_reports.len(), 3);
  }

  #[test]
  fn repeated_claims_do_not_duplicate_the_report_or_form_a_cycle() {
    let lineage = trail(
      &["claim:focus", "claim:origin"],
      &[
        ("claim:focus", "claim:origin"),
        ("claim:focus", "claim:origin"),
      ],
    );
    assert!(!lineage.cycle_detected);
    let reports = &lineage.collapsed_origins[0].collapsed_reports;
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].id, "claim:focus");
  }

  #[test]
  fn back_edge_reports_a_cycle_without_inventing_an_origin() {
    let lineage = trail(
      &["claim:focus", "claim:other"],
      &[
        ("claim:focus", "claim:other"),
        ("claim:other", "claim:focus"),
      ],
    );
    assert!(lineage.cycle_detected);
    assert!(lineage.collapsed_origins.is_empty());
  }

  #[test]
  fn long_source_paths_report_truncation() {
    let nodes = [
      "claim:focus",
      "claim:1",
      "claim:2",
      "claim:3",
      "claim:4",
      "claim:5",
      "claim:6",
      "claim:7",
      "claim:8",
      "claim:9",
    ];
    let edges: Vec<_> = nodes.windows(2).map(|w| (w[0], w[1])).collect();
    let lineage = trail(&nodes, &edges);
    assert!(lineage.truncated);
    assert!(!lineage.cycle_detected);
    assert!(lineage
      .collapsed_origins
      .iter()
      .all(|g| { g.collapsed_reports.iter().all(|r| r.id != "claim:focus") }));
  }
}
