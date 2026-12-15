//! Persistent SQLite-backed command history with frequency-ranked literal prefix
//! lookup and recency-ordered Up/Down navigation queries.

#![forbid(unsafe_code)]

pub mod db;
pub mod entry;
pub mod prefix;
pub mod store;

pub use db::{HistoryDbError, INIT_MIGRATION_SQL, default_history_db_path};
pub use entry::HistoryEntry;
pub use prefix::PrefixIndex;
pub use store::{HistoryConfig, HistoryStore};
