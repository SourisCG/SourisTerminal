//! WSL host/Linux path mapping and sanitization helpers.

use std::path::{Path, PathBuf};

use crate::policy::sanitize::sanitize_ui_text;

/// Sanitizes a WSL distribution name for display and UNC path construction.
pub fn sanitize_wsl_distro(raw: &str) -> Option<String> {
    let clean = sanitize_ui_text(raw.trim(), 64);
    if clean.is_empty()
        || clean == "."
        || clean == ".."
        || clean.chars().any(|c| matches!(c, '/' | '\\' | ':'))
    {
        return None;
    }
    Some(clean)
}

/// Sanitizes an absolute Linux path reported by WSL integration.
pub fn sanitize_wsl_linux_path(raw: &str) -> Option<String> {
    let clean = sanitize_ui_text(raw.trim(), 4096);
    if !clean.starts_with('/') {
        return None;
    }
    Some(clean)
}

/// Parses and sanitizes a colon-separated Linux `PATH` value from WSL metadata.
pub fn sanitize_wsl_path_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut total_chars = 0usize;
    for part in raw.split(':') {
        if out.len() >= 64 {
            break;
        }
        let Some(clean) = sanitize_wsl_linux_path(part) else {
            continue;
        };
        let chars = clean.chars().count();
        if total_chars + chars > 4096 {
            break;
        }
        total_chars += chars;
        out.push(clean);
    }
    out
}

/// Converts a Linux path inside a WSL distro into a Windows UNC host path
/// (`\\wsl.localhost\<distro>\...`) for host-side file/Git reads.
pub fn wsl_unc_from_linux(distro: &str, linux_path: &str) -> PathBuf {
    let trimmed = linux_path.trim_start_matches('/');
    let win_tail = trimmed.replace('/', "\\");
    if win_tail.is_empty() {
        PathBuf::from(format!(r"\\wsl.localhost\{distro}\"))
    } else {
        PathBuf::from(format!(r"\\wsl.localhost\{distro}\{win_tail}"))
    }
}

/// Parses a Windows WSL UNC path into `(distro, absolute Linux path)`.
pub fn wsl_linux_from_unc(path: &Path) -> Option<(String, String)> {
    let raw = path.to_str()?;
    let lower = raw.to_ascii_lowercase();
    let rest = if lower.starts_with(r"\\wsl.localhost\") {
        &raw[r"\\wsl.localhost\".len()..]
    } else if lower.starts_with(r"\\wsl$\") {
        &raw[r"\\wsl$\".len()..]
    } else {
        return None;
    };
    let (distro, tail) = rest.split_once('\\').unwrap_or((rest, ""));
    let distro = sanitize_wsl_distro(distro)?;
    let linux_tail = tail.replace('\\', "/");
    let linux_path = if linux_tail.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", linux_tail.trim_start_matches('/'))
    };
    Some((distro, linux_path))
}

/// Returns the host filesystem path to use for a shell-reported cwd: WSL Linux
/// paths map to UNC when a distro is known; other paths are returned unchanged.
pub fn host_path_for_cwd(cwd: &str, wsl_distro: Option<&str>) -> PathBuf {
    if let Some(distro) = wsl_distro
        && cwd.starts_with('/')
    {
        return wsl_unc_from_linux(distro, cwd);
    }
    PathBuf::from(cwd)
}

/// Maps a shell cwd to the path Git/host reads should use (UNC for WSL).
pub fn host_git_cwd(cwd: &str, wsl_distro: Option<&str>) -> String {
    host_path_for_cwd(cwd, wsl_distro)
        .to_string_lossy()
        .into_owned()
}
