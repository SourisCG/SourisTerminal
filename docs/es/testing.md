# Estrategia de pruebas

> [English version](../en/testing.md)

## Regla estructural: cero tests inline

SourisTerminal exige separación estricta entre código de producción y tests:
- **Cero bloques `#[cfg(test)] mod tests` dentro de `src/`** en todo el workspace.
- Cada crate mantiene sus pruebas en `crates/<crate>/tests/` y sus datos en `crates/<crate>/tests/fixtures/`, probando únicamente a través de su API pública.
- Los benchmarks viven en `crates/<crate>/benches/`.

## Capas de pruebas

1. **Paridad i18n (`crates/i18n/tests/`)**: Paridad exacta de claves y `$placeholders` Fluent entre todos los idiomas, resolución de fallback, cambio en caliente y cobertura 1-a-1 de `MessageId::ALL`.
2. **Núcleo de terminal y seguridad (`crates/terminal-core/tests/`)**: Tap OSC, máquina de estados del prompt, bloques, codificación de teclado/ratón, respuestas a consultas VT, resize/reflow y suites `security_*.rs` (pegado, OSC 52, sanitización, límites).
3. **Editor de línea (`crates/line-editor/tests/`)**: Edición, undo/redo, ancho Unicode, wrapping, kill ring y reglas de navegación ↑/↓ del historial.
4. **Historial y autocompletado (`crates/command-history/tests/`, `crates/completion/tests/`)**: Ranking por prefijo y frecuencia, contadores, persistencia SQLite, orden de recencia, SQL parametrizado y permisos, tokenización de contexto, rutas/`PATH`, esquema JSON v1 y seguridad de specs.
5. **Integración de shells (`crates/shell-integration/tests/`)**: Tests de instalación por plataforma, permisos restrictivos Unix, detección de shell y tests en PTY real bajo `tests/shells/` (con `cfg(target_os)`; WSL marcado `#[ignore]` para pruebas manuales).
6. **UI sin ventana y diseño responsive (`crates/ui/tests/`)**: Layout de rejilla, colocación/clamp de popup, métricas de fuente/DPI, breakpoints adaptativos y verificaciones i18n de UI.
7. **Compatibilidad TUI (`crates/tui-probe/`)**: Pruebas automáticas de ida y vuelta en PTY contra el fixture `ratatui`/`crossterm` más matriz documentada de TUIs reales (`vim`/`neovim`, `less`, `htop`, `tmux`, `fzf`, `lazygit`).
