# SourisTerminal

> [Read in English](README.md)

**SourisTerminal** es una terminal emuladora acelerada por GPU escrita en Rust para **Linux y Windows**, construida con **GPUI** (`=0.3.0`), **rio-vt** y **portable-pty**. Ofrece una experiencia tipo Warp con editor de línea propio y bloques de comando **sin funciones de IA**, compatibilidad completa con aplicaciones TUI, autocompletado estilo VSCode, navegación clásica del historial con ↑/↓, diseño responsive, políticas estrictas de seguridad e interfaz traducida al inglés y español.

## Características

- **Interfaz acelerada por GPU (GPUI `=0.3.0`)**: Wayland/X11 + wgpu en Linux; Win32 + DirectWrite + Direct3D 11 en Windows, con `TerminalGridElement` propio y caché LRU de shaping de glifos.
- **Espacio de trabajo unificado estilo Warp**: un único grid nativo para scrollback/selección/fidelidad TUI, bloques de comando continuos sin bordes (fila de metadatos, comando en negrita, salida directa), una tarjeta de compositor flotante y centrada solo en `PromptReady`, foco inicial/IME/selección fiables, atajos configurables, pestañas planas estilo Warp navegables y tooltips en cada acción de solo icono, y resize coalescionado del PTY. Se elimina la barra de estado inferior; el tamaño de rejilla y el zoom viven en Ajustes. Las pestañas y splits nuevos heredan por defecto el directorio actual del panel activo (`[terminal] start_directory = "current"`, o `"home"` para la carpeta de inicio/predeterminada de Windows, configurable en Ajustes → Terminal); clic derecho en `+` ofrece opciones explícitas de nueva pestaña en carpeta actual/inicio; las pestañas muestran el nombre de la carpeta con renombrado manual (doble clic: Enter confirma, Escape restaura) y títulos OSC 0/2 de apps (opencode), se pueden arrastrar para reordenar, y las pestañas ocultas se abren en un popup Warp desplazable que promueve la pestaña seleccionada al frente. La integración Git básica muestra el pill de rama actual en el compositor: al hacer clic abre un selector buscable estilo Warp (locales + remotas, navegación por teclado) que ejecuta `git switch` como un bloque normal, y la rama se refresca al instante al terminar los comandos.
- **Compatibilidad total con TUIs**: Trait `TerminalEngine` sobre `rio-vt` (`default-features = false`), teclado legacy + `modifyOtherKeys` + protocolo Kitty de 5 flags, ratón/rueda X10/1000/1002/1003/1005/1006, respuestas a consultas VT (DA1/DA2/DSR/CPR/DECRQM/XTWINOPS/OSC 4/10/11/12/Kitty), salida sincronizada DEC 2026, pantalla alterna, reflow y modo raw estricto fuera del prompt.
- **Editor propio y bloques de comando**: Integración de shell sin modificar dotfiles (`bash`, `zsh`, PowerShell 7, Windows PowerShell 5.1, WSL y `cmd.exe` best-effort) tolerante a perfiles modificados (los perfiles de PowerShell se cargan una sola vez mediante wrappers dot-sourced con `-NoProfile`), prompts personalizados, `PROMPT_COMMAND` en string/array y cambios de `ZDOTDIR`, con fallback raw garantizado, seguimiento OSC 133/7/7337 (más metadatos WSL de distro/home/PATH), captura del prompt real, bloques de comando estilo Warp, edición por graphemes Unicode, undo/redo, kill ring, wrapping, preedit IME y recuperación con reinicio del shell al salir.
- **Autocompletado estilo VSCode e historial con ↑/↓**: Ghost text y popup con descripciones respaldados solo por fuentes estructuradas: rutas del sistema de archivos (incluido WSL UNC), ejecutables en `PATH`/`PATHEXT` cacheados, ramas Git y specs JSON v1 de datos puros y filtradas por shell (240+ comandos con todos sus subcomandos/opciones: git, gh, dnf, cargo, npm/pnpm, maven/gradle, tauri, godot, VS Code, opencode, flatpak, Java, Python, PHP, PowerShell/Windows y utilidades Linux + extensiones de usuario). El historial de comandos **no** se usa en el autocompletado (un typo puntual nunca ensucia las sugerencias); alimenta la navegación clásica con ↑/↓ por recencia cuando el prompt está vacío, persistido en SQLite propio (máximo 10,000 entradas por defecto, compartido entre pestañas/ventanas, fallback automático al historial de sesión si se desactiva), con Ajustes de Historial en Preferencias (activar/desactivar, máximo de entradas y Limpiar historial). Las specs específicas de shell (cmdlets de PowerShell, builtins de cmd/POSIX) se filtran según la shell detectada del panel para que nunca se mezclen entre shells; el análisis y quoting siguen la sintaxis POSIX/PowerShell/cmd (barras invertidas Windows, comillas/backticks de PowerShell, `&` de cmd). Los paneles WSL mantienen rutas Linux/`$HOME`, resuelven specs Linux y escanean el `PATH` de la distro vía `\\wsl.localhost\<distro>`, mientras `cmd.exe` best-effort registra comandos enviados y cambios simples de cwd con `cd`/`chdir`. En posiciones de rama Git (`checkout`, `switch`, `merge`, `rebase`, `branch -d/-m`, `reset`, …), una fuente cacheada de ramas sugiere ramas locales y remotas con ranking fuzzy, locales/actual primero y sin mezclar rutas genéricas; las remotas insertan el nombre local de tracking en `switch` cuando no hay ambigüedad.
- **Experiencia local estilo Warp**: bloques de comando continuos sin bordes ni rails de estado, metadatos de cwd/rama/duración, acciones al hover con tooltips explicativos (copiar comando/salida/bloque, reejecutar, marcar, colapsar), menú contextual por bloque, separadores temporales y tarjeta flotante descartable de sesión anterior; bloques en ejecución con spinner y tiempo transcurrido en vivo. `Ctrl+F` busca en bloques/salida, `Ctrl+R` abre búsqueda inversa en el historial, `Ctrl+Shift+P` abre una paleta de comandos local fuzzy, `Alt+↑/↓` navega entre bloques, las autosugerencias inline de historial son opt-in (desactivadas por defecto) y los snippets locales validados en `workflows.json` con parámetros `{{param}}` se invocan desde la paleta — todo local, con cero IA/cloud.
- **Rejilla inicial 116×24 y diseño responsive**: abre en 116×24 celdas por defecto (`[window] columns/rows`, ajustable en vivo en Ajustes → Ventana con Aplicar/Restablecer, consciente de DPI y acotado al área visible del monitor) además de pestañas adaptativas, splits recursivos con divisores arrastrables redimensionables y botones de cerrar por panel, DPI alto, zoom en vivo y resize coalescido del PTY.
- **Diseño responsive y paneles**: barra de pestañas segmentada plana estilo Warp con pestañas a altura completa, separadores sutiles y superficie más clara en la activa, anchos compactos medidos según contenido (84–220 px activa / 180 px inactiva, sin pestañas cortas gigantes), truncado con elipsis y tooltip del título completo al hover para nombres largos, transiciones animadas de apertura/cierre/reordenado/ancho (las pestañas nuevas asientan su título sin animaciones en cascada), arrastre donde la pestaña sigue al cursor y los vecinos se deslizan, botón de cierre hover/activo con tooltip, rueda para ciclar pestañas, clic medio para cerrar, popup de overflow y lista desplazable de ocultas; el título de la ventana del SO sigue al nombre del perfil de prompt (`Souris` por defecto) y se actualiza en vivo desde Ajustes → Prompt; splits recursivos horizontales/verticales redimensionables con cierre por panel y tooltip, ajuste de píxeles en DPI alto, zoom en vivo (`50%`–`300%`), resize coalescionado del PTY y pestaña de Ajustes estilo Warp. Los overlays redondeados estilo Warp (paleta de comandos, búsqueda en bloques, búsqueda de historial, workflows, selector de rama Git) exponen controles anterior/siguiente/cerrar con tooltip.
- **UI y documentación bilingües**: Catálogos Fluent (`i18n`) en inglés y español con detección del idioma del sistema, override en configuración, fallback a inglés y cambio en caliente.
- **Seguridad y rendimiento**: `#![forbid(unsafe_code)]` en los 9 crates del workspace, hilos dedicados por PTY con `flume` (sin `tokio` en Linux/Windows), lectura OSC 52 denegada por defecto, saneado de bracketed paste y metadatos, permisos `0600`/`0700` y benchmarks `criterion` verificados.

