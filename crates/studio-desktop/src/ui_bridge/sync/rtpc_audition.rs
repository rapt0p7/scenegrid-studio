//! Lightweight audition telemetry, beat grid, timer, and RTPC curve preview sync helpers.

use std::cell::RefCell;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::controller::{self, DesktopController, RtpcEditorContext};
use crate::ui_bridge::{string_model, to_model, window_scale_factor};
use crate::{
    AppState, BeatGridMarkerRow, MainWindow, RtpcBindingRow, RtpcCurveMarker, RtpcCurvePreview,
    RtpcPointRow, RtpcSectionMeta,
};

/// Lightweight telemetry-only sync used on 30 FPS audition timer ticks and quick controls.
///
/// Never triggers `sync_state_to_ui` or `invoke_focus_shortcuts()`, keeping text inputs undisturbed.
pub(in crate::ui_bridge) fn sync_audition_only_to_ui(
    ui: &MainWindow,
    ctrl: &mut DesktopController,
) -> bool {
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

pub(in crate::ui_bridge) fn sync_smart_loop_beat_grid_to_ui(
    ui: &MainWindow,
    ctrl: &DesktopController,
) {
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
    state.set_smart_loop_beat_grid_markers(to_model(markers));
}

pub(in crate::ui_bridge) fn sync_audition_controls_to_ui(
    ui: &MainWindow,
    ctrl: &DesktopController,
) {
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

pub(in crate::ui_bridge) fn update_audition_timer(
    timer: &Rc<slint::Timer>,
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    is_playing: bool,
) {
    if !is_playing {
        if timer.running() {
            timer.stop();
        }
        return;
    }
    if timer.running() {
        return;
    }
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

pub(in crate::ui_bridge) fn sync_rtpc_preview_only_to_ui(
    ui: &MainWindow,
    ctrl: &DesktopController,
    ctx: RtpcEditorContext,
) {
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
    let markers_model = to_model(markers);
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

pub(in crate::ui_bridge) fn sync_rtpc_context_to_ui(
    ui: &MainWindow,
    ctrl: &DesktopController,
    ctx: RtpcEditorContext,
) {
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

    let bindings_model = to_model(rows);
    let points_model = to_model(points);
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
