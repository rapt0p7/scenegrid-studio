//! Bounded Undo/Redo history stack and atomic mutation helper for `StudioCore`.

use std::collections::VecDeque;
use std::mem;

use crate::operations::{HistoryActionOutcome, HistoryStateView, OperationError};
use crate::scenegrid::model::StudioProject;

use super::{HistoryEntry, StudioCore};

impl StudioCore {
    /// Creates a new `StudioCore` instance with no active project loaded.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new `StudioCore` instance with a custom bounded undo history depth.
    pub fn with_max_history_depth(max_history_depth: usize) -> Self {
        Self {
            refresh_count: 0,
            active_project: None,
            project_file_path: None,
            project_dir: None,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            max_history_depth,
            current_revision: 0,
            next_revision_id: 0,
            saved_revision: None,
        }
    }

    /// Returns the configured maximum number of undo snapshots retained for the active project.
    pub const fn max_history_depth(&self) -> usize {
        self.max_history_depth
    }

    /// Returns a read-only summary of the current undo/redo stacks and saved-state dirty flag.
    pub fn history_state(&self) -> HistoryStateView {
        HistoryStateView {
            can_undo: !self.undo_stack.is_empty(),
            can_redo: !self.redo_stack.is_empty(),
            undo_label: self.undo_stack.back().map(|entry| entry.label.clone()),
            redo_label: self.redo_stack.back().map(|entry| entry.label.clone()),
            undo_depth: self.undo_stack.len(),
            redo_depth: self.redo_stack.len(),
            max_depth: self.max_history_depth,
            current_revision: self.current_revision,
            is_dirty_from_saved: self.active_project.is_some()
                && self.saved_revision != Some(self.current_revision),
        }
    }

    /// Restores the most recent pre-mutation project snapshot from the undo stack.
    ///
    /// Returns [`OperationError::NoActiveProject`] when no project is open, or
    /// [`OperationError::NothingToUndo`] when the undo stack is empty.
    pub fn undo(&mut self) -> Result<HistoryActionOutcome, OperationError> {
        let Some(active) = self.active_project.as_mut() else {
            return Err(OperationError::NoActiveProject);
        };
        let Some(previous) = self.undo_stack.pop_back() else {
            return Err(OperationError::NothingToUndo);
        };
        let action_label = previous.label;
        let current_project = mem::replace(active, previous.project);
        self.redo_stack.push_back(HistoryEntry {
            project: current_project,
            revision: self.current_revision,
            label: action_label.clone(),
        });
        self.current_revision = previous.revision;
        Ok(HistoryActionOutcome {
            action_label,
            history: self.history_state(),
        })
    }

    /// Reapplies the most recently undone project snapshot from the redo stack.
    ///
    /// Returns [`OperationError::NoActiveProject`] when no project is open, or
    /// [`OperationError::NothingToRedo`] when the redo stack is empty.
    pub fn redo(&mut self) -> Result<HistoryActionOutcome, OperationError> {
        let Some(active) = self.active_project.as_mut() else {
            return Err(OperationError::NoActiveProject);
        };
        let Some(next) = self.redo_stack.pop_back() else {
            return Err(OperationError::NothingToRedo);
        };
        let action_label = next.label;
        let current_project = mem::replace(active, next.project);
        self.push_undo_entry_raw(HistoryEntry {
            project: current_project,
            revision: self.current_revision,
            label: action_label.clone(),
        });
        self.current_revision = next.revision;
        Ok(HistoryActionOutcome {
            action_label,
            history: self.history_state(),
        })
    }

    pub(super) fn push_undo_entry_raw(&mut self, entry: HistoryEntry) {
        if self.max_history_depth == 0 {
            return;
        }
        while self.undo_stack.len() >= self.max_history_depth {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(entry);
    }

    pub(super) fn mutate_project<T, F>(
        &mut self,
        label: impl Into<String>,
        mutate: F,
    ) -> Result<T, OperationError>
    where
        F: FnOnce(&mut StudioProject) -> Result<T, OperationError>,
    {
        let Some(active) = self.active_project.as_mut() else {
            return Err(OperationError::NoActiveProject);
        };
        let mut next_project = active.clone();
        let output = mutate(&mut next_project)?;
        if *active == next_project {
            return Ok(output);
        }

        let previous_project = mem::replace(active, next_project);
        let previous_revision = self.current_revision;
        self.push_undo_entry_raw(HistoryEntry {
            project: previous_project,
            revision: previous_revision,
            label: label.into(),
        });
        self.redo_stack.clear();
        self.next_revision_id += 1;
        self.current_revision = self.next_revision_id;
        Ok(output)
    }

    pub(super) fn reset_history_clean(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.current_revision = 0;
        self.next_revision_id = 0;
        self.saved_revision = Some(0);
    }

    pub(super) fn clear_history_no_project(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.current_revision = 0;
        self.next_revision_id = 0;
        self.saved_revision = None;
    }
}
