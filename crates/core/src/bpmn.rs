//! BPMN 2.0 XML: the interchange format Bizagi, Camunda, Flowable, Signavio and bpmn.io share.
//! Elements are matched by local name, so `bpmn:`, `bpmn2:` and unprefixed files all read.

use crate::{Diagram, Flow, Kind, Node};
use anyhow::{Context, Result};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;

/// Containers and decorations that carry no flow semantics of their own.
const IGNORED: &[&str] = &[
    "definitions", "process", "incoming", "outgoing", "documentation", "extensionElements",
    "conditionExpression", "BPMNDiagram", "BPMNPlane", "BPMNShape", "BPMNEdge", "BPMNLabel",
    "Bounds", "waypoint", "BPMNLabelStyle", "Font",
    // Event definitions refine an event we already model; losing them on export is noted.
    "messageEventDefinition", "timerEventDefinition", "signalEventDefinition",
    "errorEventDefinition", "terminateEventDefinition", "conditionalEventDefinition",
    "escalationEventDefinition", "compensateEventDefinition", "linkEventDefinition",
    "timeDuration", "timeDate", "timeCycle",
];

fn attr(e: &BytesStart, key: &str) -> Option<String> {
    e.attributes().flatten().find(|a| a.key.local_name().as_ref() == key.as_bytes()).and_then(|a| a.unescape_value().ok()).map(|v| v.into_owned())
}

