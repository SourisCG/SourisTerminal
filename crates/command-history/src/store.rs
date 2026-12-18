//! Thread-safe command history store with in-memory prefix/recency index
//! and dedicated background SQLite writer thread (`flume`, no `tokio`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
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
            max_entries: 10_000,
        }
    }
}

enum WriteOp {
    Record { command: String, timestamp_ms: i64 },
    Clear,
    SetMaxEntries(usize),
    Flush(Sender<()>),
    Shutdown,
}

struct WriterHandle {
    tx: Sender<WriteOp>,
    thread: Option<JoinHandle<()>>,
}

impl WriterHandle {
    fn shutdown(mut self) {
        let _ = self.tx.send(WriteOp::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Thread-safe command history store serving instant in-memory recency reads
/// for Up/Down navigation and asynchronous background SQLite writes.
pub struct HistoryStore {
    enabled: AtomicBool,
    db_path: Option<PathBuf>,
    max_entries: AtomicUsize,
    index: Arc<RwLock<PrefixIndex>>,
    writer: Mutex<Option<WriterHandle>>,
}

impl std::fmt::Debug for HistoryStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HistoryStore")
            .field("enabled", &self.is_enabled())
            .field("len", &self.len())
            .finish_non_exhaustive()
    }
}

impl HistoryStore {
    /// Opens a persistent [`HistoryStore`] (or creates a disabled store that can
    /// still be enabled later from Settings when `config.enabled == false`).
    pub fn open(config: HistoryConfig) -> Result<Self, HistoryDbError> {
        let max_entries = config.max_entries.max(1);
        let db_path = config.db_path.unwrap_or_else(|| {
            db::default_history_db_path()
                .unwrap_or_else(|| std::env::temp_dir().join("souris-terminal-history.sqlite"))
        });

        if !config.enabled {
            return Ok(Self {
                enabled: AtomicBool::new(false),
                db_path: Some(db_path),
                max_entries: AtomicUsize::new(max_entries),
                index: Arc::new(RwLock::new(PrefixIndex::new(max_entries))),
                writer: Mutex::new(None),
            });
        }

        let conn = db::open_database(&db_path)?;
        let initial_entries = db::load_all_entries(&conn)?;
        let index = Arc::new(RwLock::new(PrefixIndex::from_entries(
            initial_entries,
            max_entries,
        )));
        let writer = spawn_writer(conn, max_entries);

        Ok(Self {
            enabled: AtomicBool::new(true),
            db_path: Some(db_path),
            max_entries: AtomicUsize::new(max_entries),
            index,
            writer: Mutex::new(Some(writer)),
        })
    }