## Inicio rápido y configuración

```bash
# Compilar y verificar todo
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check

# Compilar binario release y ejecutar
cargo build --release --workspace
./target/release/souris-terminal

# Diagnóstico CLI y generación de configuración por defecto
./target/release/souris-terminal --version
./target/release/souris-terminal --check-config
./target/release/souris-terminal --dump-default-config > ~/.config/souris-terminal/config.toml
```

### Atajos de teclado por defecto

| Atajo | Acción | Activo en modo TUI directo |
| --- | --- | --- |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copiar / Pegar (saneado) | Sí |
| `Ctrl+Shift+T` / `Ctrl+Shift+W` | Nueva pestaña / Cerrar panel o pestaña | Sí |
| Arrastrar divisor / doble clic en divisor | Redimensionar paneles / volver a 50/50 | — |
| `Ctrl+Shift+D` / `Ctrl+Shift+E` | Dividir a la derecha / Dividir abajo | Sí |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Acercar / Alejar / Restablecer zoom | Sí |
| `Ctrl+,` / `Ctrl+Shift+L` | Abrir Ajustes / Cambiar idioma (`en`/`es`) | Sí |
| `Ctrl+Space` | Abrir popup de autocompletado | No (solo en PromptReady) |
| `Tab` / `→` / `Esc` | Aceptar / Cerrar autocompletado | No (solo en PromptReady) |
| `↑` / `↓` | Navegar popup (si está abierto) o historial por recencia (si está vacío) | No (solo en PromptReady) |

