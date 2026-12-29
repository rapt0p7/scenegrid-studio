//! Diagnostic dock state and jump routing (`navigate_to_diagnostic`).
//!
//! Clean extension seam for M13.1 (JetBrains-Style Diagnostics Spotlight).

use studio_core::operations::DiagnosticView;

use super::DesktopController;
use super::forms::{
    MIXER_SUBVIEW_INSPECTOR, MUSIC_FSM_EDGE_SCOPE_GLOBAL, MUSIC_FSM_EDGE_SCOPE_STATE,
    RtpcEditorContext, TAB_ASSETS, TAB_BANKS, TAB_BUSES, TAB_EVENTS, TAB_EXPORT, TAB_MUSIC_FSM,
    TAB_RTPC, TAB_SNAPSHOTS, TAB_SOUNDS,
};
use super::helpers::{
    matches_asset_filter, matches_bank_filter, matches_bus_filter, matches_event_filter,
    matches_music_state_filter, matches_rtpc_filter, matches_snapshot_filter, matches_sound_filter,
    parse_event_action_index_from_field_path, parse_music_fsm_global_edge_index,
    parse_music_fsm_state_and_edge, parse_rtpc_target_from_field_path,
    parse_smart_loop_magnet_index_from_field_path, parse_smart_loop_region_from_field_path,
    parse_snapshot_bus_and_send_from_field_path,
};

impl DesktopController {
    pub(crate) fn toggle_diagnostics_dock(&mut self) {
        self.diagnostics_dock_expanded.toggle();
    }

    #[cfg(test)]
    pub(crate) fn set_diagnostics_dock_expanded(&mut self, expanded: bool) {
        self.diagnostics_dock_expanded = expanded;
    }

    pub(crate) fn navigate_to_diagnostic(&mut self, index: usize) {
        let Some(diag) = self.diagnostics.get(index).cloned() else {
            self.set_status_info(format!(
                "Diagnostic #{index} is no longer active; run Preflight to refresh."
            ));
            return;
        };

        let entity_type = diag.entity_type.trim().to_ascii_lowercase();
        let explorer_needle = self.explorer_filter.trim().to_lowercase();

        match entity_type.as_str() {
            "bus" => self.jump_to_bus_diagnostic(&diag, &explorer_needle),
            "sound" => self.jump_to_sound_diagnostic(&diag, &explorer_needle),
            "bank" => self.jump_to_bank_diagnostic(&diag, &explorer_needle),
            "snapshot" => self.jump_to_snapshot_diagnostic(&diag, &explorer_needle),
            "event" => self.jump_to_event_diagnostic(&diag, &explorer_needle),
            "asset" | "wav_asset" | "alias" => {
                self.jump_to_asset_diagnostic(&diag, &explorer_needle);
            }
            "rtpc_param" => self.jump_to_rtpc_diagnostic(&diag, &explorer_needle),
            "music_state" => self.jump_to_music_state_diagnostic(&diag, &explorer_needle),
            _ => self.jump_to_project_or_fsm_diagnostic(&diag),
        }
    }

