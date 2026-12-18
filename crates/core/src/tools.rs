//! The tool registry: every action an agent, the CLI or the app can take, defined once.
//! The MCP server lists `specs()` and dispatches `call`; the CLI does the same by name.
//! To add a tool: one entry in `specs()` and one arm in `call`.

use crate::{Diagram, Kind, Lang, Repeat, TimeKind, Trigger};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub struct Spec {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: fn() -> Value,
    pub read_only: bool,
}

fn obj(props: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": props, "required": required})
}

fn path_prop() -> Value {
    json!({"type": "string", "description": "Diagram file, relative to the root. Format comes from the extension: .bpmn, .mmd, .excalidraw, .n8n.json, .json"})
}

fn kind_prop() -> Value {
    json!({"type": "string", "enum": Kind::ALL.iter().map(|k| k.tag()).collect::<Vec<_>>()})
}

fn event_prop() -> Value {
    let mut tags: Vec<&str> = Trigger::ALL.iter().map(|t| t.tag()).collect();
    tags.push("");
    json!({"type": "string", "enum": tags, "description": "events only. startEvent: message, timer, signal, conditional, multiple, parallelMultiple (inside an eventSubProcess also error, escalation, compensate). intermediateCatchEvent: message, timer, signal, conditional, link, multiple, parallelMultiple. intermediateThrowEvent: message, signal, escalation, compensate, link, multiple. boundaryEvent: all but terminate and link. endEvent: message, signal, error, escalation, compensate, cancel (inside a transaction), multiple, terminate. A link throw jumps to the link catch with the same name. Empty string clears it."})
}

fn expr_props() -> Value {
    json!({
        "expr": {"type": "string", "description": "timer events: the time, ISO 8601 (PT15M, 2026-12-31T09:00:00Z, R3/PT1H) or cron; conditional events: the condition. Empty string clears it."},
        "time": {"type": "string", "enum": ["duration", "date", "cycle"], "description": "timer events: what `expr` is; guessed from it when left out"}
    })
}

fn detail_props() -> Value {
    json!({
        "attached": {"type": "string", "description": "boundaryEvent: id of the activity it sits on (required for a new one, instead of `after`)"},
        "interrupting": {"type": "boolean", "description": "boundaryEvent, or the startEvent of an eventSubProcess: false lets the activity or process go on (dashed). Default true."},
        "parts": {"type": "array", "items": {"type": "string"}, "description": "multiple and parallelMultiple events: two or more triggers they are made of, e.g. [\"message\", \"timer\"]"},
        "repeat": {"type": "string", "enum": ["loop", "parallel", "sequential", ""], "description": "activities: loop, or multi-instance in parallel or in sequence. Empty string clears it."},
        "compensation": {"type": "boolean", "description": "activities: undoes another one; reached by an association from a compensate boundary event, not by sequence flows"},
        "collection": {"type": "boolean", "description": "dataObjectReference: a list of items"},
        "state": {"type": "string", "description": "dataObjectReference or dataStoreReference: its state, shown as [state] (e.g. approved). Empty clears it."},
        "instantiate": {"type": "boolean", "description": "receiveTask or eventBasedGateway: starts the process (no incoming flows)"},
        "parallel": {"type": "boolean", "description": "eventBasedGateway that starts the process: waits for all its events instead of the first"},
        "loop_expr": {"type": "string", "description": "with repeat: loop → condition to keep looping (loopCondition); parallel or sequential → how many instances (loopCardinality)"},
        "completion": {"type": "string", "description": "multi-instance: condition that ends it before every instance finishes (completionCondition)"},
        "x": {"type": "number", "description": "group: left edge (groups are drawn around nodes, not laid out)"},
        "y": {"type": "number", "description": "group: top edge"},
        "w": {"type": "number", "description": "group: width"},
        "h": {"type": "number", "description": "group: height"}
    })
}

fn lang_prop() -> Value {
    json!({"type": "string", "enum": ["es", "en"], "description": "language of the messages (default es)"})
}

