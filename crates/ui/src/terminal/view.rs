//! Interactive GPUI `TerminalView` bound to a dedicated-thread [`PtySession`],
//! optional non-invasive shell integration, Warp-style command block header,
//! custom [`LineEditor`] strictly gated on `PromptReady`, persistent [`HistoryStore`],
//! and cancellable VSCode-style [`CompletionEngine`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, ClipboardItem, Context, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, Font, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton as GpuiMouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollDelta, ScrollEvent,
    ScrollHandle, SharedString, UTF16Selection, Window, anchored, deferred, div, point, prelude::*,
    px, size,
};
use souris_command_history::HistoryStore;
use souris_completion::{
    CompletionEngine, DEFAULT_COMPLETION_LIMIT, ShellContext, ShellFlavor, ShellPlatform,
    WslHostContext,
};
use souris_i18n::{I18n, MessageId};
use souris_line_editor::session_history::RecencyHistorySource;
use souris_line_editor::wrap::display_width;
use souris_line_editor::{LineEditor, VerticalDirection, VerticalKeyOutcome};
use souris_shell_integration::{IntegrationInstall, ShellKind};
use souris_terminal_core::blocks::{
    BlockId, BlockStatus, GitBranch, list_git_branches, natural_content_cols, resolve_git_repo,
};
use souris_terminal_core::engine::GridSnapshot;
use souris_terminal_core::input::key::{encode_focus_event, encode_key};
use souris_terminal_core::input::mouse::{
    MouseButton, MouseEventKind, MouseInput, encode_mouse, mouse_reporting_active,
};
use souris_terminal_core::input::paste::{
    ShellPasteStrategy, encode_command_submission, encode_paste,
};
use souris_terminal_core::prompt::PromptState;
use souris_terminal_core::pty::command::PtyCommandSpec;
use souris_terminal_core::pty::session::{PtySession, PtySessionConfig, PtySessionState};
use souris_terminal_core::wsl::host_path_for_cwd;

use crate::block_search::{BlockSearchState, SearchLineKind, render_block_search_bar};
use crate::blocks::header::{
    render_block_header, render_command_block_card, render_previous_session_card,
    render_session_separator, truncate_header_text,
};
use crate::blocks::selection::{
    StreamLineKey, StreamLineKind, StreamPoint, StreamSelection, command_display_text,
    extract_text as extract_stream_text, line_keys as stream_line_keys,
    select_line_at as stream_select_line_at, select_word_at as stream_select_word_at,
    selected_cols_for_key, selection_is_valid,
};
use crate::completion::ghost_text::compute_ghost_text;
use crate::completion::popup::{
    CompletionPopupState, MAX_POPUP_VISIBLE_ROWS, POPUP_CHROME_HEIGHT, POPUP_ITEM_HEIGHT,
    render_completion_popup, should_auto_open,
};
use crate::components::button::toolbar_button;
use crate::components::scrollbar::{compute_scrollbar_geometry, render_scrollbar};
use crate::components::tooltip::TooltipBubble;
use crate::context_menu::{ContextMenuAction, ContextMenuTarget, items_for_target};
use crate::editor::scroll::{
    MAX_COMPOSER_VISIBLE_ROWS, clamp_composer_scroll_offset, composer_row_at_content_y,
    ensure_composer_row_visible,
};
use crate::editor::view::{
    composer_wrap_cols, render_password_composer, render_prompt_composer, render_running_dock,
};
use crate::git_branch::{
    BranchPopupAnchor, BranchPopupState, anchor_from_bounds, branch_switch_command,
    compute_branch_popup_placement, git_shell_kind_for_pane, render_branch_popup,
};
use crate::history_config::HistorySettings;
use crate::history_search::{
    HISTORY_SEARCH_CHROME_HEIGHT, HISTORY_SEARCH_MAX_VISIBLE_ROWS, HISTORY_SEARCH_ROW_HEIGHT,
    HistorySearchState, autosuggest_suffix, render_history_search_popup,
};
use crate::keybindings::{AppAction, KeyStrokeSpec, Keymap};
use crate::layout::responsive::{PopupPlacementRequest, compute_popup_placement};
use crate::layout::responsive::{
    resize_settle_ready, scale_width_for_viewport, should_defer_pty_resize,
};
use crate::prompt::{PromptConfig, masked_password_parts};
use crate::session_log::{SessionJournal, SessionRecord};
use crate::terminal::grid_element::{
    BoundsObserver, GRID_PADDING_X, GRID_PADDING_Y, TerminalGridElement, ViewportInputObserver,
};
use crate::terminal::input::{
    convert_modifiers, convert_mouse_button, key_down_to_input, key_up_to_input,
};
use crate::terminal::layout::GridDimensions;
use crate::terminal::metrics::{
    CellMetrics, MAX_ZOOM, MIN_ZOOM, ZOOM_STEP, compute_block_output_scale, scale_cell_metrics,
};
use crate::terminal::selection::GridSelection;
use crate::terminal::text_cache::{GlyphRunCache, resolve_monospace_font};
use crate::theme::Theme;

type ObservedBounds = Rc<RefCell<Option<(Bounds<Pixels>, f32)>>>;

#[derive(Debug, Clone, Copy)]
struct ContextMenuState {
    target: ContextMenuTarget,
    position: Point<Pixels>,
}

#[derive(Clone)]
struct BlockRowCacheEntry {
    version: u64,
    natural_cols: usize,
    rows: Arc<Vec<Vec<souris_terminal_core::engine::CellSnapshot>>>,
}
type BlockRowCache = HashMap<BlockId, BlockRowCacheEntry>;

/// Bridges [`HistoryStore`] recency queries to [`LineEditor`]'s Up/Down navigation trait.
#[derive(Debug)]
pub struct PersistentRecencyAdapter<'a>(pub &'a HistoryStore);

impl RecencyHistorySource for PersistentRecencyAdapter<'_> {
    fn recent_commands(&self) -> Vec<String> {
        self.0.recent_commands(500)
    }
}

/// Events emitted by [`TerminalView`] to notify the tab host about metadata changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalEvent {
    /// The reported OSC 0/2 title or OSC 7 cwd changed.
    MetadataChanged,
}

/// Live terminal pane view owning a PTY session, shell integration guard,
/// custom prompt line editor, completion popup state, and GPU grid shaping cache.
pub struct TerminalView {
    session: Option<PtySession>,
    _integration_guard: Option<IntegrationInstall>,
    shell_program: String,
    wsl_distro_config: Option<String>,
    session_config: PtySessionConfig,
    shell_kind: ShellKind,
    spawn_error: Option<String>,
    osc52_denied_banner: bool,
    seen_blocked_osc52_reads: u64,
    snapshot: Arc<GridSnapshot>,
    editor: LineEditor,
    password_editor: LineEditor,
    password_prompt: Option<String>,
    history: Arc<HistoryStore>,
    session_journal: Arc<SessionJournal>,
    previous_session: Option<(i64, Vec<SessionRecord>)>,
    show_previous_session: bool,
    previous_session_dismissed: bool,
    last_recorded_block: Option<BlockId>,
    history_settings: HistorySettings,
    history_search: HistorySearchState,
    block_search: BlockSearchState,
    completion: Arc<CompletionEngine>,
    completion_popup: CompletionPopupState,
    keymap: Keymap,
    prompt_config: PromptConfig,
    theme: Theme,
    i18n: I18n,
    font_family: String,
    resolved_font_family: Option<String>,
    measured_advance_ratio: f32,
    base_font_size: f32,
    metrics: CellMetrics,
    grid_dims: GridDimensions,
    selection: Option<GridSelection>,
    selecting: bool,
    stream_selection: Option<StreamSelection>,
    stream_dragging: bool,
    stream_drag_anchor: Option<StreamPoint>,
    context_menu: Option<ContextMenuState>,
    git_branch_popup: BranchPopupState,
    branch_pill_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    composer_scroll_handle: ScrollHandle,
    composer_follow_state: Option<(usize, usize, usize, usize)>,
    composer_content_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    composer_drag_anchor: Option<usize>,
    composer_cols_cache: usize,
    composer_char_advance: f32,
    composer_first_prefix_width: f32,
    composer_row_pitch: f32,
    block_output_bounds: Rc<RefCell<HashMap<BlockId, Bounds<Pixels>>>>,
    block_command_bounds: Rc<RefCell<HashMap<BlockId, Bounds<Pixels>>>>,
    block_output_metrics: HashMap<BlockId, CellMetrics>,
    block_command_char_advance: f32,
    block_command_prefix_width: f32,
    focused: bool,
    focus_handle: FocusHandle,
    text_cache: Rc<RefCell<GlyphRunCache>>,
    last_bounds: ObservedBounds,
    last_pty_size: Option<(usize, usize)>,
    deferred_pty_resize: Option<(usize, usize)>,
    last_blocks_signature: Option<(usize, u64, u64, BlockStatus)>,
    resize_settle_requested_at: Option<Instant>,
    resize_settle_running: bool,
    last_viewport_width: Option<f32>,
    block_scroll_handle: ScrollHandle,
    last_stream_signature: (usize, usize),
    block_row_cache: BlockRowCache,
    composer_width: Rc<RefCell<Option<f32>>>,
    caret_visible: bool,
    caret_blink_running: bool,
    block_tick_active: bool,
    reported_title: Option<String>,
    reported_cwd: Option<String>,
}

impl std::fmt::Debug for TerminalView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalView")
            .field("shell_kind", &self.shell_kind)
            .field("grid_dims", &self.grid_dims)
            .field("focused", &self.focused)
            .finish_non_exhaustive()
    }
}

impl TerminalView {
    /// Spawns a new [`PtySession`] and starts an idle-free coalesced wakeup listener.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        spec: PtyCommandSpec,
        integration_guard: Option<IntegrationInstall>,
        session_config: PtySessionConfig,
        history: Arc<HistoryStore>,
        session_journal: Arc<SessionJournal>,
        show_previous_session: bool,
        history_settings: HistorySettings,
        completion: Arc<CompletionEngine>,
        keymap: Keymap,
        prompt_config: PromptConfig,
        theme: Theme,
        i18n: I18n,
        font_family: String,
        base_font_size: f32,
        wsl_distro: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let shell_program = spec.program.clone();
        let shell_kind = integration_guard.as_ref().map_or_else(
            || ShellKind::from_executable(&spec.program),
            IntegrationInstall::shell,
        );
        let metrics = CellMetrics::compute(base_font_size, 0.6, 1.25, 1.0, 1.0);
        let grid_dims = GridDimensions {
            cols: usize::from(spec.cols.max(2)),
            rows: usize::from(spec.rows.max(1)),
        };

        let (wake_tx, wake_rx) = flume::bounded::<()>(1);
        let wake_cb: souris_terminal_core::pty::session::WakeCallback = Arc::new(move || {
            let _ = wake_tx.try_send(());
        });

        let (session, spawn_error, initial_snapshot) =
            match PtySession::spawn(spec, session_config.clone(), Some(wake_cb)) {
                Ok(session) => {
                    apply_theme_rgb_to_session(&session, &theme);
                    let snap = session
                        .take_snapshot(true)
                        .expect("initial forced snapshot always returns");
                    (Some(session), None, Arc::new(snap))
                }
                Err(err) => (
                    None,
                    Some(err.to_string()),
                    Arc::new(empty_snapshot(grid_dims.cols, grid_dims.rows)),
                ),
            };

        cx.spawn(async move |this, cx| {
            while wake_rx.recv_async().await.is_ok() {
                let keep_alive = this.update(cx, |view, cx| {
                    view.refresh_from_session(cx);
                });
                if keep_alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        let reported_title = session.as_ref().and_then(PtySession::title);
        let reported_cwd = session.as_ref().and_then(PtySession::cwd);

        Self {
            session,
            _integration_guard: integration_guard,
            shell_program,
            wsl_distro_config: wsl_distro,
            session_config,
            shell_kind,
            spawn_error,
            osc52_denied_banner: false,
            seen_blocked_osc52_reads: 0,
            snapshot: initial_snapshot,
            editor: LineEditor::new(),
            password_editor: LineEditor::new(),
            password_prompt: None,
            previous_session: session_journal.previous_session(),
            session_journal,
            show_previous_session,
            previous_session_dismissed: false,
            last_recorded_block: None,
            history,
            history_settings: history_settings.sanitized(),
            history_search: HistorySearchState::default(),
            block_search: BlockSearchState::default(),
            completion,
            completion_popup: CompletionPopupState::default(),
            keymap,
            prompt_config,
            theme,
            i18n,
            font_family,
            resolved_font_family: None,
            measured_advance_ratio: 0.6,
            base_font_size,
            metrics,
            grid_dims,
            selection: None,
            selecting: false,
            stream_selection: None,
            stream_dragging: false,
            stream_drag_anchor: None,
            context_menu: None,
            git_branch_popup: BranchPopupState::default(),
            branch_pill_bounds: Rc::new(RefCell::new(None)),
            composer_scroll_handle: ScrollHandle::new(),
            composer_follow_state: None,
            composer_content_bounds: Rc::new(RefCell::new(None)),
            composer_drag_anchor: None,
            composer_cols_cache: 80,
            composer_char_advance: 8.4,
            composer_first_prefix_width: 20.4,
            composer_row_pitch: 25.0,
            block_output_bounds: Rc::new(RefCell::new(HashMap::new())),
            block_command_bounds: Rc::new(RefCell::new(HashMap::new())),
            block_output_metrics: HashMap::new(),
            block_command_char_advance: 8.4,
            block_command_prefix_width: 20.4,
            focused: true,
            focus_handle: cx.focus_handle(),
            text_cache: Rc::new(RefCell::new(GlyphRunCache::default())),
            last_bounds: Rc::new(RefCell::new(None)),
            last_pty_size: Some((grid_dims.cols, grid_dims.rows)),
            deferred_pty_resize: None,
            last_blocks_signature: None,
            resize_settle_requested_at: None,
            resize_settle_running: false,
            last_viewport_width: None,
            block_scroll_handle: ScrollHandle::new(),
            last_stream_signature: (0, 0),
            block_row_cache: HashMap::new(),
            composer_width: Rc::new(RefCell::new(None)),
            caret_visible: true,
            caret_blink_running: false,
            block_tick_active: false,
            reported_title,
            reported_cwd,
        }
    }

    /// Updates theme palette and clears the shaped glyph cache.
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if let Some(session) = &self.session {
            apply_theme_rgb_to_session(session, &theme);
        }
        self.theme = theme;
        self.text_cache.borrow_mut().clear();
        cx.notify();
    }

    /// Updates the SourisTerminal prompt identity used by the dock and blocks.
    pub fn set_prompt_config(&mut self, config: PromptConfig, cx: &mut Context<Self>) {
        self.prompt_config = config.sanitized();
        cx.notify();
    }

    /// Adjusts terminal zoom level (`+ZOOM_STEP`, `-ZOOM_STEP`, or reset to `1.0`).
    pub fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        let clamped = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if (clamped - self.metrics.zoom).abs() < f32::EPSILON {
            return;
        }
        self.metrics = CellMetrics::compute(
            self.base_font_size,
            self.measured_advance_ratio,
            1.25,
            self.metrics.scale_factor,
            clamped,
        );
        self.text_cache.borrow_mut().clear();
        self.sync_resize_from_bounds(cx);
        cx.notify();
    }

    /// Returns current grid dimensions `(cols, rows)`.
    pub const fn grid_dimensions(&self) -> GridDimensions {
        self.grid_dims
    }

    /// Returns current cell metrics (including zoom level).
    pub const fn metrics(&self) -> CellMetrics {
        self.metrics
    }

