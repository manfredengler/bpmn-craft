# bpmn-craft

[Español](README.md) · **English**

BPMN diagrams for people and agents. 100% Rust and open source: a core library, a built-in MCP server and a native editor for macOS, Windows and Linux.

> **Version 0.3.0**: timer and condition expressions, data objects and annotations, sublanes, multi-select with align, copy and paste, a light or dark theme and colours per kind of element with checked contrast. See [CHANGELOG](CHANGELOG.md) · [Roadmap and ideas](TODO.md) · [How to run and extend it](CONTRIBUTING.md) (these documents are in Spanish).

[![CI](https://github.com/manfredengler/bpmn-craft/actions/workflows/ci.yml/badge.svg)](https://github.com/manfredengler/bpmn-craft/actions/workflows/ci.yml) [![Release](https://img.shields.io/github/v/release/manfredengler/bpmn-craft)](https://github.com/manfredengler/bpmn-craft/releases/latest)

![bpmn-craft demo: an agent draws the process over MCP and a person edits it in the editor](docs/media/demo.webp)

[High-quality video (MP4, 26 s)](docs/media/demo.mp4)

## Purpose

Modeling business processes today means picking one tool (Bizagi, Lucidchart, Miro, Camunda…) and staying there. AI agents, on top of that, have no standard way to draw or edit those diagrams.

bpmn-craft aims for three things:

1. **Agents can model processes.** Any MCP client (Claude Code, Claude Desktop, Cursor…) creates, edits, validates and converts BPMN diagrams through concrete tools instead of writing XML blindly.
2. **A diagram is not locked into one app.** One shared model and round-trip converters between BPMN 2.0, Mermaid, Excalidraw and n8n.
3. **People and agents work on the same file.** Diagrams are plain text files you can version in git. The editor reloads on its own when an agent changes the file and never overwrites unsaved work.

Principles: **minimal** (one model, one tool registry, one module per format), **extensible** (adding a format or a tool touches a single place) and **strictly free licences** (our code and direct dependencies are MIT or Apache-2.0; everything else only under OSI-approved permissive licences, checked by `cargo deny` on every change).

## Scope

**Included (v0.10.0)**

- The process and collaboration elements of BPMN 2.0.2, one by one ([inventory, in Spanish](docs/bpmn-cobertura.md)): start, intermediate, boundary (interrupting or not) and end events with every trigger (message, timer, signal, conditional, error, escalation, compensation, link, cancel, terminate, multiple and parallel multiple); every kind of task (a receive task can start the process) and call activity; subprocesses, event subprocesses, transactions and ad hoc subprocesses; loop, multi-instance and compensation markers, with their conditions; exclusive, parallel, inclusive, complex and event-based gateways; sequence flows (with conditions or default) and message flows; data objects (and collections) and data stores with a state, annotations and groups; pools, lanes and sublanes.
- Import and export: BPMN 2.0 (Bizagi, Camunda, Flowable, Signavio, bpmn.io), Mermaid, Excalidraw and n8n (round trip without loss, [tested against real n8n](docs/compatibilidad.md#n8n)). Export to SVG. What the model does not read (vendor extensions, named messages and errors, activity inputs and outputs) is kept as is on save: [97 % of the OMG suite](docs/compatibilidad.md) without loss.
- Automatic lane-by-lane layout, validation with errors and warnings apart (a broken file opens up to where it was well written), a CLI and an MCP server over stdio.
- Native desktop editor with undo, zoom, drag-to-connect, rename in place (double click), pool and lane sizes by hand, z-order, line jumps where flows cross, earlier versions on save (optional), multi-select, copy and paste, align, light or dark theme, colours per kind of element, a choice of font (the bundled one, an installed one or a file) and reload from disk, in Spanish or English following the system language (or `BPMN_CRAFT_LANG=es|en`).
- Installers for macOS (`.dmg`), Windows (`.msi` and `.exe`) and Linux (`.deb` and `.AppImage`), with the CLI included.

**Not included (for now)**

- Running processes: bpmn-craft models, it is not an engine. To run BPMN there are Flowable or Operaton; to automate, the n8n export.
- Choreographies and conversations, and editing messages, errors and execution properties (kept, but not edited; [list, in Spanish](TODO.md#pendiente-del-estándar-más-adelante-o-buscando-ayuda)). A `.bpmn` with choreographies or conversations can be opened, but it is not overwritten, so no data is lost.
- Lucidchart, Miro and Appian (under evaluation, see [TODO](TODO.md)), real-time collaboration and a web version (under evaluation, [#8](https://github.com/manfredengler/bpmn-craft/issues/8)).

## Quick start

**Install**: download the installer for your system from [Releases](https://github.com/manfredengler/bpmn-craft/releases/latest). The installers are not signed yet: on macOS, right-click → Open the first time; on Windows, SmartScreen asks you to confirm.

**From source**:

Requires [Rust](https://rustup.rs) 1.96 or later.

```sh
git clone https://github.com/manfredengler/bpmn-craft
cd bpmn-craft
cargo build --release

# open the editor with an example
cargo run --release -p bpmn-craft-desktop -- examples/alta-cliente.bpmn

# convert between formats
./target/release/bpmn-craft convert examples/alta-cliente.bpmn process.mmd

# connect the MCP server to Claude Code, confined to a diagrams folder
claude mcp add bpmn-craft -- "$PWD/target/release/bpmn-craft" mcp --root /path/to/diagrams
```

Then just ask the agent, for example: *"Draw in onboarding.bpmn the process for onboarding a customer, with Sales and Operations lanes"*.

## Claude

### Plugin for Claude Code

The plugin connects the bpmn-craft MCP server (confined to the project folder) and adds a skill with BPMN modeling good practices.

```text
/plugin marketplace add manfredengler/bpmn-craft
/plugin install bpmn-craft@bpmn-craft
```

On Claude Code 2.1.275 or later one line is enough: `/plugin install bpmn-craft --marketplace manfredengler/bpmn-craft`.

The plugin needs the `bpmn-craft` command on your `PATH`:

| System | How |
|---|---|
| macOS (from the `.dmg`) | `sudo ln -sf /Applications/bpmn-craft.app/Contents/MacOS/bpmn-craft /usr/local/bin/bpmn-craft` |
| Linux (`.deb`) | Already in `/usr/bin` |
| Windows (`.msi`) | Add `C:\Program Files\bpmn-craft` to your `PATH` |
| Any, with Rust | `cargo install --locked --git https://github.com/manfredengler/bpmn-craft bpmn-craft` |

### Without the plugin: a prompt

Paste this into Claude Code (or any agent with a terminal) inside your diagrams folder:

```text
Connect bpmn-craft as this project's MCP server: check that the `bpmn-craft` command exists
(if not, install it with `cargo install --locked --git https://github.com/manfredengler/bpmn-craft bpmn-craft`),
then run `claude mcp add bpmn-craft --scope project -- bpmn-craft mcp --root .` and confirm with
`claude mcp list`. Then use its tools to model BPMN processes: draft with diagram_put,
change with node_add/flow_add, and always run diagram_validate with lang "en" at the end.
```

### Claude Desktop and other MCP clients

Add this to the client's MCP configuration (in Claude Desktop: Settings → Developer → Edit config), with absolute paths:

```json
{
  "mcpServers": {
    "bpmn-craft": {
      "command": "/usr/local/bin/bpmn-craft",
      "args": ["mcp", "--root", "/Users/you/diagrams"]
    }
  }
}
```

## Formats

| Extension | App | Import | Export | Notes |
|---|---|---|---|---|
| `.bpmn` / `.xml` | BPMN 2.0: **Bizagi**, Camunda, Flowable, Signavio, bpmn.io | ✅ | ✅ | Pivot format. Pools, lanes, subprocesses, message flows and event triggers. |
| `.mmd` | **Mermaid** `flowchart` | ✅ | ✅ | The exact type travels in `%% bpmn:` comments. Pools, lanes and subprocesses are `subgraph`s; message flows are `-.->`. |
| `.excalidraw` | **Excalidraw** | ✅ | ✅ | The type travels in `customData`; hand-drawn scenes can be read too. |
| `.n8n.json` | **n8n** | ✅ | ✅ | Runnable skeleton: a manual trigger (or `Schedule Trigger` when the start is a timer), `If`/`Switch` and a `No Op` for each step. n8n has no message flows or pool names. |
| `.svg` | image | — | ✅ | |
| `.json` | internal model | ✅ | ✅ | |

## MCP server

`bpmn-craft mcp --root <folder>` exposes these tools. They only read and write inside `--root`:

| Tool | What it does |
|---|---|
| `diagram_put` | Creates or replaces a whole diagram in one call (the fastest way to draft). |
| `diagram_get` | Returns the diagram as JSON. |
| `node_add`, `node_update`, `node_remove` | Add, change (name, type, event trigger, `expr`/`time` expression, lane, pool or subprocess) or remove elements. |
| `flow_add`, `flow_update`, `flow_remove` | Connect, change (name, `condition`) or disconnect. With `message: true`, a message flow; to or from data and annotations, an association. |
| `container_add`, `container_remove`, `rename` | Pools, lanes and sublanes (`parent`). |
| `container_resize` | Width of the pools or height of a lane, by hand. |
| `diagram_layout`, `diagram_validate`, `diagram_convert`, `formats` | Lay out, validate (errors and warnings apart, in Spanish or English with `lang: "en"`), convert and list formats. |

The same tools work from the terminal: `bpmn-craft tools` lists them and `bpmn-craft call <tool> '<json>' --root <folder>` runs any of them.

## Desktop editor

A native Rust editor ([egui](https://github.com/emilk/egui)), with no webview and no Node.

![The editor in English with a task selected and its properties panel](docs/media/editor-en.webp)

![Event types: timer, conditional, message, signal and terminate](docs/media/eventos.webp)

| Colours per kind, light theme | Shape and icon only, orange accent, multi-select |
|---|---|
| ![Complaint process with data objects, an annotation and sublanes in the light theme](docs/media/colores.webp) | ![Three tasks selected with the align panel](docs/media/seleccion.webp) |

- **Add**: pick a type in the palette. If something is selected, the new element is connected after it.
- **Connect**: drag the blue dot of the selected element onto another one, or onto empty space to create a connected task. Between different pools it creates a message flow.
- **Move**: drag elements. Dropping one into another lane or subprocess moves it inside.
- **Pools and lanes**: the **➕ Pool** and **➕ Lane** buttons; select them by their title strip. The **Inside** combo moves an element into any container.
- **Events**: the **Trigger** combo sets what an event reacts to, offering only what BPMN allows for that event. A timer has **When** (duration, date or cycle) and its value (`PT48H`); a conditional event, its condition.
- **Flows**: name and condition (`${amount > 1000}`). Data and annotations connect like everything else and are linked by a dotted association.
- **Multi-select**: Shift or ⌘/Ctrl + click, Shift + drag on the background, or ⌘/Ctrl+A. The panel aligns, spreads, duplicates or deletes the group; drag any of them to move it.
- **Sublanes**: select a lane and use **➕ Sublane**.
- **View**: drag the background or scroll; zoom with ⌘/Ctrl + scroll or pinch.
- **Settings**: the **⚙ Settings** menu picks the language, the theme (like the system, light or dark), the grid, colours per kind of element and the main colour, and remembers them. Without colours per kind, everything is drawn with shape and icon only, in the main colour.
- **Shortcuts**: ⌘/Ctrl+Z undo, ⌘/Ctrl+Shift+Z redo, Delete removes, ⌘/Ctrl+S saves, ⌘/Ctrl+C, X and V copy, cut and paste, ⌘/Ctrl+D duplicates, ⌘/Ctrl+A selects all and Esc clears the selection.

## Contributing

- Found a bug, have an idea, or need another format? Open an [issue](https://github.com/manfredengler/bpmn-craft/issues/new/choose), in English or Spanish; there are templates for each case.
- Ideas under evaluation are in [TODO.md](TODO.md) and discussed in issues labelled `en evaluación`.
- To run, test and extend the project: [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

MIT OR Apache-2.0, at your option. The direct dependencies (egui, eframe, rfd, sys-locale, quick-xml, serde, anyhow) are MIT or Apache-2.0 as well. Some transitive dependencies of the graphics stack use other OSI-approved permissive licences (BSD, ISC, Zlib, BSL-1.0, Unicode-3.0), and the fonts bundled with egui use free font licences (Ubuntu Font Licence and SIL OFL); the exact list is in [deny.toml](deny.toml).

### Trademarks

Bizagi, Camunda, Flowable, Signavio, bpmn.io, Mermaid, Excalidraw, n8n, Lucidchart, Miro, Appian, Claude and the other product names are trademarks of their respective owners. They are mentioned only to describe format compatibility; bpmn-craft is not affiliated with or endorsed by any of them.
