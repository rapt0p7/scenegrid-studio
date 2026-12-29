//! Events tab and Audition / SmartLoop Beat Grid callbacks.

use std::rc::Rc;

use slint::{ComponentHandle, SharedString};

use crate::AppState;
use crate::controller::DesktopController;
use crate::ui_bridge::callbacks::CallbackContext;
use crate::ui_bridge::string_model;
use crate::ui_bridge::sync::{
    pull_smart_loop_timing_fields_from_ui, sync_audition_only_to_ui,
    sync_smart_loop_beat_grid_to_ui, update_audition_timer,
};

pub(super) fn bind_events(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;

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
}

pub(super) fn bind_audition_controls(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;
    let audition_timer = ctx.audition_timer;

    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        let timer_ref = Rc::clone(audition_timer);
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
        let ctrl_ref = Rc::clone(ctrl);
        let timer_ref = Rc::clone(audition_timer);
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
        let ctrl_ref = Rc::clone(ctrl);
        let timer_ref = Rc::clone(audition_timer);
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
        let ctrl_ref = Rc::clone(ctrl);
        let timer_ref = Rc::clone(audition_timer);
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
        let ctrl_ref = Rc::clone(ctrl);
        let timer_ref = Rc::clone(audition_timer);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_clear_audition_error(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                c.clear_audition_error();
                let _ = sync_audition_only_to_ui(&ui, &mut c);
            }
        });
    }
}
