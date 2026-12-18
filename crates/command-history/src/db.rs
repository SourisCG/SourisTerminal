//! SQLite persistence layer using bundled `rusqlite`, parameterized SQL only,
//! migrations, and restrictive Unix permissions (`0700` dir, `0600` DB file).

use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use rusqlite::{Connection, params};

use crate::entry::HistoryEntry;

/// Initial SQL migration bundled into the binary.
pub const INIT_MIGRATION_SQL: &str = include_str!("../migrations/0001_init.sql");

/// Errors returned by the SQLite persistence layer.
#[derive(Debug, thiserror::Error)]
pub enum HistoryDbError {
    #[error("failed to create history directory `{path}`: {source}")]
    CreateDir {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to enforce file permissions on `{path}`: {source}")]
    Permissions {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

/// Returns the default platform-specific SQLite history file path in `data_local_dir`.
pub fn default_history_db_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        ProjectDirs::from("", "", "SourisTerminal")
            .map(|d| d.data_local_dir().join("history.sqlite"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        ProjectDirs::from("", "", "souris-terminal")
            .map(|d| d.data_local_dir().join("history.sqlite"))
    }
}

/// Opens (or creates) the history SQLite database at `path`, applying `0700`/`0600`
/// permissions on Unix and running bundled migrations.
pub fn open_database(path: &Path) -> Result<Connection, HistoryDbError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        ensure_private_dir(parent)?;
    }

    // Create file with restrictive permissions prior to opening SQLite on Unix.
    #[cfg(unix)]
    if !path.exists() {
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .map_err(|source| HistoryDbError::Permissions {
                path: path.to_path_buf(),
                source,
            })?;
    }

    let conn = Connection::open(path)?;
    enforce_file_permissions(path)?;

    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.execute_batch(INIT_MIGRATION_SQL)?;

    // Also restrict WAL/SHM sidecar files if present on Unix.
    #[cfg(unix)]
    for suffix in ["-wal", "-shm"] {
        let mut sidecar = path.as_os_str().to_os_string();
        sidecar.push(suffix);
        let sidecar_path = PathBuf::from(sidecar);
        if sidecar_path.exists() {
            let _ = enforce_file_permissions(&sidecar_path);
        }
    }

    Ok(conn)
}

/// Records one executed command using strictly parameterized SQL, incrementing
/// `usage_count`, updating `last_used_at`, and enforcing `max_entries` retention.
pub fn upsert_command(
    conn: &Connection,
    command: &str,
    timestamp_ms: i64,
    max_entries: usize,
) -> Result<(), HistoryDbError> {
    conn.execute(
        "INSERT INTO command_history (command, usage_count, first_used_at, last_used_at)
         VALUES (?1, 1, ?2, ?2)
         ON CONFLICT(command) DO UPDATE SET
             usage_count = command_history.usage_count + 1,
             last_used_at = MAX(command_history.last_used_at, excluded.last_used_at)",
        params![command, timestamp_ms],
    )?;

    prune_history(conn, max_entries)?;
    Ok(())
}

/// Deletes entries beyond `max_entries`, keeping the most recently used commands.
pub fn prune_history(conn: &Connection, max_entries: usize) -> Result<(), HistoryDbError> {
    let limit = i64::try_from(max_entries.max(1)).unwrap_or(10_000);
    conn.execute(
        "DELETE FROM command_history
         WHERE command NOT IN (
             SELECT command FROM command_history
             ORDER BY last_used_at DESC
             LIMIT ?1
         )",
        params![limit],
    )?;
    Ok(())
}

/// Removes every saved history entry while preserving schema, permissions, and WAL setup.
pub fn clear_history(conn: &Connection) -> Result<(), HistoryDbError> {
    conn.execute("DELETE FROM command_history", [])?;
    Ok(())
}

/// Loads all persisted history entries from SQLite into memory.
pub fn load_all_entries(conn: &Connection) -> Result<Vec<HistoryEntry>, HistoryDbError> {
    let mut stmt = conn.prepare(
        "SELECT command, usage_count, first_used_at, last_used_at
         FROM command_history
         ORDER BY last_used_at DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(HistoryEntry {
            command: row.get(0)?,
            usage_count: row.get::<_, i64>(1)?.max(0) as u64,
            first_used_at: row.get(2)?,
            last_used_at: row.get(3)?,
        })
    })?;

    let mut out = Vec::new();
    for entry in rows {
        out.push(entry?);
    }
    Ok(out)
}

fn ensure_private_dir(path: &Path) -> Result<(), HistoryDbError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder
            .create(path)
            .map_err(|source| HistoryDbError::CreateDir {
                path: path.to_path_buf(),
                source,
            })?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|source| {
            HistoryDbError::Permissions {
                path: path.to_path_buf(),
                source,
            }
        })?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(path).map_err(|source| HistoryDbError::CreateDir {
            path: path.to_path_buf(),
            source,
        })
    }
}

fn enforce_file_permissions(path: &Path) -> Result<(), HistoryDbError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|source| {
            HistoryDbError::Permissions {
                path: path.to_path_buf(),
                source,
            }
        })?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}
