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
- **Cancellation & EOF**: Pressing `Ctrl+C` at the prompt clears the local buffer, cancels pending submission, and sends `0x03` to the shell. Pressing `Ctrl+D` with an empty buffer forwards `0x04` (EOF).

## Pure-Rust Line Editor (`crates/line-editor`)

`LineEditor` has zero GPUI dependencies and supports:
- Unicode grapheme-cluster editing (`unicode-segmentation`), word boundaries, and selection.
- Local bounded undo/redo (`Ctrl+Z` / `Ctrl+Shift+Z`).
- Emacs kill ring (`Ctrl+K`, `Ctrl+U`, `Ctrl+W`, `Ctrl+Y` yank, `Alt+Y` yank-pop).
- Terminal cell-width wrapping (`unicode-width`, CJK double-width, combining marks, ZWJ emoji) and IME preedit composition.
- Multiline editing (`Shift+Enter` inserts `\n`; `Enter` submits via per-shell strategy).

## Up/Down Command History Navigation

`LineEditor::handle_vertical_key` implements classic shell Up/Down recency navigation:
1. **Popup priority**: When the completion popup is open, **Up/Down** always navigate popup suggestions and never modify the prompt via history.
2. **Empty buffer or unmodified recalled entry**: Pressing **Up** loads older commands ordered by recency (`last_used_at` DESC, deduplicated). Pressing **Down** steps toward newer entries and restores the empty buffer after stepping past the most recent command.
3. **Manual typing or edited recall**: Once the user types manually or edits a recalled command, **Up/Down** stop navigating history — moving the cursor across lines in multiline input or acting as a no-op in single-line input.
4. **Persistence & fallback**: Uses persistent SQLite recency queries when history is enabled (Phase 5) and automatically falls back to in-memory `SessionHistory` with identical semantics when persistent history is disabled.


## Input Routing & Focus Guarantees

- The active terminal pane acquires keyboard focus after the first frame and on tab/pane changes, clicks, and closing Settings. `render` never mutates focus.
- The prompt editor forwards every unhandled key to GPUI's text/IME pipeline instead of dropping it, and `EntityInputHandler` implements selection-aware UTF-16 ranges and preedit commits.
- Application shortcuts come from the configurable `keymap` in `config.toml`. Raw TUI mode only honors bindings marked `active_in_raw_mode`; standard single-modifier TUI keys (`Ctrl+C`, `Ctrl+D`, `Ctrl+Z`, etc.) are never captured.
- Mouse, wheel, and selection events are routed only to the raw terminal grid; prompt/block surfaces never leak mouse events to the PTY.


## Unified Warp-Style Surface

- The terminal grid is always the single source of truth for scrollback, output, selection, and TUI fidelity; the old dual card-feed/grid switch was removed.
- Command headers (cwd, command, duration, exit status) render inline above the native grid, while the prompt composer docks below the grid only in `PromptReady`.
- The completion popup uses the shared responsive placement solver (flip/clamp/scroll), and the composer shares terminal font metrics, zoom, and DPI scaling.
- Tabs close all owned panes and processes, overflow strips keep the active tab visible and cycle hidden tabs on click, and split panes enforce minimum sizes.
- Active prompt state drives the status bar (PromptReady, Running, Raw TUI, Native shell fallback, Exited), and deferred PTY resizes flush automatically after coalescing.
