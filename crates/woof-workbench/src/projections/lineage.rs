use std::collections::{BTreeMap, BTreeSet, VecDeque};

use woof::schema::{AssessmentTarget, Schema, SourceRole};
use woof::Relation;

use super::types::{CollapsedOriginGroup, DependenceView, LineageEdgeView, LineageProjection};
use super::{answer_plain, answer_token, GraphIndex};

/// Bounded lineage collapse over the single-pass `GraphIndex`.
/// Walks upstream `LineageV1` and `DerivedFrom` edges in O(V + E) without ever
/// inferring statistical independence from missing or truncated paths.
pub(super) fn project_lineage<'a>(
    idx: &GraphIndex<'a>,
    focus_id: &'a str,
    scope_ids: &BTreeSet<&'a str>,
) -> LineageProjection {
    let mut edges = Vec::new();
    let mut outgoing_sources: BTreeMap<&str, Vec<&str>> = BTreeMap::new();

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
        let status = idx.status_str(c.data().id.as_str());
        for input in &lin.inputs {
            let src = input.source.as_str();
            outgoing_sources.entry(output).or_default().push(src);
            edges.push(LineageEdgeView {
                claim_id: c.data().id.as_str().to_string(),
                claimed_by: c.author().as_str().to_string(),
                output_id: output.to_string(),
                output_label: idx.label_by_id(output),
                source_id: src.to_string(),
                source_label: idx.label_by_id(src),
                role: source_role_token(input.role),
                role_plain: source_role_plain(input.role),
                rationale: c.data().rationale.clone(),
                status: status.clone(),
            });
        }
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
                let src = link.target.as_str();
                outgoing_sources.entry(id).or_default().push(src);
                edges.push(LineageEdgeView {
                    claim_id: id.to_string(),
                    claimed_by: c.author().as_str().to_string(),
                    output_id: id.to_string(),
                    output_label: idx.label_by_id(id),
                    source_id: src.to_string(),
                    source_label: idx.label_by_id(src),
                    role: "derived_from",
                    role_plain: "derived from",
                    rationale: c.data().rationale.clone(),
                    status: idx.status_str(id),
                });
            }
        }
    }

    let mut dependence_assessments = Vec::new();
    for &c in &idx.dependence_assessments {
        let Some(Schema::Assessment(ass)) = idx.decoded(c.data().id.as_str()) else {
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
                    status: idx.status_str(c.data().id.as_str()),
                });
            }
        }
    }

    let mut cycle_detected = false;
    let mut truncated = false;
    let mut unresolved_sources: BTreeSet<&str> = BTreeSet::new();
    let mut root_to_reports: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();

    const MAX_DEPTH: usize = 8;
    const MAX_VISITS: usize = 128;

    let candidate_outputs: BTreeSet<&str> = outgoing_sources
        .keys()
        .copied()
        .chain(std::iter::once(focus_id))
        .collect();

    for output in candidate_outputs {
        if !outgoing_sources.contains_key(output) {
            continue;
        }
        let mut queue = VecDeque::from([(output, 0usize)]);
        let mut visited = BTreeSet::from([output]);
        let mut steps = 0usize;

        while let Some((node, depth)) = queue.pop_front() {
            steps += 1;
            if steps > MAX_VISITS {
                truncated = true;
                break;
            }
            if let Some(parents) = outgoing_sources.get(node) {
                if depth >= MAX_DEPTH {
                    truncated = true;
                    continue;
                }
                for &parent in parents {
                    if parent == node || !visited.insert(parent) {
                        cycle_detected = true;
                        continue;
                    }
                    if idx.record(parent).is_none() {
                        unresolved_sources.insert(parent);
                    }
                    queue.push_back((parent, depth + 1));
                }
            } else if node != output {
                root_to_reports.entry(node).or_default().insert(output);
            }
        }
    }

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
        "Circular source claims detected — conflicting provenance, not automatic proof of error."
            .into()
    } else if truncated || !unresolved_sources.is_empty() {
        "Source trail is incomplete. Missing links don't prove independence.".into()
    } else if collapsed_origins.is_empty() {
        "No source links yet. Unlinked doesn't mean independent.".into()
    } else {
        "Source links are user claims, not verified proof.".into()
    };

    LineageProjection {
        collapsed_origins,
        edges,
        dependence_assessments,
        cycle_detected,
        truncated,
        unresolved_sources: unresolved_sources.into_iter().map(str::to_string).collect(),
        epistemic_note,
    }
}

fn source_role_token(r: SourceRole) -> &'static str {
    match r {
        SourceRole::ReportedFrom => "reported_from",
        SourceRole::TransformedFrom => "transformed_from",
        SourceRole::ObservedFrom => "observed_from",
    }
}

fn source_role_plain(r: SourceRole) -> &'static str {
    match r {
        SourceRole::ReportedFrom => "repeats / summarizes",
        SourceRole::TransformedFrom => "derived / adapted from",
        SourceRole::ObservedFrom => "directly measured from",
    }
}
