//! Lightweight Git repository/branch detection and safe branch-switch command building.
//!
//! Branch detection and listing read Git's filesystem metadata directly
//! (`.git/HEAD`, loose refs, `packed-refs`, worktree pointers) without spawning
//! `git` on the UI thread.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Maximum branch entries returned from one repository.
pub const MAX_GIT_BRANCHES: usize = 1_000;
/// Maximum branch/ref name characters displayed or used in commands.
pub const MAX_GIT_BRANCH_NAME_CHARS: usize = 128;
/// Maximum directory walk-up depth when locating `.git`.
const MAX_REPO_WALK_DEPTH: usize = 32;
/// Maximum directory recursion depth under `refs/`.
const MAX_REF_DIR_DEPTH: usize = 16;

/// Resolved Git repository paths for a working directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRepository {
    /// Worktree/project root that contains `.git`.
    pub worktree_root: PathBuf,
    /// Git directory for this worktree (contains `HEAD`).
    pub git_dir: PathBuf,
    /// Shared Git directory containing `refs/` and `packed-refs` (same as
    /// `git_dir` except for linked worktrees).
    pub common_dir: PathBuf,
}

/// A local or remote branch discovered in a Git repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitBranch {
    /// Display/ref name: `main` for local, `origin/main` for remote.
    pub name: String,
    /// Local branch name: same as `name` for local branches; for remote
    /// branches the suffix after `<remote>/`.
    pub local_name: String,
    /// Remote name for remote-tracking branches; `None` for local branches.
    pub remote: Option<String>,
    /// Whether this is the currently checked-out local branch.
    pub is_current: bool,
}

impl GitBranch {
    /// Returns `true` for remote-tracking branches.
    pub fn is_remote(&self) -> bool {
        self.remote.is_some()
    }
}

/// Shell family used to quote arguments for branch switching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitShellKind {
    Posix,
    PowerShell,
    Cmd,
}

/// Errors while constructing a safe branch-switch command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitCommandError {
    InvalidBranchName,
    NoLocalNameForRemote,
    UnsupportedShellCharacters,
}

impl std::fmt::Display for GitCommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidBranchName => f.write_str("invalid Git branch name"),
            Self::NoLocalNameForRemote => f.write_str("remote branch has no local tracking name"),
            Self::UnsupportedShellCharacters => {
                f.write_str("branch name cannot be safely quoted for this shell")
            }
        }
    }
}

impl std::error::Error for GitCommandError {}

