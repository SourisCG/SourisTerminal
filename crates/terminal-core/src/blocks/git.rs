//! Lightweight Git branch detection from `.git/HEAD` without spawning `git`.

use std::fs;
use std::path::{Path, PathBuf};

/// Resolves the current Git branch (or a short detached hash) for `cwd`.
///
/// Reads `.git/HEAD` directly (including worktree/submodule `.git` pointer
/// files) while walking up at most 32 parent directories. Returns sanitized,
/// truncated text or `None` outside a repository.
pub fn git_branch_for_cwd(cwd: &str) -> Option<String> {
    let mut dir = PathBuf::from(cwd);
    for _ in 0..32 {
        let dot_git = dir.join(".git");
        if dot_git.is_dir() {
            let head = dot_git.join("HEAD");
            if let Some(branch) = read_head_file(&head) {
                return Some(branch);
            }
        } else if dot_git.is_file() {
            let contents = fs::read_to_string(&dot_git).ok()?;
            let gitdir = contents.trim().strip_prefix("gitdir:")?.trim();
            let gitdir_path = if Path::new(gitdir).is_absolute() {
                PathBuf::from(gitdir)
            } else {
                dir.join(gitdir)
            };
            let head = gitdir_path.join("HEAD");
            if let Some(branch) = read_head_file(&head) {
                return Some(branch);
            }
        }
        if !dir.pop() {
            break;
        }
    }
    None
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
    Some(sanitize_branch(&raw))
}

fn read_head_file(path: &Path) -> Option<String> {
    let contents = fs::read_to_string(path).ok()?;
    parse_git_head(&contents)
}

fn is_hex_hash(line: &str) -> bool {
    line.len() >= 7 && line.chars().all(|c| c.is_ascii_hexdigit())
}

fn sanitize_branch(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|&c| !c.is_control() && !is_bidi(c))
        .take(64)
        .collect();
    cleaned.trim().to_owned()
}

fn is_bidi(c: char) -> bool {
    matches!(
        c,
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{061C}' | '\u{200E}' | '\u{200F}'
    )
}
