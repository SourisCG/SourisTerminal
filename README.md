# SourisTerminal

> [Leer en español](README.es.md)

**SourisTerminal** is a GPU-accelerated terminal emulator written in Rust for **Linux and Windows**, built with **GPUI** (`=0.3.0`), **rio-vt**, and **portable-pty**. It provides a Warp-inspired command-block and custom line-editor experience **with zero AI features**, full compatibility with interactive TUIs, VSCode-style autocompletion, classic shell Up/Down history navigation, responsive layout, strict security defaults, and native English/Spanish localization.

## Features

- **GPU-accelerated UI (GPUI `=0.3.0`)**: Wayland/X11 + wgpu on Linux; Win32 + DirectWrite + Direct3D 11 on Windows, with custom `TerminalGridElement` and LRU glyph-run shaping cache.
- **Warp-style unified workspace**: single native terminal grid for scrollback/selection/TUI fidelity, continuous borderless command blocks (metadata row, bold command, direct output), a floating centered prompt composer card only in `PromptReady`, reliable initial focus/IME/selection routing, configurable keybindings, flat Warp-style tabs with navigation and tooltips on every icon-only action, and coalesced PTY resize. The bottom status bar is removed; grid size and zoom live in Settings. New tabs and split panes inherit the active pane’s current working directory by default (`[terminal] start_directory = "current"`, or `"home"` for the platform home/default folder, configurable in Settings → Terminal); right-clicking `+` offers explicit current-folder/home new-tab choices, tabs show folder names with manual rename (double-click: Enter commits, Escape restores) and OSC 0/2 app titles (opencode), can be dragged to reorder, and overflowed tabs open in a scrollable Warp popup that promotes the selected tab to the front. Basic Git integration shows the current branch pill in the composer: clicking it opens a searchable Warp-style switcher (locals + remotes, keyboard navigation) that runs `git switch` as a regular block, and the branch refreshes immediately when commands finish.
- **Full TUI compatibility**: Dedicated `TerminalEngine` trait over `rio-vt` (`default-features = false`), legacy + `modifyOtherKeys` + 5-flag Kitty keyboard protocol, X10/1000/1002/1003/1005/1006 mouse & wheel, VT query responses (DA1/DA2/DSR/CPR/DECRQM/XTWINOPS/OSC 4/10/11/12/Kitty), DEC 2026 synchronized output, alt-screen, reflow, and strict raw-mode passthrough outside shell prompts.
- **Custom line editor & command blocks**: Non-invasive shell integration (`bash`, `zsh`, PowerShell 7, Windows PowerShell 5.1, WSL, best-effort `cmd.exe`) that tolerates customized profiles (PowerShell profiles load once via `-NoProfile` dot-sourced wrappers), custom prompts, `PROMPT_COMMAND` arrays/strings, and `ZDOTDIR` changes, with guaranteed raw fallback, OSC 133/7/7337 tracking (plus WSL distro/home/PATH metadata), captured shell prompt headers, Warp-style command blocks, Unicode grapheme editing, undo/redo, kill ring, wrapping, IME preedit, and shell exit restart recovery.
- **VSCode-style autocompletion & Up/Down history**: Inline ghost text and popup with descriptions backed by structured sources only — filesystem paths (including WSL UNC paths), cached `PATH`/`PATHEXT` executables, Git branches, and shell-aware pure-data JSON v1 specs (240+ commands with full subcommands/options (git, gh, dnf, cargo, npm/pnpm, maven/gradle, tauri, godot, VS Code, opencode, flatpak, Java, Python, PHP, PowerShell/Windows, Linux utilities) + user overrides). Command history is **not** used by autocomplete (one-off typos never pollute suggestions); it powers classic recency-ordered Up/Down navigation when the prompt is empty, persisted in app-owned SQLite (default max 10,000 entries, shared across tabs/windows, automatic session-history fallback when disabled), with History settings in Preferences (enable/disable, max entries, Clear history). Shell-specific specs (PowerShell cmdlets, cmd builtins, POSIX builtins) are filtered by the detected pane shell so suggestions never leak across shells; parsing and quoting follow POSIX/PowerShell/cmd syntax (Windows backslashes, PowerShell quotes/backticks, cmd `&`). WSL panes keep Linux paths/`$HOME`, resolve Linux specs and scan the distro `PATH` via `\\wsl.localhost\<distro>`, while `cmd.exe` best-effort records submitted commands and simple `cd`/`chdir` cwd changes. In Git branch positions (`checkout`, `switch`, `merge`, `rebase`, `branch -d/-m`, `reset`, …), a cached branch source suggests local and remote branches with fuzzy ranking, locals/current first, suppressing generic path noise; remote branches insert the local tracking name for `switch` when unambiguous.
- **Warp-style local workflow UX**: continuous borderless command blocks without cards or status rails, cwd/branch/duration metadata, hover actions with explanatory tooltips (copy command/output/block, rerun, bookmark, collapse), right-click block menus, session timestamps and a dismissible floating previous-session card; running blocks show a spinner and live elapsed time. `Ctrl+F` searches blocks/output, `Ctrl+R` opens history reverse search, `Ctrl+Shift+P` opens a fuzzy local command palette, `Alt+↑/↓` moves between blocks, inline history autosuggestions are opt-in (off by default), and validated local `workflows.json` snippets with `{{parameter}}` prompts are available from the palette — all local, with zero AI/cloud features.
- **Wide 116×24 initial grid & responsive layout**: opens at 116×24 terminal cells by default (`[window] columns/rows`, adjustable live in Settings → Window with Apply/Reset, DPI-aware and clamped to the display work area) plus adaptive tabs, recursive splits with draggable resizable dividers and per-pane close buttons, high-DPI snapping, live zoom, and coalesced PTY resize.
- **Responsive layout & panels**: flat Warp-style segmented tab strip with full-height tabs, subtle separators and a lighter active surface, measured content-aware widths (84–220 px active / 180 px inactive, no oversized short tabs), ellipsis truncation with full-title hover tooltip for long names, animated open/close/reorder/width transitions (newly opened tabs settle their title without cascading motion), cursor-following drag with neighbors sliding into place, tooltipped hover/active close button, wheel cycling, middle-click close, overflow popup, and scrollable hidden-tab list; the OS window title follows the configured prompt profile name (`Souris` by default) and updates live from Settings → Prompt; recursive horizontal/vertical resizable splits with per-pane close and tooltip, high-DPI pixel snapping, live zoom (`50%`–`300%`), coalesced PTY resize, and a Warp-style Settings tab. Rounded Warp overlays (command palette, block find, history search, workflows, Git branch switcher) expose tooltipped prev/next/close controls.
- **Bilingual UI & documentation**: Native Fluent (`i18n`) English and Spanish catalogs with system-locale detection, config override, English fallback, and live hot-switching.
- **Security & performance**: `#![forbid(unsafe_code)]` across all 9 workspace crates, dedicated PTY threads with `flume` (no `tokio` on Linux/Windows), OSC 52 read denied by default, sanitized bracketed paste and metadata, `0600`/`0700` file permissions, and verified `criterion` benchmarks.

