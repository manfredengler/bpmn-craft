//! BPMN 2.0 XML: the interchange format Bizagi, Camunda, Flowable, Signavio and bpmn.io share.
//! Elements are matched by local name, so `bpmn:`, `bpmn2:` and unprefixed files all read.
//! Pools come from `collaboration/participant`, lanes from `laneSet/lane/flowNodeRef`,
//! nesting from `subProcess`; pool and lane bounds are recomputed from their content.

use crate::{Diagram, Direction, Flow, Io, Kind, Lane, Node, Pool, Raw, Repeat, TimeKind, Trigger};
use anyhow::Result;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Containers and decorations that carry nothing this model needs.
const IGNORED: &[&str] = &[
    "definitions",
    "process",
    "collaboration",
    "laneSet",
    "flowNodeRef",
    "incoming",
    "outgoing",
    "documentation",
    "extensionElements",
    "n8n",
    // Read as text: expressions, annotation text, data association ends.
    "conditionExpression",
    "timeDuration",
    "timeDate",
    "timeCycle",
    "condition",
    "loopCondition",
    "loopCardinality",
    "completionCondition",
    "text",
    "sourceRef",
    "targetRef",
    "childLaneSet",
    // The object behind a data object reference: read for `isCollection`, its id is regenerated.
    "dataObject",
    // A group's name lives in a category value, read by id.
    "category",
    "categoryValue",
    "BPMNDiagram",
    "BPMNPlane",
    "BPMNShape",
    "BPMNEdge",
    "BPMNLabel",
    "Bounds",
    "waypoint",
    "BPMNLabelStyle",
    "Font",
];

/// The text an element holds that this reader keeps; `in_lane` while inside a lane.
fn slot_of(tag: &str, in_lane: bool) -> Option<Slot> {
    match tag {
        "flowNodeRef" if in_lane => Some(Slot::LaneRef),
        "condition" => Some(Slot::EventCondition),
        "conditionExpression" => Some(Slot::FlowCondition),
        "loopCondition" | "loopCardinality" => Some(Slot::Loop),
        "completionCondition" => Some(Slot::Completion),
        "n8n" => Some(Slot::N8n),
        "text" => Some(Slot::AnnotationText),
        "sourceRef" => Some(Slot::AssocSource),
        "targetRef" => Some(Slot::AssocTarget),
        t => TimeKind::from_tag(t).filter(|_| t.starts_with("time")).map(Slot::Time),
    }
}

/// Attributes of a flow node or artifact that this model reads.
const NODE_ATTRS: &[&str] = &[
    "id",
    "name",
    "attachedToRef",
    "cancelActivity",
    "isInterrupting",
    "isForCompensation",
    "instantiate",
    "eventGatewayType",
    "parallelMultiple",
    "dataObjectRef",
    "categoryValueRef",
    "default",
    "triggeredByEvent",
];
/// The namespaces every written file declares.
const OUR_PREFIXES: &[&str] = &["xmlns:bpmn", "xmlns:bpmndi", "xmlns:dc", "xmlns:di", "xmlns:xsi", "xmlns:craft"];

/// An element whose text this reader keeps.
#[derive(Clone, Copy)]
enum Slot {
    LaneRef,
    Time(TimeKind),
    EventCondition,
    FlowCondition,
    Loop,
    Completion,
    AnnotationText,
    AssocSource,
    AssocTarget,
    /// The n8n node a node stands for (bpmn-craft's own extension).
    N8n,
}

fn attr(e: &BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == key.as_bytes())
        .and_then(|a| a.normalized_value(quick_xml::XmlVersion::Implicit1_0).ok())
        .map(|v| v.into_owned())
}

fn local(name: quick_xml::name::LocalName) -> String {
    String::from_utf8_lossy(name.as_ref()).into_owned()
}

/// The attributes of `e` other than `known`, as written back (` key="value"`).
/// Whether `s` is a plain XML name: a letter or `_` first, then letters, digits, `_ - . :`.
fn xml_name(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_alphabetic() || f == '_') && c.all(|ch| ch.is_alphanumeric() || "_-.:".contains(ch))
}

fn other_attrs(e: &BytesStart, known: &[&str]) -> String {
    let mut out = String::new();
    for a in e.attributes().flatten() {
        let key = String::from_utf8_lossy(a.key.as_ref()).into_owned();
        // A broken name (`a"b`), read leniently, would make the saved file unreadable.
        if known.contains(&key.as_str()) || !xml_name(&key) {
            continue;
        }
        let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|v| v.into_owned()).unwrap_or_default();
        out += &format!(" {key}=\"{}\"", esc(&v));
    }
    out
}

/// What an open element is, for where the XML this model does not read inside it is kept.
#[derive(Clone, PartialEq)]
enum Owner {
    Root,
    Process(String),
    Node(usize),
    Flow(usize),
    Lane(usize),
    /// An event definition (by its tag) of the node at this index.
    Def(usize, String),
    /// The `dataObject` at this index of `Reading::objects`.
    Object(usize),
    /// The participant at this index of `Reading::participants`.
    Participant(usize),
    Collaboration,
    /// A process's own `ioSpecification`: its inputs and outputs are read as data objects.
    ProcessIo,
    Ext,
    /// The drawing (`BPMNDiagram`), written anew: a vendor's styles in it are let go.
    Drawing,
    /// Read and written by this model (`inputSet`…), or holding nothing it keeps.
    Other,
}

/// Root elements that are diagrams of their own, kept out (their drawing would be lost).
const OTHER_DIAGRAMS: &[&str] = &["choreography", "globalConversation"];
/// Parts of a conversation diagram, kept out like `OTHER_DIAGRAMS`.
const CONVERSATIONS: &[&str] =
    &["conversation", "subConversation", "callConversation", "conversationLink", "conversationAssociation", "choreographyRef"];
/// An activity's performers: written after its data associations.
const ROLES: &[&str] = &["potentialOwner", "performer", "humanPerformer", "resourceRole"];

/// Where a kept piece of XML goes.
enum Keep {
    Doc,
    Ext,
    Body,
    Roles,
}

#[derive(Default)]
struct Reading {
    d: Diagram,
    unsupported: BTreeSet<String>,
    process: Option<String>,                   // id of the open process
    process_of: HashMap<String, String>,       // node or lane id -> process id
    participants: Vec<(Pool, Option<String>)>, // pool and the process it shows
    subs: Vec<String>,                         // open subprocesses, innermost last
    lanes: Vec<String>,                        // open lanes, innermost last
    open: Vec<String>,                         // open flow nodes, innermost last
    slot: Option<Slot>,
    buf: String,
    assoc: Option<(usize, bool)>, // the data association being read: index in flows, input?
    lane_of: HashMap<String, String>,
    shape: Option<String>,
    bounds: HashMap<String, (f64, f64, f64, f64)>,
    collections: BTreeSet<String>,        // data objects with isCollection
    object_of: HashMap<String, String>,   // data object reference -> data object
    categories: HashMap<String, String>,  // category value id -> value
    group_value: HashMap<String, String>, // group -> category value id
    defaults: Vec<String>,                // flows named as some element's `default`
    collapsed: BTreeSet<String>,
    first_process_name: Option<String>,
    stack: Vec<Owner>,               // every open element
    process_raw: Vec<(String, Raw)>, // what each process keeps, by process id
    placeholders: BTreeSet<String>,
    /// Ids of the nodes, pools and lanes read so far.
    ids: BTreeSet<String>, // bpmn.io's stand-in data inputs, written anew
    objects: Vec<DataObject>, // every `dataObject` read
}

/// A `dataObject`: the variable a drawn data object reference shows.
struct DataObject {
    id: String,
    name: String,
    attrs: String,
    /// Its documentation, extensions and the like, as read.
    inner: String,
    parent: Option<String>,
    process: Option<String>,
}

pub fn parse(xml: &str) -> Result<Diagram> {
    match parse_partial(xml) {
        (d, None) => Ok(d),
        (_, Some((at, e))) => Err(anyhow::anyhow!("invalid BPMN XML at byte {at}: {e}")),
    }
}

/// Reads up to the first XML error: what came before it, and where and what the error is.
pub fn parse_partial(xml: &str) -> (Diagram, Option<(usize, String)>) {
    let mut r = Reader::from_str(xml);
    let mut st = Reading::default();
    loop {
        let before = usize::try_from(r.buffer_position()).unwrap_or(0);
        let ev = match r.read_event() {
            Ok(ev) => ev,
            Err(e) => {
                let at = usize::try_from(r.error_position()).unwrap_or(0);
                // Close what was open so the elements read so far are whole.
                st.open.clear();
                st.slot = None;
                return (st.finish(), Some((at, e.to_string())));
            }
        };
        match ev {
            Event::Start(e) => {
                if let Some((owner, keep)) = st.open(&e, false) {
                    // Kept whole, as written: skip to its end.
                    if let Err(err) = r.read_to_end(e.name()) {
                        let at = usize::try_from(r.error_position()).unwrap_or(0);
                        st.slot = None;
                        return (st.finish(), Some((at, err.to_string())));
                    }
                    let end = usize::try_from(r.buffer_position()).unwrap_or(xml.len()).min(xml.len());
                    st.keep(&owner, keep, &xml[before..end]);
                }
            }
            Event::Empty(e) => {
                if let Some((owner, keep)) = st.open(&e, true) {
                    let end = usize::try_from(r.buffer_position()).unwrap_or(xml.len()).min(xml.len());
                    st.keep(&owner, keep, &xml[before..end]);
                }
            }
            Event::Text(t) if st.slot.is_some() => st.buf += &t.xml_content(quick_xml::XmlVersion::Implicit1_0).unwrap_or_default(),
            Event::CData(t) if st.slot.is_some() => st.buf += &String::from_utf8_lossy(&t.into_inner()),
            Event::GeneralRef(r) if st.slot.is_some() => {
                let name = r.decode().unwrap_or_default();
                match r.resolve_char_ref() {
                    Ok(Some(c)) => st.buf.push(c),
                    _ => st.buf += quick_xml::escape::resolve_predefined_entity(&name).unwrap_or_default(),
                }
            }
            Event::End(e) => st.close(&local(e.local_name())),
            Event::Eof => break,
            _ => {}
        }
    }
    (st.finish(), None)
}

impl Reading {
    fn close(&mut self, tag: &str) {
        self.stack.pop();
        if let Some(slot) = self.slot.take() {
            let text = std::mem::take(&mut self.buf).trim().to_string();
            self.fill(slot, text);
        }
        match tag {
            "process" => self.process = None,
            "subProcess" | "transaction" | "adHocSubProcess" => {
                self.subs.pop();
                self.open.pop();
            }
            "lane" => {
                self.lanes.pop();
            }
            "dataInputAssociation" | "dataOutputAssociation" => self.assoc = None,
            "BPMNShape" => self.shape = None,
            t if Kind::from_tag(t).is_some() => {
                self.open.pop();
            }
            _ => {}
        }
    }

