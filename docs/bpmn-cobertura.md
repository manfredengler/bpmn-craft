# Cobertura de BPMN 2.0.2

Inventario de los elementos del estándar [BPMN 2.0.2 de OMG](https://www.omg.org/spec/BPMN/2.0.2/) (formal/13-12-09), uno por uno, y qué hace bpmn-craft con cada uno. Lo pendiente se sigue en [TODO.md](../TODO.md).

Estados:

- ✅ **Soportado**: se modela, se dibuja en el editor y el SVG, se edita por MCP y viaja por BPMN; los demás formatos lo conservan salvo donde se indica.
- 🟡 **Parcial**: se abre y se guarda sin perder datos, pero falta algo (dibujo, edición o algún formato).
- ⏳ **Pendiente**: un `.bpmn` que lo trae se abre, pero no se sobrescribe para no perder datos.
- 🚫 **Fuera de alcance**: bpmn-craft modela; no ejecuta procesos.

bpmn-craft cubre los diagramas de **proceso** y de **colaboración** (pools y message flows). Los de **coreografía** y **conversación** son otros tipos de diagrama del estándar y quedan pendientes.

## Eventos

| Elemento | Estado | Notas |
|---|---|---|
| Inicio simple | ✅ | |
| Inicio de mensaje, temporizador, condición, señal | ✅ | Temporizador y condición con su expresión. |
| Inicio múltiple y múltiple paralelo | ✅ | Con la lista de disparadores que lo componen (`parts`). |
| Inicio de error, escalamiento y compensación | ✅ | Solo dentro de un subproceso de evento, como pide el estándar. |
| Inicio que no interrumpe (subproceso de evento) | ✅ | Borde punteado. |
| Intermedio que lanza: simple, mensaje, señal, escalamiento, enlace, compensación, múltiple | ✅ | |
| Intermedio que espera: mensaje, temporizador, condición, señal, enlace, múltiple, múltiple paralelo | ✅ | El enlace usa el nombre del evento para emparejar lanzador y receptor. |
| Evento de borde: mensaje, temporizador, condición, señal, error, escalamiento, cancelación, compensación, múltiple, múltiple paralelo | ✅ | Pegado al borde de su actividad, se mueve y se borra con ella; interrumpe o no. Cancelación solo sobre una transacción; el de compensación se une por asociación con la actividad que compensa. |
| Fin simple, de mensaje, señal, error, escalamiento, cancelación, compensación, múltiple y terminación | ✅ | Cancelación solo dentro de una transacción. |
| Referencias a mensajes, señales, errores y escalamientos con nombre (`messageRef`, `errorRef`…) | ⏳ | Hoy solo se guarda el tipo de disparador. |

## Actividades

| Elemento | Estado | Notas |
|---|---|---|
| Tarea, de usuario, servicio, script, manual, envío, recepción y regla de negocio | ✅ | |
| Llamada a proceso (`callActivity`) | ✅ | Sin `calledElement`. |
| Subproceso cerrado y abierto | ✅ | |
| Subproceso de evento (`triggeredByEvent`) | ✅ | |
| Transacción | ✅ | Doble borde. |
| Subproceso ad hoc | ✅ | Marcador `~`. |
| Marcadores de bucle y multiinstancia paralela o secuencial | ✅ | Con condición del bucle, cantidad de instancias y condición de término. |
| Marcador de compensación (`isForCompensation`) | ✅ | |
| Tarea de recepción que inicia el proceso (`instantiate`) | ✅ | Con un círculo en la esquina. |
| Propiedades de ejecución (`implementation`, `ioSpecification`, scripts, formularios) | 🚫 | Se bloquea el guardado para no perderlas. |

## Compuertas

| Elemento | Estado | Notas |
|---|---|---|
| Exclusiva, inclusiva y paralela | ✅ | |
| Compleja | ✅ | |
| Basada en eventos | ✅ | |
| Basada en eventos que inicia el proceso, exclusiva o paralela (`instantiate`, `eventGatewayType`) | ✅ | Un solo círculo; la paralela lleva un más. |
| Flujo por defecto (`default`) | ✅ | Marca diagonal en el origen. |

## Datos

| Elemento | Estado | Notas |
|---|---|---|
| Objeto de datos | ✅ | |
| Colección de datos (`isCollection`) | ✅ | Tres barras. |
| Entrada y salida de datos del proceso (`dataInput`, `dataOutput`) | ⏳ | Necesitan `ioSpecification`, que también lleva propiedades de ejecución; hay que separar ambas cosas. |
| Almacén de datos | ✅ | |
| Asociaciones de datos de entrada y salida | ✅ | Se leen y se escriben como asociaciones. |
| Estado de un objeto o almacén de datos (`dataState`) | ✅ | Se dibuja como `[aprobada]` bajo el nombre. |

## Artefactos

| Elemento | Estado | Notas |
|---|---|---|
| Anotación de texto | ✅ | |
| Grupo (`group` y `categoryValue`) | ✅ | Rectángulo punteado; su nombre es el de la categoría. No se reordena solo: se ubica con `x`, `y`, `w`, `h` o arrastrándolo. |
| Asociación con dirección (`associationDirection`) | ✅ | Sin flecha, hacia el destino o en ambos sentidos. |

## Carriles y colaboración

| Elemento | Estado | Notas |
|---|---|---|
| Pool (participante) | ✅ | |
| Pool de caja negra (sin proceso) | ✅ | Un pool sin elementos. |
| Carriles y subcarriles | ✅ | |
| Flujo de mensaje | ✅ | |
| Mensaje visible sobre el flujo (sobre) | ⏳ | |
| Multiplicidad del participante | ⏳ | |
| Conversaciones (`conversation`, `subConversation`, `callConversation`, enlaces) | ⏳ | Tipo de diagrama aparte. |

## Coreografías

| Elemento | Estado | Notas |
|---|---|---|
| Tarea de coreografía, subcoreografía, llamada a coreografía | ⏳ | Tipo de diagrama aparte, poco usado por las herramientas con las que bpmn-craft intercambia. |

## Formatos

Mermaid (comentarios `%% bpmn-attr:` y `%% bpmn-default:`), Excalidraw (`customData`) y el JSON propio conservan todo lo soportado. En n8n viajan todos los elementos del flujo, con sus detalles en las notas de cada nodo; los datos, anotaciones y grupos quedan fuera y el conversor lo avisa.

## Cómo se verifica

`examples/catalogo.bpmn` (y sus versiones `.mmd`, `.excalidraw`, `.n8n.json`, `.svg`) recrea todos los elementos ✅ en un solo proceso válido. Las pruebas comprueban que contiene cada tipo, disparador y marcador, que pasa la validación y que BPMN, Mermaid y Excalidraw lo devuelven igual, y n8n sus elementos de flujo. Reglas del estándar que se validan: el evento de borde necesita una actividad y un disparador; la cancelación va solo en transacciones; error, cancelación y compensación siempre interrumpen; un subproceso de evento tiene un único inicio con disparador y ningún flujo de secuencia; un evento múltiple tiene al menos dos disparadores; cada origen tiene a lo más un flujo por defecto, sin condición; un enlace que lanza tiene su receptor con el mismo nombre en el mismo pool.
