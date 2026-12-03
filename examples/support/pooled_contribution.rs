use woof::{
  ContributionRead, ContributionView, DiscussionView, Kind, LinkView,
  RelationView,
};

/// Contribution fields represented by indices into a shared string pool.
///
/// All indices address the pool. Field keys are unique and sorted by string.
#[derive(Debug)]
pub struct Pooled<'a> {
  /// Shared string table.
  pub pool: &'a [&'a str],
  /// Indices of the ID, author, subject, schema, context ID, and rationale.
  pub metadata: [usize; 6],
  /// Semantic label.
  pub kind: Kind,
  /// Ordered context field key/value indices.
  pub context: &'a [(usize, usize)],
  /// Ordered payload field key/value indices.
  pub payload: &'a [(usize, usize)],
  /// Relations and target indices in stored order.
  pub links: &'a [(RelationView<'a>, usize)],
  /// Optional system and locator indices.
  pub discussion: Option<(usize, usize)>,
}
impl ContributionRead for Pooled<'_> {
  fn contribution_view(&self) -> ContributionView<'_> {
    let [id, author, subject, schema, context, rationale] = self.metadata;
    ContributionView {
      id: self.pool[id],
      author: self.pool[author],
      subject: self.pool[subject],
      schema: self.pool[schema],
      context_id: self.pool[context],
      rationale: self.pool[rationale],
      kind: self.kind,
      discussion: self.discussion.map(|(system, reference)| DiscussionView {
        system: self.pool[system],
        reference: self.pool[reference],
      }),
    }
  }
  fn context_fields(&self) -> impl Iterator<Item = (&str, &str)> {
    self
      .context
      .iter()
      .map(|&(k, v)| (self.pool[k], self.pool[v]))
  }
  fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
    self
      .payload
      .iter()
      .map(|&(k, v)| (self.pool[k], self.pool[v]))
  }
  fn links(&self) -> impl Iterator<Item = LinkView<'_>> {
    self.links.iter().map(|&(relation, target)| LinkView {
      relation,
      target: self.pool[target],
    })
  }
}

/// Render contribution metadata, context, payload, and links in storage order.
pub fn report(record: &impl ContributionRead) -> String {
  use std::fmt::Write;
  let v = record.contribution_view();
  let mut output = format!(
    "{} by {}: {:?} about {} [{}; {}]\n{}\n",
    v.id, v.author, v.kind, v.subject, v.schema, v.context_id, v.rationale
  );
  for (key, value) in record.context_fields() {
    writeln!(output, "condition {key}={value}").unwrap();
  }
  for (key, value) in record.payload_fields() {
    writeln!(output, "payload {key}={value}").unwrap();
  }
  for link in record.links() {
    writeln!(output, "{:?} -> {}", link.relation, link.target).unwrap();
  }
  if let Some(d) = v.discussion {
    writeln!(output, "discussion {} {}", d.system, d.reference).unwrap();
  }
  output
}