/// Resolves the Git repository containing `cwd`.
pub fn resolve_git_repo(cwd: impl AsRef<Path>) -> Option<GitRepository> {
    let mut dir = cwd.as_ref().to_path_buf();
    for _ in 0..MAX_REPO_WALK_DEPTH {
        let dot_git = dir.join(".git");
        if dot_git.is_dir() {
            let git_dir = dot_git;
            let common_dir = resolve_common_dir(&git_dir);
            return Some(GitRepository {
                worktree_root: dir,
                git_dir,
                common_dir,
            });
        }
        if dot_git.is_file()
            && let Ok(contents) = fs::read_to_string(&dot_git)
            && let Some(gitdir) = contents.trim().strip_prefix("gitdir:")
        {
            let gitdir = gitdir.trim();
            if !gitdir.is_empty() {
                let candidate = Path::new(gitdir);
                let git_dir = if candidate.is_absolute() {
                    candidate.to_path_buf()
                } else {
                    dir.join(candidate)
                };
                let common_dir = resolve_common_dir(&git_dir);
                return Some(GitRepository {
                    worktree_root: dir,
                    git_dir,
                    common_dir,
                });
            }
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

fn resolve_common_dir(git_dir: &Path) -> PathBuf {
    if let Ok(contents) = fs::read_to_string(git_dir.join("commondir")) {
        let trimmed = contents.trim();
        if !trimmed.is_empty() {
            let candidate = Path::new(trimmed);
            return if candidate.is_absolute() {
                candidate.to_path_buf()
            } else {
                git_dir.join(candidate)
            };
        }
    }
    git_dir.to_path_buf()
}

/// Resolves the current Git branch (or a short detached hash) for `cwd`.
pub fn git_branch_for_cwd(cwd: &str) -> Option<String> {
    let repo = resolve_git_repo(cwd)?;
    read_head_file(&repo.git_dir.join("HEAD"))
}

/// Parses a `.git/HEAD` file into a branch name or short detached hash.
pub fn parse_git_head(head_contents: &str) -> Option<String> {
    let line = head_contents.trim();
    let raw = if let Some(reference) = line.strip_prefix("ref:") {
        let reference = reference.trim();
        reference
            .strip_prefix("refs/heads/")
            .or_else(|| reference.strip_prefix("refs/remotes/"))
            .unwrap_or(reference)
            .to_owned()
    } else if is_hex_hash(line) {
        line.chars().take(7).collect()
    } else {
        return None;
    };
    let cleaned = sanitize_branch(&raw);
    (!cleaned.is_empty()).then_some(cleaned)
}

fn read_head_file(path: &Path) -> Option<String> {
    let contents = fs::read_to_string(path).ok()?;
    parse_git_head(&contents)
}

fn is_hex_hash(line: &str) -> bool {
    line.len() >= 7 && line.chars().all(|c| c.is_ascii_hexdigit())
}

/// Returns all local and remote-tracking branches for `cwd`, locals first in
/// alphabetical order followed by remotes in alphabetical order.
pub fn list_git_branches(cwd: impl AsRef<Path>) -> Vec<GitBranch> {
    let Some(repo) = resolve_git_repo(cwd) else {
        return Vec::new();
    };
    let current_local = read_head_file(&repo.git_dir.join("HEAD")).filter(|_| {
        fs::read_to_string(repo.git_dir.join("HEAD"))
            .is_ok_and(|head| head.trim().starts_with("ref: refs/heads/"))
    });

    let mut local_names: BTreeSet<String> = BTreeSet::new();
    let mut remote_names: BTreeSet<String> = BTreeSet::new();
    read_packed_refs(
        &repo.common_dir.join("packed-refs"),
        &mut local_names,
        &mut remote_names,
    );
    collect_loose_refs(
        &repo.common_dir.join("refs"),
        "",
        0,
        &mut local_names,
        &mut remote_names,
    );

    let mut branches = Vec::new();
    for name in local_names {
        if branches.len() >= MAX_GIT_BRANCHES {
            break;
        }
        let is_current = current_local.as_deref() == Some(name.as_str());
        branches.push(GitBranch {
            local_name: name.clone(),
            name,
            remote: None,
            is_current,
        });
    }
    for name in remote_names {
        if branches.len() >= MAX_GIT_BRANCHES {
            break;
        }
        let Some((remote, local)) = name.split_once('/') else {
            continue;
        };
        if remote.is_empty() || local.is_empty() {
            continue;
        }
        let remote = remote.to_owned();
        let local = local.to_owned();
        branches.push(GitBranch {
            name,
            local_name: local,
            remote: Some(remote),
            is_current: false,
        });
    }
    branches
}

fn read_packed_refs(
    path: &Path,
    local_names: &mut BTreeSet<String>,
    remote_names: &mut BTreeSet<String>,
) {
    let Ok(contents) = fs::read_to_string(path) else {
        return;
    };
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('^') {
            continue;
        }
        let Some((_hash, refname)) = line.split_once(' ') else {
            continue;
        };
        classify_ref(refname, local_names, remote_names);
    }
}

fn collect_loose_refs(
    refs_dir: &Path,
    prefix: &str,
    depth: usize,
    local_names: &mut BTreeSet<String>,
    remote_names: &mut BTreeSet<String>,
) {
    if depth > MAX_REF_DIR_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(refs_dir) else {
        return;
    };
    for entry in entries.take(MAX_GIT_BRANCHES * 2).flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let Some(name) = entry.file_name().to_str().map(ToOwned::to_owned) else {
            continue;
        };
        if file_type.is_dir() {
            let child_prefix = format!("{prefix}{name}/");
            collect_loose_refs(&path, &child_prefix, depth + 1, local_names, remote_names);
        } else if file_type.is_file() {
            let Ok(contents) = fs::read_to_string(&path) else {
                continue;
            };
            // Skip symbolic refs such as refs/remotes/origin/HEAD.
            if contents.trim().starts_with("ref:") {
                continue;
            }
            let refname = format!("refs/{prefix}{name}");
            classify_ref(&refname, local_names, remote_names);
        }
    }
}

fn classify_ref(
    refname: &str,
    local_names: &mut BTreeSet<String>,
    remote_names: &mut BTreeSet<String>,
) {
    if let Some(rest) = refname.strip_prefix("refs/heads/") {
        if let Some(name) = sanitize_local_ref(rest) {
            local_names.insert(name);
        }
    } else if let Some(rest) = refname.strip_prefix("refs/remotes/") {
        if rest.ends_with("/HEAD") {
            return;
        }
        if let Some(name) = sanitize_remote_ref(rest) {
            remote_names.insert(name);
        }
    }
}

fn sanitize_local_ref(raw: &str) -> Option<String> {
    let cleaned = sanitize_branch(raw);
    valid_branch_name(&cleaned).then_some(cleaned)
}

fn sanitize_remote_ref(raw: &str) -> Option<String> {
    let cleaned = sanitize_branch(raw);
    let (remote, local) = cleaned.split_once('/')?;
    if remote.is_empty()
        || local.is_empty()
        || !valid_branch_name(local)
        || !valid_remote_name(remote)
    {
        return None;
    }
    Some(cleaned)
}

fn valid_branch_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.starts_with('/')
        && !name.ends_with('/')
        && !name.contains("//")
        && !name.contains("..")
        && !name.contains('\\')
        && !name.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn valid_remote_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.contains("..")
        && !name.contains('\\')
        && !name.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Sanitizes a branch name for display (removes controls/bidi, bounds length).
pub fn sanitize_branch(raw: &str) -> String {
    raw.chars()
        .filter(|&c| !c.is_control() && !is_bidi(c))
        .take(MAX_GIT_BRANCH_NAME_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Validates a branch/ref name for safe command execution.
pub fn valid_git_branch_ref(name: &str) -> bool {
    let cleaned = sanitize_branch(name);
    cleaned == name && valid_remote_ref_or_local(name)
}

fn valid_remote_ref_or_local(name: &str) -> bool {
    if name.contains('/') {
        name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('-')
                && !part.contains("..")
                && !part.contains('\\')
                && !part.chars().any(|c| c.is_whitespace() || c.is_control())
        })
    } else {
        valid_branch_name(name)
    }
}

/// Builds a shell-safe command to switch/create a branch for `shell`.
///
/// Local branches run `git switch <branch>`. Remote branches switch to an
/// existing local branch with the same short name when present; otherwise
/// they create a tracking branch with `git switch -c <local> --track <remote>`.
pub fn git_switch_command(
    branch: &GitBranch,
    existing_local_names: &[String],
    shell: GitShellKind,
) -> Result<String, GitCommandError> {
    if !valid_git_branch_ref(&branch.name) || branch.name.starts_with('-') {
        return Err(GitCommandError::InvalidBranchName);
    }
    if branch.is_remote() {
        if !branch.local_name.is_empty()
            && existing_local_names
                .iter()
                .any(|name| name == &branch.local_name)
        {
            return Ok(format!(
                "git switch {}",
                quote_shell_arg(&branch.local_name, shell)?
            ));
        }
        if branch.local_name.is_empty() || !valid_git_branch_ref(&branch.local_name) {
            return Err(GitCommandError::NoLocalNameForRemote);
        }
        return Ok(format!(
            "git switch -c {} --track {}",
            quote_shell_arg(&branch.local_name, shell)?,
            quote_shell_arg(&branch.name, shell)?
        ));
    }
    Ok(format!(
        "git switch {}",
        quote_shell_arg(&branch.name, shell)?
    ))
}

/// Quotes one shell argument safely for the target shell family.
pub fn quote_shell_arg(arg: &str, shell: GitShellKind) -> Result<String, GitCommandError> {
    match shell {
        GitShellKind::Posix => Ok(format!("'{}'", arg.replace('\'', "'\\''"))),
        GitShellKind::PowerShell => Ok(format!("'{}'", arg.replace('\'', "''"))),
        GitShellKind::Cmd => {
            if arg
                .chars()
                .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | ':')))
            {
                return Err(GitCommandError::UnsupportedShellCharacters);
            }
            Ok(arg.to_owned())
        }
    }
}

fn is_bidi(c: char) -> bool {
    matches!(
        c,
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{061C}' | '\u{200E}' | '\u{200F}'
    )
}
