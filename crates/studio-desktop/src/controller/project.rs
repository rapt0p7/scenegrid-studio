//! Project lifecycle, persistence, metadata, assets, batch WAV import, export, and MCP config.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use studio_core::operations::{
    ExportConfigUpdate, LeafSoundUpsertInput, PackagingModeOption, ProjectMetadataUpdate,
    SequencerConfig, WavAssetUpsertInput,
};

#[cfg(test)]
use crate::dialogs::DesktopDialogs;
use crate::dialogs::{
    self, FolderDialogResult, MultiFileDialogResult, OpenFileDialogResult, SaveFileDialogResult,
};

use super::DesktopController;
use super::forms::{
    AssetFormState, BankFormState, BatchWavImportState, OpenProjectDialogAction,
    PendingProjectAction, SEQUENCER_PPQN_UNSET_INDEX, SaveProjectDialogAction,
};
use super::helpers::{
    decode_reference_picker_selection, derive_wav_batch_stem, format_mcp_config_snippet,
    format_opt_display, format_opt_f64, invalid_export_diagnostic, invalid_metadata_diagnostic,
    optional_trimmed, parse_optional_f64, parse_optional_u32, parse_optional_u64,
    resolve_mcp_command_from_exe, sanitize_path_input, sequencer_ppqn_from_index,
};
use super::views::ReferencePickerOptions;

impl DesktopController {
    pub(crate) fn project_file_path(&self) -> Option<&Path> {
        self.core.project_file_path()
    }

    pub(crate) fn project_dir(&self) -> Option<&Path> {
        self.core.project_dir()
    }

    pub(crate) fn preferred_wav_input_for(&self, chosen_path: &str) -> String {
        let cleaned = sanitize_path_input(chosen_path);
        if let Some(proj_dir) = self.core.project_dir()
            && let Ok(rel) = Path::new(&cleaned).strip_prefix(proj_dir)
        {
            return rel.to_string_lossy().replace('\\', "/");
        }
        cleaned
    }

    pub(crate) fn unsaved_prompt_message(&self) -> String {
        match &self.pending_unsaved_action {
            None => String::new(),
            Some(PendingProjectAction::NewProject) => {
                "You have unsaved changes. Save before creating a new project?".to_string()
            }
            Some(PendingProjectAction::OpenProject(path)) => {
                format!("You have unsaved changes. Save before opening '{path}'?")
            }
            Some(PendingProjectAction::ReloadProject) => {
                "You have unsaved changes. Save before reloading from disk (or Discard to reload disk changes)?".to_string()
            }
            Some(PendingProjectAction::CloseWindow) => {
                "You have unsaved changes. Save before closing SceneGrid Studio?".to_string()
            }
        }
    }

    pub(crate) fn request_new_project(&mut self) {
        if self.has_unsaved_changes {
            self.pending_unsaved_action = Some(PendingProjectAction::NewProject);
            self.set_status_info("Unsaved changes pending: choose Save, Discard, or Cancel.");
        } else {
            self.new_project();
        }
    }

    pub(crate) fn request_open_project(&mut self, target_path: Option<String>) -> bool {
        let candidate = match target_path {
            Some(raw) => sanitize_path_input(&raw),
            None => sanitize_path_input(&self.project_path_input),
        };
        if candidate.is_empty() {
            self.project_path_input.clear();
            self.set_error_banner("Enter a .studio.json file path before clicking Open.");
            return false;
        }
        if self.has_unsaved_changes {
            self.pending_unsaved_action = Some(PendingProjectAction::OpenProject(candidate));
            self.set_status_info("Unsaved changes pending: choose Save, Discard, or Cancel.");
            return false;
        }
        self.open_project_path(&candidate);
        !self.status_is_error
    }

    pub(crate) fn request_close_window(&mut self) -> bool {
        if !self.has_unsaved_changes || self.allow_close_once {
            self.allow_close_once = false;
            true
        } else {
            self.pending_unsaved_action = Some(PendingProjectAction::CloseWindow);
            self.set_status_info(
                "Unsaved changes pending: choose Save, Discard, or Cancel before closing.",
            );
            false
        }
    }

    pub(crate) fn request_reload_project(&mut self) -> bool {
        if self.pending_unsaved_action.is_some() {
            return false;
        }
        let Some(active_path) = self.project_file_path().map(Path::to_path_buf) else {
            self.set_error_banner("Cannot reload from disk: no project file is currently open.");
            return false;
        };
        if self.has_unsaved_changes {
            self.pending_unsaved_action = Some(PendingProjectAction::ReloadProject);
            self.set_status_info(
                "Unsaved changes pending: choose Save, Discard, or Cancel before reloading.",
            );
            return false;
        }
        self.reload_active_project_from_disk(&active_path);
        !self.status_is_error
    }

    pub(crate) fn confirm_unsaved_discard(&mut self) -> bool {
        let Some(action) = self.pending_unsaved_action.take() else {
            return false;
        };
        self.has_unsaved_changes = false;
        self.execute_pending_action(action)
    }

    pub(crate) fn confirm_unsaved_save(&mut self) -> bool {
        let Some(action) = self.pending_unsaved_action.clone() else {
            return false;
        };
        self.save_project();
        if self.status_is_error || self.has_unsaved_changes {
            self.pending_unsaved_action = Some(action);
            return false;
        }
        self.pending_unsaved_action = None;
        self.execute_pending_action(action)
    }

