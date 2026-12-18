use souris_ui::terminal::metrics::CellMetrics;
use souris_ui::window_config::{
    DEFAULT_WINDOW_COLUMNS, DEFAULT_WINDOW_ROWS, MAX_WINDOW_COLUMNS, MAX_WINDOW_ROWS,
    MIN_WINDOW_COLUMNS, MIN_WINDOW_ROWS, WindowChrome, WindowConfig, clamp_window_content_size,
    window_content_size_for_grid,
};

#[test]
fn window_config_defaults_to_116x24_and_clamps() {
    let default = WindowConfig::default();
    assert_eq!(default.columns, DEFAULT_WINDOW_COLUMNS);
    assert_eq!(default.rows, DEFAULT_WINDOW_ROWS);
    assert_eq!((default.columns, default.rows), (116, 24));

    assert_eq!(
        WindowConfig {
            columns: 1,
            rows: 1
        }
        .sanitized(),
        WindowConfig {
            columns: MIN_WINDOW_COLUMNS,
            rows: MIN_WINDOW_ROWS
        }
    );
    assert_eq!(
        WindowConfig {
            columns: 9999,
            rows: 9999
        }
        .sanitized(),
        WindowConfig {
            columns: MAX_WINDOW_COLUMNS,
            rows: MAX_WINDOW_ROWS
        }
    );
    assert_eq!(
        WindowConfig::from_inputs("100", "30"),
        Some(WindowConfig {
            columns: 100,
            rows: 30
        })
    );
    assert_eq!(WindowConfig::from_inputs("10", "30"), None);
    assert_eq!(WindowConfig::from_inputs("100", "300"), None);
    assert_eq!(WindowConfig::from_inputs("abc", "24"), None);
}

#[test]
fn window_chrome_dock_height_tracks_font_size() {
    let small = WindowChrome::for_font_size(10.0);
    let regular = WindowChrome::for_font_size(14.0);
    let large = WindowChrome::for_font_size(20.0);
    assert!(small.dock_height < regular.dock_height);
    assert!(regular.dock_height < large.dock_height);
    assert!(regular.dock_height >= 78.0);
    assert_eq!(regular.statusbar_height, 0.0);
    assert_eq!(regular.titlebar_height, 36.0);
    assert_eq!(regular.pane_border, 0.0);
}

#[test]
fn window_content_size_accounts_for_grid_and_chrome() {
    let metrics = CellMetrics::compute(14.0, 0.6, 1.25, 1.0, 1.0);
    let chrome = WindowChrome::default();
    let (w, h) = window_content_size_for_grid(80, 24, metrics, chrome);
    let expected_w =
        80.0 * metrics.cell_width + 2.0 * chrome.grid_padding_x + chrome.horizontal_chrome;
    let expected_h = 24.0 * metrics.cell_height
        + 2.0 * chrome.grid_padding_y
        + chrome.titlebar_height
        + chrome.statusbar_height
        + chrome.dock_height
        + chrome.pane_border
        + chrome.root_border;
    assert!((w - expected_w).abs() < 0.001);
    assert!((h - expected_h).abs() < 0.001);

    let (w2, h2) = window_content_size_for_grid(160, 48, metrics, chrome);
    assert!(w2 > w && h2 > h);
}

#[test]
fn window_content_size_clamps_to_display_and_minimums() {
    assert_eq!(
        clamp_window_content_size(1200.0, 900.0, Some(1000.0), Some(800.0), 360.0, 240.0),
        (976.0, 752.0)
    );
    assert_eq!(
        clamp_window_content_size(100.0, 100.0, Some(1000.0), Some(800.0), 360.0, 240.0),
        (360.0, 240.0)
    );
    assert_eq!(
        clamp_window_content_size(500.0, 400.0, None, None, 360.0, 240.0),
        (500.0, 400.0)
    );
}

#[test]
fn window_config_serializes_with_serde_defaults() {
    let cfg = WindowConfig::default();
    let json = serde_json::to_string(&cfg).unwrap();
    let parsed: WindowConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, cfg);
    let partial: WindowConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(partial, cfg);
}

#[test]
fn default_window_size_yields_exact_grid_across_dpi_scales_and_windows_border() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        let metrics = CellMetrics::compute(14.0, 0.6, 1.25, scale, 1.0);
        let chrome = WindowChrome::for_font_size(14.0);
        let config = WindowConfig::default();
        let (width, height) =
            window_content_size_for_grid(config.columns, config.rows, metrics, chrome);
        for root_border in [chrome.root_border, 0.0] {
            let inner_w = width - chrome.horizontal_chrome + (chrome.root_border - root_border);
            let inner_h = height
                - chrome.titlebar_height
                - chrome.statusbar_height
                - chrome.dock_height
                - chrome.pane_border
                - root_border;
            let cols =
                ((inner_w - 2.0 * chrome.grid_padding_x) / metrics.cell_width).floor() as usize;
            let rows =
                ((inner_h - 2.0 * chrome.grid_padding_y) / metrics.cell_height).floor() as usize;
            assert_eq!(
                (cols, rows),
                (116, 24),
                "scale={scale}, root_border={root_border}"
            );
        }
    }
}
