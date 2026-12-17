//! Cell-accurate GPUI element used to paint responsive command-block output rows.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels, Point,
    Size, Style, TextAlign, Window, fill, outline, point, px, relative,
};
use souris_terminal_core::engine::{
    CellSnapshot, CellStyleSnapshot, CursorShapeKind, CursorSnapshot, GridSnapshot,
    UnderlineStyleKind,
};

use crate::terminal::grid_element::{BoundsObserver, resolve_cell_colors};
use crate::terminal::metrics::CellMetrics;
use crate::terminal::text_cache::{GlyphRunCache, ShapedRunKey, hsla_to_rgba_u32};
use crate::theme::Theme;

/// Element that paints pre-reflowed styled output rows using terminal cell metrics.
pub struct BlockOutputElement {
    rows: Arc<Vec<Vec<CellSnapshot>>>,
    theme: Theme,
    font_family: String,
    metrics: CellMetrics,
    text_cache: Rc<RefCell<GlyphRunCache>>,
    selection_rows: Option<Vec<Option<(usize, usize)>>>,
    cursor: Option<CursorSnapshot>,
    on_bounds: Option<BoundsObserver>,
}

impl std::fmt::Debug for BlockOutputElement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlockOutputElement")
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

impl BlockOutputElement {
    /// Creates a new output element for `rows` already reflowed to the visible width.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        rows: Arc<Vec<Vec<CellSnapshot>>>,
        theme: Theme,
        font_family: String,
        metrics: CellMetrics,
        text_cache: Rc<RefCell<GlyphRunCache>>,
        selection_rows: Option<Vec<Option<(usize, usize)>>>,
        cursor: Option<CursorSnapshot>,
        on_bounds: Option<BoundsObserver>,
    ) -> Self {
        Self {
            rows,
            theme,
            font_family,
            metrics,
            text_cache,
            selection_rows,
            cursor,
            on_bounds,
        }
    }
}

impl Element for BlockOutputElement {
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
        style.size.width = relative(1.0).into();
        let cursor_rows = self
            .cursor
            .filter(|cursor| cursor.visible && cursor.shape != CursorShapeKind::Hidden)
            .map_or(0, |cursor| cursor.row + 1);
        let height = (self.rows.len().max(cursor_rows).max(1) as f32) * self.metrics.cell_height;
        style.size.height = px(height).into();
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
        let cell_w = self.metrics.cell_width;
        let cell_h = self.metrics.cell_height;
        let origin_x: f32 = bounds.origin.x.into();
        let origin_y: f32 = bounds.origin.y.into();
        let font_size = px(self.metrics.font_size);
        let line_height = px(cell_h);
        let font_size_hundredths = (self.metrics.font_size * 100.0).round() as u32;
        let scale_hundredths = (window.scale_factor() * 100.0).round() as u32;
        let mut cache = self.text_cache.borrow_mut();

