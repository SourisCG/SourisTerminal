//! `rio-vt` implementation of [`TerminalEngine`].

use std::sync::{Arc, Mutex};

use rio_vt::ansi::CursorShape;
use rio_vt::config::colors::{AnsiColor, ColorRgb, NamedColor};
use rio_vt::crosswords::grid::Scroll;
use rio_vt::crosswords::grid::row::Row;
use rio_vt::crosswords::pos::{Column, Line};
use rio_vt::crosswords::square::{Extras, Square, Wide};
use rio_vt::crosswords::style::{Style, StyleFlags, UnderlineKind};
use rio_vt::crosswords::{Crosswords, CrosswordsSize, MIN_COLUMNS, MIN_LINES, Mode};
use rio_vt::event::{EventListener, RioEvent, TerminalDamage, WindowId};
use rio_vt::performer::handler::Processor;
use rustc_hash::FxHashMap;

use crate::engine::TerminalEngine;
use crate::engine::snapshot::{
    CellSnapshot, CellStyleSnapshot, ColorSpec, CursorShapeKind, CursorSnapshot, GridSnapshot,
    RowSnapshot, TerminalModesSnapshot, UnderlineStyleKind,
};
use crate::policy::clipboard::{ClipboardDecision, ClipboardPolicy};
use crate::policy::sanitize::{sanitize_cwd, sanitize_title};

/// Shared sink capturing outbound PTY events and metadata emitted by `rio-vt`.
#[derive(Debug, Default)]
struct ListenerState {
    pty_replies: Vec<Vec<u8>>,
    title: Option<String>,
    cwd: Option<String>,
    clipboard_writes: Vec<String>,
    clipboard_read_blocked_count: u64,
    clipboard_policy: ClipboardPolicy,
    default_fg: ColorRgb,
    default_bg: ColorRgb,
    default_cursor: ColorRgb,
}

#[derive(Debug, Clone)]
struct AdapterListener {
    state: Arc<Mutex<ListenerState>>,
}

impl AdapterListener {
    fn new(clipboard_policy: ClipboardPolicy) -> Self {
        Self {
            state: Arc::new(Mutex::new(ListenerState {
                clipboard_policy,
                default_fg: ColorRgb {
                    r: 0xe6,
                    g: 0xea,
                    b: 0xf2,
                },
                default_bg: ColorRgb {
                    r: 0x12,
                    g: 0x14,
                    b: 0x1a,
                },
                default_cursor: ColorRgb {
                    r: 0x6a,
                    g: 0xa8,
                    b: 0xff,
                },
                ..ListenerState::default()
            })),
        }
    }
}

