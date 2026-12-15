//! Custom GPUI `Element` rendering visible terminal cells on the GPU.
//!
//! Performance characteristics:
//! - Renders only visible rows from the latest [`GridSnapshot`].
//! - Coalesces adjacent uniform background cells into single `paint_quad` rectangles.
//! - Groups adjacent identically styled text cells into runs and shapes them through
//!   [`GlyphRunCache`] (LRU) to avoid per-cell allocations and redundant shaping.
//! - Draws selection highlight and cursor shape (Block / Beam / Underline / HollowBlock)
//!   as GPU quads.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, Element, ElementId, ElementInputHandler, Entity, FocusHandle, GlobalElementId,
    Hsla, InspectorElementId, LayoutId, Pixels, Point, Rgba, Size, Style, TextAlign, Window, fill,
    outline, point, px, size,
};
use souris_terminal_core::engine::rio_adapter::xterm_256_palette_rgb;
use souris_terminal_core::engine::{
    CellStyleSnapshot, ColorSpec, CursorShapeKind, GridSnapshot, UnderlineStyleKind,
};

use crate::terminal::metrics::CellMetrics;
use crate::terminal::selection::GridSelection;
use crate::terminal::text_cache::{GlyphRunCache, ShapedRunKey, hsla_to_rgba_u32};
use crate::terminal::view::TerminalView;
use crate::theme::Theme;

/// Padding inside the terminal grid viewport (logical pixels).
pub const GRID_PADDING_X: f32 = 8.0;
pub const GRID_PADDING_Y: f32 = 6.0;

/// Callback reporting layout bounds changes from `TerminalGridElement` back to `TerminalView`.
pub type BoundsObserver = Rc<dyn Fn(Bounds<Pixels>, f32)>;

/// GPU-accelerated terminal grid element.
pub struct TerminalGridElement {
    snapshot: Arc<GridSnapshot>,
    theme: Theme,
    font_family: String,
    metrics: CellMetrics,
    selection: Option<GridSelection>,
    focused: bool,
    text_cache: Rc<RefCell<GlyphRunCache>>,
    on_bounds: Option<BoundsObserver>,
    input_target: Option<(FocusHandle, Entity<TerminalView>)>,
}

impl std::fmt::Debug for TerminalGridElement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalGridElement")
            .field("cols", &self.snapshot.cols)
            .field("rows", &self.snapshot.rows)
            .finish_non_exhaustive()
    }
}

impl TerminalGridElement {
    /// Creates a new custom GPUI element for rendering one terminal pane's grid.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        snapshot: Arc<GridSnapshot>,
        theme: Theme,
        font_family: String,
        metrics: CellMetrics,
        selection: Option<GridSelection>,
        focused: bool,
        text_cache: Rc<RefCell<GlyphRunCache>>,
        on_bounds: Option<BoundsObserver>,
        input_target: Option<(FocusHandle, Entity<TerminalView>)>,
    ) -> Self {
        Self {
            snapshot,
            theme,
            font_family,
            metrics,
            selection,
            focused,
            text_cache,
            on_bounds,
            input_target,
        }
    }
}

