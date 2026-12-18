//! GPUI user interface crate for SourisTerminal.
//!
//! All `gpui` usage is isolated inside this crate. Every visible text element
//! resolves through `souris-i18n` — no user-facing strings are hardcoded.

#![forbid(unsafe_code)]

pub mod block_search;
pub mod blocks;
pub mod command_palette;
pub mod completion;
pub mod components;
pub mod context_menu;
pub mod editor;
pub mod git_branch;
pub mod history_config;
pub mod history_search;
pub mod keybindings;
pub mod layout;
pub mod panes;
pub mod prompt;
pub mod session_log;
pub mod tab_strip;
pub mod tab_title;
pub mod terminal;
pub mod terminal_config;
pub mod theme;
pub mod window_config;
pub mod workflows;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, Context, Decorations, DragMoveEvent, Entity,
    FocusHandle, Focusable, Font, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, Pixels,
    Render, ResizeEdge, ScrollDelta, ScrollEvent, SharedString, Window, WindowControlArea,
    anchored, deferred, div, point, prelude::*, px, relative,
};
use souris_command_history::HistoryStore;
use souris_completion::CompletionEngine;
use souris_i18n::{I18n, Locale, MessageId};
use souris_shell_integration::{IntegrationInstall, LaunchOptions, ShellKind};
use souris_terminal_core::prompt::PromptState;
use souris_terminal_core::pty::command::PtyCommandSpec;
use souris_terminal_core::pty::session::{PtySessionConfig, PtySessionState};

use crate::command_palette::{
    CommandPaletteState, PaletteAction, PaletteEntry, render_command_palette,
};
use crate::history_config::{HistorySettings, HistorySettingsPersister};
use crate::prompt::{PromptConfig, SettingsPersister, normalize_hex_color};
use crate::session_log::SessionJournal;
use crate::window_config::{
    WindowChrome, WindowConfig, WindowSettingsPersister, clamp_window_content_size,
};
use crate::workflows::{
    Workflow, WorkflowPromptState, load_default_workflows, render_workflow_prompt,
    workflow_parameters,
};

use crate::blocks::header::truncate_header_text;
use crate::components::button::{ghost_icon_button, toolbar_button};
use crate::components::scrollbar::{compute_overflow_scrollbar_geometry, render_scrollbar};
use crate::components::tooltip::TooltipBubble;
use crate::keybindings::{AppAction, KeyStrokeSpec, Keymap};
use crate::layout::responsive::{
    ViewportBreakpoint, classify_breakpoint, compute_tab_bar_layout, fit_tab_widths,
    tab_title_truncated, tab_wheel_step, tab_width_for_title_width,
};
use crate::panes::splits::{
    LayoutRect, MAX_SPLIT_RATIO, MIN_PANE_HEIGHT, MIN_PANE_WIDTH, MIN_SPLIT_RATIO, PaneId,
    SPLIT_DIVIDER_PX, SplitAxis, SplitNode, SplitStep, split_ratio_from_pointer,
};
use crate::panes::tabs::{TabId, TabManager, TabState, hidden_tab_indices, visible_tab_window};
use crate::tab_strip::{
    AnimatedStrip, StripRect, StripTransition, TAB_ACCENT_DOT_SIZE, TAB_APPEAR_DURATION,
    TAB_CLOSE_DURATION, TAB_CLOSE_SIZE, TAB_CONTENT_GAP, TAB_CONTENT_PADDING_X, TAB_ICON_SIZE,
    TAB_ITEM_HEIGHT, TAB_ITEM_TOP, TAB_ITEMS_START_X, TAB_MOTION_DURATION, TAB_STRIP_HEIGHT,
    TAB_STRIP_INSET_X, ease_out_cubic, lerp_strip_rect, tab_drag_insertion_index,
    tab_silhouette_background,
};
use crate::tab_title::{MAX_TAB_TITLE_CHARS, normalize_custom_tab_title, resolve_tab_title};
use crate::terminal::grid_element::{
    BoundsObserver, GRID_PADDING_X, GRID_PADDING_Y, ViewportInputObserver,
};
use crate::terminal::metrics::ZOOM_STEP;
use crate::terminal::text_cache::resolve_ui_font;
use crate::terminal::view::{TerminalEvent, TerminalView};
use crate::terminal_config::{
    StartDirectory, TerminalConfig, TerminalSettingsPersister, WslDistroPersister,
    is_wsl_distro_char, parse_wsl_distro_draft, resolve_start_directory,
};
use crate::theme::{Theme, ThemePreset};

/// Sections shown in the Warp-style Settings tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    Prompt,
    Terminal,
    History,
    Window,
    Appearance,
    Keybindings,
    About,
}

/// Editable prompt fields in the Settings tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsField {
    Name,
    Color,
    Symbol,
    WindowColumns,
    WindowRows,
    HistoryMaxEntries,
    WslDistro,
}

/// Initial launch options passed from `souris-terminal` (`app`) into [`SourisRootView`].
#[derive(Debug, Clone)]
pub struct RootViewOptions {
    pub theme_preset: ThemePreset,
    pub font_family: String,
    pub font_size: f32,
    pub shell_program: String,
    pub wsl_distro: Option<String>,
    pub session_config: PtySessionConfig,
    pub history: Arc<HistoryStore>,
    pub history_settings: HistorySettings,
    pub history_settings_persister: Option<HistorySettingsPersister>,
    pub completion: Arc<CompletionEngine>,
    pub session_journal: Arc<SessionJournal>,
    pub workflows: Vec<Workflow>,
    pub keymap: Keymap,
    pub prompt: PromptConfig,
    pub settings_persister: Option<SettingsPersister>,
    pub window: WindowConfig,
    pub window_settings_persister: Option<WindowSettingsPersister>,
    pub terminal: TerminalConfig,
    pub terminal_settings_persister: Option<TerminalSettingsPersister>,
    pub wsl_distro_persister: Option<WslDistroPersister>,
    pub home_directory: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
struct PaneStartLocation {
    cwd: Option<PathBuf>,
    wsl_cwd: Option<String>,
}

fn shell_is_wsl(options: &RootViewOptions) -> bool {
    ShellKind::from_executable(&options.shell_program) == ShellKind::Wsl
}

#[derive(Debug, Clone)]
struct SplitDrag {
    tab_id: TabId,
    path: Vec<SplitStep>,
    axis: SplitAxis,
}

type SplitBoundsMap = HashMap<(TabId, Vec<SplitStep>), Bounds<Pixels>>;

#[derive(Debug, Clone)]
struct TabRenameState {
    tab_id: TabId,
    draft: String,
}

#[derive(Debug, Clone)]
struct TabDrag {
    tab_id: TabId,
}

/// Stable keys for animated items in the tab strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum StripItemKey {
    Tab(TabId),
    Settings,
    Overflow,
    NewTab,
}

/// Snapshot of a closed tab rendered briefly while its slot collapses.
struct ClosingTabGhost {
    generation: u64,
    title: String,
    rect: StripRect,
    active: bool,
}

struct TabDragGhost {
    title: String,
    width: f32,
    height: f32,
    theme: Theme,
    active: bool,
}

impl Render for TabDragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let muted = self.theme.foreground_muted;
        div()
            .relative()
            .w(px(self.width))
            .h(px(self.height))
            .overflow_hidden()
            .child(tab_silhouette_background(self.theme.surface_elevated))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h_full()
                    .gap(px(TAB_CONTENT_GAP))
                    .px(px(TAB_CONTENT_PADDING_X))
                    .text_size(px(12.0))
                    .text_color(self.theme.foreground)
                    .child(render_strip_icon(&self.theme, ">_", true, self.active))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .child(self.title.clone()),
                    )
                    .child(
                        div()
                            .w(px(TAB_CLOSE_SIZE))
                            .h(px(TAB_CLOSE_SIZE))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(TAB_CLOSE_SIZE * 0.5))
                            .text_size(px(11.0))
                            .text_color(muted)
                            .child("×"),
                    ),
            )
    }
}

/// Small favicon-like glyph badge used by tabs and drag previews.
fn render_strip_icon(theme: &Theme, glyph: &str, active: bool, accent: bool) -> AnyElement {
    let badge_bg = if accent {
        theme.accent.opacity(0.22)
    } else {
        theme.border.opacity(0.55)
    };
    let glyph_color = if accent {
        theme.accent
    } else {
        theme.foreground_muted
    };
    div()
        .w(px(TAB_ICON_SIZE))
        .h(px(TAB_ICON_SIZE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.0))
        .bg(badge_bg)
        .text_size(if glyph.chars().count() > 1 {
            px(7.5)
        } else {
            px(10.0)
        })
        .text_color(if active {
            glyph_color
        } else {
            theme.foreground_muted
        })
        .child(glyph.to_owned())
        .into_any_element()
}

fn strip_key_hash(key: StripItemKey) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

fn strip_motion_id(key: StripItemKey, generation: u64) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    strip_key_hash(key).hash(&mut hasher);
    generation.hash(&mut hasher);
    hasher.finish()
}

struct TabTitleTooltip {
    title: String,
    theme: Theme,
}

impl Render for TabTitleTooltip {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let vw = f32::from(viewport.width);
        let max_width = (vw * 0.4).clamp(180.0, 420.0).min((vw - 24.0).max(140.0));
        div()
            .max_w(px(max_width))
            .px(px(9.0))
            .py(px(6.0))
            .rounded(px(6.0))
            .bg(self.theme.surface_elevated)
            .border_1()
            .border_color(self.theme.border)
            .shadow_xl()
            .text_size(px(12.0))
            .text_color(self.theme.foreground)
            .child(self.title.clone())
    }
}

struct SplitDragGhost;

impl Render for SplitDragGhost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().w(px(0.0)).h(px(0.0))
    }
}

fn split_path_hash(path: &[SplitStep]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    hasher.finish()
}

/// Root GPUI view for a SourisTerminal window hosting adaptive tabs, recursive
/// splits, live zoom/DPI propagation, and a localized Settings drawer with hot
/// locale switching.
pub struct SourisRootView {
    i18n: I18n,
    theme: Theme,
    options: RootViewOptions,
    tabs: TabManager,
    applied_window_title: Option<String>,
    settling_tabs: Vec<TabId>,
    panes: HashMap<PaneId, Entity<TerminalView>>,
    split_container_bounds: Rc<RefCell<SplitBoundsMap>>,
    pane_subscriptions: HashMap<PaneId, gpui::Subscription>,
    renaming_tab: Option<TabRenameState>,
    settings_open: bool,
    settings_active: bool,
    settings_section: SettingsSection,
    settings_field: Option<SettingsField>,
    settings_focus_handle: FocusHandle,
    settings_name_draft: String,
    settings_color_draft: String,
    settings_symbol_draft: String,
    window_config: WindowConfig,
    settings_window_columns_draft: String,
    settings_window_rows_draft: String,
    settings_window_error: bool,
    spec_warnings_dismissed: bool,
    resolved_ui_font: Option<String>,
    zoom: f32,
    keymap: Keymap,
    prompt: PromptConfig,
    terminal_config: TerminalConfig,
    settings_wsl_draft: String,
    history_settings: HistorySettings,
    settings_history_max_draft: String,
    settings_history_max_error: bool,
    history_cleared_notice: bool,
    workflows: Vec<Workflow>,
    workflow_prompt: Option<WorkflowPromptState>,
    palette: CommandPaletteState,
    new_tab_menu: Option<gpui::Point<Pixels>>,
    tab_overflow_open: bool,
    tab_overflow_position: Option<gpui::Point<Pixels>>,
    tab_overflow_scroll_handle: gpui::ScrollHandle,
    hovered_tab: Option<TabId>,
    settings_tab_hovered: bool,
    visible_tab_ids: Vec<TabId>,
    tab_scroll_accum: f32,
    tab_animator: AnimatedStrip<StripItemKey>,
    dragging_tab: Option<TabId>,
    closing_tab: Option<ClosingTabGhost>,
    next_closing_ghost_generation: u64,
}

impl std::fmt::Debug for SourisRootView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourisRootView")
            .field("locale", &self.i18n.locale())
            .field("theme", &self.theme.preset)
            .field("tabs", &self.tabs.tabs().len())
            .field("panes", &self.panes.len())
            .finish_non_exhaustive()
    }
}

impl SourisRootView {
    /// Creates a new root window view with one initial tab and terminal pane,
    /// immediately focusing the active terminal pane so keyboard input works at launch.
    pub fn new(
        i18n: I18n,
        options: RootViewOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme =
            Theme::load_preset(options.theme_preset).expect("bundled theme JSON must be valid");
        let (tabs, _tab_id, initial_pane) = TabManager::new();
        let initial_start = PaneStartLocation {
            cwd: None,
            wsl_cwd: shell_is_wsl(&options).then(|| "~".to_owned()),
        };
        let pane_entity = Self::spawn_pane(&options, &theme, &i18n, initial_start, cx);
        let initial_focus = pane_entity.read(cx).focus_handle(cx);
        let initial_subscription = cx.subscribe(
            &pane_entity,
            |_view, _entity, _event: &TerminalEvent, cx| {
                cx.notify();
            },
        );
        let mut panes = HashMap::new();
        panes.insert(initial_pane, pane_entity);
        let mut pane_subscriptions = HashMap::new();
        pane_subscriptions.insert(initial_pane, initial_subscription);
        let keymap = options.keymap.clone();
        let prompt = options.prompt.clone().sanitized();
        let settings_focus_handle = cx.focus_handle();
        let settings_name_draft = prompt.name.clone();
        let settings_color_draft = prompt.color.clone();
        let settings_symbol_draft = prompt.symbol.clone();
        let window_config = options.window.sanitized();
        let settings_window_columns_draft = window_config.columns.to_string();
        let settings_window_rows_draft = window_config.rows.to_string();
        let terminal_config = options.terminal.sanitized();
        let settings_wsl_draft = options.wsl_distro.clone().unwrap_or_default();
        let history_settings = options.history_settings.sanitized();
        let settings_history_max_draft = history_settings.max_entries.to_string();
        let workflows = options.workflows.clone();

        window.focus(&initial_focus, cx);
        window.activate_window();
        // Re-assert focus after the first render has registered the focusable node.
        cx.defer_in(window, |view, window, cx| {
            view.focus_active_pane(window, cx);
        });

        Self {
            i18n,
            theme,
            options,
            tabs,
            applied_window_title: None,
            settling_tabs: Vec::new(),
            panes,
            split_container_bounds: Rc::new(RefCell::new(HashMap::new())),
            pane_subscriptions,
            renaming_tab: None,
            settings_open: false,
            settings_active: false,
            settings_section: SettingsSection::Prompt,
            settings_field: None,
            settings_focus_handle,
            settings_name_draft,
            settings_color_draft,
            settings_symbol_draft,
            window_config,
            settings_window_columns_draft,
            settings_window_rows_draft,
            settings_window_error: false,
            spec_warnings_dismissed: false,
            resolved_ui_font: resolve_ui_font(&window.text_system().all_font_names()),
            zoom: 1.0,
            keymap,
            prompt,
            terminal_config,
            settings_wsl_draft,
            history_settings,
            settings_history_max_draft,
            settings_history_max_error: false,
            history_cleared_notice: false,
            workflows,
            workflow_prompt: None,
            palette: CommandPaletteState::default(),
            new_tab_menu: None,
            tab_overflow_open: false,
            tab_overflow_position: None,
            tab_overflow_scroll_handle: gpui::ScrollHandle::new(),
            hovered_tab: None,
            settings_tab_hovered: false,
            visible_tab_ids: Vec::new(),
            tab_scroll_accum: 0.0,
            tab_animator: AnimatedStrip::default(),
            dragging_tab: None,
            closing_tab: None,
            next_closing_ghost_generation: 1,
        }
    }

