//! n8n workflow JSON. A BPMN process becomes a runnable skeleton: the start event a manual
//! trigger (a timer start a schedule trigger), a gateway with two ways `If`, with more a
//! `Switch`, a parallel join `Merge`, everything else a `No Op` placeholder to swap for a real
//! node. An expanded subprocess runs its contents: it leads into its start event, and its end
//! events lead on to what follows it.
//!
//! Nothing is lost on the way back: each node's `notes` carry its BPMN kind, id and details
//! (`bpmn:<kind>:<id> pool=… lane=… flow=…`), and pools, lanes, data, annotations and groups
//! become sticky notes, which n8n shows as boxes on the canvas. Flows ride in the notes of the
//! element they start from: a sequence flow counts only while n8n still connects its ends, so
//! one deleted in n8n stays deleted; message flows and associations, which n8n has no line for,
//! always come back. A workflow made in n8n itself reads as a process too: triggers start it,
//! `If`/`Switch` branch it, sticky notes become annotations and an end event closes it.

use crate::{Diagram, Direction, Flow, Kind, Node, Trigger, word_dec, word_enc};
use anyhow::{Result, bail};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

const STICKY: &str = "n8n-nodes-base.stickyNote";

/// The n8n node type, version and parameters for a flow node with `ins` incoming and `outs`
/// outgoing sequence flows.
fn node_type(n: &Node, ins: usize, outs: usize) -> (&'static str, f64, Value) {
    match n.kind {
        Kind::StartEvent if n.parent.is_some() => ("n8n-nodes-base.noOp", 1.0, json!({})),
        Kind::StartEvent if n.event == Some(Trigger::Timer) => ("n8n-nodes-base.scheduleTrigger", 1.2, json!({})),
        Kind::StartEvent => ("n8n-nodes-base.manualTrigger", 1.0, json!({})),
        Kind::ExclusiveGateway | Kind::InclusiveGateway | Kind::ComplexGateway if outs > 2 => {
            ("n8n-nodes-base.switch", 3.0, json!({"mode": "expression", "numberOutputs": outs, "output": "={{ 0 }}"}))
        }
        Kind::ExclusiveGateway | Kind::InclusiveGateway | Kind::ComplexGateway if outs == 2 => ("n8n-nodes-base.if", 2.0, json!({})),
        Kind::ParallelGateway if ins > 1 => ("n8n-nodes-base.merge", 3.0, json!({"numberInputs": ins})),
        _ => ("n8n-nodes-base.noOp", 1.0, json!({})),
    }
}

/// The n8n node a node was read from, if any.
fn blob(n: &Node) -> Option<Map<String, Value>> {
    serde_json::from_str::<Value>(&n.n8n).ok().and_then(|v| v.as_object().cloned())
}

fn subnodes(n: &Node) -> Vec<Value> {
    blob(n).and_then(|b| b.get("_subnodes").and_then(Value::as_array).cloned()).unwrap_or_default()
}

/// The n8n type a node goes out as: its own, or the placeholder for its kind.
fn type_of(d: &Diagram, n: &Node) -> String {
    if let Some(t) = blob(n).and_then(|b| b.get("type").and_then(Value::as_str).map(String::from)) {
        return t;
    }
    let count = |into: bool| d.flows.iter().filter(|f| runs(f, d) && if into { f.target == n.id } else { f.source == n.id }).count();
    node_type(n, count(true), count(false)).0.into()
}

/// A free-text field of a `flow=` word, whose fields are split by commas.
fn fenc(v: &str) -> String {
    word_enc(v).replace(',', "%2C")
}

fn fdec(v: &str) -> String {
    word_dec(&v.replace("%2C", ","))
}

/// `flow=<order>,<id>,<target>,<s|m|a>,<name>,<condition>,<default>,<direction>`.
fn flow_word(i: usize, f: &Flow) -> String {
    let k = if f.message {
        "m"
    } else if f.association {
        "a"
    } else {
        "s"
    };
    let dir = f.direction.map_or("", Direction::tag);
    format!("flow={i},{},{},{k},{},{},{},{dir}", fenc(&f.id), fenc(&f.target), fenc(&f.name), fenc(&f.condition), u8::from(f.default))
}

