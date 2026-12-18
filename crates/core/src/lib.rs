//! bpmn-craft core: one canonical BPMN model, converters per app, and the tool registry
//! that the CLI, the MCP server and the desktop app all share.

pub mod bpmn;
pub mod excalidraw;
pub mod geom;
pub mod history;
pub use geom::Rect;
pub mod icons;
pub mod mermaid;
pub mod n8n;
pub mod svg;
pub mod tools;

use anyhow::Result;

/// `bail!` in Spanish and English: `say!("es {}", "en {}", args)`.
macro_rules! say {
    ($es:literal, $en:literal $(, $a:expr)* $(,)?) => {
        return Err(Says { es: format!($es $(, $a)*), en: format!($en $(, $a)*) }.into())
    };
}
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    StartEvent,
    EndEvent,
    IntermediateThrowEvent,
    IntermediateCatchEvent,
    /// Sits on the border of an activity (`Node::attached`) and reacts while it runs.
    BoundaryEvent,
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
    /// A subprocess started by its own start event, not by flows (`triggeredByEvent`).
    EventSubProcess,
    Transaction,
    #[serde(rename = "adHocSubProcess")]
    AdHocSubProcess,
    ExclusiveGateway,
    ParallelGateway,
    InclusiveGateway,
    EventBasedGateway,
    ComplexGateway,
    /// Artifacts: not part of the sequence flow, linked by associations.
    // Same names as `tag()` (the tools list those), short forms accepted too.
    #[serde(rename = "dataObjectReference", alias = "dataObject")]
    DataObject,
    #[serde(rename = "dataStoreReference", alias = "dataStore")]
    DataStore,
    TextAnnotation,
    /// A dashed box around related elements; its name is the BPMN category value.
    Group,
}

impl Kind {
    pub const ALL: [Kind; 27] = [
        Kind::StartEvent,
        Kind::EndEvent,
        Kind::IntermediateThrowEvent,
        Kind::IntermediateCatchEvent,
        Kind::BoundaryEvent,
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
        Kind::EventSubProcess,
        Kind::Transaction,
        Kind::AdHocSubProcess,
        Kind::ExclusiveGateway,
        Kind::ParallelGateway,
        Kind::InclusiveGateway,
        Kind::EventBasedGateway,
        Kind::ComplexGateway,
        Kind::DataObject,
        Kind::DataStore,
        Kind::TextAnnotation,
        Kind::Group,
    ];

    /// The BPMN 2.0 element name, e.g. `userTask`.
    pub fn tag(self) -> &'static str {
        match self {
            Kind::StartEvent => "startEvent",
            Kind::EndEvent => "endEvent",
            Kind::IntermediateThrowEvent => "intermediateThrowEvent",
            Kind::IntermediateCatchEvent => "intermediateCatchEvent",
            Kind::BoundaryEvent => "boundaryEvent",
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
            // Written as `subProcess triggeredByEvent="true"` in BPMN.
            Kind::EventSubProcess => "eventSubProcess",
            Kind::Transaction => "transaction",
            Kind::AdHocSubProcess => "adHocSubProcess",
            Kind::ExclusiveGateway => "exclusiveGateway",
            Kind::ParallelGateway => "parallelGateway",
            Kind::InclusiveGateway => "inclusiveGateway",
            Kind::EventBasedGateway => "eventBasedGateway",
            Kind::ComplexGateway => "complexGateway",
            Kind::DataObject => "dataObjectReference",
            Kind::DataStore => "dataStoreReference",
            Kind::TextAnnotation => "textAnnotation",
            Kind::Group => "group",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.tag() == tag)
    }

    pub fn is_event(self) -> bool {
        matches!(
            self,
            Kind::StartEvent | Kind::EndEvent | Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent | Kind::BoundaryEvent
        )
    }

    pub fn is_gateway(self) -> bool {
        matches!(
            self,
            Kind::ExclusiveGateway | Kind::ParallelGateway | Kind::InclusiveGateway | Kind::EventBasedGateway | Kind::ComplexGateway
        )
    }

    /// Data objects, data stores, text annotations and groups: outside the sequence flow.
    pub fn is_artifact(self) -> bool {
        matches!(self, Kind::DataObject | Kind::DataStore | Kind::TextAnnotation | Kind::Group)
    }

    /// The kinds that can hold other nodes.
    pub fn is_subprocess(self) -> bool {
        matches!(self, Kind::SubProcess | Kind::EventSubProcess | Kind::Transaction | Kind::AdHocSubProcess)
    }

    /// Tasks, call activities and subprocesses: what boundary events attach to and markers go on.
    pub fn is_activity(self) -> bool {
        !self.is_event() && !self.is_gateway() && !self.is_artifact()
    }

    /// The icon (from [`icons`]) drawn in a task's corner, as BPMN modelers do; empty for none.
    pub fn marker(self) -> &'static str {
        match self {
            Kind::UserTask => "user",
            Kind::ServiceTask => "gear-six",
            Kind::ScriptTask => "scroll",
            Kind::ManualTask => "hand",
            Kind::SendTask | Kind::ReceiveTask => "envelope-simple",
            Kind::BusinessRuleTask => "table",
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
        } else if self == Kind::Group {
            (300.0, 200.0)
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
    Escalation,
    #[serde(rename = "compensate", alias = "compensation")]
    Compensation,
    /// Jumps to the catching link event of the same name, within one process.
    Link,
    /// Cancels a transaction: end events inside it and boundary events on it.
    Cancel,
    /// Any one of several triggers (`Node::parts`).
    Multiple,
    /// All of several triggers (`Node::parts`).
    #[serde(rename = "parallelMultiple")]
    ParallelMultiple,
}

impl Trigger {
    pub const ALL: [Trigger; 12] = [
        Trigger::Message,
        Trigger::Timer,
        Trigger::Signal,
        Trigger::Error,
        Trigger::Conditional,
        Trigger::Terminate,
        Trigger::Escalation,
        Trigger::Compensation,
        Trigger::Link,
        Trigger::Cancel,
        Trigger::Multiple,
        Trigger::ParallelMultiple,
    ];

    pub fn tag(self) -> &'static str {
        match self {
            Trigger::Message => "message",
            Trigger::Timer => "timer",
            Trigger::Signal => "signal",
            Trigger::Error => "error",
            Trigger::Conditional => "conditional",
            Trigger::Terminate => "terminate",
            Trigger::Escalation => "escalation",
            Trigger::Compensation => "compensate",
            Trigger::Link => "link",
            Trigger::Cancel => "cancel",
            Trigger::Multiple => "multiple",
            Trigger::ParallelMultiple => "parallelMultiple",
        }
    }

    /// Multiple and parallel multiple: made of other triggers rather than one definition.
    pub fn is_multiple(self) -> bool {
        matches!(self, Trigger::Multiple | Trigger::ParallelMultiple)
    }

    pub fn from_tag(tag: &str) -> Option<Trigger> {
        Trigger::ALL.into_iter().find(|t| t.tag() == tag)
    }

    /// The BPMN 2.0 element, e.g. `timerEventDefinition`.
    pub fn definition(self) -> String {
        format!("{}EventDefinition", self.tag())
    }

    /// The icon (from [`icons`]) inside the event circle; empty for the triggers drawn as
    /// plain geometry (terminate, escalation, link, cancel, multiple, parallel multiple).
    pub fn marker(self) -> &'static str {
        match self {
            Trigger::Message => "envelope-simple",
            Trigger::Timer => "clock",
            Trigger::Signal => "triangle",
            Trigger::Error => "lightning",
            Trigger::Conditional => "file-text",
            Trigger::Compensation => "rewind",
            _ => "",
        }
    }

    /// Whether BPMN 2.0.2 (table 10.84 on) allows this trigger on that kind of event. Start
    /// events inside an event subprocess also take error, escalation and compensation
    /// (`Diagram::trigger_allowed`).
    pub fn fits(self, kind: Kind) -> bool {
        use Trigger::*;
        match kind {
            Kind::StartEvent => matches!(self, Message | Timer | Signal | Conditional | Multiple | ParallelMultiple),
            Kind::IntermediateCatchEvent => matches!(self, Message | Timer | Signal | Conditional | Link | Multiple | ParallelMultiple),
            Kind::IntermediateThrowEvent => matches!(self, Message | Signal | Escalation | Compensation | Link | Multiple),
            Kind::BoundaryEvent => !matches!(self, Terminate | Link),
            Kind::EndEvent => !matches!(self, Timer | Conditional | Link | ParallelMultiple),
            _ => false,
        }
    }

    /// Whether a part of a multiple event: the plain triggers that kind of event takes.
    pub fn fits_part(self, kind: Kind) -> bool {
        !self.is_multiple() && !matches!(self, Trigger::Terminate | Trigger::Link | Trigger::Cancel) && self.fits(kind)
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

/// An activity's loop marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    /// `standardLoopCharacteristics`: repeats while a condition holds.
    Loop,
    /// Multi-instance, all at once.
    Parallel,
    /// Multi-instance, one after another.
    Sequential,
}

