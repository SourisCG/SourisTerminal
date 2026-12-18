//! Persistent lightweight session metadata (commands, cwd, branch, duration,
//! exit status, timestamps) for the Warp-style "Previous session" card.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use souris_terminal_core::blocks::CommandBlock;

/// Maximum records kept per session.
pub const MAX_SESSION_RECORDS: usize = 200;
/// Maximum historical sessions kept in the journal file.
pub const MAX_STORED_SESSIONS: usize = 5;

/// Lightweight persisted metadata for one executed command block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRecord {
    pub command: String,
    pub cwd: Option<String>,
    pub branch: Option<String>,
    pub duration_ms: Option<u64>,
    pub exit_code: Option<i32>,
    pub started_at_ms: i64,
}

impl SessionRecord {
    /// Captures metadata from a finished command block.
    pub fn from_block(block: &CommandBlock) -> Self {
        Self {
            command: block.command.clone(),
            cwd: block.cwd.clone(),
            branch: block.git_branch.clone(),
            duration_ms: block
                .duration
                .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64),
            exit_code: block.exit_code,
            started_at_ms: block.started_at_ms,
        }
    }
}

/// One persisted terminal session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSession {
    #[serde(default)]
    pub started_at_ms: i64,
    #[serde(default)]
    pub records: Vec<SessionRecord>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoredSessionsFile {
    #[serde(default)]
    sessions: Vec<StoredSession>,
}

/// Returns the default session journal path (Linux `~/.local/share/souris-terminal/sessions.json`,
/// Windows `%LOCALAPPDATA%\SourisTerminal\data\sessions.json`).
pub fn default_session_log_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let dirs = ProjectDirs::from("", "", "SourisTerminal")?;
    #[cfg(not(target_os = "windows"))]
    let dirs = ProjectDirs::from("", "", "souris-terminal")?;
    Some(dirs.data_local_dir().join("sessions.json"))
}

/// Formats epoch milliseconds as local `YYYY-MM-DD HH:MM` (UTC fallback if
/// local offset detection fails).
pub fn format_local_timestamp(epoch_ms: i64) -> String {
    let secs = epoch_ms.div_euclid(1000);
    let Ok(utc) = time::OffsetDateTime::from_unix_timestamp(secs) else {
        return "--:--".to_owned();
    };
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let local = utc.to_offset(offset);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute()
    )
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

fn load_sessions(path: &Path) -> Vec<StoredSession> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<StoredSessionsFile>(&text) else {
        return Vec::new();
    };
    parsed
        .sessions
        .into_iter()
        .filter(|session| !session.records.is_empty())
        .map(|mut session| {
            if session.records.len() > MAX_SESSION_RECORDS {
                let overflow = session.records.len() - MAX_SESSION_RECORDS;
                session.records.drain(0..overflow);
            }
            session
        })
        .collect()
}

fn persist_sessions(path: &Path, sessions: &[StoredSession]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true).mode(0o700);
            builder.create(parent)?;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
        #[cfg(not(unix))]
        {
            fs::create_dir_all(parent)?;
        }
    }
    let body = serde_json::to_vec_pretty(&StoredSessionsFile {
        sessions: sessions.to_vec(),
    })
    .map_err(std::io::Error::other)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(&body)?;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)?;
        file.write_all(&body)?;
    }
    Ok(())
}

/// Thread-safe session metadata journal shared across panes.
#[derive(Debug)]
pub struct SessionJournal {
    path: Option<PathBuf>,
    previous: Option<StoredSession>,
    older: Mutex<Vec<StoredSession>>,
    current: Mutex<StoredSession>,
}

impl SessionJournal {
    /// Opens (or creates lazily) the journal at `path`, snapshotting the most
    /// recent persisted session as the previous-session card.
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut sessions = path.as_deref().map(load_sessions).unwrap_or_default();
        let previous = sessions.pop();
        if sessions.len() > MAX_STORED_SESSIONS.saturating_sub(1) {
            let overflow = sessions.len() - (MAX_STORED_SESSIONS - 1);
            sessions.drain(0..overflow);
        }
        Self {
            path,
            previous,
            older: Mutex::new(sessions),
            current: Mutex::new(StoredSession::default()),
        }
    }

    /// Loads the default platform journal.
    pub fn load_default() -> Self {
        Self::open(default_session_log_path())
    }

    /// Returns the most recent previous session snapshot, if any.
    pub fn previous_session(&self) -> Option<(i64, Vec<SessionRecord>)> {
        let previous = self.previous.as_ref()?;
        (!previous.records.is_empty()).then(|| (previous.started_at_ms, previous.records.clone()))
    }

    /// Records one finished command in the current session and persists.
    pub fn record(&self, record: SessionRecord) {
        if self.path.is_none() {
            return;
        }
        {
            let mut current = self.current.lock().expect("session journal lock poisoned");
            if current.records.is_empty() {
                current.started_at_ms = if record.started_at_ms > 0 {
                    record.started_at_ms
                } else {
                    now_epoch_ms()
                };
            }
            current.records.push(record);
            if current.records.len() > MAX_SESSION_RECORDS {
                let overflow = current.records.len() - MAX_SESSION_RECORDS;
                current.records.drain(0..overflow);
            }
        }
        self.persist();
    }

    /// Returns all records currently held in memory (previous sessions + current).
    pub fn snapshot_records(&self) -> Vec<SessionRecord> {
        let mut out = Vec::new();
        for session in self
            .older
            .lock()
            .expect("session journal lock poisoned")
            .iter()
        {
            out.extend(session.records.iter().cloned());
        }
        if let Some(previous) = &self.previous {
            out.extend(previous.records.iter().cloned());
        }
        out.extend(
            self.current
                .lock()
                .expect("session journal lock poisoned")
                .records
                .iter()
                .cloned(),
        );
        out
    }

    /// Clears the persisted journal and forgets the previous-session snapshot.
    pub fn clear(&self) {
        *self.current.lock().expect("session journal lock poisoned") = StoredSession::default();
        self.older
            .lock()
            .expect("session journal lock poisoned")
            .clear();
        // `previous` is immutable after open; persistence below writes only current/older,
        // so clearing current sessions is enough for fresh launches.
        if let Some(path) = &self.path {
            let _ = persist_sessions(path, &[]);
        }
    }

    fn persist(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let mut sessions = self
            .older
            .lock()
            .expect("session journal lock poisoned")
            .clone();
        let current = self
            .current
            .lock()
            .expect("session journal lock poisoned")
            .clone();
        if !current.records.is_empty() {
            sessions.push(current);
        }
        if sessions.len() > MAX_STORED_SESSIONS {
            let overflow = sessions.len() - MAX_STORED_SESSIONS;
            sessions.drain(0..overflow);
        }
        if let Err(err) = persist_sessions(path, &sessions) {
            tracing::warn!(error = %err, "failed to persist session metadata");
        }
    }
}