pub fn specs() -> Vec<Spec> {
    let mut all = vec![
        Spec {
            name: "formats",
            description: "List the file formats bpmn-craft reads and writes.",
            read_only: true,
            schema: || obj(json!({}), &[]),
        },
        Spec {
            name: "diagram_get",
            description: "Read a diagram as JSON: pools, lanes (id, name, pool, parent), nodes (id, kind, name, x, y, pool, lane, parent, event, expr, time, parts, attached, interrupting, repeat, loop_expr, completion, compensation, collection, state, instantiate, parallel, w, h) and flows (id, source, target, name, message, association, condition, default, direction).",
            read_only: true,
            schema: || obj(json!({"path": path_prop()}), &["path"]),
        },
        Spec {
            name: "diagram_put",
            description: "Create or replace a whole diagram in one call. Nodes without x/y are laid out automatically. Best way to draft a process from a description.",
            read_only: false,
            schema: || {
                obj(
                    json!({"path": path_prop(), "diagram": {"type": "object", "description": "{name, pools?:[{id, name}], lanes?:[{id, name, pool, parent?}], nodes:[{id, kind, name, event?, expr?, time?, x?, y?, lane?, pool?, parent?}], flows:[{id, source, target, name?, message?, association?, condition?}]}. A node's `parent` is the id of the subProcess it sits in, a lane's the lane it is nested in; a lane implies its pool. `event` refines an event (see node_add), `expr` holds a timer's time or a condition, `parts` a multiple event's triggers. A boundaryEvent has `attached` (its activity) and optionally `interrupting: false`. Activities take `repeat` (loop, parallel, sequential) and `compensation`. Data objects, data stores, text annotations and groups link to nodes with `association: true` flows; a sequence flow may be `default`."}, "lang": lang_prop()}),
                    &["path", "diagram"],
                )
            },
        },
        Spec {
            name: "node_add",
            description: "Add a node. With `after`, it is connected from that node, placed to its right and put in the same lane and subprocess; `container` overrides where it goes. A data object, data store or text annotation added `after` a node is linked to it by an association. A boundaryEvent needs `attached` (its activity) and an `event`; connect its exception path with flow_add from it.",
            read_only: false,
            schema: || {
                node_schema(
                    json!({"after": {"type": "string", "description": "id of the node to connect from"}, "label": {"type": "string", "description": "name of the flow from `after`"}}),
                    &["path", "kind"],
                )
            },
        },
        Spec {
            name: "node_update",
            description: "Rename a node, change its kind, event trigger, expression (a timer's time, a condition), markers (repeat, compensation, collection), boundary details (attached, interrupting) or multiple parts, or move it into a lane, pool or subprocess (`container`; empty string takes it out of all).",
            read_only: false,
            schema: || node_schema(json!({}), &["path", "id"]),
        },
        Spec {
            name: "node_remove",
            description: "Remove a node, the nodes inside it (for a subprocess) and the flows touching them.",
            read_only: false,
            schema: || obj(json!({"path": path_prop(), "id": {"type": "string"}}), &["path", "id"]),
        },
        Spec {
            name: "flow_add",
            description: "Connect two nodes with a sequence flow, or with `message: true` two pools' nodes (or the pools themselves) with a message flow. A link to or from a data object, data store or annotation is an association.",
            read_only: false,
            schema: || {
                obj(
                    json!({"path": path_prop(), "source": {"type": "string"}, "target": {"type": "string"}, "name": {"type": "string"}, "message": {"type": "boolean"}, "condition": condition_prop(), "default": default_prop(), "direction": direction_prop()}),
                    &["path", "source", "target"],
                )
            },
        },
        Spec {
            name: "flow_update",
            description: "Rename a flow, set a sequence flow's condition expression, or make it its source's default flow.",
            read_only: false,
            schema: || {
                obj(
                    json!({"path": path_prop(), "id": {"type": "string"}, "name": {"type": "string"}, "condition": condition_prop(), "default": default_prop(), "direction": direction_prop()}),
                    &["path", "id"],
                )
            },
        },
        Spec {
            name: "flow_remove",
            description: "Remove a sequence or message flow by id.",
            read_only: false,
            schema: || obj(json!({"path": path_prop(), "id": {"type": "string"}}), &["path", "id"]),
        },
    ];
    all.extend(container_specs());
    all
}

