// Prevent console window in addition to Slint window in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod canvas;
mod controller;
mod dialogs;

use std::cell::RefCell;
use std::error::Error;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::{ModelRc, SharedString, VecModel};

use controller::{
    DesktopController, OpenProjectDialogAction, RtpcEditorContext, SaveProjectDialogAction,
    format_event_action_summary,
};
use dialogs::{DesktopDialogs, MultiFileDialogResult, OpenFileDialogResult, SaveFileDialogResult};

slint::include_modules!();

fn format_bus_sidechain_summary(
    sidechain: Option<studio_core::operations::BusSidechainConfig>,
) -> &'static str {
    if sidechain.is_some_and(|sc| sc.enabled) {
        "on"
    } else {
        "off"
    }
}

fn string_model(items: Vec<String>) -> ModelRc<SharedString> {
    let shared: Vec<SharedString> = items.into_iter().map(Into::into).collect();
    ModelRc::new(VecModel::from(shared))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct UiStructuralFocusState {
    active_tab: i32,
    mixer_subview_mode: i32,
    music_fsm_enabled: bool,
    music_fsm_edge_scope: i32,
    sound_kind_index: i32,
    event_action_index: i32,
    bus_filter_type_index: i32,
    snap_filter_type_index: i32,
    sound_spatial_mode_index: i32,
    sequencer_configured: bool,
    unsaved_prompt_open: bool,

    active_bus_empty: bool,
    active_sound_empty: bool,
    active_bank_empty: bool,
    active_snapshot_empty: bool,
    active_event_empty: bool,
    active_rtpc_empty: bool,
    active_music_state_empty: bool,
    smart_loop_region_unselected: bool,
    container_source_selected: bool,
    layered_layer_selected: bool,
    switch_entry_unselected: bool,
    scatterer_source_selected: bool,
    smart_loop_magnet_selected: bool,
    music_fsm_edge_selected: bool,
    music_fsm_cond_selected: bool,

    diagnostics_dock_expanded: bool,
    explorer_buses_expanded: bool,
    explorer_sounds_expanded: bool,
    explorer_banks_expanded: bool,
    explorer_snapshots_expanded: bool,
    explorer_events_expanded: bool,
    explorer_rtpc_expanded: bool,
    explorer_music_fsm_expanded: bool,
    explorer_assets_expanded: bool,

    list_lengths: [usize; 22],
}

impl UiStructuralFocusState {
    fn from_app_state(state: &AppState<'_>) -> Self {
        use slint::Model;
        Self {
            active_tab: state.get_active_tab(),
            mixer_subview_mode: state.get_mixer_subview_mode(),
            music_fsm_enabled: state.get_music_fsm_enabled(),
            music_fsm_edge_scope: state.get_music_fsm_edge_scope(),
            sound_kind_index: state.get_sound_form_kind_index(),
            event_action_index: state.get_event_form_action_index(),
            bus_filter_type_index: state.get_bus_form_filter_type_index(),
            snap_filter_type_index: state.get_snap_form_filter_type_index(),
            sound_spatial_mode_index: state.get_sound_form_spatial_mode_index(),
            sequencer_configured: state.get_sequencer_is_configured(),
            unsaved_prompt_open: !state.get_unsaved_prompt_message().is_empty(),

            active_bus_empty: state.get_active_bus_id().is_empty(),
            active_sound_empty: state.get_active_sound_id().is_empty(),
            active_bank_empty: state.get_active_bank_id().is_empty(),
            active_snapshot_empty: state.get_active_snapshot_id().is_empty(),
            active_event_empty: state.get_active_event_id().is_empty(),
            active_rtpc_empty: state.get_active_rtpc_id().is_empty(),
            active_music_state_empty: state.get_active_music_state_id().is_empty(),
            smart_loop_region_unselected: state.get_smart_loop_selected_region_id().is_empty(),
            container_source_selected: state.get_container_selected_source_index() >= 0,
            layered_layer_selected: state.get_layered_selected_layer_index() >= 0,
            switch_entry_unselected: state.get_switch_selected_entry_key().is_empty(),
            scatterer_source_selected: state.get_scatterer_selected_source_index() >= 0,
            smart_loop_magnet_selected: state.get_smart_loop_selected_magnet_index() >= 0,
            music_fsm_edge_selected: state.get_music_fsm_selected_edge_index() >= 0,
            music_fsm_cond_selected: state.get_music_fsm_selected_condition_index() >= 0,

            diagnostics_dock_expanded: state.get_diagnostics_dock_expanded(),
            explorer_buses_expanded: state.get_explorer_buses_expanded(),
            explorer_sounds_expanded: state.get_explorer_sounds_expanded(),
            explorer_banks_expanded: state.get_explorer_banks_expanded(),
            explorer_snapshots_expanded: state.get_explorer_snapshots_expanded(),
            explorer_events_expanded: state.get_explorer_events_expanded(),
            explorer_rtpc_expanded: state.get_explorer_rtpc_expanded(),
            explorer_music_fsm_expanded: state.get_explorer_music_fsm_expanded(),
            explorer_assets_expanded: state.get_explorer_assets_expanded(),

            list_lengths: [
                state.get_buses().row_count(),
                state.get_sounds().row_count(),
                state.get_banks().row_count(),
                state.get_snapshots().row_count(),
                state.get_events().row_count(),
                state.get_rtpc_rows().row_count(),
                state.get_assets().row_count(),
                state.get_active_snapshot_bus_overrides().row_count(),
                state.get_active_snapshot_bus_sends().row_count(),
                state.get_active_event_actions().row_count(),
                state.get_container_sources().row_count(),
                state.get_layered_layers().row_count(),
                state.get_switch_entries().row_count(),
                state.get_scatterer_sources().row_count(),
                state.get_smart_loop_regions().row_count(),
                state.get_smart_loop_magnets().row_count(),
                state.get_music_fsm_state_cards().row_count(),
                state.get_music_fsm_edges().row_count(),
                state.get_music_fsm_edge_conditions().row_count(),
                state.get_bus_rtpc_bindings().row_count(),
                state.get_snap_rtpc_bindings().row_count(),
                state.get_sound_rtpc_bindings().row_count(),
            ],
        }
    }
}

fn should_restore_shortcut_focus(
    prev: &UiStructuralFocusState,
    next: &UiStructuralFocusState,
) -> bool {
    let branch_toggled = prev.active_tab != next.active_tab
        || prev.mixer_subview_mode != next.mixer_subview_mode
        || prev.music_fsm_enabled != next.music_fsm_enabled
        || prev.music_fsm_edge_scope != next.music_fsm_edge_scope
        || prev.sound_kind_index != next.sound_kind_index
        || prev.event_action_index != next.event_action_index
        || prev.bus_filter_type_index != next.bus_filter_type_index
        || prev.snap_filter_type_index != next.snap_filter_type_index
        || prev.sound_spatial_mode_index != next.sound_spatial_mode_index
        || prev.sequencer_configured != next.sequencer_configured
        || prev.unsaved_prompt_open != next.unsaved_prompt_open;

    let became_empty_or_unselected = (!prev.active_bus_empty && next.active_bus_empty)
        || (!prev.active_sound_empty && next.active_sound_empty)
        || (!prev.active_bank_empty && next.active_bank_empty)
        || (!prev.active_snapshot_empty && next.active_snapshot_empty)
        || (!prev.active_event_empty && next.active_event_empty)
        || (!prev.active_rtpc_empty && next.active_rtpc_empty)
        || (!prev.active_music_state_empty && next.active_music_state_empty)
        || (!prev.smart_loop_region_unselected && next.smart_loop_region_unselected)
        || (prev.container_source_selected && !next.container_source_selected)
        || (prev.layered_layer_selected && !next.layered_layer_selected)
        || (!prev.switch_entry_unselected && next.switch_entry_unselected)
        || (prev.scatterer_source_selected && !next.scatterer_source_selected)
        || (prev.smart_loop_magnet_selected && !next.smart_loop_magnet_selected)
        || (prev.music_fsm_edge_selected && !next.music_fsm_edge_selected)
        || (prev.music_fsm_cond_selected && !next.music_fsm_cond_selected);

    let panel_collapsed = (prev.diagnostics_dock_expanded && !next.diagnostics_dock_expanded)
        || (prev.explorer_buses_expanded && !next.explorer_buses_expanded)
        || (prev.explorer_sounds_expanded && !next.explorer_sounds_expanded)
        || (prev.explorer_banks_expanded && !next.explorer_banks_expanded)
        || (prev.explorer_snapshots_expanded && !next.explorer_snapshots_expanded)
        || (prev.explorer_events_expanded && !next.explorer_events_expanded)
        || (prev.explorer_rtpc_expanded && !next.explorer_rtpc_expanded)
        || (prev.explorer_music_fsm_expanded && !next.explorer_music_fsm_expanded)
        || (prev.explorer_assets_expanded && !next.explorer_assets_expanded);

    let row_removed = prev
        .list_lengths
        .iter()
        .zip(&next.list_lengths)
        .any(|(before, after)| after < before);

    branch_toggled || became_empty_or_unselected || panel_collapsed || row_removed
}

fn sync_state_to_ui(ui: &MainWindow, ctrl: &mut DesktopController) {
    let status = ctrl.application_status();
    let state = ui.global::<AppState>();
    let prev_focus_state = UiStructuralFocusState::from_app_state(&state);

    state.set_app_name(status.name.into());
    state.set_app_version(status.version.into());
    state.set_scenegrid_status(status.scenegrid.status.label().into());
    state.set_active_tab(ctrl.active_tab);
    state.set_mixer_subview_mode(ctrl.mixer_subview_mode);
    state.set_mixer_preview_snapshot_id(ctrl.mixer_preview_snapshot_id.clone().into());
    state.set_mixer_snapshot_options(string_model(ctrl.mixer_snapshot_options()));
    state.set_mixer_snapshot_index(ctrl.mixer_snapshot_selected_index());
    let mixer_rows: Vec<MixerChannelRow> = ctrl
        .mixer_channels()
        .into_iter()
        .map(|ch| MixerChannelRow {
            bus_id: ch.bus_id.into(),
            is_selected: ch.is_selected,
            effective_gain: ch.effective_gain as f32,
            base_gain: ch.base_gain as f32,
            gain_label: ch.gain_label.into(),
            has_filter: ch.has_filter,
            filter_badge: ch.filter_badge.into(),
            filter_detail: ch.filter_detail.into(),
            sidechain_enabled: ch.sidechain_enabled,
            is_overridden: ch.is_overridden,
            has_rtpc: ch.has_rtpc,
            rtpc_is_override: ch.rtpc_is_override,
            rtpc_badge: ch.rtpc_badge.into(),
            sends_summary: ch.sends_summary.into(),
            sound_count: ch.sound_count,
        })
        .collect();
    state.set_mixer_channels(ModelRc::new(VecModel::from(mixer_rows)));
    state.set_explorer_buses_expanded(ctrl.explorer_buses_expanded);
    state.set_explorer_sounds_expanded(ctrl.explorer_sounds_expanded);
    state.set_explorer_banks_expanded(ctrl.explorer_banks_expanded);
    state.set_explorer_snapshots_expanded(ctrl.explorer_snapshots_expanded);
    state.set_explorer_events_expanded(ctrl.explorer_events_expanded);
    state.set_explorer_rtpc_expanded(ctrl.explorer_rtpc_expanded);
    state.set_explorer_music_fsm_expanded(ctrl.explorer_music_fsm_expanded);
    state.set_explorer_assets_expanded(ctrl.explorer_assets_expanded);
    state.set_diagnostics_dock_expanded(ctrl.diagnostics_dock_expanded);

    state.set_studio_format_version(ctrl.snapshot.summary.studio_format_version.clone().into());
    state.set_project_file_path(
        ctrl.project_file_path()
            .map_or_default(|p| p.to_string_lossy().into_owned())
            .into(),
    );
    state.set_project_path_input(ctrl.project_path_input.clone().into());
    state.set_project_name(ctrl.project_name_input.clone().into());
    state.set_target_console_version(ctrl.target_console_version_input.clone().into());
    state.set_target_console_commit(ctrl.target_console_commit_input.clone().into());
    state.set_source_wav_dir(ctrl.source_wav_dir_input.clone().into());
    let (mcp_snippet, mcp_binary_resolved) = ctrl.mcp_config_state();
    state.set_mcp_config_snippet(mcp_snippet.into());
    state.set_mcp_binary_resolved(mcp_binary_resolved);

    state.set_status_banner(ctrl.status_banner.clone().into());
    state.set_status_is_error(ctrl.status_is_error);
    state.set_has_unsaved_changes(ctrl.has_unsaved_changes);
    state.set_unsaved_prompt_message(ctrl.unsaved_prompt_message().into());

    let history = ctrl.history_state();
    state.set_can_undo(history.can_undo);
    state.set_can_redo(history.can_redo);
    state.set_undo_label(history.undo_label.unwrap_or_default().into());
    state.set_redo_label(history.redo_label.unwrap_or_default().into());

    let err_count = ctrl
        .diagnostics
        .iter()
        .filter(|d| d.severity == "error")
        .count() as i32;
    let warn_count = ctrl
        .diagnostics
        .iter()
        .filter(|d| d.severity == "warning")
        .count() as i32;
    state.set_error_count(err_count);
    state.set_warning_count(warn_count);

    sync_filtered_lists_to_ui(ui, ctrl);

    let active_snapshot_id = ctrl.active_snapshot_id().unwrap_or_default().to_string();
    let selected_snap_bus_id = ctrl.snapshot_form.bus_id.trim().to_string();
    let active_snap_ref = ctrl
        .snapshot
        .snapshots
        .iter()
        .find(|s| s.id == active_snapshot_id);
    let active_bus_override_rows: Vec<SnapshotBusOverrideRow> =
        active_snap_ref.map_or_default(|snap| {
            snap.bus_overrides
                .iter()
                .map(|bo| SnapshotBusOverrideRow {
                    bus_id: bo.bus_id.clone().into(),
                    gain: bo
                        .gain
                        .map_or_else(|| "<missing>".to_string(), |g| g.to_string())
                        .into(),
                    filter_summary: controller::format_snapshot_filter_summary(&bo.filter).into(),
                    sends_summary: controller::format_snapshot_sends_summary(&bo.sends).into(),
                    summary: controller::format_snapshot_bus_override_summary(bo).into(),
                    selected: bo.bus_id == selected_snap_bus_id,
                    rtpc_count: bo.rtpc.len() as i32,
                })
                .collect()
        });
    let selected_send_target = ctrl.snapshot_form.send_target.trim().to_string();
    let active_send_rows: Vec<SnapshotSendOverrideRow> = active_snap_ref
        .and_then(|snap| {
            snap.bus_overrides
                .iter()
                .find(|bo| bo.bus_id == selected_snap_bus_id)
        })
        .map_or_default(|bo| {
            bo.sends
                .iter()
                .map(|(target, send_ov)| SnapshotSendOverrideRow {
                    target_bus: target.clone().into(),
                    value_display: controller::format_snapshot_send_value(*send_ov).into(),
                    selected: target == &selected_send_target,
                })
                .collect()
        });
    state.set_active_snapshot_id(active_snapshot_id.into());
    state.set_active_snapshot_bus_overrides(ModelRc::new(VecModel::from(active_bus_override_rows)));
    state.set_active_snapshot_bus_sends(ModelRc::new(VecModel::from(active_send_rows)));

    let active_event_id = ctrl.active_event_id().unwrap_or_default().to_string();
    let selected_action_index =
        if !active_event_id.is_empty() && ctrl.event_form.selected_event_id == active_event_id {
            ctrl.event_form.selected_action_index
        } else {
            None
        };
    let active_action_rows: Vec<EventActionRow> = ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == active_event_id)
        .map_or_default(|evt| {
            let total = evt.actions.len();
            evt.actions
                .iter()
                .enumerate()
                .map(|(idx, act)| EventActionRow {
                    index: idx as i32,
                    label: format!("#{}", idx + 1).into(),
                    summary: format_event_action_summary(act).into(),
                    selected: selected_action_index == Some(idx),
                    can_move_up: idx > 0,
                    can_move_down: idx + 1 < total,
                })
                .collect()
        });
    state.set_active_event_id(active_event_id.into());
    state.set_active_event_actions(ModelRc::new(VecModel::from(active_action_rows)));
    state.set_event_form_selected_action_index(selected_action_index.map_or(-1, |idx| idx as i32));

    let diag_rows: Vec<DiagnosticRow> = ctrl
        .diagnostics
        .iter()
        .map(|d| DiagnosticRow {
            severity: d.severity.clone().into(),
            code: d.code.clone().into(),
            entity_type: d.entity_type.clone().into(),
            entity_id: d.entity_id.clone().into(),
            field_path: d.field_path.clone().into(),
            message: d.message.clone().into(),
        })
        .collect();
    state.set_diagnostics(ModelRc::new(VecModel::from(diag_rows)));

    // Sync sorted available entity IDs and active existing IDs
    let avail_sounds = ctrl.available_sound_ids();
    let avail_sounds_len = avail_sounds.len();
    state.set_available_bus_ids(string_model(ctrl.available_bus_ids()));
    state.set_available_sound_ids(string_model(avail_sounds));
    state.set_available_bank_ids(string_model(ctrl.available_bank_ids()));
    state.set_available_snapshot_ids(string_model(ctrl.available_snapshot_ids()));
    state.set_available_event_ids(string_model(ctrl.available_event_ids()));
    state.set_available_rtpc_param_ids(string_model(ctrl.available_rtpc_param_ids()));

    state.set_active_bus_id(ctrl.active_bus_id().unwrap_or_default().into());
    state.set_active_sound_id(ctrl.active_sound_id().unwrap_or_default().into());
    state.set_active_bank_id(ctrl.active_bank_id().unwrap_or_default().into());
    state.set_active_rtpc_id(ctrl.active_rtpc_id().unwrap_or_default().into());

    // Sync active form fields
    state.set_bus_form_id(ctrl.bus_form.id.clone().into());
    state.set_bus_rename_input(ctrl.bus_rename_input.clone().into());
    state.set_bus_form_gain(ctrl.bus_form.gain.clone().into());
    state.set_bus_form_send_target(ctrl.bus_form.send_target.clone().into());
    state.set_bus_form_send_gain(ctrl.bus_form.send_gain.clone().into());
    state.set_bus_form_sidechain_enabled(ctrl.bus_form.sidechain_enabled);
    state.set_bus_form_filter_type_index(ctrl.bus_form.filter_type_index);
    state.set_bus_form_filter_frequency(ctrl.bus_form.filter_frequency.clone().into());
    state.set_bus_form_filter_q(ctrl.bus_form.filter_q.clone().into());
    state.set_bus_form_filter_reverb_time(ctrl.bus_form.filter_reverb_time.clone().into());
    state.set_bus_form_filter_reverb_decay(ctrl.bus_form.filter_reverb_decay.clone().into());

    state.set_sound_form_kind_index(ctrl.sound_form.kind_index);
    state.set_sound_form_deferred_notice(ctrl.selected_deferred_sound_notice().into());
    if let Some(kind) = ctrl.active_sound_kind() {
        state.set_sound_form_locked_kind_label(
            controller::format_sound_locked_kind_label(kind).into(),
        );
        state.set_sound_form_locked_kind_badge(
            controller::format_sound_locked_kind_badge(kind).into(),
        );
    } else {
        state.set_sound_form_locked_kind_label("".into());
        state.set_sound_form_locked_kind_badge("".into());
    }
    state.set_sound_form_id(ctrl.sound_form.id.clone().into());
    state.set_sound_rename_input(ctrl.sound_rename_input.clone().into());
    state.set_sound_form_bus_id(ctrl.sound_form.bus_id.clone().into());
    state.set_sound_form_source_path(ctrl.sound_form.source_path.clone().into());
    state.set_sound_form_stem(ctrl.sound_form.stem.clone().into());
    state.set_sound_form_bank_id(ctrl.sound_form.bank_id.clone().into());
    state.set_sound_form_priority_index(ctrl.sound_form.priority_index);
    state.set_sound_form_is_loop(ctrl.sound_form.is_loop);
    state.set_sound_form_chunk_loop(ctrl.sound_form.chunk_loop);
    state.set_sound_form_pitch_var(ctrl.sound_form.pitch_var.clone().into());
    state.set_sound_form_volume_var(ctrl.sound_form.volume_var.clone().into());
    state.set_sound_form_random_offset(ctrl.sound_form.random_offset.clone().into());
    state.set_sound_form_voice_priority(ctrl.sound_form.voice_priority.clone().into());
    state.set_sound_form_voice_virt_index(ctrl.sound_form.voice_virt_index);
    state.set_sound_form_tail(ctrl.sound_form.tail.clone().into());
    state.set_sound_form_has_panner(ctrl.sound_form.has_panner);
    state.set_sound_form_ducking_enabled(ctrl.sound_form.ducking_enabled);
    state.set_sound_form_ducking_targets(ctrl.sound_form.ducking_targets.clone().into());
    state.set_sound_form_ducking_intensity(ctrl.sound_form.ducking_intensity.clone().into());
    state.set_sound_form_spatial_mode_index(ctrl.sound_form.spatial_mode_index);
    state.set_sound_form_spatial_distance_model_index(ctrl.sound_form.spatial_distance_model_index);
    state.set_sound_form_spatial_panning_model_index(ctrl.sound_form.spatial_panning_model_index);
    state.set_sound_form_spatial_ref_distance(ctrl.sound_form.spatial_ref_distance.clone().into());
    state.set_sound_form_spatial_max_distance(ctrl.sound_form.spatial_max_distance.clone().into());
    state.set_sound_form_spatial_rolloff_factor(
        ctrl.sound_form.spatial_rolloff_factor.clone().into(),
    );

    state.set_sound_form_container_mode_index(ctrl.sound_form.container_mode_index);
    let container_total = ctrl.sound_form.container_sources.len();
    let container_source_rows: Vec<ContainerSourceRow> = ctrl
        .sound_form
        .container_sources
        .iter()
        .enumerate()
        .map(|(idx, item)| ContainerSourceRow {
            index: idx as i32,
            label: format!("#{}", idx + 1).into(),
            summary: controller::format_container_source_summary(item).into(),
            selected: ctrl.sound_form.container_selected_source_index == Some(idx),
            can_move_up: idx > 0,
            can_move_down: idx + 1 < container_total,
        })
        .collect();
    state.set_container_sources(ModelRc::new(VecModel::from(container_source_rows)));
    state.set_container_selected_source_index(
        ctrl.sound_form
            .container_selected_source_index
            .map_or(-1, |idx| idx as i32),
    );
    state.set_container_source_weight_draft(
        ctrl.sound_form.container_source_weight_draft.clone().into(),
    );
    state.set_sound_form_container_volume_min(ctrl.sound_form.container_volume_min.clone().into());
    state.set_sound_form_container_volume_max(ctrl.sound_form.container_volume_max.clone().into());
    state.set_sound_form_container_pitch_min(ctrl.sound_form.container_pitch_min.clone().into());
    state.set_sound_form_container_pitch_max(ctrl.sound_form.container_pitch_max.clone().into());

    let layered_total = ctrl.sound_form.layered_layers.len();
    let layered_layer_rows: Vec<LayeredLayerRow> = ctrl
        .sound_form
        .layered_layers
        .iter()
        .enumerate()
        .map(|(idx, layer)| LayeredLayerRow {
            index: idx as i32,
            label: format!("#{}", idx + 1).into(),
            summary: controller::format_layered_layer_summary(layer).into(),
            selected: ctrl.sound_form.layered_selected_layer_index == Some(idx),
            can_move_up: idx > 0,
            can_move_down: idx + 1 < layered_total,
        })
        .collect();
    state.set_layered_layers(ModelRc::new(VecModel::from(layered_layer_rows)));
    state.set_layered_selected_layer_index(
        ctrl.sound_form
            .layered_selected_layer_index
            .map_or(-1, |idx| idx as i32),
    );
    state.set_layered_delay_draft(ctrl.sound_form.layered_delay_draft.clone().into());
    state.set_layered_volume_draft(ctrl.sound_form.layered_volume_draft.clone().into());
    state.set_layered_rate_draft(ctrl.sound_form.layered_rate_draft.clone().into());

    state.set_sound_form_switch_group(ctrl.sound_form.switch_group.clone().into());
    let selected_switch_key = ctrl.sound_form.switch_selected_entry_key.as_deref();
    let switch_entry_rows: Vec<SwitchEntryRow> = ctrl
        .sound_form
        .switch_entries
        .iter()
        .map(|(k, target)| SwitchEntryRow {
            key: k.clone().into(),
            target_sound_id: target.clone().into(),
            selected: selected_switch_key == Some(k.as_str()),
        })
        .collect();
    state.set_switch_entries(ModelRc::new(VecModel::from(switch_entry_rows)));
    state.set_switch_selected_entry_key(
        ctrl.sound_form
            .switch_selected_entry_key
            .clone()
            .unwrap_or_default()
            .into(),
    );
    state.set_switch_entry_key_draft(ctrl.sound_form.switch_entry_key_draft.clone().into());
    state.set_sound_form_switch_hysteresis(ctrl.sound_form.switch_hysteresis.clone().into());

    let scatterer_total = ctrl.sound_form.scatterer_sources.len();
    let scatterer_source_rows: Vec<ScattererSourceRow> = ctrl
        .sound_form
        .scatterer_sources
        .iter()
        .enumerate()
        .map(|(idx, item)| ScattererSourceRow {
            index: idx as i32,
            label: format!("#{}", idx + 1).into(),
            summary: controller::format_container_source_summary(item).into(),
            selected: ctrl.sound_form.scatterer_selected_source_index == Some(idx),
            can_move_up: idx > 0,
            can_move_down: idx + 1 < scatterer_total,
        })
        .collect();
    state.set_scatterer_sources(ModelRc::new(VecModel::from(scatterer_source_rows)));
    state.set_scatterer_selected_source_index(
        ctrl.sound_form
            .scatterer_selected_source_index
            .map_or(-1, |idx| idx as i32),
    );
    state.set_scatterer_source_weight_draft(
        ctrl.sound_form.scatterer_source_weight_draft.clone().into(),
    );
    state.set_sound_form_scatterer_spawn_min(ctrl.sound_form.scatterer_spawn_min.clone().into());
    state.set_sound_form_scatterer_spawn_max(ctrl.sound_form.scatterer_spawn_max.clone().into());
    state.set_sound_form_scatterer_dist_min(ctrl.sound_form.scatterer_dist_min.clone().into());
    state.set_sound_form_scatterer_dist_max(ctrl.sound_form.scatterer_dist_max.clone().into());
    state.set_sound_form_scatterer_max_polyphony(
        ctrl.sound_form.scatterer_max_polyphony.clone().into(),
    );
    state.set_sound_form_scatterer_sync_enabled(ctrl.sound_form.scatterer_sync_enabled);
    state.set_sound_form_scatterer_sync_quantize_index(
        ctrl.sound_form.scatterer_sync_quantize_index,
    );
    state.set_sound_form_scatterer_sync_grid_division_index(
        ctrl.sound_form.scatterer_sync_grid_division_index,
    );
    state.set_sound_form_scatterer_sync_pulse_offset(
        ctrl.sound_form.scatterer_sync_pulse_offset.clone().into(),
    );

    state.set_smart_loop_bpm(ctrl.sound_form.smart_loop_bpm.clone().into());
    state.set_smart_loop_beats_per_bar(ctrl.sound_form.smart_loop_beats_per_bar.clone().into());
    state.set_smart_loop_crossfade(ctrl.sound_form.smart_loop_crossfade.clone().into());
    let timeline = ctrl.smart_loop_timeline_view();
    state.set_smart_loop_wav_sample_rate_note(timeline.sample_rate_note.into());
    state.set_smart_loop_timeline_summary(timeline.summary_label.into());
    state.set_smart_loop_timeline_end_label(timeline.end_label.into());
    state.set_smart_loop_timeline_lane_count(timeline.lane_count);
    let timeline_segments: Vec<SmartLoopTimelineSegment> = timeline
        .segments
        .into_iter()
        .map(|seg| SmartLoopTimelineSegment {
            region_id: seg.region_id.into(),
            label: seg.label.into(),
            start_pct: seg.start_pct,
            width_pct: seg.width_pct,
            pre_start_pct: seg.pre_start_pct,
            pre_width_pct: seg.pre_width_pct,
            has_pre_entry: seg.has_pre_entry,
            tail_width_pct: seg.tail_width_pct,
            has_tail: seg.has_tail,
            lane_index: seg.lane_index,
            color_index: seg.color_index,
            is_transition: seg.is_transition,
            selected: seg.selected,
        })
        .collect();
    state.set_smart_loop_timeline_segments(ModelRc::new(VecModel::from(timeline_segments)));
    let selected_sl_region = ctrl.sound_form.smart_loop_selected_region_id.as_deref();
    let sl_region_rows: Vec<SmartLoopRegionRow> = ctrl
        .sound_form
        .smart_loop_regions
        .iter()
        .map(|(id, region)| SmartLoopRegionRow {
            id: id.clone().into(),
            start_sample: region.start_sample.to_string().into(),
            end_sample: region.end_sample.to_string().into(),
            pre_entry: region.pre_entry.to_string().into(),
            tail: region.tail.to_string().into(),
            summary: controller::format_smart_loop_region_summary(region).into(),
            is_transition: ctrl.sound_form.smart_loop_transition_regions.contains(id),
            selected: selected_sl_region == Some(id.as_str()),
        })
        .collect();
    state.set_smart_loop_regions(ModelRc::new(VecModel::from(sl_region_rows)));
    state.set_smart_loop_selected_region_id(
        ctrl.sound_form
            .smart_loop_selected_region_id
            .clone()
            .unwrap_or_default()
            .into(),
    );
    state.set_smart_loop_can_rename_region(ctrl.smart_loop_can_rename_selected_region());
    state.set_smart_loop_region_id_draft(ctrl.sound_form.smart_loop_region_id_draft.clone().into());
    state.set_smart_loop_region_start_draft(
        ctrl.sound_form.smart_loop_region_start_draft.clone().into(),
    );
    state.set_smart_loop_region_end_draft(
        ctrl.sound_form.smart_loop_region_end_draft.clone().into(),
    );
    state.set_smart_loop_region_pre_entry_draft(
        ctrl.sound_form
            .smart_loop_region_pre_entry_draft
            .clone()
            .into(),
    );
    state.set_smart_loop_region_tail_draft(
        ctrl.sound_form.smart_loop_region_tail_draft.clone().into(),
    );
    state.set_smart_loop_region_is_transition_draft(
        ctrl.sound_form.smart_loop_region_is_transition_draft,
    );
    state.set_smart_loop_region_rename_input(
        ctrl.sound_form
            .smart_loop_region_rename_input
            .clone()
            .into(),
    );
    let sl_magnet_total = ctrl.sound_form.smart_loop_magnets.len();
    let sl_magnet_rows: Vec<SmartLoopMagnetRow> = ctrl
        .sound_form
        .smart_loop_magnets
        .iter()
        .enumerate()
        .map(|(idx, mag)| SmartLoopMagnetRow {
            index: idx as i32,
            label: format!("#{}", idx + 1).into(),
            summary: controller::format_smart_loop_magnet_summary(mag).into(),
            selected: ctrl.sound_form.smart_loop_selected_magnet_index == Some(idx),
            can_move_up: idx > 0,
            can_move_down: idx + 1 < sl_magnet_total,
        })
        .collect();
    state.set_smart_loop_magnets(ModelRc::new(VecModel::from(sl_magnet_rows)));
    state.set_smart_loop_selected_magnet_index(
        ctrl.sound_form
            .smart_loop_selected_magnet_index
            .map_or(-1, |idx| idx as i32),
    );
    state.set_smart_loop_magnet_quantize_index(ctrl.sound_form.smart_loop_magnet_quantize_index);
    state.set_smart_loop_magnet_grid_division_index(
        ctrl.sound_form.smart_loop_magnet_grid_division_index,
    );
    state.set_smart_loop_magnet_pulse_offset_draft(
        ctrl.sound_form
            .smart_loop_magnet_pulse_offset_draft
            .clone()
            .into(),
    );
    state.set_smart_loop_magnet_cond_param_draft(
        ctrl.sound_form
            .smart_loop_magnet_cond_param_draft
            .clone()
            .into(),
    );
    state.set_smart_loop_magnet_cond_operator_index(
        ctrl.sound_form.smart_loop_magnet_cond_operator_index,
    );
    state.set_smart_loop_magnet_cond_value_draft(
        ctrl.sound_form
            .smart_loop_magnet_cond_value_draft
            .clone()
            .into(),
    );
    state.set_smart_loop_magnet_cond_hysteresis_draft(
        ctrl.sound_form
            .smart_loop_magnet_cond_hysteresis_draft
            .clone()
            .into(),
    );
    state.set_smart_loop_magnet_crossfade_draft(
        ctrl.sound_form
            .smart_loop_magnet_crossfade_draft
            .clone()
            .into(),
    );
    state.set_smart_loop_magnet_tail_draft(
        ctrl.sound_form.smart_loop_magnet_tail_draft.clone().into(),
    );
    state.set_smart_loop_magnet_offset_mode_index(
        ctrl.sound_form.smart_loop_magnet_offset_mode_index,
    );

    state.set_bank_form_id(ctrl.bank_form.id.clone().into());
    state.set_bank_rename_input(ctrl.bank_rename_input.clone().into());
    state.set_bank_form_sounds(ctrl.bank_form.sounds.clone().into());

    state.set_snap_form_id(ctrl.snapshot_form.id.clone().into());
    state.set_snap_rename_input(ctrl.snapshot_rename_input.clone().into());
    state.set_snap_form_bus_id(ctrl.snapshot_form.bus_id.clone().into());
    state.set_snap_form_gain(ctrl.snapshot_form.gain.clone().into());
    state.set_snap_form_filter_type_index(ctrl.snapshot_form.filter_type_index);
    state.set_snap_form_filter_frequency(ctrl.snapshot_form.filter_frequency.clone().into());
    state.set_snap_form_filter_q(ctrl.snapshot_form.filter_q.clone().into());
    state.set_snap_form_filter_reverb_time(ctrl.snapshot_form.filter_reverb_time.clone().into());
    state.set_snap_form_filter_reverb_decay(ctrl.snapshot_form.filter_reverb_decay.clone().into());
    state.set_snap_form_send_target(ctrl.snapshot_form.send_target.clone().into());
    state.set_snap_form_send_mode_index(ctrl.snapshot_form.send_mode_index);
    state.set_snap_form_send_multiplier(ctrl.snapshot_form.send_multiplier.clone().into());

    state.set_event_form_id(ctrl.event_form.id.clone().into());
    state.set_event_rename_input(ctrl.event_rename_input.clone().into());
    state.set_event_form_deferred_notice(ctrl.selected_deferred_event_action_notice().into());
    state.set_event_form_action_index(ctrl.event_form.action_index);
    state.set_event_form_target(ctrl.event_form.target.clone().into());
    state.set_event_form_allow_tail(ctrl.event_form.allow_tail);
    state.set_event_form_fade_out(ctrl.event_form.fade_out.clone().into());
    state.set_event_form_snapshot_name(ctrl.event_form.snapshot_name.clone().into());
    state.set_event_form_modifier_id(ctrl.event_form.modifier_id.clone().into());
    state.set_event_form_priority(ctrl.event_form.priority.clone().into());
    state.set_event_form_target_tags(ctrl.event_form.target_tags.clone().into());
    state.set_event_form_stop_active_voices_index(ctrl.event_form.stop_active_voices_index);
    state.set_event_form_delay(ctrl.event_form.delay.clone().into());
    state.set_event_form_probability(ctrl.event_form.probability.clone().into());
    state.set_event_form_tags(ctrl.event_form.tags.clone().into());
    state.set_event_form_rtpc_param(ctrl.event_form.rtpc_param.clone().into());
    state.set_event_form_rtpc_value(ctrl.event_form.rtpc_value.clone().into());
    state.set_event_form_condition_enabled(ctrl.event_form.condition_enabled);
    state.set_event_form_condition_param(ctrl.event_form.condition_param.clone().into());
    state.set_event_form_condition_operator_index(ctrl.event_form.condition_operator_index);
    state.set_event_form_condition_value(ctrl.event_form.condition_value.clone().into());
    state.set_event_form_condition_hysteresis(ctrl.event_form.condition_hysteresis.clone().into());
    state.set_event_mt_quantize_index(ctrl.event_form.mt_quantize_index);
    state.set_event_mt_grid_division_index(ctrl.event_form.mt_grid_division_index);
    state.set_event_mt_pulse_offset(ctrl.event_form.mt_pulse_offset.clone().into());
    state.set_event_mt_quantize_interval(ctrl.event_form.mt_quantize_interval.clone().into());
    state.set_event_mt_crossfade_duration(ctrl.event_form.mt_crossfade_duration.clone().into());
    state.set_event_mt_tail_duration(ctrl.event_form.mt_tail_duration.clone().into());
    state.set_event_mt_interruptable_index(ctrl.event_form.mt_interruptable_index);
    state
        .set_event_mt_interruptable_quirk(ctrl.event_music_transition_interruptable_quirk_active());
    state.set_event_mt_offset_mode_index(ctrl.event_form.mt_offset_mode_index);
    state.set_event_mt_blend_mode_index(ctrl.event_form.mt_blend_mode_index);
    state.set_event_stinger_quantize_index(ctrl.event_form.stinger_quantize_index);
    state.set_event_stinger_grid_division_index(ctrl.event_form.stinger_grid_division_index);
    state.set_event_stinger_pulse_offset(ctrl.event_form.stinger_pulse_offset.clone().into());

    // Sync Interactive Music FSM state (options before index)
    let fsm_enabled = ctrl.music_fsm_enabled();
    state.set_music_fsm_enabled(fsm_enabled);
    let fsm_state_count = ctrl
        .snapshot
        .music_fsm
        .as_ref()
        .map_or(0, |fsm| fsm.states.len() as i32);
    let fsm_global_edge_count = ctrl
        .snapshot
        .music_fsm
        .as_ref()
        .map_or(0, |fsm| fsm.global_edges.len() as i32);
    state.set_music_fsm_state_count(fsm_state_count);
    state.set_music_fsm_global_edge_count(fsm_global_edge_count);
    let fsm_init_picker = ctrl.music_fsm_initial_state_picker();
    state.set_music_fsm_initial_state_options(string_model(fsm_init_picker.options));
    state.set_music_fsm_initial_state_index(fsm_init_picker.selected_index);
    state.set_music_fsm_initial_state_missing(fsm_init_picker.is_missing);
    let fsm_cards: Vec<MusicFsmStateCard> = ctrl
        .music_fsm_state_cards()
        .into_iter()
        .map(|card| MusicFsmStateCard {
            id: card.id.into(),
            is_initial: card.is_initial,
            sound_id: card.sound_id.into(),
            sequencer_region: card.sequencer_region.into(),
            active_snapshot: card.active_snapshot.into(),
            edge_count: card.edge_count,
            edges_summary: card.edges_summary.into(),
            selected: card.selected,
        })
        .collect();
    state.set_music_fsm_state_cards(ModelRc::new(VecModel::from(fsm_cards)));
    state.set_music_fsm_global_edge_chips(string_model(ctrl.music_fsm_global_edge_chips()));
    state.set_active_music_state_id(ctrl.active_music_state_id().unwrap_or_default().into());
    state.set_music_state_rename_input(ctrl.music_state_rename_input.clone().into());
    state.set_music_fsm_state_id(ctrl.music_fsm_form.state_id.clone().into());
    let fsm_sound_picker = ctrl.music_fsm_state_sound_picker();
    state.set_music_fsm_state_sound_options(string_model(fsm_sound_picker.options));
    state.set_music_fsm_state_sound_index(fsm_sound_picker.selected_index);
    state.set_music_fsm_state_sound_missing(fsm_sound_picker.is_missing);
    let fsm_region_picker = ctrl.music_fsm_state_region_picker();
    state.set_music_fsm_state_region_options(string_model(fsm_region_picker.options));
    state.set_music_fsm_state_region_index(fsm_region_picker.selected_index);
    state.set_music_fsm_state_region_missing(fsm_region_picker.is_missing);
    let fsm_snap_picker = ctrl.music_fsm_state_snapshot_picker();
    state.set_music_fsm_state_snapshot_options(string_model(fsm_snap_picker.options));
    state.set_music_fsm_state_snapshot_index(fsm_snap_picker.selected_index);
    state.set_music_fsm_state_snapshot_missing(fsm_snap_picker.is_missing);
    state.set_music_fsm_edge_scope(ctrl.music_fsm_form.edge_scope);
    let fsm_edge_rows: Vec<MusicFsmEdgeRow> = ctrl
        .music_fsm_active_edge_rows()
        .into_iter()
        .map(|row| MusicFsmEdgeRow {
            index: row.index,
            label: row.label.into(),
            summary: row.summary.into(),
            selected: row.selected,
            can_move_up: row.can_move_up,
            can_move_down: row.can_move_down,
        })
        .collect();
    state.set_music_fsm_edges(ModelRc::new(VecModel::from(fsm_edge_rows)));
    state.set_music_fsm_selected_edge_index(
        ctrl.music_fsm_form
            .selected_edge_index
            .map_or(-1, |idx| idx as i32),
    );
    let fsm_edge_target_picker = ctrl.music_fsm_edge_target_state_picker();
    state.set_music_fsm_edge_target_options(string_model(fsm_edge_target_picker.options));
    state.set_music_fsm_edge_target_index(fsm_edge_target_picker.selected_index);
    state.set_music_fsm_edge_target_missing(fsm_edge_target_picker.is_missing);
    state.set_music_fsm_edge_sync_rule_index(ctrl.music_fsm_form.edge_sync_rule_index);
    state.set_music_fsm_edge_sync_grid_division_index(
        ctrl.music_fsm_form.edge_sync_grid_division_index,
    );
    state.set_music_fsm_edge_sync_pulse_offset(
        ctrl.music_fsm_form.edge_sync_pulse_offset.clone().into(),
    );
    let fsm_edge_tr_picker = ctrl.music_fsm_edge_transition_region_picker();
    state.set_music_fsm_edge_transition_options(string_model(fsm_edge_tr_picker.options));
    state.set_music_fsm_edge_transition_index(fsm_edge_tr_picker.selected_index);
    state.set_music_fsm_edge_transition_missing(fsm_edge_tr_picker.is_missing);
    state.set_music_fsm_edge_no_transition_hint(ctrl.music_fsm_edge_no_transition_hint().into());
    let fsm_edge_stinger_picker = ctrl.music_fsm_edge_stinger_picker();
    state.set_music_fsm_edge_stinger_options(string_model(fsm_edge_stinger_picker.options));
    state.set_music_fsm_edge_stinger_index(fsm_edge_stinger_picker.selected_index);
    state.set_music_fsm_edge_stinger_missing(fsm_edge_stinger_picker.is_missing);
    state.set_music_fsm_edge_crossfade(ctrl.music_fsm_form.edge_crossfade_duration.clone().into());
    state.set_music_fsm_edge_interruptable(ctrl.music_fsm_form.edge_interruptable);
    let fsm_cond_rows: Vec<MusicFsmConditionRow> = ctrl
        .music_fsm_condition_rows()
        .into_iter()
        .map(|row| MusicFsmConditionRow {
            index: row.index,
            label: row.label.into(),
            summary: row.summary.into(),
            selected: row.selected,
        })
        .collect();
    state.set_music_fsm_edge_conditions(ModelRc::new(VecModel::from(fsm_cond_rows)));
    state.set_music_fsm_selected_condition_index(
        ctrl.music_fsm_form
            .selected_condition_index
            .map_or(-1, |idx| idx as i32),
    );
    state.set_music_fsm_cond_param_draft(ctrl.music_fsm_form.cond_param_draft.clone().into());
    let fsm_cond_param_picker = ctrl.music_fsm_cond_param_picker();
    state.set_music_fsm_cond_param_options(string_model(fsm_cond_param_picker.options));
    state.set_music_fsm_cond_param_index(fsm_cond_param_picker.selected_index);
    state.set_music_fsm_cond_param_missing(fsm_cond_param_picker.is_missing);
    state.set_music_fsm_cond_operator_index(ctrl.music_fsm_form.cond_operator_index);
    state.set_music_fsm_cond_value_draft(ctrl.music_fsm_form.cond_value_draft.clone().into());
    state.set_music_fsm_cond_hysteresis_draft(
        ctrl.music_fsm_form.cond_hysteresis_draft.clone().into(),
    );

    state.set_rtpc_form_id(ctrl.rtpc_form.id.clone().into());
    state.set_rtpc_rename_input(ctrl.rtpc_rename_input.clone().into());
    state.set_rtpc_form_default_value(ctrl.rtpc_form.default_value.clone().into());
    state.set_rtpc_form_attack(ctrl.rtpc_form.attack.clone().into());
    state.set_rtpc_form_release(ctrl.rtpc_form.release.clone().into());

    sync_rtpc_context_to_ui(ui, ctrl, RtpcEditorContext::Bus);
    sync_rtpc_context_to_ui(ui, ctrl, RtpcEditorContext::SnapshotBus);
    sync_rtpc_context_to_ui(ui, ctrl, RtpcEditorContext::Sound);
    state.set_rtpc_layout_sync_tick(state.get_rtpc_layout_sync_tick().wrapping_add(1));

    state.set_asset_form_stem(ctrl.asset_form.stem.clone().into());
    state.set_asset_form_source_path(ctrl.asset_form.source_path.clone().into());
    state.set_batch_import_auto_create_sounds(ctrl.batch_import.auto_create_sounds);

    // Sync Reference Picker options, indices, and missing-reference flags (options before index)
    let bus_send_picker = ctrl.bus_send_target_picker();
    state.set_bus_send_target_options(string_model(bus_send_picker.options));
    state.set_bus_send_target_index(bus_send_picker.selected_index);
    state.set_bus_send_target_missing(bus_send_picker.is_missing);

    let sound_bus_picker = ctrl.sound_bus_id_picker();
    state.set_sound_bus_id_options(string_model(sound_bus_picker.options));
    state.set_sound_bus_id_index(sound_bus_picker.selected_index);
    state.set_sound_bus_id_missing(sound_bus_picker.is_missing);

    let sound_bank_picker = ctrl.sound_bank_id_picker();
    state.set_sound_bank_id_options(string_model(sound_bank_picker.options));
    state.set_sound_bank_id_index(sound_bank_picker.selected_index);
    state.set_sound_bank_id_missing(sound_bank_picker.is_missing);

    let sound_tail_picker = ctrl.sound_tail_picker();
    state.set_sound_tail_options(string_model(sound_tail_picker.options));
    state.set_sound_tail_index(sound_tail_picker.selected_index);
    state.set_sound_tail_missing(sound_tail_picker.is_missing);

    let container_source_picker = ctrl.container_source_id_picker();
    state.set_container_source_id_options(string_model(container_source_picker.options));
    state.set_container_source_id_index(container_source_picker.selected_index);
    state.set_container_source_id_missing(container_source_picker.is_missing);

    let layered_src_picker = ctrl.layered_layer_src_picker();
    state.set_layered_src_options(string_model(layered_src_picker.options));
    state.set_layered_src_index(layered_src_picker.selected_index);
    state.set_layered_src_missing(layered_src_picker.is_missing);

    let switch_group_picker = ctrl.switch_group_picker();
    state.set_switch_group_options(string_model(switch_group_picker.options));
    state.set_switch_group_index(switch_group_picker.selected_index);
    state.set_switch_group_missing(switch_group_picker.is_missing);

    let switch_default_picker = ctrl.switch_default_picker();
    state.set_switch_default_options(string_model(switch_default_picker.options));
    state.set_switch_default_index(switch_default_picker.selected_index);
    state.set_switch_default_missing(switch_default_picker.is_missing);

    let switch_entry_target_picker = ctrl.switch_entry_target_picker();
    state.set_switch_entry_target_options(string_model(switch_entry_target_picker.options));
    state.set_switch_entry_target_index(switch_entry_target_picker.selected_index);
    state.set_switch_entry_target_missing(switch_entry_target_picker.is_missing);

    let scatterer_source_picker = ctrl.scatterer_source_id_picker();
    state.set_scatterer_source_id_options(string_model(scatterer_source_picker.options));
    state.set_scatterer_source_id_index(scatterer_source_picker.selected_index);
    state.set_scatterer_source_id_missing(scatterer_source_picker.is_missing);

    let scatterer_sync_ref_picker = ctrl.scatterer_sync_reference_track_picker();
    state.set_scatterer_sync_ref_options(string_model(scatterer_sync_ref_picker.options));
    state.set_scatterer_sync_ref_index(scatterer_sync_ref_picker.selected_index);
    state.set_scatterer_sync_ref_missing(scatterer_sync_ref_picker.is_missing);

    let sl_mag_region_picker = ctrl.smart_loop_magnet_region_picker();
    state.set_smart_loop_magnet_region_options(string_model(sl_mag_region_picker.options));
    state.set_smart_loop_magnet_region_index(sl_mag_region_picker.selected_index);
    state.set_smart_loop_magnet_region_missing(sl_mag_region_picker.is_missing);

    let sl_mag_target_picker = ctrl.smart_loop_magnet_target_region_picker();
    state.set_smart_loop_magnet_target_options(string_model(sl_mag_target_picker.options));
    state.set_smart_loop_magnet_target_index(sl_mag_target_picker.selected_index);
    state.set_smart_loop_magnet_target_missing(sl_mag_target_picker.is_missing);

    let sl_mag_trans_picker = ctrl.smart_loop_magnet_transition_region_picker();
    state.set_smart_loop_magnet_transition_options(string_model(sl_mag_trans_picker.options));
    state.set_smart_loop_magnet_transition_index(sl_mag_trans_picker.selected_index);
    state.set_smart_loop_magnet_transition_missing(sl_mag_trans_picker.is_missing);
    state.set_smart_loop_magnet_no_transition_hint(
        ctrl.smart_loop_magnet_no_transition_hint().into(),
    );

    let sl_mag_cond_picker = ctrl.smart_loop_magnet_cond_param_picker();
    state.set_smart_loop_magnet_cond_param_options(string_model(sl_mag_cond_picker.options));
    state.set_smart_loop_magnet_cond_param_index(sl_mag_cond_picker.selected_index);
    state.set_smart_loop_magnet_cond_param_missing(sl_mag_cond_picker.is_missing);

    let snap_bus_picker = ctrl.snapshot_bus_id_picker();
    state.set_snap_bus_id_options(string_model(snap_bus_picker.options));
    state.set_snap_bus_id_index(snap_bus_picker.selected_index);
    state.set_snap_bus_id_missing(snap_bus_picker.is_missing);

    let snap_send_picker = ctrl.snapshot_send_target_picker();
    state.set_snap_send_target_options(string_model(snap_send_picker.options));
    state.set_snap_send_target_index(snap_send_picker.selected_index);
    state.set_snap_send_target_missing(snap_send_picker.is_missing);

    let event_target_picker = ctrl.event_target_picker();
    state.set_event_target_options(string_model(event_target_picker.options));
    state.set_event_target_index(event_target_picker.selected_index);
    state.set_event_target_missing(event_target_picker.is_missing);

    let event_snapshot_picker = ctrl.event_snapshot_name_picker();
    state.set_event_snapshot_options(string_model(event_snapshot_picker.options));
    state.set_event_snapshot_index(event_snapshot_picker.selected_index);
    state.set_event_snapshot_missing(event_snapshot_picker.is_missing);

    let event_rtpc_picker = ctrl.event_rtpc_param_picker();
    state.set_event_rtpc_param_options(string_model(event_rtpc_picker.options));
    state.set_event_rtpc_param_index(event_rtpc_picker.selected_index);
    state.set_event_rtpc_param_missing(event_rtpc_picker.is_missing);

    let event_condition_picker = ctrl.event_condition_param_picker();
    state.set_event_condition_param_options(string_model(event_condition_picker.options));
    state.set_event_condition_param_index(event_condition_picker.selected_index);
    state.set_event_condition_param_missing(event_condition_picker.is_missing);

    let event_start_reg_picker = ctrl.event_start_region_picker();
    state.set_event_start_region_options(string_model(event_start_reg_picker.options));
    state.set_event_start_region_index(event_start_reg_picker.selected_index);
    state.set_event_start_region_missing(event_start_reg_picker.is_missing);

    let event_target_reg_picker = ctrl.event_target_region_picker();
    state.set_event_target_region_options(string_model(event_target_reg_picker.options));
    state.set_event_target_region_index(event_target_reg_picker.selected_index);
    state.set_event_target_region_missing(event_target_reg_picker.is_missing);

    let event_trans_reg_picker = ctrl.event_transition_region_picker();
    state.set_event_transition_region_options(string_model(event_trans_reg_picker.options));
    state.set_event_transition_region_index(event_trans_reg_picker.selected_index);
    state.set_event_transition_region_missing(event_trans_reg_picker.is_missing);
    state.set_event_music_transition_no_transition_hint(
        ctrl.event_music_transition_no_transition_hint().into(),
    );

    let event_stinger_ref_picker = ctrl.event_stinger_ref_track_picker();
    state.set_event_stinger_ref_track_options(string_model(event_stinger_ref_picker.options));
    state.set_event_stinger_ref_track_index(event_stinger_ref_picker.selected_index);
    state.set_event_stinger_ref_track_missing(event_stinger_ref_picker.is_missing);

    let batch_bus_picker = ctrl.batch_import_bus_id_picker();
    state.set_batch_import_bus_id_options(string_model(batch_bus_picker.options));
    state.set_batch_import_bus_id_index(batch_bus_picker.selected_index);
    state.set_batch_import_bus_id_missing(batch_bus_picker.is_missing);

    let batch_bank_picker = ctrl.batch_import_bank_id_picker();
    state.set_batch_import_bank_id_options(string_model(batch_bank_picker.options));
    state.set_batch_import_bank_id_index(batch_bank_picker.selected_index);
    state.set_batch_import_bank_id_missing(batch_bank_picker.is_missing);

    let ducking_bus_opts = ctrl.ducking_bus_picker_options();
    let ducking_bus_len = ducking_bus_opts.len();
    state.set_sound_ducking_bus_picker_options(string_model(ducking_bus_opts));
    let cur_duck_idx = state.get_sound_ducking_bus_picker_index();
    if ducking_bus_len == 0 || cur_duck_idx < 0 || cur_duck_idx as usize >= ducking_bus_len {
        state.set_sound_ducking_bus_picker_index(0);
    }

    let cur_bank_snd_idx = state.get_bank_sound_picker_index();
    if avail_sounds_len == 0
        || cur_bank_snd_idx < 0
        || cur_bank_snd_idx as usize >= avail_sounds_len
    {
        state.set_bank_sound_picker_index(0);
    }

    state.set_packaging_mode_index(ctrl.packaging_mode_index);
    state.set_export_output_dir(ctrl.export_output_dir_input.clone().into());
    state.set_asset_base_url(ctrl.asset_base_url_input.clone().into());
    state.set_emit_cli_handoff(ctrl.emit_cli_handoff);
    state.set_emit_bank_id(ctrl.emit_bank_id);
    state.set_emit_registry_augmentation(ctrl.emit_registry_augmentation);
    state.set_export_ram_quota_mb(ctrl.ram_quota_mb_input.clone().into());
    state.set_export_global_voice_limit(ctrl.global_voice_limit_input.clone().into());
    state.set_export_seed(ctrl.seed_input.clone().into());
    state.set_sequencer_ppqn_index(ctrl.sequencer_ppqn_index);
    state.set_sequencer_is_configured(ctrl.snapshot.sequencer.is_some());
    state.set_export_preview_title(ctrl.export_preview_title.clone().into());
    let preview_lines: Vec<SharedString> = ctrl
        .export_preview_lines
        .iter()
        .map(|s| s.clone().into())
        .collect();
    state.set_export_preview_lines(ModelRc::new(VecModel::from(preview_lines)));

    sync_audition_controls_to_ui(ui, ctrl);
    let _ = sync_audition_only_to_ui(ui, ctrl);

    let next_focus_state = UiStructuralFocusState::from_app_state(&state);
    if should_restore_shortcut_focus(&prev_focus_state, &next_focus_state) {
        ui.invoke_focus_shortcuts();
    }
}

