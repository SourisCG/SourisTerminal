# Command History

> [Versión en español](../es/command-history.md)

`crates/command-history` stores executed commands (recorded upon `OSC 133;C`, never on canceled prompts) in a bundled SQLite database under `data_local_dir` with `0600` file / `0700` directory permissions on Linux.

- **Prefix completion ranking**: Literal prefix match up to the cursor ordered by `usage_count DESC`, tie-broken by `last_used_at DESC` (no fuzzy matching for history in v1).
- **Up/Down recency navigation**: Separate recency query ordered by `last_used_at DESC` (deduplicated) used when the prompt buffer is empty; falls back to in-memory session history when persistent history is disabled.
- **Privacy & safety**: Parameterized SQL only, opt-out toggle in `config.toml`, retention limit, zero logging of commands, never auto-executed.

*Full schema, async writer design, and benchmark numbers are completed in Phases 5 and 6.*