impl Repeat {
    pub const ALL: [Repeat; 3] = [Repeat::Loop, Repeat::Parallel, Repeat::Sequential];

    pub fn tag(self) -> &'static str {
        match self {
            Repeat::Loop => "loop",
            Repeat::Parallel => "parallel",
            Repeat::Sequential => "sequential",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Repeat> {
        Repeat::ALL.into_iter().find(|r| r.tag() == tag)
    }
}

/// BPMN XML that this model does not interpret, kept as read so saving a `.bpmn` in place loses
/// nothing: vendor attributes and extensions, documentation, and standard elements such as an
/// activity's `ioSpecification` or the file's `message` and `signal` definitions. Written back
/// where each part belongs; the other formats leave it out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Raw {
    /// Attributes, each with its leading space (` camunda:assignee="ana"`). On the file's root,
    /// its namespace declarations.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub attrs: String,
    /// `documentation` elements, written first.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub doc: String,
    /// The children of `extensionElements`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ext: String,
    /// Other children, in the order read: on the root, its definitions (`message`, `signal`,
    /// `itemDefinition`…); on an activity, `ioSpecification` and `property`. On a data
    /// association, its `assignment` and `transformation`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
    /// An activity's performers (`potentialOwner`, `performer`…), which go after its data.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub roles: String,
    /// An event definition's attributes by its tag (`messageEventDefinition` →
    /// ` messageRef="Message_1"`). On a data association, `ref` is the activity's own input
    /// or output it links to.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub defs: BTreeMap<String, String>,
}

impl Raw {
    pub fn is_empty(&self) -> bool {
        *self == Raw::default()
    }
}

/// A process's data input or output (`ioSpecification`), drawn as a data object with an arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Io {
    Input,
    Output,
}

/// Which way an association points (`associationDirection`); no value is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// From source to target: one arrowhead.
    One,
    Both,
}

