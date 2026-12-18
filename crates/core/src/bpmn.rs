//! BPMN 2.0 XML: the interchange format Bizagi, Camunda, Flowable, Signavio and bpmn.io share.
//! Elements are matched by local name, so `bpmn:`, `bpmn2:` and unprefixed files all read.
//! Pools come from `collaboration/participant`, lanes from `laneSet/lane/flowNodeRef`,
//! nesting from `subProcess`; pool and lane bounds are recomputed from their content.

use crate::{Diagram, Direction, Flow, Kind, Lane, Node, Pool, Repeat, TimeKind, Trigger};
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
            Event::Start(e) => st.open(&e, false),
            Event::Empty(e) => st.open(&e, true),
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
                if let Some((i, is_input)) = self.assoc
                    && is_input == input
                {
                    let f = &mut self.d.flows[i];
                    if input { f.source = text } else { f.target = text }
                }
            }
        }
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

    fn open(&mut self, e: &BytesStart, empty: bool) {
        let tag = local(e.local_name());
        let id = attr(e, "id").unwrap_or_default();
        if !empty {
            self.slot = match tag.as_str() {
                "flowNodeRef" if !self.lanes.is_empty() => Some(Slot::LaneRef),
                "condition" => Some(Slot::EventCondition),
                "conditionExpression" => Some(Slot::FlowCondition),
                "loopCondition" | "loopCardinality" => Some(Slot::Loop),
                "completionCondition" => Some(Slot::Completion),
                "n8n" => Some(Slot::N8n),
                "text" => Some(Slot::AnnotationText),
                "sourceRef" => Some(Slot::AssocSource),
                "targetRef" => Some(Slot::AssocTarget),
                t => TimeKind::from_tag(t).filter(|_| t.starts_with("time")).map(Slot::Time),
            };
            self.buf.clear();
        }
        match tag.as_str() {
            "definitions" => self.d.name = attr(e, "name").unwrap_or_default(),
            "process" => {
                self.first_process_name.get_or_insert(attr(e, "name").unwrap_or_default());
                if !empty {
                    self.process = Some(id);
                }
            }
            "participant" => {
                self.participants
                    .push((Pool { id, name: attr(e, "name").unwrap_or_default(), ..Default::default() }, attr(e, "processRef")));
            }
            "lane" => {
                if let Some(p) = &self.process {
                    self.process_of.insert(id.clone(), p.clone());
                }
                let parent = self.lanes.last().cloned();
                self.d.lanes.push(Lane {
                    id: id.clone(),
                    name: attr(e, "name").unwrap_or_default(),
                    pool: String::new(),
                    parent,
                    ..Default::default()
                });
                if !empty {
                    self.lanes.push(id);
                }
            }
            "sequenceFlow" | "messageFlow" | "association" => self.d.flows.push(Flow {
                id,
                source: attr(e, "sourceRef").unwrap_or_default(),
                target: attr(e, "targetRef").unwrap_or_default(),
                name: attr(e, "name").unwrap_or_default(),
                message: tag == "messageFlow",
                association: tag == "association",
                direction: attr(e, "associationDirection").and_then(|v| Direction::from_tag(&v)),
                ..Default::default()
            }),
            "dataInputAssociation" | "dataOutputAssociation" => {
                // The activity is one end; the other comes in a sourceRef (input) or targetRef (output).
                let input = tag == "dataInputAssociation";
                let here = self.open.last().cloned().unwrap_or_default();
                let (source, target) = if input { (String::new(), here) } else { (here, String::new()) };
                self.d.flows.push(Flow { id, source, target, association: true, ..Default::default() });
                self.assoc = (!empty).then_some((self.d.flows.len() - 1, input));
            }
            // bpmn.io's stand-in target of a data input; any other property is data this model drops.
            "property" if attr(e, "name").as_deref() == Some("__targetRef_placeholder") => {}
            "dataObject" if attr(e, "isCollection").as_deref() == Some("true") => {
                self.collections.insert(id);
            }
            "categoryValue" => {
                self.categories.insert(id, attr(e, "value").unwrap_or_default());
            }
            "standardLoopCharacteristics" | "multiInstanceLoopCharacteristics" | "dataState" => self.detail(e, &tag),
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
            t if t.ends_with("EventDefinition") => {
                let trigger = t.strip_suffix("EventDefinition").and_then(Trigger::from_tag).filter(|t| !t.is_multiple());
                match (trigger, self.d.nodes.last_mut().filter(|n| n.kind.is_event())) {
                    (Some(tr), Some(n)) => add_definition(n, tr),
                    _ => {
                        self.unsupported.insert(t.to_string());
                    }
                }
            }
            t => match Kind::from_tag(t).or((t == "subProcess").then_some(Kind::SubProcess)) {
                Some(kind) => {
                    let n = self.node(e, &id, kind);
                    let kind = n.kind;
                    if let Some(p) = &self.process {
                        self.process_of.insert(id.clone(), p.clone());
                    }
                    self.d.nodes.push(n);
                    if !empty {
                        self.open.push(id.clone());
                    }
                    if kind.is_subprocess() && !empty {
                        self.subs.push(id);
                    }
                }
                None if !IGNORED.contains(&t) => {
                    self.unsupported.insert(t.to_string());
                }
                None => {}
            },
        }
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

    fn finish(mut self) -> Diagram {
        let mut d = std::mem::take(&mut self.d);
        if d.name.is_empty() {
            d.name = self.first_process_name.take().unwrap_or_default();
        }
        // process id -> pool id. Lanes without a collaboration still need a pool to live in.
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
                    let pid = if proc.is_empty() { "Participant_1".to_string() } else { proc.clone() };
                    if !d.pools.iter().any(|p| p.id == pid) {
                        d.pools.push(Pool { id: pid.clone(), name: d.name.clone(), ..Default::default() });
                    }
                    pool_of.insert(proc, pid.clone());
                    pid
                }
            };
        }
        let lane_pool: HashMap<String, String> = d.lanes.iter().map(|l| (l.id.clone(), l.pool.clone())).collect();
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
        self.link_data_references(&mut d);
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
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" xmlns:di="http://www.omg.org/spec/DD/20100524/DI" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:craft="https://github.com/manfredengler/bpmn-craft" id="Definitions_1" name="{}" targetNamespace="https://github.com/bpmn-craft" exporter="bpmn-craft" exporterVersion="{}">
"#,
        esc(&d.name),
        env!("CARGO_PKG_VERSION")
    );
    // Groups name a category value, a root element of its own.
    for g in d.nodes.iter().filter(|n| n.kind == Kind::Group) {
        let id = esc(&g.id);
        x += &format!(
            "  <bpmn:category id=\"{id}_category\"><bpmn:categoryValue id=\"{id}_value\" value=\"{}\" /></bpmn:category>\n",
            esc(&g.name)
        );
    }
    let proc_id = |pool: &str| format!("Process_{pool}");
    // Nodes outside every pool go in the first pool's process, so the file stays valid.
    let first_pool = d.pools.first().map(|p| p.id.clone());
    let pool_key = |n: &Node| d.pool_of(n).map(String::from).or_else(|| first_pool.clone());
    let plane = if d.pools.is_empty() {
        x += &format!("  <bpmn:process id=\"Process_1\" name=\"{}\" isExecutable=\"false\">\n", esc(&d.name));
        scope(d, None, &|_| true, 2, &mut x);
        x += "  </bpmn:process>\n";
        "Process_1"
    } else {
        x += "  <bpmn:collaboration id=\"Collaboration_1\">\n";
        for p in &d.pools {
            x += &format!(
                "    <bpmn:participant id=\"{}\" name=\"{}\" processRef=\"{}\" />\n",
                esc(&p.id),
                esc(&p.name),
                esc(&proc_id(&p.id))
            );
        }
        for f in d.flows.iter().filter(|f| f.message) {
            x += &format!(
                "    <bpmn:messageFlow id=\"{}\" name=\"{}\" sourceRef=\"{}\" targetRef=\"{}\" />\n",
                esc(&f.id),
                esc(&f.name),
                esc(&f.source),
                esc(&f.target)
            );
        }
        x += "  </bpmn:collaboration>\n";
        for p in &d.pools {
            x += &format!("  <bpmn:process id=\"{}\" name=\"{}\" isExecutable=\"false\">\n", esc(&proc_id(&p.id)), esc(&p.name));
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
        x.push_str(&format!("{ind}<bpmn:lane id=\"{}\" name=\"{}\">\n", esc(&l.id), esc(&l.name)));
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
    a
}

/// The end of a data reference's start tag, with its `dataState` if it has one.
/// The end of an element that may hold bpmn-craft's n8n extension and a data state.
fn data_state(n: &Node, tag: &str) -> String {
    let state = if n.state.is_empty() {
        String::new()
    } else {
        format!("<bpmn:dataState id=\"{}_state\" name=\"{}\" />", esc(&n.id), esc(&n.state))
    };
    let inner = format!("{}{state}", ext(n));
    if inner.is_empty() { " />".into() } else { format!(">{inner}</bpmn:{tag}>") }
}

/// bpmn-craft's extension: the n8n node a node stands for.
fn ext(n: &Node) -> String {
    if n.n8n.is_empty() {
        String::new()
    } else {
        format!("<bpmn:extensionElements><craft:n8n>{}</craft:n8n></bpmn:extensionElements>", esc(&n.n8n))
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
    let body = match t {
        Trigger::Timer if !n.expr.is_empty() => expression(n.time_kind().tag(), &n.expr),
        Trigger::Conditional if !n.expr.is_empty() => expression("condition", &n.expr),
        Trigger::Link => return format!("<bpmn:linkEventDefinition name=\"{}\" />", esc(&n.name)),
        _ => return format!("<bpmn:{} />", t.definition()),
    };
    format!("<bpmn:{0}>{body}</bpmn:{0}>", t.definition())
}

fn expression(tag: &str, text: &str) -> String {
    format!("<bpmn:{tag} xsi:type=\"bpmn:tFormalExpression\">{}</bpmn:{tag}>", esc(text))
}

/// Writes the nodes directly inside `parent` (that pass `keep`) and the flows that start among
/// them; subprocesses recurse.
fn scope(d: &Diagram, parent: Option<&str>, keep: &dyn Fn(&Node) -> bool, depth: usize, x: &mut String) {
    let ind = "  ".repeat(depth);
    let here: Vec<&Node> = d.nodes.iter().filter(|n| n.parent.as_deref() == parent && keep(n)).collect();
    for n in &here {
        let (id, name) = (esc(&n.id), esc(&n.name));
        match n.kind {
            Kind::DataObject => {
                x.push_str(&format!(
                    "{ind}<bpmn:dataObjectReference id=\"{id}\" name=\"{name}\" dataObjectRef=\"{id}_object\"{}\n",
                    data_state(n, "dataObjectReference")
                ));
                let list = if n.collection { " isCollection=\"true\"" } else { "" };
                x.push_str(&format!("{ind}<bpmn:dataObject id=\"{id}_object\"{list} />\n"));
                continue;
            }
            Kind::DataStore => {
                x.push_str(&format!("{ind}<bpmn:dataStoreReference id=\"{id}\" name=\"{name}\"{}\n", data_state(n, "dataStoreReference")));
                continue;
            }
            Kind::TextAnnotation => {
                x.push_str(&format!(
                    "{ind}<bpmn:textAnnotation id=\"{id}\">{}<bpmn:text>{name}</bpmn:text></bpmn:textAnnotation>\n",
                    ext(n)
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
        if !n.n8n.is_empty() {
            x.push_str(&format!("{ind}  {}\n", ext(n)));
        }
        for f in d.flows.iter().filter(|f| f.is_sequence() && f.target == n.id) {
            x.push_str(&format!("{ind}  <bpmn:incoming>{}</bpmn:incoming>\n", esc(&f.id)));
        }
        for f in d.flows.iter().filter(|f| f.is_sequence() && f.source == n.id) {
            x.push_str(&format!("{ind}  <bpmn:outgoing>{}</bpmn:outgoing>\n", esc(&f.id)));
        }
        let links: Vec<(&crate::Flow, &str, bool)> =
            d.flows.iter().filter_map(|f| data_link(d, f).filter(|l| l.0 == n.id).map(|(_, data, input)| (f, data, input))).collect();
        for (f, _, _) in links.iter().filter(|l| l.2) {
            x.push_str(&format!("{ind}  <bpmn:property id=\"{}_target\" name=\"__targetRef_placeholder\" />\n", esc(&f.id)));
        }
        for (f, data, input) in links.iter().filter(|l| l.2).chain(links.iter().filter(|l| !l.2)) {
            let fid = esc(&f.id);
            x.push_str(&if *input {
                format!("{ind}  <bpmn:dataInputAssociation id=\"{fid}\"><bpmn:sourceRef>{}</bpmn:sourceRef><bpmn:targetRef>{fid}_target</bpmn:targetRef></bpmn:dataInputAssociation>\n", esc(data))
            } else {
                format!("{ind}  <bpmn:dataOutputAssociation id=\"{fid}\"><bpmn:targetRef>{}</bpmn:targetRef></bpmn:dataOutputAssociation>\n", esc(data))
            });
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
        if f.condition.is_empty() {
            x.push_str(&format!("{head} />\n"));
        } else {
            x.push_str(&format!("{head}>{}</bpmn:sequenceFlow>\n", expression("conditionExpression", &f.condition)));
        }
    }
    for f in d.flows.iter().filter(|f| f.association && data_link(d, f).is_none()).filter(starts_here) {
        x.push_str(&format!(
            "{ind}<bpmn:association id=\"{}\" sourceRef=\"{}\" targetRef=\"{}\"{} />\n",
            esc(&f.id),
            esc(&f.source),
            esc(&f.target),
            f.direction.map(|d| format!(" associationDirection=\"{}\"", d.tag())).unwrap_or_default()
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
    fn unmodeled_properties_still_block_in_place_edits() {
        let xml = r#"<definitions><process id="p"><startEvent id="s"/><task id="t"><property id="v" name="monto"/></task><endEvent id="e"/></process></definitions>"#;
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
}