    /// Stores the text of a closed element where it belongs.
    fn fill(&mut self, slot: Slot, text: String) {
        let last = self.d.nodes.last_mut();
        match slot {
            Slot::LaneRef => {
                // Parent lanes list their sublanes' nodes too; the innermost lane comes last and wins.
                if let Some(l) = self.lanes.last() {
                    self.lane_of.insert(text, l.clone());
                }
            }
            Slot::Time(k) => {
                if let Some(n) = last {
                    (n.expr, n.time) = (text, Some(k));
                }
            }
            Slot::EventCondition => {
                if let Some(n) = last {
                    n.expr = text;
                }
            }
            Slot::AnnotationText => {
                if let Some(n) = last.filter(|n| n.kind == Kind::TextAnnotation) {
                    n.name = text;
                }
            }
            Slot::N8n => {
                let open = self.open.last().cloned();
                if let Some(n) = self.d.nodes.iter_mut().rev().find(|n| Some(&n.id) == open.as_ref()) {
                    n.n8n = text;
                }
            }
            Slot::Loop | Slot::Completion => {
                // Inside the activity still open (a subprocess's children come after).
                let open = self.open.last().cloned();
                if let Some(n) = self.d.nodes.iter_mut().rev().find(|n| Some(&n.id) == open.as_ref()) {
                    if matches!(slot, Slot::Loop) { n.loop_expr = text } else { n.completion = text }
                }
            }
            Slot::FlowCondition => {
                if let Some(f) = self.d.flows.last_mut() {
                    f.condition = text;
                }
            }
            Slot::AssocSource | Slot::AssocTarget => {
                let input = matches!(slot, Slot::AssocSource);
                if let Some((i, is_input)) = self.assoc {
                    let f = &mut self.d.flows[i];
                    if is_input == input {
                        if input { f.source = text } else { f.target = text }
                    } else if !self.placeholders.contains(&text) {
                        // The activity's own input or output this association feeds or reads.
                        f.raw.defs.insert("ref".into(), text);
                    }
                }
            }
        }
    }

    /// The innermost open element that keeps what it holds, and whether we are inside its
    /// `extensionElements`.
    fn owner(&self) -> (Option<Owner>, bool) {
        let ext = self.stack.last() == Some(&Owner::Ext);
        let o = self.stack.iter().rev().find(|o| **o != Owner::Ext).cloned();
        (o, ext)
    }

    fn raw_of(&mut self, owner: &Owner) -> Option<&mut Raw> {
        match owner {
            Owner::Root => Some(&mut self.d.raw),
            Owner::Process(id) => {
                if !self.process_raw.iter().any(|(p, _)| p == id) {
                    self.process_raw.push((id.clone(), Raw::default()));
                }
                self.process_raw.iter_mut().find(|(p, _)| p == id).map(|(_, r)| r)
            }
            Owner::Node(i) => self.d.nodes.get_mut(*i).map(|n| &mut n.raw),
            Owner::Flow(i) => self.d.flows.get_mut(*i).map(|f| &mut f.raw),
            Owner::Lane(i) => self.d.lanes.get_mut(*i).map(|l| &mut l.raw),
            _ => None,
        }
    }

    fn keep(&mut self, owner: &Owner, keep: Keep, xml: &str) {
        // Elements written whole by this model keep what they hold, as read, in one place.
        let whole = match owner {
            Owner::Def(i, tag) => self.d.nodes.get_mut(*i).map(|n| n.raw.defs.entry(format!("{tag}>")).or_default()),
            Owner::Object(i) => self.objects.get_mut(*i).map(|o| &mut o.inner),
            Owner::Participant(i) => self.participants.get_mut(*i).map(|p| p.0.raw.defs.entry("participant>".into()).or_default()),
            // Documentation and extensions open a collaboration; the rest goes after its flows.
            Owner::Collaboration => {
                let key = if matches!(keep, Keep::Doc | Keep::Ext) { "collaboration<" } else { "collaboration>" };
                Some(self.d.raw.defs.entry(key.into()).or_default())
            }
            _ => None,
        };
        if let Some(w) = whole {
            *w += xml.trim();
            return;
        }
        if let Some(r) = self.raw_of(owner) {
            let field = match keep {
                Keep::Doc => &mut r.doc,
                Keep::Ext => &mut r.ext,
                Keep::Body => &mut r.body,
                Keep::Roles => &mut r.roles,
            };
            *field += xml.trim();
        }
    }

    /// Whether an element this model does not read is kept (and where), dropped, or reported.
    fn unread(&mut self, tag: &str) -> Option<(Owner, Keep)> {
        let (owner, ext) = self.owner();
        if let Some(o @ (Owner::Def(..) | Owner::Object(_) | Owner::Participant(_) | Owner::Collaboration)) = &owner
            && !ext
            && !CONVERSATIONS.contains(&tag)
        {
            let keep = if matches!(tag, "documentation" | "extensionElements") { Keep::Doc } else { Keep::Body };
            return Some((o.clone(), keep));
        }
        let keeps = matches!(owner, Some(Owner::Root | Owner::Process(_) | Owner::Node(_) | Owner::Flow(_) | Owner::Lane(_)));
        if ext && keeps {
            return owner.map(|o| (o, Keep::Ext));
        }
        if self.stack.contains(&Owner::Drawing) || owner == Some(Owner::ProcessIo) {
            return None;
        }
        if keeps && !OTHER_DIAGRAMS.contains(&tag) {
            let keep = if ROLES.contains(&tag) { Keep::Roles } else { Keep::Body };
            return owner.map(|o| (o, keep));
        }
        self.unsupported.insert(tag.to_string());
        None
    }

    /// A flow node or artifact from its element's attributes; references to other elements
    /// are noted to resolve at the end.
    fn node(&mut self, e: &BytesStart, id: &str, kind: Kind) -> Node {
        let kind = if attr(e, "triggeredByEvent").as_deref() == Some("true") { Kind::EventSubProcess } else { kind };
        let mut n = Node::new(id, kind, attr(e, "name").unwrap_or_default());
        n.parent = self.subs.last().cloned();
        n.attached = attr(e, "attachedToRef");
        n.interrupting = attr(e, "cancelActivity").or_else(|| attr(e, "isInterrupting")).as_deref() != Some("false");
        n.compensation = attr(e, "isForCompensation").as_deref() == Some("true");
        n.instantiate = attr(e, "instantiate").as_deref() == Some("true");
        n.parallel = n.instantiate && attr(e, "eventGatewayType").as_deref() == Some("Parallel");
        if attr(e, "parallelMultiple").as_deref() == Some("true") {
            n.event = Some(Trigger::ParallelMultiple);
        }
        if let Some(o) = attr(e, "dataObjectRef") {
            self.object_of.insert(id.into(), o);
        }
        if let Some(v) = attr(e, "categoryValueRef") {
            self.group_value.insert(id.into(), v);
        }
        self.defaults.extend(attr(e, "default"));
        n.raw.attrs = other_attrs(e, NODE_ATTRS);
        n
    }

    /// Details of the node just opened: its loop characteristics, or a data reference's state.
    fn detail(&mut self, e: &BytesStart, tag: &str) {
        let Some(n) = self.d.nodes.last_mut() else { return };
        if tag == "dataState" {
            if matches!(n.kind, Kind::DataObject | Kind::DataStore) {
                n.state = attr(e, "name").unwrap_or_default();
            }
            return;
        }
        n.repeat = Some(match (tag, attr(e, "isSequential").as_deref() == Some("true")) {
            ("standardLoopCharacteristics", _) => Repeat::Loop,
            (_, true) => Repeat::Sequential,
            _ => Repeat::Parallel,
        });
    }

    /// A repeated id (a broken file) gets a suffix: everything else takes ids as unique, and
    /// subprocesses or lanes with the same id would hold each other.
    fn unique(&mut self, id: String) -> String {
        let (mut out, mut k) = (id.clone(), 1);
        while !self.ids.insert(out.clone()) {
            k += 1;
            out = format!("{id}_{k}");
        }
        out
    }

    /// Reads an element that opens. Returns where to keep it whole when this model does not
    /// read it; the caller then skips to its end.
    fn open(&mut self, e: &BytesStart, empty: bool) -> Option<(Owner, Keep)> {
        let tag = local(e.local_name());
        let (owner, in_ext) = self.owner();
        if let Some(done) = self.open_around(e, &tag, owner.as_ref(), in_ext, empty) {
            return done;
        }
        if !empty {
            self.slot = slot_of(&tag, !self.lanes.is_empty());
            self.buf.clear();
        }
        match self.element(e, &tag, owner.as_ref(), empty) {
            Ok(push) if !empty => self.stack.push(push),
            Ok(_) => {}
            Err(kept) => {
                self.slot = None;
                return Some(kept);
            }
        }
        None
    }

    /// What surrounds the model: documentation, extensions, and a process's own inputs and
    /// outputs. `None` when the element is for `element`.
    fn open_around(
        &mut self,
        e: &BytesStart,
        tag: &str,
        owner: Option<&Owner>,
        in_ext: bool,
        empty: bool,
    ) -> Option<Option<(Owner, Keep)>> {
        let keeps = matches!(owner, Some(Owner::Root | Owner::Process(_) | Owner::Node(_) | Owner::Flow(_) | Owner::Lane(_)));
        let whole = matches!(owner, Some(Owner::Def(..) | Owner::Object(_) | Owner::Participant(_) | Owner::Collaboration));
        let push = |st: &mut Self, o: Owner| {
            if !empty {
                st.stack.push(o);
            }
        };
        if whole && matches!(tag, "documentation" | "extensionElements") {
            return Some(self.unread(tag));
        }
        if in_ext && tag != "n8n" {
            let k = self.unread(tag);
            if k.is_none() {
                push(self, Owner::Other);
            }
            return Some(k);
        }
        match (tag, owner) {
            ("documentation", Some(o)) if keeps => Some(Some((o.clone(), Keep::Doc))),
            ("extensionElements", _) if keeps => {
                push(self, Owner::Ext);
                Some(None)
            }
            ("ioSpecification", Some(Owner::Process(_))) => {
                push(self, Owner::ProcessIo);
                Some(None)
            }
            ("dataInput" | "dataOutput", Some(Owner::ProcessIo)) => {
                let id = attr(e, "id").unwrap_or_default();
                let mut n = Node::new(&id, Kind::DataObject, attr(e, "name").unwrap_or_default());
                n.io = Some(if tag == "dataInput" { Io::Input } else { Io::Output });
                n.collection = attr(e, "isCollection").as_deref() == Some("true");
                n.raw.attrs = other_attrs(e, &["id", "name", "isCollection"]);
                if let Some(p) = &self.process {
                    self.process_of.insert(id, p.clone());
                }
                self.d.nodes.push(n);
                push(self, Owner::Node(self.d.nodes.len() - 1));
                Some(None)
            }
            // Its input and output sets are written anew from the inputs and outputs.
            (_, Some(Owner::ProcessIo)) => {
                push(self, Owner::Drawing);
                Some(None)
            }
            _ => None,
        }
    }

