# Pendientes e ideas

Lista viva. Cada punto puede convertirse en un issue; si te interesa uno, comenta o vota en su issue, o abre uno nuevo con la plantilla que corresponda. Las decisiones tomadas y su razón están en [docs/PLAN.md](docs/PLAN.md).

## Pendientes (comprometidos)

### 0.2 (publicada)

- [x] Instaladores: `.dmg` (macOS), `.msi` y `.exe` (Windows) y `.deb` (Linux), generados por CI; y AppImage desde la 0.2.1. ([#11](https://github.com/manfredengler/bpmn-craft/issues/11))
- [x] CI en GitHub Actions: `cargo test`, `clippy` y `cargo deny` (licencias) en las tres plataformas. ([#12](https://github.com/manfredengler/bpmn-craft/issues/12))
- [x] Mensajes de validación en español (y en inglés como opción). ([#13](https://github.com/manfredengler/bpmn-craft/issues/13))
- [x] Tipos de evento: timer, mensaje, señal, error, condicional y terminación, en el modelo, los formatos y el editor. ([#14](https://github.com/manfredengler/bpmn-craft/issues/14))
- [x] Verificar los emoji de los marcadores en Windows y Linux. ([#15](https://github.com/manfredengler/bpmn-craft/issues/15))

### Propuesta 0.3: fidelidad BPMN y edición más rápida

Objetivo: que la mayoría de los `.bpmn` reales de Bizagi o Camunda se abran **y se guarden** sin perder nada, y que editar a mano sea tan ágil como dibujar con un agente.

- [x] Conservar las expresiones de temporizadores y condiciones (`timeDuration`, `timeCycle`, `conditionExpression`), editables en el panel y por MCP.
- [x] Data objects, data stores y anotaciones de texto, para que más archivos de Bizagi o Camunda se editen en el lugar.
- [x] Carriles anidados (`childLaneSet`).
- [x] Selección múltiple, copiar y pegar, y alinear en el editor.
- [x] Configuración: tema claro u oscuro y ajuste a la grilla, junto al idioma.
- [x] Accesibilidad visual: colores sutiles que distingan cada familia de elementos (eventos, tareas, compuertas, subprocesos), con contraste suficiente en tema claro y oscuro.
- [x] Modo sin colores diferenciales: solo forma e ícono, con un color de acento elegido en Configuración (por ejemplo azul o naranja) que se aplica sobre el tema claro u oscuro.

### 0.3 (publicada)

Todo lo de la propuesta 0.3, arriba.

### 0.4: todo el estándar BPMN 2.0.2, elemento por elemento (publicada en 0.5.0)

Inventario completo y estado de cada elemento en [docs/bpmn-cobertura.md](docs/bpmn-cobertura.md).

- [x] Eventos de borde (interrumpen o no), con todos sus disparadores.
- [x] Disparadores de escalamiento, compensación, enlace, cancelación, múltiple y múltiple paralelo.
- [x] Subproceso de evento, transacción y subproceso ad hoc.
- [x] Marcadores de bucle, multiinstancia (paralela y secuencial) y compensación.
- [x] Compuerta compleja y flujo por defecto.
- [x] Colección de datos y grupos.

### 0.5: todo lo que se hace a mano, probado (publicada)

- [x] Renombrar en el lugar: doble clic (o F2 o Enter) sobre un elemento, un flujo, un carril o un pool; Enter confirma, Esc cancela, se deshace.
- [x] Versiones anteriores al guardar, como opción en Configuración (apagado: guardar reemplaza). Menú **Versiones** para restaurar una.
- [x] Prueba de una sesión completa con mouse y teclado reales (paleta, arrastrar, conectar con la manija, borrar, deshacer y rehacer, pools y carriles, zoom, desplazamiento, selección por área, cambiar tipo y disparador, Ordenar).
- [x] Guardar y abrir en cada formato, encadenados, sin cambiar el diagrama; cada ejemplo abre limpio en cada formato.
- [x] Ejemplo `examples/catalogo.*` con todos los elementos, y pruebas que lo recorren en cada formato.

### 0.6: lo que faltaba del estándar y del lienzo

- [x] Estado de un objeto o almacén de datos (`dataState`), visible como `[estado]` bajo el nombre.
- [x] Tarea de recepción y compuerta basada en eventos que inician el proceso (`instantiate`), y la compuerta que espera todos sus eventos (`eventGatewayType="Parallel"`).
- [x] Condición del bucle, cantidad de instancias y condición de término (`loopCondition`, `loopCardinality`, `completionCondition`).
- [x] Asociación con dirección (`associationDirection`): sin flecha, hacia el destino o en ambos sentidos.
- [x] Redimensionar a mano pools y carriles: arrastrar el borde derecho de un pool (el ancho es común a todos) o el borde inferior de un carril; lo que está debajo se corre con el borde. Tool `container_resize`. El tamaño viaja en BPMN, Mermaid y Excalidraw.
- [x] Orden en el eje Z: al frente, adelante, atrás y al fondo (botones y ⌘/Ctrl+[ ]), guardado como el orden de los elementos en todos los formatos.
- [x] Saltos de línea: un flujo horizontal que cruza uno vertical dibuja un arquito, en el editor y en el SVG.

### Propuesta 0.7: n8n de ida y vuelta, y archivos reales sin pérdida

Base: la medición contra la suite del OMG en [docs/compatibilidad.md](docs/compatibilidad.md).

- [x] Probar la exportación a n8n y la importación desde n8n con flujos reales (148 plantillas públicas y n8n real en Docker): ver [docs/compatibilidad.md](docs/compatibilidad.md#n8n).
- [x] n8n: uniones paralelas como `Merge` en vez de `No Op`.
- [x] Validación con errores y advertencias por separado, y lectura tolerante de archivos rotos.

- [x] Conservar tal cual las extensiones del fabricante (`extensionElements`) al guardar en el lugar. (0.10)
- [x] Entradas y salidas de datos (`ioSpecification`, `dataInput`, `dataOutput`) y definiciones globales (`message`, `itemDefinition`, `dataStore`, `error`, `signal`, `escalation`). (0.10)
- [x] Deducir el carril por la posición cuando el archivo no trae `flowNodeRef`. (0.10)
- [x] La medición de la suite en la CI, con un piso que no puede bajar. (0.10)
- [ ] Skill de imagen a BPMN, **separado de la app**: guía al agente a leer una foto, captura o PDF de un diagrama, armarlo con las tools, renderizarlo y corregirlo hasta que coincida. El editor y la CLI no interpretan imágenes.

### Propuesta: reglas de buenas prácticas como bpmnlint (ideas de awesome-bpm-tools)

Lo más usado en el ecosistema es bpmn-js/Camunda Modeler con [bpmnlint](https://github.com/bpmn-io/bpmnlint) (MIT) para revisar modelos. Ideas para acercarnos sin depender de él:

- [ ] Nombres de regla y severidades compatibles con bpmnlint (`label-required`, `start-event-required`, `end-event-required`, `conditional-flows`, `no-disconnected`, …), con presets `recommended` y `strict`.
- [ ] Un archivo de configuración (`.bpmnlintrc` o propio) que lean igual el editor, la CLI y el MCP.
- [ ] Reglas de ID (detectar IDs generados, convención de nombres) y de dibujo (cruces de flujos, flujos ortogonales, posición de etiquetas), como las de Miragon.
- [ ] Diferencias semánticas y visuales entre dos versiones (para revisar cambios en un PR).

### Pendiente del estándar (más adelante o buscando ayuda)

Elementos que todavía no se modelan. Un `.bpmn` que los trae se abre, pero no se sobrescribe para no perder datos. Si sabes cómo los usan Bizagi, Camunda o Signavio en la práctica, comenta en un issue.

- [ ] Mensajes, señales, errores y escalamientos con nombre (`message`, `signal`, `error`, `escalation` y sus `…Ref`): hoy se guarda el tipo de disparador, no la definición compartida.
- [ ] Entradas y salidas de datos del proceso (`dataInput`, `dataOutput`): viven en `ioSpecification`, junto a propiedades de ejecución que no se modelan; hay que separarlas sin perder las otras.
- [ ] Proceso que llama una actividad (`calledElement`).
- [ ] Sobre de mensaje visible sobre el flujo de mensaje y multiplicidad del participante.
- [ ] Diagramas de conversación y de coreografía: son otros tipos de diagrama del estándar; poco usados por las herramientas con las que bpmn-craft intercambia. Hace falta decidir si valen el costo.
- [ ] Ubicar los grupos solos al ordenar (hoy conservan su posición o caen debajo del diagrama).

### Después

- [ ] Rutas de flujos que esquiven elementos (los message flows hoy van en línea recta vertical).

## Ideas en evaluación

Todavía no hay decisión. Cada idea lista las preguntas abiertas; la discusión va en issues con la etiqueta `en evaluación`.

| Idea | Preguntas abiertas |
|---|---|
| **Lucidchart** ([#1](https://github.com/manfredengler/bpmn-craft/issues/1)) | ¿Export a `.vsdx` (Lucid lo importa) o a su Standard Import (`.lucid`, JSON) por API? ¿Hace falta import, o basta con export? |
| **Miro** ([#2](https://github.com/manfredengler/bpmn-craft/issues/2)) | Su REST API v2 crea shapes y connectors con el token del usuario. ¿Vale la pena sin un formato de archivo, solo vía API? ¿Cómo se guarda el token de forma segura? |
| **Appian** ([#3](https://github.com/manfredengler/bpmn-craft/issues/3)) | Los process models viajan en paquetes propietarios (zip + XML). ¿Hay documentación pública suficiente, o la vía sigue siendo BPMN 2.0? |
| **Colaboración en tiempo real** ([#5](https://github.com/manfredengler/bpmn-craft/issues/5)) | CRDT (`yrs`) sobre WebSocket, con el mismo registro de tools. ¿Servidor propio, o sincronizar a través de git? ¿Cómo convive con la edición de agentes? |
| **Plugins** ([#6](https://github.com/manfredengler/bpmn-craft/issues/6)) | Servidores MCP externos que agregan formatos o tools sin recompilar. ¿O basta con un módulo por formato y PRs? |
| **Otros motores de automatización** ([#4](https://github.com/manfredengler/bpmn-craft/issues/4)) | Node-RED, Activepieces y Windmill tienen JSON abierto y se mapean igual que n8n. ¿Cuál se pide más? |
| **Ejecutar el BPMN** ([#7](https://github.com/manfredengler/bpmn-craft/issues/7)) | Integración con Flowable u Operaton (open source) para desplegar desde la CLI. ¿Está dentro del alcance de un modelador? |
| **Versión web** ([#8](https://github.com/manfredengler/bpmn-craft/issues/8)) | El mismo editor egui compilado a WebAssembly (`eframe` lo soporta) y publicado en GitHub Pages: abrir, editar y exportar sin instalar nada. ¿Cómo se abren y guardan archivos (File System Access API o descarga)? ¿El MCP queda solo en escritorio, o se expone por WebSocket? ¿Vale la pena una vista de solo lectura para incrustar diagramas en documentación? |
| **Diff visual** ([#9](https://github.com/manfredengler/bpmn-craft/issues/9)) | Mostrar qué cambió entre dos versiones de un diagrama (útil con git y con agentes). |
| **Proyectos: del diseño a la operación** | Una extensión a largo plazo: un proyecto agrupa uno o varios BPMN y se convierte desde y hacia diagramas de secuencia, diagramas de flujo, pseudocódigo y listas de requerimientos, para acompañar diseño, planificación, arquitectura, infraestructura, desarrollo, despliegue, monitoreo y mejora continua. Algo como Appian, mucho más simple y minimalista, con n8n (u otro motor similar, por decidir) como motor de ejecución preferido. ¿Qué formato tiene un proyecto (una carpeta con un manifiesto)? ¿Qué conversiones primero? ¿Dónde termina el modelador y empieza la gestión? |
| **Generar desde texto o imagen** ([#10](https://github.com/manfredengler/bpmn-craft/issues/10)) | Decidido: se deja al agente, con un skill aparte (ver 0.6); la app no interpreta imágenes. Queda abierto si sumar una tool de comparación y un banco de prueba con las imágenes de la suite del OMG. |
