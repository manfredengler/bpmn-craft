//! Excalidraw scene JSON. Events are ellipses, gateways diamonds, tasks rounded rectangles,
//! flows bound arrows (message flows dashed), pools and lanes plain rectangles behind them.
//! The BPMN kind and membership travel in each shape's `customData`, which Excalidraw keeps;
//! a hand-drawn scene without it is read by shape.

use crate::{Diagram, Direction, Kind, Node};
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
        ("text", json!(s)),
        ("originalText", json!(s)),
        ("fontSize", json!(16)),
        ("fontFamily", json!(1)),
        ("textAlign", json!("center")),
        ("verticalAlign", json!("middle")),
        ("containerId", json!(container)),
        ("lineHeight", json!(1.25)),
        ("autoResize", json!(true)),
    ] {
        m.insert(k.into(), v);
    }
    t
}

/// What BPMN says about a node, for `customData`.
fn node_data(n: &crate::Node) -> Value {
    let mut cd = json!({"bpmn": n.kind.tag()});
    if let Some(t) = n.event {
        cd["event"] = json!(t.tag());
    }
    if !n.expr.is_empty() {
        cd["expr"] = json!(n.expr);
        cd["time"] = json!(n.time);
    }
    if !n.extras().is_empty() {
        cd["extra"] = json!(n.extras().join(" "));
    }
    cd
}

/// An arrow's start and end heads: a message flow starts with a dot, an association has heads
/// only where its direction points.
fn heads(f: &crate::Flow) -> (Value, Value) {
    let start = if f.message {
        json!("dot")
    } else if f.direction == Some(Direction::Both) {
        json!("arrow")
    } else {
        Value::Null
    };
    (start, if f.association && f.direction.is_none() { Value::Null } else { json!("arrow") })
}

fn flow_data(f: &crate::Flow) -> Value {
    json!({"message": f.message, "association": f.association, "condition": f.condition, "default": f.default, "direction": f.direction.map(Direction::tag)})
}