impl Element for TerminalGridElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.0).into();
        style.size.height = gpui::relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        if let Some(observer) = &self.on_bounds {
            observer(bounds, window.scale_factor());
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((focus_handle, entity)) = &self.input_target {
            window.handle_input(
                focus_handle,
                ElementInputHandler::new(bounds, entity.clone()),
                cx,
            );
        }

        // Fill full viewport background first.
        window.paint_quad(fill(bounds, self.theme.background));

        let cell_w = self.metrics.cell_width;
        let cell_h = self.metrics.cell_height;
        let origin_x: f32 = bounds.origin.x.into();
        let origin_y: f32 = bounds.origin.y.into();
        let start_x = origin_x + GRID_PADDING_X;
        let start_y = origin_y + GRID_PADDING_Y;
        let font_size = px(self.metrics.font_size);
        let line_height = px(cell_h);
        let font_size_hundredths = (self.metrics.font_size * 100.0).round() as u32;
        let scale_hundredths = (window.scale_factor() * 100.0).round() as u32;

        let mut cache = self.text_cache.borrow_mut();

        for row in &self.snapshot.lines {
            if row.hidden_by_prompt_overlay {
                continue;
            }
            let row_y = start_y + (row.row_index as f32) * cell_h;

            // 1. Paint coalesced background runs + selection highlight quads.
            let mut bg_run_start = 0usize;
            let mut bg_run_color: Option<Hsla> = None;

            for (col_idx, cell) in row.cells.iter().enumerate() {
                let selected = self
                    .selection
                    .is_some_and(|sel| sel.contains(col_idx, row.row_index));
                let bg_color = if selected {
                    Some(self.theme.selection)
                } else {
                    let (_, resolved_bg) = resolve_cell_colors(cell.style, &self.theme);
                    if resolved_bg == self.theme.background {
                        None
                    } else {
                        Some(resolved_bg)
                    }
                };

                if bg_color != bg_run_color {
                    if let Some(color) = bg_run_color {
                        paint_cells_quad(
                            window,
                            start_x,
                            row_y,
                            bg_run_start,
                            col_idx - bg_run_start,
                            cell_w,
                            cell_h,
                            color,
                        );
                    }
                    bg_run_start = col_idx;
                    bg_run_color = bg_color;
                }
            }
            if let Some(color) = bg_run_color {
                paint_cells_quad(
                    window,
                    start_x,
                    row_y,
                    bg_run_start,
                    row.cells.len().saturating_sub(bg_run_start),
                    cell_w,
                    cell_h,
                    color,
                );
            }

            // 2. Group identically styled visible glyph runs and paint via LRU shaped cache.
            let mut run_text = String::with_capacity(row.cells.len());
            let mut run_start_col = 0usize;
            let mut run_style: Option<(Hsla, Option<Hsla>, CellStyleSnapshot)> = None;

            for (col_idx, cell) in row.cells.iter().enumerate() {
                if cell.wide_spacer {
                    continue;
                }

                let is_blank = cell.ch == ' '
                    && cell.zerowidth.is_empty()
                    && cell.style.underline == UnderlineStyleKind::None
                    && !cell.style.strikethrough;

                if cell.style.hidden || is_blank {
                    if !run_text.is_empty()
                        && let Some((fg, ul_color, st)) = run_style.take()
                    {
                        paint_text_run(
                            &mut cache,
                            &run_text,
                            &self.font_family,
                            font_size,
                            font_size_hundredths,
                            scale_hundredths,
                            line_height,
                            point(px(start_x + run_start_col as f32 * cell_w), px(row_y)),
                            fg,
                            ul_color,
                            st,
                            window,
                            cx,
                        );
                        run_text.clear();
                    }
                    continue;
                }

                let (mut fg, _) = resolve_cell_colors(cell.style, &self.theme);
                if cell.style.dim {
                    fg.a *= 0.65;
                }
                let ul_color = cell
                    .style
                    .underline_color
                    .map(|c| resolve_color_spec(c, true, &self.theme));

                let same_run = run_style.is_some_and(|(cur_fg, cur_ul, cur_st)| {
                    cur_fg == fg
                        && cur_ul == ul_color
                        && cur_st.bold == cell.style.bold
                        && cur_st.italic == cell.style.italic
                        && cur_st.underline == cell.style.underline
                        && cur_st.strikethrough == cell.style.strikethrough
                        && !cell.wide
                });

                if !same_run {
                    if !run_text.is_empty()
                        && let Some((prev_fg, prev_ul, prev_st)) = run_style.take()
                    {
                        paint_text_run(
                            &mut cache,
                            &run_text,
                            &self.font_family,
                            font_size,
                            font_size_hundredths,
                            scale_hundredths,
                            line_height,
                            point(px(start_x + run_start_col as f32 * cell_w), px(row_y)),
                            prev_fg,
                            prev_ul,
                            prev_st,
                            window,
                            cx,
                        );
                        run_text.clear();
                    }
                    run_start_col = col_idx;
                    run_style = Some((fg, ul_color, cell.style));
                }

                run_text.push(cell.ch);
                for &zw in &cell.zerowidth {
                    run_text.push(zw);
                }

                // Flush wide glyphs immediately so subsequent narrow cells stay grid-aligned.
                if cell.wide
                    && let Some((cur_fg, cur_ul, cur_st)) = run_style.take()
                {
                    paint_text_run(
                        &mut cache,
                        &run_text,
                        &self.font_family,
                        font_size,
                        font_size_hundredths,
                        scale_hundredths,
                        line_height,
                        point(px(start_x + run_start_col as f32 * cell_w), px(row_y)),
                        cur_fg,
                        cur_ul,
                        cur_st,
                        window,
                        cx,
                    );
                    run_text.clear();
                }
            }

            if !run_text.is_empty()
                && let Some((prev_fg, prev_ul, prev_st)) = run_style.take()
            {
                paint_text_run(
                    &mut cache,
                    &run_text,
                    &self.font_family,
                    font_size,
                    font_size_hundredths,
                    scale_hundredths,
                    line_height,
                    point(px(start_x + run_start_col as f32 * cell_w), px(row_y)),
                    prev_fg,
                    prev_ul,
                    prev_st,
                    window,
                    cx,
                );
            }
        }

        // 3. Paint terminal cursor overlay when visible.
        let cursor = self.snapshot.cursor;
        let cursor_row_hidden = self
            .snapshot
            .lines
            .get(cursor.row)
            .is_some_and(|r| r.hidden_by_prompt_overlay);
        if cursor.visible && !cursor_row_hidden && cursor.shape != CursorShapeKind::Hidden {
            let cx_px = start_x + cursor.col as f32 * cell_w;
            let cy_px = start_y + cursor.row as f32 * cell_h;
            let shape = if !self.focused {
                CursorShapeKind::HollowBlock
            } else {
                cursor.shape
            };
            match shape {
                CursorShapeKind::Block => {
                    let mut c = self.theme.cursor;
                    c.a = 0.65;
                    window.paint_quad(fill(
                        Bounds::new(point(px(cx_px), px(cy_px)), size(px(cell_w), px(cell_h))),
                        c,
                    ));
                }
                CursorShapeKind::HollowBlock => {
                    window.paint_quad(outline(
                        Bounds::new(point(px(cx_px), px(cy_px)), size(px(cell_w), px(cell_h))),
                        self.theme.cursor,
                        gpui::BorderStyle::Solid,
                    ));
                }
                CursorShapeKind::Beam => {
                    window.paint_quad(fill(
                        Bounds::new(point(px(cx_px), px(cy_px)), size(px(2.0), px(cell_h))),
                        self.theme.cursor,
                    ));
                }
                CursorShapeKind::Underline => {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(cx_px), px(cy_px + cell_h - 2.0)),
                            size(px(cell_w), px(2.0)),
                        ),
                        self.theme.cursor,
                    ));
                }
                CursorShapeKind::Hidden => {}
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_cells_quad(
    window: &mut Window,
    start_x: f32,
    row_y: f32,
    start_col: usize,
    cell_count: usize,
    cell_w: f32,
    cell_h: f32,
    color: Hsla,
) {
    if cell_count == 0 {
        return;
    }
    let rect = Bounds::new(
        point(px(start_x + start_col as f32 * cell_w), px(row_y)),
        Size::new(px(cell_count as f32 * cell_w), px(cell_h)),
    );
    window.paint_quad(fill(rect, color));
}

