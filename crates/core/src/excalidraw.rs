//! Excalidraw scene JSON. Events are ellipses, gateways diamonds, tasks rounded rectangles,
//! flows bound arrows. The BPMN kind travels in each shape's `customData.bpmn`, which
//! Excalidraw keeps; a hand-drawn scene without it is read by shape.

use crate::{Diagram, Kind, Node};
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::collections::HashMap;

fn base(id: &str, typ: &str, x: f64, y: f64, w: f64, h: f64, seed: usize) -> Value {
    json!({
        "id": id, "type": typ, "x": x, "y": y, "width": w, "height": h, "angle": 0,
        "strokeColor": "#1e1e1e", "backgroundColor": "transparent", "fillStyle": "solid",
        "strokeWidth": 2, "strokeStyle": "solid", "roughness": 1, "opacity": 100,
        "groupIds": [], "frameId": null, "roundness": null, "seed": seed, "version": 1,
        "versionNonce": seed, "isDeleted": false, "boundElements": [], "updated": 1,
        "link": null, "locked": false
    })
}

fn text(id: &str, container: &str, s: &str, (x, y, w, h): (f64, f64, f64, f64), seed: usize) -> Value {
    let mut t = base(id, "text", x, y, w, h, seed);
    let m = t.as_object_mut().expect("object");
    for (k, v) in [
        ("text", json!(s)), ("originalText", json!(s)), ("fontSize", json!(16)), ("fontFamily", json!(1)),
        ("textAlign", json!("center")), ("verticalAlign", json!("middle")), ("containerId", json!(container)),
        ("lineHeight", json!(1.25)), ("autoResize", json!(true)),
    ] {
        m.insert(k.into(), v);
    }
    t
}

pub fn write(d: &Diagram) -> String {
    let mut els = Vec::new();
    let mut bound: HashMap<&str, Vec<Value>> = HashMap::new();
    for f in &d.flows {
        bound.entry(&f.source).or_default().push(json!({"id": f.id, "type": "arrow"}));
        bound.entry(&f.target).or_default().push(json!({"id": f.id, "type": "arrow"}));
    }
    for (i, n) in d.nodes.iter().enumerate() {
        let (w, h) = n.kind.size();
        let (x, y) = (n.x.unwrap_or(0.0), n.y.unwrap_or(0.0));
        let typ = if n.kind.is_event() { "ellipse" } else if n.kind.is_gateway() { "diamond" } else { "rectangle" };
        let mut s = base(&n.id, typ, x, y, w, h, i + 1);
        let mut b = bound.remove(n.id.as_str()).unwrap_or_default();
        if typ == "rectangle" {
            s["roundness"] = json!({"type": 3});
        }
        if n.kind == Kind::EndEvent {
            s["strokeWidth"] = json!(4);
        }
        s["customData"] = json!({"bpmn": n.kind.tag()});
        if !n.name.is_empty() {
            let tid = format!("{}_label", n.id);
            b.push(json!({"id": tid, "type": "text"}));
            // Events and gateways are small: put their label below the shape.
            if typ == "rectangle" {
                els.push(text(&tid, &n.id, &n.name, (x, y + h / 2.0 - 10.0, w, 20.0), 10_000 + i));
            } else {
                let mut t = text(&tid, "", &n.name, (x - 40.0, y + h + 4.0, w + 80.0, 20.0), 10_000 + i);
                t["containerId"] = Value::Null;
                t["customData"] = json!({"labelOf": n.id});
                els.push(t);
            }
        }
        s["boundElements"] = json!(b);
        els.push(s);
    }
    for (i, f) in d.flows.iter().enumerate() {
        let (Some(s), Some(t)) = (d.node(&f.source), d.node(&f.target)) else { continue };
        let ((sx, sy), (tx, ty)) = (s.center(), t.center());
        let (sx, tx) = (sx + s.kind.size().0 / 2.0, tx - t.kind.size().0 / 2.0);
        let mut a = base(&f.id, "arrow", sx, sy, (tx - sx).abs(), (ty - sy).abs(), 20_000 + i);
        let m = a.as_object_mut().expect("object");
        for (k, v) in [
            ("points", json!([[0, 0], [tx - sx, ty - sy]])), ("lastCommittedPoint", Value::Null),
            ("startBinding", json!({"elementId": f.source, "focus": 0, "gap": 1})),
            ("endBinding", json!({"elementId": f.target, "focus": 0, "gap": 1})),
            ("startArrowhead", Value::Null), ("endArrowhead", json!("arrow")), ("roundness", json!({"type": 2})),
        ] {
            m.insert(k.into(), v);
        }
        if !f.name.is_empty() {
            let tid = format!("{}_label", f.id);
            m.insert("boundElements".into(), json!([{"id": tid, "type": "text"}]));
            els.push(text(&tid, &f.id, &f.name, ((sx + tx) / 2.0 - 30.0, (sy + ty) / 2.0 - 10.0, 60.0, 20.0), 30_000 + i));
        }
        els.push(a);
    }
    serde_json::to_string_pretty(&json!({
        "type": "excalidraw", "version": 2, "source": "https://github.com/bpmn-craft",
        "elements": els, "appState": {"viewBackgroundColor": "#ffffff", "gridSize": null}, "files": {}
    }))
    .expect("serializable")
}

