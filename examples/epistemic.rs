//! Use six typed schemas in a synthetic audio production workshop.

use woof::{
  schema::{
    contribute_checked, decode, resolve_anchor, resolve_references, AdoptionV1,
    Anchor, Answer, AssessmentTarget, AssessmentV1, Clause, ClauseRole,
    EvaluationFrameV1, FrameEntry, FrameRole, LineageV1, ObjectionKind,
    ObjectionV1, PartId, ReasoningV1, Resolution, Schema, SourceRole,
    SourceUse,
  },
  ActorId, ArtifactDraft, AuthenticatedPrincipal, ChangeDraft, ChangeKind,
  Context, ContextId, ContributionDraft, Fields, Graph, Kind, Record, RecordId,
  SchemaId, Status, SubjectId,
};

struct Session(ActorId);

impl AuthenticatedPrincipal for Session {
  fn actor(&self) -> &ActorId {
    &self.0
  }
}

fn id(value: &str) -> RecordId {
  RecordId::new(value).unwrap()
}

fn part(value: &str) -> PartId {
  PartId::new(value).unwrap()
}

fn anchor(record: &str) -> Anchor {
  Anchor {
    record: id(record),
    part: None,
  }
}

fn draft(name: &str, kind: Kind, rationale: &str) -> ContributionDraft {
  ContributionDraft {
    id: id(name),
    subject: id("task:workshop"),
    kind,
    schema: SchemaId::new("fixture:domain/v1").unwrap(),
    context: Context {
      id: ContextId::new("fixture:controlled-case").unwrap(),
      conditions: Fields::from([("synthetic".into(), "true".into())]),
    },
    payload: Fields::new(),
    rationale: rationale.into(),
    links: vec![],
    discussion: None,
  }
}

fn insert(graph: &mut Graph, actor: &Session, name: &str, schema: &Schema) {
  // Apply the typed schema to the common contribution envelope.
  let draft = schema
    .apply_to(draft(
      name,
      Kind::Interpretation,
      "Synthetic workshop submission.",
    ))
    .unwrap();
  contribute_checked(graph, actor, draft).unwrap();
  let Some(Record::Contribution(c)) = graph.get(&id(name)) else {
    panic!("missing fixture")
  };
  assert_eq!(&decode(c).unwrap(), schema);
}

fn add_workshop_records(graph: &mut Graph, alice: &Session) {
  graph
    .add_artifact(
      alice,
      ArtifactDraft {
        id: id("task:workshop"),
        subject: SubjectId::new("fixture:workshop").unwrap(),
        revision: "synthetic-v1".into(),
        media_type: "text/plain".into(),
        location: None,
      },
    )
    .unwrap();
  for (name, kind, text) in [
    (
      "claim:condition",
      Kind::Interpretation,
      "The task is an offline render.",
    ),
    (
      "claim:blocker",
      Kind::Interpretation,
      "Live monitoring is sensitive to added latency.",
    ),
    (
      "claim:recommendation",
      Kind::Recommendation,
      "Try candidate B for offline rendering.",
    ),
    (
      "claim:alternative",
      Kind::Recommendation,
      "Keep candidate A under another objective.",
    ),
    (
      "case:controlled",
      Kind::Observation,
      "An offline rendering trial.",
    ),
    ("case:other", Kind::Observation, "A live monitoring trial."),
    (
      "method:evaluation",
      Kind::Interpretation,
      "Fixture evaluation procedure.",
    ),
    (
      "community:workshop",
      Kind::Interpretation,
      "Fixture community.",
    ),
    (
      "goal:reliability",
      Kind::Preference,
      "Prefer repeatable performance.",
    ),
    (
      "goal:expression",
      Kind::Preference,
      "Prefer expressive variation.",
    ),
    (
      "source:run",
      Kind::Observation,
      "One synthetic underlying run.",
    ),
    (
      "report:left",
      Kind::Observation,
      "First report of that run.",
    ),
    (
      "report:right",
      Kind::Observation,
      "Second report of the same run.",
    ),
    (
      "claim:prediction",
      Kind::Prediction,
      "B's latency may disrupt live monitoring.",
    ),
    (
      "claim:review",
      Kind::Interpretation,
      "Review the recommendation if the task requires live monitoring.",
    ),
    (
      "claim:outcome",
      Kind::Outcome,
      "The next trial required live monitoring.",
    ),
  ] {
    graph.contribute(alice, draft(name, kind, text)).unwrap();
  }
}

fn assess(
  graph: &mut Graph,
  actor: &Session,
  name: &str,
  target: AssessmentTarget,
  answer: Answer,
) {
  let assessment =
    AssessmentV1::new(target, answer, id("method:evaluation")).unwrap();
  insert(graph, actor, name, &Schema::Assessment(assessment));
}

fn record_applicability(graph: &mut Graph, actor: &Session) {
  for (name, case, clause, answer) in [
    (
      "assessment:condition",
      "case:controlled",
      Some("condition"),
      Answer::Affirmed,
    ),
    (
      "assessment:blocker",
      "case:controlled",
      Some("blocker"),
      Answer::Undetermined,
    ),
    (
      "assessment:other",
      "case:other",
      Some("condition"),
      Answer::Denied,
    ),
    (
      "assessment:applicable",
      "case:controlled",
      None,
      Answer::Undetermined,
    ),
  ] {
    assess(
      graph,
      actor,
      name,
      AssessmentTarget::Application {
        reasoning: id("reasoning:v1"),
        case: id(case),
        clause: clause.map(part),
      },
      answer,
    );
  }
}