    pub(crate) fn confirm_unsaved_cancel(&mut self) {
        self.pending_unsaved_action = None;
        self.set_status_info("Cancelled action; unsaved edits preserved.");
    }

    pub(crate) fn prepare_browse_open_project(&self) -> String {
        let cleaned = sanitize_path_input(&self.project_path_input);
        if cleaned.is_empty() {
            self.project_file_path()
                .map_or_default(|p| p.to_string_lossy().into_owned())
        } else {
            cleaned
        }
    }

    pub(crate) fn prepare_open_project(&self) -> OpenProjectDialogAction {
        let cleaned = sanitize_path_input(&self.project_path_input);
        let same_as_current = self.project_file_path().is_some_and(|cur| {
            !cleaned.is_empty() && dialogs::paths_refer_to_same_file(cur, Path::new(&cleaned))
        });
        if cleaned.is_empty() || Path::new(&cleaned).is_dir() || same_as_current {
            let initial_path = if cleaned.is_empty() {
                self.project_file_path()
                    .map_or_default(|p| p.to_string_lossy().into_owned())
            } else {
                cleaned
            };
            OpenProjectDialogAction::PromptDialog { initial_path }
        } else {
            OpenProjectDialogAction::OpenDirectly(cleaned)
        }
    }

    pub(crate) fn apply_open_project_dialog_result(&mut self, result: OpenFileDialogResult) {
        match result {
            OpenFileDialogResult::Selected(chosen) => {
                if sanitize_path_input(&chosen).is_empty() {
                    self.set_error_banner("Open project dialog returned an empty file path.");
                } else {
                    let _ = self.request_open_project(Some(chosen));
                }
            }
            OpenFileDialogResult::Cancelled => {
                self.set_status_info("Open project cancelled.");
            }
            OpenFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn browse_open_project(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_path = self.prepare_browse_open_project();
        let result = dialogs.pick_open_studio_project(&initial_path);
        self.apply_open_project_dialog_result(result);
    }

    #[cfg(test)]
    pub(crate) fn open_project_with_dialogs(&mut self, dialogs: &dyn DesktopDialogs) {
        match self.prepare_open_project() {
            OpenProjectDialogAction::PromptDialog { initial_path } => {
                let result = dialogs.pick_open_studio_project(&initial_path);
                self.apply_open_project_dialog_result(result);
            }
            OpenProjectDialogAction::OpenDirectly(cleaned) => {
                let _ = self.request_open_project(Some(cleaned));
            }
        }
    }

    pub(crate) fn open_wav_initial_dir(&self) -> Option<std::path::PathBuf> {
        dialogs::resolve_source_wav_initial_dir(&self.source_wav_dir_input, self.project_dir())
    }

    fn apply_selected_wav_result(
        &mut self,
        result: OpenFileDialogResult,
        assign: impl FnOnce(&mut Self, String),
    ) {
        match result {
            OpenFileDialogResult::Selected(chosen) => {
                let preferred = self.preferred_wav_input_for(&chosen);
                if preferred.is_empty() {
                    self.set_error_banner("Selected WAV file path is empty.");
                    return;
                }
                assign(self, preferred.clone());
                self.set_status_info(format!("Selected WAV '{preferred}'."));
            }
            OpenFileDialogResult::Cancelled => {
                self.set_status_info("WAV file selection cancelled.");
            }
            OpenFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
            }
        }
    }

    pub(crate) fn apply_selected_wav_for_sound(&mut self, result: OpenFileDialogResult) {
        self.apply_selected_wav_result(result, |c, preferred| {
            c.sound_form.source_path = preferred;
        });
    }

    pub(crate) fn apply_selected_wav_for_asset(&mut self, result: OpenFileDialogResult) {
        self.apply_selected_wav_result(result, |c, preferred| {
            c.asset_form.source_path = preferred;
        });
    }

    #[cfg(test)]
    pub(crate) fn browse_wav_for_sound(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_dir = self.open_wav_initial_dir();
        let result = dialogs.pick_open_wav_file(initial_dir.as_deref());
        self.apply_selected_wav_for_sound(result);
    }

    #[cfg(test)]
    pub(crate) fn browse_wav_for_asset(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_dir = self.open_wav_initial_dir();
        let result = dialogs.pick_open_wav_file(initial_dir.as_deref());
        self.apply_selected_wav_for_asset(result);
    }

    pub(crate) fn prepare_save_project(&self) -> SaveProjectDialogAction {
        let cleaned = sanitize_path_input(&self.project_path_input);
        if self.project_file_path().is_none()
            && (cleaned.is_empty() || Path::new(&cleaned).is_dir())
        {
            SaveProjectDialogAction::PromptDialog {
                initial_path: cleaned,
                default_project_name: self.project_name_input.clone(),
            }
        } else {
            SaveProjectDialogAction::SaveDirectly(cleaned)
        }
    }

    pub(crate) fn apply_save_project_dialog_result(&mut self, result: SaveFileDialogResult) {
        match result {
            SaveFileDialogResult::Selected(chosen) => {
                let _ = self.save_project_as_to_path(&chosen);
            }
            SaveFileDialogResult::Cancelled => {
                self.set_status_info("Save cancelled.");
            }
            SaveFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn save_project_with_dialogs(&mut self, dialogs: &dyn DesktopDialogs) {
        match self.prepare_save_project() {
            SaveProjectDialogAction::PromptDialog {
                initial_path,
                default_project_name,
            } => {
                let result = dialogs.pick_save_studio_project(&initial_path, &default_project_name);
                self.apply_save_project_dialog_result(result);
            }
            SaveProjectDialogAction::SaveDirectly(cleaned) => {
                self.save_project_directly(&cleaned);
            }
        }
    }

    pub(crate) fn save_project_directly(&mut self, cleaned_path_input: &str) {
        if self.project_file_path().is_none() {
            let _ = self.save_project_as_to_path(cleaned_path_input);
        } else {
            self.save_project();
        }
    }

    pub(crate) fn prepare_save_project_as(&self) -> SaveProjectDialogAction {
        let cleaned = sanitize_path_input(&self.project_path_input);
        let same_as_current = self.project_file_path().is_some_and(|cur| {
            !cleaned.is_empty() && dialogs::paths_refer_to_same_file(cur, Path::new(&cleaned))
        });
        if cleaned.is_empty() || Path::new(&cleaned).is_dir() || same_as_current {
            let initial_path = if cleaned.is_empty() {
                self.project_file_path()
                    .map_or_default(|p| p.to_string_lossy().into_owned())
            } else {
                cleaned
            };
            SaveProjectDialogAction::PromptDialog {
                initial_path,
                default_project_name: self.project_name_input.clone(),
            }
        } else {
            SaveProjectDialogAction::SaveDirectly(cleaned)
        }
    }

    pub(crate) fn apply_save_project_as_dialog_result(&mut self, result: SaveFileDialogResult) {
        match result {
            SaveFileDialogResult::Selected(chosen) => {
                let _ = self.save_project_as_to_path(&chosen);
            }
            SaveFileDialogResult::Cancelled => {
                self.set_status_info("Save As cancelled.");
            }
            SaveFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn save_project_as_with_dialogs(&mut self, dialogs: &dyn DesktopDialogs) {
        match self.prepare_save_project_as() {
            SaveProjectDialogAction::PromptDialog {
                initial_path,
                default_project_name,
            } => {
                let result = dialogs.pick_save_studio_project(&initial_path, &default_project_name);
                self.apply_save_project_as_dialog_result(result);
            }
            SaveProjectDialogAction::SaveDirectly(cleaned) => {
                let _ = self.save_project_as_to_path(&cleaned);
            }
        }
    }

    pub(crate) fn apply_confirm_unsaved_save_dialog_result(
        &mut self,
        result: SaveFileDialogResult,
    ) -> bool {
        if self.pending_unsaved_action.is_none() {
            return false;
        }
        match result {
            SaveFileDialogResult::Selected(chosen) => {
                let Some(action) = self.pending_unsaved_action.clone() else {
                    return false;
                };
                if !self.save_project_as_to_path(&chosen)
                    || self.status_is_error
                    || self.has_unsaved_changes
                {
                    self.pending_unsaved_action = Some(action);
                    return false;
                }
                self.pending_unsaved_action = None;
                self.execute_pending_action(action)
            }
            SaveFileDialogResult::Cancelled => {
                self.set_status_info("Save cancelled; unsaved edits preserved.");
                false
            }
            SaveFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
                false
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn confirm_unsaved_save_with_dialogs(
        &mut self,
        dialogs: &dyn DesktopDialogs,
    ) -> bool {
        match self.prepare_save_project() {
            SaveProjectDialogAction::PromptDialog {
                initial_path,
                default_project_name,
            } => {
                let result = dialogs.pick_save_studio_project(&initial_path, &default_project_name);
                self.apply_confirm_unsaved_save_dialog_result(result)
            }
            SaveProjectDialogAction::SaveDirectly(cleaned) => {
                self.confirm_unsaved_save_directly(&cleaned)
            }
        }
    }

    pub(crate) fn confirm_unsaved_save_directly(&mut self, cleaned_path_input: &str) -> bool {
        let Some(action) = self.pending_unsaved_action.clone() else {
            return false;
        };
        if self.project_file_path().is_none() {
            if !self.save_project_as_to_path(cleaned_path_input)
                || self.status_is_error
                || self.has_unsaved_changes
            {
                self.pending_unsaved_action = Some(action);
                return false;
            }
            self.pending_unsaved_action = None;
            self.execute_pending_action(action)
        } else {
            self.confirm_unsaved_save()
        }
    }

    fn execute_pending_action(&mut self, action: PendingProjectAction) -> bool {
        match action {
            PendingProjectAction::NewProject => {
                self.new_project();
                false
            }
            PendingProjectAction::OpenProject(path) => {
                self.open_project_path(&path);
                false
            }
            PendingProjectAction::ReloadProject => {
                if let Some(active_path) = self.project_file_path().map(Path::to_path_buf) {
                    self.reload_active_project_from_disk(&active_path);
                } else {
                    self.set_error_banner(
                        "Cannot reload from disk: no project file is currently open.",
                    );
                }
                false
            }
            PendingProjectAction::CloseWindow => {
                self.allow_close_once = true;
                true
            }
        }
    }

    pub(crate) fn new_project(&mut self) {
        self.stop_audition();
        self.clear_diagnostic_spotlight();
        self.core.create_project("Untitled Project");
        self.mixer_preview_snapshot_id.clear();
        self.project_path_input.clear();
        self.export_output_dir_input = "export_out".to_string();
        self.export_preview_title = "No dry-run export planned yet.".to_string();
        self.export_preview_lines.clear();
        self.clear_all_filters();
        self.reset_bus_form();
        self.reset_sound_form();
        self.bank_form = BankFormState {
            id: "core".to_string(),
            sounds: String::new(),
        };
        self.reset_snapshot_form();
        self.reset_event_form();
        self.reset_music_fsm_form();
        self.reset_rtpc_form();
        self.asset_form = AssetFormState::default();
        self.batch_import = BatchWavImportState::default();
        self.clear_rename_inputs();
        self.sync_dirty_from_core();
        self.pending_unsaved_action = None;
        self.refresh_snapshot("Created new Milestone 1 project.", false);
        self.diagnostics_dock_expanded = !self.diagnostics.is_empty();
        self.sync_forms_from_snapshot();
    }

    pub(super) fn open_project_path(&mut self, raw_path: &str) {
        let cleaned = sanitize_path_input(raw_path);
        if cleaned.is_empty() {
            self.set_error_banner("Enter a .studio.json file path before clicking Open.");
            return;
        }
        match self.core.open_project_file(&cleaned) {
            Ok(_) => {
                self.stop_audition();
                self.clear_diagnostic_spotlight();
                self.mixer_preview_snapshot_id.clear();
                self.project_path_input = cleaned.clone();
                self.export_preview_title =
                    "Opened project (run Plan Export to preview).".to_string();
                self.export_preview_lines.clear();
                self.clear_all_filters();
                self.clear_rename_inputs();
                self.sync_dirty_from_core();
                self.pending_unsaved_action = None;
                self.refresh_snapshot(format!("Opened project '{cleaned}'."), false);
                self.diagnostics_dock_expanded = !self.diagnostics.is_empty();
                self.sync_forms_from_snapshot();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    fn reload_active_project_from_disk(&mut self, path: &Path) {
        match self.core.open_project_file(path) {
            Ok(_) => {
                self.stop_audition();
                self.clear_diagnostic_spotlight();
                let path_display = path.to_string_lossy().into_owned();
                let filename = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("project");
                self.mixer_preview_snapshot_id.clear();
                self.project_path_input = path_display;
                self.export_preview_title =
                    "Reloaded project from disk (run Plan Export to preview).".to_string();
                self.export_preview_lines.clear();
                self.clear_all_filters();
                self.clear_rename_inputs();
                self.sync_dirty_from_core();
                self.pending_unsaved_action = None;
                self.refresh_snapshot(format!("Reloaded '{filename}' from disk."), false);
                self.diagnostics_dock_expanded = !self.diagnostics.is_empty();
                self.sync_forms_from_snapshot();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    #[cfg(test)]
    pub(crate) fn open_project(&mut self) {
        let raw_path = sanitize_path_input(&self.project_path_input);
        self.project_path_input = raw_path.clone();
        self.open_project_path(&raw_path);
    }

    fn restore_project_path_input_from_active(&mut self) {
        if let Some(active) = self.core.project_file_path() {
            self.project_path_input = active.to_string_lossy().into_owned();
        }
    }

    pub(crate) fn save_project(&mut self) {
        let sanitized = sanitize_path_input(&self.project_path_input);
        match self.core.save_active_project() {
            Ok(path) => {
                self.project_path_input = path.to_string_lossy().into_owned();
                self.sync_dirty_from_core();
                self.pending_unsaved_action = None;
                self.refresh_snapshot(format!("Saved project to '{}'.", path.display()), false);
            }
            Err(_) if !sanitized.is_empty() => {
                let _ = self.save_project_as_to_path(&sanitized);
            }
            Err(err) => {
                self.restore_project_path_input_from_active();
                self.handle_operation_error(err);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn save_project_as(&mut self) {
        let raw_path = sanitize_path_input(&self.project_path_input);
        let _ = self.save_project_as_to_path(&raw_path);
    }

    pub(crate) fn save_project_as_to_path(&mut self, target_path: &str) -> bool {
        let raw_path = sanitize_path_input(target_path);
        if raw_path.is_empty() {
            self.restore_project_path_input_from_active();
            self.set_error_banner("Enter a destination .studio.json path for Save As.");
            return false;
        }
        match self.core.save_project_file(Path::new(&raw_path)) {
            Ok(()) => {
                self.project_path_input = raw_path.clone();
                self.sync_dirty_from_core();
                self.pending_unsaved_action = None;
                self.refresh_snapshot(format!("Saved project as '{raw_path}'."), false);
                true
            }
            Err(err) => {
                self.restore_project_path_input_from_active();
                self.handle_operation_error(err);
                false
            }
        }
    }

    pub(crate) fn apply_metadata(&mut self) {
        let target_commit = optional_trimmed(&self.target_console_commit_input);
        let cleaned_source_wav_dir = sanitize_path_input(&self.source_wav_dir_input);
        let source_wav_dir = optional_trimmed(&cleaned_source_wav_dir);
        let export_output_dir = optional_trimmed(&self.export_output_dir_input);

        let update = ProjectMetadataUpdate {
            project_name: self.project_name_input.clone(),
            target_console_version: self.target_console_version_input.clone(),
            target_console_commit: target_commit,
            source_wav_dir: source_wav_dir.clone(),
            export_output_dir,
        };
        match self.core.update_project_metadata(update) {
            Ok(()) => {
                self.source_wav_dir_input = source_wav_dir.unwrap_or_default();
                self.sync_dirty_from_core();
                self.refresh_snapshot("Updated Studio project metadata.", false);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn source_wav_folder_initial_dir(&self) -> Option<std::path::PathBuf> {
        dialogs::resolve_source_wav_initial_dir(&self.source_wav_dir_input, self.project_dir())
    }

    pub(crate) fn apply_selected_source_wav_folder(&mut self, result: FolderDialogResult) {
        let chosen = match result {
            FolderDialogResult::Selected(path) => path,
            FolderDialogResult::Cancelled => {
                self.set_status_info("Source WAV folder selection cancelled.");
                return;
            }
            FolderDialogResult::Error(msg) => {
                self.diagnostics = vec![invalid_metadata_diagnostic("source_wav_dir", msg.clone())];
                self.set_error_banner(msg);
                return;
            }
        };

        let cleaned = match dialogs::validate_selected_folder_for(&chosen, "source WAV directory") {
            Ok(path) => path,
            Err(msg) => {
                self.diagnostics = vec![invalid_metadata_diagnostic("source_wav_dir", msg.clone())];
                self.set_error_banner(msg);
                return;
            }
        };

        let configured = self.snapshot.summary.source_wav_dir.clone();
        let effective_path = if dialogs::source_wav_paths_refer_to_same_dir(
            &cleaned,
            &configured,
            self.project_dir(),
        ) {
            configured
        } else {
            cleaned
        };

        let previous_source_input = self.source_wav_dir_input.clone();
        let previous_export_input = self.export_output_dir_input.clone();
        let was_dirty = self.has_unsaved_changes;

        // Preserve stored `export_output_dir` rather than letting the Export tab's default input overwrite None.
        self.export_output_dir_input = self.snapshot.summary.export_output_dir.clone();
        self.source_wav_dir_input = effective_path.clone();
        self.apply_metadata();
        self.export_output_dir_input = previous_export_input;

        if self.status_is_error {
            self.source_wav_dir_input = previous_source_input;
            self.has_unsaved_changes = was_dirty;
        } else if !was_dirty && !self.has_unsaved_changes {
            self.set_status_info(format!(
                "Source WAV directory unchanged ('{effective_path}')."
            ));
        } else {
            self.set_status_info(format!("Selected source WAV directory '{effective_path}'."));
        }
    }

    #[cfg(test)]
    pub(crate) fn browse_source_wav_dir(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_dir = self.source_wav_folder_initial_dir();
        let result = dialogs.pick_source_wav_folder(initial_dir.as_deref());
        self.apply_selected_source_wav_folder(result);
    }

    pub(crate) fn save_asset(&mut self) {
        let cleaned = sanitize_path_input(&self.asset_form.source_path);
        self.asset_form.source_path = cleaned.clone();
        let input = WavAssetUpsertInput {
            stem: self.asset_form.stem.clone(),
            source_path: cleaned,
        };
        match self.core.upsert_wav_asset_from_input(input) {
            Ok(()) => self.finish_mutation("Saved WAV asset reference."),
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn select_asset(&mut self, stem: &str) {
        if let Some(asset) = self.snapshot.assets.iter().find(|a| a.stem == stem) {
            self.asset_form.stem = asset.stem.clone();
            self.asset_form.source_path = asset.source_path.clone();
        }
    }

    pub(crate) fn validate_asset(&mut self, stem: &str) {
        match self.core.validate_wav_asset(stem) {
            Ok(info) => {
                self.refresh_snapshot(
                    format!(
                        "WAV '{stem}' valid: {}ch, {} Hz, {}-bit PCM, {} frames ({:.6} MiB).",
                        info.channels,
                        info.sample_rate,
                        info.bits_per_sample,
                        info.sample_frames,
                        info.pcm_size_mib
                    ),
                    false,
                );
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn remove_asset(&mut self, stem: &str) {
        let trimmed = stem.trim();
        let stop_active = self
            .audition_sound_id
            .as_deref()
            .and_then(|sid| self.snapshot.sounds.iter().find(|s| s.id == sid))
            .and_then(|s| s.asset_stem.as_deref())
            .is_some_and(|s| s == trimmed);
        match self.core.remove_wav_asset(stem) {
            Ok(_) => {
                if stop_active {
                    self.stop_audition();
                }
                self.finish_mutation(format!("Removed WAV asset '{stem}'."));
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn batch_import_bus_id_picker(&self) -> ReferencePickerOptions {
        super::helpers::build_reference_picker_options(
            &self.available_bus_ids(),
            &self.batch_import.bus_id,
            false,
        )
    }

    pub(crate) fn pick_batch_import_bus_id(&mut self, selection: &str) {
        let bus_ids = self.available_bus_ids();
        self.batch_import.bus_id = decode_reference_picker_selection(selection, &bus_ids);
    }

    pub(crate) fn batch_import_bank_id_picker(&self) -> ReferencePickerOptions {
        super::helpers::build_reference_picker_options(
            &self.available_bank_ids(),
            &self.batch_import.bank_id,
            true,
        )
    }

    pub(crate) fn pick_batch_import_bank_id(&mut self, selection: &str) {
        let bank_ids = self.available_bank_ids();
        self.batch_import.bank_id = decode_reference_picker_selection(selection, &bank_ids);
    }

    pub(crate) fn complete_batch_wav_import(&mut self, result: MultiFileDialogResult) {
        let paths = match result {
            MultiFileDialogResult::Selected(paths) => paths,
            MultiFileDialogResult::Cancelled => {
                self.set_status_info("Batch WAV import cancelled.");
                return;
            }
            MultiFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        if paths.is_empty() {
            self.set_error_banner("No WAV files were selected.");
            return;
        }

        let auto_create_sounds = self.batch_import.auto_create_sounds;
        let target_bus = self.batch_import.bus_id.trim().to_string();
        let target_bank = optional_trimmed(&self.batch_import.bank_id);

        if auto_create_sounds {
            if target_bus.is_empty() || !self.snapshot.buses.iter().any(|b| b.id == target_bus) {
                self.set_error_banner(
                    "Select a valid target Bus ID before importing with Auto-create Leaf Sounds.",
                );
                return;
            }
            if let Some(ref bank_id) = target_bank
                && !self.snapshot.banks.iter().any(|b| b.id == *bank_id)
            {
                self.set_error_banner(format!(
                    "Target Bank ID '{bank_id}' does not exist; choose '(none)' or an existing bank."
                ));
                return;
            }
        }

        let mut seen_stems = BTreeSet::new();
        let mut imported_assets = 0usize;
        let mut created_sounds = 0usize;
        let mut last_imported_stem: Option<String> = None;
        let mut failures = Vec::new();

        for raw_path in paths {
            let stem = match derive_wav_batch_stem(&raw_path) {
                Ok(stem) => stem,
                Err(msg) => {
                    failures.push(msg);
                    continue;
                }
            };
            if !seen_stems.insert(stem.clone()) {
                failures.push(format!(
                    "Skipped '{raw_path}': duplicate derived stem '{stem}' in selection."
                ));
                continue;
            }

            let source_path = self.preferred_wav_input_for(&raw_path);
            let asset_input = WavAssetUpsertInput {
                stem: stem.clone(),
                source_path,
            };
            if let Err(err) = self.core.upsert_wav_asset_from_input(asset_input) {
                failures.push(format!("Asset '{stem}': {err}"));
                continue;
            }
            imported_assets += 1;
            last_imported_stem = Some(stem.clone());

            if auto_create_sounds {
                let sound_input = LeafSoundUpsertInput {
                    id: stem.clone(),
                    bus_id: target_bus.clone(),
                    asset_stem: Some(stem.clone()),
                    source_path: None,
                    bank_id: target_bank.clone(),
                    manifest_priority_high: false,
                    is_loop: false,
                    pitch_var: None,
                    volume_var: None,
                    random_offset: None,
                    voice_priority: None,
                    voice_virtualization: None,
                    chunk_is_looping: false,
                    ducking: None,
                    tail: None,
                    spatial: None,
                    has_panner: None,
                };
                match self.core.upsert_leaf_sound_from_input(sound_input) {
                    Ok(()) => created_sounds += 1,
                    Err(err) => failures.push(format!("Sound '{stem}': {err}")),
                }
            }
        }

        if imported_assets > 0 {
            self.sync_dirty_from_core();
            let mut summary = if auto_create_sounds {
                format!(
                    "Imported {imported_assets} WAV asset(s) ({created_sounds} leaf sound(s) created)."
                )
            } else {
                format!("Imported {imported_assets} WAV asset(s).")
            };
            let has_failures = !failures.is_empty();
            if has_failures {
                let _ = write!(
                    summary,
                    " {} skipped/failed: {}",
                    failures.len(),
                    failures[0]
                );
            }
            self.refresh_snapshot(summary, has_failures);
            if let Some(stem) = last_imported_stem {
                self.select_asset(&stem);
            }
        } else {
            self.set_error_banner(format!(
                "Batch WAV import failed ({} error(s)): {}",
                failures.len(),
                failures
                    .first()
                    .map_or("no valid WAV files", String::as_str)
            ));
        }
    }

    #[cfg(test)]
    pub(crate) fn batch_import_wavs_with_dialogs(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_dir = self.open_wav_initial_dir();
        let result = dialogs.pick_open_wav_files(initial_dir.as_deref());
        self.complete_batch_wav_import(result);
    }

    pub(crate) fn apply_export_settings(&mut self) {
        let mode = PackagingModeOption::from_index(self.packaging_mode_index);
        let export_output_dir = optional_trimmed(&self.export_output_dir_input);
        let mut parse_errors = Vec::new();

        let ram_quota_mb = match parse_optional_f64(&self.ram_quota_mb_input, "RAM quota (MiB)") {
            Ok(v) => v,
            Err(msg) => {
                parse_errors.push(invalid_export_diagnostic(
                    "export_settings.ram_quota_mb",
                    msg,
                ));
                None
            }
        };
        let global_voice_limit =
            match parse_optional_u32(&self.global_voice_limit_input, "Global voice limit") {
                Ok(v) => v,
                Err(msg) => {
                    parse_errors.push(invalid_export_diagnostic(
                        "export_settings.global_voice_limit",
                        msg,
                    ));
                    None
                }
            };
        let seed = match parse_optional_u64(&self.seed_input, "PRNG seed") {
            Ok(v) => v,
            Err(msg) => {
                parse_errors.push(invalid_export_diagnostic("export_settings.seed", msg));
                None
            }
        };

        if let Some(first) = parse_errors.first() {
            let banner = if parse_errors.len() == 1 {
                first.message.clone()
            } else {
                format!(
                    "Invalid export settings ({} errors); see Diagnostics.",
                    parse_errors.len()
                )
            };
            self.diagnostics = parse_errors;
            self.set_error_banner(banner);
            return;
        }

        let update = ExportConfigUpdate {
            packaging_mode: mode,
            asset_base_url: self.asset_base_url_input.clone(),
            emit_bank_id: self.emit_bank_id,
            emit_cli_handoff: self.emit_cli_handoff,
            emit_registry_augmentation: self.emit_registry_augmentation,
            export_output_dir,
            ram_quota_mb,
            global_voice_limit,
            seed,
        };
        match self.core.update_export_config(update) {
            Ok(()) => {
                self.ram_quota_mb_input = format_opt_f64(ram_quota_mb);
                self.global_voice_limit_input = format_opt_display(global_voice_limit);
                self.seed_input = format_opt_display(seed);
                self.sync_dirty_from_core();
                self.refresh_snapshot("Updated export packaging settings.", false);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn apply_sequencer_config(&mut self) {
        let target = match sequencer_ppqn_from_index(self.sequencer_ppqn_index) {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        match target {
            None => {
                if self.snapshot.sequencer.is_none() {
                    self.set_status_info("Sequencer PPQN is already unset (default 960).");
                    return;
                }
                match self.core.clear_sequencer_config() {
                    Ok(()) => {
                        self.finish_mutation("Cleared sequencer PPQN (using Console default 960).");
                    }
                    Err(err) => self.handle_operation_error(err),
                }
            }
            Some(ppqn) => {
                if self.snapshot.sequencer.map(|s| s.ppqn) == Some(ppqn) {
                    self.set_status_info(format!("Sequencer PPQN is already {}.", ppqn.as_u16()));
                    return;
                }
                match self.core.set_sequencer_config(SequencerConfig::new(ppqn)) {
                    Ok(()) => {
                        self.finish_mutation(format!("Set sequencer PPQN to {}.", ppqn.as_u16()));
                    }
                    Err(err) => self.handle_operation_error(err),
                }
            }
        }
    }

    pub(crate) fn clear_sequencer_config(&mut self) {
        self.sequencer_ppqn_index = SEQUENCER_PPQN_UNSET_INDEX;
        self.apply_sequencer_config();
    }

    pub(crate) fn export_output_folder_initial_dir(&self) -> Option<std::path::PathBuf> {
        dialogs::resolve_folder_initial_dir(&self.export_output_dir_input, self.project_dir())
    }

    pub(crate) fn apply_selected_export_output_folder(&mut self, result: FolderDialogResult) {
        let chosen = match result {
            FolderDialogResult::Selected(path) => path,
            FolderDialogResult::Cancelled => {
                self.set_status_info("Export folder selection cancelled.");
                return;
            }
            FolderDialogResult::Error(msg) => {
                self.diagnostics =
                    vec![invalid_export_diagnostic("export_output_dir", msg.clone())];
                self.set_error_banner(msg);
                return;
            }
        };

        let cleaned = match dialogs::validate_selected_folder(&chosen) {
            Ok(path) => path,
            Err(msg) => {
                self.diagnostics =
                    vec![invalid_export_diagnostic("export_output_dir", msg.clone())];
                self.set_error_banner(msg);
                return;
            }
        };

        let configured = self.snapshot.summary.export_output_dir.clone();
        let effective_path = if dialogs::paths_refer_to_same_dir(&cleaned, &configured) {
            configured
        } else {
            cleaned
        };

        let previous_input = self.export_output_dir_input.clone();
        let was_dirty = self.has_unsaved_changes;
        self.export_output_dir_input = effective_path.clone();
        self.apply_export_settings();

        if self.status_is_error {
            self.export_output_dir_input = previous_input;
            self.has_unsaved_changes = was_dirty;
        } else if !was_dirty && !self.has_unsaved_changes {
            self.set_status_info(format!(
                "Export destination unchanged ('{effective_path}')."
            ));
        } else {
            self.set_status_info(format!("Selected export destination '{effective_path}'."));
        }
    }

    #[cfg(test)]
    pub(crate) fn browse_export_output_dir(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_dir = self.export_output_folder_initial_dir();
        let result = dialogs.pick_export_output_folder(initial_dir.as_deref());
        self.apply_selected_export_output_folder(result);
    }

    pub(crate) fn run_preflight(&mut self) {
        match self.core.preflight_diagnostics_view() {
            Ok(diags) => {
                let err_count = diags.iter().filter(|d| d.severity == "error").count();
                let warn_count = diags.iter().filter(|d| d.severity == "warning").count();
                self.diagnostics = diags;
                if !self.diagnostics.is_empty() {
                    self.diagnostics_dock_expanded = true;
                }
                if let Ok(snap) = self.core.project_snapshot_view() {
                    self.snapshot = snap;
                }
                if err_count == 0 {
                    self.status_banner =
                        format!("Preflight passed with 0 errors and {warn_count} warning(s).");
                    self.status_is_error = false;
                } else {
                    self.status_banner = format!(
                        "Preflight found {err_count} error(s) and {warn_count} warning(s)."
                    );
                    self.status_is_error = true;
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn plan_export(&mut self) {
        self.export_output_dir_input = sanitize_path_input(&self.export_output_dir_input);
        self.apply_export_settings();
        if self.status_is_error {
            return;
        }
        let dest = self.export_output_dir_input.clone();
        if dest.is_empty() {
            self.set_error_banner("Specify an export destination directory before planning.");
            return;
        }
        match self.core.plan_wav_package_preview(&dest) {
            Ok(preview) => {
                self.export_preview_title = format!(
                    "Dry-Run Export Plan ({}) -> {} (no files written)",
                    preview.packaging_mode.label(),
                    preview.output_dir
                );
                let mut lines = Vec::new();
                if let Some(note) = self.runtime_scalar_omission_note() {
                    lines.push(note);
                }
                lines.extend(preview.notes.iter().cloned());
                for file in &preview.planned_files {
                    lines.push(format!("[FILE] {file}"));
                }
                for asset in &preview.assets {
                    lines.push(format!(
                        "[WAV] {} -> {} | {} | manifest={}",
                        asset.sound_id,
                        asset.export_asset_path,
                        asset.pcm_mib_display,
                        asset.manifest_entry
                    ));
                }
                self.export_preview_lines = lines;
                self.refresh_snapshot(
                    format!(
                        "Dry-run plan ready ({} file(s), {} WAV asset(s)); 0 files written.",
                        preview.planned_files.len(),
                        preview.assets.len()
                    ),
                    false,
                );
                if !preview.warnings.is_empty() {
                    self.diagnostics = preview.warnings;
                }
            }
            Err(err) => {
                self.export_preview_title =
                    "Dry-run plan blocked by validation diagnostics.".to_string();
                self.export_preview_lines.clear();
                self.handle_operation_error(err);
            }
        }
    }

    pub(crate) fn export_package(&mut self) {
        self.export_output_dir_input = sanitize_path_input(&self.export_output_dir_input);
        self.apply_export_settings();
        if self.status_is_error {
            return;
        }
        let dest = self.export_output_dir_input.clone();
        if dest.is_empty() {
            self.set_error_banner("Specify an export destination directory before exporting.");
            return;
        }

        // Run preflight automatically and fail cleanly on project diagnostics.
        if let Ok(diags) = self.core.preflight_diagnostics_view()
            && diags.iter().any(|d| d.severity == "error")
        {
            self.diagnostics = diags;
            self.set_error_banner("Export aborted: resolve preflight diagnostics first.");
            self.export_preview_title = "Export aborted due to preflight errors.".to_string();
            self.export_preview_lines.clear();
            return;
        }

        match self.core.export_wav_package_view(&dest) {
            Ok(outcome) => {
                self.export_preview_title = format!(
                    "Exported {} Package -> {}",
                    outcome.packaging_mode.label(),
                    outcome.output_dir
                );
                let mut lines = Vec::new();
                if let Some(note) = self.runtime_scalar_omission_note() {
                    lines.push(note);
                }
                lines.extend(outcome.notes.iter().cloned());
                for file in &outcome.written_files {
                    lines.push(format!("[WRITTEN] {file}"));
                }
                for wav in &outcome.copied_wavs {
                    lines.push(format!("[WAV COPIED] {wav}"));
                }
                self.export_preview_lines = lines;
                self.refresh_snapshot(
                    format!(
                        "Export succeeded to '{}': {} file(s), {} WAV(s).",
                        outcome.output_dir,
                        outcome.written_files.len(),
                        outcome.copied_wavs.len()
                    ),
                    false,
                );
                if !outcome.warnings.is_empty() {
                    self.diagnostics = outcome.warnings;
                }
            }
            Err(err) => {
                self.export_preview_title = "Package export failed.".to_string();
                self.export_preview_lines.clear();
                self.handle_operation_error(err);
            }
        }
    }

    fn runtime_scalar_omission_note(&self) -> Option<String> {
        let summary = &self.snapshot.summary;
        if summary.packaging_mode == PackagingModeOption::CombinedJson {
            return None;
        }

        let mut configured = Vec::new();
        if let Some(quota) = summary.ram_quota_mb {
            configured.push(format!("ram_quota_mb={quota}"));
        }
        if let Some(limit) = summary.global_voice_limit {
            configured.push(format!("global_voice_limit={limit}"));
        }
        if let Some(seed) = summary.seed {
            configured.push(format!("seed={seed}"));
        }
        if configured.is_empty() {
            return None;
        }

        Some(format!(
            "[NOTE] {} omits runtime scalar(s) ({}); pass ramQuotaMb/globalVoiceLimit/seed directly to new AudioEngine(config) in host code. (ram_quota_mb still applies to Studio preflight checks.)",
            summary.packaging_mode.label(),
            configured.join(", "),
        ))
    }

    pub(crate) fn mcp_config_state(&self) -> (String, bool) {
        let current_exe = std::env::current_exe().ok();
        let (command, resolved) = resolve_mcp_command_from_exe(current_exe.as_deref());
        (
            format_mcp_config_snippet(&command, self.project_dir()),
            resolved,
        )
    }

    #[cfg(test)]
    pub(crate) fn mcp_config_snippet(&self) -> String {
        self.mcp_config_state().0
    }

    #[cfg(test)]
    pub(crate) fn mcp_binary_resolved(&self) -> bool {
        self.mcp_config_state().1
    }

    pub(crate) fn notify_mcp_snippet_copied(&mut self) {
        self.set_status_info("Copied MCP client config JSON to clipboard.");
    }
}
