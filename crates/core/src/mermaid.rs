//! Mermaid `flowchart`. Mermaid has no BPMN shapes, so kinds map to shapes:
//! start `((…))`, end `(((…)))`, gateway `{…}`, intermediate event `>…]`, collapsed
//! subprocess `[[…]]`, task `[…]`. Pools, lanes and expanded subprocesses are `subgraph`s;
//! message flows are dotted `-.->`. The exact kind of everything is kept in `%% bpmn:` comment
//! lines so a round trip keeps it; other tools ignore comments.
//!
//! Hand-written subgraphs without those comments read as: a top-level subgraph is a lane of
//! one shared pool, unless it holds subgraphs itself (then it is a pool of lanes); a subgraph
//! inside a lane is an expanded subprocess.

use crate::{Diagram, Kind, Lane, Node, Pool};
use anyhow::Result;
use std::collections::HashMap;

fn shape(k: Kind) -> (&'static str, &'static str) {
    match k {
        Kind::StartEvent => ("((", "))"),
        Kind::EndEvent => ("(((", ")))"),
        Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent => (">", "]"),
        Kind::SubProcess | Kind::CallActivity => ("[[", "]]"),
        k if k.is_gateway() => ("{", "}"),
        _ => ("[", "]"),
    }
}

fn label(s: &str) -> String {
    // Quote so parentheses, brackets and punctuation in names don't break the syntax.
    format!("\"{}\"", s.replace('"', "#quot;"))
}

fn shown(name: &str, id: &str) -> String {
    label(if name.is_empty() { id } else { name })
}

pub fn write(d: &Diagram) -> String {
    let mut out = String::from("flowchart LR\n");
    if !d.name.is_empty() {
        out += &format!("%% title: {}\n", d.name);
    }
    let roots = |f: &dyn Fn(&Node) -> bool| d.nodes.iter().filter(|n| n.parent.is_none() && f(n)).collect::<Vec<_>>();
    for p in &d.pools {
        out += &format!("  subgraph {}[{}]\n  %% bpmn: {} participant\n", p.id, shown(&p.name, &p.id), p.id);
        let lanes: Vec<&Lane> = d.lanes.iter().filter(|l| l.pool == p.id).collect();
        for l in &lanes {
            out += &format!("    subgraph {}[{}]\n    %% bpmn: {} lane\n", l.id, shown(&l.name, &l.id), l.id);
            for n in roots(&|n| n.lane.as_deref() == Some(&l.id)) {
                node(d, n, 3, &mut out);
            }
            out += "    end\n";
        }
        for n in roots(&|n| d.pool_of(n) == Some(&p.id) && (lanes.is_empty() || d.lane_of(n).is_none())) {
            node(d, n, 2, &mut out);
        }
        out += "  end\n";
    }
    for n in roots(&|n| d.pool_of(n).is_none_or(|p| d.pool(p).is_none())) {
        node(d, n, 1, &mut out);
    }
    for f in &d.flows {
        let arrow = if f.message { "-.->" } else { "-->" };
        if f.name.is_empty() {
            out += &format!("  {} {arrow} {}\n", f.source, f.target);
        } else {
            out += &format!("  {} {arrow}|{}| {}\n", f.source, label(&f.name), f.target);
        }
    }
    out
}

fn node(d: &Diagram, n: &Node, depth: usize, out: &mut String) {
    let ind = "  ".repeat(depth);
    if d.is_expanded(&n.id) && depth < 32 {
        *out += &format!("{ind}subgraph {}[{}]\n{ind}%% bpmn: {} subProcess\n", n.id, shown(&n.name, &n.id), n.id);
        for c in d.children(&n.id) {
            node(d, c, depth + 1, out);
        }
        *out += &format!("{ind}end\n");
        return;
    }
    let (o, c) = shape(n.kind);
    let trigger = n.event.map(|t| format!(":{}", t.tag())).unwrap_or_default();
    *out += &format!("{ind}{}{o}{}{c}\n{ind}%% bpmn: {} {}{trigger}\n", n.id, shown(&n.name, &n.id), n.id, n.kind.tag());
}

/// Splits `id<shape>` into id, kind (if a shape was given), and label.
fn node_ref(s: &str) -> (String, Option<Kind>, String) {
    let s = s.trim();
    let end = s.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).unwrap_or(s.len());
    let (id, rest) = s.split_at(end);
    let rest = rest.trim();
    let kind = if rest.starts_with("(((") {
        Some(Kind::EndEvent)
    } else if rest.starts_with("((") {
        Some(Kind::StartEvent)
    } else if rest.starts_with('{') {
        Some(Kind::ExclusiveGateway)
    } else if rest.starts_with('>') {
        Some(Kind::IntermediateThrowEvent)
    } else if rest.starts_with("[[") {
        Some(Kind::SubProcess)
    } else if rest.starts_with('[') || rest.starts_with('(') {
        Some(Kind::Task)
    } else {
        None
    };
    let text = rest.trim_matches(|c| "([{>}])".contains(c)).trim().trim_matches('"').replace("#quot;", "\"");
    (id.to_string(), kind, text)
}

