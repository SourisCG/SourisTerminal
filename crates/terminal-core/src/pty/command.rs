//! PTY launch specification with standard terminal environment variables.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// Command specification used to spawn a child process inside a PTY.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PtyCommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub env: BTreeMap<String, String>,
    pub cols: u16,
    pub rows: u16,
}

impl PtyCommandSpec {
    /// Creates a command spec pre-populated with `TERM=xterm-256color`,
    /// `COLORTERM=truecolor`, and `TERM_PROGRAM=SourisTerminal`.
    pub fn new(program: impl Into<String>) -> Self {
        let mut env = BTreeMap::new();
        env.insert("TERM".to_owned(), "xterm-256color".to_owned());
        env.insert("COLORTERM".to_owned(), "truecolor".to_owned());
        env.insert("TERM_PROGRAM".to_owned(), "SourisTerminal".to_owned());
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env,
            cols: 80,
            rows: 24,
        }
    }

    /// Creates a command spec targeting the current platform's default interactive shell.
    pub fn default_shell() -> Self {
        #[cfg(target_os = "windows")]
        {
            if windows_path_has("pwsh.exe") {
                return Self::new("pwsh.exe");
            }
            if windows_path_has("powershell.exe") {
                return Self::new("powershell.exe");
            }
            let program = std::env::var("COMSPEC")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "cmd.exe".to_owned());
            Self::new(program)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let program = std::env::var("SHELL")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "/bin/bash".to_owned());
            Self::new(program)
        }
    }

    /// Appends command-line arguments.
    pub fn with_args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Sets the initial working directory.
    pub fn with_cwd(mut self, cwd: PathBuf) -> Self {
        self.cwd = Some(cwd);
        self
    }

    /// Sets an environment variable override for the spawned child.
    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    /// Sets initial PTY grid dimensions.
    pub fn with_size(mut self, cols: u16, rows: u16) -> Self {
        self.cols = cols.max(2);
        self.rows = rows.max(1);
        self
    }
}

#[cfg(target_os = "windows")]
fn windows_path_has(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(name).is_file()))
}
