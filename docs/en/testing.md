# Testing Strategy

> [Versión en español](../es/testing.md)

## Structural Rule: Zero Inline Tests

SourisTerminal enforces a strict separation between production code and tests:
- **Zero `#[cfg(test)] mod tests` blocks inside `src/`** across the entire workspace.
- Every crate keeps its test suite in `crates/<crate>/tests/` and test data in `crates/<crate>/tests/fixtures/`, exercising crates solely through their public APIs.
- Benchmarks live under `crates/<crate>/benches/`.

## Test Layers

1. **i18n Parity (`crates/i18n/tests/`)**: Exact key and Fluent `$placeholder` parity across all locales, fallback resolution, hot switching, and 1-to-1 coverage of `MessageId::ALL`.
2. **Terminal Core & Security (`crates/terminal-core/tests/`)**: OSC tap, prompt state machine, blocks, input/mouse encoding, VT query replies, resize/reflow, and dedicated `security_*.rs` suites (paste, OSC 52, sanitization, image/payload limits).
3. **Line Editor (`crates/line-editor/tests/`)**: Editing, undo/redo, Unicode display width, wrapping, kill ring, and Up/Down history navigation rules.
4. **History & Completion (`crates/command-history/tests/`, `crates/completion/tests/`)**: Prefix frequency ranking, usage counting, SQLite persistence, recency ordering, parameterized SQL & file permissions, context tokenization, path/PATH sources, JSON v1 schema & security limits.
5. **Shell Integration (`crates/shell-integration/tests/`)**: Platform installer tests, restrictive Unix permission checks, shell detection, and live PTY tests under `tests/shells/` (`cfg(target_os)`-gated; WSL tests marked `#[ignore]` for manual runs).
6. **Headless UI & Responsive Layout (`crates/ui/tests/`)**: Grid layout, popup flip/clamp placement, font/DPI metrics, adaptive breakpoints, and UI i18n checks.
7. **TUI Compatibility (`crates/tui-probe/`)**: Automated round-trip PTY testing against the `ratatui`/`crossterm` fixture plus documented real-TUI verification matrix (`vim`/`neovim`, `less`, `htop`, `tmux`, `fzf`, `lazygit`).
