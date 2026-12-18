//! bpmn-craft core: one canonical BPMN model, converters per app, and the tool registry
//! that the CLI, the MCP server and the desktop app all share.

pub mod bpmn;
pub mod excalidraw;
pub mod mermaid;
pub mod n8n;
pub mod svg;
pub mod tools;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    StartEvent,
    EndEvent,
    IntermediateThrowEvent,
    IntermediateCatchEvent,
    Task,
    UserTask,
    ServiceTask,
    ScriptTask,
    ManualTask,
    SendTask,
    ReceiveTask,
    BusinessRuleTask,
    CallActivity,
    SubProcess,
    ExclusiveGateway,
    ParallelGateway,
    InclusiveGateway,
    EventBasedGateway,
}

impl Kind {
    pub const ALL: [Kind; 18] = [
        Kind::StartEvent,
        Kind::EndEvent,
        Kind::IntermediateThrowEvent,
        Kind::IntermediateCatchEvent,
        Kind::Task,
        Kind::UserTask,
        Kind::ServiceTask,
        Kind::ScriptTask,
        Kind::ManualTask,
        Kind::SendTask,
        Kind::ReceiveTask,
        Kind::BusinessRuleTask,
        Kind::CallActivity,
        Kind::SubProcess,
        Kind::ExclusiveGateway,
        Kind::ParallelGateway,
        Kind::InclusiveGateway,
        Kind::EventBasedGateway,
    ];

