# Testing Strategy & Verification Matrix

> [Versión en español](../es/testing.md)

## Structural Rule: Zero Inline Tests

- **Zero `#[cfg(test)] mod tests` blocks inside `src/`** across all 9 workspace crates (verified automatically via `grep`).
- All tests live in `crates/<crate>/tests/` with fixtures in `crates/<crate>/tests/fixtures/`, exercising crates strictly through their public APIs.
- All benchmarks live in `crates/<crate>/benches/`.

## Automated Test Suites

| Crate | Test Files | Coverage |
| --- | --- | --- |
| `souris-i18n` | `catalog_keys`, `locale_fallback`, `message_ids` | 1-to-1 key & `$placeholder` parity (`en` / `es`), fallback resolution, hot switching. |
| `souris-terminal-core` | `osc_tap`, `prompt_state_machine`, `blocks`, `git`, `input_encoding`, `mouse_encoding`, `queries`, `resize_reflow`, `security_paste`, `security_osc52`, `security_sanitize`, `security_limits`, `pty_wakeup` | Full VT query replies, legacy + `modifyOtherKeys` + 5-flag Kitty keyboard, X10/1000/1002/1003/1005/1006 mouse, reflow, DEC 2026, OSC 52/8, paste breakout defense, bidi/control sanitization, image/OSC bounds. |
| `souris-line-editor` | `editing`, `undo_redo`, `unicode_width`, `wrapping`, `kill_ring`, `history_navigation` | Grapheme editing, IME preedit, undo/redo, kill ring, CJK/ZWJ cell wrapping, all Up/Down history & popup priority rules. |
| `souris-command-history` | `prefix_ranking`, `counting`, `persistence`, `recency`, `management`, `security_sql` | Recency ordering for ↑/↓, SQLite persistence & disabled/lazy-enable modes, live clear/max-retention pruning, parameterized SQL injection safety, Unix `0600`/`0700` permissions. |
| `souris-completion` | `context_parse`, `paths`, `executables`, `branches`, `spec_schema`, `spec_registry`, `ranking`, `security_specs`, `shell_filtering` | Tokenizer, branch/spec/path/exe ranking (no history), paths + WSL UNC, Unix `+x` & Windows `PATHEXT`, JSON v1 schema & merge, size/depth/entry/bidi security bounds. |
| `souris-shell-integration` | `shell_detection`, `install_linux`, `install_windows`, `security_permissions`, `shells/{bash,zsh,powershell,cmd}` | Non-invasive wrappers, RAII cleanup, Unix `0700`/`0600` permissions, live PTY shell integration (`bash` live on Linux; `zsh`, `pwsh`/`PS5.1`, `cmd` gated by target OS & presence; WSL `#[ignore]` manual). |
| `souris-ui` | `grid_layout`, `layout_metrics`, `popup_placement`, `responsive`, `tab_strip`, `git_branch`, `history_config`, `ui_i18n`, `input_routing` | Viewport ↔ cell math, high-DPI snapping, popup flip/clamp/scroll, adaptive tab bar & split tree minimums, resize coalescing, persistent Up/Down & completion UI integration, live locale switching. |
| `souris-terminal` (`app`) | `config`, `keybindings` | TOML load/save/clamp, `0600` permissions, raw-mode TUI keybinding conflict checks. |
| `souris-tui-probe` | `probe_smoke`, `roundtrip_pty` | Automated `ratatui`/`crossterm` PTY round-trip (alt-screen, keys, SGR mouse, bracketed paste, focus, resize, clean exit) + live `/usr/bin/less` & `/usr/bin/vim` TUI smoke tests on Linux. |

## TUI Compatibility Verification Matrix

| Application | Linux (PTY / Automated) | Windows / WSL | Verified Behaviors |
| --- | --- | --- | --- |
| `souris-tui-probe` (`ratatui`/`crossterm`) | Automated (`roundtrip_pty.rs`) | Automated (`windows-latest` CI) | Alt-screen, arrows/keys, SGR mouse click, bracketed paste, focus events, live resize, exit 0. |
| `less` | Automated (`roundtrip_pty.rs`) | Manual / WSL | Alt-screen enter/leave, paging, clean exit (`q`). |
| `vim` / `neovim` | Automated `vim` (`roundtrip_pty.rs`) | Manual / Windows & WSL | Alt-screen, insert/normal modes, Escape, `:q!`, Kitty keyboard & OSC 52 write. |
| `htop` / `tmux` / `fzf` / `lazygit` / `ssh` | Manual verification checklist | Manual / WSL | Mouse SGR/1002/1003, raw `Ctrl+C/B/W/R` passthrough, truecolor, box-drawing & wide glyphs, resize reflow. |
| `vttest` / `esctest2` | Optional headless run | Optional | VT query responses (DA1/DA2/DSR/CPR/DECRQM/XTWINOPS/OSC 4/10/11/12). |


