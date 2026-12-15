# Responsive Design

> [Versión en español](../es/responsive-design.md)

SourisTerminal derives terminal grid dimensions from live font metrics, display `scale_factor` (Wayland/X11 on Linux, PerMonitorV2 on Windows), and zoom level, clamping grids cleanly down to minimum bounds.

- Pure-function layout algorithms in `crates/ui/src/layout/responsive.rs` and `crates/ui/src/terminal/{layout,metrics}.rs` power adaptive tab bars (full/compact/overflow), minimum-sized split panes, completion popup flip/clamp/scroll placement, and block header truncation.
- Live window/split resize reflows immediately on screen while coalescing PTY `TIOCSWINSZ`/ConPTY resize events.

*Detailed breakpoints, metrics math, and headless layout tests are expanded in Phase 4.*
