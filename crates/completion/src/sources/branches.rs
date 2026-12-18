//! Git branch completion source with a short-lived repository cache.
//!
//! Branch argument positions are detected with a small pure parser so generic
//! filesystem path completion does not pollute `git checkout`/`switch`/etc.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use souris_terminal_core::blocks::{GitBranch, list_git_branches, resolve_git_repo};

use crate::candidate::{CandidateKind, CandidateSource, CompletionCandidate};
use crate::context::CompletionContext;
use crate::quoting::quote_argument;
use crate::ranking::fuzzy_score;
use crate::shell::ShellContext;

/// Short TTL for cached branch listings in the completion worker.
const BRANCH_CACHE_TTL: Duration = Duration::from_millis(900);

/// Describes whether the current completion token is a Git branch argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GitBranchArgContext {
    /// `true` for `git switch` (remote-only branches insert their local tracking
    /// name when unambiguous instead of the remote-qualified ref).
    pub switch_style: bool,
}

/// Result of querying the branch completion source for one request.
#[derive(Debug, Clone, Default)]
pub struct BranchCompletionResult {
    pub candidates: Vec<CompletionCandidate>,
    /// `true` when the cursor is in a branch-argument position, even if the
    /// repository has no branches or is unavailable (callers suppress path noise).
    pub branch_position: bool,
}

#[derive(Debug, Clone)]
struct CachedBranches {
    fetched_at: Instant,
    branches: Vec<GitBranch>,
}

/// Cached Git branch completer used by the completion worker.
#[derive(Debug, Default)]
pub struct BranchCompleter {
    cache: HashMap<PathBuf, CachedBranches>,
}

impl BranchCompleter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears all cached branch listings.
    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }

    /// Queries branch candidates for `ctx` using branches from the repository at `cwd`.
    pub fn query(
        &mut self,
        cwd: &Path,
        ctx: &CompletionContext,
        limit: usize,
    ) -> BranchCompletionResult {
        self.query_for_shell(cwd, ctx, limit, ShellContext::any())
    }

    /// Shell-aware branch query quoting branch names when the shell requires it.
    pub fn query_for_shell(
        &mut self,
        cwd: &Path,
        ctx: &CompletionContext,
        limit: usize,
        shell: ShellContext,
    ) -> BranchCompletionResult {
        let Some(arg_ctx) = git_branch_argument_context(ctx) else {
            return BranchCompletionResult::default();
        };
        let mut branches = self.branches_for(cwd);
        let local_set: std::collections::HashSet<String> = branches
            .iter()
            .filter(|branch| !branch.is_remote())
            .map(|branch| branch.name.clone())
            .collect();
        // Count remote local-name occurrences for switch insertion ambiguity.
        let mut remote_local_counts: HashMap<String, usize> = HashMap::new();
        for branch in branches.iter().filter(|branch| branch.is_remote()) {
            *remote_local_counts
                .entry(branch.local_name.clone())
                .or_insert(0) += 1;
        }
        branches.retain(|branch| branch.is_current || !branch.name.is_empty());

        let existing_locals = local_set;
        let mut out = Vec::new();
        for branch in branches {
            let needle = ctx.current_word.as_str();
            let base_score = fuzzy_score(needle, &branch.name).or_else(|| {
                branch
                    .is_remote()
                    .then(|| fuzzy_score(needle, &branch.local_name))
                    .flatten()
            });
            let Some(base) = base_score else {
                continue;
            };
            let insert_text = if branch.is_remote()
                && arg_ctx.switch_style
                && !branch.local_name.is_empty()
                && (existing_locals.contains(&branch.local_name)
                    || remote_local_counts.get(&branch.local_name).copied() == Some(1))
            {
                branch.local_name.clone()
            } else {
                branch.name.clone()
            };
            let score = if branch.is_current {
                u64::from(base) + 200_000
            } else if branch.is_remote() {
                u64::from(base)
            } else {
                u64::from(base) + 100_000
            };
            let description = if branch.is_current {
                Some("Current Git branch".to_owned())
            } else if branch.is_remote() {
                Some("Remote Git branch".to_owned())
            } else {
                Some("Local Git branch".to_owned())
            };
            out.push(CompletionCandidate {
                label: branch.name.clone(),
                insert_text: quote_argument(&insert_text, shell),
                replace_start: ctx.replace_start,
                replace_end: ctx.replace_end,
                description,
                kind: CandidateKind::Branch,
                source: CandidateSource::GitBranch,
                score,
            });
        }
        out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
        out.truncate(limit.max(1));
        BranchCompletionResult {
            candidates: out,
            branch_position: true,
        }
    }

    fn branches_for(&mut self, cwd: &Path) -> Vec<GitBranch> {
        let Some(repo) = resolve_git_repo(cwd) else {
            return Vec::new();
        };
        let key = std::fs::canonicalize(&repo.common_dir).unwrap_or(repo.common_dir);
        let now = Instant::now();
        if let Some(cached) = self.cache.get(&key)
            && now.saturating_duration_since(cached.fetched_at) < BRANCH_CACHE_TTL
        {
            return cached.branches.clone();
        }
        let branches = list_git_branches(cwd);
        if self.cache.len() > 32 {
            self.cache.clear();
        }
        self.cache.insert(
            key,
            CachedBranches {
                fetched_at: now,
                branches: branches.clone(),
            },
        );
        branches
    }
}