/// A `subgraph` as read: where it sits and what it holds.
struct Sub {
    id: String,
    name: String,
    outer: Option<usize>,
    has_subs: bool,
}

/// Lines that carry nothing this reader uses: blank, comments, styling, headers.
fn is_noise(line: &str) -> bool {
    line.is_empty() || ["%%", "flowchart", "graph", "classDef", "class ", "style ", "direction"].iter().any(|p| line.starts_with(p))
}

/// Splits `a --> b -->|x| c`, `a -- x --> b` and dotted `a -.-> b` into node references and
/// one (label, dotted) per arrow.
fn split_chain(line: &str) -> (Vec<String>, Vec<(String, bool)>) {
    let mut parts = Vec::new();
    let mut labels = Vec::new();
    let mut rest = line;
    while let Some((i, arrow)) = ["-.->", "-->", "---"].iter().filter_map(|a| rest.find(a).map(|i| (i, *a))).min() {
        let (left, right) = rest.split_at(i);
        let right = right[arrow.len()..].trim_start();
        let (left, pre) = match left.find(" -- ") {
            Some(j) => (&left[..j], left[j + 4..].trim().to_string()),
            None => (left, String::new()),
        };
        parts.push(left.trim().to_string());
        let dotted = arrow == "-.->";
        if let Some(r) = right.strip_prefix('|') {
            let j = r.find('|').unwrap_or(r.len());
            labels.push((r[..j].trim().trim_matches('"').replace("#quot;", "\""), dotted));
            rest = r.get(j + 1..).unwrap_or("");
        } else {
            labels.push((pre, dotted));
            rest = right;
        }
    }
    parts.push(rest.trim().to_string());
    (parts, labels)
}

/// What each subgraph is: from its `%% bpmn:` comment, or by where it sits.
fn role<'a>(subs: &[Sub], kinds: &'a HashMap<String, String>, i: usize) -> &'a str {
    if let Some(k) = kinds.get(&subs[i].id) {
        return match k.as_str() {
            "participant" => "pool",
            "lane" => "lane",
            _ => "sub",
        };
    }
    match subs[i].outer {
        None if subs[i].has_subs => "pool",
        None => "lane",
        Some(o) if subs[o].outer.is_none() && subs[o].has_subs && !kinds.contains_key(&subs[o].id) => "lane",
        Some(o) if kinds.get(&subs[o].id).is_some_and(|k| k == "participant") => "lane",
        _ => "sub",
    }
}

/// Turns subgraphs into pools, lanes and subprocesses, and puts each node where it was declared.
fn assign_subgraphs(d: &mut Diagram, subs: &[Sub], kinds: &HashMap<String, String>, home: &mut HashMap<String, usize>) {
    let roles: Vec<&str> = (0..subs.len()).map(|i| role(subs, kinds, i)).collect();
    let mut shared_pool: Option<String> = None;
    for (i, s) in subs.iter().enumerate() {
        match roles[i] {
            "pool" => d.pools.push(Pool { id: s.id.clone(), name: s.name.clone() }),
            "lane" => {
                let pool = match s.outer {
                    Some(o) if roles[o] == "pool" => subs[o].id.clone(),
                    _ => shared_pool
                        .get_or_insert_with(|| {
                            let id = "Participant_1".to_string();
                            d.pools.push(Pool { id: id.clone(), name: d.name.clone() });
                            id
                        })
                        .clone(),
                };
                d.lanes.push(Lane { id: s.id.clone(), name: s.name.clone(), pool });
            }
            _ => {
                // The subgraph decides where it sits, even if an edge mentioned it first.
                if let Some(o) = s.outer {
                    home.insert(s.id.clone(), o);
                }
                match d.nodes.iter_mut().find(|n| n.id == s.id) {
                    Some(n) => (n.kind, n.name) = (Kind::SubProcess, s.name.clone()),
                    None => d.nodes.push(Node::new(s.id.clone(), Kind::SubProcess, s.name.clone())),
                }
            }
        }
    }
    // Edges may name a pool or lane (message flows to a pool): those are not nodes.
    let containers: Vec<String> = d.pools.iter().map(|p| p.id.clone()).chain(d.lanes.iter().map(|l| l.id.clone())).collect();
    d.nodes.retain(|n| !containers.contains(&n.id));
    for n in &mut d.nodes {
        // `startEvent` or `startEvent:timer`
        if let Some((k, t)) = kinds.get(&n.id).map(|t| t.split_once(':').unwrap_or((t, ""))) {
            n.kind = Kind::from_tag(k).unwrap_or(n.kind);
            n.event = crate::Trigger::from_tag(t);
        }
        let Some(&s) = home.get(&n.id) else { continue };
        match roles[s] {
            "pool" => n.pool = Some(subs[s].id.clone()),
            "lane" => {
                n.lane = Some(subs[s].id.clone());
                n.pool = d.lanes.iter().find(|l| l.id == subs[s].id).map(|l| l.pool.clone());
            }
            _ => n.parent = Some(subs[s].id.clone()),
        }
    }
}

