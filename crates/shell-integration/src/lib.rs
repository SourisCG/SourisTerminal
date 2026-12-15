//! Non-invasive shell integration wrappers for `bash`, `zsh`, PowerShell 7 (`pwsh`),
//! Windows PowerShell 5.1, WSL, and best-effort `cmd.exe`.

#![forbid(unsafe_code)]

pub mod install;
pub mod scripts;
pub mod shell;

pub use install::{InstallError, IntegrationInstall, LaunchOptions};
pub use shell::ShellKind;