/// Detects whether the current token is a branch argument for `git`.
pub fn git_branch_argument_context(ctx: &CompletionContext) -> Option<GitBranchArgContext> {
    if ctx.is_flag_position {
        return None;
    }
    let command = ctx.command.as_deref()?;
    let base = command.rsplit(['/', '\\']).next().unwrap_or(command);
    if !base.eq_ignore_ascii_case("git") {
        return None;
    }
    let args = &ctx.preceding_args;
    let (subcommand, rest) = split_git_subcommand(args)?;
    match subcommand.as_str() {
        "switch" => {
            if rest.iter().any(|arg| {
                matches!(
                    arg.as_str(),
                    "-c" | "--create" | "-C" | "--force-create" | "--orphan"
                )
            }) {
                // The new branch name follows -c/-C; existing branches are not candidates.
                if rest.last().is_some_and(|arg| {
                    matches!(
                        arg.as_str(),
                        "-c" | "--create" | "-C" | "--force-create" | "--orphan"
                    )
                }) {
                    return None;
                }
                return None;
            }
            if previous_token_takes_value(rest, &["--conflict"]) {
                return None;
            }
            if positional_tokens(rest, &["--conflict"]).is_empty() {
                Some(GitBranchArgContext { switch_style: true })
            } else {
                None
            }
        }
        "checkout" => {
            if rest.iter().any(|arg| arg == "--") {
                return None;
            }
            let last = rest.last().map(String::as_str);
            if matches!(last, Some("-b" | "-B" | "--orphan")) {
                return None;
            }
            if rest
                .iter()
                .any(|arg| matches!(arg.as_str(), "-b" | "-B" | "--orphan"))
            {
                return None;
            }
            if previous_token_takes_value(rest, &["--conflict", "--pathspec-from-file"]) {
                return None;
            }
            if positional_tokens(rest, &["--conflict", "--pathspec-from-file"]).is_empty() {
                Some(GitBranchArgContext {
                    switch_style: false,
                })
            } else {
                None
            }
        }
        "branch" => {
            let branch_op = rest.iter().any(|arg| {
                matches!(
                    arg.as_str(),
                    "-d" | "-D"
                        | "--delete"
                        | "-m"
                        | "-M"
                        | "--move"
                        | "-c"
                        | "-C"
                        | "--copy"
                        | "-u"
                        | "--set-upstream-to"
                )
            });
            if !branch_op {
                return None;
            }
            let last = rest.last().map(String::as_str);
            if matches!(last, Some("-m" | "-M" | "--move" | "-c" | "-C" | "--copy")) {
                // `git branch -m <old> <new>`: suggest existing old name when it is not present yet.
                return Some(GitBranchArgContext {
                    switch_style: false,
                });
            }
            if previous_token_takes_value(
                rest,
                &[
                    "--contains",
                    "--no-contains",
                    "--merged",
                    "--no-merged",
                    "--points-at",
                    "--sort",
                    "--format",
                    "--abbrev",
                    "--color",
                    "--column",
                    "--set-upstream-to",
                ],
            ) {
                return None;
            }
            let positionals = positional_tokens(
                rest,
                &[
                    "--contains",
                    "--no-contains",
                    "--merged",
                    "--no-merged",
                    "--points-at",
                    "--sort",
                    "--format",
                    "--abbrev",
                    "--color",
                    "--column",
                    "--set-upstream-to",
                ],
            );
            let is_move_or_copy = rest.iter().any(|arg| {
                matches!(
                    arg.as_str(),
                    "-m" | "-M" | "--move" | "-c" | "-C" | "--copy"
                )
            });
            let is_upstream = rest
                .iter()
                .any(|arg| matches!(arg.as_str(), "-u" | "--set-upstream-to"));
            if is_move_or_copy && !positionals.is_empty() {
                return None;
            }
            if is_upstream && !positionals.is_empty() {
                return None;
            }
            Some(GitBranchArgContext {
                switch_style: false,
            })
        }
        "merge" => branch_position_after_flags(
            rest,
            &[
                "-m",
                "--message",
                "-s",
                "--strategy",
                "-X",
                "--strategy-option",
                "--into-name",
                "-F",
                "--file",
                "--author",
                "--date",
                "--log",
                "--cleanup",
                "--trailer",
            ],
        ),
        "rebase" => branch_position_after_flags(
            rest,
            &[
                "--onto",
                "-x",
                "--exec",
                "--empty",
                "--strategy",
                "-s",
                "--strategy-option",
                "-X",
                "--autosquash",
                "--root",
                "--exec",
            ],
        ),
        "cherry-pick" => branch_position_after_flags(
            rest,
            &[
                "-m",
                "--mainline",
                "--strategy",
                "-s",
                "--strategy-option",
                "-X",
                "--cleanup",
                "--empty",
                "--empty",
                "-x",
                "--ff",
                "--allow-empty-message",
                "--file",
                "-F",
                "--author",
                "--date",
                "--rerere-autoupdate",
            ],
        ),
        "reset" => {
            if rest.iter().any(|arg| arg == "--")
                || rest.iter().any(|arg| matches!(arg.as_str(), "--mode"))
                || previous_token_takes_value(rest, &["--pathspec-from-file"])
            {
                return None;
            }
            branch_position_after_flags(rest, &["--pathspec-from-file"])
        }
        "merge-base" | "rev-parse" | "show-ref" => branch_position_after_flags(rest, &[]),
        _ => None,
    }
}

