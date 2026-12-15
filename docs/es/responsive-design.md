# Diseño responsive

> [English version](../en/responsive-design.md)

SourisTerminal calcula las dimensiones de la rejilla a partir de las métricas reales de la fuente, el `scale_factor` del monitor (Wayland/X11 en Linux, PerMonitorV2 en Windows) y el nivel de zoom, ajustando siempre a límites mínimos válidos.

- Algoritmos puros en `crates/ui/src/layout/responsive.rs` y `crates/ui/src/terminal/{layout,metrics}.rs` controlan pestañas adaptativas (completas/compactas/overflow), paneles divididos con tamaño mínimo, colocación/flip/clamp del popup de autocompletado y truncado de cabeceras de bloque.
- El redimensionado en vivo realiza reflow visual inmediato mientras coalesciona los avisos de resize al PTY (`TIOCSWINSZ`/ConPTY).

*Los breakpoints detallados, fórmulas de métricas y tests headless se amplían en la fase 4.*
