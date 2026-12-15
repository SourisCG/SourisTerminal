//! Thread-safe command history store with in-memory prefix/recency index
//! and dedicated background SQLite writer thread (`flume`, no `tokio`).

use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{SystemTime, UNIX_EPOCH};

use flume::{Receiver, Sender};

use crate::db::{self, HistoryDbError};
use crate::entry::HistoryEntry;
use crate::prefix::PrefixIndex;

/// Configuration for opening a [`HistoryStore`].
#[derive(Debug, Clone)]
pub struct HistoryConfig {
    /// When `false`, persistence is completely disabled (no DB file created/read).
    pub enabled: bool,
    /// Optional explicit SQLite file path; defaults to `data_local_dir`.
    pub db_path: Option<PathBuf>,
    /// Maximum unique commands retained in SQLite and memory.
    pub max_entries: usize,
}

impl Default for HistoryConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            db_path: None,
            max_entries: 100_000,
        }
    }
}

enum WriteOp {
    Record { command: String, timestamp_ms: i64 },
    Flush(Sender<()>),
    Shutdown,
}

/// Thread-safe command history store serving instant in-memory reads and
/// asynchronous background SQLite writes.
pub struct HistoryStore {
    enabled: bool,
    index: Arc<RwLock<PrefixIndex>>,
    write_tx: Option<Sender<WriteOp>>,
    writer_thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for HistoryStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HistoryStore")
            .field("enabled", &self.enabled)
            .field("len", &self.len())
            .finish_non_exhaustive()
    }
}

impl HistoryStore {
    /// Opens a persistent [`HistoryStore`] (or creates a no-op disabled store when
    /// `config.enabled == false`).
    pub fn open(config: HistoryConfig) -> Result<Self, HistoryDbError> {
        let max_entries = config.max_entries.max(1);
        if !config.enabled {
            return Ok(Self {
                enabled: false,
                index: Arc::new(RwLock::new(PrefixIndex::new(max_entries))),
                write_tx: None,
                writer_thread: None,
            });
        }

        let db_path = config
            .db_path
            .or_else(db::default_history_db_path)
            .unwrap_or_else(|| std::env::temp_dir().join("souris-terminal-history.sqlite"));

        let conn = db::open_database(&db_path)?;
        let initial_entries = db::load_all_entries(&conn)?;
        let index = Arc::new(RwLock::new(PrefixIndex::from_entries(
            initial_entries,
            max_entries,
        )));

        let (tx, rx) = flume::unbounded::<WriteOp>();
        let writer_thread = spawn_writer(conn, rx, max_entries);

        Ok(Self {
            enabled: true,
            index,
            write_tx: Some(tx),
            writer_thread: Some(writer_thread),
        })
    }

    /// Creates a disabled history store (never writes to disk; Up/Down falls back to session history).
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            index: Arc::new(RwLock::new(PrefixIndex::new(1))),
            write_tx: None,
            writer_thread: None,
        }
    }

    /// Returns `true` when persistent command history is active.
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Records an executed command (`OSC 133;C`) using the current UTC millisecond timestamp.
    ///
    /// Empty or whitespace-only commands are ignored. Never logs command contents.
    pub fn record(&self, command: &str) {
        self.record_at(command, current_timestamp_ms());
    }

    /// Records an executed command with an explicit millisecond timestamp (useful for tests).
    pub fn record_at(&self, command: &str, timestamp_ms: i64) {
        if !self.enabled {
            return;
        }
        let cleaned = command.trim_end_matches(['\r', '\n']);
        if cleaned.trim().is_empty() {
            return;
        }
        {
            let mut idx = self
                .index
                .write()
                .expect("history prefix index lock poisoned");
            idx.record(cleaned, timestamp_ms);
        }
        if let Some(tx) = &self.write_tx {
            let _ = tx.send(WriteOp::Record {
                command: cleaned.to_owned(),
                timestamp_ms,
            });
        }
    }

    /// Queries commands matching exact literal `prefix`, ordered by `usage_count DESC`,
    /// tie-broken by `last_used_at DESC`.
    pub fn search_prefix(&self, prefix: &str, limit: usize) -> Vec<HistoryEntry> {
        if !self.enabled {
            return Vec::new();
        }
        self.index
            .read()
            .expect("history prefix index lock poisoned")
            .search_prefix(prefix, limit)
    }

    /// Returns unique executed commands ordered by recency (`last_used_at DESC`)
    /// for Up/Down prompt navigation.
    pub fn recent_commands(&self, limit: usize) -> Vec<String> {
        if !self.enabled {
            return Vec::new();
        }
        self.index
            .read()
            .expect("history prefix index lock poisoned")
            .recent_commands(limit)
    }

    /// Looks up a single exact command record.
    pub fn get(&self, command: &str) -> Option<HistoryEntry> {
        if !self.enabled {
            return None;
        }
        self.index
            .read()
            .expect("history prefix index lock poisoned")
            .get(command)
            .cloned()
    }

    /// Returns the number of unique commands currently indexed.
    pub fn len(&self) -> usize {
        self.index
            .read()
            .expect("history prefix index lock poisoned")
            .len()
    }

    /// Returns `true` if the store holds no entries.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Waits until all queued asynchronous SQLite writes have been committed.
    pub fn flush(&self) {
        if let Some(tx) = &self.write_tx {
            let (ack_tx, ack_rx) = flume::bounded(1);
            if tx.send(WriteOp::Flush(ack_tx)).is_ok() {
                let _ = ack_rx.recv();
            }
        }
    }
}

impl Drop for HistoryStore {
    fn drop(&mut self) {
        if let Some(tx) = self.write_tx.take() {
            let _ = tx.send(WriteOp::Shutdown);
        }
        if let Some(handle) = self.writer_thread.take() {
            let _ = handle.join();
        }
    }
}

fn spawn_writer(
    conn: rusqlite::Connection,
    rx: Receiver<WriteOp>,
    max_entries: usize,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("souris-history-writer".to_owned())
        .spawn(move || {
            while let Ok(op) = rx.recv() {
                match op {
                    WriteOp::Record {
                        command,
                        timestamp_ms,
                    } => {
                        if let Err(err) = db::upsert_command(&conn, &command, timestamp_ms, max_entries)
                        {
                            // Never log command text (may contain inline secrets).
                            tracing::warn!(error = %err, "failed to persist command history record");
                        }
                    }
                    WriteOp::Flush(ack) => {
                        let _ = ack.send(());
                    }
                    WriteOp::Shutdown => break,
                }
            }
        })
        .expect("failed to spawn history writer thread")
}

fn current_timestamp_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
