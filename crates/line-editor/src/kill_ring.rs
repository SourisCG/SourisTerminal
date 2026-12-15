//! Emacs-style kill ring supporting kill, yank, and yank-pop cycling.

/// Bounded ring of killed text fragments.
#[derive(Debug, Clone)]
pub struct KillRing {
    entries: Vec<String>,
    max_entries: usize,
    yank_cursor: usize,
}

impl Default for KillRing {
    fn default() -> Self {
        Self::new(32)
    }
}

impl KillRing {
    /// Creates a kill ring holding up to `max_entries` killed strings.
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_entries: max_entries.max(1),
            yank_cursor: 0,
        }
    }

    /// Pushes a non-empty killed string onto the head of the ring.
    pub fn push(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        self.entries.push(text);
        if self.entries.len() > self.max_entries {
            self.entries.remove(0);
        }
        self.yank_cursor = self.entries.len().saturating_sub(1);
    }

    /// Returns the most recently killed entry and resets cycling to the newest item.
    pub fn yank(&mut self) -> Option<&str> {
        if self.entries.is_empty() {
            return None;
        }
        self.yank_cursor = self.entries.len() - 1;
        self.entries.get(self.yank_cursor).map(String::as_str)
    }

    /// Cycles backward through older killed entries (Emacs `M-y` / `yank-pop`).
    pub fn yank_pop(&mut self) -> Option<&str> {
        if self.entries.is_empty() {
            return None;
        }
        self.yank_cursor = if self.yank_cursor == 0 {
            self.entries.len() - 1
        } else {
            self.yank_cursor - 1
        };
        self.entries.get(self.yank_cursor).map(String::as_str)
    }

    /// Returns the number of stored entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no entries have been killed yet.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
