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
}
