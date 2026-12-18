# Compatibilidad con archivos BPMN reales

Medimos bpmn-craft contra la [suite de interoperabilidad del OMG BPMN MIWG](https://github.com/bpmn-miwg/bpmn-miwg-test-suite): 1010 archivos `.bpmn` exportados por 40 herramientas (Camunda, Signavio, ARIS, Bizagi, Trisotech, Enterprise Architect, Visual Paradigm y otras). La suite no se copia al repositorio (licencia CC BY 3.0); se clona aparte y se mide con:

```bash
git clone --depth 1 https://github.com/bpmn-miwg/bpmn-miwg-test-suite.git ../miwg
BPMN_CORPUS=../miwg cargo test -p bpmn-craft-core --test corpus -- --ignored --nocapture
```

## Resultado (0.5, diciembre 2026)

| | Archivos | % |
|---|---:|---:|
| Abren | 1010 | 100 % |
| Iguales tras guardar y volver a leer | 881 | 87 % |
| Válidos según las reglas de bpmn-craft (0.5) | 674 | 67 % |
| Sin errores (0.7: lo pendiente o recomendable es advertencia) | 821 | 81 % |
| Sin errores ni advertencias (0.7) | 432 | 43 % |
| Sin nada que el modelo descarte | 203 | 20 % |
| Descartan solo extensiones del fabricante | 118 | 12 % |

Antes de esta medición, 527 archivos (52 %) quedaban iguales tras guardar. Se corrigieron dos causas:

- Los nombres con saltos de línea (`&#xD;&#xA;`) se guardaban como saltos literales, que XML convierte en espacios al leer.
- Las asociaciones que apuntan al `dataObject` (y no a su `dataObjectReference`, que es la que se dibuja) quedaban sueltas.

## Lo que falta, por orden de impacto

1. **Entradas y salidas de datos de actividades y procesos** (`ioSpecification`, `dataInput`, `dataOutput`, `inputSet`, `outputSet`): están en un tercio de los archivos y causan la mayoría de los avisos de asociaciones sueltas.
2. **Definiciones globales** (`message`, `itemDefinition`, `dataStore`, `error`, `signal`, `escalation`, `import`): se referencian desde eventos y tareas.
3. **Extensiones del fabricante** (`extensionElements`): estilos, metadatos de Signavio, formularios de Camunda. Conservarlas tal cual, sin interpretarlas, dejaría sin pérdida a otro 12 %.
4. **Recursos y responsables** (`potentialOwner`, `performer`, `resourceRef`).
5. **Carriles sin `flowNodeRef`**: algunas herramientas solo indican el carril por la posición; se podría deducir del dibujo.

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
