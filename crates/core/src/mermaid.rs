//! Mermaid `flowchart`. Mermaid has no BPMN shapes, so kinds map to shapes:
//! start `((…))`, end `(((…)))`, gateway `{…}`, intermediate event `>…]`, collapsed
//! subprocess `[[…]]`, task `[…]`. Pools, lanes and expanded subprocesses are `subgraph`s;
//! message flows are dotted `-.->`, associations `-.-`. Data objects are `[/…/]`, data stores
//! `[(…)]`. Timer and condition expressions ride in `%% bpmn-expr:` and `%% bpmn-cond:` lines,
//! sublanes are subgraphs inside lanes. Boundary hosts, markers and other details ride in
//! `%% bpmn-attr:` lines, default flows in `%% bpmn-default:`. The exact kind of everything is kept in `%% bpmn:` comment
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
        Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent | Kind::BoundaryEvent => (">", "]"),
        k if k.is_subprocess() || k == Kind::CallActivity => ("[[", "]]"),
        Kind::DataObject => ("[/", "/]"),
        Kind::DataStore => ("[(", ")]"),
        k if k.is_gateway() => ("{", "}"),
        _ => ("[", "]"),
    }
}

fn label(s: &str) -> String {
    // Quote so parentheses, brackets and punctuation in names don't break the syntax.
    // Line breaks as Mermaid draws them, so a label stays on one line of the file.
    format!("\"{}\"", s.replace('"', "#quot;").replace('\r', "#13;").replace('\n', "<br>"))
}

fn unlabel(s: &str) -> String {
    s.replace("<br>", "\n").replace("#13;", "\r").replace("#quot;", "\"")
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
        out += &size_line("  ", &p.id, p.w, p.h);
        let lanes: Vec<&Lane> = d.lanes.iter().filter(|l| l.pool == p.id).collect();
        lane_graphs(d, &p.id, None, 2, &mut out);
        for n in roots(&|n| d.pool_of(n) == Some(&p.id) && (lanes.is_empty() || d.lane_of(n).is_none())) {
            node(d, n, 2, &mut out);
        }
        out += "  end\n";
    }
    for n in roots(&|n| d.pool_of(n).is_none_or(|p| d.pool(p).is_none())) {
        node(d, n, 1, &mut out);
    }
    for f in &d.flows {
        let arrow = if f.association {
            "-.-"
        } else if f.message {
            "-.->"
        } else {
            "-->"
        };
        if f.name.is_empty() {
            out += &format!("  {} {arrow} {}\n", f.source, f.target);
        } else {
            out += &format!("  {} {arrow}|{}| {}\n", f.source, label(&f.name), f.target);
        }
        if !f.condition.is_empty() {
            out += &format!("  %% bpmn-cond: {} {} {}\n", f.source, f.target, f.condition);
        }
        if f.default {
            out += &format!("  %% bpmn-default: {} {}\n", f.source, f.target);
        }
        if let Some(dir) = f.direction {
            out += &format!("  %% bpmn-direction: {} {} {}\n", f.source, f.target, dir.tag());
        }
    }
    out
}

/// The words after `prefix`, if `line` is that kind of comment.
fn words_line(line: &str, prefix: &str, into: &mut Vec<Vec<String>>) {
    if let Some(rest) = line.strip_prefix(prefix) {
        into.push(rest.split_whitespace().map(String::from).collect());
    }
}

/// A pool's or lane's size set by hand, `-` where none: `%% bpmn-size: id w h`.
fn size_line(ind: &str, id: &str, w: Option<f64>, h: Option<f64>) -> String {
    if w.is_none() && h.is_none() {
        return String::new();
    }
    let v = |x: Option<f64>| x.map_or("-".to_string(), |x| x.to_string());
    format!("{ind}%% bpmn-size: {id} {} {}\n", v(w), v(h))
}

/// The lanes of `pool` nested in `parent`, as subgraphs holding their nodes and sublanes.
fn lane_graphs(d: &Diagram, pool: &str, parent: Option<&str>, depth: usize, out: &mut String) {
    let ind = "  ".repeat(depth);
    for l in d.lanes.iter().filter(|l| l.pool == pool && l.parent.as_deref() == parent) {
        *out += &format!("{ind}subgraph {}[{}]\n{ind}%% bpmn: {} lane\n", l.id, shown(&l.name, &l.id), l.id);
        *out += &size_line(&ind, &l.id, None, l.h);
        for n in d.nodes.iter().filter(|n| n.parent.is_none() && n.lane.as_deref() == Some(&l.id)) {
            node(d, n, depth + 1, out);
        }
        if depth < 16 {
            lane_graphs(d, pool, Some(&l.id), depth + 1, out);
        }
        *out += &format!("{ind}end\n");
    }
}