fn record_provenance(graph: &mut Graph, alice: &Session, bob: &Session) {
  // Both reports trace back to the same run.
  for (name, output) in [
    ("lineage:left", "report:left"),
    ("lineage:right", "report:right"),
  ] {
    insert(
      graph,
      alice,
      name,
      &Schema::Lineage(LineageV1 {
        output: id(output),
        inputs: vec![SourceUse {
          id: part("source"),
          source: id("source:run"),
          role: SourceRole::ReportedFrom,
        }],
        method: None,
      }),
    );
  }

  // Bob records his judgment of whether the reports are independent.
  assess(
    graph,
    bob,
    "assessment:independence",
    AssessmentTarget::Dependence {
      left: id("report:left"),
      right: id("report:right"),
      for_claim: id("claim:measurement"),
    },
    Answer::Denied,
  );
}

fn main() {
  let alice = Session(ActorId::new("fixture:alice").unwrap());
  let bob = Session(ActorId::new("fixture:bob").unwrap());
  let mut graph = Graph::new();
  add_workshop_records(&mut graph, &alice);

  for (name, goal) in [
    ("frame:reliability", "goal:reliability"),
    ("frame:expression", "goal:expression"),
  ] {
    insert(
      &mut graph,
      &alice,
      name,
      &Schema::Frame(EvaluationFrameV1 {
        community: id("community:workshop"),
        entries: vec![FrameEntry {
          id: part("objective"),
          role: FrameRole::Objective,
          definition: id(goal),
        }],
      }),
    );
  }
  let mut reasoning = Schema::Reasoning(ReasoningV1 {
    conclusion: anchor("claim:recommendation"),
    method: id("method:evaluation"),
    frame: Some(id("frame:reliability")),
    clauses: vec![
      Clause {
        id: part("blocker"),
        role: ClauseRole::Defeater,
        claim: anchor("claim:blocker"),
      },
      Clause {
        id: part("condition"),
        role: ClauseRole::Prerequisite,
        claim: anchor("claim:condition"),
      },
      Clause {
        id: part("measurement"),
        role: ClauseRole::Premise,
        claim: anchor("claim:measurement"),
      },
    ],
  });
  insert(&mut graph, &alice, "reasoning:v1", &reasoning);

  record_applicability(&mut graph, &alice);

  let exact = Anchor {
    record: id("reasoning:v1"),
    part: Some(part("measurement")),
  };
  insert(
    &mut graph,
    &bob,
    "objection:extrapolation",
    &Schema::Objection(ObjectionV1 {
      target: exact.clone(),
      issue: ObjectionKind::InferenceUnsupported,
      counter: Some(anchor("claim:alternative")),
      basis: vec![id("claim:measurement")],
    }),
  );

  record_provenance(&mut graph, &alice, &bob);

  assess(
    &mut graph,
    &alice,
    "assessment:capability",
    AssessmentTarget::Capability {
      actor: bob.actor().clone(),
      task: id("task:workshop"),
    },
    Answer::Affirmed,
  );

  graph
    .contribute(
      &bob,
      draft(
        "preference:bob",
        Kind::Preference,
        "I prefer candidate A's sound.",
      ),
    )
    .unwrap();
  // Record the trial choice alongside alternatives and dissent.
  insert(
    &mut graph,
    &alice,
    "decision:trial",
    &Schema::Adoption(AdoptionV1 {
      selected: id("claim:recommendation"),
      process: id("method:evaluation"),
      frame: Some(id("frame:reliability")),
      considered: vec![id("claim:alternative")],
      dissent: vec![id("claim:prediction"), id("objection:extrapolation")],
      review_when: vec![id("claim:review")],
    }),
  );
  assert_eq!(graph.status(&id("preference:bob")).unwrap(), Status::Active);
  assert_eq!(
    graph.status(&id("claim:alternative")).unwrap(),
    Status::Active
  );

  // The reasoning can cite a measurement before the measurement is imported.
  let missing = anchor("claim:measurement");
  assert!(graph.unresolved().contains(&missing.record));
  assert_eq!(resolve_anchor(&graph, &missing), Resolution::MissingRecord);
  graph
    .contribute(
      &alice,
      draft(
        "claim:measurement",
        Kind::Observation,
        "Candidate B adds 7 ms at the tested buffer size.",
      ),
    )
    .unwrap();
  assert_eq!(resolve_anchor(&graph, &missing), Resolution::Present);
  assert!(graph.unresolved().is_empty());
  assert!(resolve_references(&graph, &reasoning)
    .unwrap()
    .iter()
    .all(|diagnostic| diagnostic.resolution == Resolution::Present));

  // The replacement drops a clause without retargeting the prior objection.
  let Schema::Reasoning(revised) = &mut reasoning else {
    unreachable!()
  };
  revised
    .clauses
    .retain(|clause| clause.role != ClauseRole::Premise);
  let replacement = id("reasoning:v2");
  insert(&mut graph, &alice, replacement.as_str(), &reasoning);
  graph
    .change(
      &alice,
      ChangeDraft {
        id: id("change:reasoning"),
        target: id("reasoning:v1"),
        kind: ChangeKind::Supersede {
          replacement: replacement.clone(),
        },
        reason: "Keep the reasoning focused on the monitoring context.".into(),
      },
    )
    .unwrap();
  assert_eq!(resolve_anchor(&graph, &exact), Resolution::Present);
  let revised_anchor = Anchor {
    record: replacement,
    part: exact.part,
  };
  assert_eq!(
    resolve_anchor(&graph, &revised_anchor),
    Resolution::MissingPart
  );
  println!(
    "Audio workshop: {} records, with dissent and prior anchors retained.",
    graph.len()
  );
}
