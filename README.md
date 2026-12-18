# bpmn-craft

Diagramas BPMN para personas y agentes. 100% Rust: núcleo, servidor MCP incorporado y editor nativo (egui) para macOS, Windows y Linux. Importa y exporta BPMN 2.0, Mermaid, Excalidraw y n8n.

- **Agéntico**: cualquier agente MCP (Claude Code, Claude Desktop, Cursor…) dibuja, edita, valida y convierte procesos.
- **Colaborativo**: los diagramas son archivos versionables en git. El editor trabaja sobre el mismo modelo que las tools del MCP y recarga solo cuando un agente cambia el archivo.
- **Minimalista y extensible**: un modelo, un registro de tools y un módulo por formato.

## Formatos

| Extensión | App | Import | Export | Notas |
|---|---|---|---|---|
| `.bpmn` / `.xml` | BPMN 2.0: **Bizagi**, Camunda, Flowable, Signavio, bpmn.io | ✅ | ✅ | Formato pivote. Bizagi Modeler importa y exporta BPMN 2.0. Pools, carriles, subprocesos y message flows. |
| `.mmd` | **Mermaid** `flowchart` | ✅ | ✅ | Mermaid no tiene BPMN, así que el tipo exacto viaja en comentarios `%% bpmn:`. Pools, carriles y subprocesos son `subgraph`; los message flows, `-.->`. |
| `.excalidraw` | **Excalidraw** | ✅ | ✅ | El tipo viaja en `customData`; también lee escenas dibujadas a mano. Pools y carriles son rectángulos de fondo. |
| `.n8n.json` | **n8n** | ✅ | ✅ | Esqueleto ejecutable: trigger manual, `If`/`Switch` y `No Op` donde va cada paso. Carril y subproceso viajan en las notas; n8n no tiene message flows ni nombres de pool. |
| `.svg` | imagen | — | ✅ | |
| `.json` | modelo interno | ✅ | ✅ | |

Lucidchart, Miro y Appian están en el [plan](docs/PLAN.md).

## Uso

```sh
cargo build --release -p bpmn-craft

# convertir
bpmn-craft convert proceso.bpmn proceso.n8n.json

# servir las tools por MCP, confinadas a una carpeta
bpmn-craft mcp --root ./diagramas
```

Para conectarlo a Claude Code:

```sh
claude mcp add bpmn-craft -- /ruta/a/bpmn-craft mcp --root /ruta/a/diagramas
```

Tools: `diagram_put` (borrador completo en una llamada), `node_add`, `node_update` (también mueve a un carril, pool o subproceso), `node_remove`, `flow_add` (con `message: true` para message flows), `flow_remove`, `container_add` y `container_remove` (pools y carriles), `rename`, `diagram_layout`, `diagram_validate`, `diagram_convert`, `diagram_get` y `formats`. `bpmn-craft tools` las lista, y `bpmn-craft call <tool> '<json>'` ejecuta cualquiera desde la terminal.

Si un `.bpmn` tiene elementos que el modelo todavía no cubre (data objects, anotaciones, carriles anidados), ni las tools ni el editor lo sobrescriben, para no perder datos. Se puede abrir y guardar como un archivo nuevo, o convertirlo.

## Editor de escritorio

Es un editor nativo en Rust ([egui](https://github.com/emilk/egui)), sin webview ni Node:

```sh
cargo run --release -p bpmn-craft-desktop -- proceso.bpmn
```

- Agregar elementos: elige un tipo en la paleta. Si hay un elemento seleccionado, el nuevo queda conectado después de él.
- Conectar: arrastra el punto azul del elemento seleccionado hasta otro elemento, o hasta un espacio vacío para crear una tarea conectada.
- Mover: arrastra los elementos (se ajustan a una grilla de 10). Al soltar uno en otro carril, pool o subproceso abierto, pasa a estar dentro de él; un subproceso arrastra a sus hijos.
- Pools y carriles: botones **➕ Pool** y **➕ Carril**. Se seleccionan por su franja de título. El combo **Dentro de** del panel derecho mueve un elemento a cualquier carril, pool o subproceso (así se abre un subproceso cerrado).
- Conectar elementos de pools distintos crea un message flow (punteado); la casilla **Flujo de mensaje** lo cambia a mano.
- Desplazar la vista: arrastra el fondo o usa la rueda. Zoom: ⌘/Ctrl + rueda, o pellizco.
- Atajos: ⌘/Ctrl+Z deshace, ⌘/Ctrl+Shift+Z rehace, Supr borra y ⌘/Ctrl+S guarda.
- El panel derecho tiene el nombre, el tipo, los problemas de validación y la lista de elementos (navegable con teclado).

## Estructura

```
crates/core    modelo, layout, validación, formatos (bpmn, mermaid, excalidraw, n8n) y registro de tools
crates/cli     binario `bpmn-craft`: convert, call, mcp
apps/desktop   editor nativo egui
examples/      el mismo proceso en cada formato
```

**Agregar un formato:** crea un módulo en `crates/core/src/` con `parse(&str) -> Diagram` y `write(&Diagram) -> String`, y suma una entrada en `FORMATS`, `parse` y `render` de `lib.rs`.
**Agregar una tool:** suma una entrada en `specs()` y un brazo en `call` de `crates/core/src/tools.rs`. Queda disponible en la CLI y en el MCP a la vez.

## Licencia

MIT OR Apache-2.0. Las dependencias directas (egui, eframe, rfd, quick-xml, serde, anyhow) también son MIT o Apache-2.0. Las fuentes que egui incluye usan licencias libres de fuentes (Ubuntu Font Licence y SIL OFL); antes de publicar binarios conviene revisar las dependencias transitivas con `cargo about` o `cargo deny`.