impl Direction {
    pub fn tag(self) -> &'static str {
        match self {
            Direction::One => "One",
            Direction::Both => "Both",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Direction> {
        [Direction::One, Direction::Both].into_iter().find(|d| d.tag().eq_ignore_ascii_case(tag))
    }
}

/// A free-text value inside a space-separated `key=value` word.
/// `%` and every kind of white space (a no-break space too) are percent-encoded.
fn word_enc(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        if c == '%' || c.is_whitespace() {
            let mut buf = [0; 4];
            for b in c.encode_utf8(&mut buf).bytes() {
                out += &format!("%{b:02X}");
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn word_dec(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| v.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(x) => {
                out.push(x);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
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
    /// A multiple event's triggers, two or more.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Trigger>,
    /// A boundary event: the activity it sits on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached: Option<String>,
    /// False for a boundary event that lets its activity go on, or an event subprocess's start
    /// event that runs beside the process (drawn dashed).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub interrupting: bool,
    /// An activity's loop or multi-instance marker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
    /// An activity that undoes another (`isForCompensation`), reached by a compensation boundary
    /// event through an association rather than a sequence flow.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub compensation: bool,
    /// A data object that is a list (`isCollection`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collection: bool,
    /// A group's size; other kinds use `Kind::size` or wrap their children.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    /// A data object's or data store's state (`dataState`), shown as `[state]`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
    /// A receive task or event-based gateway that starts the process (`instantiate`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub instantiate: bool,
    /// An instantiating event-based gateway that waits for all its events (`eventGatewayType="Parallel"`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parallel: bool,
    /// With `repeat`: a loop's condition (`loopCondition`), or how many instances a
    /// multi-instance makes (`loopCardinality`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub loop_expr: String,
    /// A multi-instance's `completionCondition`: when it ends before every instance does.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub completion: String,
    /// The n8n node this stands for, as compact JSON (type, parameters, credentials, and the
    /// AI sub-nodes hanging from it), so a workflow read from n8n goes back with its real nodes.
    /// Empty: a placeholder chosen by kind.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub n8n: String,
    /// A data object that is the process's input or output instead of a variable inside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub io: Option<Io>,
    #[serde(default, skip_serializing_if = "Raw::is_empty")]
    pub raw: Raw,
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
            parts: Vec::new(),
            attached: None,
            interrupting: true,
            repeat: None,
            compensation: false,
            collection: false,
            w: None,
            h: None,
            state: String::new(),
            instantiate: false,
            parallel: false,
            loop_expr: String::new(),
            completion: String::new(),
            n8n: String::new(),
            io: None,
            raw: Raw::default(),
        }
    }

    /// The details most formats have no place for, as `key=value` words (or a bare `key` for a
    /// flag), for Mermaid comments, Excalidraw custom data and n8n notes. `apply_extra` reads
    /// them back.
    pub fn extras(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(a) = &self.attached {
            out.push(format!("attached={a}"));
        }
        if !self.interrupting {
            out.push("nonInterrupting".into());
        }
        if !self.parts.is_empty() {
            out.push(format!("parts={}", self.parts.iter().map(|t| t.tag()).collect::<Vec<_>>().join(",")));
        }
        if let Some(r) = self.repeat {
            out.push(format!("repeat={}", r.tag()));
        }
        if self.compensation {
            out.push("compensation".into());
        }
        if self.collection {
            out.push("collection".into());
        }
        if let (Some(w), Some(h)) = (self.w, self.h) {
            out.push(format!("size={w}x{h}"));
        }
        for (k, v) in [("state", &self.state), ("loop", &self.loop_expr), ("completion", &self.completion)] {
            if !v.is_empty() {
                out.push(format!("{k}={}", word_enc(v)));
            }
        }
        if self.instantiate {
            out.push("instantiate".into());
        }
        if !self.n8n.is_empty() {
            out.push(format!("n8n={}", word_enc(&self.n8n)));
        }
        if self.parallel {
            out.push("parallelStart".into());
        }
        if let Some(io) = self.io {
            out.push(format!("io={}", if io == Io::Input { "input" } else { "output" }));
        }
        // A group is drawn around nodes by hand: formats without positions still keep where.
        if let (Kind::Group, Some(x), Some(y)) = (self.kind, self.x, self.y) {
            out.push(format!("at={x},{y}"));
        }
        out
    }

    /// Reads one word written by `extras`; unknown words are ignored.
    pub fn apply_extra(&mut self, word: &str) {
        match word.split_once('=').unwrap_or((word, "")) {
            ("attached", v) if !v.is_empty() => self.attached = Some(v.into()),
            ("nonInterrupting", _) => self.interrupting = false,
            ("parts", v) => self.parts = v.split(',').filter_map(Trigger::from_tag).collect(),
            ("repeat", v) => self.repeat = Repeat::from_tag(v),
            ("compensation", _) => self.compensation = true,
            ("collection", _) => self.collection = true,
            ("state", v) => self.state = word_dec(v),
            ("loop", v) => self.loop_expr = word_dec(v),
            ("completion", v) => self.completion = word_dec(v),
            ("instantiate", _) => self.instantiate = true,
            ("n8n", v) => self.n8n = word_dec(v),
            ("parallelStart", _) => self.parallel = true,
            ("io", "input") => self.io = Some(Io::Input),
            ("io", "output") => self.io = Some(Io::Output),
            ("at", v) => {
                if let Some((x, y)) = v.split_once(',') {
                    (self.x, self.y) = (x.parse().ok(), y.parse().ok());
                }
            }
            ("size", v) => {
                if let Some((w, h)) = v.split_once('x') {
                    (self.w, self.h) = (w.parse().ok(), h.parse().ok());
                }
            }
            _ => {}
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
    /// The flow taken when no other condition holds (the source's `default`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
    /// An association's arrowheads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    #[serde(default, skip_serializing_if = "Raw::is_empty")]
    pub raw: Raw,
}

impl Flow {
    /// A sequence flow: neither a message flow nor an association.
    pub fn is_sequence(&self) -> bool {
        !self.message && !self.association
    }
}

/// A participant: one process, drawn as a horizontal pool.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pool {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// Sizes set by hand (or read from a file): the pool is at least this wide (all pools share
    /// the widest) and, without lanes, this tall. Content still makes it grow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    /// What its process holds that this model does not.
    #[serde(default, skip_serializing_if = "Raw::is_empty")]
    pub raw: Raw,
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
    /// A lane without sublanes is at least this tall (set by hand or read from a file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    #[serde(default, skip_serializing_if = "Raw::is_empty")]
    pub raw: Raw,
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
    /// What a `.bpmn` file's root holds that this model does not (see `Raw`).
    #[serde(default, skip_serializing_if = "Raw::is_empty")]
    pub raw: Raw,
    /// Likewise for its process, when there are no pools (with pools, each pool keeps its own).
    #[serde(default, skip_serializing_if = "Raw::is_empty")]
    pub process: Raw,
}

fn missing(what: &str, id: &str) -> anyhow::Error {
    let es = match what {
        "node" => "elemento",
        "flow" => "flujo",
        _ => what,
    };
    Says { es: format!("no hay {es} `{id}`"), en: format!("no {what} `{id}`") }.into()
}

/// An error in both languages: shown in English (CLI, MCP) unless the reader asks for Spanish,
/// as the editor does with `Says::in_lang`.
#[derive(Debug)]
pub struct Says {
    pub es: String,
    pub en: String,
}

impl Says {
    /// The message of any error in `lang`; errors not made with `say!` have only English.
    pub fn in_lang(e: &anyhow::Error, lang: Lang) -> String {
        match (e.downcast_ref::<Says>(), lang) {
            (Some(s), Lang::Es) => s.es.clone(),
            _ => e.to_string(),
        }
    }
}

impl std::fmt::Display for Says {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.en)
    }
}

impl std::error::Error for Says {}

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
                say!("no hay ningún elemento con id `{end}`", "no node with id `{end}`");
            }
        }
        let association =
            [source, target].iter().any(|e| self.node(e).is_some_and(|n| n.kind.is_artifact())) || self.compensates(source, target);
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
            say!("solo los flujos de secuencia llevan condición", "only sequence flows have conditions");
        }
        f.condition = condition.into();
        Ok(())
    }

    /// Sets a timer's time or a conditional event's condition (empty clears it).
    pub fn set_expr(&mut self, id: &str, expr: &str, time: Option<TimeKind>) -> Result<()> {
        let n = self.node_mut(id)?;
        if !expr.is_empty() && !matches!(n.event, Some(Trigger::Timer | Trigger::Conditional)) {
            say!(
                "solo los eventos de temporizador y condicionales llevan expresión; elige primero el disparador",
                "only timer and conditional events take an expression; set the event trigger first"
            );
        }
        n.expr = expr.into();
        n.time = if n.event == Some(Trigger::Timer) { time } else { None };
        Ok(())
    }

    /// Whether `t` may go on node `n`, where it sits: `Trigger::fits`, plus the error,
    /// escalation and compensation start events BPMN allows inside an event subprocess.
    pub fn trigger_allowed(&self, n: &Node, t: Trigger) -> bool {
        t.fits(n.kind)
            || (n.kind == Kind::StartEvent
                && matches!(t, Trigger::Error | Trigger::Escalation | Trigger::Compensation)
                && n.parent.as_deref().and_then(|p| self.node(p)).is_some_and(|p| p.kind == Kind::EventSubProcess))
    }

    /// Puts boundary event `id` on the border of activity `host`, in the same pool, lane and
    /// subprocess, after any boundary events already there.
    pub fn attach(&mut self, id: &str, host: &str) -> Result<()> {
        let h = self.node(host).ok_or_else(|| missing("node", host))?;
        if !h.kind.is_activity() {
            say!(
                "`{host}` no es una actividad: los eventos de borde van sobre tareas, llamadas a proceso y subprocesos",
                "`{host}` is not an activity: boundary events go on tasks, call activities and subprocesses"
            );
        }
        if self.node(id).ok_or_else(|| missing("node", id))?.kind != Kind::BoundaryEvent {
            say!("`{id}` no es un evento de borde", "`{id}` is not a boundary event");
        }
        let r = self.rect(h);
        let (pool, lane, parent) = (h.pool.clone(), h.lane.clone(), h.parent.clone());
        let k = self.nodes.iter().filter(|n| n.attached.as_deref() == Some(host) && n.id != id).count() as f64;
        let n = self.node_mut(id)?;
        let (w, hh) = n.kind.size();
        n.attached = Some(host.into());
        (n.pool, n.lane, n.parent) = (pool, lane, parent);
        // Along the bottom edge from the right, as modelers usually draw them.
        n.x = Some((r.right() - w - 14.0 - k * (w + 10.0)).max(r.x - w / 2.0));
        n.y = Some(r.bottom() - hh / 2.0);
        Ok(())
    }

    /// Marks or unmarks a sequence flow as its source's default; a source has at most one.
    pub fn set_default(&mut self, id: &str, default: bool) -> Result<()> {
        let f = self.flows.iter().find(|f| f.id == id).ok_or_else(|| missing("flow", id))?;
        let src = f.source.clone();
        if default {
            let k = self.node(&src).map(|n| n.kind);
            if !f.is_sequence()
                || !k
                    .is_some_and(|k| k.is_activity() || matches!(k, Kind::ExclusiveGateway | Kind::InclusiveGateway | Kind::ComplexGateway))
            {
                say!(
                    "solo un flujo de secuencia que sale de una actividad o de una compuerta exclusiva, inclusiva o compleja puede ser por defecto",
                    "only a sequence flow out of an activity or an exclusive, inclusive or complex gateway can be the default"
                );
            }
        }
        for g in self.flows.iter_mut().filter(|g| g.source == src) {
            g.default = default && g.id == id;
            if g.default {
                g.condition.clear(); // the default is what is left: it has no condition
            }
        }
        Ok(())
    }

    /// Sets a multiple event's triggers (empty clears them).
    pub fn set_parts(&mut self, id: &str, parts: &[Trigger]) -> Result<()> {
        let n = self.node_mut(id)?;
        if !parts.is_empty() && !n.event.is_some_and(Trigger::is_multiple) {
            say!(
                "solo los eventos múltiples tienen varios disparadores; elige primero el disparador",
                "only multiple and parallel multiple events have parts; set the trigger first"
            );
        }
        if let Some(t) = parts.iter().find(|t| !t.fits_part(n.kind)) {
            say!("un {} no admite `{}` como parte", "a {} cannot have a `{}` part", n.kind.tag(), t.tag());
        }
        n.parts = parts.to_vec();
        Ok(())
    }

    /// Adds a node. With `after = (source, label)` it is connected from `source`, placed to
    /// its right below any branches `source` already has, and put in the same pool, lane
    /// and subprocess.
    pub fn add_node(&mut self, kind: Kind, name: &str, id: Option<&str>, after: Option<(&str, &str)>) -> Result<String> {
        let tag = kind.tag();
        let id = id.map(String::from).unwrap_or_else(|| self.fresh_id(&(tag[..1].to_uppercase() + &tag[1..])));
        if self.id_taken(&id) {
            say!("el id `{id}` ya existe", "id `{id}` already exists");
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
            if has_children && !k.is_subprocess() {
                say!(
                    "`{id}` tiene elementos dentro; muévelos o elimínalos antes de cambiar su tipo",
                    "`{id}` has nodes inside; move or remove them before changing its type"
                );
            }
            if linked && k.is_artifact() != n.kind.is_artifact() {
                say!(
                    "`{id}` está conectado: un elemento del flujo no puede volverse dato o anotación, ni al revés",
                    "`{id}` is connected: a flow element cannot become a data object or annotation, or back"
                );
            }
            n.kind = k;
            n.event = n.event.filter(|t| t.fits(k) || (k == Kind::StartEvent && n.parent.is_some()));
            if n.event.is_none() {
                (n.expr, n.time) = (String::new(), None);
            }
            if !n.event.is_some_and(Trigger::is_multiple) {
                n.parts.clear();
            }
            if k != Kind::BoundaryEvent {
                n.attached = None;
            }
            if !k.is_activity() {
                (n.repeat, n.compensation) = (None, false);
            }
            n.collection &= k == Kind::DataObject;
        }
        if let Some(name) = name {
            n.name = name.into();
        }
        Ok(())
    }

    /// Sets or clears what an event reacts to.
    pub fn set_event(&mut self, id: &str, event: Option<Trigger>) -> Result<()> {
        let cur = self.node(id).ok_or_else(|| missing("node", id))?;
        if let Some(t) = event
            && !self.trigger_allowed(cur, t)
        {
            say!("un {} no admite el disparador `{}` aquí", "a {} cannot have a `{}` trigger here", cur.kind.tag(), t.tag());
        }
        let n = self.node_mut(id)?;
        if n.event != event {
            (n.expr, n.time) = (String::new(), None);
            n.parts.clear();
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
            say!("no hay nada con id `{id}`", "nothing with id `{id}`");
        }
        Ok(())
    }

    /// Moves a node into a lane, a pool, a subprocess, or (with `None`) out of all of them.
    pub fn place_in(&mut self, id: &str, container: Option<&str>) -> Result<()> {
        if let Some(h) = self.node(id).ok_or_else(|| missing("node", id))?.attached.clone() {
            say!(
                "`{id}` es un evento de borde sobre `{h}`: va donde vaya su actividad",
                "`{id}` is a boundary event on `{h}`: it goes where its activity goes"
            );
        }
        let (pool, lane, parent) = match container {
            None => (None, None, None),
            Some(c) if self.lane(c).is_some() => {
                if self.sublanes(c).next().is_some() {
                    say!(
                        "el carril `{c}` tiene subcarriles: pon `{id}` en uno de ellos",
                        "lane `{c}` has sublanes: put `{id}` in one of them"
                    );
                }
                (self.lane(c).map(|l| l.pool.clone()), Some(c.to_string()), None)
            }
            Some(c) if self.pool(c).is_some() => {
                if self.lanes.iter().any(|l| l.pool == c) {
                    say!("el pool `{c}` tiene carriles: pon `{id}` en uno de ellos", "pool `{c}` has lanes: put `{id}` in one of them");
                }
                (Some(c.to_string()), None, None)
            }
            Some(c) => {
                let sp = self.node(c).ok_or_else(|| anyhow::anyhow!("no lane, pool or subprocess `{c}`"))?;
                if !sp.kind.is_subprocess() {
                    say!("`{c}` no es un subproceso", "`{c}` is not a subprocess");
                }
                // Not into itself or anything inside it.
                let mut at = Some(sp);
                while let Some(n) = at {
                    if n.id == id {
                        say!("`{id}` no puede ir dentro de sí mismo", "`{id}` cannot go inside itself");
                    }
                    at = n.parent.as_deref().and_then(|p| self.node(p));
                }
                (None, None, Some(c.to_string()))
            }
        };
        for n in self.nodes.iter_mut().filter(|n| n.id == id || n.attached.as_deref() == Some(id)) {
            (n.pool, n.lane, n.parent) = (pool.clone(), lane.clone(), parent.clone());
        }
        Ok(())
    }

    /// Moves nodes in front of or behind the others they overlap (their order in `nodes`, which
    /// `draw_order` and every format keep). Up and Down pass the next one drawn in the same layer.
    pub fn restack(&mut self, ids: &[String], to: Stack) {
        let picked = |n: &Node| ids.contains(&n.id);
        match to {
            Stack::Front | Stack::Back => {
                let (mut moved, rest): (Vec<Node>, Vec<Node>) = std::mem::take(&mut self.nodes).into_iter().partition(|n| picked(n));
                self.nodes = if to == Stack::Front {
                    [rest, moved].concat()
                } else {
                    moved.extend(rest);
                    moved
                };
            }
            Stack::Up | Stack::Down => {
                let layer = |d: &Diagram, i: usize| {
                    let n = &d.nodes[i];
                    (n.kind == Kind::Group, d.depth(n), n.kind == Kind::BoundaryEvent, n.parent.clone())
                };
                // Within a layer the drawing order is the index order, so swapping two neighbours
                // there swaps which is drawn on top. Walking from the far end lets several
                // picked nodes move one step each without passing one another.
                let mut seq = self.draw_order();
                if to == Stack::Up {
                    seq.reverse();
                }
                for k in 1..seq.len() {
                    let (i, j) = (seq[k], seq[k - 1]);
                    if picked(&self.nodes[i]) && !picked(&self.nodes[j]) && layer(self, i) == layer(self, j) {
                        self.nodes.swap(i, j);
                    }
                }
            }
        }
    }

    /// Resizes a pool or lane by hand. `w` goes to every pool (they share one width); `h` sets the
    /// height of a lane without sublanes or a pool without lanes. Never smaller than what is
    /// inside; everything below the old bottom edge moves with it, so lanes and pools underneath
    /// keep their elements.
    pub fn resize(&mut self, id: &str, w: Option<f64>, h: Option<f64>) -> Result<()> {
        let Some(old) = self.containers().get(id) else {
            say!("no hay pool ni carril `{}`", "no pool or lane `{}`", id);
        };
        if let Some(w) = w {
            if self.pool(id).is_none() {
                say!("`{}` es un carril: el ancho se cambia en su pool", "`{}` is a lane: change the width on its pool", id);
            }
            self.pools.iter_mut().for_each(|p| p.w = None);
            let least = self.containers().get(id).map_or(w, |r| r.w);
            self.pools.iter_mut().for_each(|p| p.w = Some(w.max(least)));
        }
        if let Some(h) = h {
            let leaf_lane = self.lane(id).is_some() && self.sublanes(id).next().is_none();
            let bare_pool = self.pool(id).is_some() && !self.lanes.iter().any(|l| l.pool == id);
            if !leaf_lane && !bare_pool {
                say!("`{}` tiene carriles: cambia el alto de cada carril", "`{}` has lanes: change the height of each lane instead", id);
            }
            let set = |d: &mut Diagram, v: Option<f64>| {
                if let Some(l) = d.lanes.iter_mut().find(|l| l.id == id) {
                    l.h = v;
                } else if let Some(p) = d.pools.iter_mut().find(|p| p.id == id) {
                    p.h = v;
                }
            };
            set(self, None);
            let least = self.containers().get(id).map_or(h, |r| r.h);
            set(self, Some(h.max(least)));
            let delta = h.max(least) - old.h;
            let line = old.bottom() - 1.0;
            if delta.abs() > f64::EPSILON {
                let below: Vec<String> =
                    self.nodes.iter().filter(|n| n.y.is_some() && self.rect(n).y >= line).map(|n| n.id.clone()).collect();
                for n in self.nodes.iter_mut().filter(|n| below.contains(&n.id)) {
                    n.y = n.y.map(|y| y + delta);
                }
            }
        }
        Ok(())
    }

    /// Adds a pool. The first pool takes in every node that is in none.
    pub fn add_pool(&mut self, name: &str) -> String {
        let id = self.fresh_id("Participant");
        let first = self.pools.is_empty();
        self.pools.push(Pool { id: id.clone(), name: name.into(), ..Default::default() });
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
        self.lanes.insert(at, Lane { id: id.clone(), name: name.into(), pool: pool.clone(), parent: None, ..Default::default() });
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
        self.lanes.insert(
            at,
            Lane { id: id.clone(), name: name.into(), pool: p.pool.clone(), parent: Some(parent.into()), ..Default::default() },
        );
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
            say!("no hay pool ni carril `{id}`", "no pool or lane `{id}`");
        }
        Ok(())
    }

    /// What goes with a node when it moves, is copied or removed: the nodes inside it and the
    /// boundary events on it.
    pub fn dependents<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.nodes.iter().filter(move |n| n.parent.as_deref() == Some(id) || n.attached.as_deref() == Some(id))
    }

    /// Removes a node, everything inside it or on it, and every flow touching them.
    pub fn remove_node(&mut self, id: &str) -> Result<()> {
        self.node(id).ok_or_else(|| missing("node", id))?;
        let mut gone = vec![id.to_string()];
        let mut i = 0;
        while i < gone.len() && i < self.nodes.len() + 1 {
            let kids: Vec<String> = self.dependents(&gone[i]).map(|n| n.id.clone()).filter(|k| !gone.contains(k)).collect();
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
            say!("no hay flujo `{id}`", "no flow `{id}`");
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
            todo.extend(self.dependents(&cur).map(|n| n.id.clone()));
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
            todo.extend(self.dependents(&id).map(|n| n.id.clone()));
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
                Some(p) if self.node(p).is_some_and(|p| p.kind.is_subprocess()) => Some(p.clone()),
                _ => None,
            };
            // A boundary event copied without its activity becomes a plain catching event.
            match m.attached.as_ref().map(|h| ids.get(h)) {
                Some(Some(h)) => m.attached = Some(h.clone()),
                Some(None) => (m.kind, m.attached, m.interrupting) = (Kind::IntermediateCatchEvent, None, true),
                None => {}
            }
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

    /// Errors and warnings, as text in `lang`, errors first.
    pub fn validate_in(&self, lang: Lang) -> Vec<String> {
        self.check().into_iter().map(|i| i.text(lang).to_string()).collect()
    }

    /// Every problem, errors first. Errors break the standard or the model (a flow to nowhere,
    /// a trigger where none fits); warnings are what is unfinished or advised (no end event, a
    /// task without a name). Neither stops the diagram from opening, drawing or saving.
    pub fn check(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        let mut say = |severity: Severity, es: String, en: String| issues.push(Issue { severity, es, en });
        self.structure_issues(&mut say);
        self.advice(&mut say);
        issues.sort_by_key(|i| i.severity);
        issues
    }

    fn structure_issues(&self, say: &mut impl FnMut(Severity, String, String)) {
        let mut seen = std::collections::HashSet::new();
        for id in self.nodes.iter().map(|n| &n.id).chain(self.pools.iter().map(|p| &p.id)).chain(self.lanes.iter().map(|l| &l.id)) {
            if !seen.insert(id) {
                say(Severity::Error, format!("id `{id}` repetido"), format!("duplicate id `{id}`"));
            }
        }
        // A receive task or event-based gateway may start the process in place of a start event.
        if !self.nodes.iter().any(|n| n.kind == Kind::StartEvent || n.instantiate) {
            say(Severity::Warning, "falta un evento de inicio".into(), "no start event".into());
        }
        if !self.nodes.iter().any(|n| n.kind == Kind::EndEvent) {
            say(Severity::Warning, "falta un evento de fin".into(), "no end event".into());
        }
        for l in &self.lanes {
            if self.pool(&l.pool).is_none() {
                say(
                    Severity::Error,
                    format!("el carril `{}` está en el pool `{}`, que no existe", l.id, l.pool),
                    format!("lane `{}` is in missing pool `{}`", l.id, l.pool),
                );
            }
            if let Some(p) = &l.parent
                && self.lane(p).is_none_or(|p| p.pool != l.pool)
            {
                say(
                    Severity::Error,
                    format!("el carril `{}` está dentro de `{p}`, que no es un carril de su pool", l.id),
                    format!("lane `{}` is inside `{p}`, which is not a lane of its pool", l.id),
                );
            }
        }
        self.flow_issues(say);
        self.node_issues(say);
        self.event_issues(say);
        self.activity_issues(say);
    }

    /// What is allowed but worth filling in: names, a gateway's choices, a timer's time.
    fn advice(&self, say: &mut impl FnMut(Severity, String, String)) {
        for n in &self.nodes {
            let id = &n.id;
            if n.name.trim().is_empty() && (n.kind.is_activity() || n.kind == Kind::TextAnnotation) {
                say(Severity::Warning, format!("`{id}` no tiene nombre"), format!("`{id}` has no name"));
            }
            if n.event == Some(Trigger::Timer) && n.expr.trim().is_empty() {
                say(Severity::Warning, format!("el temporizador `{id}` no dice cuándo"), format!("timer `{id}` does not say when"));
            }
            if n.event == Some(Trigger::Conditional) && n.expr.trim().is_empty() {
                say(
                    Severity::Warning,
                    format!("el evento condicional `{id}` no tiene condición"),
                    format!("conditional event `{id}` has no condition"),
                );
            }
            if matches!(n.kind, Kind::ExclusiveGateway | Kind::InclusiveGateway) {
                let outs: Vec<&Flow> = self.flows.iter().filter(|f| f.is_sequence() && f.source == n.id).collect();
                let blind = outs.iter().filter(|f| !f.default && f.name.trim().is_empty() && f.condition.trim().is_empty()).count();
                if outs.len() > 1 && blind > 0 {
                    say(
                        Severity::Warning,
                        format!("la compuerta `{id}` tiene {blind} salida(s) sin nombre ni condición"),
                        format!("gateway `{id}` has {blind} way(s) out with no name or condition"),
                    );
                }
            }
        }
    }

    fn flow_issues(&self, say: &mut impl FnMut(Severity, String, String)) {
        for f in &self.flows {
            let ends: Vec<Option<&Node>> = [&f.source, &f.target].iter().map(|e| self.node(e)).collect();
            for (end, n) in [&f.source, &f.target].iter().zip(&ends) {
                if n.is_none() && !(f.message && self.pool(end).is_some()) {
                    say(
                        Severity::Error,
                        format!("el flujo `{}` apunta a `{end}`, que no existe", f.id),
                        format!("flow `{}` points at missing node `{end}`", f.id),
                    );
                }
            }
            let pool = |e: &str| -> Option<String> { self.node(e).map_or(Some(e), |n| self.pool_of(n)).map(String::from) };
            if f.association {
                if !ends.iter().flatten().any(|n| n.kind.is_artifact()) && !self.compensates(&f.source, &f.target) {
                    say(
                        Severity::Error,
                        format!("la asociación `{}` no toca ningún dato ni anotación", f.id),
                        format!("association `{}` touches no data object, data store or annotation", f.id),
                    );
                }
            } else if f.message {
                if !self.pools.is_empty() && pool(&f.source) == pool(&f.target) {
                    say(
                        Severity::Error,
                        format!("el message flow `{}` queda dentro de un mismo pool; usa un flujo de secuencia", f.id),
                        format!("message flow `{}` stays inside one pool; use a sequence flow", f.id),
                    );
                }
            } else if let (Some(s), Some(t)) = (ends[0], ends[1]) {
                if self.pool_of(s) != self.pool_of(t) {
                    say(
                        Severity::Error,
                        format!("el flujo de secuencia `{}` cruza pools; usa un message flow", f.id),
                        format!("sequence flow `{}` crosses pools; use a message flow", f.id),
                    );
                }
                if s.parent != t.parent {
                    say(
                        Severity::Error,
                        format!("el flujo de secuencia `{}` cruza el borde de un subproceso", f.id),
                        format!("sequence flow `{}` crosses a subprocess border", f.id),
                    );
                }
            }
        }
    }

    fn node_issues(&self, say: &mut impl FnMut(Severity, String, String)) {
        for n in &self.nodes {
            let id = &n.id;
            if let Some(p) = &n.parent
                && self.node(p).is_none_or(|p| !p.kind.is_subprocess())
            {
                say(
                    Severity::Error,
                    format!("`{id}` está dentro de `{p}`, que no es un subproceso"),
                    format!("`{id}` is inside `{p}`, which is not a subprocess"),
                );
            }
            if n.kind.is_artifact() {
                if !n.expr.is_empty() || n.event.is_some() {
                    say(
                        Severity::Error,
                        format!("`{id}` es un artefacto y no lleva disparador"),
                        format!("`{id}` is an artifact and takes no trigger"),
                    );
                }
                continue; // outside the sequence flow: no lanes or flow counts to check
            }
            if let Some(l) = n.lane.as_deref()
                && self.sublanes(l).next().is_some()
            {
                say(
                    Severity::Error,
                    format!("`{id}` está en el carril `{l}`, que tiene subcarriles: ponlo en uno de ellos"),
                    format!("`{id}` is in lane `{l}`, which has sublanes: put it in one of them"),
                );
            }
            if n.parent.is_none() && !self.pools.is_empty() {
                match self.pool_of(n) {
                    None => {
                        say(Severity::Warning, format!("`{id}` está fuera de todos los pools"), format!("`{id}` is outside every pool"))
                    }
                    Some(p) if self.lane_of(n).is_none() && self.lanes.iter().any(|l| l.pool == p) => say(
                        Severity::Warning,
                        format!("`{id}` está en el pool `{p}` pero en ninguno de sus carriles"),
                        format!("`{id}` is in pool `{p}` but in none of its lanes"),
                    ),
                    _ => {}
                }
            }
            if let Some(t) = n.event
                && !self.trigger_allowed(n, t)
            {
                say(
                    Severity::Error,
                    format!("`{id}` es un {} y no admite el disparador `{}` ahí", n.kind.tag(), t.tag()),
                    format!("`{id}` is a {} and cannot have a `{}` trigger there", n.kind.tag(), t.tag()),
                );
            }
            let seq = |f: &&Flow| f.is_sequence();
            let ins = self.flows.iter().filter(seq).filter(|f| f.target == n.id).count();
            let outs = self.flows.iter().filter(seq).filter(|f| f.source == n.id).count();
            let (need_in, need_out) = self.needs_flows(n);
            // Inside a subprocess, flow starts and ends at its own start/end events.
            if need_in && ins == 0 {
                say(Severity::Warning, format!("`{id}` no tiene flujo de entrada"), format!("`{id}` has no incoming flow"));
            }
            if need_out && outs == 0 {
                say(Severity::Warning, format!("`{id}` no tiene flujo de salida"), format!("`{id}` has no outgoing flow"));
            }
            if n.kind.is_gateway() && ins < 2 && outs < 2 {
                say(
                    Severity::Warning,
                    format!("la compuerta `{id}` no bifurca ni une"),
                    format!("gateway `{id}` neither splits nor joins"),
                );
            }
        }
    }
}

