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

### 0.4: todo el estándar BPMN 2.0.2, elemento por elemento

Inventario completo y estado de cada elemento en [docs/bpmn-cobertura.md](docs/bpmn-cobertura.md).

- [x] Eventos de borde (interrumpen o no), con todos sus disparadores.
- [x] Disparadores de escalamiento, compensación, enlace, cancelación, múltiple y múltiple paralelo.
- [x] Subproceso de evento, transacción y subproceso ad hoc.
- [x] Marcadores de bucle, multiinstancia (paralela y secuencial) y compensación.
- [x] Compuerta compleja y flujo por defecto.
- [x] Colección de datos y grupos.

### 0.5: todo lo que se hace a mano, probado

- [x] Renombrar en el lugar: doble clic (o F2 o Enter) sobre un elemento, un flujo, un carril o un pool; Enter confirma, Esc cancela, se deshace.
- [x] Versiones anteriores al guardar, como opción en Configuración (apagado: guardar reemplaza). Menú **Versiones** para restaurar una.
- [x] Prueba de una sesión completa con mouse y teclado reales (paleta, arrastrar, conectar con la manija, borrar, deshacer y rehacer, pools y carriles, zoom, desplazamiento, selección por área, cambiar tipo y disparador, Ordenar).
- [x] Guardar y abrir en cada formato, encadenados, sin cambiar el diagrama; cada ejemplo abre limpio en cada formato.
- [x] Ejemplo `examples/catalogo.*` con todos los elementos, y pruebas que lo recorren en cada formato.

### Propuesta 0.6: archivos reales sin pérdida, e imagen a BPMN

Base: la medición contra la suite del OMG en [docs/compatibilidad.md](docs/compatibilidad.md).

- [ ] Conservar tal cual las extensiones del fabricante (`extensionElements`) al guardar en el lugar.
- [ ] Entradas y salidas de datos (`ioSpecification`, `dataInput`, `dataOutput`) y definiciones globales (`message`, `itemDefinition`, `dataStore`, `error`, `signal`, `escalation`).
- [ ] Deducir el carril por la posición cuando el archivo no trae `flowNodeRef`.
- [ ] La medición de la suite en la CI, con un piso que no puede bajar.
- [ ] **Imagen a BPMN con el agente**: un skill que guía al agente (que ya ve imágenes) a leer una foto, captura o PDF de un diagrama, armarlo con `diagram_put`, renderizarlo a SVG, compararlo con el original y corregirlo hasta que coincida. Sin modelos ni dependencias nuevas en bpmn-craft.
- [ ] Tool `diagram_compare`: compara dos diagramas por tipo, nombre y conexiones (sin depender de los ids) y da precisión y exhaustividad. Sirve para el agente y para medir.
- [ ] Banco de prueba de imagen a BPMN con los pares imagen y `.bpmn` de referencia de la suite del OMG, para medir lo que logra cada modelo y cada versión del skill.

### Pendiente del estándar (más adelante o buscando ayuda)

Elementos que todavía no se modelan. Un `.bpmn` que los trae se abre, pero no se sobrescribe para no perder datos. Si sabes cómo los usan Bizagi, Camunda o Signavio en la práctica, comenta en un issue.

- [ ] Mensajes, señales, errores y escalamientos con nombre (`message`, `signal`, `error`, `escalation` y sus `…Ref`): hoy se guarda el tipo de disparador, no la definición compartida.
- [ ] Entradas y salidas de datos del proceso (`dataInput`, `dataOutput`): viven en `ioSpecification`, junto a propiedades de ejecución que no se modelan; hay que separarlas sin perder las otras.
- [ ] Estado de un objeto de datos (`dataState`).
- [ ] Tarea de recepción y compuerta basada en eventos que inician el proceso (`instantiate`, `eventGatewayType`).
- [ ] Condición del bucle y cardinalidad de la multiinstancia (`loopCondition`, `loopCardinality`, `completionCondition`).
- [ ] Proceso que llama una actividad (`calledElement`).
- [ ] Asociación con dirección (`associationDirection`).
- [ ] Sobre de mensaje visible sobre el flujo de mensaje y multiplicidad del participante.
- [ ] Diagramas de conversación y de coreografía: son otros tipos de diagrama del estándar; poco usados por las herramientas con las que bpmn-craft intercambia. Hace falta decidir si valen el costo.
- [ ] Ubicar los grupos solos al ordenar (hoy conservan su posición o caen debajo del diagrama).

### Después

- [ ] Redimensionar a mano pools y carriles en el editor (hoy se ajustan solos al contenido).
- [ ] Rutas de flujos que esquiven elementos (los message flows hoy van en línea recta vertical).
- [ ] n8n: uniones paralelas como `Merge` en vez de `No Op`.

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
| **Generar desde texto o imagen** ([#10](https://github.com/manfredengler/bpmn-craft/issues/10)) | Tool MCP que reciba una descripción o una foto de una pizarra y proponga el diagrama. ¿Se deja al agente o se agrega una tool? |
