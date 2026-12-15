# Emulación de terminal y compatibilidad TUI

> [English version](../en/terminal-and-tui.md)

## Motor e invariante de modo raw

SourisTerminal integra `rio-vt` detrás del trait `TerminalEngine` (`crates/terminal-core/src/engine/mod.rs`) sin sus features de PTY/renderer, combinado con `portable-pty` en hilos dedicados.

- **Entorno**: `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=SourisTerminal`.
- **Invariante TUI**: El editor de línea propio y los overlays de autocompletado se activan **solo** en `PromptState::PromptReady` con integración activa y sin pantalla alterna. En cualquier otro estado (comandos en ejecución, pantalla alterna, sin integración), el 100% del teclado pasa directo al PTY.
- **Consultas VT**: Las respuestas a DA1/DA2, DSR/CPR, DECRQM, XTWINOPS, colores dinámicos (OSC 4/10/11/12) y consultas de teclado Kitty se envían siempre de vuelta al PTY origen.
- **Protocolos de imagen**: El soporte de imágenes sixel/kitty/iTerm2 **no se anuncia** hasta que el renderizador dibuje los sprites respetando los límites de tamaño y píxeles.

*La matriz completa de protocolos, tablas de codificación y resultados con `tui-probe` y TUIs reales se detallan en las fases 2 y 6.*
