//! Untrusted metadata sanitization (titles, OSC 7 cwd, OSC 133;C cmdline, OSC 8 URLs).

/// Maximum character length allowed for sanitized window/tab titles.
pub const MAX_TITLE_CHARS: usize = 256;
/// Maximum character length allowed for sanitized working directories.
pub const MAX_CWD_CHARS: usize = 4096;
/// Maximum character length allowed for sanitized command lines.
pub const MAX_CMDLINE_CHARS: usize = 8192;

/// Strips ASCII/C1 control characters and Unicode bidirectional override characters,
/// then truncates to `max_chars`.
pub fn sanitize_ui_text(input: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(input.len().min(max_chars));
    let mut count = 0;
    for ch in input.chars() {
        if count >= max_chars {
            break;
        }
        if is_dangerous_control_or_bidi(ch) {
            continue;
        }
        out.push(ch);
        count += 1;
    }
    out
}

/// Sanitizes an untrusted OSC 0/2 window title for safe UI display.
pub fn sanitize_title(raw: &str) -> String {
    sanitize_ui_text(raw, MAX_TITLE_CHARS)
}

/// Sanitizes an untrusted OSC 133;C command-line payload for block header display.
pub fn sanitize_cmdline(raw: &str) -> String {
    sanitize_ui_text(raw, MAX_CMDLINE_CHARS)
}

/// Safely percent-decodes and sanitizes an OSC 7 `file://host/path` URI or raw path.
pub fn sanitize_cwd(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path_part = if let Some(rest) = trimmed.strip_prefix("file://") {
        // Skip host component up to the first '/'.
        let slash = rest.find('/')?;
        &rest[slash..]
    } else {
        trimmed
    };
    let decoded = percent_decode_utf8(path_part);
    let normalized = normalize_windows_file_uri_path(&decoded);
    let clean = sanitize_ui_text(normalized, MAX_CWD_CHARS);
    if clean.is_empty() { None } else { Some(clean) }
}

/// Converts the path suffix of Windows `file:///C:/...` and
/// `file://localhost/C:/...` URIs from `/C:/...` to `C:/...`.
fn normalize_windows_file_uri_path(path: &str) -> &str {
    let bytes = path.as_bytes();
    if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
        &path[1..]
    } else {
        path
    }
}

/// Policy decision for opening an OSC 8 hyperlink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HyperlinkDecision {
    /// Allowed after explicit user click.
    AllowOnClick,
    /// Allowed only after explicit user click AND confirmation prompt.
    RequireConfirmation,
    /// Rejected because the URL scheme is not in the allowlist.
    Deny,
}

/// Validates an OSC 8 hyperlink URI against the strict scheme allowlist.
pub fn check_osc8_url(raw_url: &str) -> HyperlinkDecision {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.chars().any(is_dangerous_control_or_bidi) {
        return HyperlinkDecision::Deny;
    }
    let Some((scheme, rest)) = trimmed.split_once(':') else {
        return HyperlinkDecision::Deny;
    };
    if rest.is_empty() {
        return HyperlinkDecision::Deny;
    }
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => HyperlinkDecision::AllowOnClick,
        "file" => HyperlinkDecision::RequireConfirmation,
        _ => HyperlinkDecision::Deny,
    }
}

fn is_dangerous_control_or_bidi(ch: char) -> bool {
    if ch.is_control() {
        return true;
    }
    matches!(
        ch,
        '\u{202A}'..='\u{202E}' // LRE, RLE, PDF, LRO, RLO
            | '\u{2066}'..='\u{2069}' // LRI, RLI, FSI, PDI
            | '\u{061C}' // ALM
            | '\u{200E}'
            | '\u{200F}'
    )
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
