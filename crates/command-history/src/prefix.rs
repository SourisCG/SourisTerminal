//! Fast in-memory literal prefix frequency index and recency query index.
//!
//! - [`PrefixIndex::search_prefix`] performs an `O(log N + K)` `BTreeMap` range
//!   scan for exact literal prefixes (no fuzzy matching), then ranks matches by
//!   `usage_count DESC`, tie-broken by `last_used_at DESC`.
//! - [`PrefixIndex::recent_commands`] returns unique commands ordered strictly
//!   by recency (`last_used_at DESC`) for Up/Down prompt history navigation.

use std::collections::BTreeMap;
use std::ops::Bound;

use crate::entry::HistoryEntry;

/// In-memory index of command history entries supporting sub-millisecond prefix
/// lookup and recency listing.
#[derive(Debug, Default, Clone)]
pub struct PrefixIndex {
    entries: BTreeMap<String, HistoryEntry>,
    max_entries: usize,
}

impl PrefixIndex {
    /// Creates an empty index with retention bound `max_entries`.
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            max_entries: max_entries.max(1),
        }
    }

    /// Loads an initial list of persisted entries into the index.
    pub fn from_entries(entries: Vec<HistoryEntry>, max_entries: usize) -> Self {
        let mut idx = Self::new(max_entries);
        for entry in entries {
            idx.entries.insert(entry.command.clone(), entry);
        }
        idx.enforce_retention();
        idx
    }

    /// Inserts or increments `command` at `timestamp_ms`.
    pub fn record(&mut self, command: &str, timestamp_ms: i64) -> HistoryEntry {
        let entry = self
            .entries
            .entry(command.to_owned())
            .and_modify(|existing| {
                existing.usage_count = existing.usage_count.saturating_add(1);
                if timestamp_ms > existing.last_used_at {
                    existing.last_used_at = timestamp_ms;
                }
            })
            .or_insert_with(|| HistoryEntry {
                command: command.to_owned(),
                usage_count: 1,
                first_used_at: timestamp_ms,
                last_used_at: timestamp_ms,
            })
            .clone();
        self.enforce_retention();
        entry
    }

    /// Searches for commands starting with exact literal `prefix` (case-sensitive),
    /// ordered by `usage_count DESC`, tie-break `last_used_at DESC`, then lexicographically.
    ///
    /// Empty `prefix` returns an empty list (use [`Self::recent_commands`] for Up/Down
    /// history navigation when the buffer is empty).
    pub fn search_prefix(&self, prefix: &str, limit: usize) -> Vec<HistoryEntry> {
        if prefix.is_empty() || limit == 0 {
            return Vec::new();
        }

        let mut matches: Vec<&HistoryEntry> = match next_prefix_bound(prefix) {
            Some(upper) => self
                .entries
                .range::<str, _>((Bound::Included(prefix), Bound::Excluded(upper.as_str())))
                .map(|(_, entry)| entry)
                .collect(),
            None => self
                .entries
                .range::<str, _>((Bound::Included(prefix), Bound::Unbounded))
                .map(|(_, entry)| entry)
                .collect(),
        };

        matches.sort_unstable_by(|a, b| {
            b.usage_count
                .cmp(&a.usage_count)
                .then_with(|| b.last_used_at.cmp(&a.last_used_at))
                .then_with(|| a.command.cmp(&b.command))
        });

        matches.truncate(limit);
        matches.into_iter().cloned().collect()
    }

    /// Returns unique executed commands ordered strictly by recency (`last_used_at DESC`),
    /// independent of frequency ranking, for Up/Down navigation when prompt is empty.
    pub fn recent_commands(&self, limit: usize) -> Vec<String> {
        if limit == 0 || self.entries.is_empty() {
            return Vec::new();
        }
        let mut refs: Vec<&HistoryEntry> = self.entries.values().collect();
        let cmp = |a: &&HistoryEntry, b: &&HistoryEntry| {
            b.last_used_at
                .cmp(&a.last_used_at)
                .then_with(|| b.usage_count.cmp(&a.usage_count))
                .then_with(|| a.command.cmp(&b.command))
        };
        if limit < refs.len() {
            refs.select_nth_unstable_by(limit, cmp);
            refs.truncate(limit);
        }
        refs.sort_unstable_by(cmp);
        refs.into_iter().map(|e| e.command.clone()).collect()
    }

    /// Removes all entries from the index.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Updates the retention bound and immediately evicts the oldest entries
    /// if the new limit is smaller than the current entry count.
    pub fn set_max_entries(&mut self, max_entries: usize) {
        self.max_entries = max_entries.max(1);
        self.enforce_retention();
    }

    /// Looks up a single exact command entry.
    pub fn get(&self, command: &str) -> Option<&HistoryEntry> {
        self.entries.get(command)
    }

    /// Returns the number of unique commands currently indexed.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no commands are indexed.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn enforce_retention(&mut self) {
        if self.entries.len() <= self.max_entries {
            return;
        }
        let excess = self.entries.len() - self.max_entries;
        let mut by_age: Vec<(i64, String)> = self
            .entries
            .values()
            .map(|e| (e.last_used_at, e.command.clone()))
            .collect();
        by_age.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        for (_, cmd) in by_age.into_iter().take(excess) {
            self.entries.remove(&cmd);
        }
    }
}

/// Computes the smallest UTF-8 string strictly greater than every string starting with `prefix`.
fn next_prefix_bound(prefix: &str) -> Option<String> {
    let mut chars: Vec<char> = prefix.chars().collect();
    while let Some(last) = chars.pop() {
        let mut next_u32 = (last as u32).saturating_add(1);
        while next_u32 <= 0x10_FFFF {
            if let Some(next_ch) = char::from_u32(next_u32) {
                chars.push(next_ch);
                return Some(chars.into_iter().collect());
            }
            next_u32 += 1;
        }
    }
    None
}