/// Pools and lanes, renaming, and the tools after them.
fn container_specs() -> Vec<Spec> {
    vec![
        Spec {
            name: "container_add",
            description: "Add a pool (participant) or a lane. The first pool takes in every node; a pool's first lane takes in the pool's nodes. A lane without `pool` goes in the first pool, created if needed; with `parent` it is nested in that lane, and the first sublane takes in the parent's nodes.",
            read_only: false,
            schema: || {
                obj(
                    json!({"path": path_prop(), "kind": {"type": "string", "enum": ["pool", "lane"]}, "name": {"type": "string"}, "pool": {"type": "string", "description": "pool id, for a lane"}, "parent": {"type": "string", "description": "lane id to nest a new lane in"}}),
                    &["path", "kind"],
                )
            },
        },
        Spec {
            name: "container_remove",
            description: "Remove a pool or lane. Its nodes stay (a lane's move to the pool's next lane).",
            read_only: false,
            schema: || obj(json!({"path": path_prop(), "id": {"type": "string"}}), &["path", "id"]),
        },
        Spec {
            name: "container_resize",
            description: "Resize a pool or lane by hand. `w` is the width of every pool (they share one); `h` the height of a lane without sublanes or a pool without lanes. Never smaller than the content; what is below moves with the bottom edge.",
            read_only: false,
            schema: || {
                obj(
                    json!({"path": path_prop(), "id": {"type": "string"}, "w": {"type": "number"}, "h": {"type": "number"}}),
                    &["path", "id"],
                )
            },
        },
        Spec {
            name: "rename",
            description: "Rename anything by id: node, flow, pool or lane.",
            read_only: false,
            schema: || obj(json!({"path": path_prop(), "id": {"type": "string"}, "name": {"type": "string"}}), &["path", "id", "name"]),
        },
        Spec {
            name: "diagram_layout",
            description: "Re-place every node left to right by flow order, lane by lane.",
            read_only: false,
            schema: || obj(json!({"path": path_prop()}), &["path"]),
        },
        Spec {
            name: "diagram_validate",
            description: "Lint the diagram: {errors, warnings}. Errors are wrongly written (a broken file, a flow to nowhere, a trigger where none fits); warnings are unfinished or advised (no end event, a task without a name, a gateway output without a condition). A file that breaks halfway still reads up to there.",
            read_only: true,
            schema: || obj(json!({"path": path_prop(), "lang": lang_prop()}), &["path"]),
        },
        Spec {
            name: "diagram_convert",
            description: "Convert between formats by extension, e.g. process.bpmn -> process.n8n.json. Reports what the target cannot hold.",
            read_only: false,
            schema: || obj(json!({"input": path_prop(), "output": path_prop()}), &["input", "output"]),
        },
    ]
}

/// Where tools may read and write. Paths are resolved inside it and may not escape it.
pub struct Root(pub PathBuf);

impl Root {
    pub fn resolve(&self, rel: &str) -> Result<PathBuf> {
        let root = self.0.canonicalize().with_context(|| format!("root {}", self.0.display()))?;
        let p = root.join(rel);
        // Canonicalize the parent (the file itself may not exist yet).
        let parent = p.parent().context("path has no parent")?.canonicalize().with_context(|| format!("folder of {rel}"))?;
        let full = parent.join(p.file_name().context("path has no file name")?);
        if !full.starts_with(&root) {
            bail!("`{rel}` is outside the root {}", root.display());
        }
        Ok(full)
    }
}

