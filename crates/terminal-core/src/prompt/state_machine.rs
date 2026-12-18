//! Prompt state machine (`Raw` ↔ `PromptReady` → `Submitting` → `Running`).
//!
//! Hard TUI compatibility invariant: the custom line editor and completion
//! overlays are ONLY enabled when [`PromptStateMachine::editor_active`] returns
//! `true`, which strictly requires:
//! 1. State is `PromptReady` (between `OSC 133;B` and submission).
//! 2. Shell integration is active.
//! 3. Alternate screen buffer is NOT active.

use crate::engine::snapshot::CellSnapshot;
use crate::protocol::markers::{OscMarker, PrivateOscEvent};

/// Current lifecycle phase of the shell prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PromptState {
    /// No active prompt markers or alternate screen active; 100% raw PTY passthrough.
    #[default]
    Raw,
    /// `OSC 133;A` seen; shell is currently drawing its prompt before `133;B`.
    PromptRendering,
    /// `OSC 133;B` seen; shell is waiting for command input and custom editor may activate.
    PromptReady,
    /// Command was submitted by the custom editor; waiting for `OSC 133;C`.
    Submitting,
    /// `OSC 133;C` seen; command is actively running and input passes straight to PTY.
    Running,
}

/// Row span in the visible terminal grid masked by the custom block/editor header (A→C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiddenRegion {
    /// First row where the shell started drawing its prompt (`133;A`).
    pub start_row: usize,
    /// Inclusive end row up to where command output begins (`133;C` or current prompt end).
    pub end_row_inclusive: usize,
}

/// High-level transition emitted when the state machine processes a marker or action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptTransition {
    /// Prompt finished rendering; shell is ready for input.
    EnteredPromptReady {
        prompt_rows: Vec<Vec<CellSnapshot>>,
        continuation: bool,
    },
    /// Command execution started (`OSC 133;C`).
    CommandStarted {
        command_text: String,
        output_start_row: usize,
    },
    /// Command execution finished (`OSC 133;D`).
    CommandFinished { exit_code: Option<i32> },
    /// Working directory updated (`OSC 7`).
    CwdChanged(String),
    /// Entered raw TUI / alt-screen mode.
    EnteredRawMode,
}

/// Tracks shell-integration prompt markers, captured prompt cells, and A→C row masking.
#[derive(Debug, Clone, Default)]
pub struct PromptStateMachine {
    state: PromptState,
    integration_detected: bool,
    alt_screen: bool,
    continuation: bool,
    shell_flavor: Option<String>,
    wsl_distro: Option<String>,
    wsl_home: Option<String>,
    wsl_paths: Vec<String>,
    prompt_start_row: Option<usize>,
    prompt_end_row: Option<usize>,
    captured_prompt_rows: Vec<Vec<CellSnapshot>>,
    pending_submitted_command: Option<String>,
    hidden_region: Option<HiddenRegion>,
    cwd: Option<String>,
}

impl PromptStateMachine {
    /// Creates a new prompt state machine in [`PromptState::Raw`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current [`PromptState`].
    pub const fn state(&self) -> PromptState {
        self.state
    }

    /// Returns `true` if shell integration OSC 133 markers have been observed.
    pub const fn integration_detected(&self) -> bool {
        self.integration_detected
    }

    /// Returns `true` when the custom line editor and overlays are allowed to handle input.
    ///
    /// Strictly `false` in alt-screen, while running commands, during submission,
    /// or when shell integration is absent.
    pub const fn editor_active(&self) -> bool {
        matches!(self.state, PromptState::PromptReady)
            && self.integration_detected
            && !self.alt_screen
    }

    /// Returns `true` when the shell is currently requesting a continuation (PS2) prompt.
    pub const fn is_continuation(&self) -> bool {
        self.continuation
    }

    /// Returns the active hidden A→C row region that the UI masks behind its header.
    pub const fn hidden_region(&self) -> Option<HiddenRegion> {
        if self.alt_screen {
            return None;
        }
        self.hidden_region
    }

    /// Returns the styled prompt cells captured between `133;A` and `133;B`.
    pub fn captured_prompt_rows(&self) -> &[Vec<CellSnapshot>] {
        &self.captured_prompt_rows
    }

    /// Returns the last reported shell flavor from private OSC 7337, if any.
    pub fn shell_flavor(&self) -> Option<&str> {
        self.shell_flavor.as_deref()
    }

    /// Returns the last reported working directory, if any.
    pub fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// Returns the WSL distribution reported by integration metadata, if any.
    pub fn wsl_distro(&self) -> Option<&str> {
        self.wsl_distro.as_deref()
    }

    /// Returns the Linux `$HOME` reported by WSL integration metadata, if any.
    pub fn wsl_home(&self) -> Option<&str> {
        self.wsl_home.as_deref()
    }

    /// Returns the Linux `$PATH` entries reported by WSL integration metadata.
    pub fn wsl_paths(&self) -> &[String] {
        &self.wsl_paths
    }