fn node(d: &Diagram, n: &Node, depth: usize, out: &mut String) {
    let ind = "  ".repeat(depth);
    if d.is_expanded(&n.id) && depth < 32 {
        *out += &format!("{ind}subgraph {}[{}]\n{ind}%% bpmn: {} {}\n", n.id, shown(&n.name, &n.id), n.id, n.kind.tag());
        attr_line(n, &ind, out);
        for c in d.children(&n.id) {
            node(d, c, depth + 1, out);
        }
        *out += &format!("{ind}end\n");
        return;
    }
    let (o, c) = shape(n.kind);
    let trigger = n.event.map(|t| format!(":{}", t.tag())).unwrap_or_default();
    *out += &format!("{ind}{}{o}{}{c}\n{ind}%% bpmn: {} {}{trigger}\n", n.id, shown(&n.name, &n.id), n.id, n.kind.tag());
    if !n.expr.is_empty() {
        *out += &format!("{ind}%% bpmn-expr: {} {} {}\n", n.id, n.time_kind().tag(), n.expr);
    }
    attr_line(n, &ind, out);
}

fn attr_line(n: &Node, ind: &str, out: &mut String) {
    let extras = n.extras();
    if !extras.is_empty() {
        *out += &format!("{ind}%% bpmn-attr: {} {}\n", n.id, extras.join(" "));
    }
}

