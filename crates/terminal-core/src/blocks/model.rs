//! Command block data structures.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::engine::snapshot::{CellSnapshot, CursorSnapshot};
use crate::policy::sanitize::sanitize_cmdline;

use super::git::git_branch_for_cwd;

/// Monotonically increasing block identifier within a terminal session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub u64);

/// Execution status of a [`CommandBlock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockStatus {
    Running,
    Succeeded,
    Failed(i32),
    CompletedUnknown,
}

/// A single Warp-style command execution block.
#[derive(Debug, Clone)]
pub struct CommandBlock {
    pub id: BlockId,
    pub command: String,
    pub cwd: Option<String>,
    pub git_branch: Option<String>,
    pub prompt_rows: Vec<Vec<CellSnapshot>>,
    pub output_rows: Vec<Vec<CellSnapshot>>,
    /// Cursor state relative to the block output while a block is running.
    pub live_cursor: Option<CursorSnapshot>,
    pub output_version: u64,
    pub output_truncated_lines: usize,
    pub output_start_row: usize,
    pub output_end_row: Option<usize>,
    pub started_at: Instant,
    /// Unix epoch milliseconds when the command started (for session logs/timestamps).
    pub started_at_ms: i64,
    pub duration: Option<Duration>,
    pub exit_code: Option<i32>,
    pub status: BlockStatus,
    pub collapsed: bool,
    /// User-marked block kept highlighted for quick visual reference.
    pub bookmarked: bool,
}

impl CommandBlock {
    /// Creates a new running command block.
    pub fn start(
        id: BlockId,
        command: &str,
        cwd: Option<String>,
        prompt_rows: Vec<Vec<CellSnapshot>>,
        output_start_row: usize,
    ) -> Self {
        Self {
            id,
            command: sanitize_cmdline(command),
            git_branch: cwd.as_deref().and_then(git_branch_for_cwd),
            cwd,
            prompt_rows,
            output_rows: Vec::new(),
            live_cursor: None,
            output_version: 0,
            output_truncated_lines: 0,
            output_start_row,
            output_end_row: None,
            started_at: Instant::now(),
            started_at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64)
                .unwrap_or(0),
            duration: None,
            exit_code: None,
            status: BlockStatus::Running,
            collapsed: false,
            bookmarked: false,
        }
    }

    /// Attaches captured styled output rows to this command block.
    pub fn set_output(&mut self, rows: Vec<Vec<CellSnapshot>>, truncated_lines: usize) {
        self.output_rows = rows;
        self.output_truncated_lines = truncated_lines;
        self.live_cursor = None;
        self.output_version = self.output_version.wrapping_add(1);
    }

    /// Updates captured output rows live while this block is still running.
    pub fn update_output(&mut self, rows: Vec<Vec<CellSnapshot>>, truncated_lines: usize) {
        if self.status == BlockStatus::Running {
            self.set_output(rows, truncated_lines);
        }
    }

    /// Updates live output rows and the relative cursor for an active running block.
    pub fn update_output_live(
        &mut self,
        rows: Vec<Vec<CellSnapshot>>,
        truncated_lines: usize,
        cursor: Option<CursorSnapshot>,
    ) {
        if self.status == BlockStatus::Running {
            self.output_rows = rows;
            self.output_truncated_lines = truncated_lines;
            self.live_cursor = cursor;
            self.output_version = self.output_version.wrapping_add(1);
        }
    }

    /// Extracts plain text from the captured output rows for clipboard copy.
    pub fn output_plain_text(&self) -> String {
        let mut lines = Vec::with_capacity(self.output_rows.len());
        for row in &self.output_rows {
            let mut s = String::with_capacity(row.len());
            for cell in row {
                if cell.wide_spacer {
                    continue;
                }
                s.push(cell.ch);
                for &zw in &cell.zerowidth {
                    s.push(zw);
                }
            }
            lines.push(s.trim_end().to_owned());
        }
        lines.join("\n")
    }

    /// Returns the full command and output as plain text for copying a block.
    pub fn combined_plain_text(&self) -> String {
        let output = self.output_plain_text();
        if output.is_empty() {
            self.command.clone()
        } else {
            format!("{}\n{}", self.command, output)
        }
    }

    /// Completes the block with an optional exit status and output end row.
    pub fn finish(&mut self, exit_code: Option<i32>, output_end_row: usize) {
        self.exit_code = exit_code;
        self.output_end_row = Some(output_end_row);
        self.duration = Some(self.started_at.elapsed());
        self.status = match exit_code {
            Some(0) => BlockStatus::Succeeded,
            Some(code) => BlockStatus::Failed(code),
            None => BlockStatus::CompletedUnknown,
        };
    }
}

