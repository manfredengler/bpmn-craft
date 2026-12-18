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
    /// Artifacts: not part of the sequence flow, linked by associations.
    // Same names as `tag()` (the tools list those), short forms accepted too.
    #[serde(rename = "dataObjectReference", alias = "dataObject")]
    DataObject,
    #[serde(rename = "dataStoreReference", alias = "dataStore")]
    DataStore,
    TextAnnotation,
}

impl Kind {
    pub const ALL: [Kind; 21] = [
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
        Kind::DataObject,
        Kind::DataStore,
        Kind::TextAnnotation,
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
            Kind::DataObject => "dataObjectReference",
            Kind::DataStore => "dataStoreReference",
            Kind::TextAnnotation => "textAnnotation",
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

    /// Data objects, data stores and text annotations: outside the sequence flow.
    pub fn is_artifact(self) -> bool {
        matches!(self, Kind::DataObject | Kind::DataStore | Kind::TextAnnotation)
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
        } else if self == Kind::DataObject {
            (36.0, 50.0)
        } else if self == Kind::DataStore {
            (50.0, 50.0)
        } else if self == Kind::TextAnnotation {
            (100.0, 40.0)
        } else {
            (100.0, 80.0)
        }
    }
}

/// What an event reacts to or causes (its BPMN `*EventDefinition`). No trigger: a plain event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    Message,
    Timer,
    Signal,
    Error,
    Conditional,
    Terminate,
}

impl Trigger {
    pub const ALL: [Trigger; 6] =
        [Trigger::Message, Trigger::Timer, Trigger::Signal, Trigger::Error, Trigger::Conditional, Trigger::Terminate];

    pub fn tag(self) -> &'static str {
        match self {
            Trigger::Message => "message",
            Trigger::Timer => "timer",
            Trigger::Signal => "signal",
            Trigger::Error => "error",
            Trigger::Conditional => "conditional",
            Trigger::Terminate => "terminate",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Trigger> {
        Trigger::ALL.into_iter().find(|t| t.tag() == tag)
    }

    /// The BPMN 2.0 element, e.g. `timerEventDefinition`.
    pub fn definition(self) -> String {
        format!("{}EventDefinition", self.tag())
    }

    /// The symbol drawn inside the event circle.
    pub fn marker(self) -> &'static str {
        match self {
            Trigger::Message => "✉",
            Trigger::Timer => "🕓",
            Trigger::Signal => "🔺",
            Trigger::Error => "⚡",
            Trigger::Conditional => "📄",
            Trigger::Terminate => "⚫",
        }
    }

    /// Whether BPMN 2.0 allows this trigger on that kind of event (event subprocesses aside).
    pub fn fits(self, kind: Kind) -> bool {
        use Trigger::*;
        match kind {
            Kind::StartEvent | Kind::IntermediateCatchEvent => matches!(self, Message | Timer | Signal | Conditional),
            Kind::IntermediateThrowEvent => matches!(self, Message | Signal),
            Kind::EndEvent => matches!(self, Message | Signal | Error | Terminate),
            _ => false,
        }
    }
}

/// Which BPMN element holds a timer's expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeKind {
    /// A moment, e.g. `2026-12-31T09:00:00Z`.
    Date,
    /// A wait, e.g. `PT15M`.
    Duration,
    /// A repetition, e.g. `R3/PT1H` or a cron line.
    Cycle,
}

impl TimeKind {
    pub const ALL: [TimeKind; 3] = [TimeKind::Duration, TimeKind::Date, TimeKind::Cycle];

    /// The BPMN element, e.g. `timeDuration`.
    pub fn tag(self) -> &'static str {
        match self {
            TimeKind::Date => "timeDate",
            TimeKind::Duration => "timeDuration",
            TimeKind::Cycle => "timeCycle",
        }
    }

    pub fn from_tag(tag: &str) -> Option<TimeKind> {
        TimeKind::ALL.into_iter().find(|k| k.tag() == tag || k.tag()[4..].eq_ignore_ascii_case(tag))
    }

    /// Best guess from ISO 8601: `P…` is a duration, `R…` or a cron line a cycle, else a date.
    pub fn guess(expr: &str) -> TimeKind {
        let e = expr.trim();
        if e.starts_with('P') {
            TimeKind::Duration
        } else if e.starts_with('R') || e.contains(' ') {
            TimeKind::Cycle
        } else {
            TimeKind::Date
        }
    }
}

