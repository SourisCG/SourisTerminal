//! Non-invasive shell integration wrappers for bash, zsh, PowerShell, WSL, and cmd.
//! Full implementation and live shell integration tests arrive in Phase 3.

#![forbid(unsafe_code)]

pub mod install;
pub mod scripts;
pub mod shell;