    /// A pool, process, lane or the file itself.
    fn container(&mut self, e: &BytesStart, tag: &str, id: &str, empty: bool) -> Option<Owner> {
        Some(match tag {
            "definitions" => {
                self.d.name = attr(e, "name").unwrap_or_default();
                let mut known = vec!["id", "name", "exporter", "exporterVersion"];
                known.extend(OUR_PREFIXES);
                // What bpmn-craft itself writes is not kept: it is written anyway.
                self.d.raw.attrs = other_attrs(e, &known).replace(" targetNamespace=\"https://github.com/bpmn-craft\"", "");
                Owner::Root
            }
            "process" => {
                self.first_process_name.get_or_insert(attr(e, "name").unwrap_or_default());
                let mut raw = Raw { attrs: other_attrs(e, &["id", "name"]).replace(" isExecutable=\"false\"", ""), ..Default::default() };
                raw.defs.insert("process".into(), id.into());
                self.process_raw.push((id.into(), raw));
                if !empty {
                    self.process = Some(id.into());
                }
                Owner::Process(id.into())
            }
            "participant" => {
                let id = self.unique(id.into());
                let mut pool = Pool { id, name: attr(e, "name").unwrap_or_default(), ..Default::default() };
                let a = other_attrs(e, &["id", "name", "processRef"]);
                if !a.is_empty() {
                    pool.raw.defs.insert("participant".into(), a);
                }
                self.participants.push((pool, attr(e, "processRef")));
                Owner::Participant(self.participants.len() - 1)
            }
            "collaboration" => {
                let a = other_attrs(e, &["id"]);
                if !a.is_empty() {
                    self.d.raw.defs.insert("collaboration".into(), a);
                }
                Owner::Collaboration
            }
            "lane" => {
                let id = &self.unique(id.into());
                if let Some(p) = &self.process {
                    self.process_of.insert(id.into(), p.clone());
                }
                let parent = self.lanes.last().cloned();
                self.d.lanes.push(Lane {
                    id: id.into(),
                    name: attr(e, "name").unwrap_or_default(),
                    pool: String::new(),
                    parent,
                    raw: Raw { attrs: other_attrs(e, &["id", "name"]), ..Default::default() },
                    ..Default::default()
                });
                if !empty {
                    self.lanes.push(id.into());
                }
                Owner::Lane(self.d.lanes.len() - 1)
            }
            _ => return None,
        })
    }

    /// A sequence or message flow, an association, or a data association.
    fn flow(&mut self, e: &BytesStart, tag: &str, id: &str, empty: bool) -> Option<Owner> {
        let id = id.to_string();
        match tag {
            "sequenceFlow" | "messageFlow" | "association" => {
                let known = ["id", "name", "sourceRef", "targetRef", "associationDirection"];
                self.d.flows.push(Flow {
                    id,
                    source: attr(e, "sourceRef").unwrap_or_default(),
                    target: attr(e, "targetRef").unwrap_or_default(),
                    name: attr(e, "name").unwrap_or_default(),
                    message: tag == "messageFlow",
                    association: tag == "association",
                    direction: attr(e, "associationDirection").and_then(|v| Direction::from_tag(&v)),
                    raw: Raw { attrs: other_attrs(e, &known), ..Default::default() },
                    ..Default::default()
                });
            }
            "dataInputAssociation" | "dataOutputAssociation" => {
                // The activity is one end; the other comes in a sourceRef (input) or targetRef (output).
                let input = tag == "dataInputAssociation";
                let here = self.open.last().cloned().unwrap_or_default();
                let (source, target) = if input { (String::new(), here) } else { (here, String::new()) };
                let raw = Raw { attrs: other_attrs(e, &["id"]), ..Default::default() };
                self.d.flows.push(Flow { id, source, target, association: true, raw, ..Default::default() });
                self.assoc = (!empty).then_some((self.d.flows.len() - 1, input));
            }
            _ => return None,
        }
        Some(Owner::Flow(self.d.flows.len() - 1))
    }

    /// An event's `*EventDefinition`. One outside an event (at the root, a definition events
    /// point to) is kept as read.
    fn event_definition(&mut self, e: &BytesStart, tag: &str, owner: Option<&Owner>) -> Result<Owner, (Owner, Keep)> {
        let trigger = tag.strip_suffix("EventDefinition").and_then(Trigger::from_tag).filter(|t| !t.is_multiple());
        let inside = matches!(owner, Some(Owner::Node(i)) if i + 1 == self.d.nodes.len());
        if !inside {
            return self.unread(tag).ok_or(Owner::Other).map_or(Ok(Owner::Other), Err);
        }
        match (trigger, self.d.nodes.last_mut().filter(|n| n.kind.is_event())) {
            (Some(tr), Some(n)) => {
                add_definition(n, tr);
                // A message, signal, error or escalation it names, and the like. A link's name is the event's.
                let a = other_attrs(e, if tag == "linkEventDefinition" { &["id", "name"] } else { &["id"] });
                if !a.is_empty() {
                    n.raw.defs.insert(tag.to_string(), a);
                }
                Ok(Owner::Def(self.d.nodes.len() - 1, tag.to_string()))
            }
            _ => {
                self.unsupported.insert(tag.to_string());
                Ok(Owner::Other)
            }
        }
    }

