//! Streaming byte-level OSC tap that extracts OSC 133, OSC 7, and OSC 7337
//! markers without interfering with the VT engine's own byte parsing.

use crate::policy::limits::MAX_OSC_PAYLOAD_BYTES;
use crate::policy::sanitize::{sanitize_cmdline, sanitize_cwd, sanitize_ui_text};
use crate::protocol::markers::{OscMarker, PrivateOscEvent, SOURIS_PRIVATE_OSC};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TapState {
    Ground,
    Escape,
    OscPayload,
    OscEscape,
}

/// Non-intrusive streaming scanner for shell-integration OSC sequences.
///
/// Feed the exact same PTY output chunks into `OscTap::feed` before (or
/// alongside) passing them untouched to `TerminalEngine::advance`.
#[derive(Debug, Clone)]
pub struct OscTap {
    state: TapState,
    buf: Vec<u8>,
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
            overflowed: false,
        }
    }

    /// Scans `bytes` and returns all complete OSC markers found, along with
    /// the byte offset inside `bytes` where each marker terminated.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<(usize, OscMarker)> {
        let mut out = Vec::new();
        for (idx, &b) in bytes.iter().enumerate() {
            match self.state {
                TapState::Ground => {
                    if b == 0x1b {
                        self.state = TapState::Escape;
                    } else if b == 0x9d {
                        // 8-bit C1 OSC introducer.
                        self.start_osc();
                    }
                }
                TapState::Escape => {
                    if b == b']' {
                        self.start_osc();
                    } else if b == 0x1b {
                        self.state = TapState::Escape;
                    } else {
                        self.state = TapState::Ground;
                    }
                }
                TapState::OscPayload => match b {
                    0x07 | 0x9c => {
                        if let Some(marker) = self.finish_osc() {
                            out.push((idx + 1, marker));
                        }
                        self.state = TapState::Ground;
                    }
                    0x1b => {
                        self.state = TapState::OscEscape;
                    }
                    0x18 | 0x1a => {
                        // CAN / SUB abort escape sequence.
                        self.buf.clear();
                        self.overflowed = false;
                        self.state = TapState::Ground;
                    }
                    _ => {
                        if !self.overflowed {
                            if self.buf.len() < MAX_OSC_PAYLOAD_BYTES {
                                self.buf.push(b);
                            } else {
                                self.overflowed = true;
                                self.buf.clear();
                            }
                        }
                    }
                },
                TapState::OscEscape => {
                    if b == b'\\' {
                        if let Some(marker) = self.finish_osc() {
                            out.push((idx + 1, marker));
                        }
                        self.state = TapState::Ground;
                    } else if b == b']' {
                        // New OSC started directly.
                        self.start_osc();
                    } else {
                        self.buf.clear();
                        self.overflowed = false;
                        self.state = TapState::Ground;
                    }
                }
            }
        }
        out
    }

    fn start_osc(&mut self) {
        self.buf.clear();
        self.overflowed = false;
        self.state = TapState::OscPayload;
    }

    fn finish_osc(&mut self) -> Option<OscMarker> {
        if self.overflowed {
            self.overflowed = false;
            self.buf.clear();
            return None;
        }
        let payload = std::str::from_utf8(&self.buf).ok()?.to_owned();
        self.buf.clear();
        parse_osc_payload(&payload)
    }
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
                // Support both `133;C;cmdline` and `133;C;cmdline=...`.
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
        _ if !clean_key.is_empty() => Some(OscMarker::Private(PrivateOscEvent::Custom {
            key: clean_key,
            value: clean_val,
        })),
        _ => None,
    }
}