fn read_flow(source: &str, v: &str) -> Option<(usize, Flow)> {
    let p: Vec<&str> = v.split(',').collect();
    let [i, id, target, k, name, cond, default, dir] = p[..] else { return None };
    let f = Flow {
        id: fdec(id),
        source: source.into(),
        target: fdec(target),
        name: fdec(name),
        message: k == "m",
        association: k == "a",
        condition: fdec(cond),
        default: default == "1",
        direction: Direction::from_tag(dir),
        ..Default::default()
    };
    Some((i.parse().ok()?, f))
}

/// Unique, non-empty n8n names for every node, pool and lane: n8n links nodes by name.
fn n8n_names(d: &Diagram) -> HashMap<String, String> {
    // AI sub-nodes keep their own names, which their links use.
    let mut used: HashSet<String> =
        d.nodes.iter().flat_map(|n| subnodes(n).into_iter().filter_map(|s| s["name"].as_str().map(String::from))).collect();
    // A sticky note's name is not shown; its text is: data and annotations go by id (or the
    // name n8n gave it).
    let sticky_name =
        |n: &Node| blob(n).and_then(|b| b.get("name").and_then(Value::as_str).map(String::from)).unwrap_or_else(|| n.id.clone());
    // n8n's own spacing around a name, which other formats trim.
    let spaced = |n: &Node| {
        blob(n)
            .and_then(|b| b.get("name").and_then(Value::as_str).map(String::from))
            .filter(|s| s.trim() == n.name.trim())
            .unwrap_or_else(|| n.name.clone())
    };
    let nodes: Vec<(String, String)> =
        d.nodes.iter().map(|n| (n.id.clone(), if n.kind.is_artifact() { sticky_name(n) } else { spaced(n) })).collect();
    let all =
        d.pools.iter().map(|p| (p.id.clone(), p.name.clone())).chain(d.lanes.iter().map(|l| (l.id.clone(), l.name.clone()))).chain(nodes);
    all.map(|(id, name)| {
        let base = if name.trim().is_empty() { id.clone() } else { name.clone() };
        let mut shown = base.clone();
        let mut i = 2;
        while !used.insert(shown.clone()) {
            shown = format!("{base} {i}");
            i += 1;
        }
        (id, shown)
    })
    .collect()
}

/// `named=` when the n8n name had to be filled in or made unique: the real name is its first characters.
fn named(real: &str, shown: &str) -> String {
    if shown == real { String::new() } else { format!(" named={}", real.chars().count()) }
}

/// A whole number as an integer, as n8n writes it.
fn num(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 { json!(v as i64) } else { json!(v) }
}

fn sticky(name: &str, content: &str, (x, y, w, h): (f64, f64, f64, f64), notes: String) -> Value {
    json!({
        "parameters": {"content": content, "width": num(w.max(150.0)), "height": num(h.max(80.0))},
        "id": format!("bpmn-{name}"), "name": name, "type": STICKY, "typeVersion": 1, "position": [num(x), num(y)], "notes": notes,
    })
}

/// The sequence flows that run through n8n connections.
fn runs(f: &Flow, d: &Diagram) -> bool {
    f.is_sequence() && d.node(&f.source).is_some() && d.node(&f.target).is_some()
}

