use souris_terminal_core::blocks::reflow_cell_rows;
use souris_terminal_core::engine::{CellSnapshot, CellStyleSnapshot, ColorSpec};

fn cells(text: &str) -> Vec<CellSnapshot> {
    text.chars()
        .map(|ch| CellSnapshot {
            ch,
            ..CellSnapshot::default()
        })
        .collect()
}

#[test]
fn reflows_long_ascii_lines_and_preserves_explicit_blank_lines() {
    let rows = vec![cells("abcdefghij"), cells(""), cells("abc")];
    let reflowed = reflow_cell_rows(&rows, 4);
    let as_text: Vec<String> = reflowed
        .iter()
        .map(|r| r.iter().map(|c| c.ch).collect())
        .collect();
    assert_eq!(as_text, vec!["abcd", "efgh", "ij", "", "abc"]);
}

#[test]
fn trims_default_trailing_spaces_but_preserves_colored_background_cells() {
    let mut row = cells("ab    ");
    let mut styled = CellSnapshot {
        ch: ' ',
        style: CellStyleSnapshot {
            bg: ColorSpec::Indexed(1),
            ..CellStyleSnapshot::default()
        },
        ..CellSnapshot::default()
    };
    row.push(styled.clone());
    styled.ch = ' ';
    row.push(styled);
    let reflowed = reflow_cell_rows(&[row], 80);
    assert_eq!(reflowed.len(), 1);
    assert_eq!(reflowed[0].len(), 8);
    assert_eq!(reflowed[0][7].style.bg, ColorSpec::Indexed(1));
}

#[test]
fn wraps_wide_chars_without_splitting_them_when_possible() {
    let mut row = cells("abc");
    row.push(CellSnapshot {
        ch: '界',
        wide: true,
        ..CellSnapshot::default()
    });
    row.push(CellSnapshot {
        ch: ' ',
        wide_spacer: true,
        ..CellSnapshot::default()
    });
    row.push(CellSnapshot {
        ch: 'x',
        ..CellSnapshot::default()
    });
    let reflowed = reflow_cell_rows(&[row], 4);
    assert_eq!(reflowed.len(), 2);
    assert_eq!(reflowed[0].iter().map(|c| c.ch).collect::<String>(), "abc");
    assert_eq!(reflowed[1].iter().map(|c| c.ch).collect::<String>(), "界x");
}

#[test]
fn keeps_combining_marks_with_their_base_cell() {
    let mut row = cells("e");
    row[0].zerowidth.push('\u{0301}');
    row.extend(cells("xyz"));
    let reflowed = reflow_cell_rows(&[row], 2);
    assert_eq!(reflowed.len(), 2);
    assert_eq!(reflowed[0][0].zerowidth, vec!['\u{0301}']);
    assert_eq!(reflowed[0][1].ch, 'x');
    assert_eq!(reflowed[1][0].ch, 'y');
}

#[test]
fn natural_content_cols_trims_default_blanks_but_keeps_styled_spaces_and_wide() {
    let mut row = cells("ab        ");
    for c in &mut row[2..] {
        c.ch = ' ';
    }
    let styled = CellSnapshot {
        ch: ' ',
        style: CellStyleSnapshot {
            bg: ColorSpec::Indexed(2),
            ..CellStyleSnapshot::default()
        },
        ..CellSnapshot::default()
    };
    row[5] = styled;
    let wide_row = vec![
        CellSnapshot::default(),
        CellSnapshot {
            ch: '界',
            wide: true,
            ..CellSnapshot::default()
        },
        CellSnapshot {
            ch: ' ',
            wide_spacer: true,
            ..CellSnapshot::default()
        },
    ];
    let mut wide_row = wide_row;
    wide_row.push(CellSnapshot::default());
    assert_eq!(
        souris_terminal_core::blocks::natural_content_cols(&[row, wide_row]),
        6
    );
    assert_eq!(
        souris_terminal_core::blocks::natural_content_cols(&[cells("abc      ")]),
        3
    );
    assert_eq!(souris_terminal_core::blocks::natural_content_cols(&[]), 0);
}