fn pull_forms_from_ui(ui: &MainWindow, ctrl: &mut DesktopController) {
    let state = ui.global::<AppState>();
    ctrl.project_path_input = state.get_project_path_input().into();
    ctrl.project_name_input = state.get_project_name().into();
    ctrl.target_console_version_input = state.get_target_console_version().into();
    ctrl.target_console_commit_input = state.get_target_console_commit().into();
    ctrl.source_wav_dir_input = state.get_source_wav_dir().into();

    ctrl.bus_form.id = state.get_bus_form_id().into();
    ctrl.bus_rename_input = state.get_bus_rename_input().into();
    ctrl.bus_form.gain = state.get_bus_form_gain().into();
    ctrl.bus_form.send_target = state.get_bus_form_send_target().into();
    ctrl.bus_form.send_gain = state.get_bus_form_send_gain().into();
    ctrl.bus_form.sidechain_enabled = state.get_bus_form_sidechain_enabled();
    ctrl.bus_form.filter_type_index = state.get_bus_form_filter_type_index();
    ctrl.bus_form.filter_frequency = state.get_bus_form_filter_frequency().into();
    ctrl.bus_form.filter_q = state.get_bus_form_filter_q().into();
    ctrl.bus_form.filter_reverb_time = state.get_bus_form_filter_reverb_time().into();
    ctrl.bus_form.filter_reverb_decay = state.get_bus_form_filter_reverb_decay().into();

    ctrl.sound_form.id = state.get_sound_form_id().into();
    ctrl.sound_rename_input = state.get_sound_rename_input().into();
    ctrl.sound_form.bus_id = state.get_sound_form_bus_id().into();
    ctrl.sound_form.source_path = state.get_sound_form_source_path().into();
    ctrl.sound_form.stem = state.get_sound_form_stem().into();
    ctrl.sound_form.bank_id = state.get_sound_form_bank_id().into();
    ctrl.sound_form.priority_index = state.get_sound_form_priority_index();
    ctrl.sound_form.is_loop = state.get_sound_form_is_loop();
    ctrl.sound_form.chunk_loop = state.get_sound_form_chunk_loop();
    ctrl.sound_form.pitch_var = state.get_sound_form_pitch_var().into();
    ctrl.sound_form.volume_var = state.get_sound_form_volume_var().into();
    ctrl.sound_form.random_offset = state.get_sound_form_random_offset().into();
    ctrl.sound_form.voice_priority = state.get_sound_form_voice_priority().into();
    ctrl.sound_form.voice_virt_index = state.get_sound_form_voice_virt_index();
    ctrl.sound_form.tail = state.get_sound_form_tail().into();
    ctrl.sound_form.has_panner = state.get_sound_form_has_panner();
    ctrl.sound_form.ducking_enabled = state.get_sound_form_ducking_enabled();
    ctrl.sound_form.ducking_targets = state.get_sound_form_ducking_targets().into();
    ctrl.sound_form.ducking_intensity = state.get_sound_form_ducking_intensity().into();
    ctrl.sound_form.spatial_mode_index = state.get_sound_form_spatial_mode_index();
    ctrl.sound_form.spatial_distance_model_index =
        state.get_sound_form_spatial_distance_model_index();
    ctrl.sound_form.spatial_panning_model_index =
        state.get_sound_form_spatial_panning_model_index();
    ctrl.sound_form.spatial_ref_distance = state.get_sound_form_spatial_ref_distance().into();
    ctrl.sound_form.spatial_max_distance = state.get_sound_form_spatial_max_distance().into();
    ctrl.sound_form.spatial_rolloff_factor = state.get_sound_form_spatial_rolloff_factor().into();

    ctrl.sound_form.container_mode_index = state.get_sound_form_container_mode_index();
    ctrl.sound_form.container_source_weight_draft =
        state.get_container_source_weight_draft().into();
    ctrl.sound_form.container_volume_min = state.get_sound_form_container_volume_min().into();
    ctrl.sound_form.container_volume_max = state.get_sound_form_container_volume_max().into();
    ctrl.sound_form.container_pitch_min = state.get_sound_form_container_pitch_min().into();
    ctrl.sound_form.container_pitch_max = state.get_sound_form_container_pitch_max().into();

    ctrl.sound_form.layered_delay_draft = state.get_layered_delay_draft().into();
    ctrl.sound_form.layered_volume_draft = state.get_layered_volume_draft().into();
    ctrl.sound_form.layered_rate_draft = state.get_layered_rate_draft().into();

    ctrl.sound_form.switch_group = state.get_sound_form_switch_group().into();
    ctrl.sound_form.switch_entry_key_draft = state.get_switch_entry_key_draft().into();
    ctrl.sound_form.switch_hysteresis = state.get_sound_form_switch_hysteresis().into();

    ctrl.sound_form.scatterer_source_weight_draft =
        state.get_scatterer_source_weight_draft().into();
    ctrl.sound_form.scatterer_spawn_min = state.get_sound_form_scatterer_spawn_min().into();
    ctrl.sound_form.scatterer_spawn_max = state.get_sound_form_scatterer_spawn_max().into();
    ctrl.sound_form.scatterer_dist_min = state.get_sound_form_scatterer_dist_min().into();
    ctrl.sound_form.scatterer_dist_max = state.get_sound_form_scatterer_dist_max().into();
    ctrl.sound_form.scatterer_max_polyphony = state.get_sound_form_scatterer_max_polyphony().into();
    ctrl.sound_form.scatterer_sync_enabled = state.get_sound_form_scatterer_sync_enabled();
    ctrl.sound_form.scatterer_sync_quantize_index =
        state.get_sound_form_scatterer_sync_quantize_index();
    ctrl.sound_form.scatterer_sync_grid_division_index =
        state.get_sound_form_scatterer_sync_grid_division_index();
    ctrl.sound_form.scatterer_sync_pulse_offset =
        state.get_sound_form_scatterer_sync_pulse_offset().into();

    ctrl.sound_form.smart_loop_bpm = state.get_smart_loop_bpm().into();
    ctrl.sound_form.smart_loop_beats_per_bar = state.get_smart_loop_beats_per_bar().into();
    ctrl.sound_form.smart_loop_crossfade = state.get_smart_loop_crossfade().into();
    ctrl.sound_form.smart_loop_region_id_draft = state.get_smart_loop_region_id_draft().into();
    ctrl.sound_form.smart_loop_region_start_draft =
        state.get_smart_loop_region_start_draft().into();
    ctrl.sound_form.smart_loop_region_end_draft = state.get_smart_loop_region_end_draft().into();
    ctrl.sound_form.smart_loop_region_pre_entry_draft =
        state.get_smart_loop_region_pre_entry_draft().into();
    ctrl.sound_form.smart_loop_region_tail_draft = state.get_smart_loop_region_tail_draft().into();
    ctrl.sound_form.smart_loop_region_is_transition_draft =
        state.get_smart_loop_region_is_transition_draft();
    ctrl.sound_form.smart_loop_region_rename_input =
        state.get_smart_loop_region_rename_input().into();
    ctrl.sound_form.smart_loop_magnet_quantize_index = state.get_smart_loop_magnet_quantize_index();
    ctrl.sound_form.smart_loop_magnet_grid_division_index =
        state.get_smart_loop_magnet_grid_division_index();
    ctrl.sound_form.smart_loop_magnet_pulse_offset_draft =
        state.get_smart_loop_magnet_pulse_offset_draft().into();
    if ctrl.snapshot.rtpc_params.is_empty() {
        ctrl.sound_form.smart_loop_magnet_cond_param_draft =
            state.get_smart_loop_magnet_cond_param_draft().into();
    }
    ctrl.sound_form.smart_loop_magnet_cond_operator_index =
        state.get_smart_loop_magnet_cond_operator_index();
    ctrl.sound_form.smart_loop_magnet_cond_value_draft =
        state.get_smart_loop_magnet_cond_value_draft().into();
    ctrl.sound_form.smart_loop_magnet_cond_hysteresis_draft =
        state.get_smart_loop_magnet_cond_hysteresis_draft().into();
    ctrl.sound_form.smart_loop_magnet_crossfade_draft =
        state.get_smart_loop_magnet_crossfade_draft().into();
    ctrl.sound_form.smart_loop_magnet_tail_draft = state.get_smart_loop_magnet_tail_draft().into();
    ctrl.sound_form.smart_loop_magnet_offset_mode_index =
        state.get_smart_loop_magnet_offset_mode_index();

    ctrl.bank_form.id = state.get_bank_form_id().into();
    ctrl.bank_rename_input = state.get_bank_rename_input().into();
    ctrl.bank_form.sounds = state.get_bank_form_sounds().into();

    ctrl.snapshot_form.id = state.get_snap_form_id().into();
    ctrl.snapshot_rename_input = state.get_snap_rename_input().into();
    ctrl.snapshot_form.bus_id = state.get_snap_form_bus_id().into();
    ctrl.snapshot_form.gain = state.get_snap_form_gain().into();
    ctrl.snapshot_form.filter_type_index = state.get_snap_form_filter_type_index();
    ctrl.snapshot_form.filter_frequency = state.get_snap_form_filter_frequency().into();
    ctrl.snapshot_form.filter_q = state.get_snap_form_filter_q().into();
    ctrl.snapshot_form.filter_reverb_time = state.get_snap_form_filter_reverb_time().into();
    ctrl.snapshot_form.filter_reverb_decay = state.get_snap_form_filter_reverb_decay().into();
    ctrl.snapshot_form.send_target = state.get_snap_form_send_target().into();
    ctrl.snapshot_form.send_mode_index = state.get_snap_form_send_mode_index();
    ctrl.snapshot_form.send_multiplier = state.get_snap_form_send_multiplier().into();

    ctrl.event_form.id = state.get_event_form_id().into();
    ctrl.event_rename_input = state.get_event_rename_input().into();
    ctrl.event_form.action_index = state.get_event_form_action_index();
    ctrl.event_form.target = state.get_event_form_target().into();
    ctrl.event_form.allow_tail = state.get_event_form_allow_tail();
    ctrl.event_form.fade_out = state.get_event_form_fade_out().into();
    ctrl.event_form.snapshot_name = state.get_event_form_snapshot_name().into();
    ctrl.event_form.modifier_id = state.get_event_form_modifier_id().into();
    ctrl.event_form.priority = state.get_event_form_priority().into();
    ctrl.event_form.target_tags = state.get_event_form_target_tags().into();
    ctrl.event_form.stop_active_voices_index = state.get_event_form_stop_active_voices_index();
    ctrl.event_form.delay = state.get_event_form_delay().into();
    ctrl.event_form.probability = state.get_event_form_probability().into();
    ctrl.event_form.tags = state.get_event_form_tags().into();
    ctrl.event_form.rtpc_param = state.get_event_form_rtpc_param().into();
    ctrl.event_form.rtpc_value = state.get_event_form_rtpc_value().into();
    ctrl.event_form.condition_enabled = state.get_event_form_condition_enabled();
    ctrl.event_form.condition_param = state.get_event_form_condition_param().into();
    ctrl.event_form.condition_operator_index = state.get_event_form_condition_operator_index();
    ctrl.event_form.condition_value = state.get_event_form_condition_value().into();
    ctrl.event_form.condition_hysteresis = state.get_event_form_condition_hysteresis().into();
    ctrl.event_form.mt_quantize_index = state.get_event_mt_quantize_index();
    ctrl.event_form.mt_grid_division_index = state.get_event_mt_grid_division_index();
    ctrl.event_form.mt_pulse_offset = state.get_event_mt_pulse_offset().into();
    ctrl.event_form.mt_quantize_interval = state.get_event_mt_quantize_interval().into();
    ctrl.event_form.mt_crossfade_duration = state.get_event_mt_crossfade_duration().into();
    ctrl.event_form.mt_tail_duration = state.get_event_mt_tail_duration().into();
    ctrl.event_form.mt_interruptable_index = state.get_event_mt_interruptable_index();
    ctrl.event_form.mt_offset_mode_index = state.get_event_mt_offset_mode_index();
    ctrl.event_form.mt_blend_mode_index = state.get_event_mt_blend_mode_index();
    ctrl.event_form.stinger_quantize_index = state.get_event_stinger_quantize_index();
    ctrl.event_form.stinger_grid_division_index = state.get_event_stinger_grid_division_index();
    ctrl.event_form.stinger_pulse_offset = state.get_event_stinger_pulse_offset().into();

    ctrl.music_fsm_form.state_id = state.get_music_fsm_state_id().into();
    ctrl.music_state_rename_input = state.get_music_state_rename_input().into();
    ctrl.music_fsm_form.edge_sync_rule_index = state.get_music_fsm_edge_sync_rule_index();
    ctrl.music_fsm_form.edge_sync_grid_division_index =
        state.get_music_fsm_edge_sync_grid_division_index();
    ctrl.music_fsm_form.edge_sync_pulse_offset =
        state.get_music_fsm_edge_sync_pulse_offset().into();
    ctrl.music_fsm_form.edge_crossfade_duration = state.get_music_fsm_edge_crossfade().into();
    ctrl.music_fsm_form.edge_interruptable = state.get_music_fsm_edge_interruptable();
    if ctrl.snapshot.rtpc_params.is_empty() {
        ctrl.music_fsm_form.cond_param_draft = state.get_music_fsm_cond_param_draft().into();
    }
    ctrl.music_fsm_form.cond_operator_index = state.get_music_fsm_cond_operator_index();
    ctrl.music_fsm_form.cond_value_draft = state.get_music_fsm_cond_value_draft().into();
    ctrl.music_fsm_form.cond_hysteresis_draft = state.get_music_fsm_cond_hysteresis_draft().into();

    ctrl.rtpc_form.id = state.get_rtpc_form_id().into();
    ctrl.rtpc_rename_input = state.get_rtpc_rename_input().into();
    ctrl.rtpc_form.default_value = state.get_rtpc_form_default_value().into();
    ctrl.rtpc_form.attack = state.get_rtpc_form_attack().into();
    ctrl.rtpc_form.release = state.get_rtpc_form_release().into();

    pull_rtpc_forms_from_ui(ui, ctrl);

    ctrl.asset_form.stem = state.get_asset_form_stem().into();
    ctrl.asset_form.source_path = state.get_asset_form_source_path().into();
    ctrl.batch_import.auto_create_sounds = state.get_batch_import_auto_create_sounds();

    ctrl.packaging_mode_index = state.get_packaging_mode_index();
    ctrl.export_output_dir_input = state.get_export_output_dir().into();
    ctrl.asset_base_url_input = state.get_asset_base_url().into();
    ctrl.emit_cli_handoff = state.get_emit_cli_handoff();
    ctrl.emit_bank_id = state.get_emit_bank_id();
    ctrl.emit_registry_augmentation = state.get_emit_registry_augmentation();
    ctrl.ram_quota_mb_input = state.get_export_ram_quota_mb().into();
    ctrl.global_voice_limit_input = state.get_export_global_voice_limit().into();
    ctrl.seed_input = state.get_export_seed().into();
    ctrl.sequencer_ppqn_index = state.get_sequencer_ppqn_index();

    ctrl.bus_filter = state.get_bus_filter().into();
    ctrl.sound_filter = state.get_sound_filter().into();
    ctrl.bank_filter = state.get_bank_filter().into();
    ctrl.snapshot_filter = state.get_snapshot_filter().into();
    ctrl.event_filter = state.get_event_filter().into();
    ctrl.rtpc_filter = state.get_rtpc_filter().into();
    ctrl.asset_filter = state.get_asset_filter().into();
    ctrl.explorer_filter = state.get_explorer_filter().into();
}

