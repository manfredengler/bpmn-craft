//! BPMN 2.0 XML: the interchange format Bizagi, Camunda, Flowable, Signavio and bpmn.io share.
//! Elements are matched by local name, so `bpmn:`, `bpmn2:` and unprefixed files all read.
//! Pools come from `collaboration/participant`, lanes from `laneSet/lane/flowNodeRef`,
//! nesting from `subProcess`; pool and lane bounds are recomputed from their content.

use crate::{Diagram, Flow, Kind, Lane, Node, Pool, TimeKind, Trigger};
use anyhow::{Context, Result};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::{BTreeSet, HashMap};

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
    // Read as text: expressions, annotation text, data association ends.
    "conditionExpression",
    "timeDuration",
    "timeDate",
    "timeCycle",
    "condition",
    "text",
    "sourceRef",
    "targetRef",
    "childLaneSet",
    // The object behind a data object reference: only its id, which is regenerated.
    "dataObject",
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
    AnnotationText,
    AssocSource,
    AssocTarget,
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
    bounds: HashMap<String, (f64, f64)>,
    collapsed: BTreeSet<String>,
    first_process_name: Option<String>,
}

pub fn parse(xml: &str) -> Result<Diagram> {
    let mut r = Reader::from_str(xml);
    let mut st = Reading::default();
    loop {
        match r.read_event().context("invalid BPMN XML")? {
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
    Ok(st.finish())
}

impl Reading {
    fn close(&mut self, tag: &str) {
        if let Some(slot) = self.slot.take() {
            let text = std::mem::take(&mut self.buf).trim().to_string();
            self.fill(slot, text);
        }
        match tag {
            "process" => self.process = None,
            "subProcess" => {
                self.subs.pop();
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

    fn open(&mut self, e: &BytesStart, empty: bool) {
        let tag = local(e.local_name());
        let id = attr(e, "id").unwrap_or_default();
        if !empty {
            self.slot = match tag.as_str() {
                "flowNodeRef" if !self.lanes.is_empty() => Some(Slot::LaneRef),
                "condition" => Some(Slot::EventCondition),
                "conditionExpression" => Some(Slot::FlowCondition),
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
                self.participants.push((Pool { id, name: attr(e, "name").unwrap_or_default() }, attr(e, "processRef")));
            }
            "lane" => {
                if let Some(p) = &self.process {
                    self.process_of.insert(id.clone(), p.clone());
                }
                let parent = self.lanes.last().cloned();
                self.d.lanes.push(Lane { id: id.clone(), name: attr(e, "name").unwrap_or_default(), pool: String::new(), parent });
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
                    self.bounds.entry(id).or_insert((num("x"), num("y")));
                }
            }
            t if t.ends_with("EventDefinition") => {
                let trigger = t.strip_suffix("EventDefinition").and_then(Trigger::from_tag);
                match (trigger, self.d.nodes.last_mut().filter(|n| n.kind.is_event())) {
                    (Some(tr), Some(n)) => n.event = Some(tr),
                    // escalation, compensation, link: not modeled, so the file is not overwritten.
                    _ => {
                        self.unsupported.insert(t.to_string());
                    }
                }
            }
            t => match Kind::from_tag(t) {
                Some(kind) => {
                    let mut n = Node::new(id.clone(), kind, attr(e, "name").unwrap_or_default());
                    n.parent = self.subs.last().cloned();
                    if let Some(p) = &self.process {
                        self.process_of.insert(id.clone(), p.clone());
                    }
                    self.d.nodes.push(n);
                    if !empty {
                        self.open.push(id.clone());
                    }
                    if kind == Kind::SubProcess && !empty {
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

    fn finish(mut self) -> Diagram {
        let mut d = self.d;
        if d.name.is_empty() {
            d.name = self.first_process_name.unwrap_or_default();
        }
        // process id -> pool id. Lanes without a collaboration still need a pool to live in.
        let mut pool_of: HashMap<String, String> = HashMap::new();
        for (p, proc_ref) in self.participants {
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
                        d.pools.push(Pool { id: pid.clone(), name: d.name.clone() });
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
            if let (Some(&(x, y)), false) = (self.bounds.get(&n.id), on_own_page) {
                (n.x, n.y) = (Some(x), Some(y));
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
        d.unsupported = self.unsupported.into_iter().collect();
        d
    }
}

fn esc(s: &str) -> String {
    quick_xml::escape::escape(s).into_owned()
}

pub fn write(d: &Diagram) -> String {
    let mut x = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" xmlns:di="http://www.omg.org/spec/DD/20100524/DI" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" id="Definitions_1" name="{}" targetNamespace="https://github.com/bpmn-craft" exporter="bpmn-craft" exporterVersion="{}">
"#,
        esc(&d.name),
        env!("CARGO_PKG_VERSION")
    );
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
        let extra = match (n.kind, d.is_expanded(&n.id)) {
            (Kind::SubProcess, true) => " isExpanded=\"true\"",
            (Kind::SubProcess, false) => " isExpanded=\"false\"",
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
                x.push_str(&format!("{ind}<bpmn:dataObjectReference id=\"{id}\" name=\"{name}\" dataObjectRef=\"{id}_object\" />\n"));
                x.push_str(&format!("{ind}<bpmn:dataObject id=\"{id}_object\" />\n"));
                continue;
            }
            Kind::DataStore => {
                x.push_str(&format!("{ind}<bpmn:dataStoreReference id=\"{id}\" name=\"{name}\" />\n"));
                continue;
            }
            Kind::TextAnnotation => {
                x.push_str(&format!("{ind}<bpmn:textAnnotation id=\"{id}\"><bpmn:text>{name}</bpmn:text></bpmn:textAnnotation>\n"));
                continue;
            }
            _ => {}
        }
        let tag = n.kind.tag();
        x.push_str(&format!("{ind}<bpmn:{tag} id=\"{id}\" name=\"{name}\">\n"));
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
        match (n.event, n.expr.is_empty()) {
            (Some(Trigger::Timer), false) => {
                x.push_str(&format!(
                    "{ind}  <bpmn:timerEventDefinition>{}</bpmn:timerEventDefinition>\n",
                    expression(n.time_kind().tag(), &n.expr)
                ));
            }
            (Some(Trigger::Conditional), false) => {
                x.push_str(&format!(
                    "{ind}  <bpmn:conditionalEventDefinition>{}</bpmn:conditionalEventDefinition>\n",
                    expression("condition", &n.expr)
                ));
            }
            (Some(t), _) => x.push_str(&format!("{ind}  <bpmn:{} />\n", t.definition())),
            (None, _) => {}
        }
        if n.kind == Kind::SubProcess && depth < 34 {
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
            "{ind}<bpmn:association id=\"{}\" sourceRef=\"{}\" targetRef=\"{}\" />\n",
            esc(&f.id),
            esc(&f.source),
            esc(&f.target)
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
        let d = parse(&BIZAGI_LIKE.replace("<messageEventDefinition/>", "<escalationEventDefinition/>")).unwrap();
        assert_eq!(d.unsupported, ["escalationEventDefinition"]);
    }

    #[test]
    fn pools_lanes_and_subprocesses_survive_a_round_trip() {
        let mut d = parse(BIZAGI_LIKE).unwrap();
        d.relayout();
        assert!(d.validate().is_empty(), "{:?}", d.validate());
        let back = parse(&write(&d)).unwrap();
        assert!(back.unsupported.is_empty(), "{:?}", back.unsupported);
        assert_eq!(back.pools, d.pools);
        assert_eq!(back.lanes, d.lanes);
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
        assert!(d.validate().is_empty(), "{:?}", d.validate());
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
        assert!(n8n.node("doc").is_none(), "n8n has no data objects");
    }

    #[test]
    fn unmodeled_properties_still_block_in_place_edits() {
        let xml = r#"<definitions><process id="p"><startEvent id="s"/><task id="t"><property id="v" name="monto"/></task><endEvent id="e"/></process></definitions>"#;
        let d = parse(xml).unwrap();
        assert!(crate::ensure_editable(&d).is_err());
    }
}