    /// Returns the last observed terminal/block-stream area size in logical pixels.
    pub fn terminal_area_size(&self) -> Option<(f32, f32)> {
        self.last_bounds
            .borrow()
            .map(|(bounds, _)| (f32::from(bounds.size.width), f32::from(bounds.size.height)))
    }

    /// Returns `true` if the pane is currently in alternate screen / raw TUI mode.
    pub fn is_alt_screen(&self) -> bool {
        self.snapshot.modes.alt_screen
    }

    /// Returns `true` when the custom Warp-style prompt editor is currently active.
    pub fn is_editor_active(&self) -> bool {
        self.session.as_ref().is_some_and(PtySession::editor_active)
            && !self.snapshot.modes.alt_screen
    }

    /// Returns `true` when the prompt composer/block surface owns keyboard and mouse input.
    pub fn is_prompt_surface_active(&self) -> bool {
        self.is_editor_active() || self.is_password_mode()
    }

    /// Returns `true` when a detected password prompt owns the composer card.
    pub fn is_password_mode(&self) -> bool {
        self.password_prompt.is_some() && !self.snapshot.modes.alt_screen
    }

    /// Returns `true` when the Warp-style block stream replaces the raw grid.
    pub fn is_block_stream_active(&self) -> bool {
        if self.snapshot.modes.alt_screen || !self.shell_kind.supports_full_integration() {
            return false;
        }
        let Some(session) = &self.session else {
            return false;
        };
        if !session.integration_detected() {
            return false;
        }
        let eager = matches!(
            self.shell_kind,
            ShellKind::Bash | ShellKind::Zsh | ShellKind::Pwsh | ShellKind::Wsl
        );
        let state = session.prompt_state();
        let has_blocks = !session.blocks().is_empty();
        if session.seen_command_start() || has_blocks {
            return true;
        }
        // Before the first C marker: bash/zsh/WSL/pwsh use the block stream
        // immediately; shells without a reliable pre-exec hook (PS 5.1 / cmd)
        // stay on the raw grid until a C marker is actually observed.
        eager && matches!(state, PromptState::PromptReady) && session.blocks().is_empty()
    }

    /// Detects the active shell/platform context for shell-aware completion filtering.
    fn completion_shell_context(&self) -> ShellContext {
        let flavor = self
            .session
            .as_ref()
            .and_then(PtySession::shell_flavor)
            .map(|f| f.to_ascii_lowercase());
        let flavor = flavor.as_deref();
        if matches!(self.shell_kind, ShellKind::Wsl) {
            let shell = match flavor {
                Some("zsh") => ShellFlavor::WslZsh,
                Some("bash") => ShellFlavor::WslBash,
                _ => ShellFlavor::WslUnknown,
            };
            return ShellContext {
                shell,
                platform: ShellPlatform::Wsl,
            };
        }
        let shell = match (flavor, self.shell_kind) {
            (Some("bash"), _) => ShellFlavor::Bash,
            (Some("zsh"), _) => ShellFlavor::Zsh,
            (Some("pwsh"), _) => ShellFlavor::Pwsh,
            (Some("powershell"), _) => ShellFlavor::WindowsPowerShell,
            (Some("cmd"), _) => ShellFlavor::Cmd,
            (_, ShellKind::Bash) => ShellFlavor::Bash,
            (_, ShellKind::Zsh) => ShellFlavor::Zsh,
            (_, ShellKind::Pwsh) => ShellFlavor::Pwsh,
            (_, ShellKind::WindowsPowerShell) => ShellFlavor::WindowsPowerShell,
            (_, ShellKind::Cmd) => ShellFlavor::Cmd,
            _ => ShellFlavor::Unknown,
        };
        let platform = if cfg!(target_os = "windows") {
            ShellPlatform::Windows
        } else {
            ShellPlatform::Linux
        };
        ShellContext { shell, platform }
    }

    /// Returns the prompt integration state for this pane, if a session exists.
    pub fn prompt_state(&self) -> Option<PromptState> {
        self.session.as_ref().map(PtySession::prompt_state)
    }

    /// Returns current PTY lifecycle state.
    pub fn session_state(&self) -> PtySessionState {
        self.session
            .as_ref()
            .map_or(PtySessionState::Exited(-1), PtySession::state)
    }

    /// Returns current sanitized terminal title if available.
    pub fn title(&self) -> Option<String> {
        self.session.as_ref().and_then(PtySession::title)
    }

    /// Returns the latest reported working directory for this pane, if any.
    pub fn cwd_path(&self) -> Option<std::path::PathBuf> {
        self.session
            .as_ref()
            .and_then(PtySession::cwd)
            .map(std::path::PathBuf::from)
    }

    /// Returns a host-accessible cwd for validation and Git reads (UNC for WSL).
    pub fn host_cwd_path(&self) -> Option<std::path::PathBuf> {
        let session = self.session.as_ref()?;
        let cwd = session.cwd()?;
        let distro = session.wsl_distro();
        Some(host_path_for_cwd(&cwd, distro.as_deref()))
    }

    /// Returns the Linux cwd for WSL panes, or `None` for non-WSL shells.
    pub fn wsl_cwd(&self) -> Option<String> {
        if matches!(self.shell_kind, ShellKind::Wsl) {
            self.session.as_ref().and_then(PtySession::cwd)
        } else {
            None
        }
    }

    /// Returns the WSL distribution reported by integration metadata, if any.
    pub fn wsl_distro(&self) -> Option<String> {
        self.session.as_ref().and_then(PtySession::wsl_distro)
    }

    /// Returns the detected shell flavor reported by shell integration (`bash`, `zsh`, etc.).
    pub fn shell_flavor(&self) -> Option<String> {
        self.session.as_ref().and_then(PtySession::shell_flavor)
    }

    /// Toggles collapsed state on a recorded Warp command block.
    pub fn toggle_block_collapsed(&mut self, id: BlockId, cx: &mut Context<Self>) {
        if let Some(session) = &self.session {
            session.toggle_block_collapsed(id);
            cx.notify();
        }
    }

    fn toggle_block_bookmark(&mut self, id: BlockId, cx: &mut Context<Self>) {
        if let Some(session) = &self.session {
            session.toggle_block_bookmark(id);
            cx.notify();
        }
    }

    fn rerun_block(&mut self, id: BlockId, cx: &mut Context<Self>) {
        if !self.is_editor_active() {
            return;
        }
        let command = self
            .session
            .as_ref()
            .and_then(|session| session.blocks().into_iter().find(|block| block.id == id))
            .map(|block| block.command);
        if let Some(command) = command
            && !command.trim().is_empty()
        {
            self.editor.clear();
            self.submit_command_text(command, cx);
        }
    }

