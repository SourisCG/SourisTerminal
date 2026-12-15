# Line Editor & Command Blocks

> [Versión en español](../es/line-editor-and-blocks.md)

## Prompt State Machine & Blocks

- Styled prompt cells captured between `OSC 133;A` and `OSC 133;B` are re-rendered in the custom block header; the underlying A→C grid rows are masked so there is no duplicate prompt echo.
- Each command execution creates a `CommandBlock` recording the captured prompt, sanitized command line, working directory, start time, duration, exit code, and output row span.

## Pure-Rust Line Editor & Up/Down History Navigation

`crates/line-editor` implements Unicode grapheme-aware editing, cursor/selection, local undo/redo, Emacs kill ring, cell-width wrapping, IME composition, and classic Up/Down history navigation:
- **When buffer is empty** (or navigating an unmodified recalled history entry) and the completion popup is closed, **Up** recalls older commands in recency order (`last_used_at` DESC, deduplicated) and **Down** steps forward back to the empty buffer.
- **When text is typed manually or a recalled entry is edited**, Up/Down stop browsing history (moving vertically across lines in multiline input or doing nothing in single-line input).
- **When the completion popup is open**, Up/Down navigate completion suggestions with higher priority than history.

*Full editing commands and UI integration are expanded in Phases 3 and 5.*