    /// Any other element: what it is while open, or where it is kept whole.
    fn element(&mut self, e: &BytesStart, tag: &str, owner: Option<&Owner>, empty: bool) -> Result<Owner, (Owner, Keep)> {
        let id = attr(e, "id").unwrap_or_default();
        if let Some(o) = self.container(e, tag, &id, empty).or_else(|| self.flow(e, tag, &id, empty)) {
            return Ok(o);
        }
        match tag {
            // bpmn.io's stand-in target of a data input, written anew; any other property is kept.
            "property" if attr(e, "name").as_deref() == Some("__targetRef_placeholder") => {
                self.placeholders.insert(id);
            }
            "BPMNDiagram" => return Ok(Owner::Drawing),
            "dataObject" => {
                if attr(e, "isCollection").as_deref() == Some("true") {
                    self.collections.insert(id.clone());
                }
                self.objects.push(DataObject {
                    id,
                    name: attr(e, "name").unwrap_or_default(),
                    attrs: other_attrs(e, &["id", "isCollection"]),
                    inner: String::new(),
                    parent: self.subs.last().cloned(),
                    process: self.process.clone(),
                });
                return Ok(Owner::Object(self.objects.len() - 1));
            }
            "categoryValue" => {
                self.categories.insert(id, attr(e, "value").unwrap_or_default());
            }
            "standardLoopCharacteristics" | "multiInstanceLoopCharacteristics" | "dataState" => self.detail(e, tag),
            "BPMNShape" => {
                self.shape = attr(e, "bpmnElement");
                if attr(e, "isExpanded").as_deref() == Some("false")
                    && let Some(s) = &self.shape
                {
                    self.collapsed.insert(s.clone());
                }
            }
            "Bounds" => {
                if let Some(id) = self.shape.take() {
                    let num = |k| attr(e, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                    self.bounds.entry(id).or_insert((num("x"), num("y"), num("width"), num("height")));
                }
            }
            t if t.ends_with("EventDefinition") => return self.event_definition(e, t, owner),
            t => match Kind::from_tag(t).or((t == "subProcess").then_some(Kind::SubProcess)) {
                Some(kind) => {
                    let id = self.unique(id);
                    let n = self.node(e, &id, kind);
                    if let Some(p) = &self.process {
                        self.process_of.insert(id.clone(), p.clone());
                    }
                    let sub = n.kind.is_subprocess();
                    self.d.nodes.push(n);
                    if !empty {
                        self.open.push(id.clone());
                        if sub {
                            self.subs.push(id);
                        }
                    }
                    return Ok(Owner::Node(self.d.nodes.len() - 1));
                }
                None if !IGNORED.contains(&t) => {
                    if let Some(k) = self.unread(t) {
                        return Err(k);
                    }
                }
                None => {}
            },
        }
        Ok(Owner::Other)
    }

    /// Pool and lane sizes as drawn: kept as the least they may be, content still grows them.
    fn sizes(&self, d: &mut Diagram) {
        for p in &mut d.pools {
            if let Some(&(_, _, w, h)) = self.bounds.get(&p.id) {
                p.w = Some(w);
                p.h = (!d.lanes.iter().any(|l| l.pool == p.id)).then_some(h);
            }
        }
        let parents: BTreeSet<String> = d.lanes.iter().filter_map(|l| l.parent.clone()).collect();
        for l in d.lanes.iter_mut().filter(|l| !parents.contains(&l.id)) {
            l.h = self.bounds.get(&l.id).map(|b| b.3);
        }
    }

    /// Some tools say a node's lane only by drawing it inside: a top-level node no lane lists
    /// goes in the innermost lane of its pool that holds its centre.
    fn lanes_by_position(&self, d: &mut Diagram) {
        type Bounds = (f64, f64, f64, f64);
        let leaves: Vec<(String, String, Bounds)> = d
            .lanes
            .iter()
            .filter(|l| !d.lanes.iter().any(|c| c.parent.as_deref() == Some(&l.id)))
            .filter_map(|l| self.bounds.get(&l.id).map(|b| (l.id.clone(), l.pool.clone(), *b)))
            .collect();
        for n in d.nodes.iter_mut().filter(|n| n.parent.is_none() && n.lane.is_none() && !n.kind.is_artifact()) {
            let Some(&(x, y, w, h)) = self.bounds.get(&n.id) else {
                // Not drawn: the first lane of its pool, where a save would draw it.
                if let Some((lane, _, _)) = leaves.iter().find(|(_, pool, _)| n.pool.as_ref() == Some(pool)) {
                    n.lane = Some(lane.clone());
                }
                continue;
            };
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            let inside = |b: &Bounds| cx >= b.0 && cx <= b.0 + b.2 && cy >= b.1 && cy <= b.1 + b.3;
            // Inside a lane; or, in a pool with lanes, the nearest (a node drawn on the pool's edge).
            let away = |b: &Bounds| (cx - cx.clamp(b.0, b.0 + b.2)).abs() + (cy - cy.clamp(b.1, b.1 + b.3)).abs();
            let pick = leaves.iter().find(|(_, pool, b)| inside(b) && n.pool.as_ref().is_none_or(|p| p == pool)).or_else(|| {
                let own = n.pool.as_ref()?;
                leaves.iter().filter(|(_, pool, _)| pool == own).min_by(|a, b| away(&a.2).total_cmp(&away(&b.2)))
            });
            if let Some((lane, pool, _)) = pick {
                (n.lane, n.pool) = (Some(lane.clone()), Some(pool.clone()));
            }
        }
    }

    /// Each data object keeps its id and attributes on the first reference that shows it; one no
    /// reference shows but something links to is drawn with a reference of its own.
    fn keep_data_objects(&self, d: &mut Diagram, pool_of: &HashMap<String, String>) {
        for o in &self.objects {
            let shown = self.object_of.iter().filter(|(_, obj)| **obj == o.id).map(|(r, _)| r).min();
            let id = match shown {
                Some(r) => r.clone(),
                None if d.flows.iter().any(|f| f.source == o.id || f.target == o.id) => {
                    let r = format!("{}_ref", o.id);
                    let mut n = Node::new(&r, Kind::DataObject, &o.name);
                    n.parent = o.parent.clone();
                    if n.parent.is_none() {
                        n.pool = o.process.as_ref().and_then(|p| pool_of.get(p)).cloned();
                    }
                    n.collection = self.collections.contains(&o.id);
                    d.nodes.push(n);
                    for end in d.flows.iter_mut().flat_map(|f| [&mut f.source, &mut f.target]).filter(|end| **end == o.id) {
                        end.clone_from(&r);
                    }
                    r
                }
                None => continue,
            };
            if let Some(n) = d.nodes.iter_mut().find(|n| n.id == id) {
                if o.id != format!("{id}_object") {
                    n.raw.defs.insert("object".into(), o.id.clone()); // the id bpmn-craft gives need not be kept
                }
                if !o.attrs.is_empty() {
                    n.raw.defs.insert("dataObject".into(), o.attrs.clone());
                }
                if !o.inner.is_empty() {
                    n.raw.defs.insert("dataObject>".into(), o.inner.clone());
                }
            }
        }
    }

    /// Many tools link a task to the data object itself, which is not drawn: use its reference.
    fn link_data_references(&self, d: &mut Diagram) {
        let mut shown: BTreeMap<&String, &String> = BTreeMap::new();
        for (r, o) in &self.object_of {
            if shown.get(o).is_none_or(|first| r < *first) {
                shown.insert(o, r);
            }
        }
        for f in &mut d.flows {
            for end in [&mut f.source, &mut f.target] {
                if d.nodes.iter().all(|n| n.id != *end)
                    && let Some(r) = shown.get(end)
                {
                    *end = (*r).clone();
                }
            }
        }
    }

    /// Pools from participants; lanes without a collaboration still need a pool to live in.
    /// Returns process id -> pool id.
    fn pools(&mut self, d: &mut Diagram) -> HashMap<String, String> {
        let mut pool_of: HashMap<String, String> = HashMap::new();
        for (p, proc_ref) in std::mem::take(&mut self.participants) {
            if let Some(pr) = proc_ref {
                pool_of.insert(pr, p.id.clone());
            }
            d.pools.push(p);
        }
        for l in &mut d.lanes {
            let proc = self.process_of.get(&l.id).cloned().unwrap_or_default();
            l.pool = match pool_of.get(&proc) {
                Some(p) => p.clone(),
                None => {
                    // Not the process's own id: the process keeps that one when written.
                    let pid = if proc.is_empty() { "Participant_1".to_string() } else { format!("Participant_{proc}") };
                    if !d.pools.iter().any(|p| p.id == pid) {
                        d.pools.push(Pool { id: pid.clone(), name: d.name.clone(), ..Default::default() });
                    }
                    pool_of.insert(proc, pid.clone());
                    pid
                }
            };
        }
        pool_of
    }

    /// Each top-level node's lane and pool, and where it was drawn.
    fn place(&mut self, d: &mut Diagram, pool_of: &HashMap<String, String>, lane_pool: &HashMap<String, String>) {
        let collapsed_parents: Vec<String> =
            self.collapsed.iter().filter(|id| d.nodes.iter().any(|n| n.parent.as_deref() == Some(id))).cloned().collect();
        for n in &mut d.nodes {
            if n.parent.is_none() {
                n.lane = self.lane_of.remove(&n.id);
                n.pool = n
                    .lane
                    .as_ref()
                    .and_then(|l| lane_pool.get(l))
                    .or_else(|| self.process_of.get(&n.id).and_then(|p| pool_of.get(p)))
                    .cloned();
            }
            // Children of a collapsed subprocess were drawn on their own page: lay them out anew.
            let on_own_page = n.parent.as_ref().is_some_and(|p| collapsed_parents.contains(p));
            if let (Some(&(x, y, w, h)), false) = (self.bounds.get(&n.id), on_own_page) {
                (n.x, n.y) = (Some(x), Some(y));
                if n.kind == Kind::Group {
                    (n.w, n.h) = (Some(w), Some(h));
                }
            }
            n.collection = self.object_of.get(&n.id).is_some_and(|o| self.collections.contains(o));
            if let Some(v) = self.group_value.get(&n.id) {
                n.name = self.categories.get(v).cloned().unwrap_or_default();
            }
            if n.event == Some(Trigger::ParallelMultiple) && n.parts.is_empty() {
                n.event = None; // `parallelMultiple` without definitions: nothing to keep
            }
        }
    }

    fn finish(mut self) -> Diagram {
        let mut d = std::mem::take(&mut self.d);
        if d.name.is_empty() {
            d.name = self.first_process_name.take().unwrap_or_default();
        }
        let pool_of = self.pools(&mut d);
        let lane_pool: HashMap<String, String> = d.lanes.iter().map(|l| (l.id.clone(), l.pool.clone())).collect();
        self.place(&mut d, &pool_of, &lane_pool);
        for f in &mut d.flows {
            f.default = self.defaults.contains(&f.id);
        }
        // A boundary event lives where its activity does.
        let homes: Vec<(String, Option<String>, Option<String>)> = d
            .nodes
            .iter()
            .filter_map(|n| n.attached.as_deref().and_then(|h| d.node(h)).map(|h| (n.id.clone(), h.pool.clone(), h.lane.clone())))
            .collect();
        for (id, pool, lane) in homes {
            if let Some(n) = d.nodes.iter_mut().find(|n| n.id == id && n.parent.is_none()) {
                (n.pool, n.lane) = (pool, lane);
            }
        }
        self.sizes(&mut d);
        self.lanes_by_position(&mut d);
        self.link_data_references(&mut d);
        self.keep_data_objects(&mut d, &pool_of);
        // What each process keeps goes to the pool that shows it, or to the diagram without pools.
        for (proc, mut raw) in std::mem::take(&mut self.process_raw) {
            let pool = pool_of.get(&proc).cloned().or_else(|| d.pools.first().map(|p| p.id.clone()));
            // An id bpmn-craft would give it anyway need not be kept.
            let ours = pool.as_ref().map(|p| format!("Process_{p}")).unwrap_or_else(|| "Process_1".into());
            if raw.defs.get("process") == Some(&ours) || raw.defs.get("process") == pool.as_ref() {
                raw.defs.remove("process");
            }
            let into = match pool.and_then(|p| d.pools.iter_mut().find(|x| x.id == p)) {
                Some(p) => &mut p.raw,
                None => &mut d.process,
            };
            // Joined with what the pool's participant keeps, or with a first process without a pool of its own.
            if into.attrs.is_empty() {
                into.attrs = raw.attrs;
            }
            for (a, b) in [(&mut into.doc, raw.doc), (&mut into.ext, raw.ext), (&mut into.body, raw.body)] {
                *a += &b;
            }
            for (k, v) in raw.defs {
                into.defs.entry(k).or_insert(v);
            }
        }
        // Lanes list only flow nodes: an artifact goes in the lane of what it is linked to.
        let linked: Vec<(String, String)> = d
            .flows
            .iter()
            .filter(|f| f.association)
            .flat_map(|f| [(f.source.clone(), f.target.clone()), (f.target.clone(), f.source.clone())])
            .collect();
        for i in 0..d.nodes.len() {
            if d.nodes[i].kind.is_artifact() && d.nodes[i].lane.is_none() && d.nodes[i].parent.is_none() {
                let home =
                    linked.iter().filter(|(a, _)| *a == d.nodes[i].id).find_map(|(_, b)| d.node(b)).filter(|n| !n.kind.is_artifact());
                if let Some((pool, lane)) = home.map(|h| (d.pool_of(h).map(String::from), d.lane_of(h).map(String::from))) {
                    (d.nodes[i].pool, d.nodes[i].lane) = (pool, lane);
                }
            }
        }
        if d.pools.is_empty() {
            // Without pools no collaboration is written, so nothing of it can be kept.
            d.raw.defs.retain(|k, _| !k.starts_with("collaboration"));
        }
        d.unsupported = self.unsupported.into_iter().collect();
        d
    }
}

/// One more `*EventDefinition` on an event: the first is its trigger, a second makes it multiple.
fn add_definition(n: &mut Node, t: Trigger) {
    match n.event {
        None => n.event = Some(t),
        Some(m) if m.is_multiple() => n.parts.push(t),
        Some(first) => {
            n.parts = vec![first, t];
            n.event = Some(Trigger::Multiple);
        }
    }
}

fn esc(s: &str) -> String {
    // XML turns raw line breaks and tabs inside attributes into spaces when read: keep them as references.
    quick_xml::escape::escape(s).replace('\r', "&#13;").replace('\n', "&#10;").replace('\t', "&#9;")
}

pub fn write(d: &Diagram) -> String {
    let mut x = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" xmlns:di="http://www.omg.org/spec/DD/20100524/DI" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:craft="https://github.com/manfredengler/bpmn-craft" id="Definitions_1" name="{}"{}{} exporter="bpmn-craft" exporterVersion="{}">
"#,
        esc(&d.name),
        if d.raw.attrs.contains(" targetNamespace=") { "" } else { " targetNamespace=\"https://github.com/bpmn-craft\"" },
        d.raw.attrs,
        env!("CARGO_PKG_VERSION")
    );
    // The file's own definitions (messages, signals, item definitions…), imports first as read.
    for part in [&d.raw.doc, &d.raw.body] {
        if !part.is_empty() {
            x += &format!("  {part}\n");
        }
    }
    if !d.raw.ext.is_empty() {
        x += &format!("  <bpmn:extensionElements>{}</bpmn:extensionElements>\n", d.raw.ext);
    }
    // Groups name a category value, a root element of its own.
    for g in d.nodes.iter().filter(|n| n.kind == Kind::Group) {
        let id = esc(&g.id);
        x += &format!(
            "  <bpmn:category id=\"{id}_category\"><bpmn:categoryValue id=\"{id}_value\" value=\"{}\" /></bpmn:category>\n",
            esc(&g.name)
        );
    }
    // A pool's process keeps the id it was read with, unless that is the pool's own.
    let proc_id = |pool: &str| {
        d.pool(pool).and_then(|p| p.raw.defs.get("process")).filter(|id| *id != pool).cloned().unwrap_or_else(|| format!("Process_{pool}"))
    };
    // Nodes outside every pool go in the first pool's process, so the file stays valid.
    let first_pool = d.pools.first().map(|p| p.id.clone());
    let pool_key = |n: &Node| d.pool_of(n).map(String::from).or_else(|| first_pool.clone());
    let plane = if d.pools.is_empty() {
        let id = d.process.defs.get("process").cloned().unwrap_or_else(|| "Process_1".into());
        process_head(d, &id, &d.name, &d.process, None, &mut x);
        scope(d, None, &|_| true, 2, &mut x);
        x += "  </bpmn:process>\n";
        d.process.defs.get("process").map(String::as_str).unwrap_or("Process_1")
    } else {
        let kept = |k: &str| d.raw.defs.get(k).map(String::as_str).unwrap_or("");
        x += &format!("  <bpmn:collaboration id=\"Collaboration_1\"{}>\n", kept("collaboration"));
        if !kept("collaboration<").is_empty() {
            x += &format!("    {}\n", kept("collaboration<"));
        }
        for p in &d.pools {
            let part = |k: &str| p.raw.defs.get(k).map(String::as_str).unwrap_or("");
            x += &format!(
                "    <bpmn:participant id=\"{}\" name=\"{}\" processRef=\"{}\"{}{}\n",
                esc(&p.id),
                esc(&p.name),
                esc(&proc_id(&p.id)),
                part("participant"),
                close_with(part("participant>"), "participant")
            );
        }
        for f in d.flows.iter().filter(|f| f.message) {
            x += &format!(
                "    <bpmn:messageFlow id=\"{}\" name=\"{}\" sourceRef=\"{}\" targetRef=\"{}\"{}{}\n",
                esc(&f.id),
                esc(&f.name),
                esc(&f.source),
                esc(&f.target),
                f.raw.attrs,
                close_with(&format!("{}{}", head(&f.raw, ""), f.raw.body), "messageFlow")
            );
        }
        if !kept("collaboration>").is_empty() {
            x += &format!("    {}\n", kept("collaboration>"));
        }
        x += "  </bpmn:collaboration>\n";
        for p in &d.pools {
            process_head(d, &proc_id(&p.id), &p.name, &p.raw, Some(&p.id), &mut x);
            if d.lanes.iter().any(|l| l.pool == p.id) {
                x += &format!("    <bpmn:laneSet id=\"LaneSet_{}\">\n", esc(&p.id));
                lanes(d, &p.id, None, 3, &mut x);
                x += "    </bpmn:laneSet>\n";
            }
            scope(d, None, &|n| pool_key(n).as_deref() == Some(p.id.as_str()), 2, &mut x);
            x += "  </bpmn:process>\n";
        }
        "Collaboration_1"
    };