    /// Focuses the currently active terminal pane (or Settings tab) in `window`.
    pub fn focus_active_pane(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_active {
            window.focus(&self.settings_focus_handle, cx);
            return;
        }
        let active_id = self.tabs.active_tab().active_pane;
        if let Some(pane) = self.panes.get(&active_id) {
            let handle = pane.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
    }

    fn subscribe_pane(
        &mut self,
        pane_id: PaneId,
        entity: &Entity<TerminalView>,
        cx: &mut Context<Self>,
    ) {
        let subscription = cx.subscribe(entity, |_view, _entity, _event: &TerminalEvent, cx| {
            cx.notify();
        });
        self.pane_subscriptions.insert(pane_id, subscription);
    }

    fn spawn_pane(
        options: &RootViewOptions,
        theme: &Theme,
        i18n: &I18n,
        start: PaneStartLocation,
        cx: &mut Context<Self>,
    ) -> Entity<TerminalView> {
        let (command_spec, integration_guard) = match IntegrationInstall::prepare_command(
            &options.shell_program,
            &LaunchOptions {
                cwd: start.cwd.clone(),
                wsl_distro: options.wsl_distro.clone(),
                wsl_cwd: start.wsl_cwd.clone(),
                ..Default::default()
            },
        ) {
            Ok((spec, guard)) => (spec, Some(guard)),
            Err(err) => {
                tracing::warn!(error = %err, "shell integration unavailable; falling back to raw shell");
                let mut spec = PtyCommandSpec::new(&options.shell_program);
                if let Some(path) = start.cwd {
                    spec = spec.with_cwd(path);
                }
                (spec, None)
            }
        };

        let term_theme = theme.clone();
        let term_i18n = i18n.clone();
        let font_family = options.font_family.clone();
        let font_size = options.font_size;
        let session_config = options.session_config.clone();
        let history = Arc::clone(&options.history);
        let completion = Arc::clone(&options.completion);
        let keymap = options.keymap.clone();
        let prompt = options.prompt.clone();

        cx.new(|cx| {
            TerminalView::new(
                command_spec,
                integration_guard,
                session_config,
                history,
                Arc::clone(&options.session_journal),
                options.terminal.show_previous_session,
                options.history_settings,
                completion,
                keymap,
                prompt,
                term_theme,
                term_i18n,
                font_family,
                font_size,
                options.wsl_distro.clone(),
                cx,
            )
        })
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = true;
        self.settings_active = true;
        self.settings_field = None;
        window.focus(&self.settings_focus_handle, cx);
        cx.notify();
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_open = false;
        self.settings_active = false;
        self.settings_field = None;
        self.focus_active_pane(window, cx);
        cx.notify();
    }

    fn select_settings_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings_open {
            self.settings_open = true;
        }
        self.settings_active = true;
        window.focus(&self.settings_focus_handle, cx);
        cx.notify();
    }

    fn apply_prompt_change(&mut self, prompt: PromptConfig, cx: &mut Context<Self>) {
        let sanitized = prompt.sanitized();
        if sanitized == self.prompt {
            return;
        }
        self.prompt = sanitized.clone();
        self.options.prompt = sanitized.clone();
        for pane in self.panes.values() {
            pane.update(cx, |term, cx| {
                term.set_prompt_config(sanitized.clone(), cx);
            });
        }
        if let Some(persister) = &self.options.settings_persister {
            persister.persist(&sanitized);
        }
        cx.notify();
    }

    fn apply_prompt_drafts(&mut self, cx: &mut Context<Self>) {
        let color = normalize_hex_color(&self.settings_color_draft)
            .unwrap_or_else(|| self.prompt.color.clone());
        let next = PromptConfig {
            name: self.settings_name_draft.clone(),
            color,
            symbol: self.settings_symbol_draft.clone(),
            show_cwd: self.prompt.show_cwd,
            show_branch: self.prompt.show_branch,
        };
        self.apply_prompt_change(next, cx);
    }

    fn reset_prompt_drafts(&mut self, cx: &mut Context<Self>) {
        let defaults = PromptConfig::default();
        self.settings_name_draft = defaults.name.clone();
        self.settings_color_draft = defaults.color.clone();
        self.settings_symbol_draft = defaults.symbol.clone();
        self.apply_prompt_change(defaults, cx);
    }