impl Diagram {
    /// Whether a node needs an incoming and an outgoing sequence flow. Start and boundary
    /// events, catching links, event subprocesses, compensation activities and anything inside
    /// an ad hoc subprocess start without one; end events, throwing links and the rest of those
    /// end without one.
    /// A compensation boundary event linked to the activity that undoes its host: the one
    /// association between two flow nodes.
    pub fn compensates(&self, source: &str, target: &str) -> bool {
        let (s, t) = (self.node(source), self.node(target));
        s.is_some_and(|s| s.kind == Kind::BoundaryEvent && s.event == Some(Trigger::Compensation)) && t.is_some_and(|t| t.compensation)
    }

    fn needs_flows(&self, n: &Node) -> (bool, bool) {
        let free = n.kind == Kind::EventSubProcess
            || n.compensation
            || n.parent.as_deref().and_then(|p| self.node(p)).is_some_and(|p| p.kind == Kind::AdHocSubProcess);
        let link = n.event == Some(Trigger::Link);
        let need_in = !free
            && !n.instantiate
            && !matches!(n.kind, Kind::StartEvent | Kind::BoundaryEvent)
            && !(link && n.kind == Kind::IntermediateCatchEvent);
        let compensate_boundary = n.kind == Kind::BoundaryEvent && n.event == Some(Trigger::Compensation);
        let need_out = !free && !compensate_boundary && n.kind != Kind::EndEvent && !(link && n.kind == Kind::IntermediateThrowEvent);
        (need_in, need_out)
    }