    let boxes = d.containers();
    x += &format!("  <bpmndi:BPMNDiagram id=\"BPMNDiagram_1\">\n    <bpmndi:BPMNPlane id=\"BPMNPlane_1\" bpmnElement=\"{plane}\">\n");
    let shape = |id: &str, r: crate::geom::Rect, extra: &str| {
        format!(
            "      <bpmndi:BPMNShape id=\"{0}_di\" bpmnElement=\"{0}\"{extra}><dc:Bounds x=\"{1}\" y=\"{2}\" width=\"{3}\" height=\"{4}\" /></bpmndi:BPMNShape>\n",
            esc(id),
            r.x,
            r.y,
            r.w,
            r.h
        )
    };
    for (id, r) in boxes.pools.iter().chain(&boxes.lanes) {
        x += &shape(id, *r, " isHorizontal=\"true\"");
    }
    for n in &d.nodes {
        let extra = match (n.kind.is_subprocess(), d.is_expanded(&n.id)) {
            (true, true) => " isExpanded=\"true\"",
            (true, false) => " isExpanded=\"false\"",
            _ => "",
        };
        x += &shape(&n.id, d.rect(n), extra);
    }
    for f in &d.flows {
        let Some(pts) = d.route_with(f, &boxes) else { continue };
        x += &format!("      <bpmndi:BPMNEdge id=\"{0}_di\" bpmnElement=\"{0}\">", esc(&f.id));
        for (px, py) in pts {
            x += &format!("<di:waypoint x=\"{px}\" y=\"{py}\" />");
        }
        x += "</bpmndi:BPMNEdge>\n";
    }
    x += "    </bpmndi:BPMNPlane>\n  </bpmndi:BPMNDiagram>\n</bpmn:definitions>\n";
    x
}

/// Writes the lanes of `pool` nested in `parent`; each lists every node in it or its sublanes.
fn lanes(d: &Diagram, pool: &str, parent: Option<&str>, depth: usize, x: &mut String) {
    let ind = "  ".repeat(depth);
    for l in d.lanes.iter().filter(|l| l.pool == pool && l.parent.as_deref() == parent) {
        x.push_str(&format!(
            "{ind}<bpmn:lane id=\"{}\" name=\"{}\"{}>{}{}\n",
            esc(&l.id),
            esc(&l.name),
            l.raw.attrs,
            head(&l.raw, ""),
            l.raw.body
        ));
        let inside =
            |n: &&Node| n.parent.is_none() && !n.kind.is_artifact() && n.lane.as_deref().is_some_and(|nl| d.lane_within(nl, &l.id));
        for n in d.nodes.iter().filter(inside) {
            x.push_str(&format!("{ind}  <bpmn:flowNodeRef>{}</bpmn:flowNodeRef>\n", esc(&n.id)));
        }
        if d.sublanes(&l.id).next().is_some() && depth < 34 {
            x.push_str(&format!("{ind}  <bpmn:childLaneSet id=\"LaneSet_{}\">\n", esc(&l.id)));
            lanes(d, pool, Some(&l.id), depth + 2, x);
            x.push_str(&format!("{ind}  </bpmn:childLaneSet>\n"));
        }
        x.push_str(&format!("{ind}</bpmn:lane>\n"));
    }
}

/// A data association: an association between a data object or store and a flow node,
/// written inside that node. Returns the node, the data end, and whether data flows in.
fn data_link<'a>(d: &Diagram, f: &'a crate::Flow) -> Option<(&'a str, &'a str, bool)> {
    let is_data = |id: &str| d.node(id).is_some_and(|n| matches!(n.kind, Kind::DataObject | Kind::DataStore));
    let is_flow_node = |id: &str| d.node(id).is_some_and(|n| !n.kind.is_artifact());
    if !f.association {
        None
    } else if is_data(&f.source) && is_flow_node(&f.target) {
        Some((&f.target, &f.source, true))
    } else if is_flow_node(&f.source) && is_data(&f.target) {
        Some((&f.source, &f.target, false))
    } else {
        None
    }
}

/// The attributes past id and name: boundary host, interrupting, compensation, default flow,
/// event subprocess, parallel multiple.
fn attributes(d: &Diagram, n: &Node) -> String {
    let mut a = String::new();
    if n.kind == Kind::EventSubProcess {
        a += " triggeredByEvent=\"true\"";
    }
    if let Some(h) = &n.attached {
        a += &format!(" attachedToRef=\"{}\"", esc(h));
        if !n.interrupting {
            a += " cancelActivity=\"false\"";
        }
    } else if !n.interrupting && n.kind == Kind::StartEvent {
        a += " isInterrupting=\"false\"";
    }
    if n.event == Some(Trigger::ParallelMultiple) {
        a += " parallelMultiple=\"true\"";
    }
    if n.compensation {
        a += " isForCompensation=\"true\"";
    }
    if n.instantiate {
        a += " instantiate=\"true\"";
    }
    if n.parallel {
        a += " eventGatewayType=\"Parallel\"";
    }
    if let Some(f) = d.flows.iter().find(|f| f.default && f.source == n.id) {
        a += &format!(" default=\"{}\"", esc(&f.id));
    }
    a + &n.raw.attrs
}

/// The end of a data reference's start tag, with its `dataState` if it has one.
/// The end of an element that may hold bpmn-craft's n8n extension and a data state.
fn data_state(n: &Node, tag: &str) -> String {
    let state = if n.state.is_empty() {
        String::new()
    } else {
        format!("<bpmn:dataState id=\"{}_state\" name=\"{}\" />", esc(&n.id), esc(&n.state))
    };
    format!("{}{}", n.raw.attrs, close_with(&format!("{}{state}", head(&n.raw, &n.n8n)), tag))
}

/// What opens every element: its documentation, then its extensions (the vendor's as read,
/// and bpmn-craft's own: the n8n node it stands for).
fn head(raw: &Raw, n8n: &str) -> String {
    let mut x = raw.doc.clone();
    let ours = if n8n.is_empty() { String::new() } else { format!("<craft:n8n>{}</craft:n8n>", esc(n8n)) };
    if !ours.is_empty() || !raw.ext.is_empty() {
        x += &format!("<bpmn:extensionElements>{ours}{}</bpmn:extensionElements>", raw.ext);
    }
    x
}

/// The end of a start tag: self-closing when nothing goes inside.
fn close_with(inner: &str, tag: &str) -> String {
    if inner.is_empty() { " />".into() } else { format!(">{inner}</bpmn:{tag}>") }
}

/// A process's start tag and what it holds before its lanes and nodes: documentation,
/// extensions, its inputs and outputs, and what else it kept.
fn process_head(d: &Diagram, id: &str, name: &str, raw: &Raw, pool: Option<&str>, x: &mut String) {
    let exec = if raw.attrs.contains(" isExecutable=") { "" } else { " isExecutable=\"false\"" };
    x.push_str(&format!("  <bpmn:process id=\"{}\" name=\"{}\"{exec}{}>\n", esc(id), esc(name), raw.attrs));
    let h = head(raw, "");
    if !h.is_empty() {
        x.push_str(&format!("    {h}\n"));
    }
    let io: Vec<&Node> = d
        .nodes
        .iter()
        .filter(|n| n.io.is_some() && n.parent.is_none())
        .filter(|n| pool.is_none() || d.pool_of(n).or(d.pools.first().map(|p| p.id.as_str())) == pool)
        .collect();
    if !io.is_empty() {
        let pid = esc(id);
        let mut spec = format!("    <bpmn:ioSpecification id=\"{pid}_io\">");
        for n in &io {
            let tag = if n.io == Some(crate::Io::Input) { "dataInput" } else { "dataOutput" };
            let list = if n.collection { " isCollection=\"true\"" } else { "" };
            let state = if n.state.is_empty() { String::new() } else { format!("<bpmn:dataState name=\"{}\" />", esc(&n.state)) };
            spec += &format!(
                "<bpmn:{tag} id=\"{}\" name=\"{}\"{list}{}{}",
                esc(&n.id),
                esc(&n.name),
                n.raw.attrs,
                close_with(&format!("{}{state}", head(&n.raw, &n.n8n)), tag)
            );
        }
        for (set, refs, which) in [("inputSet", "dataInputRefs", crate::Io::Input), ("outputSet", "dataOutputRefs", crate::Io::Output)] {
            spec += &format!("<bpmn:{set} id=\"{pid}_{set}\">");
            for n in io.iter().filter(|n| n.io == Some(which)) {
                spec += &format!("<bpmn:{refs}>{}</bpmn:{refs}>", esc(&n.id));
            }
            spec += &format!("</bpmn:{set}>");
        }
        x.push_str(&format!("{spec}</bpmn:ioSpecification>\n"));
    }
    if !raw.body.is_empty() {
        x.push_str(&format!("    {}\n", raw.body));
    }
}

