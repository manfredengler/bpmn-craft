// The editor is bpmn-js; Rust (src-tauri) reads and writes every format, so the
// canvas only ever sees BPMN XML.
import "bpmn-js/dist/assets/diagram-js.css";
import "bpmn-js/dist/assets/bpmn-js.css";
import "bpmn-js/dist/assets/bpmn-font/css/bpmn.css";
import "./style.css";
import Modeler from "bpmn-js/lib/Modeler";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";

const FILTERS = [
  { name: "BPMN 2.0 (Bizagi, Camunda…)", extensions: ["bpmn", "xml"] },
  { name: "Mermaid", extensions: ["mmd", "mermaid"] },
  { name: "Excalidraw", extensions: ["excalidraw"] },
  { name: "n8n", extensions: ["json"] },
  { name: "SVG", extensions: ["svg"] },
];

const EMPTY = `<?xml version="1.0" encoding="UTF-8"?>
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" id="Definitions_1" targetNamespace="https://github.com/bpmn-craft">
  <bpmn:process id="Process_1" isExecutable="false"><bpmn:startEvent id="StartEvent_1" /></bpmn:process>
  <bpmndi:BPMNDiagram id="BPMNDiagram_1"><bpmndi:BPMNPlane id="BPMNPlane_1" bpmnElement="Process_1">
    <bpmndi:BPMNShape id="StartEvent_1_di" bpmnElement="StartEvent_1"><dc:Bounds x="180" y="160" width="36" height="36" /></bpmndi:BPMNShape>
  </bpmndi:BPMNPlane></bpmndi:BPMNDiagram>
</bpmn:definitions>`;

const modeler = new Modeler({ container: "#canvas", keyboard: { bindTo: document } });
const $ = (id) => document.getElementById(id);
let path = null; // file on disk, any supported format
let mtime = 0; // its modification time when we last read or wrote it
let dirty = false;

function status(msg, error = false) {
  $("status").textContent = msg;
  $("status").className = error ? "error" : "";
}

async function show(xml) {
  const { warnings } = await modeler.importXML(xml);
  modeler.get("canvas").zoom("fit-viewport", "auto");
  dirty = false;
  if (warnings.length) status(`${warnings.length} avisos al importar`);
}

async function load(p) {
  try {
    const { xml, mtime: m } = await invoke("open_diagram", { path: p });
    await show(xml);
    path = p;
    mtime = m;
    $("file").textContent = p;
    status("Abierto");
  } catch (e) {
    status(String(e), true);
  }
}

async function write(p) {
  try {
    const text = p.toLowerCase().endsWith(".svg")
      ? (await modeler.saveSVG()).svg
      : (await modeler.saveXML({ format: true })).xml;
    const res = await invoke("save_diagram", { path: p, text });
    status(res.dropped.length ? `Guardado; no caben en ese formato: ${res.dropped.join(", ")}` : "Guardado");
    return res;
  } catch (e) {
    status(String(e), true);
    return null;
  }
}

$("new").onclick = async () => {
  path = null;
  $("file").textContent = "Sin guardar";
  await show(EMPTY);
};
$("open").onclick = async () => {
  const p = await open({ filters: [{ name: "Diagramas", extensions: FILTERS.flatMap((f) => f.extensions).filter((e) => e !== "svg") }, ...FILTERS] });
  if (p) await load(p);
};
$("save").onclick = async () => {
  const p = path ?? (await save({ filters: FILTERS, defaultPath: "proceso.bpmn" }));
  if (!p) return;
  const res = await write(p);
  if (res) {
    path = res.path;
    mtime = res.mtime;
    dirty = false;
    $("file").textContent = path;
  }
};
$("export").onclick = async () => {
  const p = await save({ filters: FILTERS, defaultPath: "proceso.n8n.json" });
  if (p) await write(p);
};

modeler.on("commandStack.changed", () => (dirty = true));

// Agents edit the same file through MCP: reload when it changes on disk, unless the
// person has unsaved edits (then say so instead of overwriting them).
setInterval(async () => {
  if (!path) return;
  try {
    const m = await invoke("file_mtime", { path });
    if (m === mtime) return;
    if (dirty) return status("El archivo cambió en disco; guarda o ábrelo de nuevo", true);
    await load(path);
    status("Actualizado desde disco");
  } catch {
    /* file briefly missing while being rewritten */
  }
}, 1000);

await show(EMPTY);
$("file").textContent = "Sin guardar";
if (import.meta.env.DEV) window.modeler = modeler; // for poking at it from devtools
