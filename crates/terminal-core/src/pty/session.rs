//! Dedicated-thread PTY session driver built on `portable-pty` and `flume` (no `tokio`).
//!
//! Architecture:
//! - One dedicated OS reader thread reads raw bytes from the PTY master, runs the
//!   streaming [`OscTap`], advances the [`RioAdapter`] VT engine off the UI thread,
//!   updates the [`PromptStateMachine`] and [`CommandBlockList`], forwards VT query
//!   replies straight back to the PTY write queue, and signals a coalesced dirty bit.
//! - One dedicated OS writer thread drains the non-blocking `flume` write queue
//!   in bounded chunks so large pastes never stall the UI thread.
//! - Dropping [`PtySession`] cleanly closes channels, kills and reaps the child
//!   process, and joins worker threads without leaking file descriptors.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use flume::{Receiver, Sender};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::blocks::{BlockId, CommandBlock, CommandBlockList, git_branch_for_cwd};
use crate::cmd_path::resolve_cmd_cd_target;
use crate::engine::{GridSnapshot, RioAdapter, TerminalEngine};
use crate::input::paste::chunk_pty_write;
use crate::policy::clipboard::ClipboardPolicy;
use crate::policy::limits::ImageLimits;
use crate::prompt::{
    PasswordPrompt, PromptState, PromptStateMachine, PromptTransition, detect_password_prompt,
};
use crate::protocol::OscTap;
use crate::pty::command::PtyCommandSpec;
use crate::wsl::host_git_cwd;

/// High-level lifecycle state of a PTY session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtySessionState {
    Starting,
    Running,
    Exited(i32),
}

/// Errors produced while spawning or interacting with a PTY session.
#[derive(Debug, thiserror::Error)]
pub enum PtyError {
    #[error("failed to open PTY pair: {0}")]
    Open(String),
    #[error("failed to spawn child process `{program}`: {reason}")]
    Spawn { program: String, reason: String },
    #[error("failed to resize PTY: {0}")]
    Resize(String),
    #[error("failed to clone PTY reader/writer: {0}")]
    IoHandle(String),
    #[error("PTY write queue is closed")]
    WriteClosed,
}

/// Configuration for [`PtySession::spawn`].
#[derive(Debug, Clone)]
pub struct PtySessionConfig {
    pub scrollback_lines: usize,
    pub max_blocks: usize,
    pub clipboard_policy: ClipboardPolicy,
    pub image_limits: ImageLimits,
}

impl Default for PtySessionConfig {
    fn default() -> Self {
        Self {
            scrollback_lines: 10_000,
            max_blocks: 500,
            clipboard_policy: ClipboardPolicy::default(),
            image_limits: ImageLimits::default(),
        }
    }
}

/// Notification callback invoked (at most once per frame before reset) when new
/// terminal output, mode changes, or child exit occurs.
pub type WakeCallback = Arc<dyn Fn() + Send + Sync>;

struct SharedTerminalState {
    engine: RioAdapter,
    osc_tap: OscTap,
    prompt_sm: PromptStateMachine,
    blocks: CommandBlockList,
    active_block_abs_start: Option<usize>,
    active_block_last_capture: Option<Instant>,
    password_prompt: Option<PasswordPrompt>,
    password_suppressed: Option<(String, usize)>,
    seen_command_start: bool,
    git_branch: Option<String>,
    session_state: PtySessionState,
    executed_commands: Vec<String>,
}

/// Live terminal session backed by `portable-pty`, `rio-vt`, and dedicated I/O threads.
pub struct PtySession {
    shared: Arc<Mutex<SharedTerminalState>>,
    master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    write_tx: Sender<Vec<u8>>,
    dirty: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    wake: Option<WakeCallback>,
    reader_thread: Option<JoinHandle<()>>,
    writer_thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for PtySession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PtySession")
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

impl PtySession {
    /// Spawns a new child process inside a cross-platform PTY (`portable-pty`)
    /// with dedicated off-UI reader and writer threads.
    pub fn spawn(
        spec: PtyCommandSpec,
        config: PtySessionConfig,
        wake: Option<WakeCallback>,
    ) -> Result<Self, PtyError> {
        let pty_system = native_pty_system();
        let initial_cols = spec.cols.max(2);
        let initial_rows = spec.rows.max(1);

        let pair = pty_system
            .openpty(PtySize {
                rows: initial_rows,
                cols: initial_cols,
                pixel_width: initial_cols.saturating_mul(9),
                pixel_height: initial_rows.saturating_mul(18),
            })
            .map_err(|e| PtyError::Open(e.to_string()))?;

        let mut cmd = CommandBuilder::new(&spec.program);
        cmd.args(&spec.args);
        if let Some(cwd) = &spec.cwd {
            cmd.cwd(cwd);
        }
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }

        let child = pair.slave.spawn_command(cmd).map_err(|e| PtyError::Spawn {
            program: spec.program.clone(),
            reason: e.to_string(),
        })?;
        // Drop slave handle in parent immediately so EOF propagates properly when child exits.
        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| PtyError::IoHandle(e.to_string()))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| PtyError::IoHandle(e.to_string()))?;

        let mut engine = RioAdapter::with_policies(
            usize::from(initial_cols),
            usize::from(initial_rows),
            config.scrollback_lines,
            config.clipboard_policy,
            config.image_limits,
        );

        let initial_cwd = spec
            .cwd
            .as_deref()
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|| {
                std::env::current_dir()
                    .ok()
                    .map(|p| p.to_string_lossy().into_owned())
            });
        if let Some(cwd) = initial_cwd.as_deref() {
            engine.set_cwd(cwd);
        }
        let initial_wsl_distro = spec.env.get("SOURIS_WSL_DISTRO").cloned();
        let initial_branch = initial_cwd
            .as_deref()
            .and_then(|cwd| git_branch_for_cwd(&host_git_cwd(cwd, initial_wsl_distro.as_deref())));

        let shared = Arc::new(Mutex::new(SharedTerminalState {
            engine,
            osc_tap: OscTap::new(),
            prompt_sm: PromptStateMachine::new(),
            blocks: CommandBlockList::new(config.max_blocks),
            active_block_abs_start: None,
            active_block_last_capture: None,
            password_prompt: None,
            password_suppressed: None,
            seen_command_start: false,
            git_branch: initial_branch,
            session_state: PtySessionState::Running,
            executed_commands: Vec::new(),
        }));

        let master = Arc::new(Mutex::new(pair.master));
        let child = Arc::new(Mutex::new(child));
        let dirty = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (write_tx, write_rx) = flume::unbounded::<Vec<u8>>();

        let writer_thread = spawn_writer_thread(writer, write_rx, shutdown.clone());
        let reader_thread = spawn_reader_thread(
            reader,
            shared.clone(),
            child.clone(),
            write_tx.clone(),
            dirty.clone(),
            shutdown.clone(),
            wake.clone(),
        );

        Ok(Self {
            shared,
            master,
            child,
            write_tx,
            dirty,
            shutdown,
            wake,
            reader_thread: Some(reader_thread),
            writer_thread: Some(writer_thread),
        })
    }

    /// Enqueues bytes to be written asynchronously to the PTY in bounded chunks.
    pub fn write_bytes(&self, bytes: &[u8]) -> Result<(), PtyError> {
        if bytes.is_empty() {
            return Ok(());
        }
        for chunk in chunk_pty_write(bytes) {
            self.write_tx
                .send(chunk.to_vec())
                .map_err(|_| PtyError::WriteClosed)?;
        }
        Ok(())
    }

    /// Resizes both the VT engine (immediate visual reflow) and the underlying PTY.
    pub fn resize(
        &self,
        cols: usize,
        rows: usize,
        width_px: u16,
        height_px: u16,
    ) -> Result<(), PtyError> {
        let clamped_cols = cols.max(2) as u16;
        let clamped_rows = rows.max(1) as u16;
        {
            let mut st = self.shared.lock().expect("pty shared state lock poisoned");
            st.engine
                .resize_with_pixels(cols, rows, width_px, height_px);
        }
        self.mark_dirty();
        let master = self.master.lock().expect("pty master lock poisoned");
        master
            .resize(PtySize {
                rows: clamped_rows,
                cols: clamped_cols,
                pixel_width: width_px,
                pixel_height: height_px,
            })
            .map_err(|e| PtyError::Resize(e.to_string()))
    }

    /// Returns `true` if new terminal state has arrived since the last snapshot take.
    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::Acquire)
    }

    /// Takes a fresh [`GridSnapshot`] if dirty or always when `force` is true.
    ///
    /// Respects DEC 2026 synchronized output: while a sync update is open and not
    /// expired, callers can skip intermediate frames to prevent tearing.
    pub fn take_snapshot(&self, force: bool) -> Option<GridSnapshot> {
        let was_dirty = self.dirty.swap(false, Ordering::AcqRel);
        if !force && !was_dirty {
            return None;
        }
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.engine.expire_sync_output_if_needed();
        if !force && st.engine.is_synchronized_output() {
            // Leave dirty flag set so we paint as soon as sync closes or times out.
            self.dirty.store(true, Ordering::Release);
            return None;
        }
        let mut snap = st.engine.snapshot();
        if let Some(region) = st.prompt_sm.hidden_region() {
            for row in &mut snap.lines {
                if row.row_index >= region.start_row && row.row_index <= region.end_row_inclusive {
                    row.hidden_by_prompt_overlay = true;
                }
            }
        }
        Some(snap)
    }

    /// Returns the current lifecycle state of the child process.
    pub fn state(&self) -> PtySessionState {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .session_state
    }

    /// Returns the latest sanitized terminal title, if any.
    pub fn title(&self) -> Option<String> {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .engine
            .current_title()
    }

    /// Returns the latest sanitized working directory (OSC 7), if any.
    pub fn cwd(&self) -> Option<String> {
        let st = self.shared.lock().expect("pty shared state lock poisoned");
        st.prompt_sm
            .cwd()
            .map(ToOwned::to_owned)
            .or_else(|| st.engine.current_cwd())
    }

    /// Returns the current prompt state machine phase.
    pub fn prompt_state(&self) -> PromptState {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .prompt_sm
            .state()
    }

    /// Returns `true` when the custom Warp-style editor is permitted to handle input.
    pub fn editor_active(&self) -> bool {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .prompt_sm
            .editor_active()
    }

    /// Returns the current Git branch detected for this session's CWD.
    pub fn git_branch(&self) -> Option<String> {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .git_branch
            .clone()
    }

    /// Returns the active detected password prompt text, if any.
    pub fn password_prompt(&self) -> Option<String> {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .password_prompt
            .as_ref()
            .map(|p| p.text.clone())
    }

    /// Marks the currently displayed password prompt as submitted so it is not
    /// re-activated until the line changes or disappears.
    pub fn mark_password_submitted(&self) {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        if let Some(prompt) = st.password_prompt.take() {
            st.password_suppressed = Some((prompt.text, prompt.abs_row));
        }
    }

    /// Returns whether an `OSC 133;C` pre-execution marker has been observed.
    pub fn seen_command_start(&self) -> bool {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .seen_command_start
    }

    /// Returns whether shell integration markers have been observed.
    pub fn integration_detected(&self) -> bool {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .prompt_sm
            .integration_detected()
    }

    /// Marks the start of a command submission from the custom prompt editor.
    pub fn begin_editor_submit(&self, command: String) {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.prompt_sm.begin_submit(command);
        drop(st);
        self.mark_dirty();
    }

    /// Cancels an active local editor prompt (Ctrl+C).
    pub fn cancel_editor_prompt(&self) {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.prompt_sm.cancel_prompt();
        drop(st);
        self.mark_dirty();
    }

    /// Applies best-effort cached cwd tracking for plain `cmd.exe` `cd`/`chdir`
    /// submissions (which have no OSC 7/133;C integration).
    pub fn track_cmd_cwd_hint(&self, command: &str) {
        {
            let mut st = self.shared.lock().expect("pty shared state lock poisoned");
            let Some(current) = st
                .prompt_sm
                .cwd()
                .map(ToOwned::to_owned)
                .or_else(|| st.engine.current_cwd())
            else {
                return;
            };
            let Some(target) = resolve_cmd_cd_target(&current, command) else {
                return;
            };
            if !target.is_dir() {
                return;
            }
            let next = target.to_string_lossy().into_owned();
            st.git_branch = git_branch_for_cwd(&next);
            st.engine.set_cwd(&next);
            st.prompt_sm.set_cwd(next);
        }
        self.mark_dirty();
    }

    /// Drains newly executed commands (captured at `OSC 133;C`) for history recording.
    pub fn drain_executed_commands(&self) -> Vec<String> {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        std::mem::take(&mut st.executed_commands)
    }

    /// Drains permitted OSC 52 clipboard write requests so the UI can store them.
    pub fn drain_clipboard_writes(&self) -> Vec<String> {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.engine.drain_clipboard_writes()
    }

    /// Returns the number of OSC 52 clipboard read requests blocked by security policy.
    pub fn blocked_clipboard_reads(&self) -> u64 {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .engine
            .blocked_clipboard_reads()
    }

    /// Returns a cloned snapshot of recorded command blocks.
    pub fn blocks(&self) -> Vec<CommandBlock> {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .blocks
            .blocks()
            .to_vec()
    }

    /// Toggles collapsed state for a specific command block.
    pub fn toggle_block_collapsed(&self, id: BlockId) {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.blocks.toggle_collapsed(id);
    }

    /// Toggles bookmarked state for a specific command block.
    pub fn toggle_block_bookmark(&self, id: BlockId) {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.blocks.toggle_bookmark(id);
    }

    /// Clears all recorded command blocks in this session.
    pub fn clear_blocks(&self) {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.blocks.clear();
    }

    /// Returns the shell flavor reported by private `OSC 7337`, if any.
    pub fn shell_flavor(&self) -> Option<String> {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .prompt_sm
            .shell_flavor()
            .map(ToOwned::to_owned)
    }

    /// Returns the WSL distribution reported by private `OSC 7337`, if any.
    pub fn wsl_distro(&self) -> Option<String> {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .prompt_sm
            .wsl_distro()
            .map(ToOwned::to_owned)
    }

    /// Returns the Linux `$HOME` reported by WSL integration metadata, if any.
    pub fn wsl_home(&self) -> Option<String> {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .prompt_sm
            .wsl_home()
            .map(ToOwned::to_owned)
    }

    /// Returns the Linux `$PATH` entries reported by WSL integration metadata.
    pub fn wsl_paths(&self) -> Vec<String> {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .prompt_sm
            .wsl_paths()
            .to_vec()
    }

    /// Returns the captured prompt rows for the current `PromptReady` prompt.
    pub fn captured_prompt_rows(&self) -> Vec<Vec<crate::engine::CellSnapshot>> {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .prompt_sm
            .captured_prompt_rows()
            .to_vec()
    }

    /// Returns whether the prompt is currently in PS2 continuation mode.
    pub fn is_continuation(&self) -> bool {
        self.shared
            .lock()
            .expect("pty shared state lock poisoned")
            .prompt_sm
            .is_continuation()
    }

    /// Scrolls the terminal scrollback viewport by `delta` lines.
    pub fn scroll_display(&self, delta: i32) {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.engine.scroll_display(delta);
        drop(st);
        self.mark_dirty();
    }

    /// Scrolls the terminal back to the live bottom row.
    pub fn scroll_to_bottom(&self) {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.engine.scroll_to_bottom();
        drop(st);
        self.mark_dirty();
    }

    /// Clears saved scrollback history.
    pub fn clear_history(&self) {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.engine.clear_history();
        drop(st);
        self.mark_dirty();
    }

    fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Release);
        if let Some(cb) = &self.wake {
            cb();
        }
    }

    /// Updates theme RGB colors used for OSC 10/11/12 dynamic color queries.
    pub fn set_theme_rgb(&self, fg: (u8, u8, u8), bg: (u8, u8, u8), cursor: (u8, u8, u8)) {
        let mut st = self.shared.lock().expect("pty shared state lock poisoned");
        st.engine.set_theme_rgb(fg, bg, cursor);
    }

    /// Explicitly terminates the child process and shuts down I/O threads.
    pub fn shutdown(&mut self) {
        if self.shutdown.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
        // Drop master FD on shutdown? Keep lock short; thread handles exit when child closes.
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
        // Replace sender isn't needed before drop; writer exits on shutdown flag or channel close.
        let _ = self.write_tx.send(Vec::new());
        if let Some(handle) = self.writer_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn spawn_writer_thread(
    mut writer: Box<dyn Write + Send>,
    rx: Receiver<Vec<u8>>,
    shutdown: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("souris-pty-writer".to_owned())
        .spawn(move || {
            while let Ok(chunk) = rx.recv() {
                if shutdown.load(Ordering::Acquire) {
                    break;
                }
                if chunk.is_empty() {
                    continue;
                }
                if let Err(err) = writer.write_all(&chunk) {
                    tracing::debug!(error = %err, "PTY writer closed");
                    break;
                }
                let _ = writer.flush();
            }
        })
        .expect("failed to spawn PTY writer thread")
}

fn spawn_reader_thread(
    mut reader: Box<dyn Read + Send>,
    shared: Arc<Mutex<SharedTerminalState>>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    write_tx: Sender<Vec<u8>>,
    dirty: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    wake: Option<WakeCallback>,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("souris-pty-reader".to_owned())
        .spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let chunk = &buf[..n];
                        let replies = process_pty_chunk(&shared, chunk);
                        for reply in replies {
                            let _ = write_tx.send(reply);
                        }
                        dirty.store(true, Ordering::Release);
                        if let Some(cb) = &wake {
                            cb();
                        }
                    }
                    Err(err) => {
                        if !shutdown.load(Ordering::Acquire) {
                            tracing::debug!(error = %err, "PTY reader ended");
                        }
                        break;
                    }
                }
            }

            let exit_code = if let Ok(mut child) = child.lock() {
                child
                    .wait()
                    .map(|status| status.exit_code() as i32)
                    .unwrap_or(-1)
            } else {
                -1
            };

            {
                let mut st = shared.lock().expect("pty shared state lock poisoned");
                st.session_state = PtySessionState::Exited(exit_code);
                let (_, row) = st.engine.cursor_position();
                st.blocks.finish_active(Some(exit_code), row);
            }
            dirty.store(true, Ordering::Release);
            if let Some(cb) = &wake {
                cb();
            }
        })
        .expect("failed to spawn PTY reader thread")
}

