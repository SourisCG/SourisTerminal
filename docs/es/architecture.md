# Arquitectura

> [English version](../en/architecture.md)

SourisTerminal está organizado como un workspace Cargo multicrate con separación estricta de responsabilidades, sin dependencias de `tokio` y con los crates de GPU y plataforma completamente aislados.

## Mapa de crates del workspace

| Crate | Nombre del paquete | Responsabilidad |
| --- | --- | --- |
| `crates/i18n` | `souris-i18n` | Catálogos Fluent `.ftl` (`en`, `es`), `MessageId` tipado, detección del idioma del sistema, fallback a inglés y cambio en caliente. |
| `crates/terminal-core` | `souris-terminal-core` | Trait `TerminalEngine`, `RioAdapter` (`rio-vt` sin sus features de PTY/renderer), hilos de sesión `portable-pty` (`flume`), tap de OSC 133/7/7337 (incluidos metadatos WSL), máquina de estados del prompt, bloques de comando, parseo de pistas `cd` de cmd, mapeo de rutas WSL/UNC, codificación completa de teclado/ratón/pegado y políticas de seguridad. |
| `crates/line-editor` | `souris-line-editor` | Editor Unicode/graphemes en Rust puro sin GPUI: cursor, selección, undo/redo, kill ring, wrapping por celdas y navegación de historial con ↑/↓ por recencia. |
| `crates/command-history` | `souris-command-history` | SQLite embebido (`rusqlite`), migraciones, índice en memoria de recientes para ↑/↓, escritor asíncrono (`flume`), controles en vivo de activar/máximo/limpiar y permisos `0600`. |
| `crates/completion` | `souris-completion` | Tokenizador/quoting de línea según shell (POSIX/PowerShell/cmd), fuentes Ramas Git / Specs JSON v1 / Rutas / UNC WSL / Ejecutables `PATH`, ranking fuzzy `nucleo-matcher`, motor async cancelable. |
| `crates/shell-integration` | `souris-shell-integration` | Wrappers no invasivos y scripts para `bash`, `zsh`, `pwsh`, Windows PowerShell 5.1, WSL y `cmd.exe` best-effort. |
| `crates/ui` | `souris-ui` | Vistas GPUI (`=0.3.0`) aisladas, `Element` propio para la rejilla con caché LRU de runs, editor de prompt y cabeceras de bloque, popup/ghost text, búsqueda en bloques, paleta fuzzy, búsqueda de historial Ctrl+R, diario de sesión y tarjeta de sesión anterior, workflows locales validados, pestañas/splits y layout responsive testeable sin GUI. |
| `crates/app` | `souris-terminal` (`souris_app`) | Punto de entrada del binario, arranque `gpui_platform` (`=0.3.0`) en Linux/Windows, configuración TOML y mapa de atajos configurables. |
| `crates/tui-probe` | `souris-tui-probe` | Binario `ratatui`/`crossterm` solo para desarrollo y pruebas automáticas de TUIs (no se distribuye). |

## Modelo de concurrencia (sin `tokio`)

- **E/S de PTY**: Cada panel posee un hilo dedicado de lectura y una cola de escritura no bloqueante con canales `flume`. El parseo VT (`rio-vt`) y el tap OSC ocurren fuera del hilo de UI.
- **Coalescencia por frame**: El hilo de PTY notifica suciedad a GPUI como máximo una vez por frame renderizado; en inactividad el uso de CPU cae a ~0%.
- **Servicios en segundo plano**: Escrituras del historial (`command-history`), escaneos de rutas/`PATH` (`completion`) y decodificación de imágenes se ejecutan en hilos de trabajo fuera del hilo de UI.

## Aislamiento del motor

`TerminalEngine` en `crates/terminal-core/src/engine/mod.rs` encapsula `rio-vt` detrás de estructuras inmutables `GridSnapshot` (`CellSnapshot`, `RowSnapshot`, `CursorSnapshot`, `TerminalModesSnapshot`). El crate `ui` nunca importa `rio-vt` directamente, permitiendo cambiar el motor VT sin modificar el renderizador.
