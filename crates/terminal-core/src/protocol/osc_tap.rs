//! Streaming byte-level OSC tap that extracts OSC 133, OSC 7, and OSC 7337
//! markers without leaking them into the VT engine's own byte parser.

use crate::policy::limits::MAX_OSC_PAYLOAD_BYTES;
use crate::policy::sanitize::{sanitize_cmdline, sanitize_cwd, sanitize_ui_text};
use crate::protocol::markers::{OscMarker, PrivateOscEvent, SOURIS_PRIVATE_OSC};
use crate::wsl::{sanitize_wsl_distro, sanitize_wsl_linux_path, sanitize_wsl_path_list};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TapState {
    Ground,
    Escape,
    OscPayload,
    OscEscape,
}

/// Result of streaming a chunk through [`OscTap::feed_stream`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TapOutput {
    /// Bytes safe to pass to the VT engine (recognized shell-integration OSC
    /// sequences removed, unrelated OSC/CSI/plain bytes preserved verbatim).
    pub clean: Vec<u8>,
    /// Extracted markers paired with the offset in `clean` where each marker
    /// occurred. `usize` offsets are relative to `clean`.
    pub markers: Vec<(usize, OscMarker)>,
}

/// Non-intrusive streaming scanner for shell-integration OSC sequences.
#[derive(Debug, Clone)]
pub struct OscTap {
    state: TapState,
    /// Raw payload bytes buffered while classifying/parsing a marker sequence.
    buf: Vec<u8>,
    /// Original introducer bytes (`ESC ]` or 8-bit C1 `0x9d`).
    intro: Vec<u8>,
    /// `Some(true)` = known Souris marker OSC to strip; `Some(false)` = pass-through.
    classification: Option<bool>,
    overflowed: bool,
}

impl Default for OscTap {
    fn default() -> Self {
        Self::new()
    }
}

impl OscTap {
    /// Creates a fresh streaming OSC tap.
    pub fn new() -> Self {
        Self {
            state: TapState::Ground,
            buf: Vec::with_capacity(256),
            intro: Vec::with_capacity(4),
            classification: None,
            overflowed: false,
        }
    }

