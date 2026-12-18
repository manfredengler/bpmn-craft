---
name: bpmn-craft
description: Modela procesos de negocio en BPMN 2.0 con las tools MCP de bpmn-craft. Úsala cuando el usuario pida dibujar, documentar, revisar o convertir un proceso, flujo de trabajo o diagrama BPMN, o abrir o exportar archivos .bpmn (Bizagi, Camunda, Signavio), Mermaid, Excalidraw o n8n.
---

# Modelar procesos con bpmn-craft

Las tools de bpmn-craft (`diagram_put`, `node_add`, `flow_add`, `diagram_validate`…) leen y escriben archivos dentro del proyecto actual. El usuario puede tener el mismo archivo abierto en el editor de bpmn-craft: el editor se recarga solo con tus cambios.

## Cómo trabajar

1. **Borrador en una llamada.** Para un proceso nuevo, usa `diagram_put` con todos los nodos y flujos. Omite `x`/`y`: se ordenan solos.
2. **Cambios puntuales con tools pequeñas.** `node_add` (con `after` queda conectado a continuación), `node_update`, `flow_add`, `container_add`, `rename`. No reescribas el diagrama entero para un cambio menor: el usuario podría estar editándolo.
3. **Valida siempre al terminar** con `diagram_validate`. Devuelve `errors` (algo está mal escrito: corrígelo siempre) y `warnings` (algo falta o queda pendiente: falta un fin, una tarea sin nombre, una salida de compuerta sin condición; complétalo si sabes cómo, o díselo al usuario).
4. **Reordena** con `diagram_layout` si agregaste muchos elementos sueltos.
5. **Convierte** con `diagram_convert` cuando pidan otro formato: `.mmd` (Mermaid), `.excalidraw`, `.n8n.json`, `.svg`. Informa lo que el formato destino no puede guardar.

## Criterios de modelado

- Un evento de inicio por proceso y al menos un fin. Nombra los eventos como estados (“Solicitud recibida”) y las tareas como verbo + objeto (“Revisar solicitud”).
- Precisa los eventos con `event`: `timer` (plazos, fechas), `message` (llega o sale una comunicación), `signal` (aviso a muchos), `conditional` (cuando se cumple una condición), `error`, `escalation` (avisar a un nivel superior), `compensate` (deshacer), `link` (saltar a otro punto del diagrama con el mismo nombre), `cancel` (solo en transacciones), `multiple` o `parallelMultiple` (con `parts`) y `terminate` (solo en fin; corta todo el proceso).
- Excepciones sobre una tarea: un `boundaryEvent` con `attached` (la tarea) y un `event`; `interrupting: false` si la tarea sigue. Une su camino con `flow_add` desde el evento.
- Repeticiones: `repeat` (`loop`, `parallel`, `sequential`) en actividades, con `loop_expr` (condición del bucle, o cuántas instancias) y `completion`. Estado de un dato: `state`. Una tarea de recepción o compuerta basada en eventos que arranca el proceso: `instantiate` (y `parallel` si la compuerta espera todos). Una asociación con flecha: `direction` (`one`, `both`). Tamaño a mano de pools y carriles: `container_resize`. Camino “si no”: `default: true` en el flujo de salida de la compuerta, sin condición.
- Usa el tipo de tarea correcto: `userTask` (persona), `serviceTask` (sistema), `sendTask`/`receiveTask` (mensajes), `businessRuleTask`, `scriptTask`, `manualTask`.
- Compuertas: `exclusiveGateway` con preguntas (“¿Aprobada?”) y flujos nombrados (“sí”/“no”); `parallelGateway` para trabajo simultáneo, que se vuelve a unir con otra paralela.
- Un **pool** por organización o participante; un **carril** por rol o área dentro del pool. La comunicación entre pools va con message flows (`flow_add` con `message: true`), nunca con flujos de secuencia.
- Agrupa pasos internos de una etapa en un **subproceso** cuando superen ~5 tareas.
- Si el usuario da un plazo o una condición, guárdalos: `expr` con `time` (`duration` `PT48H`, `date`, `cycle` `R/P1D`) en temporizadores, `expr` en eventos condicionales y `condition` en los flujos que salen de una compuerta (`flow_update`).
- Documentos y sistemas que se leen o escriben van como `dataObjectReference` o `dataStoreReference`, y las aclaraciones como `textAnnotation`, agregados con `after` del paso al que pertenecen (quedan unidos por una asociación).
- Para dividir un carril por subequipos, `container_add` con `parent` (subcarriles).
- Prefiere `.bpmn` como archivo fuente; los demás formatos se generan desde él.

## Si las tools no están disponibles

El servidor MCP necesita el binario `bpmn-craft` en el `PATH`. Indica al usuario cómo instalarlo: https://github.com/manfredengler/bpmn-craft#claude
