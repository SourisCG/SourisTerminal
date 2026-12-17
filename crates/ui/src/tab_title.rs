//! Pure tab-title resolution from manual rename, OSC title, cwd folder, and default terminal name.

use std::path::Path;

use souris_terminal_core::policy::sanitize::sanitize_ui_text;

/// Maximum characters accepted for a user-entered manual tab title.
pub const MAX_TAB_TITLE_CHARS: usize = 64;

fn clean_title(input: &str) -> Option<String> {
    let cleaned = sanitize_ui_text(input.trim(), MAX_TAB_TITLE_CHARS);
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Normalizes a user-entered tab title; empty/blank input clears the manual title.
pub fn normalize_custom_tab_title(input: &str) -> Option<String> {
    clean_title(input)
}

fn same_directory(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

/// Resolves the visible tab title.
///
/// Priority: manual rename > OSC 0/2 title > cwd folder basename > default terminal name
/// (`Souris` by default; used for home/default folder or when cwd is unavailable).
pub fn resolve_tab_title(
    custom_title: Option<&str>,
    osc_title: Option<&str>,
    cwd: Option<&Path>,
    home_dir: Option<&Path>,
    default_name: &str,
) -> String {
    if let Some(title) = custom_title.and_then(clean_title) {
        return title;
    }
    if let Some(title) = osc_title.and_then(clean_title) {
        return title;
    }
    if let Some(cwd) = cwd {
        let is_home = home_dir.is_some_and(|home| same_directory(cwd, home));
        if !is_home {
            if let Some(name) = cwd.file_name().and_then(|name| name.to_str())
                && let Some(title) = clean_title(name)
            {
                return title;
            }
            if let Some(title) = clean_title(&cwd.to_string_lossy()) {
                return title;
            }
        }
    }
    clean_title(default_name).unwrap_or_else(|| "Souris".to_owned())
}
