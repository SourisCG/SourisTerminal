//! Shell detection, paste strategy classification, and platform defaults.

use std::path::Path;

use souris_terminal_core::input::paste::ShellPasteStrategy;

/// Supported target shells in SourisTerminal v1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShellKind {
    Bash,
    Zsh,
    Pwsh,
    WindowsPowerShell,
    Cmd,
    Wsl,
    Unknown,
}

impl ShellKind {
    /// Detects shell flavor from an executable path or basename.
    pub fn from_executable(program: &str) -> Self {
        let trimmed = program.trim();
        // Handle both Unix `/` and Windows `\` separators cleanly on any host OS.
        let basename = trimmed
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(trimmed)
            .to_ascii_lowercase();
        let stem = basename.strip_suffix(".exe").unwrap_or(&basename);
        match stem {
            "bash" => Self::Bash,
            "zsh" => Self::Zsh,
            "pwsh" => Self::Pwsh,
            "powershell" => Self::WindowsPowerShell,
            "cmd" => Self::Cmd,
            "wsl" => Self::Wsl,
            _ => Self::Unknown,
        }
    }

    /// Detects the platform's default interactive shell program and flavor.
    pub fn detect_default() -> (String, Self) {
        #[cfg(target_os = "windows")]
        {
            if find_on_path("pwsh.exe").is_some() {
                return ("pwsh.exe".to_owned(), Self::Pwsh);
            }
            if find_on_path("powershell.exe").is_some() {
                return ("powershell.exe".to_owned(), Self::WindowsPowerShell);
            }
            let comspec = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_owned());
            let kind = Self::from_executable(&comspec);
            (comspec, kind)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let program = std::env::var("SHELL")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "/bin/bash".to_owned());
            let kind = Self::from_executable(&program);
            (program, kind)
        }
    }

    /// Returns the multiline command submission strategy best suited for this shell.
    pub const fn paste_strategy(self) -> ShellPasteStrategy {
        match self {
            Self::Bash | Self::Zsh | Self::Pwsh | Self::Wsl => ShellPasteStrategy::BracketedPaste,
            Self::WindowsPowerShell => ShellPasteStrategy::PowerShell5Fallback,
            Self::Cmd => ShellPasteStrategy::CmdFallback,
            Self::Unknown => ShellPasteStrategy::BracketedPaste,
        }
    }

    /// Returns `true` if this shell supports native OSC 133 integration hooks
    /// (as opposed to `cmd.exe` best-effort prompt markers or unknown shells).
    pub const fn supports_full_integration(self) -> bool {
        matches!(
            self,
            Self::Bash | Self::Zsh | Self::Pwsh | Self::WindowsPowerShell | Self::Wsl
        )
    }
}

#[cfg(target_os = "windows")]
fn find_on_path(exe: &str) -> Option<std::path::PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Normalizes a WSL distro path (`\\wsl.localhost\<distro>\home\user`) into
/// an equivalent Linux path (`/home/user`) when possible.
pub fn wsl_unc_to_linux_path(path: &Path) -> Option<(String, String)> {
    let raw = path.to_str()?;
    let rest = raw
        .strip_prefix(r"\\wsl.localhost\")
        .or_else(|| raw.strip_prefix(r"\\wsl$\"))?;
    let mut parts = rest.splitn(2, '\\');
    let distro = parts.next()?.trim();
    if distro.is_empty() {
        return None;
    }
    let linux_tail = parts.next().unwrap_or("");
    let linux_path = format!("/{}", linux_tail.replace('\\', "/").trim_start_matches('/'));
    Some((distro.to_owned(), linux_path))
}