        for (row_idx, row) in self.rows.iter().enumerate() {
            let row_y = origin_y + row_idx as f32 * cell_h;

            // Background runs (selection highlight replaces cell background).
            let row_selection = self
                .selection_rows
                .as_ref()
                .and_then(|rows| rows.get(row_idx))
                .copied()
                .flatten();
            let mut bg_start = 0usize;
            let mut bg_color = None;
            for (col_idx, cell) in row.iter().enumerate() {
                if cell.wide_spacer {
                    continue;
                }
                let selected =
                    row_selection.is_some_and(|(start, end)| col_idx >= start && col_idx <= end);
                let color = if selected {
                    Some(self.theme.selection)
                } else {
                    let (_, bg) = resolve_cell_colors(cell.style, &self.theme);
                    (bg != self.theme.background).then_some(bg)
                };
                if color != bg_color {
                    if let Some(color) = bg_color {
                        paint_quad(
                            window,
                            origin_x + bg_start as f32 * cell_w,
                            row_y,
                            (col_idx - bg_start) as f32 * cell_w,
                            cell_h,
                            color,
                        );
                    }
                    bg_start = col_idx;
                    bg_color = color;
                }
            }
            if let Some(color) = bg_color {
                paint_quad(
                    window,
                    origin_x + bg_start as f32 * cell_w,
                    row_y,
                    (row.len().saturating_sub(bg_start)) as f32 * cell_w,
                    cell_h,
                    color,
                );
            }

            // Styled glyph runs.
            let mut run_text = String::new();
            let mut run_start_col = 0usize;
            let mut run_style: Option<(gpui::Hsla, Option<gpui::Hsla>, CellStyleSnapshot)> = None;
            for (col_idx, cell) in row.iter().enumerate() {
                if cell.wide_spacer {
                    continue;
                }
                let is_blank = cell.ch == ' '
                    && cell.zerowidth.is_empty()
                    && cell.style.underline == UnderlineStyleKind::None
                    && !cell.style.strikethrough;
                if cell.style.hidden || is_blank {
                    if !run_text.is_empty()
                        && let Some((fg, ul, st)) = run_style.take()
                    {
                        paint_run(
                            &mut cache,
                            &run_text,
                            &self.font_family,
                            font_size,
                            font_size_hundredths,
                            scale_hundredths,
                            line_height,
                            point(px(origin_x + run_start_col as f32 * cell_w), px(row_y)),
                            fg,
                            ul,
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
                    .map(|c| resolve_color(c, &self.theme));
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
                        paint_run(
                            &mut cache,
                            &run_text,
                            &self.font_family,
                            font_size,
                            font_size_hundredths,
                            scale_hundredths,
                            line_height,
                            point(px(origin_x + run_start_col as f32 * cell_w), px(row_y)),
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
                if cell.wide
                    && let Some((cur_fg, cur_ul, cur_st)) = run_style.take()
                {
                    paint_run(
                        &mut cache,
                        &run_text,
                        &self.font_family,
                        font_size,
                        font_size_hundredths,
                        scale_hundredths,
                        line_height,
                        point(px(origin_x + run_start_col as f32 * cell_w), px(row_y)),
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
                && let Some((fg, ul, st)) = run_style.take()
            {
                paint_run(
                    &mut cache,
                    &run_text,
                    &self.font_family,
                    font_size,
                    font_size_hundredths,
                    scale_hundredths,
                    line_height,
                    point(px(origin_x + run_start_col as f32 * cell_w), px(row_y)),
                    fg,
                    ul,
                    st,
                    window,
                    cx,
                );
            }
        }

        if let Some(cursor) = self.cursor
            && cursor.visible
            && cursor.shape != CursorShapeKind::Hidden
        {
            let cx_px = origin_x + cursor.col as f32 * cell_w;
            let cy_px = origin_y + cursor.row as f32 * cell_h;
            match cursor.shape {
                CursorShapeKind::Block => {
                    let mut color = self.theme.cursor;
                    color.a = 0.65;
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(cx_px), px(cy_px)),
                            Size::new(px(cell_w), px(cell_h)),
                        ),
                        color,
                    ));
                }
                CursorShapeKind::HollowBlock => {
                    window.paint_quad(outline(
                        Bounds::new(
                            point(px(cx_px), px(cy_px)),
                            Size::new(px(cell_w), px(cell_h)),
                        ),
                        self.theme.cursor,
                        gpui::BorderStyle::Solid,
                    ));
                }
                CursorShapeKind::Beam => {
                    window.paint_quad(fill(
                        Bounds::new(point(px(cx_px), px(cy_px)), Size::new(px(2.0), px(cell_h))),
                        self.theme.cursor,
                    ));
                }
                CursorShapeKind::Underline => {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(px(cx_px), px(cy_px + cell_h - 2.0)),
                            Size::new(px(cell_w), px(2.0)),
                        ),
                        self.theme.cursor,
                    ));
                }
                CursorShapeKind::Hidden => {}
            }
        }
    }
}

fn paint_quad(window: &mut Window, x: f32, y: f32, w: f32, h: f32, color: gpui::Hsla) {
    if w <= 0.0 {
        return;
    }
    window.paint_quad(fill(
        Bounds::new(point(px(x), px(y)), Size::new(px(w), px(h))),
        color,
    ));
}

fn resolve_color(spec: souris_terminal_core::engine::ColorSpec, theme: &Theme) -> gpui::Hsla {
    let dummy = CellStyleSnapshot {
        fg: spec,
        ..CellStyleSnapshot::default()
    };
    resolve_cell_colors(dummy, theme).0
}

#[allow(clippy::too_many_arguments)]
fn paint_run(
    cache: &mut GlyphRunCache,
    text: &str,
    font_family: &str,
    font_size: Pixels,
    font_size_hundredths: u32,
    scale_hundredths: u32,
    line_height: Pixels,
    origin: Point<Pixels>,
    fg: gpui::Hsla,
    underline_color: Option<gpui::Hsla>,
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

#[allow(dead_code)]
fn _grid_snapshot_anchor(_: &GridSnapshot) {}
