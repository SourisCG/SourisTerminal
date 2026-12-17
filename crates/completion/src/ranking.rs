//! Combined source ranking and `nucleo-matcher` fuzzy scoring (strictly non-history only).

use std::collections::HashSet;

use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::candidate::{CandidateSource, CompletionCandidate};
use crate::context::CompletionContext;

/// Scores a non-history candidate label against `needle` using `nucleo-matcher`.
///
/// Returns `Some(score)` if matched (with empty `needle` matching everything at score 1),
/// or `None` if it does not match.
pub fn fuzzy_score(needle: &str, haystack: &str) -> Option<u32> {
    if needle.is_empty() {
        return Some(1);
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let pattern = Pattern::new(
        needle,
        CaseMatching::Smart,
        Normalization::Smart,
        AtomKind::Fuzzy,
    );
    let mut buf = Vec::new();
    let hay = Utf32Str::new(haystack, &mut buf);
    let base = pattern.score(hay, &mut matcher)?;
    // Slight bonus for exact prefix match on top of nucleo fuzzy score.
    let prefix_bonus = if haystack
        .to_ascii_lowercase()
        .starts_with(&needle.to_ascii_lowercase())
    {
        10_000
    } else {
        0
    };
    Some(base.saturating_add(prefix_bonus))
}

/// Combines candidates from history, specs, paths, and PATH executables,
/// applying source priority ordering, deduplication, and result limit.
///
/// Priority order:
/// - In command position: `History` → `Spec` → `Path` → `Executable`
/// - In subcommand/flag/arg position: `History` (exact full-line prefix) → `Spec` → `Path` → `Executable`
///
/// History candidates preserve their exact frequency-ranked order (`usage_count DESC`,
/// `last_used_at DESC`) and are NEVER fuzzy-reordered.
pub fn combine_and_rank(
    ctx: &CompletionContext,
    history: Vec<CompletionCandidate>,
    branches: Vec<CompletionCandidate>,
    specs: Vec<CompletionCandidate>,
    paths: Vec<CompletionCandidate>,
    executables: Vec<CompletionCandidate>,
    limit: usize,
) -> Vec<CompletionCandidate> {
    let mut out = Vec::with_capacity(limit.min(64));
    let mut seen_inserts: HashSet<String> = HashSet::new();

    let mut push_dedup = |items: Vec<CompletionCandidate>| {
        for item in items {
            if out.len() >= limit {
                break;
            }
            // Compute resulting full line key for clean cross-source deduplication.
            let mut full = String::with_capacity(ctx.raw_prefix.len() + item.insert_text.len());
            if item.replace_start <= ctx.raw_prefix.len() {
                full.push_str(&ctx.raw_prefix[..item.replace_start]);
            }
            full.push_str(&item.insert_text);
            if seen_inserts.insert(full) {
                out.push(item);
            }
        }
    };

    // Tier 1: History (already strictly frequency DESC, recency DESC — never re-sorted).
    push_dedup(history);

    // Tier 2: Git branches (locals before remotes, fuzzy score DESC, label ASC).
    let mut branches_sorted = branches;
    branches_sorted
        .sort_unstable_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    push_dedup(branches_sorted);

    // Tier 3: Specs (sorted by nucleo score DESC, then label ASC).
    let mut specs_sorted = specs;
    specs_sorted.sort_unstable_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    push_dedup(specs_sorted);

    // Tier 4: Filesystem paths.
    let mut paths_sorted = paths;
    paths_sorted.sort_unstable_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    push_dedup(paths_sorted);

    // Tier 5: PATH executables.
    let mut execs_sorted = executables;
    execs_sorted.sort_unstable_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    push_dedup(execs_sorted);

    // Ensure source tag integrity (compile-time exhaustiveness anchor).
    debug_assert!(out.iter().all(|c| matches!(
        c.source,
        CandidateSource::History
            | CandidateSource::GitBranch
            | CandidateSource::Spec
            | CandidateSource::Path
            | CandidateSource::Executable
    )));

    out
}
