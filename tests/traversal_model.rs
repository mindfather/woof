//! Exhaustive finite traversal checks with an independent shortest-path oracle.
use std::collections::BTreeSet;
use woof::*;

struct Principal(ActorId);
impl AuthenticatedPrincipal for Principal {
    fn actor(&self) -> &ActorId {
        &self.0
    }
}
fn id(n: usize) -> RecordId {
    RecordId::new(format!("node:{n}")).unwrap()
}

#[test]
fn exhaustive_tiny_graph_traversal() {
    let principal = Principal(ActorId::new("actor:owner").unwrap());
    let mut checks = 0;
    // Three contribution nodes and one unresolved node. Enumerate every subset
    // of the 12 possible outgoing links, including self links and cycles.
    for mask in 0..(1_u16 << 12) {
        let mut graph = Graph::new();
        let mut distance = [[usize::MAX; 4]; 4];
        for (i, row) in distance.iter_mut().enumerate() {
            row[i] = 0;
        }
        for (source, row) in distance.iter_mut().enumerate().take(3) {
            let mut links = Vec::new();
            for (target, d) in row.iter_mut().enumerate() {
                if mask & (1 << (4 * source + target)) != 0 {
                    *d = (*d).min(1);
                    links.push(Link {
                        relation: Relation::Cites,
                        target: id(target),
                    });
                }
            }
            graph
                .contribute(
                    &principal,
                    ContributionDraft {
                        id: id(source),
                        subject: id(source),
                        kind: Kind::Observation,
                        schema: SchemaId::new("model:traversal/v1").unwrap(),
                        context: Context {
                            id: ContextId::new("model:context").unwrap(),
                            conditions: Fields::new(),
                        },
                        payload: Fields::new(),
                        rationale: "bounded traversal model".into(),
                        links,
                        discussion: None,
                    },
                )
                .unwrap();
        }
        // Floyd-Warshall rather than the production breadth-first traversal.
        for via in 0..4 {
            for from in 0..4 {
                for to in 0..4 {
                    distance[from][to] = distance[from][to]
                        .min(distance[from][via].saturating_add(distance[via][to]));
                }
            }
        }
        let before: Vec<_> = graph.records().cloned().collect();
        for (root, distances) in distance.iter().enumerate() {
            let reachable: BTreeSet<_> = (0..4)
                .filter(|&n| distances[n] != usize::MAX)
                .map(id)
                .collect();
            for budget in 1..=4 {
                for depth in 0..=3 {
                    let walk = graph.traverse(&id(root), budget, depth).unwrap();
                    let again = graph.traverse(&id(root), budget, depth).unwrap();
                    assert_eq!(walk, again, "nondeterministic mask={mask}");
                    let returned: BTreeSet<_> = walk
                        .visited
                        .iter()
                        .chain(&walk.unresolved)
                        .cloned()
                        .collect();
                    assert_eq!(returned.len(), walk.visited.len() + walk.unresolved.len());
                    assert!(returned.len() <= budget);
                    assert!(returned.contains(&id(root)));
                    assert!(walk.visited.iter().all(|n| graph.get(n).is_some()));
                    assert!(walk.unresolved.iter().all(|n| graph.get(n).is_none()));
                    let within_depth: BTreeSet<_> =
                        (0..4).filter(|&n| distances[n] <= depth).map(id).collect();
                    assert!(returned.is_subset(&within_depth));
                    if budget == 4 {
                        assert_eq!(
                            returned, within_depth,
                            "mask={mask}, root={root}, depth={depth}"
                        );
                    }
                    assert_eq!(
                        walk.truncated,
                        returned != reachable,
                        "mask={mask}, root={root}, budget={budget}, depth={depth}"
                    );
                    checks += 1;
                }
            }
        }
        assert_eq!(graph.records().cloned().collect::<Vec<_>>(), before);
    }
    assert_eq!(checks, 262_144);
    println!("traversal model: 4096 graphs, {checks} root/budget/depth cases (each repeated)");
}
