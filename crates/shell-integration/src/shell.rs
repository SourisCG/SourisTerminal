//! Shell detection and classification (expanded in Phase 3).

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
        let base = std::path::Path::new(program)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(program)
            .to_ascii_lowercase();
        let trimmed = base.strip_suffix(".exe").unwrap_or(&base);
        match trimmed {
            "bash" => Self::Bash,
            "zsh" => Self::Zsh,
            "pwsh" => Self::Pwsh,
            "powershell" => Self::WindowsPowerShell,
            "cmd" => Self::Cmd,
            "wsl" => Self::Wsl,
            _ => Self::Unknown,
        }
    }
}
