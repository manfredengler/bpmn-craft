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
| Válidos según las reglas de bpmn-craft | 674 | 67 % |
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
