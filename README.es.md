# SourisTerminal

> [Read in English](README.md)

**SourisTerminal** es una terminal emuladora acelerada por GPU escrita en Rust para **Linux y Windows**, construida con **GPUI** (`=0.3.0`), **rio-vt** y **portable-pty**. Ofrece una experiencia tipo Warp con editor de línea propio y bloques de comando **sin funciones de IA**, compatibilidad completa con aplicaciones TUI, autocompletado estilo VSCode, navegación clásica del historial con ↑/↓, diseño responsive, políticas estrictas de seguridad e interfaz traducida al inglés y español.

## Características principales

- **Interfaz acelerada por GPU (GPUI `=0.3.0`)**: Wayland/X11 + wgpu en Linux; Win32 + DirectWrite + Direct3D 11 en Windows.
- **Compatibilidad total con TUIs**: Abstracción `TerminalEngine` sobre `rio-vt` con codificación completa de teclado/ratón/pegado/IME, respuestas a consultas VT, salida sincronizada (DEC 2026), pantalla alterna y modo raw estricto fuera del prompt.
- **Editor propio y bloques de comando**: Integración de shell sin modificar dotfiles (`bash`, `zsh`, PowerShell 7, Windows PowerShell 5.1, WSL y `cmd.exe` best-effort), seguimiento de OSC 133/7/7337, captura del prompt real y bloques de comando estilo Warp.
- **Autocompletado estilo VSCode e historial con ↑/↓**: Ghost text y popup con descripciones basados en historial SQLite por frecuencia, rutas del sistema de archivos, ejecutables en `PATH` y specs JSON v1 de datos puros — más navegación clásica del historial con ↑/↓ por recencia cuando el prompt está vacío.
- **UI y documentación bilingües**: Catálogos Fluent (`i18n`) en inglés y español con detección del idioma del sistema, override en configuración, fallback a inglés y cambio en caliente.
- **Seguridad y rendimiento**: Hilos dedicados por PTY con `flume` (sin `tokio`), lectura de OSC 52 denegada por defecto, saneado de pegado y metadatos, permisos `0600`/`0700` y benchmarks con `criterion`.

## Inicio rápido

```bash
# Verificar formato, lints, tests y política de dependencias
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check

# Ejecutar SourisTerminal
cargo run --bin souris-terminal
```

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
| Estrategia de pruebas | [testing.md](docs/es/testing.md) | [testing.md](docs/en/testing.md) |
| Plan de implementación | [plan.md](docs/es/plan.md) | [plan.md](docs/en/plan.md) |

## Licencia

Distribuido bajo la licencia [Apache License, Version 2.0](LICENSE).
