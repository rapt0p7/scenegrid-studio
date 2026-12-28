//! Core stateful application service (`StudioCore`) split by domain.

mod banks_snapshots;
mod event_ops;
mod helpers;
mod history;
mod mixer_ops;
mod music_ops;
mod project_ops;
mod rename_ops;
mod rtpc_ops;
mod sound_ops;
mod views;

use std::collections::VecDeque;
use std::path::PathBuf;

use crate::scenegrid::model::StudioProject;

/// Default bounded undo history depth retained per open project session.
pub const DEFAULT_MAX_HISTORY_DEPTH: usize = 100;

#[derive(Debug, Clone)]
pub(super) struct HistoryEntry {
    project: StudioProject,
    revision: u64,
    label: String,
}

/// Stateful application core shared across UI and MCP adapters.
#[derive(Debug)]
pub struct StudioCore {
    refresh_count: u64,
    active_project: Option<StudioProject>,
    project_file_path: Option<PathBuf>,
    project_dir: Option<PathBuf>,
    undo_stack: VecDeque<HistoryEntry>,
    redo_stack: VecDeque<HistoryEntry>,
    max_history_depth: usize,
    current_revision: u64,
    next_revision_id: u64,
    saved_revision: Option<u64>,
}

impl Default for StudioCore {
    fn default() -> Self {
        Self::with_max_history_depth(DEFAULT_MAX_HISTORY_DEPTH)
    }
}
