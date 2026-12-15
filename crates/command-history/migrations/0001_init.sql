-- Initial SQLite schema for SourisTerminal command history.
CREATE TABLE IF NOT EXISTS command_history (
    command TEXT PRIMARY KEY NOT NULL,
    usage_count INTEGER NOT NULL DEFAULT 1,
    first_used_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_command_history_usage
    ON command_history (usage_count DESC, last_used_at DESC);

CREATE INDEX IF NOT EXISTS idx_command_history_recent
    ON command_history (last_used_at DESC);
