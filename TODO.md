# Pendientes e ideas

Lista viva. Cada punto puede convertirse en un issue; si te interesa uno, comenta o vota en su issue, o abre uno nuevo con la plantilla que corresponda. Las decisiones tomadas y su razón están en [docs/PLAN.md](docs/PLAN.md).

## Pendientes (comprometidos)

### Próxima versión (0.2)

- [ ] Instaladores: `.dmg` (macOS), `.msi` (Windows), `.deb` y AppImage (Linux), generados por CI.
- [ ] CI en GitHub Actions: `cargo test`, `clippy` y `cargo deny` (licencias) en las tres plataformas.
- [ ] Mensajes de validación en español (y en inglés como opción).
- [ ] Tipos de evento: timer, mensaje, señal, error, condicional y terminación, en el modelo, los formatos y el editor.
- [ ] Verificar los emoji de los marcadores en Windows y Linux.

### Después

- [ ] Data objects, data stores y anotaciones de texto, para que más archivos de Bizagi o Camunda se editen en el lugar.
- [ ] Carriles anidados (`childLaneSet`).
- [ ] Redimensionar a mano pools y carriles en el editor (hoy se ajustan solos al contenido).
- [ ] Rutas de flujos que esquiven elementos (los message flows hoy van en línea recta vertical).
- [ ] Copiar y pegar, selección múltiple y alineación en el editor.
- [ ] n8n: uniones paralelas como `Merge` en vez de `No Op`.

## Ideas en evaluación

Todavía no hay decisión. Cada idea lista las preguntas abiertas; la discusión va en issues con la etiqueta `en evaluación`.

| Idea | Preguntas abiertas |
|---|---|
| **Lucidchart** | ¿Export a `.vsdx` (Lucid lo importa) o a su Standard Import (`.lucid`, JSON) por API? ¿Hace falta import, o basta con export? |
| **Miro** | Su REST API v2 crea shapes y connectors con el token del usuario. ¿Vale la pena sin un formato de archivo, solo vía API? ¿Cómo se guarda el token de forma segura? |
| **Appian** | Los process models viajan en paquetes propietarios (zip + XML). ¿Hay documentación pública suficiente, o la vía sigue siendo BPMN 2.0? |
| **Colaboración en tiempo real** | CRDT (`yrs`) sobre WebSocket, con el mismo registro de tools. ¿Servidor propio, o sincronizar a través de git? ¿Cómo convive con la edición de agentes? |
| **Plugins** | Servidores MCP externos que agregan formatos o tools sin recompilar. ¿O basta con un módulo por formato y PRs? |
| **Otros motores de automatización** | Node-RED, Activepieces y Windmill tienen JSON abierto y se mapean igual que n8n. ¿Cuál se pide más? |
| **Ejecutar el BPMN** | Integración con Flowable u Operaton (open source) para desplegar desde la CLI. ¿Está dentro del alcance de un modelador? |
| **Versión web** | egui compila a WebAssembly. ¿Un editor en el navegador sin instalar nada aporta lo suficiente? |
| **Diff visual** | Mostrar qué cambió entre dos versiones de un diagrama (útil con git y con agentes). |
| **Generar desde texto o imagen** | Tool MCP que reciba una descripción o una foto de una pizarra y proponga el diagrama. ¿Se deja al agente o se agrega una tool? |
