//! OSC 52 clipboard access control policy.

/// Access decision for an OSC 52 clipboard operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardDecision {
    Allow,
    Deny,
}

/// Security policy governing PTY-initiated OSC 52 clipboard operations.
///
/// By default, clipboard writes (used by `tmux`, `neovim`, etc.) are permitted
/// and clipboard reads are strictly denied to prevent untrusted terminal output
/// from exfiltrating sensitive clipboard contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardPolicy {
    pub allow_write: bool,
    pub allow_read: bool,
    pub max_write_bytes: usize,
}

impl Default for ClipboardPolicy {
    fn default() -> Self {
        Self {
            allow_write: true,
            allow_read: false,
            max_write_bytes: 1024 * 1024, // 1 MiB
        }
    }
}

impl ClipboardPolicy {
    /// Checks whether a PTY write to the system clipboard is permitted.
    pub const fn check_write(self) -> ClipboardDecision {
        if self.allow_write {
            ClipboardDecision::Allow
        } else {
            ClipboardDecision::Deny
        }
    }

    /// Checks whether a PTY read from the system clipboard is permitted.
    pub const fn check_read(self) -> ClipboardDecision {
        if self.allow_read {
            ClipboardDecision::Allow
        } else {
            ClipboardDecision::Deny
        }
    }
}