pub fn parse(text: &str) -> Result<Diagram> {
    let mut d = Diagram::default();
    let mut kinds: HashMap<String, String> = HashMap::new();
    let mut subs: Vec<Sub> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut home: HashMap<String, usize> = HashMap::new(); // node id -> subgraph it was first seen in
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("%% bpmn:") {
            let mut it = rest.split_whitespace();
            if let (Some(id), Some(tag)) = (it.next(), it.next()) {
                kinds.insert(id.to_string(), tag.to_string());
            }
            continue;
        }
        if let Some(t) = line.strip_prefix("%% title:") {
            d.name = t.trim().to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("subgraph") {
            let (id, _, name) = node_ref(rest);
            let id = if id.is_empty() { format!("Subgraph_{}", subs.len() + 1) } else { id };
            // `subgraph Some title` without an id: the whole text is the name.
            let name = if name.is_empty() { rest.trim().trim_matches('"').to_string() } else { name };
            if let Some(&o) = open.last() {
                subs[o].has_subs = true;
            }
            subs.push(Sub { id, name, outer: open.last().copied(), has_subs: false });
            open.push(subs.len() - 1);
            continue;
        }
        if line == "end" {
            open.pop();
            continue;
        }
        if is_noise(line) {
            continue;
        }
        let (parts, labels) = split_chain(line);
        let mut ids = Vec::new();
        for p in parts.iter().filter(|p| !p.is_empty()) {
            let (id, kind, name) = node_ref(p);
            match d.nodes.iter_mut().find(|n| n.id == id) {
                Some(n) => {
                    if let Some(k) = kind {
                        (n.kind, n.name) = (k, name);
                    }
                }
                None => {
                    if let Some(&s) = open.last() {
                        home.insert(id.clone(), s);
                    }
                    let name = if kind.is_some() { name } else { id.clone() };
                    d.nodes.push(Node::new(id.clone(), kind.unwrap_or(Kind::Task), name));
                }
            }
            ids.push(id);
        }
        for (w, (name, dotted)) in ids.windows(2).zip(labels) {
            edges.push((w[0].clone(), w[1].clone(), name, dotted));
        }
    }

    assign_subgraphs(&mut d, &subs, &kinds, &mut home);
    for (a, b, name, dotted) in edges {
        d.connect(&a, &b, &name, dotted)?;
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_handwritten_chains_and_labels() {
        let d = parse("flowchart TD\n  A((Start)) --> B[Do it] -->|ok| C{Fine?}\n  C -- no --> B\n  C --> D(((End)))\n").unwrap();
        assert_eq!(d.nodes.len(), 4);
        assert_eq!(d.flows.len(), 4);
        assert_eq!(d.node("C").unwrap().kind, Kind::ExclusiveGateway);
        assert_eq!(d.node("B").unwrap().name, "Do it");
        assert!(d.flows.iter().any(|f| f.name == "ok"));
        assert!(d.flows.iter().any(|f| f.name == "no" && f.target == "B"));
    }

    #[test]
    fn handwritten_subgraphs_become_lanes_of_one_pool() {
        let d = parse("flowchart LR\n subgraph Ventas\n  A((Pedido)) --> B[Revisar]\n end\n subgraph Bodega\n  C[Despachar] --> D(((Fin)))\n end\n B --> C\n").unwrap();
        assert_eq!(d.pools.len(), 1);
        assert_eq!(d.lanes.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Ventas", "Bodega"]);
        assert_eq!(d.node("C").unwrap().lane.as_deref(), Some("Bodega"));
        assert!(d.validate().is_empty(), "{:?}", d.validate());
    }

    #[test]
    fn pools_lanes_and_subprocesses_round_trip() {
        let mut d = crate::bpmn::parse(crate::bpmn::tests::BIZAGI_LIKE).unwrap();
        d.relayout();
        let back = parse(&write(&d)).unwrap();
        assert_eq!(back.pools.len(), d.pools.len());
        assert_eq!(back.lanes, d.lanes);
        for n in &d.nodes {
            let b = back.node(&n.id).unwrap();
            assert_eq!((&b.lane, &b.parent, b.kind), (&n.lane, &n.parent, n.kind), "{}", n.id);
        }
        assert!(back.flows.iter().any(|f| f.message));
    }
}
