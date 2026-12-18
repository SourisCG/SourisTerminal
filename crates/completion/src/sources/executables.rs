//! Cached `PATH` executable completion source supporting Unix executable bits
//! and Windows `PATHEXT` / drive handling.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::candidate::{CandidateKind, CandidateSource, CompletionCandidate};
use crate::context::CompletionContext;
use crate::quoting::quote_argument;
use crate::ranking::fuzzy_score;
use crate::shell::ShellContext;
use crate::wsl::WslHostContext;

/// Maximum executables scanned per `PATH` directory to bound work on huge trees.
const MAX_EXECS_PER_DIR: usize = 2_048;
/// Cache TTL before re-scanning `PATH`.
const PATH_CACHE_TTL: Duration = Duration::from_secs(30);

/// Cached index of executable names discovered on `PATH`.
#[derive(Debug, Default)]
pub struct ExecutableIndex {
    cached_path_env: Option<OsString>,
    cached_pathext: Option<String>,
    scanned_at: Option<Instant>,
    names: Vec<String>,
    wsl_cached_key: Option<String>,
    wsl_scanned_at: Option<Instant>,
    wsl_names: Vec<String>,
}

impl ExecutableIndex {
    /// Creates an empty executable index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Forces the cache to invalidate on the next query.
    pub fn invalidate(&mut self) {
        self.scanned_at = None;
    }

    /// Scans an explicit list of directories with optional Windows `PATHEXT` extensions
    /// (deterministic entry point for cross-platform unit tests).
    pub fn scan_dirs(dirs: &[PathBuf], pathext: Option<&str>) -> Vec<String> {
        let exts = parse_pathext(pathext);
        let mut names: BTreeMap<String, String> = BTreeMap::new();

        for dir in dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.take(MAX_EXECS_PER_DIR).flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if file_name.chars().any(char::is_control) {
                    continue;
                }
                if let Some(cmd_name) = executable_command_name(&path, file_name, &exts) {
                    let key = if cfg!(target_os = "windows") {
                        cmd_name.to_ascii_lowercase()
                    } else {
                        cmd_name.clone()
                    };
                    names.entry(key).or_insert(cmd_name);
                }
            }
        }

        let mut out: Vec<String> = names.into_values().collect();
        if cfg!(target_os = "windows") {
            out.sort_by(|a, b| {
                a.to_ascii_lowercase()
                    .cmp(&b.to_ascii_lowercase())
                    .then_with(|| a.cmp(b))
            });
        }
        out
    }

    /// Refreshes the cached list of executables from the process `PATH` (and `PATHEXT`) if stale.
    pub fn refresh_from_env(&mut self) {
        let path_env = std::env::var_os("PATH");
        let pathext_env = std::env::var("PATHEXT").ok();
        let now = Instant::now();

        let still_fresh = self.cached_path_env == path_env
            && self.cached_pathext == pathext_env
            && self
                .scanned_at
                .is_some_and(|t| now.saturating_duration_since(t) < PATH_CACHE_TTL);
        if still_fresh {
            return;
        }

        let mut dirs: Vec<PathBuf> = path_env
            .as_ref()
            .map(|p| std::env::split_paths(p).collect())
            .unwrap_or_default();
        append_user_bin_dirs(&mut dirs);
        self.names = Self::scan_dirs(&dirs, pathext_env.as_deref());
        self.cached_path_env = path_env;
        self.cached_pathext = pathext_env;
        self.scanned_at = Some(now);
    }

    /// Scans explicit Linux executable directories (used through WSL UNC paths).
    pub fn scan_wsl_dirs(dirs: &[PathBuf]) -> Vec<String> {
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        for dir in dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.take(MAX_EXECS_PER_DIR).flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if file_name.chars().any(char::is_control) {
                    continue;
                }
                names
                    .entry(file_name.to_owned())
                    .or_insert_with(|| file_name.to_owned());
            }
        }
        names.into_values().collect()
    }

    /// Queries executables matching `ctx.current_word` with `nucleo-matcher` fuzzy scoring.
    pub fn query(&mut self, ctx: &CompletionContext, limit: usize) -> Vec<CompletionCandidate> {
        if ctx.current_word.is_empty() || limit == 0 {
            return Vec::new();
        }
        self.refresh_from_env();
        self.query_from_names(&self.names, ctx, limit)
    }

    /// Shell-aware executable query that quotes names containing shell metacharacters.
    pub fn query_for_shell(
        &mut self,
        ctx: &CompletionContext,
        limit: usize,
        shell: ShellContext,
    ) -> Vec<CompletionCandidate> {
        let mut out = self.query(ctx, limit);
        for candidate in &mut out {
            candidate.insert_text = quote_argument(&candidate.insert_text, shell);
        }
        out
    }

    /// Queries Linux PATH directories inside WSL via UNC without scanning the
    /// Windows host PATH (so Windows executables never leak into WSL panes).
    pub fn query_for_wsl(
        &mut self,
        ctx: &CompletionContext,
        limit: usize,
        shell: ShellContext,
        wsl: &WslHostContext,
    ) -> Vec<CompletionCandidate> {
        if ctx.current_word.is_empty() || limit == 0 {
            return Vec::new();
        }
        let key = format!("{}\n{}", wsl.distro, wsl.path_dirs.join(":"));
        let now = Instant::now();
        let fresh = self.wsl_cached_key.as_deref() == Some(key.as_str())
            && self
                .wsl_scanned_at
                .is_some_and(|scanned| now.saturating_duration_since(scanned) < PATH_CACHE_TTL);
        if !fresh {
            let dirs: Vec<PathBuf> = wsl.path_dirs.iter().map(|dir| wsl.host_path(dir)).collect();
            self.wsl_names = Self::scan_wsl_dirs(&dirs);
            self.wsl_cached_key = Some(key);
            self.wsl_scanned_at = Some(now);
        }
        let mut out = self.query_from_names(&self.wsl_names, ctx, limit);
        for candidate in &mut out {
            candidate.insert_text = quote_argument(&candidate.insert_text, shell);
        }
        out
    }

    /// Queries an explicit list of executable names (for fast tests & benchmarks).
    pub fn query_from_names(
        &self,
        names: &[String],
        ctx: &CompletionContext,
        limit: usize,
    ) -> Vec<CompletionCandidate> {
        let mut out = Vec::new();
        for name in names {
            if let Some(score) = fuzzy_score(&ctx.current_word, name) {
                out.push(CompletionCandidate {
                    label: name.clone(),
                    insert_text: name.clone(),
                    replace_start: ctx.replace_start,
                    replace_end: ctx.replace_end,
                    description: None,
                    kind: CandidateKind::Executable,
                    source: CandidateSource::Executable,
                    score: u64::from(score),
                });
            }
        }
        out.sort_unstable_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
        out.truncate(limit);
        out
    }
}