    /// Updates the cached cwd for shells without OSC 7 (e.g. tracked `cmd.exe` cd).
    pub fn set_cwd(&mut self, cwd: String) {
        self.cwd = Some(cwd);
    }

    /// Updates the alternate-screen flag from the VT engine.
    pub fn set_alt_screen(&mut self, alt_screen: bool) -> Option<PromptTransition> {
        if self.alt_screen == alt_screen {
            return None;
        }
        self.alt_screen = alt_screen;
        if alt_screen {
            self.hidden_region = None;
            if self.state != PromptState::Running {
                self.state = PromptState::Raw;
            }
            return Some(PromptTransition::EnteredRawMode);
        }
        None
    }

    /// Marks that the user submitted a command from the custom line editor.
    pub fn begin_submit(&mut self, command: String) {
        if self.editor_active() {
            self.pending_submitted_command = Some(command);
            self.state = PromptState::Submitting;
        }
    }

    /// Handles local `Ctrl+C` cancellation while at the prompt.
    pub fn cancel_prompt(&mut self) {
        self.pending_submitted_command = None;
        self.continuation = false;
        if self.state == PromptState::Submitting {
            self.state = PromptState::PromptReady;
        }
    }

    /// Processes an [`OscMarker`] observed at `cursor_row`, optionally capturing
    /// prompt cells from `row_cells_provider` when `133;B` arrives.
    pub fn on_marker<F>(
        &mut self,
        marker: OscMarker,
        cursor_row: usize,
        mut row_cells_provider: F,
    ) -> Option<PromptTransition>
    where
        F: FnMut(usize) -> Vec<CellSnapshot>,
    {
        match marker {
            OscMarker::PromptStart => {
                self.integration_detected = true;
                self.prompt_start_row = Some(cursor_row);
                self.captured_prompt_rows.clear();
                self.hidden_region = Some(HiddenRegion {
                    start_row: cursor_row,
                    end_row_inclusive: cursor_row,
                });
                if !self.alt_screen {
                    self.state = PromptState::PromptRendering;
                }
                None
            }
            OscMarker::PromptEnd => {
                self.integration_detected = true;
                let start = self.prompt_start_row.unwrap_or(cursor_row).min(cursor_row);
                self.prompt_end_row = Some(cursor_row);
                let mut rows = Vec::with_capacity(cursor_row.saturating_sub(start) + 1);
                for r in start..=cursor_row {
                    rows.push(row_cells_provider(r));
                }
                self.captured_prompt_rows = rows.clone();
                self.hidden_region = Some(HiddenRegion {
                    start_row: start,
                    end_row_inclusive: cursor_row,
                });
                if !self.alt_screen {
                    self.state = PromptState::PromptReady;
                    Some(PromptTransition::EnteredPromptReady {
                        prompt_rows: rows,
                        continuation: self.continuation,
                    })
                } else {
                    None
                }
            }
            OscMarker::CommandStart { cmdline } => {
                self.integration_detected = true;
                self.continuation = false;
                let command_text = self
                    .pending_submitted_command
                    .take()
                    .or(cmdline)
                    .unwrap_or_default();
                let start = self.prompt_start_row.unwrap_or(cursor_row).min(cursor_row);
                // Mask A..C (rows strictly before output row, or prompt rows when C is on same line).
                let mask_end = cursor_row
                    .saturating_sub(1)
                    .max(self.prompt_end_row.unwrap_or(start));
                self.hidden_region = Some(HiddenRegion {
                    start_row: start,
                    end_row_inclusive: mask_end,
                });
                self.state = PromptState::Running;
                Some(PromptTransition::CommandStarted {
                    command_text,
                    output_start_row: cursor_row,
                })
            }
            OscMarker::CommandFinished { exit_code } => {
                self.integration_detected = true;
                self.pending_submitted_command = None;
                self.continuation = false;
                self.state = PromptState::Raw;
                Some(PromptTransition::CommandFinished { exit_code })
            }
            OscMarker::CurrentDirectory(cwd) => {
                self.cwd = Some(cwd.clone());
                Some(PromptTransition::CwdChanged(cwd))
            }
            OscMarker::Private(PrivateOscEvent::Continuation(active)) => {
                self.continuation = active;
                None
            }
            OscMarker::Private(PrivateOscEvent::ShellFlavor(flavor)) => {
                self.shell_flavor = Some(flavor);
                None
            }
            OscMarker::Private(PrivateOscEvent::WslDistro(distro)) => {
                self.wsl_distro = Some(distro);
                None
            }
            OscMarker::Private(PrivateOscEvent::WslHome(home)) => {
                self.wsl_home = Some(home);
                None
            }
            OscMarker::Private(PrivateOscEvent::WslPath(paths)) => {
                self.wsl_paths = paths;
                None
            }
            OscMarker::Private(PrivateOscEvent::Custom { .. }) => None,
        }
    }
}
