//! n8n workflow JSON. A BPMN process becomes a runnable skeleton: the start event a manual
//! trigger, exclusive/inclusive gateways `If` (2 ways) or `Switch` (more), everything else a
//! `No Op` placeholder to swap for a real node. The BPMN kind and id ride in each node's
//! `notes` (`bpmn:<kind>:<id> pool=… lane=… parent=…`), so a workflow exported here comes back
//! with its structure. n8n has no pools, lanes or message flows: pool and lane names and
//! message flows do not survive the trip.
//!
//! shortcut: parallel joins are plain No Op nodes, not `Merge`; flow labels are dropped. Upgrade
//! when someone executes generated workflows with real parallel branches.

use crate::{Diagram, Kind, Node, Trigger};
use anyhow::{Result, bail};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

fn node_type(k: Kind, outs: usize) -> (&'static str, f64, Value) {
    match k {
        Kind::StartEvent => ("n8n-nodes-base.manualTrigger", 1.0, json!({})),
        Kind::ExclusiveGateway | Kind::InclusiveGateway | Kind::ComplexGateway if outs > 2 => {
            ("n8n-nodes-base.switch", 3.0, json!({"mode": "expression", "numberOutputs": outs, "output": "={{ 0 }}"}))
        }
        Kind::ExclusiveGateway | Kind::InclusiveGateway | Kind::ComplexGateway => ("n8n-nodes-base.if", 2.0, json!({})),
        _ => ("n8n-nodes-base.noOp", 1.0, json!({})),
    }
}

pub fn write(d: &Diagram) -> String {
    // n8n links nodes by name, which must be unique and non-empty.
    let mut used = HashSet::new();
    let names: HashMap<&str, String> = d
        .nodes
        .iter()
        .map(|n| {
            let base = if n.name.is_empty() { n.id.clone() } else { n.name.clone() };
            let mut name = base.clone();
            let mut i = 2;
            while !used.insert(name.clone()) {
                name = format!("{base} {i}");
                i += 1;
            }
            (n.id.as_str(), name)
        })
        .collect();
    let mut nodes = Vec::new();
    let mut conns = Map::new();
    // n8n has nothing like data objects or annotations: they stay behind.
    for n in d.nodes.iter().filter(|n| !n.kind.is_artifact()) {
        let outs: Vec<_> = d.flows.iter().filter(|f| f.is_sequence() && f.source == n.id && d.node(&f.target).is_some()).collect();
        let (typ, ver, params) = if n.kind == Kind::StartEvent && n.event == Some(Trigger::Timer) {
            ("n8n-nodes-base.scheduleTrigger", 1.2, json!({}))
        } else {
            node_type(n.kind, outs.len())
        };
        nodes.push(json!({
            "parameters": params, "id": format!("bpmn-{}", n.id), "name": names[n.id.as_str()],
            "type": typ, "typeVersion": ver, "position": [n.x.unwrap_or(0.0), n.y.unwrap_or(0.0)],
            "notes": note(n, &names[n.id.as_str()]),
        }));
        if outs.is_empty() {
            continue;
        }
        let branching = typ != "n8n-nodes-base.noOp" && !typ.ends_with("Trigger");
        let link = |t: &str| json!({"node": names[t], "type": "main", "index": 0});
        let main: Vec<Value> = if branching {
            outs.iter().map(|f| json!([link(&f.target)])).collect()
        } else {
            vec![Value::Array(outs.iter().map(|f| link(&f.target)).collect())]
        };
        conns.insert(names[n.id.as_str()].clone(), json!({"main": main}));
    }
    serde_json::to_string_pretty(&json!({
        "name": if d.name.is_empty() { "BPMN process" } else { &d.name },
        "nodes": nodes, "connections": conns, "settings": {"executionOrder": "v1"}, "pinData": {},
    }))
    .expect("serializable")
}

fn note(n: &Node, shown: &str) -> String {
    let mut s = format!("bpmn:{}:{}", n.kind.tag(), n.id);
    if shown != n.name {
        // The n8n name had to be filled in or made unique: the real one is its first characters.
        s += &format!(" named={}", n.name.chars().count());
    }
    for (k, v) in [("pool", &n.pool), ("lane", &n.lane), ("parent", &n.parent)] {
        if let Some(v) = v {
            s += &format!(" {k}={v}");
        }
    }
    if let Some(t) = n.event {
        s += &format!(" event={}", t.tag());
    }
    for w in n.extras() {
        s += &format!(" {w}");
    }
    if !n.expr.is_empty() {
        // Last, since an expression may hold spaces (a cron line).
        s += &format!(" time={} expr={}", n.time_kind().tag(), n.expr);
    }
    s
}

/// Reads a `note` back: kind, id, and the pool, lane and parent it names.
fn read_note(s: &str) -> Option<(Node, Option<usize>)> {
    let s = s.strip_prefix("bpmn:")?;
    let (s, expr) = s.split_once(" expr=").unwrap_or((s, ""));
    let mut words = s.split_whitespace();
    let (k, id) = words.next()?.split_once(':')?;
    let mut n = Node::new(id, Kind::from_tag(k)?, "");
    n.expr = expr.trim().into();
    let mut named = None;
    for w in words {
        match w.split_once('=') {
            Some(("named", v)) => named = v.parse().ok(),
            Some(("pool", v)) => n.pool = Some(v.into()),
            Some(("lane", v)) => n.lane = Some(v.into()),
            Some(("parent", v)) => n.parent = Some(v.into()),
            Some(("event", v)) => n.event = Trigger::from_tag(v),
            Some(("time", v)) => n.time = crate::TimeKind::from_tag(v),
            _ => n.apply_extra(w),
        }
    }
    Some((n, named))
}

