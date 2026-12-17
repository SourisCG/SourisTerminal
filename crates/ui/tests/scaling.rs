use souris_ui::terminal::metrics::{
    CellMetrics, MIN_BLOCK_OUTPUT_SCALE, compute_block_output_scale, scale_cell_metrics,
    stabilize_logical_cols,
};

#[test]
fn block_output_scale_fits_width_without_wrapping() {
    assert_eq!(compute_block_output_scale(8.0, 100, 1000.0), 1.0);
    let scale = compute_block_output_scale(8.0, 125, 750.0);
    assert!((scale - 0.75).abs() < 0.001);
    let tiny = compute_block_output_scale(8.0, 200, 200.0);
    assert_eq!(tiny, MIN_BLOCK_OUTPUT_SCALE);
    assert_eq!(compute_block_output_scale(0.0, 100, 500.0), 1.0);
}

#[test]
fn scaled_metrics_scale_font_and_cells_uniformly() {
    let base = CellMetrics::compute(14.0, 0.6, 1.25, 1.0, 1.0);
    let scaled = scale_cell_metrics(base, 0.5);
    assert!((scaled.font_size - base.font_size * 0.5).abs() < 0.001);
    assert!((scaled.cell_width - base.cell_width * 0.5).abs() < 0.001);
    assert!((scaled.cell_height - base.cell_height * 0.5).abs() < 0.001);
}

#[test]
fn logical_columns_grow_but_never_shrink() {
    assert_eq!(stabilize_logical_cols(None, 125, 0), 125);
    // Narrowing keeps the previous logical width.
    assert_eq!(stabilize_logical_cols(Some(125), 90, 125), 125);
    // Widening grows columns.
    assert_eq!(stabilize_logical_cols(Some(125), 150, 125), 150);
    // Existing wider blocks also pin the logical width.
    assert_eq!(stabilize_logical_cols(Some(100), 90, 130), 130);
}
