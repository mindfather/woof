//! Sample documents, evidence, case checks, revisions, decisions, and chat.

use std::collections::BTreeMap;

use woof::schema::{
  AdoptionV1, Anchor, Answer, AssessmentTarget, AssessmentV1, Clause,
  ClauseRole, EvaluationFrameV1, FrameEntry, FrameRole, LineageV1,
  ObjectionKind, ObjectionV1, PartId, ReasoningV1, Schema, SourceRole,
  SourceUse, CAPABLE_UNDER, CONDITION_HOLDS, INDEPENDENT_FOR,
};
use woof::{ActorId, RecordId, SchemaId};

use crate::store::{
  Command, WireChangeKind, WireKind, WireLink, WireRelation, WorkbenchError,
  WorkbenchStore, DOMAIN_SCHEMA, EXCERPT_SCHEMA, NOTE_SCHEMA,
  PREFERENCE_SCHEMA,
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

pub fn populate_seed_corpus(
  store: &mut WorkbenchStore,
) -> Result<(), WorkbenchError> {
  seed_vocal_monitoring(store)?;
  seed_roster_defense(store)?;
  Ok(())
}

fn seed_vocal_monitoring(
  store: &mut WorkbenchStore,
) -> Result<(), WorkbenchError> {
  let art = "artifact:vocal-monitoring-guide";
  let body = "\
When recording vocals directly through software monitoring, singers routinely \
report timing drift once round-trip latency rises above roughly 9–10 ms. \
Hardware direct monitoring avoids converter lag altogether, but leaves the \
performer hearing a dry signal with no compression or ambience.\n\n\
### Measured Baseline (Session 9)\n\n\
In a controlled 48 kHz / 64-sample buffer loopback test on a Thunderbolt \
interface with the low-latency vocal strip engaged, measured round-trip \
latency came in at **7.0 ms**. Under those settings, vocalists could track \
comfortably while hearing gentle compression and a short plate send.\n\n\
### Common Pitfalls\n\n\
Three conditions frequently break this result in real rooms:\n\
1. Third-party dynamic EQs or limiters silently introduce **lookahead \
latency**, pushing round-trip delay past 18 ms even when the hardware \
buffer stays at 64 samples.\n\
2. USB class-compliant drivers on older laptops add hidden safety buffers \
that double the nominal figure reported by the DAW.\n\
3. Mixing engineers often prefer richer transformer saturation chains \
during playback, which behave differently from what a vocalist needs \
in headphones while tracking.\n\n\
### Working Recommendation\n\n\
Use the minimal low-latency strip during vocal takes whenever the \
interface driver is verified and lookahead modules remain bypassed; \
switch to texture-oriented processing only during mix review.";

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
      source_note: Some("Sample workshop note (synthetic measurements)".into()),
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
      payload: map(&[(
        "quote",
        "measured round-trip latency came in at 7.0 ms. Under \
                     those settings, vocalists could track comfortably",
      )]),
      rationale: "Source for the 7.0 ms loopback claim.".into(),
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
      conditions: BTreeMap::new(),
      payload: map(&[(
        "quote",
        "Third-party dynamic EQs or limiters silently introduce \
                     lookahead latency, pushing round-trip delay past 18 ms",
      )]),
      rationale: "A blocker when swapping plugins in live rooms.".into(),
      links: vec![WireLink {
        relation: WireRelation::Cites,
        target: art.into(),
      }],
      discussion: None,
    },
    true,
  )?;

  // The underlying measurement supports the monitoring rule below.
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
      rationale: "Session 9 measured 7.0 ms round-trip with the stock \
                        low-latency compressor and short plate send."
        .into(),
      links: vec![WireLink {
        relation: WireRelation::Cites,
        target: ex_latency.into(),
      }],
      discussion: None,
    },
    true,
  )?;

  // Three reports repeat the same observation.
  for (post_id, author, title, rationale) in [
    (
      "note:forum-repost-1",
      "actor:tariq",
      "Studio Wiki Summary: \"7 ms is standard in Live 12\"",
      "The wiki cites 7.0 ms as a proven vocal tracking \
             baseline for Live 12.",
    ),
    (
      "note:newsletter-digest-2",
      "actor:samira",
      "Producer Newsletter Blurb on Software Monitoring",
      "The newsletter repeats that Live 12 vocal strips \
             sit around 7 ms round-trip.",
    ),
    (
      "note:youtube-breakdown-3",
      "actor:nadia",
      "Quick Gear Walkthrough Mentioning 7 ms",
      "The video cites the wiki to argue that hardware \
             monitoring is unnecessary.",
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

  // Trace the reports back to the Session 9 measurement.
  store.apply_schema_contribution(
    "actor:samira".into(),
    "lineage:wiki-from-s9".into(),
    art.into(),
    "ctx:provenance-audit".into(),
    map(&[("audit", "source-trace")]),
    "The wiki paraphrases Nadia's Session 9 loopback note rather \
         than running a fresh test."
      .into(),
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
    "The newsletter quotes the wiki verbatim, repeating the same \
         Session 9 run."
      .into(),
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
    "The video cited the wiki table without running a loopback \
         sweep of its own."
      .into(),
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

  // Claims, definitions, and cases used by the rule and goals.
  for (id, actor, kind, title, rationale, role_tag) in [
    (
      "claim:driver-verified",
      "actor:nadia",
      WireKind::Interpretation,
      "Verified Low-Overhead Interface Driver",
      "The driver reports accurate buffer sizes without \
             hidden USB safety padding.",
      "helper",
    ),
    (
      "claim:lookahead-active",
      "actor:samira",
      WireKind::Interpretation,
      "Hidden Plugin Lookahead Enabled",
      "A third-party dynamic EQ or limiter enables lookahead, \
             adding more than 10 ms.",
      "helper",
    ),
    (
      "claim:use-lowlatency-strip",
      "actor:nadia",
      WireKind::Recommendation,
      "Use the Stock Low-Latency Strip While Tracking",
      "For live takes, monitor through the minimal stock strip \
             instead of heavy mix plugins.",
      "helper",
    ),
    (
      "claim:use-hardware-direct",
      "actor:tariq",
      WireKind::Recommendation,
      "Keep Hardware Direct Monitoring + Dry Cue",
      "Stay on zero-latency hardware direct monitoring and add \
             DAW reverb only on a parallel cue.",
      "helper",
    ),
    (
      "method:loopback-v2",
      "actor:nadia",
      WireKind::Interpretation,
      "Cable Loopback Impulse Method v2",
      "Measure the sample offset between output click and \
             recorded input impulse with software monitoring armed.",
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
      "Keep headphone delay below 9 ms to help singers stay in time.",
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
      "Prioritize transformer warmth and harmonics in playback.",
      "helper",
    ),
    (
      "def:crit-perceived-tone",
      "actor:tariq",
      WireKind::Interpretation,
      "Perceived Vocal Texture in Mix",
      "Blind listening preference for harmonic fullness in the mix.",
      "helper",
    ),
    (
      "case:studio-a-tonight",
      "actor:nadia",
      WireKind::Observation,
      "Studio A — Tonight's Vocal Session",
      "Thunderbolt interface on macOS, with the stock Live 12 \
             compressor and an unfamiliar third-party de-esser.",
      "case",
    ),
    (
      "case:laptop-usb-rig",
      "actor:samira",
      WireKind::Observation,
      "Portable USB Class-Compliant Laptop Rig",
      "Field setup using a bus-powered USB interface \
             with a hidden 3 ms safety buffer.",
      "case",
    ),
    (
      "process:session-owner-call",
      "actor:nadia",
      WireKind::Interpretation,
      "Session Lead Provisional Setup Choice",
      "The session lead chooses a monitoring setup and notes \
             unresolved risks.",
      "helper",
    ),
    (
      "review:singer-drift-check",
      "actor:samira",
      WireKind::Interpretation,
      "Re-measure if Singer Reports Sluggishness or De-esser Adds >3 ms",
      "Run a 30-second loopback check before take 2 if latency \
             feels high or plugin delay compensation spikes.",
      "helper",
    ),
    (
      "task:loopback-calibration",
      "actor:nadia",
      WireKind::Interpretation,
      "Running Repeatable Loopback Latency Calibration",
      "Run loopback tests without counting DAW delay \
             compensation twice.",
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

  // Tracking and mix review use different goals for the same measurement.
  let frame_tracking = "frame:tracking-v1";
  store.apply_schema_contribution(
    "actor:nadia".into(),
    frame_tracking.into(),
    art.into(),
    "ctx:vocal-workshop".into(),
    map(&[("lens", "tracking")]),
    "When tracking, performer timing outweighs tonal polish.".into(),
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
    "When mixing, harmonic texture outweighs sub-9 ms latency.".into(),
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

  // The tracking rule separates measurement, prerequisite, and blocker.
  let reasoning_id = "reasoning:monitoring-rule-v1";
  store.apply_schema_contribution(
    "actor:nadia".into(),
    reasoning_id.into(),
    art.into(),
    "ctx:session-9-loopback".into(),
    map(&[("sample_rate", "48kHz"), ("buffer_samples", "64")]),
    "Use the stock strip for tracking when the driver is verified \
         and no plugin lookahead is active."
      .into(),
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

  // Studio A's driver is verified; the plugin lookahead is still unknown.
  store.apply_schema_contribution(
    "actor:nadia".into(),
    "assess:studio-a-driver".into(),
    art.into(),
    "ctx:studio-a-check".into(),
    map(&[("case", "studio-a-tonight")]),
    "Studio A's Thunderbolt driver was verified against the \
         loopback clock this morning."
      .into(),
    None,
    Schema::Assessment(AssessmentV1 {
      question: SchemaId::new(CONDITION_HOLDS)?,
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
    "Tonight's third-party de-esser has not been checked \
         for internal lookahead."
      .into(),
    None,
    Schema::Assessment(AssessmentV1 {
      question: SchemaId::new(CONDITION_HOLDS)?,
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

  // The portable rig fails the driver prerequisite.
  store.apply_schema_contribution(
    "actor:samira".into(),
    "assess:usb-rig-driver".into(),
    art.into(),
    "ctx:usb-field-rig".into(),
    map(&[("case", "laptop-usb-rig"), ("usb_safety_buffer_ms", "3.0")]),
    "The generic USB interface adds a hidden 3 ms safety buffer, \
         so the laptop rig fails the driver prerequisite."
      .into(),
    None,
    Schema::Assessment(AssessmentV1 {
      question: SchemaId::new(CONDITION_HOLDS)?,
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

  // The wiki and newsletter share one measurement.
  store.apply_schema_contribution(
    "actor:samira".into(),
    "assess:wiki-newsletter-dep".into(),
    art.into(),
    "ctx:provenance-audit".into(),
    map(&[("audit", "independence")]),
    "Both writeups trace back to Nadia's single Session 9 test \
         without a second hardware run."
      .into(),
    None,
    Schema::Assessment(AssessmentV1 {
      question: SchemaId::new(INDEPENDENT_FOR)?,
      target: AssessmentTarget::Dependence {
        left: rid("note:forum-repost-1"),
        right: rid("note:newsletter-digest-2"),
        for_claim: rid("claim:use-lowlatency-strip"),
      },
      answer: Answer::Denied,
      method: rid("method:loopback-v2"),
      frame: None,
      basis: vec![
        rid("lineage:wiki-from-s9"),
        rid("lineage:newsletter-from-wiki"),
      ],
    }),
    true,
  )?;

  // The objection targets the rule's measurement clause.
  store.apply_schema_contribution(
    "actor:samira".into(),
    "objection:loopback-adc-stage".into(),
    art.into(),
    "ctx:session-9-audit".into(),
    map(&[("focus", "measurement-method")]),
    "Session 9 measured the DAW return bus but did not check \
         for an extra DSP conversion stage in the cue amplifier."
      .into(),
    None,
    Schema::Objection(ObjectionV1 {
      target: anchor(reasoning_id, Some("measurement")),
      issue: ObjectionKind::PremiseNotEstablished,
      counter: None,
      basis: vec![rid(obs_latency)],
    }),
    true,
  )?;

  // The preference concerns mix playback, not the measured tracking delay.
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
      rationale: "I accept the 7.0 ms tracking result, but prefer \
                        the heavier saturation chain in mix review. Latency \
                        matters less once the vocals are printed."
        .into(),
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

  // Nadia revises her note without erasing the earlier take.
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
      payload: map(&[("title", "Drop the buffer to 32 samples")]),
      rationale: "Drop the hardware buffer to 32 samples if \
                        third-party plugins add noticeable lag."
        .into(),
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
      payload: map(&[("title", "Bypass lookahead instead")]),
      rationale: "Dropping from 64 to 32 samples saves barely \
                        1.3 ms and causes dropouts. Bypassing a single \
                        lookahead limiter recovers more than 12 ms."
        .into(),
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
      reason: "A smaller buffer cannot offset fixed plugin \
                     lookahead latency. Bypass lookahead instead."
        .into(),
    },
    true,
  )?;

  // The peer assessment concerns repeatable calibration.
  store.apply_schema_contribution(
    "actor:tariq".into(),
    "assess:nadia-loopback-cap".into(),
    art.into(),
    "ctx:peer-calibration".into(),
    map(&[("scope", "loopback-calibration")]),
    "Nadia's calibration script reproduced within 0.1 ms across \
         two independent interfaces."
      .into(),
    None,
    Schema::Assessment(AssessmentV1 {
      question: SchemaId::new(CAPABLE_UNDER)?,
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

  // The decision preserves a prediction that disagrees with it.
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
      payload: map(&[("title", "Unchecked De-esser May Add Slapback")]),
      rationale: "Without checking de-esser lookahead, I expect \
                        audible slapback in the first two takes."
        .into(),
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
    "Start tonight with the stock low-latency strip. Keep Samira's \
         de-esser warning on the sheet and check before take 2 if \
         the singer notices timing trouble."
      .into(),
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

  // Chat can surface evidence to check and save as a note.
  let conv_id = "room:vocal-monitoring-guide";
  store.apply(
    Command::AppendMessage {
      actor: "actor:tariq".into(),
      conversation_id: conv_id.into(),
      id: "msg:vm-001".into(),
      body: "Did anyone check the headphone amp's A/D stage, \
                   or is it purely analog pass-through?"
        .into(),
      reply_to: None,
    },
    true,
  )?;
  store.apply(
    Command::AppendMessage {
      actor: "actor:nadia".into(),
      conversation_id: conv_id.into(),
      id: "msg:vm-002".into(),
      body: "The main cue bus is analog out. Only the Talkback box \
                   has DSP. Let's verify with a tap test next week."
        .into(),
      reply_to: Some("msg:vm-001".into()),
    },
    true,
  )?;
  store.apply(
    Command::AppendMessage {
      actor: "actor:samira".into(),
      conversation_id: conv_id.into(),
      id: "msg:vm-003".into(),
      body: "If we confirm the main cue bus is purely analog, \
                   I'll revise my ADC-stage objection. Save the \
                   result as a note once tested."
        .into(),
      reply_to: Some("msg:vm-002".into()),
    },
    true,
  )?;

  Ok(())
}

fn seed_roster_defense(
  store: &mut WorkbenchStore,
) -> Result<(), WorkbenchError> {
  let art = "artifact:roster-defense-brief";
  let body = "\
In Tournament Trial 17 (100 recorded matches under engine build 0.9.4), \
Defensive Revision B posted a **70% win rate** against aggressive rushdown \
scripts. The proposed explanation is that Revision B's counter-jab \
reliably punishes recovery windows of at least 9 frames.\n\n\
### Scope & Caveats\n\n\
Trial 17 drew heavily from Opponent Archetype X, whose heavy launcher \
leaves an 11-frame recovery gap. Faster poke archetypes (such as \
Opponent Y) cancel safely into guard before frame 7, and high-jitter \
network input delay can neutralize the timing window altogether.\n\n\
### Proposal Under Review\n\n\
Adopt Revision B as the default defensive sparring partner for the next \
balance cycle, while logging regression predictions on input-delay \
edge cases.";

  store.apply(
    Command::AddArtifact {
      actor: "actor:nadia".into(),
      id: art.into(),
      subject: "subject:roster-defense".into(),
      title: "Character Revision B — Defensive Recovery Window Analysis".into(),
      revision: "trial-17-brief-v1".into(),
      media_type: "text/markdown".into(),
      location: Some("local://game-ai/revision-b-brief.md".into()),
      body_markdown: body.into(),
      source_note: Some("Sample workshop note (synthetic trial data)".into()),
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
      payload: map(&[(
        "quote",
        "Defensive Revision B posted a 70% win rate \
                     against aggressive rushdown scripts",
      )]),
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
      "Revision B won 70 of 100 synthetic bouts under build 0.9.4 \
             against Archetype X scripts.",
      "observation",
    ),
    (
      "claim:rd-opening",
      "actor:nadia",
      WireKind::Interpretation,
      "Opponent Leaves >=9-Frame Recovery Window",
      "The counter-jab needs a recovery window of at least 9 frames.",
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
      "Use Revision B where the timing conditions hold.",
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
      "case",
    ),
    (
      "case:opponent-y",
      "actor:samira",
      WireKind::Observation,
      "Opponent Archetype Y (Safe Poke Cancel)",
      "Cancels safely into block by frame 6.",
      "case",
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
    "The 70% win rate supports using Revision B when opponents \
         leave a 9-frame opening and input delay does not disrupt \
         timing."
      .into(),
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
    "Archetype X leaves an 11-frame gap after a missed launcher.".into(),
    None,
    Schema::Assessment(AssessmentV1 {
      question: SchemaId::new(CONDITION_HOLDS)?,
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
    "Archetype Y blocks by frame 6, so the 9-frame prerequisite \
         does not hold for Y."
      .into(),
    None,
    Schema::Assessment(AssessmentV1 {
      question: SchemaId::new(CONDITION_HOLDS)?,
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
    "Trial 17 supports the 70/100 observation, but a bracket \
         dominated by Archetype X does not represent the full roster."
      .into(),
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
      body: "Should we run 50 more matches against Archetype Y \
                   before updating the default roster?"
        .into(),
      reply_to: None,
    },
    true,
  )?;

  Ok(())
}
