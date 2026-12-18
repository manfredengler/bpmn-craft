//! The tool registry: every action an agent, the CLI or the app can take, defined once.
//! The MCP server lists `specs()` and dispatches `call`; the CLI does the same by name.
//! To add a tool: one entry in `specs()` and one arm in `call`.

use crate::{Diagram, Kind, Node};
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

pub fn specs() -> Vec<Spec> {
    vec![
        Spec { name: "formats", description: "List the file formats bpmn-craft reads and writes.", read_only: true, schema: || obj(json!({}), &[]) },
        Spec { name: "diagram_get", description: "Read a diagram as JSON: nodes (id, kind, name, x, y) and flows (id, source, target, name).", read_only: true, schema: || obj(json!({"path": path_prop()}), &["path"]) },
        Spec {
            name: "diagram_put",
            description: "Create or replace a whole diagram in one call. Nodes without x/y are laid out automatically. Best way to draft a process from a description.",
            read_only: false,
            schema: || obj(json!({"path": path_prop(), "diagram": {"type": "object", "description": "{name, nodes:[{id, kind, name, x?, y?}], flows:[{id, source, target, name?}]}"}}), &["path", "diagram"]),
        },
        Spec {
            name: "node_add",
            description: "Add a node. With `after`, it is connected from that node and placed to its right.",
            read_only: false,
            schema: || obj(json!({"path": path_prop(), "kind": kind_prop(), "name": {"type": "string"}, "id": {"type": "string"}, "after": {"type": "string", "description": "id of the node to connect from"}, "label": {"type": "string", "description": "name of the flow from `after`"}}), &["path", "kind"]),
        },
        Spec { name: "node_update", description: "Rename a node or change its kind.", read_only: false, schema: || obj(json!({"path": path_prop(), "id": {"type": "string"}, "name": {"type": "string"}, "kind": kind_prop()}), &["path", "id"]) },
        Spec { name: "node_remove", description: "Remove a node and the flows touching it.", read_only: false, schema: || obj(json!({"path": path_prop(), "id": {"type": "string"}}), &["path", "id"]) },
        Spec { name: "flow_add", description: "Connect two nodes with a sequence flow.", read_only: false, schema: || obj(json!({"path": path_prop(), "source": {"type": "string"}, "target": {"type": "string"}, "name": {"type": "string"}}), &["path", "source", "target"]) },
        Spec { name: "flow_remove", description: "Remove a sequence flow by id.", read_only: false, schema: || obj(json!({"path": path_prop(), "id": {"type": "string"}}), &["path", "id"]) },
        Spec { name: "diagram_layout", description: "Re-place every node left to right by flow order.", read_only: false, schema: || obj(json!({"path": path_prop()}), &["path"]) },
        Spec { name: "diagram_validate", description: "List structural problems (missing start/end, dangling nodes, useless gateways).", read_only: true, schema: || obj(json!({"path": path_prop()}), &["path"]) },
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
            Ok(json!({"saved": p, "issues": d.validate()}))
        }
        "node_add" => {
            let p = path()?;
            if !p.exists() {
                crate::save(&p, &Diagram::default())?;
            }
            edit(&p, |d| {
                let k = kind(a)?.context("missing `kind`")?;
                let id = s(a, "id").map(String::from).unwrap_or_else(|| d.fresh_id(&cap(k.tag())));
                if d.node(&id).is_some() {
                    bail!("id `{id}` already exists");
                }
                let mut n = Node { id: id.clone(), kind: k, name: s(a, "name").unwrap_or_default().into(), x: None, y: None };
                if let Some(prev) = s(a, "after") {
                    let pn = d.node(prev).with_context(|| format!("no node `{prev}`"))?;
                    let (cx, cy) = pn.center();
                    let h = k.size().1;
                    let gap = d.flows.iter().filter(|f| f.source == prev).count() as f64;
                    n.x = Some(cx + pn.kind.size().0 / 2.0 + 60.0);
                    n.y = Some(cy - h / 2.0 + gap * 120.0);
                }
                d.nodes.push(n);
                if let Some(prev) = s(a, "after") {
                    d.add_flow(prev, &id, s(a, "label").unwrap_or_default())?;
                }
                Ok(json!({"id": id}))
            })
        }
        "node_update" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            let k = kind(a)?;
            let n = d.nodes.iter_mut().find(|n| n.id == id).with_context(|| format!("no node `{id}`"))?;
            if let Some(name) = a["name"].as_str() {
                n.name = name.into();
            }
            if let Some(k) = k {
                n.kind = k;
            }
            Ok(json!({"id": id}))
        }),
        "node_remove" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            let before = d.nodes.len();
            d.nodes.retain(|n| n.id != id);
            if d.nodes.len() == before {
                bail!("no node `{id}`");
            }
            d.flows.retain(|f| f.source != id && f.target != id);
            Ok(json!({"removed": id}))
        }),
        "flow_add" => edit(&path()?, |d| Ok(json!({"id": d.add_flow(need(a, "source")?, need(a, "target")?, s(a, "name").unwrap_or_default())?}))),
        "flow_remove" => edit(&path()?, |d| {
            let id = need(a, "id")?;
            let before = d.flows.len();
            d.flows.retain(|f| f.id != id);
            if d.flows.len() == before {
                bail!("no flow `{id}`");
            }
            Ok(json!({"removed": id}))
        }),
        "diagram_layout" => edit(&path()?, |d| {
            d.relayout();
            Ok(json!({"nodes": d.nodes.len()}))
        }),
        "diagram_validate" => Ok(json!(crate::load(&path()?)?.validate())),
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

/// `userTask` → `UserTask`, for readable fresh ids.
fn cap(tag: &str) -> String {
    tag[..1].to_uppercase() + &tag[1..]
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
