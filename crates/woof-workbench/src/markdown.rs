//! Deterministic Markdown epistemic briefs for AI agents and human readers.

use std::fmt::Write;

use crate::projections::{FocusProjection, MarginItem, PartitionProjection};

pub fn render_partition_markdown(p: &PartitionProjection) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Woof Partition Brief\n");
    let _ = writeln!(
        out,
        "- **Records:** {} total ({} artifacts, {} contributions, {} changes)",
        p.stats.total_records, p.stats.artifacts, p.stats.contributions, p.stats.changes
    );
    let _ = writeln!(out, "- **Ephemeral Rooms:** {}", p.stats.conversations);
    let _ = writeln!(
        out,
        "- **Unresolved References:** {}\n",
        p.stats.unresolved_count
    );

    let _ = writeln!(out, "## Primary Artifacts\n");
    for a in &p.artifacts {
        let _ = writeln!(
            out,
            "- **`{}`** — {} (rev `{}`, submitted by `{}`)",
            a.id, a.title, a.revision, a.submitted_by
        );
        let _ = writeln!(
            out,
            "  - Excerpts: {} | Commentary: {} | Open Objections: {} | Ephemeral Chat: {}",
            a.excerpt_count, a.commentary_count, a.open_objections, a.active_chat_messages
        );
    }

    if !p.frames.is_empty() {
        let _ = writeln!(out, "\n## Evaluation Lenses (Frames)\n");
        for f in &p.frames {
            let _ = writeln!(out, "### {} (`{}`)", f.title, f.id);
            let _ = writeln!(
                out,
                "- Community: {} | Author: `{}`",
                f.community_label, f.author
            );
            let _ = writeln!(out, "- Rationale: {}", f.rationale);
            for e in &f.entries {
                let _ = writeln!(
                    out,
                    "  - **{} (`{}`):** {} — {}",
                    e.role_plain, e.id, e.definition_label, e.definition_text
                );
            }
            let _ = writeln!(out);
        }
    }

    if !p.unresolved_references.is_empty() {
        let _ = writeln!(out, "## Unresolved References\n");
        for id in &p.unresolved_references {
            let _ = writeln!(out, "- `{id}`");
        }
    }

    out
}

