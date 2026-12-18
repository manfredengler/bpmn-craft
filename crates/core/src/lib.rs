//! bpmn-craft core: one canonical BPMN model, converters per app, and the tool registry
//! that the CLI, the MCP server and the desktop app all share.

pub mod bpmn;
pub mod excalidraw;
pub mod geom;
pub use geom::Rect;
pub mod mermaid;
pub mod n8n;
pub mod svg;
pub mod tools;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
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
        matches!(self, Kind::StartEvent | Kind::EndEvent | Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent)
    }

    pub fn is_gateway(self) -> bool {
        matches!(self, Kind::ExclusiveGateway | Kind::ParallelGateway | Kind::InclusiveGateway | Kind::EventBasedGateway)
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
    /// Top-left position; `None` means "not placed yet", `layout` fills it in. For an
    /// expanded subprocess the drawn box comes from its children instead (`Diagram::rect`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    /// Pool this node belongs to. Only set on top-level nodes; children of a subprocess
    /// belong where their subprocess does (`Diagram::pool_of`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool: Option<String>,
    /// Lane inside the pool, likewise only on top-level nodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane: Option<String>,
    /// The subprocess this node is drawn inside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}

impl Node {
    pub fn new(id: impl Into<String>, kind: Kind, name: impl Into<String>) -> Self {
        Node { id: id.into(), kind, name: name.into(), x: None, y: None, pool: None, lane: None, parent: None }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flow {
    pub id: String,
    pub source: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A message flow between pools rather than a sequence flow inside one. Its ends may be
    /// nodes or pools.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub message: bool,
}

/// A participant: one process, drawn as a horizontal pool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pool {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub pool: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Diagram {
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pools: Vec<Pool>,
    /// In drawing order, top to bottom within each pool.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<Lane>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub flows: Vec<Flow>,
    /// BPMN elements found on import that this model does not carry (data objects, text
    /// annotations…). Saving over the source would drop them, so in-place edits refuse.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsupported: Vec<String>,
}

fn missing(what: &str, id: &str) -> anyhow::Error {
    anyhow::anyhow!("no {what} `{id}`")
}

impl Diagram {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    fn node_mut(&mut self, id: &str) -> Result<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id).ok_or_else(|| missing("node", id))
    }

    pub fn pool(&self, id: &str) -> Option<&Pool> {
        self.pools.iter().find(|p| p.id == id)
    }

    pub fn lane(&self, id: &str) -> Option<&Lane> {
        self.lanes.iter().find(|l| l.id == id)
    }

    fn id_taken(&self, id: &str) -> bool {
        self.node(id).is_some() || self.flows.iter().any(|f| f.id == id) || self.pool(id).is_some() || self.lane(id).is_some()
    }

    /// A fresh id with the given prefix, unique across the diagram.
    pub fn fresh_id(&self, prefix: &str) -> String {
        (1..).map(|i| format!("{prefix}_{i}")).find(|id| !self.id_taken(id)).expect("unbounded range")
    }

    /// Connects two nodes with a sequence flow.
    pub fn add_flow(&mut self, source: &str, target: &str, name: &str) -> Result<String> {
        self.connect(source, target, name, false)
    }

    /// Connects two ends. Message flows may also start or end at a pool.
    pub fn connect(&mut self, source: &str, target: &str, name: &str, message: bool) -> Result<String> {
        for end in [source, target] {
            if self.node(end).is_none() && !(message && self.pool(end).is_some()) {
                bail!("no node with id `{end}`");
            }
        }
        let id = self.fresh_id(if message { "MessageFlow" } else { "Flow" });
        self.flows.push(Flow { id: id.clone(), source: source.into(), target: target.into(), name: name.into(), message });
        Ok(id)
    }

    /// Adds a node. With `after = (source, label)` it is connected from `source`, placed to
    /// its right below any branches `source` already has, and put in the same pool, lane
    /// and subprocess.
    pub fn add_node(&mut self, kind: Kind, name: &str, id: Option<&str>, after: Option<(&str, &str)>) -> Result<String> {
        let tag = kind.tag();
        let id = id.map(String::from).unwrap_or_else(|| self.fresh_id(&(tag[..1].to_uppercase() + &tag[1..])));
        if self.id_taken(&id) {
            bail!("id `{id}` already exists");
        }
        let mut n = Node::new(id.clone(), kind, name);
        if let Some((prev, _)) = after {
            let pn = self.node(prev).ok_or_else(|| missing("node", prev))?;
            let r = self.rect(pn);
            let branches = self.flows.iter().filter(|f| f.source == prev && !f.message).count() as f64;
            n.x = Some(r.right() + 60.0);
            n.y = Some(r.center().1 - kind.size().1 / 2.0 + branches * 120.0);
            (n.pool, n.lane, n.parent) = (pn.pool.clone(), pn.lane.clone(), pn.parent.clone());
        } else if let Some(p) = self.pools.first() {
            // With pools, every node lives in one: default to the first pool and lane.
            n.pool = Some(p.id.clone());
            n.lane = self.lanes.iter().find(|l| l.pool == p.id).map(|l| l.id.clone());
        }
        self.nodes.push(n);
        if let Some((prev, label)) = after {
            self.add_flow(prev, &id, label)?;
        }
        Ok(id)
    }

    pub fn update_node(&mut self, id: &str, name: Option<&str>, kind: Option<Kind>) -> Result<()> {
        let has_children = self.is_expanded(id);
        let n = self.node_mut(id)?;
        if let Some(k) = kind {
            if has_children && k != Kind::SubProcess {
                bail!("`{id}` has nodes inside; move or remove them before changing its type");
            }
            n.kind = k;
        }
        if let Some(name) = name {
            n.name = name.into();
        }
        Ok(())
    }

    /// Renames a node, flow, pool or lane.
    pub fn rename(&mut self, id: &str, name: &str) -> Result<()> {
        if let Some(n) = self.nodes.iter_mut().find(|n| n.id == id) {
            n.name = name.into();
        } else if let Some(f) = self.flows.iter_mut().find(|f| f.id == id) {
            f.name = name.into();
        } else if let Some(p) = self.pools.iter_mut().find(|p| p.id == id) {
            p.name = name.into();
        } else if let Some(l) = self.lanes.iter_mut().find(|l| l.id == id) {
            l.name = name.into();
        } else {
            bail!("nothing with id `{id}`");
        }
        Ok(())
    }

    /// Moves a node into a lane, a pool, a subprocess, or (with `None`) out of all of them.
    pub fn place_in(&mut self, id: &str, container: Option<&str>) -> Result<()> {
        self.node(id).ok_or_else(|| missing("node", id))?;
        let (pool, lane, parent) = match container {
            None => (None, None, None),
            Some(c) if self.lane(c).is_some() => (self.lane(c).map(|l| l.pool.clone()), Some(c.to_string()), None),
            Some(c) if self.pool(c).is_some() => {
                if self.lanes.iter().any(|l| l.pool == c) {
                    bail!("pool `{c}` has lanes: put `{id}` in one of them");
                }
                (Some(c.to_string()), None, None)
            }
            Some(c) => {
                let sp = self.node(c).ok_or_else(|| anyhow::anyhow!("no lane, pool or subprocess `{c}`"))?;
                if sp.kind != Kind::SubProcess {
                    bail!("`{c}` is not a subprocess");
                }
                // Not into itself or anything inside it.
                let mut at = Some(sp);
                while let Some(n) = at {
                    if n.id == id {
                        bail!("`{id}` cannot go inside itself");
                    }
                    at = n.parent.as_deref().and_then(|p| self.node(p));
                }
                (None, None, Some(c.to_string()))
            }
        };
        let n = self.node_mut(id)?;
        (n.pool, n.lane, n.parent) = (pool, lane, parent);
        Ok(())
    }

    /// Adds a pool. The first pool takes in every node that is in none.
    pub fn add_pool(&mut self, name: &str) -> String {
        let id = self.fresh_id("Participant");
        let first = self.pools.is_empty();
        self.pools.push(Pool { id: id.clone(), name: name.into() });
        if first {
            for n in self.nodes.iter_mut().filter(|n| n.parent.is_none()) {
                n.pool = Some(id.clone());
            }
        }
        id
    }

    /// Adds a lane to `pool` (default: the first pool, created if there is none). A pool's
    /// first lane takes in every node already in the pool.
    pub fn add_lane(&mut self, name: &str, pool: Option<&str>) -> Result<String> {
        let pool = match pool {
            Some(p) => self.pool(p).ok_or_else(|| missing("pool", p))?.id.clone(),
            None => match self.pools.first() {
                Some(p) => p.id.clone(),
                None => {
                    let n = if self.name.is_empty() { "Proceso".to_string() } else { self.name.clone() };
                    self.add_pool(&n)
                }
            },
        };
        let id = self.fresh_id("Lane");
        let first = !self.lanes.iter().any(|l| l.pool == pool);
        // Keep a pool's lanes together, in order.
        let at = self.lanes.iter().rposition(|l| l.pool == pool).map_or(self.lanes.len(), |i| i + 1);
        self.lanes.insert(at, Lane { id: id.clone(), name: name.into(), pool: pool.clone() });
        if first {
            for n in self.nodes.iter_mut().filter(|n| n.parent.is_none() && n.pool.as_deref() == Some(&pool)) {
                n.lane = Some(id.clone());
            }
        }
        Ok(id)
    }

    /// Removes a pool or lane. Its nodes stay: a removed lane's go to the pool's first
    /// remaining lane; a removed pool's leave every pool, and its lanes go with it.
    pub fn remove_container(&mut self, id: &str) -> Result<()> {
        if let Some(l) = self.lane(id).cloned() {
            self.lanes.retain(|x| x.id != id);
            let next = self.lanes.iter().find(|x| x.pool == l.pool).map(|x| x.id.clone());
            for n in self.nodes.iter_mut().filter(|n| n.lane.as_deref() == Some(id)) {
                n.lane = next.clone();
                n.pool = Some(l.pool.clone());
            }
        } else if self.pool(id).is_some() {
            self.pools.retain(|p| p.id != id);
            self.lanes.retain(|l| l.pool != id);
            let lanes: Vec<String> = self.lanes.iter().map(|l| l.id.clone()).collect();
            for n in &mut self.nodes {
                if n.pool.as_deref() == Some(id) || n.lane.as_ref().is_some_and(|l| !lanes.contains(l)) {
                    (n.pool, n.lane) = (None, None);
                }
            }
            self.flows.retain(|f| f.source != id && f.target != id);
        } else {
            bail!("no pool or lane `{id}`");
        }
        Ok(())
    }

    /// Removes a node, everything inside it, and every flow touching them.
    pub fn remove_node(&mut self, id: &str) -> Result<()> {
        self.node(id).ok_or_else(|| missing("node", id))?;
        let mut gone = vec![id.to_string()];
        let mut i = 0;
        while i < gone.len() {
            let kids: Vec<String> = self.children(&gone[i]).map(|n| n.id.clone()).collect();
            gone.extend(kids);
            i += 1;
        }
        self.nodes.retain(|n| !gone.contains(&n.id));
        self.flows.retain(|f| !gone.contains(&f.source) && !gone.contains(&f.target));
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

    /// Moves a node by (dx, dy), and everything inside it.
    pub fn translate(&mut self, id: &str, dx: f64, dy: f64) {
        let mut todo = vec![id.to_string()];
        let mut seen = std::collections::HashSet::new();
        while let Some(cur) = todo.pop() {
            if !seen.insert(cur.clone()) {
                continue;
            }
            todo.extend(self.children(&cur).map(|n| n.id.clone()));
            if let Some(n) = self.nodes.iter_mut().find(|n| n.id == cur) {
                n.x = Some(n.x.unwrap_or(0.0) + dx);
                n.y = Some(n.y.unwrap_or(0.0) + dy);
            }
        }
    }

    /// Structural problems a modeler would flag. Empty means clean.
    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for id in self.nodes.iter().map(|n| &n.id).chain(self.pools.iter().map(|p| &p.id)).chain(self.lanes.iter().map(|l| &l.id)) {
            if !seen.insert(id) {
                issues.push(format!("duplicate id `{id}`"));
            }
        }
        if !self.nodes.iter().any(|n| n.kind == Kind::StartEvent) {
            issues.push("no start event".into());
        }
        if !self.nodes.iter().any(|n| n.kind == Kind::EndEvent) {
            issues.push("no end event".into());
        }
        for l in &self.lanes {
            if self.pool(&l.pool).is_none() {
                issues.push(format!("lane `{}` is in missing pool `{}`", l.id, l.pool));
            }
        }
        for f in &self.flows {
            let ends: Vec<Option<&Node>> = [&f.source, &f.target].iter().map(|e| self.node(e)).collect();
            for (end, n) in [&f.source, &f.target].iter().zip(&ends) {
                if n.is_none() && !(f.message && self.pool(end).is_some()) {
                    issues.push(format!("flow `{}` points at missing node `{end}`", f.id));
                }
            }
            let pool = |e: &str| -> Option<String> { self.node(e).map_or(Some(e), |n| self.pool_of(n)).map(String::from) };
            if f.message {
                if !self.pools.is_empty() && pool(&f.source) == pool(&f.target) {
                    issues.push(format!("message flow `{}` stays inside one pool; use a sequence flow", f.id));
                }
            } else if let (Some(s), Some(t)) = (ends[0], ends[1]) {
                if self.pool_of(s) != self.pool_of(t) {
                    issues.push(format!("sequence flow `{}` crosses pools; use a message flow", f.id));
                }
                if s.parent != t.parent {
                    issues.push(format!("sequence flow `{}` crosses a subprocess border", f.id));
                }
            }
        }
        for n in &self.nodes {
            if let Some(p) = &n.parent
                && self.node(p).is_none_or(|p| p.kind != Kind::SubProcess)
            {
                issues.push(format!("`{}` is inside `{p}`, which is not a subprocess", n.id));
            }
            if n.parent.is_none() && !self.pools.is_empty() {
                match self.pool_of(n) {
                    None => issues.push(format!("`{}` is outside every pool", n.id)),
                    Some(p) if self.lane_of(n).is_none() && self.lanes.iter().any(|l| l.pool == p) => {
                        issues.push(format!("`{}` is in pool `{p}` but in none of its lanes", n.id))
                    }
                    _ => {}
                }
            }
            let seq = |f: &&Flow| !f.message;
            let ins = self.flows.iter().filter(seq).filter(|f| f.target == n.id).count();
            let outs = self.flows.iter().filter(seq).filter(|f| f.source == n.id).count();
            // Inside a subprocess, flow starts and ends at its own start/end events.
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
        .find(|e| {
            name.ends_with(&format!(".{e}")) || (*e == "bpmn" && name.ends_with(".xml")) || (*e == "mmd" && name.ends_with(".mermaid"))
        })
        .ok_or_else(|| {
            anyhow::anyhow!("unknown format for `{name}`; supported: {}", FORMATS.iter().map(|f| f.0).collect::<Vec<_>>().join(", "))
        })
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
            d.nodes.push(Node::new(id, kind, name));
        }
        for (s, t, n) in [
            ("start", "check", ""),
            ("check", "gw", ""),
            ("gw", "ship", "yes"),
            ("gw", "cancel", "no"),
            ("ship", "end", ""),
            ("cancel", "end", ""),
        ] {
            d.add_flow(s, t, n).unwrap();
        }
        d.layout();
        d
    }

    #[test]
    fn layout_puts_targets_right_of_sources() {
        let d = sample();
        for f in &d.flows {
            assert!(d.center(d.node(&f.source).unwrap()).0 < d.center(d.node(&f.target).unwrap()).0, "{f:?}");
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
        d.nodes.push(Node::new("lost", Kind::Task, ""));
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

    #[test]
    fn every_format_keeps_lanes_and_subprocesses() {
        let mut d = bpmn::parse(bpmn::tests::BIZAGI_LIKE).unwrap();
        d.relayout();
        for (ext, _) in FORMATS.iter().filter(|f| f.0 != "svg") {
            let p = Path::new("x").with_extension(ext);
            let back = parse(&p, &render(&p, &d).unwrap()).unwrap();
            assert_eq!(back.lanes.iter().map(|l| &l.id).collect::<Vec<_>>(), d.lanes.iter().map(|l| &l.id).collect::<Vec<_>>(), "{ext}");
            for n in &d.nodes {
                let b = back.node(&n.id).unwrap_or_else(|| panic!("{ext}: lost {}", n.id));
                assert_eq!((&b.lane, &b.parent), (&n.lane, &n.parent), "{ext}: {}", n.id);
            }
        }
    }

    #[test]
    fn lanes_absorb_nodes_and_placement_rejects_cycles() {
        let mut d = sample();
        let l1 = d.add_lane("Ventas", None).unwrap();
        assert!(d.nodes.iter().all(|n| n.lane.as_deref() == Some(l1.as_str())));
        let l2 = d.add_lane("Bodega", None).unwrap();
        d.place_in("ship", Some(&l2)).unwrap();
        assert!(d.validate().is_empty(), "{:?}", d.validate());
        let sp = d.add_node(Kind::SubProcess, "Sub", None, None).unwrap();
        let inner = d.add_node(Kind::Task, "Inner", None, None).unwrap();
        d.place_in(&inner, Some(&sp)).unwrap();
        assert!(d.place_in(&sp, Some(&inner)).is_err());
        assert!(d.place_in(&sp, Some(&sp)).is_err());
        d.remove_node(&sp).unwrap();
        assert!(d.node(&inner).is_none());
        d.remove_container(&l2).unwrap();
        assert_eq!(d.node("ship").unwrap().lane.as_deref(), Some(l1.as_str()));
    }
}
