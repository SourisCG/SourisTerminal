//! Completion candidate types (Phase 5).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateKind {
    History,
    Subcommand,
    Flag,
    Path,
    Executable,
    Choice,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionCandidate {
    pub label: String,
    pub insert_text: String,
    pub description: Option<String>,
    pub kind: CandidateKind,
    pub usage_count: Option<u64>,
}