Consulta la [Guía de desarrollo](docs/es/development.md) para los requisitos de Linux y Windows (incluyendo MSVC Build Tools, Windows SDK y `fxc.exe` para compilaciones release en Windows).

## Documentación

| Guía | Español | English |
| --- | --- | --- |
| Arquitectura | [architecture.md](docs/es/architecture.md) | [architecture.md](docs/en/architecture.md) |
| Desarrollo (Linux y Windows) | [development.md](docs/es/development.md) | [development.md](docs/en/development.md) |
| Terminal y compatibilidad TUI | [terminal-and-tui.md](docs/es/terminal-and-tui.md) | [terminal-and-tui.md](docs/en/terminal-and-tui.md) |
| Integración de shells | [shell-integration.md](docs/es/shell-integration.md) | [shell-integration.md](docs/en/shell-integration.md) |
| Editor de línea y bloques | [line-editor-and-blocks.md](docs/es/line-editor-and-blocks.md) | [line-editor-and-blocks.md](docs/en/line-editor-and-blocks.md) |
| Historial de comandos | [command-history.md](docs/es/command-history.md) | [command-history.md](docs/en/command-history.md) |
| Especificaciones de autocompletado (JSON v1) | [completion-specs.md](docs/es/completion-specs.md) | [completion-specs.md](docs/en/completion-specs.md) |
| Diseño responsive | [responsive-design.md](docs/es/responsive-design.md) | [responsive-design.md](docs/en/responsive-design.md) |
| Internacionalización (i18n) | [i18n.md](docs/es/i18n.md) | [i18n.md](docs/en/i18n.md) |
| Optimización y benchmarks | [optimization.md](docs/es/optimization.md) | [optimization.md](docs/en/optimization.md) |
| Política de seguridad | [security.md](docs/es/security.md) | [security.md](docs/en/security.md) |
| Estrategia de pruebas y matriz TUI | [testing.md](docs/es/testing.md) | [testing.md](docs/en/testing.md) |
| Plan de implementación | [plan.md](docs/es/plan.md) | [plan.md](docs/en/plan.md) |

## Licencia

Distribuido bajo la licencia [GNU General Public License v3.0](LICENSE).