    /// The BPMN 2.0 element name, e.g. `userTask`.
    pub fn tag(self) -> &'static str {
        match self {
            Kind::StartEvent => "startEvent",
            Kind::EndEvent => "endEvent",
            Kind::IntermediateThrowEvent => "intermediateThrowEvent",
            Kind::IntermediateCatchEvent => "intermediateCatchEvent",
            Kind::Task => "task",
            Kind::UserTask => "userTask",
            Kind::ServiceTask => "serviceTask",
            Kind::ScriptTask => "scriptTask",
            Kind::ManualTask => "manualTask",
            Kind::SendTask => "sendTask",
            Kind::ReceiveTask => "receiveTask",
            Kind::BusinessRuleTask => "businessRuleTask",
            Kind::CallActivity => "callActivity",
            Kind::SubProcess => "subProcess",
            Kind::ExclusiveGateway => "exclusiveGateway",
            Kind::ParallelGateway => "parallelGateway",
            Kind::InclusiveGateway => "inclusiveGateway",
            Kind::EventBasedGateway => "eventBasedGateway",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.tag() == tag)
    }

    pub fn is_event(self) -> bool {
        matches!(
            self,
            Kind::StartEvent | Kind::EndEvent | Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent
        )
    }

    pub fn is_gateway(self) -> bool {
        matches!(
            self,
            Kind::ExclusiveGateway | Kind::ParallelGateway | Kind::InclusiveGateway | Kind::EventBasedGateway
        )
    }

    /// The small symbol drawn in a task's corner, as BPMN modelers do.
    pub fn marker(self) -> &'static str {
        match self {
            Kind::UserTask => "👤",
            Kind::ServiceTask => "⚙",
            Kind::ScriptTask => "📜",
            Kind::ManualTask => "✋",
            Kind::SendTask => "✉",
            Kind::ReceiveTask => "📨",
            Kind::BusinessRuleTask => "📋",
            _ => "",
        }
    }

    /// Default shape size, as BPMN modelers draw it.
    pub fn size(self) -> (f64, f64) {
        if self.is_event() {
            (36.0, 36.0)
        } else if self.is_gateway() {
            (50.0, 50.0)
        } else {
            (100.0, 80.0)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub kind: Kind,
    #[serde(default)]
    pub name: String,
    /// Top-left position; `None` means "not placed yet", `layout` fills it in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

impl Node {
    pub fn center(&self) -> (f64, f64) {
        let (w, h) = self.kind.size();
        (self.x.unwrap_or(0.0) + w / 2.0, self.y.unwrap_or(0.0) + h / 2.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flow {
    pub id: String,
    pub source: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Diagram {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub flows: Vec<Flow>,
    /// BPMN elements found on import that this model does not carry (lanes, pools,
    /// data objects…). Saving the diagram back would drop them, so writers refuse.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsupported: Vec<String>,
}

impl Diagram {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// A fresh id with the given prefix, unique among nodes and flows.
    pub fn fresh_id(&self, prefix: &str) -> String {
        (1..)
            .map(|i| format!("{prefix}_{i}"))
            .find(|id| self.node(id).is_none() && self.flows.iter().all(|f| &f.id != id))
            .expect("unbounded range")
    }

    pub fn add_flow(&mut self, source: &str, target: &str, name: &str) -> Result<String> {
        for end in [source, target] {
            if self.node(end).is_none() {
                bail!("no node with id `{end}`");
            }
        }
        let id = self.fresh_id("Flow");
        self.flows.push(Flow { id: id.clone(), source: source.into(), target: target.into(), name: name.into() });
        Ok(id)
    }

    /// Adds a node. With `after = (source, label)` it is connected from `source` and placed to
    /// its right, below any branches `source` already has.
    pub fn add_node(&mut self, kind: Kind, name: &str, id: Option<&str>, after: Option<(&str, &str)>) -> Result<String> {
        let tag = kind.tag();
        let id = id.map(String::from).unwrap_or_else(|| self.fresh_id(&(tag[..1].to_uppercase() + &tag[1..])));
        if self.node(&id).is_some() || self.flows.iter().any(|f| f.id == id) {
            bail!("id `{id}` already exists");
        }
        let mut n = Node { id: id.clone(), kind, name: name.into(), x: None, y: None };
        if let Some((prev, _)) = after {
            let pn = self.node(prev).ok_or_else(|| anyhow::anyhow!("no node `{prev}`"))?;
            let (cx, cy) = pn.center();
            let branches = self.flows.iter().filter(|f| f.source == prev).count() as f64;
            n.x = Some(cx + pn.kind.size().0 / 2.0 + 60.0);
            n.y = Some(cy - kind.size().1 / 2.0 + branches * 120.0);
        }
        self.nodes.push(n);
        if let Some((prev, label)) = after {
            self.add_flow(prev, &id, label)?;
        }
        Ok(id)
    }

    pub fn update_node(&mut self, id: &str, name: Option<&str>, kind: Option<Kind>) -> Result<()> {
        let n = self.nodes.iter_mut().find(|n| n.id == id).ok_or_else(|| anyhow::anyhow!("no node `{id}`"))?;
        if let Some(name) = name {
            n.name = name.into();
        }
        if let Some(k) = kind {
            n.kind = k;
        }
        Ok(())
    }

    /// Removes a node and every flow touching it.
    pub fn remove_node(&mut self, id: &str) -> Result<()> {
        let before = self.nodes.len();
        self.nodes.retain(|n| n.id != id);
        if self.nodes.len() == before {
            bail!("no node `{id}`");
        }
        self.flows.retain(|f| f.source != id && f.target != id);
        Ok(())
    }

    pub fn remove_flow(&mut self, id: &str) -> Result<()> {
        let before = self.flows.len();
        self.flows.retain(|f| f.id != id);
        if self.flows.len() == before {
            bail!("no flow `{id}`");
        }
        Ok(())
    }

    /// Waypoints of a flow: out of the source's right edge, into the target's left edge, with
    /// an elbow when they sit on different rows. Every renderer draws flows with this.
    pub fn route(&self, f: &Flow) -> Option<Vec<(f64, f64)>> {
        let (s, t) = (self.node(&f.source)?, self.node(&f.target)?);
        let ((sx, sy), (tx, ty)) = (s.center(), t.center());
        let (sx, tx) = (sx + s.kind.size().0 / 2.0, tx - t.kind.size().0 / 2.0);
        if (sy - ty).abs() < 1.0 && tx > sx {
            return Some(vec![(sx, sy), (tx, ty)]);
        }
        if tx > sx + 20.0 {
            let mid = (sx + tx) / 2.0;
            return Some(vec![(sx, sy), (mid, sy), (mid, ty), (tx, ty)]);
        }
        // Backwards (a loop): go out right, around below both shapes, and in from the left.
        let below = sy.max(ty) + s.kind.size().1.max(t.kind.size().1) / 2.0 + 30.0;
        Some(vec![(sx, sy), (sx + 20.0, sy), (sx + 20.0, below), (tx - 20.0, below), (tx - 20.0, ty), (tx, ty)])
    }

    /// Places nodes that have no position: left-to-right layers by longest path from the
    /// starts, one row per node in a layer. Placed nodes keep their positions.
    pub fn layout(&mut self) {
        self.layout_where(|n| n.x.is_none() || n.y.is_none());
    }

    /// Re-places every node.
    pub fn relayout(&mut self) {
        self.layout_where(|_| true);
    }

    fn layout_where(&mut self, pick: impl Fn(&Node) -> bool) {
        let idx: HashMap<&str, usize> = self.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
        let mut indeg = vec![0usize; self.nodes.len()];
        let mut out = vec![Vec::new(); self.nodes.len()];
        for f in &self.flows {
            if let (Some(&s), Some(&t)) = (idx.get(f.source.as_str()), idx.get(f.target.as_str())) {
                out[s].push(t);
                indeg[t] += 1;
            }
        }
        // Longest-path layering over the DAG; back edges (loops) are ignored by visiting
        // each node once in Kahn order, then any leftover cycle members get layer 0.
        let mut layer = vec![0usize; self.nodes.len()];
        let mut q: VecDeque<usize> = (0..self.nodes.len()).filter(|&i| indeg[i] == 0).collect();
        let mut seen = vec![false; self.nodes.len()];
        let mut left = indeg.clone();
        while let Some(i) = q.pop_front() {
            seen[i] = true;
            for &t in &out[i] {
                layer[t] = layer[t].max(layer[i] + 1);
                left[t] -= 1;
                if left[t] == 0 {
                    q.push_back(t);
                }
            }
        }
        // Cycle members: put each one after its furthest already-placed predecessor.
        for i in 0..self.nodes.len() {
            if !seen[i] {
                for (s, outs) in out.iter().enumerate() {
                    if seen[s] && outs.contains(&i) {
                        layer[i] = layer[i].max(layer[s] + 1);
                    }
                }
            }
        }
        let mut row = HashMap::<usize, usize>::new();
        for (i, n) in self.nodes.iter_mut().enumerate() {
            if !pick(n) {
                continue;
            }
            let r = row.entry(layer[i]).or_default();
            let (w, h) = n.kind.size();
            // Centre each shape in a 150x120 cell so mixed sizes line up.
            n.x = Some(100.0 + layer[i] as f64 * 150.0 + (100.0 - w) / 2.0);
            n.y = Some(100.0 + *r as f64 * 120.0 + (80.0 - h) / 2.0);
            *r += 1;
        }
    }

    /// Structural problems a modeler would flag. Empty means clean.
    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for n in &self.nodes {
            if !seen.insert(&n.id) {
                issues.push(format!("duplicate id `{}`", n.id));
            }
        }
        if !self.nodes.iter().any(|n| n.kind == Kind::StartEvent) {
            issues.push("no start event".into());
        }
        if !self.nodes.iter().any(|n| n.kind == Kind::EndEvent) {
            issues.push("no end event".into());
        }
        for f in &self.flows {
            for end in [&f.source, &f.target] {
                if self.node(end).is_none() {
                    issues.push(format!("flow `{}` points at missing node `{end}`", f.id));
                }
            }
        }
        for n in &self.nodes {
            let ins = self.flows.iter().filter(|f| f.target == n.id).count();
            let outs = self.flows.iter().filter(|f| f.source == n.id).count();
            if n.kind != Kind::StartEvent && ins == 0 {
                issues.push(format!("`{}` has no incoming flow", n.id));
            }
            if n.kind != Kind::EndEvent && outs == 0 {
                issues.push(format!("`{}` has no outgoing flow", n.id));
            }
            if n.kind.is_gateway() && ins < 2 && outs < 2 {
                issues.push(format!("gateway `{}` neither splits nor joins", n.id));
            }
        }
        issues
    }
}

/// The formats this build reads and writes, by file extension.
pub const FORMATS: &[(&str, &str)] = &[
    ("bpmn", "BPMN 2.0 XML (Bizagi, Camunda, Flowable, bpmn.io, Signavio…)"),
    ("mmd", "Mermaid flowchart"),
    ("excalidraw", "Excalidraw scene"),
    ("n8n.json", "n8n workflow"),
    ("json", "bpmn-craft model (JSON)"),
    ("svg", "SVG image (export only)"),
];

fn format_of(path: &Path) -> Result<&'static str> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_ascii_lowercase();
    // Longest suffix first so `x.n8n.json` is n8n, not plain JSON.
    let mut fmts: Vec<_> = FORMATS.iter().map(|(e, _)| *e).collect();
    fmts.sort_by_key(|e| std::cmp::Reverse(e.len()));
    fmts.into_iter()
        .find(|e| name.ends_with(&format!(".{e}")) || (*e == "bpmn" && name.ends_with(".xml")) || (*e == "mmd" && name.ends_with(".mermaid")))
        .ok_or_else(|| anyhow::anyhow!("unknown format for `{name}`; supported: {}", FORMATS.iter().map(|f| f.0).collect::<Vec<_>>().join(", ")))
}

pub fn parse(path: &Path, text: &str) -> Result<Diagram> {
    let mut d = match format_of(path)? {
        "bpmn" => bpmn::parse(text)?,
        "mmd" => mermaid::parse(text)?,
        "excalidraw" => excalidraw::parse(text)?,
        "n8n.json" => n8n::parse(text)?,
        "svg" => bail!("SVG is export-only"),
        _ => serde_json::from_str(text)?,
    };
    d.layout();
    Ok(d)
}

pub fn render(path: &Path, d: &Diagram) -> Result<String> {
    let mut d = d.clone();
    d.layout();
    Ok(match format_of(path)? {
        "bpmn" => bpmn::write(&d),
        "mmd" => mermaid::write(&d),
        "excalidraw" => excalidraw::write(&d),
        "n8n.json" => n8n::write(&d),
        "svg" => svg::write(&d),
        _ => serde_json::to_string_pretty(&d)?,
    })
}

pub fn load(path: &Path) -> Result<Diagram> {
    let text = std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    parse(path, &text)
}

/// Writes `d` to `path` in the format its extension names.
pub fn save(path: &Path, d: &Diagram) -> Result<()> {
    std::fs::write(path, render(path, d)?)?;
    Ok(())
}

/// Refuses to edit a diagram that came from a file with elements this model would drop,
/// so an in-place edit never silently loses data. Converting to another file is allowed.
pub fn ensure_editable(d: &Diagram) -> Result<()> {
    if !d.unsupported.is_empty() {
        bail!(
            "refusing to edit in place: the file has elements bpmn-craft does not model yet ({}); saving would drop them. Save or convert it to a new file instead.",
            d.unsupported.join(", ")
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample() -> Diagram {
        let mut d = Diagram { name: "Order".into(), ..Default::default() };
        for (id, kind, name) in [
            ("start", Kind::StartEvent, "Order received"),
            ("check", Kind::UserTask, "Check stock"),
            ("gw", Kind::ExclusiveGateway, "In stock?"),
            ("ship", Kind::ServiceTask, "Ship"),
            ("cancel", Kind::Task, "Cancel"),
            ("end", Kind::EndEvent, "Done"),
        ] {
            d.nodes.push(Node { id: id.into(), kind, name: name.into(), x: None, y: None });
        }
        for (s, t, n) in [("start", "check", ""), ("check", "gw", ""), ("gw", "ship", "yes"), ("gw", "cancel", "no"), ("ship", "end", ""), ("cancel", "end", "")] {
            d.add_flow(s, t, n).unwrap();
        }
        d.layout();
        d
    }

    #[test]
    fn layout_puts_targets_right_of_sources() {
        let d = sample();
        for f in &d.flows {
            assert!(d.node(&f.source).unwrap().center().0 < d.node(&f.target).unwrap().center().0, "{f:?}");
        }
    }

    #[test]
    fn layout_survives_loops() {
        let mut d = sample();
        d.add_flow("cancel", "check", "retry").unwrap();
        d.relayout();
        assert!(d.nodes.iter().all(|n| n.x.is_some()));
    }

    #[test]
    fn validate_flags_dangling_nodes() {
        let mut d = sample();
        assert!(d.validate().is_empty(), "{:?}", d.validate());
        d.nodes.push(Node { id: "lost".into(), kind: Kind::Task, name: String::new(), x: None, y: None });
        assert!(d.validate().iter().any(|i| i.contains("lost")));
    }

    #[test]
    fn every_format_round_trips_structure() {
        let d = sample();
        for (ext, _) in FORMATS.iter().filter(|f| f.0 != "svg") {
            let p = Path::new("x").with_extension(ext);
            let back = parse(&p, &render(&p, &d).unwrap()).unwrap();
            assert_eq!(back.nodes.len(), d.nodes.len(), "{ext}");
            assert_eq!(back.flows.len(), d.flows.len(), "{ext}");
            let names = |d: &Diagram| {
                let mut v: Vec<_> = d.nodes.iter().map(|n| n.name.clone()).collect();
                v.sort();
                v
            };
            assert_eq!(names(&back), names(&d), "{ext}");
            assert!(back.nodes.iter().any(|n| n.kind == Kind::StartEvent), "{ext}");
            assert!(back.nodes.iter().any(|n| n.kind == Kind::EndEvent), "{ext}");
            assert!(back.nodes.iter().any(|n| n.kind.is_gateway()), "{ext}");
        }
    }
}
