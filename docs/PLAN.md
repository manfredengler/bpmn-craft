# Plan

## Decisiones (2026-12-18)

- **Núcleo en Rust y un solo registro de tools** (`crates/core/src/tools.rs`), compartido por la CLI y el MCP, igual que en storytold/craft-anything.
- **GUI nativa en egui** (2026-12-18, reemplaza la primera versión con Tauri + bpmn-js): la licencia de bpmn.io agrega una condición sobre la marca de agua que no es OSI. Además, el editor edita el mismo `Diagram` que el MCP.
- **BPMN 2.0 XML es el formato pivote.** Los demás formatos se convierten desde y hacia el modelo.
- **Colaboración = git + MCP.** El editor recarga cuando un agente cambia el archivo. El tiempo real va en la fase 4.
- **Licencia MIT OR Apache-2.0.**

## Fases

El detalle de pendientes e ideas está en [TODO.md](../TODO.md).

1. ✅ Modelo, BPMN XML, layout, validación, CLI y MCP. Mermaid, Excalidraw, n8n, Bizagi (vía BPMN 2.0) y SVG. Editor nativo egui.
2. ✅ Pools, carriles, subprocesos expandidos y message flows en el modelo, los cinco formatos, las tools y el editor. La geometría de pools, carriles y subprocesos se deriva del contenido (no se guarda). Pendiente de esta fase: instaladores (.dmg, .msi, .deb), mensajes de validación traducidos, carriles anidados y data objects.
3. **Lucidchart**: export a `.vsdx` (Lucid lo importa) o a su "Standard Import" (`.lucid`, JSON) vía API. **Miro**: REST API v2 (shapes y connectors), con token del usuario.
4. Colaboración en tiempo real: CRDT (`yrs`) sobre WebSocket, con el mismo registro de tools.
5. **Appian**: sus process models viajan en paquetes propietarios (zip + XML) y hay que estudiar el formato. Mientras tanto, la vía es BPMN 2.0.
6. Plugins: servidores MCP externos que agregan formatos o tools sin recompilar.

## n8n y similares

- **n8n** (hecho): una tarea pasa a `No Op` (para reemplazar por el nodo real), un gateway exclusivo o inclusivo a `If`/`Switch`, y un evento de inicio a trigger. Los workflows de n8n importados reciben un evento de fin y etiquetas `true`/`false`.
- **Pierde:** eventos intermedios con semántica (timers, mensajes), compensación, subprocesos y joins paralelos (hoy son `No Op`, no `Merge`).
- **Siguientes candidatos:** Node-RED, Activepieces y Windmill tienen JSON abierto y se mapean igual. Para *ejecutar* el BPMN sin convertirlo están Flowable y Operaton, ambos open source.