    /// Creates a disabled memory-only store (never writes to disk; Up/Down falls back to session history).
    pub fn disabled() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            db_path: None,
            max_entries: AtomicUsize::new(1),
            index: Arc::new(RwLock::new(PrefixIndex::new(1))),
            writer: Mutex::new(None),
        }
    }

    /// Returns `true` when command history recording is active.
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    /// Enables or disables recording live. Enabling after starting disabled
    /// lazily opens the SQLite database and loads any previously persisted history.
    pub fn set_enabled(&self, enabled: bool) -> Result<(), HistoryDbError> {
        if !enabled {
            self.enabled.store(false, Ordering::Release);
            return Ok(());
        }
        self.ensure_writer_open()?;
        self.enabled.store(true, Ordering::Release);
        Ok(())
    }

    fn ensure_writer_open(&self) -> Result<(), HistoryDbError> {
        if self
            .writer
            .lock()
            .expect("history writer lock poisoned")
            .is_some()
        {
            return Ok(());
        }
        let Some(db_path) = &self.db_path else {
            return Ok(());
        };
        let conn = db::open_database(db_path)?;
        let max_entries = self.max_entries.load(Ordering::Acquire).max(1);
        db::prune_history(&conn, max_entries)?;
        let initial_entries = db::load_all_entries(&conn)?;
        {
            let mut index = self
                .index
                .write()
                .expect("history prefix index lock poisoned");
            *index = PrefixIndex::from_entries(initial_entries, max_entries);
        }
        let writer = spawn_writer(conn, max_entries);
        *self.writer.lock().expect("history writer lock poisoned") = Some(writer);
        Ok(())
    }

    /// Records an executed command (`OSC 133;C`) using the current UTC millisecond timestamp.
    ///
    /// Empty or whitespace-only commands are ignored. Never logs command contents.
    pub fn record(&self, command: &str) {
        self.record_at(command, current_timestamp_ms());
    }

    /// Records an executed command with an explicit millisecond timestamp (useful for tests).
    pub fn record_at(&self, command: &str, timestamp_ms: i64) {
        if !self.is_enabled() {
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
        if let Some(writer) = self
            .writer
            .lock()
            .expect("history writer lock poisoned")
            .as_ref()
        {
            let _ = writer.tx.send(WriteOp::Record {
                command: cleaned.to_owned(),
                timestamp_ms,
            });
        }
    }

    /// Removes all entries from memory and schedules deletion of every persisted row.
    pub fn clear(&self) {
        if let Err(err) = self.ensure_writer_open() {
            tracing::warn!(error = %err, "failed to open history database for clearing");
        }
        {
            let mut idx = self
                .index
                .write()
                .expect("history prefix index lock poisoned");
            idx.clear();
        }
        if let Some(writer) = self
            .writer
            .lock()
            .expect("history writer lock poisoned")
            .as_ref()
        {
            let _ = writer.tx.send(WriteOp::Clear);
        }
    }

    /// Updates the maximum unique entries retained in memory and SQLite.
    pub fn set_max_entries(&self, max_entries: usize) {
        let max_entries = max_entries.max(1);
        self.max_entries.store(max_entries, Ordering::Release);
        {
            let mut idx = self
                .index
                .write()
                .expect("history prefix index lock poisoned");
            idx.set_max_entries(max_entries);
        }
        if let Some(writer) = self
            .writer
            .lock()
            .expect("history writer lock poisoned")
            .as_ref()
        {
            let _ = writer.tx.send(WriteOp::SetMaxEntries(max_entries));
        }
    }

    /// Queries commands matching exact literal `prefix`, ordered by `usage_count DESC`,
    /// tie-broken by `last_used_at DESC`.
    pub fn search_prefix(&self, prefix: &str, limit: usize) -> Vec<HistoryEntry> {
        if !self.is_enabled() {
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
        if !self.is_enabled() {
            return Vec::new();
        }
        self.index
            .read()
            .expect("history prefix index lock poisoned")
            .recent_commands(limit)
    }

    /// Looks up a single exact command record.
    pub fn get(&self, command: &str) -> Option<HistoryEntry> {
        if !self.is_enabled() {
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
        let writer = self.writer.lock().expect("history writer lock poisoned");
        if let Some(writer) = writer.as_ref() {
            let (ack_tx, ack_rx) = flume::bounded(1);
            if writer.tx.send(WriteOp::Flush(ack_tx)).is_ok() {
                let _ = ack_rx.recv();
            }
        }
    }
}

impl Drop for HistoryStore {
    fn drop(&mut self) {
        if let Ok(mut writer) = self.writer.lock()
            && let Some(writer) = writer.take()
        {
            writer.shutdown();
        }
    }
}

fn spawn_writer(conn: rusqlite::Connection, initial_max_entries: usize) -> WriterHandle {
    let (tx, rx): (Sender<WriteOp>, Receiver<WriteOp>) = flume::unbounded();
    let thread = thread::Builder::new()
        .name("souris-history-writer".to_owned())
        .spawn(move || {
            let mut max_entries = initial_max_entries.max(1);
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
                    WriteOp::Clear => {
                        if let Err(err) = db::clear_history(&conn) {
                            tracing::warn!(error = %err, "failed to clear command history");
                        }
                    }
                    WriteOp::SetMaxEntries(limit) => {
                        max_entries = limit.max(1);
                        if let Err(err) = db::prune_history(&conn, max_entries) {
                            tracing::warn!(error = %err, "failed to prune command history");
                        }
                    }
                    WriteOp::Flush(ack) => {
                        let _ = ack.send(());
                    }
                    WriteOp::Shutdown => break,
                }
            }
        })
        .expect("failed to spawn history writer thread");
    WriterHandle {
        tx,
        thread: Some(thread),
    }
}

fn current_timestamp_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
