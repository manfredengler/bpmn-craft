# Pendientes e ideas

Lista viva. Cada punto puede convertirse en un issue; si te interesa uno, comenta o vota en su issue, o abre uno nuevo con la plantilla que corresponda. Las decisiones tomadas y su razón están en [docs/PLAN.md](docs/PLAN.md).

## Pendientes (comprometidos)

### 0.2 (publicada)

- [x] Instaladores: `.dmg` (macOS), `.msi` y `.exe` (Windows) y `.deb` (Linux), generados por CI; AppImage desde `main`, para la 0.2.1. ([#11](https://github.com/manfredengler/bpmn-craft/issues/11))
- [x] CI en GitHub Actions: `cargo test`, `clippy` y `cargo deny` (licencias) en las tres plataformas. ([#12](https://github.com/manfredengler/bpmn-craft/issues/12))
- [x] Mensajes de validación en español (y en inglés como opción). ([#13](https://github.com/manfredengler/bpmn-craft/issues/13))
- [x] Tipos de evento: timer, mensaje, señal, error, condicional y terminación, en el modelo, los formatos y el editor. ([#14](https://github.com/manfredengler/bpmn-craft/issues/14))
- [x] Verificar los emoji de los marcadores en Windows y Linux. ([#15](https://github.com/manfredengler/bpmn-craft/issues/15))

### Propuesta 0.3: fidelidad BPMN y edición más rápida

Objetivo: que la mayoría de los `.bpmn` reales de Bizagi o Camunda se abran **y se guarden** sin perder nada, y que editar a mano sea tan ágil como dibujar con un agente.

- [ ] Conservar las expresiones de temporizadores y condiciones (`timeDuration`, `timeCycle`, `conditionExpression`), editables en el panel y por MCP.
- [ ] Data objects, data stores y anotaciones de texto, para que más archivos de Bizagi o Camunda se editen en el lugar.
- [ ] Carriles anidados (`childLaneSet`).
- [ ] Selección múltiple, copiar y pegar, y alinear en el editor.
- [ ] Configuración: tema claro u oscuro y ajuste a la grilla, junto al idioma.
- [ ] Accesibilidad visual: colores sutiles que distingan cada familia de elementos (eventos, tareas, compuertas, subprocesos), con contraste suficiente en tema claro y oscuro.
- [ ] Modo sin colores diferenciales: solo forma e ícono, con un color de acento elegido en Configuración (por ejemplo azul o naranja) que se aplica sobre el tema claro u oscuro.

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
