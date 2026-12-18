//! The tool registry: every action an agent, the CLI or the app can take, defined once.
//! The MCP server lists `specs()` and dispatches `call`; the CLI does the same by name.
//! To add a tool: one entry in `specs()` and one arm in `call`.

use crate::{Diagram, Kind, Lang, Trigger};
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
    json!({"type": "string", "enum": tags, "description": "events only: start/catch take message, timer, signal, conditional; throw takes message, signal; end takes message, signal, error, terminate. Empty string clears it."})
}

fn lang_prop() -> Value {
    json!({"type": "string", "enum": ["es", "en"], "description": "language of the messages (default es)"})
}

pub fn specs() -> Vec<Spec> {
    vec![
        Spec {
            name: "formats",
            description: "List the file formats bpmn-craft reads and writes.",
            read_only: true,
            schema: || obj(json!({}), &[]),
        },
        Spec {
            name: "diagram_get",
            description: "Read a diagram as JSON: pools, lanes (id, name, pool), nodes (id, kind, name, x, y, pool, lane, parent) and flows (id, source, target, name, message).",
            read_only: true,
            schema: || obj(json!({"path": path_prop()}), &["path"]),
        },
        Spec {
            name: "diagram_put",
            description: "Create or replace a whole diagram in one call. Nodes without x/y are laid out automatically. Best way to draft a process from a description.",
            read_only: false,
            schema: || {
                obj(
                    json!({"path": path_prop(), "diagram": {"type": "object", "description": "{name, pools?:[{id, name}], lanes?:[{id, name, pool}], nodes:[{id, kind, name, event?, x?, y?, lane?, pool?, parent?}], flows:[{id, source, target, name?, message?}]}. `parent` is the id of the subProcess a node sits in; a lane implies its pool. `event` (timer, message, signal, error, conditional, terminate) refines an event."}, "lang": lang_prop()}),
                    &["path", "diagram"],
                )
            },
        },
        Spec {
            name: "node_add",
            description: "Add a node. With `after`, it is connected from that node, placed to its right and put in the same lane and subprocess; `container` overrides where it goes.",
            read_only: false,
            schema: || {
                obj(
                    json!({"path": path_prop(), "kind": kind_prop(), "name": {"type": "string"}, "id": {"type": "string"}, "after": {"type": "string", "description": "id of the node to connect from"}, "label": {"type": "string", "description": "name of the flow from `after`"}, "container": container_prop(), "event": event_prop()}),
                    &["path", "kind"],
                )
            },
        },
        Spec {
            name: "node_update",
            description: "Rename a node, change its kind or event trigger, or move it into a lane, pool or subprocess (`container`; empty string takes it out of all).",
            read_only: false,
            schema: || {
                obj(
                    json!({"path": path_prop(), "id": {"type": "string"}, "name": {"type": "string"}, "kind": kind_prop(), "container": container_prop(), "event": event_prop()}),
                    &["path", "id"],
                )
            },
        },
        Spec {
            name: "node_remove",
            description: "Remove a node, the nodes inside it (for a subprocess) and the flows touching them.",
            read_only: false,
            schema: || obj(json!({"path": path_prop(), "id": {"type": "string"}}), &["path", "id"]),
        },
        Spec {
            name: "flow_add",
            description: "Connect two nodes with a sequence flow, or with `message: true` two pools' nodes (or the pools themselves) with a message flow.",
            read_only: false,
            schema: || {
                obj(
                    json!({"path": path_prop(), "source": {"type": "string"}, "target": {"type": "string"}, "name": {"type": "string"}, "message": {"type": "boolean"}}),
                    &["path", "source", "target"],
                )
            },
        },
        Spec {
            name: "flow_remove",
            description: "Remove a sequence or message flow by id.",
            read_only: false,
            schema: || obj(json!({"path": path_prop(), "id": {"type": "string"}}), &["path", "id"]),
        },
        Spec {
            name: "container_add",
            description: "Add a pool (participant) or a lane. The first pool takes in every node; a pool's first lane takes in the pool's nodes. A lane without `pool` goes in the first pool, created if needed.",
            read_only: false,
            schema: || {
                obj(
                    json!({"path": path_prop(), "kind": {"type": "string", "enum": ["pool", "lane"]}, "name": {"type": "string"}, "pool": {"type": "string", "description": "pool id, for a lane"}}),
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
            description: "List structural problems (missing start/end, dangling nodes, useless gateways).",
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
            Ok(json!({"saved": p, "issues": d.validate_in(lang(a))}))
        }
        "node_add" => {
            let p = path()?;
            if !p.exists() {
                crate::save(&p, &Diagram::default())?;
            }
            edit(&p, |d| {
                let k = kind(a)?.context("missing `kind`")?;
                let after = s(a, "after").map(|prev| (prev, s(a, "label").unwrap_or_default()));
                let id = d.add_node(k, s(a, "name").unwrap_or_default(), s(a, "id"), after)?;
                if let Some(t) = event(a)? {
                    d.set_event(&id, t)?;
                }
                if let Some(c) = a["container"].as_str() {
                    d.place_in(&id, Some(c).filter(|c| !c.is_empty()))?;
                }
                Ok(json!({"id": id}))
            })
        }
        "node_update" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            d.update_node(id, a["name"].as_str(), kind(a)?)?;
            if let Some(t) = event(a)? {
                d.set_event(id, t)?;
            }
            if let Some(c) = a["container"].as_str() {
                d.place_in(id, Some(c).filter(|c| !c.is_empty()))?;
            }
            Ok(json!({"id": id}))
        }),
        "node_remove" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            d.remove_node(id)?;
            Ok(json!({"removed": id}))
        }),
        "flow_add" => edit(&path()?, |d| {
            let message = a["message"].as_bool().unwrap_or(false);
            Ok(json!({"id": d.connect(need(a, "source")?, need(a, "target")?, s(a, "name").unwrap_or_default(), message)?}))
        }),
        "container_add" => edit(&path()?, |d| {
            let name = s(a, "name").unwrap_or_default();
            let id = match need(a, "kind")? {
                "pool" => d.add_pool(name),
                "lane" => d.add_lane(name, s(a, "pool"))?,
                k => bail!("`kind` must be pool or lane, not `{k}`"),
            };
            Ok(json!({"id": id}))
        }),
        "container_remove" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            d.remove_container(id)?;
            Ok(json!({"removed": id}))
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
        "diagram_validate" => Ok(json!(crate::load(&path()?)?.validate_in(lang(a)))),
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
        assert_eq!(call(&r, "diagram_validate", &p).unwrap(), json!([]));
        call(&r, "diagram_convert", &json!({"input": "p.bpmn", "output": "p.n8n.json"})).unwrap();
        assert_eq!(call(&r, "diagram_get", &json!({"path": "p.n8n.json"})).unwrap()["nodes"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn paths_cannot_escape_the_root() {
        assert!(tmp().resolve("../outside.bpmn").is_err());
    }
}
