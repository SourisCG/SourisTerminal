# Line Editor & Command Blocks

> [Versión en español](../es/line-editor-and-blocks.md)

## Prompt State Machine & Command Blocks

`PromptStateMachine` (`crates/terminal-core/src/prompt/state_machine.rs`) transitions cleanly across:

```
Raw/NoPrompt ↔ PromptRendering (133;A) → PromptReady (133;B) → Submitting → Running (133;C..D) → Raw/PromptReady
```

- **Strict activation guard**: `editor_active()` is `true` **only** when state is `PromptReady`, integration markers were observed, and the alternate screen buffer is inactive.
- **Prompt capture & A→C hiding**: Styled cells rendered between `133;A` and `133;B` are captured for display in the custom composer/block header while the underlying A→C rows are masked (`hidden_by_prompt_overlay`) so the shell echo is not duplicated.
- **Blocks**: `CommandBlockList` records each command's sanitized text, CWD, captured prompt, start timestamp, elapsed duration, exit code (`Succeeded`, `Failed(code)`, `CompletedUnknown`), and output row span. Block headers render localized exit badges, durations, and one-click Copy Command controls.
- **Cancellation & EOF**: Pressing `Ctrl+C` at the prompt copies an active input/stream selection when present; otherwise it clears the local buffer, cancels pending submission, and sends `0x03` to the shell. Pressing `Ctrl+D` with an empty buffer forwards `0x04` (EOF).

## Pure-Rust Line Editor (`crates/line-editor`)

`LineEditor` has zero GPUI dependencies and supports:
- Unicode grapheme-cluster editing (`unicode-segmentation`), word boundaries, selection, mouse hit-testing in visual wrapped rows, double-click word selection, triple-click line selection, cut/copy/paste, and `Ctrl+A` select-all scoped strictly to the active prompt editor.
- Local bounded undo/redo (`Ctrl+Z` / `Ctrl+Shift+Z`).
- Emacs kill ring (`Ctrl+K`, `Ctrl+U`, `Ctrl+W`, `Ctrl+Y` yank, `Alt+Y` yank-pop).
- Terminal cell-width wrapping (`unicode-width`, CJK double-width, combining marks, ZWJ emoji) and IME preedit composition.
- Multiline editing (`Shift+Enter` inserts `\n`; `Enter` submits via per-shell strategy).

## Up/Down Command History Navigation

`LineEditor::handle_vertical_key` implements classic shell Up/Down recency navigation:
1. **Popup priority**: When the completion popup is open, **Up/Down** always navigate popup suggestions and never modify the prompt via history.
2. **Empty buffer or unmodified recalled entry**: Pressing **Up** loads older commands ordered by recency (`last_used_at` DESC, deduplicated). Pressing **Down** steps toward newer entries and restores the empty buffer after stepping past the most recent command.
3. **Manual typing or edited recall**: Once the user types manually or edits a recalled command, **Up/Down** stop navigating history — moving the cursor across logical lines and visual wrapped rows (`Shift+↑/↓` extends selection) or acting as a no-op when the buffer fits on one row.
4. **Persistence & fallback**: Uses persistent SQLite recency queries when history is enabled (Phase 5) and automatically falls back to in-memory `SessionHistory` with identical semantics when persistent history is disabled.


## Input Routing & Focus Guarantees

- The active terminal pane acquires keyboard focus after the first frame and on tab/pane changes, clicks, and closing Settings. `render` never mutates focus.
- The prompt editor forwards every unhandled key to GPUI's text/IME pipeline instead of dropping it, and `EntityInputHandler` implements selection-aware UTF-16 ranges and preedit commits.
- Application shortcuts come from the configurable `keymap` in `config.toml`. Raw TUI mode only honors bindings marked `active_in_raw_mode`; standard single-modifier TUI keys (`Ctrl+C`, `Ctrl+D`, `Ctrl+Z`, etc.) are never captured.
- Mouse, wheel, and selection events for the raw grid are routed only while not in prompt/block mode; selecting output/commands in the block stream or text in the prompt composer never leaks mouse events to the PTY. Input shortcuts (`Ctrl+A/C/X/V`, `Shift+arrows`, word deletion, visual Up/Down) are handled only inside `handle_editor_key_down`; raw/alternate-screen TUIs such as opencode keep receiving those keys unchanged. Right-clicking an active composer selection opens `Cut`/`Copy`/`Paste`/`Select all`; right-clicking a stream selection opens `Copy` (never in password mode or raw/alt-screen TUIs).


## Unified Warp-Style Surface

- The terminal grid is always the single source of truth for scrollback, output, selection, and TUI fidelity; the old dual card-feed/grid switch was removed.
- Command headers (cwd, command, duration, exit status) render inline above the native grid, while the prompt composer docks below the grid only in `PromptReady`.
- The completion popup uses the shared responsive placement solver (flip/clamp/scroll), and the composer shares terminal font metrics, zoom, and DPI scaling.
- Tabs close all owned panes and processes, overflow strips keep the active tab visible and cycle hidden tabs on click, and split panes enforce minimum sizes.
- Active prompt state drives the status bar (PromptReady, Running, Raw TUI, Native shell fallback, Exited), and deferred PTY resizes flush automatically after coalescing.


## Warp-Style Block Stream, Bottom Dock & Password Mode