fn condition_prop() -> Value {
    json!({"type": "string", "description": "sequence flows: condition expression, e.g. ${amount > 1000}. Empty string clears it."})
}

/// node_add and node_update: what any node takes, plus `more`.
fn node_schema(more: Value, required: &[&str]) -> Value {
    let mut props = json!({"path": path_prop(), "kind": kind_prop(), "name": {"type": "string"}, "id": {"type": "string"}, "container": container_prop(), "event": event_prop()});
    merge(&mut props, more);
    merge(&mut props, expr_props());
    merge(&mut props, detail_props());
    obj(props, required)
}

fn direction_prop() -> Value {
    json!({"type": "string", "enum": ["", "one", "both"], "description": "association: arrowhead toward the target (one), at both ends (both) or none (empty)"})
}

/// Sets an association's arrowheads from a `direction` argument, if given.
fn set_direction(d: &mut Diagram, id: &str, a: &Value) -> Result<()> {
    let Some(v) = a["direction"].as_str() else { return Ok(()) };
    let dir = match v {
        "" => None,
        v => Some(crate::Direction::from_tag(v).with_context(|| format!("unknown direction `{v}`: one or both"))?),
    };
    let f = d.flows.iter_mut().find(|f| f.id == id).with_context(|| format!("no flow `{id}`"))?;
    if dir.is_some() && !f.association {
        bail!("only an association has a direction");
    }
    f.direction = dir;
    Ok(())
}

fn default_prop() -> Value {
    json!({"type": "boolean", "description": "the flow taken when no other condition holds, out of an activity or an exclusive, inclusive or complex gateway (one per source; it has no condition)"})
}

fn merge(into: &mut Value, more: Value) {
    if let (Some(a), Value::Object(b)) = (into.as_object_mut(), more) {
        a.extend(b);
    }
}

fn container_prop() -> Value {
    json!({"type": "string", "description": "id of a lane, pool or subProcess to put the node in"})
}

fn s<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a[k].as_str().filter(|s| !s.is_empty())
}

fn need<'a>(a: &'a Value, k: &str) -> Result<&'a str> {
    s(a, k).with_context(|| format!("missing `{k}`"))
}

fn kind(a: &Value) -> Result<Option<Kind>> {
    match s(a, "kind") {
        None => Ok(None),
        Some(t) => Kind::from_tag(t).map(Some).with_context(|| format!("unknown kind `{t}`")),
    }
}

fn event(a: &Value) -> Result<Option<Option<Trigger>>> {
    match s(a, "event") {
        None => Ok(None),
        Some("") => Ok(Some(None)),
        Some(t) => Trigger::from_tag(t).map(|t| Some(Some(t))).with_context(|| format!("unknown event `{t}`")),
    }
}

/// Applies `expr`/`time` when given.
fn set_expr(d: &mut Diagram, id: &str, a: &Value) -> Result<()> {
    let time = match s(a, "time") {
        None => None,
        Some(t) => Some(TimeKind::from_tag(t).with_context(|| format!("unknown time `{t}`: duration, date or cycle"))?),
    };
    match a["expr"].as_str() {
        Some(e) => d.set_expr(id, e, time),
        None if time.is_some() => {
            let e = d.node(id).map(|n| n.expr.clone()).unwrap_or_default();
            d.set_expr(id, &e, time)
        }
        None => Ok(()),
    }
}

