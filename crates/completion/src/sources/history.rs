//! Frequency-ranked literal prefix history completion source (zero fuzzy matching).

use souris_command_history::HistoryStore;

use crate::candidate::{CandidateKind, CandidateSource, CompletionCandidate};
use crate::context::CompletionContext;

/// Queries `store` with the full literal prompt prefix up to the cursor,
/// returning candidates ordered strictly by `usage_count DESC`, tie-broken
/// by `last_used_at DESC`.
pub fn query_history(
    store: &HistoryStore,
    ctx: &CompletionContext,
    limit: usize,
) -> Vec<CompletionCandidate> {
    if ctx.raw_prefix.is_empty() || limit == 0 || !store.is_enabled() {
        return Vec::new();
    }

    store
        .search_prefix(&ctx.raw_prefix, limit)
        .into_iter()
        .filter(|entry| entry.command != ctx.raw_prefix)
        .map(|entry| CompletionCandidate {
            label: entry.command.clone(),
            insert_text: entry.command,
            replace_start: 0,
            replace_end: ctx.raw_prefix.len(),
            description: None,
            kind: CandidateKind::History,
            source: CandidateSource::History,
            usage_count: Some(entry.usage_count),
            score: entry.usage_count,
        })
        .collect()
}
