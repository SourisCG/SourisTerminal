# Responsive Design

> [Versión en español](../es/responsive-design.md)

SourisTerminal keeps all responsive layout calculations inside pure, headless-tested functions (`crates/ui/src/layout/responsive.rs`, `crates/ui/src/terminal/{layout,metrics}.rs`, `crates/ui/src/panes/{tabs,splits}.rs`) verified by `crates/ui/tests/{grid_layout,layout_metrics,popup_placement,responsive}.rs`.

## Cell Metrics, High DPI & Zoom

- `CellMetrics::compute` derives logical cell width/height from base font size, monitor `scale_factor` (Wayland/X11 fractional scaling on Linux; PerMonitorV2 DPI awareness on Windows), and zoom level (`50%`–`300%`, `10%` steps via `Ctrl+=` / `Ctrl+-` / `Ctrl+0` or Settings).
- Cell dimensions snap to whole device pixels (`round(raw * scale) / scale`) so glyphs stay crisp across 1×, 1.25×, 1.5×, and 2× monitors.
- Changing DPI scale factor or zoom invalidates `GlyphRunCache` and triggers immediate visual reflow across all open panes.
- `GridDimensions::from_viewport` always clamps cleanly to a minimum of `1×1` cells.

## Live Resize & PTY Coalescing

- `ResizeCoalescer` (`32 ms` minimum interval) allows immediate GPU reflow during live window or split resizing while coalescing rapid `TIOCSWINSZ`/ConPTY resize ioctls to avoid flooding running TUIs or shells.
- Reflow works across primary scrollback, alternate screen (`DECSET 1049`), and the Warp-style prompt composer/block header.

## Adaptive Chrome, Tabs, Splits & Popups

| Component | Responsive Behavior |
| --- | --- |
| **Window minimum** | Enforced at `360 × 240` logical px (`MIN_WINDOW_WIDTH`, `MIN_WINDOW_HEIGHT`). |
| **Breakpoints** | `Compact` (< 640 px), `Medium` (640..1080 px), `Expanded` (≥ 1080 px). Compact mode hides secondary split buttons from the top bar and tightens header truncation budgets. |
| **Tab bar** | `compute_tab_bar_layout` transitions `Full` (168 px) → `Compact` (96..168 px) → `Overflow` (shows localized overflow count pill `tab-overflow-tooltip`). |
| **Split panes** | Recursive binary `SplitNode` (`Horizontal`/`Vertical`) enforces `MIN_PANE_WIDTH` (160 px) and `MIN_PANE_HEIGHT` (96 px) with clamped split ratios (`0.15..=0.85`). |
| **Popups & overlays** | `compute_popup_placement` flips automatically above/below the prompt anchor, clamps within viewport margins, and computes scrollable visible item counts. |
- Live window/split resizing uses the previous observed pane widths scaled synchronously by the viewport width ratio, so the final frame of a drag already paints the final wrap/scale with no trailing repaint. A 90 ms settle debounce coalesces the final size; while `PromptReady` hides the PTY grid behind the block stream, the PTY resize is deferred until the next command submission (no wake-up, no SIGWINCH prompt redraw, no end-of-resize blink). Resize-only snapshots that do not change visible cells/blocks do not trigger extra repaints.