    /// Legacy scan API returning markers with their completion offset inside
    /// `bytes`. Prefer [`Self::feed_stream`] when feeding a VT engine.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<(usize, OscMarker)> {
        let mut clean = Vec::new();
        let mut markers = Vec::new();
        self.process(bytes, &mut clean, &mut markers);
        markers
            .into_iter()
            .map(|(_clean_offset, input_end, marker)| (input_end, marker))
            .collect()
    }

    /// Scans `bytes` and returns clean bytes for the VT engine plus markers
    /// positioned at the exact byte offset in the clean stream where they were
    /// found. Handles markers split across arbitrary chunk boundaries and strips
    /// our OSC dialogue before the engine sees it.
    pub fn feed_stream(&mut self, bytes: &[u8]) -> TapOutput {
        let mut out = TapOutput::default();
        let mut markers = Vec::new();
        self.process(bytes, &mut out.clean, &mut markers);
        out.markers = markers
            .into_iter()
            .map(|(clean_offset, _input_end, marker)| (clean_offset, marker))
            .collect();
        out
    }

    fn process(
        &mut self,
        bytes: &[u8],
        clean: &mut Vec<u8>,
        markers: &mut Vec<(usize, usize, OscMarker)>,
    ) {
        let mut idx = 0usize;
        while idx < bytes.len() {
            let b = bytes[idx];
            match self.state {
                TapState::Ground => {
                    if b == 0x1b {
                        self.state = TapState::Escape;
                    } else if b == 0x9d {
                        self.start_osc(vec![0x9d]);
                    } else {
                        clean.push(b);
                    }
                    idx += 1;
                }
                TapState::Escape => {
                    if b == b']' {
                        self.start_osc(vec![0x1b, b']']);
                        idx += 1;
                    } else if b == 0x1b {
                        clean.push(0x1b);
                        idx += 1;
                    } else {
                        clean.push(0x1b);
                        self.state = TapState::Ground;
                        // Reprocess `b` in Ground without advancing idx.
                    }
                }
                TapState::OscPayload => match b {
                    0x07 | 0x9c => {
                        self.finish_osc(&[b], clean, markers, idx + 1);
                        idx += 1;
                    }
                    0x1b => {
                        self.state = TapState::OscEscape;
                        idx += 1;
                    }
                    0x18 | 0x1a => {
                        if self.classification == Some(false) {
                            clean.push(b);
                        }
                        self.reset();
                        idx += 1;
                    }
                    _ => {
                        self.handle_payload_byte(b, clean);
                        idx += 1;
                    }
                },
                TapState::OscEscape => {
                    if b == b'\\' {
                        self.finish_osc(&[0x1b, b'\\'], clean, markers, idx + 1);
                        idx += 1;
                    } else if b == b']' {
                        if self.classification == Some(false) {
                            clean.push(0x1b);
                        }
                        self.start_osc(vec![0x1b, b']']);
                        idx += 1;
                    } else if b == 0x1b {
                        if self.classification == Some(false) {
                            clean.push(0x1b);
                        }
                        idx += 1;
                    } else {
                        if self.classification == Some(false) {
                            clean.push(0x1b);
                            self.state = TapState::Ground;
                            // Reprocess current byte as ground input.
                        } else {
                            self.reset();
                            idx += 1;
                        }
                    }
                }
            }
            if markers.len() > 1024 {
                break;
            }
        }
    }

    fn start_osc(&mut self, intro: Vec<u8>) {
        self.state = TapState::OscPayload;
        self.buf.clear();
        self.intro = intro;
        self.classification = None;
        self.overflowed = false;
    }

    fn reset(&mut self) {
        self.state = TapState::Ground;
        self.buf.clear();
        self.intro.clear();
        self.classification = None;
        self.overflowed = false;
    }

    fn handle_payload_byte(&mut self, b: u8, clean: &mut Vec<u8>) {
        match self.classification {
            Some(false) => clean.push(b),
            Some(true) => {
                if !self.overflowed {
                    if self.buf.len() < MAX_OSC_PAYLOAD_BYTES {
                        self.buf.push(b);
                    } else {
                        self.overflowed = true;
                        self.buf.clear();
                    }
                }
            }
            None => {
                self.buf.push(b);
                match classify_payload(&self.buf) {
                    Some(true) => {
                        self.classification = Some(true);
                    }
                    Some(false) => {
                        clean.extend_from_slice(&self.intro);
                        clean.extend_from_slice(&self.buf);
                        self.intro.clear();
                        self.buf.clear();
                        self.classification = Some(false);
                    }
                    None => {
                        if self.buf.len() > MAX_OSC_PAYLOAD_BYTES {
                            clean.extend_from_slice(&self.intro);
                            clean.extend_from_slice(&self.buf);
                            self.intro.clear();
                            self.buf.clear();
                            self.classification = Some(false);
                        }
                    }
                }
            }
        }
    }

    fn finish_osc(
        &mut self,
        terminator: &[u8],
        clean: &mut Vec<u8>,
        markers: &mut Vec<(usize, usize, OscMarker)>,
        input_end: usize,
    ) {
        match self.classification {
            Some(false) => {
                clean.extend_from_slice(terminator);
            }
            Some(true) => {
                if !self.overflowed
                    && let Ok(payload) = std::str::from_utf8(&self.buf)
                    && let Some(marker) = parse_osc_payload(payload)
                {
                    markers.push((clean.len(), input_end, marker));
                }
            }
            None => {
                // Very short OSC without a semicolon: classify now.
                let ours = classify_payload(&self.buf).unwrap_or(false);
                if ours {
                    if !self.overflowed
                        && let Ok(payload) = std::str::from_utf8(&self.buf)
                        && let Some(marker) = parse_osc_payload(payload)
                    {
                        markers.push((clean.len(), input_end, marker));
                    }
                } else {
                    clean.extend_from_slice(&self.intro);
                    clean.extend_from_slice(&self.buf);
                    clean.extend_from_slice(terminator);
                }
            }
        }
        self.reset();
    }
}

