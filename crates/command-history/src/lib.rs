//! Persistent SQLite-backed command history with frequency-ranked prefix lookup
//! and recency-ordered Up/Down queries (expanded in Phase 5).

#![forbid(unsafe_code)]

pub mod db;
pub mod entry;
pub mod prefix;
pub mod store;
