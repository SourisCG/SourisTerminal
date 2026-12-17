//! Completion candidate and source metadata types.

/// Origin source that generated a [`CompletionCandidate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CandidateSource {
    History,
    GitBranch,
    Spec,
    Path,
    Executable,
}

/// Display kind icon/badge category rendered in the VSCode-style popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CandidateKind {
    History,
    Branch,
    Subcommand,
    Flag,
    Path,
    Executable,
    Choice,
}

/// Single ranked autocompletion suggestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionCandidate {
    /// Text shown in the popup list.
    pub label: String,
    /// Text inserted when accepted.
    pub insert_text: String,
    /// Byte span start in the prompt buffer to replace on acceptance.
    pub replace_start: usize,
    /// Byte span end in the prompt buffer to replace on acceptance.
    pub replace_end: usize,
    /// Optional description shown in the popup detail column.
    pub description: Option<String>,
    /// Visual badge kind.
    pub kind: CandidateKind,
    /// Source category for ranking tiers.
    pub source: CandidateSource,
    /// Execution frequency counter (present for [`CandidateSource::History`] items).
    pub usage_count: Option<u64>,
    /// Internal ranking score (higher is better within the same tier).
    pub score: u64,
}

impl CompletionCandidate {
    /// Computes the inline ghost-text suffix for `line_prefix` (if the candidate
    /// strictly extends `line_prefix` at the end of the prompt).
    pub fn ghost_suffix(&self, line_prefix: &str) -> Option<String> {
        if self.replace_end != line_prefix.len() || self.replace_start > line_prefix.len() {
            return None;
        }
        let replaced_slice = &line_prefix[self.replace_start..self.replace_end];
        let suffix = self.insert_text.strip_prefix(replaced_slice)?;
        if suffix.is_empty() {
            None
        } else {
            Some(suffix.to_owned())
        }
    }
}
