# Ejecutar y extender bpmn-craft

Guía corta para correr el proyecto, probarlo y agregarle formatos, tools o elementos. Si algo no está claro, abre un issue con la plantilla **Pregunta**.

## 1. Ejecutar

Requisitos: [Rust](https://rustup.rs) 1.96 o superior. En Linux, el editor necesita además las bibliotecas de ventana habituales:

```sh
# Debian / Ubuntu
sudo apt install libxkbcommon-dev libgtk-3-dev libwayland-dev
```

```sh
cargo build --release                      # todo el workspace
cargo run --release -p bpmn-craft-desktop  # editor (opcional: ruta a un diagrama)
cargo run --release -p bpmn-craft -- tools # lista las tools del MCP
```

Comandos de la CLI (`target/release/bpmn-craft`):

| Comando | Para qué |
|---|---|
| `convert <entrada> <salida>` | Convierte según la extensión: `.bpmn`, `.mmd`, `.excalidraw`, `.n8n.json`, `.json`, `.svg`. |
| `tools` | Lista las tools con su esquema JSON. |
| `call <tool> '<json>' --root <carpeta>` | Ejecuta una tool desde la terminal, igual que la llamaría un agente. |
| `mcp --root <carpeta>` | Servidor MCP por stdio. `--root` es obligatorio: las tools no salen de esa carpeta. |

Ejemplo sin agente:

```sh
bpmn-craft call node_add '{"path":"demo.bpmn","kind":"startEvent","name":"Inicio"}' --root .
bpmn-craft call node_add '{"path":"demo.bpmn","kind":"userTask","name":"Revisar","after":"StartEvent_1"}' --root .
bpmn-craft call diagram_validate '{"path":"demo.bpmn"}' --root .
```

## 2. Probar

```sh
cargo test --workspace     # núcleo y editor (el editor se prueba sin ventana, con egui_kittest)
cargo lint                 # clippy sin avisos, incluidos los límites de complejidad
cargo fmt --all            # formato (rustfmt.toml)
cargo deny check           # licencias, vulnerabilidades y orígenes (instalar: cargo install cargo-deny)
```

Antes de abrir un PR, todo debe pasar; la [CI](.github/workflows/ci.yml) lo corre en Linux, macOS y Windows, más la versión mínima de Rust.

**Herramientas deterministas de calidad**

| Qué | Herramienta | Dónde se configura |
|---|---|---|
| Formato | rustfmt | `rustfmt.toml` |
| Lint, complejidad cognitiva, largo de funciones, anidamiento | clippy | `clippy.toml`, `[workspace.lints]` en `Cargo.toml` |
| Código `unsafe` | prohibido (`unsafe_code = "forbid"`) | `Cargo.toml` |
| Licencias, vulnerabilidades (RustSec), orígenes | cargo-deny | `deny.toml` |
| Versión mínima de Rust | `cargo check` con la `rust-version` declarada | `Cargo.toml` |

**Pruebas opcionales** (no corren en la CI; conviene pasarlas de vez en cuando y antes de una versión):

```sh
# Propiedades: diagramas al azar que deben volver iguales tras escribir y leer cada formato,
# y textos al azar que ningún lector puede hacer caer. Más casos: PROPTEST_CASES=5000.
cargo test -p bpmn-craft-core --release --test properties -- --ignored

# Fuzzing de los lectores, partiendo de los ejemplos (5 min por lector; pide nightly y cargo-fuzz).
rustup toolchain install nightly --profile minimal && cargo install cargo-fuzz
scripts/fuzz.sh            # o: scripts/fuzz.sh bpmn 600

# Galería de componentes del editor: cada pieza por separado, en claro y oscuro.
cargo run -p bpmn-craft-desktop -- --gallery
```

Si el fuzzing encuentra una falla, deja el archivo en `fuzz/artifacts/<lector>/`. Se corrige en el lector y se agrega un test con el caso mínimo, como `broken_attribute_names_are_not_kept` y `repeated_ids_get_a_suffix` y `a_lane_with_a_repeated_id_is_not_its_own_parent` en `crates/core/src/bpmn.rs`.

**Pre-commit** (recomendado): formato y clippy en cada commit; tests y cargo-deny en cada push.

```sh
pipx install pre-commit
pre-commit install --hook-type pre-commit --hook-type pre-push
pre-commit run --all-files
``` Si cambias un formato, regenera los ejemplos y revisa el diff:

```sh
for f in compra alta-cliente; do
  for e in mmd excalidraw n8n.json svg; do
    ./target/release/bpmn-craft convert examples/$f.bpmn examples/$f.$e
  done
done
```

### Instaladores

```sh
cargo install cargo-packager --locked
cargo build --release -p bpmn-craft-desktop -p bpmn-craft
cargo packager --release -p bpmn-craft-desktop   # .dmg / .deb / .msi y .exe según el sistema
```

La configuración está en `[package.metadata.packager]` de `apps/desktop/Cargo.toml`. Al subir un tag `vX.Y.Z`, el workflow [Release](.github/workflows/release.yml) los genera para todos los sistemas y publica la release con la sección del CHANGELOG. Para publicar: sube la versión en `Cargo.toml`, agrega la sección al CHANGELOG y crea el tag.

### Demo

```sh
./scripts/demo.sh
```

Renderiza el editor con `egui_kittest` y wgpu (sin ventana, siempre igual) y arma con ffmpeg `docs/media/demo.mp4`, `docs/media/demo.webp` y las imágenes clave. Requiere ffmpeg y libwebp (`img2webp`, `cwebp`). Regéneralo cuando cambie el editor o la versión.

## 3. Cómo está organizado

```
crates/core/src/
  lib.rs         modelo (Kind, Node, Flow, Pool, Lane, Diagram), edición, validación y tabla de formatos
  geom.rs        geometría derivada (pools, carriles, subprocesos), rutas de flujos y ordenamiento automático
  bpmn.rs        BPMN 2.0 XML           mermaid.rs     Mermaid flowchart
  excalidraw.rs  Excalidraw             n8n.rs         n8n workflow
  svg.rs         export SVG
  tools.rs       registro único de tools: lo usan la CLI y el servidor MCP
crates/cli       binario `bpmn-craft`: convert, tools, call y el servidor MCP (JSON-RPC por stdio)
apps/desktop     editor egui; edita el mismo `Diagram` que las tools
examples/        procesos de ejemplo en todos los formatos
```

Reglas del modelo que conviene conocer:

- Un nodo de primer nivel dice en qué `pool` y `lane` está; un nodo dentro de un subproceso solo dice su `parent`, y hereda el pool y el carril de su subproceso.
- El tamaño de pools, carriles y subprocesos abiertos **no se guarda**: `Diagram::rect` y `Diagram::containers` lo calculan a partir del contenido. Todos los renderers usan esas funciones y `route_with`, así se ven iguales.
- Si un archivo trae algo que el modelo no representa, el parser lo anota en `Diagram::unsupported`, y `ensure_editable` impide sobrescribirlo.

## 4. Extender

### Agregar un formato

1. Crea `crates/core/src/<formato>.rs` con dos funciones:
   ```rust
   pub fn parse(text: &str) -> anyhow::Result<Diagram>
   pub fn write(d: &Diagram) -> String
   ```
2. En `lib.rs`: declara el módulo (`pub mod <formato>;`), agrega la extensión a `FORMATS` y un brazo en `parse` y en `render`.
3. Guarda en el archivo lo que el formato no sepa representar (tipo BPMN, carril, subproceso), como hacen Mermaid con comentarios, Excalidraw con `customData` y n8n con notas, para que la ida y vuelta no pierda datos.
4. El test `every_format_round_trips_structure` (y `every_format_keeps_lanes_and_subprocesses`) recorre `FORMATS` y prueba tu formato automáticamente. Agrega además un test con un archivo real de la app de destino.

El formato aparece solo en la CLI, en la tool `diagram_convert`, en `formats` y en los diálogos del editor (para estos últimos, suma también la extensión a `FILTERS` en `apps/desktop/src/main.rs`).

### Agregar una tool

1. En `crates/core/src/tools.rs`, agrega una entrada en `specs()`: nombre, descripción (es lo que lee el agente; escríbela para él), esquema JSON y si es de solo lectura.
2. Agrega el brazo correspondiente en `call()`. Usa `edit()` si modifica el archivo: carga, comprueba que sea editable, aplica y guarda.
3. Pon la lógica en `Diagram` (en `lib.rs`), no en la tool, para que el editor pueda usarla también.
4. Queda disponible a la vez en `bpmn-craft call` y en el servidor MCP.

### Agregar un tipo de elemento

1. Agrega la variante a `Kind` y a `Kind::ALL`, y completa `tag`, `from_tag`, `size` y `marker`.
2. Revisa cómo la escribe cada formato (los `match` sobre `Kind` en cada módulo) y cómo la dibujan `svg.rs` y `draw_node` en el editor.
3. Agrega su nombre en español en `kind_label` y, si corresponde, en `PALETTE` del editor.

### Cambiar el editor

Todo está en `apps/desktop/src/main.rs`. Las acciones del usuario llaman a los mismos métodos de `Diagram` que las tools. Antes de modificar el documento, llama a `self.snapshot()` para que se pueda deshacer. Los tests usan `egui_kittest`: buscan los controles por su etiqueta accesible, así que cada elemento interactivo debe tener una.

### Plugin para Claude

`plugins/bpmn-craft/` es el plugin de Claude Code (servidor MCP en `.claude-plugin/plugin.json` y la skill en `skills/bpmn-craft/SKILL.md`); `.claude-plugin/marketplace.json` publica este repo como marketplace. Al publicar una versión, sube también `version` en `plugin.json`. Valídalo con `claude plugin validate .`.

## 5. Convenciones

- **Licencias**: dependencias directas MIT o Apache-2.0; las transitivas, solo licencias permisivas aprobadas por la OSI (`deny.toml`). Una dependencia nueva se justifica en el PR.
- **Complejidad**: si clippy marca una función por complejidad o largo, divídela; no subas los límites de `clippy.toml` sin discutirlo en el PR.
- **Menos es más**: antes de agregar una dependencia o una abstracción, revisa si el núcleo ya lo resuelve.
- **Sin pérdida de datos**: ninguna ruta de guardado puede descartar información en silencio.
- **Idioma**: interfaz y documentación en español; código, identificadores y comentarios en inglés.
- **Commits y PRs**: un cambio por PR, con una descripción de qué cambia y cómo se probó.

## 6. Issues

Hay plantillas para **error**, **idea o mejora**, **nuevo formato o integración** y **pregunta**. Las ideas grandes empiezan como issue con la etiqueta `en evaluación` y se suman a [TODO.md](TODO.md) cuando hay acuerdo.
