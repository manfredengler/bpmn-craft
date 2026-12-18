//! Mermaid `flowchart`. Mermaid has no BPMN shapes, so kinds map to shapes:
//! start `((…))`, end `(((…)))`, gateway `{…}`, intermediate event `>…]`, subprocess `[[…]]`,
//! task `[…]`. The exact task or gateway type is kept in a `%% bpmn:` comment line so a
//! round trip through bpmn-craft keeps it; other tools ignore comments.

use crate::{Diagram, Kind, Node};
use anyhow::Result;

fn shape(n: &Node) -> (&'static str, &'static str) {
    match n.kind {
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

pub fn write(d: &Diagram) -> String {
    let mut out = String::from("flowchart LR\n");
    if !d.name.is_empty() {
        out += &format!("%% title: {}\n", d.name);
    }
    for n in &d.nodes {
        let (o, c) = shape(n);
        let name = if n.name.is_empty() { &n.id } else { &n.name };
        out += &format!("  {}{o}{}{c}\n", n.id, label(name));
        out += &format!("  %% bpmn: {} {}\n", n.id, n.kind.tag());
    }
    for f in &d.flows {
        if f.name.is_empty() {
            out += &format!("  {} --> {}\n", f.source, f.target);
        } else {
            out += &format!("  {} -->|{}| {}\n", f.source, label(&f.name), f.target);
        }
    }
    out
}

/// Splits `id<shape>` into id, opening bracket, and label.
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

pub fn parse(text: &str) -> Result<Diagram> {
    let mut d = Diagram::default();
    let mut kinds = std::collections::HashMap::new();
    let upsert = |d: &mut Diagram, s: &str| -> String {
        let (id, kind, name) = node_ref(s);
        match d.nodes.iter_mut().find(|n| n.id == id) {
            Some(n) => {
                if let Some(k) = kind {
                    n.kind = k;
                    n.name = name;
                }
            }
            None => d.nodes.push(Node { id: id.clone(), kind: kind.unwrap_or(Kind::Task), name: if kind.is_some() { name } else { id.clone() }, x: None, y: None }),
        }
        id
    };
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
        if line.is_empty() || line.starts_with("%%") || line.starts_with("flowchart") || line.starts_with("graph") || line.starts_with("classDef") || line.starts_with("class ") || line.starts_with("style ") || line == "end" || line.starts_with("subgraph") {
            continue;
        }
        // `a --> b -->|x| c` and `a -- x --> b`: split on arrows, carrying labels forward.
        let mut parts = Vec::new();
        let mut labels = Vec::new();
        let mut rest = line;
        while let Some(i) = rest.find("-->").or_else(|| rest.find("---")) {
            let (left, right) = rest.split_at(i);
            let right = &right[3..];
            // `a -- text --> b`: the text sits before the arrow.
            let (left, pre) = match left.find(" -- ") {
                Some(j) => (&left[..j], left[j + 4..].trim().to_string()),
                None => (left, String::new()),
            };
            parts.push(left.trim().to_string());
            let right = right.trim_start();
            if let Some(r) = right.strip_prefix('|') {
                let j = r.find('|').unwrap_or(r.len());
                labels.push(r[..j].trim().trim_matches('"').replace("#quot;", "\""));
                rest = r.get(j + 1..).unwrap_or("");
            } else {
                labels.push(pre);
                rest = right;
            }
        }
        parts.push(rest.trim().to_string());
        let ids: Vec<String> = parts.iter().filter(|p| !p.is_empty()).map(|p| upsert(&mut d, p)).collect();
        for (w, name) in ids.windows(2).zip(labels) {
            d.add_flow(&w[0], &w[1], &name)?;
        }
    }
    for n in &mut d.nodes {
        if let Some(k) = kinds.get(&n.id).and_then(|t| Kind::from_tag(t)) {
            n.kind = k;
        }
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
}