## Quick Start & Configuration

```bash
# Build & verify everything
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check

# Build release binary and run
cargo build --release --workspace
./target/release/souris-terminal

# CLI diagnostics & default config generation
./target/release/souris-terminal --version
./target/release/souris-terminal --check-config
./target/release/souris-terminal --dump-default-config > ~/.config/souris-terminal/config.toml
```

### Default Keybindings

| Shortcut | Action | Active in Raw TUI Mode |
| --- | --- | --- |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copy / Paste (sanitized) | Yes |
| `Ctrl+Shift+T` / `Ctrl+Shift+W` | New tab / Close pane or tab | Yes |
| Drag split divider / double-click divider | Resize split panes / reset 50/50 | — |
| `Ctrl+Shift+D` / `Ctrl+Shift+E` | Split right / Split down | Yes |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom in / Zoom out / Reset zoom | Yes |
| `Ctrl+,` / `Ctrl+Shift+L` | Toggle Settings / Cycle language (`en`/`es`) | Yes |
| `Ctrl+Space` | Trigger completion popup | No (PromptReady only) |
| `Tab` / `Right` / `Esc` | Accept / Dismiss completion | No (PromptReady only) |
| `Up` / `Down` | Navigate popup (if open) or recency history (if empty) | No (PromptReady only) |

See [Development Guide](docs/en/development.md) for Linux and Windows prerequisites (including MSVC Build Tools, Windows SDK, and `fxc.exe` for Windows release builds).

## Documentation

| Guide | English | Español |
| --- | --- | --- |
| Architecture | [architecture.md](docs/en/architecture.md) | [architecture.md](docs/es/architecture.md) |
| Development (Linux & Windows) | [development.md](docs/en/development.md) | [development.md](docs/es/development.md) |
| Terminal & TUI Compatibility | [terminal-and-tui.md](docs/en/terminal-and-tui.md) | [terminal-and-tui.md](docs/es/terminal-and-tui.md) |
| Shell Integration | [shell-integration.md](docs/en/shell-integration.md) | [shell-integration.md](docs/es/shell-integration.md) |
| Line Editor & Command Blocks | [line-editor-and-blocks.md](docs/en/line-editor-and-blocks.md) | [line-editor-and-blocks.md](docs/es/line-editor-and-blocks.md) |
| Command History | [command-history.md](docs/en/command-history.md) | [command-history.md](docs/es/command-history.md) |
| Completion Specs (JSON v1) | [completion-specs.md](docs/en/completion-specs.md) | [completion-specs.md](docs/es/completion-specs.md) |
| Responsive Design | [responsive-design.md](docs/en/responsive-design.md) | [responsive-design.md](docs/es/responsive-design.md) |
| Internationalization (i18n) | [i18n.md](docs/en/i18n.md) | [i18n.md](docs/es/i18n.md) |
| Optimization & Benchmarks | [optimization.md](docs/en/optimization.md) | [optimization.md](docs/es/optimization.md) |
| Security Policy | [security.md](docs/en/security.md) | [security.md](docs/es/security.md) |
| Testing & TUI Matrix | [testing.md](docs/en/testing.md) | [testing.md](docs/es/testing.md) |
| Implementation Plan | [plan.md](docs/en/plan.md) | [plan.md](docs/es/plan.md) |

## License

Licensed under the [GNU General Public License v3.0](LICENSE).
