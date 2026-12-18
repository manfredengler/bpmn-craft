// Hides the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bpmn_craft_core as core;
use serde_json::{Value, json};
use std::path::Path;
use std::time::UNIX_EPOCH;

fn is_bpmn(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bpmn") || e.eq_ignore_ascii_case("xml"))
}

#[tauri::command]
fn file_mtime(path: &str) -> Result<u64, String> {
    let m = std::fs::metadata(path).and_then(|m| m.modified()).map_err(|e| e.to_string())?;
    Ok(m.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0))
}

/// Any supported file as BPMN XML for the canvas. BPMN files pass through untouched so
/// everything bpmn-js understands (lanes, pools, data objects) survives.
#[tauri::command]
fn open_diagram(path: &str) -> Result<Value, String> {
    let p = Path::new(path);
    let xml = if is_bpmn(p) {
        std::fs::read_to_string(p).map_err(|e| e.to_string())?
    } else {
        let lower = path.to_ascii_lowercase();
        let d = match core::load(p) {
            // A plain `.json` may be an n8n workflow saved without the `.n8n` part.
            Err(_) if lower.ends_with(".json") => core::n8n::parse(&std::fs::read_to_string(p).map_err(|e| e.to_string())?).map(|mut d| {
                d.layout();
                d
            }),
            r => r,
        };
        core::bpmn::write(&d.map_err(|e| format!("{e:#}"))?)
    };
    Ok(json!({"xml": xml, "mtime": file_mtime(path)?}))
}

/// Writes the canvas to `path` (returned, since a bare `.json` becomes `.n8n.json`): BPMN and SVG as-is, other formats converted in Rust.
#[tauri::command]
fn save_diagram(path: &str, text: &str) -> Result<Value, String> {
    let p = Path::new(path);
    let lower = path.to_ascii_lowercase();
    // A bare `.json` picked in the n8n filter means n8n, not the internal model.
    let target = if lower.ends_with(".json") && !lower.ends_with(".n8n.json") { format!("{}.n8n.json", &path[..path.len() - 5]) } else { path.to_string() };
    let dropped = if is_bpmn(p) || lower.ends_with(".svg") {
        std::fs::write(p, text).map_err(|e| e.to_string())?;
        vec![]
    } else {
        let mut d = core::bpmn::parse(text).map_err(|e| format!("{e:#}"))?;
        core::save(Path::new(&target), &d).map_err(|e| format!("{e:#}"))?;
        std::mem::take(&mut d.unsupported)
    };
    Ok(json!({"path": target, "mtime": file_mtime(&target)?, "dropped": dropped}))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![open_diagram, save_diagram, file_mtime])
        .run(tauri::generate_context!())
        .expect("error while running bpmn-craft");
}