fn append_user_bin_dirs(dirs: &mut Vec<PathBuf>) {
    let Some(home) = directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf()) else {
        return;
    };
    let mut candidates = vec![
        home.join(".local/bin"),
        home.join(".cargo/bin"),
        home.join(".deno/bin"),
        home.join(".bun/bin"),
        home.join(".local/share/pnpm"),
        home.join("go/bin"),
    ];
    if cfg!(target_os = "windows")
        && let Some(appdata) = std::env::var_os("APPDATA")
    {
        candidates.push(PathBuf::from(appdata).join("npm"));
    }
    for dir in candidates {
        if dir.is_dir() && !dirs.iter().any(|existing| existing == &dir) {
            dirs.push(dir);
        }
    }
}

fn parse_pathext(raw: Option<&str>) -> Vec<String> {
    match raw {
        Some(val) if !val.trim().is_empty() => val
            .split(';')
            .map(|e| e.trim().to_ascii_lowercase())
            .filter(|e| !e.is_empty())
            .collect(),
        _ => {
            #[cfg(target_os = "windows")]
            {
                vec![
                    ".exe".to_owned(),
                    ".cmd".to_owned(),
                    ".bat".to_owned(),
                    ".ps1".to_owned(),
                    ".com".to_owned(),
                ]
            }
            #[cfg(not(target_os = "windows"))]
            {
                Vec::new()
            }
        }
    }
}

fn executable_command_name(
    path: &std::path::Path,
    file_name: &str,
    pathext: &[String],
) -> Option<String> {
    // If PATHEXT extensions are provided (Windows or cross-platform test), match extension.
    if !pathext.is_empty() {
        let lower = file_name.to_ascii_lowercase();
        for ext in pathext {
            if let Some(stem_len) = lower.len().checked_sub(ext.len())
                && lower.ends_with(ext.as_str())
                && stem_len > 0
            {
                return Some(file_name[..stem_len].to_owned());
            }
        }
        return None;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path).ok()?.permissions().mode();
        if mode & 0o111 != 0 {
            return Some(file_name.to_owned());
        }
        None
    }

    #[cfg(not(unix))]
    {
        let _ = path;
        Some(file_name.to_owned())
    }
}
