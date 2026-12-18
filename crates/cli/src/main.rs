//! `bpmn-craft`: convert diagrams, call any tool, or serve the tools over MCP (stdio).

use anyhow::{Context, Result, bail};
use bpmn_craft_core::tools::{self, Root};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

const USAGE: &str = "bpmn-craft — BPMN diagrams for agents and people

USAGE:
  bpmn-craft convert <input> <output>      convert by extension (.bpmn .mmd .excalidraw .n8n.json .json)
  bpmn-craft tools                         list the tools
  bpmn-craft call <tool> [json] [--root D] run one tool (root defaults to the current folder)
  bpmn-craft mcp --root <dir>              serve the tools over MCP on stdio, confined to <dir>";

fn main() {
    if let Err(e) = run(std::env::args().skip(1).collect()) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn root_arg(args: &[String]) -> Option<PathBuf> {
    args.iter().position(|a| a == "--root").and_then(|i| args.get(i + 1)).map(PathBuf::from)
}

fn run(args: Vec<String>) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("convert") => {
            let (Some(i), Some(o)) = (args.get(1), args.get(2)) else { bail!("usage: bpmn-craft convert <input> <output>") };
            let d = bpmn_craft_core::load(Path::new(i))?;
            bpmn_craft_core::save(Path::new(o), &d)?;
            if !d.unsupported.is_empty() {
                eprintln!("note: not carried over: {}", d.unsupported.join(", "));
            }
            Ok(())
        }
        Some("tools") => {
            for s in tools::specs() {
                println!("{:<18} {}", s.name, s.description);
            }
            Ok(())
        }
        Some("call") => {
            let name = args.get(1).context("usage: bpmn-craft call <tool> [json]")?;
            let a: Value = match args.get(2).filter(|a| !a.starts_with("--")) {
                Some(j) => serde_json::from_str(j).context("arguments must be a JSON object")?,
                None => json!({}),
            };
            let root = Root(root_arg(&args).unwrap_or(std::env::current_dir()?));
            println!("{}", serde_json::to_string_pretty(&tools::call(&root, name, &a)?)?);
            Ok(())
        }
        Some("mcp") => {
            // Agents only touch files under an explicit root.
            let root = root_arg(&args).context("mcp needs --root <dir>: the only folder the agent may read and write")?;
            serve(Root(root))
        }
        _ => {
            println!("{USAGE}");
            Ok(())
        }
    }
}

/// MCP over stdio: one JSON-RPC message per line.
fn serve(root: Root) -> Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&root, &msg),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}})),
        };
        if let Some(r) = reply {
            writeln!(out, "{r}")?;
            out.flush()?;
        }
    }
    Ok(())
}

fn handle(root: &Root, msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone(); // notifications get no reply
    let p = &msg["params"];
    let result = match msg["method"].as_str().unwrap_or_default() {
        "initialize" => json!({
            "protocolVersion": p["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "bpmn-craft", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Draw BPMN processes in files under the root. Draft a whole process with diagram_put, refine with node_add/flow_add, check with diagram_validate, export with diagram_convert."
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools::specs().iter().map(|s| json!({
            "name": s.name, "description": s.description, "inputSchema": (s.schema)(),
            "annotations": {"readOnlyHint": s.read_only, "destructiveHint": !s.read_only}
        })).collect::<Vec<_>>()}),
        "tools/call" => {
            let (text, err) = match tools::call(root, p["name"].as_str().unwrap_or_default(), &p["arguments"]) {
                Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), false),
                Err(e) => (format!("{e:#}"), true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": err})
        }
        m => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("method not found: {m}")}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}