    fn jump_to_bus_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_BUSES;
        self.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
        self.explorer_buses_expanded = true;
        if let Some(bus) = self.snapshot.buses.iter().find(|b| b.id == entity_id) {
            let needle = self.bus_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_bus_filter(bus, &needle) {
                self.bus_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_bus_filter(bus, explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_bus(entity_id);
            if let Some(target) = parse_rtpc_target_from_field_path(field_path) {
                self.select_rtpc_target(RtpcEditorContext::Bus, target);
                self.set_status_info(format!(
                    "Jumped to bus '{entity_id}' rtpc.{} ({}).",
                    target.as_str(),
                    diag.code
                ));
            } else {
                self.set_status_info(format!("Jumped to bus '{entity_id}' ({}).", diag.code));
            }
        } else {
            self.set_status_info(format!(
                "Switched to Buses tab; bus '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_sound_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_SOUNDS;
        self.explorer_sounds_expanded = true;
        if let Some(sound) = self.snapshot.sounds.iter().find(|s| s.id == entity_id) {
            let needle = self.sound_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_sound_filter(sound, &needle) {
                self.sound_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_sound_filter(sound, explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_sound(entity_id);
            if let Some(region_id) = parse_smart_loop_region_from_field_path(field_path, entity_id)
                && self.load_smart_loop_region_draft(&region_id)
            {
                self.set_status_info(format!(
                    "Jumped to SmartLoop '{entity_id}' region '{region_id}' ({}).",
                    diag.code
                ));
            } else if let Some(magnet_idx) =
                parse_smart_loop_magnet_index_from_field_path(field_path, entity_id)
                && self.load_smart_loop_magnet_draft(magnet_idx)
            {
                self.set_status_info(format!(
                    "Jumped to SmartLoop '{entity_id}' magnet #{} ({}).",
                    magnet_idx + 1,
                    diag.code
                ));
            } else if field_path.contains(".scatterer.sync.") {
                self.set_status_info(format!(
                    "Jumped to Scatterer '{entity_id}' musical sync ({}).",
                    diag.code
                ));
            } else if let Some(target) = parse_rtpc_target_from_field_path(field_path) {
                self.select_rtpc_target(RtpcEditorContext::Sound, target);
                self.set_status_info(format!(
                    "Jumped to sound '{entity_id}' rtpc.{} ({}).",
                    target.as_str(),
                    diag.code
                ));
            } else {
                self.set_status_info(format!("Jumped to sound '{entity_id}' ({}).", diag.code));
            }
        } else {
            self.set_status_info(format!(
                "Switched to Sounds tab; sound '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_bank_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        self.active_tab = TAB_BANKS;
        self.explorer_banks_expanded = true;
        if let Some(bank) = self.snapshot.banks.iter().find(|b| b.id == entity_id) {
            let needle = self.bank_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_bank_filter(bank, &needle) {
                self.bank_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_bank_filter(bank, explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_bank(entity_id);
            self.set_status_info(format!("Jumped to bank '{entity_id}' ({}).", diag.code));
        } else {
            self.set_status_info(format!(
                "Switched to Banks tab; bank '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_snapshot_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_SNAPSHOTS;
        self.explorer_snapshots_expanded = true;
        let snap_match = self
            .snapshot
            .snapshots
            .iter()
            .find(|s| s.id == entity_id)
            .cloned();
        if let Some(snap) = snap_match {
            let needle = self.snapshot_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_snapshot_filter(&snap, &needle) {
                self.snapshot_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_snapshot_filter(&snap, explorer_needle) {
                self.explorer_filter.clear();
            }
            if let Some((bus_id, maybe_send_target)) =
                parse_snapshot_bus_and_send_from_field_path(field_path, entity_id, &snap)
                && self.load_snapshot_bus_override_into_form(entity_id, &bus_id)
            {
                if let Some(send_target) = maybe_send_target.as_deref()
                    && let Some(send_ov) = self
                        .existing_snapshot_bus_override(entity_id, &bus_id)
                        .and_then(|bo| bo.sends.iter().find(|(t, _)| t == send_target))
                        .map(|(_, s)| *s)
                {
                    self.populate_snapshot_send_draft(send_target, send_ov);
                    self.set_status_info(format!(
                        "Jumped to snapshot '{entity_id}' bus override '{bus_id}' -> '{send_target}' ({}).",
                        diag.code
                    ));
                } else if let Some(target) = parse_rtpc_target_from_field_path(field_path) {
                    self.select_rtpc_target(RtpcEditorContext::SnapshotBus, target);
                    self.set_status_info(format!(
                        "Jumped to snapshot '{entity_id}' bus override '{bus_id}' rtpc.{} ({}).",
                        target.as_str(),
                        diag.code
                    ));
                } else {
                    self.set_status_info(format!(
                        "Jumped to snapshot '{entity_id}' bus override '{bus_id}' ({}).",
                        diag.code
                    ));
                }
            } else {
                self.select_snapshot(entity_id);
                self.set_status_info(format!("Jumped to snapshot '{entity_id}' ({}).", diag.code));
            }
        } else {
            self.set_status_info(format!(
                "Switched to Snapshots tab; snapshot '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_event_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_EVENTS;
        self.explorer_events_expanded = true;
        if let Some(evt) = self.snapshot.events.iter().find(|e| e.id == entity_id) {
            let needle = self.event_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_event_filter(evt, &needle) {
                self.event_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_event_filter(evt, explorer_needle) {
                self.explorer_filter.clear();
            }
            if let Some(action_idx) =
                parse_event_action_index_from_field_path(field_path, entity_id)
                && self.load_event_action_into_form(entity_id, action_idx)
            {
                self.set_status_info(format!(
                    "Jumped to event '{entity_id}' action #{} ({}).",
                    action_idx + 1,
                    diag.code
                ));
            } else {
                self.select_event(entity_id);
                self.set_status_info(format!("Jumped to event '{entity_id}' ({}).", diag.code));
            }
        } else {
            self.set_status_info(format!(
                "Switched to Events tab; event '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_asset_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        self.active_tab = TAB_ASSETS;
        self.explorer_assets_expanded = true;
        let asset_match = self
            .snapshot
            .assets
            .iter()
            .find(|a| a.stem == entity_id)
            .or_else(|| {
                self.snapshot
                    .assets
                    .iter()
                    .find(|a| a.sound_id == entity_id)
            })
            .cloned();
        if let Some(asset) = asset_match {
            let needle = self.asset_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_asset_filter(&asset, &needle) {
                self.asset_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_asset_filter(&asset, explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_asset(&asset.stem);
            self.set_status_info(format!(
                "Jumped to WAV asset '{}' ({}).",
                asset.stem, diag.code
            ));
        } else {
            self.set_status_info(format!(
                "Switched to Assets tab; asset '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_rtpc_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_RTPC;
        self.explorer_rtpc_expanded = true;
        if let Some(param) = self.snapshot.rtpc_params.iter().find(|p| p.id == entity_id) {
            let needle = self.rtpc_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_rtpc_filter(param, &needle) {
                self.rtpc_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_rtpc_filter(param, explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_rtpc_param(entity_id);
            self.set_status_info(format!(
                "Jumped to RTPC parameter '{entity_id}' ({}).",
                diag.code
            ));
        } else if entity_id.is_empty() {
            self.set_status_info(format!(
                "Switched to RTPC Params tab for diagnostic '{}' ({field_path}).",
                diag.code
            ));
        } else {
            self.set_status_info(format!(
                "Switched to RTPC Params tab; parameter '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_music_state_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_MUSIC_FSM;
        self.explorer_music_fsm_expanded = true;
        if let Some(edge_idx) = parse_music_fsm_global_edge_index(field_path) {
            self.music_fsm_form.edge_scope = MUSIC_FSM_EDGE_SCOPE_GLOBAL;
            let _ = self.load_music_fsm_edge_into_draft(MUSIC_FSM_EDGE_SCOPE_GLOBAL, edge_idx);
            self.set_status_info(format!(
                "Jumped to Music FSM global edge #{} ({}).",
                edge_idx + 1,
                diag.code
            ));
        } else if let Some((state_id, maybe_edge_idx)) = parse_music_fsm_state_and_edge(field_path)
        {
            if let Some(ref fsm) = self.snapshot.music_fsm
                && let Some(node) = fsm.states.get(&state_id)
            {
                if !explorer_needle.is_empty()
                    && !matches_music_state_filter(&state_id, node, explorer_needle)
                {
                    self.explorer_filter.clear();
                }
                self.select_music_state(&state_id);
                if let Some(edge_idx) = maybe_edge_idx {
                    self.music_fsm_form.edge_scope = MUSIC_FSM_EDGE_SCOPE_STATE;
                    let _ =
                        self.load_music_fsm_edge_into_draft(MUSIC_FSM_EDGE_SCOPE_STATE, edge_idx);
                    self.set_status_info(format!(
                        "Jumped to Music FSM state '{state_id}' edge #{} ({}).",
                        edge_idx + 1,
                        diag.code
                    ));
                } else {
                    self.set_status_info(format!(
                        "Jumped to Music FSM state '{state_id}' ({}).",
                        diag.code
                    ));
                }
            } else {
                self.set_status_info(format!(
                    "Switched to Music FSM tab; state '{state_id}' is not in the current project ({}).",
                    diag.code
                ));
            }
        } else if let Some(ref fsm) = self.snapshot.music_fsm
            && let Some(node) = fsm.states.get(entity_id)
        {
            if !explorer_needle.is_empty()
                && !matches_music_state_filter(entity_id, node, explorer_needle)
            {
                self.explorer_filter.clear();
            }
            self.select_music_state(entity_id);
            self.set_status_info(format!(
                "Jumped to Music FSM state '{entity_id}' ({}).",
                diag.code
            ));
        } else {
            self.set_status_info(format!(
                "Switched to Music FSM tab for diagnostic '{}' ({field_path}).",
                diag.code
            ));
        }
    }

    fn jump_to_project_or_fsm_diagnostic(&mut self, diag: &DiagnosticView) {
        let field_path = diag.field_path.trim();
        if field_path.starts_with("music_fsm") {
            self.active_tab = TAB_MUSIC_FSM;
            self.explorer_music_fsm_expanded = true;
            self.set_status_info(format!(
                "Jumped to Music FSM ({field_path}) ({}).",
                diag.code
            ));
        } else {
            self.active_tab = TAB_EXPORT;
            if field_path.starts_with("sequencer") {
                self.set_status_info(format!(
                    "Jumped to Project & Export sequencer settings ({field_path}) ({}).",
                    diag.code
                ));
            } else if field_path.is_empty() {
                self.set_status_info(format!(
                    "Switched to Export tab for diagnostic '{}'.",
                    diag.code
                ));
            } else {
                self.set_status_info(format!(
                    "Switched to Export tab for diagnostic '{}' ({field_path}).",
                    diag.code
                ));
            }
        }
    }
}