pub fn write(d: &Diagram) -> String {
    let mut els = Vec::new();
    let mut bound: HashMap<&str, Vec<Value>> = HashMap::new();
    for f in &d.flows {
        bound.entry(&f.source).or_default().push(json!({"id": f.id, "type": "arrow"}));
        bound.entry(&f.target).or_default().push(json!({"id": f.id, "type": "arrow"}));
    }
    // Pools and lanes first, so they sit behind everything; their names run up the header.
    let boxes = d.containers();
    for (j, (id, r)) in boxes.pools.iter().chain(&boxes.lanes).enumerate() {
        let lane = d.lane(id);
        let mut c = base(id, "rectangle", r.x, r.y, r.w, r.h, 40_000 + j);
        c["customData"] = match lane {
            Some(l) => json!({"bpmn": "lane", "pool": l.pool, "parent": l.parent}),
            None => json!({"bpmn": "participant"}),
        };
        let name = lane.map(|l| l.name.as_str()).or_else(|| d.pool(id).map(|p| p.name.as_str())).unwrap_or_default();
        if !name.is_empty() {
            let tid = format!("{id}_label");
            c["boundElements"] = json!([{"id": tid, "type": "text"}]);
            // Rotated a quarter turn about its centre so it reads bottom-up in the header strip.
            let (cx, cy) = (r.x + crate::geom::HEADER / 2.0, r.y + r.h / 2.0);
            let mut t = text(&tid, "", name, (cx - r.h / 2.0, cy - 10.0, r.h, 20.0), 50_000 + j);
            t["containerId"] = Value::Null;
            t["angle"] = json!(-std::f64::consts::FRAC_PI_2);
            t["customData"] = json!({"labelOf": id});
            els.push(t);
        }
        els.push(c);
    }
    for (i, n) in d.nodes.iter().enumerate() {
        let r = d.rect(n);
        let (x, y, w, h) = (r.x, r.y, r.w, r.h);
        let expanded = d.is_expanded(&n.id);
        let typ = if n.kind.is_event() {
            "ellipse"
        } else if n.kind.is_gateway() {
            "diamond"
        } else {
            "rectangle"
        };
        let mut s = base(&n.id, typ, x, y, w, h, i + 1);
        let mut b = bound.remove(n.id.as_str()).unwrap_or_default();
        if typ == "rectangle" {
            s["roundness"] = json!({"type": 3});
        }
        if n.kind == Kind::EndEvent {
            s["strokeWidth"] = json!(4);
        }
        if n.kind == Kind::Group || !n.interrupting {
            s["strokeStyle"] = json!("dashed");
        }
        let mut cd = node_data(n);
        for (k, v) in [("pool", &n.pool), ("lane", &n.lane), ("parent", &n.parent)] {
            if let Some(v) = v {
                cd[k] = json!(v);
            }
        }
        s["customData"] = cd;
        if !n.name.is_empty() {
            let tid = format!("{}_label", n.id);
            b.push(json!({"id": tid, "type": "text"}));
            if typ == "rectangle" && !expanded && w >= 100.0 {
                els.push(text(&tid, &n.id, &n.name, (x, y + h / 2.0 - 10.0, w, 20.0), 10_000 + i));
            } else {
                // Events and gateways are small: label below. An open subprocess: label on top.
                let at = if expanded { (x + 8.0, y + 4.0, w - 16.0, 20.0) } else { (x - 40.0, y + h + 4.0, w + 80.0, 20.0) };
                let mut t = text(&tid, "", &n.name, at, 10_000 + i);
                t["containerId"] = Value::Null;
                t["customData"] = json!({"labelOf": n.id});
                els.push(t);
            }
        }
        s["boundElements"] = json!(b);
        els.push(s);
    }
    for (i, f) in d.flows.iter().enumerate() {
        let Some(pts) = d.route_with(f, &boxes) else { continue };
        let (sx, sy) = pts[0];
        let (minx, maxx) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
        let (miny, maxy) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        let mut a = base(&f.id, "arrow", sx, sy, maxx - minx, maxy - miny, 20_000 + i);
        let m = a.as_object_mut().expect("object");
        let rel: Vec<Value> = pts.iter().map(|(x, y)| json!([x - sx, y - sy])).collect();
        let style = if f.association {
            "dotted"
        } else if f.message {
            "dashed"
        } else {
            "solid"
        };
        for (k, v) in [
            ("points", json!(rel)),
            ("lastCommittedPoint", Value::Null),
            ("startBinding", json!({"elementId": f.source, "focus": 0, "gap": 1})),
            ("endBinding", json!({"elementId": f.target, "focus": 0, "gap": 1})),
            ("startArrowhead", heads(f).0),
            ("endArrowhead", heads(f).1),
            ("roundness", Value::Null),
            ("elbowed", json!(!f.association)),
            ("strokeStyle", json!(style)),
            ("customData", flow_data(f)),
        ] {
            m.insert(k.into(), v);
        }
        if !f.name.is_empty() {
            let tid = format!("{}_label", f.id);
            m.insert("boundElements".into(), json!([{"id": tid, "type": "text"}]));
            let k = pts.len() / 2;
            let ((ax, ay), (bx, by)) = (pts[k - 1], pts[k]);
            els.push(text(&tid, &f.id, &f.name, ((ax + bx) / 2.0 - 30.0, (ay + by) / 2.0 - 10.0, 60.0, 20.0), 30_000 + i));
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
        let id = s(e, "id");
        let name = labels.get(&id).cloned().unwrap_or_default();
        match e["customData"]["bpmn"].as_str() {
            Some("participant") => {
                // Drawn sizes are the least the pool may be, as in BPMN files.
                let (w, h) = (e["width"].as_f64(), e["height"].as_f64());
                d.pools.push(crate::Pool { id, name, w, h, ..Default::default() });
                continue;
            }
            Some("lane") => {
                let parent = e["customData"]["parent"].as_str().map(String::from);
                let h = e["height"].as_f64();
                d.lanes.push(crate::Lane { id, name, pool: s(&e["customData"], "pool"), parent, h, ..Default::default() });
                continue;
            }
            _ => {}
        }
        let kind = match (e["customData"]["bpmn"].as_str().and_then(Kind::from_tag), typ) {
            (Some(k), _) => k,
            (None, "ellipse") => Kind::StartEvent, // fixed up below by connectivity
            (None, "diamond") => Kind::ExclusiveGateway,
            (None, "rectangle") => Kind::Task,
            _ => continue,
        };
        let mut n = Node::new(id, kind, name);
        (n.x, n.y) = (e["x"].as_f64(), e["y"].as_f64());
        let member = |k: &str| e["customData"][k].as_str().map(String::from);
        (n.pool, n.lane, n.parent) = (member("pool"), member("lane"), member("parent"));
        n.event = e["customData"]["event"].as_str().and_then(crate::Trigger::from_tag);
        n.expr = s(&e["customData"], "expr");
        n.time = serde_json::from_value(e["customData"]["time"].clone()).ok().flatten();
        s(&e["customData"], "extra").split_whitespace().for_each(|w| n.apply_extra(w));
        d.nodes.push(n);
    }
    for e in els.iter().filter(live).filter(|e| e["type"] == "arrow") {
        let (Some(a), Some(b)) = (e["startBinding"]["elementId"].as_str(), e["endBinding"]["elementId"].as_str()) else { continue };
        let message = e["customData"]["message"].as_bool().unwrap_or(e["strokeStyle"] == "dashed");
        let association = e["customData"]["association"].as_bool().unwrap_or(e["strokeStyle"] == "dotted");
        let end_ok = |x: &str| d.node(x).is_some() || (message && d.pool(x).is_some());
        if end_ok(a) && end_ok(b) {
            let id = s(e, "id");
            d.flows.push(crate::Flow {
                name: labels.get(&id).cloned().unwrap_or_default(),
                id,
                source: a.into(),
                target: b.into(),
                message,
                association,
                condition: s(&e["customData"], "condition"),
                default: e["customData"]["default"].as_bool().unwrap_or(false),
                direction: e["customData"]["direction"].as_str().and_then(Direction::from_tag),
                ..Default::default()
            });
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