fn process_pty_chunk(shared: &Arc<Mutex<SharedTerminalState>>, chunk: &[u8]) -> Vec<Vec<u8>> {
    let mut st = shared.lock().expect("pty shared state lock poisoned");
    let tap_out = st.osc_tap.feed_stream(chunk);

    let mut prev = 0;
    for (clean_offset, marker) in tap_out.markers {
        let offset = clean_offset.min(tap_out.clean.len());
        if offset > prev {
            st.engine.advance(&tap_out.clean[prev..offset]);
            prev = offset;
        }
        let alt = st.engine.is_alt_screen();
        st.prompt_sm.set_alt_screen(alt);
        let (_, cursor_row) = st.engine.cursor_position();
        let state_ref = &mut *st;
        let transition = state_ref.prompt_sm.on_marker(marker, cursor_row, |r| {
            state_ref.engine.capture_row_cells(r)
        });
        if let Some(tr) = transition {
            match tr {
                PromptTransition::CommandStarted {
                    command_text,
                    output_start_row,
                } => {
                    state_ref.seen_command_start = true;
                    let cwd = state_ref
                        .prompt_sm
                        .cwd()
                        .map(ToOwned::to_owned)
                        .or_else(|| state_ref.engine.current_cwd());
                    let prompt_rows = state_ref.prompt_sm.captured_prompt_rows().to_vec();
                    if !command_text.trim().is_empty() {
                        state_ref.executed_commands.push(command_text.clone());
                    }
                    state_ref.active_block_abs_start = Some(state_ref.engine.absolute_cursor_row());
                    state_ref.active_block_last_capture = None;
                    let wsl_distro = state_ref.prompt_sm.wsl_distro().map(ToOwned::to_owned);
                    if let Some(cwd_path) = cwd.as_deref() {
                        state_ref.git_branch =
                            git_branch_for_cwd(&host_git_cwd(cwd_path, wsl_distro.as_deref()));
                    }
                    state_ref
                        .blocks
                        .start_block(&command_text, cwd, prompt_rows, output_start_row);
                }
                PromptTransition::CommandFinished { exit_code } => {
                    state_ref.active_block_last_capture = None;
                    state_ref.password_prompt = None;
                    state_ref.password_suppressed = None;
                    // Commands such as `git switch`/`git checkout` can change HEAD
                    // without emitting OSC 7; refresh the branch as soon as the
                    // command finishes so the prompt pill stays accurate.
                    let cwd = state_ref
                        .prompt_sm
                        .cwd()
                        .map(ToOwned::to_owned)
                        .or_else(|| state_ref.engine.current_cwd());
                    let wsl_distro = state_ref.prompt_sm.wsl_distro().map(ToOwned::to_owned);
                    if let Some(cwd) = cwd.as_deref() {
                        state_ref.git_branch =
                            git_branch_for_cwd(&host_git_cwd(cwd, wsl_distro.as_deref()));
                    }
                    let (output_rows, truncated) =
                        if let Some(start_abs) = state_ref.active_block_abs_start.take() {
                            let (cursor_col, _) = state_ref.engine.cursor_position();
                            let cur_abs = state_ref.engine.absolute_cursor_row();
                            if cur_abs == start_abs && cursor_col == 0 {
                                (Vec::new(), 0)
                            } else {
                                let end_abs = if cursor_col > 0 {
                                    cur_abs
                                } else {
                                    cur_abs.saturating_sub(1)
                                };
                                state_ref
                                    .engine
                                    .capture_absolute_range(start_abs, end_abs, 2_000)
                            }
                        } else {
                            (Vec::new(), 0)
                        };
                    state_ref.blocks.finish_active_with_output(
                        exit_code,
                        cursor_row,
                        output_rows,
                        truncated,
                    );
                    if exit_code == Some(0)
                        && state_ref
                            .blocks
                            .latest()
                            .is_some_and(|b| matches!(b.command.trim(), "clear" | "cls"))
                    {
                        state_ref.blocks.clear();
                    }
                }
                PromptTransition::CwdChanged(cwd) => {
                    let wsl_distro = state_ref.prompt_sm.wsl_distro().map(ToOwned::to_owned);
                    state_ref.git_branch =
                        git_branch_for_cwd(&host_git_cwd(&cwd, wsl_distro.as_deref()));
                    state_ref.engine.set_cwd(&cwd);
                }
                PromptTransition::EnteredPromptReady { .. } | PromptTransition::EnteredRawMode => {}
            }
        }
    }

    if prev < tap_out.clean.len() {
        st.engine.advance(&tap_out.clean[prev..]);
    }

    let alt = st.engine.is_alt_screen();
    st.prompt_sm.set_alt_screen(alt);

    // Live-stream output rows + relative cursor for the running block (~60fps cap),
    // skipping partial DEC 2026 synchronized frames so animations stay tear-free.
    if let Some(start_abs) = st.active_block_abs_start
        && !st.engine.is_synchronized_output()
    {
        let now = Instant::now();
        let due = st
            .active_block_last_capture
            .is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_millis(16));
        if due {
            let (cursor_col, _) = st.engine.cursor_position();
            let cur_abs = st.engine.absolute_cursor_row();
            let (rows, truncated) = if cur_abs == start_abs && cursor_col == 0 {
                (Vec::new(), 0)
            } else {
                let end_abs = if cursor_col > 0 {
                    cur_abs
                } else {
                    cur_abs.saturating_sub(1)
                };
                st.engine.capture_absolute_range(start_abs, end_abs, 2_000)
            };
            let absolute_cursor = st.engine.cursor_snapshot_absolute();
            let effective_start = start_abs.saturating_add(truncated);
            let relative_cursor = crate::engine::CursorSnapshot {
                row: absolute_cursor.row.saturating_sub(effective_start),
                ..absolute_cursor
            };
            st.blocks
                .update_active_output_live(rows, truncated, Some(relative_cursor));
            st.active_block_last_capture = Some(now);
        }
    }

    update_password_prompt_state(&mut st);

    st.engine.drain_pty_replies()
}

