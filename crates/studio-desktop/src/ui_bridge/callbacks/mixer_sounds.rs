//! Buses, Visual Mixer, Sounds (Leaf/Composite/SmartLoop), Banks, and Snapshots callbacks.

use std::rc::Rc;
use std::sync::Arc;

use slint::{ComponentHandle, SharedString};

use crate::controller::DesktopController;
use crate::ui_bridge::callbacks::CallbackContext;
use crate::ui_bridge::dialog_flows::run_open_wav_dialog_flow;
use crate::ui_bridge::sync::{pull_forms_from_ui, sync_state_to_ui};

pub(super) fn bind_buses_and_mixer(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;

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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
        actions.on_remove_bus_send(move |bus_id: SharedString, target: SharedString| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut c = ctrl_ref.borrow_mut();
                pull_forms_from_ui(&ui, &mut c);
                c.remove_bus_send(bus_id.as_str(), target.as_str());
                sync_state_to_ui(&ui, &mut c);
            }
        });
    }
}

pub(super) fn bind_sounds_and_smart_loop(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;
    let dialog_open = ctx.dialog_open;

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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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

    bind_composite_sound_callbacks(ctx);
    bind_smart_loop_callbacks(ctx);
}

fn bind_composite_sound_callbacks(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;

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
}

fn bind_smart_loop_callbacks(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;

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
}

pub(super) fn bind_banks_and_snapshots(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;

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
        let ctrl_ref = Rc::clone(ctrl);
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
        let ctrl_ref = Rc::clone(ctrl);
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
}