/// Language of user-facing messages (validation). Spanish by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Es,
    En,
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
    /// Events only: timer, message… (`Trigger::fits` says which go on which event).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<Trigger>,
    /// A timer's time (`PT15M`) or a conditional event's condition. Empty: none given.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub expr: String,
    /// For a timer, which element `expr` goes in; `None` guesses from the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<TimeKind>,
}

impl Node {
    pub fn new(id: impl Into<String>, kind: Kind, name: impl Into<String>) -> Self {
        Node {
            id: id.into(),
            kind,
            name: name.into(),
            x: None,
            y: None,
            pool: None,
            lane: None,
            parent: None,
            event: None,
            expr: String::new(),
            time: None,
        }
    }

    /// The element a timer expression is written in.
    pub fn time_kind(&self) -> TimeKind {
        self.time.unwrap_or_else(|| TimeKind::guess(&self.expr))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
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
    /// A dotted link to or from a data object, data store or text annotation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub association: bool,
    /// A sequence flow's condition expression, e.g. `${amount > 1000}`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub condition: String,
}

impl Flow {
    /// A sequence flow: neither a message flow nor an association.
    pub fn is_sequence(&self) -> bool {
        !self.message && !self.association
    }
}

/// A participant: one process, drawn as a horizontal pool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pool {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lane {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub pool: String,
    /// The lane this one is nested in (BPMN `childLaneSet`). Only lanes without sublanes hold nodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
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

    /// Connects two ends. Message flows may also start or end at a pool. A link to or from a
    /// data object, data store or annotation is always an association.
    pub fn connect(&mut self, source: &str, target: &str, name: &str, message: bool) -> Result<String> {
        for end in [source, target] {
            if self.node(end).is_none() && !(message && self.pool(end).is_some()) {
                bail!("no node with id `{end}`");
            }
        }
        let association = [source, target].iter().any(|e| self.node(e).is_some_and(|n| n.kind.is_artifact()));
        let message = message && !association;
        let id = self.fresh_id(if association {
            "Association"
        } else if message {
            "MessageFlow"
        } else {
            "Flow"
        });
        self.flows.push(Flow {
            id: id.clone(),
            source: source.into(),
            target: target.into(),
            name: name.into(),
            message,
            association,
            ..Default::default()
        });
        Ok(id)
    }

    /// Sets a sequence flow's condition (empty clears it).
    pub fn set_condition(&mut self, id: &str, condition: &str) -> Result<()> {
        let f = self.flows.iter_mut().find(|f| f.id == id).ok_or_else(|| missing("flow", id))?;
        if !f.is_sequence() && !condition.is_empty() {
            bail!("only sequence flows have conditions");
        }
        f.condition = condition.into();
        Ok(())
    }

    /// Sets a timer's time or a conditional event's condition (empty clears it).
    pub fn set_expr(&mut self, id: &str, expr: &str, time: Option<TimeKind>) -> Result<()> {
        let n = self.node_mut(id)?;
        if !expr.is_empty() && !matches!(n.event, Some(Trigger::Timer | Trigger::Conditional)) {
            bail!("only timer and conditional events take an expression; set the event trigger first");
        }
        n.expr = expr.into();
        n.time = if n.event == Some(Trigger::Timer) { time } else { None };
        Ok(())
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
            let (w, h) = kind.size();
            if kind.is_artifact() {
                // Data and notes sit just above what they belong to, side by side.
                let linked = self.flows.iter().filter(|f| f.association && (f.source == prev || f.target == prev)).count() as f64;
                n.x = Some(r.center().0 - w / 2.0 + linked * (w + 20.0));
                n.y = Some(r.y - h - 40.0);
            } else {
                let branches = self.flows.iter().filter(|f| f.source == prev && f.is_sequence()).count() as f64;
                n.x = Some(r.right() + 60.0);
                n.y = Some(r.center().1 - h / 2.0 + branches * 120.0);
            }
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
        let linked = self.flows.iter().any(|f| f.source == id || f.target == id);
        let n = self.node_mut(id)?;
        if let Some(k) = kind {
            if has_children && k != Kind::SubProcess {
                bail!("`{id}` has nodes inside; move or remove them before changing its type");
            }
            if linked && k.is_artifact() != n.kind.is_artifact() {
                bail!("`{id}` is connected: a flow element cannot become a data object or annotation, or back");
            }
            n.kind = k;
            n.event = n.event.filter(|t| t.fits(k));
            if n.event.is_none() {
                (n.expr, n.time) = (String::new(), None);
            }
        }
        if let Some(name) = name {
            n.name = name.into();
        }
        Ok(())
    }

