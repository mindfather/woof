use std::collections::{BTreeMap, BTreeSet};

use woof::schema::{AssessmentTarget, ClauseRole, FrameRole, Schema};
use woof::Contribution;

use super::margin::collect_objections_for;
use super::types::{
    CapabilityProjection, CaseApplicabilityView, CaseClauseStatus, ClauseAssessmentEntry,
    ContextSnapshotView, FrameEntryView, FrameProjection, ReasoningProjection,
};
use super::{answer_plain, answer_token, GraphIndex};

pub(super) fn project_contexts<'a>(
    idx: &GraphIndex<'a>,
    scope_ids: &BTreeSet<&'a str>,
) -> Vec<ContextSnapshotView> {
    let mut by_id_and_map: BTreeMap<(&'a str, BTreeMap<String, String>), Vec<String>> =
        BTreeMap::new();
    let mut distinct_maps_per_id: BTreeMap<&'a str, usize> = BTreeMap::new();

    for &id in scope_ids {
        let Some(c) = idx.contribution(id) else {
            continue;
        };
        let key = (
            c.data().context.id.as_str(),
            c.data().context.conditions.clone(),
        );
        let is_new = !by_id_and_map.contains_key(&key);
        by_id_and_map
            .entry(key.clone())
            .or_default()
            .push(id.to_string());
        if is_new {
            *distinct_maps_per_id.entry(key.0).or_default() += 1;
        }
    }

    by_id_and_map
        .into_iter()
        .map(
            |((context_id, conditions), record_ids)| ContextSnapshotView {
                shares_id_with_different_conditions: distinct_maps_per_id
                    .get(context_id)
                    .copied()
                    .unwrap_or(0)
                    > 1,
                context_id: context_id.to_string(),
                conditions,
                record_ids,
            },
        )
        .collect()
}

pub(super) fn project_all_frames(idx: &GraphIndex<'_>) -> Vec<FrameProjection> {
    idx.frames
        .iter()
        .filter_map(|&c| {
            let cid = c.data().id.as_str();
            let Schema::Frame(f) = idx.decoded(cid)? else {
                return None;
            };
            let entries = f
                .entries
                .iter()
                .map(|e| {
                    let def_id = e.definition.as_str();
                    FrameEntryView {
                        id: e.id.as_str().to_string(),
                        role: frame_role_token(e.role),
                        role_plain: frame_role_plain(e.role),
                        definition_label: idx.label_by_id(def_id),
                        definition_text: idx.summary_by_id(def_id),
                        definition_id: def_id.to_string(),
                    }
                })
                .collect();
            Some(FrameProjection {
                id: cid.to_string(),
                title: idx.display_title_for_contribution(c),
                author: c.author().as_str().to_string(),
                community_id: f.community.as_str().to_string(),
                community_label: idx.label_by_id(f.community.as_str()),
                rationale: c.data().rationale.clone(),
                status: idx.status_str(cid),
                entries,
            })
        })
        .collect()
}

pub(super) fn project_relevant_frames<'a>(
    idx: &GraphIndex<'a>,
    scope_ids: &BTreeSet<&'a str>,
) -> Vec<FrameProjection> {
    let all = project_all_frames(idx);
    let filtered: Vec<_> = all
        .iter()
        .filter(|f| scope_ids.contains(f.id.as_str()))
        .cloned()
        .collect();
    if filtered.is_empty() {
        all
    } else {
        filtered
    }
}

pub(super) fn project_reasonings<'a>(
    idx: &GraphIndex<'a>,
    scope_ids: &BTreeSet<&'a str>,
    frame_filter: Option<&str>,
) -> Vec<ReasoningProjection> {
    scope_ids
        .iter()
        .filter_map(|&id| idx.contribution(id))
        .filter_map(|c| project_single_reasoning(idx, c, frame_filter))
        .collect()
}