- Normal shell sessions render a virtualized, scrollable **command block stream**: each block shows a context header (`cwd`, Git branch, duration, exit status, copy/collapse actions), the highlighted command line, and ANSI-styled output. While a command runs, the active block streams live output rows plus the relative cursor/cursor shape (`~16 ms`/60 fps cap, skipping partial DEC 2026 synchronized frames) and finalizes on `OSC 133;D`; large outputs are bounded with a localized truncation notice. Alternate-screen TUIs always use the raw native grid. Dragging with the mouse selects partial command/output text across multiple blocks (double-click word, triple-click line, `Shift+click` extend); `Ctrl+C`/`Ctrl+Shift+C` copies the active selection, including selection of the composer input.
- The bottom command dock is **full-width and flat** (top border only, no floating margins, rounded card, or shadow). It stays docked in normal shell mode: active editor in `PromptReady`, a disabled “Running…” state while commands execute, and the masked password field when a password prompt is detected.
- The context strip shows the shortened `cwd` and, when inside a Git repository, **only the branch name** (or short detached hash) read directly from `.git/HEAD`/worktree metadata without spawning `git`.
- **Password prompts** (`sudo`, `su`, `passwd`, `ssh`, `git`, `gpg`, English/Spanish/common prompts) outside alt-screen switch the dock into masked password mode: input is shown as `*`, supports editing/IME/paste/backspace/`Ctrl+U`/`Ctrl+W`, submits with `Enter`, cancels with `Ctrl+C`, is never written into the grid/history/blocks/logs, and cannot be copied to the clipboard.


## Custom Prompt Identity & Settings Tab

- SourisTerminal ignores the shell's visual prompt profile (`PS1`, oh-my-posh, starship, colors, captured prompt cells) for dock and block rendering; only `OSC 133/7/7337` metadata is used for structure. Raw fallback and alt-screen TUI grids still show unmodified PTY output.
- The prompt identity is owned by SourisTerminal and configurable in `config.toml` under `[prompt]` (`name`, `color` hex, `symbol`, `show_cwd`, `show_branch`) with defaults `name = "Souris"`, `color = "#89b4fa"`, `symbol = "❯"`, `show_cwd = true`, `show_branch = true`. Names/symbols are sanitized (control/bidi stripped, bounded) and invalid colors fall back to the theme accent.
- Command blocks render **only the command line** (custom symbol/color + highlighted command) and its output, with compact duration/status/copy/collapse actions; no shell prompt name or cwd/branch header is shown per block. The bottom dock shows the configured name, optional cwd/branch and configured input symbol. In `PromptReady`, the branch pill is clickable: it opens a searchable popup listing local and remote branches (current/local first, remote badges, keyboard navigation and filtering, mouse selection, internal scroll) and selecting one executes a safely quoted `git switch` command through the normal block submission path without clearing any composer draft. The branch refreshes when commands finish (`OSC 133;D`); remote-only branches create a local tracking branch with `git switch -c <local> --track <remote>/<branch>`.
- Terminal tabs resolve their title with priority **manual rename > OSC 0/2 title (opencode, etc.) > cwd folder basename > terminal/prompt name** (`Souris` by default at home/the platform default folder). Tabs use measured content-aware widths (84–220 px active / 180 px inactive, with short titles staying compact and the active tab claiming extra room when available) and full-height Chrome/Warp-style curved silhouettes with a small icon badge plus the accent dot at the left of the strip; long titles use a Chrome-style trailing fade with a full-title hover tooltip. Newly created tabs snap their title/cwd width until the shell reaches its first prompt (subtle fade-in only) so startup title updates never cascade animations; afterwards structural open/close/reorder/width transitions animate smoothly, cursor-following drag tracks the pointer while neighbors slide into their slots, hover/active circular `×`, wheel-over-strip cycling, middle-click close, double-click inline rename (`Enter` commits, `Escape` restores the previous title, empty clears back to automatic), and overflowed tabs open in a scrollable hover-style popup that promotes the selected tab to the front; the gear button / `Ctrl+,` opens a real **Settings tab** alongside terminals with Warp-style sidebar sections: Prompt (name/color/hex validation/swatches/symbol/toggles/preview/reset), Terminal (start directory), Window (columns/rows), Appearance (locale/theme/zoom), Keybindings (read-only list), and About. Changes apply live to every pane (including the OS window title, which follows the profile name) and are persisted to `config.toml` with restrictive permissions.

## Caret Blinking & Responsive Block Output

- Dock/editor/password carets blink (~530 ms) only while focused and reset visible on every keystroke; hidden frames keep constant width so text never shifts. In password mode the caret sits at the real masked cursor position (between the correct `*` characters) and stays above the text.
- Block output is rendered by a cell-accurate GPU element using scaled `CellMetrics`/`GlyphRunCache`. Each block computes its natural content width (trimming trailing default blanks, preserving styled backgrounds/wide chars) and scales uniformly to fit the current available width instead of wrapping mid-line; changing window size therefore never leaves persistent empty space from a previous larger width. Cache is keyed by `(block, version)` (rows + natural width); raw/TUI alt-screen keeps native cell resize.
- Long prompt commands wrap safely onto continuation lines; wrap columns are computed from the actual input-box pixel width (discounting dock/input padding and prompt prefix) instead of PTY columns, and token clipping uses lazy bounds so earlier-row tokens never underflow. The composer viewport caps at 8 visible wrapped rows with mouse-wheel scrolling, a subtle scrollbar, and automatic caret-follow when typing/navigating; clicking/selecting while scrolled accounts for the scroll offset.
