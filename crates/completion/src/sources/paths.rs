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
use crate::wsl::WslHostContext;
use souris_terminal_core::wsl::wsl_unc_from_linux;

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
        wsl_unc_from_linux(distro, linux_cwd)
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
        self.query_resolved(
            &search_dir,
            &display_prefix,
            &needle,
            ctx,
            directories_only,
            separator,
            shell,
        )
    }

    /// WSL-aware path query: lists directories through the distro UNC root
    /// while keeping Linux display prefixes and `/` separators.
    pub fn query_for_wsl(
        &mut self,
        cwd: &Path,
        wsl: &WslHostContext,
        ctx: &CompletionContext,
        directories_only: bool,
        shell: ShellContext,
    ) -> Vec<CompletionCandidate> {
        let word = ctx.current_word.as_str();
        let Some((logical_search, display_prefix, needle)) =
            resolve_wsl_search_dir(&cwd.to_string_lossy(), word, wsl.home.as_deref())
        else {
            return Vec::new();
        };
        let search_dir = wsl.host_path(&logical_search);
        let separator = word
            .rfind('/')
            .and_then(|pos| word[pos..].chars().next())
            .unwrap_or('/');
        self.query_resolved(
            &search_dir,
            &display_prefix,
            &needle,
            ctx,
            directories_only,
            separator,
            shell,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn query_resolved(
        &mut self,
        search_dir: &Path,
        display_prefix: &str,
        needle: &str,
        ctx: &CompletionContext,
        directories_only: bool,
        separator: char,
        shell: ShellContext,
    ) -> Vec<CompletionCandidate> {
        let entries = self.read_dir_cached(search_dir);
        let include_hidden = needle.starts_with('.');
        let mut out = Vec::new();

        for entry in entries {
            if !include_hidden && entry.name.starts_with('.') {
                continue;
            }
            if directories_only && !entry.is_dir {
                continue;
            }
            if let Some(score) = fuzzy_score(needle, &entry.name) {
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

/// Resolves a completion token in Linux path space for WSL panes without
/// relying on Windows host path semantics.
pub fn resolve_wsl_search_dir(
    cwd: &str,
    word: &str,
    home: Option<&str>,
) -> Option<(String, String, String)> {
    if word.is_empty() {
        return Some((cwd.to_owned(), String::new(), String::new()));
    }
    if let Some(rest) = word.strip_prefix("~/") {
        let home = home?;
        let base = home.trim_end_matches('/');
        let base = if base.is_empty() { "/" } else { base };
        if let Some(pos) = rest.rfind('/') {
            let dir_rel = &rest[..=pos];
            let needle = &rest[pos + 1..];
            return Some((
                join_linux_path(base, dir_rel),
                format!("~/{dir_rel}"),
                needle.to_owned(),
            ));
        }
        return Some((base.to_owned(), "~/".to_owned(), rest.to_owned()));
    }
    if word == "~" {
        return Some((home?.to_owned(), "~/".to_owned(), String::new()));
    }
    if word.starts_with('/') {
        if let Some(pos) = word.rfind('/') {
            let dir_part = &word[..=pos];
            let needle = &word[pos + 1..];
            return Some((dir_part.to_owned(), dir_part.to_owned(), needle.to_owned()));
        }
        return Some((word.to_owned(), word.to_owned(), String::new()));
    }
    if let Some(pos) = word.rfind('/') {
        let dir_rel = &word[..=pos];
        let needle = &word[pos + 1..];
        return Some((
            join_linux_path(cwd, dir_rel),
            dir_rel.to_owned(),
            needle.to_owned(),
        ));
    }
    Some((cwd.to_owned(), String::new(), word.to_owned()))
}

fn join_linux_path(base: &str, rel: &str) -> String {
    let base = base.trim_end_matches('/');
    let rel = rel.trim_start_matches('/');
    if base.is_empty() {
        if rel.is_empty() {
            "/".to_owned()
        } else {
            format!("/{rel}")
        }
    } else if rel.is_empty() {
        base.to_owned()
    } else {
        format!("{base}/{rel}")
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
