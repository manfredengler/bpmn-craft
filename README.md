# bpmn-craft

Diagramas BPMN para personas y agentes. Núcleo en Rust, servidor MCP incorporado y editor de escritorio para macOS, Windows y Linux. Importa y exporta BPMN 2.0, Mermaid, Excalidraw y n8n.

- **Agéntico**: cualquier agente MCP (Claude Code, Claude Desktop, Cursor…) dibuja, edita, valida y convierte procesos.
- **Colaborativo**: los diagramas son archivos versionables en git. El editor recarga solo cuando un agente cambia el archivo.
- **Minimalista y extensible**: un modelo, un registro de tools y un módulo por formato.

## Formatos

| Extensión | App | Import | Export | Notas |
|---|---|---|---|---|
| `.bpmn` / `.xml` | BPMN 2.0: **Bizagi**, Camunda, Flowable, Signavio, bpmn.io | ✅ | ✅ | Formato pivote. Bizagi Modeler importa y exporta BPMN 2.0. |
| `.mmd` | **Mermaid** `flowchart` | ✅ | ✅ | Mermaid no tiene BPMN, así que el tipo exacto viaja en comentarios `%% bpmn:`. |
| `.excalidraw` | **Excalidraw** | ✅ | ✅ | El tipo viaja en `customData`; también lee escenas dibujadas a mano. |
| `.n8n.json` | **n8n** | ✅ | ✅ | Esqueleto ejecutable: trigger manual, `If`/`Switch` y `No Op` donde va cada paso. |
| `.svg` | imagen | — | ✅ | Desde el editor. |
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

Tools: `diagram_put` (borrador completo en una llamada), `node_add`, `node_update`, `node_remove`, `flow_add`, `flow_remove`, `diagram_layout`, `diagram_validate`, `diagram_convert`, `diagram_get` y `formats`. `bpmn-craft tools` las lista, y `bpmn-craft call <tool> '<json>'` ejecuta cualquiera desde la terminal.

Si un `.bpmn` tiene elementos que el modelo todavía no cubre (lanes, pools, data objects), las tools no lo editan en el lugar para no perder datos. Se puede abrir en el editor, que los conserva, o convertir a otro archivo.

## Editor de escritorio

Es una app [Tauri 2](https://tauri.app) que usa [bpmn-js](https://bpmn.io) como lienzo. Abre y guarda en cualquiera de los formatos anteriores.

```sh
cd apps/desktop
npm install
npm run tauri dev       # desarrollo
npm run tauri build     # instaladores .dmg / .msi / .deb / .AppImage
```

## Estructura

```
crates/core    modelo, layout, validación, formatos (bpmn, mermaid, excalidraw, n8n) y registro de tools
crates/cli     binario `bpmn-craft`: convert, call, mcp
apps/desktop   editor Tauri + bpmn-js
examples/      el mismo proceso en cada formato
```

**Agregar un formato:** crea un módulo en `crates/core/src/` con `parse(&str) -> Diagram` y `write(&Diagram) -> String`, y suma una entrada en `FORMATS`, `parse` y `render` de `lib.rs`.
**Agregar una tool:** suma una entrada en `specs()` y un brazo en `call` de `crates/core/src/tools.rs`. Queda disponible en la CLI y en el MCP a la vez.

## Licencia

MIT OR Apache-2.0. bpmn-js se distribuye bajo la licencia de bpmn.io (MIT con una condición): la marca de agua de bpmn.io en el lienzo no se puede quitar ni tapar.
