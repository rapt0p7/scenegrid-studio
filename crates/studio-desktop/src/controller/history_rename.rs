//! Undo/Redo history reconciliation, Safe Rename handlers, and Explorer/tab filtering.

use studio_core::operations::{
    AssetPreviewView, BankView, BusView, EventView, OperationError, RtpcParamView, SnapshotView,
    SoundKind, SoundView,
};

use super::DesktopController;
use super::forms::{
    AssetFormState, BankFormState, BusFormState, MIXER_SUBVIEW_INSPECTOR, RtpcBindingEditorState,
    RtpcEditorContext, TAB_ASSETS, TAB_BANKS, TAB_BUSES, TAB_EVENTS, TAB_EXPORT, TAB_MUSIC_FSM,
    TAB_RTPC, TAB_SNAPSHOTS, TAB_SOUNDS,
};
use super::helpers::{
    format_opt_display, format_opt_f64, format_rename_banner, index_from_sequencer_config,
    matches_asset_filter, matches_bank_filter, matches_bus_filter, matches_event_filter,
    matches_rtpc_filter, matches_snapshot_filter, matches_sound_filter, parse_rename_history_label,
    parse_smart_loop_region_rename_history_label, rtpc_target_from_index,
};

impl DesktopController {
    pub(crate) fn undo(&mut self) {
        if self.pending_unsaved_action.is_some() {
            self.set_status_info("Resolve the pending unsaved-changes prompt before using Undo.");
            return;
        }
        match self.core.undo() {
            Ok(outcome) => {
                self.has_unsaved_changes = outcome.history.is_dirty_from_saved;
                self.refresh_snapshot(format!("Undid: {}", outcome.action_label), false);
                self.follow_rename_history(&outcome.action_label, true);
                self.reconcile_forms_after_history_change();
                self.reconcile_audition_after_snapshot_change();
            }
            Err(OperationError::NothingToUndo) => {
                self.sync_dirty_from_core();
                self.set_status_info("Nothing to undo.");
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn redo(&mut self) {
        if self.pending_unsaved_action.is_some() {
            self.set_status_info("Resolve the pending unsaved-changes prompt before using Redo.");
            return;
        }
        match self.core.redo() {
            Ok(outcome) => {
                self.has_unsaved_changes = outcome.history.is_dirty_from_saved;
                self.refresh_snapshot(format!("Redid: {}", outcome.action_label), false);
                self.follow_rename_history(&outcome.action_label, false);
                self.reconcile_forms_after_history_change();
                self.reconcile_audition_after_snapshot_change();
            }
            Err(OperationError::NothingToRedo) => {
                self.sync_dirty_from_core();
                self.set_status_info("Nothing to redo.");
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn set_bus_filter(&mut self, query: impl Into<String>) {
        self.bus_filter = query.into();
    }

    pub(crate) fn clear_bus_filter(&mut self) {
        self.bus_filter.clear();
    }

    pub(crate) fn set_sound_filter(&mut self, query: impl Into<String>) {
        self.sound_filter = query.into();
    }

    pub(crate) fn clear_sound_filter(&mut self) {
        self.sound_filter.clear();
    }

    pub(crate) fn set_bank_filter(&mut self, query: impl Into<String>) {
        self.bank_filter = query.into();
    }

    pub(crate) fn clear_bank_filter(&mut self) {
        self.bank_filter.clear();
    }

    pub(crate) fn set_snapshot_filter(&mut self, query: impl Into<String>) {
        self.snapshot_filter = query.into();
    }

    pub(crate) fn clear_snapshot_filter(&mut self) {
        self.snapshot_filter.clear();
    }

    pub(crate) fn set_event_filter(&mut self, query: impl Into<String>) {
        self.event_filter = query.into();
    }

    pub(crate) fn clear_event_filter(&mut self) {
        self.event_filter.clear();
    }

    pub(crate) fn set_rtpc_filter(&mut self, query: impl Into<String>) {
        self.rtpc_filter = query.into();
    }

    pub(crate) fn clear_rtpc_filter(&mut self) {
        self.rtpc_filter.clear();
    }

    pub(crate) fn set_asset_filter(&mut self, query: impl Into<String>) {
        self.asset_filter = query.into();
    }

    pub(crate) fn clear_asset_filter(&mut self) {
        self.asset_filter.clear();
    }

    pub(crate) fn clear_all_filters(&mut self) {
        self.bus_filter.clear();
        self.sound_filter.clear();
        self.bank_filter.clear();
        self.snapshot_filter.clear();
        self.event_filter.clear();
        self.rtpc_filter.clear();
        self.asset_filter.clear();
        self.explorer_filter.clear();
    }

    pub(crate) fn set_explorer_filter(&mut self, query: impl Into<String>) {
        self.explorer_filter = query.into();
    }

    pub(crate) fn clear_explorer_filter(&mut self) {
        self.explorer_filter.clear();
    }

    pub(crate) fn toggle_explorer_section(&mut self, tab: i32) {
        match tab {
            TAB_BUSES => self.explorer_buses_expanded.toggle(),
            TAB_SOUNDS => self.explorer_sounds_expanded.toggle(),
            TAB_BANKS => self.explorer_banks_expanded.toggle(),
            TAB_SNAPSHOTS => self.explorer_snapshots_expanded.toggle(),
            TAB_EVENTS => self.explorer_events_expanded.toggle(),
            TAB_RTPC => self.explorer_rtpc_expanded.toggle(),
            TAB_MUSIC_FSM => self.explorer_music_fsm_expanded.toggle(),
            TAB_ASSETS => self.explorer_assets_expanded.toggle(),
            _ => {}
        }
    }

    #[cfg(test)]
    pub(crate) fn set_explorer_section_expanded(&mut self, tab: i32, expanded: bool) {
        match tab {
            TAB_BUSES => self.explorer_buses_expanded = expanded,
            TAB_SOUNDS => self.explorer_sounds_expanded = expanded,
            TAB_BANKS => self.explorer_banks_expanded = expanded,
            TAB_SNAPSHOTS => self.explorer_snapshots_expanded = expanded,
            TAB_EVENTS => self.explorer_events_expanded = expanded,
            TAB_RTPC => self.explorer_rtpc_expanded = expanded,
            TAB_MUSIC_FSM => self.explorer_music_fsm_expanded = expanded,
            TAB_ASSETS => self.explorer_assets_expanded = expanded,
            _ => {}
        }
    }

    pub(crate) fn reset_asset_form(&mut self) {
        self.asset_form = AssetFormState::default();
    }

    pub(crate) fn start_new_bus(&mut self) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_BUSES;
        self.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
        self.explorer_buses_expanded = true;
        self.bus_rename_input.clear();
        self.bus_form = BusFormState {
            id: String::new(),
            gain: "1.0".to_string(),
            send_gain: "0.5".to_string(),
            ..BusFormState::default()
        };
        self.bus_rtpc_draft = RtpcBindingEditorState::default();
        self.set_status_info("Ready to author a new bus.");
    }

    pub(crate) fn start_new_sound(&mut self) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_SOUNDS;
        self.explorer_sounds_expanded = true;
        self.reset_sound_form();
        self.set_status_info("Ready to author a new sound.");
    }

    pub(crate) fn start_new_bank(&mut self) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_BANKS;
        self.explorer_banks_expanded = true;
        self.reset_bank_form();
        self.set_status_info("Ready to author a new bank.");
    }

    pub(crate) fn start_new_snapshot(&mut self) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_SNAPSHOTS;
        self.explorer_snapshots_expanded = true;
        self.reset_snapshot_form();
        self.set_status_info("Ready to author a new snapshot.");
    }

    pub(crate) fn start_new_event(&mut self) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_EVENTS;
        self.explorer_events_expanded = true;
        self.reset_event_form();
        self.set_status_info("Ready to author a new event.");
    }

    pub(crate) fn start_new_rtpc_param(&mut self) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_RTPC;
        self.explorer_rtpc_expanded = true;
        self.reset_rtpc_form();
        self.set_status_info("Ready to declare a new global RTPC parameter.");
    }