/// An activity's loop or multi-instance characteristics, with their expressions.
fn repeat(n: &Node, r: Repeat) -> String {
    let (tag, open) = match r {
        Repeat::Loop => ("standardLoopCharacteristics", String::new()),
        r => ("multiInstanceLoopCharacteristics", format!(" isSequential=\"{}\"", r == Repeat::Sequential)),
    };
    let mut body = String::new();
    if !n.loop_expr.is_empty() {
        body += &expression(if r == Repeat::Loop { "loopCondition" } else { "loopCardinality" }, &n.loop_expr);
    }
    if !n.completion.is_empty() && r != Repeat::Loop {
        body += &expression("completionCondition", &n.completion);
    }
    if body.is_empty() { format!("<bpmn:{tag}{open} />") } else { format!("<bpmn:{tag}{open}>{body}</bpmn:{tag}>") }
}

/// One `*EventDefinition`, with a timer's time, a condition or a link's name.
fn definition(n: &Node, t: Trigger) -> String {
    let tag = t.definition();
    let kept = n.raw.defs.get(&tag).map(String::as_str).unwrap_or("");
    let inner = n.raw.defs.get(&format!("{tag}>")).map(String::as_str).unwrap_or("");
    let body = match t {
        _ if !inner.is_empty() => {
            let ours = match t {
                Trigger::Timer if !n.expr.is_empty() => expression(n.time_kind().tag(), &n.expr),
                Trigger::Conditional if !n.expr.is_empty() => expression("condition", &n.expr),
                _ => String::new(),
            };
            let name = if t == Trigger::Link && !kept.contains(" name=") { format!(" name=\"{}\"", esc(&n.name)) } else { String::new() };
            return format!("<bpmn:{tag}{name}{kept}>{inner}{ours}</bpmn:{tag}>");
        }
        Trigger::Timer if !n.expr.is_empty() => expression(n.time_kind().tag(), &n.expr),
        Trigger::Conditional if !n.expr.is_empty() => expression("condition", &n.expr),
        Trigger::Link if !kept.contains(" name=") => return format!("<bpmn:{tag} name=\"{}\"{kept} />", esc(&n.name)),
        _ => return format!("<bpmn:{tag}{kept} />"),
    };
    format!("<bpmn:{tag}{kept}>{body}</bpmn:{tag}>")
}

fn expression(tag: &str, text: &str) -> String {
    format!("<bpmn:{tag} xsi:type=\"bpmn:tFormalExpression\">{}</bpmn:{tag}>", esc(text))
}