    /// Boundary, event subprocess, transaction, link and multiple event rules.
    fn event_issues(&self, say: &mut impl FnMut(Severity, String, String)) {
        let inside = |n: &Node, k: Kind| {
            let mut at = n.parent.as_deref().and_then(|p| self.node(p));
            for _ in 0..64 {
                match at {
                    Some(p) if p.kind == k => return true,
                    Some(p) => at = p.parent.as_deref().and_then(|q| self.node(q)),
                    None => return false,
                }
            }
            false
        };
        for n in self.nodes.iter().filter(|n| n.kind.is_event()) {
            let id = &n.id;
            if n.kind == Kind::BoundaryEvent {
                match n.attached.as_deref().map(|h| (h, self.node(h))) {
                    None => say(
                        Severity::Error,
                        format!("el evento de borde `{id}` no está sobre ninguna actividad"),
                        format!("boundary event `{id}` is on no activity"),
                    ),
                    Some((h, host)) if !host.is_some_and(|h| h.kind.is_activity()) => say(
                        Severity::Error,
                        format!("el evento de borde `{id}` está sobre `{h}`, que no es una actividad"),
                        format!("boundary event `{id}` is on `{h}`, which is not an activity"),
                    ),
                    Some((h, host)) if n.event == Some(Trigger::Cancel) && host.is_some_and(|h| h.kind != Kind::Transaction) => say(
                        Severity::Error,
                        format!("el evento de cancelación `{id}` solo va sobre una transacción, y `{h}` no lo es"),
                        format!("cancel event `{id}` only goes on a transaction, and `{h}` is not one"),
                    ),
                    _ => {}
                }
                if n.event.is_none() {
                    say(
                        Severity::Error,
                        format!("el evento de borde `{id}` necesita un disparador"),
                        format!("boundary event `{id}` needs a trigger"),
                    );
                }
            }
            if !n.interrupting
                && !(matches!(n.kind, Kind::BoundaryEvent | Kind::StartEvent)
                    && !matches!(n.event, Some(Trigger::Error | Trigger::Cancel | Trigger::Compensation)))
            {
                say(
                    Severity::Error,
                    format!("`{id}` no puede ser un evento que no interrumpe"),
                    format!("`{id}` cannot be a non-interrupting event"),
                );
            }
            if n.kind == Kind::EndEvent && n.event == Some(Trigger::Cancel) && !inside(n, Kind::Transaction) {
                say(
                    Severity::Error,
                    format!("el fin de cancelación `{id}` solo va dentro de una transacción"),
                    format!("cancel end event `{id}` only goes inside a transaction"),
                );
            }
            if n.event.is_some_and(Trigger::is_multiple) && n.parts.len() < 2 {
                say(
                    Severity::Error,
                    format!("el evento múltiple `{id}` necesita al menos dos disparadores"),
                    format!("multiple event `{id}` needs at least two triggers"),
                );
            }
            if n.event == Some(Trigger::Link) && n.kind == Kind::IntermediateThrowEvent {
                let catcher = self.nodes.iter().any(|c| {
                    c.kind == Kind::IntermediateCatchEvent
                        && c.event == Some(Trigger::Link)
                        && c.name == n.name
                        && self.pool_of(c) == self.pool_of(n)
                });
                if !catcher {
                    say(
                        Severity::Warning,
                        format!("el enlace `{id}` no tiene un evento de enlace que lo reciba con el mismo nombre"),
                        format!("link `{id}` has no catching link event with the same name"),
                    );
                }
            }
        }
        for sp in self.nodes.iter().filter(|n| n.kind == Kind::EventSubProcess) {
            let starts: Vec<&Node> = self.children(&sp.id).filter(|c| c.kind == Kind::StartEvent).collect();
            if starts.len() != 1 || starts[0].event.is_none() {
                say(
                    Severity::Error,
                    format!("el subproceso de evento `{}` necesita un único inicio con disparador", sp.id),
                    format!("event subprocess `{}` needs exactly one start event with a trigger", sp.id),
                );
            }
            if self.flows.iter().any(|f| f.is_sequence() && (f.source == sp.id || f.target == sp.id)) {
                say(
                    Severity::Error,
                    format!("el subproceso de evento `{}` no se conecta con flujos de secuencia", sp.id),
                    format!("event subprocess `{}` takes no sequence flows", sp.id),
                );
            }
        }
    }