    /// Sets or clears what an event reacts to.
    pub fn set_event(&mut self, id: &str, event: Option<Trigger>) -> Result<()> {
        let n = self.node_mut(id)?;
        if let Some(t) = event
            && !t.fits(n.kind)
        {
            bail!("a {} cannot have a `{}` trigger", n.kind.tag(), t.tag());
        }
        if n.event != event {
            (n.expr, n.time) = (String::new(), None);
        }
        n.event = event;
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
            Some(c) if self.lane(c).is_some() => {
                if self.sublanes(c).next().is_some() {
                    bail!("lane `{c}` has sublanes: put `{id}` in one of them");
                }
                (self.lane(c).map(|l| l.pool.clone()), Some(c.to_string()), None)
            }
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
        self.lanes.insert(at, Lane { id: id.clone(), name: name.into(), pool: pool.clone(), parent: None });
        if first {
            for n in self.nodes.iter_mut().filter(|n| n.parent.is_none() && n.pool.as_deref() == Some(&pool)) {
                n.lane = Some(id.clone());
            }
        }
        Ok(id)
    }

    /// Lanes nested directly in `lane`.
    pub fn sublanes<'a>(&'a self, lane: &'a str) -> impl Iterator<Item = &'a Lane> + 'a {
        self.lanes.iter().filter(move |l| l.parent.as_deref() == Some(lane))
    }

    /// A pool's lanes top to bottom, each after its parent, with its nesting depth (1 = top level).
    pub fn lane_tree(&self, pool: &str) -> Vec<(&Lane, usize)> {
        fn walk<'a>(d: &'a Diagram, pool: &str, parent: Option<&str>, depth: usize, out: &mut Vec<(&'a Lane, usize)>) {
            for l in d.lanes.iter().filter(|l| l.pool == pool && l.parent.as_deref() == parent) {
                out.push((l, depth));
                if depth < 16 {
                    walk(d, pool, Some(&l.id), depth + 1, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self, pool, None, 1, &mut out);
        out
    }

    /// The lanes of a pool that hold nodes (those without sublanes), top to bottom.
    pub fn leaf_lanes(&self, pool: &str) -> Vec<&Lane> {
        self.lane_tree(pool).into_iter().map(|(l, _)| l).filter(|l| self.sublanes(&l.id).next().is_none()).collect()
    }

    /// Nests a new lane in `parent`. The first sublane takes in the parent's nodes.
    pub fn add_sublane(&mut self, name: &str, parent: &str) -> Result<String> {
        let p = self.lane(parent).ok_or_else(|| missing("lane", parent))?.clone();
        let id = self.fresh_id("Lane");
        let first = self.sublanes(parent).next().is_none();
        let at = self.lanes.iter().rposition(|l| l.pool == p.pool).map_or(self.lanes.len(), |i| i + 1);
        self.lanes.insert(at, Lane { id: id.clone(), name: name.into(), pool: p.pool.clone(), parent: Some(parent.into()) });
        if first {
            for n in self.nodes.iter_mut().filter(|n| n.lane.as_deref() == Some(parent)) {
                n.lane = Some(id.clone());
            }
        }
        Ok(id)
    }

    /// Removes a pool or lane. Its nodes stay: a removed lane's sublanes move up a level and its
    /// nodes go to the pool's first remaining lane; a removed pool's leave every pool, and its
    /// lanes go with it.
    pub fn remove_container(&mut self, id: &str) -> Result<()> {
        if let Some(l) = self.lane(id).cloned() {
            self.lanes.retain(|x| x.id != id);
            for x in self.lanes.iter_mut().filter(|x| x.parent.as_deref() == Some(id)) {
                x.parent = l.parent.clone();
            }
            let next = self.leaf_lanes(&l.pool).first().map(|x| x.id.clone());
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

    /// The nodes `ids` (with everything inside them) and the flows among them, as a diagram
    /// to paste elsewhere. Pools and lanes stay behind; nodes keep their ids for now.
    pub fn copy_of(&self, ids: &[String]) -> Diagram {
        let mut keep: Vec<String> = Vec::new();
        let mut todo: Vec<String> = ids.to_vec();
        while let Some(id) = todo.pop() {
            if keep.contains(&id) || self.node(&id).is_none() {
                continue;
            }
            todo.extend(self.children(&id).map(|n| n.id.clone()));
            keep.push(id);
        }
        let nodes: Vec<Node> = self.nodes.iter().filter(|n| keep.contains(&n.id)).cloned().collect();
        let flows = self.flows.iter().filter(|f| keep.contains(&f.source) && keep.contains(&f.target)).cloned().collect();
        Diagram { nodes, flows, ..Default::default() }
    }

    /// Adds a copy of `clip` moved by (dx, dy), with fresh ids. Copied nodes stay in their lane,
    /// pool or subprocess when this diagram has it. Returns the new top-level ids.
    pub fn paste(&mut self, clip: &Diagram, dx: f64, dy: f64) -> Vec<String> {
        let mut ids: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for n in &clip.nodes {
            let tag = n.kind.tag();
            let fresh = self.fresh_id(&(tag[..1].to_uppercase() + &tag[1..]));
            // Reserve it before the next fresh_id call.
            self.nodes.push(Node::new(fresh.clone(), n.kind, ""));
            ids.insert(n.id.clone(), fresh);
        }
        self.nodes.truncate(self.nodes.len() - clip.nodes.len());
        let mut top = Vec::new();
        for n in &clip.nodes {
            let mut m = n.clone();
            m.id = ids[&n.id].clone();
            m.parent = match &n.parent {
                Some(p) if ids.contains_key(p) => Some(ids[p].clone()),
                Some(p) if self.node(p).is_some_and(|p| p.kind == Kind::SubProcess) => Some(p.clone()),
                _ => None,
            };
            if m.parent.is_none() {
                top.push(m.id.clone());
            }
            m.lane = m.lane.filter(|l| self.lane(l).is_some() && m.parent.is_none());
            m.pool = m.pool.filter(|p| self.pool(p).is_some() && m.parent.is_none());
            if m.parent.is_none() && m.lane.is_none() && m.pool.is_none() && !self.pools.is_empty() {
                // With pools every node lives in one: the first leaf lane, or the first pool.
                let p = self.pools[0].id.clone();
                m.lane = self.leaf_lanes(&p).first().map(|l| l.id.clone());
                m.pool = Some(p);
            }
            (m.x, m.y) = (m.x.map(|x| x + dx), m.y.map(|y| y + dy));
            self.nodes.push(m);
        }
        for f in &clip.flows {
            let mut g = f.clone();
            (g.source, g.target) = (ids[&f.source].clone(), ids[&f.target].clone());
            g.id = self.fresh_id(if g.association {
                "Association"
            } else if g.message {
                "MessageFlow"
            } else {
                "Flow"
            });
            self.flows.push(g);
        }
        top
    }

    /// Lines up nodes by their drawn boxes, or spaces them evenly (three or more).
    pub fn align(&mut self, ids: &[String], how: Align) {
        let rects: Vec<(String, Rect)> = ids.iter().filter_map(|id| self.node(id).map(|n| (id.clone(), self.rect(n)))).collect();
        if rects.len() < 2 {
            return;
        }
        let min = |f: fn(&Rect) -> f64| rects.iter().map(|(_, r)| f(r)).fold(f64::MAX, f64::min);
        let max = |f: fn(&Rect) -> f64| rects.iter().map(|(_, r)| f(r)).fold(f64::MIN, f64::max);
        let mut moves: Vec<(String, f64, f64)> = Vec::new();
        match how {
            Align::Left => {
                let x = min(|r| r.x);
                moves.extend(rects.iter().map(|(id, r)| (id.clone(), x - r.x, 0.0)));
            }
            Align::Top => {
                let y = min(|r| r.y);
                moves.extend(rects.iter().map(|(id, r)| (id.clone(), 0.0, y - r.y)));
            }
            Align::Row => {
                // Same centre line as the first one picked: the others join its row.
                let cy = rects[0].1.center().1;
                moves.extend(rects.iter().map(|(id, r)| (id.clone(), 0.0, cy - r.center().1)));
            }
            Align::Column => {
                let cx = rects[0].1.center().0;
                moves.extend(rects.iter().map(|(id, r)| (id.clone(), cx - r.center().0, 0.0)));
            }
            Align::SpreadX | Align::SpreadY => {
                let horizontal = how == Align::SpreadX;
                let mut sorted = rects.clone();
                sorted.sort_by(|a, b| {
                    let k = |r: &Rect| if horizontal { r.x } else { r.y };
                    k(&a.1).total_cmp(&k(&b.1))
                });
                let size = |r: &Rect| if horizontal { r.w } else { r.h };
                let start = if horizontal { min(|r| r.x) } else { min(|r| r.y) };
                let end = if horizontal { max(|r| r.right()) } else { max(|r| r.bottom()) };
                let gap = (end - start - sorted.iter().map(|(_, r)| size(r)).sum::<f64>()) / (sorted.len() - 1) as f64;
                let mut at = start;
                for (id, r) in &sorted {
                    let d = at - if horizontal { r.x } else { r.y };
                    moves.push((id.clone(), if horizontal { d } else { 0.0 }, if horizontal { 0.0 } else { d }));
                    at += size(r) + gap;
                }
            }
        }
        for (id, dx, dy) in moves {
            self.translate(&id, dx, dy);
        }
    }

    /// Structural problems a modeler would flag. Empty means clean.
    /// Structural problems, in Spanish. See `validate_in` for other languages.
    pub fn validate(&self) -> Vec<String> {
        self.validate_in(Lang::Es)
    }

    pub fn validate_in(&self, lang: Lang) -> Vec<String> {
        let mut issues = Vec::new();
        let mut say = |es: String, en: String| issues.push(if lang == Lang::Es { es } else { en });
        let mut seen = std::collections::HashSet::new();
        for id in self.nodes.iter().map(|n| &n.id).chain(self.pools.iter().map(|p| &p.id)).chain(self.lanes.iter().map(|l| &l.id)) {
            if !seen.insert(id) {
                say(format!("id `{id}` repetido"), format!("duplicate id `{id}`"));
            }
        }
        if !self.nodes.iter().any(|n| n.kind == Kind::StartEvent) {
            say("falta un evento de inicio".into(), "no start event".into());
        }
        if !self.nodes.iter().any(|n| n.kind == Kind::EndEvent) {
            say("falta un evento de fin".into(), "no end event".into());
        }
        for l in &self.lanes {
            if self.pool(&l.pool).is_none() {
                say(
                    format!("el carril `{}` está en el pool `{}`, que no existe", l.id, l.pool),
                    format!("lane `{}` is in missing pool `{}`", l.id, l.pool),
                );
            }
            if let Some(p) = &l.parent
                && self.lane(p).is_none_or(|p| p.pool != l.pool)
            {
                say(
                    format!("el carril `{}` está dentro de `{p}`, que no es un carril de su pool", l.id),
                    format!("lane `{}` is inside `{p}`, which is not a lane of its pool", l.id),
                );
            }
        }
        self.flow_issues(&mut say);
        self.node_issues(&mut say);
        issues
    }

    fn flow_issues(&self, say: &mut impl FnMut(String, String)) {
        for f in &self.flows {
            let ends: Vec<Option<&Node>> = [&f.source, &f.target].iter().map(|e| self.node(e)).collect();
            for (end, n) in [&f.source, &f.target].iter().zip(&ends) {
                if n.is_none() && !(f.message && self.pool(end).is_some()) {
                    say(
                        format!("el flujo `{}` apunta a `{end}`, que no existe", f.id),
                        format!("flow `{}` points at missing node `{end}`", f.id),
                    );
                }
            }
            let pool = |e: &str| -> Option<String> { self.node(e).map_or(Some(e), |n| self.pool_of(n)).map(String::from) };
            if f.association {
                if !ends.iter().flatten().any(|n| n.kind.is_artifact()) {
                    say(
                        format!("la asociación `{}` no toca ningún dato ni anotación", f.id),
                        format!("association `{}` touches no data object, data store or annotation", f.id),
                    );
                }
            } else if f.message {
                if !self.pools.is_empty() && pool(&f.source) == pool(&f.target) {
                    say(
                        format!("el message flow `{}` queda dentro de un mismo pool; usa un flujo de secuencia", f.id),
                        format!("message flow `{}` stays inside one pool; use a sequence flow", f.id),
                    );
                }
            } else if let (Some(s), Some(t)) = (ends[0], ends[1]) {
                if self.pool_of(s) != self.pool_of(t) {
                    say(
                        format!("el flujo de secuencia `{}` cruza pools; usa un message flow", f.id),
                        format!("sequence flow `{}` crosses pools; use a message flow", f.id),
                    );
                }
                if s.parent != t.parent {
                    say(
                        format!("el flujo de secuencia `{}` cruza el borde de un subproceso", f.id),
                        format!("sequence flow `{}` crosses a subprocess border", f.id),
                    );
                }
            }
        }
    }

    fn node_issues(&self, say: &mut impl FnMut(String, String)) {
        for n in &self.nodes {
            let id = &n.id;
            if let Some(p) = &n.parent
                && self.node(p).is_none_or(|p| p.kind != Kind::SubProcess)
            {
                say(
                    format!("`{id}` está dentro de `{p}`, que no es un subproceso"),
                    format!("`{id}` is inside `{p}`, which is not a subprocess"),
                );
            }
            if n.kind.is_artifact() {
                if !n.expr.is_empty() || n.event.is_some() {
                    say(format!("`{id}` es un artefacto y no lleva disparador"), format!("`{id}` is an artifact and takes no trigger"));
                }
                continue; // outside the sequence flow: no lanes or flow counts to check
            }
            if let Some(l) = n.lane.as_deref()
                && self.sublanes(l).next().is_some()
            {
                say(
                    format!("`{id}` está en el carril `{l}`, que tiene subcarriles: ponlo en uno de ellos"),
                    format!("`{id}` is in lane `{l}`, which has sublanes: put it in one of them"),
                );
            }
            if n.parent.is_none() && !self.pools.is_empty() {
                match self.pool_of(n) {
                    None => say(format!("`{id}` está fuera de todos los pools"), format!("`{id}` is outside every pool")),
                    Some(p) if self.lane_of(n).is_none() && self.lanes.iter().any(|l| l.pool == p) => say(
                        format!("`{id}` está en el pool `{p}` pero en ninguno de sus carriles"),
                        format!("`{id}` is in pool `{p}` but in none of its lanes"),
                    ),
                    _ => {}
                }
            }
            if let Some(t) = n.event
                && !t.fits(n.kind)
            {
                say(
                    format!("`{id}` es un {} y no admite el disparador `{}`", n.kind.tag(), t.tag()),
                    format!("`{id}` is a {} and cannot have a `{}` trigger", n.kind.tag(), t.tag()),
                );
            }
            let seq = |f: &&Flow| f.is_sequence();
            let ins = self.flows.iter().filter(seq).filter(|f| f.target == n.id).count();
            let outs = self.flows.iter().filter(seq).filter(|f| f.source == n.id).count();
            // Inside a subprocess, flow starts and ends at its own start/end events.
            if n.kind != Kind::StartEvent && ins == 0 {
                say(format!("`{id}` no tiene flujo de entrada"), format!("`{id}` has no incoming flow"));
            }
            if n.kind != Kind::EndEvent && outs == 0 {
                say(format!("`{id}` no tiene flujo de salida"), format!("`{id}` has no outgoing flow"));
            }
            if n.kind.is_gateway() && ins < 2 && outs < 2 {
                say(format!("la compuerta `{id}` no bifurca ni une"), format!("gateway `{id}` neither splits nor joins"));
            }
        }
    }
}

/// How `Diagram::align` lines nodes up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Top,
    /// Same horizontal centre line.
    Row,
    /// Same vertical centre line.
    Column,
    SpreadX,
    SpreadY,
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
    fn every_format_keeps_event_triggers() {
        let mut d = sample();
        let start = d.nodes.iter().find(|n| n.kind == Kind::StartEvent).unwrap().id.clone();
        let end = d.nodes.iter().find(|n| n.kind == Kind::EndEvent).unwrap().id.clone();
        d.set_event(&start, Some(Trigger::Timer)).unwrap();
        d.set_event(&end, Some(Trigger::Terminate)).unwrap();
        assert!(d.set_event(&start, Some(Trigger::Terminate)).is_err());
        for (ext, _) in FORMATS.iter().filter(|f| f.0 != "svg") {
            let p = Path::new("x").with_extension(ext);
            let back = parse(&p, &render(&p, &d).unwrap()).unwrap();
            assert_eq!(back.node(&start).map(|n| n.event), Some(Some(Trigger::Timer)), "{ext}");
            assert_eq!(back.node(&end).map(|n| n.event), Some(Some(Trigger::Terminate)), "{ext}");
        }
        d.update_node(&end, None, Some(Kind::IntermediateThrowEvent)).unwrap();
        assert_eq!(d.node(&end).unwrap().event, None, "a kind change drops triggers it does not allow");
    }

    #[test]
    fn validation_speaks_spanish_by_default_and_english_on_request() {
        let mut d = sample();
        d.nodes.push(Node::new("lost", Kind::Task, ""));
        assert!(d.validate().contains(&"`lost` no tiene flujo de entrada".to_string()), "{:?}", d.validate());
        assert!(d.validate_in(Lang::En).contains(&"`lost` has no incoming flow".to_string()));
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
    fn copy_paste_gets_fresh_ids_and_keeps_inner_flows() {
        let mut d = sample();
        let clip = d.copy_of(&["ship".into(), "end".into()]);
        assert_eq!((clip.nodes.len(), clip.flows.len()), (2, 1));
        let new = d.paste(&clip, 40.0, 40.0);
        assert_eq!(new.len(), 2);
        assert!(new.iter().all(|id| id != "ship" && id != "end" && d.node(id).is_some()));
        let pasted_ship = d.node(&new[0]).unwrap();
        assert_eq!(pasted_ship.x, d.node("ship").unwrap().x.map(|x| x + 40.0));
        assert!(d.flows.iter().any(|f| f.source == new[0] && f.target == new[1]));
        let mut ids: Vec<&str> = d.nodes.iter().map(|n| n.id.as_str()).chain(d.flows.iter().map(|f| f.id.as_str())).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), d.nodes.len() + d.flows.len(), "ids stay unique");
    }

    #[test]
    fn align_lines_up_and_spreads() {
        let mut d = sample();
        let ids: Vec<String> = ["check", "ship", "cancel"].map(String::from).to_vec();
        d.align(&ids, Align::Row);
        let cy: Vec<f64> = ids.iter().map(|i| d.center(d.node(i).unwrap()).1).collect();
        assert!(cy.iter().all(|y| (y - cy[0]).abs() < 1e-9), "{cy:?}");
        d.align(&ids, Align::SpreadX);
        let mut r: Vec<Rect> = ids.iter().map(|i| d.rect(d.node(i).unwrap())).collect();
        r.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert!(((r[1].x - r[0].right()) - (r[2].x - r[1].right())).abs() < 1e-9);
    }

    #[test]
    fn artifacts_link_by_association_and_keep_their_kind() {
        let mut d = sample();
        let doc = d.add_node(Kind::DataObject, "Pedido", None, Some(("check", ""))).unwrap();
        let f = d.flows.iter().find(|f| f.target == doc).unwrap();
        assert!(f.association && !f.message);
        assert!(d.validate().is_empty(), "{:?}", d.validate());
        assert!(d.update_node(&doc, None, Some(Kind::Task)).is_err(), "a linked artifact cannot become a task");
        assert!(d.update_node(&doc, None, Some(Kind::DataStore)).is_ok());
        for k in Kind::ALL {
            assert_eq!(serde_json::to_value(k).unwrap(), k.tag(), "JSON and tools use the same kind names");
        }
        assert_eq!(serde_json::from_str::<Kind>("\"dataObject\"").unwrap(), Kind::DataObject);
        assert!(d.rect(d.node(&doc).unwrap()).bottom() < d.rect(d.node("check").unwrap()).y, "placed above its task");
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
