//! SQLite connection, migrations, and Unix `0600`/`0700` file permissions (Phase 5).

/// Initial SQL schema bundled into the crate.
pub const INIT_MIGRATION_SQL: &str = include_str!("../migrations/0001_init.sql");
