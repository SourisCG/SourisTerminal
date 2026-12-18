//! Shell-aware completion context and spec applicability filtering.

/// Detected interactive shell flavor for a terminal pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ShellFlavor {
    /// Legacy/test context that allows every spec regardless of shell.
    #[default]
    Any,
    Bash,
    Zsh,
    Pwsh,
    WindowsPowerShell,
    Cmd,
    WslBash,
    WslZsh,
    WslUnknown,
    Unknown,
}

impl ShellFlavor {
    /// Lowercase canonical names accepted in spec `shells` lists.
    pub const fn spec_names(self) -> &'static [&'static str] {
        match self {
            Self::Any => &[],
            Self::Bash => &["bash"],
            Self::Zsh => &["zsh"],
            Self::Pwsh => &["pwsh", "powershell"],
            Self::WindowsPowerShell => &["powershell", "pwsh"],
            Self::Cmd => &["cmd"],
            Self::WslBash => &["bash", "wsl-bash", "wsl"],
            Self::WslZsh => &["zsh", "wsl-zsh", "wsl"],
            Self::WslUnknown => &["wsl"],
            Self::Unknown => &[],
        }
    }
}

/// Host/platform scope for a pane (WSL is distinct from native Windows/Linux).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ShellPlatform {
    /// Legacy/test context that allows every platform.
    #[default]
    Any,
    Linux,
    Windows,
    Wsl,
}

impl ShellPlatform {
    pub const fn spec_name(self) -> Option<&'static str> {
        match self {
            Self::Any => None,
            Self::Linux => Some("linux"),
            Self::Windows => Some("windows"),
            Self::Wsl => Some("wsl"),
        }
    }

    /// Canonical platform tags accepted by specs for this platform.
    /// WSL is Linux-compatible and also accepts explicit `wsl` specs.
    pub const fn spec_names(self) -> &'static [&'static str] {
        match self {
            Self::Any => &[],
            Self::Linux => &["linux"],
            Self::Windows => &["windows"],
            Self::Wsl => &["wsl", "linux"],
        }
    }
}

/// Per-pane detection result passed into completion queries so PowerShell-only
/// specs never leak into bash/zsh and cmd builtins never leak into PowerShell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShellContext {
    pub shell: ShellFlavor,
    pub platform: ShellPlatform,
}

/// Command-line parsing/quoting family for a pane shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ShellSyntax {
    /// POSIX shells (`bash`, `zsh`, WSL shells) and legacy shell-agnostic callers.
    #[default]
    Posix,
    /// PowerShell 7 (`pwsh`) and Windows PowerShell 5.1.
    PowerShell,
    /// `cmd.exe`.
    Cmd,
}

impl ShellContext {
    /// Context allowing every shell/platform (used by tests and legacy callers).
    pub const fn any() -> Self {
        Self {
            shell: ShellFlavor::Any,
            platform: ShellPlatform::Any,
        }
    }

    /// Returns the parsing/quoting family for this pane shell.
    pub const fn syntax(self) -> ShellSyntax {
        match self.shell {
            ShellFlavor::Pwsh | ShellFlavor::WindowsPowerShell => ShellSyntax::PowerShell,
            ShellFlavor::Cmd => ShellSyntax::Cmd,
            _ => ShellSyntax::Posix,
        }
    }

    /// Returns `true` when path completions should prefer Windows `\\`
    /// separators (native PowerShell/cmd panes, not Git Bash or WSL).
    pub const fn prefers_backslash_paths(self) -> bool {
        matches!(self.platform, ShellPlatform::Windows)
            && !matches!(
                self.shell,
                ShellFlavor::Bash
                    | ShellFlavor::Zsh
                    | ShellFlavor::WslBash
                    | ShellFlavor::WslZsh
                    | ShellFlavor::WslUnknown
            )
    }

    /// Returns true when a spec with the given `shells`/`platforms` restrictions
    /// applies to this context. Empty restriction lists mean shell/platform agnostic.
    pub fn allows(&self, shells: &[String], platforms: &[String]) -> bool {
        if self.shell != ShellFlavor::Any && !shells.is_empty() {
            let names = self.shell.spec_names();
            if !shells
                .iter()
                .any(|s| names.iter().any(|n| n.eq_ignore_ascii_case(s)))
            {
                return false;
            }
        }
        if self.platform != ShellPlatform::Any && !platforms.is_empty() {
            let names = self.platform.spec_names();
            if !platforms
                .iter()
                .any(|p| names.iter().any(|n| p.eq_ignore_ascii_case(n)))
            {
                return false;
            }
        }
        true
    }
}