fn sync_filtered_lists_to_ui(ui: &MainWindow, ctrl: &DesktopController) {
    let state = ui.global::<AppState>();

    if state.get_bus_filter().as_str() != ctrl.bus_filter {
        state.set_bus_filter(ctrl.bus_filter.clone().into());
    }
    if state.get_sound_filter().as_str() != ctrl.sound_filter {
        state.set_sound_filter(ctrl.sound_filter.clone().into());
    }
    if state.get_bank_filter().as_str() != ctrl.bank_filter {
        state.set_bank_filter(ctrl.bank_filter.clone().into());
    }
    if state.get_snapshot_filter().as_str() != ctrl.snapshot_filter {
        state.set_snapshot_filter(ctrl.snapshot_filter.clone().into());
    }
    if state.get_event_filter().as_str() != ctrl.event_filter {
        state.set_event_filter(ctrl.event_filter.clone().into());
    }
    if state.get_rtpc_filter().as_str() != ctrl.rtpc_filter {
        state.set_rtpc_filter(ctrl.rtpc_filter.clone().into());
    }
    if state.get_asset_filter().as_str() != ctrl.asset_filter {
        state.set_asset_filter(ctrl.asset_filter.clone().into());
    }
    if state.get_explorer_filter().as_str() != ctrl.explorer_filter {
        state.set_explorer_filter(ctrl.explorer_filter.clone().into());
    }

    let selected_explorer_id = ctrl.selected_explorer_entity_id();

    let bus_rows: Vec<BusRow> = ctrl
        .filtered_buses()
        .into_iter()
        .map(|b| BusRow {
            id: b.id.clone().into(),
            gain: b
                .gain
                .map(|g| g.to_string())
                .unwrap_or_else(|| "<missing>".to_string())
                .into(),
            sends_summary: if b.sends.is_empty() {
                "none".into()
            } else {
                b.sends
                    .iter()
                    .map(|(t, g)| format!("{t}:{g}"))
                    .collect::<Vec<_>>()
                    .join(", ")
                    .into()
            },
            filter_summary: controller::format_bus_filter_summary(b.filter.as_ref()).into(),
            sidechain_summary: format_bus_sidechain_summary(b.sidechain).into(),
            has_filter: b.filter.is_some(),
            has_sidechain: b.sidechain.is_some_and(|sc| sc.enabled),
            has_rtpc: !b.rtpc.is_empty(),
        })
        .collect();
    state.set_bus_count(ctrl.snapshot.buses.len() as i32);
    state.set_buses(ModelRc::new(VecModel::from(bus_rows)));

    let sound_rows: Vec<SoundRow> = ctrl
        .filtered_sounds()
        .into_iter()
        .map(|s| SoundRow {
            id: s.id.clone().into(),
            kind_badge: controller::format_sound_kind_badge(s.kind).into(),
            bus_id: controller::format_sound_bus_display(s).into(),
            stem: controller::format_sound_stem_display(s).into(),
            bank_id: s.bank_id.clone().into(),
            priority: s.manifest_priority.clone().into(),
            is_loop: s.is_loop,
            source_path: s.source_path.clone().into(),
            m3_summary: controller::format_sound_m3_summary(s).into(),
            has_rtpc: !s.rtpc.is_empty(),
            owns_wav: s.kind.owns_wav_asset(),
        })
        .collect();
    state.set_sound_count(ctrl.snapshot.sounds.len() as i32);
    state.set_sounds(ModelRc::new(VecModel::from(sound_rows)));

    let bank_rows: Vec<BankRow> = ctrl
        .filtered_banks()
        .into_iter()
        .map(|b| BankRow {
            id: b.id.clone().into(),
            declared_id: b
                .declared_id
                .as_deref()
                .unwrap_or("omitted (key authoritative)")
                .into(),
            sounds_summary: b.sounds.join(", ").into(),
        })
        .collect();
    state.set_bank_count(ctrl.snapshot.banks.len() as i32);
    state.set_banks(ModelRc::new(VecModel::from(bank_rows)));

    let snap_rows: Vec<SnapshotRow> = ctrl
        .filtered_snapshots()
        .into_iter()
        .map(|s| SnapshotRow {
            id: s.id.clone().into(),
            buses_summary: controller::format_snapshot_row_summary(s).into(),
        })
        .collect();
    state.set_snapshot_count(ctrl.snapshot.snapshots.len() as i32);
    state.set_snapshots(ModelRc::new(VecModel::from(snap_rows)));

    let event_rows: Vec<EventRow> = ctrl
        .filtered_events()
        .into_iter()
        .map(|e| EventRow {
            id: e.id.clone().into(),
            actions_summary: if e.actions.is_empty() {
                "none (0 actions)".into()
            } else {
                e.actions
                    .iter()
                    .map(format_event_action_summary)
                    .collect::<Vec<_>>()
                    .join("; ")
                    .into()
            },
        })
        .collect();
    state.set_event_count(ctrl.snapshot.events.len() as i32);
    state.set_events(ModelRc::new(VecModel::from(event_rows)));

    let rtpc_rows: Vec<RtpcParamRow> = ctrl
        .filtered_rtpc_params()
        .into_iter()
        .map(|p| RtpcParamRow {
            id: p.id.clone().into(),
            default_value: p
                .default_value
                .map_or_else(|| "0 (def)".to_string(), |v| v.to_string())
                .into(),
            attack: p
                .attack
                .map_or_else(|| "0ms (def)".to_string(), |v| format!("{v}ms"))
                .into(),
            release: p
                .release
                .map_or_else(|| "0ms (def)".to_string(), |v| format!("{v}ms"))
                .into(),
            summary: controller::format_rtpc_param_summary(p).into(),
        })
        .collect();
    state.set_rtpc_count(ctrl.snapshot.rtpc_params.len() as i32);
    state.set_rtpc_rows(ModelRc::new(VecModel::from(rtpc_rows)));

    let asset_rows: Vec<AssetPreviewRow> = ctrl
        .filtered_assets()
        .into_iter()
        .map(|a| AssetPreviewRow {
            sound_id: a.sound_id.clone().into(),
            stem: a.stem.clone().into(),
            source_path: a.source_path.clone().into(),
            resolved_path: a.resolved_path.clone().into(),
            export_asset_path: a.export_asset_path.clone().into(),
            pcm_mib_display: a.pcm_mib_display.clone().into(),
            manifest_entry: a.manifest_entry.clone().into(),
            alias_entry: a.alias_entry.clone().into(),
            loop_metadata: a.loop_metadata.clone().into(),
        })
        .collect();
    state.set_asset_count(ctrl.snapshot.assets.len() as i32);
    state.set_assets(ModelRc::new(VecModel::from(asset_rows)));

    let explorer_buses: Vec<ExplorerEntityRow> = ctrl
        .explorer_buses()
        .into_iter()
        .map(|b| ExplorerEntityRow {
            id: b.id.clone().into(),
            subtitle: b.gain.map_or_default(|g| g.to_string()).into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_BUSES
                && selected_explorer_id.as_deref() == Some(b.id.as_str()),
            has_filter: b.filter.is_some(),
            has_sidechain: b.sidechain.is_some_and(|sc| sc.enabled),
            has_spatial: false,
            has_override: false,
            has_rtpc: !b.rtpc.is_empty(),
            owns_wav: false,
        })
        .collect();
    state.set_explorer_buses(ModelRc::new(VecModel::from(explorer_buses)));

    let explorer_sounds: Vec<ExplorerEntityRow> = ctrl
        .explorer_sounds()
        .into_iter()
        .map(|s| ExplorerEntityRow {
            id: s.id.clone().into(),
            subtitle: controller::format_sound_explorer_subtitle(s).into(),
            kind_badge: controller::format_sound_kind_badge(s.kind).into(),
            selected: ctrl.active_tab == controller::TAB_SOUNDS
                && selected_explorer_id.as_deref() == Some(s.id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: s.spatial.is_some(),
            has_override: false,
            has_rtpc: !s.rtpc.is_empty(),
            owns_wav: s.kind.owns_wav_asset(),
        })
        .collect();
    state.set_explorer_sounds(ModelRc::new(VecModel::from(explorer_sounds)));

    let explorer_banks: Vec<ExplorerEntityRow> = ctrl
        .explorer_banks()
        .into_iter()
        .map(|b| ExplorerEntityRow {
            id: b.id.clone().into(),
            subtitle: format!("{} snd", b.sounds.len()).into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_BANKS
                && selected_explorer_id.as_deref() == Some(b.id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: false,
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_banks(ModelRc::new(VecModel::from(explorer_banks)));

    let explorer_snapshots: Vec<ExplorerEntityRow> = ctrl
        .explorer_snapshots()
        .into_iter()
        .map(|s| ExplorerEntityRow {
            id: s.id.clone().into(),
            subtitle: format!("{} ovr", s.bus_overrides.len()).into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_SNAPSHOTS
                && selected_explorer_id.as_deref() == Some(s.id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: !s.bus_overrides.is_empty(),
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_snapshots(ModelRc::new(VecModel::from(explorer_snapshots)));

    let explorer_events: Vec<ExplorerEntityRow> = ctrl
        .explorer_events()
        .into_iter()
        .map(|e| ExplorerEntityRow {
            id: e.id.clone().into(),
            subtitle: format!("{} act", e.actions.len()).into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_EVENTS
                && selected_explorer_id.as_deref() == Some(e.id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: false,
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_events(ModelRc::new(VecModel::from(explorer_events)));

    let explorer_rtpc_params: Vec<ExplorerEntityRow> = ctrl
        .explorer_rtpc_params()
        .into_iter()
        .map(|p| ExplorerEntityRow {
            id: p.id.clone().into(),
            subtitle: controller::format_rtpc_explorer_subtitle(p).into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_RTPC
                && selected_explorer_id.as_deref() == Some(p.id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: false,
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_rtpc_params(ModelRc::new(VecModel::from(explorer_rtpc_params)));

    let initial_state = ctrl
        .snapshot
        .music_fsm
        .as_ref()
        .map_or_default(|fsm| fsm.initial_state.as_str());
    let explorer_music_states: Vec<ExplorerEntityRow> = ctrl
        .explorer_music_states()
        .into_iter()
        .map(|(state_id, node)| ExplorerEntityRow {
            id: state_id.clone().into(),
            subtitle: node.sequencer_region.clone().into(),
            kind_badge: if initial_state == state_id.as_str() {
                "INIT".into()
            } else {
                "".into()
            },
            selected: ctrl.active_tab == controller::TAB_MUSIC_FSM
                && selected_explorer_id.as_deref() == Some(state_id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: node.active_snapshot.is_some(),
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_music_states(ModelRc::new(VecModel::from(explorer_music_states)));

    let explorer_assets: Vec<ExplorerEntityRow> = ctrl
        .explorer_assets()
        .into_iter()
        .map(|a| ExplorerEntityRow {
            id: a.stem.clone().into(),
            subtitle: a.pcm_mib_display.clone().into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_ASSETS
                && selected_explorer_id.as_deref() == Some(a.stem.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: false,
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_assets(ModelRc::new(VecModel::from(explorer_assets)));
}

fn window_scale_factor(ui: &MainWindow) -> f64 {
    f64::from(ui.window().scale_factor())
}

/// Lightweight telemetry-only sync used on 30 FPS audition timer ticks and quick controls.
///
/// Never triggers `sync_state_to_ui` or `invoke_focus_shortcuts()`, keeping text inputs undisturbed.
fn sync_audition_only_to_ui(ui: &MainWindow, ctrl: &mut DesktopController) -> bool {
    let status = ctrl.audition_status();
    let position_text = controller::format_audition_position_text(&status);
    let state = ui.global::<AppState>();

    state.set_audition_is_playing(status.is_playing);
    state.set_audition_sound_id(status.sound_id.unwrap_or_default().into());
    state.set_audition_active_region_id(status.active_region_id.unwrap_or_default().into());
    state.set_audition_queued_region_id(status.queued_region_id.unwrap_or_default().into());
    state.set_audition_has_pending_transition(status.pending_transition_progress.is_some());
    state.set_audition_pending_transition_progress(
        status.pending_transition_progress.unwrap_or(0.0),
    );
    state.set_audition_progress(status.progress);
    state.set_audition_musical_position_text(position_text.into());
    state.set_audition_volume(status.volume);
    state.set_audition_last_error(status.last_error.unwrap_or_default().into());

    status.is_playing
}

fn sync_smart_loop_beat_grid_to_ui(ui: &MainWindow, ctrl: &DesktopController) {
    let state = ui.global::<AppState>();
    state.set_smart_loop_grid_visible(ctrl.smart_loop_grid_visible());
    let markers: Vec<BeatGridMarkerRow> = ctrl
        .smart_loop_beat_grid()
        .into_iter()
        .map(|mk| BeatGridMarkerRow {
            position: mk.position,
            is_bar: mk.is_bar,
            bar_number: mk.bar_number as i32,
            beat_number: mk.beat_number as i32,
        })
        .collect();
    state.set_smart_loop_beat_grid_markers(ModelRc::new(VecModel::from(markers)));
}

/// Copies only live `SmartLoop` timing draft fields (`bpm`, `beats_per_bar`, `crossfade`)
/// without disturbing text-input focus or project dirty state.
fn pull_smart_loop_timing_fields_from_ui(ui: &MainWindow, ctrl: &mut DesktopController) {
    let state = ui.global::<AppState>();
    ctrl.sound_form.smart_loop_bpm = state.get_smart_loop_bpm().into();
    ctrl.sound_form.smart_loop_beats_per_bar = state.get_smart_loop_beats_per_bar().into();
    ctrl.sound_form.smart_loop_crossfade = state.get_smart_loop_crossfade().into();
}

fn sync_audition_controls_to_ui(ui: &MainWindow, ctrl: &DesktopController) {
    let state = ui.global::<AppState>();
    state.set_audition_can_play_current(ctrl.audition_can_play_current());
    state.set_audition_loop_enabled(ctrl.audition_loop_enabled());
    state.set_audition_quantize_index(ctrl.audition_quantize_mode_index());
    let bridge_picker = ctrl.smart_loop_audition_bridge_picker();
    state.set_audition_bridge_options(string_model(bridge_picker.options));
    state.set_audition_bridge_index(bridge_picker.selected_index);
    state.set_audition_bridge_missing(bridge_picker.is_missing);
    sync_smart_loop_beat_grid_to_ui(ui, ctrl);
}

fn update_audition_timer(
    timer: &Rc<slint::Timer>,
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    is_playing: bool,
) {
    if is_playing {
        if !timer.running() {
            let ui_tick = ui_weak.clone();
            let ctrl_tick = Rc::clone(ctrl_ref);
            let timer_tick = Rc::clone(timer);
            timer.start(
                slint::TimerMode::Repeated,
                std::time::Duration::from_millis(33),
                move || {
                    let Some(ui) = ui_tick.upgrade() else {
                        timer_tick.stop();
                        return;
                    };
                    if let Ok(mut c) = ctrl_tick.try_borrow_mut() {
                        let still_playing = sync_audition_only_to_ui(&ui, &mut c);
                        if !still_playing {
                            timer_tick.stop();
                        }
                    }
                },
            );
        }
    } else if timer.running() {
        timer.stop();
    }
}

fn sync_rtpc_preview_only_to_ui(ui: &MainWindow, ctrl: &DesktopController, ctx: RtpcEditorContext) {
    let state = ui.global::<AppState>();
    let preview = ctrl.rtpc_curve_preview_with_dpr(ctx, window_scale_factor(ui));
    let markers: Vec<RtpcCurveMarker> = preview
        .markers
        .into_iter()
        .map(|mk| RtpcCurveMarker {
            x_pct: mk.x_pct,
            y_pct: mk.y_pct,
            is_control_point: mk.is_control_point,
        })
        .collect();
    let curve_image = match preview.image {
        Some(buf) => slint::Image::from_rgba8(
            slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                &buf.rgba, buf.width, buf.height,
            ),
        ),
        None => slint::Image::default(),
    };
    let preview_struct = RtpcCurvePreview {
        valid: preview.valid,
        error_message: preview.error_message.into(),
        svg_commands: preview.svg_commands.into(),
        x_range_label: preview.x_range_label.into(),
        y_range_label: preview.y_range_label.into(),
        y_max_label: preview.y_max_label.into(),
        y_min_label: preview.y_min_label.into(),
        probe_active: preview.probe_active,
        probe_x_pct: preview.probe_x_pct,
        probe_y_pct: preview.probe_y_pct,
        probe_label: preview.probe_label.into(),
    };
    let markers_model = ModelRc::new(VecModel::from(markers));
    match ctx {
        RtpcEditorContext::Bus => {
            state.set_bus_rtpc_preview(preview_struct);
            state.set_bus_rtpc_curve_image(curve_image);
            state.set_bus_rtpc_preview_markers(markers_model);
        }
        RtpcEditorContext::SnapshotBus => {
            state.set_snap_rtpc_preview(preview_struct);
            state.set_snap_rtpc_curve_image(curve_image);
            state.set_snap_rtpc_preview_markers(markers_model);
        }
        RtpcEditorContext::Sound => {
            state.set_sound_rtpc_preview(preview_struct);
            state.set_sound_rtpc_curve_image(curve_image);
            state.set_sound_rtpc_preview_markers(markers_model);
        }
    }
}

fn sync_rtpc_context_to_ui(ui: &MainWindow, ctrl: &DesktopController, ctx: RtpcEditorContext) {
    let state = ui.global::<AppState>();
    let meta = ctrl.rtpc_section_meta(ctx);
    let draft = ctrl.rtpc_draft(ctx);
    let game_param_picker = ctrl.rtpc_game_param_picker(ctx);
    let send_target_picker = ctrl.rtpc_send_target_picker(ctx);
    let rows: Vec<RtpcBindingRow> = ctrl
        .rtpc_binding_rows(ctx)
        .into_iter()
        .map(|row| RtpcBindingRow {
            target_key: row.target_key.into(),
            target_index: row.target_index,
            game_param: row.game_param.into(),
            curve_summary: row.curve_summary.into(),
            send_target_bus: row.send_target_bus.into(),
            smoothing_label: row.smoothing_label.into(),
            selected: row.selected,
        })
        .collect();
    let points: Vec<RtpcPointRow> = draft
        .points
        .iter()
        .enumerate()
        .map(|(idx, pt)| RtpcPointRow {
            index: idx as i32,
            x: pt.x.clone().into(),
            y: pt.y.clone().into(),
        })
        .collect();
    let meta_struct = RtpcSectionMeta {
        enabled: meta.enabled,
        guard_message: meta.guard_message.into(),
        context_note: meta.context_note.into(),
        context_note_is_warning: meta.context_note_is_warning,
        binding_count: meta.binding_count,
        editing_existing: meta.editing_existing,
        target_quirk_hint: meta.target_quirk_hint.into(),
        game_param_missing: game_param_picker.is_missing,
        send_target_missing: send_target_picker.is_missing,
        curve_mode_index: meta.curve_mode_index,
    };

    let bindings_model = ModelRc::new(VecModel::from(rows));
    let points_model = ModelRc::new(VecModel::from(points));
    let gp_opts = string_model(game_param_picker.options);
    let st_opts = string_model(send_target_picker.options);

    match ctx {
        RtpcEditorContext::Bus => {
            state.set_bus_rtpc_meta(meta_struct);
            state.set_bus_rtpc_bindings(bindings_model);
            state.set_bus_rtpc_points(points_model);
            state.set_bus_rtpc_target_index(draft.target_index);
            state.set_bus_rtpc_game_param(draft.game_param.clone().into());
            state.set_bus_rtpc_game_param_options(gp_opts);
            state.set_bus_rtpc_game_param_index(game_param_picker.selected_index);
            state.set_bus_rtpc_send_target_options(st_opts);
            state.set_bus_rtpc_send_target_index(send_target_picker.selected_index);
            state.set_bus_rtpc_smoothing(draft.smoothing.clone().into());
            state.set_bus_rtpc_preset_type_index(draft.preset_type_index);
            state.set_bus_rtpc_preset_min_x(draft.preset_min_x.clone().into());
            state.set_bus_rtpc_preset_max_x(draft.preset_max_x.clone().into());
            state.set_bus_rtpc_preset_min_y(draft.preset_min_y.clone().into());
            state.set_bus_rtpc_preset_max_y(draft.preset_max_y.clone().into());
        }
        RtpcEditorContext::SnapshotBus => {
            state.set_snap_rtpc_meta(meta_struct);
            state.set_snap_rtpc_bindings(bindings_model);
            state.set_snap_rtpc_points(points_model);
            state.set_snap_rtpc_target_index(draft.target_index);
            state.set_snap_rtpc_game_param(draft.game_param.clone().into());
            state.set_snap_rtpc_game_param_options(gp_opts);
            state.set_snap_rtpc_game_param_index(game_param_picker.selected_index);
            state.set_snap_rtpc_send_target_options(st_opts);
            state.set_snap_rtpc_send_target_index(send_target_picker.selected_index);
            state.set_snap_rtpc_smoothing(draft.smoothing.clone().into());
            state.set_snap_rtpc_preset_type_index(draft.preset_type_index);
            state.set_snap_rtpc_preset_min_x(draft.preset_min_x.clone().into());
            state.set_snap_rtpc_preset_max_x(draft.preset_max_x.clone().into());
            state.set_snap_rtpc_preset_min_y(draft.preset_min_y.clone().into());
            state.set_snap_rtpc_preset_max_y(draft.preset_max_y.clone().into());
        }
        RtpcEditorContext::Sound => {
            state.set_sound_rtpc_meta(meta_struct);
            state.set_sound_rtpc_bindings(bindings_model);
            state.set_sound_rtpc_points(points_model);
            state.set_sound_rtpc_target_index(draft.target_index);
            state.set_sound_rtpc_game_param(draft.game_param.clone().into());
            state.set_sound_rtpc_game_param_options(gp_opts);
            state.set_sound_rtpc_game_param_index(game_param_picker.selected_index);
            state.set_sound_rtpc_send_target_options(st_opts);
            state.set_sound_rtpc_send_target_index(send_target_picker.selected_index);
            state.set_sound_rtpc_smoothing(draft.smoothing.clone().into());
            state.set_sound_rtpc_preset_type_index(draft.preset_type_index);
            state.set_sound_rtpc_preset_min_x(draft.preset_min_x.clone().into());
            state.set_sound_rtpc_preset_max_x(draft.preset_max_x.clone().into());
            state.set_sound_rtpc_preset_min_y(draft.preset_min_y.clone().into());
            state.set_sound_rtpc_preset_max_y(draft.preset_max_y.clone().into());
        }
    }

    sync_rtpc_preview_only_to_ui(ui, ctrl, ctx);
}

fn pull_rtpc_context_scalars(
    ui: &MainWindow,
    ctrl: &mut DesktopController,
    ctx: RtpcEditorContext,
) {
    let state = ui.global::<AppState>();
    let has_manifest = !ctrl.snapshot.rtpc_params.is_empty();
    let draft = ctrl.rtpc_draft_mut(ctx);
    match ctx {
        RtpcEditorContext::Bus => {
            if !has_manifest {
                draft.game_param = state.get_bus_rtpc_game_param().into();
            }
            draft.smoothing = state.get_bus_rtpc_smoothing().into();
            draft.preset_min_x = state.get_bus_rtpc_preset_min_x().into();
            draft.preset_max_x = state.get_bus_rtpc_preset_max_x().into();
            draft.preset_min_y = state.get_bus_rtpc_preset_min_y().into();
            draft.preset_max_y = state.get_bus_rtpc_preset_max_y().into();
        }
        RtpcEditorContext::SnapshotBus => {
            if !has_manifest {
                draft.game_param = state.get_snap_rtpc_game_param().into();
            }
            draft.smoothing = state.get_snap_rtpc_smoothing().into();
            draft.preset_min_x = state.get_snap_rtpc_preset_min_x().into();
            draft.preset_max_x = state.get_snap_rtpc_preset_max_x().into();
            draft.preset_min_y = state.get_snap_rtpc_preset_min_y().into();
            draft.preset_max_y = state.get_snap_rtpc_preset_max_y().into();
        }
        RtpcEditorContext::Sound => {
            if !has_manifest {
                draft.game_param = state.get_sound_rtpc_game_param().into();
            }
            draft.smoothing = state.get_sound_rtpc_smoothing().into();
            draft.preset_min_x = state.get_sound_rtpc_preset_min_x().into();
            draft.preset_max_x = state.get_sound_rtpc_preset_max_x().into();
            draft.preset_min_y = state.get_sound_rtpc_preset_min_y().into();
            draft.preset_max_y = state.get_sound_rtpc_preset_max_y().into();
        }
    }
}

fn pull_rtpc_forms_from_ui(ui: &MainWindow, ctrl: &mut DesktopController) {
    pull_rtpc_context_scalars(ui, ctrl, RtpcEditorContext::Bus);
    pull_rtpc_context_scalars(ui, ctrl, RtpcEditorContext::SnapshotBus);
    pull_rtpc_context_scalars(ui, ctrl, RtpcEditorContext::Sound);
}

macro_rules! bind_action {
    ($actions:expr, $ui:expr, $ctrl:expr, $setter:ident, $body:expr) => {{
        let ui_weak = $ui.as_weak();
        let ctrl_ref = Rc::clone(&$ctrl);
        $actions.$setter(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut ctrl = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut ctrl);
                $body(&mut ctrl);
                sync_state_to_ui(&ui, &mut ctrl);
            }
        });
    }};
}

macro_rules! bind_arg_action {
    ($actions:expr, $ui:expr, $ctrl:expr, $setter:ident, $arg_ty:ty, $body:expr) => {{
        let ui_weak = $ui.as_weak();
        let ctrl_ref = Rc::clone(&$ctrl);
        $actions.$setter(move |arg: $arg_ty| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut ctrl = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut ctrl);
                $body(&mut ctrl, arg);
                sync_state_to_ui(&ui, &mut ctrl);
            }
        });
    }};
}

macro_rules! bind_filter_actions {
    ($actions:expr, $ui:expr, $ctrl:expr, $set_cb:ident, $clear_cb:ident, $set_fn:ident, $clear_fn:ident) => {{
        let ui_weak = $ui.as_weak();
        let ctrl_ref = Rc::clone(&$ctrl);
        $actions.$set_cb(move |query: SharedString| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut ctrl = ctrl_ref.borrow_mut();
                ctrl.$set_fn(query.as_str());
                sync_filtered_lists_to_ui(&ui, &ctrl);
            }
        });
        let ui_weak = $ui.as_weak();
        let ctrl_ref = Rc::clone(&$ctrl);
        $actions.$clear_cb(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut ctrl = ctrl_ref.borrow_mut();
                ctrl.$clear_fn();
                sync_filtered_lists_to_ui(&ui, &ctrl);
                ui.invoke_focus_shortcuts();
            }
        });
    }};
}

type SaveDialogCompletion = Box<dyn FnOnce(SaveFileDialogResult)>;
type MultiWavDialogCompletion = Box<dyn FnOnce(MultiFileDialogResult)>;

thread_local! {
    static PENDING_SAVE_COMPLETION: RefCell<Option<SaveDialogCompletion>> = const { RefCell::new(None) };
    static PENDING_MULTI_WAV_COMPLETION: RefCell<Option<MultiWavDialogCompletion>> = const { RefCell::new(None) };
}

fn run_folder_dialog_flow(
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    dialog_open: &Arc<AtomicBool>,
    resolve_initial_dir: fn(&DesktopController) -> Option<std::path::PathBuf>,
    pick_folder: fn(&dyn dialogs::DesktopDialogs, Option<&Path>) -> dialogs::FolderDialogResult,
    apply_result: fn(&mut DesktopController, dialogs::FolderDialogResult),
) {
    if dialog_open.swap(true, Ordering::AcqRel) {
        return;
    }
    let _dialog_guard = core::mem::DropGuard::new(Arc::clone(dialog_open), |flag| {
        flag.store(false, Ordering::Release);
    });
    let Some(ui) = ui_weak.upgrade() else {
        return;
    };
    let initial_dir = {
        let mut c = ctrl_ref.borrow_mut();
        pull_forms_from_ui(&ui, &mut c);
        resolve_initial_dir(&c)
    };

    let result = pick_folder(&dialogs::SystemDialogs, initial_dir.as_deref());

    if let Some(ui) = ui_weak.upgrade() {
        let mut c = ctrl_ref.borrow_mut();
        apply_result(&mut c, result);
        sync_state_to_ui(&ui, &mut c);
    }
}

fn run_open_project_dialog_flow(
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    dialog_open: &Arc<AtomicBool>,
    prepare: fn(&DesktopController) -> OpenProjectDialogAction,
) {
    if dialog_open.swap(true, Ordering::AcqRel) {
        return;
    }
    let _dialog_guard = core::mem::DropGuard::new(Arc::clone(dialog_open), |flag| {
        flag.store(false, Ordering::Release);
    });
    let Some(ui) = ui_weak.upgrade() else {
        return;
    };
    let initial_path = {
        let mut c = ctrl_ref.borrow_mut();
        pull_forms_from_ui(&ui, &mut c);
        match prepare(&c) {
            OpenProjectDialogAction::PromptDialog { initial_path } => initial_path,
            OpenProjectDialogAction::OpenDirectly(cleaned) => {
                let _ = c.request_open_project(Some(cleaned));
                sync_state_to_ui(&ui, &mut c);
                return;
            }
        }
    };

    let result = dialogs::SystemDialogs.pick_open_studio_project(&initial_path);

    if let Some(ui) = ui_weak.upgrade() {
        let mut c = ctrl_ref.borrow_mut();
        c.apply_open_project_dialog_result(result);
        sync_state_to_ui(&ui, &mut c);
    }
}

fn run_open_wav_dialog_flow(
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    dialog_open: &Arc<AtomicBool>,
    apply_result: fn(&mut DesktopController, OpenFileDialogResult),
) {
    if dialog_open.swap(true, Ordering::AcqRel) {
        return;
    }
    let _dialog_guard = core::mem::DropGuard::new(Arc::clone(dialog_open), |flag| {
        flag.store(false, Ordering::Release);
    });
    let Some(ui) = ui_weak.upgrade() else {
        return;
    };
    let initial_dir = {
        let mut c = ctrl_ref.borrow_mut();
        pull_forms_from_ui(&ui, &mut c);
        c.open_wav_initial_dir()
    };

    let result = dialogs::SystemDialogs.pick_open_wav_file(initial_dir.as_deref());

    if let Some(ui) = ui_weak.upgrade() {
        let mut c = ctrl_ref.borrow_mut();
        apply_result(&mut c, result);
        sync_state_to_ui(&ui, &mut c);
    }
}

fn run_save_dialog_flow(
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    dialog_open: &Arc<AtomicBool>,
    prepare: fn(&DesktopController) -> SaveProjectDialogAction,
    save_directly: fn(&mut DesktopController, &str) -> bool,
    apply_result: fn(&mut DesktopController, SaveFileDialogResult) -> bool,
) -> bool {
    if dialog_open.load(Ordering::Acquire) {
        return false;
    }
    let Some(ui) = ui_weak.upgrade() else {
        return false;
    };
    let (initial_path, default_project_name) = {
        let mut c = ctrl_ref.borrow_mut();
        pull_forms_from_ui(&ui, &mut c);
        match prepare(&c) {
            SaveProjectDialogAction::PromptDialog {
                initial_path,
                default_project_name,
            } => (initial_path, default_project_name),
            SaveProjectDialogAction::SaveDirectly(cleaned) => {
                let should_hide = save_directly(&mut c, &cleaned);
                sync_state_to_ui(&ui, &mut c);
                return should_hide;
            }
        }
    };

    let owner_hwnd = dialogs::capture_dialog_owner_hwnd();
    dialog_open.store(true, Ordering::Release);

    let completion_ui_weak = ui_weak.clone();
    let completion_ctrl_ref = Rc::clone(ctrl_ref);
    let completion_dialog_open = Arc::clone(dialog_open);
    PENDING_SAVE_COMPLETION.with_borrow_mut(|slot| {
        *slot = Some(Box::new(move |result: SaveFileDialogResult| {
            let _dialog_guard =
                core::mem::DropGuard::new(Arc::clone(&completion_dialog_open), |flag| {
                    flag.store(false, Ordering::Release);
                });
            let Some(ui) = completion_ui_weak.upgrade() else {
                return;
            };
            let should_hide = {
                let mut c = completion_ctrl_ref.borrow_mut();
                let hide = apply_result(&mut c, result);
                sync_state_to_ui(&ui, &mut c);
                hide
            };
            if should_hide {
                let _ = ui.hide();
            }
        }));
    });

    let worker_dialog_open = Arc::clone(dialog_open);
    let worker_initial_path = initial_path.clone();
    let worker_project_name = default_project_name.clone();
    let spawn_res = std::thread::Builder::new()
        .name("scenegrid-save-dialog".to_string())
        .spawn(move || {
            let worker_guard = core::mem::DropGuard::new(Arc::clone(&worker_dialog_open), |flag| {
                flag.store(false, Ordering::Release);
            });
            let result = dialogs::pick_save_studio_project_with_owner(
                &worker_initial_path,
                &worker_project_name,
                owner_hwnd,
            );
            let queued = slint::invoke_from_event_loop(move || {
                if let Some(finish) = PENDING_SAVE_COMPLETION.with_borrow_mut(Option::take) {
                    finish(result);
                }
            });
            if queued.is_ok() {
                let _ = core::mem::DropGuard::dismiss(worker_guard);
            }
        });

    if let Err(err) = spawn_res {
        let _ = PENDING_SAVE_COMPLETION.with_borrow_mut(Option::take);
        dialog_open.store(false, Ordering::Release);
        if let Some(ui) = ui_weak.upgrade() {
            let mut c = ctrl_ref.borrow_mut();
            let _ = apply_result(
                &mut c,
                SaveFileDialogResult::Error(format!(
                    "Failed to launch Save As dialog thread: {err}"
                )),
            );
            sync_state_to_ui(&ui, &mut c);
        }
    }

    false
}

fn run_batch_import_wavs_dialog_flow(
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    dialog_open: &Arc<AtomicBool>,
) {
    if dialog_open.load(Ordering::Acquire) {
        return;
    }
    let Some(ui) = ui_weak.upgrade() else {
        return;
    };
    let initial_dir = {
        let mut c = ctrl_ref.borrow_mut();
        pull_forms_from_ui(&ui, &mut c);
        c.open_wav_initial_dir()
    };

    dialog_open.store(true, Ordering::Release);

    let completion_ui_weak = ui_weak.clone();
    let completion_ctrl_ref = Rc::clone(ctrl_ref);
    let completion_dialog_open = Arc::clone(dialog_open);
    PENDING_MULTI_WAV_COMPLETION.with_borrow_mut(|slot| {
        *slot = Some(Box::new(move |result: MultiFileDialogResult| {
            let _dialog_guard =
                core::mem::DropGuard::new(Arc::clone(&completion_dialog_open), |flag| {
                    flag.store(false, Ordering::Release);
                });
            let Some(ui) = completion_ui_weak.upgrade() else {
                return;
            };
            let mut c = completion_ctrl_ref.borrow_mut();
            c.complete_batch_wav_import(result);
            sync_state_to_ui(&ui, &mut c);
        }));
    });

    let worker_dialog_open = Arc::clone(dialog_open);
    let spawn_res = std::thread::Builder::new()
        .name("scenegrid-open-wavs-dialog".to_string())
        .spawn(move || {
            let worker_guard = core::mem::DropGuard::new(Arc::clone(&worker_dialog_open), |flag| {
                flag.store(false, Ordering::Release);
            });
            let result = dialogs::SystemDialogs.pick_open_wav_files(initial_dir.as_deref());
            let queued = slint::invoke_from_event_loop(move || {
                if let Some(finish) = PENDING_MULTI_WAV_COMPLETION.with_borrow_mut(Option::take) {
                    finish(result);
                }
            });
            if queued.is_ok() {
                let _ = core::mem::DropGuard::dismiss(worker_guard);
            }
        });

    if let Err(err) = spawn_res {
        let _ = PENDING_MULTI_WAV_COMPLETION.with_borrow_mut(Option::take);
        dialog_open.store(false, Ordering::Release);
        if let Some(ui) = ui_weak.upgrade() {
            let mut c = ctrl_ref.borrow_mut();
            c.complete_batch_wav_import(MultiFileDialogResult::Error(format!(
                "Failed to launch multi-WAV file dialog thread: {err}"
            )));
            sync_state_to_ui(&ui, &mut c);
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let ctrl = Rc::new(RefCell::new(DesktopController::with_audio_backend(
        Box::new(audio::CpalAudioBackend::new()),
    )));
    let dialog_open = Arc::new(AtomicBool::new(false));
    let ui = MainWindow::new()?;
    sync_state_to_ui(&ui, &mut ctrl.borrow_mut());

    let audition_timer = Rc::new(slint::Timer::default());

    let actions = ui.global::<AppActions>();

    bind_action!(
        actions,
        ui,
        ctrl,
        on_new_project,
        |c: &mut DesktopController| c.request_new_project()
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_browse_project(move || {
            run_open_project_dialog_flow(&ui_weak, &ctrl_ref, &dialog_open_ref, |c| {
                OpenProjectDialogAction::PromptDialog {
                    initial_path: c.prepare_browse_open_project(),
                }
            });
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_open_project(move || {
            run_open_project_dialog_flow(
                &ui_weak,
                &ctrl_ref,
                &dialog_open_ref,
                DesktopController::prepare_open_project,
            );
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_reload_project(move || {
            if dialog_open_ref.load(Ordering::Acquire) {
                return;
            }
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                let _ = c.request_reload_project();
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_save_project(move || {
            let _ = run_save_dialog_flow(
                &ui_weak,
                &ctrl_ref,
                &dialog_open_ref,
                DesktopController::prepare_save_project,
                |c, cleaned| {
                    c.save_project_directly(cleaned);
                    false
                },
                |c, res| {
                    c.apply_save_project_dialog_result(res);
                    false
                },
            );
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_save_project_as(move || {
            let _ = run_save_dialog_flow(
                &ui_weak,
                &ctrl_ref,
                &dialog_open_ref,
                DesktopController::prepare_save_project_as,
                |c, cleaned| {
                    let _ = c.save_project_as_to_path(cleaned);
                    false
                },
                |c, res| {
                    c.apply_save_project_as_dialog_result(res);
                    false
                },
            );
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_browse_source_wav_dir(move || {
            run_folder_dialog_flow(
                &ui_weak,
                &ctrl_ref,
                &dialog_open_ref,
                DesktopController::source_wav_folder_initial_dir,
                |d, dir| d.pick_source_wav_folder(dir),
                DesktopController::apply_selected_source_wav_folder,
            );
        });
    }
    bind_action!(
        actions,
        ui,
        ctrl,
        on_apply_metadata,
        |c: &mut DesktopController| c.apply_metadata()
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_notify_mcp_snippet_copied,
        |c: &mut DesktopController| c.notify_mcp_snippet_copied()
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_undo(move || {
            if dialog_open_ref.load(Ordering::Acquire) {
                return;
            }
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.undo();
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_redo(move || {
            if dialog_open_ref.load(Ordering::Acquire) {
                return;
            }
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.redo();
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_select_tab(move |tab: i32| {
            if dialog_open_ref.load(Ordering::Acquire) {
                return;
            }
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.select_tab(tab);
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_toggle_mixer_subview(move || {
            if dialog_open_ref.load(Ordering::Acquire) {
                return;
            }
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.toggle_mixer_subview();
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_navigate_to_diagnostic,
        i32,
        |c: &mut DesktopController, idx: i32| {
            if let Ok(index) = usize::try_from(idx) {
                c.navigate_to_diagnostic(index);
            } else {
                c.set_status_info(format!("Invalid diagnostic index {idx}."));
            }
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_toggle_diagnostics_dock,
        |c: &mut DesktopController| c.toggle_diagnostics_dock()
    );
    bind_filter_actions!(
        actions,
        ui,
        ctrl,
        on_set_explorer_filter,
        on_clear_explorer_filter,
        set_explorer_filter,
        clear_explorer_filter
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_explorer_toggle_section,
        i32,
        |c: &mut DesktopController, tab: i32| {
            c.toggle_explorer_section(tab);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_explorer_new_entity,
        i32,
        |c: &mut DesktopController, tab: i32| {
            c.start_new_entity(tab);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_explorer_select_bus,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.explorer_select_bus(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_explorer_select_sound,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.explorer_select_sound(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_explorer_select_bank,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.explorer_select_bank(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_explorer_select_snapshot,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.explorer_select_snapshot(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_explorer_select_event,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.explorer_select_event(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_explorer_select_rtpc_param,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.explorer_select_rtpc_param(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_explorer_select_music_state,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.explorer_select_music_state(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_explorer_select_asset,
        SharedString,
        |c: &mut DesktopController, stem: SharedString| {
            c.explorer_select_asset(stem.as_str());
        }
    );

    bind_filter_actions!(
        actions,
        ui,
        ctrl,
        on_set_bus_filter,
        on_clear_bus_filter,
        set_bus_filter,
        clear_bus_filter
    );
    bind_filter_actions!(
        actions,
        ui,
        ctrl,
        on_set_sound_filter,
        on_clear_sound_filter,
        set_sound_filter,
        clear_sound_filter
    );
    bind_filter_actions!(
        actions,
        ui,
        ctrl,
        on_set_bank_filter,
        on_clear_bank_filter,
        set_bank_filter,
        clear_bank_filter
    );
    bind_filter_actions!(
        actions,
        ui,
        ctrl,
        on_set_snapshot_filter,
        on_clear_snapshot_filter,
        set_snapshot_filter,
        clear_snapshot_filter
    );
    bind_filter_actions!(
        actions,
        ui,
        ctrl,
        on_set_event_filter,
        on_clear_event_filter,
        set_event_filter,
        clear_event_filter
    );
    bind_filter_actions!(
        actions,
        ui,
        ctrl,
        on_set_rtpc_filter,
        on_clear_rtpc_filter,
        set_rtpc_filter,
        clear_rtpc_filter
    );
    bind_filter_actions!(
        actions,
        ui,
        ctrl,
        on_set_asset_filter,
        on_clear_asset_filter,
        set_asset_filter,
        clear_asset_filter
    );

    bind_action!(
        actions,
        ui,
        ctrl,
        on_save_bus,
        |c: &mut DesktopController| c.save_bus()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_rename_bus,
        SharedString,
        |c: &mut DesktopController, new_id: SharedString| {
            c.rename_selected_bus(new_id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_bus_send_target,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_bus_send_target(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_bus_filter_type_changed,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.set_bus_filter_type_index(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_set_mixer_subview_mode,
        i32,
        |c: &mut DesktopController, mode: i32| {
            c.set_mixer_subview_mode(mode);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_set_mixer_preview_snapshot,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.set_mixer_preview_snapshot(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_mixer_select_bus,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.mixer_select_bus(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_mixer_edit_bus,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.mixer_edit_bus(id.as_str());
        }
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_mixer_commit_bus_gain(move |bus_id: SharedString, new_gain: f32| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.commit_mixer_bus_gain(bus_id.as_str(), f64::from(new_gain));
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }
    bind_action!(
        actions,
        ui,
        ctrl,
        on_mixer_open_preview_snapshot,
        |c: &mut DesktopController| c.open_mixer_preview_snapshot()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_bus,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.select_bus(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_bus,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.remove_bus(id.as_str());
        }
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_remove_bus_send(move |bus_id: SharedString, target: SharedString| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.remove_bus_send(bus_id.as_str(), target.as_str());
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }

    bind_action!(
        actions,
        ui,
        ctrl,
        on_save_sound,
        |c: &mut DesktopController| c.save_sound()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_sound_kind_changed,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.set_sound_kind_index(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_rename_sound,
        SharedString,
        |c: &mut DesktopController, new_id: SharedString| {
            c.rename_selected_sound(new_id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_sound_bus_id,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_sound_bus_id(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_sound_bank_id,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_sound_bank_id(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_sound_tail,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_sound_tail(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_append_sound_ducking_bus,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.append_sound_ducking_bus(selection.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_reset_sound_form,
        |c: &mut DesktopController| c.reset_sound_form()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_sound_spatial_mode_changed,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.set_sound_spatial_mode_index(idx);
        }
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_browse_wav_for_sound(move || {
            run_open_wav_dialog_flow(
                &ui_weak,
                &ctrl_ref,
                &dialog_open_ref,
                DesktopController::apply_selected_wav_for_sound,
            );
        });
    }
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_sound,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.select_sound(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_sound,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.remove_sound(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_container_source_id,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_container_source_id(selection.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_commit_container_source,
        |c: &mut DesktopController| c.commit_container_source()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_container_source,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.select_container_source(idx);
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_cancel_container_source_edit,
        |c: &mut DesktopController| c.cancel_container_source_edit()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_container_source,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.remove_container_source(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_container_source_up,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_container_source_up(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_container_source_down,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_container_source_down(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_layered_layer_src,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_layered_layer_src(selection.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_commit_layered_layer,
        |c: &mut DesktopController| c.commit_layered_layer()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_layered_layer,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.select_layered_layer(idx);
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_cancel_layered_layer_edit,
        |c: &mut DesktopController| c.cancel_layered_layer_edit()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_layered_layer,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.remove_layered_layer(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_layered_layer_up,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_layered_layer_up(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_layered_layer_down,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_layered_layer_down(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_switch_group,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_switch_group(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_switch_default,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_switch_default(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_switch_entry_target,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_switch_entry_target(selection.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_commit_switch_entry,
        |c: &mut DesktopController| c.commit_switch_entry()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_switch_entry,
        SharedString,
        |c: &mut DesktopController, key: SharedString| {
            c.select_switch_entry(key.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_cancel_switch_entry_edit,
        |c: &mut DesktopController| c.cancel_switch_entry_edit()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_switch_entry,
        SharedString,
        |c: &mut DesktopController, key: SharedString| {
            c.remove_switch_entry(key.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_scatterer_source_id,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_scatterer_source_id(selection.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_commit_scatterer_source,
        |c: &mut DesktopController| c.commit_scatterer_source()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_scatterer_source,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.select_scatterer_source(idx);
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_cancel_scatterer_source_edit,
        |c: &mut DesktopController| c.cancel_scatterer_source_edit()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_scatterer_source,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.remove_scatterer_source(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_scatterer_source_up,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_scatterer_source_up(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_scatterer_source_down,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_scatterer_source_down(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_scatterer_sync_ref,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_scatterer_sync_reference_track(selection.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_commit_smart_loop_region,
        |c: &mut DesktopController| c.commit_smart_loop_region()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_smart_loop_region,
        SharedString,
        |c: &mut DesktopController, region_id: SharedString| {
            c.select_smart_loop_region(region_id.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_cancel_smart_loop_region_edit,
        |c: &mut DesktopController| c.cancel_smart_loop_region_edit()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_smart_loop_region,
        SharedString,
        |c: &mut DesktopController, region_id: SharedString| {
            c.remove_smart_loop_region(region_id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_rename_smart_loop_region,
        SharedString,
        |c: &mut DesktopController, new_region_id: SharedString| {
            c.rename_selected_smart_loop_region(new_region_id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_smart_loop_magnet_region,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_smart_loop_magnet_region(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_smart_loop_magnet_target,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_smart_loop_magnet_target_region(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_smart_loop_magnet_transition,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_smart_loop_magnet_transition_region(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_smart_loop_magnet_cond_param,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_smart_loop_magnet_cond_param(selection.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_commit_smart_loop_magnet,
        |c: &mut DesktopController| c.commit_smart_loop_magnet()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_smart_loop_magnet,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.select_smart_loop_magnet(idx);
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_cancel_smart_loop_magnet_edit,
        |c: &mut DesktopController| c.cancel_smart_loop_magnet_edit()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_smart_loop_magnet,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.remove_smart_loop_magnet(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_smart_loop_magnet_up,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_smart_loop_magnet_up(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_smart_loop_magnet_down,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_smart_loop_magnet_down(idx);
        }
    );

    bind_action!(
        actions,
        ui,
        ctrl,
        on_save_bank,
        |c: &mut DesktopController| c.save_bank()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_rename_bank,
        SharedString,
        |c: &mut DesktopController, new_id: SharedString| {
            c.rename_selected_bank(new_id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_append_bank_sound,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.append_bank_sound(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_bank,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.select_bank(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_bank,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.remove_bank(id.as_str());
        }
    );

    bind_action!(
        actions,
        ui,
        ctrl,
        on_save_snapshot_bus_override,
        |c: &mut DesktopController| c.save_snapshot_bus_override()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_rename_snapshot,
        SharedString,
        |c: &mut DesktopController, new_id: SharedString| {
            c.rename_selected_snapshot(new_id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_snapshot_bus_id,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_snapshot_bus_id(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_snapshot_send_target,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_snapshot_send_target(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_snapshot_filter_type_changed,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.set_snapshot_filter_type_index(idx);
        }
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_select_snapshot_bus_override(
            move |snapshot_id: SharedString, bus_id: SharedString| {
                if let Some(ui) = ui_weak.upgrade() {
                    let mut c = ctrl_ref.borrow_mut();
                    pull_forms_from_ui(&ui, &mut c);
                    c.select_snapshot_bus_override(snapshot_id.as_str(), bus_id.as_str());
                    sync_state_to_ui(&ui, &mut c);
                }
            },
        );
    }
    bind_action!(
        actions,
        ui,
        ctrl,
        on_save_snapshot_bus_send,
        |c: &mut DesktopController| c.save_snapshot_bus_send()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_snapshot_bus_send,
        SharedString,
        |c: &mut DesktopController, target: SharedString| {
            c.select_snapshot_bus_send(target.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_delete_snapshot_bus_send,
        SharedString,
        |c: &mut DesktopController, target: SharedString| {
            c.delete_snapshot_bus_send(target.as_str());
        }
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_remove_snapshot_bus_gain(
            move |snapshot_id: SharedString, bus_id: SharedString| {
                if let Some(ui) = ui_weak.upgrade() {
                    let mut c = ctrl_ref.borrow_mut();
                    pull_forms_from_ui(&ui, &mut c);
                    c.remove_snapshot_bus_gain(snapshot_id.as_str(), bus_id.as_str());
                    sync_state_to_ui(&ui, &mut c);
                }
            },
        );
    }
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_snapshot,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.select_snapshot(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_snapshot,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.remove_snapshot(id.as_str());
        }
    );

    bind_action!(
        actions,
        ui,
        ctrl,
        on_save_event_action,
        |c: &mut DesktopController| c.save_event_action()
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_add_event_action,
        |c: &mut DesktopController| c.add_event_action()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_rename_event,
        SharedString,
        |c: &mut DesktopController, new_id: SharedString| {
            c.rename_selected_event(new_id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_event_target,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_event_target(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_event_snapshot_name,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_event_snapshot_name(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_event_rtpc_param,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_event_rtpc_param(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_event_condition_param,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_event_condition_param(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_event_start_region,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_event_start_region(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_event_target_region,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_event_target_region(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_event_transition_region,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_event_transition_region(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_event_stinger_ref_track,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_event_stinger_ref_track(selection.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_enable_music_fsm,
        |c: &mut DesktopController| c.enable_music_fsm()
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_clear_music_fsm,
        |c: &mut DesktopController| c.clear_music_fsm()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_music_fsm_initial_state,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_music_fsm_initial_state(selection.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_start_new_music_state,
        |c: &mut DesktopController| c.start_new_music_state()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_music_state,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.select_music_state(id.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_save_music_state,
        |c: &mut DesktopController| c.save_music_state()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_music_state,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.remove_music_state(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_rename_music_state,
        SharedString,
        |c: &mut DesktopController, new_id: SharedString| {
            c.rename_selected_music_state(new_id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_music_fsm_state_sound,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_music_fsm_state_sound(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_music_fsm_state_region,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_music_fsm_state_region(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_music_fsm_state_snapshot,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_music_fsm_state_snapshot(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_music_fsm_edge_scope,
        i32,
        |c: &mut DesktopController, scope: i32| {
            c.select_music_fsm_edge_scope(scope);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_music_fsm_edge,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.select_music_fsm_edge(idx);
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_cancel_music_fsm_edge_edit,
        |c: &mut DesktopController| c.cancel_music_fsm_edge_edit()
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_commit_music_fsm_edge,
        |c: &mut DesktopController| c.commit_music_fsm_edge()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_music_fsm_edge,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.remove_music_fsm_edge(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_music_fsm_edge_up,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_music_fsm_edge_up(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_music_fsm_edge_down,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_music_fsm_edge_down(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_music_fsm_edge_target,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_music_fsm_edge_target_state(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_music_fsm_edge_transition,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_music_fsm_edge_transition_region(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_music_fsm_edge_stinger,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_music_fsm_edge_stinger(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_music_fsm_cond_param,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_music_fsm_cond_param(selection.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_commit_music_fsm_condition,
        |c: &mut DesktopController| c.commit_music_fsm_condition()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_music_fsm_condition,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.select_music_fsm_condition(idx);
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_cancel_music_fsm_condition_edit,
        |c: &mut DesktopController| c.cancel_music_fsm_condition_edit()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_music_fsm_condition,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.remove_music_fsm_condition(idx);
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_reset_event_form,
        |c: &mut DesktopController| c.reset_event_form()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_event_action_type_changed,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.set_event_action_type_index(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_event_action,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.select_event_action(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_event_action,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.remove_event_action(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_event_action_up,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_event_action_up(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_move_event_action_down,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.move_event_action_down(idx);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_event,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.select_event(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_event,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.remove_event(id.as_str());
        }
    );

    bind_action!(
        actions,
        ui,
        ctrl,
        on_save_rtpc_param,
        |c: &mut DesktopController| c.save_rtpc_param()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_rename_rtpc_param,
        SharedString,
        |c: &mut DesktopController, new_id: SharedString| {
            c.rename_selected_rtpc(new_id.as_str());
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_reset_rtpc_form,
        |c: &mut DesktopController| c.reset_rtpc_form()
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_rtpc_param,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.select_rtpc_param(id.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_rtpc_param,
        SharedString,
        |c: &mut DesktopController, id: SharedString| {
            c.remove_rtpc_param(id.as_str());
        }
    );

    bind_action!(
        actions,
        ui,
        ctrl,
        on_save_asset,
        |c: &mut DesktopController| c.save_asset()
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_browse_wav_for_asset(move || {
            run_open_wav_dialog_flow(
                &ui_weak,
                &ctrl_ref,
                &dialog_open_ref,
                DesktopController::apply_selected_wav_for_asset,
            );
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_batch_import_wavs(move || {
            run_batch_import_wavs_dialog_flow(&ui_weak, &ctrl_ref, &dialog_open_ref);
        });
    }
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_batch_import_bus_id,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_batch_import_bus_id(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_pick_batch_import_bank_id,
        SharedString,
        |c: &mut DesktopController, selection: SharedString| {
            c.pick_batch_import_bank_id(selection.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_select_asset,
        SharedString,
        |c: &mut DesktopController, stem: SharedString| {
            c.select_asset(stem.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_validate_asset,
        SharedString,
        |c: &mut DesktopController, stem: SharedString| {
            c.validate_asset(stem.as_str());
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_remove_asset,
        SharedString,
        |c: &mut DesktopController, stem: SharedString| {
            c.remove_asset(stem.as_str());
        }
    );

    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_browse_export_output_dir(move || {
            run_folder_dialog_flow(
                &ui_weak,
                &ctrl_ref,
                &dialog_open_ref,
                DesktopController::export_output_folder_initial_dir,
                |d, dir| d.pick_export_output_folder(dir),
                DesktopController::apply_selected_export_output_folder,
            );
        });
    }
    bind_action!(
        actions,
        ui,
        ctrl,
        on_apply_export_settings,
        |c: &mut DesktopController| c.apply_export_settings()
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_apply_sequencer_config,
        |c: &mut DesktopController| c.apply_sequencer_config()
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_clear_sequencer_config,
        |c: &mut DesktopController| c.clear_sequencer_config()
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_run_preflight,
        |c: &mut DesktopController| c.run_preflight()
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_plan_export,
        |c: &mut DesktopController| c.plan_export()
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_export_package,
        |c: &mut DesktopController| c.export_package()
    );

    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let dialog_open_ref = Arc::clone(&dialog_open);
        actions.on_confirm_unsaved_save(move || {
            let should_hide = run_save_dialog_flow(
                &ui_weak,
                &ctrl_ref,
                &dialog_open_ref,
                DesktopController::prepare_save_project,
                DesktopController::confirm_unsaved_save_directly,
                DesktopController::apply_confirm_unsaved_save_dialog_result,
            );
            if should_hide && let Some(ui) = ui_weak.upgrade() {
                let _ = ui.hide();
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_confirm_unsaved_discard(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let should_hide = {
                    let mut c = ctrl_ref.borrow_mut();
                    pull_forms_from_ui(&ui, &mut c);
                    let hide = c.confirm_unsaved_discard();
                    sync_state_to_ui(&ui, &mut c);
                    hide
                };
                if should_hide {
                    let _ = ui.hide();
                }
            }
        });
    }
    bind_action!(
        actions,
        ui,
        ctrl,
        on_confirm_unsaved_cancel,
        |c: &mut DesktopController| c.confirm_unsaved_cancel()
    );

    // Inline RTPC binding & curve editor callbacks (0=Bus, 1=SnapshotBus, 2=Sound)
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_select_target(move |ctx_idx: i32, target_idx: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.select_rtpc_target_index(ctx, target_idx);
                sync_rtpc_context_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_select_binding(move |ctx_idx: i32, target_idx: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.select_rtpc_target_index(ctx, target_idx);
                sync_rtpc_context_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_pick_game_param(move |ctx_idx: i32, selection: SharedString| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_rtpc_context_scalars(&ui, &mut c, ctx);
                c.pick_rtpc_game_param(ctx, selection.as_str());
                sync_rtpc_context_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_pick_send_target(move |ctx_idx: i32, selection: SharedString| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_rtpc_context_scalars(&ui, &mut c, ctx);
                c.pick_rtpc_send_target(ctx, selection.as_str());
                sync_rtpc_context_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_set_curve_mode(move |ctx_idx: i32, mode_idx: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_rtpc_context_scalars(&ui, &mut c, ctx);
                c.set_rtpc_curve_mode(ctx, mode_idx);
                sync_rtpc_context_to_ui(&ui, &c, ctx);
                ui.invoke_focus_shortcuts();
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_set_preset_type(move |ctx_idx: i32, preset_idx: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_rtpc_context_scalars(&ui, &mut c, ctx);
                c.set_rtpc_preset_type(ctx, preset_idx);
                sync_rtpc_preview_only_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_draft_edited(move |ctx_idx: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_rtpc_context_scalars(&ui, &mut c, ctx);
                sync_rtpc_preview_only_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_point_x_edited(move |ctx_idx: i32, point_idx: i32, value: SharedString| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
                && let Ok(idx) = usize::try_from(point_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                c.edit_rtpc_point_x(ctx, idx, value.into());
                sync_rtpc_preview_only_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_point_y_edited(move |ctx_idx: i32, point_idx: i32, value: SharedString| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
                && let Ok(idx) = usize::try_from(point_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                c.edit_rtpc_point_y(ctx, idx, value.into());
                sync_rtpc_preview_only_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_add_point(move |ctx_idx: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_rtpc_context_scalars(&ui, &mut c, ctx);
                c.add_rtpc_point(ctx);
                sync_rtpc_context_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_remove_point(move |ctx_idx: i32, point_idx: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
                && let Ok(idx) = usize::try_from(point_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_rtpc_context_scalars(&ui, &mut c, ctx);
                c.remove_rtpc_point(ctx, idx);
                sync_rtpc_context_to_ui(&ui, &c, ctx);
                if c.status_is_error {
                    let state = ui.global::<AppState>();
                    state.set_status_banner(c.status_banner.clone().into());
                    state.set_status_is_error(true);
                } else {
                    ui.invoke_focus_shortcuts();
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_probe_moved(move |ctx_idx: i32, u: f32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                c.update_rtpc_probe(ctx, f64::from(u));
                sync_rtpc_preview_only_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_probe_cleared(move |ctx_idx: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                c.clear_rtpc_probe(ctx);
                sync_rtpc_preview_only_to_ui(&ui, &c, ctx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_canvas_resized(move |ctx_idx: i32, width: i32, height: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
                && width > 0
                && height > 0
            {
                let dpr = window_scale_factor(&ui);
                let mut c = ctrl_ref.borrow_mut();
                let dpr_changed = c.set_rtpc_canvas_dpr_all(dpr);
                if c.set_rtpc_canvas_size(ctx, width as u32, height as u32, dpr) || dpr_changed {
                    sync_rtpc_preview_only_to_ui(&ui, &c, ctx);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_save_binding(move |ctx_idx: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.save_rtpc_binding(ctx);
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_rtpc_remove_binding(move |ctx_idx: i32, target_idx: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && let Some(ctx) = RtpcEditorContext::from_index(ctx_idx)
            {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.remove_rtpc_binding_index(ctx, target_idx);
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let timer_ref = Rc::clone(&audition_timer);
        actions.on_audition_toggle_transport(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let is_playing = {
                    let mut c = ctrl_ref.borrow_mut();
                    pull_smart_loop_timing_fields_from_ui(&ui, &mut c);
                    c.toggle_audition_transport();
                    sync_audition_only_to_ui(&ui, &mut c)
                };
                update_audition_timer(&timer_ref, &ui_weak, &ctrl_ref, is_playing);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let timer_ref = Rc::clone(&audition_timer);
        actions.on_audition_toggle_shortcut(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let is_playing = {
                    let mut c = ctrl_ref.borrow_mut();
                    pull_smart_loop_timing_fields_from_ui(&ui, &mut c);
                    c.toggle_audition_shortcut();
                    sync_audition_only_to_ui(&ui, &mut c)
                };
                update_audition_timer(&timer_ref, &ui_weak, &ctrl_ref, is_playing);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let timer_ref = Rc::clone(&audition_timer);
        actions.on_audition_toggle_sound(move |sound_id: SharedString| {
            if let Some(ui) = ui_weak.upgrade() {
                let is_playing = {
                    let mut c = ctrl_ref.borrow_mut();
                    pull_smart_loop_timing_fields_from_ui(&ui, &mut c);
                    c.toggle_audition_sound(sound_id.as_str());
                    sync_audition_only_to_ui(&ui, &mut c)
                };
                update_audition_timer(&timer_ref, &ui_weak, &ctrl_ref, is_playing);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let timer_ref = Rc::clone(&audition_timer);
        actions.on_audition_smart_loop_region(move |region_id: SharedString| {
            if let Some(ui) = ui_weak.upgrade() {
                let is_playing = {
                    let mut c = ctrl_ref.borrow_mut();
                    pull_smart_loop_timing_fields_from_ui(&ui, &mut c);
                    c.audition_active_smart_loop_region(region_id.as_str());
                    sync_audition_only_to_ui(&ui, &mut c)
                };
                update_audition_timer(&timer_ref, &ui_weak, &ctrl_ref, is_playing);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let timer_ref = Rc::clone(&audition_timer);
        actions.on_audition_stop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let is_playing = {
                    let mut c = ctrl_ref.borrow_mut();
                    c.stop_audition();
                    sync_audition_only_to_ui(&ui, &mut c)
                };
                update_audition_timer(&timer_ref, &ui_weak, &ctrl_ref, is_playing);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_set_audition_volume(move |vol: f32| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                c.set_audition_volume(vol);
                let _ = sync_audition_only_to_ui(&ui, &mut c);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_set_audition_loop_enabled(move |looped: bool| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                c.set_audition_loop_enabled(looped);
                ui.global::<AppState>()
                    .set_audition_loop_enabled(c.audition_loop_enabled());
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_set_audition_quantize_mode(move |idx: i32| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                c.set_audition_quantize_mode_index(idx);
                ui.global::<AppState>()
                    .set_audition_quantize_index(c.audition_quantize_mode_index());
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_pick_audition_bridge_region(move |selection: SharedString| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                c.pick_audition_bridge_region(selection.as_str());
                let state = ui.global::<AppState>();
                let bridge_picker = c.smart_loop_audition_bridge_picker();
                state.set_audition_bridge_options(string_model(bridge_picker.options));
                state.set_audition_bridge_index(bridge_picker.selected_index);
                state.set_audition_bridge_missing(bridge_picker.is_missing);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_set_smart_loop_grid_visible(move |visible: bool| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                c.set_smart_loop_grid_visible(visible);
                sync_smart_loop_beat_grid_to_ui(&ui, &c);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_smart_loop_grid_params_edited(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                pull_smart_loop_timing_fields_from_ui(&ui, &mut c);
                c.refresh_active_audition_grid_from_form();
                sync_smart_loop_beat_grid_to_ui(&ui, &c);
                let _ = sync_audition_only_to_ui(&ui, &mut c);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        actions.on_clear_audition_error(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                c.clear_audition_error();
                let _ = sync_audition_only_to_ui(&ui, &mut c);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(&ctrl);
        let timer_ref = Rc::clone(&audition_timer);
        let dialog_open_ref = Arc::clone(&dialog_open);
        ui.window().on_close_requested(move || {
            if dialog_open_ref.load(Ordering::Acquire) {
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            let mut c = ctrl_ref.borrow_mut();
            if c.request_close_window() {
                timer_ref.stop();
                c.stop_audition();
                slint::CloseRequestResponse::HideWindow
            } else {
                if let Some(ui) = ui_weak.upgrade() {
                    sync_state_to_ui(&ui, &mut c);
                }
                slint::CloseRequestResponse::KeepWindowShown
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let state = ui.global::<AppState>();
                state.set_rtpc_layout_sync_tick(state.get_rtpc_layout_sync_tick().wrapping_add(1));
            }
        });
    }

    let run_result = ui.run();
    audition_timer.stop();
    let _ = PENDING_SAVE_COMPLETION.with_borrow_mut(Option::take);
    let _ = PENDING_MULTI_WAV_COMPLETION.with_borrow_mut(Option::take);
    ctrl.borrow_mut().stop_audition();
    run_result?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{UiStructuralFocusState, should_restore_shortcut_focus};

    fn base_state() -> UiStructuralFocusState {
        UiStructuralFocusState {
            active_tab: 8,
            mixer_subview_mode: 0,
            music_fsm_enabled: true,
            music_fsm_edge_scope: 0,
            sound_kind_index: 0,
            event_action_index: 0,
            bus_filter_type_index: 0,
            snap_filter_type_index: 0,
            sound_spatial_mode_index: 0,
            sequencer_configured: true,
            unsaved_prompt_open: false,

            active_bus_empty: false,
            active_sound_empty: false,
            active_bank_empty: false,
            active_snapshot_empty: false,
            active_event_empty: false,
            active_rtpc_empty: false,
            active_music_state_empty: false,
            smart_loop_region_unselected: false,
            container_source_selected: true,
            layered_layer_selected: true,
            switch_entry_unselected: false,
            scatterer_source_selected: true,
            smart_loop_magnet_selected: true,
            music_fsm_edge_selected: true,
            music_fsm_cond_selected: true,

            diagnostics_dock_expanded: true,
            explorer_buses_expanded: true,
            explorer_sounds_expanded: true,
            explorer_banks_expanded: true,
            explorer_snapshots_expanded: true,
            explorer_events_expanded: true,
            explorer_rtpc_expanded: true,
            explorer_music_fsm_expanded: true,
            explorer_assets_expanded: true,

            list_lengths: [2; 22],
        }
    }

    #[test]
    fn restores_shortcut_focus_on_clear_and_enable_music_fsm() {
        let active = base_state();
        let mut cleared = active.clone();
        cleared.music_fsm_enabled = false;
        assert!(should_restore_shortcut_focus(&active, &cleared));
        assert!(should_restore_shortcut_focus(&cleared, &active));
    }

    #[test]
    fn restores_shortcut_focus_on_tab_sequencer_modal_and_unmount_transitions() {
        let prev = base_state();

        let mut tab_switched = prev.clone();
        tab_switched.active_tab = 4;
        assert!(should_restore_shortcut_focus(&prev, &tab_switched));

        let mut seq_cleared = prev.clone();
        seq_cleared.sequencer_configured = false;
        assert!(should_restore_shortcut_focus(&prev, &seq_cleared));

        let mut row_removed = prev.clone();
        row_removed.list_lengths[16] = 1;
        assert!(should_restore_shortcut_focus(&prev, &row_removed));

        let mut edge_cancelled = prev.clone();
        edge_cancelled.music_fsm_edge_selected = false;
        assert!(should_restore_shortcut_focus(&prev, &edge_cancelled));

        let mut dock_collapsed = prev.clone();
        dock_collapsed.diagnostics_dock_expanded = false;
        assert!(should_restore_shortcut_focus(&prev, &dock_collapsed));

        let mut modal_open = prev.clone();
        modal_open.unsaved_prompt_open = true;
        assert!(should_restore_shortcut_focus(&prev, &modal_open));
        assert!(should_restore_shortcut_focus(&modal_open, &prev));
    }

    #[test]
    fn does_not_steal_focus_when_structural_state_is_unchanged() {
        let prev = base_state();
        let next = prev.clone();
        assert!(!should_restore_shortcut_focus(&prev, &next));

        let mut row_added = prev.clone();
        row_added.list_lengths[16] = 3;
        assert!(!should_restore_shortcut_focus(&prev, &row_added));

        let mut selected_item = prev.clone();
        selected_item.music_fsm_edge_selected = false;
        assert!(!should_restore_shortcut_focus(&selected_item, &prev));
    }
}