pub(super) fn project_single_reasoning(
    idx: &GraphIndex<'_>,
    c: &Contribution,
    frame_filter: Option<&str>,
) -> Option<ReasoningProjection> {
    let rid_str = c.data().id.as_str();
    let Schema::Reasoning(r) = idx.decoded(rid_str)? else {
        return None;
    };

    let apps = idx
        .applications_by_reasoning
        .get(rid_str)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    if let Some(ff) = frame_filter {
        if r.frame.as_ref().map(|id| id.as_str()) != Some(ff) && r.frame.is_some() {
            let has_matching_assessment = apps.iter().any(|&ac| {
                matches!(
                    idx.decoded(ac.data().id.as_str()),
                    Some(Schema::Assessment(a)) if a.frame.as_ref().map(|f| f.as_str()) == Some(ff)
                )
            });
            if !has_matching_assessment {
                return None;
            }
        }
    }

    let mut cases_set: BTreeSet<&str> = BTreeSet::new();
    let mut whole_rule: BTreeMap<&str, Vec<ClauseAssessmentEntry>> = BTreeMap::new();
    let mut per_case_slot: BTreeMap<(&str, &str), Vec<ClauseAssessmentEntry>> = BTreeMap::new();

    for &ac in apps {
        let Some(Schema::Assessment(ass)) = idx.decoded(ac.data().id.as_str()) else {
            continue;
        };
        if let AssessmentTarget::Application { case, clause, .. } = &ass.target {
            let case_id = case.as_str();
            cases_set.insert(case_id);
            let entry = ClauseAssessmentEntry {
                id: ac.data().id.as_str().to_string(),
                author: ac.author().as_str().to_string(),
                answer: answer_token(ass.answer),
                answer_plain: answer_plain(ass.answer),
                frame_id: ass.frame.as_ref().map(|f| f.as_str().to_string()),
                rationale: ac.data().rationale.clone(),
                status: idx.status_str(ac.data().id.as_str()),
            };
            match clause {
                None => whole_rule.entry(case_id).or_default().push(entry),
                Some(slot) => per_case_slot
                    .entry((case_id, slot.as_str()))
                    .or_default()
                    .push(entry),
            }
        }
    }

    if cases_set.is_empty() {
        cases_set.insert("general:unapplied");
    }

    let cases = cases_set
        .into_iter()
        .map(|case_id| {
            let clauses = r
                .clauses
                .iter()
                .map(|clause| {
                    let slot_id = clause.id.as_str();
                    let assessments = per_case_slot
                        .get(&(case_id, slot_id))
                        .cloned()
                        .unwrap_or_default();
                    let state_summary = summarize_clause_answers(&assessments);
                    let objections = collect_objections_for(idx, rid_str, Some(slot_id), 1);
                    CaseClauseStatus {
                        slot_id: slot_id.to_string(),
                        role: clause_role_token(clause.role),
                        role_plain: clause_role_plain(clause.role),
                        claim_id: clause.claim.record.as_str().to_string(),
                        claim_label: idx.label_by_id(clause.claim.record.as_str()),
                        claim_text: idx.summary_by_id(clause.claim.record.as_str()),
                        state_summary,
                        assessments,
                        objections,
                    }
                })
                .collect();
            CaseApplicabilityView {
                case_label: if case_id == "general:unapplied" {
                    "General Rule (no case assessments yet)".into()
                } else {
                    idx.label_by_id(case_id)
                },
                case_summary: if case_id == "general:unapplied" {
                    "Apply this rule to a specific case to check prerequisites and blockers.".into()
                } else {
                    idx.summary_by_id(case_id)
                },
                whole_rule_assessments: whole_rule.get(case_id).cloned().unwrap_or_default(),
                case_id: case_id.to_string(),
                clauses,
            }
        })
        .collect();

    Some(ReasoningProjection {
        id: rid_str.to_string(),
        title: idx.display_title_for_contribution(c),
        author: c.author().as_str().to_string(),
        status: idx.status_str(rid_str),
        rationale: c.data().rationale.clone(),
        conclusion_id: r.conclusion.record.as_str().to_string(),
        conclusion_label: idx.label_by_id(r.conclusion.record.as_str()),
        conclusion_text: idx.summary_by_id(r.conclusion.record.as_str()),
        method_id: r.method.as_str().to_string(),
        method_label: idx.label_by_id(r.method.as_str()),
        frame_label: r.frame.as_ref().map(|f| idx.label_by_id(f.as_str())),
        frame_id: r.frame.as_ref().map(|f| f.as_str().to_string()),
        cases,
        objections: collect_objections_for(idx, rid_str, None, 1),
    })
}

pub(super) fn project_capabilities<'a>(
    idx: &GraphIndex<'a>,
    scope_ids: &BTreeSet<&'a str>,
) -> Vec<CapabilityProjection> {
    idx.capabilities
        .iter()
        .filter_map(|&c| {
            let cid = c.data().id.as_str();
            let Schema::Assessment(ass) = idx.decoded(cid)? else {
                return None;
            };
            let AssessmentTarget::Capability { actor, task } = &ass.target else {
                return None;
            };
            if !scope_ids.contains(task.as_str()) && !scope_ids.contains(cid) {
                return None;
            }
            Some(CapabilityProjection {
                id: cid.to_string(),
                assessor: c.author().as_str().to_string(),
                assessed_actor: actor.as_str().to_string(),
                task_id: task.as_str().to_string(),
                task_label: idx.label_by_id(task.as_str()),
                answer: answer_token(ass.answer),
                answer_plain: answer_plain(ass.answer),
                method_label: idx.label_by_id(ass.method.as_str()),
                rationale: c.data().rationale.clone(),
                status: idx.status_str(cid),
            })
        })
        .collect()
}

fn summarize_clause_answers(entries: &[ClauseAssessmentEntry]) -> &'static str {
    let mut has_affirmed = false;
    let mut has_denied = false;
    let mut has_undetermined = false;
    let mut has_outside = false;

    for e in entries {
        if e.status != "active" {
            continue;
        }
        match e.answer {
            "affirmed" => has_affirmed = true,
            "denied" => has_denied = true,
            "undetermined" => has_undetermined = true,
            "outside_scope" => has_outside = true,
            _ => {}
        }
    }

    match (has_affirmed, has_denied, has_undetermined, has_outside) {
        (true, true, _, _) => "conflicting",
        (false, true, _, _) => "denied",
        (_, false, true, _) => "undetermined",
        (true, false, false, _) => "affirmed",
        (false, false, false, true) => "outside_scope",
        _ => "unassessed",
    }
}

fn clause_role_token(r: ClauseRole) -> &'static str {
    match r {
        ClauseRole::Premise => "premise",
        ClauseRole::Prerequisite => "prerequisite",
        ClauseRole::Defeater => "defeater",
    }
}

fn clause_role_plain(r: ClauseRole) -> &'static str {
    match r {
        ClauseRole::Premise => "Basis",
        ClauseRole::Prerequisite => "Requires",
        ClauseRole::Defeater => "Blocker",
    }
}

fn frame_role_token(r: FrameRole) -> &'static str {
    match r {
        FrameRole::Objective => "objective",
        FrameRole::Criterion => "criterion",
        FrameRole::Convention => "convention",
        FrameRole::Procedure => "procedure",
    }
}

fn frame_role_plain(r: FrameRole) -> &'static str {
    match r {
        FrameRole::Objective => "Goal",
        FrameRole::Criterion => "Measure",
        FrameRole::Convention => "Convention",
        FrameRole::Procedure => "Method",
    }
}
