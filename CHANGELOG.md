# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/); versiones según [SemVer](https://semver.org/lang/es/). Mientras la versión sea 0.x, el formato JSON interno y las tools MCP pueden cambiar entre versiones menores.

## [0.1.0] - 2026-12-18

Primera versión pública.

### Núcleo (`bpmn-craft-core`)

- Modelo BPMN con 18 tipos de elemento: eventos (inicio, intermedio que lanza o espera, fin), tareas (genérica, usuario, servicio, script, manual, envío, recepción, regla de negocio), llamada a proceso, subproceso y compuertas (exclusiva, paralela, inclusiva, basada en eventos).
- Pools (participantes), carriles, subprocesos abiertos con contenido anidado, flujos de secuencia y message flows.
- La geometría de pools, carriles y subprocesos se calcula a partir de su contenido: no se guarda, así que no puede quedar desfasada.
- Ordenamiento automático de izquierda a derecha por orden de flujo, carril por carril y dentro de cada subproceso; tolera ciclos.
- Validación estructural: falta inicio o fin, elementos sin entrada o salida, compuertas que no bifurcan ni unen, ids duplicados, elementos fuera de pool o de carril, flujos de secuencia que cruzan pools o bordes de subproceso, message flows dentro de un mismo pool.
- Protección contra pérdida de datos: un `.bpmn` con elementos que el modelo no cubre (data objects, anotaciones, carriles anidados…) no se sobrescribe; se puede guardar como un archivo nuevo.

### Formatos

- **BPMN 2.0 XML** (Bizagi, Camunda, Flowable, Signavio, bpmn.io): lectura con o sin prefijos (`bpmn:`, `bpmn2:`), `collaboration`, `participant`, `laneSet`, `subProcess` anidado, `messageFlow` y posiciones de BPMN DI. Escritura con DI completo, incluidos pools, carriles y subprocesos expandidos.
- **Mermaid** `flowchart`: pools, carriles y subprocesos como `subgraph`; message flows como `-.->`; el tipo exacto viaja en comentarios `%% bpmn:`. Lee diagramas escritos a mano (cadenas, etiquetas, subgraphs).
- **Excalidraw**: formas, flechas enlazadas, pools y carriles como rectángulos; el tipo y la pertenencia viajan en `customData`. Lee escenas dibujadas a mano.
- **n8n**: workflow con trigger manual, `If` / `Switch` y `No Op` para cada paso; carril y subproceso viajan en las notas. Importa workflows ajenos agregando un evento de fin.
- **SVG**: export con la misma apariencia que el editor.

### CLI y servidor MCP (`bpmn-craft`)

- `convert`, `tools`, `call <tool> <json>` y `mcp --root <carpeta>` (JSON-RPC por stdio).
- 14 tools: `formats`, `diagram_get`, `diagram_put`, `node_add`, `node_update`, `node_remove`, `flow_add`, `flow_remove`, `container_add`, `container_remove`, `rename`, `diagram_layout`, `diagram_validate`, `diagram_convert`.
- Las tools no pueden leer ni escribir fuera de `--root`.

### Editor de escritorio (`bpmn-craft-desktop`)

- Editor nativo egui para macOS, Windows y Linux, en español.
- Paleta, panel de propiedades, validación en vivo, deshacer y rehacer, zoom y desplazamiento, conexión por arrastre, ajuste a la grilla.
- Pools y carriles: crear, renombrar y eliminar; al soltar un elemento en otro carril o subproceso abierto, cambia de contenedor.
- Recarga el archivo cuando un agente lo modifica por MCP, sin pisar nunca cambios sin guardar.

### Limitaciones conocidas

- No hay binarios ni instaladores: se compila con `cargo build --release`.
- Los mensajes de validación están en inglés.
- No se modelan tipos de evento (timer, mensaje, error), data objects, anotaciones ni carriles anidados.
- n8n pierde los message flows y los nombres de los pools; las uniones paralelas pasan como `No Op`, no como `Merge`.
- Los emoji de los marcadores de tarea están probados en macOS; en Windows y Linux falta verificarlos.

[0.1.0]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.1.0