    pub(crate) fn start_new_asset(&mut self) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_ASSETS;
        self.explorer_assets_expanded = true;
        self.reset_asset_form();
        self.set_status_info("Ready to register a new WAV asset reference.");
    }

    pub(crate) fn start_new_entity(&mut self, tab: i32) {
        match tab {
            TAB_BUSES => self.start_new_bus(),
            TAB_SOUNDS => self.start_new_sound(),
            TAB_BANKS => self.start_new_bank(),
            TAB_SNAPSHOTS => self.start_new_snapshot(),
            TAB_EVENTS => self.start_new_event(),
            TAB_RTPC => self.start_new_rtpc_param(),
            TAB_MUSIC_FSM => {
                if !self.music_fsm_enabled() {
                    self.active_tab = TAB_MUSIC_FSM;
                    self.explorer_music_fsm_expanded = true;
                    self.enable_music_fsm();
                } else {
                    self.start_new_music_state();
                }
            }
            TAB_ASSETS => self.start_new_asset(),
            TAB_EXPORT => self.active_tab = TAB_EXPORT,
            _ => {}
        }
    }

    pub(crate) fn explorer_select_bus(&mut self, id: &str) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_BUSES;
        self.explorer_buses_expanded = true;
        if let Some(bus) = self.snapshot.buses.iter().find(|b| b.id == id) {
            let needle = self.bus_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_bus_filter(bus, &needle) {
                self.bus_filter.clear();
            }
            self.select_bus(id);
            self.set_status_info(format!("Selected bus '{id}'."));
        }
    }

    pub(crate) fn explorer_select_sound(&mut self, id: &str) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_SOUNDS;
        self.explorer_sounds_expanded = true;
        if let Some(sound) = self.snapshot.sounds.iter().find(|s| s.id == id) {
            let needle = self.sound_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_sound_filter(sound, &needle) {
                self.sound_filter.clear();
            }
            self.select_sound(id);
            self.set_status_info(format!("Selected sound '{id}'."));
        }
    }

    pub(crate) fn explorer_select_bank(&mut self, id: &str) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_BANKS;
        self.explorer_banks_expanded = true;
        if let Some(bank) = self.snapshot.banks.iter().find(|b| b.id == id) {
            let needle = self.bank_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_bank_filter(bank, &needle) {
                self.bank_filter.clear();
            }
            self.select_bank(id);
            self.set_status_info(format!("Selected bank '{id}'."));
        }
    }

    pub(crate) fn explorer_select_snapshot(&mut self, id: &str) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_SNAPSHOTS;
        self.explorer_snapshots_expanded = true;
        if let Some(snap) = self.snapshot.snapshots.iter().find(|s| s.id == id) {
            let needle = self.snapshot_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_snapshot_filter(snap, &needle) {
                self.snapshot_filter.clear();
            }
            self.select_snapshot(id);
            self.set_status_info(format!("Selected snapshot '{id}'."));
        }
    }

    pub(crate) fn explorer_select_event(&mut self, id: &str) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_EVENTS;
        self.explorer_events_expanded = true;
        if let Some(evt) = self.snapshot.events.iter().find(|e| e.id == id) {
            let needle = self.event_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_event_filter(evt, &needle) {
                self.event_filter.clear();
            }
            self.select_event(id);
            self.set_status_info(format!("Selected event '{id}'."));
        }
    }

    pub(crate) fn explorer_select_rtpc_param(&mut self, id: &str) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_RTPC;
        self.explorer_rtpc_expanded = true;
        if let Some(param) = self.snapshot.rtpc_params.iter().find(|p| p.id == id) {
            let needle = self.rtpc_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_rtpc_filter(param, &needle) {
                self.rtpc_filter.clear();
            }
            self.select_rtpc_param(id);
            self.set_status_info(format!("Selected RTPC parameter '{id}'."));
        }
    }

    pub(crate) fn explorer_select_asset(&mut self, stem: &str) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_ASSETS;
        self.explorer_assets_expanded = true;
        if let Some(asset) = self.snapshot.assets.iter().find(|a| a.stem == stem) {
            let needle = self.asset_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_asset_filter(asset, &needle) {
                self.asset_filter.clear();
            }
            self.select_asset(stem);
            self.set_status_info(format!("Selected WAV asset '{stem}'."));
        }
    }

    pub(crate) fn selected_explorer_entity_id(&self) -> Option<String> {
        match self.active_tab {
            TAB_BUSES => {
                let id = self.bus_form.id.trim();
                self.snapshot
                    .buses
                    .iter()
                    .find(|b| b.id == id)
                    .map(|b| b.id.clone())
            }
            TAB_SOUNDS => {
                let id = self.sound_form.id.trim();
                self.snapshot
                    .sounds
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.id.clone())
            }
            TAB_BANKS => {
                let id = self.bank_form.id.trim();
                self.snapshot
                    .banks
                    .iter()
                    .find(|b| b.id == id)
                    .map(|b| b.id.clone())
            }
            TAB_SNAPSHOTS => self.active_snapshot_id().map(ToString::to_string),
            TAB_EVENTS => self.active_event_id().map(ToString::to_string),
            TAB_RTPC => self.active_rtpc_id().map(ToString::to_string),
            TAB_MUSIC_FSM => self.active_music_state_id().map(ToString::to_string),
            TAB_ASSETS => {
                let stem = self.asset_form.stem.trim();
                self.snapshot
                    .assets
                    .iter()
                    .find(|a| a.stem == stem)
                    .map(|a| a.stem.clone())
            }
            _ => None,
        }
    }

    pub(crate) fn explorer_buses(&self) -> Vec<&BusView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.buses.iter().collect();
        }
        self.snapshot
            .buses
            .iter()
            .filter(|bus| matches_bus_filter(bus, &needle))
            .collect()
    }

    pub(crate) fn explorer_sounds(&self) -> Vec<&SoundView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.sounds.iter().collect();
        }
        self.snapshot
            .sounds
            .iter()
            .filter(|sound| matches_sound_filter(sound, &needle))
            .collect()
    }

    pub(crate) fn explorer_banks(&self) -> Vec<&BankView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.banks.iter().collect();
        }
        self.snapshot
            .banks
            .iter()
            .filter(|bank| matches_bank_filter(bank, &needle))
            .collect()
    }

    pub(crate) fn explorer_snapshots(&self) -> Vec<&SnapshotView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.snapshots.iter().collect();
        }
        self.snapshot
            .snapshots
            .iter()
            .filter(|snap| matches_snapshot_filter(snap, &needle))
            .collect()
    }

    pub(crate) fn explorer_events(&self) -> Vec<&EventView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.events.iter().collect();
        }
        self.snapshot
            .events
            .iter()
            .filter(|evt| matches_event_filter(evt, &needle))
            .collect()
    }

    pub(crate) fn explorer_rtpc_params(&self) -> Vec<&RtpcParamView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.rtpc_params.iter().collect();
        }
        self.snapshot
            .rtpc_params
            .iter()
            .filter(|param| matches_rtpc_filter(param, &needle))
            .collect()
    }

    pub(crate) fn explorer_assets(&self) -> Vec<&AssetPreviewView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.assets.iter().collect();
        }
        self.snapshot
            .assets
            .iter()
            .filter(|asset| matches_asset_filter(asset, &needle))
            .collect()
    }

    pub(crate) fn filtered_buses(&self) -> Vec<&BusView> {
        let needle = self.bus_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.buses.iter().collect();
        }
        self.snapshot
            .buses
            .iter()
            .filter(|bus| matches_bus_filter(bus, &needle))
            .collect()
    }

    pub(crate) fn filtered_sounds(&self) -> Vec<&SoundView> {
        let needle = self.sound_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.sounds.iter().collect();
        }
        self.snapshot
            .sounds
            .iter()
            .filter(|sound| matches_sound_filter(sound, &needle))
            .collect()
    }

    pub(crate) fn filtered_banks(&self) -> Vec<&BankView> {
        let needle = self.bank_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.banks.iter().collect();
        }
        self.snapshot
            .banks
            .iter()
            .filter(|bank| matches_bank_filter(bank, &needle))
            .collect()
    }

    pub(crate) fn filtered_snapshots(&self) -> Vec<&SnapshotView> {
        let needle = self.snapshot_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.snapshots.iter().collect();
        }
        self.snapshot
            .snapshots
            .iter()
            .filter(|snap| matches_snapshot_filter(snap, &needle))
            .collect()
    }

    pub(crate) fn filtered_events(&self) -> Vec<&EventView> {
        let needle = self.event_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.events.iter().collect();
        }
        self.snapshot
            .events
            .iter()
            .filter(|evt| matches_event_filter(evt, &needle))
            .collect()
    }

    pub(crate) fn filtered_rtpc_params(&self) -> Vec<&RtpcParamView> {
        let needle = self.rtpc_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.rtpc_params.iter().collect();
        }
        self.snapshot
            .rtpc_params
            .iter()
            .filter(|param| matches_rtpc_filter(param, &needle))
            .collect()
    }

    pub(crate) fn filtered_assets(&self) -> Vec<&AssetPreviewView> {
        let needle = self.asset_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.assets.iter().collect();
        }
        self.snapshot
            .assets
            .iter()
            .filter(|asset| matches_asset_filter(asset, &needle))
            .collect()
    }

    pub(super) fn sync_forms_from_snapshot(&mut self) {
        let s = &self.snapshot.summary;
        if !s.project_file_path.is_empty() {
            self.project_path_input = s.project_file_path.clone();
        }
        self.project_name_input = s.project_name.clone();
        self.target_console_version_input = s.target_console_version.clone();
        self.target_console_commit_input = s.target_console_commit.clone();
        self.source_wav_dir_input = s.source_wav_dir.clone();
        if !s.export_output_dir.is_empty() {
            self.export_output_dir_input = s.export_output_dir.clone();
        }
        self.packaging_mode_index = s.packaging_mode.to_index();
        self.asset_base_url_input = s.asset_base_url.clone();
        self.emit_cli_handoff = s.emit_cli_handoff;
        self.emit_bank_id = s.emit_bank_id;
        self.emit_registry_augmentation = s.emit_registry_augmentation;
        self.ram_quota_mb_input = format_opt_f64(s.ram_quota_mb);
        self.global_voice_limit_input = format_opt_display(s.global_voice_limit);
        self.seed_input = format_opt_display(s.seed);
        self.sequencer_ppqn_index = index_from_sequencer_config(self.snapshot.sequencer);

        if let Some(first_bus) = self.snapshot.buses.first().map(|b| b.id.clone()) {
            self.select_bus(&first_bus);
        } else {
            self.reset_bus_form();
        }
        if let Some(first_sound) = self.snapshot.sounds.first().map(|s| s.id.clone()) {
            self.select_sound(&first_sound);
        } else {
            self.reset_sound_form();
        }
        if let Some(first_bank) = self.snapshot.banks.first().map(|b| b.id.clone()) {
            self.select_bank(&first_bank);
        }
        if let Some(first_snap) = self.snapshot.snapshots.first().map(|s| s.id.clone()) {
            self.select_snapshot(&first_snap);
        } else {
            self.reset_snapshot_form();
        }
        if let Some(first_evt) = self.snapshot.events.first().map(|e| e.id.clone()) {
            self.select_event(&first_evt);
        } else {
            self.reset_event_form();
        }
        if let Some(first_rtpc) = self.snapshot.rtpc_params.first().map(|p| p.id.clone()) {
            self.select_rtpc_param(&first_rtpc);
        } else {
            self.reset_rtpc_form();
        }
        if let Some(first_state) = self.available_music_state_ids().into_iter().next() {
            self.select_music_state(&first_state);
        } else {
            self.reset_music_fsm_form();
        }
        if let Some(first_asset) = self.snapshot.assets.first().map(|a| a.stem.clone()) {
            self.select_asset(&first_asset);
        }

        let current_batch_bus = self.batch_import.bus_id.trim();
        if current_batch_bus.is_empty()
            || !self
                .snapshot
                .buses
                .iter()
                .any(|b| b.id == current_batch_bus)
        {
            self.batch_import.bus_id = if self.snapshot.buses.iter().any(|b| b.id == "master") {
                "master".to_string()
            } else {
                self.snapshot
                    .buses
                    .first()
                    .map_or_else(|| "master".to_string(), |b| b.id.clone())
            };
        }
        let current_batch_bank = self.batch_import.bank_id.trim();
        if !current_batch_bank.is_empty()
            && !self
                .snapshot
                .banks
                .iter()
                .any(|b| b.id == current_batch_bank)
        {
            self.batch_import.bank_id.clear();
        }
    }

    fn sync_project_summary_fields_after_history(&mut self) {
        let s = &self.snapshot.summary;
        if !s.project_file_path.is_empty() {
            self.project_path_input = s.project_file_path.clone();
        }
        self.project_name_input = s.project_name.clone();
        self.target_console_version_input = s.target_console_version.clone();
        self.target_console_commit_input = s.target_console_commit.clone();
        self.source_wav_dir_input = s.source_wav_dir.clone();
        self.export_output_dir_input = if s.export_output_dir.is_empty() {
            "export_out".to_string()
        } else {
            s.export_output_dir.clone()
        };
        self.packaging_mode_index = s.packaging_mode.to_index();
        self.asset_base_url_input = s.asset_base_url.clone();
        self.emit_cli_handoff = s.emit_cli_handoff;
        self.emit_bank_id = s.emit_bank_id;
        self.emit_registry_augmentation = s.emit_registry_augmentation;
        self.ram_quota_mb_input = format_opt_f64(s.ram_quota_mb);
        self.global_voice_limit_input = format_opt_display(s.global_voice_limit);
        self.seed_input = format_opt_display(s.seed);
        self.sequencer_ppqn_index = index_from_sequencer_config(self.snapshot.sequencer);
    }

    fn reconcile_snapshot_and_event_forms(&mut self) {
        let prev_snap_id = self.snapshot_form.id.trim().to_string();
        let prev_snap_bus_id = self.snapshot_form.bus_id.trim().to_string();
        let prev_send_target = self.snapshot_form.send_target.trim().to_string();
        if !prev_snap_id.is_empty() && self.snapshot.snapshots.iter().any(|s| s.id == prev_snap_id)
        {
            if !prev_snap_bus_id.is_empty()
                && self.load_snapshot_bus_override_into_form(&prev_snap_id, &prev_snap_bus_id)
            {
                if !prev_send_target.is_empty()
                    && let Some(send_ov) = self
                        .existing_snapshot_bus_override(&prev_snap_id, &prev_snap_bus_id)
                        .and_then(|bo| bo.sends.iter().find(|(t, _)| t == &prev_send_target))
                        .map(|(_, s)| *s)
                {
                    self.populate_snapshot_send_draft(&prev_send_target, send_ov);
                }
            } else {
                self.select_snapshot(&prev_snap_id);
            }
        } else if let Some(first_snap) = self.snapshot.snapshots.first().map(|s| s.id.clone()) {
            self.select_snapshot(&first_snap);
        } else {
            self.reset_snapshot_form();
        }
        if !self.mixer_preview_snapshot_id.is_empty()
            && !self
                .snapshot
                .snapshots
                .iter()
                .any(|s| s.id == self.mixer_preview_snapshot_id)
        {
            self.mixer_preview_snapshot_id.clear();
        }

        let prev_event_id = self.event_form.id.trim().to_string();
        let prev_action_idx = self.event_form.selected_action_index;
        if !prev_event_id.is_empty() && self.snapshot.events.iter().any(|e| e.id == prev_event_id) {
            if !prev_action_idx
                .is_some_and(|idx| self.load_event_action_into_form(&prev_event_id, idx))
            {
                self.select_event(&prev_event_id);
            }
        } else if let Some(first_evt) = self.snapshot.events.first().map(|e| e.id.clone()) {
            self.select_event(&first_evt);
        } else {
            self.reset_event_form();
        }
    }

    fn reconcile_forms_after_history_change(&mut self) {
        self.sync_project_summary_fields_after_history();

        let prev_bus_rtpc_target = rtpc_target_from_index(self.bus_rtpc_draft.target_index);
        let prev_snap_rtpc_target = rtpc_target_from_index(self.snapshot_rtpc_draft.target_index);
        let prev_sound_rtpc_target = rtpc_target_from_index(self.sound_rtpc_draft.target_index);
        let prev_sl_region = self.sound_form.smart_loop_selected_region_id.clone();

        let prev_bus_id = self.bus_form.id.trim().to_string();
        if !prev_bus_id.is_empty() && self.snapshot.buses.iter().any(|b| b.id == prev_bus_id) {
            self.select_bus(&prev_bus_id);
        } else if let Some(first_bus) = self.snapshot.buses.first().map(|b| b.id.clone()) {
            self.select_bus(&first_bus);
        } else {
            self.reset_bus_form();
        }

        let prev_sound_id = self.sound_form.id.trim().to_string();
        if !prev_sound_id.is_empty() && self.snapshot.sounds.iter().any(|s| s.id == prev_sound_id) {
            self.select_sound(&prev_sound_id);
            if let Some(reg_id) = prev_sl_region {
                let _ = self.load_smart_loop_region_draft(&reg_id);
            }
        } else if let Some(first_sound) = self.snapshot.sounds.first().map(|s| s.id.clone()) {
            self.select_sound(&first_sound);
        } else {
            self.reset_sound_form();
        }

        let prev_bank_id = self.bank_form.id.trim().to_string();
        if !prev_bank_id.is_empty() && self.snapshot.banks.iter().any(|b| b.id == prev_bank_id) {
            self.select_bank(&prev_bank_id);
        } else if let Some(first_bank) = self.snapshot.banks.first().map(|b| b.id.clone()) {
            self.select_bank(&first_bank);
        } else {
            self.bank_form = BankFormState {
                id: "core".to_string(),
                sounds: String::new(),
            };
        }

        self.reconcile_snapshot_and_event_forms();

        let prev_rtpc_id = self.rtpc_form.id.trim().to_string();
        if !prev_rtpc_id.is_empty()
            && self
                .snapshot
                .rtpc_params
                .iter()
                .any(|p| p.id == prev_rtpc_id)
        {
            self.select_rtpc_param(&prev_rtpc_id);
        } else if let Some(first_rtpc) = self.snapshot.rtpc_params.first().map(|p| p.id.clone()) {
            self.select_rtpc_param(&first_rtpc);
        } else {
            self.reset_rtpc_form();
        }

        let prev_asset_stem = self.asset_form.stem.trim().to_string();
        if !prev_asset_stem.is_empty()
            && self
                .snapshot
                .assets
                .iter()
                .any(|a| a.stem == prev_asset_stem)
        {
            self.select_asset(&prev_asset_stem);
        } else if let Some(first_asset) = self.snapshot.assets.first().map(|a| a.stem.clone()) {
            self.select_asset(&first_asset);
        } else {
            self.asset_form = AssetFormState::default();
        }
        self.sync_rtpc_draft_for_context(RtpcEditorContext::Bus, prev_bus_rtpc_target);
        self.sync_rtpc_draft_for_context(RtpcEditorContext::SnapshotBus, prev_snap_rtpc_target);
        self.sync_rtpc_draft_for_context(RtpcEditorContext::Sound, prev_sound_rtpc_target);
        self.reconcile_music_fsm_form();
        self.clear_rename_inputs();
    }

    pub(crate) fn clear_rename_inputs(&mut self) {
        self.bus_rename_input.clear();
        self.sound_rename_input.clear();
        self.sound_form.smart_loop_region_rename_input.clear();
        self.bank_rename_input.clear();
        self.snapshot_rename_input.clear();
        self.event_rename_input.clear();
        self.music_state_rename_input.clear();
        self.rtpc_rename_input.clear();
    }

    pub(crate) fn active_bus_id(&self) -> Option<&str> {
        let trimmed = self.bus_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.buses.iter().any(|b| b.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    pub(crate) fn active_sound_id(&self) -> Option<&str> {
        let trimmed = self.sound_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.sounds.iter().any(|s| s.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    pub(crate) fn active_bank_id(&self) -> Option<&str> {
        let trimmed = self.bank_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.banks.iter().any(|b| b.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    pub(crate) fn active_rtpc_id(&self) -> Option<&str> {
        let trimmed = self.rtpc_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.rtpc_params.iter().any(|p| p.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    fn selected_existing_event_id(&self) -> Option<&str> {
        let trimmed = self.event_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.events.iter().any(|e| e.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    pub(crate) fn available_bus_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.snapshot.buses.iter().map(|b| b.id.clone()).collect();
        ids.sort();
        ids
    }

    pub(crate) fn available_sound_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.snapshot.sounds.iter().map(|s| s.id.clone()).collect();
        ids.sort();
        ids
    }

    pub(crate) fn available_leaf_sound_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .snapshot
            .sounds
            .iter()
            .filter(|s| s.kind == SoundKind::Leaf)
            .map(|s| s.id.clone())
            .collect();
        ids.sort();
        ids
    }

    pub(crate) fn available_smart_loop_sound_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .snapshot
            .sounds
            .iter()
            .filter(|s| s.kind == SoundKind::SmartLoop)
            .map(|s| s.id.clone())
            .collect();
        ids.sort();
        ids
    }

    pub(crate) fn available_bank_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.snapshot.banks.iter().map(|b| b.id.clone()).collect();
        ids.sort();
        ids
    }

    pub(crate) fn available_snapshot_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .snapshot
            .snapshots
            .iter()
            .map(|s| s.id.clone())
            .collect();
        ids.sort();
        ids
    }

    pub(crate) fn available_event_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.snapshot.events.iter().map(|e| e.id.clone()).collect();
        ids.sort();
        ids
    }

    pub(crate) fn available_rtpc_param_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .snapshot
            .rtpc_params
            .iter()
            .map(|p| p.id.clone())
            .collect();
        ids.sort();
        ids
    }

    fn reload_snapshot_form_selection(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        send_target: &str,
    ) {
        if !bus_id.is_empty() && self.load_snapshot_bus_override_into_form(snapshot_id, bus_id) {
            if !send_target.is_empty()
                && let Some(send_ov) = self
                    .existing_snapshot_bus_override(snapshot_id, bus_id)
                    .and_then(|bo| bo.sends.iter().find(|(t, _)| t == send_target))
                    .map(|(_, s)| *s)
            {
                self.populate_snapshot_send_draft(send_target, send_ov);
            }
        } else {
            self.select_snapshot(snapshot_id);
            if !bus_id.is_empty() && self.snapshot.buses.iter().any(|b| b.id == bus_id) {
                self.snapshot_form.bus_id = bus_id.to_string();
            }
        }
    }

    pub(super) fn reload_selected_event_after_cross_rename(&mut self) {
        let Some(event_id) = self.selected_existing_event_id().map(ToString::to_string) else {
            return;
        };
        let action_idx = self.event_form.selected_action_index;
        if !action_idx.is_some_and(|idx| self.load_event_action_into_form(&event_id, idx)) {
            self.select_event(&event_id);
        }
    }

    fn follow_rename_history(&mut self, label: &str, is_undo: bool) {
        if let Some((sound_id, old_region_id, new_region_id)) =
            parse_smart_loop_region_rename_history_label(label)
        {
            let (from, to) = if is_undo {
                (new_region_id, old_region_id)
            } else {
                (old_region_id, new_region_id)
            };
            if self.sound_form.id.trim() == sound_id
                && self.sound_form.smart_loop_selected_region_id.as_deref() == Some(from)
            {
                self.sound_form.smart_loop_selected_region_id = Some(to.to_string());
            }
            if self.music_fsm_form.state_sound_id.trim() == sound_id
                && self.music_fsm_form.state_sequencer_region.trim() == from
            {
                self.music_fsm_form.state_sequencer_region = to.to_string();
            }
            if self.music_fsm_form.edge_transition_region.trim() == from {
                self.music_fsm_form.edge_transition_region = to.to_string();
            }
            if self.event_form.target.trim() == sound_id {
                if self.event_form.start_region.trim() == from {
                    self.event_form.start_region = to.to_string();
                }
                if self.event_form.target_region.trim() == from {
                    self.event_form.target_region = to.to_string();
                }
                if self.event_form.transition_region_name.trim() == from {
                    self.event_form.transition_region_name = to.to_string();
                }
            }
            return;
        }
        let Some((kind, old_id, new_id)) = parse_rename_history_label(label) else {
            return;
        };
        let (from, to) = if is_undo {
            (new_id, old_id)
        } else {
            (old_id, new_id)
        };
        match kind {
            "bus" => {
                if self.bus_form.id.trim() == from {
                    self.bus_form.id = to.to_string();
                }
                if self.snapshot_form.bus_id.trim() == from {
                    self.snapshot_form.bus_id = to.to_string();
                }
                if self.snapshot_form.send_target.trim() == from {
                    self.snapshot_form.send_target = to.to_string();
                }
                if self.batch_import.bus_id.trim() == from {
                    self.batch_import.bus_id = to.to_string();
                }
            }
            "sound" => {
                if self.sound_form.id.trim() == from {
                    self.sound_form.id = to.to_string();
                }
                if self.sound_form.scatterer_sync_reference_track_id.trim() == from {
                    self.sound_form.scatterer_sync_reference_track_id = to.to_string();
                }
                if self.music_fsm_form.state_sound_id.trim() == from {
                    self.music_fsm_form.state_sound_id = to.to_string();
                }
                if self.music_fsm_form.edge_stinger_id.trim() == from {
                    self.music_fsm_form.edge_stinger_id = to.to_string();
                }
                if self.event_form.stinger_reference_track_id.trim() == from {
                    self.event_form.stinger_reference_track_id = to.to_string();
                }
            }
            "bank" => {
                if self.bank_form.id.trim() == from {
                    self.bank_form.id = to.to_string();
                }
                if self.batch_import.bank_id.trim() == from {
                    self.batch_import.bank_id = to.to_string();
                }
            }
            "snapshot" => {
                if self.snapshot_form.id.trim() == from {
                    self.snapshot_form.id = to.to_string();
                }
                if self.mixer_preview_snapshot_id.trim() == from {
                    self.mixer_preview_snapshot_id = to.to_string();
                }
                if self.music_fsm_form.state_active_snapshot.trim() == from {
                    self.music_fsm_form.state_active_snapshot = to.to_string();
                }
            }
            "event" => {
                if self.event_form.id.trim() == from {
                    self.event_form.id = to.to_string();
                }
                if self.event_form.selected_event_id.trim() == from {
                    self.event_form.selected_event_id = to.to_string();
                }
            }
            "musicFSM state" => {
                if self.music_fsm_form.state_id.trim() == from {
                    self.music_fsm_form.state_id = to.to_string();
                }
                if self.music_fsm_form.selected_state_id.as_deref() == Some(from) {
                    self.music_fsm_form.selected_state_id = Some(to.to_string());
                }
                if self.music_fsm_form.edge_target_state.trim() == from {
                    self.music_fsm_form.edge_target_state = to.to_string();
                }
            }
            "RTPC param" => {
                if self.rtpc_form.id.trim() == from {
                    self.rtpc_form.id = to.to_string();
                }
                if self.sound_form.switch_group.trim() == from {
                    self.sound_form.switch_group = to.to_string();
                }
                if self.sound_form.smart_loop_magnet_cond_param_draft.trim() == from {
                    self.sound_form.smart_loop_magnet_cond_param_draft = to.to_string();
                }
                if self.event_form.rtpc_param.trim() == from {
                    self.event_form.rtpc_param = to.to_string();
                }
                if self.event_form.condition_param.trim() == from {
                    self.event_form.condition_param = to.to_string();
                }
                if self.music_fsm_form.cond_param_draft.trim() == from {
                    self.music_fsm_form.cond_param_draft = to.to_string();
                }
                for cond in &mut self.music_fsm_form.edge_conditions {
                    if cond.param.trim() == from {
                        cond.param = to.to_string();
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn rename_selected_bus(&mut self, new_id: &str) {
        let Some(old_id) = self.active_bus_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing bus before renaming.");
            return;
        };
        match self.core.rename_bus(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Bus ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_bus_rtpc_target = rtpc_target_from_index(self.bus_rtpc_draft.target_index);
                let prev_snap_rtpc_target =
                    rtpc_target_from_index(self.snapshot_rtpc_draft.target_index);
                let prev_sound_rtpc_target =
                    rtpc_target_from_index(self.sound_rtpc_draft.target_index);
                let prev_sound_id = self.active_sound_id().map(ToString::to_string);
                let prev_snap_id = self.active_snapshot_id().map(ToString::to_string);
                let prev_snap_bus_id = self.snapshot_form.bus_id.trim().to_string();
                let prev_snap_send_target = self.snapshot_form.send_target.trim().to_string();

                self.finish_mutation(format_rename_banner("bus", &outcome));

                if let Some(bus) = self.snapshot.buses.iter().find(|b| b.id == outcome.new_id) {
                    let tab_needle = self.bus_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_bus_filter(bus, &tab_needle) {
                        self.bus_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty() && !matches_bus_filter(bus, &explorer_needle) {
                        self.explorer_filter.clear();
                    }
                }

                self.select_bus(&outcome.new_id);
                if let Some(sid) = prev_sound_id {
                    self.select_sound(&sid);
                } else if self.sound_form.bus_id.trim() == old_id {
                    self.sound_form.bus_id = outcome.new_id.clone();
                }

                let remapped_snap_bus = if prev_snap_bus_id == old_id {
                    outcome.new_id.as_str()
                } else {
                    prev_snap_bus_id.as_str()
                };
                let remapped_snap_send = if prev_snap_send_target == old_id {
                    outcome.new_id.as_str()
                } else {
                    prev_snap_send_target.as_str()
                };
                if let Some(snap_id) = prev_snap_id {
                    self.reload_snapshot_form_selection(
                        &snap_id,
                        remapped_snap_bus,
                        remapped_snap_send,
                    );
                } else {
                    if prev_snap_bus_id == old_id {
                        self.snapshot_form.bus_id = outcome.new_id.clone();
                    }
                    if prev_snap_send_target == old_id {
                        self.snapshot_form.send_target = outcome.new_id.clone();
                    }
                }
                if self.batch_import.bus_id.trim() == old_id {
                    self.batch_import.bus_id = outcome.new_id.clone();
                }
                for draft in [
                    &mut self.bus_rtpc_draft,
                    &mut self.snapshot_rtpc_draft,
                    &mut self.sound_rtpc_draft,
                ] {
                    if draft.send_target_bus.trim() == old_id {
                        draft.send_target_bus = outcome.new_id.clone();
                    }
                }
                self.sync_rtpc_draft_for_context(RtpcEditorContext::Bus, prev_bus_rtpc_target);
                self.sync_rtpc_draft_for_context(
                    RtpcEditorContext::SnapshotBus,
                    prev_snap_rtpc_target,
                );
                self.sync_rtpc_draft_for_context(RtpcEditorContext::Sound, prev_sound_rtpc_target);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn rename_selected_sound(&mut self, new_id: &str) {
        let Some(old_id) = self.active_sound_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing sound before renaming.");
            return;
        };
        match self.core.rename_sound(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Sound ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_bank_id = self.active_bank_id().map(ToString::to_string);

                self.finish_mutation(format_rename_banner("sound", &outcome));

                if let Some(sound) = self.snapshot.sounds.iter().find(|s| s.id == outcome.new_id) {
                    let tab_needle = self.sound_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_sound_filter(sound, &tab_needle) {
                        self.sound_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty() && !matches_sound_filter(sound, &explorer_needle)
                    {
                        self.explorer_filter.clear();
                    }
                }

                self.select_sound(&outcome.new_id);
                if let Some(bank_id) = prev_bank_id {
                    self.select_bank(&bank_id);
                }
                self.reload_music_fsm_after_cross_rename();
                self.reload_selected_event_after_cross_rename();
                if self.audition_sound_id.as_deref() == Some(old_id.as_str()) {
                    self.stop_audition();
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn rename_selected_bank(&mut self, new_id: &str) {
        let Some(old_id) = self.active_bank_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing bank before renaming.");
            return;
        };
        match self.core.rename_bank(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Bank ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_sound_id = self.active_sound_id().map(ToString::to_string);

                self.finish_mutation(format_rename_banner("bank", &outcome));

                if let Some(bank) = self.snapshot.banks.iter().find(|b| b.id == outcome.new_id) {
                    let tab_needle = self.bank_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_bank_filter(bank, &tab_needle) {
                        self.bank_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty() && !matches_bank_filter(bank, &explorer_needle) {
                        self.explorer_filter.clear();
                    }
                }

                self.select_bank(&outcome.new_id);
                if let Some(sid) = prev_sound_id {
                    self.select_sound(&sid);
                } else if self.sound_form.bank_id.trim() == old_id {
                    self.sound_form.bank_id = outcome.new_id.clone();
                }
                if self.batch_import.bank_id.trim() == old_id {
                    self.batch_import.bank_id = outcome.new_id;
                }
                self.reload_selected_event_after_cross_rename();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn rename_selected_snapshot(&mut self, new_id: &str) {
        let Some(old_id) = self.active_snapshot_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing snapshot before renaming.");
            return;
        };
        match self.core.rename_snapshot(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Snapshot ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_bus_id = self.snapshot_form.bus_id.trim().to_string();
                let prev_send_target = self.snapshot_form.send_target.trim().to_string();

                self.finish_mutation(format_rename_banner("snapshot", &outcome));

                if self.mixer_preview_snapshot_id.trim() == old_id {
                    self.mixer_preview_snapshot_id = outcome.new_id.clone();
                }

                if let Some(snap) = self
                    .snapshot
                    .snapshots
                    .iter()
                    .find(|s| s.id == outcome.new_id)
                {
                    let tab_needle = self.snapshot_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_snapshot_filter(snap, &tab_needle) {
                        self.snapshot_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty()
                        && !matches_snapshot_filter(snap, &explorer_needle)
                    {
                        self.explorer_filter.clear();
                    }
                }

                self.reload_snapshot_form_selection(
                    &outcome.new_id,
                    &prev_bus_id,
                    &prev_send_target,
                );
                self.snapshot_rename_input.clear();
                self.reload_music_fsm_after_cross_rename();
                self.reload_selected_event_after_cross_rename();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn rename_selected_event(&mut self, new_id: &str) {
        let Some(old_id) = self.selected_existing_event_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing event before renaming.");
            return;
        };
        match self.core.rename_event(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Event ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_action_idx = self.event_form.selected_action_index;

                self.finish_mutation(format_rename_banner("event", &outcome));

                if let Some(evt) = self.snapshot.events.iter().find(|e| e.id == outcome.new_id) {
                    let tab_needle = self.event_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_event_filter(evt, &tab_needle) {
                        self.event_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty() && !matches_event_filter(evt, &explorer_needle) {
                        self.explorer_filter.clear();
                    }
                }

                if !prev_action_idx
                    .is_some_and(|idx| self.load_event_action_into_form(&outcome.new_id, idx))
                {
                    self.select_event(&outcome.new_id);
                }
                self.event_rename_input.clear();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn rename_selected_rtpc(&mut self, new_id: &str) {
        let Some(old_id) = self.active_rtpc_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing RTPC parameter before renaming.");
            return;
        };
        match self.core.rename_rtpc(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "RTPC parameter ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_bus_rtpc_target = rtpc_target_from_index(self.bus_rtpc_draft.target_index);
                let prev_snap_rtpc_target =
                    rtpc_target_from_index(self.snapshot_rtpc_draft.target_index);
                let prev_sound_rtpc_target =
                    rtpc_target_from_index(self.sound_rtpc_draft.target_index);
                let prev_sound_id = self.active_sound_id().map(ToString::to_string);

                self.finish_mutation(format_rename_banner("RTPC param", &outcome));

                if let Some(param) = self
                    .snapshot
                    .rtpc_params
                    .iter()
                    .find(|p| p.id == outcome.new_id)
                {
                    let tab_needle = self.rtpc_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_rtpc_filter(param, &tab_needle) {
                        self.rtpc_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty() && !matches_rtpc_filter(param, &explorer_needle)
                    {
                        self.explorer_filter.clear();
                    }
                }

                self.select_rtpc_param(&outcome.new_id);
                if let Some(sid) = prev_sound_id {
                    self.select_sound(&sid);
                } else {
                    if self.sound_form.switch_group.trim() == old_id {
                        self.sound_form.switch_group = outcome.new_id.clone();
                    }
                    if self.sound_form.smart_loop_magnet_cond_param_draft.trim() == old_id {
                        self.sound_form.smart_loop_magnet_cond_param_draft = outcome.new_id.clone();
                    }
                    for magnet in &mut self.sound_form.smart_loop_magnets {
                        if magnet.condition.param.trim() == old_id {
                            magnet.condition.param = outcome.new_id.clone();
                        }
                    }
                }

                if self.selected_existing_event_id().is_some() {
                    self.reload_selected_event_after_cross_rename();
                } else {
                    if self.event_form.rtpc_param.trim() == old_id {
                        self.event_form.rtpc_param = outcome.new_id.clone();
                    }
                    if self.event_form.condition_param.trim() == old_id {
                        self.event_form.condition_param = outcome.new_id.clone();
                    }
                }
                self.reload_music_fsm_after_cross_rename();
                if self.music_fsm_form.cond_param_draft.trim() == old_id {
                    self.music_fsm_form.cond_param_draft = outcome.new_id.clone();
                }
                for draft in [
                    &mut self.bus_rtpc_draft,
                    &mut self.snapshot_rtpc_draft,
                    &mut self.sound_rtpc_draft,
                ] {
                    if draft.game_param.trim() == old_id {
                        draft.game_param = outcome.new_id.clone();
                    }
                }
                self.sync_rtpc_draft_for_context(RtpcEditorContext::Bus, prev_bus_rtpc_target);
                self.sync_rtpc_draft_for_context(
                    RtpcEditorContext::SnapshotBus,
                    prev_snap_rtpc_target,
                );
                self.sync_rtpc_draft_for_context(RtpcEditorContext::Sound, prev_sound_rtpc_target);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }
}
