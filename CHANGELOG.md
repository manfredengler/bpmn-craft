# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/); versiones según [SemVer](https://semver.org/lang/es/). Mientras la versión sea 0.x, el formato JSON interno y las tools MCP pueden cambiar entre versiones menores.

## [Sin publicar]

### Agregado

- **Pruebas opcionales, fuera de la CI**: de propiedades (`proptest`: diagramas al azar que vuelven iguales tras pasar por BPMN, Mermaid, Excalidraw y n8n) y fuzzing de los cuatro lectores (`cargo-fuzz`, con `scripts/fuzz.sh`). Cómo correrlas, en CONTRIBUTING.

### Corregido

- Encontrado por el fuzzing: un nombre de atributo roto en un `.bpmn` (`a"b`) se conservaba y el archivo guardado ya no se abría. Ahora se descarta.
- Encontrado por el fuzzing: en Mermaid, una flecha con dos etiquetas (`a -->|x|"y"| b`) creaba un elemento sin id y lo guardado ya no se leía. Ahora es un error en esa línea.
- Encontrado por el fuzzing: subprocesos o carriles con ids repetidos y anidados entre sí hacían que guardar escribiera gigabytes o no terminara. Un id repetido de elemento, pool o carril ahora se lee con un sufijo (`b_2`).

## [0.10.0] - 2026-12-18

Archivos reales sin pérdida: lo que bpmn-craft no modela se conserva al guardar, y una galería de los componentes del editor.

### Agregado

- **Archivos reales sin pérdida**: lo que bpmn-craft no modela se conserva tal cual al guardar: atributos y `extensionElements` del fabricante (Camunda, Signavio, Zeebe…), `documentation`, definiciones globales (`message`, `signal`, `error`, `escalation`, `itemDefinition`…) y sus referencias, entradas y salidas de actividades, responsables (`potentialOwner`, `performer`), y los ids de procesos y objetos de datos. En la suite del OMG MIWG, los archivos sin nada que se pierda pasan de 203 a 977 de 1010.
- **Entradas y salidas del proceso**: un objeto de datos puede ser entrada o salida del proceso (`ioSpecification`); se dibuja con su flecha y se elige en el panel.
- **Carril según el dibujo**: si un archivo no dice el carril de un elemento (`flowNodeRef`), se toma del carril donde está dibujado.
- **La compatibilidad no puede bajar**: el CI mide la suite del OMG MIWG en cada cambio y falla si baja algún número.
- **Galería de componentes**: `bpmn-craft-desktop --gallery` muestra por separado cada forma, disparador, la paleta, el panel de propiedades y el de problemas, en tema claro y oscuro y con zoom, dibujados por las mismas funciones del editor. Un test guarda una captura de cada página (en macOS) y falla si alguna cambia; `UPDATE_SNAPSHOTS=1` las actualiza.

## [0.9.0] - 2026-12-18

Íconos de una librería abierta en todo el editor y el SVG, y un video de la demo nuevo.

### Cambiado

