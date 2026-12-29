//! Music FSM, RTPC Parameters tab, and inline RTPC binding/curve editor callbacks.

use std::rc::Rc;

use slint::{ComponentHandle, SharedString};

use crate::AppState;
use crate::controller::{DesktopController, RtpcEditorContext};
use crate::ui_bridge::callbacks::CallbackContext;
use crate::ui_bridge::sync::{
    pull_forms_from_ui, pull_rtpc_context_scalars, sync_music_fsm_graph_camera_only_to_ui,
    sync_rtpc_context_to_ui, sync_rtpc_preview_only_to_ui, sync_state_to_ui,
};
use crate::ui_bridge::window_scale_factor;

pub(super) fn bind_music_fsm(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;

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
        on_set_music_fsm_view_mode,
        i32,
        |c: &mut DesktopController, mode: i32| {
            c.set_music_fsm_view_mode(mode);
        }
    );
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_music_fsm_graph_select_node,
        SharedString,
        |c: &mut DesktopController, state_id: SharedString| {
            c.select_music_fsm_graph_node(state_id.as_str());
        }
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_music_fsm_graph_select_edge(move |src: SharedString, idx: i32| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.select_music_fsm_graph_edge(src.as_str(), idx);
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }
    bind_arg_action!(
        actions,
        ui,
        ctrl,
        on_music_fsm_graph_select_global_edge,
        i32,
        |c: &mut DesktopController, idx: i32| {
            c.select_music_fsm_graph_global_edge(idx);
        }
    );
    bind_action!(
        actions,
        ui,
        ctrl,
        on_music_fsm_graph_clear_edge_focus,
        |c: &mut DesktopController| c.clear_music_fsm_edge_focus()
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_music_fsm_graph_sync_dpr(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let dpr = window_scale_factor(&ui);
                let mut c = ctrl_ref.borrow_mut();
                if c.set_music_fsm_graph_dpr(dpr) {
                    sync_music_fsm_graph_camera_only_to_ui(&ui, &mut c);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_music_fsm_graph_viewport_resized(move |width: i32, height: i32| {
            if let Some(ui) = ui_weak.upgrade()
                && width > 0
                && height > 0
            {
                let dpr = window_scale_factor(&ui);
                let mut c = ctrl_ref.borrow_mut();
                if c.set_music_fsm_graph_viewport(width as f32, height as f32, dpr) {
                    sync_music_fsm_graph_camera_only_to_ui(&ui, &mut c);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_music_fsm_graph_zoom_in(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                if c.zoom_in_music_fsm_graph() {
                    sync_music_fsm_graph_camera_only_to_ui(&ui, &mut c);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_music_fsm_graph_zoom_out(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                if c.zoom_out_music_fsm_graph() {
                    sync_music_fsm_graph_camera_only_to_ui(&ui, &mut c);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_music_fsm_graph_reset_zoom(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                if c.reset_music_fsm_graph_zoom() {
                    sync_music_fsm_graph_camera_only_to_ui(&ui, &mut c);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_music_fsm_graph_fit(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                c.fit_music_fsm_graph_to_viewport();
                sync_music_fsm_graph_camera_only_to_ui(&ui, &mut c);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_music_fsm_graph_wheel_zoom(move |delta_y: f32, mouse_x: f32, mouse_y: f32| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                if c.wheel_zoom_music_fsm_graph(delta_y, mouse_x, mouse_y) {
                    sync_music_fsm_graph_camera_only_to_ui(&ui, &mut c);
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_music_fsm_graph_pan_by(move |dx: f32, dy: f32| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                if c.pan_music_fsm_graph_by(dx, dy) {
                    sync_music_fsm_graph_camera_only_to_ui(&ui, &mut c);
                }
            }
        });
    }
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
}

pub(super) fn bind_rtpc_params(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;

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
}

pub(super) fn bind_inline_rtpc_editors(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;

    // Inline RTPC binding & curve editor callbacks (0=Bus, 1=SnapshotBus, 2=Sound)
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
}
