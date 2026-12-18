# Compatibilidad con archivos BPMN reales

Medimos bpmn-craft contra la [suite de interoperabilidad del OMG BPMN MIWG](https://github.com/bpmn-miwg/bpmn-miwg-test-suite): 1010 archivos `.bpmn` exportados por 40 herramientas (Camunda, Signavio, ARIS, Bizagi, Trisotech, Enterprise Architect, Visual Paradigm y otras). La suite no se copia al repositorio (licencia CC BY 3.0); se clona aparte y se mide con:

```bash
git clone --depth 1 https://github.com/bpmn-miwg/bpmn-miwg-test-suite.git ../miwg
BPMN_CORPUS=../miwg cargo test -p bpmn-craft-core --test corpus -- --ignored --nocapture
```

## Resultado (0.10, diciembre 2026)

| | 0.5 | 0.10 | % |
|---|---:|---:|---:|
| Abren | 1010 | 1010 | 100 % |
| Iguales tras guardar y volver a leer | 881 | 944 | 93 % |
| Sin errores (lo pendiente o recomendable es advertencia) | 821 | 919 | 91 % |
| Sin errores ni advertencias | 432 | 516 | 51 % |
| Sin nada que el modelo descarte | 203 | 977 | 97 % |
| Descartan solo extensiones del fabricante | 118 | 14 | 1 % |
| Guardados con un prefijo XML sin declarar | | 0 | |

Desde 0.10 el CI clona la suite en un commit fijo y falla si alguno de estos números baja de su piso (`FLOOR` en `crates/core/tests/corpus.rs`). Para medir igual que el CI:

```bash
BPMN_FLOOR=1 BPMN_CORPUS="$PWD/../miwg" cargo test -p bpmn-craft-core --release --test corpus -- --ignored --nocapture
```

`BPMN_ONLY=nombre` limita la medición a los archivos cuyo camino lo contiene y muestra qué cambia al guardar.

### Cómo se conserva lo que el modelo no lee

Lo que bpmn-craft no modela se guarda tal cual, como XML, junto al elemento que lo contiene, y se vuelve a escribir en su lugar según el esquema:

- Atributos del fabricante (`camunda:assignee`, `signavio:…`) y declaraciones de namespace de la raíz.
- `documentation` y `extensionElements` de procesos, elementos, flujos, carriles, pools, colaboración, objetos de datos y definiciones de eventos.
- Definiciones globales de la raíz (`message`, `signal`, `error`, `escalation`, `itemDefinition`, `dataStore`, `import`, eventos globales) y las referencias a ellas (`messageRef`, `signalRef`…).
- Entradas y salidas de actividades (`ioSpecification`, `property`, `assignment`, `transformation`), recursos y responsables (`potentialOwner`, `performer`).
- Los ids originales de procesos y `dataObject`.

Las **entradas y salidas del proceso** (`dataInput`, `dataOutput` del `ioSpecification` del proceso) sí se modelan: son objetos de datos con una flecha (blanca la entrada, negra la salida) y se eligen en el panel de propiedades.

Los **carriles sin `flowNodeRef`** se deducen del dibujo: un elemento que ningún carril nombra va al carril que contiene su centro.

## Lo que falta

- Diagramas de coreografía y conversación: se leen sus procesos, pero no se dibujan ni se conservan. Un archivo con ellos no se puede editar en su lugar.
- `loopCharacteristics` sin `standard` ni `multiInstance`, y perfiles UML de ARIS (`stereotypename`, `profilename`) fuera de `extensionElements`: 18 archivos.

Avisos que no son errores de lectura: algunas herramientas dejan elementos de un proceso sin pool dentro de una colaboración, o eventos de borde sin disparador; el validador los señala porque el estándar no los admite o porque no se ven en ningún pool.

## n8n

Medido en 0.7 (diciembre 2026) contra **n8n 3.6.8 real, en Docker** en el mismo equipo, y contra 148 plantillas públicas de n8n (descargadas de `api.n8n.io`, no se copian al repositorio). Se repite con:

```bash
scripts/n8n-check.sh carpeta-con-flujos-de-n8n
N8N_CORPUS=carpeta-con-flujos-de-n8n cargo test -p bpmn-craft-core --test n8n_corpus -- --ignored --nocapture
```

| | Resultado |
|---|---|
| Plantillas que abren como proceso | 148 de 148 |
| Plantillas sin errores de validación | 148 de 148 (las advertencias típicas: nodos sin entrada, compuertas que no dividen, `scheduleTrigger` sin cuándo legible) |
| Iguales tras pasar por `.bpmn`, Mermaid y Excalidraw y volver a n8n | 148 de 148: nodos, parámetros, credenciales, notas, sub-nodos de IA y conexiones (en Mermaid, las posiciones se recalculan) |
| Iguales tras `.bpmn` → n8n → importar y exportar con n8n real | 148 de 148, comparando con lo que n8n hace del original |
| Ejemplos de bpmn-craft → n8n real → bpmn-craft | 5 de 5 iguales |
| Ejemplos que n8n ejecuta | 4 de 4 con disparador manual, sin errores (el de temporizador no se puede ejecutar desde la CLI de n8n) |

Cómo se mapea:

- Cada elemento BPMN es un nodo de n8n; los pools, carriles y artefactos son notas adhesivas. Lo que n8n no tiene (tipo de elemento, carril, flujos con nombre o condición) viaja en las notas del nodo, y vuelve igual.
- Un nodo de n8n leído por bpmn-craft guarda su JSON entero; en BPMN viaja en `extensionElements` (`craft:n8n`). Así un flujo de n8n sobrevive a pasar por Camunda o Bizagi.
- Compuertas: `If` con dos salidas, `Switch` con más, `Merge` para las uniones paralelas (una entrada por rama). Los subprocesos ejecutan su contenido.
- Los sub-nodos de IA (modelo, memoria, herramientas) van dentro de su agente y no se dibujan aparte.

Lo que se encontró y corrigió con n8n real: posiciones con decimales, nombres con espacios al final (n8n los conserva), varias salidas de un `Switch` hacia el mismo nodo, índices de entrada de `Merge`, flechas y saltos de línea dentro de nombres en Mermaid, espacios no separables en las notas y números de coma flotante que cambiaban en el último dígito.