    /// Default flows and markers on activities.
    fn activity_issues(&self, say: &mut impl FnMut(Severity, String, String)) {
        for f in self.flows.iter().filter(|f| f.default) {
            let k = self.node(&f.source).map(|n| n.kind);
            if !k.is_some_and(|k| k.is_activity() || matches!(k, Kind::ExclusiveGateway | Kind::InclusiveGateway | Kind::ComplexGateway)) {
                say(
                    Severity::Error,
                    format!(
                        "el flujo `{}` es por defecto, pero solo una actividad o una compuerta exclusiva, inclusiva o compleja tienen uno",
                        f.id
                    ),
                    format!("flow `{}` is a default, but only activities and exclusive, inclusive or complex gateways have one", f.id),
                );
            }
            if self.flows.iter().filter(|g| g.default && g.source == f.source).count() > 1 {
                say(
                    Severity::Error,
                    format!("`{}` tiene más de un flujo por defecto", f.source),
                    format!("`{}` has more than one default flow", f.source),
                );
            }
        }
        for n in self.nodes.iter().filter(|n| n.instantiate || n.parallel) {
            if !matches!(n.kind, Kind::ReceiveTask | Kind::EventBasedGateway) {
                say(
                    Severity::Error,
                    format!("`{}` no puede iniciar el proceso: solo una tarea de recepción o una compuerta basada en eventos", n.id),
                    format!("`{}` cannot start the process: only a receive task or an event-based gateway can", n.id),
                );
            } else if n.parallel && (n.kind != Kind::EventBasedGateway || !n.instantiate) {
                say(
                    Severity::Error,
                    format!("`{}`: solo una compuerta basada en eventos que inicia el proceso espera todos sus eventos", n.id),
                    format!("`{}`: only an event-based gateway that starts the process waits for all its events", n.id),
                );
            }
            // Incoming flows are left alone: tools export them (e.g. a loop back to the gateway).
        }
        for n in self.nodes.iter().filter(|n| n.repeat.is_none() && !(n.loop_expr.is_empty() && n.completion.is_empty())) {
            say(
                Severity::Error,
                format!("`{}` tiene condición de bucle o de término, pero no es un bucle ni una multiinstancia", n.id),
                format!("`{}` has a loop or completion condition but is no loop or multi-instance", n.id),
            );
        }
        for n in self.nodes.iter().filter(|n| !n.state.is_empty() && !matches!(n.kind, Kind::DataObject | Kind::DataStore)) {
            say(
                Severity::Error,
                format!("`{}` tiene un estado, pero solo los datos lo tienen", n.id),
                format!("`{}` has a state, but only data does", n.id),
            );
        }
        for f in self.flows.iter().filter(|f| f.direction.is_some() && !f.association) {
            say(
                Severity::Error,
                format!("el flujo `{}` tiene dirección, pero solo una asociación la tiene", f.id),
                format!("flow `{}` has a direction, but only associations do", f.id),
            );
        }
        for n in self.nodes.iter().filter(|n| (n.repeat.is_some() || n.compensation) && !n.kind.is_activity()) {
            say(
                Severity::Error,
                format!("`{}` no es una actividad: no lleva marcador de bucle ni de compensación", n.id),
                format!("`{}` is not an activity: it takes no loop or compensation marker", n.id),
            );
        }
    }
}

/// Where `Diagram::restack` moves nodes in the drawing order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stack {
    Front,
    Up,
    Down,
    Back,
}

/// How bad a validation issue is. Errors sort first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Breaks the standard or the model: something is wrongly written.
    Error,
    /// Allowed, but unfinished or advised against: something is missing or empty.
    Warning,
}

/// One validation finding, in both languages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    pub severity: Severity,
    pub es: String,
    pub en: String,
}

impl Issue {
    pub fn text(&self, lang: Lang) -> &str {
        if lang == Lang::Es { &self.es } else { &self.en }
    }