## Modified Shell Profiles & Shell-Aware Completion

- `shell-integration/tests/shells/{bash,zsh}.rs` run live PTY fixtures with customized `.bashrc` (`PROMPT_COMMAND` arrays/functions/aliases) and `.zshenv` changing `ZDOTDIR`.
- `completion/tests/shell_filtering.rs` validates the bundled 240+ command corpus and verifies PowerShell cmdlets never appear in bash/zsh, cmd builtins never appear in PowerShell, and WSL bash hides Windows-only commands.
- `completion/tests/path_filtering.rs` verifies unknown commands never fall back to directory listings while explicit paths and file/directory specs still complete; `ui/tests/completion_popup.rs` verifies hover metadata, popup scroll clamping, and responsive detail/overflow geometry; `ui/tests/input_routing.rs` verifies configurable keymap normalization and raw-mode TUI key isolation (including no global `Ctrl+A/V` claims); `line-editor/tests/text_selection.rs` covers visual hit-testing, wrapped Up/Down navigation, shift selection, word/line selection and cut; `ui/tests/stream_selection.rs` covers partial and multi-block stream extraction across commands/outputs; `ui/tests/context_menu.rs` validates per-surface context menu entries; `ui/tests/editor_scrolling.rs` covers the 8-row composer cap, auto-follow, wheel/clamp math, hit-testing with scroll offset, and scrollbar geometry.
- `command-history/tests/management.rs` covers live clear/max/toggle and lazy DB open; `terminal-core/tests/password_prompt.rs` covers password prompt detection, `.git/HEAD` branch parsing, and a live PTY password round-trip; `blocks.rs` and `shell-integration/tests/shells/bash.rs` verify live streaming output chunks before command completion; `terminal-core/tests/git.rs` covers repository/worktree resolution, loose + packed local/remote refs, detached HEAD/invalid ref filtering, and safe local/remote switch-command quoting per shell. `completion/tests/branches.rs` covers Git branch argument-position parsing, fuzzy local/remote completion, ranking, path suppression and async worker caching; `ui/tests/git_branch.rs` covers branch popup filtering/order/navigation/scroll/stale-result handling, placement clamping and shell-aware switch commands.
- `ui/tests/prompt_config.rs` and `app/tests/config.rs` cover prompt profile defaults, hex validation, sanitization, theme fallback, and TOML persistence.
- `terminal-core/tests/reflow.rs` verifies the reusable cell reflow helper (long lines, styles, wide chars, combining marks, blank lines); `ui/tests/scaling.rs` verifies block output scaling; `ui/tests/editor_wrapping.rs` covers long wrapped prompt commands without token-clipping underflow plus composer wrap columns against the real input-box width; `ui/tests/prompt_config.rs` verifies masked password cursor splitting.
- `ui/tests/responsive.rs` verifies the resize settle quiet period and coalescing plus compact content-aware tab width allocation, active/inactive long-title fitting, drag swap targets, wheel stepping and dynamic title budgets; `ui/tests/tab_strip.rs` covers Chrome tab geometry/easing, animated position/width interpolation and interruption continuity, new/removed tab transitions, drag slot insertion, settling-tab snap behavior, measured title width clamps and truncation detection; `ui/tests/prompt_config.rs` and `app/tests/config.rs` also verify the OS window title follows the sanitized prompt profile name; `terminal-core/tests/{blocks,live_cursor}.rs` cover live block cursor state and absolute hidden/visible cursor snapshots; composer wrap/scaling tests cover final layout; `ui/tests/pane_management.rs` covers nested split ratio updates/clamping/reset, pointer-to-ratio mapping, closing active/non-active/nested panes while preserving focus and refusing to close the last pane, plus overflow-tab promotion; `ui/tests/terminal_config.rs` and `app/tests/config.rs` cover start-directory resolution/fallbacks and `[terminal]` TOML persistence; `ui/tests/tab_title.rs` covers manual/OSC/folder/home title priority, sanitization, and tab rename/reorder keeping active panes.
- `ui/tests/window_config.rs` and `app/tests/config.rs` cover the 116×24 default window grid and sizing across DPI scales and Windows border mode, range validation/clamping, content-size math with chrome, display/minimum clamps, TOML roundtrip, and Windows config path selection.
