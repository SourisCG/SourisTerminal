# Editor de línea y bloques de comando

> [English version](../en/line-editor-and-blocks.md)

## Máquina de estados del prompt y bloques

`PromptStateMachine` (`crates/terminal-core/src/prompt/state_machine.rs`) gestiona las transiciones:

```
Raw/NoPrompt ↔ PromptRendering (133;A) → PromptReady (133;B) → Submitting → Running (133;C..D) → Raw/PromptReady
```

- **Guardia estricta de activación**: `editor_active()` devuelve `true` **únicamente** en estado `PromptReady`, con integración detectada y sin pantalla alterna.
- **Captura de prompt y ocultado A→C**: Las celdas estilizadas entre `133;A` y `133;B` se capturan para mostrarlas en la cabecera propia mientras las filas A→C subyacentes se ocultan (`hidden_by_prompt_overlay`) para evitar eco duplicado.
- **Bloques**: `CommandBlockList` registra texto saneado, CWD, prompt capturado, hora de inicio, duración, código de salida (`Succeeded`, `Failed(code)`, `CompletedUnknown`) y rango de filas de salida. Las cabeceras muestran badges localizados de salida, duración y botón de copiar comando.
- **Cancelación y EOF**: `Ctrl+C` en el prompt limpia el buffer local, cancela el envío pendiente y envía `0x03` al shell. `Ctrl+D` con buffer vacío reenvía `0x04` (EOF).

## Editor de línea en Rust puro (`crates/line-editor`)

`LineEditor` no depende de GPUI e incluye:
- Edición por graphemes Unicode (`unicode-segmentation`), movimiento por palabras y selección.
- Pila local acotada de undo/redo (`Ctrl+Z` / `Ctrl+Shift+Z`).
- Kill ring estilo Emacs (`Ctrl+K`, `Ctrl+U`, `Ctrl+W`, `Ctrl+Y` yank, `Alt+Y` yank-pop).
- Wrapping por ancho de celdas (`unicode-width`, CJK doble ancho, marcas combinadas, emoji ZWJ) y preedit IME.
- Edición multilínea (`Shift+Enter` inserta `\n`; `Enter` envía usando la estrategia del shell).

## Navegación del historial con ↑/↓

`LineEditor::handle_vertical_key` implementa el comportamiento clásico de shell por recencia:
1. **Prioridad del popup**: Si el popup de autocompletado está abierto, **↑/↓** navegan las sugerencias del popup y nunca disparan el historial.
2. **Buffer vacío o entrada recuperada sin editar**: **↑** carga comandos anteriores por recencia (`last_used_at` DESC, deduplicado). **↓** avanza hacia entradas más recientes y al pasar la más reciente restaura el buffer vacío.
3. **Texto manual o entrada editada**: En cuanto el usuario escribe manualmente o modifica una entrada recuperada, **↑/↓** dejan de navegar el historial (mueven el cursor entre líneas en multilínea o no hacen nada en línea simple).
4. **Persistencia y fallback**: Usa consultas de recientes del historial SQLite cuando está habilitado (Fase 5) y recurre automáticamente a `SessionHistory` en memoria con la misma semántica cuando el historial persistente está desactivado.


## Enrutado de entrada y garantías de foco

- El panel de terminal activo adquiere el foco de teclado tras el primer frame y en cambios de pestaña/panel, clics y al cerrar Ajustes. `render` nunca modifica el foco.
- El editor del prompt reenvía toda tecla no gestionada al pipeline de texto/IME de GPUI en lugar de descartarla, y `EntityInputHandler` implementa rangos UTF-16 con selección y commits de preedit.
- Los atajos de la aplicación provienen del `keymap` configurable en `config.toml`. El modo TUI raw solo respeta bindings marcados `active_in_raw_mode`; las teclas estándar de TUI con un solo modificador (`Ctrl+C`, `Ctrl+D`, `Ctrl+Z`, etc.) nunca se capturan.
- Los eventos de ratón, rueda y selección se enrutan solo al grid raw del terminal; las superficies de prompt/bloques nunca filtran eventos de ratón al PTY.


## Superficie unificada estilo Warp

- El grid del terminal es siempre la única fuente de verdad para scrollback, salida, selección y fidelidad TUI; se eliminó el cambio dual entre tarjetas y grid.
- Las cabeceras de comando (cwd, comando, duración, código de salida) se dibujan inline sobre el grid nativo, y el compositor se acopla abajo solo en `PromptReady`.
- El popup de autocompletado usa el solver responsive compartido (flip/clamp/scroll), y el compositor comparte métricas de fuente, zoom y DPI con el terminal.
- Cerrar una pestaña cierra todos sus paneles y procesos, el desbordamiento mantiene visible la pestaña activa y cicla pestañas ocultas al pulsar, y los splits respetan tamaños mínimos.
- El estado activo del prompt alimenta la barra de estado (PromptReady, Running, TUI raw, fallback de shell nativo, Exited), y los resizes diferidos del PTY se aplican automáticamente tras el coalescing.