/// Applies `attached`, `interrupting`, `parts`, `repeat`, `compensation`, `collection` and a
/// group's `x`, `y`, `w`, `h` when given.
fn set_details(d: &mut Diagram, id: &str, a: &Value) -> Result<()> {
    if let Some(h) = s(a, "attached") {
        d.attach(id, h)?;
    }
    if let Some(parts) = a["parts"].as_array() {
        let parts: Vec<Trigger> = parts
            .iter()
            .map(|p| p.as_str().and_then(Trigger::from_tag).with_context(|| format!("unknown part {p}")))
            .collect::<Result<_>>()?;
        d.set_parts(id, &parts)?;
    }
    let kind = d.node(id).with_context(|| format!("no node `{id}`"))?.kind;
    let repeat = match a["repeat"].as_str() {
        None => None,
        Some("") => Some(None),
        Some(r) => Some(Some(Repeat::from_tag(r).with_context(|| format!("unknown repeat `{r}`: loop, parallel or sequential"))?)),
    };
    let marker = repeat.is_some_and(|r| r.is_some()) || a["compensation"].as_bool() == Some(true);
    if marker && !kind.is_activity() {
        bail!("`{id}` is not an activity: only activities take loop and compensation markers");
    }
    if a["collection"].as_bool() == Some(true) && kind != Kind::DataObject {
        bail!("only a dataObjectReference can be a collection");
    }
    if s(a, "state").is_some_and(|v| !v.is_empty()) && !matches!(kind, Kind::DataObject | Kind::DataStore) {
        bail!("only data objects and data stores have a state");
    }
    if (a["instantiate"].as_bool() == Some(true) && !matches!(kind, Kind::ReceiveTask | Kind::EventBasedGateway))
        || (a["parallel"].as_bool() == Some(true) && kind != Kind::EventBasedGateway)
    {
        bail!("only a receiveTask or an eventBasedGateway can start the process; only the gateway can wait for all its events");
    }
    let n = d.nodes.iter_mut().find(|n| n.id == id).expect("checked above");
    if let Some(i) = a["interrupting"].as_bool() {
        n.interrupting = i;
    }
    if let Some(r) = repeat {
        n.repeat = r;
    }
    if let Some(c) = a["compensation"].as_bool() {
        n.compensation = c;
    }
    if let Some(c) = a["collection"].as_bool() {
        n.collection = c;
    }
    if let Some(v) = a["state"].as_str() {
        n.state = v.into();
    }
    if let Some(v) = a["instantiate"].as_bool() {
        n.instantiate = v;
        n.parallel &= v;
    }
    if let Some(v) = a["parallel"].as_bool() {
        n.parallel = v;
        n.instantiate |= v;
    }
    if let Some(v) = a["loop_expr"].as_str() {
        n.loop_expr = v.into();
    }
    if let Some(v) = a["completion"].as_str() {
        n.completion = v.into();
    }
    if kind == Kind::Group {
        (n.x, n.y) = (a["x"].as_f64().or(n.x), a["y"].as_f64().or(n.y));
        (n.w, n.h) = (a["w"].as_f64().or(n.w), a["h"].as_f64().or(n.h));
    }
    Ok(())
}

fn node_add(d: &mut Diagram, a: &Value) -> Result<Value> {
    let k = kind(a)?.context("missing `kind`")?;
    let after = s(a, "after").map(|prev| (prev, s(a, "label").unwrap_or_default()));
    if k == Kind::BoundaryEvent && (after.is_some() || s(a, "attached").is_none()) {
        bail!("a boundaryEvent goes on an activity: give `attached`, not `after`");
    }
    let id = d.add_node(k, s(a, "name").unwrap_or_default(), s(a, "id"), after)?;
    if let Some(t) = event(a)? {
        d.set_event(&id, t)?;
    }
    set_expr(d, &id, a)?;
    if let Some(c) = a["container"].as_str() {
        d.place_in(&id, Some(c).filter(|c| !c.is_empty()))?;
    }
    set_details(d, &id, a)?;
    Ok(json!({"id": id}))
}

/// Errors apart from warnings, so what is wrongly written stands out from what is unfinished.
fn report(issues: Vec<crate::Issue>, lang: Lang) -> Value {
    let of = |s: crate::Severity| issues.iter().filter(|i| i.severity == s).map(|i| i.text(lang)).collect::<Vec<_>>();
    json!({"errors": of(crate::Severity::Error), "warnings": of(crate::Severity::Warning)})
}

fn lang(a: &Value) -> Lang {
    if s(a, "lang") == Some("en") { Lang::En } else { Lang::Es }
}