    /// The element it is about: the first id in backquotes.
    pub fn subject(&self) -> Option<&str> {
        self.en.split('`').nth(1)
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
        "svg" => say!("SVG solo se exporta", "SVG is export-only"),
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

/// Line and column (from 1) of a byte offset.
fn line_col(text: &str, at: usize) -> (usize, usize) {
    let before = &text[..text.floor_char_boundary(at.min(text.len()))];
    (before.matches('\n').count() + 1, before.chars().rev().take_while(|c| *c != '\n').count() + 1)
}

/// JSON cut short at its first error and closed again, so what came before it can be read:
/// the value, and the error's line, column and message. A whole document comes back as is.
pub fn json_partial(text: &str) -> (Value, Option<(usize, usize, String)>) {
    let err = match serde_json::from_str::<Value>(text) {
        Ok(v) => return (v, None),
        Err(e) => e,
    };
    let (line, col) = (err.line(), err.column());
    let at = text.split_inclusive('\n').take(line.saturating_sub(1)).map(str::len).sum::<usize>() + col.saturating_sub(1);
    let head = &text[..text.floor_char_boundary(at.min(text.len()))];
    // Where a value may end: before a comma, or just inside an opening bracket.
    let (mut stack, mut cuts, mut in_str, mut esc) = (Vec::new(), Vec::new(), false, false);
    for (i, c) in head.char_indices() {
        match (in_str, esc, c) {
            (true, true, _) => esc = false,
            (true, false, '\\') => esc = true,
            (true, false, '"') => in_str = false,
            (true, ..) => {}
            (false, _, '"') => in_str = true,
            (false, _, '{' | '[') => {
                stack.push(c);
                cuts.push((i + 1, stack.clone()));
            }
            (false, _, '}' | ']') => {
                stack.pop();
                cuts.push((i + 1, stack.clone()));
            }
            (false, _, ',') => cuts.push((i, stack.clone())),
            _ => {}
        }
    }
    let message = err.to_string();
    for (cut, open) in cuts.into_iter().rev().take(200) {
        let mut s = head[..cut].trim_end().trim_end_matches(',').to_string();
        // A key without its value (`"a":`) cannot stay.
        if s.trim_end().ends_with(':') {
            continue;
        }
        for c in open.iter().rev() {
            s.push(if *c == '{' { '}' } else { ']' });
        }
        if let Ok(v) = serde_json::from_str::<Value>(&s) {
            return (v, Some((line, col, message)));
        }
    }
    (Value::Null, Some((line, col, message)))
}

/// Reads as much of a file as is well written, never failing on its content: the diagram up
/// to the first syntax error, and that error (with its line) as an `Issue`. The rest of the
/// file is not lost: the diagram is marked so it is not saved over the source. Only an
/// unknown or export-only extension is an `Err`.
pub fn parse_tolerant(path: &Path, text: &str) -> Result<(Diagram, Vec<Issue>)> {
    let fmt = format_of(path)?;
    let mut issues = Vec::new();
    let mut broken = |line: usize, col: usize, msg: &str| {
        issues.push(Issue {
            severity: Severity::Error,
            es: format!("el archivo está mal escrito en la línea {line}, columna {col} ({msg}); se muestra lo que se leyó hasta ahí"),
            en: format!("the file is malformed at line {line}, column {col} ({msg}); showing what was read up to there"),
        });
        line
    };
    let (mut d, cut) = match fmt {
        "svg" => say!("SVG solo se exporta", "SVG is export-only"),
        "bpmn" => {
            let (d, e) = bpmn::parse_partial(text);
            let cut = e.map(|(at, m)| {
                let (l, c) = line_col(text, at);
                broken(l, c, &m)
            });
            (d, cut)
        }
        "mmd" => {
            let (d, found) = mermaid::parse_checked(text);
            issues.extend(found);
            (d, None)
        }
        _ => {
            let (v, e) = json_partial(text);
            let cut = e.map(|(l, c, m)| broken(l, c, &m));
            let whole = v.to_string();
            let read = match fmt {
                "excalidraw" => excalidraw::parse(&whole),
                "n8n.json" => n8n::parse(&whole),
                _ => Ok(diagram_from_value(&v)),
            };
            match read {
                Ok(d) => (d, cut),
                Err(e) => {
                    issues.push(Issue {
                        severity: Severity::Error,
                        es: format!("no se reconoce el contenido: {e}"),
                        en: format!("the content is not recognised: {e}"),
                    });
                    (Diagram::default(), Some(1))
                }
            }
        }
    };
    if let Some(line) = cut {
        d.unsupported.push(format!("resto del archivo desde la línea {line}"));
    }
    d.layout();
    Ok((d, issues))
}

/// The internal JSON, element by element: one that does not read (cut short) is left out.
fn diagram_from_value(v: &Value) -> Diagram {
    fn each<T: serde::de::DeserializeOwned>(v: &Value) -> Vec<T> {
        v.as_array().into_iter().flatten().filter_map(|x| serde_json::from_value(x.clone()).ok()).collect()
    }
    Diagram {
        name: v["name"].as_str().unwrap_or_default().into(),
        pools: each(&v["pools"]),
        lanes: each(&v["lanes"]),
        nodes: each(&v["nodes"]),
        flows: each(&v["flows"]),
        unsupported: each(&v["unsupported"]),
        raw: serde_json::from_value(v["raw"].clone()).unwrap_or_default(),
        process: serde_json::from_value(v["process"].clone()).unwrap_or_default(),
    }
}

/// `parse_tolerant` on a file on disk.
pub fn load_tolerant(path: &Path) -> Result<(Diagram, Vec<Issue>)> {
    let text = std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    parse_tolerant(path, &text)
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
        say!(
            "no se sobrescribe: el archivo tiene elementos que bpmn-craft aún no modela ({}) y se perderían. Guárdalo o conviértelo en un archivo nuevo.",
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

    fn catalog() -> Diagram {
        load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/catalogo.bpmn"))).unwrap()
    }

    /// What BPMN says about one node, past its position.
    fn meaning(n: &Node) -> String {
        format!("{} {:?} {:?} {:?} {} {}", n.kind.tag(), n.event, n.parent, n.expr, n.extras().join(" "), n.name)
    }

    #[test]
    fn the_catalog_has_every_element_and_is_valid() {
        let d = catalog();
        assert_eq!(d.validate(), Vec::<String>::new());
        for k in Kind::ALL {
            assert!(d.nodes.iter().any(|n| n.kind == k), "no {}", k.tag());
        }
        for t in Trigger::ALL {
            assert!(d.nodes.iter().any(|n| n.event == Some(t) || n.parts.contains(&t)), "no {}", t.tag());
        }
        for r in Repeat::ALL {
            assert!(d.nodes.iter().any(|n| n.repeat == Some(r)), "no {}", r.tag());
        }
        assert!(d.nodes.iter().any(|n| !n.interrupting) && d.nodes.iter().any(|n| n.compensation) && d.nodes.iter().any(|n| n.collection));
        assert!(d.flows.iter().any(|f| f.default) && d.flows.iter().any(|f| f.direction.is_some()));
        let has = |p: &dyn Fn(&Node) -> bool| d.nodes.iter().any(p);
        assert!(has(&|n| !n.state.is_empty()) && has(&|n| !n.loop_expr.is_empty()) && has(&|n| !n.completion.is_empty()));
        assert!(has(&|n| n.instantiate && n.kind == Kind::ReceiveTask) && has(&|n| n.parallel));
    }

    #[test]
    fn every_format_keeps_the_whole_catalog() {
        let d = catalog();
        let mut want: Vec<String> = d.nodes.iter().map(meaning).collect();
        want.sort();
        let defaults = |d: &Diagram| {
            d.flows
                .iter()
                .filter(|f| f.default || f.direction.is_some())
                .map(|f| (f.source.clone(), f.target.clone(), f.direction))
                .collect::<Vec<_>>()
        };
        for ext in ["bpmn", "mmd", "excalidraw"] {
            let p = Path::new("x").with_extension(ext);
            let back = parse(&p, &render(&p, &d).unwrap()).unwrap();
            let mut got: Vec<String> = back.nodes.iter().map(meaning).collect();
            got.sort();
            assert_eq!(got, want, "{ext}");
            assert_eq!(defaults(&back), defaults(&d), "{ext}");
            assert_eq!(back.validate(), Vec::<String>::new(), "{ext}");
        }
    }

    /// n8n carries everything: nodes and sticky notes hold the BPMN details in their notes.
    #[test]
    fn every_example_comes_back_whole_from_n8n() {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"));
        let p = Path::new("x.n8n.json");
        for e in std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "bpmn")) {
            let d = load(&e.path()).unwrap();
            let back = parse(p, &render(p, &d).unwrap()).unwrap();
            for (a, b) in back.nodes.iter().zip(&d.nodes) {
                assert_eq!(a, b, "{}", e.path().display());
            }
            for (a, b) in back.flows.iter().zip(&d.flows) {
                assert_eq!(a, b, "{}", e.path().display());
            }
            assert_eq!(back, d, "{}", e.path().display());
        }
    }

    #[test]
    fn boundary_events_follow_their_activity_and_the_rules() {
        let mut d = sample();
        let b = d.add_node(Kind::BoundaryEvent, "late", None, None).unwrap();
        assert!(d.attach(&b, "gw").is_err(), "gateways take no boundary events");
        d.attach(&b, "ship").unwrap();
        d.set_event(&b, Some(Trigger::Timer)).unwrap();
        d.connect(&b, "cancel", "", false).unwrap();
        assert_eq!(d.validate(), ["el temporizador `BoundaryEvent_1` no dice cuándo"]);
        assert_eq!(d.check()[0].severity, Severity::Warning);
        let before = d.rect(d.node(&b).unwrap());
        d.translate("ship", 30.0, 10.0);
        assert_eq!(d.rect(d.node(&b).unwrap()).x, before.x + 30.0, "moves with its activity");
        d.set_event(&b, Some(Trigger::Cancel)).unwrap();
        assert!(d.validate().iter().any(|i| i.contains("transacción")), "cancel only on a transaction");
        d.set_event(&b, Some(Trigger::Error)).unwrap();
        d.node_mut(&b).unwrap().interrupting = false;
        assert!(d.validate().iter().any(|i| i.contains("no interrumpe")), "an error always interrupts");
        d.remove_node("ship").unwrap();
        assert!(d.node(&b).is_none(), "goes with its activity");
    }

    #[test]
    fn defaults_links_and_multiple_events_are_checked() {
        let mut d = sample();
        let yes = d.flows.iter().find(|f| f.name == "yes").unwrap().id.clone();
        let no = d.flows.iter().find(|f| f.name == "no").unwrap().id.clone();
        d.set_condition(&yes, "${stock}").unwrap();
        d.set_default(&no, true).unwrap();
        d.set_default(&yes, true).unwrap();
        assert!(!d.flows.iter().find(|f| f.id == no).unwrap().default, "one default per source");
        assert!(d.flows.iter().find(|f| f.id == yes).unwrap().condition.is_empty(), "a default has no condition");
        let first = d.flows.iter().find(|f| f.source == "start").unwrap().id.clone();
        assert!(d.set_default(&first, true).is_err(), "not out of an event");
        let jump = d.add_node(Kind::IntermediateThrowEvent, "to end", None, Some(("cancel", ""))).unwrap();
        d.set_event(&jump, Some(Trigger::Link)).unwrap();
        assert!(d.validate().iter().any(|i| i.contains("enlace")), "{:?}", d.validate());
        let land = d.add_node(Kind::IntermediateCatchEvent, "to end", None, None).unwrap();
        d.set_event(&land, Some(Trigger::Link)).unwrap();
        d.connect(&land, "end", "", false).unwrap();
        assert!(d.validate().is_empty(), "{:?}", d.validate());
        d.set_event("start", Some(Trigger::Multiple)).unwrap();
        assert!(d.validate().iter().any(|i| i.contains("dos disparadores")));
        d.set_parts("start", &[Trigger::Message, Trigger::Timer]).unwrap();
        assert!(d.validate().is_empty(), "{:?}", d.validate());
    }

    #[test]
    fn pools_and_lanes_resize_by_hand_and_carry_what_is_below() {
        let mut d = crate::bpmn::parse(crate::bpmn::tests::BIZAGI_LIKE).unwrap();
        d.relayout();
        let b = d.containers();
        let (l1, l2) = (b.get("l1").unwrap(), b.get("l2").unwrap());
        let below = d.nodes.iter().find(|n| n.lane.as_deref() == Some("l2")).unwrap().id.clone();
        let y0 = d.node(&below).unwrap().y.unwrap();

        d.resize("l1", None, Some(l1.h + 80.0)).unwrap();
        let b = d.containers();
        assert_eq!(b.get("l1").unwrap().h, l1.h + 80.0);
        assert_eq!(b.get("l2").unwrap().y, l2.y + 80.0, "the lane below moves down");
        assert_eq!(d.node(&below).unwrap().y.unwrap(), y0 + 80.0, "and its elements with it");
        assert_eq!(d.lane_of(d.node(&below).unwrap()), Some("l2"));

        d.resize("l1", None, Some(1.0)).unwrap();
        assert_eq!(d.containers().get("l1").unwrap().h, l1.h, "never smaller than its content");
        assert_eq!(d.node(&below).unwrap().y.unwrap(), y0);

        let w = d.containers().get("pv").unwrap().w;
        d.resize("pv", Some(w + 300.0), None).unwrap();
        let b = d.containers();
        assert_eq!((b.get("pv").unwrap().w, b.get("pc").unwrap().w), (w + 300.0, w + 300.0), "pools share one width");
        assert!(d.resize("l1", Some(500.0), None).is_err(), "a lane's width is its pool's");
        assert!(d.resize("pv", None, Some(500.0)).is_err(), "a pool with lanes grows by its lanes");
        for ext in ["bpmn", "mmd", "excalidraw"] {
            let p = Path::new("x").with_extension(ext);
            let back = parse(&p, &render(&p, &d).unwrap()).unwrap();
            assert_eq!(back.containers(), d.containers(), "{ext}: sizes survive saving");
        }
        assert!(d.validate().is_empty(), "{:?}", d.validate());
    }

    #[test]
    fn restack_moves_nodes_in_the_drawing_order_and_formats_keep_it() {
        let mut d = Diagram::default();
        for id in ["a", "b", "c", "d"] {
            d.nodes.push(Node::new(id, Kind::Task, id));
        }
        let ids = |d: &Diagram| d.draw_order().into_iter().map(|i| d.nodes[i].id.clone()).collect::<Vec<_>>().join("");
        d.restack(&["b".into()], Stack::Front);
        assert_eq!(ids(&d), "acdb");
        d.restack(&["b".into()], Stack::Back);
        assert_eq!(ids(&d), "bacd");
        d.restack(&["b".into(), "a".into()], Stack::Up);
        assert_eq!(ids(&d), "cbad");
        d.restack(&["d".into()], Stack::Down);
        assert_eq!(ids(&d), "cbda");
        d.restack(&["c".into()], Stack::Down);
        assert_eq!(ids(&d), "cbda", "already at the back");
        for (i, n) in d.nodes.iter_mut().enumerate() {
            (n.x, n.y) = (Some(100.0 + 10.0 * i as f64), Some(100.0));
        }
        for ext in ["bpmn", "excalidraw", "mmd"] {
            let p = Path::new("x").with_extension(ext);
            assert_eq!(ids(&parse(&p, &render(&p, &d).unwrap()).unwrap()), "cbda", "{ext}");
        }
    }

    /// A file broken halfway still opens with what comes before the break, the break is an
    /// error with its line, and the diagram will not be saved over the file.
    #[test]
    fn broken_files_show_what_is_well_written_and_say_where_they_break() {
        let d = sample();
        for ext in ["bpmn", "n8n.json", "excalidraw", "json"] {
            let p = Path::new("x").with_extension(ext);
            let text = render(&p, &d).unwrap();
            let cut = &text[..text.len() * 3 / 5];
            assert!(parse(&p, cut).is_err(), "{ext}: strict reading refuses it");
            let (got, issues) = parse_tolerant(&p, cut).unwrap();
            assert!(!got.nodes.is_empty() && got.nodes.len() <= d.nodes.len(), "{ext}: {} nodes", got.nodes.len());
            assert_eq!(issues.len(), 1, "{ext}: {issues:?}");
            assert_eq!(issues[0].severity, Severity::Error);
            assert!(issues[0].es.contains("línea"), "{}", issues[0].es);
            assert!(ensure_editable(&got).is_err(), "{ext}: not saved over the broken file");
            let (whole, none) = parse_tolerant(&p, &text).unwrap();
            assert!(none.is_empty() && whole.nodes.len() == d.nodes.len(), "{ext}");
        }
        let mmd = "flowchart LR\n  a([Inicio]) --> b[Tarea]\n  subgraph s[Equipo]\n  ??? !!!\n  b --> c(((Fin)))\n";
        let (got, issues) = parse_tolerant(Path::new("x.mmd"), mmd).unwrap();
        assert_eq!(got.nodes.len(), 3, "{:?}", got.nodes);
        let text: Vec<&str> = issues.iter().map(|i| i.es.as_str()).collect();
        assert!(text.iter().any(|t| t.starts_with("línea 4")) && text.iter().any(|t| t.contains("falta su `end`")), "{text:?}");
    }

    /// Errors (wrongly written) come before warnings (missing or advised), and neither keeps
    /// the diagram from being used.
    #[test]
    fn errors_and_warnings_are_told_apart() {
        let mut d = sample();
        d.node_mut("ship").unwrap().name.clear();
        d.flows.push(Flow { id: "bad".into(), source: "ship".into(), target: "nowhere".into(), ..Default::default() });
        let issues = d.check();
        assert_eq!(issues[0].severity, Severity::Error, "{issues:?}");
        assert_eq!(issues[0].subject(), Some("bad"));
        assert!(issues.iter().any(|i| i.severity == Severity::Warning && i.es == "`ship` no tiene nombre"), "{issues:?}");
        assert!(issues.windows(2).all(|w| w[0].severity <= w[1].severity));
    }
}
