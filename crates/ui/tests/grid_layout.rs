use souris_terminal_core::engine::{RioAdapter, TerminalEngine};
use souris_ui::terminal::layout::GridDimensions;
use souris_ui::terminal::metrics::CellMetrics;
use souris_ui::terminal::selection::GridSelection;

#[test]
fn computes_grid_dimensions_and_pointer_mapping_with_min_clamp() {
    let metrics = CellMetrics::compute(14.0, 0.6, 1.25, 2.0, 1.0);
    assert!(metrics.cell_width > 0.0);
    assert!(metrics.cell_height > 0.0);

    let tiny = GridDimensions::from_viewport(1.0, 1.0, 8.0, 6.0, metrics);
    assert_eq!(tiny, GridDimensions { cols: 1, rows: 1 });

    let dims = GridDimensions::from_viewport(820.0, 440.0, 8.0, 6.0, metrics);
    assert!(dims.cols >= 80);
    assert!(dims.rows >= 20);

    let (col, row) = dims.pixel_to_cell(
        8.0 + metrics.cell_width * 3.5,
        6.0 + metrics.cell_height * 2.2,
        8.0,
        6.0,
        metrics,
    );
    assert_eq!((col, row), (3, 2));
}

#[test]
fn grid_selection_extracts_multiline_word_and_line_text() {
    let mut engine = RioAdapter::new(40, 5, 100);
    engine.advance(b"hello souris_terminal world\r\nsecond line here");
    let snap = engine.snapshot();

    let word = GridSelection::select_word(&snap, 8, 0).expect("word selected");
    assert_eq!(word.extract_text(&snap), "souris_terminal");

    let line = GridSelection::select_line(&snap, 1).expect("line selected");
    assert_eq!(line.extract_text(&snap), "second line here");

    let mut multi = GridSelection::start(6, 0);
    multi.extend_to(5, 1);
    assert_eq!(multi.extract_text(&snap), "souris_terminal world\nsecond");
}
