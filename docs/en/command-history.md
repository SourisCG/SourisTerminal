# Command History

> [Versión en español](../es/command-history.md)

`crates/command-history` provides persistent SQLite-backed command history for classic shell Up/Down recency navigation and explicit `Ctrl+R` search, with zero disk I/O on the UI thread. History is intentionally excluded from autocomplete by default (one-off typos never outrank structured suggestions); an opt-in `history_autosuggest` setting adds it only as lowest-priority inline ghost text.

## Storage, Schema & Privacy

- **Engine**: Bundled SQLite (`rusqlite` with `bundled` + `cache`, WAL mode), schema migration at `crates/command-history/migrations/0001_init.sql`.
- **Location**:
  - Linux: `$XDG_DATA_HOME/souris-terminal/history.sqlite` (default `~/.local/share/souris-terminal/history.sqlite`)
  - Windows: `%LOCALAPPDATA%\SourisTerminal\data\history.sqlite`
- **Columns**: `command` (PRIMARY KEY), `usage_count`, `first_used_at`, `last_used_at` (UTC epoch ms).
- **Recording trigger**: Full-integration shells record strictly upon `OSC 133;C` execution — canceled prompts (`Ctrl+C`) and blank lines are never recorded. `cmd.exe` has no native pre-exec hook, so the custom prompt editor records submitted commands directly when it confirms execution (still skipping blank lines and canceled prompts). Existing external shell history files are not imported in v1.
- **Defaults & Settings**: Default retention is **10,000** unique commands. Settings → **History** exposes live enable/disable, maximum entries (100–1,000,000, applying pruning immediately), **Suggest history while typing** (`history_autosuggest = false` by default), and **Clear history** (removes memory + SQLite rows and clears the local session metadata journal); values persist to `config.toml` (`history_enabled`, `history_max_entries`, `history_autosuggest`). Enabling a store that started disabled lazily opens the SQLite database and loads prior entries.
- **Background writer**: Writes enqueue onto a `flume` channel drained by a dedicated `souris-history-writer` OS thread.
- **Security**: Parameterized SQL queries only, Unix `0700` directory / `0600` DB file permissions, configurable opt-out (`history_enabled = false`), bounded retention (`history_max_entries`), never logged, never sent over the network, and never auto-executed. *Caution*: just like `~/.bash_history`, commands typed with inline credentials may be stored unless history is disabled.

## Up/Down Navigation — Recency Order (`recent_commands`)

1. Ordered strictly by `last_used_at DESC` (deduplicated); frequency counters remain in the schema for compatibility but do not drive navigation or completion.
   - Active ONLY when the prompt buffer is empty (or stepping through an unmodified recalled entry) and the completion popup is closed.
   - Pressing **Up** recalls older commands; pressing **Down** returns forward and restores the empty buffer past the newest command.
   - Typing manually or editing a recalled command immediately disables history stepping (in multiline buffers, Up/Down move cursor vertically across lines).
   - When history is disabled, Up/Down seamlessly falls back to in-memory `SessionHistory` with identical behavior.

## History Search (`Ctrl+R`) & Opt-in Autosuggest

- **`Ctrl+R` overlay**: opens a floating search panel over recency-ordered history (persistent store when enabled plus in-session fallback), filters incrementally with case-insensitive multi-term substring matching preserving recency, supports `↑/↓` or repeated `Ctrl+R` navigation, click selection, `Enter` inserts the command into the prompt, and `Esc`/`Ctrl+C` closes. It never executes automatically and remains available whether or not inline autosuggest is enabled.
- **Inline autosuggestions (opt-in)**: when `history_autosuggest = true`, typing at the end of a non-empty single-line prompt shows the newest matching command suffix as ghost text only when no structured completion ghost exists; `Tab` or `→` accepts it. Default is off, so history stays out of autocomplete unless explicitly enabled. The setting can be toggled live in Settings → History.