/// Splits `id<shape>` into id, kind (if a shape was given), and label.
fn node_ref(s: &str) -> (String, Option<Kind>, String) {
    let s = s.trim();
    let end = s.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).unwrap_or(s.len());
    let (id, rest) = s.split_at(end);
    let rest = rest.trim();
    let kind = if rest.starts_with("[/") {
        Some(Kind::DataObject)
    } else if rest.starts_with("[(") {
        Some(Kind::DataStore)
    } else if rest.starts_with("(((") {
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
    let text = rest.trim_matches(|c| "([{>}])/".contains(c)).trim().trim_matches('"');
    let text = unlabel(text);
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

/// An arrow as read: plain, dotted with a head (message flow), or dotted without (association).
#[derive(Clone, Copy, PartialEq)]
enum Arrow {
    Plain,
    Dotted,
    Link,
}

/// Splits `a --> b -->|x| c`, `a -- x --> b`, dotted `a -.-> b` and `a -.- b` into node
/// references and one (label, arrow) per arrow.
/// Where `pat` first appears outside double quotes.
fn outside_quotes(s: &str, pat: &str) -> Option<usize> {
    s.match_indices(pat).map(|(i, _)| i).find(|&i| s[..i].matches('"').count().is_multiple_of(2))
}

fn split_chain(line: &str) -> (Vec<String>, Vec<(String, Arrow)>) {
    let mut parts = Vec::new();
    let mut labels = Vec::new();
    let mut rest = line;
    // Leftmost arrow; at the same spot the longer one (`-.->` over `-.-`).
    // Arrows inside a quoted name ("a --> b", a Markdown rule `---`) are text.
    let next = |r: &str| {
        ["-.->", "-->", "---", "-.-"]
            .iter()
            .filter_map(|a| outside_quotes(r, a).map(|i| (i, std::cmp::Reverse(a.len()), *a)))
            .min()
            .map(|(i, _, a)| (i, a))
    };
    while let Some((i, arrow)) = next(rest) {
        let (left, right) = rest.split_at(i);
        let right = right[arrow.len()..].trim_start();
        let (left, pre) = match outside_quotes(left, " -- ") {
            Some(j) => (&left[..j], left[j + 4..].trim().to_string()),
            None => (left, String::new()),
        };
        parts.push(left.trim().to_string());
        let dotted = match arrow {
            "-.->" => Arrow::Dotted,
            "-.-" => Arrow::Link,
            _ => Arrow::Plain,
        };
        if let Some(r) = right.strip_prefix('|') {
            let j = outside_quotes(r, "|").unwrap_or(r.len());
            labels.push((unlabel(r[..j].trim().trim_matches('"')), dotted));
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
            "pool" => d.pools.push(Pool { id: s.id.clone(), name: s.name.clone(), ..Default::default() }),
            "lane" => {
                let pool = match s.outer {
                    Some(o) if roles[o] == "pool" => subs[o].id.clone(),
                    _ => shared_pool
                        .get_or_insert_with(|| {
                            let id = "Participant_1".to_string();
                            d.pools.push(Pool { id: id.clone(), name: d.name.clone(), ..Default::default() });
                            id
                        })
                        .clone(),
                };
                let parent = s.outer.filter(|&o| roles[o] == "lane").map(|o| subs[o].id.clone());
                let pool = match &parent {
                    Some(p) => d.lanes.iter().find(|l| l.id == *p).map_or(pool, |l| l.pool.clone()),
                    None => pool,
                };
                d.lanes.push(Lane { id: s.id.clone(), name: s.name.clone(), pool, parent, ..Default::default() });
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
            if n.name == n.id {
                n.name.clear(); // written as its id only because it had no name
            }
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

/// `%% <prefix> a b rest of line` comments: three fields, the last one free text.
fn meta_line(line: &str, prefix: &str, into: &mut Vec<(String, String, String)>) {
    if let Some(rest) = line.strip_prefix(prefix) {
        let mut it = rest.trim().splitn(3, ' ');
        if let (Some(a), Some(b), Some(c)) = (it.next(), it.next(), it.next()) {
            into.push((a.into(), b.into(), c.trim().into()));
        }
    }
}

pub fn parse(text: &str) -> Result<Diagram> {
    let (d, issues) = parse_checked(text);
    match issues.into_iter().find(|i| i.severity == crate::Severity::Error) {
        Some(i) => Err(crate::Says { es: i.es, en: i.en }.into()),
        None => Ok(d),
    }
}

/// One node of an `a --> b` chain: declared the first time it is seen, inside the open subgraph.
fn chain_node(d: &mut Diagram, p: &str, sub: Option<usize>, home: &mut HashMap<String, usize>) -> String {
    let (id, kind, name) = node_ref(p);
    match d.nodes.iter_mut().find(|n| n.id == id) {
        Some(n) => {
            if let Some(k) = kind {
                (n.kind, n.name) = (k, name);
            }
        }
        None => {
            if let Some(s) = sub {
                home.insert(id.clone(), s);
            }
            let name = if kind.is_some() { name } else { id.clone() };
            d.nodes.push(Node::new(id.clone(), kind.unwrap_or(Kind::Task), name));
        }
    }
    id
}

fn line_issue(es: String, en: String) -> crate::Issue {
    crate::Issue { severity: crate::Severity::Error, es, en }
}

/// Reads every line it understands; each one it does not is an issue with its line number.
pub fn parse_checked(text: &str) -> (Diagram, Vec<crate::Issue>) {
    let mut issues = Vec::new();
    let mut d = Diagram::default();
    let mut kinds: HashMap<String, String> = HashMap::new();
    let mut subs: Vec<Sub> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut home: HashMap<String, usize> = HashMap::new(); // node id -> subgraph it was first seen in
    let mut edges: Vec<(String, String, String, Arrow)> = Vec::new();
    let mut exprs: Vec<(String, String, String)> = Vec::new(); // node, time element, expression
    let mut conds: Vec<(String, String, String)> = Vec::new(); // source, target, condition
    let mut attrs: Vec<Vec<String>> = Vec::new(); // node id, then `Node::extras` words
    let mut defaults: Vec<Vec<String>> = Vec::new(); // source, target, and an association's direction
    let mut sizes: Vec<Vec<String>> = Vec::new(); // pool or lane id, width, height
    let mut opened_at: Vec<usize> = Vec::new();
    for (no, line) in text.lines().map(str::trim).enumerate() {
        let no = no + 1;
        meta_line(line, "%% bpmn-expr:", &mut exprs);
        meta_line(line, "%% bpmn-cond:", &mut conds);
        words_line(line, "%% bpmn-attr:", &mut attrs);
        words_line(line, "%% bpmn-default:", &mut defaults);
        words_line(line, "%% bpmn-direction:", &mut defaults);
        words_line(line, "%% bpmn-size:", &mut sizes);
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
            opened_at.push(no);
            continue;
        }
        if line == "end" {
            if open.pop().is_none() {
                issues.push(line_issue(
                    format!("línea {no}: `end` sin un `subgraph` que cerrar"),
                    format!("line {no}: `end` with no `subgraph` to close"),
                ));
            }
            opened_at.pop();
            continue;
        }
        if is_noise(line) {
            continue;
        }
        let (parts, labels) = split_chain(line);
        // Every end needs an id: `a -->|x|"y"| b` would otherwise make a node without one.
        if parts.iter().all(|p| p.is_empty()) || parts.iter().any(|p| !p.is_empty() && node_ref(p).0.is_empty()) {
            issues.push(line_issue(format!("línea {no}: no se entiende «{line}»"), format!("line {no}: cannot read “{line}”")));
            continue;
        }
        let ids: Vec<String> =
            parts.iter().filter(|p| !p.is_empty()).map(|p| chain_node(&mut d, p, open.last().copied(), &mut home)).collect();
        for (w, (name, dotted)) in ids.windows(2).zip(labels) {
            edges.push((w[0].clone(), w[1].clone(), name, dotted));
        }
    }

    for (k, no) in opened_at.iter().enumerate() {
        let id = open.get(k).map(|&i| subs[i].id.as_str()).unwrap_or_default();
        issues.push(line_issue(
            format!("línea {no}: al `subgraph {id}` le falta su `end`"),
            format!("line {no}: `subgraph {id}` is missing its `end`"),
        ));
    }
    assign_subgraphs(&mut d, &subs, &kinds, &mut home);
    for (a, b, name, arrow) in edges {
        let id = match d.connect(&a, &b, &name, arrow == Arrow::Dotted) {
            Ok(id) => id,
            Err(e) => {
                let (es, en) = (crate::Says::in_lang(&e, crate::Lang::Es), crate::Says::in_lang(&e, crate::Lang::En));
                issues.push(line_issue(format!("{a} → {b}: {es}"), format!("{a} → {b}: {en}")));
                continue;
            }
        };
        if arrow == Arrow::Link
            && let Some(f) = d.flows.iter_mut().find(|f| f.id == id)
        {
            (f.association, f.message) = (true, false);
        }
    }
    for (id, time, expr) in exprs {
        if let Some(n) = d.nodes.iter_mut().find(|n| n.id == id) {
            (n.expr, n.time) = (expr, crate::TimeKind::from_tag(&time));
        }
    }
    for (s, t, cond) in conds {
        if let Some(f) = d.flows.iter_mut().find(|f| f.source == s && f.target == t && f.condition.is_empty()) {
            f.condition = cond;
        }
    }
    apply_attrs(&mut d, &attrs, &defaults, &sizes);
    (d, issues)
}

fn apply_attrs(d: &mut Diagram, attrs: &[Vec<String>], defaults: &[Vec<String>], sizes: &[Vec<String>]) {
    for w in sizes.iter().filter(|w| w.len() == 3) {
        let num = |s: &str| s.parse::<f64>().ok();
        if let Some(p) = d.pools.iter_mut().find(|p| p.id == w[0]) {
            (p.w, p.h) = (num(&w[1]), num(&w[2]));
        } else if let Some(l) = d.lanes.iter_mut().find(|l| l.id == w[0]) {
            l.h = num(&w[2]);
        }
    }
    for words in attrs {
        if let Some(n) = words.first().and_then(|id| d.nodes.iter_mut().find(|n| &n.id == id)) {
            words[1..].iter().for_each(|w| n.apply_extra(w));
        }
    }
    for st in defaults.iter().filter(|w| w.len() == 2) {
        if let Some(f) = d.flows.iter_mut().find(|f| f.source == st[0] && f.target == st[1] && f.is_sequence()) {
            f.default = true;
        }
    }
    for st in defaults.iter().filter(|w| w.len() == 3) {
        if let Some(f) = d.flows.iter_mut().find(|f| f.source == st[0] && f.target == st[1] && f.association) {
            f.direction = crate::Direction::from_tag(&st[2]);
        }
    }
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

    /// Found by fuzzing: an arrow with two labels made a node with an empty id, and what was
    /// written from it could not be read back.
    #[test]
    fn an_end_without_an_id_is_an_error() {
        let (d, issues) = parse_checked("flowchart LR\n  g -->|\"sí\"|\"no\"| r\n  a --> b");
        assert!(d.nodes.iter().all(|n| !n.id.is_empty()));
        assert_eq!(issues.len(), 1, "{issues:?}");
        parse(&write(&d)).unwrap();
    }
}
