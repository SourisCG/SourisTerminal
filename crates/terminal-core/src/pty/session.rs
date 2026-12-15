//! Dedicated-thread PTY session driver (expanded in Phase 2).

/// High-level lifecycle state of a PTY session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtySessionState {
    Starting,
    Running,
    Exited(i32),
}
