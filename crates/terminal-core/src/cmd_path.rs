//! Safe best-effort parsing of simple `cmd.exe` `cd`/`chdir` commands.
//!
//! `cmd.exe` has no pre-execution OSC hook, so the UI uses this helper to keep
//! the cached cwd in sync for plain `cd`/`chdir <dir>` submissions without
//! executing anything or evaluating environment variables.

use std::path::{Component, Path, PathBuf};

/// Resolves the target directory of a simple `cmd.exe` `cd`/`chdir` command.
/// Returns `None` for non-cd commands, bare `cd`, compound commands, unsupported
/// switches, or variable-expanded paths.
pub fn resolve_cmd_cd_target(current_cwd: &str, command: &str) -> Option<PathBuf> {
    let trimmed = command.trim();
    if trimmed.is_empty() || trimmed.contains(['\n', '\r']) {
        return None;
    }
    let (word, rest) = split_first_word(trimmed)?;
    let lower = word.to_ascii_lowercase();
    if lower != "cd" && lower != "chdir" {
        return None;
    }
    let mut rest = rest.trim();
    if rest.is_empty() || has_unquoted_operator(rest) {
        return None;
    }
    if let Some(after) = strip_drive_switch(rest) {
        rest = after.trim_start();
        if rest.is_empty() {
            return None;
        }
    }
    if rest.starts_with(['/', '-']) {
        return None;
    }
    let path_text = if rest.starts_with('"') {
        if rest.len() < 2 || !rest.ends_with('"') {
            return None;
        }
        let inner = &rest[1..rest.len() - 1];
        if inner.contains('"') {
            return None;
        }
        inner
    } else {
        if rest.contains('"') {
            return None;
        }
        rest
    };
    if path_text.is_empty()
        || path_text.contains('%')
        || path_text.contains('!')
        || path_text.contains('^')
    {
        return None;
    }
    if has_drive_relative_prefix(path_text) {
        return None;
    }

    let current = Path::new(current_cwd);
    let raw = Path::new(path_text);
    let target = if raw.is_absolute() {
        raw.to_path_buf()
    } else if path_text.starts_with(['\\', '/']) {
        rooted_on_current_drive(current, path_text)
    } else {
        current.join(raw)
    };
    Some(normalize_lexically(&target))
}

fn split_first_word(input: &str) -> Option<(&str, &str)> {
    let mut end = None;
    for (idx, ch) in input.char_indices() {
        if ch.is_whitespace() {
            end = Some(idx);
            break;
        }
    }
    match end {
        Some(idx) => Some((&input[..idx], &input[idx..])),
        None => Some((input, "")),
    }
}

fn has_unquoted_operator(input: &str) -> bool {
    let mut in_quotes = false;
    for ch in input.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if !in_quotes && matches!(ch, '&' | '|' | '<' | '>' | '(' | ')') {
            return true;
        }
    }
    in_quotes
}

fn strip_drive_switch(input: &str) -> Option<&str> {
    let bytes = input.as_bytes();
    if bytes.len() >= 2
        && (bytes[0] == b'/' || bytes[0] == b'-')
        && (bytes[1] == b'd' || bytes[1] == b'D')
    {
        let after = &input[2..];
        if after.is_empty() || after.starts_with(char::is_whitespace) {
            return Some(after);
        }
    }
    None
}

fn has_drive_relative_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes.len() == 2 || !matches!(bytes[2], b'\\' | b'/'))
}

fn rooted_on_current_drive(current: &Path, path: &str) -> PathBuf {
    let mut root = PathBuf::new();
    for component in current.components() {
        match component {
            Component::Prefix(prefix) => root.push(prefix.as_os_str()),
            Component::RootDir => {
                root.push(std::path::MAIN_SEPARATOR.to_string());
                break;
            }
            _ => break,
        }
    }
    let tail = path.trim_start_matches(['\\', '/']);
    if !tail.is_empty() {
        root.push(tail);
    }
    root
}

fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() && !out.has_root() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}