pub fn parse(xml: &str) -> Result<Diagram> {
    let mut r = Reader::from_str(xml);
    let mut d = Diagram::default();
    let mut bounds: HashMap<String, (f64, f64)> = HashMap::new();
    let mut shape_of: Option<String> = None;
    let mut unsupported = std::collections::BTreeSet::new();
    let mut depth_in_sub = 0usize; // >0 while inside a subProcess body (children not modeled)

    loop {
        let (e, empty) = match r.read_event().context("invalid BPMN XML")? {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(e) => {
                let n = e.local_name();
                let tag = std::str::from_utf8(n.as_ref()).unwrap_or_default();
                if tag == "subProcess" && depth_in_sub > 0 {
                    depth_in_sub -= 1;
                }
                if tag == "BPMNShape" {
                    shape_of = None;
                }
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        let local = e.local_name();
        let tag = std::str::from_utf8(local.as_ref()).unwrap_or_default().to_string();
        if depth_in_sub > 0 {
            if !IGNORED.contains(&tag.as_str()) && !empty && tag == "subProcess" {
                depth_in_sub += 1;
            }
            if !IGNORED.contains(&tag.as_str()) {
                unsupported.insert("subProcess contents".to_string());
            }
            continue;
        }
        match tag.as_str() {
            "process" if d.name.is_empty() => d.name = attr(&e, "name").unwrap_or_default(),
            "sequenceFlow" => d.flows.push(Flow {
                id: attr(&e, "id").unwrap_or_default(),
                source: attr(&e, "sourceRef").unwrap_or_default(),
                target: attr(&e, "targetRef").unwrap_or_default(),
                name: attr(&e, "name").unwrap_or_default(),
            }),
            "BPMNShape" => shape_of = attr(&e, "bpmnElement"),
            "Bounds" => {
                if let Some(id) = shape_of.take() {
                    let num = |k| attr(&e, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                    bounds.insert(id, (num("x"), num("y")));
                }
            }
            t => {
                if let Some(kind) = Kind::from_tag(t) {
                    d.nodes.push(Node { id: attr(&e, "id").unwrap_or_default(), kind, name: attr(&e, "name").unwrap_or_default(), x: None, y: None });
                    if kind == Kind::SubProcess && !empty {
                        depth_in_sub = 1;
                    }
                } else if !IGNORED.contains(&t) {
                    unsupported.insert(t.to_string());
                }
            }
        }
    }
    for n in &mut d.nodes {
        if let Some(&(x, y)) = bounds.get(&n.id) {
            n.x = Some(x);
            n.y = Some(y);
        }
    }
    d.unsupported = unsupported.into_iter().collect();
    Ok(d)
}

fn esc(s: &str) -> String {
    quick_xml::escape::escape(s).into_owned()
}

pub fn write(d: &Diagram) -> String {
    let mut x = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" xmlns:di="http://www.omg.org/spec/DD/20100524/DI" id="Definitions_1" targetNamespace="https://github.com/bpmn-craft" exporter="bpmn-craft" exporterVersion="0.1.0">
"#,
    );
    x += &format!("  <bpmn:process id=\"Process_1\" name=\"{}\" isExecutable=\"false\">\n", esc(&d.name));
    for n in &d.nodes {
        let tag = n.kind.tag();
        let ins: Vec<_> = d.flows.iter().filter(|f| f.target == n.id).collect();
        let outs: Vec<_> = d.flows.iter().filter(|f| f.source == n.id).collect();
        x += &format!("    <bpmn:{tag} id=\"{}\" name=\"{}\">\n", esc(&n.id), esc(&n.name));
        for f in ins {
            x += &format!("      <bpmn:incoming>{}</bpmn:incoming>\n", esc(&f.id));
        }
        for f in outs {
            x += &format!("      <bpmn:outgoing>{}</bpmn:outgoing>\n", esc(&f.id));
        }
        x += &format!("    </bpmn:{tag}>\n");
    }
    for f in &d.flows {
        x += &format!(
            "    <bpmn:sequenceFlow id=\"{}\" name=\"{}\" sourceRef=\"{}\" targetRef=\"{}\" />\n",
            esc(&f.id), esc(&f.name), esc(&f.source), esc(&f.target)
        );
    }
    x += "  </bpmn:process>\n  <bpmndi:BPMNDiagram id=\"BPMNDiagram_1\">\n    <bpmndi:BPMNPlane id=\"BPMNPlane_1\" bpmnElement=\"Process_1\">\n";
    for n in &d.nodes {
        let (w, h) = n.kind.size();
        x += &format!(
            "      <bpmndi:BPMNShape id=\"{0}_di\" bpmnElement=\"{0}\"><dc:Bounds x=\"{1}\" y=\"{2}\" width=\"{w}\" height=\"{h}\" /></bpmndi:BPMNShape>\n",
            esc(&n.id), n.x.unwrap_or(0.0), n.y.unwrap_or(0.0)
        );
    }
    for f in &d.flows {
        let (Some(s), Some(t)) = (d.node(&f.source), d.node(&f.target)) else { continue };
        let ((sx, sy), (tx, ty)) = (s.center(), t.center());
        // Leave from the right edge, enter at the left edge, with an elbow if rows differ.
        let (sx, tx) = (sx + s.kind.size().0 / 2.0, tx - t.kind.size().0 / 2.0);
        let mid = (sx + tx) / 2.0;
        let pts = if (sy - ty).abs() < 1.0 { vec![(sx, sy), (tx, ty)] } else { vec![(sx, sy), (mid, sy), (mid, ty), (tx, ty)] };
        x += &format!("      <bpmndi:BPMNEdge id=\"{0}_di\" bpmnElement=\"{0}\">", esc(&f.id));
        for (px, py) in pts {
            x += &format!("<di:waypoint x=\"{px}\" y=\"{py}\" />");
        }
        x += "</bpmndi:BPMNEdge>\n";
    }
    x += "    </bpmndi:BPMNPlane>\n  </bpmndi:BPMNDiagram>\n</bpmn:definitions>\n";
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bizagi_style_prefixes_and_flags_lanes() {
        let xml = r#"<?xml version="1.0"?>
<definitions xmlns="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC">
  <collaboration id="c"><participant id="p" processRef="P1"/></collaboration>
  <process id="P1" name="Alta &amp; baja">
    <laneSet><lane id="l1" name="Ventas"/></laneSet>
    <startEvent id="s" name="Inicio"><timerEventDefinition/></startEvent>
    <task id="t" name="Revisar"/>
    <endEvent id="e"/>
    <sequenceFlow id="f1" sourceRef="s" targetRef="t"/>
    <sequenceFlow id="f2" sourceRef="t" targetRef="e"/>
  </process>
  <bpmndi:BPMNDiagram><bpmndi:BPMNPlane><bpmndi:BPMNShape bpmnElement="t"><dc:Bounds x="300" y="40" width="100" height="80"/></bpmndi:BPMNShape></bpmndi:BPMNPlane></bpmndi:BPMNDiagram>
</definitions>"#;
        let d = parse(xml).unwrap();
        assert_eq!(d.name, "Alta & baja");
        assert_eq!(d.nodes.len(), 3);
        assert_eq!(d.flows.len(), 2);
        assert_eq!(d.node("t").unwrap().x, Some(300.0));
        assert!(d.unsupported.iter().any(|u| u == "lane"), "{:?}", d.unsupported);
        assert!(crate::ensure_editable(&d).is_err());
    }

    #[test]
    fn subprocess_children_are_flagged_not_flattened() {
        let xml = r#"<definitions><process id="p"><startEvent id="s"/><subProcess id="sp"><task id="inner"/></subProcess><endEvent id="e"/></process></definitions>"#;
        let d = parse(xml).unwrap();
        assert!(d.node("inner").is_none());
        assert!(d.node("e").is_some());
        assert!(!d.unsupported.is_empty());
    }
}
