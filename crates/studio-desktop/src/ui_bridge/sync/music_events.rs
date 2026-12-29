//! Events, Music FSM, diagnostics, RTPC/asset forms, reference pickers, and export state sync.

use slint::{ComponentHandle, Model, SharedString};

use crate::controller::{DesktopController, RtpcEditorContext, format_event_action_summary};
use crate::ui_bridge::sync::rtpc_audition::sync_rtpc_context_to_ui;
use crate::ui_bridge::{string_model, to_model, window_scale_factor};
use crate::{
    AppState, DiagnosticRow, EventActionRow, FsmGraphEdgeChipItem, FsmGraphGlobalEdgeItem,
    FsmGraphNodeItem, MainWindow, MusicFsmConditionRow, MusicFsmEdgeRow, MusicFsmStateCard,
};

pub(super) fn sync_event_state(state: &AppState<'_>, ctrl: &DesktopController) {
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
    state.set_active_event_actions(to_model(active_action_rows));
    state.set_event_form_selected_action_index(selected_action_index.map_or(-1, |idx| idx as i32));
}

pub(super) fn sync_diagnostics_list(state: &AppState<'_>, ctrl: &DesktopController) {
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
    state.set_diagnostics(to_model(diag_rows));
}

pub(super) fn sync_event_form(state: &AppState<'_>, ctrl: &DesktopController) {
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
}

pub(in crate::ui_bridge) fn sync_music_fsm_graph_only_to_ui(
    ui: &MainWindow,
    ctrl: &mut DesktopController,
) {
    let state = ui.global::<AppState>();
    let dpr = window_scale_factor(ui);
    let _ = ctrl.set_music_fsm_graph_dpr(dpr);
    state.set_music_fsm_view_mode(ctrl.music_fsm_view_mode);

    if !ctrl.music_fsm_enabled() {
        state.set_music_fsm_state_edge_count(0);
        state.set_music_fsm_unreachable_count(0);
        state.set_music_fsm_graph_has_back_edge(false);
        state.set_music_fsm_graph_has_bridge_edge(false);
        state.set_music_fsm_graph_width(crate::fsm_graph::DEFAULT_VIEWPORT_W as f32);
        state.set_music_fsm_graph_height(crate::fsm_graph::DEFAULT_VIEWPORT_H as f32);
        state.set_music_fsm_graph_pan_x(0.0);
        state.set_music_fsm_graph_pan_y(0.0);
        state.set_music_fsm_graph_overscan(crate::fsm_graph::EDGE_CANVAS_OVERSCAN_PX as f32);
        state.set_music_fsm_graph_tile_size(24.0);
        state.set_music_fsm_graph_zoom(1.0);
        state.set_music_fsm_graph_zoom_label("100%".into());
        state.set_music_fsm_graph_dot_tile(slint::Image::default());
        state.set_music_fsm_graph_image(slint::Image::default());
        state.set_music_fsm_graph_nodes(to_model(Vec::new()));
        state.set_music_fsm_graph_edges(to_model(Vec::new()));
        state.set_music_fsm_graph_global_edges(to_model(Vec::new()));
        return;
    }

    let proj = ctrl.music_fsm_graph_projection(dpr as f32);
    let cam = proj.camera;
    let graph_image = slint::Image::from_rgba8(
        slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
            &proj.image.rgba,
            proj.image.width,
            proj.image.height,
        ),
    );
    let dot_tile_image = slint::Image::from_rgba8(
        slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
            &proj.dot_grid_tile.rgba,
            proj.dot_grid_tile.width,
            proj.dot_grid_tile.height,
        ),
    );
    let nodes: Vec<FsmGraphNodeItem> = proj
        .layout
        .nodes
        .iter()
        .map(|n| FsmGraphNodeItem {
            state_id: n.state_id.clone().into(),
            sound_id: n.sound_id.clone().into(),
            sequencer_region: n.sequencer_region.clone().into(),
            active_snapshot: n.active_snapshot.clone().into(),
            outgoing_edge_count: n.outgoing_edge_count as i32,
            world_x: n.x as f32,
            world_y: n.y as f32,
            world_w: n.width as f32,
            world_h: n.height as f32,
            is_initial: n.is_initial,
            is_unreachable: n.is_unreachable,
            is_selected: n.is_selected,
            is_global_target: n.is_global_target,
        })
        .collect();
    let edges: Vec<FsmGraphEdgeChipItem> = proj
        .layout
        .edges
        .into_iter()
        .map(|e| FsmGraphEdgeChipItem {
            source_state_id: e.source_state_id.into(),
            target_state_id: e.target_state_id.into(),
            edge_index: e.edge_index as i32,
            kind: e.kind.as_slint_int(),
            has_transition_region: e.has_transition_region,
            has_stinger: e.has_stinger,
            condition_count: e.condition_count as i32,
            chip_label: e.chip_label.into(),
            world_label_x: e.label_x as f32,
            world_label_y: e.label_y as f32,
            is_selected: e.is_selected,
            is_connected_to_selected_state: e.is_connected_to_selected_state,
        })
        .collect();
    let global_edges: Vec<FsmGraphGlobalEdgeItem> = proj
        .layout
        .global_edges
        .into_iter()
        .map(|g| FsmGraphGlobalEdgeItem {
            index: g.index as i32,
            target_state: g.target_state.into(),
            chip_label: g.chip_label.into(),
            has_transition_region: g.has_transition_region,
            selected: g.selected,
        })
        .collect();

    state.set_music_fsm_state_edge_count(proj.layout.state_edge_count as i32);
    state.set_music_fsm_unreachable_count(proj.layout.unreachable_count as i32);
    state.set_music_fsm_graph_has_back_edge(proj.layout.has_back_edge);
    state.set_music_fsm_graph_has_bridge_edge(proj.layout.has_bridge_edge);
    state.set_music_fsm_graph_width(cam.viewport_w as f32);
    state.set_music_fsm_graph_height(cam.viewport_h as f32);
    state.set_music_fsm_graph_pan_x(cam.pan_x as f32);
    state.set_music_fsm_graph_pan_y(cam.pan_y as f32);
    state.set_music_fsm_graph_overscan(proj.edge_overscan as f32);
    state.set_music_fsm_graph_tile_size(proj.dot_grid_tile_size as f32);
    state.set_music_fsm_graph_zoom(cam.zoom as f32);
    state.set_music_fsm_graph_zoom_label(format!("{}%", (cam.zoom * 100.0).round() as i32).into());
    state.set_music_fsm_graph_dot_tile(dot_tile_image);
    state.set_music_fsm_graph_image(graph_image);
    state.set_music_fsm_graph_nodes(to_model(nodes));
    state.set_music_fsm_graph_edges(to_model(edges));
    state.set_music_fsm_graph_global_edges(to_model(global_edges));
}