- **Íconos de [Phosphor](https://phosphoricons.com) (MIT) en lugar de emojis**: tipos de tarea, disparadores de eventos, barra de herramientas y panel de problemas. El editor los toma de `egui-phosphor` y el SVG usa los mismos trazados, así se ven iguales en todo sistema. En el SVG, los marcadores de bucle, multiinstancia, subproceso colapsado y ad hoc se dibujan como en el editor.
- **Video de la demo nuevo**, hecho con [HyperFrames](https://github.com/heygen-com/hyperframes) (Apache-2.0): una película de 26 s en HTML y CSS (`video/`) sobre capturas reales del editor, con títulos, zooms y transiciones. `scripts/demo.sh` la renderiza; el MP4 pesa menos de 10 MB para poder subirlo a GitHub como video.

## [0.8.0] - 2026-12-18

Un aspecto de hoy, sobrio: interfaz más limpia, diagramas más legibles y la tipografía a elección.

### Agregado

- **Tipografía elegible** en Configuración: la incluida (por defecto), cualquiera instalada en el sistema, con buscador, o un archivo `.ttf`/`.otf`/`.ttc`. Se recuerda entre sesiones, y el SVG guardado desde el editor la nombra primero.
- Sombras suaves bajo tareas y eventos, y un halo del color principal alrededor de lo seleccionado.

### Cambiado

- Interfaz: controles planos con esquinas redondeadas, más aire en los paneles, títulos de sección discretos, «Guardar» como acción principal, la paleta en filas que se iluminan al pasar, y menús y ventanas con sombra.
- Diagramas: contornos grafito (no negros) teñidos por tipo, trazos más finos, rellenos más claros, pools y carriles con bordes suaves y cabecera sombreada, etiquetas de los flujos sobre una placa del color del fondo para que la línea no las cruce, y cuadrícula más tenue.
- El SVG exportado usa los mismos colores, sombras y bordes que el editor.
- El video de la demo en mejor calidad: la animación del README a 1280 px y 15 cuadros por segundo, y el MP4 con menos compresión.

## [0.7.0] - 2026-12-18

n8n de ida y vuelta, probado contra n8n real en Docker y 148 plantillas públicas, y una validación que separa errores de advertencias sin dejar de mostrar el diagrama.

### Agregado

- **Errores y advertencias por separado**: un error es algo mal escrito (un archivo roto, un flujo a ninguna parte, un disparador donde no corresponde); una advertencia es algo pendiente o recomendable (falta un fin, una tarea sin nombre, un temporizador sin cuándo, una salida de compuerta sin nombre ni condición). En el editor, los errores en rojo arriba y las advertencias en ámbar abajo, con su cantidad; un punto rojo o ámbar marca el elemento en el lienzo, y un clic en el problema lo selecciona. `diagram_validate` y `diagram_put` devuelven `{errors, warnings}`.
- **Lectura tolerante**: un archivo roto a la mitad (BPMN, Mermaid, n8n, Excalidraw o JSON) se abre con todo lo que estaba bien escrito hasta ahí, y el error dice la línea y la columna. Guardar encima queda bloqueado para no perder el resto; «Guardar como…» guarda lo que se ve.
- **n8n sin pérdida**: un flujo de n8n pasa por `.bpmn`, Mermaid o Excalidraw y vuelve a n8n con los mismos nodos, parámetros, credenciales, notas, sub-nodos de IA (modelo, memoria, herramientas) y conexiones, incluidas las salidas de `If`/`Switch` y las entradas de `Merge`. En BPMN viaja en `extensionElements` (`craft:n8n`).
- **Uniones paralelas como `Merge`** en n8n, con una entrada por rama; los subprocesos ejecutan su contenido.
- **Flechas de otro color**: los flujos se dibujan en verde azulado, aparte del negro de cajas, pools y carriles, en el editor (claro y oscuro) y en el SVG.
- `scripts/n8n-check.sh`: levanta n8n en Docker, importa y exporta los ejemplos y una carpeta de flujos, compara, y ejecuta los que tienen disparador manual.

### Cambiado

- Un flujo de n8n sin nodo final ya no recibe un evento de fin inventado: queda la advertencia «falta un evento de fin».
- En Mermaid, los nombres con saltos de línea se escriben con `<br>`, y una flecha dentro de un nombre entre comillas es texto.
- Ejemplo `eventos.*` con sus temporizadores y su condición escritos.

## [0.6.0] - 2026-12-18

Lo que faltaba del estándar (estado de datos, inicio por mensaje o eventos, condiciones de bucle, dirección de asociaciones) y del lienzo (tamaño de pools y carriles, orden en el eje Z, saltos en los cruces).

### Agregado

- **Estado de los datos**: un objeto o almacén de datos lleva un estado (`dataState`), que se ve como `[aprobado]` bajo el nombre.
- **Inicio por mensaje o por eventos**: una tarea de recepción o una compuerta basada en eventos puede iniciar el proceso (`instantiate`, con su símbolo propio), y esa compuerta puede esperar todos sus eventos (`eventGatewayType="Parallel"`, con un más en el centro).
- **Condiciones de bucle**: repetir mientras (`loopCondition`), cuántas instancias (`loopCardinality`) y terminar antes si (`completionCondition`), en el panel del editor y en las tools.
- **Dirección de las asociaciones**: sin flecha, hacia el destino o en ambos sentidos (`associationDirection`).
- **Tamaño de pools y carriles a mano**: arrastra el borde derecho de un pool (todos comparten el ancho) o el borde inferior de un carril; nunca queda más chico que su contenido y lo de abajo se corre con el borde. Tool nueva `container_resize`. El tamaño se guarda en BPMN, Mermaid y Excalidraw.
- **Orden en el eje Z**: Al frente, Adelante, Atrás y Al fondo en el panel, o ⌘/Ctrl+] [ (con Mayús, hasta el extremo). Se guarda como el orden de los elementos en cada formato.
- **Saltos en los cruces**: donde un flujo horizontal cruza uno vertical dibuja un arquito, en el editor y en el SVG.
- Ejemplo `catalogo.*` con todo lo anterior.

### Cambiado

- Una tarea o compuerta que inicia el proceso no necesita flujo de entrada, y un proceso que empieza así no necesita evento de inicio.

## [0.5.0] - 2026-12-18

Todo el estándar BPMN 2.0.2 de proceso y colaboración, elemento por elemento (0.4), y edición a mano probada de punta a punta (0.5). Inventario en [docs/bpmn-cobertura.md](docs/bpmn-cobertura.md).

### Agregado

- **Eventos de borde** sobre tareas, llamadas y subprocesos, que interrumpen o no (borde punteado). Se mueven y se borran con su actividad; en el editor, **Evento de borde** en la paleta se pega a la actividad seleccionada y al soltarlo vuelve a su borde.
- **Disparadores** de escalamiento, compensación, enlace, cancelación, múltiple y múltiple paralelo (con los disparadores que los componen). Solo se ofrecen donde el estándar los permite; error, escalamiento y compensación también en el inicio de un subproceso de evento.
- **Subproceso de evento**, **transacción** y **subproceso ad hoc**; **compuerta compleja**.
- **Marcadores** de bucle, multiinstancia paralela y secuencial, y compensación en actividades; **colección** en objetos de datos; **grupos** con nombre.
- **Flujo por defecto**, con su marca diagonal.
- Reglas nuevas en la validación: borde sin actividad, cancelación fuera de una transacción, eventos que no pueden dejar de interrumpir, subprocesos de evento mal formados, múltiples con un solo disparador, más de un flujo por defecto, enlaces sin receptor.
- Tools: `attached`, `interrupting`, `parts`, `repeat`, `compensation`, `collection` y la posición y tamaño de los grupos en `node_add` y `node_update`; `default` en `flow_add` y `flow_update`.
- Nuevo ejemplo `examples/catalogo.*` con todos los elementos.

### Agregado en 0.5: edición a mano

- **Renombrar en el lugar**: doble clic sobre un elemento, flujo, carril o pool (o F2 o Enter con uno seleccionado) abre un campo sobre el lienzo. Enter o hacer clic afuera confirma, Esc cancela; se deshace como cualquier cambio.
- **Versiones anteriores**, opcional en Configuración → Archivo: cada vez que guardas, el archivo que se reemplaza queda en `.bpmn-craft-history/` junto a él, con la fecha UTC. El menú **Versiones** restaura una como cambio sin guardar. Apagado (por defecto), guardar reemplaza el archivo.
- Pruebas que usan el editor como una persona: una sesión completa con mouse y teclado, guardar y abrir en cada formato sin perder nada, y cada ejemplo abierto en cada formato.

### Corregido en 0.5

- Un elemento nuevo sin conexión ya no aparece encima de otro: baja hasta encontrar lugar.
- La selección por área parte donde se presionó el botón, no unos píxeles después.
- Los grupos conservan su posición en Mermaid y n8n.
- Los nombres con saltos de línea ya no se convierten en espacios al guardar en `.bpmn`.
- Las asociaciones que apuntan a un `dataObject` (y no a su referencia dibujada) se conectan a la referencia.
- Medición contra los 1010 archivos de la suite de interoperabilidad del OMG: todos abren y el 87 % queda igual tras guardar (antes 52 %). Detalle en [docs/compatibilidad.md](docs/compatibilidad.md).

### Cambiado

- Un `.bpmn` con escalamiento, compensación o enlace ya se guarda en el lugar.
- n8n conserva el nombre real de los elementos sin nombre o con nombres repetidos (n8n exige nombres únicos).
- Mermaid ya no convierte en nombre el id de un elemento sin nombre.

## [0.3.0] - 2026-12-18

Fidelidad BPMN, edición más rápida y accesibilidad visual (0.3).

### Agregado

- **Expresiones de temporizadores y condiciones**: `timeDuration`, `timeDate` y `timeCycle` en temporizadores, la condición de los eventos condicionales y `conditionExpression` en flujos de secuencia. Se conservan en BPMN, Mermaid (`%% bpmn-expr:` y `%% bpmn-cond:`), Excalidraw y n8n. El panel las edita (combo **Cuándo** y campo de condición) y las tools aceptan `expr`, `time` y `condition`; nueva tool `flow_update`.
- **Objetos de datos, almacenes de datos y anotaciones**, unidos por asociaciones (también `dataInputAssociation`/`dataOutputAssociation` de Camunda). Nuevo grupo **Datos y notas** en la paleta; se exportan a todos los formatos menos n8n, que no tiene dónde guardarlos.
- **Carriles anidados** (`childLaneSet`): botón **➕ Subcarril**, `parent` en `container_add` y en los formatos.
- **Selección múltiple**: Shift o ⌘/Ctrl + clic, Shift + arrastre en el fondo, ⌘/Ctrl+A. Mover en grupo, **alinear** en fila, columna, a la izquierda o arriba, **repartir** a lo ancho o alto, **duplicar** (⌘/Ctrl+D) y eliminar.
- **Copiar, cortar y pegar** (⌘/Ctrl+C, X, V) con ids nuevos y los flujos entre los elementos copiados; pasa por el portapapeles del sistema como JSON del diagrama.
- **Configuración**: tema (como el sistema, claro u oscuro), grilla con ajuste, **un color suave por tipo de elemento** (inicio verde, fin rojo, intermedios ámbar, tareas azul, subprocesos violeta, compuertas amarillo, datos verde azulado) o, sin ellos, solo forma e ícono con un **color principal** a elegir (azul, naranja, verde, violeta o rosa). Una prueba verifica contraste de al menos 4,5:1 (WCAG AA) entre texto y relleno en todas las combinaciones.
- Flujos condicionales que salen de una actividad llevan el rombo de BPMN; el texto de la condición se ve en el flujo si no tiene nombre.
- Nuevo ejemplo `examples/reclamo.*` con todo lo anterior.

### Cambiado

- Un `.bpmn` con objetos de datos, anotaciones, carriles anidados o expresiones ahora se guarda en el lugar. Siguen bloqueando el guardado los eventos de escalamiento, compensación y enlace, y las propiedades de ejecución.
- El combo **Dentro de** muestra la ruta completa del carril (`Pool / Carril / Subcarril`) y solo ofrece carriles sin subcarriles.
- El texto de los elementos usa el color de texto fuerte del tema, por contraste.

### Corregido

- **Linux**: el editor del `.deb` y del AppImage se cerraba al abrir en un sistema sin `libxkbcommon-x11` (las capturas de la prueba de instaladores de 0.2.0 y 0.2.1 salían negras). El `.deb` declara sus dependencias, el AppImage incluye esas bibliotecas y la prueba de instaladores ahora falla si el editor se cae.

## [0.2.1] - 2026-12-18

Configuración de idioma y AppImage.

### Agregado

- Menú **⚙ Configuración** en el editor con el idioma (según el sistema, español o inglés). La elección se guarda entre sesiones.
- **AppImage** para Linux, construido con `appimagetool` (`scripts/appimage.sh`). `./bpmn-craft.AppImage cli …` usa la CLI incluida. ([#11](https://github.com/manfredengler/bpmn-craft/issues/11))

## [0.2.0] - 2026-12-18

Tipos de evento e idioma inglés.

### Agregado

- **Tipos de evento** ([#14](https://github.com/manfredengler/bpmn-craft/issues/14)): disparadores de mensaje, temporizador, señal, error, condición y terminación en eventos de inicio, intermedios y de fin, solo donde BPMN 2.0 los permite. Viajan en todos los formatos: `*EventDefinition` en BPMN, `%% bpmn: id startEvent:timer` en Mermaid, `customData.event` en Excalidraw y las notas de n8n (un inicio con temporizador se exporta como `Schedule Trigger`). El editor dibuja su símbolo y tiene un selector **Disparador**; las tools `node_add` y `node_update` aceptan `event`. Nuevo ejemplo `examples/eventos.*`.
- **Validación en español** ([#13](https://github.com/manfredengler/bpmn-craft/issues/13)), con inglés como opción (`lang: "en"` en `diagram_validate` y `diagram_put`). La validación también revisa que cada disparador sea válido para su tipo de evento.
- **Editor en inglés**: toda la interfaz (paleta, barra, propiedades, mensajes, diálogos y textos de accesibilidad) está en español y en inglés. Se elige por el idioma del sistema; `BPMN_CRAFT_LANG=es` o `en` lo fuerza.
- **README en inglés** ([README.en.md](README.en.md)).
- Workflow **Prueba de instaladores**: instala una release en Linux y Windows limpios, prueba la CLI y guarda una captura del editor.

### Cambiado

- Un `.bpmn` con eventos de escalamiento, compensación o enlace ya no se sobrescribe (antes se descartaban sin aviso).

### Verificado

- Los íconos de tareas y eventos se ven en Windows y Linux ([#15](https://github.com/manfredengler/bpmn-craft/issues/15)).

## [0.1.1] - 2026-12-18

Instaladores, CI y calidad.

### Agregado

- **Instaladores** para macOS (`.dmg`, Apple Silicon e Intel), Windows (`.msi` y `.exe`) y Linux (`.deb`), con la CLI y el servidor MCP incluidos junto al editor. También archivos de la CLI sola (`.tar.gz` y `.zip`). Se generan con cargo-packager en GitHub Actions al publicar un tag y se adjuntan a la release con `SHA256SUMS.txt`.
- **CI** en GitHub Actions: formato, clippy sin avisos, tests en Linux, macOS y Windows, versión mínima de Rust y cargo-deny.
- **Controles de calidad deterministas**: rustfmt, límites de complejidad cognitiva, largo de funciones y anidamiento en clippy, `unsafe` prohibido, cargo-deny para licencias, vulnerabilidades y orígenes, y hooks de pre-commit.
- **Demo** en video y WebP, y capturas del editor en el README, generadas por `scripts/demo.sh` a partir de renders deterministas.
- Asociación de archivos `.bpmn` con el editor en los instaladores.
- **Plugin para Claude Code** (`/plugin marketplace add manfredengler/bpmn-craft`): conecta el servidor MCP a la carpeta del proyecto y agrega una skill de modelado BPMN. También un prompt y la configuración para Claude Desktop en el README.

### Cambiado

- quick-xml 0.38 → 0.41, que corrige [RUSTSEC-2026-0194](https://rustsec.org/advisories/RUSTSEC-2026-0194.html) y [RUSTSEC-2026-0195](https://rustsec.org/advisories/RUSTSEC-2026-0195.html) (consumo excesivo de CPU y memoria con XML malicioso).
- La versión mínima de Rust es 1.96 (la que exige egui 0.38); antes figuraba 1.88 por error.
- El lector Mermaid y el lienzo del editor se dividieron en funciones más pequeñas para cumplir los límites de complejidad.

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

[0.10.0]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.10.0
[0.9.0]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.9.0
[0.8.0]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.8.0
[0.7.0]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.7.0
[0.6.0]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.6.0
[0.5.0]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.5.0
[0.3.0]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.3.0
[0.2.1]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.2.1
[0.2.0]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.2.0
[0.1.1]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.1.1
[0.1.0]: https://github.com/manfredengler/bpmn-craft/releases/tag/v0.1.0
