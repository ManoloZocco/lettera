# Diagramma

Un diagramma di flusso:

```mermaid
flowchart TD
    A[Inizio] --> B{Piove?}
    B -- Sì --> C[Ombrello]
    B -- No --> D[Passeggiata]
    C --> E[Fine]
    D --> E
```

Un diagramma di sequenza, dopo un paragrafo:

```mermaid
sequenceDiagram
    Anna->>Bruno: Ciao, come va?
    Bruno-->>Anna: Bene, grazie
```

Fine.
