//! Rich, readable pre-seeded R&D workshop corpus exercising every woof mechanic:
//! excerpts, lineage collapse, reasoning + case applicability,
//! targeted slot objections, author supersession, competing evaluation frames,
//! scoped task capability, adoption preserving dissent, and ephemeral chat.

use std::collections::BTreeMap;

use woof::schema::{
    AdoptionV1, Anchor, Answer, AssessmentTarget, AssessmentV1, Clause, ClauseRole,
    EvaluationFrameV1, FrameEntry, FrameRole, LineageV1, ObjectionKind, ObjectionV1, PartId,
    ReasoningV1, Schema, SourceRole, SourceUse,
};
use woof::{ActorId, RecordId};

use crate::store::{
    Command, WireChangeKind, WireKind, WireLink, WireRelation, WorkbenchError, WorkbenchStore,
    DOMAIN_SCHEMA, EXCERPT_SCHEMA, NOTE_SCHEMA, PREFERENCE_SCHEMA,
};

fn rid(s: &str) -> RecordId {
    RecordId::new(s).expect("valid seed RecordId")
}

fn part(s: &str) -> PartId {
    PartId::new(s).expect("valid seed PartId")
}

fn anchor(record: &str, p: Option<&str>) -> Anchor {
    Anchor {
        record: rid(record),
        part: p.map(part),
    }
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

pub fn populate_seed_corpus(store: &mut WorkbenchStore) -> Result<(), WorkbenchError> {
    seed_vocal_monitoring(store)?;
    seed_roster_defense(store)?;
    Ok(())
}

fn seed_vocal_monitoring(store: &mut WorkbenchStore) -> Result<(), WorkbenchError> {
    let art = "artifact:vocal-monitoring-guide";
    let body = r#"## Low-Latency Vocal Monitoring Chains in Live 12

When recording vocals directly through software monitoring, singers routinely report timing drift once round-trip latency rises above roughly 9–10 ms. Hardware direct monitoring avoids converter lag altogether, but leaves the performer hearing a dry signal with no compression or ambience.

### Measured Baseline (Session 9)

In a controlled 48 kHz / 64-sample buffer loopback test on a Thunderbolt interface with the low-latency vocal strip engaged, measured round-trip latency came in at **7.0 ms**. Under those settings, vocalists could track comfortably while hearing gentle compression and a short plate send.

### Common Pitfalls

Three conditions frequently break this result in real rooms:
1. Third-party dynamic EQs or limiters silently introduce **lookahead latency**, pushing round-trip delay past 18 ms even when the hardware buffer stays at 64 samples.
2. USB class-compliant drivers on older laptops add hidden safety buffers that double the nominal figure reported by the DAW.
3. Mixing engineers often prefer richer transformer saturation chains during playback, which behave differently from what a vocalist needs in headphones while tracking.

### Working Recommendation

Use the minimal low-latency strip during vocal takes whenever the interface driver is verified and lookahead modules remain bypassed; switch to texture-oriented processing only during mix review."#;

    store.apply(
        Command::AddArtifact {
            actor: "actor:nadia".into(),
            id: art.into(),
            subject: "subject:vocal-monitoring".into(),
            title: "Low-Latency Vocal Monitoring Chains in Live 12".into(),
            revision: "draft-2026-11-20".into(),
            media_type: "text/markdown".into(),
            location: Some("local://field-notes/vocal-monitoring.md".into()),
            body_markdown: body.into(),
            source_note: Some("Synthetic R&D workshop note adapted from ADR 0009 Fixture B".into()),
        },
        true,
    )?;

    // Pinned excerpts on the primary artifact
    let ex_latency = "excerpt:vm-7ms";
    store.apply(
        Command::Contribute {
            actor: "actor:nadia".into(),
            id: ex_latency.into(),
            subject: art.into(),
            kind: WireKind::Observation,
            schema: EXCERPT_SCHEMA.into(),
            context_id: "ctx:session-9-loopback".into(),
            conditions: map(&[
                ("sample_rate", "48kHz"),
                ("buffer_samples", "64"),
                ("interface", "thunderbolt-v2"),
            ]),
            payload: map(&[
                (
                    "quote",
                    "measured round-trip latency came in at 7.0 ms. Under those settings, vocalists could track comfortably",
                ),
                ("section", "Measured Baseline (Session 9)"),
            ]),
            rationale: "Core empirical anchor for the 7.0 ms loopback claim.".into(),
            links: vec![WireLink {
                relation: WireRelation::Cites,
                target: art.into(),
            }],
            discussion: None,
        },
        true,
    )?;

    let ex_lookahead = "excerpt:vm-lookahead";
    store.apply(
        Command::Contribute {
            actor: "actor:samira".into(),
            id: ex_lookahead.into(),
            subject: art.into(),
            kind: WireKind::Observation,
            schema: EXCERPT_SCHEMA.into(),
            context_id: "ctx:session-9-loopback".into(),
            conditions: map(&[("section", "Common Pitfalls")]),
            payload: map(&[
                (
                    "quote",
                    "Third-party dynamic EQs or limiters silently introduce lookahead latency, pushing round-trip delay past 18 ms",
                ),
                ("section", "Common Pitfalls"),
            ]),
            rationale: "Key potential blocker when plugins are swapped in live sessions.".into(),
            links: vec![WireLink {
                relation: WireRelation::Cites,
                target: art.into(),
            }],
            discussion: None,
        },
        true,
    )?;

    // Underlying empirical observation + prerequisite + blocker + conclusion + method + cases
    let obs_latency = "obs:loopback-7ms";
    store.apply(
        Command::Contribute {
            actor: "actor:nadia".into(),
            id: obs_latency.into(),
            subject: ex_latency.into(),
            kind: WireKind::Observation,
            schema: DOMAIN_SCHEMA.into(),
            context_id: "ctx:session-9-loopback".into(),
            conditions: map(&[
                ("sample_rate", "48kHz"),
                ("buffer_samples", "64"),
                ("interface", "thunderbolt-v2"),
            ]),
            payload: map(&[
                ("title", "Session 9 Loopback Measurement: 7.0 ms"),
                ("measured_ms", "7.0"),
            ]),
            rationale: "Direct acoustic/electrical loopback capture on Session 9 measured 7.0 ms round-trip with stock low-latency compressor and short plate send.".into(),
            links: vec![WireLink {
                relation: WireRelation::Cites,
                target: ex_latency.into(),
            }],
            discussion: None,
        },
        true,
    )?;

    // Three secondary posts/summaries that all trace back to obs:loopback-7ms (lineage collapse)
    for (post_id, author, title, rationale) in [
        (
            "note:forum-repost-1",
            "actor:tariq",
            "Studio Wiki Summary: \"7 ms is standard in Live 12\"",
            "Wiki article cites 7.0 ms vocal tracking latency as a proven baseline for Live 12.",
        ),
        (
            "note:newsletter-digest-2",
            "actor:samira",
            "Producer Newsletter Blurp on Software Monitoring",
            "Weekly tips email repeats that Live 12 vocal strips sit around 7 ms round-trip.",
        ),
        (
            "note:youtube-breakdown-3",
            "actor:nadia",
            "Quick Gear Walkthrough Mentioning 7 ms",
            "Video description links the studio wiki summary as evidence that hardware monitoring is unnecessary.",
        ),
    ] {
        store.apply(
            Command::Contribute {
                actor: author.into(),
                id: post_id.into(),
                subject: art.into(),
                kind: WireKind::Interpretation,
                schema: NOTE_SCHEMA.into(),
                context_id: "ctx:secondary-discussion".into(),
                conditions: map(&[("channel", "secondary-writeup")]),
                payload: map(&[("title", title)]),
                rationale: rationale.into(),
                links: vec![WireLink {
                    relation: WireRelation::Cites,
                    target: art.into(),
                }],
                discussion: None,
            },
            true,
        )?;
    }

    // Lineage claims collapsing all 3 secondary posts back to the SINGLE Session 9 measurement
    store.apply_schema_contribution(
        "actor:samira".into(),
        "lineage:wiki-from-s9".into(),
        art.into(),
        "ctx:provenance-audit".into(),
        map(&[("audit", "source-trace")]),
        "The Studio Wiki page paraphrases Nadia's Session 9 loopback note rather than running a fresh test.".into(),
        None,
        Schema::Lineage(LineageV1 {
            output: rid("note:forum-repost-1"),
            inputs: vec![SourceUse {
                id: part("primary"),
                source: rid(obs_latency),
                role: SourceRole::ReportedFrom,
            }],
            method: None,
        }),
        true,
    )?;

    store.apply_schema_contribution(
        "actor:samira".into(),
        "lineage:newsletter-from-wiki".into(),
        art.into(),
        "ctx:provenance-audit".into(),
        map(&[("audit", "source-trace")]),
        "The newsletter summary quotes the Studio Wiki entry verbatim—still the same Session 9 run.".into(),
        None,
        Schema::Lineage(LineageV1 {
            output: rid("note:newsletter-digest-2"),
            inputs: vec![SourceUse {
                id: part("wiki"),
                source: rid("note:forum-repost-1"),
                role: SourceRole::ReportedFrom,
            }],
            method: None,
        }),
        true,
    )?;

    store.apply_schema_contribution(
        "actor:nadia".into(),
        "lineage:video-from-wiki".into(),
        art.into(),
        "ctx:provenance-audit".into(),
        map(&[("audit", "source-trace")]),
        "The walkthrough video cited the wiki table without running its own loopback sweep.".into(),
        None,
        Schema::Lineage(LineageV1 {
            output: rid("note:youtube-breakdown-3"),
            inputs: vec![SourceUse {
                id: part("wiki"),
                source: rid("note:forum-repost-1"),
                role: SourceRole::TransformedFrom,
            }],
            method: None,
        }),
        true,
    )?;

    // Helper domain records for reasoning & frames
    for (id, actor, kind, title, rationale, role_tag) in [
        (
            "claim:driver-verified",
            "actor:nadia",
            WireKind::Interpretation,
            "Verified Low-Overhead Interface Driver",
            "The audio interface driver reports accurate buffer sizes without hidden USB safety padding.",
            "helper",
        ),
        (
            "claim:lookahead-active",
            "actor:samira",
            WireKind::Interpretation,
            "Hidden Plugin Lookahead Enabled",
            "A third-party dynamic EQ or limiter in the vocal chain has lookahead enabled, adding >10 ms.",
            "helper",
        ),
        (
            "claim:use-lowlatency-strip",
            "actor:nadia",
            WireKind::Recommendation,
            "Use the Stock Low-Latency Strip While Tracking",
            "For live vocal takes, monitor through the minimal stock strip instead of heavy mix plugins.",
            "helper",
        ),
        (
            "claim:use-hardware-direct",
            "actor:tariq",
            WireKind::Recommendation,
            "Keep Hardware Direct Monitoring + Dry Cue",
            "Alternative: stay on zero-latency hardware direct monitoring and add DAW reverb only on a parallel cue.",
            "helper",
        ),
        (
            "method:loopback-v2",
            "actor:nadia",
            WireKind::Interpretation,
            "Cable Loopback Impulse Method v2",
            "Measure sample offset between output click and recorded input impulse with software monitoring armed.",
            "helper",
        ),
        (
            "community:audio-workshop",
            "actor:nadia",
            WireKind::Interpretation,
            "Recording & Signal Workshop",
            "Shared circle of engineers testing live recording chains.",
            "helper",
        ),
        (
            "def:goal-responsiveness",
            "actor:nadia",
            WireKind::Preference,
            "Performer Timing Feel",
            "Prioritize tight headphone timing (<9 ms) so singers stay locked to the groove.",
            "helper",
        ),
        (
            "def:crit-roundtrip-ms",
            "actor:nadia",
            WireKind::Interpretation,
            "Measured Round-Trip Milliseconds",
            "Objective loopback latency threshold under 9.0 ms.",
            "helper",
        ),
        (
            "def:goal-vocal-texture",
            "actor:tariq",
            WireKind::Preference,
            "Warm Harmonic Saturation",
            "Prioritize rich transformer color and dynamic sheen for final playback feel.",
            "helper",
        ),
        (
            "def:crit-perceived-tone",
            "actor:tariq",
            WireKind::Interpretation,
            "Perceived Vocal Texture in Mix",
            "Blind listening preference for harmonic fullness in context of full arrangement.",
            "helper",
        ),
        (
            "case:studio-a-tonight",
            "actor:nadia",
            WireKind::Observation,
            "Studio A — Tonight's Vocal Session",
            "Thunderbolt interface on macOS with stock Live 12 compressor plus one unfamiliar 3rd-party de-esser.",
            "helper",
        ),
        (
            "case:laptop-usb-rig",
            "actor:samira",
            WireKind::Observation,
            "Portable USB Class-Compliant Laptop Rig",
            "Field recording setup using a generic USB bus-powered interface with 3 ms hidden safety buffer.",
            "helper",
        ),
        (
            "process:session-owner-call",
            "actor:nadia",
            WireKind::Interpretation,
            "Session Lead Provisional Setup Choice",
            "Engineer running tonight's session chooses a monitoring setup while noting unresolved risks.",
            "helper",
        ),
        (
            "review:singer-drift-check",
            "actor:samira",
            WireKind::Interpretation,
            "Re-measure if Singer Reports Sluggishness or De-esser Adds >3 ms",
            "Run a 30-second loopback check before take 2 if latency feels soft or plugin delay compensation spikes.",
            "helper",
        ),
        (
            "task:loopback-calibration",
            "actor:nadia",
            WireKind::Interpretation,
            "Running Repeatable Loopback Latency Calibration",
            "Setting up acoustic/electrical loopback tests without double-counting DAW delay compensation.",
            "helper",
        ),
    ] {
        store.apply(
            Command::Contribute {
                actor: actor.into(),
                id: id.into(),
                subject: art.into(),
                kind,
                schema: DOMAIN_SCHEMA.into(),
                context_id: "ctx:vocal-workshop".into(),
                conditions: map(&[("domain", "audio-tracking")]),
                payload: map(&[("title", title), ("role", role_tag)]),
                rationale: rationale.into(),
                links: vec![WireLink {
                    relation: WireRelation::Cites,
                    target: art.into(),
                }],
                discussion: None,
            },
            true,
        )?;
    }

    // Two competing Evaluation Frames around the SAME 7 ms measurement!
    let frame_tracking = "frame:tracking-v1";
    store.apply_schema_contribution(
        "actor:nadia".into(),
        frame_tracking.into(),
        art.into(),
        "ctx:vocal-workshop".into(),
        map(&[("lens", "tracking")]),
        "During live vocal recording, performer timing responsiveness outweighs tonal polish."
            .into(),
        None,
        Schema::Frame(EvaluationFrameV1 {
            community: rid("community:audio-workshop"),
            entries: vec![
                FrameEntry {
                    id: part("criterion"),
                    role: FrameRole::Criterion,
                    definition: rid("def:crit-roundtrip-ms"),
                },
                FrameEntry {
                    id: part("objective"),
                    role: FrameRole::Objective,
                    definition: rid("def:goal-responsiveness"),
                },
            ],
        }),
        true,
    )?;

    let frame_mix = "frame:mix-review-v1";
    store.apply_schema_contribution(
        "actor:tariq".into(),
        frame_mix.into(),
        art.into(),
        "ctx:vocal-workshop".into(),
        map(&[("lens", "mix-review")]),
        "During mix review and playback, harmonic texture matters more than sub-9 ms round-trip speed.".into(),
        None,
        Schema::Frame(EvaluationFrameV1 {
            community: rid("community:audio-workshop"),
            entries: vec![
                FrameEntry {
                    id: part("criterion"),
                    role: FrameRole::Criterion,
                    definition: rid("def:crit-perceived-tone"),
                },
                FrameEntry {
                    id: part("objective"),
                    role: FrameRole::Objective,
                    definition: rid("def:goal-vocal-texture"),
                },
            ],
        }),
        true,
    )?;

    // Explicit ReasoningV1 (premise / prerequisite / defeater)
    let reasoning_id = "reasoning:monitoring-rule-v1";
    store.apply_schema_contribution(
        "actor:nadia".into(),
        reasoning_id.into(),
        art.into(),
        "ctx:session-9-loopback".into(),
        map(&[("sample_rate", "48kHz"), ("buffer_samples", "64")]),
        "Recommend the stock low-latency strip for tracking when the driver is verified and no plugin lookahead is active.".into(),
        None,
        Schema::Reasoning(ReasoningV1 {
            conclusion: anchor("claim:use-lowlatency-strip", None),
            method: rid("method:loopback-v2"),
            frame: Some(rid(frame_tracking)),
            clauses: vec![
                Clause {
                    id: part("driver"),
                    role: ClauseRole::Prerequisite,
                    claim: anchor("claim:driver-verified", None),
                },
                Clause {
                    id: part("lookahead"),
                    role: ClauseRole::Defeater,
                    claim: anchor("claim:lookahead-active", None),
                },
                Clause {
                    id: part("measurement"),
                    role: ClauseRole::Premise,
                    claim: anchor(obs_latency, None),
                },
            ],
        }),
        true,
    )?;

    // Case-scoped Application assessments:
    // Studio A: driver HOLDS, lookahead is UNDETERMINED (unknown ≠ absent!)
    store.apply_schema_contribution(
        "actor:nadia".into(),
        "assess:studio-a-driver".into(),
        art.into(),
        "ctx:studio-a-check".into(),
        map(&[("case", "studio-a-tonight")]),
        "Studio A Thunderbolt driver was verified against loopback clock this morning.".into(),
        None,
        Schema::Assessment(AssessmentV1 {
            question: woof::SchemaId::new(woof::schema::CONDITION_HOLDS)?,
            target: AssessmentTarget::Application {
                reasoning: rid(reasoning_id),
                case: rid("case:studio-a-tonight"),
                clause: Some(part("driver")),
            },
            answer: Answer::Affirmed,
            method: rid("method:loopback-v2"),
            frame: Some(rid(frame_tracking)),
            basis: vec![rid(obs_latency)],
        }),
        true,
    )?;

    store.apply_schema_contribution(
        "actor:samira".into(),
        "assess:studio-a-lookahead".into(),
        art.into(),
        "ctx:studio-a-check".into(),
        map(&[("case", "studio-a-tonight")]),
        "We haven't checked whether the 3rd-party de-esser in tonight's template runs internal lookahead; leaving this explicitly unverified.".into(),
        None,
        Schema::Assessment(AssessmentV1 {
            question: woof::SchemaId::new(woof::schema::CONDITION_HOLDS)?,
            target: AssessmentTarget::Application {
                reasoning: rid(reasoning_id),
                case: rid("case:studio-a-tonight"),
                clause: Some(part("lookahead")),
            },
            answer: Answer::Undetermined,
            method: rid("method:loopback-v2"),
            frame: Some(rid(frame_tracking)),
            basis: vec![rid(ex_lookahead)],
        }),
        true,
    )?;

    // Portable USB Laptop Rig: driver prerequisite DENIED (does not rewrite the general rule!)
    store.apply_schema_contribution(
        "actor:samira".into(),
        "assess:usb-rig-driver".into(),
        art.into(),
        "ctx:usb-field-rig".into(),
        map(&[("case", "laptop-usb-rig"), ("usb_safety_buffer_ms", "3.0")]),
        "The generic USB interface adds a hidden 3 ms safety buffer, so the driver prerequisite does not hold on the laptop rig.".into(),
        None,
        Schema::Assessment(AssessmentV1 {
            question: woof::SchemaId::new(woof::schema::CONDITION_HOLDS)?,
            target: AssessmentTarget::Application {
                reasoning: rid(reasoning_id),
                case: rid("case:laptop-usb-rig"),
                clause: Some(part("driver")),
            },
            answer: Answer::Denied,
            method: rid("method:loopback-v2"),
            frame: Some(rid(frame_tracking)),
            basis: vec![],
        }),
        true,
    )?;

    // Independence assessment (Dependence): Wiki & Newsletter are NOT independent!
    store.apply_schema_contribution(
        "actor:samira".into(),
        "assess:wiki-newsletter-dep".into(),
        art.into(),
        "ctx:provenance-audit".into(),
        map(&[("audit", "independence")]),
        "Denied independence: both writeups trace back to Nadia's single Session 9 test without a second hardware run.".into(),
        None,
        Schema::Assessment(AssessmentV1 {
            question: woof::SchemaId::new(woof::schema::INDEPENDENT_FOR)?,
            target: AssessmentTarget::Dependence {
                left: rid("note:forum-repost-1"),
                right: rid("note:newsletter-digest-2"),
                for_claim: rid("claim:use-lowlatency-strip"),
            },
            answer: Answer::Denied,
            method: rid("method:loopback-v2"),
            frame: None,
            basis: vec![rid("lineage:wiki-from-s9"), rid("lineage:newsletter-from-wiki")],
        }),
        true,
    )?;

    // Targeted Objection on exact slot `measurement` of the ReasoningV1!
    store.apply_schema_contribution(
        "actor:samira".into(),
        "objection:loopback-adc-stage".into(),
        art.into(),
        "ctx:session-9-audit".into(),
        map(&[("focus", "measurement-method")]),
        "Session 9 measured the DAW return bus but didn't verify whether the headphone cue amplifier adds an extra DSP conversion stage.".into(),
        None,
        Schema::Objection(ObjectionV1 {
            target: anchor(reasoning_id, Some("measurement")),
            issue: ObjectionKind::PremiseNotEstablished,
            counter: None,
            basis: vec![rid(obs_latency)],
        }),
        true,
    )?;

    // Different Goal / Taste (Preference under Mix Frame — NOT an objection to the 7 ms fact!)
    store.apply(
        Command::Contribute {
            actor: "actor:tariq".into(),
            id: "pref:tariq-mix-texture".into(),
            subject: ex_latency.into(),
            kind: WireKind::Preference,
            schema: PREFERENCE_SCHEMA.into(),
            context_id: "ctx:mix-playback".into(),
            conditions: map(&[("active_frame", frame_mix)]),
            payload: map(&[
                ("title", "Prefer Transformer Saturation for Playback"),
                ("goal", "Vocal tone & mix sheen"),
                ("frame", frame_mix),
            ]),
            rationale: "I don't dispute the 7.0 ms tracking result at all—for mix review I still swap in the heavier saturation chain because latency doesn't matter once vocals are printed.".into(),
            links: vec![
                WireLink {
                    relation: WireRelation::EvaluatedUnder,
                    target: frame_mix.into(),
                },
                WireLink {
                    relation: WireRelation::RespondsTo,
                    target: ex_latency.into(),
                },
            ],
            discussion: None,
        },
        true,
    )?;

    // Non-destructive author revision (via Supersede)
    let note_v1 = "note:nadia-buffer-v1";
    let note_v2 = "note:nadia-buffer-v2";
    store.apply(
        Command::Contribute {
            actor: "actor:nadia".into(),
            id: note_v1.into(),
            subject: ex_lookahead.into(),
            kind: WireKind::Recommendation,
            schema: NOTE_SCHEMA.into(),
            context_id: "ctx:early-take".into(),
            conditions: map(&[("buffer_samples", "32")]),
            payload: map(&[("title", "Drop buffer to 32 samples if plugins feel laggy")]),
            rationale: "If third-party plugins add noticeable lag, drop the hardware buffer to 32 samples to compensate.".into(),
            links: vec![WireLink {
                relation: WireRelation::Cites,
                target: ex_lookahead.into(),
            }],
            discussion: None,
        },
        true,
    )?;

    store.apply(
        Command::Contribute {
            actor: "actor:nadia".into(),
            id: note_v2.into(),
            subject: ex_lookahead.into(),
            kind: WireKind::Recommendation,
            schema: NOTE_SCHEMA.into(),
            context_id: "ctx:revised-take".into(),
            conditions: map(&[("buffer_samples", "64"), ("revised_from", note_v1)]),
            payload: map(&[("title", "Bypass lookahead plugins instead of shrinking buffer to 32")]),
            rationale: "Updating my earlier take: shrinking the buffer from 64 to 32 saves barely 1.3 ms while causing dropouts, whereas bypassing a single lookahead limiter recovers 12+ ms immediately.".into(),
            links: vec![WireLink {
                relation: WireRelation::Cites,
                target: ex_lookahead.into(),
            }],
            discussion: None,
        },
        true,
    )?;

    store.apply(
        Command::Change {
            actor: "actor:nadia".into(),
            id: "change:nadia-buffer-revision".into(),
            target: note_v1.into(),
            change: WireChangeKind::Supersede {
                replacement: note_v2.into(),
            },
            reason: "Shrinking buffer size cannot offset fixed plugin lookahead latency; bypassing lookahead is the real lever.".into(),
        },
        true,
    )?;

    // Scoped task capability assessment (separate from taste or global clout)
    store.apply_schema_contribution(
        "actor:tariq".into(),
        "assess:nadia-loopback-cap".into(),
        art.into(),
        "ctx:peer-calibration".into(),
        map(&[("scope", "loopback-calibration")]),
        "Nadia's loopback calibration script reproduced within 0.1 ms across two independent interfaces; separate from any mix taste differences.".into(),
        None,
        Schema::Assessment(AssessmentV1 {
            question: woof::SchemaId::new(woof::schema::CAPABLE_UNDER)?,
            target: AssessmentTarget::Capability {
                actor: ActorId::new("actor:nadia")?,
                task: rid("task:loopback-calibration"),
            },
            answer: Answer::Affirmed,
            method: rid("method:loopback-v2"),
            frame: None,
            basis: vec![rid(obs_latency)],
        }),
        true,
    )?;

    // Dissenting prediction preserved alongside provisional Adoption
    let pred_dissent = "pred:deesser-artifact-risk";
    store.apply(
        Command::Contribute {
            actor: "actor:samira".into(),
            id: pred_dissent.into(),
            subject: art.into(),
            kind: WireKind::Prediction,
            schema: DOMAIN_SCHEMA.into(),
            context_id: "ctx:studio-a-check".into(),
            conditions: map(&[("case", "studio-a-tonight")]),
            payload: map(&[("title", "Dissent: Unchecked De-esser May Add Audible Slapback")]),
            rationale: "If tonight's template keeps the 3rd-party de-esser active without confirming zero lookahead, the vocalist will notice headphone slapback within the first two takes.".into(),
            links: vec![WireLink {
                relation: WireRelation::Challenges,
                target: "claim:use-lowlatency-strip".into(),
            }],
            discussion: None,
        },
        true,
    )?;

    store.apply_schema_contribution(
        "actor:nadia".into(),
        "adoption:studio-a-tonight".into(),
        art.into(),
        "ctx:studio-a-check".into(),
        map(&[("case", "studio-a-tonight")]),
        "Provisional call for tonight's session: start with the stock low-latency strip under the Tracking lens, keep Samira's de-esser warning on the sheet, and verify before take 2 if anything feels soft.".into(),
        None,
        Schema::Adoption(AdoptionV1 {
            selected: rid("claim:use-lowlatency-strip"),
            process: rid("process:session-owner-call"),
            frame: Some(rid(frame_tracking)),
            considered: vec![rid("claim:use-hardware-direct")],
            dissent: vec![rid(pred_dissent)],
            review_when: vec![rid("review:singer-drift-check")],
        }),
        true,
    )?;

    // Ephemeral Conversation room (two-speed identity: casual, disposable, promotable!)
    let conv_id = "room:vocal-monitoring-guide";
    store.apply(
        Command::AppendMessage {
            actor: "actor:tariq".into(),
            conversation_id: conv_id.into(),
            id: "msg:vm-001".into(),
            body: "Quick question before tonight—did anyone actually check the headphone amp's A/D stage, or is it purely analog pass-through?".into(),
            reply_to: None,
        },
        true,
    )?;
    store.apply(
        Command::AppendMessage {
            actor: "actor:nadia".into(),
            conversation_id: conv_id.into(),
            id: "msg:vm-002".into(),
            body: "Good catch, the main cue bus is analog out, only the Talkback box has DSP. Worth verifying with a mic-to-earphone tap test next week.".into(),
            reply_to: Some("msg:vm-001".into()),
        },
        true,
    )?;
    store.apply(
        Command::AppendMessage {
            actor: "actor:samira".into(),
            conversation_id: conv_id.into(),
            id: "msg:vm-003".into(),
            body: "If we confirm the main cue bus is purely analog, I'll withdraw or update my ADC-stage objection! Feel free to promote that once tested.".into(),
            reply_to: Some("msg:vm-002".into()),
        },
        true,
    )?;

    Ok(())
}

fn seed_roster_defense(store: &mut WorkbenchStore) -> Result<(), WorkbenchError> {
    let art = "artifact:roster-defense-brief";
    let body = r#"## Character Revision B — Defensive Recovery Window Analysis

In Tournament Trial 17 (100 recorded matches under engine build 0.9.4), Defensive Revision B posted a **70% win rate** against aggressive rushdown scripts. The proposed explanation is that Revision B's counter-jab reliably punishes recovery windows of at least 9 frames.

### Scope & Caveats

Trial 17 drew heavily from Opponent Archetype X, whose heavy launcher leaves an 11-frame recovery gap. Faster poke archetypes (such as Opponent Y) cancel safely into guard before frame 7, and high-jitter network input delay can neutralize the timing window altogether.

### Proposal Under Review

Adopt Revision B as the default defensive sparring partner for the next balance cycle, while logging regression predictions on input-delay edge cases."#;

    store.apply(
        Command::AddArtifact {
            actor: "actor:nadia".into(),
            id: art.into(),
            subject: "subject:roster-defense".into(),
            title: "Character Revision B — Defensive Recovery Window Analysis".into(),
            revision: "trial-17-brief-v1".into(),
            media_type: "text/markdown".into(),
            location: Some("local://automugen/revision-b-brief.md".into()),
            body_markdown: body.into(),
            source_note: Some("Synthetic R&D workshop note adapted from ADR 0009 Fixture A".into()),
        },
        true,
    )?;

    let ex_trial = "excerpt:rd-trial17";
    store.apply(
        Command::Contribute {
            actor: "actor:nadia".into(),
            id: ex_trial.into(),
            subject: art.into(),
            kind: WireKind::Observation,
            schema: EXCERPT_SCHEMA.into(),
            context_id: "ctx:trial-17".into(),
            conditions: map(&[("engine_build", "0.9.4"), ("matches", "100")]),
            payload: map(&[
                (
                    "quote",
                    "Defensive Revision B posted a 70% win rate against aggressive rushdown scripts",
                ),
                ("section", "Overview"),
            ]),
            rationale: "Primary trial summary figure.".into(),
            links: vec![WireLink {
                relation: WireRelation::Cites,
                target: art.into(),
            }],
            discussion: None,
        },
        true,
    )?;

    for (id, actor, kind, title, rationale, role_tag) in [
        (
            "obs:trial-17-raw",
            "actor:nadia",
            WireKind::Observation,
            "Trial 17 Raw Match Log (70/100 wins)",
            "Synthetic match log: Revision B won 70 of 100 bouts under build 0.9.4 against Archetype X scripts.",
            "observation",
        ),
        (
            "claim:rd-opening",
            "actor:nadia",
            WireKind::Interpretation,
            "Opponent Leaves >=9-Frame Recovery Window",
            "Target opponent must expose at least a 9-frame recovery window for the counter-jab punish to connect.",
            "helper",
        ),
        (
            "claim:rd-delay",
            "actor:samira",
            WireKind::Interpretation,
            "Input Delay Exceeds Timing Margin",
            "Active input jitter of 3+ frames defeats the 9-frame punish timing.",
            "helper",
        ),
        (
            "claim:rd-recommend-b",
            "actor:nadia",
            WireKind::Recommendation,
            "Promote Revision B Across Intended Roster",
            "Use Revision B as default defensive partner wherever timing conditions hold.",
            "helper",
        ),
        (
            "method:frame-analysis-v1",
            "actor:nadia",
            WireKind::Interpretation,
            "Frame-Data Window Audit v1",
            "Verify hitbox/recovery overlap on recorded input traces.",
            "helper",
        ),
        (
            "case:opponent-x",
            "actor:nadia",
            WireKind::Observation,
            "Opponent Archetype X (Heavy Launcher)",
            "Leaves an 11-frame recovery gap after launcher whiff.",
            "helper",
        ),
        (
            "case:opponent-y",
            "actor:samira",
            WireKind::Observation,
            "Opponent Archetype Y (Safe Poke Cancel)",
            "Cancels safely into block by frame 6.",
            "helper",
        ),
    ] {
        store.apply(
            Command::Contribute {
                actor: actor.into(),
                id: id.into(),
                subject: art.into(),
                kind,
                schema: DOMAIN_SCHEMA.into(),
                context_id: "ctx:trial-17".into(),
                conditions: map(&[("engine_build", "0.9.4")]),
                payload: map(&[("title", title), ("role", role_tag)]),
                rationale: rationale.into(),
                links: vec![WireLink {
                    relation: WireRelation::Cites,
                    target: art.into(),
                }],
                discussion: None,
            },
            true,
        )?;
    }

    let r_id = "reasoning:rd-defense-b-v1";
    store.apply_schema_contribution(
        "actor:nadia".into(),
        r_id.into(),
        art.into(),
        "ctx:trial-17".into(),
        map(&[("engine_build", "0.9.4")]),
        "Revision B's 70% win rate supports roster promotion when opponents leave a 9-frame opening and input delay does not disrupt timing.".into(),
        None,
        Schema::Reasoning(ReasoningV1 {
            conclusion: anchor("claim:rd-recommend-b", None),
            method: rid("method:frame-analysis-v1"),
            frame: None,
            clauses: vec![
                Clause {
                    id: part("delay"),
                    role: ClauseRole::Defeater,
                    claim: anchor("claim:rd-delay", None),
                },
                Clause {
                    id: part("opening"),
                    role: ClauseRole::Prerequisite,
                    claim: anchor("claim:rd-opening", None),
                },
                Clause {
                    id: part("trial"),
                    role: ClauseRole::Premise,
                    claim: anchor("obs:trial-17-raw", None),
                },
            ],
        }),
        true,
    )?;

    // Opponent X: opening holds; Opponent Y: opening denied
    store.apply_schema_contribution(
        "actor:nadia".into(),
        "assess:rd-x-opening".into(),
        art.into(),
        "ctx:trial-17".into(),
        map(&[("opponent", "archetype-x")]),
        "Archetype X consistently leaves an 11-frame recovery gap after whiffed launcher.".into(),
        None,
        Schema::Assessment(AssessmentV1 {
            question: woof::SchemaId::new(woof::schema::CONDITION_HOLDS)?,
            target: AssessmentTarget::Application {
                reasoning: rid(r_id),
                case: rid("case:opponent-x"),
                clause: Some(part("opening")),
            },
            answer: Answer::Affirmed,
            method: rid("method:frame-analysis-v1"),
            frame: None,
            basis: vec![rid("obs:trial-17-raw")],
        }),
        true,
    )?;

    store.apply_schema_contribution(
        "actor:samira".into(),
        "assess:rd-y-opening".into(),
        art.into(),
        "ctx:trial-17".into(),
        map(&[("opponent", "archetype-y")]),
        "Archetype Y cancels to block by frame 6, so the 9-frame prerequisite does not hold for Y (without invalidating the mechanism for X).".into(),
        None,
        Schema::Assessment(AssessmentV1 {
            question: woof::SchemaId::new(woof::schema::CONDITION_HOLDS)?,
            target: AssessmentTarget::Application {
                reasoning: rid(r_id),
                case: rid("case:opponent-y"),
                clause: Some(part("opening")),
            },
            answer: Answer::Denied,
            method: rid("method:frame-analysis-v1"),
            frame: None,
            basis: vec![],
        }),
        true,
    )?;

    // Targeted objection on slot `trial`
    store.apply_schema_contribution(
        "actor:samira".into(),
        "objection:rd-sample-bias".into(),
        art.into(),
        "ctx:trial-17".into(),
        map(&[("focus", "generalization")]),
        "Trial 17's 70/100 observation is solid, but generalizing from an Archetype-X-heavy bracket to the entire roster is an unsupported leap.".into(),
        None,
        Schema::Objection(ObjectionV1 {
            target: anchor(r_id, Some("trial")),
            issue: ObjectionKind::InferenceUnsupported,
            counter: None,
            basis: vec![rid("obs:trial-17-raw")],
        }),
        true,
    )?;

    store.apply(
        Command::AppendMessage {
            actor: "actor:samira".into(),
            conversation_id: "room:roster-defense-brief".into(),
            id: "msg:rd-001".into(),
            body: "Should we run a 50-match follow-up purely against Archetype Y before updating the default roster?".into(),
            reply_to: None,
        },
        true,
    )?;

    Ok(())
}