    fn apply_window_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = WindowConfig::from_inputs(
            &self.settings_window_columns_draft,
            &self.settings_window_rows_draft,
        ) else {
            self.settings_window_error = true;
            cx.notify();
            return;
        };
        let active_id = self.tabs.active_pane();
        let (cell_w, cell_h, area) =
            self.panes
                .get(&active_id)
                .map_or((8.4_f32, 17.5_f32, None), |pane| {
                    let term = pane.read(cx);
                    let metrics = term.metrics();
                    (
                        metrics.cell_width,
                        metrics.cell_height,
                        term.terminal_area_size(),
                    )
                });
        let viewport = window.viewport_size();
        let vw: f32 = viewport.width.into();
        let vh: f32 = viewport.height.into();
        let chrome = WindowChrome::default();
        let (chrome_w, chrome_h) = area.map_or(
            (
                chrome.horizontal_chrome,
                chrome.titlebar_height
                    + chrome.statusbar_height
                    + chrome.dock_height
                    + chrome.pane_border
                    + chrome.root_border,
            ),
            |(area_w, area_h)| ((vw - area_w).max(0.0), (vh - area_h).max(0.0)),
        );
        let target_w = config.columns as f32 * cell_w + 2.0 * GRID_PADDING_X + chrome_w;
        let target_h = config.rows as f32 * cell_h + 2.0 * GRID_PADDING_Y + chrome_h;
        let (max_w, max_h) = cx
            .primary_display()
            .map(|display| {
                let visible = display.visible_bounds();
                (
                    Some(f32::from(visible.size.width)),
                    Some(f32::from(visible.size.height)),
                )
            })
            .unwrap_or((None, None));
        let (width, height) = clamp_window_content_size(
            target_w,
            target_h,
            max_w,
            max_h,
            crate::layout::responsive::MIN_WINDOW_WIDTH,
            crate::layout::responsive::MIN_WINDOW_HEIGHT,
        );
        window.resize(gpui::size(gpui::px(width), gpui::px(height)));
        self.window_config = config;
        self.options.window = config;
        self.settings_window_columns_draft = config.columns.to_string();
        self.settings_window_rows_draft = config.rows.to_string();
        self.settings_window_error = false;
        if let Some(persister) = &self.options.window_settings_persister {
            persister.persist(&config);
        }
        cx.notify();
    }

    fn reset_window_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let defaults = WindowConfig::default();
        self.settings_window_columns_draft = defaults.columns.to_string();
        self.settings_window_rows_draft = defaults.rows.to_string();
        self.apply_window_drafts(window, cx);
    }

    fn apply_history_settings(&mut self, next: HistorySettings, cx: &mut Context<Self>) {
        let mut sanitized = next.sanitized();
        self.options.history.set_max_entries(sanitized.max_entries);
        if let Err(err) = self.options.history.set_enabled(sanitized.enabled) {
            tracing::warn!(error = %err, "failed to update command history state");
            sanitized.enabled = self.options.history.is_enabled();
        }
        self.history_settings = sanitized;
        self.options.history_settings = sanitized;
        self.settings_history_max_draft = sanitized.max_entries.to_string();
        self.settings_history_max_error = false;
        self.history_cleared_notice = false;
        for pane in self.panes.values() {
            pane.update(cx, |term, cx| term.set_history_settings(sanitized, cx));
        }
        if let Some(persister) = &self.options.history_settings_persister {
            persister.persist(&sanitized);
        }
        cx.notify();
    }

    fn apply_history_max_draft(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(max_entries) =
            HistorySettings::parse_max_entries(&self.settings_history_max_draft)
        else {
            self.settings_history_max_error = true;
            cx.notify();
            return false;
        };
        let next = HistorySettings {
            enabled: self.history_settings.enabled,
            max_entries,
            autosuggest: self.history_settings.autosuggest,
        };
        self.apply_history_settings(next, cx);
        true
    }

    fn toggle_history_enabled(&mut self, cx: &mut Context<Self>) {
        let next = HistorySettings {
            enabled: !self.history_settings.enabled,
            max_entries: self.history_settings.max_entries,
            autosuggest: self.history_settings.autosuggest,
        };
        self.apply_history_settings(next, cx);
    }

    fn toggle_history_autosuggest(&mut self, cx: &mut Context<Self>) {
        let next = HistorySettings {
            enabled: self.history_settings.enabled,
            max_entries: self.history_settings.max_entries,
            autosuggest: !self.history_settings.autosuggest,
        };
        self.apply_history_settings(next, cx);
    }

    fn clear_live_history(&mut self, cx: &mut Context<Self>) {
        self.options.history.clear();
        self.options.session_journal.clear();
        self.history_cleared_notice = true;
        cx.notify();
    }

    fn handle_settings_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.settings_field else {
            return;
        };
        let mods = event.keystroke.modifiers;
        let normalized = KeyStrokeSpec::normalize_key(&event.keystroke.key);
        match normalized.as_str() {
            "escape" => {
                if matches!(
                    field,
                    SettingsField::WindowColumns | SettingsField::WindowRows
                ) {
                    self.settings_window_columns_draft = self.window_config.columns.to_string();
                    self.settings_window_rows_draft = self.window_config.rows.to_string();
                    self.settings_window_error = false;
                }
                if field == SettingsField::HistoryMaxEntries {
                    self.settings_history_max_draft = self.history_settings.max_entries.to_string();
                    self.settings_history_max_error = false;
                }
                self.settings_field = None;
                cx.notify();
                cx.stop_propagation();
            }
            "enter" | "return" => {
                if matches!(
                    field,
                    SettingsField::WindowColumns | SettingsField::WindowRows
                ) {
                    self.apply_window_drafts(window, cx);
                }
                if field == SettingsField::HistoryMaxEntries {
                    self.apply_history_max_draft(cx);
                }
                self.settings_field = None;
                cx.notify();
                cx.stop_propagation();
            }
            "backspace" => {
                match field {
                    SettingsField::Name => {
                        self.settings_name_draft.pop();
                        self.apply_prompt_drafts(cx);
                    }
                    SettingsField::Color => {
                        self.settings_color_draft.pop();
                        self.apply_prompt_drafts(cx);
                    }
                    SettingsField::Symbol => {
                        self.settings_symbol_draft.pop();
                        self.apply_prompt_drafts(cx);
                    }
                    SettingsField::WindowColumns => {
                        self.settings_window_columns_draft.pop();
                        self.settings_window_error = false;
                        cx.notify();
                    }
                    SettingsField::WindowRows => {
                        self.settings_window_rows_draft.pop();
                        self.settings_window_error = false;
                        cx.notify();
                    }
                    SettingsField::HistoryMaxEntries => {
                        self.settings_history_max_draft.pop();
                        self.settings_history_max_error = false;
                        cx.notify();
                    }
                    SettingsField::WslDistro => {
                        self.settings_wsl_draft.pop();
                        self.apply_wsl_distro_draft(cx);
                    }
                }
                cx.stop_propagation();
            }
            _ => {
                if mods.control || mods.alt || mods.platform {
                    return;
                }
                let text = event
                    .keystroke
                    .key_char
                    .clone()
                    .or_else(|| {
                        let mut chars = event.keystroke.key.chars();
                        match (chars.next(), chars.next()) {
                            (Some(ch), None) if !ch.is_control() => Some(ch.to_string()),
                            _ => None,
                        }
                    })
                    .filter(|t| !t.chars().any(char::is_control));
                let Some(text) = text else {
                    return;
                };
                match field {
                    SettingsField::Name => {
                        if self.settings_name_draft.chars().count() < 32 {
                            self.settings_name_draft.push_str(&text);
                        }
                        self.apply_prompt_drafts(cx);
                    }
                    SettingsField::Symbol => {
                        if self.settings_symbol_draft.chars().count() < 4 {
                            self.settings_symbol_draft.push_str(&text);
                        }
                        self.apply_prompt_drafts(cx);
                    }
                    SettingsField::Color => {
                        if self.settings_color_draft.chars().count() < 9
                            && text.chars().all(|c| c.is_ascii_hexdigit() || c == '#')
                        {
                            self.settings_color_draft.push_str(&text);
                        }
                        self.apply_prompt_drafts(cx);
                    }
                    SettingsField::WindowColumns | SettingsField::WindowRows => {
                        if text.chars().all(|c| c.is_ascii_digit()) {
                            let draft = if field == SettingsField::WindowColumns {
                                &mut self.settings_window_columns_draft
                            } else {
                                &mut self.settings_window_rows_draft
                            };
                            if draft.chars().count() < 4 {
                                draft.push_str(&text);
                            }
                            self.settings_window_error = false;
                            cx.notify();
                        }
                    }
                    SettingsField::HistoryMaxEntries => {
                        if text.chars().all(|c| c.is_ascii_digit()) {
                            if self.settings_history_max_draft.chars().count() < 7 {
                                self.settings_history_max_draft.push_str(&text);
                            }
                            self.settings_history_max_error = false;
                            cx.notify();
                        }
                    }
                    SettingsField::WslDistro => {
                        if text.chars().all(is_wsl_distro_char)
                            && self.settings_wsl_draft.chars().count() < 64
                        {
                            self.settings_wsl_draft.push_str(&text);
                            self.apply_wsl_distro_draft(cx);
                        }
                    }
                }
                cx.stop_propagation();
            }
        }
    }

    /// Switches the active UI locale in place without recreating the window or PTYs.
    pub fn set_locale(&mut self, locale: Locale, cx: &mut Context<Self>) {
        self.i18n.set_locale(locale);
        if self.palette.open {
            let entries = self.palette_entries();
            self.palette.set_entries(entries);
        }
        for pane in self.panes.values() {
            pane.update(cx, |_term, cx| cx.notify());
        }
        cx.notify();
    }

    /// Toggles between bundled dark and light themes across all open panes.
    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let next = self.theme.preset.toggle();
        self.set_theme_preset(next, cx);
    }

    /// Applies an explicit [`ThemePreset`] across chrome and every open terminal pane.
    pub fn set_theme_preset(&mut self, preset: ThemePreset, cx: &mut Context<Self>) {
        if let Ok(loaded) = Theme::load_preset(preset) {
            self.theme = loaded.clone();
            for pane in self.panes.values() {
                pane.update(cx, |term, cx| {
                    term.set_theme(loaded.clone(), cx);
                });
            }
            cx.notify();
        }
    }

    fn tab_title(&self, tab: &TabState, cx: &mut Context<Self>) -> String {
        let (osc_title, cwd) = self
            .panes
            .get(&tab.active_pane)
            .map(|pane| {
                let term = pane.read(cx);
                (term.title(), term.cwd_path())
            })
            .unwrap_or((None, None));
        resolve_tab_title(
            tab.custom_title.as_deref(),
            osc_title.as_deref(),
            cwd.as_deref(),
            self.options.home_directory.as_deref(),
            self.prompt.display_name(),
        )
    }

    fn begin_tab_rename(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.tabs().get(index).cloned() else {
            return;
        };
        let title: String = self
            .tab_title(&tab, cx)
            .chars()
            .take(MAX_TAB_TITLE_CHARS)
            .collect();
        self.settings_active = false;
        self.tabs.select_tab(index);
        self.close_tab_popups();
        self.renaming_tab = Some(TabRenameState {
            tab_id: tab.id,
            draft: title,
        });
        cx.notify();
    }

    fn commit_tab_rename(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.renaming_tab.take() else {
            return;
        };
        let cleaned = normalize_custom_tab_title(&state.draft);
        if let Some(index) = self
            .tabs
            .tabs()
            .iter()
            .position(|tab| tab.id == state.tab_id)
        {
            self.tabs.rename_tab(index, cleaned);
        }
        cx.notify();
    }

    fn handle_tab_rename_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let mods = event.keystroke.modifiers;
        let key = KeyStrokeSpec::normalize_key(&event.keystroke.key);
        match key.as_str() {
            "escape" => {
                self.renaming_tab = None;
                cx.notify();
            }
            "enter" | "return" => {
                self.commit_tab_rename(cx);
            }
            "backspace" => {
                if let Some(state) = &mut self.renaming_tab {
                    state.draft.pop();
                }
                cx.notify();
            }
            _ => {
                if mods.control || mods.alt || mods.platform {
                    return;
                }
                let text = event
                    .keystroke
                    .key_char
                    .clone()
                    .or_else(|| {
                        if key == "space" {
                            Some(" ".to_owned())
                        } else {
                            let mut chars = key.chars();
                            match (chars.next(), chars.next()) {
                                (Some(ch), None) if !ch.is_control() => Some(ch.to_string()),
                                _ => None,
                            }
                        }
                    })
                    .filter(|text| !text.chars().any(char::is_control));
                let Some(text) = text else {
                    return;
                };
                if let Some(state) = &mut self.renaming_tab {
                    let remaining = MAX_TAB_TITLE_CHARS.saturating_sub(state.draft.chars().count());
                    if remaining > 0 {
                        state.draft.extend(text.chars().take(remaining));
                    }
                }
                cx.notify();
            }
        }
    }

    fn handle_tab_drag_move(
        &mut self,
        event: &DragMoveEvent<TabDrag>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.renaming_tab.is_some() {
            return;
        }
        let drag = event.drag(cx).clone();
        if self.dragging_tab != Some(drag.tab_id) {
            let dragging_id = drag.tab_id;
            self.dragging_tab = Some(dragging_id);
            self.hovered_tab = None;
            cx.notify();
            cx.spawn(async move |this, cx| {
                loop {
                    let timer = cx.background_executor().timer(Duration::from_millis(60));
                    timer.await;
                    let keep_going = this.update(cx, |view, cx| {
                        if view.dragging_tab != Some(dragging_id) {
                            return false;
                        }
                        if cx.has_active_drag() {
                            true
                        } else {
                            view.dragging_tab = None;
                            cx.notify();
                            false
                        }
                    });
                    if !matches!(keep_going, Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
        }
        if !self.visible_tab_ids.contains(&drag.tab_id) {
            return;
        }
        let Some(from) = self
            .tabs
            .tabs()
            .iter()
            .position(|tab| tab.id == drag.tab_id)
        else {
            return;
        };
        let strip_origin = f32::from(event.bounds.origin.x);
        let pointer_x = f32::from(event.event.position.x) - strip_origin;
        let mut other_centers = Vec::with_capacity(self.visible_tab_ids.len().saturating_sub(1));
        for id in &self.visible_tab_ids {
            if *id == drag.tab_id {
                continue;
            }
            if let Some(rect) = self.tab_animator.target_rect(&StripItemKey::Tab(*id)) {
                other_centers.push(rect.center_x());
            }
        }
        let slot = tab_drag_insertion_index(pointer_x, &other_centers);
        let start_global = self
            .visible_tab_ids
            .first()
            .and_then(|id| self.tabs.tabs().iter().position(|tab| tab.id == *id))
            .unwrap_or(0);
        let target = (start_global + slot).min(self.tabs.tabs().len().saturating_sub(1));
        if target != from && self.tabs.move_tab(from, target) {
            self.hovered_tab = None;
            self.close_tab_popups();
            cx.notify();
        }
    }

    fn push_closing_tab_ghost(
        &mut self,
        tab_id: TabId,
        title: String,
        active: bool,
        cx: &mut Context<Self>,
    ) {
        let now = Instant::now();
        let Some(rect) = self.tab_animator.rect_at(&StripItemKey::Tab(tab_id), now) else {
            return;
        };
        if rect.width <= 1.0 {
            return;
        }
        let generation = self.next_closing_ghost_generation;
        self.next_closing_ghost_generation = self.next_closing_ghost_generation.wrapping_add(1);
        self.closing_tab = Some(ClosingTabGhost {
            generation,
            title,
            rect,
            active,
        });
        cx.spawn(async move |this, cx| {
            let timer = cx
                .background_executor()
                .timer(TAB_CLOSE_DURATION + Duration::from_millis(24));
            timer.await;
            let _ = this.update(cx, |view, cx| {
                if view
                    .closing_tab
                    .as_ref()
                    .is_some_and(|ghost| ghost.generation == generation)
                {
                    view.closing_tab = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn handle_tab_strip_scroll(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.renaming_tab.is_some() {
            return;
        }
        let delta_down = match event.delta {
            ScrollDelta::Lines(lines) => -lines.y,
            ScrollDelta::Pixels(pixels) => -f32::from(pixels.y) / 20.0,
        };
        if delta_down.abs() < 0.001 {
            return;
        }
        self.tab_scroll_accum += delta_down;
        let step = tab_wheel_step(self.tab_scroll_accum);
        if step != 0 {
            let total = self.tabs.tabs().len();
            if total > 1 {
                let next = (self.tabs.active_index() as isize + step as isize)
                    .rem_euclid(total as isize) as usize;
                self.settings_active = false;
                self.close_tab_popups();
                self.tabs.select_tab(next);
                self.focus_active_pane(window, cx);
                cx.notify();
            }
            self.tab_scroll_accum -= step as f32;
        }
        cx.stop_propagation();
    }

    fn new_pane_start(&self, mode: StartDirectory, cx: &mut Context<Self>) -> PaneStartLocation {
        if shell_is_wsl(&self.options) {
            let active_wsl_cwd = self.panes.get(&self.tabs.active_pane()).and_then(|pane| {
                let term = pane.read(cx);
                let linux_cwd = term.wsl_cwd()?;
                let host_cwd = term.host_cwd_path()?;
                host_cwd.is_dir().then_some(linux_cwd)
            });
            let wsl_cwd = match mode {
                StartDirectory::Current => active_wsl_cwd.or_else(|| Some("~".to_owned())),
                StartDirectory::Home => Some("~".to_owned()),
            };
            return PaneStartLocation { cwd: None, wsl_cwd };
        }
        let active_cwd = self
            .panes
            .get(&self.tabs.active_pane())
            .and_then(|pane| pane.read(cx).host_cwd_path());
        let cwd = resolve_start_directory(
            mode,
            active_cwd.as_deref(),
            self.options.home_directory.as_deref(),
        );
        PaneStartLocation { cwd, wsl_cwd: None }
    }

    fn set_start_directory(&mut self, mode: StartDirectory, cx: &mut Context<Self>) {
        let next = TerminalConfig {
            start_directory: mode,
            show_previous_session: self.terminal_config.show_previous_session,
        }
        .sanitized();
        if next == self.terminal_config {
            return;
        }
        self.terminal_config = next;
        self.options.terminal = next;
        if let Some(persister) = &self.options.terminal_settings_persister {
            persister.persist(&next);
        }
        cx.notify();
    }

    fn set_show_previous_session(&mut self, show: bool, cx: &mut Context<Self>) {
        let next = TerminalConfig {
            start_directory: self.terminal_config.start_directory,
            show_previous_session: show,
        }
        .sanitized();
        if next == self.terminal_config {
            return;
        }
        self.terminal_config = next;
        self.options.terminal = next;
        for pane in self.panes.values() {
            pane.update(cx, |term, cx| term.set_show_previous_session(show, cx));
        }
        if let Some(persister) = &self.options.terminal_settings_persister {
            persister.persist(&next);
        }
        cx.notify();
    }

    fn apply_wsl_distro_draft(&mut self, cx: &mut Context<Self>) {
        let next = parse_wsl_distro_draft(&self.settings_wsl_draft);
        if self.options.wsl_distro == next {
            return;
        }
        self.options.wsl_distro = next.clone();
        if let Some(persister) = &self.options.wsl_distro_persister {
            persister.persist(next);
        }
        cx.notify();
    }

    /// Opens a new tab with a fresh shell session.
    pub fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_tab_in(self.terminal_config.start_directory, window, cx);
    }

    /// Opens a new tab starting in `mode` (current pane directory or home).
    pub fn new_tab_in(
        &mut self,
        mode: StartDirectory,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = self.new_pane_start(mode, cx);
        let (tab_id, pane_id) = self.tabs.add_tab();
        if !self.settling_tabs.contains(&tab_id) {
            self.settling_tabs.push(tab_id);
        }
        let entity = Self::spawn_pane(&self.options, &self.theme, &self.i18n, start, cx);
        entity.update(cx, |term, cx| term.set_zoom(self.zoom, cx));
        self.subscribe_pane(pane_id, &entity, cx);
        self.panes.insert(pane_id, entity);
        self.settings_active = false;
        self.new_tab_menu = None;
        self.tab_overflow_open = false;
        self.focus_active_pane(window, cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let deadline = Instant::now() + Duration::from_millis(1_500);
            loop {
                let timer = cx.background_executor().timer(Duration::from_millis(120));
                timer.await;
                let keep_going = this.update(cx, |view, cx| {
                    if !view.settling_tabs.contains(&tab_id) {
                        return false;
                    }
                    let ready = view.panes.get(&pane_id).is_some_and(|pane| {
                        matches!(pane.read(cx).prompt_state(), Some(PromptState::PromptReady))
                    });
                    if ready || Instant::now() >= deadline {
                        view.settling_tabs.retain(|id| *id != tab_id);
                        cx.notify();
                        false
                    } else {
                        true
                    }
                });
                if !matches!(keep_going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Splits the currently focused pane horizontally or vertically.
    pub fn split_active_pane(
        &mut self,
        axis: SplitAxis,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = self.new_pane_start(self.terminal_config.start_directory, cx);
        if let Some(new_pane) = self.tabs.split_active(axis) {
            let entity = Self::spawn_pane(&self.options, &self.theme, &self.i18n, start, cx);
            entity.update(cx, |term, cx| term.set_zoom(self.zoom, cx));
            self.subscribe_pane(new_pane, &entity, cx);
            self.panes.insert(new_pane, entity);
            self.settings_active = false;
            self.focus_active_pane(window, cx);
            cx.notify();
        }
    }

    /// Closes the active pane (or its tab if it was the last pane in that tab).
    pub fn close_active_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let closing_ghost = {
            let tab = self.tabs.active_tab();
            if tab.root.is_leaf() && self.tabs.tabs().len() > 1 {
                Some((tab.id, self.tab_title(tab, cx)))
            } else {
                None
            }
        };
        if let Some((tab_id, title)) = closing_ghost {
            self.push_closing_tab_ghost(tab_id, title, true, cx);
        }
        if let Some(removed) = self.tabs.close_active_pane() {
            self.panes.remove(&removed);
            self.pane_subscriptions.remove(&removed);
            self.renaming_tab = None;
            self.focus_active_pane(window, cx);
            cx.notify();
        }
    }

    /// Closes a specific split pane (or no-op if it is the only pane in its tab).
    pub fn close_pane(&mut self, pane_id: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.close_pane(pane_id).is_some() {
            self.panes.remove(&pane_id);
            self.pane_subscriptions.remove(&pane_id);
            self.renaming_tab = None;
            self.focus_active_pane(window, cx);
            cx.notify();
        }
    }

    fn reset_split_ratio(&mut self, tab_id: TabId, path: Vec<SplitStep>, cx: &mut Context<Self>) {
        if self.tabs.active_tab().id != tab_id {
            return;
        }
        if self.tabs.active_tab_mut().root.reset_ratio_at_path(&path) {
            cx.notify();
        }
    }

    fn handle_split_drag(
        &mut self,
        event: &DragMoveEvent<SplitDrag>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let drag = event.drag(cx).clone();
        if self.tabs.active_tab().id != drag.tab_id {
            return;
        }
        let bounds = self
            .split_container_bounds
            .borrow()
            .get(&(drag.tab_id, drag.path.clone()))
            .copied();
        let Some(bounds) = bounds else {
            return;
        };
        let rect = LayoutRect {
            x: f32::from(bounds.origin.x),
            y: f32::from(bounds.origin.y),
            width: f32::from(bounds.size.width),
            height: f32::from(bounds.size.height),
        };
        let ratio = split_ratio_from_pointer(
            drag.axis,
            rect,
            f32::from(event.event.position.x),
            f32::from(event.event.position.y),
        );
        if self
            .tabs
            .active_tab_mut()
            .root
            .set_ratio_at_path(&drag.path, ratio)
        {
            cx.notify();
        }
    }

    /// Closes a specific tab by index (no-op if it is the last tab).
    pub fn close_tab_at(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.tabs().len() <= 1 || idx >= self.tabs.tabs().len() {
            return;
        }
        let tab = self.tabs.tabs()[idx].clone();
        let active = !self.settings_active && idx == self.tabs.active_index();
        let title = self.tab_title(&tab, cx);
        self.push_closing_tab_ghost(tab.id, title, active, cx);
        let Some(removed_panes) = self.tabs.close_tab(idx) else {
            return;
        };
        for pane_id in removed_panes {
            self.panes.remove(&pane_id);
            self.pane_subscriptions.remove(&pane_id);
        }
        self.renaming_tab = None;
        self.focus_active_pane(window, cx);
        cx.notify();
    }

    /// Adjusts zoom uniformly across every open pane.
    pub fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.zoom = zoom.clamp(
            crate::terminal::metrics::MIN_ZOOM,
            crate::terminal::metrics::MAX_ZOOM,
        );
        for pane in self.panes.values() {
            pane.update(cx, |term, cx| term.set_zoom(self.zoom, cx));
        }
        cx.notify();
    }

    /// Returns the active localization handle.
    pub fn i18n(&self) -> &I18n {
        &self.i18n
    }

    /// Returns the active theme.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    fn palette_entries(&self) -> Vec<PaletteEntry> {
        let definitions: &[(PaletteAction, Option<AppAction>, MessageId)] = &[
            (
                PaletteAction::NewTab,
                Some(AppAction::NewTab),
                MessageId::TabNew,
            ),
            (
                PaletteAction::NewTabHome,
                None,
                MessageId::TabNewHomeDirectory,
            ),
            (
                PaletteAction::SplitRight,
                Some(AppAction::SplitRight),
                MessageId::PaneSplitRight,
            ),
            (
                PaletteAction::SplitDown,
                Some(AppAction::SplitDown),
                MessageId::PaneSplitDown,
            ),
            (
                PaletteAction::ClosePane,
                Some(AppAction::ClosePane),
                MessageId::PaneClose,
            ),
            (
                PaletteAction::OpenSettings,
                Some(AppAction::OpenSettings),
                MessageId::MenuSettings,
            ),
            (
                PaletteAction::ToggleTheme,
                None,
                MessageId::ActionToggleTheme,
            ),
            (
                PaletteAction::CycleLocale,
                Some(AppAction::CycleLocale),
                MessageId::SettingsActionCycleLocale,
            ),
            (
                PaletteAction::ZoomIn,
                Some(AppAction::ZoomIn),
                MessageId::MenuZoomIn,
            ),
            (
                PaletteAction::ZoomOut,
                Some(AppAction::ZoomOut),
                MessageId::MenuZoomOut,
            ),
            (
                PaletteAction::ZoomReset,
                Some(AppAction::ZoomReset),
                MessageId::MenuZoomReset,
            ),
            (
                PaletteAction::FindBlocks,
                Some(AppAction::FindBlocks),
                MessageId::ActionFindBlocks,
            ),
            (
                PaletteAction::HistorySearch,
                Some(AppAction::HistorySearch),
                MessageId::ActionHistorySearch,
            ),
            (
                PaletteAction::RerunLastBlock,
                None,
                MessageId::ActionRerunLastBlock,
            ),
            (
                PaletteAction::ClearBlocks,
                Some(AppAction::ClearBlocks),
                MessageId::ActionClearBlocks,
            ),
            (
                PaletteAction::ToggleHistoryAutosuggest,
                None,
                MessageId::SettingsHistoryAutosuggest,
            ),
        ];
        let mut entries: Vec<PaletteEntry> = definitions
            .iter()
            .map(|&(action, app_action, label_id)| {
                let shortcut = app_action.and_then(|wanted| {
                    self.keymap
                        .bindings
                        .iter()
                        .find(|binding| binding.action == wanted)
                        .map(|binding| format_key_stroke(&binding.stroke))
                });
                PaletteEntry {
                    action,
                    label: self.i18n.t(label_id),
                    shortcut,
                }
            })
            .collect();
        for (idx, workflow) in self.workflows.iter().enumerate() {
            entries.push(PaletteEntry {
                action: PaletteAction::Workflow(idx),
                label: self.i18n.t_args(
                    MessageId::PaletteWorkflowLabel,
                    &[("name", workflow.name.clone())],
                ),
                shortcut: None,
            });
        }
        entries.push(PaletteEntry {
            action: PaletteAction::ReloadWorkflows,
            label: self.i18n.t(MessageId::ActionReloadWorkflows),
            shortcut: None,
        });
        entries
    }

    fn open_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.palette_entries();
        self.palette.open(entries);
        self.close_tab_popups();
        self.settings_active = false;
        self.focus_active_pane(window, cx);
        cx.notify();
    }

    fn close_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette.close();
        self.focus_active_pane(window, cx);
        cx.notify();
    }

    fn apply_palette_action(
        &mut self,
        action: PaletteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            PaletteAction::NewTab => self.new_tab(window, cx),
            PaletteAction::NewTabHome => {
                self.new_tab_in(StartDirectory::Home, window, cx);
            }
            PaletteAction::SplitRight => {
                self.split_active_pane(SplitAxis::Horizontal, window, cx);
            }
            PaletteAction::SplitDown => {
                self.split_active_pane(SplitAxis::Vertical, window, cx);
            }
            PaletteAction::ClosePane => self.close_active_pane(window, cx),
            PaletteAction::OpenSettings => self.open_settings(window, cx),
            PaletteAction::ToggleTheme => {
                self.toggle_theme(cx);
                self.focus_active_pane(window, cx);
            }
            PaletteAction::CycleLocale => {
                self.set_locale(self.i18n.locale().next(), cx);
                self.focus_active_pane(window, cx);
            }
            PaletteAction::ZoomIn => {
                self.set_zoom(self.zoom + ZOOM_STEP, cx);
                self.focus_active_pane(window, cx);
            }
            PaletteAction::ZoomOut => {
                self.set_zoom(self.zoom - ZOOM_STEP, cx);
                self.focus_active_pane(window, cx);
            }
            PaletteAction::ZoomReset => {
                self.set_zoom(1.0, cx);
                self.focus_active_pane(window, cx);
            }
            PaletteAction::FindBlocks => {
                self.active_pane_update(cx, |term, cx| term.open_find(cx));
                self.focus_active_pane(window, cx);
            }
            PaletteAction::HistorySearch => {
                self.active_pane_update(cx, |term, cx| term.open_history_search(cx));
                self.focus_active_pane(window, cx);
            }
            PaletteAction::RerunLastBlock => {
                self.active_pane_update(cx, |term, cx| term.rerun_last_block(cx));
                self.focus_active_pane(window, cx);
            }
            PaletteAction::ClearBlocks => {
                self.active_pane_update(cx, |term, cx| term.clear_blocks(cx));
                self.focus_active_pane(window, cx);
            }
            PaletteAction::ToggleHistoryAutosuggest => {
                self.toggle_history_autosuggest(cx);
                self.focus_active_pane(window, cx);
            }
            PaletteAction::Workflow(idx) => {
                if let Some(workflow) = self.workflows.get(idx).cloned() {
                    if workflow_parameters(&workflow.command).is_empty() {
                        self.insert_command_into_active(&workflow.command, window, cx);
                    } else if let Some(prompt) = WorkflowPromptState::new(workflow) {
                        self.workflow_prompt = Some(prompt);
                        self.focus_active_pane(window, cx);
                    }
                }
                cx.notify();
            }
            PaletteAction::ReloadWorkflows => {
                self.workflows = load_default_workflows();
                if self.palette.open {
                    let entries = self.palette_entries();
                    self.palette.set_entries(entries);
                }
                self.focus_active_pane(window, cx);
                cx.notify();
            }
        }
    }

    fn insert_command_into_active(
        &mut self,
        command: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let command = command.to_owned();
        self.active_pane_update(cx, |term, cx| term.insert_command_draft(&command, cx));
        self.focus_active_pane(window, cx);
        cx.notify();
    }

    fn focus_workflow_field(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(state) = self.workflow_prompt.as_mut() {
            state.active = idx;
            cx.notify();
        }
    }

    fn handle_workflow_prompt_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(state) = self.workflow_prompt.as_mut() else {
            return false;
        };
        let key = KeyStrokeSpec::normalize_key(&event.keystroke.key);
        let mods = event.keystroke.modifiers;
        let mut submit: Option<String> = None;
        let mut cancel = false;
        if key == "escape" {
            cancel = true;
        } else if key == "tab" || key == "down" {
            state.active = (state.active + 1) % state.params.len();
        } else if key == "up" {
            state.active = if state.active == 0 {
                state.params.len() - 1
            } else {
                state.active - 1
            };
        } else if key == "enter" || key == "return" {
            if state.active + 1 < state.params.len() {
                state.active += 1;
            } else if let Some(command) = state.expanded_command() {
                submit = Some(command);
            }
        } else if key == "backspace" {
            state.values[state.active].pop();
        } else if key == "space" && !mods.control && !mods.alt {
            state.values[state.active].push(' ');
        } else if !mods.control && !mods.alt {
            let text = event
                .keystroke
                .key_char
                .clone()
                .or_else(|| {
                    let mut chars = event.keystroke.key.chars();
                    match (chars.next(), chars.next()) {
                        (Some(ch), None) if !ch.is_control() && ch != ' ' => Some(ch.to_string()),
                        _ => None,
                    }
                })
                .filter(|text| !text.chars().any(char::is_control));
            if let Some(text) = text {
                state.values[state.active].push_str(&text);
            }
        }
        if cancel {
            self.workflow_prompt = None;
            self.focus_active_pane(window, cx);
            cx.notify();
        } else if let Some(command) = submit {
            self.workflow_prompt = None;
            self.insert_command_into_active(&command, window, cx);
        } else {
            cx.notify();
        }
        true
    }

    fn active_pane_update(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut TerminalView, &mut Context<TerminalView>),
    ) {
        let active = self.tabs.active_pane();
        if let Some(pane) = self.panes.get(&active) {
            pane.update(cx, update);
        }
    }

    fn accept_palette_at(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let action = self.palette.action_at(idx);
        self.palette.close();
        if let Some(action) = action {
            self.apply_palette_action(action, window, cx);
        } else {
            self.focus_active_pane(window, cx);
        }
        cx.notify();
    }

    fn handle_window_shortcuts(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.renaming_tab.is_some() {
            self.handle_tab_rename_key(event, cx);
            cx.stop_propagation();
            return;
        }
        if self.workflow_prompt.is_some() && self.handle_workflow_prompt_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        if self.palette.open {
            let key = KeyStrokeSpec::normalize_key(&event.keystroke.key);
            let mods = event.keystroke.modifiers;
            if key == "escape" || (mods.control && mods.shift && key == "p") {
                self.close_command_palette(window, cx);
                cx.stop_propagation();
                return;
            }
            if key == "enter" || key == "return" {
                let idx = self.palette.selected;
                self.accept_palette_at(idx, window, cx);
                cx.stop_propagation();
                return;
            }
            if key == "up" {
                self.palette.select_prev();
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if key == "down" {
                self.palette.select_next();
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if key == "backspace" {
                let mut query = self.palette.query.clone();
                query.pop();
                let entries = self.palette_entries();
                self.palette.update_query(query, &entries);
                cx.notify();
                cx.stop_propagation();
                return;
            }
            if key == "space" && !mods.control && !mods.alt {
                let query = format!("{} ", self.palette.query);
                let entries = self.palette_entries();
                self.palette.update_query(query, &entries);
                cx.notify();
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
                    let query = format!("{}{}", self.palette.query, text);
                    let entries = self.palette_entries();
                    self.palette.update_query(query, &entries);
                    cx.notify();
                }
            }
            cx.stop_propagation();
            return;
        }
        if (self.new_tab_menu.is_some() || self.tab_overflow_open)
            && KeyStrokeSpec::normalize_key(&event.keystroke.key) == "escape"
        {
            self.close_tab_popups();
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let mods = event.keystroke.modifiers;
        let stroke =
            KeyStrokeSpec::from_parts(mods.control, mods.shift, mods.alt, &event.keystroke.key);
        let active_pane = self.tabs.active_pane();
        let in_raw_mode = self
            .panes
            .get(&active_pane)
            .is_none_or(|pane| !pane.read(cx).is_editor_active());
        let Some(action) = self.keymap.resolve(&stroke, in_raw_mode) else {
            return;
        };
        match action {
            AppAction::NewTab => {
                self.new_tab(window, cx);
                cx.stop_propagation();
            }
            AppAction::ClosePane => {
                self.close_active_pane(window, cx);
                cx.stop_propagation();
            }
            AppAction::SplitRight => {
                self.split_active_pane(SplitAxis::Horizontal, window, cx);
                cx.stop_propagation();
            }
            AppAction::SplitDown => {
                self.split_active_pane(SplitAxis::Vertical, window, cx);
                cx.stop_propagation();
            }
            AppAction::CycleLocale => {
                self.set_locale(self.i18n.locale().next(), cx);
                cx.stop_propagation();
            }
            AppAction::OpenSettings => {
                self.open_settings(window, cx);
                cx.stop_propagation();
            }
            AppAction::CommandPalette => {
                self.open_command_palette(window, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    fn render_split_node(
        &self,
        node: &SplitNode,
        active_pane: PaneId,
        tab_id: TabId,
        path: &[SplitStep],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match node {
            SplitNode::Leaf(pane_id) => {
                let is_active = *pane_id == active_pane;
                let border = if is_active && self.panes.len() > 1 {
                    self.theme.accent
                } else {
                    self.theme.border
                };
                let pid = *pane_id;
                let show_close = !self.tabs.active_tab().root.is_leaf();
                let mut wrapper = div()
                    .id(("pane-leaf", pid.0))
                    .relative()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .size_full()
                    .border_1()
                    .border_color(border)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _ev, window, cx| {
                            view.settings_active = false;
                            view.tabs.active_tab_mut().active_pane = pid;
                            view.focus_active_pane(window, cx);
                            cx.notify();
                        }),
                    );
                if let Some(entity) = self.panes.get(pane_id) {
                    wrapper = wrapper.child(entity.clone());
                }
                if show_close {
                    let pane_close_label = self.i18n.t(MessageId::PaneClose);
                    let pane_close_theme = self.theme.clone();
                    wrapper = wrapper.child(
                        div()
                            .id(("pane-close-btn", pid.0))
                            .absolute()
                            .top(px(6.0))
                            .right(px(6.0))
                            .w(px(22.0))
                            .h(px(20.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.0))
                            .bg(self.theme.surface_elevated)
                            .border_1()
                            .border_color(self.theme.border)
                            .text_size(px(12.0))
                            .text_color(self.theme.foreground_muted)
                            .cursor_pointer()
                            .occlude()
                            .hover(|style| {
                                style
                                    .bg(self.theme.error)
                                    .text_color(self.theme.accent_foreground)
                            })
                            .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |view, _ev, window, cx| {
                                cx.stop_propagation();
                                view.close_pane(pid, window, cx);
                            }))
                            .hoverable_tooltip(move |_window, cx| {
                                cx.new(|_| {
                                    TooltipBubble::new(
                                        &pane_close_theme,
                                        pane_close_label.clone(),
                                        None::<String>,
                                    )
                                })
                                .into()
                            })
                            .tooltip_show_delay(Duration::from_millis(180))
                            .child("×"),
                    );
                }
                wrapper.into_any_element()
            }
            SplitNode::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let r1 = ratio.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO);
                let r2 = 1.0 - r1;
                let min_w = px(MIN_PANE_WIDTH.min(120.0));
                let min_h = px(MIN_PANE_HEIGHT.min(80.0));
                let (first_min_w, first_min_h, second_min_w, second_min_h) = match axis {
                    SplitAxis::Horizontal => (min_w, px(0.0), min_w, px(0.0)),
                    SplitAxis::Vertical => (px(0.0), min_h, px(0.0), min_h),
                };
                let node_path = path.to_vec();
                let mut first_path = node_path.clone();
                first_path.push(SplitStep::First);
                let mut second_path = node_path.clone();
                second_path.push(SplitStep::Second);
                let first_el = div()
                    .flex_basis(relative(r1))
                    .flex_grow(1.0)
                    .flex_shrink(1.0)
                    .min_w(first_min_w)
                    .min_h(first_min_h)
                    .child(self.render_split_node(first, active_pane, tab_id, &first_path, cx));
                let second_el = div()
                    .flex_basis(relative(r2))
                    .flex_grow(1.0)
                    .flex_shrink(1.0)
                    .min_w(second_min_w)
                    .min_h(second_min_h)
                    .child(self.render_split_node(second, active_pane, tab_id, &second_path, cx));

                let drag_path = node_path.clone();
                let reset_path = node_path.clone();
                let divider_axis = *axis;
                let divider_id = ("split-divider", tab_id.0 ^ split_path_hash(&node_path));
                let divider = match axis {
                    SplitAxis::Horizontal => div()
                        .id(divider_id)
                        .w(px(SPLIT_DIVIDER_PX))
                        .h_full()
                        .flex_none()
                        .bg(self.theme.border)
                        .cursor_ew_resize(),
                    SplitAxis::Vertical => div()
                        .id(divider_id)
                        .h(px(SPLIT_DIVIDER_PX))
                        .w_full()
                        .flex_none()
                        .bg(self.theme.border)
                        .cursor_ns_resize(),
                }
                .hover(|style| style.bg(self.theme.accent))
                .on_drag(
                    SplitDrag {
                        tab_id,
                        path: drag_path,
                        axis: divider_axis,
                    },
                    |_drag, _offset, _window, cx| cx.new(|_| SplitDragGhost),
                )
                .on_drag_move::<SplitDrag>(cx.listener(Self::handle_split_drag))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, ev: &MouseDownEvent, _window, cx| {
                        if ev.click_count == 2 {
                            view.reset_split_ratio(tab_id, reset_path.clone(), cx);
                        }
                    }),
                );

                let bounds_slot = Rc::clone(&self.split_container_bounds);
                let bounds_key = (tab_id, node_path);
                let on_bounds: BoundsObserver = Rc::new(move |bounds, _scale| {
                    bounds_slot.borrow_mut().insert(bounds_key.clone(), bounds);
                });
                let observer = ViewportInputObserver::new(Some(on_bounds), None);

                let container = match axis {
                    SplitAxis::Horizontal => div()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .relative()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .size_full(),
                    SplitAxis::Vertical => div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .relative()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .size_full(),
                };
                container
                    .child(first_el)
                    .child(divider)
                    .child(second_el)
                    .child(div().absolute().inset_0().child(observer))
                    .into_any_element()
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn settings_text_field(
        &self,
        id: &'static str,
        field: SettingsField,
        label: String,
        value: &str,
        placeholder: &str,
        invalid: bool,
        show_swatch: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.settings_field == Some(field);
        let handle = self.settings_focus_handle.clone();
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .min_h(px(30.0))
            .px(px(9.0))
            .py(px(5.0))
            .rounded(px(4.0))
            .bg(self.theme.background)
            .border_1()
            .border_color(if invalid {
                self.theme.error
            } else if focused {
                self.theme.accent
            } else {
                self.theme.border
            })
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _ev, window, cx| {
                    view.settings_field = Some(field);
                    window.focus(&handle, cx);
                    cx.notify();
                }),
            );
        if show_swatch {
            row = row.child(
                div()
                    .w(px(14.0))
                    .h(px(14.0))
                    .rounded(px(3.0))
                    .bg(self.prompt.resolved_color(&self.theme)),
            );
        }
        if value.is_empty() {
            row = row.child(
                div()
                    .text_color(self.theme.foreground_muted)
                    .child(placeholder.to_owned()),
            );
        } else {
            row = row.child(
                div()
                    .text_color(self.theme.foreground)
                    .child(value.to_owned()),
            );
        }
        if focused {
            row = row.child(
                div()
                    .w(px(2.0))
                    .h(px(16.0))
                    .rounded(px(1.0))
                    .bg(self.theme.cursor),
            );
        }
        div()
            .id(id)
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(self.theme.foreground_muted)
                    .child(label),
            )
            .child(row)
            .into_any_element()
    }

    fn render_prompt_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let color_valid = normalize_hex_color(&self.settings_color_draft).is_some();
        let color_invalid_label = self.i18n.t(MessageId::SettingsColorInvalid);
        let name_label = self.i18n.t(MessageId::SettingsPromptName);
        let color_label = self.i18n.t(MessageId::SettingsPromptColor);
        let symbol_label = self.i18n.t(MessageId::SettingsPromptSymbol);
        let show_cwd_label = self.i18n.t(MessageId::SettingsPromptShowCwd);
        let show_branch_label = self.i18n.t(MessageId::SettingsPromptShowBranch);
        let preview_label = self.i18n.t(MessageId::SettingsPromptPreview);
        let reset_label = self.i18n.t(MessageId::SettingsPromptReset);
        let on_label = self.i18n.t(MessageId::SettingsEnabled);
        let off_label = self.i18n.t(MessageId::SettingsDisabled);
        let placeholder = self.i18n.t(MessageId::PromptRunCommands);

        let name_field = self.settings_text_field(
            "settings-prompt-name-field",
            SettingsField::Name,
            name_label,
            &self.settings_name_draft,
            "Souris",
            false,
            false,
            cx,
        );
        let color_field = self.settings_text_field(
            "settings-prompt-color-field",
            SettingsField::Color,
            color_label,
            &self.settings_color_draft,
            "#89b4fa",
            !color_valid,
            true,
            cx,
        );
        let symbol_field = self.settings_text_field(
            "settings-prompt-symbol-field",
            SettingsField::Symbol,
            symbol_label,
            &self.settings_symbol_draft,
            "❯",
            false,
            false,
            cx,
        );

        let swatch_colors = [
            "#89b4fa", "#a6e3a1", "#f9e2af", "#f38ba8", "#cba6f7", "#94e2d5", "#fab387", "#cdd6f4",
        ];
        let mut swatches = div().flex().flex_row().items_center().gap(px(6.0));
        for (swatch_idx, hex) in swatch_colors.into_iter().enumerate() {
            let handle = self.settings_focus_handle.clone();
            let swatch_tooltip = self.i18n.t_args(
                MessageId::SettingsPromptColorSwatch,
                &[("color", hex.to_owned())],
            );
            let swatch_theme = self.theme.clone();
            swatches = swatches.child(
                div()
                    .id(("prompt-swatch", swatch_idx))
                    .w(px(20.0))
                    .h(px(20.0))
                    .rounded(px(4.0))
                    .bg(crate::theme::parse_hex_color(hex))
                    .border_1()
                    .border_color(self.theme.border)
                    .cursor_pointer()
                    .hover(|style| style.border_color(self.theme.accent))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _ev, window, cx| {
                            view.settings_color_draft = hex.to_owned();
                            view.settings_field = Some(SettingsField::Color);
                            view.apply_prompt_drafts(cx);
                            window.focus(&handle, cx);
                            cx.notify();
                        }),
                    )
                    .hoverable_tooltip(move |_window, cx| {
                        cx.new(|_| {
                            TooltipBubble::new(
                                &swatch_theme,
                                swatch_tooltip.clone(),
                                None::<String>,
                            )
                        })
                        .into()
                    })
                    .tooltip_show_delay(Duration::from_millis(180)),
            );
        }

        let cwd_enabled = self.prompt.show_cwd;
        let branch_enabled = self.prompt.show_branch;
        let mut toggles = div().flex().flex_row().items_center().gap(px(8.0));
        toggles = toggles
            .child(toolbar_button(
                "settings-toggle-cwd",
                format!(
                    "{show_cwd_label}: {}",
                    if cwd_enabled { &on_label } else { &off_label }
                ),
                cwd_enabled,
                &self.theme,
                cx,
                |view, _ev, _win, cx| {
                    let mut next = view.prompt.clone();
                    next.show_cwd = !next.show_cwd;
                    view.apply_prompt_change(next, cx);
                },
            ))
            .child(toolbar_button(
                "settings-toggle-branch",
                format!(
                    "{show_branch_label}: {}",
                    if branch_enabled {
                        &on_label
                    } else {
                        &off_label
                    }
                ),
                branch_enabled,
                &self.theme,
                cx,
                |view, _ev, _win, cx| {
                    let mut next = view.prompt.clone();
                    next.show_branch = !next.show_branch;
                    view.apply_prompt_change(next, cx);
                },
            ));

        let prompt_color = self.prompt.resolved_color(&self.theme);
        let preview = div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .w_full()
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(5.0))
            .bg(self.theme.surface)
            .border_1()
            .border_color(self.theme.border)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(11.0))
                    .child(
                        div()
                            .text_color(prompt_color)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(self.prompt.display_name().to_owned()),
                    )
                    .child(
                        div()
                            .text_color(self.theme.foreground_muted)
                            .child(if self.prompt.show_cwd { "▸ ~" } else { "" }),
                    )
                    .child(div().text_color(self.theme.success).child(
                        if self.prompt.show_branch {
                            "⎇ main"
                        } else {
                            ""
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(self.theme.foreground)
                    .child(
                        div()
                            .text_color(prompt_color)
                            .font_weight(gpui::FontWeight::BOLD)
                            .child(self.prompt.display_symbol().to_owned()),
                    )
                    .child(
                        div()
                            .text_color(self.theme.foreground_muted)
                            .child(placeholder),
                    ),
            );

        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .max_w(px(620.0))
            .child(name_field)
            .child(color_field);
        if !color_valid {
            col = col.child(
                div()
                    .text_size(px(11.0))
                    .text_color(self.theme.error)
                    .child(color_invalid_label),
            );
        }
        col.child(swatches)
            .child(symbol_field)
            .child(toggles)
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(self.theme.foreground_muted)
                    .mt(px(4.0))
                    .child(preview_label),
            )
            .child(preview)
            .child(toolbar_button(
                "settings-prompt-reset",
                reset_label,
                false,
                &self.theme,
                cx,
                |view, _ev, _win, cx| view.reset_prompt_drafts(cx),
            ))
            .into_any_element()
    }

    fn render_window_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let columns_label = self.i18n.t(MessageId::SettingsWindowColumns);
        let rows_label = self.i18n.t(MessageId::SettingsWindowRows);
        let apply_label = self.i18n.t(MessageId::SettingsWindowApply);
        let reset_label = self.i18n.t(MessageId::SettingsWindowReset);
        let invalid_label = self.i18n.t(MessageId::SettingsWindowInvalid);
        let invalid = self.settings_window_error;
        let columns_field = self.settings_text_field(
            "settings-window-columns-field",
            SettingsField::WindowColumns,
            columns_label,
            &self.settings_window_columns_draft,
            "116",
            invalid,
            false,
            cx,
        );
        let rows_field = self.settings_text_field(
            "settings-window-rows-field",
            SettingsField::WindowRows,
            rows_label,
            &self.settings_window_rows_draft,
            "24",
            invalid,
            false,
            cx,
        );
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .max_w(px(420.0))
            .child(columns_field)
            .child(rows_field);
        if invalid {
            col = col.child(
                div()
                    .text_size(px(11.0))
                    .text_color(self.theme.error)
                    .child(invalid_label),
            );
        }
        col.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(toolbar_button(
                    "settings-window-apply",
                    apply_label,
                    true,
                    &self.theme,
                    cx,
                    |view, _ev, window, cx| view.apply_window_drafts(window, cx),
                ))
                .child(toolbar_button(
                    "settings-window-reset",
                    reset_label,
                    false,
                    &self.theme,
                    cx,
                    |view, _ev, window, cx| view.reset_window_drafts(window, cx),
                )),
        )
        .into_any_element()
    }

    fn close_tab_popups(&mut self) {
        self.new_tab_menu = None;
        self.tab_overflow_open = false;
        self.tab_overflow_position = None;
    }

    fn select_hidden_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.promote_tab_to_front(index) {
            self.settings_active = false;
            self.tab_overflow_open = false;
            self.tab_overflow_position = None;
            self.focus_active_pane(window, cx);
            cx.notify();
        }
    }

    fn render_tab_strip(
        &mut self,
        tab_bar_budget: f32,
        hidden_indices: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.dragging_tab.is_some() && !cx.has_active_drag() {
            self.dragging_tab = None;
        }
        let live_tab_ids: Vec<TabId> = self.tabs.tabs().iter().map(|tab| tab.id).collect();
        self.settling_tabs.retain(|id| live_tab_ids.contains(id));
        let active_idx = self.tabs.active_index();
        let multi_tab = self.tabs.tabs().len() > 1;
        let total_tab_count = self.tabs.tabs().len();
        let total_view_tabs = total_tab_count + usize::from(self.settings_open);
        let tabs_budget = (tab_bar_budget - 60.0).max(84.0);
        let tab_layout = compute_tab_bar_layout(tabs_budget, total_view_tabs);
        let visible_tabs = tab_layout.visible_tabs.max(1).min(total_tab_count);
        let (start_tab, end_tab) = visible_tab_window(total_tab_count, active_idx, visible_tabs);
        let tab_font = Font {
            family: SharedString::from(
                self.resolved_ui_font
                    .clone()
                    .unwrap_or_else(|| ".SystemUIFont".to_owned()),
            ),
            ..Default::default()
        };
        let measure_text = |text: &str| -> f32 {
            if text.is_empty() {
                return 0.0;
            }
            let run = gpui::TextRun {
                len: text.len(),
                font: tab_font.clone(),
                color: self.theme.foreground,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            f32::from(
                window
                    .text_system()
                    .layout_line(text, px(12.0), &[run], None)
                    .width,
            )
        };

        struct VisibleTabRender {
            idx: usize,
            tab: TabState,
            raw_title: String,
            renaming_draft: Option<String>,
            measured_title_width: f32,
            natural_width: f32,
        }
        let mut entries: Vec<VisibleTabRender> = Vec::new();
        for (idx, tab) in self
            .tabs
            .tabs()
            .iter()
            .enumerate()
            .skip(start_tab)
            .take(end_tab.saturating_sub(start_tab))
        {
            let raw_title = self.tab_title(tab, cx);
            let renaming_draft = self
                .renaming_tab
                .as_ref()
                .filter(|state| state.tab_id == tab.id)
                .map(|state| state.draft.clone());
            let measure_source = match &renaming_draft {
                Some(draft) => format!("{draft}▏"),
                None => raw_title.clone(),
            };
            let measured = measure_text(&measure_source);
            let is_active = !self.settings_active && idx == active_idx;
            entries.push(VisibleTabRender {
                idx,
                tab: tab.clone(),
                raw_title,
                renaming_draft,
                measured_title_width: measured,
                natural_width: tab_width_for_title_width(measured, is_active),
            });
        }
        let natural_widths: Vec<f32> = entries.iter().map(|entry| entry.natural_width).collect();
        let fitted_widths =
            fit_tab_widths(tabs_budget, &natural_widths, !hidden_indices.is_empty());

        let mut targets: Vec<(StripItemKey, StripRect)> = Vec::new();
        let mut cursor_x = TAB_ITEMS_START_X;
        for (entry, width) in entries.iter().zip(fitted_widths.iter().copied()) {
            let rect = StripRect::new(cursor_x, width);
            targets.push((StripItemKey::Tab(entry.tab.id), rect));
            cursor_x += width;
        }
        let settings_label = self.i18n.t(MessageId::SettingsTitle);
        let has_settings = self.settings_open;
        if has_settings {
            let width =
                tab_width_for_title_width(measure_text(&settings_label), self.settings_active);
            let rect = StripRect::new(cursor_x, width);
            targets.push((StripItemKey::Settings, rect));
            cursor_x += width;
        }
        let overflow_label = self.i18n.t_args(
            MessageId::TabOverflowTooltip,
            &[("count", hidden_indices.len().to_string())],
        );
        let has_overflow = !hidden_indices.is_empty();
        if has_overflow {
            let width = (measure_text(&overflow_label) + 22.0).max(44.0);
            let rect = StripRect::new(cursor_x + 4.0, width);
            targets.push((StripItemKey::Overflow, rect));
            cursor_x = rect.x + rect.width;
        }
        let new_tab_target = StripRect::new(cursor_x + 4.0, 30.0);
        targets.push((StripItemKey::NewTab, new_tab_target));
        let strip_width = new_tab_target.x + new_tab_target.width + 4.0;

        self.visible_tab_ids = entries.iter().map(|entry| entry.tab.id).collect();
        let target_rects: HashMap<StripItemKey, StripRect> = targets.iter().copied().collect();
        let settling_ids = self.settling_tabs.clone();
        let motions: HashMap<StripItemKey, StripTransition> = self
            .tab_animator
            .prepare_with_snap(Instant::now(), &targets, |key| match key {
                StripItemKey::Tab(id) => settling_ids.contains(id),
                StripItemKey::NewTab => !settling_ids.is_empty(),
                StripItemKey::Settings | StripItemKey::Overflow => false,
            })
            .into_iter()
            .collect();

        let wrap_item = |key: StripItemKey, base: gpui::Div, target: StripRect| -> AnyElement {
            let Some(transition) = motions.get(&key).copied() else {
                return base
                    .left(px(target.x))
                    .w(px(target.width))
                    .into_any_element();
            };
            let from = transition.from;
            let to = transition.to;
            let motion_id = strip_motion_id(key, transition.generation);
            base.left(px(target.x))
                .w(px(target.width))
                .with_animation(
                    ("tab-motion", motion_id),
                    Animation::new(TAB_MOTION_DURATION).with_easing(ease_out_cubic),
                    move |element, progress| {
                        let rect = lerp_strip_rect(from, to, progress);
                        element.left(px(rect.x)).w(px(rect.width))
                    },
                )
                .into_any_element()
        };

        let mut tab_strip = div()
            .id("tab-strip")
            .relative()
            .flex()
            .flex_none()
            .h_full()
            .w(px(strip_width))
            .on_scroll(cx.listener(Self::handle_tab_strip_scroll))
            .on_drag_move::<TabDrag>(cx.listener(Self::handle_tab_drag_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _ev, _win, cx| {
                    if view.dragging_tab.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px(TAB_STRIP_INSET_X))
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w(px(TAB_ACCENT_DOT_SIZE))
                            .h(px(TAB_ACCENT_DOT_SIZE))
                            .flex_none()
                            .rounded(px(TAB_ACCENT_DOT_SIZE * 0.5))
                            .bg(self.theme.accent),
                    ),
            );

        for entry in entries {
            let tab_id = entry.tab.id;
            let idx = entry.idx;
            let target = target_rects
                .get(&StripItemKey::Tab(tab_id))
                .copied()
                .unwrap_or(StripRect::new(cursor_x, 0.0));
            let is_active = !self.settings_active && idx == active_idx;
            let is_hovered = self.hovered_tab == Some(tab_id);
            let is_dragging = self.dragging_tab == Some(tab_id);
            let is_renaming = entry.renaming_draft.is_some();
            let is_settling = self.settling_tabs.contains(&tab_id);
            let tab_bg = if is_dragging {
                self.theme
                    .background
                    .blend(self.theme.surface.opacity(0.32))
            } else if is_active {
                self.theme.surface_elevated
            } else if is_hovered {
                self.theme
                    .background
                    .blend(self.theme.surface_elevated.opacity(0.72))
            } else {
                self.theme.surface
            };
            let close_slot = if multi_tab && !is_renaming && (is_active || is_hovered) {
                let close_label = self.i18n.t(MessageId::TabClose);
                let close_theme = self.theme.clone();
                div()
                    .id(("tab-close-btn", tab_id.0))
                    .w(px(TAB_CLOSE_SIZE))
                    .h(px(TAB_CLOSE_SIZE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(TAB_CLOSE_SIZE * 0.5))
                    .text_size(px(11.0))
                    .text_color(self.theme.foreground_muted)
                    .cursor_pointer()
                    .hover(|style| {
                        style
                            .bg(self.theme.border)
                            .text_color(self.theme.foreground)
                    })
                    .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |view, _ev, window, cx| {
                        cx.stop_propagation();
                        view.close_tab_at(idx, window, cx);
                    }))
                    .hoverable_tooltip(move |_window, cx| {
                        cx.new(|_| {
                            TooltipBubble::new(&close_theme, close_label.clone(), None::<String>)
                        })
                        .into()
                    })
                    .tooltip_show_delay(Duration::from_millis(180))
                    .child("×")
                    .with_animation(
                        ("tab-close-reveal", tab_id.0),
                        Animation::new(Duration::from_millis(90)),
                        |element, delta| element.opacity(delta),
                    )
                    .into_any_element()
            } else {
                div()
                    .w(px(TAB_CLOSE_SIZE))
                    .h(px(TAB_CLOSE_SIZE))
                    .flex_none()
                    .into_any_element()
            };
            let is_truncated =
                !is_renaming && tab_title_truncated(entry.measured_title_width, target.width);
            let content = if is_dragging {
                div().relative().w_full().h_full().into_any_element()
            } else {
                let label = if let Some(draft) = &entry.renaming_draft {
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_color(self.theme.accent)
                        .child(format!("{draft}▏"))
                        .into_any_element()
                } else {
                    let mut title_box = div()
                        .relative()
                        .flex()
                        .flex_1()
                        .min_w(px(0.0))
                        .h_full()
                        .items_center()
                        .overflow_hidden()
                        .child(
                            div()
                                .w_full()
                                .min_w(px(0.0))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(entry.raw_title.clone()),
                        );
                    if is_truncated {
                        title_box = title_box.child(
                            div()
                                .absolute()
                                .top(px(0.0))
                                .right(px(0.0))
                                .w(px(18.0))
                                .h_full()
                                .bg(gpui::linear_gradient(
                                    90.0,
                                    gpui::linear_color_stop(tab_bg.opacity(0.0), 0.0),
                                    gpui::linear_color_stop(tab_bg, 1.0),
                                )),
                        );
                    }
                    title_box.into_any_element()
                };
                div()
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h_full()
                    .gap(px(TAB_CONTENT_GAP))
                    .px(px(TAB_CONTENT_PADDING_X))
                    .text_size(px(12.0))
                    .text_color(if is_active || is_hovered {
                        self.theme.foreground
                    } else {
                        self.theme.foreground_muted
                    })
                    .child(render_strip_icon(&self.theme, ">_", is_active, is_active))
                    .child(label)
                    .child(close_slot)
                    .into_any_element()
            };
            let drag_title = entry.raw_title.clone();
            let drag_width = target.width;
            let drag_theme = self.theme.clone();
            let drag_active = is_active;
            let mut tab_inner = div()
                .id(("tab-item", tab_id.0))
                .relative()
                .mt(px(TAB_ITEM_TOP))
                .h(px(TAB_ITEM_HEIGHT))
                .w_full()
                .overflow_hidden()
                .child(tab_silhouette_background(tab_bg))
                .child(content)
                .cursor_pointer()
                .on_hover(cx.listener(move |view, hovered: &bool, _window, cx| {
                    let next = if *hovered {
                        Some(tab_id)
                    } else {
                        view.hovered_tab.filter(|id| *id != tab_id)
                    };
                    if view.hovered_tab != next {
                        view.hovered_tab = next;
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, ev: &MouseDownEvent, _window, cx| {
                        if ev.click_count == 2 {
                            view.begin_tab_rename(idx, cx);
                        }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |view, _ev: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        view.close_tab_at(idx, window, cx);
                    }),
                )
                .on_drag(TabDrag { tab_id }, move |_drag, _offset, _window, cx| {
                    let title = drag_title.clone();
                    let theme = drag_theme.clone();
                    cx.new(|_| TabDragGhost {
                        title,
                        width: drag_width,
                        height: TAB_ITEM_HEIGHT,
                        theme,
                        active: drag_active,
                    })
                })
                .on_click(cx.listener(move |view, _ev, window, cx| {
                    view.settings_active = false;
                    view.close_tab_popups();
                    view.tabs.select_tab(idx);
                    view.focus_active_pane(window, cx);
                    cx.notify();
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|view, _ev, _window, cx| {
                        if view.dragging_tab.take().is_some() {
                            cx.notify();
                        }
                    }),
                );
            if is_renaming {
                tab_inner =
                    tab_inner.on_mouse_down_out(cx.listener(move |view, _ev, _window, cx| {
                        if view
                            .renaming_tab
                            .as_ref()
                            .is_some_and(|state| state.tab_id == tab_id)
                        {
                            view.commit_tab_rename(cx);
                        }
                    }));
            }
            if is_truncated && !is_dragging {
                let tooltip_title = entry.raw_title.clone();
                let tooltip_theme = self.theme.clone();
                tab_inner = tab_inner
                    .hoverable_tooltip(move |_window, cx| {
                        let title = tooltip_title.clone();
                        let theme = tooltip_theme.clone();
                        cx.new(|_| TabTitleTooltip { title, theme }).into()
                    })
                    .tooltip_show_delay(Duration::from_millis(320));
            }
            let tab_child = if is_settling {
                tab_inner
                    .with_animation(
                        ("tab-appear", tab_id.0),
                        Animation::new(TAB_APPEAR_DURATION).with_easing(ease_out_cubic),
                        |element, delta| element.opacity(delta),
                    )
                    .into_any_element()
            } else {
                tab_inner.into_any_element()
            };
            let base = div()
                .absolute()
                .top(px(0.0))
                .h_full()
                .left(px(target.x))
                .w(px(target.width))
                .child(tab_child);
            tab_strip = tab_strip.child(wrap_item(StripItemKey::Tab(tab_id), base, target));
        }

        if has_settings {
            let target = target_rects
                .get(&StripItemKey::Settings)
                .copied()
                .unwrap_or(StripRect::new(cursor_x, 100.0));
            let is_active = self.settings_active;
            let is_hovered = self.settings_tab_hovered;
            let bg = if is_active {
                self.theme.surface_elevated
            } else if is_hovered {
                self.theme.surface_elevated.opacity(0.72)
            } else {
                self.theme.surface
            };
            let settings_close_label = self.i18n.t(MessageId::SettingsClose);
            let settings_close_theme = self.theme.clone();
            let close_button = div()
                .id("tab-settings-close")
                .w(px(TAB_CLOSE_SIZE))
                .h(px(TAB_CLOSE_SIZE))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(TAB_CLOSE_SIZE * 0.5))
                .text_size(px(11.0))
                .text_color(self.theme.foreground_muted)
                .cursor_pointer()
                .hover(|style| {
                    style
                        .bg(self.theme.border)
                        .text_color(self.theme.foreground)
                })
                .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(|view, _ev, window, cx| {
                    cx.stop_propagation();
                    view.close_settings(window, cx);
                }))
                .hoverable_tooltip(move |_window, cx| {
                    cx.new(|_| {
                        TooltipBubble::new(
                            &settings_close_theme,
                            settings_close_label.clone(),
                            None::<String>,
                        )
                    })
                    .into()
                })
                .tooltip_show_delay(Duration::from_millis(180))
                .child("×");
            let inner = div()
                .id("tab-settings")
                .relative()
                .mt(px(TAB_ITEM_TOP))
                .h(px(TAB_ITEM_HEIGHT))
                .w_full()
                .overflow_hidden()
                .child(tab_silhouette_background(bg))
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .h_full()
                        .gap(px(TAB_CONTENT_GAP))
                        .px(px(TAB_CONTENT_PADDING_X))
                        .text_size(px(12.0))
                        .text_color(if is_active || is_hovered {
                            self.theme.foreground
                        } else {
                            self.theme.foreground_muted
                        })
                        .child(render_strip_icon(&self.theme, "⚙", is_active, is_active))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .child(settings_label.clone()),
                        )
                        .child(close_button),
                )
                .cursor_pointer()
                .on_hover(cx.listener(|view, hovered: &bool, _window, cx| {
                    if view.settings_tab_hovered != *hovered {
                        view.settings_tab_hovered = *hovered;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(|view, _ev, window, cx| {
                    view.select_settings_tab(window, cx);
                }));
            let base = div()
                .absolute()
                .top(px(0.0))
                .h_full()
                .left(px(target.x))
                .w(px(target.width))
                .child(inner);
            tab_strip = tab_strip.child(wrap_item(StripItemKey::Settings, base, target));
        }

        if has_overflow {
            let target = target_rects
                .get(&StripItemKey::Overflow)
                .copied()
                .unwrap_or(StripRect::new(cursor_x, 44.0));
            let overflow_tooltip_theme = self.theme.clone();
            let overflow_tooltip_label = overflow_label.clone();
            let overflow_el = div()
                .id("tab-overflow")
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .h(px(26.0))
                .rounded(px(6.0))
                .bg(self.theme.surface_elevated)
                .text_size(px(11.0))
                .text_color(self.theme.foreground_muted)
                .cursor_pointer()
                .hover(|style| {
                    style
                        .bg(self.theme.border)
                        .text_color(self.theme.foreground)
                })
                .hoverable_tooltip(move |_window, cx| {
                    cx.new(|_| {
                        TooltipBubble::new(
                            &overflow_tooltip_theme,
                            overflow_tooltip_label.clone(),
                            None::<String>,
                        )
                    })
                    .into()
                })
                .tooltip_show_delay(Duration::from_millis(180))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|view, ev: &MouseDownEvent, _window, cx| {
                        view.new_tab_menu = None;
                        view.tab_overflow_open = !view.tab_overflow_open;
                        if view.tab_overflow_open {
                            view.tab_overflow_position = Some(ev.position);
                            view.tab_overflow_scroll_handle
                                .set_offset(point(px(0.0), px(0.0)));
                        } else {
                            view.tab_overflow_position = None;
                        }
                        cx.notify();
                    }),
                )
                .child(overflow_label.clone());
            let base = div()
                .absolute()
                .top(px(0.0))
                .h_full()
                .left(px(target.x))
                .w(px(target.width))
                .flex()
                .items_center()
                .child(overflow_el);
            tab_strip = tab_strip.child(wrap_item(StripItemKey::Overflow, base, target));
        }

        let target = target_rects
            .get(&StripItemKey::NewTab)
            .copied()
            .unwrap_or(new_tab_target);
        let new_tab_base = div()
            .absolute()
            .top(px(0.0))
            .h_full()
            .left(px(target.x))
            .w(px(target.width))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id("btn-new-tab-wrapper")
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|view, ev: &MouseDownEvent, _window, cx| {
                            view.tab_overflow_open = false;
                            view.tab_overflow_position = None;
                            view.new_tab_menu = Some(ev.position);
                            cx.notify();
                        }),
                    )
                    .child(ghost_icon_button(
                        "btn-new-tab",
                        "+",
                        self.i18n.t(MessageId::TabNew),
                        false,
                        &self.theme,
                        cx,
                        |view, _ev, window, cx| view.new_tab(window, cx),
                    )),
            );
        tab_strip = tab_strip.child(wrap_item(StripItemKey::NewTab, new_tab_base, target));

        if let Some(ghost) = &self.closing_tab {
            let from_x = ghost.rect.x;
            let from_w = ghost.rect.width;
            let generation = ghost.generation;
            let title = ghost.title.clone();
            let active = ghost.active;
            let inner = div()
                .relative()
                .mt(px(TAB_ITEM_TOP))
                .h(px(TAB_ITEM_HEIGHT))
                .w_full()
                .overflow_hidden()
                .child(tab_silhouette_background(self.theme.surface_elevated))
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .h_full()
                        .gap(px(TAB_CONTENT_GAP))
                        .px(px(TAB_CONTENT_PADDING_X))
                        .text_size(px(12.0))
                        .text_color(self.theme.foreground)
                        .child(render_strip_icon(&self.theme, ">_", true, active))
                        .child(div().flex_1().min_w(px(0.0)).truncate().child(title))
                        .child(
                            div()
                                .w(px(TAB_CLOSE_SIZE))
                                .h(px(TAB_CLOSE_SIZE))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(TAB_CLOSE_SIZE * 0.5))
                                .text_size(px(11.0))
                                .text_color(self.theme.foreground_muted)
                                .child("×"),
                        ),
                );
            let wrapper = div()
                .absolute()
                .top(px(0.0))
                .h_full()
                .left(px(from_x))
                .w(px(from_w))
                .child(inner)
                .with_animation(
                    ("tab-closing-ghost", generation),
                    Animation::new(TAB_CLOSE_DURATION).with_easing(ease_out_cubic),
                    move |element, progress| {
                        let width = (from_w * (1.0 - progress)).max(0.0);
                        element
                            .left(px(from_x + (from_w - width) * 0.5))
                            .w(px(width))
                            .opacity(1.0 - progress)
                    },
                );
            tab_strip = tab_strip.child(wrapper);
        }

        tab_strip.into_any_element()
    }

    fn render_new_tab_menu(
        &self,
        position: gpui::Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut panel = div()
            .id("new-tab-menu")
            .flex()
            .flex_col()
            .min_w(px(220.0))
            .p(px(4.0))
            .gap(px(1.0))
            .rounded(px(8.0))
            .bg(self.theme.surface_elevated)
            .border_1()
            .border_color(self.theme.border)
            .shadow_xl()
            .occlude()
            .text_size(px(12.0))
            .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_ev, _win, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down_out(cx.listener(|view, _ev, _win, cx| {
                if view.new_tab_menu.take().is_some() {
                    cx.notify();
                }
            }));
        let entries = [
            (StartDirectory::Current, MessageId::TabNewCurrentDirectory),
            (StartDirectory::Home, MessageId::TabNewHomeDirectory),
        ];
        for (idx, (mode, key)) in entries.into_iter().enumerate() {
            let label = self.i18n.t(key);
            panel = panel.child(
                div()
                    .id(("new-tab-menu-item", idx))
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
                    .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |view, _ev, window, cx| {
                        view.new_tab_menu = None;
                        view.new_tab_in(mode, window, cx);
                    }))
                    .child(label),
            );
        }
        deferred(
            anchored()
                .position(position)
                .snap_to_window_with_margin(px(6.0))
                .child(panel),
        )
        .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_tab_overflow_popup(
        &self,
        position: gpui::Point<Pixels>,
        hidden: &[usize],
        viewport_w: f32,
        viewport_h: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const ROW_HEIGHT: f32 = 28.0;
        let max_popup_rows = ((viewport_h * 0.45).clamp(96.0, 320.0) / ROW_HEIGHT)
            .floor()
            .max(1.0) as usize;
        let visible_rows = hidden.len().min(max_popup_rows).max(1);
        let viewport_height = visible_rows as f32 * ROW_HEIGHT;
        let content_height = hidden.len() as f32 * ROW_HEIGHT;
        let max_offset = (content_height - viewport_height).max(0.0);
        let offset_px = (-f32::from(self.tab_overflow_scroll_handle.offset().y)).max(0.0);
        let geometry = compute_overflow_scrollbar_geometry(viewport_height, offset_px, max_offset);
        let width = (viewport_w * 0.35)
            .clamp(220.0, 360.0)
            .min((viewport_w - 24.0).max(160.0));

        let mut list = div()
            .id("tab-overflow-list")
            .w_full()
            .max_h(px(viewport_height))
            .overflow_y_scroll()
            .track_scroll(&self.tab_overflow_scroll_handle);
        for &idx in hidden {
            let Some(tab) = self.tabs.tabs().get(idx) else {
                continue;
            };
            let raw_title = self.tab_title(tab, cx);
            let label = truncate_header_text(&raw_title, 36);
            list = list.child(
                div()
                    .id(("tab-overflow-item", tab.id.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .h(px(ROW_HEIGHT))
                    .px(px(10.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .text_color(self.theme.foreground)
                    .hover(|style| style.bg(self.theme.selection))
                    .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |view, _ev, window, cx| {
                        view.select_hidden_tab(idx, window, cx);
                    }))
                    .child(label),
            );
        }
        let mut body = div().relative().w_full().child(list);
        if geometry.visible {
            body = body.child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .right(px(0.0))
                    .h(px(viewport_height))
                    .child(render_scrollbar(geometry, viewport_height, &self.theme)),
            );
        }
        let panel = div()
            .id("tab-overflow-popup")
            .w(px(width))
            .flex()
            .flex_col()
            .p(px(4.0))
            .rounded(px(8.0))
            .bg(self.theme.surface_elevated)
            .border_1()
            .border_color(self.theme.border)
            .shadow_xl()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_ev, _win, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_ev, _win, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down_out(cx.listener(|view, _ev, _win, cx| {
                if view.tab_overflow_open {
                    view.tab_overflow_open = false;
                    view.tab_overflow_position = None;
                    cx.notify();
                }
            }))
            .child(body);
        deferred(
            anchored()
                .position(position)
                .snap_to_window_with_margin(px(6.0))
                .child(panel),
        )
        .into_any_element()
    }

    fn render_terminal_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let directory_label = self.i18n.t(MessageId::SettingsTerminalStartDirectory);
        let wsl_label = self.i18n.t(MessageId::SettingsTerminalWslDistro);
        let current_label = self.i18n.t(MessageId::SettingsStartCurrent);
        let home_label = self.i18n.t(MessageId::SettingsStartHome);
        let current_active = self.terminal_config.start_directory == StartDirectory::Current;
        let home_active = self.terminal_config.start_directory == StartDirectory::Home;
        let show_previous_label = self.i18n.t(MessageId::SettingsTerminalShowPreviousSession);
        let on_label = self.i18n.t(MessageId::SettingsEnabled);
        let off_label = self.i18n.t(MessageId::SettingsDisabled);
        let show_previous = self.terminal_config.show_previous_session;
        let wsl_field = self.settings_text_field(
            "settings-terminal-wsl-distro-field",
            SettingsField::WslDistro,
            wsl_label,
            &self.settings_wsl_draft,
            "Ubuntu-22.04",
            false,
            false,
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .max_w(px(420.0))
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(self.theme.foreground_muted)
                    .child(directory_label),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(toolbar_button(
                        "settings-start-current-dir",
                        current_label,
                        current_active,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| {
                            view.set_start_directory(StartDirectory::Current, cx);
                        },
                    ))
                    .child(toolbar_button(
                        "settings-start-home-dir",
                        home_label,
                        home_active,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| {
                            view.set_start_directory(StartDirectory::Home, cx);
                        },
                    )),
            )
            .child(toolbar_button(
                "settings-terminal-show-previous",
                format!(
                    "{show_previous_label}: {}",
                    if show_previous { &on_label } else { &off_label }
                ),
                show_previous,
                &self.theme,
                cx,
                |view, _ev, _win, cx| {
                    let next = !view.terminal_config.show_previous_session;
                    view.set_show_previous_session(next, cx);
                },
            ))
            .child(wsl_field)
            .into_any_element()
    }

    fn render_history_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let enabled_label = self.i18n.t(MessageId::SettingsHistoryEnabled);
        let max_label = self.i18n.t(MessageId::SettingsHistoryMaxEntries);
        let invalid_label = self.i18n.t(MessageId::SettingsHistoryMaxInvalid);
        let apply_label = self.i18n.t(MessageId::SettingsHistoryApply);
        let clear_label = self.i18n.t(MessageId::SettingsHistoryClear);
        let cleared_label = self.i18n.t(MessageId::SettingsHistoryCleared);
        let hint_label = self.i18n.t(MessageId::SettingsHistoryHint);
        let autosuggest_label = self.i18n.t(MessageId::SettingsHistoryAutosuggest);
        let autosuggest_hint_label = self.i18n.t(MessageId::SettingsHistoryAutosuggestHint);
        let on_label = self.i18n.t(MessageId::SettingsEnabled);
        let off_label = self.i18n.t(MessageId::SettingsDisabled);
        let enabled = self.history_settings.enabled;
        let autosuggest = self.history_settings.autosuggest;
        let invalid = self.settings_history_max_error;
        let field = self.settings_text_field(
            "settings-history-max-field",
            SettingsField::HistoryMaxEntries,
            max_label,
            &self.settings_history_max_draft,
            "10000",
            invalid,
            false,
            cx,
        );
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .max_w(px(420.0))
            .child(toolbar_button(
                "settings-history-toggle",
                format!(
                    "{enabled_label}: {}",
                    if enabled { &on_label } else { &off_label }
                ),
                enabled,
                &self.theme,
                cx,
                |view, _ev, _win, cx| view.toggle_history_enabled(cx),
            ))
            .child(toolbar_button(
                "settings-history-autosuggest-toggle",
                format!(
                    "{autosuggest_label}: {}",
                    if autosuggest { &on_label } else { &off_label }
                ),
                autosuggest,
                &self.theme,
                cx,
                |view, _ev, _win, cx| view.toggle_history_autosuggest(cx),
            ))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(self.theme.foreground_muted)
                    .child(autosuggest_hint_label),
            )
            .child(field);
        if invalid {
            col = col.child(
                div()
                    .text_size(px(11.0))
                    .text_color(self.theme.error)
                    .child(invalid_label),
            );
        }
        col = col
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(toolbar_button(
                        "settings-history-apply",
                        apply_label,
                        false,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| {
                            view.apply_history_max_draft(cx);
                        },
                    ))
                    .child(toolbar_button(
                        "settings-history-clear",
                        clear_label,
                        false,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| view.clear_live_history(cx),
                    )),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(self.theme.foreground_muted)
                    .child(hint_label),
            );
        if self.history_cleared_notice {
            col = col.child(
                div()
                    .text_size(px(11.0))
                    .text_color(self.theme.success)
                    .child(cleared_label),
            );
        }
        col.into_any_element()
    }

    fn render_appearance_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let lang_header = self.i18n.t(MessageId::MenuLanguage);
        let theme_header = self.i18n.t(MessageId::MenuTheme);
        let zoom_header = self.i18n.t(MessageId::SettingsZoom);
        let en_label = self.i18n.t(MessageId::LocaleEn);
        let es_label = self.i18n.t(MessageId::LocaleEs);
        let dark_label = self.i18n.t(MessageId::ThemeDark);
        let light_label = self.i18n.t(MessageId::ThemeLight);
        let zoom_in = self.i18n.t(MessageId::MenuZoomIn);
        let zoom_out = self.i18n.t(MessageId::MenuZoomOut);
        let zoom_reset = self.i18n.t(MessageId::MenuZoomReset);
        let current_locale = self.i18n.locale();
        let current_preset = self.theme.preset;
        let next_zoom_in = self.zoom + ZOOM_STEP;
        let next_zoom_out = self.zoom - ZOOM_STEP;
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(setting_group(
                lang_header,
                div()
                    .flex()
                    .flex_row()
                    .gap(px(6.0))
                    .child(toolbar_button(
                        "settings-locale-en",
                        en_label,
                        current_locale == Locale::En,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| view.set_locale(Locale::En, cx),
                    ))
                    .child(toolbar_button(
                        "settings-locale-es",
                        es_label,
                        current_locale == Locale::Es,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| view.set_locale(Locale::Es, cx),
                    )),
                &self.theme,
            ))
            .child(setting_group(
                theme_header,
                div()
                    .flex()
                    .flex_row()
                    .gap(px(6.0))
                    .child(toolbar_button(
                        "settings-theme-dark",
                        dark_label,
                        current_preset == ThemePreset::Dark,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| view.set_theme_preset(ThemePreset::Dark, cx),
                    ))
                    .child(toolbar_button(
                        "settings-theme-light",
                        light_label,
                        current_preset == ThemePreset::Light,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| view.set_theme_preset(ThemePreset::Light, cx),
                    )),
                &self.theme,
            ))
            .child(setting_group(
                zoom_header,
                div()
                    .flex()
                    .flex_row()
                    .gap(px(6.0))
                    .child(toolbar_button(
                        "settings-zoom-out",
                        zoom_out,
                        false,
                        &self.theme,
                        cx,
                        move |view, _ev, _win, cx| view.set_zoom(next_zoom_out, cx),
                    ))
                    .child(toolbar_button(
                        "settings-zoom-reset",
                        zoom_reset,
                        false,
                        &self.theme,
                        cx,
                        |view, _ev, _win, cx| view.set_zoom(1.0, cx),
                    ))
                    .child(toolbar_button(
                        "settings-zoom-in",
                        zoom_in,
                        false,
                        &self.theme,
                        cx,
                        move |view, _ev, _win, cx| view.set_zoom(next_zoom_in, cx),
                    )),
                &self.theme,
            ))
            .into_any_element()
    }

    fn render_keybindings_settings(&self) -> AnyElement {
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .w_full()
            .max_w(px(620.0));
        for binding in &self.keymap.bindings {
            let action = self.i18n.t(action_message_id(binding.action));
            let stroke = format_key_stroke(&binding.stroke);
            col = col.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .w_full()
                    .px(px(8.0))
                    .py(px(5.0))
                    .bg(self.theme.surface)
                    .border_b_1()
                    .border_color(self.theme.border)
                    .child(div().text_size(px(12.0)).child(action))
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded(px(3.0))
                            .bg(self.theme.surface_elevated)
                            .text_size(px(11.0))
                            .text_color(self.theme.accent)
                            .child(stroke),
                    ),
            );
        }
        col.into_any_element()
    }

    fn render_about_settings(&self) -> AnyElement {
        let title = self.i18n.t(MessageId::AppTitle);
        let tagline = self.i18n.t(MessageId::AppTagline);
        let version = self.i18n.t_args(
            MessageId::SettingsVersion,
            &[("version", env!("CARGO_PKG_VERSION").to_owned())],
        );
        let license_label = self.i18n.t(MessageId::SettingsLicense);
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .max_w(px(620.0))
            .child(
                div()
                    .text_size(px(18.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(div().text_color(self.theme.foreground_muted).child(tagline))
            .child(div().text_size(px(12.0)).child(version))
            .child(
                div()
                    .text_size(px(12.0))
                    .child(format!("{license_label}: GPL-3.0-only")),
            )
            .into_any_element()
    }

    fn render_settings_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let sections = [
            (SettingsSection::Prompt, "prompt", MessageId::SettingsPrompt),
            (
                SettingsSection::Terminal,
                "terminal",
                MessageId::SettingsTerminal,
            ),
            (
                SettingsSection::History,
                "history",
                MessageId::SettingsHistory,
            ),
            (SettingsSection::Window, "window", MessageId::SettingsWindow),
            (
                SettingsSection::Appearance,
                "appearance",
                MessageId::SettingsAppearance,
            ),
            (
                SettingsSection::Keybindings,
                "keybindings",
                MessageId::SettingsKeybindings,
            ),
            (SettingsSection::About, "about", MessageId::SettingsAbout),
        ];
        let mut sidebar = div()
            .flex()
            .flex_col()
            .w(px(200.0))
            .h_full()
            .px(px(12.0))
            .py(px(14.0))
            .gap(px(4.0))
            .bg(self.theme.surface)
            .border_r_1()
            .border_color(self.theme.border)
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .pb(px(8.0))
                    .child(self.i18n.t(MessageId::SettingsTitle)),
            );
        for (section, id, label_key) in sections {
            let active = self.settings_section == section;
            let section_id = match id {
                "prompt" => "settings-section-prompt",
                "terminal" => "settings-section-terminal",
                "history" => "settings-section-history",
                "window" => "settings-section-window",
                "appearance" => "settings-section-appearance",
                "keybindings" => "settings-section-keybindings",
                _ => "settings-section-about",
            };
            sidebar = sidebar.child(
                div()
                    .id(section_id)
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .bg(if active {
                        self.theme.surface_elevated
                    } else {
                        self.theme.surface
                    })
                    .text_color(if active {
                        self.theme.accent
                    } else {
                        self.theme.foreground
                    })
                    .hover(|s| s.bg(self.theme.surface_elevated))
                    .on_click(cx.listener(move |view, _ev, _win, cx| {
                        view.settings_section = section;
                        view.settings_field = None;
                        cx.notify();
                    }))
                    .child(self.i18n.t(label_key)),
            );
        }

        let (header_key, content) = match self.settings_section {
            SettingsSection::Prompt => (MessageId::SettingsPrompt, self.render_prompt_settings(cx)),
            SettingsSection::Terminal => (
                MessageId::SettingsTerminal,
                self.render_terminal_settings(cx),
            ),
            SettingsSection::History => {
                (MessageId::SettingsHistory, self.render_history_settings(cx))
            }
            SettingsSection::Window => (MessageId::SettingsWindow, self.render_window_settings(cx)),
            SettingsSection::Appearance => (
                MessageId::SettingsAppearance,
                self.render_appearance_settings(cx),
            ),
            SettingsSection::Keybindings => (
                MessageId::SettingsKeybindings,
                self.render_keybindings_settings(),
            ),
            SettingsSection::About => (MessageId::SettingsAbout, self.render_about_settings()),
        };

        div()
            .id("settings-page")
            .track_focus(&self.settings_focus_handle)
            .on_key_down(cx.listener(Self::handle_settings_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _ev, window, cx| {
                    window.focus(&view.settings_focus_handle, cx);
                }),
            )
            .flex()
            .flex_row()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .bg(self.theme.background)
            .child(sidebar)
            .child(
                div()
                    .id("settings-content-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .overflow_y_scroll()
                    .px(px(24.0))
                    .py(px(18.0))
                    .gap(px(14.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(self.i18n.t(header_key)),
                    )
                    .child(content),
            )
            .into_any_element()
    }
}

fn setting_group(label: String, child: gpui::Div, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(
            div()
                .text_size(px(11.5))
                .text_color(theme.foreground_muted)
                .child(label),
        )
        .child(child)
        .into_any_element()
}

fn action_message_id(action: AppAction) -> MessageId {
    match action {
        AppAction::Copy => MessageId::MenuCopy,
        AppAction::Paste => MessageId::MenuPaste,
        AppAction::NewTab => MessageId::TabNew,
        AppAction::ClosePane => MessageId::PaneClose,
        AppAction::SplitRight => MessageId::PaneSplitRight,
        AppAction::SplitDown => MessageId::PaneSplitDown,
        AppAction::ZoomIn => MessageId::MenuZoomIn,
        AppAction::ZoomOut => MessageId::MenuZoomOut,
        AppAction::ZoomReset => MessageId::MenuZoomReset,
        AppAction::TriggerCompletion => MessageId::SettingsActionCompletion,
        AppAction::OpenSettings => MessageId::MenuSettings,
        AppAction::CycleLocale => MessageId::SettingsActionCycleLocale,
        AppAction::FindBlocks => MessageId::ActionFindBlocks,
        AppAction::HistorySearch => MessageId::ActionHistorySearch,
        AppAction::CommandPalette => MessageId::ActionCommandPalette,
        AppAction::PreviousBlock => MessageId::ActionPreviousBlock,
        AppAction::NextBlock => MessageId::ActionNextBlock,
        AppAction::ClearBlocks => MessageId::ActionClearBlocks,
    }
}

fn format_key_stroke(stroke: &KeyStrokeSpec) -> String {
    let mut parts = Vec::new();
    if stroke.ctrl {
        parts.push("Ctrl".to_owned());
    }
    if stroke.shift {
        parts.push("Shift".to_owned());
    }
    if stroke.alt {
        parts.push("Alt".to_owned());
    }
    parts.push(stroke.key.to_ascii_uppercase());
    parts.join("+")
}

impl Render for SourisRootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let window_title = self.prompt.display_name().to_owned();
        if self.applied_window_title.as_deref() != Some(window_title.as_str()) {
            window.set_window_title(&window_title);
            self.applied_window_title = Some(window_title);
        }
        let viewport = window.viewport_size();
        let viewport_w: f32 = viewport.width.into();
        let viewport_h: f32 = viewport.height.into();
        let breakpoint = classify_breakpoint(viewport_w);
        let tab_bar_budget = (viewport_w - 240.0).max(160.0);
        let tabs_budget = (tab_bar_budget - 60.0).max(84.0);
        let total_view_tabs = self.tabs.tabs().len() + usize::from(self.settings_open);
        let tab_layout = compute_tab_bar_layout(tabs_budget, total_view_tabs);

        let active_pane_id = self.tabs.active_pane();
        let (grid_dims, zoom_pct, alt_screen, session_state, shell_flavor, prompt_state) =
            if let Some(active_entity) = self.panes.get(&active_pane_id) {
                let term = active_entity.read(cx);
                (
                    term.grid_dimensions(),
                    term.metrics().zoom_percent(),
                    term.is_alt_screen(),
                    term.session_state(),
                    term.shell_flavor(),
                    term.prompt_state(),
                )
            } else {
                (
                    crate::terminal::layout::GridDimensions { cols: 80, rows: 24 },
                    100,
                    false,
                    PtySessionState::Running,
                    None,
                    None,
                )
            };

        let (status_label, status_dot_color) = match session_state {
            PtySessionState::Exited(code) => (
                self.i18n
                    .t_args(MessageId::StatusShellExited, &[("code", code.to_string())]),
                self.theme.error,
            ),
            _ if alt_screen => (self.i18n.t(MessageId::StatusRawMode), self.theme.warning),
            _ if matches!(
                prompt_state,
                Some(PromptState::Running | PromptState::Submitting)
            ) =>
            {
                (self.i18n.t(MessageId::StatusRunning), self.theme.accent)
            }
            _ if matches!(prompt_state, Some(PromptState::PromptReady)) => {
                (self.i18n.t(MessageId::StatusReady), self.theme.success)
            }
            _ if prompt_state.is_some() => (
                self.i18n.t(MessageId::StatusShellNative),
                self.theme.warning,
            ),
            _ => (self.i18n.t(MessageId::StatusReady), self.theme.success),
        };
        let grid_label = self.i18n.t_args(
            MessageId::StatusGridSize,
            &[
                ("cols", grid_dims.cols.to_string()),
                ("rows", grid_dims.rows.to_string()),
            ],
        );
        let zoom_label = self
            .i18n
            .t_args(MessageId::StatusZoom, &[("percent", zoom_pct.to_string())]);

        let total_tabs = self.tabs.tabs().len();
        let visible_tabs = tab_layout.visible_tabs.max(1).min(total_tabs);
        let hidden_indices = hidden_tab_indices(total_tabs, self.tabs.active_index(), visible_tabs);
        if self.tab_overflow_open && hidden_indices.is_empty() {
            self.tab_overflow_open = false;
            self.tab_overflow_position = None;
        }
        let tab_strip = self.render_tab_strip(tab_bar_budget, &hidden_indices, window, cx);

        let drag_region = div()
            .id("titlebar-drag-region")
            .flex_1()
            .h_full()
            .min_w(px(32.0))
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |ev, window, _cx| {
                if ev.click_count == 2 {
                    window.zoom_window();
                } else {
                    window.start_window_move();
                }
            })
            .on_mouse_down(MouseButton::Right, |ev, window, _cx| {
                window.show_window_menu(ev.position);
            });

        let mut actions = div().flex().flex_row().items_center().gap(px(2.0));
        if breakpoint != ViewportBreakpoint::Compact {
            actions = actions
                .child(ghost_icon_button(
                    "btn-split-right",
                    "◫",
                    self.i18n.t(MessageId::PaneSplitRight),
                    false,
                    &self.theme,
                    cx,
                    |view, _ev, window, cx| {
                        view.split_active_pane(SplitAxis::Horizontal, window, cx)
                    },
                ))
                .child(ghost_icon_button(
                    "btn-split-down",
                    "⬓",
                    self.i18n.t(MessageId::PaneSplitDown),
                    false,
                    &self.theme,
                    cx,
                    |view, _ev, window, cx| view.split_active_pane(SplitAxis::Vertical, window, cx),
                ));
        }
        actions = actions.child(ghost_icon_button(
            "btn-settings",
            "⚙",
            self.i18n.t(MessageId::MenuSettings),
            false,
            &self.theme,
            cx,
            |view, _ev, window, cx| {
                view.open_settings(window, cx);
            },
        ));

        let is_csd = matches!(window.window_decorations(), Decorations::Client { .. });
        let is_maximized = window.is_maximized();
        if is_csd {
            let controls = window.window_controls();
            let mut win_btns = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .pl(px(6.0))
                .border_l_1()
                .border_color(self.theme.border);

            if controls.minimize {
                win_btns = win_btns.child(div().window_control_area(WindowControlArea::Min).child(
                    ghost_icon_button(
                        "win-btn-minimize",
                        "−",
                        self.i18n.t(MessageId::WindowMinimize),
                        false,
                        &self.theme,
                        cx,
                        |_view, _ev, window, _cx| window.minimize_window(),
                    ),
                ));
            }
            if controls.maximize {
                let max_glyph = if is_maximized { "❐" } else { "□" };
                let max_tooltip = if is_maximized {
                    self.i18n.t(MessageId::WindowRestore)
                } else {
                    self.i18n.t(MessageId::WindowMaximize)
                };
                win_btns = win_btns.child(div().window_control_area(WindowControlArea::Max).child(
                    ghost_icon_button(
                        "win-btn-maximize",
                        max_glyph,
                        max_tooltip,
                        false,
                        &self.theme,
                        cx,
                        |_view, _ev, window, _cx| window.zoom_window(),
                    ),
                ));
            }
            win_btns = win_btns.child(div().window_control_area(WindowControlArea::Close).child(
                ghost_icon_button(
                    "win-btn-close",
                    "×",
                    self.i18n.t(MessageId::WindowClose),
                    true,
                    &self.theme,
                    cx,
                    |_view, _ev, window, _cx| window.remove_window(),
                ),
            ));
            actions = actions.child(win_btns);
        }

        let pane_content = if self.settings_active {
            self.render_settings_page(cx)
        } else {
            let (active_tree, active_tab_id) = {
                let tab = self.tabs.active_tab();
                (tab.root.clone(), tab.id)
            };
            self.render_split_node(&active_tree, active_pane_id, active_tab_id, &[], cx)
        };

        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .capture_key_down(cx.listener(Self::handle_window_shortcuts));
        if is_csd && !is_maximized {
            root = root.border_1().border_color(self.theme.border);
        }
        if let Some(ui_font) = &self.resolved_ui_font {
            root = root.font_family(ui_font.clone());
        }
        root = root.child(
            div()
                .h(px(TAB_STRIP_HEIGHT))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .px(px(10.0))
                .bg(self.theme.background)
                .border_b_1()
                .border_color(self.theme.border)
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|view, _ev, _win, cx| {
                        if view.dragging_tab.take().is_some() {
                            cx.notify();
                        }
                    }),
                )
                .child(tab_strip)
                .child(drag_region)
                .child(actions),
        );

        if !self.spec_warnings_dismissed
            && let Some(first_err) = self.options.completion.spec_errors().first()
        {
            let warning_text = self.i18n.t_args(
                MessageId::ErrorSpecInvalid,
                &[
                    ("file", first_err.file_name().to_owned()),
                    ("reason", first_err.to_string()),
                ],
            );
            let dismiss_label = self.i18n.t(MessageId::ActionDismiss);
            root = root.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(12.0))
                    .py(px(4.0))
                    .bg(self.theme.surface_elevated)
                    .border_b_1()
                    .border_color(self.theme.warning)
                    .text_size(px(12.0))
                    .text_color(self.theme.warning)
                    .child(warning_text)
                    .child(toolbar_button(
                        "dismiss-spec-warning",
                        dismiss_label,
                        false,
                        &self.theme,
                        cx,
                        |view, _ev, window, cx| {
                            view.spec_warnings_dismissed = true;
                            view.focus_active_pane(window, cx);
                            cx.notify();
                        },
                    )),
            );
        }

        let mut status_left = div().flex().flex_row().items_center().gap(px(8.0));
        status_left = status_left
            .child(
                div()
                    .w(px(7.0))
                    .h(px(7.0))
                    .rounded(px(4.0))
                    .bg(status_dot_color),
            )
            .child(status_label);
        if let Some(flavor) = shell_flavor {
            status_left = status_left.child(
                div()
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .bg(self.theme.surface_elevated)
                    .text_size(px(10.5))
                    .text_color(self.theme.accent)
                    .child(flavor),
            );
        }

        let locale_badge = match self.i18n.locale() {
            Locale::En => "EN",
            Locale::Es => "ES",
        };
        let theme_badge = match self.theme.preset {
            ThemePreset::Dark => self.i18n.t(MessageId::ThemeDark),
            ThemePreset::Light => self.i18n.t(MessageId::ThemeLight),
        };

        root = root
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .w_full()
                    .child(pane_content),
            )
            .child(
                div()
                    .h(px(24.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(12.0))
                    .bg(self.theme.surface)
                    .border_t_1()
                    .border_color(self.theme.border)
                    .text_size(px(11.0))
                    .text_color(self.theme.foreground_muted)
                    .child(status_left)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(grid_label)
                            .child(zoom_label)
                            .child(
                                div()
                                    .id("status-theme-toggle")
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(self.theme.foreground))
                                    .on_click(cx.listener(|view, _ev, window, cx| {
                                        view.toggle_theme(cx);
                                        view.focus_active_pane(window, cx);
                                    }))
                                    .child(theme_badge),
                            )
                            .child(
                                div()
                                    .id("status-locale-toggle")
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .rounded(px(3.0))
                                    .bg(self.theme.surface_elevated)
                                    .cursor_pointer()
                                    .hover(|s| s.text_color(self.theme.foreground))
                                    .on_click(cx.listener(|view, _ev, window, cx| {
                                        let next = view.i18n.locale().next();
                                        view.set_locale(next, cx);
                                        view.focus_active_pane(window, cx);
                                    }))
                                    .child(locale_badge),
                            ),
                    ),
            );

        if let Some(position) = self.new_tab_menu {
            let menu = self.render_new_tab_menu(position, cx);
            root = root.child(menu);
        }
        if self.tab_overflow_open
            && let Some(position) = self.tab_overflow_position
        {
            let popup = self.render_tab_overflow_popup(
                position,
                &hidden_indices,
                viewport_w,
                viewport_h,
                cx,
            );
            root = root.child(popup);
        }

        if let Some(prompt) = &self.workflow_prompt {
            let width = (viewport_w - 32.0).clamp(260.0, 500.0);
            let x = (viewport_w - width) * 0.5;
            let popup = render_workflow_prompt(
                prompt,
                x.max(8.0),
                84.0,
                width,
                &self.theme,
                &self.i18n,
                cx,
                Self::focus_workflow_field,
            );
            root = root.child(popup);
        }

        if self.palette.open {
            let width = (viewport_w - 32.0).clamp(260.0, 560.0);
            let x = (viewport_w - width) * 0.5;
            let popup = render_command_palette(
                &self.palette,
                x.max(8.0),
                62.0,
                width,
                &self.theme,
                &self.i18n,
                cx,
                Self::accept_palette_at,
            );
            root = root.child(popup);
        }

        if is_csd && !is_maximized {
            root = root
                .child(resize_edge_strip("resize-top", ResizeEdge::Top))
                .child(resize_edge_strip("resize-bottom", ResizeEdge::Bottom))
                .child(resize_edge_strip("resize-left", ResizeEdge::Left))
                .child(resize_edge_strip("resize-right", ResizeEdge::Right))
                .child(resize_corner_strip("resize-tl", ResizeEdge::TopLeft))
                .child(resize_corner_strip("resize-tr", ResizeEdge::TopRight))
                .child(resize_corner_strip("resize-bl", ResizeEdge::BottomLeft))
                .child(resize_corner_strip("resize-br", ResizeEdge::BottomRight));
        }

        root
    }
}

