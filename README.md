# bpmn-craft

**Español** · [English](README.en.md)

Diagramas BPMN para personas y agentes. 100% Rust y open source: núcleo, servidor MCP incorporado y editor nativo para macOS, Windows y Linux.

> **Versión 0.3.0**: expresiones de temporizadores y condiciones, objetos de datos y anotaciones, subcarriles, selección múltiple con alinear, copiar y pegar, tema claro u oscuro y colores por tipo de elemento con contraste verificado. Ver [CHANGELOG](CHANGELOG.md) · [Pendientes e ideas](TODO.md) · [Cómo ejecutar y extender](CONTRIBUTING.md)

[![CI](https://github.com/manfredengler/bpmn-craft/actions/workflows/ci.yml/badge.svg)](https://github.com/manfredengler/bpmn-craft/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/manfredengler/bpmn-craft)](https://github.com/manfredengler/bpmn-craft/releases/latest)

![Demo de bpmn-craft: un agente dibuja el proceso por MCP y la persona lo edita en el editor](docs/media/demo.webp)

[Video en alta calidad (MP4, 26 s)](docs/media/demo.mp4)

## Propósito

Modelar procesos de negocio hoy obliga a elegir una herramienta (Bizagi, Lucidchart, Miro, Camunda…) y quedarse en ella. Los agentes de IA, además, no tienen una forma estándar de dibujar o editar esos diagramas.

bpmn-craft busca tres cosas:

1. **Que un agente pueda modelar procesos.** Cualquier cliente MCP (Claude Code, Claude Desktop, Cursor…) crea, edita, valida y convierte diagramas BPMN con tools concretas, no generando XML a ciegas.
2. **Que el diagrama no quede atrapado en una app.** Un modelo común y conversores de ida y vuelta entre BPMN 2.0, Mermaid, Excalidraw y n8n.
3. **Que personas y agentes trabajen sobre el mismo archivo.** Los diagramas son archivos de texto versionables en git. El editor recarga solo cuando un agente cambia el archivo y nunca pisa cambios sin guardar.

Principios: **minimalista** (un modelo, un registro de tools, un módulo por formato), **extensible** (agregar un formato o una tool toca un solo lugar) y **licencias estrictamente libres** (código y dependencias directas MIT o Apache-2.0; el resto solo con licencias permisivas aprobadas por la OSI, verificado por `cargo deny` en cada cambio).

## Alcance

**Incluye (v0.10.0)**

- Los elementos de proceso y colaboración de BPMN 2.0.2, uno por uno ([inventario](docs/bpmn-cobertura.md)): eventos de inicio, intermedios, de borde (que interrumpen o no) y de fin, con todos sus disparadores (mensaje, temporizador, señal, condición, error, escalamiento, compensación, enlace, cancelación, terminación, múltiple y múltiple paralelo); tareas de todos los tipos (la de recepción puede iniciar el proceso) y llamada a proceso; subprocesos, subprocesos de evento, transacciones y subprocesos ad hoc; marcadores de bucle, multiinstancia y compensación, con sus condiciones; compuertas exclusiva, paralela, inclusiva, compleja y basada en eventos; flujos de secuencia (con condición o por defecto) y de mensaje; objetos de datos (y colecciones) y almacenes con estado, anotaciones y grupos; pools, carriles y subcarriles.
- Import y export: BPMN 2.0 (Bizagi, Camunda, Flowable, Signavio, bpmn.io), Mermaid, Excalidraw y n8n (de ida y vuelta sin pérdida, [probado con n8n real](docs/compatibilidad.md#n8n)). Export a SVG. Lo que el modelo no lee (extensiones del fabricante, mensajes y errores con nombre, entradas y salidas de actividades) se conserva tal cual al guardar: [97 % de la suite del OMG](docs/compatibilidad.md) sin pérdida.
- Ordenamiento automático por carriles, validación con errores y advertencias por separado (un archivo roto se abre hasta donde estaba bien escrito), CLI y servidor MCP por stdio.
- Editor de escritorio nativo con deshacer, zoom, conexión por arrastre, renombrar en el lugar (doble clic), tamaño de pools y carriles a mano, orden en el eje Z, saltos en los cruces de flujos, versiones anteriores al guardar (opcional), selección múltiple, copiar y pegar, alinear, tema claro u oscuro, colores por tipo de elemento, tipografía elegible (la incluida, una instalada o un archivo) y recarga desde disco, en español o inglés según el idioma del sistema (o `BPMN_CRAFT_LANG=es|en`).
- Instaladores para macOS (`.dmg`), Windows (`.msi` y `.exe`) y Linux (`.deb` y `.AppImage`), con la CLI incluida.

**No incluye (por ahora)**

- Ejecutar procesos: bpmn-craft modela, no es un motor. Para ejecutar BPMN están Flowable u Operaton; para automatizar, el export a n8n.
- Coreografías y conversaciones, y editar mensajes, errores y propiedades de ejecución (se conservan, pero no se editan; [lista](TODO.md#pendiente-del-estándar-más-adelante-o-buscando-ayuda)). Un `.bpmn` con coreografías o conversaciones se puede abrir, pero no se sobrescribe para no perder datos.
- Lucidchart, Miro y Appian (en evaluación, ver [TODO](TODO.md)), colaboración en tiempo real y versión web (en evaluación, [#8](https://github.com/manfredengler/bpmn-craft/issues/8)).

## Inicio rápido

**Instalar**: descarga el instalador de tu sistema en [Releases](https://github.com/manfredengler/bpmn-craft/releases/latest). Los instaladores aún no están firmados: en macOS ábrelo con clic derecho → Abrir la primera vez; en Windows, SmartScreen pide confirmar.

**Desde el código**:

Requiere [Rust](https://rustup.rs) 1.96 o superior.

```sh
git clone https://github.com/manfredengler/bpmn-craft
cd bpmn-craft
cargo build --release

# abrir el editor con un ejemplo
cargo run --release -p bpmn-craft-desktop -- examples/alta-cliente.bpmn

# convertir entre formatos
./target/release/bpmn-craft convert examples/alta-cliente.bpmn proceso.mmd

# conectar el MCP a Claude Code, confinado a una carpeta de diagramas
claude mcp add bpmn-craft -- "$PWD/target/release/bpmn-craft" mcp --root /ruta/a/diagramas
```

Luego basta con pedirle al agente, por ejemplo: *"Dibuja en alta.bpmn el proceso de alta de un cliente con carriles Ventas y Operaciones"*.

## Claude

### Plugin para Claude Code

El plugin conecta el servidor MCP de bpmn-craft (confinado a la carpeta del proyecto) y agrega una skill con buenas prácticas de modelado BPMN.

```text
/plugin marketplace add manfredengler/bpmn-craft
/plugin install bpmn-craft@bpmn-craft
```

En Claude Code 2.1.275 o posterior basta una línea: `/plugin install bpmn-craft --marketplace manfredengler/bpmn-craft`.

El plugin necesita el comando `bpmn-craft` en el `PATH`:

| Sistema | Cómo |
|---|---|
| macOS (desde el `.dmg`) | `sudo ln -sf /Applications/bpmn-craft.app/Contents/MacOS/bpmn-craft /usr/local/bin/bpmn-craft` |
| Linux (`.deb`) | Ya queda en `/usr/bin` |
| Windows (`.msi`) | Agrega `C:\Program Files\bpmn-craft` al `PATH` |
| Cualquiera, con Rust | `cargo install --locked --git https://github.com/manfredengler/bpmn-craft bpmn-craft` |

### Sin plugin: un prompt

Pega esto en Claude Code (o en cualquier agente con terminal) dentro de la carpeta de tus diagramas:

```text
Conecta bpmn-craft como servidor MCP de este proyecto: verifica que el comando `bpmn-craft` exista
(si no, instálalo con `cargo install --locked --git https://github.com/manfredengler/bpmn-craft bpmn-craft`),
luego ejecuta `claude mcp add bpmn-craft --scope project -- bpmn-craft mcp --root .` y confirma con
`claude mcp list`. Después usa sus tools para modelar procesos BPMN: borrador con diagram_put,
cambios con node_add/flow_add y siempre diagram_validate al terminar.
```

### Claude Desktop y otros clientes MCP

Agrega a la configuración MCP del cliente (en Claude Desktop: Configuración → Desarrollador → Editar configuración), con rutas absolutas:

```json
{
  "mcpServers": {
    "bpmn-craft": {
      "command": "/usr/local/bin/bpmn-craft",
      "args": ["mcp", "--root", "/Users/tu-usuario/diagramas"]
    }
  }
}
```

## Formatos

| Extensión | App | Import | Export | Notas |
|---|---|---|---|---|
| `.bpmn` / `.xml` | BPMN 2.0: **Bizagi**, Camunda, Flowable, Signavio, bpmn.io | ✅ | ✅ | Formato pivote. Pools, carriles, subprocesos y message flows. |
| `.mmd` | **Mermaid** `flowchart` | ✅ | ✅ | El tipo exacto viaja en comentarios `%% bpmn:`. Pools, carriles y subprocesos son `subgraph`; los message flows, `-.->`. |
| `.excalidraw` | **Excalidraw** | ✅ | ✅ | El tipo viaja en `customData`; también lee escenas dibujadas a mano. |
| `.n8n.json` | **n8n** | ✅ | ✅ | Esqueleto ejecutable: trigger manual (o `Schedule Trigger` si el inicio es un temporizador), `If`/`Switch` y `No Op` en cada paso. n8n no tiene message flows ni nombres de pool. |
| `.svg` | imagen | — | ✅ | |
| `.json` | modelo interno | ✅ | ✅ | |

## Servidor MCP

`bpmn-craft mcp --root <carpeta>` expone estas tools. Solo leen y escriben dentro de `--root`:

| Tool | Qué hace |
|---|---|
| `diagram_put` | Crea o reemplaza un diagrama completo en una llamada (la forma más rápida de hacer un borrador). |
| `diagram_get` | Devuelve el diagrama como JSON. |
| `node_add`, `node_update`, `node_remove` | Agrega, modifica (nombre, tipo, disparador de evento, expresión `expr`/`time`, carril, pool o subproceso) o elimina elementos. |
| `flow_add`, `flow_update`, `flow_remove` | Conecta, modifica (nombre, `condition`) o desconecta. Con `message: true`, un message flow; hacia o desde datos y anotaciones, una asociación. |
| `container_add`, `container_remove`, `rename` | Pools, carriles y subcarriles (`parent`). |
| `container_resize` | Ancho de los pools o alto de un carril, a mano. |
| `diagram_layout`, `diagram_validate`, `diagram_convert`, `formats` | Ordena, valida (errores y advertencias por separado, en español o en inglés con `lang: "en"`), convierte y lista formatos. |

Las mismas tools funcionan desde la terminal: `bpmn-craft tools` las lista y `bpmn-craft call <tool> '<json>' --root <carpeta>` ejecuta cualquiera.

## Editor de escritorio

Editor nativo en Rust ([egui](https://github.com/emilk/egui)), sin webview ni Node.

| Un agente construye el proceso | Selección y propiedades | Subprocesos y message flows |
|---|---|---|
| ![Proceso a medio construir](docs/media/agente.webp) | ![Tarea seleccionada con su panel de propiedades](docs/media/editor.webp) | ![Subproceso seleccionado](docs/media/subproceso.webp) |

![Tipos de evento: temporizador, condición, mensaje, señal y terminación](docs/media/eventos.webp)

| Colores por tipo, tema claro | Solo forma e ícono, acento naranja, selección múltiple |
|---|---|
| ![Reclamo con objetos de datos, anotación y subcarriles en tema claro](docs/media/colores.webp) | ![Tres tareas seleccionadas con el panel de alinear](docs/media/seleccion.webp) |

- **Agregar**: elige un tipo en la paleta. Si hay algo seleccionado, el nuevo elemento queda conectado después.
- **Conectar**: arrastra el punto azul del elemento seleccionado hasta otro, o hasta un espacio vacío para crear una tarea conectada. Entre pools distintos se crea un message flow.
- **Mover**: arrastra los elementos. Al soltar uno en otro carril o subproceso, pasa a estar dentro de él.
- **Pools y carriles**: botones **➕ Pool** y **➕ Carril**; se seleccionan por su franja de título. El combo **Dentro de** mueve un elemento a cualquier contenedor.
- **Eventos**: el combo **Disparador** define a qué reacciona un evento, con solo las opciones que BPMN permite para ese evento. Un temporizador tiene **Cuándo** (duración, fecha o ciclo) y su valor (`PT48H`); un evento condicional, su condición.
- **Flujos**: nombre y condición (`${monto > 1000}`). Datos y anotaciones se conectan igual que el resto y quedan unidos por una asociación punteada.
- **Selección múltiple**: Shift o ⌘/Ctrl + clic, Shift + arrastre en el fondo o ⌘/Ctrl+A. El panel alinea, reparte, duplica o elimina el grupo; se mueve arrastrando cualquiera de ellos.
- **Subcarriles**: selecciona un carril y usa **➕ Subcarril**.
- **Vista**: arrastra el fondo o usa la rueda; zoom con ⌘/Ctrl + rueda o pellizco.
- **Configuración**: el menú **⚙ Configuración** elige el idioma, el tema (como el sistema, claro u oscuro), la grilla, los colores por tipo de elemento y el color principal, y los recuerda. Sin colores por tipo, todo se dibuja solo con forma e ícono en el color principal.
- **Atajos**: ⌘/Ctrl+Z deshace, ⌘/Ctrl+Shift+Z rehace, Supr borra, ⌘/Ctrl+S guarda, ⌘/Ctrl+C, X y V copian, cortan y pegan, ⌘/Ctrl+D duplica, ⌘/Ctrl+A selecciona todo y Esc quita la selección.

## Participar

- ¿Encontraste un error, tienes una idea o necesitas otro formato? Abre un [issue](https://github.com/manfredengler/bpmn-craft/issues/new/choose); hay plantillas para cada caso.
- Las ideas en evaluación están en [TODO.md](TODO.md) y se discuten en issues con la etiqueta `en evaluación`.
- Para ejecutar, probar y extender el proyecto: [CONTRIBUTING.md](CONTRIBUTING.md).

## Licencia

MIT OR Apache-2.0, a tu elección. Las dependencias directas (egui, eframe, rfd, sys-locale, quick-xml, serde, anyhow) también son MIT o Apache-2.0. Algunas dependencias transitivas del stack gráfico usan otras licencias permisivas aprobadas por la OSI (BSD, ISC, Zlib, BSL-1.0, Unicode-3.0) y las fuentes que egui incluye usan licencias libres de fuentes (Ubuntu Font Licence y SIL OFL); la lista exacta está en [deny.toml](deny.toml).

### Marcas

Bizagi, Camunda, Flowable, Signavio, bpmn.io, Mermaid, Excalidraw, n8n, Lucidchart, Miro, Appian, Claude y los demás nombres de productos son marcas de sus respectivos dueños. Se mencionan solo para describir compatibilidad de formatos; bpmn-craft no está afiliado a ninguno de ellos ni cuenta con su respaldo.
