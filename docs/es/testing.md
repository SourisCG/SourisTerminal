# Estrategia de pruebas y matriz de verificación

> [English version](../en/testing.md)

## Regla estructural: cero tests inline

- **Cero bloques `#[cfg(test)] mod tests` dentro de `src/`** en los 9 crates del workspace (verificado automáticamente con `grep`).
- Todos los tests viven en `crates/<crate>/tests/` con fixtures en `crates/<crate>/tests/fixtures/`, probando únicamente mediante la API pública.
- Todos los benchmarks viven en `crates/<crate>/benches/`.

## Suites de tests automatizadas

| Crate | Archivos de test | Cobertura |
| --- | --- | --- |
| `souris-i18n` | `catalog_keys`, `locale_fallback`, `message_ids` | Paridad 1-a-1 de claves y `$placeholders` (`en` / `es`), fallback y cambio en caliente. |
| `souris-terminal-core` | `osc_tap`, `prompt_state_machine`, `blocks`, `git`, `input_encoding`, `mouse_encoding`, `queries`, `resize_reflow`, `security_paste`, `security_osc52`, `security_sanitize`, `security_limits` | Respuestas a consultas VT, teclado legacy + `modifyOtherKeys` + Kitty 5 flags, ratón X10/1000/1002/1003/1005/1006, reflow, DEC 2026, OSC 52/8, defensa contra escape de bracketed paste, saneado bidi/control y límites de imagen/OSC. |
| `souris-line-editor` | `editing`, `undo_redo`, `unicode_width`, `wrapping`, `kill_ring`, `history_navigation` | Edición por graphemes, preedit IME, undo/redo, kill ring, wrapping CJK/ZWJ y todas las reglas de ↑/↓ y prioridad del popup. |
| `souris-command-history` | `prefix_ranking`, `counting`, `persistence`, `recency`, `management`, `security_sql` | Orden de recencia para ↑/↓, persistencia SQLite y modos desactivado/activado diferido, limpieza y recorte de retención en vivo, SQL parametrizado contra inyección y permisos Unix `0600`/`0700`. |
| `souris-completion` | `context_parse`, `paths`, `executables`, `branches`, `spec_schema`, `spec_registry`, `ranking`, `security_specs` | Tokenizador, ranking ramas/specs/rutas/ejecutables (sin historial), rutas + UNC WSL, bits `+x` Unix y `PATHEXT` Windows, esquema JSON v1 y fusión, límites de tamaño/profundidad/entradas/bidi. |
| `souris-shell-integration` | `shell_detection`, `install_linux`, `install_windows`, `security_permissions`, `shells/{bash,zsh,powershell,cmd}` | Wrappers no invasivos, limpieza RAII, permisos Unix `0700`/`0600`, integración PTY real (`bash` en vivo en Linux; `zsh`, `pwsh`/`PS5.1`, `cmd` filtrados por SO y disponibilidad; WSL `#[ignore]` manual). |
| `souris-ui` | `grid_layout`, `layout_metrics`, `popup_placement`, `responsive`, `tab_strip`, `git_branch`, `history_config`, `ui_i18n` | Geometría viewport ↔ celdas, snapping DPI alto, flip/clamp/scroll del popup, pestañas adaptativas y mínimos de splits, coalescencia de resize, integración ↑/↓ persistente + autocompletado y cambio de idioma en caliente. |
| `souris-terminal` (`app`) | `config`, `keybindings` | Carga/guardado/clamp de TOML, permisos `0600` y comprobación de no conflicto con teclas TUI en modo raw. |
| `souris-tui-probe` | `probe_smoke`, `roundtrip_pty` | Prueba automática de ida y vuelta `ratatui`/`crossterm` en PTY (pantalla alterna, teclas, ratón SGR, bracketed paste, foco, resize, salida 0) + tests en vivo de `/usr/bin/less` y `/usr/bin/vim` en Linux. |

## Matriz de verificación de compatibilidad TUI

| Aplicación | Linux (PTY / Automático) | Windows / WSL | Comportamientos verificados |
| --- | --- | --- | --- |
| `souris-tui-probe` (`ratatui`/`crossterm`) | Automático (`roundtrip_pty.rs`) | Automático (CI `windows-latest`) | Pantalla alterna, flechas/teclas, clic ratón SGR, bracketed paste, eventos de foco, resize en vivo y salida 0. |
| `less` | Automático (`roundtrip_pty.rs`) | Manual / WSL | Entrada/salida de pantalla alterna, paginado y salida limpia (`q`). |
| `vim` / `neovim` | Automático `vim` (`roundtrip_pty.rs`) | Manual / Windows y WSL | Pantalla alterna, modos insertar/normal, Escape, `:q!`, Kitty keyboard y escritura OSC 52. |
| `htop` / `tmux` / `fzf` / `lazygit` / `ssh` | Lista de verificación manual | Manual / WSL | Ratón SGR/1002/1003, paso crudo de `Ctrl+C/B/W/R`, truecolor, caracteres de dibujo/anchos y reflow al redimensionar. |
| `vttest` / `esctest2` | Ejecución opcional headless | Opcional | Respuestas a consultas VT (DA1/DA2/DSR/CPR/DECRQM/XTWINOPS/OSC 4/10/11/12). |