/// Writes the nodes directly inside `parent` (that pass `keep`) and the flows that start among
/// them; subprocesses recurse.
fn scope(d: &Diagram, parent: Option<&str>, keep: &dyn Fn(&Node) -> bool, depth: usize, x: &mut String) {
    let ind = "  ".repeat(depth);
    // A process's inputs and outputs go in its `ioSpecification` (`process_head`).
    let here: Vec<&Node> =
        d.nodes.iter().filter(|n| n.parent.as_deref() == parent && keep(n) && (n.io.is_none() || parent.is_some())).collect();
    for n in &here {
        let (id, name) = (esc(&n.id), esc(&n.name));
        match n.kind {
            Kind::DataObject => {
                // The data object it shows keeps the id and attributes it was read with.
                let obj = n.raw.defs.get("object").map(|o| esc(o)).unwrap_or_else(|| format!("{id}_object"));
                x.push_str(&format!(
                    "{ind}<bpmn:dataObjectReference id=\"{id}\" name=\"{name}\" dataObjectRef=\"{obj}\"{}\n",
                    data_state(n, "dataObjectReference")
                ));
                let list = if n.collection { " isCollection=\"true\"" } else { "" };
                let attrs = n.raw.defs.get("dataObject").map(String::as_str).unwrap_or("");
                let inner = n.raw.defs.get("dataObject>").map(String::as_str).unwrap_or("");
                x.push_str(&format!("{ind}<bpmn:dataObject id=\"{obj}\"{list}{attrs}{}\n", close_with(inner, "dataObject")));
                continue;
            }
            Kind::DataStore => {
                x.push_str(&format!("{ind}<bpmn:dataStoreReference id=\"{id}\" name=\"{name}\"{}\n", data_state(n, "dataStoreReference")));
                continue;
            }
            Kind::TextAnnotation => {
                x.push_str(&format!(
                    "{ind}<bpmn:textAnnotation id=\"{id}\"{}>{}<bpmn:text>{name}</bpmn:text></bpmn:textAnnotation>\n",
                    n.raw.attrs,
                    head(&n.raw, &n.n8n)
                ));
                continue;
            }
            Kind::Group => {
                x.push_str(&format!("{ind}<bpmn:group id=\"{id}\" categoryValueRef=\"{id}_value\"{}\n", data_state(n, "group")));
                continue;
            }
            _ => {}
        }
        let tag = if n.kind == Kind::EventSubProcess { "subProcess" } else { n.kind.tag() };
        x.push_str(&format!("{ind}<bpmn:{tag} id=\"{id}\" name=\"{name}\"{}>\n", attributes(d, n)));
        let h = head(&n.raw, &n.n8n);
        if !h.is_empty() {
            x.push_str(&format!("{ind}  {h}\n"));
        }
        for f in d.flows.iter().filter(|f| f.is_sequence() && f.target == n.id) {
            x.push_str(&format!("{ind}  <bpmn:incoming>{}</bpmn:incoming>\n", esc(&f.id)));
        }
        for f in d.flows.iter().filter(|f| f.is_sequence() && f.source == n.id) {
            x.push_str(&format!("{ind}  <bpmn:outgoing>{}</bpmn:outgoing>\n", esc(&f.id)));
        }
        // Kept data (its ioSpecification, properties) comes before the associations that use it.
        if !n.raw.body.is_empty() {
            x.push_str(&format!("{ind}  {}\n", n.raw.body));
        }
        let links: Vec<(&crate::Flow, &str, bool)> =
            d.flows.iter().filter_map(|f| data_link(d, f).filter(|l| l.0 == n.id).map(|(_, data, input)| (f, data, input))).collect();
        // An input with no input of its own to feed gets bpmn.io's stand-in.
        for (f, _, _) in links.iter().filter(|l| l.2 && !l.0.raw.defs.contains_key("ref")) {
            x.push_str(&format!("{ind}  <bpmn:property id=\"{}_target\" name=\"__targetRef_placeholder\" />\n", esc(&f.id)));
        }
        for (f, data, input) in links.iter().filter(|l| l.2).chain(links.iter().filter(|l| !l.2)) {
            let fid = esc(&f.id);
            let own = f.raw.defs.get("ref").map(|r| esc(r));
            let (tag, ends) = if *input {
                let target = own.unwrap_or_else(|| format!("{fid}_target"));
                ("dataInputAssociation", format!("<bpmn:sourceRef>{}</bpmn:sourceRef><bpmn:targetRef>{target}</bpmn:targetRef>", esc(data)))
            } else {
                let source = own.map(|s| format!("<bpmn:sourceRef>{s}</bpmn:sourceRef>")).unwrap_or_default();
                ("dataOutputAssociation", format!("{source}<bpmn:targetRef>{}</bpmn:targetRef>", esc(data)))
            };
            x.push_str(&format!("{ind}  <bpmn:{tag} id=\"{fid}\"{}>{}{ends}{}</bpmn:{tag}>\n", f.raw.attrs, head(&f.raw, ""), f.raw.body));
        }
        if !n.raw.roles.is_empty() {
            x.push_str(&format!("{ind}  {}\n", n.raw.roles));
        }
        if let Some(r) = n.repeat {
            x.push_str(&format!("{ind}  {}\n", repeat(n, r)));
        }
        let defs: Vec<Trigger> = match n.event {
            Some(m) if m.is_multiple() => n.parts.clone(),
            Some(t) => vec![t],
            None => vec![],
        };
        for t in defs {
            x.push_str(&format!("{ind}  {}\n", definition(n, t)));
        }
        if n.kind.is_subprocess() && depth < 34 {
            scope(d, Some(&n.id), &|_| true, depth + 1, x);
        }
        x.push_str(&format!("{ind}</bpmn:{tag}>\n"));
    }
    let starts_here = |f: &&crate::Flow| here.iter().any(|n| n.id == f.source);
    for f in d.flows.iter().filter(|f| f.is_sequence()).filter(starts_here) {
        let head = format!(
            "{ind}<bpmn:sequenceFlow id=\"{}\" name=\"{}\" sourceRef=\"{}\" targetRef=\"{}\"",
            esc(&f.id),
            esc(&f.name),
            esc(&f.source),
            esc(&f.target)
        );
        let cond = if f.condition.is_empty() { String::new() } else { expression("conditionExpression", &f.condition) };
        x.push_str(&format!(
            "{head}{}{}\n",
            f.raw.attrs,
            close_with(&format!("{}{}{cond}", self::head(&f.raw, ""), f.raw.body), "sequenceFlow")
        ));
    }
    for f in d.flows.iter().filter(|f| f.association && data_link(d, f).is_none()).filter(starts_here) {
        x.push_str(&format!(
            "{ind}<bpmn:association id=\"{}\" sourceRef=\"{}\" targetRef=\"{}\"{}{}{}\n",
            esc(&f.id),
            esc(&f.source),
            esc(&f.target),
            f.direction.map(|d| format!(" associationDirection=\"{}\"", d.tag())).unwrap_or_default(),
            f.raw.attrs,
            close_with(&format!("{}{}", head(&f.raw, ""), f.raw.body), "association")
        ));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const BIZAGI_LIKE: &str = r#"<?xml version="1.0"?>
<definitions xmlns="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC">
  <collaboration id="c">
    <participant id="pv" name="Ventas" processRef="P1"/>
    <participant id="pc" name="Cliente"/>
    <messageFlow id="m1" sourceRef="pc" targetRef="s"/>
  </collaboration>
  <process id="P1" name="Alta &amp; baja">
    <laneSet><lane id="l1" name="Ejecutivo"><flowNodeRef>s</flowNodeRef><flowNodeRef>t</flowNodeRef></lane>
             <lane id="l2" name="Back office"><flowNodeRef>sp</flowNodeRef><flowNodeRef>e</flowNodeRef></lane></laneSet>
    <startEvent id="s" name="Inicio"><messageEventDefinition/></startEvent>
    <task id="t" name="Revisar"/>
    <subProcess id="sp" name="Registrar"><startEvent id="s2"/><task id="inner" name="Cargar"/><endEvent id="e2"/>
      <sequenceFlow id="i1" sourceRef="s2" targetRef="inner"/><sequenceFlow id="i2" sourceRef="inner" targetRef="e2"/></subProcess>
    <endEvent id="e"/>
    <sequenceFlow id="f1" sourceRef="s" targetRef="t"/>
    <sequenceFlow id="f2" sourceRef="t" targetRef="sp"/>
    <sequenceFlow id="f3" sourceRef="sp" targetRef="e"/>
  </process>
  <bpmndi:BPMNDiagram><bpmndi:BPMNPlane><bpmndi:BPMNShape bpmnElement="t"><dc:Bounds x="300" y="40" width="100" height="80"/></bpmndi:BPMNShape></bpmndi:BPMNPlane></bpmndi:BPMNDiagram>
</definitions>"#;

    #[test]
    fn reads_pools_lanes_subprocesses_and_message_flows() {
        let d = parse(BIZAGI_LIKE).unwrap();
        assert!(d.unsupported.is_empty(), "{:?}", d.unsupported);
        assert_eq!(d.name, "Alta & baja");
        assert_eq!(d.pools.len(), 2);
        assert_eq!(d.lanes.iter().map(|l| l.pool.as_str()).collect::<Vec<_>>(), ["pv", "pv"]);
        assert_eq!(d.node("t").unwrap().lane.as_deref(), Some("l1"));
        assert_eq!(d.pool_of(d.node("inner").unwrap()), Some("pv"));
        assert_eq!(d.lane_of(d.node("inner").unwrap()), Some("l2"));
        assert_eq!(d.node("inner").unwrap().parent.as_deref(), Some("sp"));
        assert!(d.flows.iter().any(|f| f.message && f.source == "pc"));
        assert_eq!(d.node("t").unwrap().x, Some(300.0));
        assert_eq!(d.node("s").unwrap().event, Some(Trigger::Message));
    }

    #[test]
    fn unmodeled_event_definitions_block_overwriting() {
        let d = parse(&BIZAGI_LIKE.replace("<messageEventDefinition/>", "<fancyEventDefinition/>")).unwrap();
        assert_eq!(d.unsupported, ["fancyEventDefinition"]);
    }

    #[test]
    fn pools_lanes_and_subprocesses_survive_a_round_trip() {
        let mut d = parse(BIZAGI_LIKE).unwrap();
        d.relayout();
        assert!(d.validate().is_empty(), "{:?}", d.validate());
        let back = parse(&write(&d)).unwrap();
        assert!(back.unsupported.is_empty(), "{:?}", back.unsupported);
        let names = |d: &Diagram| {
            (
                d.pools.iter().map(|p| (p.id.clone(), p.name.clone())).collect::<Vec<_>>(),
                d.lanes.iter().map(|l| (l.id.clone(), l.name.clone(), l.pool.clone(), l.parent.clone())).collect::<Vec<_>>(),
            )
        };
        assert_eq!(names(&back), names(&d));
        // Sizes come back as drawn, and draw the same.
        assert_eq!(back.containers(), d.containers());
        let again = parse(&write(&back)).unwrap();
        assert_eq!((again.pools, again.lanes), (back.pools.clone(), back.lanes.clone()), "stable from the second save on");
        for n in &d.nodes {
            let b = back.node(&n.id).unwrap();
            assert_eq!((&b.pool, &b.lane, &b.parent, b.kind, b.event), (&n.pool, &n.lane, &n.parent, n.kind, n.event), "{}", n.id);
        }
        assert_eq!(back.flows.len(), d.flows.len());
        assert!(back.validate().is_empty(), "{:?}", back.validate());
    }

    #[test]
    fn layout_keeps_each_node_inside_its_lane_and_children_inside_their_subprocess() {
        let mut d = parse(BIZAGI_LIKE).unwrap();
        d.relayout();
        let boxes = d.containers();
        for n in d.nodes.iter().filter(|n| n.parent.is_none()) {
            let lane = boxes.get(d.lane_of(n).unwrap()).unwrap();
            let r = d.rect(n);
            assert!(lane.contains(r.x, r.y) && lane.contains(r.right(), r.bottom()), "{} {r:?} not in {lane:?}", n.id);
        }
        let sp = d.rect(d.node("sp").unwrap());
        let inner = d.rect(d.node("inner").unwrap());
        assert!(sp.contains(inner.x, inner.y) && sp.contains(inner.right(), inner.bottom()));
        // Lanes of a pool do not overlap, and neither do the pools.
        let (l1, l2) = (boxes.get("l1").unwrap(), boxes.get("l2").unwrap());
        assert!(l1.bottom() <= l2.y + 0.01);
        let (p1, p2) = (boxes.get("pv").unwrap(), boxes.get("pc").unwrap());
        assert!(p1.bottom() < p2.y || p2.bottom() < p1.y);
    }

    /// What Camunda Modeler / bpmn.io write for expressions, data, annotations and sublanes.
    const CAMUNDA_LIKE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <bpmn:process id="P" isExecutable="true">
    <bpmn:laneSet id="ls">
      <bpmn:lane id="area" name="Finanzas">
        <bpmn:flowNodeRef>s</bpmn:flowNodeRef><bpmn:flowNodeRef>t</bpmn:flowNodeRef><bpmn:flowNodeRef>gw</bpmn:flowNodeRef>
        <bpmn:flowNodeRef>w</bpmn:flowNodeRef><bpmn:flowNodeRef>e</bpmn:flowNodeRef>
        <bpmn:childLaneSet id="cls">
          <bpmn:lane id="cobr" name="Cobranza"><bpmn:flowNodeRef>s</bpmn:flowNodeRef><bpmn:flowNodeRef>t</bpmn:flowNodeRef></bpmn:lane>
          <bpmn:lane id="cont" name="Contabilidad"><bpmn:flowNodeRef>gw</bpmn:flowNodeRef><bpmn:flowNodeRef>w</bpmn:flowNodeRef><bpmn:flowNodeRef>e</bpmn:flowNodeRef></bpmn:lane>
        </bpmn:childLaneSet>
      </bpmn:lane>
    </bpmn:laneSet>
    <bpmn:startEvent id="s"><bpmn:timerEventDefinition><bpmn:timeCycle xsi:type="bpmn:tFormalExpression">0 0 9 * * ?</bpmn:timeCycle></bpmn:timerEventDefinition></bpmn:startEvent>
    <bpmn:task id="t" name="Cobrar">
      <bpmn:property id="prop" name="__targetRef_placeholder" />
      <bpmn:dataInputAssociation id="in"><bpmn:sourceRef>store</bpmn:sourceRef><bpmn:targetRef>prop</bpmn:targetRef></bpmn:dataInputAssociation>
      <bpmn:dataOutputAssociation id="out"><bpmn:targetRef>doc</bpmn:targetRef></bpmn:dataOutputAssociation>
    </bpmn:task>
    <bpmn:exclusiveGateway id="gw" />
    <bpmn:intermediateCatchEvent id="w"><bpmn:conditionalEventDefinition><bpmn:condition xsi:type="bpmn:tFormalExpression"><![CDATA[${saldo > 0}]]></bpmn:condition></bpmn:conditionalEventDefinition></bpmn:intermediateCatchEvent>
    <bpmn:endEvent id="e" />
    <bpmn:sequenceFlow id="f1" sourceRef="s" targetRef="t" />
    <bpmn:sequenceFlow id="f2" sourceRef="t" targetRef="gw" />
    <bpmn:sequenceFlow id="f3" sourceRef="gw" targetRef="w"><bpmn:conditionExpression xsi:type="bpmn:tFormalExpression">${monto &lt; 1000}</bpmn:conditionExpression></bpmn:sequenceFlow>
    <bpmn:sequenceFlow id="f4" sourceRef="gw" targetRef="e" />
    <bpmn:sequenceFlow id="f5" sourceRef="w" targetRef="e" />
    <bpmn:dataObjectReference id="doc" name="Factura" dataObjectRef="obj" />
    <bpmn:dataObject id="obj" />
    <bpmn:dataStoreReference id="store" name="ERP" />
    <bpmn:textAnnotation id="note"><bpmn:text>Revisar &amp; aprobar</bpmn:text></bpmn:textAnnotation>
    <bpmn:association id="as" sourceRef="t" targetRef="note" />
  </bpmn:process>
</bpmn:definitions>"#;

    fn check_camunda_like(d: &Diagram) {
        assert!(d.unsupported.is_empty(), "{:?}", d.unsupported);
        let n = |id: &str| d.node(id).unwrap_or_else(|| panic!("lost {id}"));
        assert_eq!((n("s").expr.as_str(), n("s").time_kind()), ("0 0 9 * * ?", TimeKind::Cycle));
        assert_eq!(n("w").expr, "${saldo > 0}");
        assert_eq!(d.flows.iter().find(|f| f.source == "gw" && f.target == "w").unwrap().condition, "${monto < 1000}");
        assert_eq!(n("note").name, "Revisar & aprobar");
        assert_eq!(n("doc").kind, Kind::DataObject);
        assert!(d.flows.iter().any(|f| f.association && f.source == "store" && f.target == "t"));
        assert!(d.flows.iter().any(|f| f.association && f.source == "t" && f.target == "doc"));
        assert!(d.flows.iter().any(|f| f.association && f.source == "t" && f.target == "note"));
        assert_eq!(d.lane("cobr").unwrap().parent.as_deref(), Some("area"));
        assert_eq!(n("t").lane.as_deref(), Some("cobr"));
        assert_eq!(n("e").lane.as_deref(), Some("cont"));
        assert_eq!(n("doc").lane.as_deref(), Some("cobr"), "an artifact sits in the lane of what it is linked to");
        assert_eq!(d.validate(), ["la compuerta `gw` tiene 1 salida(s) sin nombre ni condición"], "only a warning");
    }

    #[test]
    fn keeps_expressions_data_annotations_and_sublanes() {
        let mut d = parse(CAMUNDA_LIKE).unwrap();
        check_camunda_like(&d);
        d.relayout();
        let back = parse(&write(&d)).unwrap();
        check_camunda_like(&back);
        // Every lane holds its content, sublanes inside their parent.
        let boxes = back.containers();
        let (area, cobr) = (boxes.get("area").unwrap(), boxes.get("cobr").unwrap());
        assert!(area.x < cobr.x && area.y <= cobr.y && cobr.bottom() <= area.bottom() + 0.01);
        for path in ["x.mmd", "x.excalidraw", "x.json"] {
            let p = std::path::Path::new(path);
            let again = crate::parse(p, &crate::render(p, &back).unwrap()).unwrap();
            check_camunda_like(&again);
        }
        assert!(crate::svg::write(&back).contains("Factura"));
        let n8n = crate::n8n::parse(&crate::n8n::write(&back)).unwrap();
        assert_eq!(n8n.node("s").unwrap().expr, "0 0 9 * * ?", "n8n keeps the expression in its note");
        check_camunda_like(&n8n);
    }

    #[test]
    fn unmodeled_diagrams_still_block_in_place_edits() {
        let xml = r#"<definitions><process id="p"><startEvent id="s"/><task id="t"/><endEvent id="e"/></process><choreography id="c"/></definitions>"#;
        let d = parse(xml).unwrap();
        assert!(crate::ensure_editable(&d).is_err());
    }

    /// Found in the OMG interchange suite: names broken over lines, and data linked to the
    /// data object instead of its drawn reference.
    #[test]
    fn line_breaks_in_names_and_links_to_the_data_object_survive() {
        let xml = r#"<?xml version="1.0"?>
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" id="d">
  <bpmn:process id="p">
    <bpmn:startEvent id="s" name="Factura&#xD;&#xA;recibida" />
    <bpmn:task id="t" name="Revisar">
      <bpmn:dataOutputAssociation id="out"><bpmn:targetRef>obj</bpmn:targetRef></bpmn:dataOutputAssociation>
    </bpmn:task>
    <bpmn:sequenceFlow id="f" sourceRef="s" targetRef="t" />
    <bpmn:dataObjectReference id="doc" name="Factura" dataObjectRef="obj" />
    <bpmn:dataObject id="obj" />
  </bpmn:process>
</bpmn:definitions>"#;
        let d = parse(xml).unwrap();
        assert_eq!(d.node("s").unwrap().name, "Factura\r\nrecibida");
        assert!(d.flows.iter().any(|f| f.association && f.source == "t" && f.target == "doc"));
        let back = parse(&write(&d)).unwrap();
        assert_eq!(back.node("s").unwrap().name, "Factura\r\nrecibida");
        assert!(back.flows.iter().any(|f| f.association && f.source == "t" && f.target == "doc"));
    }

    /// A Camunda file with what this model does not read: vendor attributes and extensions,
    /// documentation, a named message, a task's inputs and performer, the process's own input.
    const VENDOR: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<bpmn2:definitions xmlns:bpmn2="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" xmlns:camunda="http://camunda.org/schema/1.0/bpmn" xmlns:tns="urn:pedidos" targetNamespace="urn:pedidos" id="d">
  <bpmn2:itemDefinition id="Pedido" structureRef="tns:Pedido" />
  <bpmn2:message id="Msg" name="Pedido recibido" itemRef="Pedido" />
  <bpmn2:process id="Pedidos" isExecutable="true" camunda:versionTag="3">
    <bpmn2:documentation>Atiende pedidos</bpmn2:documentation>
    <bpmn2:ioSpecification id="io">
      <bpmn2:dataInput id="in" name="Pedido" itemSubjectRef="Pedido" />
      <bpmn2:inputSet id="is"><bpmn2:dataInputRefs>in</bpmn2:dataInputRefs></bpmn2:inputSet>
      <bpmn2:outputSet id="os" />
    </bpmn2:ioSpecification>
    <bpmn2:laneSet id="ls"><bpmn2:lane id="ventas" name="Ventas"><bpmn2:flowNodeRef>s</bpmn2:flowNodeRef></bpmn2:lane>
      <bpmn2:lane id="bodega" name="Bodega" /></bpmn2:laneSet>
    <bpmn2:startEvent id="s" name="Llega">
      <bpmn2:messageEventDefinition id="med" messageRef="Msg" />
    </bpmn2:startEvent>
    <bpmn2:userTask id="t" name="Revisar" camunda:assignee="ana">
      <bpmn2:documentation>Revisa el pedido</bpmn2:documentation>
      <bpmn2:extensionElements><camunda:inputOutput><camunda:inputParameter name="x">1</camunda:inputParameter></camunda:inputOutput></bpmn2:extensionElements>
      <bpmn2:ioSpecification id="tio"><bpmn2:dataInput id="tin" /><bpmn2:inputSet id="tis"><bpmn2:dataInputRefs>tin</bpmn2:dataInputRefs></bpmn2:inputSet><bpmn2:outputSet id="tos" /></bpmn2:ioSpecification>
      <bpmn2:dataInputAssociation id="a"><bpmn2:sourceRef>in</bpmn2:sourceRef><bpmn2:targetRef>tin</bpmn2:targetRef></bpmn2:dataInputAssociation>
      <bpmn2:potentialOwner id="po"><bpmn2:resourceAssignmentExpression><bpmn2:formalExpression>ventas</bpmn2:formalExpression></bpmn2:resourceAssignmentExpression></bpmn2:potentialOwner>
    </bpmn2:userTask>
    <bpmn2:endEvent id="e" />
    <bpmn2:sequenceFlow id="f1" sourceRef="s" targetRef="t" camunda:async="true" />
    <bpmn2:sequenceFlow id="f2" sourceRef="t" targetRef="e" />
  </bpmn2:process>
  <bpmndi:BPMNDiagram><bpmndi:BPMNPlane bpmnElement="Pedidos">
    <bpmndi:BPMNShape bpmnElement="ventas"><dc:Bounds x="0" y="0" width="600" height="100" /></bpmndi:BPMNShape>
    <bpmndi:BPMNShape bpmnElement="bodega"><dc:Bounds x="0" y="100" width="600" height="100" /></bpmndi:BPMNShape>
    <bpmndi:BPMNShape bpmnElement="t"><dc:Bounds x="200" y="120" width="100" height="80" /></bpmndi:BPMNShape>
    <bpmndi:BPMNShape bpmnElement="e"><dc:Bounds x="400" y="140" width="36" height="36" /></bpmndi:BPMNShape>
  </bpmndi:BPMNPlane></bpmndi:BPMNDiagram>
</bpmn2:definitions>"#;

    fn check_vendor(d: &Diagram) {
        assert!(d.unsupported.is_empty(), "{:?}", d.unsupported);
        assert!(crate::ensure_editable(d).is_ok());
        let t = d.node("t").unwrap();
        assert_eq!(t.raw.attrs, r#" camunda:assignee="ana""#);
        assert!(t.raw.doc.contains("Revisa el pedido") && t.raw.ext.contains("camunda:inputParameter"));
        assert!(t.raw.body.contains("ioSpecification") && t.raw.roles.contains("potentialOwner"));
        assert_eq!(d.node("s").unwrap().raw.defs["messageEventDefinition"], r#" messageRef="Msg""#);
        let input = d.node("in").unwrap();
        assert_eq!((input.kind, input.io, input.name.as_str()), (Kind::DataObject, Some(crate::Io::Input), "Pedido"));
        let a = d.flows.iter().find(|f| f.id == "a").unwrap();
        assert_eq!((a.source.as_str(), a.target.as_str(), a.raw.defs["ref"].as_str()), ("in", "t", "tin"));
        assert!(d.raw.body.contains("Pedido recibido") && d.raw.attrs.contains("xmlns:camunda"));
        assert!(d.flows.iter().any(|f| f.raw.attrs.contains("camunda:async")));
        // `t` and `e` are drawn in Bodega though no lane lists them.
        assert_eq!((t.lane.as_deref(), d.node("e").unwrap().lane.as_deref()), (Some("bodega"), Some("bodega")));
        assert_eq!(d.check().iter().filter(|i| i.severity == crate::Severity::Error).count(), 0, "{:?}", d.check());
    }

    #[test]
    fn keeps_what_the_model_does_not_read() {
        let d = parse(VENDOR).unwrap();
        check_vendor(&d);
        let written = write(&d);
        assert!(written.contains(r#"<bpmn:process id="Pedidos" name="" isExecutable="true" camunda:versionTag="3">"#), "{written}");
        assert!(written.contains("targetNamespace=\"urn:pedidos\"") && !written.contains("github.com/bpmn-craft\" exporter"));
        let back = parse(&written).unwrap();
        check_vendor(&back);
        // An edit keeps it all too.
        let mut edited = back.clone();
        edited.nodes.iter_mut().find(|n| n.id == "t").unwrap().name = "Aprobar".into();
        let again = parse(&write(&edited)).unwrap();
        assert_eq!(again.node("t").unwrap().raw, back.node("t").unwrap().raw);
        assert_eq!(again.node("t").unwrap().name, "Aprobar");
    }

    /// Found by fuzzing: a broken attribute name used to be kept, and the saved file did not open.
    #[test]
    fn broken_attribute_names_are_not_kept() {
        let (d, _) = parse_partial(
            r#"<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns,:di="x"><bpmn:process id="p"><bpmn:userTask iaa"=n "dme="A" id="a" ok="1"/></bpmn:process></bpmn:definitions>"#,
        );
        assert_eq!(d.node("a").unwrap().raw.attrs, r#" ok="1""#);
        parse(&write(&d)).unwrap();
    }

    /// Found by fuzzing: subprocesses with repeated ids, nested in each other, held each other
    /// as parent; a 30 kB file was written as 3 GB, or the layout never ended.
    #[test]
    fn repeated_ids_get_a_suffix() {
        let inner = r#"<bpmn:subProcess id="a"><bpmn:subProcess id="b"><bpmn:task id="t"/></bpmn:subProcess></bpmn:subProcess>"#;
        let xml = format!(
            r#"<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL"><bpmn:process id="p"><bpmn:subProcess id="b">{}</bpmn:subProcess>{inner}</bpmn:process></bpmn:definitions>"#,
            inner.repeat(3)
        );
        let (d, _) = parse_partial(&xml);
        assert_eq!(
            d.nodes.iter().filter(|n| n.id.starts_with("b")).map(|n| n.id.as_str()).collect::<Vec<_>>(),
            ["b", "b_2", "b_3", "b_4", "b_5"]
        );
        let written = write(&d);
        assert!(written.len() < 10 * xml.len(), "{} bytes", written.len());
        parse(&written).unwrap();
    }

    /// Found by fuzzing: a lane with the id of the lane it is in was its own parent.
    #[test]
    fn a_lane_with_a_repeated_id_is_not_its_own_parent() {
        let xml = r#"<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL"><bpmn:process id="p"><bpmn:laneSet><bpmn:lane id="l"><bpmn:childLaneSet><bpmn:lane id="l"><bpmn:flowNodeRef>t</bpmn:flowNodeRef></bpmn:lane></bpmn:childLaneSet></bpmn:lane></bpmn:laneSet><bpmn:task id="t"/></bpmn:process></bpmn:definitions>"#;
        let d = parse(xml).unwrap();
        assert_eq!(d.lanes.iter().map(|l| (l.id.as_str(), l.parent.as_deref())).collect::<Vec<_>>(), [("l", None), ("l_2", Some("l"))]);
        parse(&write(&d)).unwrap();
    }
}
