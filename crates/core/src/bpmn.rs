//! BPMN 2.0 XML: the interchange format Bizagi, Camunda, Flowable, Signavio and bpmn.io share.
//! Elements are matched by local name, so `bpmn:`, `bpmn2:` and unprefixed files all read.
//! Pools come from `collaboration/participant`, lanes from `laneSet/lane/flowNodeRef`,
//! nesting from `subProcess`; pool and lane bounds are recomputed from their content.

use crate::{Diagram, Flow, Kind, Lane, Node, Pool, Trigger};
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
    "incoming",
    "outgoing",
    "documentation",
    "extensionElements",
    "conditionExpression",
    "BPMNDiagram",
    "BPMNPlane",
    "BPMNShape",
    "BPMNEdge",
    "BPMNLabel",
    "Bounds",
    "waypoint",
    "BPMNLabelStyle",
    "Font",
    // shortcut: timer and condition expressions are dropped (the trigger type is kept);
    // keep them as `Node` data once someone edits executable models here.
    "timeDuration",
    "timeDate",
    "timeCycle",
    "condition",
];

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
    lane: Option<String>,
    in_ref: bool,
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
            Event::Text(t) if st.in_ref => {
                if let (Some(l), Ok(id)) = (&st.lane, t.xml_content(quick_xml::XmlVersion::Implicit1_0)) {
                    st.lane_of.insert(id.trim().to_string(), l.clone());
                }
            }
            Event::End(e) => match local(e.local_name()).as_str() {
                "process" => st.process = None,
                "subProcess" => {
                    st.subs.pop();
                }
                "lane" => st.lane = None,
                "flowNodeRef" => st.in_ref = false,
                "BPMNShape" => st.shape = None,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(st.finish())
}

impl Reading {
    fn open(&mut self, e: &BytesStart, empty: bool) {
        let tag = local(e.local_name());
        let id = attr(e, "id").unwrap_or_default();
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
                if self.lane.is_some() {
                    self.unsupported.insert("nested lanes".into());
                    return;
                }
                if let Some(p) = &self.process {
                    self.process_of.insert(id.clone(), p.clone());
                }
                self.d.lanes.push(Lane { id: id.clone(), name: attr(e, "name").unwrap_or_default(), pool: String::new() });
                if !empty {
                    self.lane = Some(id);
                }
            }
            "childLaneSet" => {
                self.unsupported.insert("nested lanes".into());
            }
            "flowNodeRef" => self.in_ref = !empty,
            "sequenceFlow" | "messageFlow" => self.d.flows.push(Flow {
                id,
                source: attr(e, "sourceRef").unwrap_or_default(),
                target: attr(e, "targetRef").unwrap_or_default(),
                name: attr(e, "name").unwrap_or_default(),
                message: tag == "messageFlow",
            }),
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
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" xmlns:di="http://www.omg.org/spec/DD/20100524/DI" id="Definitions_1" name="{}" targetNamespace="https://github.com/bpmn-craft" exporter="bpmn-craft" exporterVersion="{}">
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
            let lanes: Vec<&Lane> = d.lanes.iter().filter(|l| l.pool == p.id).collect();
            if !lanes.is_empty() {
                x += &format!("    <bpmn:laneSet id=\"LaneSet_{}\">\n", esc(&p.id));
                for l in lanes {
                    x += &format!("      <bpmn:lane id=\"{}\" name=\"{}\">\n", esc(&l.id), esc(&l.name));
                    for n in d.nodes.iter().filter(|n| n.parent.is_none() && n.lane.as_deref() == Some(&l.id)) {
                        x += &format!("        <bpmn:flowNodeRef>{}</bpmn:flowNodeRef>\n", esc(&n.id));
                    }
                    x += "      </bpmn:lane>\n";
                }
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

/// Writes the nodes directly inside `parent` (that pass `keep`) and the sequence flows that
/// start among them; subprocesses recurse.
fn scope(d: &Diagram, parent: Option<&str>, keep: &dyn Fn(&Node) -> bool, depth: usize, x: &mut String) {
    let ind = "  ".repeat(depth);
    let here: Vec<&Node> = d.nodes.iter().filter(|n| n.parent.as_deref() == parent && keep(n)).collect();
    for n in &here {
        let tag = n.kind.tag();
        x.push_str(&format!("{ind}<bpmn:{tag} id=\"{}\" name=\"{}\">\n", esc(&n.id), esc(&n.name)));
        for f in d.flows.iter().filter(|f| !f.message && f.target == n.id) {
            x.push_str(&format!("{ind}  <bpmn:incoming>{}</bpmn:incoming>\n", esc(&f.id)));
        }
        for f in d.flows.iter().filter(|f| !f.message && f.source == n.id) {
            x.push_str(&format!("{ind}  <bpmn:outgoing>{}</bpmn:outgoing>\n", esc(&f.id)));
        }
        if let Some(t) = n.event {
            x.push_str(&format!("{ind}  <bpmn:{} />\n", t.definition()));
        }
        if n.kind == Kind::SubProcess && depth < 34 {
            scope(d, Some(&n.id), &|_| true, depth + 1, x);
        }
        x.push_str(&format!("{ind}</bpmn:{tag}>\n"));
    }
    for f in d.flows.iter().filter(|f| !f.message && here.iter().any(|n| n.id == f.source)) {
        x.push_str(&format!(
            "{ind}<bpmn:sequenceFlow id=\"{}\" name=\"{}\" sourceRef=\"{}\" targetRef=\"{}\" />\n",
            esc(&f.id),
            esc(&f.name),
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

    #[test]
    fn data_objects_still_block_in_place_edits() {
        let xml =
            r#"<definitions><process id="p"><startEvent id="s"/><dataObjectReference id="d"/><endEvent id="e"/></process></definitions>"#;
        let d = parse(xml).unwrap();
        assert!(crate::ensure_editable(&d).is_err());
    }
}