pub fn render_focus_markdown(f: &FocusProjection) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# {} (`{}`)\n", f.center.title, f.center.id);
    let _ = writeln!(
        out,
        "- **Role:** {} | **Author/Submitter:** `{}`{}",
        f.center.plain_role,
        f.center.author,
        f.center
            .status
            .as_deref()
            .map(|s| format!(" | **Status:** `{s}`"))
            .unwrap_or_default()
    );
    if let Some(rev) = &f.center.revision {
        let _ = writeln!(out, "- **Revision:** `{rev}`");
    }
    if let Some(loc) = &f.center.location {
        let _ = writeln!(out, "- **Location:** `{loc}`");
    }
    if !f.breadcrumbs.is_empty() {
        let trail = f
            .breadcrumbs
            .iter()
            .map(|b| format!("{} (`{}`)", b.label, b.id))
            .collect::<Vec<_>>()
            .join(" -> ");
        let _ = writeln!(out, "- **Path:** {trail}");
    }
    let _ = writeln!(out);

    if let Some(body) = &f.center.body_markdown {
        let _ = writeln!(out, "## Center Text\n\n{body}\n");
    }
    if let Some(quote) = &f.center.quote {
        let _ = writeln!(out, "## Pinned Excerpt\n\n> {quote}\n");
    }
    if let Some(rationale) = &f.center.rationale {
        let _ = writeln!(out, "## Statement & Rationale\n\n{rationale}\n");
    }

    if !f.center.superseded_by.is_empty() || !f.center.withdrawals.is_empty() {
        let _ = writeln!(out, "## Revision Trail\n");
        for ev in &f.center.superseded_by {
            let _ = writeln!(
                out,
                "- **Superseded** by `{}` (`{}`): {}",
                ev.related_id.as_deref().unwrap_or("?"),
                ev.author,
                ev.reason
            );
        }
        for ev in &f.center.withdrawals {
            let _ = writeln!(out, "- **Withdrawn** by `{}`: {}", ev.author, ev.reason);
        }
        let _ = writeln!(out);
    }

    // Left margin: Lineage, Contexts, Applicability, Frames, Capability
    let _ = writeln!(out, "## Sources & Scope (Left Margin)\n");
    let _ = writeln!(out, "### Collapsed Upstream Origins\n");
    let _ = writeln!(out, "_{}_\n", f.left_margin.lineage.epistemic_note);
    for g in &f.left_margin.lineage.collapsed_origins {
        let _ = writeln!(
            out,
            "- **Origin:** {} (`{}`) — {}",
            g.origin_label, g.origin_id, g.origin_summary
        );
        let _ = writeln!(out, "  - {}", g.note);
        for r in &g.collapsed_reports {
            let _ = writeln!(
                out,
                "  - Downstream report: `{}` by `{}` — {}",
                r.id, r.author, r.title
            );
        }
    }
    for d in &f.left_margin.lineage.dependence_assessments {
        let _ = writeln!(
            out,
            "- **Independence check (`{}` by `{}`):** `{}` vs `{}` for `{}` -> **{}** ({})",
            d.id, d.author, d.left_id, d.right_id, d.for_claim_id, d.answer_plain, d.rationale
        );
    }

    if !f.left_margin.reasoning_views.is_empty() {
        let _ = writeln!(out, "\n### Reasoning & Case Applicability\n");
        for r in &f.left_margin.reasoning_views {
            let _ = writeln!(out, "#### {} (`{}` by `{}`)", r.title, r.id, r.author);
            let _ = writeln!(
                out,
                "- **Conclusion:** {} — {}",
                r.conclusion_label, r.conclusion_text
            );
            let _ = writeln!(out, "- **Method:** {}", r.method_label);
            if let Some(frame) = &r.frame_label {
                let _ = writeln!(out, "- **Lens:** {frame}");
            }
            for case in &r.cases {
                let _ = writeln!(out, "- **Case:** {} (`{}`)", case.case_label, case.case_id);
                for clause in &case.clauses {
                    let _ = writeln!(
                        out,
                        "  - [{} | `{}` | status: **{}**] {} — {}",
                        clause.role_plain,
                        clause.slot_id,
                        clause.state_summary,
                        clause.claim_label,
                        clause.claim_text
                    );
                    for obj in &clause.objections {
                        let _ = writeln!(
                            out,
                            "    - Objection (`{}` by `{}` — {}): {}",
                            obj.id, obj.author, obj.plain_badge, obj.rationale
                        );
                    }
                }
            }
            let _ = writeln!(out);
        }
    }

    if !f.left_margin.capabilities.is_empty() {
        let _ = writeln!(out, "### Scoped Task Capability (Not a Global Score)\n");
        for cap in &f.left_margin.capabilities {
            let _ = writeln!(
                out,
                "- `{}` on **{}**: **{}** (assessed by `{}` via {}) — {}",
                cap.assessed_actor,
                cap.task_label,
                cap.answer_plain,
                cap.assessor,
                cap.method_label,
                cap.rationale
            );
        }
        let _ = writeln!(out);
    }

    // Right margin: Quotes, Notes, Objections, Different Goals
    let _ = writeln!(out, "## Commentary (Right Margin)\n");
    if !f.right_margin.excerpts.is_empty() {
        let _ = writeln!(out, "### Quotes\n");
        for ex in &f.right_margin.excerpts {
            let _ = writeln!(out, "- **`{}`** ({}): “{}”", ex.id, ex.author, ex.quote);
            for note in &ex.notes {
                write_margin_item(&mut out, note, 1);
            }
            for obj in &ex.objections {
                write_margin_item(&mut out, obj, 1);
            }
        }
        let _ = writeln!(out);
    }
    if !f.right_margin.commentary.is_empty() {
        let _ = writeln!(out, "### Notes & Arguments\n");
        for item in &f.right_margin.commentary {
            write_margin_item(&mut out, item, 0);
        }
        let _ = writeln!(out);
    }
    if !f.right_margin.objections.is_empty() {
        let _ = writeln!(out, "### Open Targeted Objections\n");
        for item in &f.right_margin.objections {
            write_margin_item(&mut out, item, 0);
        }
        let _ = writeln!(out);
    }
    if !f.right_margin.preferences.is_empty() {
        let _ = writeln!(
            out,
            "### Different Goals / Taste (Separate from Factual Error)\n"
        );
        for item in &f.right_margin.preferences {
            write_margin_item(&mut out, item, 0);
        }
        let _ = writeln!(out);
    }

    // Bottom band: Decisions & Ephemeral Room
    let _ = writeln!(out, "## Decisions & Ephemeral Room (Bottom Band)\n");
    for ad in &f.bottom_band.adoptions {
        let _ = writeln!(out, "### Decision (`{}` by `{}`)", ad.id, ad.author);
        let _ = writeln!(
            out,
            "- **Selected:** {} — {}",
            ad.selected.title, ad.selected.summary
        );
        let _ = writeln!(out, "- **Process:** {}", ad.process.title);
        if let Some(frame) = &ad.frame {
            let _ = writeln!(out, "- **Lens:** {}", frame.title);
        }
        let _ = writeln!(out, "- **Rationale:** {}", ad.rationale);
        for alt in &ad.considered {
            let _ = writeln!(
                out,
                "- **Alternative considered:** {} (`{}`)",
                alt.title, alt.id
            );
        }
        for dis in &ad.dissent {
            let _ = writeln!(
                out,
                "- **Preserved dissent:** {} (`{}` by `{}`) — {}",
                dis.title, dis.id, dis.author, dis.summary
            );
        }
        for rev in &ad.review_when {
            let _ = writeln!(out, "- **Review trigger:** {} — {}", rev.title, rev.summary);
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(
        out,
        "### Shoutbox (`{}` — {} messages)\n",
        f.bottom_band.conversation.conversation_id,
        f.bottom_band.conversation.messages.len()
    );
    for msg in &f.bottom_band.conversation.messages {
        match &msg.body {
            Some(body) => {
                let promo = if msg.promoted_to.is_empty() {
                    String::new()
                } else {
                    format!(" [promoted -> {}]", msg.promoted_to.join(", "))
                };
                let _ = writeln!(
                    out,
                    "- **`{}`** (`{}`): {}{}",
                    msg.id, msg.author, body, promo
                );
            }
            None => {
                let _ = writeln!(out, "- **`{}`** (`{}`): _[removed]_", msg.id, msg.author);
            }
        }
    }

    out
}

fn write_margin_item(out: &mut String, item: &MarginItem, indent: usize) {
    let pad = "  ".repeat(indent);
    let target_slot = item
        .target_part
        .as_deref()
        .map(|p| format!(" on slot `{p}`"))
        .unwrap_or_default();
    let _ = writeln!(
        out,
        "{pad}- **[{} | `{}` | `{}` | `{}`]{target_slot} {}**: {}",
        item.plain_badge, item.id, item.author, item.status, item.title, item.rationale
    );
    for rev in &item.superseded_by {
        let _ = writeln!(
            out,
            "{pad}  - _Revised -> `{}`_: {}",
            rev.related_id.as_deref().unwrap_or("?"),
            rev.reason
        );
    }
    for nested in &item.nested_items {
        write_margin_item(out, nested, indent + 1);
    }
}
