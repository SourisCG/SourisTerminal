//! Recency-ordered command history provider and session fallback for Up/Down navigation.
//!
//! Navigation semantics:
//! - Entries are ordered by recency (`last_used_at` DESC), deduplicated so the most
//!   recent execution of a command appears first.
//! - Pressing **Up** from an empty buffer loads index `0` (most recent command),
//!   then `1`, `2`, etc.
//! - Pressing **Down** moves toward `0`, and pressing **Down** past `0` clears back
//!   to the empty buffer.
//! - Editing a recalled entry or typing text manually disables history browsing
//!   for the current prompt until the buffer becomes empty again (or is cleared).

/// Source supplying executed commands in recency order (newest first, deduplicated).
pub trait RecencyHistorySource {
    /// Returns commands ordered from most recent (`index 0`) to oldest, deduplicated.
    fn recent_commands(&self) -> Vec<String>;
}

/// In-memory deduplicated recency history used for session-only fallback
/// (for example when persistent SQLite history is disabled).
#[derive(Debug, Clone)]
pub struct SessionHistory {
    /// Stored newest-first (`index 0` = most recently executed command).
    entries: Vec<String>,
    max_entries: usize,
}

impl Default for SessionHistory {
    fn default() -> Self {
        Self::new(1_000)
    }
}

impl SessionHistory {
    /// Creates an empty session history retaining up to `max_entries` unique commands.
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_entries: max_entries.max(1),
        }
    }

    /// Records an executed command at the front (most recent), deduplicating earlier copies.
    pub fn record(&mut self, command: &str) {
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return;
        }
        self.entries.retain(|existing| existing != command);
        self.entries.insert(0, command.to_owned());
        if self.entries.len() > self.max_entries {
            self.entries.truncate(self.max_entries);
        }
    }

    /// Returns the stored commands newest-first.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Returns the number of unique commands recorded in this session.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no commands have been recorded.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl RecencyHistorySource for SessionHistory {
    fn recent_commands(&self) -> Vec<String> {
        self.entries.clone()
    }
}

/// Active browsing state for Up/Down prompt history navigation.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct HistoryBrowseState {
    /// Cached snapshot of recency entries captured when browsing began.
    snapshot: Vec<String>,
    /// Current index into `snapshot` (`None` = not actively browsing history).
    index: Option<usize>,
}

impl HistoryBrowseState {
    /// Returns `true` when currently displaying an unmodified recalled history entry.
    pub const fn is_browsing(&self) -> bool {
        self.index.is_some()
    }

    /// Returns the current history index if browsing.
    pub const fn current_index(&self) -> Option<usize> {
        self.index
    }

    /// Cancels active browsing (called whenever the user edits the buffer manually).
    pub fn reset(&mut self) {
        self.snapshot.clear();
        self.index = None;
    }

    /// Steps backward (older) in recency order.
    ///
    /// Returns `Some(command)` if a history entry should be loaded into the buffer.
    pub fn step_older(&mut self, source: &dyn RecencyHistorySource) -> Option<String> {
        match self.index {
            None => {
                let entries = source.recent_commands();
                if entries.is_empty() {
                    return None;
                }
                let first = entries[0].clone();
                self.snapshot = entries;
                self.index = Some(0);
                Some(first)
            }
            Some(idx) => {
                let next = (idx + 1).min(self.snapshot.len().saturating_sub(1));
                self.index = Some(next);
                self.snapshot.get(next).cloned()
            }
        }
    }

    /// Steps forward (newer) in recency order.
    ///
    /// Returns `Some(Some(command))` to load a newer entry, `Some(None)` to restore
    /// the empty buffer after stepping past the most recent entry, or `None` if not browsing.
    pub fn step_newer(&mut self) -> Option<Option<String>> {
        let idx = self.index?;
        if idx == 0 {
            self.reset();
            Some(None)
        } else {
            let next = idx - 1;
            self.index = Some(next);
            Some(self.snapshot.get(next).cloned())
        }
    }
}