impl EventListener for AdapterListener {
    fn send_event(&self, event: RioEvent, _id: WindowId) {
        let mut state = self
            .state
            .lock()
            .expect("rio adapter listener lock poisoned");
        match event {
            RioEvent::PtyWrite(_route, text) => {
                state.pty_replies.push(text.into_bytes());
            }
            RioEvent::ColorRequest(_route, index, formatter) => {
                let rgb = match index {
                    256 => state.default_fg,
                    257 => state.default_bg,
                    258 => state.default_cursor,
                    _ => default_palette_rgb(index),
                };
                state.pty_replies.push(formatter(rgb).into_bytes());
            }
            RioEvent::Title(_route, raw_title) => {
                state.title = Some(sanitize_title(&raw_title));
            }
            RioEvent::ResetTitle => {
                state.title = None;
            }
            RioEvent::ClipboardStore(_ty, content) => {
                if state.clipboard_policy.check_write() == ClipboardDecision::Allow {
                    state.clipboard_writes.push(content);
                }
            }
            RioEvent::ClipboardLoad(_route, _ty, formatter) => {
                match state.clipboard_policy.check_read() {
                    ClipboardDecision::Allow => {
                        // Empty reply when allowed without a live system clipboard attached
                        // in headless mode; UI layer injects clipboard text when configured.
                        state.pty_replies.push(formatter("").into_bytes());
                    }
                    ClipboardDecision::Deny => {
                        state.clipboard_read_blocked_count =
                            state.clipboard_read_blocked_count.saturating_add(1);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Terminal engine backed by `rio-vt` (`Crosswords` + `Processor`).
pub struct RioAdapter {
    term: Crosswords<AdapterListener>,
    parser: Processor,
    listener: AdapterListener,
    logical_cols: usize,
    logical_rows: usize,
    cached_rows: Vec<Row<Square>>,
    cached_styles: Vec<Vec<Style>>,
    cached_extras: FxHashMap<u16, Extras>,
}

impl std::fmt::Debug for RioAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RioAdapter")
            .field("cols", &self.logical_cols)
            .field("rows", &self.logical_rows)
            .finish_non_exhaustive()
    }
}

impl RioAdapter {
    /// Creates a new `rio-vt` terminal engine with the given viewport dimensions
    /// and scrollback capacity.
    pub fn new(cols: usize, rows: usize, scrollback_lines: usize) -> Self {
        Self::with_policy(cols, rows, scrollback_lines, ClipboardPolicy::default())
    }

    /// Creates a new `rio-vt` terminal engine with an explicit clipboard policy.
    pub fn with_policy(
        cols: usize,
        rows: usize,
        scrollback_lines: usize,
        clipboard_policy: ClipboardPolicy,
    ) -> Self {
        let clamped_cols = cols.max(MIN_COLUMNS);
        let clamped_rows = rows.max(MIN_LINES);
        let size = CrosswordsSize::new(clamped_cols, clamped_rows);
        let listener = AdapterListener::new(clipboard_policy);
        let term = Crosswords::new(
            size,
            CursorShape::Block,
            listener.clone(),
            WindowId::from(0),
            0,
            scrollback_lines,
        );

        Self {
            term,
            parser: Processor::default(),
            listener,
            logical_cols: cols.max(1),
            logical_rows: rows.max(1),
            cached_rows: Vec::new(),
            cached_styles: Vec::new(),
            cached_extras: FxHashMap::default(),
        }
    }

    /// Updates the cached sanitized working directory reported by the OSC tap.
    pub fn set_cwd(&mut self, raw_cwd: &str) {
        if let Some(clean) = sanitize_cwd(raw_cwd) {
            let mut state = self
                .listener
                .state
                .lock()
                .expect("rio adapter listener lock poisoned");
            state.cwd = Some(clean);
        }
    }

    /// Drains any clipboard store requests allowed by policy (OSC 52 write).
    pub fn drain_clipboard_writes(&mut self) -> Vec<String> {
        let mut state = self
            .listener
            .state
            .lock()
            .expect("rio adapter listener lock poisoned");
        std::mem::take(&mut state.clipboard_writes)
    }

    /// Returns the number of OSC 52 clipboard read requests blocked by policy.
    pub fn blocked_clipboard_reads(&self) -> u64 {
        let state = self
            .listener
            .state
            .lock()
            .expect("rio adapter listener lock poisoned");
        state.clipboard_read_blocked_count
    }

    /// Returns the current cursor coordinates `(col, row)` in the viewport.
    pub fn cursor_position(&self) -> (usize, usize) {
        let cursor = self.term.cursor();
        (cursor.pos.col.0, cursor.pos.row.0.max(0) as usize)
    }

    /// Extracts styled cells along a single visible row for prompt capture.
    pub fn capture_row_cells(&mut self, row: usize) -> Vec<CellSnapshot> {
        let snap = self.snapshot();
        snap.lines
            .get(row)
            .map(|r| r.cells.clone())
            .unwrap_or_default()
    }
}

impl TerminalEngine for RioAdapter {
    fn advance(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    fn resize(&mut self, cols: usize, rows: usize) {
        self.logical_cols = cols.max(1);
        self.logical_rows = rows.max(1);
        let size = CrosswordsSize::new(cols.max(MIN_COLUMNS), rows.max(MIN_LINES));
        self.term.resize(size);
        self.term.mark_fully_damaged();
    }

    fn dimensions(&self) -> (usize, usize) {
        (self.logical_cols, self.logical_rows)
    }

    fn snapshot(&mut self) -> GridSnapshot {
        let damage = if self.term.is_fully_damaged() {
            TerminalDamage::Full
        } else {
            self.term
                .peek_damage_event()
                .unwrap_or(TerminalDamage::Partial)
        };
        self.term.snapshot_visible(
            &damage,
            &mut self.cached_rows,
            &mut self.cached_styles,
            &mut self.cached_extras,
        );
        self.term.reset_damage();

        let cols = self.term.columns().min(self.logical_cols.max(MIN_COLUMNS));
        let rows = self.cached_rows.len();
        let display_offset = self.term.display_offset();
        let mut lines = Vec::with_capacity(rows);

        for (row_idx, row) in self.cached_rows.iter().enumerate() {
            let styles = &self.cached_styles[row_idx];
            let mut cells = Vec::with_capacity(cols);
            for col_idx in 0..cols {
                let sq = &row[Column(col_idx)];
                let style = styles.get(col_idx).copied().unwrap_or_default();
                let wide = sq.wide();
                let mut zerowidth = Vec::new();
                let mut hyperlink = None;
                if let Some(extra_id) = sq.extras_id_checked()
                    && let Some(extra) = self.cached_extras.get(&extra_id)
                {
                    if !extra.zerowidth.is_empty() {
                        zerowidth.extend_from_slice(&extra.zerowidth);
                    }
                    if let Some(link) = &extra.hyperlink {
                        hyperlink = Some(link.uri().to_owned());
                    }
                }
                if hyperlink.is_none() {
                    let line_idx = Line(row_idx as i32 - display_offset as i32);
                    if let Some(link) = self.term.cell_hyperlink(line_idx, Column(col_idx)) {
                        hyperlink = Some(link.uri().to_owned());
                    }
                }
                cells.push(CellSnapshot {
                    ch: sq.c(),
                    zerowidth,
                    style: convert_style(style),
                    wide: wide == Wide::Wide,
                    wide_spacer: matches!(wide, Wide::Spacer | Wide::LeadingSpacer),
                    hyperlink,
                });
            }
            lines.push(RowSnapshot {
                row_index: row_idx,
                cells,
                dirty: row.dirty,
                hidden_by_prompt_overlay: false,
            });
        }

        let cursor_state = self.term.cursor();
        let mode = self.term.mode();
        let cursor = CursorSnapshot {
            col: cursor_state.pos.col.0,
            row: cursor_state.pos.row.0.max(0) as usize,
            shape: convert_cursor_shape(cursor_state.content),
            visible: mode.contains(Mode::SHOW_CURSOR) && display_offset == 0,
        };

        let modes = TerminalModesSnapshot {
            alt_screen: mode.contains(Mode::ALT_SCREEN),
            app_cursor: mode.contains(Mode::APP_CURSOR),
            app_keypad: mode.contains(Mode::APP_KEYPAD),
            bracketed_paste: mode.contains(Mode::BRACKETED_PASTE),
            focus_in_out: mode.contains(Mode::FOCUS_IN_OUT),
            mouse_report_click: mode.contains(Mode::MOUSE_REPORT_CLICK),
            mouse_drag: mode.contains(Mode::MOUSE_DRAG),
            mouse_motion: mode.contains(Mode::MOUSE_MOTION),
            mouse_sgr: mode.contains(Mode::SGR_MOUSE),
            mouse_utf8: mode.contains(Mode::UTF8_MOUSE),
            synchronized_output: self.term.synchronized_output(),
            kitty_keyboard_flags: self.term.keyboard_mode().bits(),
            modify_other_keys: self.term.modify_other_keys(),
        };

        GridSnapshot {
            cols,
            rows,
            display_offset,
            history_size: self.term.history_size(),
            cursor,
            modes,
            lines,
        }
    }

    fn drain_pty_replies(&mut self) -> Vec<Vec<u8>> {
        let mut state = self
            .listener
            .state
            .lock()
            .expect("rio adapter listener lock poisoned");
        std::mem::take(&mut state.pty_replies)
    }

    fn title(&self) -> Option<&str> {
        // Exposed via owned clone helper or synced field in Phase 2.
        None
    }

    fn cwd(&self) -> Option<&str> {
        None
    }

    fn is_alt_screen(&self) -> bool {
        self.term.mode().contains(Mode::ALT_SCREEN)
    }

    fn is_synchronized_output(&self) -> bool {
        self.term.synchronized_output()
    }

    fn scroll_display(&mut self, delta: i32) {
        self.term.scroll_display(Scroll::Delta(delta));
    }

    fn display_offset(&self) -> usize {
        self.term.display_offset()
    }

    fn history_size(&self) -> usize {
        self.term.history_size()
    }
}

impl RioAdapter {
    /// Returns the latest sanitized window title emitted via OSC 0/2.
    pub fn current_title(&self) -> Option<String> {
        self.listener
            .state
            .lock()
            .expect("rio adapter listener lock poisoned")
            .title
            .clone()
    }

    /// Returns the latest sanitized working directory emitted via OSC 7.
    pub fn current_cwd(&self) -> Option<String> {
        self.listener
            .state
            .lock()
            .expect("rio adapter listener lock poisoned")
            .cwd
            .clone()
    }
}

fn convert_cursor_shape(shape: CursorShape) -> CursorShapeKind {
    match shape {
        CursorShape::Block => CursorShapeKind::Block,
        CursorShape::Beam => CursorShapeKind::Beam,
        CursorShape::Underline => CursorShapeKind::Underline,
        CursorShape::Hidden => CursorShapeKind::Hidden,
    }
}

fn convert_style(style: Style) -> CellStyleSnapshot {
    let flags = style.flags;
    let underline = match style.flags.underline_kind() {
        Some(UnderlineKind::Single) => UnderlineStyleKind::Single,
        Some(UnderlineKind::Double) => UnderlineStyleKind::Double,
        Some(UnderlineKind::Curly) => UnderlineStyleKind::Curly,
        Some(UnderlineKind::Dotted) => UnderlineStyleKind::Dotted,
        Some(UnderlineKind::Dashed) => UnderlineStyleKind::Dashed,
        None => UnderlineStyleKind::None,
    };

    CellStyleSnapshot {
        fg: convert_color(style.fg, true),
        bg: convert_color(style.bg, false),
        underline_color: style.underline_color.map(|c| convert_color(c, true)),
        bold: flags.contains(StyleFlags::BOLD),
        dim: flags.contains(StyleFlags::DIM),
        italic: flags.contains(StyleFlags::ITALIC),
        inverse: flags.contains(StyleFlags::INVERSE),
        hidden: flags.contains(StyleFlags::HIDDEN),
        strikethrough: flags.contains(StyleFlags::STRIKEOUT),
        underline,
    }
}

fn convert_color(color: AnsiColor, is_fg: bool) -> ColorSpec {
    match color {
        AnsiColor::Named(named) => match named {
            NamedColor::Foreground | NamedColor::LightForeground | NamedColor::DimForeground => {
                ColorSpec::DefaultForeground
            }
            NamedColor::Background => ColorSpec::DefaultBackground,
            NamedColor::Black => ColorSpec::Indexed(0),
            NamedColor::Red => ColorSpec::Indexed(1),
            NamedColor::Green => ColorSpec::Indexed(2),
            NamedColor::Yellow => ColorSpec::Indexed(3),
            NamedColor::Blue => ColorSpec::Indexed(4),
            NamedColor::Magenta => ColorSpec::Indexed(5),
            NamedColor::Cyan => ColorSpec::Indexed(6),
            NamedColor::White => ColorSpec::Indexed(7),
            NamedColor::LightBlack => ColorSpec::Indexed(8),
            NamedColor::LightRed => ColorSpec::Indexed(9),
            NamedColor::LightGreen => ColorSpec::Indexed(10),
            NamedColor::LightYellow => ColorSpec::Indexed(11),
            NamedColor::LightBlue => ColorSpec::Indexed(12),
            NamedColor::LightMagenta => ColorSpec::Indexed(13),
            NamedColor::LightCyan => ColorSpec::Indexed(14),
            NamedColor::LightWhite => ColorSpec::Indexed(15),
            _ if is_fg => ColorSpec::DefaultForeground,
            _ => ColorSpec::DefaultBackground,
        },
        AnsiColor::Indexed(idx) => ColorSpec::Indexed(idx),
        AnsiColor::Spec(rgb) => ColorSpec::Rgb(rgb.r, rgb.g, rgb.b),
    }
}

fn default_palette_rgb(index: usize) -> ColorRgb {
    match index {
        0 => ColorRgb {
            r: 0x1d,
            g: 0x20,
            b: 0x29,
        },
        1 => ColorRgb {
            r: 0xf4,
            g: 0x70,
            b: 0x70,
        },
        2 => ColorRgb {
            r: 0x5b,
            g: 0xd6,
            b: 0x94,
        },
        3 => ColorRgb {
            r: 0xf5,
            g: 0xc2,
            b: 0x6b,
        },
        4 => ColorRgb {
            r: 0x6a,
            g: 0xa8,
            b: 0xff,
        },
        5 => ColorRgb {
            r: 0xc7,
            g: 0x92,
            b: 0xea,
        },
        6 => ColorRgb {
            r: 0x56,
            g: 0xd4,
            b: 0xdd,
        },
        7 => ColorRgb {
            r: 0xd4,
            g: 0xda,
            b: 0xe6,
        },
        _ => ColorRgb {
            r: 0x8c,
            g: 0x96,
            b: 0xab,
        },
    }
}