    /// Copies active grid selection (or editor selection) to the OS clipboard.
    pub fn copy_selection(&self, cx: &mut Context<Self>) {
        if self.is_password_mode() {
            return;
        }
        if self.is_editor_active()
            && let Some(selected) = self.editor.selected_text()
        {
            cx.write_to_clipboard(ClipboardItem::new_string(selected.to_owned()));
            return;
        }
        if let Some(text) = self.stream_selection_plain_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            return;
        }
        if let Some(sel) = self.selection {
            let text = sel.extract_text(&self.snapshot);
            if !text.is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        }
    }

    /// Reads clipboard text, sanitizes it, and inserts into the prompt editor (when active)
    /// or writes sanitized bracketed paste bytes directly to the PTY.
    pub fn paste_from_clipboard(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let Some(text) = item.text() else {
            return;
        };
        self.caret_visible = true;
        if self.is_password_mode() {
            let clean: String = souris_terminal_core::input::paste::sanitize_paste(&text, true)
                .chars()
                .filter(|c| *c != '\n' && *c != '\r' && !c.is_control())
                .collect();
            self.password_editor.insert_str(&clean);
            cx.notify();
            return;
        }
        if self.is_editor_active() {
            let clean = souris_terminal_core::input::paste::sanitize_paste(&text, true);
            self.editor.insert_str(&clean);
            self.refresh_completions(false, cx);
            cx.notify();
            return;
        }
        if let Some(session) = &self.session {
            let encoded = encode_paste(&text, self.snapshot.modes.bracketed_paste);
            let _ = session.write_bytes(&encoded);
        }
    }

    /// Updates whether previous-session hints are shown in an empty stream.
    pub fn set_show_previous_session(&mut self, show: bool, cx: &mut Context<Self>) {
        self.show_previous_session = show;
        if show {
            self.previous_session_dismissed = false;
        }
        cx.notify();
    }

    fn use_previous_session_command(&mut self, command: String, cx: &mut Context<Self>) {
        if !self.is_editor_active() {
            return;
        }
        self.previous_session_dismissed = true;
        self.editor.replace_all(&command);
        self.completion_popup.dismiss();
        self.composer_follow_state = None;
        self.refresh_completions(false, cx);
        cx.notify();
    }

    fn dismiss_previous_session(&mut self, cx: &mut Context<Self>) {
        self.previous_session_dismissed = true;
        cx.notify();
    }

    fn dont_show_previous_session(&mut self, cx: &mut Context<Self>) {
        self.show_previous_session = false;
        self.previous_session_dismissed = true;
        cx.notify();
    }

    /// Replaces the prompt draft with `command` and focuses it for editing.
    pub fn insert_command_draft(&mut self, command: &str, cx: &mut Context<Self>) {
        if !self.is_editor_active() {
            return;
        }
        self.editor.replace_all(command);
        self.completion_popup.dismiss();
        self.composer_follow_state = None;
        self.refresh_completions(false, cx);
        cx.notify();
    }

    /// Updates live history behavior (autosuggest setting) for this pane.
    pub fn set_history_settings(&mut self, settings: HistorySettings, cx: &mut Context<Self>) {
        self.history_settings = settings.sanitized();
        if !self.history_settings.autosuggest {
            self.history_search.close();
        }
        cx.notify();
    }

    /// Restarts the shell session inside this pane after exit or spawn failure.
    pub fn restart_shell(&mut self, cx: &mut Context<Self>) {
        let restart_wsl_cwd = if matches!(self.shell_kind, ShellKind::Wsl) {
            self.session
                .as_ref()
                .and_then(PtySession::cwd)
                .or_else(|| Some("~".to_owned()))
        } else {
            None
        };
        let restart_cwd = if matches!(self.shell_kind, ShellKind::Wsl) {
            None
        } else {
            self.session
                .as_ref()
                .and_then(PtySession::cwd)
                .map(PathBuf::from)
                .filter(|path| path.is_dir())
        };
        if let Some(mut old) = self.session.take() {
            old.shutdown();
        }
        self.editor.clear();
        self.password_editor.clear();
        self.password_prompt = None;
        self.deferred_pty_resize = None;
        self.last_blocks_signature = None;
        self.completion_popup.dismiss();
        self.stream_selection = None;
        self.stream_dragging = false;
        self.stream_drag_anchor = None;
        self.context_menu = None;
        self.git_branch_popup.dismiss();
        self.composer_follow_state = None;
        self.composer_scroll_handle
            .set_offset(point(px(0.0), px(0.0)));
        self.osc52_denied_banner = false;
        self.seen_blocked_osc52_reads = 0;

        let launch_opts = souris_shell_integration::LaunchOptions {
            cwd: restart_cwd.clone(),
            wsl_distro: self.wsl_distro_config.clone(),
            wsl_cwd: restart_wsl_cwd.clone(),
            cols: self.grid_dims.cols.max(2) as u16,
            rows: self.grid_dims.rows.max(1) as u16,
            ..Default::default()
        };
        let (spec, guard) = match IntegrationInstall::prepare_command(
            &self.shell_program,
            &launch_opts,
        ) {
            Ok((spec, guard)) => (spec, Some(guard)),
            Err(err) => {
                tracing::warn!(error = %err, "shell integration unavailable on restart; using raw shell");
                let mut spec = PtyCommandSpec::new(&self.shell_program)
                    .with_size(launch_opts.cols, launch_opts.rows);
                if let Some(cwd) = &restart_cwd {
                    spec = spec.with_cwd(cwd.clone());
                }
                (spec, None)
            }
        };

        let (wake_tx, wake_rx) = flume::bounded::<()>(1);
        let wake_cb: souris_terminal_core::pty::session::WakeCallback = Arc::new(move || {
            let _ = wake_tx.try_send(());
        });

        match PtySession::spawn(spec, self.session_config.clone(), Some(wake_cb)) {
            Ok(session) => {
                apply_theme_rgb_to_session(&session, &self.theme);
                let snap = session
                    .take_snapshot(true)
                    .expect("initial forced snapshot always returns");
                self.last_pty_size = Some((
                    usize::from(launch_opts.cols.max(2)),
                    usize::from(launch_opts.rows.max(1)),
                ));
                self.session = Some(session);
                self._integration_guard = guard;
                self.spawn_error = None;
                self.snapshot = Arc::new(snap);
                cx.spawn(async move |this, cx| {
                    while wake_rx.recv_async().await.is_ok() {
                        let keep_alive = this.update(cx, |view, cx| {
                            view.refresh_from_session(cx);
                        });
                        if keep_alive.is_err() {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(err) => {
                self.spawn_error = Some(err.to_string());
                self._integration_guard = None;
            }
        }
        self.reported_title = self.session.as_ref().and_then(PtySession::title);
        self.reported_cwd = self.session.as_ref().and_then(PtySession::cwd);
        cx.emit(TerminalEvent::MetadataChanged);
        cx.notify();
    }

    fn refresh_from_session(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &self.session else {
            return;
        };

        for text in session.drain_clipboard_writes() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }

        let blocked_reads = session.blocked_clipboard_reads();
        if blocked_reads > self.seen_blocked_osc52_reads {
            self.seen_blocked_osc52_reads = blocked_reads;
            self.osc52_denied_banner = true;
        }

        // Record executed commands upon OSC 133;C (never on canceled prompts).
        for executed in session.drain_executed_commands() {
            self.editor.record_session_command(&executed);
            self.history.record(&executed);
        }

        let next_password = session.password_prompt();
        let entering_password = self.password_prompt.is_none() && next_password.is_some();
        if self.password_prompt != next_password {
            self.password_prompt = next_password;
            if self.password_prompt.is_some() {
                self.completion_popup.dismiss();
                self.selection = None;
                self.selecting = false;
                if entering_password || self.password_editor.text().is_empty() {
                    self.password_editor.clear();
                }
            } else {
                self.password_editor.clear();
            }
            cx.notify();
        }

        let blocks = session.blocks();
        if self.history_settings.enabled {
            let mut last_recorded = self.last_recorded_block.map(|id| id.0);
            for block in blocks.iter() {
                if matches!(block.status, BlockStatus::Running)
                    || last_recorded.is_some_and(|last| block.id.0 <= last)
                {
                    continue;
                }
                self.session_journal
                    .record(SessionRecord::from_block(block));
                last_recorded = Some(block.id.0);
            }
            if let Some(last) = last_recorded {
                self.last_recorded_block = Some(BlockId(last));
            }
        }
        let blocks_signature = blocks
            .last()
            .map_or((0, 0, 0, BlockStatus::CompletedUnknown), |b| {
                (blocks.len(), b.id.0, b.output_version, b.status)
            });
        let blocks_changed = self.last_blocks_signature != Some(blocks_signature);
        if let Some(snap) = session.take_snapshot(false) {
            let snapshot_changed = *self.snapshot != snap;
            if snapshot_changed {
                self.snapshot = Arc::new(snap);
                if self.snapshot.modes.alt_screen {
                    self.password_prompt = None;
                    self.password_editor.clear();
                }
                if !self.is_editor_active() {
                    self.completion_popup.dismiss();
                }
            }
            if snapshot_changed || blocks_changed {
                self.last_blocks_signature = Some(blocks_signature);
                cx.notify();
            }
        } else if blocks_changed {
            self.last_blocks_signature = Some(blocks_signature);
            cx.notify();
        }

        if self.git_branch_popup.open && !self.is_editor_active() {
            self.git_branch_popup.dismiss();
            cx.notify();
        }
        if self.history_search.open && !self.is_editor_active() {
            self.history_search.close();
            cx.notify();
        }

        let next_title = session.title();
        let next_cwd = session.cwd();
        if next_title != self.reported_title || next_cwd != self.reported_cwd {
            self.reported_title = next_title;
            self.reported_cwd = next_cwd;
            cx.emit(TerminalEvent::MetadataChanged);
        }
    }

    fn history_search_commands(&self) -> Vec<String> {
        let mut commands = self.history.recent_commands(500);
        for command in self.editor.session_history().entries() {
            if !commands.contains(command) {
                commands.push(command.clone());
            }
        }
        commands
    }

    fn history_autosuggest_ghost(&self) -> Option<String> {
        if !self.history_settings.autosuggest {
            return None;
        }
        let prefix = self.editor.text();
        if prefix.is_empty()
            || prefix.contains(['\n', '\r'])
            || self.editor.cursor_offset() != prefix.len()
            || self.editor.selection().is_some()
        {
            return None;
        }
        autosuggest_suffix(&self.history_search_commands(), prefix)
    }

    /// Opens the `Ctrl+R` history search overlay.
    pub fn open_history_search(&mut self, cx: &mut Context<Self>) {
        let commands = self.history_search_commands();
        self.history_search.open(&commands);
        self.completion_popup.dismiss();
        self.git_branch_popup.dismiss();
        self.context_menu = None;
        cx.notify();
    }

    fn update_history_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        let commands = self.history_search_commands();
        self.history_search.update_query(query, &commands);
        cx.notify();
    }

    fn accept_history_search_at(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(command) = self.history_search.matches.get(index).cloned() else {
            return;
        };
        self.history_search.close();
        self.editor.replace_all(&command);
        self.completion_popup.dismiss();
        self.composer_follow_state = None;
        self.refresh_completions(false, cx);
        cx.notify();
    }

    fn scroll_history_search(&mut self, delta_rows: i32, cx: &mut Context<Self>) {
        self.history_search.scroll_by(delta_rows);
        cx.notify();
    }

    fn close_history_search(&mut self, cx: &mut Context<Self>) {
        self.history_search.close();
        cx.notify();
    }

    fn prev_history_search(&mut self, cx: &mut Context<Self>) {
        self.history_search.select_prev();
        cx.notify();
    }

    fn next_history_search(&mut self, cx: &mut Context<Self>) {
        self.history_search.select_next();
        cx.notify();
    }

    fn close_block_search(&mut self, cx: &mut Context<Self>) {
        self.block_search.close();
        cx.notify();
    }

    fn prev_block_search_match(&mut self, cx: &mut Context<Self>) {
        self.block_search.select_prev();
        self.block_search_scroll_to_selected();
        cx.notify();
    }

    fn next_block_search_match(&mut self, cx: &mut Context<Self>) {
        self.block_search.select_next();
        self.block_search_scroll_to_selected();
        cx.notify();
    }

    fn block_search_scroll_to_selected(&self) {
        let Some(matched) = self.block_search.selected_match() else {
            return;
        };
        let Some(index) = self.session.as_ref().and_then(|session| {
            session
                .blocks()
                .iter()
                .position(|block| block.id == matched.block_id)
        }) else {
            return;
        };
        self.block_scroll_handle.scroll_to_top_of_item(index);
    }

    /// Opens the in-stream block search bar (`Ctrl+F`).
    pub fn open_find(&mut self, cx: &mut Context<Self>) {
        if !self.is_block_stream_active() {
            return;
        }
        self.block_search.open();
        self.completion_popup.dismiss();
        self.history_search.close();
        self.context_menu = None;
        cx.notify();
    }

    fn update_block_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        let blocks = self
            .session
            .as_ref()
            .map(PtySession::blocks)
            .unwrap_or_default();
        let max_cmd_chars = self.grid_dims.cols.saturating_sub(8).max(20);
        self.block_search
            .update_query(query, &blocks, max_cmd_chars);
        self.block_search_scroll_to_selected();
        cx.notify();
    }

    /// Clears all recorded command blocks in this pane.
    pub fn clear_blocks(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = &self.session {
            session.clear_blocks();
        }
        self.stream_selection = None;
        self.stream_dragging = false;
        self.stream_drag_anchor = None;
        self.block_search.close();
        self.block_row_cache.clear();
        self.last_blocks_signature = None;
        self.last_stream_signature = (0, 0);
        cx.notify();
    }

    /// Reruns the most recent command block in this pane when at the prompt.
    pub fn rerun_last_block(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self
            .session
            .as_ref()
            .and_then(|session| session.blocks().last().map(|block| block.id))
        else {
            return;
        };
        self.rerun_block(id, cx);
    }

    fn step_block(&mut self, delta: i32, cx: &mut Context<Self>) {
        let Some(session) = &self.session else {
            return;
        };
        let len = session.blocks().len();
        if len == 0 {
            return;
        }
        let current = self.block_scroll_handle.top_item().min(len - 1);
        let next = if delta >= 0 {
            (current + 1).min(len - 1)
        } else {
            current.saturating_sub(1)
        };
        self.block_scroll_handle.scroll_to_top_of_item(next);
        cx.notify();
    }

    fn submit_command_text(&mut self, cmd: String, cx: &mut Context<Self>) {
        self.history_search.close();
        self.completion_popup.dismiss();
        self.stream_selection = None;
        self.stream_dragging = false;
        self.stream_drag_anchor = None;
        self.context_menu = None;
        self.composer_follow_state = None;
        self.composer_scroll_handle
            .set_offset(point(px(0.0), px(0.0)));
        if !self.shell_kind.supports_full_integration() && !cmd.trim().is_empty() {
            self.editor.record_session_command(cmd.trim());
            self.history.record(cmd.trim());
        }
        self.apply_pending_pty_resize_before_input();
        if let Some(session) = &self.session {
            if matches!(self.shell_kind, ShellKind::Cmd) {
                session.track_cmd_cwd_hint(&cmd);
            }
            let strategy: ShellPasteStrategy = self.shell_kind.paste_strategy();
            let wire =
                encode_command_submission(&cmd, self.snapshot.modes.bracketed_paste, strategy);
            session.begin_editor_submit(cmd);
            let _ = session.write_bytes(&wire);
        }
        cx.notify();
    }

    fn refresh_completions(&mut self, explicit: bool, cx: &mut Context<Self>) {
        let text = self.editor.text().to_owned();
        let cursor = self.editor.cursor_offset();

        if text.is_empty() && !explicit {
            self.completion_popup.dismiss();
            return;
        }

        self.completion_popup.explicit_open = explicit;

        // 1. Instant zero-I/O in-memory path (history + JSON specs) for immediate ghost text.
        let shell = self.completion_shell_context();
        let fast =
            self.completion
                .query_in_memory_for(&text, cursor, DEFAULT_COMPLETION_LIMIT, shell);
        let auto_open = explicit || should_auto_open(&text, &fast.candidates);
        self.completion_popup.apply_response(fast, auto_open);

        // 2. Background cancellable query (adds filesystem paths + cached PATH executables).
        let cwd = self
            .session
            .as_ref()
            .and_then(PtySession::cwd)
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let wsl = if matches!(self.shell_kind, ShellKind::Wsl) {
            self.session.as_ref().and_then(|session| {
                let distro = session.wsl_distro()?;
                let home = session.wsl_home();
                let path_dirs = session.wsl_paths();
                WslHostContext::new(&distro, home.as_deref(), path_dirs)
            })
        } else {
            None
        };
        let (generation, rx) = self.completion.query_async_for_wsl(
            text.clone(),
            cursor,
            cwd,
            DEFAULT_COMPLETION_LIMIT,
            shell,
            wsl,
        );
        self.completion_popup.generation = generation;

        cx.spawn(async move |this, cx| {
            if let Ok(resp) = rx.recv_async().await {
                let _ = this.update(cx, |view, cx| {
                    if view.is_editor_active()
                        && resp.generation == view.completion_popup.generation
                    {
                        let open = view.completion_popup.explicit_open
                            || should_auto_open(&text, &resp.candidates);
                        view.completion_popup.apply_response(resp, open);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn scroll_completion_popup(&mut self, delta_rows: i32, cx: &mut Context<Self>) {
        let visible = self.completion_popup.visible_rows;
        self.completion_popup.scroll_by(delta_rows, visible);
        cx.notify();
    }

    fn accept_completion_at(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(cand) = self.completion_popup.candidates.get(index).cloned() {
            self.editor
                .replace_range(cand.replace_start, cand.replace_end, &cand.insert_text);
            self.completion_popup.dismiss();
            cx.notify();
        }
    }

    fn active_font_family(&self) -> &str {
        self.resolved_font_family
            .as_deref()
            .unwrap_or(&self.font_family)
    }

    fn ensure_font_resolved(&mut self, window: &Window) {
        if self.resolved_font_family.is_some() {
            return;
        }
        let available = window.text_system().all_font_names();
        let resolved = resolve_monospace_font(&self.font_family, &available);
        let font = Font {
            family: SharedString::from(resolved.clone()),
            ..Default::default()
        };
        let font_id = window.text_system().resolve_font(&font);
        if let Ok(adv) = window
            .text_system()
            .advance(font_id, px(self.base_font_size), '0')
        {
            let adv_px: f32 = adv.width.into();
            if adv_px > 0.0 && self.base_font_size > 0.0 {
                self.measured_advance_ratio = (adv_px / self.base_font_size).clamp(0.45, 0.85);
                self.metrics = CellMetrics::compute(
                    self.base_font_size,
                    self.measured_advance_ratio,
                    1.25,
                    self.metrics.scale_factor,
                    self.metrics.zoom,
                );
            }
        }
        self.resolved_font_family = Some(resolved);
        self.text_cache.borrow_mut().clear();
    }

    fn sync_resize_from_bounds(&mut self, cx: &mut Context<Self>) {
        let bounds_opt = *self.last_bounds.borrow();
        let Some((bounds, scale)) = bounds_opt else {
            return;
        };
        if (scale - self.metrics.scale_factor).abs() > 0.001 {
            self.metrics = CellMetrics::compute(
                self.base_font_size,
                self.measured_advance_ratio,
                1.25,
                scale,
                self.metrics.zoom,
            );
            self.text_cache.borrow_mut().clear();
            self.schedule_resize_settle(cx);
        }
        let width: f32 = bounds.size.width.into();
        let height: f32 = bounds.size.height.into();
        let next_dims = GridDimensions::from_viewport(
            width,
            height,
            GRID_PADDING_X,
            GRID_PADDING_Y,
            self.metrics,
        );
        if next_dims != self.grid_dims {
            self.grid_dims = next_dims;
            self.schedule_resize_settle(cx);
        }
    }

    fn apply_pty_resize(&self, cols: usize, rows: usize) {
        if let Some(session) = &self.session {
            let (w_px, h_px) = GridDimensions { cols, rows }.pixel_size(self.metrics);
            let _ = session.resize(cols, rows, w_px, h_px);
        }
    }

    fn current_layout_pty_dims(&mut self) -> Option<GridDimensions> {
        let (bounds, scale) = (*self.last_bounds.borrow())?;
        if (scale - self.metrics.scale_factor).abs() > 0.001 {
            self.metrics = CellMetrics::compute(
                self.base_font_size,
                self.measured_advance_ratio,
                1.25,
                scale,
                self.metrics.zoom,
            );
            self.text_cache.borrow_mut().clear();
        }
        let width: f32 = bounds.size.width.into();
        let height: f32 = bounds.size.height.into();
        Some(GridDimensions::from_viewport(
            width,
            height,
            GRID_PADDING_X,
            GRID_PADDING_Y,
            self.metrics,
        ))
    }

    fn apply_final_pty_resize(&mut self) {
        let Some(dims) = self.current_layout_pty_dims() else {
            return;
        };
        self.grid_dims = dims;
        let size = (dims.cols, dims.rows);
        if self.last_pty_size == Some(size) && self.deferred_pty_resize.is_none() {
            return;
        }
        if should_defer_pty_resize(self.is_editor_active(), self.is_block_stream_active()) {
            // At the prompt the PTY grid is hidden behind the block stream.
            // Defer the resize until just before the next command is submitted,
            // avoiding a wake-up + SIGWINCH prompt redraw right after a drag.
            self.deferred_pty_resize = Some(size);
            return;
        }
        self.deferred_pty_resize = None;
        if self.last_pty_size == Some(size) {
            return;
        }
        self.last_pty_size = Some(size);
        self.apply_pty_resize(dims.cols, dims.rows);
    }

    fn apply_pending_pty_resize_before_input(&mut self) {
        let dims = self.current_layout_pty_dims().unwrap_or(self.grid_dims);
        self.grid_dims = dims;
        let size = (dims.cols, dims.rows);
        self.deferred_pty_resize = None;
        if self.last_pty_size.is_some_and(|previous| previous == size) {
            return;
        }
        self.last_pty_size = Some(size);
        self.apply_pty_resize(dims.cols, dims.rows);
    }

    fn schedule_resize_settle(&mut self, cx: &mut Context<Self>) {
        self.resize_settle_requested_at = Some(Instant::now());
        if self.resize_settle_running {
            return;
        }
        self.resize_settle_running = true;
        cx.spawn(async move |this, cx| {
            loop {
                let timer = cx.background_executor().timer(Duration::from_millis(40));
                timer.await;
                let keep_going = this.update(cx, |view, _cx| {
                    let Some(requested) = view.resize_settle_requested_at else {
                        view.resize_settle_running = false;
                        return false;
                    };
                    if !resize_settle_ready(requested, Instant::now()) {
                        return true;
                    }
                    view.resize_settle_requested_at = None;
                    view.resize_settle_running = false;
                    view.apply_final_pty_resize();
                    false
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn ensure_running_block_tick(&mut self, cx: &mut Context<Self>) {
        if self.block_tick_active {
            return;
        }
        self.block_tick_active = true;
        cx.spawn(async move |this, cx| {
            loop {
                let timer = cx.background_executor().timer(Duration::from_millis(200));
                timer.await;
                let keep_going = this.update(cx, |view, cx| {
                    let running = view
                        .session
                        .as_ref()
                        .map(PtySession::blocks)
                        .unwrap_or_default()
                        .last()
                        .is_some_and(|block| {
                            matches!(
                                block.status,
                                souris_terminal_core::blocks::BlockStatus::Running
                            )
                        });
                    if !running {
                        view.block_tick_active = false;
                        return false;
                    }
                    cx.notify();
                    true
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn ensure_caret_blink(&mut self, cx: &mut Context<Self>) {
        let text_input_active =
            self.focused && (self.is_editor_active() || self.is_password_mode());
        if !text_input_active {
            self.caret_visible = true;
            return;
        }
        if self.caret_blink_running {
            return;
        }
        self.caret_blink_running = true;
        cx.spawn(async move |this, cx| {
            loop {
                let timer = cx.background_executor().timer(Duration::from_millis(530));
                timer.await;
                let keep_going = this.update(cx, |view, cx| {
                    let still_active =
                        view.focused && (view.is_editor_active() || view.is_password_mode());
                    if !still_active {
                        view.caret_blink_running = false;
                        view.caret_visible = true;
                        cx.notify();
                        return false;
                    }
                    view.caret_visible = !view.caret_visible;
                    cx.notify();
                    true
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = event.keystroke.modifiers;
        let normalized_context_key = KeyStrokeSpec::normalize_key(&event.keystroke.key);
        if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
            if normalized_context_key == "escape" {
                cx.stop_propagation();
                return;
            }
        }
        if self.block_search.open && !self.is_block_stream_active() {
            self.block_search.close();
        }
        if self.block_search.open && !self.is_password_mode() {
            let key = normalized_context_key.as_str();
            if key == "escape" || (mods.control && !mods.alt && key == "f") {
                self.block_search.close();
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if key == "enter" || key == "return" {
                if mods.shift {
                    self.block_search.select_prev();
                } else {
                    self.block_search.select_next();
                }
                self.block_search_scroll_to_selected();
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if key == "up" {
                self.block_search.select_prev();
                self.block_search_scroll_to_selected();
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if key == "down" {
                self.block_search.select_next();
                self.block_search_scroll_to_selected();
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if key == "backspace" {
                let mut query = self.block_search.query.clone();
                query.pop();
                self.update_block_search_query(query, cx);
                cx.stop_propagation();
                return;
            }
            if key == "space" && !mods.control && !mods.alt {
                let query = format!("{} ", self.block_search.query);
                self.update_block_search_query(query, cx);
                cx.stop_propagation();
                return;
            }
            if !mods.control && !mods.alt {
                let text = event
                    .keystroke
                    .key_char
                    .clone()
                    .or_else(|| {
                        let mut chars = event.keystroke.key.chars();
                        match (chars.next(), chars.next()) {
                            (Some(ch), None) if !ch.is_control() && ch != ' ' => {
                                Some(ch.to_string())
                            }
                            _ => None,
                        }
                    })
                    .filter(|text| !text.chars().any(char::is_control));
                if let Some(text) = text {
                    let query = format!("{}{}", self.block_search.query, text);
                    self.update_block_search_query(query, cx);
                }
            }
            cx.stop_propagation();
            return;
        }
        if self.git_branch_popup.open && self.is_editor_active() {
            let key = normalized_context_key.as_str();
            if key == "escape" {
                self.git_branch_popup.dismiss();
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if !mods.control && !mods.alt && !mods.platform {
                match key {
                    "enter" | "return" => {
                        if let Some(branch) = self.git_branch_popup.selected_branch().cloned() {
                            self.switch_to_git_branch(&branch, cx);
                        } else {
                            self.git_branch_popup.dismiss();
                            cx.notify();
                        }
                    }
                    "up" => {
                        self.git_branch_popup.select_prev();
                        cx.notify();
                    }
                    "down" => {
                        self.git_branch_popup.select_next();
                        cx.notify();
                    }
                    "backspace" => {
                        self.git_branch_popup.pop_filter_char();
                        cx.notify();
                    }
                    "space" => {
                        self.git_branch_popup.push_filter_char(' ');
                        cx.notify();
                    }
                    "tab" => {}
                    _ => {
                        let ch = event
                            .keystroke
                            .key_char
                            .as_deref()
                            .and_then(|text| {
                                let mut chars = text.chars();
                                match (chars.next(), chars.next()) {
                                    (Some(ch), None) if !ch.is_control() => Some(ch),
                                    _ => None,
                                }
                            })
                            .or_else(|| {
                                let mut chars = event.keystroke.key.chars();
                                match (chars.next(), chars.next()) {
                                    (Some(ch), None) if !ch.is_control() && ch != ' ' => Some(ch),
                                    _ => None,
                                }
                            });
                        if let Some(ch) = ch {
                            self.git_branch_popup.push_filter_char(ch);
                        }
                        cx.notify();
                    }
                }
                cx.stop_propagation();
                return;
            }
        }
        let stroke =
            KeyStrokeSpec::from_parts(mods.control, mods.shift, mods.alt, &event.keystroke.key);
        let editor_active = self.is_editor_active();
        let password_active = self.is_password_mode();
        let modal = editor_active || password_active;
        if let Some(action) = self.keymap.resolve(&stroke, !modal) {
            match action {
                AppAction::Copy => {
                    if !password_active {
                        self.copy_selection(cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                AppAction::Paste => {
                    self.paste_from_clipboard(cx);
                    cx.stop_propagation();
                    return;
                }
                AppAction::ZoomIn => {
                    self.set_zoom(self.metrics.zoom + ZOOM_STEP, cx);
                    cx.stop_propagation();
                    return;
                }
                AppAction::ZoomOut => {
                    self.set_zoom(self.metrics.zoom - ZOOM_STEP, cx);
                    cx.stop_propagation();
                    return;
                }
                AppAction::ZoomReset => {
                    self.set_zoom(1.0, cx);
                    cx.stop_propagation();
                    return;
                }
                AppAction::TriggerCompletion if editor_active => {
                    self.refresh_completions(true, cx);
                    cx.notify();
                    cx.stop_propagation();
                    return;
                }
                AppAction::FindBlocks if self.is_block_stream_active() => {
                    self.open_find(cx);
                    cx.stop_propagation();
                    return;
                }
                AppAction::HistorySearch if editor_active => {
                    self.open_history_search(cx);
                    cx.stop_propagation();
                    return;
                }
                AppAction::NextBlock if self.is_block_stream_active() => {
                    self.step_block(1, cx);
                    cx.stop_propagation();
                    return;
                }
                AppAction::PreviousBlock if self.is_block_stream_active() => {
                    self.step_block(-1, cx);
                    cx.stop_propagation();
                    return;
                }
                AppAction::ClearBlocks if self.is_block_stream_active() => {
                    self.clear_blocks(cx);
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
        }

        if editor_active || password_active {
            self.caret_visible = true;
        }
        if password_active {
            if self.handle_password_key_down(event, cx) {
                cx.stop_propagation();
            }
            return;
        }

        // Strict TUI invariant: custom editor & completion popup ONLY active in PromptReady.
        if editor_active {
            if self.handle_editor_key_down(event, cx) {
                cx.stop_propagation();
            }
            return;
        }

        // In the non-alt-screen block stream, Ctrl+C copies an active selection instead
        // of sending SIGINT to a running command. Raw/alternate-screen TUIs are untouched.
        if mods.control
            && !mods.alt
            && !mods.shift
            && KeyStrokeSpec::normalize_key(&event.keystroke.key) == "c"
            && !self.snapshot.modes.alt_screen
            && !self.is_password_mode()
            && self.stream_selection.is_some()
        {
            self.copy_selection(cx);
            cx.stop_propagation();
            return;
        }

        // Raw TUI / running-command / non-integrated passthrough mode.
        if self.snapshot.display_offset > 0
            && let Some(session) = &self.session
        {
            session.scroll_to_bottom();
        }
        self.selection = None;

        if let Some(input) = key_down_to_input(event)
            && let Some(bytes) = encode_key(&input, self.snapshot.modes)
        {
            if self.deferred_pty_resize.is_some() {
                self.apply_pending_pty_resize_before_input();
            }
            if let Some(session) = &self.session {
                let _ = session.write_bytes(&bytes);
            }
            cx.stop_propagation();
        }
    }

    fn submit_password(&mut self, cx: &mut Context<Self>) {
        let secret = self.password_editor.text().to_owned();
        if let Some(session) = &self.session {
            session.mark_password_submitted();
            let mut wire = secret.as_bytes().to_vec();
            wire.push(b'\r');
            let _ = session.write_bytes(&wire);
        }
        self.password_editor.clear();
        self.password_prompt = None;
        cx.notify();
    }

    fn handle_password_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let mods = event.keystroke.modifiers;
        let normalized = KeyStrokeSpec::normalize_key(&event.keystroke.key);
        let key = normalized.as_str();
        let shift = mods.shift;

        if mods.control && !mods.alt && !mods.shift && key == "c" {
            if let Some(session) = &self.session {
                session.mark_password_submitted();
                let _ = session.write_bytes(&[0x03]);
            }
            self.password_editor.clear();
            self.password_prompt = None;
            cx.notify();
            return true;
        }
        if mods.control && !mods.alt {
            match key {
                "u" if !shift => {
                    self.password_editor.kill_to_line_start();
                    cx.notify();
                    return true;
                }
                "w" if !shift => {
                    self.password_editor.delete_word_backward();
                    cx.notify();
                    return true;
                }
                "a" if !shift => {
                    self.password_editor.move_line_start(false);
                    cx.notify();
                    return true;
                }
                "e" if !shift => {
                    self.password_editor.move_line_end(false);
                    cx.notify();
                    return true;
                }
                "left" => {
                    self.password_editor.move_word_left(shift);
                    cx.notify();
                    return true;
                }
                "right" => {
                    self.password_editor.move_word_right(shift);
                    cx.notify();
                    return true;
                }
                _ => {}
            }
        }

        match key {
            "enter" | "return" => {
                self.submit_password(cx);
                true
            }
            "escape" => {
                self.password_editor.clear();
                cx.notify();
                true
            }
            "left" => {
                self.password_editor.move_left(shift);
                cx.notify();
                true
            }
            "right" => {
                self.password_editor.move_right(shift);
                cx.notify();
                true
            }
            "home" => {
                self.password_editor.move_line_start(shift);
                cx.notify();
                true
            }
            "end" => {
                self.password_editor.move_line_end(shift);
                cx.notify();
                true
            }
            "backspace" => {
                self.password_editor.backspace();
                cx.notify();
                true
            }
            "delete" => {
                self.password_editor.delete_forward();
                cx.notify();
                true
            }
            "space" if !mods.control && !mods.alt => {
                self.password_editor.insert_str(" ");
                cx.notify();
                true
            }
            _ => {
                let allow_text =
                    !mods.platform && ((!mods.control && !mods.alt) || (mods.control && mods.alt));
                if allow_text {
                    if let Some(text) = &event.keystroke.key_char
                        && !text.is_empty()
                    {
                        self.password_editor.insert_str(text);
                        cx.notify();
                        return true;
                    }
                    if !mods.control && !mods.alt {
                        let mut chars = key.chars();
                        if let (Some(ch), None) = (chars.next(), chars.next())
                            && !ch.is_control()
                        {
                            let inserted = if shift && ch.is_ascii_alphabetic() {
                                ch.to_ascii_uppercase()
                            } else {
                                ch
                            };
                            let mut buf = [0u8; 4];
                            self.password_editor
                                .insert_str(inserted.encode_utf8(&mut buf));
                            cx.notify();
                            return true;
                        }
                    }
                }
                true
            }
        }
    }

    fn render_git_branch_pill(&self, branch: &str, cx: &mut Context<Self>) -> AnyElement {
        let bounds_slot = Rc::clone(&self.branch_pill_bounds);
        let on_bounds: BoundsObserver = Rc::new(move |bounds, _scale| {
            *bounds_slot.borrow_mut() = Some(bounds);
        });
        let is_open = self.git_branch_popup.open;
        let switch_label = self.i18n.t(MessageId::GitBranchSwitchTitle);
        let pill_theme = self.theme.clone();
        div()
            .id("git-branch-pill")
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .px(px(6.0))
            .py(px(1.0))
            .rounded(px(5.0))
            .bg(if is_open {
                self.theme.selection
            } else {
                self.theme.surface_elevated
            })
            .text_color(if is_open {
                self.theme.foreground
            } else {
                self.theme.success
            })
            .cursor_pointer()
            .hover(|style| {
                style
                    .bg(self.theme.border)
                    .text_color(self.theme.foreground)
            })
            .on_mouse_down(
                GpuiMouseButton::Left,
                cx.listener(|view, _ev, window, cx| {
                    cx.stop_propagation();
                    window.focus(&view.focus_handle, cx);
                    view.toggle_git_branch_popup(cx);
                }),
            )
            .hoverable_tooltip(move |_window, cx| {
                cx.new(|_| TooltipBubble::new(&pill_theme, switch_label.clone(), None::<String>))
                    .into()
            })
            .tooltip_show_delay(Duration::from_millis(180))
            .child("⎇")
            .child(truncate_header_text(branch, 32))
            .child(
                div()
                    .text_size(px(9.0))
                    .text_color(self.theme.foreground_muted)
                    .child("▾"),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(ViewportInputObserver::new(Some(on_bounds), None)),
            )
            .into_any_element()
    }

    fn toggle_git_branch_popup(&mut self, cx: &mut Context<Self>) {
        if !self.is_editor_active() {
            return;
        }
        if self.git_branch_popup.open {
            self.git_branch_popup.dismiss();
            cx.notify();
            return;
        }
        self.completion_popup.dismiss();
        self.context_menu = None;
        let generation = self.git_branch_popup.open();
        let cwd = self
            .host_cwd_path()
            .or_else(|| std::env::current_dir().ok());
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let Some(cwd) = cwd else {
                return (generation, false, true, Vec::new());
            };
            let load_failed = !cwd.is_dir();
            let repo_found = !load_failed && resolve_git_repo(&cwd).is_some();
            let branches = if repo_found {
                list_git_branches(&cwd)
            } else {
                Vec::new()
            };
            (generation, repo_found, load_failed, branches)
        });
        cx.spawn(async move |this, cx| {
            let (generation, repo_found, load_failed, branches) = task.await;
            let _ = this.update(cx, |view, cx| {
                if view
                    .git_branch_popup
                    .apply_result(generation, repo_found, load_failed, branches)
                {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn dismiss_git_branch_popup(&mut self, cx: &mut Context<Self>) {
        if self.git_branch_popup.open {
            self.git_branch_popup.dismiss();
            cx.notify();
        }
    }

    fn prev_git_branch_popup(&mut self, cx: &mut Context<Self>) {
        self.git_branch_popup.select_prev();
        cx.notify();
    }

    fn next_git_branch_popup(&mut self, cx: &mut Context<Self>) {
        self.git_branch_popup.select_next();
        cx.notify();
    }

    fn scroll_git_branch_popup(&mut self, delta_rows: i32, cx: &mut Context<Self>) {
        self.git_branch_popup.scroll_by(delta_rows);
        cx.notify();
    }

    fn accept_git_branch_at(&mut self, branch_index: usize, cx: &mut Context<Self>) {
        let Some(branch) = self.git_branch_popup.branches.get(branch_index).cloned() else {
            return;
        };
        self.switch_to_git_branch(&branch, cx);
    }

    fn switch_to_git_branch(&mut self, branch: &GitBranch, cx: &mut Context<Self>) {
        if !self.is_editor_active() {
            self.git_branch_popup.dismiss();
            cx.notify();
            return;
        }
        let shell = git_shell_kind_for_pane(
            self.session
                .as_ref()
                .and_then(PtySession::shell_flavor)
                .as_deref(),
            self.shell_kind,
        );
        match branch_switch_command(branch, &self.git_branch_popup.branches, shell) {
            Ok(command) => {
                self.git_branch_popup.dismiss();
                self.completion_popup.dismiss();
                self.context_menu = None;
                self.apply_pending_pty_resize_before_input();
                if let Some(session) = &self.session {
                    let strategy = self.shell_kind.paste_strategy();
                    let wire = encode_command_submission(
                        &command,
                        self.snapshot.modes.bracketed_paste,
                        strategy,
                    );
                    session.begin_editor_submit(command);
                    let _ = session.write_bytes(&wire);
                }
                cx.notify();
            }
            Err(err) => {
                tracing::warn!(error = %err, branch = %branch.name, "failed to build git branch switch command");
            }
        }
    }

    fn render_git_branch_popup(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let viewport = window.viewport_size();
        let anchor = self
            .branch_pill_bounds
            .borrow()
            .map(anchor_from_bounds)
            .unwrap_or(BranchPopupAnchor {
                x: 14.0,
                y: f32::from(viewport.height) - 90.0,
                width: 140.0,
                height: 20.0,
            });
        let row_count = if self.git_branch_popup.loading
            || self.git_branch_popup.load_failed
            || !self.git_branch_popup.repo_found
            || self.git_branch_popup.filtered.is_empty()
        {
            1
        } else {
            self.git_branch_popup.filtered.len()
        };
        let placement = compute_branch_popup_placement(
            anchor,
            f32::from(viewport.width),
            f32::from(viewport.height),
            row_count,
        );
        self.git_branch_popup
            .set_visible_rows(placement.visible_rows);
        render_branch_popup(
            &self.git_branch_popup,
            placement,
            &self.theme,
            &self.i18n,
            cx,
            Self::accept_git_branch_at,
            Self::scroll_git_branch_popup,
            Self::dismiss_git_branch_popup,
            Self::prev_git_branch_popup,
            Self::next_git_branch_popup,
        )
    }

    fn handle_editor_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let mods = event.keystroke.modifiers;
        let normalized_key = KeyStrokeSpec::normalize_key(&event.keystroke.key);
        let key = normalized_key.as_str();
        let shift = mods.shift;

        // Ctrl+R history search overlay owns keys while open.
        if self.history_search.open {
            if key == "escape" || (mods.control && !mods.alt && key == "c") {
                self.history_search.close();
                cx.notify();
                cx.stop_propagation();
                return true;
            }
            if key == "enter" || key == "return" {
                let index = self.history_search.selected;
                self.accept_history_search_at(index, cx);
                cx.stop_propagation();
                return true;
            }
            if key == "up" {
                self.history_search.select_prev();
                cx.notify();
                cx.stop_propagation();
                return true;
            }
            if key == "down" {
                self.history_search.select_next();
                cx.notify();
                cx.stop_propagation();
                return true;
            }
            if mods.control && !mods.alt && key == "r" {
                self.history_search.select_next();
                cx.notify();
                cx.stop_propagation();
                return true;
            }
            if key == "backspace" {
                let mut query = self.history_search.query.clone();
                query.pop();
                self.update_history_search_query(query, cx);
                cx.stop_propagation();
                return true;
            }
            if key == "space" && !mods.control && !mods.alt {
                let query = format!("{} ", self.history_search.query);
                self.update_history_search_query(query, cx);
                cx.stop_propagation();
                return true;
            }
            if !mods.control && !mods.alt {
                let text = event
                    .keystroke
                    .key_char
                    .clone()
                    .or_else(|| {
                        let mut chars = event.keystroke.key.chars();
                        match (chars.next(), chars.next()) {
                            (Some(ch), None) if !ch.is_control() && ch != ' ' => {
                                Some(ch.to_string())
                            }
                            _ => None,
                        }
                    })
                    .filter(|text| !text.chars().any(char::is_control));
                if let Some(text) = text {
                    let query = format!("{}{}", self.history_search.query, text);
                    self.update_history_search_query(query, cx);
                }
            }
            cx.stop_propagation();
            return true;
        }
        if mods.control && !mods.alt && !mods.shift && key == "r" {
            self.open_history_search(cx);
            cx.stop_propagation();
            return true;
        }

        // Escape dismisses open completion popup.
        if key == "escape" && self.completion_popup.is_open() {
            self.completion_popup.dismiss();
            cx.notify();
            return true;
        }

        // Tab accepts selected popup item or top ghost suggestion; if empty, triggers completion.
        if key == "tab" && !mods.control && !mods.alt {
            if !self.completion_popup.candidates.is_empty() {
                let idx = self.completion_popup.selected;
                self.accept_completion_at(idx, cx);
                return true;
            }
            if let Some(suffix) = self.history_autosuggest_ghost() {
                self.editor.insert_str(&suffix);
                self.completion_popup.dismiss();
                self.refresh_completions(false, cx);
                cx.notify();
                return true;
            }
            self.refresh_completions(true, cx);
            cx.notify();
            return true;
        }

        // Ctrl+C copies an active editor selection; otherwise cancels the prompt + SIGINT.
        if mods.control && !mods.alt && !mods.shift && key == "c" {
            if self.editor.selected_text().is_some()
                || (!self.is_password_mode() && self.stream_selection.is_some())
            {
                self.copy_selection(cx);
                cx.notify();
                return true;
            }
            self.editor.clear();
            self.completion_popup.dismiss();
            if let Some(session) = &self.session {
                session.cancel_editor_prompt();
                let _ = session.write_bytes(&[0x03]);
            }
            cx.notify();
            return true;
        }

        // Ctrl+D on empty buffer forwards EOF (0x04) to the shell.
        if mods.control && !mods.alt && !mods.shift && key == "d" && self.editor.is_empty() {
            if let Some(session) = &self.session {
                let _ = session.write_bytes(&[0x04]);
            }
            return true;
        }

        if mods.control && !mods.alt {
            match key {
                "a" if !shift => {
                    self.editor.select_all();
                    cx.notify();
                    return true;
                }
                "e" if !shift => {
                    self.editor.move_line_end(false);
                    cx.notify();
                    return true;
                }
                "x" if !shift => {
                    if let Some(text) = self.editor.cut_selection() {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        self.refresh_completions(false, cx);
                        cx.notify();
                    }
                    return true;
                }
                "v" if !shift => {
                    self.paste_from_clipboard(cx);
                    return true;
                }
                "k" if !shift => {
                    self.editor.kill_to_line_end();
                    self.refresh_completions(false, cx);
                    cx.notify();
                    return true;
                }
                "u" if !shift => {
                    self.editor.kill_to_line_start();
                    self.refresh_completions(false, cx);
                    cx.notify();
                    return true;
                }
                "w" if !shift => {
                    self.editor.delete_word_backward();
                    self.refresh_completions(false, cx);
                    cx.notify();
                    return true;
                }
                "y" if !shift => {
                    self.editor.yank();
                    self.refresh_completions(false, cx);
                    cx.notify();
                    return true;
                }
                "z" if !shift => {
                    self.editor.undo();
                    self.refresh_completions(false, cx);
                    cx.notify();
                    return true;
                }
                "z" if shift => {
                    self.editor.redo();
                    self.refresh_completions(false, cx);
                    cx.notify();
                    return true;
                }
                "backspace" => {
                    self.editor.delete_word_backward();
                    self.refresh_completions(false, cx);
                    cx.notify();
                    return true;
                }
                "delete" => {
                    self.editor.delete_word_forward();
                    self.refresh_completions(false, cx);
                    cx.notify();
                    return true;
                }
                "home" => {
                    self.editor.move_buffer_start(shift);
                    cx.notify();
                    return true;
                }
                "end" => {
                    self.editor.move_buffer_end(shift);
                    cx.notify();
                    return true;
                }
                "left" => {
                    self.editor.move_word_left(shift);
                    cx.notify();
                    return true;
                }
                "right" => {
                    self.editor.move_word_right(shift);
                    cx.notify();
                    return true;
                }
                _ => {}
            }
        }

        if mods.alt && !mods.control && key == "y" {
            self.editor.yank_pop();
            self.refresh_completions(false, cx);
            cx.notify();
            return true;
        }

        match key {
            "enter" | "return" => {
                // Only accept completion on Enter when the user explicitly navigated the popup;
                // otherwise Enter always executes the command immediately.
                if !shift
                    && self.completion_popup.is_open()
                    && self.completion_popup.user_navigated
                    && !self.completion_popup.candidates.is_empty()
                {
                    let idx = self.completion_popup.selected;
                    self.accept_completion_at(idx, cx);
                    return true;
                }
                if shift {
                    self.editor.insert_newline();
                    self.completion_popup.dismiss();
                } else {
                    let cmd = self.editor.take_submission();
                    self.submit_command_text(cmd, cx);
                }
                cx.notify();
                true
            }
            "up" | "down" => {
                let dir = if key == "up" {
                    VerticalDirection::Up
                } else {
                    VerticalDirection::Down
                };
                let popup_open = self.completion_popup.is_open();
                let adapter = PersistentRecencyAdapter(&self.history);
                let ext: Option<&dyn RecencyHistorySource> = if self.history.is_enabled() {
                    Some(&adapter)
                } else {
                    None
                };
                match self.editor.handle_vertical_key_with_cols(
                    dir,
                    popup_open,
                    ext,
                    Some(self.composer_cols_cache.max(16)),
                    shift,
                ) {
                    VerticalKeyOutcome::PopupNavigated(VerticalDirection::Up) => {
                        self.completion_popup.select_prev();
                    }
                    VerticalKeyOutcome::PopupNavigated(VerticalDirection::Down) => {
                        self.completion_popup.select_next();
                    }
                    VerticalKeyOutcome::HistoryNavigated
                    | VerticalKeyOutcome::CursorMovedLine
                    | VerticalKeyOutcome::NoOp => {}
                }
                cx.notify();
                true
            }
            "left" => {
                self.editor.move_left(shift);
                cx.notify();
                true
            }
            "right" => {
                if !shift
                    && self.editor.cursor_offset() == self.editor.text().len()
                    && !self.completion_popup.candidates.is_empty()
                    && compute_ghost_text(
                        self.editor.text(),
                        self.editor.cursor_offset(),
                        self.completion_popup.selected_candidate(),
                    )
                    .is_some()
                {
                    let idx = self.completion_popup.selected;
                    self.accept_completion_at(idx, cx);
                    return true;
                }
                if !shift
                    && self.editor.cursor_offset() == self.editor.text().len()
                    && let Some(suffix) = self.history_autosuggest_ghost()
                {
                    self.editor.insert_str(&suffix);
                    self.completion_popup.dismiss();
                    self.refresh_completions(false, cx);
                    cx.notify();
                    return true;
                }
                self.editor.move_right(shift);
                cx.notify();
                true
            }
            "home" => {
                self.editor.move_line_start(shift);
                cx.notify();
                true
            }
            "end" => {
                self.editor.move_line_end(shift);
                cx.notify();
                true
            }
            "backspace" => {
                self.editor.backspace();
                self.refresh_completions(false, cx);
                cx.notify();
                true
            }
            "delete" => {
                self.editor.delete_forward();
                self.refresh_completions(false, cx);
                cx.notify();
                true
            }
            "space" if !mods.control && !mods.alt => {
                self.editor.insert_str(" ");
                self.refresh_completions(false, cx);
                cx.notify();
                true
            }
            _ => {
                let allow_text =
                    !mods.platform && ((!mods.control && !mods.alt) || (mods.control && mods.alt));
                if allow_text {
                    if let Some(text) = &event.keystroke.key_char
                        && !text.is_empty()
                    {
                        self.editor.insert_str(text);
                        self.refresh_completions(false, cx);
                        cx.notify();
                        return true;
                    }
                    if !mods.control && !mods.alt {
                        let mut chars = key.chars();
                        if let (Some(ch), None) = (chars.next(), chars.next())
                            && !ch.is_control()
                        {
                            let inserted = if mods.shift && ch.is_ascii_alphabetic() {
                                ch.to_ascii_uppercase()
                            } else {
                                ch
                            };
                            let mut buf = [0u8; 4];
                            self.editor.insert_str(inserted.encode_utf8(&mut buf));
                            self.refresh_completions(false, cx);
                            cx.notify();
                            return true;
                        }
                    }
                }
                false
            }
        }
    }

    fn handle_key_up(&mut self, event: &KeyUpEvent, _window: &mut Window, _cx: &mut Context<Self>) {
        if self.is_editor_active() {
            return;
        }
        if let Some(input) = key_up_to_input(event)
            && let Some(bytes) = encode_key(&input, self.snapshot.modes)
            && let Some(session) = &self.session
        {
            let _ = session.write_bytes(&bytes);
        }
    }

    fn pointer_to_cell(&self, pos: gpui::Point<Pixels>) -> (usize, usize) {
        let (ox, oy) = self
            .last_bounds
            .borrow()
            .map_or((0.0, 0.0), |(b, _)| (b.origin.x.into(), b.origin.y.into()));
        let lx: f32 = pos.x.into();
        let ly: f32 = pos.y.into();
        self.grid_dims.pixel_to_cell(
            lx - ox,
            ly - oy,
            GRID_PADDING_X,
            GRID_PADDING_Y,
            self.metrics,
        )
    }

    fn composer_scroll_top(&self) -> f32 {
        (-f32::from(self.composer_scroll_handle.offset().y)).max(0.0)
    }

    fn stream_selection_plain_text(&self) -> Option<String> {
        let selection = self.stream_selection?;
        let session = self.session.as_ref()?;
        let blocks = session.blocks();
        let max_cmd_chars = self.grid_dims.cols.saturating_sub(8).max(20);
        let text = extract_stream_text(selection, &blocks, max_cmd_chars);
        (!text.is_empty()).then_some(text)
    }

    fn composer_hit_test(&self, pos: Point<Pixels>) -> Option<usize> {
        let bounds = (*self.composer_content_bounds.borrow())?;
        let left: f32 = bounds.origin.x.into();
        let top: f32 = bounds.origin.y.into();
        let width: f32 = bounds.size.width.into();
        let height: f32 = bounds.size.height.into();
        let x: f32 = pos.x.into();
        let y: f32 = pos.y.into();
        if x < left || x > left + width || y < top || y > top + height {
            return None;
        }
        let cols = self.composer_cols_cache.max(16);
        let row_count = self.editor.wrap_lines(cols, 0).len().max(1);
        let content_y = (y - top).max(0.0) + self.composer_scroll_top();
        let row = composer_row_at_content_y(content_y, self.composer_row_pitch, row_count);
        let prefix = if row == 0 {
            self.composer_first_prefix_width
        } else {
            14.0
        };
        let col =
            (((x - left - prefix).max(0.0)) / self.composer_char_advance.max(1.0)).floor() as usize;
        Some(self.editor.hit_test_visual(cols, row, col))
    }

    fn stream_hit_test_exact(&self, pos: Point<Pixels>) -> Option<StreamPoint> {
        let blocks = self.session.as_ref()?.blocks();
        let max_cmd_chars = self.grid_dims.cols.saturating_sub(8).max(20);
        let x: f32 = pos.x.into();
        let y: f32 = pos.y.into();
        let output_bounds = self.block_output_bounds.borrow();
        let command_bounds = self.block_command_bounds.borrow();
        for block in &blocks {
            if let Some(bounds) = command_bounds.get(&block.id) {
                let left: f32 = bounds.origin.x.into();
                let top: f32 = bounds.origin.y.into();
                let width: f32 = bounds.size.width.into();
                let height: f32 = bounds.size.height.into();
                let text = command_display_text(block, max_cmd_chars);
                let cell_len = display_width(&text);
                let text_left = left + 12.0 + self.block_command_prefix_width;
                let text_right = text_left + cell_len as f32 * self.block_command_char_advance;
                if y >= top && y <= top + height && x >= left && x <= left + width {
                    let slack = self.block_command_char_advance.max(8.0);
                    if cell_len == 0 || (x >= text_left - slack && x <= text_right + slack) {
                        let col = if cell_len == 0 {
                            0
                        } else {
                            (((x - text_left).max(0.0) / self.block_command_char_advance.max(1.0))
                                .floor() as usize)
                                .min(cell_len - 1)
                        };
                        return Some(StreamPoint {
                            block_id: block.id,
                            kind: StreamLineKind::Command,
                            col,
                        });
                    }
                }
            }
            if !block.collapsed
                && let Some(bounds) = output_bounds.get(&block.id)
                && !block.output_rows.is_empty()
            {
                let left: f32 = bounds.origin.x.into();
                let top: f32 = bounds.origin.y.into();
                let width: f32 = bounds.size.width.into();
                let height: f32 = bounds.size.height.into();
                if x >= left && x <= left + width && y >= top && y <= top + height {
                    let Some(metrics) = self.block_output_metrics.get(&block.id) else {
                        continue;
                    };
                    let row = (((y - top).max(0.0) / metrics.cell_height.max(1.0)).floor()
                        as usize)
                        .min(block.output_rows.len() - 1);
                    let row_len = block.output_rows[row].len();
                    let col = if row_len == 0 {
                        0
                    } else {
                        (((x - left).max(0.0) / metrics.cell_width.max(1.0)).floor() as usize)
                            .min(row_len - 1)
                    };
                    return Some(StreamPoint {
                        block_id: block.id,
                        kind: StreamLineKind::OutputRow(row),
                        col,
                    });
                }
            }
        }
        None
    }

    fn stream_hit_test_nearest(&self, pos: Point<Pixels>) -> Option<StreamPoint> {
        if let Some(point) = self.stream_hit_test_exact(pos) {
            return Some(point);
        }
        let blocks = self.session.as_ref()?.blocks();
        let max_cmd_chars = self.grid_dims.cols.saturating_sub(8).max(20);
        let y: f32 = pos.y.into();
        let x: f32 = pos.x.into();
        let output_bounds = self.block_output_bounds.borrow();
        let command_bounds = self.block_command_bounds.borrow();
        let mut best: Option<(f32, StreamPoint)> = None;
        let mut consider = |score: f32, point: StreamPoint| {
            if best
                .as_ref()
                .is_none_or(|(best_score, _)| score < *best_score)
            {
                best = Some((score, point));
            }
        };
        for block in &blocks {
            if let Some(bounds) = command_bounds.get(&block.id) {
                let left: f32 = bounds.origin.x.into();
                let top: f32 = bounds.origin.y.into();
                let width: f32 = bounds.size.width.into();
                let height: f32 = bounds.size.height.into();
                let dy = if y < top {
                    top - y
                } else if y > top + height {
                    y - (top + height)
                } else {
                    0.0
                };
                let dx = if x < left {
                    left - x
                } else if x > left + width {
                    x - (left + width)
                } else {
                    0.0
                };
                let text = command_display_text(block, max_cmd_chars);
                let cell_len = display_width(&text);
                let text_left = left + 12.0 + self.block_command_prefix_width;
                let col = if cell_len == 0 {
                    0
                } else {
                    (((x - text_left).max(0.0) / self.block_command_char_advance.max(1.0)).floor()
                        as usize)
                        .min(cell_len - 1)
                };
                consider(
                    dy * 1000.0 + dx,
                    StreamPoint {
                        block_id: block.id,
                        kind: StreamLineKind::Command,
                        col,
                    },
                );
            }
            if !block.collapsed
                && !block.output_rows.is_empty()
                && let Some(bounds) = output_bounds.get(&block.id)
                && let Some(metrics) = self.block_output_metrics.get(&block.id)
            {
                let left: f32 = bounds.origin.x.into();
                let top: f32 = bounds.origin.y.into();
                let width: f32 = bounds.size.width.into();
                let height: f32 = bounds.size.height.into();
                let dy = if y < top {
                    top - y
                } else if y > top + height {
                    y - (top + height)
                } else {
                    0.0
                };
                let dx = if x < left {
                    left - x
                } else if x > left + width {
                    x - (left + width)
                } else {
                    0.0
                };
                let row = (((y - top).max(0.0) / metrics.cell_height.max(1.0)).floor() as usize)
                    .min(block.output_rows.len() - 1);
                let row_len = block.output_rows[row].len();
                let col = if row_len == 0 {
                    0
                } else {
                    (((x - left).max(0.0) / metrics.cell_width.max(1.0)).floor() as usize)
                        .min(row_len - 1)
                };
                consider(
                    dy * 1000.0 + dx,
                    StreamPoint {
                        block_id: block.id,
                        kind: StreamLineKind::OutputRow(row),
                        col,
                    },
                );
            }
        }
        best.map(|(_, point)| point)
    }

    fn perform_context_menu_action(&mut self, action: ContextMenuAction, cx: &mut Context<Self>) {
        let Some(menu) = self.context_menu.take() else {
            return;
        };
        let target = menu.target;
        let block = match target {
            ContextMenuTarget::Block(id) => self
                .session
                .as_ref()
                .and_then(|session| session.blocks().into_iter().find(|b| b.id == id)),
            _ => None,
        };
        match action {
            ContextMenuAction::Copy => match target {
                ContextMenuTarget::Composer => {
                    if let Some(text) = self.editor.selected_text() {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
                    }
                }
                ContextMenuTarget::Stream => {
                    if let Some(text) = self.stream_selection_plain_text() {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                }
                ContextMenuTarget::Block(id) => {
                    if let Some(block) = block {
                        cx.write_to_clipboard(ClipboardItem::new_string(block.command));
                    } else {
                        let _ = id;
                    }
                }
            },
            ContextMenuAction::Cut => {
                if target == ContextMenuTarget::Composer
                    && let Some(text) = self.editor.cut_selection()
                {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    self.refresh_completions(false, cx);
                    self.composer_follow_state = None;
                }
            }
            ContextMenuAction::Paste => {
                if target == ContextMenuTarget::Composer {
                    self.paste_from_clipboard(cx);
                    self.composer_follow_state = None;
                }
            }
            ContextMenuAction::SelectAll => {
                if target == ContextMenuTarget::Composer {
                    self.editor.select_all();
                    self.completion_popup.dismiss();
                    self.composer_follow_state = None;
                }
            }
            ContextMenuAction::CopyCommand => {
                if let Some(block) = block {
                    cx.write_to_clipboard(ClipboardItem::new_string(block.command));
                }
            }
            ContextMenuAction::CopyOutput => {
                if let Some(block) = block {
                    cx.write_to_clipboard(ClipboardItem::new_string(block.output_plain_text()));
                }
            }
            ContextMenuAction::CopyBlock => {
                if let Some(block) = block {
                    cx.write_to_clipboard(ClipboardItem::new_string(block.combined_plain_text()));
                }
            }
            ContextMenuAction::Rerun => {
                if let ContextMenuTarget::Block(id) = target {
                    self.rerun_block(id, cx);
                }
            }
            ContextMenuAction::ToggleCollapse => {
                if let ContextMenuTarget::Block(id) = target
                    && let Some(session) = &self.session
                {
                    session.toggle_block_collapsed(id);
                }
            }
            ContextMenuAction::ToggleBookmark => {
                if let ContextMenuTarget::Block(id) = target
                    && let Some(session) = &self.session
                {
                    session.toggle_block_bookmark(id);
                }
            }
        }
        self.caret_visible = true;
        cx.notify();
    }

    fn render_context_menu(&self, menu: ContextMenuState, cx: &mut Context<Self>) -> AnyElement {
        let items = items_for_target(menu.target);
        let target_block = match menu.target {
            ContextMenuTarget::Block(id) => self
                .session
                .as_ref()
                .and_then(|session| session.blocks().into_iter().find(|b| b.id == id)),
            _ => None,
        };
        let mut panel = div()
            .id("terminal-context-menu")
            .flex()
            .flex_col()
            .min_w(px(168.0))
            .p(px(4.0))
            .gap(px(1.0))
            .rounded(px(8.0))
            .bg(self.theme.surface_elevated)
            .border_1()
            .border_color(self.theme.border)
            .shadow_xl()
            .text_size(px(12.0))
            .occlude()
            .on_mouse_down(GpuiMouseButton::Left, |_ev, _win, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(GpuiMouseButton::Right, |_ev, _win, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down_out(cx.listener(|view, _ev, _win, cx| {
                if view.context_menu.take().is_some() {
                    cx.notify();
                }
            }));
        for (idx, action) in items.iter().copied().enumerate() {
            let label = match action {
                ContextMenuAction::Cut => self.i18n.t(MessageId::MenuCut),
                ContextMenuAction::Copy => self.i18n.t(MessageId::MenuCopy),
                ContextMenuAction::Paste => self.i18n.t(MessageId::MenuPaste),
                ContextMenuAction::SelectAll => self.i18n.t(MessageId::MenuSelectAll),
                ContextMenuAction::CopyCommand => self.i18n.t(MessageId::BlockCopyCommand),
                ContextMenuAction::CopyOutput => self.i18n.t(MessageId::BlockCopyOutput),
                ContextMenuAction::CopyBlock => self.i18n.t(MessageId::BlockCopyBlock),
                ContextMenuAction::Rerun => self.i18n.t(MessageId::BlockRerun),
                ContextMenuAction::ToggleCollapse => {
                    if target_block.as_ref().is_some_and(|b| b.collapsed) {
                        self.i18n.t(MessageId::BlockExpand)
                    } else {
                        self.i18n.t(MessageId::BlockCollapse)
                    }
                }
                ContextMenuAction::ToggleBookmark => {
                    if target_block.as_ref().is_some_and(|b| b.bookmarked) {
                        self.i18n.t(MessageId::BlockUnbookmark)
                    } else {
                        self.i18n.t(MessageId::BlockBookmark)
                    }
                }
            };
            panel = panel.child(
                div()
                    .id(("context-menu-item", idx))
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .text_color(self.theme.foreground)
                    .hover(|style| style.bg(self.theme.selection))
                    .on_mouse_down(GpuiMouseButton::Left, |_ev, _win, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |view, _ev, window, cx| {
                        view.perform_context_menu_action(action, cx);
                        let handle = view.focus_handle.clone();
                        window.focus(&handle, cx);
                    }))
                    .child(label),
            );
        }
        deferred(
            anchored()
                .position(menu.position)
                .snap_to_window_with_margin(px(6.0))
                .child(panel),
        )
        .into_any_element()
    }

    fn handle_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        if event.button == GpuiMouseButton::Right {
            let composer_target = !self.is_password_mode()
                && self.is_editor_active()
                && self.editor.selected_text().is_some()
                && self.composer_hit_test(event.position).is_some();
            let stream_hit =
                if !self.is_password_mode() && !composer_target && self.is_block_stream_active() {
                    self.stream_hit_test_exact(event.position)
                } else {
                    None
                };
            let stream_target = stream_hit.is_some() && self.stream_selection.is_some();
            let block_target = stream_hit.map(|point| point.block_id);
            if composer_target || stream_target || block_target.is_some() {
                let target = if composer_target {
                    ContextMenuTarget::Composer
                } else if stream_target {
                    ContextMenuTarget::Stream
                } else {
                    ContextMenuTarget::Block(block_target.expect("block target"))
                };
                self.context_menu = Some(ContextMenuState {
                    target,
                    position: event.position,
                });
                self.completion_popup.dismiss();
                self.caret_visible = true;
                cx.notify();
                return;
            }
            self.context_menu = None;
        }
        if event.button == GpuiMouseButton::Left {
            self.context_menu = None;
        }
        if event.button == GpuiMouseButton::Left
            && !self.is_password_mode()
            && self.is_editor_active()
            && let Some(offset) = self.composer_hit_test(event.position)
        {
            self.selection = None;
            self.selecting = false;
            self.stream_selection = None;
            self.stream_dragging = false;
            self.stream_drag_anchor = None;
            self.caret_visible = true;
            match event.click_count {
                2 => {
                    self.editor.select_word_at(offset);
                    self.composer_drag_anchor = None;
                }
                3 => {
                    self.editor.select_line_at(offset);
                    self.composer_drag_anchor = None;
                }
                _ => {
                    if event.modifiers.shift {
                        self.editor.place_cursor(offset, true);
                        self.composer_drag_anchor = None;
                    } else {
                        self.editor.place_cursor(offset, false);
                        self.composer_drag_anchor = Some(offset);
                    }
                }
            }
            cx.notify();
            return;
        }
        if self.is_block_stream_active() {
            if event.button == GpuiMouseButton::Left {
                self.composer_drag_anchor = None;
                self.selecting = false;
                let blocks = self
                    .session
                    .as_ref()
                    .map(PtySession::blocks)
                    .unwrap_or_default();
                let max_cmd_chars = self.grid_dims.cols.saturating_sub(8).max(20);
                if let Some(point) = self.stream_hit_test_exact(event.position) {
                    if event.click_count == 2 {
                        self.stream_selection =
                            stream_select_word_at(&blocks, max_cmd_chars, point);
                        self.stream_dragging = false;
                        self.stream_drag_anchor = None;
                    } else if event.click_count == 3 {
                        self.stream_selection =
                            stream_select_line_at(&blocks, max_cmd_chars, point);
                        self.stream_dragging = false;
                        self.stream_drag_anchor = None;
                    } else if event.modifiers.shift
                        && let Some(existing) = self.stream_selection
                    {
                        self.stream_selection = Some(StreamSelection::new(existing.anchor, point));
                        self.stream_dragging = false;
                        self.stream_drag_anchor = None;
                    } else {
                        self.stream_selection = Some(StreamSelection::start(point));
                        self.stream_drag_anchor = Some(point);
                        self.stream_dragging = true;
                    }
                    if self.stream_selection.is_some() {
                        self.editor.clear_selection();
                        self.selection = None;
                    }
                } else {
                    self.stream_selection = None;
                    self.stream_dragging = false;
                    self.stream_drag_anchor = None;
                }
                cx.notify();
            }
            return;
        }
        if self.is_prompt_surface_active() {
            self.selecting = false;
            return;
        }
        self.stream_selection = None;
        self.stream_dragging = false;
        self.stream_drag_anchor = None;
        let (col, row) = self.pointer_to_cell(event.position);
        let modes = self.snapshot.modes;

        if mouse_reporting_active(modes) && !event.modifiers.shift {
            if let Some(bytes) = encode_mouse(
                MouseInput {
                    button: convert_mouse_button(event.button),
                    kind: MouseEventKind::Press,
                    col,
                    row,
                    modifiers: convert_modifiers(event.modifiers),
                },
                modes,
            ) && let Some(session) = &self.session
            {
                let _ = session.write_bytes(&bytes);
            }
            return;
        }

        if event.button == GpuiMouseButton::Left {
            match event.click_count {
                2 => {
                    self.selection = GridSelection::select_word(&self.snapshot, col, row);
                    self.selecting = false;
                }
                3 => {
                    self.selection = GridSelection::select_line(&self.snapshot, row);
                    self.selecting = false;
                }
                _ => {
                    self.selection = Some(GridSelection::start(col, row));
                    self.selecting = true;
                }
            }
            cx.notify();
        }
    }

    fn handle_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(anchor) = self.composer_drag_anchor {
            if let Some(offset) = self.composer_hit_test(event.position) {
                self.editor.set_selection(anchor, offset);
                cx.notify();
            }
            return;
        }
        if self.stream_dragging
            && let Some(anchor) = self.stream_drag_anchor
            && let Some(point) = self.stream_hit_test_nearest(event.position)
        {
            self.stream_selection = Some(StreamSelection::new(anchor, point));
            cx.notify();
            return;
        }
        if self.is_prompt_surface_active() || self.is_block_stream_active() {
            return;
        }
        let (col, row) = self.pointer_to_cell(event.position);
        let modes = self.snapshot.modes;

        if mouse_reporting_active(modes) && !event.modifiers.shift {
            let (button, kind) = match event.pressed_button {
                Some(btn) => (convert_mouse_button(btn), MouseEventKind::Drag),
                None => (MouseButton::None, MouseEventKind::Motion),
            };
            if let Some(bytes) = encode_mouse(
                MouseInput {
                    button,
                    kind,
                    col,
                    row,
                    modifiers: convert_modifiers(event.modifiers),
                },
                modes,
            ) && let Some(session) = &self.session
            {
                let _ = session.write_bytes(&bytes);
            }
            return;
        }

        if self.selecting
            && let Some(sel) = &mut self.selection
        {
            sel.extend_to(col, row);
            cx.notify();
        }
    }

    fn handle_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.composer_drag_anchor.take().is_some() {
            return;
        }
        if self.stream_dragging {
            if let Some(anchor) = self.stream_drag_anchor
                && let Some(point) = self.stream_hit_test_nearest(event.position)
            {
                self.stream_selection = Some(StreamSelection::new(anchor, point));
            }
            if let Some(selection) = self.stream_selection
                && selection.anchor == selection.head
            {
                self.stream_selection = None;
            }
            self.stream_dragging = false;
            self.stream_drag_anchor = None;
            cx.notify();
            return;
        }
        if self.is_prompt_surface_active() || self.is_block_stream_active() {
            self.selecting = false;
            return;
        }
        let (col, row) = self.pointer_to_cell(event.position);
        let modes = self.snapshot.modes;

        if mouse_reporting_active(modes) && !event.modifiers.shift {
            if let Some(bytes) = encode_mouse(
                MouseInput {
                    button: convert_mouse_button(event.button),
                    kind: MouseEventKind::Release,
                    col,
                    row,
                    modifiers: convert_modifiers(event.modifiers),
                },
                modes,
            ) && let Some(session) = &self.session
            {
                let _ = session.write_bytes(&bytes);
            }
            return;
        }

        self.selecting = false;
    }

    fn handle_scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.context_menu.take().is_some() {
            cx.notify();
        }
        if self.is_editor_active()
            || self.is_prompt_surface_active()
            || self.is_block_stream_active()
        {
            return;
        }
        let delta_y: f32 = match event.delta {
            ScrollDelta::Lines(lines) => lines.y,
            ScrollDelta::Pixels(pixels) => {
                let py: f32 = pixels.y.into();
                py / self.metrics.cell_height.max(1.0)
            }
        };
        if delta_y.abs() < 0.01 {
            return;
        }
        let modes = self.snapshot.modes;
        let (col, row) = self.pointer_to_cell(event.position);

        if mouse_reporting_active(modes) && !event.modifiers.shift {
            let button = if delta_y > 0.0 {
                MouseButton::WheelUp
            } else {
                MouseButton::WheelDown
            };
            if let Some(bytes) = encode_mouse(
                MouseInput {
                    button,
                    kind: MouseEventKind::Press,
                    col,
                    row,
                    modifiers: convert_modifiers(event.modifiers),
                },
                modes,
            ) && let Some(session) = &self.session
            {
                let _ = session.write_bytes(&bytes);
            }
            return;
        }

        if let Some(session) = &self.session {
            let step = (delta_y.round() as i32).clamp(-10, 10);
            let lines = if step == 0 {
                if delta_y > 0.0 { 1 } else { -1 }
            } else {
                step
            };
            session.scroll_display(lines);
            if let Some(snap) = session.take_snapshot(true) {
                self.snapshot = Arc::new(snap);
                cx.notify();
            }
        }
    }

    fn update_focus_state(&mut self, focused: bool) {
        if self.focused == focused {
            return;
        }
        self.focused = focused;
        if !focused {
            self.context_menu = None;
            self.git_branch_popup.dismiss();
        }
        if let Some(bytes) = encode_focus_event(focused, self.snapshot.modes.focus_in_out)
            && let Some(session) = &self.session
        {
            let _ = session.write_bytes(&bytes);
        }
    }
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        if !self.is_editor_active() {
            return None;
        }
        let text = self.editor.text();
        let start = utf16_to_utf8_offset(text, range_utf16.start);
        let end = utf16_to_utf8_offset(text, range_utf16.end).max(start);
        *adjusted_range = Some(utf8_to_utf16_offset(text, start)..utf8_to_utf16_offset(text, end));
        Some(text[start..end].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if !self.is_editor_active() {
            return Some(UTF16Selection {
                range: 0..0,
                reversed: false,
            });
        }
        let text = self.editor.text();
        if let Some(selection) = self.editor.selection().filter(|sel| !sel.is_empty()) {
            let (start, end) = selection.range();
            return Some(UTF16Selection {
                range: utf8_to_utf16_offset(text, start)..utf8_to_utf16_offset(text, end),
                reversed: selection.head < selection.anchor,
            });
        }
        let cursor = utf8_to_utf16_offset(text, self.editor.cursor_offset());
        Some(UTF16Selection {
            range: cursor..cursor,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        if !self.is_editor_active() {
            return None;
        }
        let preedit = self.editor.preedit()?;
        let start = utf8_to_utf16_offset(self.editor.text(), self.editor.cursor_offset());
        let len_utf16: usize = preedit.encode_utf16().count();
        Some(start..(start + len_utf16))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.editor.clear_preedit();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_password_mode() {
            if !text.is_empty() {
                let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                self.password_editor.insert_str(&clean);
                cx.notify();
            }
            return;
        }
        if self.is_editor_active() {
            if self.editor.preedit().is_some() {
                if text.is_empty() {
                    self.editor.clear_preedit();
                } else {
                    self.editor.commit_ime(text);
                }
            } else if let Some(range) = range_utf16 {
                let buffer = self.editor.text();
                let start = utf16_to_utf8_offset(buffer, range.start);
                let end = utf16_to_utf8_offset(buffer, range.end).max(start);
                if start != end || !text.is_empty() {
                    self.editor.replace_range(start, end, text);
                }
            } else if !text.is_empty() {
                self.editor.commit_ime(text);
            }
            self.refresh_completions(false, cx);
            cx.notify();
        } else if !text.is_empty()
            && let Some(session) = &self.session
        {
            if self.snapshot.display_offset > 0 {
                session.scroll_to_bottom();
            }
            self.selection = None;
            let _ = session.write_bytes(text.as_bytes());
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_password_mode() {
            return;
        }
        if self.is_editor_active() {
            if new_text.is_empty() {
                self.editor.clear_preedit();
            } else {
                self.editor.set_preedit(new_text.to_owned());
            }
            cx.notify();
        }
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (row, col) = self.editor.visual_cursor(self.grid_dims.cols.max(16), 0);
        let x = f32::from(element_bounds.origin.x)
            + GRID_PADDING_X
            + col as f32 * self.metrics.cell_width;
        let y = f32::from(element_bounds.origin.y)
            + GRID_PADDING_Y
            + row as f32 * self.metrics.cell_height;
        Some(Bounds::new(
            point(px(x), px(y)),
            size(px(self.metrics.cell_width), px(self.metrics.cell_height)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(utf8_to_utf16_offset(
            self.editor.text(),
            self.editor.cursor_offset(),
        ))
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_font_resolved(window);
        self.sync_resize_from_bounds(cx);
        self.update_focus_state(self.focus_handle.is_focused(window));
        self.ensure_caret_blink(cx);
        let current_viewport_width = f32::from(window.viewport_size().width);
        let previous_viewport_width = self.last_viewport_width;
        self.last_viewport_width = Some(current_viewport_width);

        if let Some(reason) = &self.spawn_error {
            let err_msg = self
                .i18n
                .t_args(MessageId::ErrorPtySpawn, &[("reason", reason.clone())]);
            let restart_label = self.i18n.t(MessageId::ActionRestartShell);
            return div()
                .flex()
                .flex_col()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .bg(self.theme.background)
                .text_color(self.theme.error)
                .px(px(24.0))
                .child(err_msg)
                .child(toolbar_button(
                    "restart-shell-on-error",
                    restart_label,
                    true,
                    &self.theme,
                    cx,
                    |view, _ev, _win, cx| view.restart_shell(cx),
                ))
                .into_any_element();
        }

        let bounds_slot = Rc::clone(&self.last_bounds);
        let active_font = self.active_font_family().to_owned();

        let mut root = div()
            .id("terminal-viewport")
            .relative()
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .bg(self.theme.background)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_key_up(cx.listener(Self::handle_key_up))
            .on_mouse_down(GpuiMouseButton::Left, cx.listener(Self::handle_mouse_down))
            .on_mouse_down(
                GpuiMouseButton::Middle,
                cx.listener(Self::handle_mouse_down),
            )
            .on_mouse_down(GpuiMouseButton::Right, cx.listener(Self::handle_mouse_down))
            .on_mouse_move(cx.listener(Self::handle_mouse_move))
            .on_mouse_up(GpuiMouseButton::Left, cx.listener(Self::handle_mouse_up))
            .on_mouse_up(GpuiMouseButton::Middle, cx.listener(Self::handle_mouse_up))
            .on_mouse_up(GpuiMouseButton::Right, cx.listener(Self::handle_mouse_up))
            .on_scroll(cx.listener(Self::handle_scroll_wheel));

        let block_stream = self.is_block_stream_active();

        if block_stream {
            let blocks = self
                .session
                .as_ref()
                .map(PtySession::blocks)
                .unwrap_or_default();
            let total_rows: usize = blocks
                .iter()
                .map(|b| if b.collapsed { 0 } else { b.output_rows.len() })
                .sum();
            let running = blocks
                .last()
                .is_some_and(|b| b.status == souris_terminal_core::blocks::BlockStatus::Running);
            if running {
                self.ensure_running_block_tick(cx);
            }
            let signature = (blocks.len(), total_rows + usize::from(running));
            if signature != self.last_stream_signature {
                self.last_stream_signature = signature;
                self.block_scroll_handle.scroll_to_bottom();
            }

            let observer_slot = Rc::clone(&bounds_slot);
            let observer = ViewportInputObserver::new(
                Some(Rc::new(move |bounds, scale| {
                    *observer_slot.borrow_mut() = Some((bounds, scale));
                })),
                Some((self.focus_handle.clone(), cx.entity())),
            );

            let observed_stream_width: f32 = self
                .last_bounds
                .borrow()
                .map_or(800.0, |(b, _)| f32::from(b.size.width));
            let stream_width = scale_width_for_viewport(
                observed_stream_width,
                previous_viewport_width.unwrap_or(current_viewport_width),
                current_viewport_width,
            );
            let available = (stream_width - 2.0 * GRID_PADDING_X).max(1.0);

            let mut output_blocks = Vec::with_capacity(blocks.len());
            for block in &blocks {
                let (rows, natural_cols) = if block.collapsed || block.output_rows.is_empty() {
                    (Arc::new(Vec::new()), 0usize)
                } else if let Some(cached) = self.block_row_cache.get(&block.id)
                    && cached.version == block.output_version
                {
                    (Arc::clone(&cached.rows), cached.natural_cols)
                } else {
                    let rows = Arc::new(block.output_rows.clone());
                    let natural_cols = natural_content_cols(&block.output_rows);
                    self.block_row_cache.insert(
                        block.id,
                        BlockRowCacheEntry {
                            version: block.output_version,
                            natural_cols,
                            rows: Arc::clone(&rows),
                        },
                    );
                    (rows, natural_cols)
                };
                let scale = if natural_cols == 0 {
                    1.0
                } else {
                    compute_block_output_scale(self.metrics.cell_width, natural_cols, available)
                };
                let output_metrics = scale_cell_metrics(self.metrics, scale);
                output_blocks.push((block.clone(), rows, output_metrics));
            }
            if self.block_row_cache.len() > blocks.len() + 16 {
                let keep: std::collections::HashSet<BlockId> =
                    blocks.iter().map(|b| b.id).collect();
                self.block_row_cache.retain(|id, _| keep.contains(id));
            }

            let selectable_keys = stream_line_keys(&blocks);
            let stream_selection = if let Some(selection) = self.stream_selection {
                if selection_is_valid(selection, &selectable_keys) {
                    Some(selection)
                } else {
                    self.stream_selection = None;
                    self.stream_dragging = false;
                    self.stream_drag_anchor = None;
                    None
                }
            } else {
                None
            };
            self.block_output_bounds.borrow_mut().clear();
            self.block_command_bounds.borrow_mut().clear();
            self.block_output_metrics.clear();
            for (block, _, output_metrics) in &output_blocks {
                self.block_output_metrics.insert(block.id, *output_metrics);
            }
            let cmd_font_px = self.metrics.font_size.clamp(11.0, 20.0);
            let cmd_font = Font {
                family: SharedString::from(active_font.clone()),
                ..Default::default()
            };
            let cmd_font_id = window.text_system().resolve_font(&cmd_font);
            let cmd_measured = f32::from(window.text_system().layout_width(
                cmd_font_id,
                px(cmd_font_px),
                'M',
            ));
            let cmd_advance = if cmd_measured > 0.5 {
                cmd_measured
            } else {
                self.metrics.cell_width * (cmd_font_px / self.metrics.font_size.max(1.0))
            };
            let symbol_chars = self.prompt_config.display_symbol().chars().count().max(1) as f32;
            self.block_command_char_advance = cmd_advance;
            self.block_command_prefix_width = (symbol_chars * cmd_advance + 6.0).max(14.0);

            let mut stream = div()
                .id("warp-block-stream")
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .overflow_y_scroll()
                .track_scroll(&self.block_scroll_handle);

            if blocks.is_empty() {
                let welcome = self.i18n.t(MessageId::EmptyBlockWelcome);
                let hint = self.i18n.t(MessageId::EmptyBlockHint);
                let empty = div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .py(px(48.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(42.0))
                            .h(px(42.0))
                            .mb(px(2.0))
                            .rounded(px(11.0))
                            .bg(self.theme.surface)
                            .border_1()
                            .border_color(self.theme.border)
                            .font_family(active_font.clone())
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(self.theme.accent)
                            .child(">_"),
                    )
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(self.theme.foreground)
                            .child(welcome),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(self.theme.foreground_muted)
                            .child(hint),
                    );
                stream = stream.child(empty);
            } else {
                let max_cmd_chars = self.grid_dims.cols.saturating_sub(8).max(20);
                let selected_search_match = self
                    .block_search
                    .open
                    .then(|| self.block_search.selected_match())
                    .flatten();
                let mut previous_started_ms: Option<i64> = None;
                for (block, output_rows, output_metrics) in &output_blocks {
                    if previous_started_ms.is_none_or(|previous| {
                        block.started_at_ms.saturating_sub(previous) >= 300_000
                    }) {
                        stream = stream
                            .child(render_session_separator(block.started_at_ms, &self.theme));
                    }
                    previous_started_ms = Some(block.started_at_ms);
                    let output_bounds_slot = Rc::clone(&self.block_output_bounds);
                    let block_id = block.id;
                    let on_output_bounds: BoundsObserver = Rc::new(move |bounds, _scale| {
                        output_bounds_slot.borrow_mut().insert(block_id, bounds);
                    });
                    let command_bounds_slot = Rc::clone(&self.block_command_bounds);
                    let on_command_bounds: BoundsObserver = Rc::new(move |bounds, _scale| {
                        command_bounds_slot.borrow_mut().insert(block_id, bounds);
                    });
                    let search_match =
                        selected_search_match.filter(|matched| matched.block_id == block.id);
                    let stream_command_selection = stream_selection.and_then(|selection| {
                        selected_cols_for_key(
                            selection,
                            &selectable_keys,
                            StreamLineKey {
                                block_id: block.id,
                                kind: StreamLineKind::Command,
                            },
                        )
                    });
                    let search_command_selection = search_match
                        .filter(|matched| matches!(matched.kind, SearchLineKind::Command))
                        .map(|matched| (matched.start_col, matched.end_col));
                    let command_selection = if self.block_search.open {
                        search_command_selection
                    } else {
                        stream_command_selection
                    };
                    let output_selection_rows = if self.block_search.open {
                        search_match.and_then(|matched| match matched.kind {
                            SearchLineKind::OutputRow(row) if row < block.output_rows.len() => {
                                let mut rows = vec![None; block.output_rows.len()];
                                rows[row] = Some((matched.start_col, matched.end_col));
                                Some(rows)
                            }
                            _ => None,
                        })
                    } else {
                        stream_selection.map(|selection| {
                            (0..block.output_rows.len())
                                .map(|row| {
                                    selected_cols_for_key(
                                        selection,
                                        &selectable_keys,
                                        StreamLineKey {
                                            block_id: block.id,
                                            kind: StreamLineKind::OutputRow(row),
                                        },
                                    )
                                })
                                .collect()
                        })
                    };
                    stream = stream.child(render_command_block_card(
                        block,
                        &self.prompt_config,
                        &active_font,
                        self.metrics.font_size,
                        *output_metrics,
                        Rc::clone(&self.text_cache),
                        Arc::clone(output_rows),
                        &self.theme,
                        &self.i18n,
                        max_cmd_chars,
                        cx,
                        Self::toggle_block_collapsed,
                        Self::toggle_block_bookmark,
                        Self::rerun_block,
                        command_selection,
                        output_selection_rows,
                        Some(on_command_bounds),
                        Some(on_output_bounds),
                    ));
                }
            }

            root = root.child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_hidden()
                    .child(div().absolute().inset_0().child(observer))
                    .child(stream),
            );
        } else {
            let observer_slot = Rc::clone(&bounds_slot);
            let grid = TerminalGridElement::new(
                Arc::clone(&self.snapshot),
                self.theme.clone(),
                active_font.clone(),
                self.metrics,
                self.selection,
                self.focused,
                Rc::clone(&self.text_cache),
                Some(Rc::new(move |bounds, scale| {
                    *observer_slot.borrow_mut() = Some((bounds, scale));
                })),
                Some((self.focus_handle.clone(), cx.entity())),
            );

            if !self.snapshot.modes.alt_screen
                && let Some(session) = &self.session
                && let Some(latest_block) = session.blocks().last()
            {
                let header = render_block_header(
                    latest_block,
                    &self.theme,
                    &self.i18n,
                    self.grid_dims.cols.saturating_sub(24).max(16),
                    cx,
                );
                root = root.child(header);
            }

            let sb_geom = compute_scrollbar_geometry(
                self.snapshot.rows,
                self.snapshot.history_size,
                self.snapshot.display_offset,
            );
            let track_h = self
                .last_bounds
                .borrow()
                .map_or(320.0, |(b, _)| b.size.height.into());
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .min_h(px(0.0))
                            .size_full()
                            .child(grid),
                    )
                    .child(render_scrollbar(sb_geom, track_h, &self.theme)),
            );
        }

        if block_stream
            && self.show_previous_session
            && !self.previous_session_dismissed
            && let Some((started_at_ms, records)) = self.previous_session.clone()
            && !records.is_empty()
            && self
                .session
                .as_ref()
                .is_some_and(|session| session.blocks().is_empty())
        {
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .justify_center()
                    .w_full()
                    .px(px(14.0))
                    .pb(px(4.0))
                    .child(render_previous_session_card(
                        started_at_ms,
                        &records,
                        &self.theme,
                        &self.i18n,
                        cx,
                        Self::use_previous_session_command,
                        Self::dismiss_previous_session,
                        Self::dont_show_previous_session,
                    )),
            );
        }

        let session_cwd = self.session.as_ref().and_then(PtySession::cwd);
        let session_branch = self.session.as_ref().and_then(PtySession::git_branch);
        let session_flavor = self.session.as_ref().and_then(PtySession::shell_flavor);
        let session_prompt_state = self.session.as_ref().map(PtySession::prompt_state);

        if !self.snapshot.modes.alt_screen && self.session.is_some() {
            if self.is_password_mode() {
                let prompt_text = self.password_prompt.clone().unwrap_or_default();
                let (password_before, password_after) = masked_password_parts(
                    self.password_editor.text(),
                    self.password_editor.cursor_offset(),
                );
                let composer = render_password_composer(
                    password_before,
                    password_after,
                    &prompt_text,
                    &self.prompt_config,
                    session_cwd.as_deref(),
                    session_branch.as_deref(),
                    &active_font,
                    self.metrics.font_size,
                    self.focused,
                    self.caret_visible,
                    &self.theme,
                    &self.i18n,
                );
                root = root.child(composer);
            } else if self.is_editor_active() {
                let structured_ghost = compute_ghost_text(
                    self.editor.text(),
                    self.editor.cursor_offset(),
                    self.completion_popup.selected_candidate(),
                );
                let ghost = if structured_ghost.is_some() {
                    structured_ghost
                } else if !self.completion_popup.is_open() {
                    self.history_autosuggest_ghost()
                } else {
                    None
                };
                let is_cont = self
                    .session
                    .as_ref()
                    .is_some_and(PtySession::is_continuation);
                let observed_panel_width: f32 = self
                    .last_bounds
                    .borrow()
                    .map_or(720.0, |(b, _)| f32::from(b.size.width));
                let panel_width = scale_width_for_viewport(
                    observed_panel_width,
                    previous_viewport_width.unwrap_or(current_viewport_width),
                    current_viewport_width,
                );
                let input_box_width = self
                    .composer_width
                    .borrow()
                    .map(|width| {
                        scale_width_for_viewport(
                            width,
                            previous_viewport_width.unwrap_or(current_viewport_width),
                            current_viewport_width,
                        )
                    })
                    .unwrap_or(panel_width);
                let font_px = self.metrics.font_size.clamp(10.0, 28.0);
                let font = Font {
                    family: SharedString::from(active_font.clone()),
                    ..Default::default()
                };
                let font_id = window.text_system().resolve_font(&font);
                let measured =
                    f32::from(window.text_system().layout_width(font_id, px(font_px), 'M'));
                let char_advance = if measured > 0.5 {
                    measured
                } else {
                    self.metrics.cell_width * (font_px / self.metrics.font_size.max(1.0))
                };
                let symbol_chars =
                    self.prompt_config.display_symbol().chars().count().max(1) as f32;
                let prefix_width = (symbol_chars * char_advance + 6.0).max(14.0);
                let composer_cols = composer_wrap_cols(input_box_width, char_advance, prefix_width);
                let line_height = (font_px * std::f32::consts::GOLDEN_RATIO).round();
                self.composer_cols_cache = composer_cols;
                self.composer_char_advance = char_advance;
                self.composer_first_prefix_width = prefix_width;
                self.composer_row_pitch = line_height + 2.0;
                let wrapped_total_rows = self.editor.wrap_lines(composer_cols, 0).len().max(1);
                let visible_rows = wrapped_total_rows.clamp(1, MAX_COMPOSER_VISIBLE_ROWS);
                let follow_state = (
                    self.editor.cursor_offset(),
                    self.editor.text().len(),
                    composer_cols,
                    wrapped_total_rows,
                );
                if self.composer_follow_state != Some(follow_state) {
                    self.composer_follow_state = Some(follow_state);
                    let (cursor_row, _) = self.editor.visual_cursor(composer_cols, 0);
                    let current_top = self.composer_scroll_top();
                    let target_top = ensure_composer_row_visible(
                        current_top,
                        cursor_row,
                        wrapped_total_rows,
                        visible_rows,
                        self.composer_row_pitch,
                    );
                    if (target_top - current_top).abs() > 0.5 {
                        self.composer_scroll_handle
                            .set_offset(point(px(0.0), px(-target_top)));
                    }
                } else {
                    let current_top = self.composer_scroll_top();
                    let clamped = clamp_composer_scroll_offset(
                        current_top,
                        wrapped_total_rows,
                        visible_rows,
                        self.composer_row_pitch,
                    );
                    if (clamped - current_top).abs() > 0.5 {
                        self.composer_scroll_handle
                            .set_offset(point(px(0.0), px(-clamped)));
                    }
                }
                let composer_width_slot = Rc::clone(&self.composer_width);
                let composer_bounds_slot = Rc::clone(&self.composer_content_bounds);
                let on_input_bounds: BoundsObserver = Rc::new(move |bounds, _scale| {
                    *composer_width_slot.borrow_mut() = Some(f32::from(bounds.size.width));
                    *composer_bounds_slot.borrow_mut() = Some(bounds);
                });
                let branch_control = if self.prompt_config.show_branch {
                    session_branch
                        .as_deref()
                        .filter(|branch| !branch.is_empty())
                        .map(|branch| self.render_git_branch_pill(branch, cx))
                } else {
                    None
                };
                let composer = render_prompt_composer(
                    &self.editor,
                    &self.prompt_config,
                    session_cwd.as_deref(),
                    session_branch.as_deref(),
                    branch_control,
                    is_cont,
                    ghost.as_deref(),
                    composer_cols,
                    &active_font,
                    self.metrics.font_size,
                    self.focused,
                    self.caret_visible,
                    &self.composer_scroll_handle,
                    Some(on_input_bounds),
                    &self.theme,
                    &self.i18n,
                );
                root = root.child(composer);

                if self.completion_popup.is_open() {
                    let (vp_w, grid_h) =
                        self.last_bounds
                            .borrow()
                            .map_or((720.0_f32, 520.0_f32), |(b, _)| {
                                (
                                    scale_width_for_viewport(
                                        f32::from(b.size.width),
                                        previous_viewport_width.unwrap_or(current_viewport_width),
                                        current_viewport_width,
                                    ),
                                    b.size.height.into(),
                                )
                            });
                    let wrapped_lines = self.editor.wrap_lines(composer_cols, 0).len().max(1);
                    let visible_rows = wrapped_lines.clamp(1, MAX_COMPOSER_VISIBLE_ROWS);
                    let line_h = self.composer_row_pitch.max(1.0);
                    let composer_height = 62.0_f32 + (visible_rows as f32 * line_h);
                    let vp_h = grid_h + composer_height;
                    let cursor_col = self.editor.visual_cursor(composer_cols, 0).1;
                    let card_width = (vp_w - 40.0).clamp(320.0, 820.0);
                    let card_left = (vp_w - card_width) * 0.5;
                    let anchor_x =
                        card_left + 13.0 + prefix_width + cursor_col as f32 * char_advance;
                    let anchor_y = (grid_h - 4.0).max(0.0);
                    let placement = compute_popup_placement(PopupPlacementRequest {
                        anchor_x,
                        anchor_y,
                        anchor_line_height: line_h,
                        viewport_width: vp_w,
                        viewport_height: vp_h,
                        desired_width: 460.0,
                        item_count: self.completion_popup.candidates.len(),
                        item_height: POPUP_ITEM_HEIGHT,
                        max_visible_items: MAX_POPUP_VISIBLE_ROWS,
                        chrome_height: POPUP_CHROME_HEIGHT,
                        margin: 8.0,
                    });
                    self.completion_popup
                        .set_visible_rows(placement.visible_items.clamp(1, MAX_POPUP_VISIBLE_ROWS));
                    let popup = render_completion_popup(
                        &self.completion_popup,
                        &active_font,
                        placement,
                        &self.theme,
                        &self.i18n,
                        cx,
                        Self::accept_completion_at,
                        Self::scroll_completion_popup,
                    );
                    root = root.child(popup);
                }

                if self.history_search.open {
                    let (vp_w, grid_h) =
                        self.last_bounds
                            .borrow()
                            .map_or((720.0_f32, 520.0_f32), |(b, _)| {
                                (
                                    scale_width_for_viewport(
                                        f32::from(b.size.width),
                                        previous_viewport_width.unwrap_or(current_viewport_width),
                                        current_viewport_width,
                                    ),
                                    b.size.height.into(),
                                )
                            });
                    let vp_h = grid_h + 160.0;
                    let placement = compute_popup_placement(PopupPlacementRequest {
                        anchor_x: vp_w * 0.5,
                        anchor_y: (grid_h - 4.0).max(0.0),
                        anchor_line_height: 56.0,
                        viewport_width: vp_w,
                        viewport_height: vp_h,
                        desired_width: 520.0,
                        item_count: self.history_search.matches.len().max(1),
                        item_height: HISTORY_SEARCH_ROW_HEIGHT,
                        max_visible_items: HISTORY_SEARCH_MAX_VISIBLE_ROWS,
                        chrome_height: HISTORY_SEARCH_CHROME_HEIGHT,
                        margin: 8.0,
                    });
                    self.history_search.set_visible_rows(
                        placement
                            .visible_items
                            .clamp(1, HISTORY_SEARCH_MAX_VISIBLE_ROWS),
                    );
                    let popup = render_history_search_popup(
                        &self.history_search,
                        placement,
                        &self.theme,
                        &self.i18n,
                        cx,
                        Self::accept_history_search_at,
                        Self::scroll_history_search,
                        Self::close_history_search,
                        Self::prev_history_search,
                        Self::next_history_search,
                    );
                    root = root.child(popup);
                }
            } else {
                let status = match session_prompt_state {
                    Some(PromptState::Running | PromptState::Submitting) if block_stream => {
                        self.i18n.t(MessageId::PromptRunning)
                    }
                    _ if block_stream => self.i18n.t(MessageId::PromptRunning),
                    _ => self.i18n.t(MessageId::StatusShellNative),
                };
                let dock = render_running_dock(
                    &self.prompt_config,
                    session_cwd.as_deref(),
                    session_branch.as_deref(),
                    &status,
                    session_flavor.as_deref(),
                    &active_font,
                    self.metrics.font_size,
                    &self.theme,
                );
                root = root.child(dock);
            }
        }

        if self.block_search.open && self.is_block_stream_active() {
            root = root.child(render_block_search_bar(
                &self.block_search,
                &self.theme,
                &self.i18n,
                cx,
                Self::close_block_search,
                Self::prev_block_search_match,
                Self::next_block_search_match,
            ));
        }

        if self.git_branch_popup.open && self.is_editor_active() {
            let popup = self.render_git_branch_popup(window, cx);
            root = root.child(popup);
        }

        if self.osc52_denied_banner {
            let msg = self.i18n.t(MessageId::SecurityOsc52Denied);
            let dismiss_label = self.i18n.t(MessageId::ActionDismiss);
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .py(px(4.0))
                    .bg(self.theme.surface_elevated)
                    .border_b_1()
                    .border_color(self.theme.warning)
                    .text_size(px(12.0))
                    .text_color(self.theme.warning)
                    .child(msg)
                    .child(toolbar_button(
                        "dismiss-osc52-banner",
                        dismiss_label,
                        false,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| {
                            view.osc52_denied_banner = false;
                            cx.notify();
                        },
                    )),
            );
        }

        if let PtySessionState::Exited(code) = self.session_state() {
            let exit_msg = self
                .i18n
                .t_args(MessageId::StatusShellExited, &[("code", code.to_string())]);
            let restart_label = self.i18n.t(MessageId::ActionRestartShell);
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(self.theme.surface)
                    .border_t_1()
                    .border_color(self.theme.border)
                    .text_size(px(12.0))
                    .text_color(self.theme.foreground_muted)
                    .child(exit_msg)
                    .child(toolbar_button(
                        "restart-shell-exited",
                        restart_label,
                        true,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| view.restart_shell(cx),
                    )),
            );
        }

        if let Some(menu) = self.context_menu {
            root = root.child(self.render_context_menu(menu, cx));
        }
        root.into_any_element()
    }
}

fn apply_theme_rgb_to_session(session: &PtySession, theme: &Theme) {
    let fg = theme.foreground.to_rgb();
    let bg = theme.background.to_rgb();
    let cur = theme.cursor.to_rgb();
    session.set_theme_rgb(
        (
            (fg.r * 255.0) as u8,
            (fg.g * 255.0) as u8,
            (fg.b * 255.0) as u8,
        ),
        (
            (bg.r * 255.0) as u8,
            (bg.g * 255.0) as u8,
            (bg.b * 255.0) as u8,
        ),
        (
            (cur.r * 255.0) as u8,
            (cur.g * 255.0) as u8,
            (cur.b * 255.0) as u8,
        ),
    );
}

fn empty_snapshot(cols: usize, rows: usize) -> GridSnapshot {
    GridSnapshot {
        cols,
        rows,
        display_offset: 0,
        history_size: 0,
        cursor: Default::default(),
        modes: Default::default(),
        lines: Vec::new(),
    }
}

fn utf16_to_utf8_offset(s: &str, utf16_offset: usize) -> usize {
    let mut utf16_count = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if utf16_count >= utf16_offset {
            return byte_idx;
        }
        utf16_count += ch.len_utf16();
    }
    s.len()
}

fn utf8_to_utf16_offset(s: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(s.len());
    let mut safe_end = clamped;
    while safe_end > 0 && !s.is_char_boundary(safe_end) {
        safe_end -= 1;
    }
    s[..safe_end].encode_utf16().count()
}