fn branch_position_after_flags(
    rest: &[String],
    value_flags: &[&str],
) -> Option<GitBranchArgContext> {
    if rest.iter().any(|arg| arg == "--") || previous_token_takes_value(rest, value_flags) {
        return None;
    }
    // Skip flags that consume a following value.
    let mut i = 0usize;
    while i < rest.len() {
        let token = rest[i].as_str();
        if token.starts_with('-') {
            if value_flags.contains(&token) && !token.contains('=') {
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        i += 1;
    }
    Some(GitBranchArgContext {
        switch_style: false,
    })
}

fn previous_token_takes_value(rest: &[String], value_flags: &[&str]) -> bool {
    rest.last()
        .is_some_and(|last| value_flags.contains(&last.as_str()))
}

fn positional_tokens(rest: &[String], value_flags: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < rest.len() {
        let token = rest[i].as_str();
        if token == "--" {
            break;
        }
        if token.starts_with('-') {
            if value_flags.contains(&token) && !token.contains('=') {
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        out.push(token.to_owned());
        i += 1;
    }
    out
}

fn split_git_subcommand(args: &[String]) -> Option<(String, &[String])> {
    let mut i = 0usize;
    while i < args.len() {
        let token = args[i].as_str();
        if token == "--" {
            i += 1;
            continue;
        }
        if token.starts_with('-') {
            if git_global_takes_value(token) && !token.contains('=') {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        return Some((token.to_owned(), &args[i + 1..]));
    }
    None
}

fn git_global_takes_value(token: &str) -> bool {
    matches!(
        token,
        "-C" | "-c"
            | "--git-dir"
            | "--work-tree"
            | "--namespace"
            | "--super-prefix"
            | "--config-env"
            | "--attr-source"
            | "--exec-path"
    )
}
