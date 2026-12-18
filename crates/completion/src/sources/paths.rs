//! Bounded filesystem path completion source with symlink-loop safety,
//! permission-error resilience, short-TTL directory caching, and Windows WSL
//! `\\wsl.localhost\<distro>\...` path mapping.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::candidate::{CandidateKind, CandidateSource, CompletionCandidate};
use crate::context::CompletionContext;
use crate::quoting::quote_argument;
use crate::ranking::fuzzy_score;
use crate::shell::ShellContext;

/// Maximum directory entries inspected per listing to prevent UI/worker stalls.
pub const MAX_DIR_SCAN_ENTRIES: usize = 512;
/// Short cache TTL for directory listings.
const DIR_CACHE_TTL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
struct CachedEntry {
    name: String,
    is_dir: bool,
}

#[derive(Debug, Clone)]
struct CachedListing {
    fetched_at: Instant,
    entries: Vec<CachedEntry>,
}

/// Cached, bounded directory scanner for path completions.
#[derive(Debug, Default)]
pub struct PathCompleter {
    cache: HashMap<PathBuf, CachedListing>,
}

impl PathCompleter {
    /// Creates a new [`PathCompleter`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Invalidates all cached directory listings.
    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }

    /// Maps a Linux CWD inside a named WSL distro to a Windows UNC host path
    /// (`\\wsl.localhost\<distro>\...`) so Windows hosts can complete paths inside WSL.
    pub fn map_wsl_cwd(distro: &str, linux_cwd: &str) -> PathBuf {
        let trimmed = linux_cwd.trim_start_matches('/');
        let win_tail = trimmed.replace('/', "\\");
        if win_tail.is_empty() {
            PathBuf::from(format!(r"\\wsl.localhost\{distro}\"))
        } else {
            PathBuf::from(format!(r"\\wsl.localhost\{distro}\{win_tail}"))
        }
    }

    /// Queries filesystem path completions relative to `cwd` for `ctx`.
    pub fn query(
        &mut self,
        cwd: &Path,
        ctx: &CompletionContext,
        directories_only: bool,
    ) -> Vec<CompletionCandidate> {
        self.query_for_shell(cwd, ctx, directories_only, ShellContext::any())
    }

    /// Shell-aware path query using the pane's separator and quoting rules.
    pub fn query_for_shell(
        &mut self,
        cwd: &Path,
        ctx: &CompletionContext,
        directories_only: bool,
        shell: ShellContext,
    ) -> Vec<CompletionCandidate> {
        let word = ctx.current_word.as_str();
        let windows_native = shell.prefers_backslash_paths();
        let (search_dir, display_prefix, needle) = resolve_search_dir(cwd, word, windows_native);
        let default_sep = if windows_native { '\\' } else { '/' };
        let separator = word
            .rfind(['/', '\\'])
            .and_then(|pos| word[pos..].chars().next())
            .unwrap_or(default_sep);

        let entries = self.read_dir_cached(&search_dir);
        let include_hidden = needle.starts_with('.');
        let mut out = Vec::new();

        for entry in entries {
            if !include_hidden && entry.name.starts_with('.') {
                continue;
            }
            if directories_only && !entry.is_dir {
                continue;
            }
            if let Some(score) = fuzzy_score(&needle, &entry.name) {
                let suffix = if entry.is_dir {
                    separator.to_string()
                } else {
                    String::new()
                };
                let raw_insert = format!("{display_prefix}{}{suffix}", entry.name);
                let insert_text = quote_argument(&raw_insert, shell);
                let label = format!("{}{suffix}", entry.name);
                out.push(CompletionCandidate {
                    label,
                    insert_text,
                    replace_start: ctx.replace_start,
                    replace_end: ctx.replace_end,
                    description: None,
                    kind: CandidateKind::Path,
                    source: CandidateSource::Path,
                    score: u64::from(score),
                });
            }
        }

        out
    }

    fn read_dir_cached(&mut self, dir: &Path) -> Vec<CachedEntry> {
        let now = Instant::now();
        if let Some(cached) = self.cache.get(dir)
            && now.saturating_duration_since(cached.fetched_at) < DIR_CACHE_TTL
        {
            return cached.entries.clone();
        }

        // Non-recursive read_dir avoids infinite symlink loops cleanly and ignores permission errors.
        let Ok(read_dir) = fs::read_dir(dir) else {
            return Vec::new();
        };

        let mut entries = Vec::new();
        for item in read_dir.take(MAX_DIR_SCAN_ENTRIES).flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            // Strip control/bidi characters from untrusted filesystem names.
            if name.chars().any(char::is_control) {
                continue;
            }
            // Check symlink_metadata first; only follow symlinks one hop safely without recursing.
            let is_dir = match item.file_type() {
                Ok(ft) if ft.is_dir() => true,
                Ok(ft) if ft.is_symlink() => fs::metadata(item.path()).is_ok_and(|m| m.is_dir()),
                _ => false,
            };
            entries.push(CachedEntry { name, is_dir });
        }

        if self.cache.len() > 64 {
            self.cache.clear();
        }
        self.cache.insert(
            dir.to_path_buf(),
            CachedListing {
                fetched_at: now,
                entries: entries.clone(),
            },
        );
        entries
    }
}

fn resolve_search_dir(cwd: &Path, word: &str, windows_native: bool) -> (PathBuf, String, String) {
    if word.is_empty() {
        return (cwd.to_path_buf(), String::new(), String::new());
    }

    // Handle `~/` home expansion.
    if let Some(rest) = word.strip_prefix("~/")
        && let Some(home) = directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf())
    {
        return split_dir_and_needle(&home, "~/", rest);
    }

    // Bare drive roots (`C:` / `c:`) resolve to the drive root, not drive-relative CWD.
    if is_windows_drive_prefix(word) && word.len() == 2 {
        let sep = if windows_native { '\\' } else { '/' };
        let root = format!("{word}{sep}");
        return (PathBuf::from(&root), root, String::new());
    }

    // Handle absolute Unix or Windows paths (`/...`, `C:\...`, `\\wsl.localhost\...`).
    let word_path = Path::new(word);
    if word_path.is_absolute() || is_windows_drive_prefix(word) {
        if let Some(pos) = word.rfind(['/', '\\']) {
            let dir_part = &word[..=pos];
            let needle = &word[pos + 1..];
            return (
                PathBuf::from(dir_part),
                dir_part.to_owned(),
                needle.to_owned(),
            );
        }
        return (PathBuf::from(word), String::new(), String::new());
    }

    split_dir_and_needle(cwd, "", word)
}

fn split_dir_and_needle(base: &Path, prefix_root: &str, rel: &str) -> (PathBuf, String, String) {
    if let Some(pos) = rel.rfind(['/', '\\']) {
        let dir_rel = &rel[..=pos];
        let needle = &rel[pos + 1..];
        let search_dir = base.join(dir_rel);
        let display_prefix = format!("{prefix_root}{dir_rel}");
        (search_dir, display_prefix, needle.to_owned())
    } else {
        (base.to_path_buf(), prefix_root.to_owned(), rel.to_owned())
    }
}

fn is_windows_drive_prefix(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}
