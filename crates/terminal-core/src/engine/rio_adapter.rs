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
use rio_vt::event::{EventListener, RioEvent, TerminalDamage, WindowId, WindowSize};
use rio_vt::performer::handler::Processor;
use rustc_hash::FxHashMap;

use crate::engine::TerminalEngine;
use crate::engine::snapshot::{
    CellSnapshot, CellStyleSnapshot, ColorSpec, CursorShapeKind, CursorSnapshot, GridSnapshot,
    RowSnapshot, TerminalModesSnapshot, UnderlineStyleKind,
};
use crate::policy::clipboard::{ClipboardDecision, ClipboardPolicy};
use crate::policy::limits::{ImageLimits, LimitViolation};
use crate::policy::sanitize::{sanitize_cwd, sanitize_title};

/// Callback invoked when OSC 52 clipboard read is explicitly permitted by policy.
pub type ClipboardReader = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// Shared sink capturing outbound PTY events and metadata emitted by `rio-vt`.
struct ListenerState {
    pty_replies: Vec<Vec<u8>>,
    title: Option<String>,
    cwd: Option<String>,
    clipboard_writes: Vec<String>,
    clipboard_read_blocked_count: u64,
    clipboard_write_blocked_count: u64,
    clipboard_policy: ClipboardPolicy,
    clipboard_reader: Option<ClipboardReader>,
    image_limits: ImageLimits,
    image_rejections: Vec<LimitViolation>,
    window_size: WindowSize,
    default_fg: ColorRgb,
    default_bg: ColorRgb,
    default_cursor: ColorRgb,
}

impl std::fmt::Debug for ListenerState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ListenerState")
            .field("pty_replies", &self.pty_replies.len())
            .field("title", &self.title)
            .field("cwd", &self.cwd)
            .field("clipboard_policy", &self.clipboard_policy)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
struct AdapterListener {
    state: Arc<Mutex<ListenerState>>,
}