fn update_password_prompt_state(st: &mut SharedTerminalState) {
    let alt_screen = st.engine.is_alt_screen();
    let editor_active = st.prompt_sm.editor_active();
    if alt_screen || editor_active {
        st.password_prompt = None;
        st.password_suppressed = None;
        return;
    }
    let (cursor_col, cursor_row) = st.engine.cursor_position();
    if cursor_col == 0 {
        st.password_prompt = None;
        st.password_suppressed = None;
        return;
    }
    let mut cells = st.engine.capture_row_cells(cursor_row);
    cells.truncate(cursor_col.saturating_add(1));
    let mut text = String::with_capacity(cells.len());
    for cell in cells {
        if cell.wide_spacer {
            continue;
        }
        text.push(cell.ch);
        for zw in cell.zerowidth {
            text.push(zw);
        }
    }
    match detect_password_prompt(&text) {
        Some(prompt_text) => {
            let abs_row = st.engine.absolute_cursor_row();
            let signature = (prompt_text.clone(), abs_row);
            if st.password_suppressed.as_ref() == Some(&signature) {
                st.password_prompt = None;
            } else {
                st.password_prompt = Some(PasswordPrompt {
                    text: prompt_text,
                    abs_row,
                });
            }
        }
        None => {
            st.password_prompt = None;
            st.password_suppressed = None;
        }
    }
}
