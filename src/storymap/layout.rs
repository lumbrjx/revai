//! Reads the links of the story as a tree: parents, children, roots and layers.
//! A link from to means: the step `from` affects the step `to`. Pure.
use super::Link;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub why: String,
}

#[derive(Debug, Clone)]
pub struct Layout {
    /// The links that are kept, in step order.
    pub edges: Vec<Edge>,
    /// The step that affects it, the earliest one.
    pub parent: Vec<Option<usize>>,
    /// Edge indexes of the other links into a step.
    pub extra: Vec<Vec<usize>>,
    pub children: Vec<Vec<usize>>,
    /// Steps that nothing affects, in step order.
    pub roots: Vec<usize>,
    pub layer: Vec<usize>,
    /// Edge indexes into a step, the lowest source step first.
    pub incoming: Vec<Vec<usize>>,
}

fn reaches(adj: &[Vec<usize>], src: usize, dst: usize) -> bool {
    let mut seen = vec![false; adj.len()];
    let mut stack = vec![src];
    while let Some(at) = stack.pop() {
        if at == dst {
            return true;
        }
        if std::mem::replace(&mut seen[at], true) {
            continue;
        }
        stack.extend(adj[at].iter().copied().filter(|&x| !seen[x]));
    }
    false
}

/// Layout of `n` steps. Links to missing steps and links from a step to itself are ignored,
/// repeated pairs become one (reasons joined by `; `), and links are taken in step order:
/// one that would close a cycle is dropped.
pub fn analyze(n: usize, links: &[Link]) -> Layout {
    let mut merged: BTreeMap<(usize, usize), String> = BTreeMap::new();
    for l in links {
        if l.from < n && l.to < n && l.from != l.to {
            let why = merged.entry((l.from, l.to)).or_default();
            if !l.why.is_empty() {
                if !why.is_empty() {
                    why.push_str("; ");
                }
                why.push_str(&l.why);
            }
        }
    }
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut edges: Vec<Edge> = Vec::new();
    for ((from, to), why) in merged {
        if !reaches(&adj, to, from) {
            adj[from].push(to);
            edges.push(Edge { from, to, why });
        }
    }
    let mut incoming: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, e) in edges.iter().enumerate() {
        incoming[e.to].push(i);
    }
    let mut parent = vec![None; n];
    let mut extra: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut roots = Vec::new();
    for step in 0..n {
        let ins = &mut incoming[step];
        // edges are sorted by (from, to), so the first is the lowest source step
        if let Some(&first) = ins.first() {
            let par = edges[first].from;
            parent[step] = Some(par);
            children[par].push(step);
            extra[step] = ins[1..].to_vec();
        } else {
            roots.push(step);
        }
    }
    let mut layer: Vec<Option<usize>> = vec![None; n];
    fn depth(i: usize, edges: &[Edge], incoming: &[Vec<usize>], layer: &mut [Option<usize>]) -> usize {
        if let Some(d) = layer[i] {
            return d;
        }
        let mut d = 0;
        for &e in &incoming[i] {
            d = d.max(depth(edges[e].from, edges, incoming, layer) + 1);
        }
        layer[i] = Some(d);
        d
    }
    for i in 0..n {
        depth(i, &edges, &incoming, &mut layer);
    }
    Layout {
        edges,
        parent,
        extra,
        children,
        roots,
        layer: layer.into_iter().map(|d| d.unwrap_or(0)).collect(),
        incoming,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(from: usize, to: usize, why: &str) -> Link {
        Link { from, to, why: why.into() }
    }

    #[test]
    fn chain_layers() {
        let a = analyze(3, &[l(0, 1, "a"), l(1, 2, "b")]);
        assert_eq!(a.layer, [0, 1, 2]);
        assert_eq!(a.roots, [0]);
        assert_eq!(a.parent, [None, Some(0), Some(1)]);
    }

    #[test]
    fn fan_out_children() {
        let a = analyze(3, &[l(0, 1, ""), l(0, 2, "")]);
        assert_eq!(a.children[0], [1, 2]);
        assert_eq!((a.layer[1], a.layer[2]), (1, 1));
    }

    #[test]
    fn two_parents_take_the_lowest_step() {
        let a = analyze(3, &[l(1, 2, "from one"), l(0, 2, "from zero")]);
        assert_eq!(a.parent[2], Some(0));
        assert_eq!(a.extra[2].len(), 1);
        assert_eq!(a.edges[a.extra[2][0]].from, 1);
        assert_eq!(a.layer[2], 1);
        assert_eq!(a.roots, [0, 1]);
    }

    #[test]
    fn a_long_link_makes_a_deeper_layer() {
        let a = analyze(3, &[l(0, 1, ""), l(1, 2, ""), l(0, 2, "")]);
        assert_eq!(a.layer, [0, 1, 2]);
    }

    #[test]
    fn cycle_is_broken_in_step_order() {
        let a = analyze(3, &[l(2, 0, "back"), l(0, 1, "a"), l(1, 2, "b")]);
        let pairs: Vec<_> = a.edges.iter().map(|e| (e.from, e.to)).collect();
        assert_eq!(pairs, [(0, 1), (1, 2)]);
        assert_eq!(a.roots, [0]);
    }

    #[test]
    fn self_missing_and_repeated_links() {
        let a = analyze(
            2,
            &[l(0, 0, "self"), l(0, 5, "far"), l(0, 1, "a"), l(0, 1, "b"), l(0, 1, "")],
        );
        assert_eq!(a.edges.len(), 1);
        assert_eq!(a.edges[0].why, "a; b");
    }

    #[test]
    fn no_links_are_all_roots() {
        let a = analyze(3, &[]);
        assert_eq!(a.roots, [0, 1, 2]);
        assert_eq!(a.layer, [0, 0, 0]);
        assert!(a.edges.is_empty());
    }
}