/// Camera-only sync for pan/zoom/fit/resize/DPR updates — never rebuilds Slint `VecModel`s.
pub(in crate::ui_bridge) fn sync_music_fsm_graph_camera_only_to_ui(
    ui: &MainWindow,
    ctrl: &mut DesktopController,
) {
    let state = ui.global::<AppState>();
    let has_states = ctrl
        .snapshot
        .music_fsm
        .as_ref()
        .is_some_and(|fsm| !fsm.states.is_empty());
    if !ctrl.music_fsm_enabled()
        || (state.get_music_fsm_graph_nodes().row_count() == 0 && has_states)
    {
        sync_music_fsm_graph_only_to_ui(ui, ctrl);
        return;
    }

    let dpr = window_scale_factor(ui);
    let _ = ctrl.set_music_fsm_graph_dpr(dpr);
    let prev_zoom = state.get_music_fsm_graph_zoom();
    let prev_tile_size = state.get_music_fsm_graph_tile_size();
    let proj = ctrl.music_fsm_graph_projection(dpr as f32);
    let cam = proj.camera;
    let graph_image = slint::Image::from_rgba8(
        slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
            &proj.image.rgba,
            proj.image.width,
            proj.image.height,
        ),
    );
    let next_zoom = cam.zoom as f32;
    let next_tile_size = proj.dot_grid_tile_size as f32;

    state.set_music_fsm_graph_width(cam.viewport_w as f32);
    state.set_music_fsm_graph_height(cam.viewport_h as f32);
    state.set_music_fsm_graph_pan_x(cam.pan_x as f32);
    state.set_music_fsm_graph_pan_y(cam.pan_y as f32);
    state.set_music_fsm_graph_overscan(proj.edge_overscan as f32);
    state.set_music_fsm_graph_zoom(next_zoom);
    state.set_music_fsm_graph_zoom_label(format!("{}%", (cam.zoom * 100.0).round() as i32).into());
    if (prev_zoom - next_zoom).abs() > 1e-4 || (prev_tile_size - next_tile_size).abs() > 1e-3 {
        let dot_tile_image = slint::Image::from_rgba8(
            slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                &proj.dot_grid_tile.rgba,
                proj.dot_grid_tile.width,
                proj.dot_grid_tile.height,
            ),
        );
        state.set_music_fsm_graph_tile_size(next_tile_size);
        state.set_music_fsm_graph_dot_tile(dot_tile_image);
    }
    state.set_music_fsm_graph_image(graph_image);
}

pub(super) fn sync_music_fsm_state(
    ui: &MainWindow,
    state: &AppState<'_>,
    ctrl: &mut DesktopController,
) {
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
    state.set_music_fsm_state_cards(to_model(fsm_cards));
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
    state.set_music_fsm_edges(to_model(fsm_edge_rows));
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
    state.set_music_fsm_edge_conditions(to_model(fsm_cond_rows));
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
    sync_music_fsm_graph_only_to_ui(ui, ctrl);
    state.set_music_fsm_graph_layout_sync_tick(
        state.get_music_fsm_graph_layout_sync_tick().wrapping_add(1),
    );
}

pub(super) fn sync_rtpc_and_asset_forms(
    ui: &MainWindow,
    state: &AppState<'_>,
    ctrl: &DesktopController,
) {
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
}

pub(super) fn sync_reference_pickers(
    state: &AppState<'_>,
    ctrl: &DesktopController,
    avail_sounds_len: usize,
) {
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
}

pub(super) fn sync_export_and_sequencer_state(state: &AppState<'_>, ctrl: &DesktopController) {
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
    state.set_export_preview_lines(to_model(preview_lines));
}
