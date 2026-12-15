//! Command history entry record (Phase 5).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub command: String,
    pub usage_count: u64,
    pub first_used_at: i64,
    pub last_used_at: i64,
}