/// Loads, applies `f`, saves; refuses files whose unmodeled elements a save would drop.
fn edit(path: &Path, f: impl FnOnce(&mut Diagram) -> Result<Value>) -> Result<Value> {
    let mut d = crate::load(path)?;
    crate::ensure_editable(&d)?;
    let out = f(&mut d)?;
    crate::save(path, &d)?;
    Ok(out)
}

pub fn call(root: &Root, name: &str, a: &Value) -> Result<Value> {
    let path = || root.resolve(need(a, "path")?);
    match name {
        "formats" => Ok(json!(crate::FORMATS.iter().map(|(e, d)| json!({"extension": e, "format": d})).collect::<Vec<_>>())),
        "diagram_get" => Ok(serde_json::to_value(crate::load(&path()?)?)?),
        "diagram_put" => {
            let p = path()?;
            if p.exists() {
                crate::ensure_editable(&crate::load(&p)?)?;
            }
            let d: Diagram = serde_json::from_value(a["diagram"].clone()).context("`diagram` is not {name, nodes, flows}")?;
            crate::save(&p, &d)?;
            Ok(json!({"saved": p, "issues": report(d.check(), lang(a))}))
        }
        "node_add" => {
            let p = path()?;
            if !p.exists() {
                crate::save(&p, &Diagram::default())?;
            }
            edit(&p, |d| node_add(d, a))
        }
        "node_update" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            d.update_node(id, a["name"].as_str(), kind(a)?)?;
            if let Some(t) = event(a)? {
                d.set_event(id, t)?;
            }
            set_expr(d, id, a)?;
            if let Some(c) = a["container"].as_str() {
                d.place_in(id, Some(c).filter(|c| !c.is_empty()))?;
            }
            set_details(d, id, a)?;
            Ok(json!({"id": id}))
        }),
        "node_remove" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            d.remove_node(id)?;
            Ok(json!({"removed": id}))
        }),
        "flow_add" => edit(&path()?, |d| {
            let message = a["message"].as_bool().unwrap_or(false);
            let id = d.connect(need(a, "source")?, need(a, "target")?, s(a, "name").unwrap_or_default(), message)?;
            if let Some(c) = s(a, "condition") {
                d.set_condition(&id, c)?;
            }
            if let Some(def) = a["default"].as_bool() {
                d.set_default(&id, def)?;
            }
            set_direction(d, &id, a)?;
            Ok(json!({"id": id}))
        }),
        "flow_update" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            d.flows.iter().find(|f| f.id == id).with_context(|| format!("no flow `{id}`"))?;
            if let Some(n) = a["name"].as_str() {
                d.rename(id, n)?;
            }
            if let Some(c) = a["condition"].as_str() {
                d.set_condition(id, c)?;
            }
            if let Some(def) = a["default"].as_bool() {
                d.set_default(id, def)?;
            }
            set_direction(d, id, a)?;
            Ok(json!({"id": id}))
        }),
        "container_add" => edit(&path()?, |d| {
            let name = s(a, "name").unwrap_or_default();
            let id = match need(a, "kind")? {
                "pool" => d.add_pool(name),
                "lane" => match s(a, "parent") {
                    Some(parent) => d.add_sublane(name, parent)?,
                    None => d.add_lane(name, s(a, "pool"))?,
                },
                k => bail!("`kind` must be pool or lane, not `{k}`"),
            };
            Ok(json!({"id": id}))
        }),
        "container_remove" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            d.remove_container(id)?;
            Ok(json!({"removed": id}))
        }),
        "container_resize" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            d.resize(id, a["w"].as_f64(), a["h"].as_f64())?;
            let r = d.containers().get(id).context("resized")?;
            Ok(json!({"id": id, "w": r.w, "h": r.h}))
        }),
        "rename" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            d.rename(id, a["name"].as_str().unwrap_or_default())?;
            Ok(json!({"id": id}))
        }),
        "flow_remove" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            d.remove_flow(id)?;
            Ok(json!({"removed": id}))
        }),
        "diagram_layout" => edit(&path()?, |d| {
            d.relayout();
            Ok(json!({"nodes": d.nodes.len()}))
        }),
        "diagram_validate" => {
            let (d, mut issues) = crate::load_tolerant(&path()?)?;
            issues.extend(d.check());
            Ok(report(issues, lang(a)))
        }
        "diagram_convert" => {
            let (inp, out) = (root.resolve(need(a, "input")?)?, root.resolve(need(a, "output")?)?);
            if inp == out {
                bail!("input and output are the same file");
            }
            let d = crate::load(&inp)?;
            crate::save(&out, &d)?;
            Ok(json!({"saved": out, "dropped": d.unsupported}))
        }
        _ => bail!("unknown tool `{name}`"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> Root {
        let dir = std::env::temp_dir().join(format!("bpmn-craft-test-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).unwrap();
        Root(dir)
    }

    #[test]
    fn agent_builds_a_valid_process_step_by_step() {
        let r = tmp();
        let p = json!({"path": "p.bpmn"});
        let add = |extra: Value| {
            let mut a = p.clone();
            a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            call(&r, "node_add", &a).unwrap()["id"].as_str().unwrap().to_string()
        };
        let s = add(json!({"kind": "startEvent", "name": "Start"}));
        let t = add(json!({"kind": "userTask", "name": "Approve", "after": s}));
        add(json!({"kind": "endEvent", "name": "End", "after": t}));
        assert_eq!(call(&r, "diagram_validate", &p).unwrap(), json!({"errors": [], "warnings": []}));
        call(&r, "diagram_convert", &json!({"input": "p.bpmn", "output": "p.n8n.json"})).unwrap();
        assert_eq!(call(&r, "diagram_get", &json!({"path": "p.n8n.json"})).unwrap()["nodes"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn agent_sets_expressions_data_and_sublanes() {
        let r = tmp();
        let p = "q.bpmn";
        let call_ = |name: &str, extra: Value| {
            let mut a = json!({"path": p});
            a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            call(&r, name, &a).unwrap()
        };
        let id = |v: Value| v["id"].as_str().unwrap().to_string();
        let s = id(call_("node_add", json!({"kind": "startEvent", "event": "timer", "expr": "R/PT1H"})));
        let t = id(call_("node_add", json!({"kind": "task", "name": "Cobrar", "after": s})));
        let data = id(call_("node_add", json!({"kind": "dataObjectReference", "name": "Factura", "after": t})));
        let e = id(call_("node_add", json!({"kind": "endEvent", "after": t})));
        let f = call_("diagram_get", json!({}))["flows"].as_array().unwrap().iter().find(|f| f["target"] == e).unwrap()["id"].clone();
        call_("flow_update", json!({"id": f, "condition": "${ok}"}));
        let lane = id(call_("container_add", json!({"kind": "lane", "name": "Finanzas"})));
        let sub = id(call_("container_add", json!({"kind": "lane", "name": "Cobranza", "parent": lane})));
        let d = crate::load(&r.resolve(p).unwrap()).unwrap();
        assert_eq!((d.node(&s).unwrap().expr.as_str(), d.node(&s).unwrap().time_kind()), ("R/PT1H", TimeKind::Cycle));
        assert!(d.flows.iter().any(|f| f.association && f.target == data));
        assert!(d.flows.iter().any(|f| f.condition == "${ok}"));
        assert_eq!(d.node(&t).unwrap().lane.as_deref(), Some(sub.as_str()));
        assert!(d.validate().is_empty(), "{:?}", d.validate());
        assert!(call(&r, "node_update", &json!({"path": p, "id": t, "expr": "x"})).is_err(), "a task takes no expression");
    }

    #[test]
    fn paths_cannot_escape_the_root() {
        assert!(tmp().resolve("../outside.bpmn").is_err());
    }
}