/// Classifies an OSC payload prefix: `Some(true)` for SourisTerminal marker
/// codes (133, 7, 7337), `Some(false)` for unrelated OSC sequences, `None`
/// while the numeric code is still incomplete.
fn classify_payload(buf: &[u8]) -> Option<bool> {
    if buf.is_empty() {
        return None;
    }
    let mut code: u32 = 0;
    let mut digits = 0usize;
    for &b in buf {
        if b == b';' {
            if digits == 0 {
                return Some(false);
            }
            return Some(code == 133 || code == 7 || code == SOURIS_PRIVATE_OSC as u32);
        }
        if !b.is_ascii_digit() {
            return Some(false);
        }
        digits += 1;
        if digits > 5 {
            return Some(false);
        }
        code = code * 10 + u32::from(b - b'0');
    }
    if digits >= 5 { Some(false) } else { None }
}

fn parse_osc_payload(payload: &str) -> Option<OscMarker> {
    let (code_str, rest) = payload.split_once(';')?;
    let code: u16 = code_str.parse().ok()?;
    match code {
        133 => parse_osc_133(rest),
        7 => sanitize_cwd(rest).map(OscMarker::CurrentDirectory),
        c if c == SOURIS_PRIVATE_OSC => parse_private_osc(rest),
        _ => None,
    }
}

fn parse_osc_133(rest: &str) -> Option<OscMarker> {
    let mut parts = rest.splitn(2, ';');
    let kind = parts.next()?;
    let param = parts.next();

    match kind {
        "A" => Some(OscMarker::PromptStart),
        "B" => Some(OscMarker::PromptEnd),
        "C" => {
            let cmdline = param.and_then(|p| {
                let raw = p.strip_prefix("cmdline=").unwrap_or(p);
                let clean = sanitize_cmdline(raw);
                if clean.is_empty() { None } else { Some(clean) }
            });
            Some(OscMarker::CommandStart { cmdline })
        }
        "D" => {
            let exit_code = param.and_then(|p| {
                let first = p.split(';').next().unwrap_or(p).trim();
                first.parse::<i32>().ok()
            });
            Some(OscMarker::CommandFinished { exit_code })
        }
        _ => None,
    }
}

fn parse_private_osc(rest: &str) -> Option<OscMarker> {
    let (key, val) = rest.split_once('=')?;
    let clean_key = sanitize_ui_text(key, 64);
    let clean_val = sanitize_ui_text(val, 256);
    match clean_key.as_str() {
        "ps2" | "continuation" => {
            let active = matches!(clean_val.as_str(), "1" | "true" | "yes");
            Some(OscMarker::Private(PrivateOscEvent::Continuation(active)))
        }
        "shell" => Some(OscMarker::Private(PrivateOscEvent::ShellFlavor(clean_val))),
        "wsl_distro" => sanitize_wsl_distro(&clean_val)
            .map(|distro| OscMarker::Private(PrivateOscEvent::WslDistro(distro))),
        "wsl_home" => sanitize_wsl_linux_path(val)
            .map(|home| OscMarker::Private(PrivateOscEvent::WslHome(home))),
        "wsl_path" => {
            let dirs = sanitize_wsl_path_list(val);
            if dirs.is_empty() {
                None
            } else {
                Some(OscMarker::Private(PrivateOscEvent::WslPath(dirs)))
            }
        }
        _ if !clean_key.is_empty() => Some(OscMarker::Private(PrivateOscEvent::Custom {
            key: clean_key,
            value: clean_val,
        })),
        _ => None,
    }
}
