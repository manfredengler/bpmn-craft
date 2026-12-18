//! Report over a folder of real n8n workflows (for instance the public templates):
//!
//!     N8N_CORPUS=path/to/workflows cargo test -p bpmn-craft-core --test n8n_corpus -- --ignored --nocapture
//!
//! For each workflow: does it open as a process, what the validation says, and does it come
//! back the same from a `.bpmn` file: every node with its type, parameters and credentials,
//! every connection (AI ones included), every sticky note.

use bpmn_craft_core::{Severity, n8n, parse, render};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What matters of a workflow, by node name: nodes without their notes and ids, and connections.
fn shape(v: &Value, placed: bool) -> (BTreeMap<String, Value>, BTreeSet<String>) {
    let mut nodes = BTreeMap::new();
    for n in v["nodes"].as_array().into_iter().flatten() {
        let mut o = n.as_object().cloned().unwrap_or_default();
        if !placed {
            o.remove("position");
        }
        for k in ["notes", "id", "name"] {
            o.remove(k);
        }
        nodes.insert(n["name"].as_str().unwrap_or_default().to_string(), Value::Object(o));
    }
    let mut links = BTreeSet::new();
    for (from, c) in v["connections"].as_object().into_iter().flatten() {
        for (typ, outs) in c.as_object().into_iter().flatten() {
            for (k, out) in outs.as_array().into_iter().flatten().enumerate() {
                for l in out.as_array().into_iter().flatten() {
                    links.insert(format!("{from} -{typ}[{k}]-> {} [{}]", l["node"].as_str().unwrap_or("?"), l["index"]));
                }
            }
        }
    }
    (nodes, links)
}

#[test]
#[ignore = "needs N8N_CORPUS"]
fn n8n_report() {
    let dir = std::env::var("N8N_CORPUS").expect("N8N_CORPUS=folder of n8n workflow JSON files");
    let mut files: Vec<_> = std::fs::read_dir(Path::new(&dir))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let (mut open, mut clean, mut same) = (0, 0, 0);
    let mut errors: BTreeMap<String, usize> = BTreeMap::new();
    let mut warnings: BTreeMap<String, usize> = BTreeMap::new();
    let mut diffs: Vec<String> = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let d = match n8n::parse(&text) {
            Ok(d) => d,
            Err(e) => {
                diffs.push(format!("{name}: no abre: {e}"));
                continue;
            }
        };
        open += 1;
        let issues = d.check();
        if !issues.iter().any(|i| i.severity == Severity::Error) {
            clean += 1;
        }
        for i in issues {
            let generic: String = i.es.split('`').enumerate().map(|(k, s)| if k % 2 == 1 { "<…>" } else { s }).collect();
            *(if i.severity == Severity::Error { &mut errors } else { &mut warnings }).entry(generic).or_default() += 1;
        }
        // Through a `.bpmn`, `.mmd` and `.excalidraw` file and back to n8n.
        let orig: Value = serde_json::from_str(&text).unwrap();
        let a = shape(&orig, true);
        let mut bad = None;
        // Mermaid has no positions: it is laid out again.
        for ext in ["bpmn", "mmd", "excalidraw"] {
            let p = Path::new("x").with_extension(ext);
            let again = parse(&p, &render(&p, &d).unwrap()).unwrap();
            let b = shape(&serde_json::from_str(&n8n::write(&again)).unwrap(), ext != "mmd");
            let a = if ext == "mmd" { shape(&orig, false) } else { a.clone() };
            if b != a {
                bad = Some((ext, b));
                break;
            }
        }
        if let Some((ext, b)) = bad {
            let a = if ext == "mmd" { shape(&orig, false) } else { a };
            let name = format!("{name} ({ext})");
            let lost: Vec<&String> = a.1.difference(&b.1).take(3).collect();
            let extra: Vec<&String> = b.1.difference(&a.1).take(3).collect();
            let nodes: Vec<&String> = a.0.iter().filter(|(k, v)| b.0.get(*k) != Some(v)).map(|(k, _)| k).take(3).collect();
            if std::env::var("N8N_WHY").is_ok()
                && let Some(k) = nodes.first()
            {
                println!("WHY {name} {k}\n  antes: {}\n  después: {}", a.0[*k], b.0.get(*k).cloned().unwrap_or_default());
            }
            diffs.push(format!("{name}: nodos {nodes:?} enlaces perdidos {lost:?} sobrantes {extra:?}"));
        } else {
            same += 1;
        }
    }
    println!("\n{} flujos de n8n", files.len());
    println!("  abren como proceso:          {open}");
    println!("  sin errores:                 {clean}");
    println!("  iguales tras pasar por BPMN, Mermaid y Excalidraw: {same}");
    for (title, m) in [("Errores", &errors), ("Advertencias", &warnings)] {
        println!("\n{title} ({} distintos)", m.len());
        let mut v: Vec<_> = m.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        for (k, n) in v.into_iter().take(15) {
            println!("  {n:5}  {k}");
        }
    }
    println!("\nDistintos ({})", diffs.len());
    for d in diffs.iter().take(30) {
        println!("  {d}");
    }
}