pub fn write(d: &Diagram) -> String {
    let names = n8n_names(d);
    let mut words: HashMap<&str, Vec<String>> = HashMap::new();
    for (i, f) in d.flows.iter().enumerate() {
        words.entry(f.source.as_str()).or_default().push(flow_word(i, f));
    }
    let flows_of = |id: &str| words.get(id).map(|w| format!(" {}", w.join(" "))).unwrap_or_default();
    let boxes = d.containers();
    let mut nodes = Vec::new();
    for p in &d.pools {
        let r = boxes.get(&p.id).unwrap_or_default();
        let mut note = format!("bpmn:participant:{}{}", p.id, named(&p.name, &names[&p.id]));
        for (k, v) in [("w", p.w), ("h", p.h)] {
            if let Some(v) = v {
                note += &format!(" {k}={v}");
            }
        }
        note += &flows_of(&p.id);
        nodes.push(sticky(&names[&p.id], &format!("## {}", p.name), (r.x, r.y, r.w, r.h), note));
    }
    for l in &d.lanes {
        let r = boxes.get(&l.id).unwrap_or_default();
        let mut note = format!("bpmn:lane:{}{} pool={}", l.id, named(&l.name, &names[&l.id]), l.pool);
        if let Some(p) = &l.parent {
            note += &format!(" parent={p}");
        }
        if let Some(h) = l.h {
            note += &format!(" h={h}");
        }
        nodes.push(sticky(&names[&l.id], &format!("### {}", l.name), (r.x, r.y, r.w, r.h), note));
    }
    let mut conns = Map::new();
    for n in &d.nodes {
        if n.kind.is_artifact() {
            let r = d.rect(n);
            let mut st = sticky(&names[&n.id], &n.name, (r.x, r.y, r.w, r.h), note(n, &flows_of(&n.id)));
            // One read from n8n keeps its size and color; the text is the element's name.
            if let (Some(mut b), Some(o)) = (blob(n), st.as_object_mut()) {
                b.remove("name");
                // Formats that trim text keep n8n's own spacing when the words are the same.
                if let Some(p) = b.get_mut("parameters").and_then(Value::as_object_mut)
                    && p.get("content").and_then(Value::as_str).unwrap_or_default().trim() != n.name.trim()
                {
                    p.insert("content".into(), json!(n.name));
                }
                o.extend(b);
            }
            nodes.push(st);
            continue;
        }
        let note = note(n, &format!("{}{}", named(&n.name, &names[&n.id]), flows_of(&n.id)));
        let (x, y) = (n.x.unwrap_or(0.0), n.y.unwrap_or(0.0));
        let mut out = match blob(n) {
            Some(b) => b,
            None => {
                let ins = d.flows.iter().filter(|f| runs(f, d) && f.target == n.id).count();
                let outs = d.flows.iter().filter(|f| runs(f, d) && f.source == n.id).count();
                let (typ, ver, params) = node_type(n, ins, outs);
                let v = json!({"parameters": params, "id": format!("bpmn-{}", n.id), "type": typ, "typeVersion": num(ver)});
                v.as_object().cloned().unwrap_or_default()
            }
        };
        // What only bpmn-craft reads (sub-nodes, outputs and inputs) stays out of n8n.
        out.retain(|k, _| !k.starts_with('_'));
        out.insert("name".into(), json!(names[&n.id]));
        out.insert("position".into(), json!([num(x), num(y)]));
        out.insert("notes".into(), json!(note));
        nodes.push(Value::Object(out));
        for mut sub in subnodes(n) {
            if let Some(o) = sub.as_object_mut() {
                let (dx, dy) =
                    (o.remove("_dx").and_then(|v| v.as_f64()).unwrap_or(0.0), o.remove("_dy").and_then(|v| v.as_f64()).unwrap_or(0.0));
                o.insert("position".into(), json!([num(x + dx), num(y + dy)]));
            }
            nodes.push(sub);
        }
    }
    for n in d.nodes.iter().filter(|n| !n.kind.is_artifact()) {
        let main = outputs(d, n, &names);
        if !main.is_empty() {
            conns.insert(names[&n.id].clone(), json!({"main": main}));
        }
        sublinks(n, &names[&n.id], &mut conns);
    }
    serde_json::to_string_pretty(&json!({
        "name": if d.name.is_empty() { "BPMN process" } else { &d.name },
        "nodes": nodes, "connections": conns, "settings": {"executionOrder": "v1"}, "pinData": {},
    }))
    .expect("serializable")
}

/// The links of a node's AI sub-nodes (model, memory, tools…), as n8n had them.
fn sublinks(n: &Node, host: &str, conns: &mut Map<String, Value>) {
    let Some(links) = blob(n).and_then(|b| b.get("_sublinks").and_then(Value::as_array).cloned()) else { return };
    for l in links {
        let (Some(from), Some(typ)) = (l["from"].as_str(), l["type"].as_str()) else { continue };
        let to = l["to"].as_str().filter(|t| !t.is_empty()).unwrap_or(host);
        let out = l["out"].as_u64().unwrap_or(0) as usize;
        let entry = conns.entry(from.to_string()).or_insert_with(|| json!({}));
        let Some(outs) = entry.as_object_mut().map(|o| o.entry(typ.to_string()).or_insert_with(|| json!([]))) else { continue };
        let Some(outs) = outs.as_array_mut() else { continue };
        while outs.len() <= out {
            outs.push(json!([]));
        }
        if let Some(slot) = outs[out].as_array_mut() {
            slot.push(json!({"node": to, "type": typ, "index": l["index"].as_u64().unwrap_or(0)}));
        }
    }
}

