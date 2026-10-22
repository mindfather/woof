use woof::{ContributionRead, ContributionView, DiscussionView, Kind, LinkView, RelationView};

// Application-owned, immutable read representation. It owns no strings/maps.
// Constructors must check indices and sort/uniquify field keys for the contract.
pub struct Pooled<'a> {
    pub pool: &'a [&'a str],
    // id, author, subject, schema, context ID, rationale
    pub metadata: [usize; 6],
    pub kind: Kind,
    pub context: &'a [(usize, usize)],
    pub payload: &'a [(usize, usize)],
    pub links: &'a [(RelationView<'a>, usize)],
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
        self.context
            .iter()
            .map(|&(k, v)| (self.pool[k], self.pool[v]))
    }
    fn payload_fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.payload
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

// Generic renderer consumes both maps independently and follows original link
// order. Only this presentation layer allocates its output, not the read adapter.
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
