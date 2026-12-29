//! Header, mixer, bus, sound, SmartLoop, bank, and snapshot state synchronization.

use crate::controller::{self, DesktopController};
use crate::ui_bridge::{string_model, to_model};
use crate::{
    AppState, ContainerSourceRow, LayeredLayerRow, MixerChannelRow, ScattererSourceRow,
    SmartLoopMagnetRow, SmartLoopRegionRow, SmartLoopTimelineSegment, SnapshotBusOverrideRow,
    SnapshotSendOverrideRow, SwitchEntryRow,
};

pub(super) fn sync_header_and_mixer_state(state: &AppState<'_>, ctrl: &DesktopController) {
    let status = ctrl.application_status();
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
    state.set_mixer_channels(to_model(mixer_rows));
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
}

pub(super) fn sync_available_and_active_ids(
    state: &AppState<'_>,
    ctrl: &DesktopController,
) -> usize {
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
    avail_sounds_len
}

pub(super) fn sync_bus_and_sound_forms(state: &AppState<'_>, ctrl: &DesktopController) {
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

    sync_composite_sound_forms(state, ctrl);
}

fn sync_composite_sound_forms(state: &AppState<'_>, ctrl: &DesktopController) {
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
    state.set_container_sources(to_model(container_source_rows));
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
    state.set_layered_layers(to_model(layered_layer_rows));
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
    state.set_switch_entries(to_model(switch_entry_rows));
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
    state.set_scatterer_sources(to_model(scatterer_source_rows));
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
}

pub(super) fn sync_smart_loop_state(state: &AppState<'_>, ctrl: &DesktopController) {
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
    state.set_smart_loop_timeline_segments(to_model(timeline_segments));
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
    state.set_smart_loop_regions(to_model(sl_region_rows));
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
    state.set_smart_loop_magnets(to_model(sl_magnet_rows));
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
}

pub(super) fn sync_bank_and_snapshot_state(state: &AppState<'_>, ctrl: &DesktopController) {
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
    state.set_active_snapshot_bus_overrides(to_model(active_bus_override_rows));
    state.set_active_snapshot_bus_sends(to_model(active_send_rows));
}

pub(super) fn sync_bank_and_snapshot_forms(state: &AppState<'_>, ctrl: &DesktopController) {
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
}
