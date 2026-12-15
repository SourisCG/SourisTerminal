# Terminal Emulation & TUI Compatibility

> [Versión en español](../es/terminal-and-tui.md)

## Engine & Dedicated PTY Threads

SourisTerminal wraps `rio-vt` (`0.5.x`, `default-features = false`) behind `TerminalEngine` (`crates/terminal-core/src/engine/mod.rs`) and pairs it with `portable-pty` (`0.9`) running on dedicated OS threads with `flume` channels (**no `tokio`**):

- **Reader thread (`souris-pty-reader`)**: reads 16 KiB chunks from the PTY master, runs `OscTap`, advances `RioAdapter`, updates the prompt state machine, immediately routes VT query replies back to the PTY write queue, and signals a coalesced `bounded(1)` wake channel so GPUI paints at most once per batch and consumes ~0% CPU when idle.
- **Writer thread (`souris-pty-writer`)**: drains outbound bytes in bounded `4 KiB` chunks (`PTY_PASTE_CHUNK_BYTES`) so large clipboard pastes never block the UI thread.
- **Environment variables**: `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=SourisTerminal`.
- **Windows ConPTY note**: `portable-pty` uses Windows ConPTY on Windows 10/11. On Windows 11 22H2+ hosts that support `PSEUDOCONSOLE_PASSTHROUGH_MODE`, pass-through improves VT sequence fidelity (such as Kitty keyboard & SGR underline variants) when supported by the system ConPTY build; SourisTerminal keeps VT sequences clean across both standard ConPTY and passthrough hosts.

## Hard TUI Compatibility Invariant

The custom prompt editor and completion overlays activate **only** in `PromptState::PromptReady` with active shell integration and the primary screen buffer. Whenever a command is executing (`OSC 133;C`), the alternate screen is active (`DECSET 1049`), or shell integration is absent, **100% of terminal input forwards directly to the PTY**.

Reserved application shortcuts (`Ctrl+Shift+C/V`, `Ctrl+Shift+T/W/D/E`, `Ctrl+=/Ctrl+-/Ctrl+0`) are verified by unit tests never to hijack single-modifier TUI keys (`Ctrl+C`, `Ctrl+D`, `Ctrl+Z`, `Ctrl+R`, `Ctrl+W`, `Ctrl+B`, `Alt+*`, function keys).

## Supported Input & Terminal Protocols

| Area | Supported Features |
| --- | --- |
| **Keyboard** | Legacy VT/xterm keys, `DECCKM` application cursor, `DECKPAM` application keypad, xterm `modifyOtherKeys` levels 1 & 2, full **Kitty keyboard protocol** (push/pop stack + all 5 flags: disambiguate, report event types press/repeat/release via GPUI `on_key_down`/`on_key_up`, alternate keys, all keys as escapes, associated text). |
| **Mouse & Wheel** | Modes `1000` (click), `1002` (drag), `1003` (any motion), `1005` (UTF-8 coords), `1006` (SGR extended), X10 fallback, Shift/Alt/Ctrl modifiers, wheel up/down. Holding `Shift` bypasses TUI mouse capture for local text selection. |
| **Paste & Focus** | Bracketed paste (`DECSET 2004`) with breakout/control sanitization, focus reporting (`DECSET 1004` `CSI I`/`CSI O`). |
| **VT Queries** | DA1 (`CSI c`), DA2 (`CSI > c`), DSR (`CSI 5 n`), CPR (`CSI 6 n`), DECRQM (`CSI ? Pm $ p`), XTWINOPS (`14t`/`18t`), dynamic colors (`OSC 4/10/11/12`), Kitty keyboard query (`CSI ? u`). |
| **Rendering** | 16/256/24-bit truecolor, bold/dim/italic/inverse/hidden/strikethrough, single/double/curly/dotted/dashed underlines with custom underline color, wide chars/emoji/combining marks, cursor shapes (block/beam/underline/hollow), scrollback, selection (drag, double-click word, triple-click line), DEC 2026 synchronized output with expiry timeout, reflow on resize. |
| **Images** | Sixel/Kitty/iTerm2 graphics updates are guarded by `ImageLimits` (16 MiB payload, 4096×4096, 16M pixels); **image support is intentionally not advertised in DA1** until the GPU sprite renderer draws images. |

## GPU Grid Renderer

`TerminalGridElement` (`crates/ui/src/terminal/grid_element.rs`) renders only visible rows:
1. Coalesces uniform adjacent background cells into single GPU quads.
2. Groups identically styled foreground cells into runs and caches shaped lines in `GlyphRunCache` (`lru`, default 4096 entries) keyed by `(text, font, size, scale, colors, style)`.
3. Paints cursor and selection overlays as GPU quads.