/// What runs after a subprocess: its end events, when it has a start event to run into.
fn runs_inside<'a>(d: &'a Diagram, n: &'a Node) -> Option<(Vec<&'a Node>, Vec<&'a Node>)> {
    if !n.kind.is_subprocess() || n.kind == Kind::EventSubProcess {
        return None;
    }
    let kids: Vec<&Node> = d.children(&n.id).collect();
    let starts: Vec<&Node> = kids.iter().copied().filter(|k| k.kind == Kind::StartEvent).collect();
    let ends: Vec<&Node> = kids.iter().copied().filter(|k| k.kind == Kind::EndEvent).collect();
    (!starts.is_empty() && !ends.is_empty()).then_some((starts, ends))
}

/// A node's n8n outputs: one per way out of a branching node, otherwise one with every link.
fn outputs(d: &Diagram, n: &Node, names: &HashMap<String, String>) -> Vec<Value> {
    let link = |t: &str| {
        // A merge takes each incoming flow on its own input.
        let ins: Vec<&Flow> = d.flows.iter().filter(|f| runs(f, d) && f.target == t).collect();
        let was: Option<u64> = d.node(t).and_then(blob).and_then(|b| {
            let ins: Vec<(String, u64)> = serde_json::from_value(b.get("_ins")?.clone()).ok()?;
            ins.into_iter().find(|(s, _)| *s == n.id).map(|(_, k)| k)
        });
        let index = match was {
            Some(k) => k as usize,
            None if d.node(t).is_some_and(|t| type_of(d, t).ends_with(".merge")) => ins.iter().position(|f| f.source == n.id).unwrap_or(0),
            None => 0,
        };
        json!({"node": names[t], "type": "main", "index": index})
    };
    let own = |id: &str| -> Vec<&str> { d.flows.iter().filter(|f| runs(f, d) && f.source == id).map(|f| f.target.as_str()).collect() };
    let mut targets = own(&n.id);
    // A subprocess runs into its start events; its outgoing flows leave from its end events.
    if let Some((starts, _)) = runs_inside(d, n) {
        targets = starts.iter().map(|s| s.id.as_str()).collect();
    }
    if n.kind == Kind::EndEvent
        && let Some(p) = n.parent.as_deref().and_then(|p| d.node(p))
        && runs_inside(d, p).is_some()
    {
        targets.extend(own(&p.id));
    }
    if targets.is_empty() {
        return Vec::new();
    }
    let b = blob(n);
    let typ = match b.as_ref().and_then(|b| b.get("type").and_then(Value::as_str).map(String::from)) {
        Some(t) => t,
        None => node_type(n, 0, targets.len()).0.into(),
    };
    let branching = typ.ends_with(".if") || typ.ends_with(".switch");
    // A node read from n8n puts each target back on the output it came from (an `If`'s false
    // branch, a loop's "done"); new ones go on a new output if it branches, else on the first.
    let was: Vec<Vec<String>> = b.and_then(|b| b.get("_outs").cloned()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    let mut outs: Vec<Vec<Value>> = vec![Vec::new(); was.len()];
    let mut taken: Vec<(usize, &str)> = Vec::new();
    for t in targets {
        // The same target may hang from several outputs (a `Switch`): each flow takes the next.
        match (0..was.len()).find(|&k| was[k].iter().any(|x| x == t) && !taken.contains(&(k, t))) {
            Some(k) => {
                taken.push((k, t));
                outs[k].push(link(t));
            }
            None if branching || outs.is_empty() => outs.push(vec![link(t)]),
            None => outs[0].push(link(t)),
        }
    }
    outs.into_iter().map(Value::from).collect()
}

/// A node's notes; `more` goes before the expression, which is last as it may hold spaces.
fn note(n: &Node, more: &str) -> String {
    let mut s = format!("bpmn:{}:{}", n.kind.tag(), n.id);
    for (k, v) in [("pool", &n.pool), ("lane", &n.lane), ("parent", &n.parent)] {
        if let Some(v) = v {
            s += &format!(" {k}={v}");
        }
    }
    if let Some(t) = n.event {
        s += &format!(" event={}", t.tag());
    }
    if n.x.is_none() || n.y.is_none() {
        s += " unplaced";
    }
    for w in n.extras().into_iter().filter(|w| !w.starts_with("n8n=")) {
        s += &format!(" {w}");
    }
    if let Some(t) = n.time {
        s += &format!(" time={}", t.tag());
    }
    s += more;
    if !n.expr.is_empty() {
        s += &format!(" expr={}", n.expr);
    }
    s
}

/// What a sticky note or node's `notes` say.
enum Said {
    Pool(crate::Pool),
    Lane(crate::Lane),
    Node(Box<Node>),
}

/// A `notes` text read back.
struct Note {
    said: Said,
    /// How many characters of the n8n name are the real name.
    named: Option<usize>,
    flows: Vec<(usize, Flow)>,
    unplaced: bool,
}

fn read_note(s: &str) -> Option<Note> {
    let s = s.strip_prefix("bpmn:")?;
    let (s, expr) = s.split_once(" expr=").unwrap_or((s, ""));
    let mut words = s.split_whitespace();
    let (k, id) = words.next()?.split_once(':')?;
    let mut said = match k {
        "participant" => Said::Pool(crate::Pool { id: id.into(), ..Default::default() }),
        "lane" => Said::Lane(crate::Lane { id: id.into(), ..Default::default() }),
        _ => {
            let mut n = Node::new(id, Kind::from_tag(k)?, "");
            n.expr = expr.trim().into();
            Said::Node(Box::new(n))
        }
    };
    let (mut named, mut flows, mut unplaced) = (None, Vec::new(), false);
    for w in words {
        let (key, v) = w.split_once('=').unwrap_or((w, ""));
        match (&mut said, key) {
            (_, "named") => named = v.parse().ok(),
            (_, "flow") => flows.extend(read_flow(id, v)),
            (_, "unplaced") => unplaced = true,
            (Said::Pool(p), "w") => p.w = v.parse().ok(),
            (Said::Pool(p), "h") => p.h = v.parse().ok(),
            (Said::Lane(l), "h") => l.h = v.parse().ok(),
            (Said::Lane(l), "pool") => l.pool = v.into(),
            (Said::Lane(l), "parent") => l.parent = Some(v.into()),
            (Said::Node(n), "pool") => n.pool = Some(v.into()),
            (Said::Node(n), "lane") => n.lane = Some(v.into()),
            (Said::Node(n), "parent") => n.parent = Some(v.into()),
            (Said::Node(n), "event") => n.event = Trigger::from_tag(v),
            (Said::Node(n), "time") => n.time = crate::TimeKind::from_tag(v),
            (Said::Node(n), _) => n.apply_extra(w),
            _ => {}
        }
    }
    Some(Note { said, named, flows, unplaced })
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

/// An element read from the workflow, before flows: the n8n name links point at.
struct Read {
    d: Diagram,
    id_of: HashMap<String, String>,
    flows: Vec<(usize, Flow)>,
    foreign: bool,
}

/// What an n8n node is, as kept in `Node::n8n`: everything but its name, place and notes.
fn keep(n: &Value) -> Map<String, Value> {
    let mut o = n.as_object().cloned().unwrap_or_default();
    for k in ["position", "notes"] {
        o.remove(k);
    }
    // The name is the element's; only spacing other formats would trim is worth keeping.
    if o.get("name").and_then(Value::as_str).is_some_and(|s| s.trim() == s) {
        o.remove("name");
    }
    o
}

fn read_nodes(v: &Value, list: &[Value], skip: &HashSet<&str>) -> Read {
    let mut r = Read {
        d: Diagram { name: v["name"].as_str().unwrap_or_default().into(), ..Default::default() },
        id_of: HashMap::new(),
        flows: Vec::new(),
        foreign: false,
    };
    // Pools and lanes first, so nodes find the lanes their notes name.
    let (boxes, rest): (Vec<&Value>, Vec<&Value>) =
        list.iter().partition(|n| n["notes"].as_str().is_some_and(|s| s.starts_with("bpmn:participant:") || s.starts_with("bpmn:lane:")));
    for (i, n) in boxes.into_iter().chain(rest).enumerate() {
        let shown = n["name"].as_str().unwrap_or_default().to_string();
        if skip.contains(shown.as_str()) {
            continue;
        }
        let typ = n["type"].as_str().unwrap_or_default();
        let real = |named: Option<usize>| named.map_or(shown.clone(), |len| shown.chars().take(len).collect());
        let at = (n["position"][0].as_f64(), n["position"][1].as_f64());
        let Some(note) = n["notes"].as_str().and_then(read_note) else {
            r.foreign = true;
            let node = if typ == STICKY {
                // Someone's sticky note: an annotation with its text.
                let mut a =
                    Node::new(format!("Note_{}", i + 1), Kind::TextAnnotation, n["parameters"]["content"].as_str().unwrap_or_default());
                (a.x, a.y) = at;
                let mut b = keep(n);
                b.insert("name".into(), json!(shown));
                a.n8n = Value::Object(b).to_string();
                a
            } else {
                let mut node = Node::new(format!("Node_{}", i + 1), kind_of_foreign(typ), shown.clone());
                node.event = typ.to_ascii_lowercase().ends_with(".scheduletrigger").then_some(Trigger::Timer);
                (node.x, node.y) = at;
                node.n8n = Value::Object(keep(n)).to_string();
                node
            };
            r.id_of.insert(shown.clone(), node.id.clone());
            r.d.nodes.push(node);
            continue;
        };
        r.flows.extend(note.flows);
        let id = match note.said {
            Said::Pool(mut p) => {
                p.name = real(note.named);
                r.d.pools.push(p);
                r.d.pools.last().map(|p| p.id.clone())
            }
            Said::Lane(mut l) => {
                l.name = real(note.named);
                r.d.lanes.push(l);
                r.d.lanes.last().map(|l| l.id.clone())
            }
            Said::Node(mut node) => {
                node.name = real(note.named);
                if typ == STICKY {
                    node.name = n["parameters"]["content"].as_str().unwrap_or_default().into();
                } else {
                    node.n8n = Value::Object(keep(n)).to_string();
                }
                if !note.unplaced {
                    (node.x, node.y) = at;
                }
                r.d.nodes.push(*node);
                r.d.nodes.last().map(|n| n.id.clone())
            }
        };
        r.id_of.insert(shown, id.unwrap_or_default());
    }
    // Pools and lanes the notes name but no sticky note brought (deleted in n8n): by id.
    let named_lanes: Vec<(String, Option<String>)> = r.d.nodes.iter().filter_map(|n| n.lane.clone().map(|l| (l, n.pool.clone()))).collect();
    for (l, pool) in named_lanes {
        if r.d.lane(&l).is_none() {
            let pool = pool.unwrap_or_else(|| "Participant_1".into());
            r.d.lanes.push(crate::Lane { id: l.clone(), name: l, pool, ..Default::default() });
        }
    }
    let pools: Vec<String> = r.d.nodes.iter().filter_map(|n| n.pool.clone()).chain(r.d.lanes.iter().map(|l| l.pool.clone())).collect();
    for p in pools {
        if r.d.pool(&p).is_none() {
            r.d.pools.push(crate::Pool { id: p.clone(), name: p, ..Default::default() });
        }
    }
    r
}

/// One n8n connection of any type (`main`, or an AI one such as `ai_languageModel`).
struct Link {
    from: String,
    typ: String,
    out: usize,
    to: String,
    index: u64,
}

fn raw_links(v: &Value) -> Vec<Link> {
    let mut out = Vec::new();
    for (from, c) in v["connections"].as_object().into_iter().flatten() {
        for (typ, outputs) in c.as_object().into_iter().flatten() {
            for (k, output) in outputs.as_array().into_iter().flatten().enumerate() {
                for link in output.as_array().into_iter().flatten() {
                    if let Some(to) = link["node"].as_str() {
                        let index = link["index"].as_u64().unwrap_or(0);
                        out.push(Link { from: from.clone(), typ: typ.clone(), out: k, to: to.into(), index });
                    }
                }
            }
        }
    }
    out
}

/// AI sub-nodes (models, memories, tools: nodes whose links are all of an AI type), each with
/// the node it ultimately serves. They fold into that node instead of becoming BPMN elements.
fn hosts(links: &[Link]) -> HashMap<String, String> {
    let sub = |name: &str| {
        let mine: Vec<&Link> = links.iter().filter(|l| l.from == name).collect();
        !mine.is_empty() && mine.iter().all(|l| l.typ != "main")
    };
    let mut out = HashMap::new();
    for l in links.iter().filter(|l| sub(&l.from)) {
        let mut host = l.to.clone();
        for _ in 0..16 {
            match links.iter().find(|x| x.from == host && sub(&host)) {
                Some(next) => host = next.to.clone(),
                None => break,
            }
        }
        out.entry(l.from.clone()).or_insert(host);
    }
    out
}

/// Puts each AI sub-node, and the links among them, into its host's `n8n`.
fn fold_subnodes(d: &mut Diagram, list: &[Value], links: &[Link], hosts: &HashMap<String, String>, id_of: &HashMap<String, String>) {
    let by_name: HashMap<&str, &Value> = list.iter().filter_map(|n| Some((n["name"].as_str()?, n))).collect();
    for n in &mut d.nodes {
        let Some(host) = id_of.iter().find(|(_, id)| **id == n.id).map(|(name, _)| name.clone()) else { continue };
        let mine: Vec<&String> = hosts.iter().filter(|(_, h)| **h == host).map(|(s, _)| s).collect();
        if mine.is_empty() {
            continue;
        }
        let at = |v: &Value| (v["position"][0].as_f64().unwrap_or(0.0), v["position"][1].as_f64().unwrap_or(0.0));
        let (hx, hy) = (n.x.unwrap_or(0.0), n.y.unwrap_or(0.0));
        let mut subs: Vec<Value> = mine
            .iter()
            .filter_map(|s| by_name.get(s.as_str()))
            .map(|v| {
                let (x, y) = at(v);
                let mut o = v.as_object().cloned().unwrap_or_default();
                o.remove("position");
                o.insert("_dx".into(), json!(x - hx));
                o.insert("_dy".into(), json!(y - hy));
                Value::Object(o)
            })
            .collect();
        subs.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        let sublinks: Vec<Value> = links
            .iter()
            .filter(|l| mine.contains(&&l.from))
            .map(|l| json!({"from": l.from, "type": l.typ, "out": l.out, "to": if l.to == host { "" } else { l.to.as_str() }, "index": l.index}))
            .collect();
        let mut b = blob(n).unwrap_or_default();
        b.insert("_subnodes".into(), Value::Array(subs));
        b.insert("_sublinks".into(), Value::Array(sublinks));
        n.n8n = Value::Object(b).to_string();
    }
}

/// Keeps, for a node read from n8n, which output each target hung from, and drops what is
/// only the placeholder this writer would make anyway (a workflow it exported comes back
/// with nothing extra).
fn record_outputs(d: &mut Diagram, links: &[(String, String, usize, u64)]) {
    for i in 0..d.nodes.len() {
        let n = &d.nodes[i];
        let Some(mut b) = blob(n) else { continue };
        let plain = {
            let mut probe = n.clone();
            probe.n8n.clear();
            let ins = d.flows.iter().filter(|f| runs(f, d) && f.target == n.id).count();
            let outs = d.flows.iter().filter(|f| runs(f, d) && f.source == n.id).count();
            let (typ, ver, params) = node_type(&probe, ins, outs);
            json!({"parameters": params, "id": format!("bpmn-{}", n.id), "type": typ, "typeVersion": num(ver)})
        };
        if Value::Object(b.clone()) == plain {
            d.nodes[i].n8n.clear();
            continue;
        }
        let mut outs: Vec<Vec<String>> = Vec::new();
        for (_, t, k, _) in links.iter().filter(|l| l.0 == n.id) {
            while outs.len() <= *k {
                outs.push(Vec::new());
            }
            outs[*k].push(t.clone());
        }
        if !outs.is_empty() {
            b.insert("_outs".into(), json!(outs));
        }
        // Which input each source feeds (a `Merge` has several).
        let ins: Vec<(&String, u64)> = links.iter().filter(|l| l.1 == n.id).map(|l| (&l.0, l.3)).collect();
        if ins.iter().any(|(_, k)| *k > 0) {
            b.insert("_ins".into(), json!(ins));
        }
        d.nodes[i].n8n = Value::Object(b).to_string();
    }
}

/// Links the writer adds so a subprocess runs its contents: into its start events, and from
/// its end events to what follows it. They are not flows of their own.
fn added_by_writer(d: &Diagram, src: &str, dst: &str) -> bool {
    let (Some(s), Some(t)) = (d.node(src), d.node(dst)) else { return false };
    t.parent.as_deref() == Some(src) || (s.kind == Kind::EndEvent && s.parent.is_some() && t.parent != s.parent)
}

pub fn parse(text: &str) -> Result<Diagram> {
    let v: Value = serde_json::from_str(text)?;
    let Some(list) = v["nodes"].as_array() else { bail!("not an n8n workflow: no `nodes`") };
    let raw = raw_links(&v);
    let hosts = hosts(&raw);
    let skip: HashSet<&str> = hosts.keys().map(String::as_str).collect();
    let Read { mut d, id_of, mut flows, foreign } = read_nodes(&v, list, &skip);
    // Every n8n link between flow nodes, as (source id, target id, output, input).
    let links: Vec<(String, String, usize, u64)> = raw
        .iter()
        .filter(|l| l.typ == "main")
        .filter_map(|l| Some((id_of.get(&l.from)?.clone(), id_of.get(&l.to)?.clone(), l.out, l.index)))
        .collect();
    let linked = |s: &str, t: &str| {
        links.iter().any(|l| l.0 == s && l.1 == t)
            || d.children(s).any(|e| e.kind == Kind::EndEvent && links.iter().any(|l| l.0 == e.id && l.1 == t))
    };
    // A sequence flow from the notes counts only while n8n still links its ends.
    flows.retain(|(_, f)| !f.is_sequence() || linked(&f.source, &f.target));
    flows.sort_by_key(|(i, _)| *i);
    let known: HashSet<(String, String)> =
        flows.iter().filter(|(_, f)| f.is_sequence()).map(|(_, f)| (f.source.clone(), f.target.clone())).collect();
    d.flows = flows.into_iter().map(|(_, f)| f).collect();
    let mut drawn: HashSet<(String, String, usize)> = HashSet::new();
    for (src, dst, out, _) in links.clone() {
        if known.contains(&(src.clone(), dst.clone())) || added_by_writer(&d, &src, &dst) || !drawn.insert((src.clone(), dst.clone(), out))
        {
            continue;
        }
        // A link drawn in n8n. An `If` node's first output is its true branch.
        let gw = d.node(&src).is_some_and(|n| n.kind.is_gateway()) && foreign;
        let label = match (gw, out) {
            (true, 0) => "true",
            (true, 1) => "false",
            _ => "",
        };
        d.add_flow(&src, &dst, label)?;
    }
    fold_subnodes(&mut d, list, &raw, &hosts, &id_of);
    record_outputs(&mut d, &links);
    // n8n has no end nodes; a missing end event is a warning, not something to make up.
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_workflow_reads_as_a_process_with_only_warnings() {
        let wf = r#"{"name":"Leads","nodes":[
          {"name":"Webhook","type":"n8n-nodes-base.webhook","position":[0,0]},
          {"name":"Good lead?","type":"n8n-nodes-base.if","position":[200,0]},
          {"name":"Add to CRM","type":"n8n-nodes-base.hubspot","position":[400,-100]},
          {"name":"Ignore","type":"n8n-nodes-base.noOp","position":[400,100]}],
          "connections":{"Webhook":{"main":[[{"node":"Good lead?","type":"main","index":0}]]},
                         "Good lead?":{"main":[[{"node":"Add to CRM","type":"main","index":0}],[{"node":"Ignore","type":"main","index":0}]]}}}"#;
        let d = parse(wf).unwrap();
        assert!(d.flows.iter().any(|f| f.name == "false"));
        let issues = d.check();
        assert!(issues.iter().all(|i| i.severity == crate::Severity::Warning), "{issues:?}");
        assert!(issues.iter().any(|i| i.es == "falta un evento de fin"), "n8n has no end nodes: a warning, nothing made up");
        // Back to n8n: the real nodes, not placeholders.
        let back: Value = serde_json::from_str(&write(&d)).unwrap();
        assert!(back["nodes"].as_array().unwrap().iter().any(|n| n["type"] == "n8n-nodes-base.hubspot"));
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
