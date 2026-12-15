//! Sanitized clipboard paste and per-shell multiline submission encoding.

use crate::policy::limits::PTY_PASTE_CHUNK_BYTES;

/// Target shell submission strategy for multiline commands from the custom editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellPasteStrategy {
    /// Wrap multiline text with bracketed paste (`ESC[200~ ... ESC[201~`) followed by `\r`.
    BracketedPaste,
    /// Windows PowerShell 5.1 fallback: normalize newlines with backtick continuation or raw `\n`+`\r`.
    PowerShell5Fallback,
    /// `cmd.exe` best-effort fallback: collapse multiline input with ` & ` separators.
    CmdFallback,
}

/// Sanitizes untrusted clipboard text before pasting into a PTY.
///
/// - Normalizes CRLF and lone LF to `\r` (or `\n` when bracketed).
/// - Strips dangerous C0/C1 control sequences and embedded bracketed-paste end
///   markers (`ESC[201~`) so untrusted clipboard data cannot break out of
///   bracketed paste mode and inject shell commands.
pub fn sanitize_paste(input: &str, bracketed: bool) -> String {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    // Defuse any embedded CSI 201~ or CSI 200~ attempts even before ESC stripping.
    let without_end_bracket = normalized
        .replace("\x1b[201~", "")
        .replace("\x1b[200~", "")
        .replace("\u{009b}201~", "")
        .replace("\u{009b}200~", "");

    let mut clean = String::with_capacity(without_end_bracket.len());
    for ch in without_end_bracket.chars() {
        match ch {
            '\n' => clean.push(if bracketed { '\n' } else { '\r' }),
            '\t' => clean.push('\t'),
            c if c.is_control() => {
                // Strip ESC (0x1b), NUL, BEL, BS, C1 controls, etc.
            }
            c => clean.push(c),
        }
    }
    clean
}

/// Encodes sanitized clipboard text into PTY wire bytes, wrapping in
/// `ESC[200~ ... ESC[201~` when `bracketed_paste_enabled` is true.
pub fn encode_paste(input: &str, bracketed_paste_enabled: bool) -> Vec<u8> {
    let clean = sanitize_paste(input, bracketed_paste_enabled);
    if bracketed_paste_enabled {
        let mut out = Vec::with_capacity(clean.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(clean.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        clean.into_bytes()
    }
}

/// Encodes a command from the custom line editor for submission to a shell.
pub fn encode_command_submission(
    command: &str,
    bracketed_paste_supported: bool,
    strategy: ShellPasteStrategy,
) -> Vec<u8> {
    let is_multiline = command.contains('\n') || command.contains('\r');
    if !is_multiline {
        let mut out = command.as_bytes().to_vec();
        out.push(b'\r');
        return out;
    }

    match strategy {
        ShellPasteStrategy::BracketedPaste if bracketed_paste_supported => {
            let mut out = encode_paste(command, true);
            out.push(b'\r');
            out
        }
        ShellPasteStrategy::PowerShell5Fallback | ShellPasteStrategy::BracketedPaste => {
            // Safe newline normalization when bracketed paste is unavailable (e.g. PS 5.1).
            let normalized = sanitize_paste(command, true);
            let mut out = normalized.replace('\n', "\r\n").into_bytes();
            out.push(b'\r');
            out
        }
        ShellPasteStrategy::CmdFallback => {
            let joined = command
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" & ");
            let mut out = joined.into_bytes();
            out.push(b'\r');
            out
        }
    }
}

/// Splits a large paste byte vector into bounded chunks so PTY writes never block UI.
pub fn chunk_pty_write(bytes: &[u8]) -> Vec<&[u8]> {
    if bytes.is_empty() {
        return Vec::new();
    }
    bytes.chunks(PTY_PASTE_CHUNK_BYTES).collect()
}