impl AdapterListener {
    fn new(
        clipboard_policy: ClipboardPolicy,
        image_limits: ImageLimits,
        cols: u16,
        rows: u16,
    ) -> Self {
        Self {
            state: Arc::new(Mutex::new(ListenerState {
                pty_replies: Vec::new(),
                title: None,
                cwd: None,
                clipboard_writes: Vec::new(),
                clipboard_read_blocked_count: 0,
                clipboard_write_blocked_count: 0,
                clipboard_policy,
                clipboard_reader: None,
                image_limits,
                image_rejections: Vec::new(),
                window_size: WindowSize {
                    cols,
                    rows,
                    width: cols.saturating_mul(9),
                    height: rows.saturating_mul(18),
                },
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
                    _ => xterm_256_palette_rgb(index),
                };
                state.pty_replies.push(formatter(rgb).into_bytes());
            }
            RioEvent::TextAreaSizeRequest(_route, formatter) => {
                let ws = state.window_size;
                state.pty_replies.push(formatter(ws).into_bytes());
            }
            RioEvent::Title(_route, raw_title) => {
                state.title = Some(sanitize_title(&raw_title));
            }
            RioEvent::ResetTitle => {
                state.title = None;
            }
            RioEvent::ClipboardStore(_ty, content) => {
                if state.clipboard_policy.check_write() == ClipboardDecision::Allow
                    && content.len() <= state.clipboard_policy.max_write_bytes
                {
                    state.clipboard_writes.push(content);
                } else {
                    state.clipboard_write_blocked_count =
                        state.clipboard_write_blocked_count.saturating_add(1);
                }
            }
            RioEvent::ClipboardLoad(_route, _ty, formatter) => {
                match state.clipboard_policy.check_read() {
                    ClipboardDecision::Allow => {
                        let text = state
                            .clipboard_reader
                            .as_ref()
                            .and_then(|reader| reader())
                            .unwrap_or_default();
                        state.pty_replies.push(formatter(&text).into_bytes());
                    }
                    ClipboardDecision::Deny => {
                        state.clipboard_read_blocked_count =
                            state.clipboard_read_blocked_count.saturating_add(1);
                    }
                }
            }
            RioEvent::UpdateGraphics { queues, .. } => {
                let limits = state.image_limits;
                for graphic in &queues.pending {
                    if let Err(err) =
                        limits.validate_dimensions(graphic.width as u32, graphic.height as u32)
                    {
                        state.image_rejections.push(err);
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
    cached_title: Option<String>,
    cached_cwd: Option<String>,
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
        Self::with_policies(
            cols,
            rows,
            scrollback_lines,
            clipboard_policy,
            ImageLimits::default(),
        )
    }

    /// Creates a new `rio-vt` terminal engine with explicit clipboard and image policies.
    pub fn with_policies(
        cols: usize,
        rows: usize,
        scrollback_lines: usize,
        clipboard_policy: ClipboardPolicy,
        image_limits: ImageLimits,
    ) -> Self {
        let clamped_cols = cols.max(MIN_COLUMNS);
        let clamped_rows = rows.max(MIN_LINES);
        let size = CrosswordsSize::new(clamped_cols, clamped_rows);
        let listener = AdapterListener::new(
            clipboard_policy,
            image_limits,
            clamped_cols as u16,
            clamped_rows as u16,
        );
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
            cached_title: None,
            cached_cwd: None,
            cached_rows: Vec::new(),
            cached_styles: Vec::new(),
            cached_extras: FxHashMap::default(),
        }
    }

    /// Installs an optional clipboard reader invoked only when `ClipboardPolicy::allow_read`
    /// is explicitly enabled.
    pub fn set_clipboard_reader(&mut self, reader: ClipboardReader) {
        let mut state = self
            .listener
            .state
            .lock()
            .expect("rio adapter listener lock poisoned");
        state.clipboard_reader = Some(reader);
    }

    /// Updates the theme palette defaults used for OSC 10/11/12 dynamic color queries.
    pub fn set_theme_rgb(&mut self, fg: (u8, u8, u8), bg: (u8, u8, u8), cursor: (u8, u8, u8)) {
        let mut state = self
            .listener
            .state
            .lock()
            .expect("rio adapter listener lock poisoned");
        state.default_fg = ColorRgb {
            r: fg.0,
            g: fg.1,
            b: fg.2,
        };
        state.default_bg = ColorRgb {
            r: bg.0,
            g: bg.1,
            b: bg.2,
        };
        state.default_cursor = ColorRgb {
            r: cursor.0,
            g: cursor.1,
            b: cursor.2,
        };
    }

    /// Updates the cached sanitized working directory reported by the OSC tap.
    pub fn set_cwd(&mut self, raw_cwd: &str) {
        if let Some(clean) = sanitize_cwd(raw_cwd) {
            self.cached_cwd = Some(clean.clone());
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

    /// Returns the number of OSC 52 clipboard write requests blocked by policy or size cap.
    pub fn blocked_clipboard_writes(&self) -> u64 {
        let state = self
            .listener
            .state
            .lock()
            .expect("rio adapter listener lock poisoned");
        state.clipboard_write_blocked_count
    }

    /// Drains any image safety violations recorded while parsing graphics events.
    pub fn drain_image_rejections(&mut self) -> Vec<LimitViolation> {
        let mut state = self
            .listener
            .state
            .lock()
            .expect("rio adapter listener lock poisoned");
        std::mem::take(&mut state.image_rejections)
    }

    /// Returns the current cursor coordinates `(col, row)` in the viewport.
    pub fn cursor_position(&self) -> (usize, usize) {
        let cursor = self.term.cursor();
        (cursor.pos.col.0, cursor.pos.row.0.max(0) as usize)
    }

    /// Returns the number of scrollback lines currently stored in the engine.
    pub fn history_size(&self) -> usize {
        self.term.history_size()
    }

    /// Returns the cursor's absolute row index (`history_size + viewport_row`).
    pub fn absolute_cursor_row(&self) -> usize {
        self.term.history_size() + self.cursor_position().1
    }

    /// Captures cursor position (absolute row), shape, and visibility without cloning the grid.
    pub fn cursor_snapshot_absolute(&self) -> CursorSnapshot {
        let cursor_state = self.term.cursor();
        let mode = self.term.mode();
        CursorSnapshot {
            col: cursor_state.pos.col.0,
            row: self.absolute_cursor_row(),
            shape: convert_cursor_shape(cursor_state.content),
            visible: mode.contains(Mode::SHOW_CURSOR) && self.term.display_offset() == 0,
        }
    }

    /// Captures styled cells across an absolute grid range (`history_size + row`),
    /// capping to `max_lines` and trimming trailing blank rows.
    ///
    /// Returns `(rows, truncated_earlier_line_count)`.
    pub fn capture_absolute_range(
        &mut self,
        start_abs: usize,
        end_abs_inclusive: usize,
        max_lines: usize,
    ) -> (Vec<Vec<CellSnapshot>>, usize) {
        let hist = self.term.history_size();
        let screen_lines = self.logical_rows.max(MIN_LINES);
        let total_grid_rows = hist.saturating_add(screen_lines);
        if total_grid_rows == 0 || end_abs_inclusive < start_abs || start_abs >= total_grid_rows {
            return (Vec::new(), 0);
        }

        let clamped_end = end_abs_inclusive.min(total_grid_rows - 1);
        let total = clamped_end - start_abs + 1;
        let max_keep = max_lines.max(1);
        let truncated = total.saturating_sub(max_keep);
        let effective_start = start_abs + truncated;

        let cols = self.term.columns().min(self.logical_cols.max(MIN_COLUMNS));
        let mut styles_buf = Vec::new();
        let mut rows = Vec::with_capacity(clamped_end - effective_start + 1);

        for abs_row in effective_start..=clamped_end {
            let line_idx = Line((abs_row as i32) - (hist as i32));
            let row = &self.term.grid[line_idx];
            self.term.grid.resolve_row_styles(row, &mut styles_buf);
            let cells = convert_row_to_cells(
                &self.term,
                row,
                &styles_buf,
                &self.cached_extras,
                line_idx,
                cols,
            );
            rows.push(cells);
        }

        while rows.last().is_some_and(|r| is_blank_row(r)) {
            rows.pop();
        }

        (rows, truncated)
    }

    /// Extracts styled cells along a single visible row for prompt capture.
    pub fn capture_row_cells(&mut self, row: usize) -> Vec<CellSnapshot> {
        let snap = self.snapshot();
        snap.lines
            .get(row)
            .map(|r| r.cells.clone())
            .unwrap_or_default()
    }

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

    /// Explicitly forces ending an active DEC 2026 synchronized output block.
    pub fn force_end_sync_output(&mut self) {
        self.term.end_sync_update();
    }

    fn sync_metadata(&mut self) {
        let state = self
            .listener
            .state
            .lock()
            .expect("rio adapter listener lock poisoned");
        self.cached_title = state.title.clone();
        if state.cwd.is_some() {
            self.cached_cwd = state.cwd.clone();
        }
    }
}

impl TerminalEngine for RioAdapter {
    fn advance(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
        self.sync_metadata();
    }

    fn resize(&mut self, cols: usize, rows: usize) {
        let width_px = (cols.max(1) as u16).saturating_mul(9);
        let height_px = (rows.max(1) as u16).saturating_mul(18);
        self.resize_with_pixels(cols, rows, width_px, height_px);
    }

    fn resize_with_pixels(&mut self, cols: usize, rows: usize, width_px: u16, height_px: u16) {
        self.logical_cols = cols.max(1);
        self.logical_rows = rows.max(1);
        let clamped_cols = cols.max(MIN_COLUMNS);
        let clamped_rows = rows.max(MIN_LINES);
        {
            let mut state = self
                .listener
                .state
                .lock()
                .expect("rio adapter listener lock poisoned");
            state.window_size = WindowSize {
                cols: clamped_cols as u16,
                rows: clamped_rows as u16,
                width: width_px,
                height: height_px,
            };
        }
        let size = CrosswordsSize::new(clamped_cols, clamped_rows);
        self.term.resize(size);
        self.term.mark_fully_damaged();
    }

    fn dimensions(&self) -> (usize, usize) {
        (self.logical_cols, self.logical_rows)
    }

    fn snapshot(&mut self) -> GridSnapshot {
        self.sync_metadata();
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
            let line_idx = Line(row_idx as i32 - display_offset as i32);
            let cells =
                convert_row_to_cells(&self.term, row, styles, &self.cached_extras, line_idx, cols);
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
        self.cached_title.as_deref()
    }

    fn cwd(&self) -> Option<&str> {
        self.cached_cwd.as_deref()
    }

    fn is_alt_screen(&self) -> bool {
        self.term.mode().contains(Mode::ALT_SCREEN)
    }

    fn is_synchronized_output(&self) -> bool {
        self.term.synchronized_output()
    }

    fn expire_sync_output_if_needed(&mut self) -> bool {
        if self.term.synchronized_output()
            && self.term.sync_update_expired(rio_vt::time::Instant::now())
        {
            self.term.end_sync_update();
            return true;
        }
        false
    }

    fn scroll_display(&mut self, delta: i32) {
        self.term.scroll_display(Scroll::Delta(delta));
    }

    fn scroll_to_bottom(&mut self) {
        self.term.scroll_display(Scroll::Bottom);
    }

    fn clear_history(&mut self) {
        self.term.clear_saved_history();
        self.term.mark_fully_damaged();
    }

    fn display_offset(&self) -> usize {
        self.term.display_offset()
    }

    fn history_size(&self) -> usize {
        self.term.history_size()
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

fn convert_row_to_cells(
    term: &Crosswords<AdapterListener>,
    row: &Row<Square>,
    styles: &[Style],
    cached_extras: &FxHashMap<u16, Extras>,
    line_idx: Line,
    cols: usize,
) -> Vec<CellSnapshot> {
    let mut cells = Vec::with_capacity(cols);
    for col_idx in 0..cols {
        let sq = &row[Column(col_idx)];
        let style = styles.get(col_idx).copied().unwrap_or_default();
        let wide = sq.wide();
        let mut zerowidth = Vec::new();
        let mut hyperlink = None;
        if let Some(extra_id) = sq.extras_id_checked()
            && let Some(extra) = cached_extras.get(&extra_id)
        {
            if !extra.zerowidth.is_empty() {
                zerowidth.extend_from_slice(&extra.zerowidth);
            }
            if let Some(link) = &extra.hyperlink {
                hyperlink = Some(link.uri().to_owned());
            }
        }
        if hyperlink.is_none()
            && let Some(link) = term.cell_hyperlink(line_idx, Column(col_idx))
        {
            hyperlink = Some(link.uri().to_owned());
        }
        let ch = match sq.c() {
            '\0' => ' ',
            c => c,
        };
        cells.push(CellSnapshot {
            ch,
            zerowidth,
            style: convert_style(style),
            wide: wide == Wide::Wide,
            wide_spacer: matches!(wide, Wide::Spacer | Wide::LeadingSpacer),
            hyperlink,
        });
    }
    cells
}

fn is_blank_row(cells: &[CellSnapshot]) -> bool {
    cells.iter().all(|c| {
        c.ch == ' '
            && c.zerowidth.is_empty()
            && c.style.bg == ColorSpec::DefaultBackground
            && !c.style.inverse
            && c.style.underline == UnderlineStyleKind::None
            && !c.style.strikethrough
    })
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

/// Resolves standard xterm 256-color palette index `0..=255` to RGB.
pub fn xterm_256_palette_rgb(index: usize) -> ColorRgb {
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
        8 => ColorRgb {
            r: 0x5a,
            g: 0x63,
            b: 0x78,
        },
        9 => ColorRgb {
            r: 0xff,
            g: 0x8c,
            b: 0x8c,
        },
        10 => ColorRgb {
            r: 0x7e,
            g: 0xe8,
            b: 0xad,
        },
        11 => ColorRgb {
            r: 0xff,
            g: 0xd5,
            b: 0x8a,
        },
        12 => ColorRgb {
            r: 0x8e,
            g: 0xc0,
            b: 0xff,
        },
        13 => ColorRgb {
            r: 0xda,
            g: 0xb0,
            b: 0xf7,
        },
        14 => ColorRgb {
            r: 0x7c,
            g: 0xe7,
            b: 0xef,
        },
        15 => ColorRgb {
            r: 0xff,
            g: 0xff,
            b: 0xff,
        },
        16..=231 => {
            let n = index - 16;
            let r = n / 36;
            let g = (n % 36) / 6;
            let b = n % 6;
            let to_u8 = |v: usize| if v == 0 { 0 } else { (55 + v * 40) as u8 };
            ColorRgb {
                r: to_u8(r),
                g: to_u8(g),
                b: to_u8(b),
            }
        }
        232..=255 => {
            let level = (8 + (index - 232) * 10) as u8;
            ColorRgb {
                r: level,
                g: level,
                b: level,
            }
        }
        _ => ColorRgb {
            r: 0x8c,
            g: 0x96,
            b: 0xab,
        },
    }
}
