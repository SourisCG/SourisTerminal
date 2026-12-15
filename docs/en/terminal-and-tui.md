# Terminal Emulation & TUI Compatibility

> [Versión en español](../es/terminal-and-tui.md)

## Engine & Raw-Mode Invariant

SourisTerminal embeds `rio-vt` behind `TerminalEngine` (`crates/terminal-core/src/engine/mod.rs`) with default PTY/renderer features disabled, paired with `portable-pty` on dedicated OS threads.

- **Environment**: `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=SourisTerminal`.
- **Hard TUI Invariant**: The custom prompt editor and completion overlays activate **only** in `PromptState::PromptReady` with active shell integration and the primary screen buffer. In all other states (running commands, alternate screen, missing integration), 100% of terminal keys forward raw to the PTY.
- **VT Queries**: Replies to DA1/DA2, DSR/CPR, DECRQM, XTWINOPS, dynamic colors (OSC 4/10/11/12), and Kitty keyboard queries are routed directly back to the originating PTY.
- **Image protocols**: Sixel/Kitty/iTerm2 image support is **not advertised** until the sprite renderer actively draws images and enforces pixel/payload bounds.

*Detailed protocol matrix, input encoding tables, and `tui-probe` + real TUI verification results are expanded in Phases 2 and 6.*
