//! Command block data structures.

use std::time::{Duration, Instant};

use crate::engine::snapshot::CellSnapshot;
use crate::policy::sanitize::sanitize_cmdline;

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
    pub prompt_rows: Vec<Vec<CellSnapshot>>,
    pub output_start_row: usize,
    pub output_end_row: Option<usize>,
    pub started_at: Instant,
    pub duration: Option<Duration>,
    pub exit_code: Option<i32>,
    pub status: BlockStatus,
    pub collapsed: bool,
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
            cwd,
            prompt_rows,
            output_start_row,
            output_end_row: None,
            started_at: Instant::now(),
            duration: None,
            exit_code: None,
            status: BlockStatus::Running,
            collapsed: false,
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

    /// Finishes the most recent running block, if any.
    pub fn finish_active(
        &mut self,
        exit_code: Option<i32>,
        output_end_row: usize,
    ) -> Option<BlockId> {
        let last = self.blocks.last_mut()?;
        if last.status == BlockStatus::Running {
            last.finish(exit_code, output_end_row);
            Some(last.id)
        } else {
            None
        }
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