/// Ordered collection of command blocks for one terminal pane.
#[derive(Debug, Default)]
pub struct CommandBlockList {
    next_id: u64,
    blocks: Vec<CommandBlock>,
    max_blocks: usize,
}

impl CommandBlockList {
    /// Creates a new block list bounded to `max_blocks` retained blocks.
    pub fn new(max_blocks: usize) -> Self {
        Self {
            next_id: 1,
            blocks: Vec::new(),
            max_blocks: max_blocks.max(1),
        }
    }

    /// Starts a new command block and returns its [`BlockId`].
    pub fn start_block(
        &mut self,
        command: &str,
        cwd: Option<String>,
        prompt_rows: Vec<Vec<CellSnapshot>>,
        output_start_row: usize,
    ) -> BlockId {
        let id = BlockId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        let block = CommandBlock::start(id, command, cwd, prompt_rows, output_start_row);
        self.blocks.push(block);
        if self.blocks.len() > self.max_blocks {
            let overflow = self.blocks.len() - self.max_blocks;
            self.blocks.drain(0..overflow);
        }
        id
    }

    /// Updates output rows of the most recent running block while streaming.
    pub fn update_active_output(
        &mut self,
        output_rows: Vec<Vec<CellSnapshot>>,
        truncated_lines: usize,
    ) -> bool {
        let Some(last) = self.blocks.last_mut() else {
            return false;
        };
        if last.status == BlockStatus::Running {
            last.update_output(output_rows, truncated_lines);
            true
        } else {
            false
        }
    }

    /// Updates live output rows and cursor of the most recent running block.
    pub fn update_active_output_live(
        &mut self,
        output_rows: Vec<Vec<CellSnapshot>>,
        truncated_lines: usize,
        cursor: Option<CursorSnapshot>,
    ) -> bool {
        let Some(last) = self.blocks.last_mut() else {
            return false;
        };
        if last.status == BlockStatus::Running {
            last.update_output_live(output_rows, truncated_lines, cursor);
            true
        } else {
            false
        }
    }

    /// Finishes the most recent running block, if any.
    pub fn finish_active(
        &mut self,
        exit_code: Option<i32>,
        output_end_row: usize,
    ) -> Option<BlockId> {
        self.finish_active_with_output(exit_code, output_end_row, Vec::new(), 0)
    }

    /// Finishes the most recent running block and attaches captured ANSI output rows.
    pub fn finish_active_with_output(
        &mut self,
        exit_code: Option<i32>,
        output_end_row: usize,
        output_rows: Vec<Vec<CellSnapshot>>,
        truncated_lines: usize,
    ) -> Option<BlockId> {
        let last = self.blocks.last_mut()?;
        if last.status == BlockStatus::Running {
            last.set_output(output_rows, truncated_lines);
            last.finish(exit_code, output_end_row);
            Some(last.id)
        } else {
            None
        }
    }

    /// Toggles the collapsed state of the block with `id`.
    pub fn toggle_collapsed(&mut self, id: BlockId) -> bool {
        if let Some(block) = self.blocks.iter_mut().find(|b| b.id == id) {
            block.collapsed = !block.collapsed;
            return true;
        }
        false
    }

    /// Toggles the bookmark flag of the block with `id`.
    pub fn toggle_bookmark(&mut self, id: BlockId) -> bool {
        if let Some(block) = self.blocks.iter_mut().find(|b| b.id == id) {
            block.bookmarked = !block.bookmarked;
            return true;
        }
        false
    }

    /// Looks up a stored block by id.
    pub fn get(&self, id: BlockId) -> Option<&CommandBlock> {
        self.blocks.iter().find(|b| b.id == id)
    }

    /// Clears all stored blocks (e.g. after `clear`).
    pub fn clear(&mut self) {
        self.blocks.clear();
    }

    /// Returns all stored blocks in chronological order.
    pub fn blocks(&self) -> &[CommandBlock] {
        &self.blocks
    }

    /// Returns the most recent block, if any.
    pub fn latest(&self) -> Option<&CommandBlock> {
        self.blocks.last()
    }
}
