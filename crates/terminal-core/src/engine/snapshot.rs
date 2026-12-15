//! Engine-independent immutable snapshot structures for GPU rendering.

/// Color specification emitted by the terminal engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorSpec {
    /// Default foreground color from the active theme.
    DefaultForeground,
    /// Default background color from the active theme.
    DefaultBackground,
    /// Indexed 256-color palette entry (`0..=255`).
    Indexed(u8),
    /// Direct 24-bit RGB color.
    Rgb(u8, u8, u8),
}

/// Underline decoration style for a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum UnderlineStyleKind {
    #[default]
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

/// Visual style attributes for a single terminal cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CellStyleSnapshot {
    pub fg: ColorSpec,
    pub bg: ColorSpec,
    pub underline_color: Option<ColorSpec>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub inverse: bool,
    pub hidden: bool,
    pub strikethrough: bool,
    pub underline: UnderlineStyleKind,
}

impl Default for CellStyleSnapshot {
    fn default() -> Self {
        Self {
            fg: ColorSpec::DefaultForeground,
            bg: ColorSpec::DefaultBackground,
            underline_color: None,
            bold: false,
            dim: false,
            italic: false,
            inverse: false,
            hidden: false,
            strikethrough: false,
            underline: UnderlineStyleKind::None,
        }
    }
}

/// Single rendered cell in a terminal row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellSnapshot {
    /// Base Unicode scalar value (space for empty cells).
    pub ch: char,
    /// Optional trailing zero-width combining scalars.
    pub zerowidth: Vec<char>,
    /// Visual style for this cell.
    pub style: CellStyleSnapshot,
    /// `true` if this is the leading cell of a double-width character.
    pub wide: bool,
    /// `true` if this is the trailing spacer cell of a double-width character.
    pub wide_spacer: bool,
    /// Optional hyperlink URI (OSC 8) attached to this cell.
    pub hyperlink: Option<String>,
}

impl Default for CellSnapshot {
    fn default() -> Self {
        Self {
            ch: ' ',
            zerowidth: Vec::new(),
            style: CellStyleSnapshot::default(),
            wide: false,
            wide_spacer: false,
            hyperlink: None,
        }
    }
}

/// Snapshot of a single visible row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowSnapshot {
    /// Zero-based viewport row index.
    pub row_index: usize,
    /// Cells across the row width.
    pub cells: Vec<CellSnapshot>,
    /// Whether this row changed since the last snapshot.
    pub dirty: bool,
    /// Whether this row is hidden by the Warp-style prompt header overlay (A→C).
    pub hidden_by_prompt_overlay: bool,
}

/// Cursor rendering shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CursorShapeKind {
    #[default]
    Block,
    Beam,
    Underline,
    HollowBlock,
    Hidden,
}

/// Cursor position and appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CursorSnapshot {
    pub col: usize,
    pub row: usize,
    pub shape: CursorShapeKind,
    pub visible: bool,
}

/// Active terminal input/protocol mode flags relevant to input encoding and TUI compat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TerminalModesSnapshot {
    pub alt_screen: bool,
    pub app_cursor: bool,
    pub app_keypad: bool,
    pub bracketed_paste: bool,
    pub focus_in_out: bool,
    pub mouse_report_click: bool,
    pub mouse_drag: bool,
    pub mouse_motion: bool,
    pub mouse_sgr: bool,
    pub mouse_utf8: bool,
    pub synchronized_output: bool,
    pub kitty_keyboard_flags: u8,
    pub modify_other_keys: Option<u8>,
}

/// Complete immutable snapshot of the visible terminal grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridSnapshot {
    pub cols: usize,
    pub rows: usize,
    pub display_offset: usize,
    pub history_size: usize,
    pub cursor: CursorSnapshot,
    pub modes: TerminalModesSnapshot,
    pub lines: Vec<RowSnapshot>,
}

impl GridSnapshot {
    /// Extracts plain trimmed text from a visible row index, returning `None` if out of bounds.
    pub fn row_text(&self, row: usize) -> Option<String> {
        let line = self.lines.get(row)?;
        let mut out = String::with_capacity(line.cells.len());
        for cell in &line.cells {
            if cell.wide_spacer {
                continue;
            }
            out.push(cell.ch);
            for &zw in &cell.zerowidth {
                out.push(zw);
            }
        }
        Some(out.trim_end().to_owned())
    }
}