## Perfiles de shell modificados y autocompletado por shell

- `shell-integration/tests/shells/{bash,zsh}.rs` ejecutan fixtures PTY reales con `.bashrc` personalizado (`PROMPT_COMMAND` arrays/funciones/alias) y `.zshenv` que cambia `ZDOTDIR`.
- `completion/tests/shell_filtering.rs` valida el corpus empaquetado de 240+ comandos y comprueba que los cmdlets de PowerShell nunca aparecen en bash/zsh, los builtins de cmd no aparecen en PowerShell y WSL bash oculta comandos exclusivos de Windows.
- `completion/tests/path_filtering.rs` verifica que los comandos desconocidos nunca caen al listado de directorios mientras las rutas explícitas y specs `file`/`directory` siguen completando; `ui/tests/completion_popup.rs` verifica los metadatos de hover, el clamp de scroll del popup y la geometría responsive/overflow del detalle; `ui/tests/input_routing.rs` verifica la normalización del keymap configurable y el aislamiento de teclas TUI en modo raw (sin capturas globales de `Ctrl+A/V`); `line-editor/tests/text_selection.rs` cubre hit-testing visual, navegación ↑/↓ por filas envueltas, selección con Shift, palabra/línea y cortar; `ui/tests/stream_selection.rs` cubre extracción parcial y multi-bloque sobre comandos/salidas; `ui/tests/context_menu.rs` valida las entradas del menú contextual por superficie; `ui/tests/editor_scrolling.rs` cubre el límite de 8 filas, auto-seguimiento, clamp de scroll, hit-testing con offset y geometría de scrollbar.
- `command-history/tests/management.rs` cubre limpieza/máximo/toggle en vivo y apertura diferida de la DB; `terminal-core/tests/password_prompt.rs` cubre detección de prompts de contraseña, parseo de rama en `.git/HEAD` y una ida y vuelta real de contraseña por PTY; `blocks.rs` y `shell-integration/tests/shells/bash.rs` verifican la salida en streaming antes de finalizar el comando; `terminal-core/tests/git.rs` cubre resolución de repositorio/worktree, refs locales/remotas sueltas + `packed-refs`, HEAD detached/refs inválidas y quoting seguro de comandos de cambio por shell. `completion/tests/branches.rs` cubre parseo de posición de rama, autocompletado fuzzy local/remota, ranking, supresión de rutas y caché async del worker; `ui/tests/git_branch.rs` cubre filtrado/orden/navegación/scroll/resultados obsoletos del popup, clamp de colocación y comandos de cambio según shell.
- `ui/tests/prompt_config.rs` y `app/tests/config.rs` cubren valores por defecto del perfil de prompt, validación hex, saneado, fallback de tema y persistencia TOML.
- `terminal-core/tests/reflow.rs` verifica el helper de reflow de celdas (líneas largas, estilos, wide chars, marcas combinadas, líneas vacías); `ui/tests/scaling.rs` verifica el escalado de salida de bloques; `ui/tests/editor_wrapping.rs` cubre comandos largos envueltos sin underflow en el recorte de tokens y columnas de wrap del compositor según el ancho real de la caja; `ui/tests/prompt_config.rs` verifica la división del cursor enmascarado de contraseña.
- `ui/tests/responsive.rs` verifica el periodo de quietud del settle y el coalescing además de anchos compactos de pestañas según contenido, ajuste de títulos largos activos/inactivos, objetivos de intercambio al arrastrar, pasos de rueda y presupuestos dinámicos de título; `ui/tests/tab_strip.rs` cubre geometría/easing de pestañas Chrome, interpolación animada de posición/ancho y continuidad al interrumpir, transiciones de alta/baja de pestañas, inserción al arrastrar, comportamiento instantáneo de pestañas en settling, límites de ancho medido del título y detección de truncado; `ui/tests/prompt_config.rs` y `app/tests/config.rs` también verifican que el título de la ventana del SO siga al nombre saneado del perfil de prompt; `terminal-core/tests/{blocks,live_cursor}.rs` cubren el cursor vivo del bloque y snapshots absolutos de cursor oculto/visible; los tests de wrap/escalado del composer cubren el layout final; `ui/tests/pane_management.rs` cubre actualización/clamp/reset de proporciones en splits anidados, mapeo puntero→ratio, cierre de paneles activos/inactivos/anidados conservando foco y rechazando cerrar el último, además de la promoción de pestañas ocultas; `ui/tests/terminal_config.rs` y `app/tests/config.rs` cubren resolución/fallbacks del directorio inicial y persistencia TOML de `[terminal]`; `ui/tests/tab_title.rs` cubre prioridad renombrado manual/OSC/carpeta/home, saneado y renombrado/reordenado de pestañas conservando el panel activo.
- `ui/tests/window_config.rs` y `app/tests/config.rs` cubren la rejilla por defecto 116×24 y el cálculo a distintas escalas DPI y con borde de Windows, validación/clamp de rangos, cálculo de tamaño con chrome, clamp a pantalla/mínimo, roundtrip TOML y ruta de configuración de Windows.