impl Focusable for SourisRootView {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        if self.settings_active {
            return self.settings_focus_handle.clone();
        }
        let active_id = self.tabs.active_tab().active_pane;
        if let Some(pane) = self.panes.get(&active_id) {
            return pane.read(cx).focus_handle(cx);
        }
        if let Some(pane) = self.panes.values().next() {
            return pane.read(cx).focus_handle(cx);
        }
        cx.focus_handle()
    }
}

fn resize_edge_strip(id: &'static str, edge: ResizeEdge) -> AnyElement {
    let base = div().id(id).absolute();
    let positioned = match edge {
        ResizeEdge::Top => base
            .top(px(0.0))
            .left(px(8.0))
            .right(px(8.0))
            .h(px(4.0))
            .cursor_ns_resize(),
        ResizeEdge::Bottom => base
            .bottom(px(0.0))
            .left(px(8.0))
            .right(px(8.0))
            .h(px(5.0))
            .cursor_ns_resize(),
        ResizeEdge::Left => base
            .left(px(0.0))
            .top(px(8.0))
            .bottom(px(8.0))
            .w(px(5.0))
            .cursor_ew_resize(),
        ResizeEdge::Right => base
            .right(px(0.0))
            .top(px(8.0))
            .bottom(px(8.0))
            .w(px(5.0))
            .cursor_ew_resize(),
        _ => base,
    };
    positioned
        .on_mouse_down(MouseButton::Left, move |_ev, window, _cx| {
            window.start_window_resize(edge);
        })
        .into_any_element()
}

fn resize_corner_strip(id: &'static str, edge: ResizeEdge) -> AnyElement {
    let base = div().id(id).absolute().w(px(6.0)).h(px(6.0));
    let positioned = match edge {
        ResizeEdge::TopLeft => base.top(px(0.0)).left(px(0.0)).cursor_nwse_resize(),
        ResizeEdge::TopRight => base.top(px(0.0)).right(px(0.0)).cursor_nesw_resize(),
        ResizeEdge::BottomLeft => base.bottom(px(0.0)).left(px(0.0)).cursor_nesw_resize(),
        ResizeEdge::BottomRight => base.bottom(px(0.0)).right(px(0.0)).cursor_nwse_resize(),
        _ => base,
    };
    positioned
        .on_mouse_down(MouseButton::Left, move |_ev, window, _cx| {
            window.start_window_resize(edge);
        })
        .into_any_element()
}
