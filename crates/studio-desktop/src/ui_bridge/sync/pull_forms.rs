//! Pulling editable form fields from Slint `AppState` back into `DesktopController`.

use slint::ComponentHandle;

use crate::controller::{DesktopController, RtpcEditorContext};
use crate::{AppState, MainWindow};

/// Copies only live `SmartLoop` timing draft fields (`bpm`, `beats_per_bar`, `crossfade`)
/// without disturbing text-input focus or project dirty state.
pub(in crate::ui_bridge) fn pull_smart_loop_timing_fields_from_ui(
    ui: &MainWindow,
    ctrl: &mut DesktopController,
) {
    let state = ui.global::<AppState>();
    ctrl.sound_form.smart_loop_bpm = state.get_smart_loop_bpm().into();
    ctrl.sound_form.smart_loop_beats_per_bar = state.get_smart_loop_beats_per_bar().into();
    ctrl.sound_form.smart_loop_crossfade = state.get_smart_loop_crossfade().into();
}

pub(in crate::ui_bridge) fn pull_rtpc_context_scalars(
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

fn pull_bus_and_sound_forms(state: &AppState<'_>, ctrl: &mut DesktopController) {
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
}

fn pull_bank_snapshot_event_forms(state: &AppState<'_>, ctrl: &mut DesktopController) {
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
}

fn pull_music_fsm_and_rtpc_forms(
    ui: &MainWindow,
    state: &AppState<'_>,
    ctrl: &mut DesktopController,
) {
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
}

fn pull_project_export_and_filter_forms(state: &AppState<'_>, ctrl: &mut DesktopController) {
    ctrl.project_path_input = state.get_project_path_input().into();
    ctrl.project_name_input = state.get_project_name().into();
    ctrl.target_console_version_input = state.get_target_console_version().into();
    ctrl.target_console_commit_input = state.get_target_console_commit().into();
    ctrl.source_wav_dir_input = state.get_source_wav_dir().into();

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

pub(in crate::ui_bridge) fn pull_forms_from_ui(ui: &MainWindow, ctrl: &mut DesktopController) {
    let state = ui.global::<AppState>();
    pull_project_export_and_filter_forms(&state, ctrl);
    pull_bus_and_sound_forms(&state, ctrl);
    pull_bank_snapshot_event_forms(&state, ctrl);
    pull_music_fsm_and_rtpc_forms(ui, &state, ctrl);
}