#[allow(clippy::too_many_arguments)]
fn paint_text_run(
    cache: &mut GlyphRunCache,
    text: &str,
    font_family: &str,
    font_size: Pixels,
    font_size_hundredths: u32,
    scale_hundredths: u32,
    line_height: Pixels,
    origin: Point<Pixels>,
    fg: Hsla,
    underline_color: Option<Hsla>,
    style: CellStyleSnapshot,
    window: &mut Window,
    cx: &mut App,
) {
    let key = ShapedRunKey {
        text: text.to_owned(),
        font_family: font_family.to_owned(),
        font_size_hundredths,
        scale_hundredths,
        fg_rgba: hsla_to_rgba_u32(fg),
        bold: style.bold,
        italic: style.italic,
        strikethrough: style.strikethrough,
        underline: style.underline,
        underline_rgba: underline_color.map(hsla_to_rgba_u32),
    };
    let shaped = cache.get_or_shape(key, font_size, fg, underline_color, window);
    let _ = shaped.paint(origin, line_height, TextAlign::Left, None, window, cx);
}

pub(crate) fn resolve_cell_colors(style: CellStyleSnapshot, theme: &Theme) -> (Hsla, Hsla) {
    let fg = resolve_color_spec(style.fg, true, theme);
    let bg = resolve_color_spec(style.bg, false, theme);
    if style.inverse { (bg, fg) } else { (fg, bg) }
}

pub(crate) fn resolve_color_spec(spec: ColorSpec, is_fg: bool, theme: &Theme) -> Hsla {
    match spec {
        ColorSpec::DefaultForeground => theme.foreground,
        ColorSpec::DefaultBackground => theme.background,
        ColorSpec::Indexed(idx) if idx < 16 => theme.ansi[usize::from(idx)],
        ColorSpec::Indexed(idx) => {
            let rgb = xterm_256_palette_rgb(usize::from(idx));
            Rgba {
                r: f32::from(rgb.r) / 255.0,
                g: f32::from(rgb.g) / 255.0,
                b: f32::from(rgb.b) / 255.0,
                a: 1.0,
            }
            .into()
        }
        ColorSpec::Rgb(r, g, b) => Rgba {
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
            a: 1.0,
        }
        .into(),
    }
    .tap_fg_flag(is_fg)
}

trait TapFgFlag {
    fn tap_fg_flag(self, _is_fg: bool) -> Self;
}

impl TapFgFlag for Hsla {
    fn tap_fg_flag(self, _is_fg: bool) -> Self {
        self
    }
}

/// Lightweight invisible GPUI element used in Warp Block Feed mode to observe
/// viewport bounds (for `(cols, rows)` PTY resize) and keep `window.handle_input`
/// (IME / text composition) registered without painting over block cards.
pub struct ViewportInputObserver {
    on_bounds: Option<BoundsObserver>,
    input_target: Option<(FocusHandle, Entity<TerminalView>)>,
}

impl std::fmt::Debug for ViewportInputObserver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewportInputObserver")
            .finish_non_exhaustive()
    }
}

impl ViewportInputObserver {
    /// Creates a new invisible viewport bounds + IME input observer.
    pub fn new(
        on_bounds: Option<BoundsObserver>,
        input_target: Option<(FocusHandle, Entity<TerminalView>)>,
    ) -> Self {
        Self {
            on_bounds,
            input_target,
        }
    }
}

impl Element for ViewportInputObserver {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.0).into();
        style.size.height = gpui::relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        if let Some(observer) = &self.on_bounds {
            observer(bounds, window.scale_factor());
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((focus_handle, entity)) = &self.input_target {
            window.handle_input(
                focus_handle,
                ElementInputHandler::new(bounds, entity.clone()),
                cx,
            );
        }
    }
}