fn kind_of_foreign(typ: &str) -> Kind {
    let t = typ.to_ascii_lowercase();
    if t.contains("trigger") || t.ends_with(".webhook") || t.ends_with(".start") {
        Kind::StartEvent
    } else if t.ends_with(".if") || t.ends_with(".switch") || t.ends_with(".filter") {
        Kind::ExclusiveGateway
    } else if t.ends_with(".merge") {
        Kind::ParallelGateway
    } else if t.ends_with(".code") || t.ends_with(".function") || t.ends_with(".functionitem") {
        Kind::ScriptTask
    } else if t.ends_with(".wait") || t.ends_with(".form") {
        Kind::UserTask
    } else if t.ends_with(".noop") {
        Kind::Task
    } else {
        Kind::ServiceTask
    }
}

pub fn parse(text: &str) -> Result<Diagram> {
    let v: Value = serde_json::from_str(text)?;
    let Some(list) = v["nodes"].as_array() else { bail!("not an n8n workflow: no `nodes`") };
    let mut d = Diagram { name: v["name"].as_str().unwrap_or_default().into(), ..Default::default() };
    let mut id_of: HashMap<String, String> = HashMap::new();
    let mut foreign = false;
    for (i, n) in list.iter().enumerate() {
        let name = n["name"].as_str().unwrap_or_default().to_string();
        let typ = n["type"].as_str().unwrap_or_default();
        if typ == "n8n-nodes-base.stickyNote" {
            continue;
        }
        let (mut node, named) = n["notes"].as_str().and_then(read_note).unwrap_or_else(|| {
            foreign = true;
            let mut n = Node::new(format!("Node_{}", i + 1), kind_of_foreign(typ), "");
            n.event = typ.to_ascii_lowercase().ends_with(".scheduletrigger").then_some(Trigger::Timer);
            (n, None)
        });
        node.name = match named {
            Some(len) => name.chars().take(len).collect(),
            None => name.clone(),
        };
        (node.x, node.y) = (n["position"][0].as_f64(), n["position"][1].as_f64());
        // Recreate the pools and lanes the notes name; their names did not travel.
        if let Some(l) = &node.lane
            && d.lane(l).is_none()
        {
            let pool = node.pool.clone().unwrap_or_else(|| "Participant_1".into());
            d.lanes.push(crate::Lane { id: l.clone(), name: l.clone(), pool, parent: None, ..Default::default() });
        }
        for p in node.pool.iter().chain(d.lanes.iter().filter(|x| Some(&x.id) == node.lane.as_ref()).map(|x| &x.pool)) {
            if d.pool(p).is_none() {
                d.pools.push(crate::Pool { id: p.clone(), name: p.clone(), ..Default::default() });
            }
        }
        id_of.insert(name, node.id.clone());
        d.nodes.push(node);
    }
    let Some(conns) = v["connections"].as_object() else { return Ok(d) };
    for (from, c) in conns {
        let Some(src) = id_of.get(from).cloned() else { continue };
        for (out_idx, output) in c["main"].as_array().into_iter().flatten().enumerate() {
            for link in output.as_array().into_iter().flatten() {
                let Some(dst) = link["node"].as_str().and_then(|t| id_of.get(t)) else { continue };
                // An `If` node's first output is its true branch.
                let gw = d.node(&src).is_some_and(|n| n.kind.is_gateway()) && foreign;
                let label = match (gw, out_idx) {
                    (true, 0) => "true",
                    (true, 1) => "false",
                    _ => "",
                };
                d.add_flow(&src, &dst.clone(), label)?;
            }
        }
    }
    // n8n has no end nodes: give a foreign workflow one end event its last steps flow into.
    if foreign {
        let sinks: Vec<String> = d.nodes.iter().filter(|n| !d.flows.iter().any(|f| f.source == n.id)).map(|n| n.id.clone()).collect();
        if !sinks.is_empty() {
            let id = d.fresh_id("EndEvent");
            d.nodes.push(Node::new(id.clone(), Kind::EndEvent, "End"));
            for s in sinks {
                d.add_flow(&s, &id, "")?;
            }
        }
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_workflow_gets_start_branches_and_end() {
        let wf = r#"{"name":"Leads","nodes":[
          {"name":"Webhook","type":"n8n-nodes-base.webhook","position":[0,0]},
          {"name":"Good lead?","type":"n8n-nodes-base.if","position":[200,0]},
          {"name":"Add to CRM","type":"n8n-nodes-base.hubspot","position":[400,-100]},
          {"name":"Ignore","type":"n8n-nodes-base.noOp","position":[400,100]}],
          "connections":{"Webhook":{"main":[[{"node":"Good lead?","type":"main","index":0}]]},
                         "Good lead?":{"main":[[{"node":"Add to CRM","type":"main","index":0}],[{"node":"Ignore","type":"main","index":0}]]}}}"#;
        let d = parse(wf).unwrap();
        assert!(d.validate().is_empty(), "{:?}", d.validate());
        assert!(d.flows.iter().any(|f| f.name == "false"));
    }

    #[test]
    fn wide_gateway_becomes_switch_with_one_output_per_branch() {
        let mut d = crate::tests::sample();
        let gw = "gw";
        d.nodes.push(Node::new("third", Kind::Task, "Third"));
        d.add_flow(gw, "third", "").unwrap();
        let v: Value = serde_json::from_str(&write(&d)).unwrap();
        let sw = v["nodes"].as_array().unwrap().iter().find(|n| n["type"] == "n8n-nodes-base.switch").unwrap();
        assert_eq!(v["connections"][sw["name"].as_str().unwrap()]["main"].as_array().unwrap().len(), 3);
    }
}
