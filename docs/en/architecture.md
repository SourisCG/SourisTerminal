# Architecture

> [Versión en español](../es/architecture.md)

SourisTerminal is organized as a multi-crate Cargo workspace with strict separation of concerns, zero `tokio` runtime dependencies, and isolated GPU/platform crates.

## Workspace Crate Map

| Crate | Package Name | Responsibility |
| --- | --- | --- |
| `crates/i18n` | `souris-i18n` | Fluent `.ftl` catalogs (`en`, `es`), typed `MessageId`, system locale detection, English fallback, hot switching. |
| `crates/terminal-core` | `souris-terminal-core` | `TerminalEngine` trait, `RioAdapter` (`rio-vt` without its PTY/renderer features), `portable-pty` session threads (`flume`), OSC 133/7/7337 tap (including WSL metadata), prompt state machine, command blocks, cmd `cd` hint parsing, WSL host/UNC path mapping, full keyboard/mouse/paste input encoding, security policies. |
| `crates/line-editor` | `souris-line-editor` | Pure-Rust GPUI-free Unicode/grapheme editor, cursor, selection, undo/redo, kill ring, cell wrapping, and Up/Down recency history navigation. |
| `crates/command-history` | `souris-command-history` | Bundled SQLite (`rusqlite`), migrations, in-memory recency index for ↑/↓, async background writer (`flume`), live enable/max/clear controls, `0600` permissions. |
| `crates/completion` | `souris-completion` | Shell-aware command-line tokenizer/quoting (POSIX/PowerShell/cmd), Git Branch / JSON v1 Spec / Path / WSL UNC / PATH Executable sources, `nucleo-matcher` fuzzy ranking, cancellable async engine. |
| `crates/shell-integration` | `souris-shell-integration` | Non-invasive wrapper launchers and scripts for `bash`, `zsh`, `pwsh`, Windows PowerShell 5.1, WSL, and best-effort `cmd.exe`. |
| `crates/ui` | `souris-ui` | Isolated GPUI (`=0.3.0`) views, custom grid `Element` with shaped-run LRU cache, prompt editor & block headers, completion popup/ghost text, block search, fuzzy command palette, Ctrl+R history search, session journal & previous-session card, validated local workflows, tabs/splits, headless-testable responsive layout math. |
| `crates/app` | `souris-terminal` (`souris_app`) | Binary entry point, `gpui_platform` (`=0.3.0`) Linux/Windows bootstrap, TOML configuration, configurable keymap. |
| `crates/tui-probe` | `souris-tui-probe` | Dev-only `ratatui`/`crossterm` fixture binary for automated TUI compatibility testing (never packaged). |

## Concurrency Model (No `tokio`)

- **PTY I/O**: Each pane owns a dedicated OS reader thread and non-blocking write queue backed by `flume` channels. VT parsing (`rio-vt`) and OSC tapping happen off the UI thread.
- **Frame Coalescing**: The PTY thread signals dirty state to GPUI at most once per rendered frame; when idle, CPU usage drops to ~0%.
- **Background Services**: History writes (`command-history`), filesystem/PATH completion scans (`completion`), and image decoding all execute on worker threads off the UI thread.

## Engine Isolation

`TerminalEngine` in `crates/terminal-core/src/engine/mod.rs` hides `rio-vt` behind immutable `GridSnapshot` structures (`CellSnapshot`, `RowSnapshot`, `CursorSnapshot`, `TerminalModesSnapshot`). The `ui` crate never imports `rio-vt` directly, allowing the VT backend to evolve or be replaced without touching rendering code.
