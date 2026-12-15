# Command History

> [Versión en español](../es/command-history.md)

`crates/command-history` provides persistent SQLite-backed command history designed for sub-millisecond completion lookups and classic shell Up/Down recency navigation — with zero disk I/O on the UI thread.

## Storage, Schema & Privacy

- **Engine**: Bundled SQLite (`rusqlite` with `bundled` + `cache`, WAL mode), schema migration at `crates/command-history/migrations/0001_init.sql`.
- **Location**:
  - Linux: `$XDG_DATA_HOME/souris-terminal/history.sqlite` (default `~/.local/share/souris-terminal/history.sqlite`)
  - Windows: `%LOCALAPPDATA%\SourisTerminal\data\history.sqlite`
- **Columns**: `command` (PRIMARY KEY), `usage_count`, `first_used_at`, `last_used_at` (UTC epoch ms).
- **Recording trigger**: Recorded strictly upon `OSC 133;C` execution — canceled prompts (`Ctrl+C`) and blank lines are never recorded. Existing external shell history files are not imported in v1.
- **Background writer**: Writes enqueue onto a `flume` channel drained by a dedicated `souris-history-writer` OS thread.
- **Security**: Parameterized SQL queries only, Unix `0700` directory / `0600` DB file permissions, configurable opt-out (`history_enabled = false`), bounded retention (`history_max_entries`), never logged, never sent over the network, and never auto-executed. *Caution*: just like `~/.bash_history`, commands typed with inline credentials may be stored unless history is disabled.

## Two Independent Query Modes

1. **Autocompletion — Literal Prefix Frequency Ranking (`search_prefix`)**:
   - Uses the entire prompt text up to the cursor as an exact literal prefix (`BTreeMap` range scan, **no fuzzy matching** for history in v1).
   - Ordered by `usage_count DESC`, tie-broken by `last_used_at DESC`.
   - Example: typing `p` suggests your most-executed `p*` command first; typing `git c` filters strictly to `git c*` commands ranked by frequency.
   - Ghost text displays the suffix of the top candidate; the popup shows each entry's execution count (`12×`).
2. **Classic Up/Down Navigation — Recency Order (`recent_commands`)**:
   - Independent from frequency ranking: ordered strictly by `last_used_at DESC` (deduplicated).
   - Active ONLY when the prompt buffer is empty (or stepping through an unmodified recalled entry) and the completion popup is closed.
   - Pressing **Up** recalls older commands; pressing **Down** returns forward and restores the empty buffer past the newest command.
   - Typing manually or editing a recalled command immediately disables history stepping (in multiline buffers, Up/Down move cursor vertically across lines).
   - When `history_enabled = false`, Up/Down seamlessly falls back to in-memory `SessionHistory` with identical behavior.
