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
| **Tab bar** | Full-height flat Warp-style segmented tabs sharing the titlebar surface with subtle vertical separators and a lighter active-tab surface (no curved Chrome silhouettes, rounded pills, status dots, or strip-left accent dot): `tab_width_for_title_width`/`fit_tab_widths` keep short titles compact, let the active tab grow up to ~220 px (inactive long titles cap at ~180 px), preserve widths when everything fits, and proportionally reduce only the extra width above the 84 px minimum under pressure (`Full`/`Compact`/`Overflow`). `tab_strip.rs` drives slot geometry/easing; long titles truncate with an ellipsis and a full-title hover tooltip. `AnimatedStrip` interpolates positions/widths (180 ms ease-out cubic) for structural open/close/reorder/rename/overflow transitions; freshly opened tabs snap title/cwd width updates until their first prompt (90 ms fade-in overlay) and the `+` snaps with them, avoiding cascading startup motion. A dragged tab lifts into a flat rounded preview that follows the pointer while neighbors slide continuously into their slots. Tabs show a hover/active circular close `×` with a close-tab tooltip, wheel over the strip cycles tabs, and middle click closes a tab. Overflow shows the localized count pill `tab-overflow-tooltip` (with tooltip) and opens a responsive Warp popup with hidden tabs and internal scrolling; selecting one promotes it to the first tab position and hides the last visible tab. Right-clicking `+` offers explicit new-tab-at-current-folder/home actions. |
| **Split panes** | Recursive binary `SplitNode` (`Horizontal`/`Vertical`) enforces `MIN_PANE_WIDTH` (160 px) and `MIN_PANE_HEIGHT` (96 px) with clamped split ratios (`0.15..=0.85`). Dividers are draggable 6 px handles (`ew`/`ns` resize cursor, hover accent) with continuous ratio updates and double-click reset to 50/50; every pane in a multi-pane tab exposes a corner `×` close button (also `Ctrl+Shift+W` for the active pane/tab). |
| **Popups & overlays** | `compute_popup_placement` flips automatically above/below the prompt anchor, clamps within viewport margins, and computes scrollable visible item counts. Command palette, block find bar, history search, workflow parameter form, and Git branch switcher use rounded Warp panels with tooltipped prev/next/close buttons where navigation applies. |
| **Composer & chrome** | A centered floating composer card (max width 820 px) sits above the bottom edge with integrated context/keyboard hints and accent focus border; the fixed bottom status bar is removed (`statusbar_height = 0`), while grid size and zoom indicators live in Settings → Window/Appearance. All icon-only toolbar, tab, pane, overlay, and block-action buttons expose explanatory hover tooltips. |
- Live window/split resizing uses the previous observed pane widths scaled synchronously by the viewport width ratio, so the final frame of a drag already paints the final wrap/scale with no trailing repaint. A 90 ms settle debounce coalesces the final size; while `PromptReady` hides the PTY grid behind the block stream, the PTY resize is deferred until the next command submission (no wake-up, no SIGWINCH prompt redraw, no end-of-resize blink). Resize-only snapshots that do not change visible cells/blocks do not trigger extra repaints.


## Initial Window Size (Default 116×24 Grid)

- The initial window opens with a **116 columns × 24 rows** terminal grid by default (`[window] columns = 116, rows = 24` in `config.toml`), converted to logical content pixels using the resolved monospace font metrics, in-app chrome (flat tab strip, font-derived floating composer height, borders), and the window scale factor, then clamped to the active display's visible work area and minimum window size.
- The Settings tab includes a **Window** section with editable `Columns` and `Rows` fields (20–500 columns, 5–200 rows), **Apply size** (resizes the current window using measured metrics/chrome), and **Reset to 116×24**; changes persist to `config.toml` and are used on subsequent launches.
- Sizing uses GPUI logical pixels and `Window::resize` content-size semantics on both Win32 (native frame outside content, PerMonitorV2 DPI) and Wayland/X11 CSD, with `PlatformDisplay::visible_bounds()` excluding taskbar/dock areas.
