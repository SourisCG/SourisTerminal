use souris_ui::terminal::layout::GridDimensions;
use souris_ui::terminal::metrics::{CellMetrics, MAX_ZOOM, MIN_ZOOM};

#[test]
fn high_dpi_scale_factors_and_zoom_snap_cells_cleanly() {
    for scale in [1.0_f32, 1.25, 1.5, 2.0, 2.5] {
        let m = CellMetrics::compute(14.0, 0.6, 1.25, scale, 1.0);
        // Snapped cell width * scale should be very close to an integer device pixel.
        let dev_w = m.cell_width * scale;
        let dev_h = m.cell_height * scale;
        assert!((dev_w - dev_w.round()).abs() < 0.01);
        assert!((dev_h - dev_h.round()).abs() < 0.01);
    }

    let zoomed_out = CellMetrics::compute(14.0, 0.6, 1.25, 1.0, 0.1);
    assert_eq!(zoomed_out.zoom, MIN_ZOOM);
    assert_eq!(zoomed_out.zoom_percent(), 50);

    let zoomed_in = CellMetrics::compute(14.0, 0.6, 1.25, 1.0, 9.0);
    assert_eq!(zoomed_in.zoom, MAX_ZOOM);
    assert_eq!(zoomed_in.zoom_percent(), 300);
    assert!(zoomed_in.cell_height > zoomed_out.cell_height);
}

#[test]
fn grid_pixel_dimensions_match_metrics_and_clamp_to_minimum_1x1() {
    let metrics = CellMetrics::compute(14.0, 0.6, 1.25, 1.0, 1.0);
    let tiny = GridDimensions::from_viewport(0.0, 0.0, 8.0, 6.0, metrics);
    assert_eq!(tiny, GridDimensions { cols: 1, rows: 1 });

    let normal = GridDimensions::from_viewport(900.0, 500.0, 8.0, 6.0, metrics);
    let (w_px, h_px) = normal.pixel_size(metrics);
    assert!(w_px > 0 && h_px > 0);
}
