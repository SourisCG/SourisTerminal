//! Typed shell integration markers parsed from OSC 133, OSC 7, and private OSC 7337.

/// Private OSC identifier reserved for SourisTerminal metadata extensions.
pub const SOURIS_PRIVATE_OSC: u16 = 7337;

/// Structured event carried inside SourisTerminal's private OSC 7337 namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrivateOscEvent {
    /// Shell entered or exited a continuation (PS2) prompt.
    Continuation(bool),
    /// Shell identified its flavor (e.g. `bash`, `zsh`, `pwsh`, `powershell`, `cmd`).
    ShellFlavor(String),
    /// WSL distribution name reported by a WSL shell wrapper.
    WslDistro(String),
    /// Linux `$HOME` inside a WSL distribution.
    WslHome(String),
    /// Linux `$PATH` entries inside a WSL distribution.
    WslPath(Vec<String>),
    /// Additional key/value metadata.
    Custom { key: String, value: String },
}

/// Shell-integration marker extracted from the raw PTY byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OscMarker {
    /// `OSC 133;A` — Prompt start (shell is about to render prompt).
    PromptStart,
    /// `OSC 133;B` — Prompt end / command input start.
    PromptEnd,
    /// `OSC 133;C` — Pre-execution: command output begins, with optional cmdline.
    CommandStart { cmdline: Option<String> },
    /// `OSC 133;D[;exit_code]` — Command finished with optional exit status.
    CommandFinished { exit_code: Option<i32> },
    /// `OSC 7;file://host/path` — Current working directory update (sanitized).
    CurrentDirectory(String),
    /// `OSC 7337;...` — SourisTerminal private metadata extension.
    Private(PrivateOscEvent),
}