pub fn parse(text: &str) -> Result<Diagram> {
    let v: Value = serde_json::from_str(text)?;
    let Some(els) = v["elements"].as_array() else { bail!("not an Excalidraw scene: no `elements`") };
    let live = |e: &&Value| !e["isDeleted"].as_bool().unwrap_or(false);
    let s = |e: &Value, k: &str| e[k].as_str().unwrap_or_default().to_string();
    let mut d = Diagram::default();
    let mut labels: HashMap<String, String> = HashMap::new();
    for e in els.iter().filter(live).filter(|e| e["type"] == "text") {
        let owner = e["containerId"].as_str().or_else(|| e["customData"]["labelOf"].as_str());
        if let Some(c) = owner {
            labels.insert(c.into(), s(e, "originalText").trim().to_string());
        }
    }
    for e in els.iter().filter(live) {
        let typ = e["type"].as_str().unwrap_or_default();
        let kind = match (e["customData"]["bpmn"].as_str().and_then(Kind::from_tag), typ) {
            (Some(k), _) => k,
            (None, "ellipse") => Kind::StartEvent, // fixed up below by connectivity
            (None, "diamond") => Kind::ExclusiveGateway,
            (None, "rectangle") => Kind::Task,
            _ => continue,
        };
        let id = s(e, "id");
        d.nodes.push(Node { name: labels.get(&id).cloned().unwrap_or_default(), id, kind, x: e["x"].as_f64(), y: e["y"].as_f64() });
    }
    for e in els.iter().filter(live).filter(|e| e["type"] == "arrow") {
        let (Some(a), Some(b)) = (e["startBinding"]["elementId"].as_str(), e["endBinding"]["elementId"].as_str()) else { continue };
        if d.node(a).is_some() && d.node(b).is_some() {
            let id = s(e, "id");
            d.flows.push(crate::Flow { name: labels.get(&id).cloned().unwrap_or_default(), id, source: a.into(), target: b.into() });
        }
    }
    // Hand-drawn ellipses: start if nothing flows in, end if nothing flows out.
    if !els.iter().any(|e| e["customData"]["bpmn"].is_string()) {
        let flows = d.flows.clone();
        for n in d.nodes.iter_mut().filter(|n| n.kind == Kind::StartEvent) {
            let ins = flows.iter().any(|f| f.target == n.id);
            let outs = flows.iter().any(|f| f.source == n.id);
            n.kind = match (ins, outs) {
                (false, _) => Kind::StartEvent,
                (true, false) => Kind::EndEvent,
                (true, true) => Kind::IntermediateCatchEvent,
            };
        }
    }
    Ok(d)
}
