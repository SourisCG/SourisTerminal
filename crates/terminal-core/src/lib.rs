//! Terminal emulation core for SourisTerminal.
//!
//! Wraps the VT state machine (`rio-vt`) behind [`engine::TerminalEngine`],
//! manages PTY sessions on dedicated threads, intercepts shell-integration
//! OSC markers, maintains the prompt state machine and command block model,
//! encodes full keyboard/mouse/paste input, and enforces VT security policies.

#![forbid(unsafe_code)]

pub mod blocks;
pub mod cmd_path;
pub mod engine;
pub mod input;
pub mod policy;
pub mod prompt;
pub mod protocol;
pub mod pty;
pub mod wsl;
