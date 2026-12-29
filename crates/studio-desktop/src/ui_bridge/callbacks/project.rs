//! Project lifecycle, navigation, explorer/filter, asset, export, and unsaved modal callbacks.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use slint::{ComponentHandle, SharedString};

use crate::AppState;
use crate::controller::{DesktopController, OpenProjectDialogAction};
use crate::ui_bridge::callbacks::CallbackContext;
use crate::ui_bridge::dialog_flows::{
    run_batch_import_wavs_dialog_flow, run_folder_dialog_flow, run_open_project_dialog_flow,
    run_open_wav_dialog_flow, run_save_dialog_flow,
};
use crate::ui_bridge::sync::{
    pull_forms_from_ui, sync_spotlight_only_to_ui, sync_state_to_ui, update_spotlight_timer,
};

pub(super) fn bind_lifecycle_and_navigation(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;
    let spotlight_timer = ctx.spotlight_timer;
    let dialog_open = ctx.dialog_open;

    bind_action!(
        actions,
        ui,
        ctrl,
        on_new_project,
        |c: &mut DesktopController| c.request_new_project()
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let spotlight_timer_ref = Rc::clone(spotlight_timer);
        let dialog_open_ref = Arc::clone(dialog_open);
        actions.on_select_tab(move |tab: i32| {
            if dialog_open_ref.load(Ordering::Acquire) {
                return;
            }
            if let Some(ui) = ui_weak.upgrade() {
                let is_active = {
                    let mut c = ctrl_ref.borrow_mut();
                    pull_forms_from_ui(&ui, &mut c);
                    c.select_tab(tab);
                    sync_state_to_ui(&ui, &mut c);
                    c.is_diagnostic_spotlight_active()
                };
                update_spotlight_timer(&spotlight_timer_ref, &ui_weak, &ctrl_ref, is_active);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        let spotlight_timer_ref = Rc::clone(spotlight_timer);
        let dialog_open_ref = Arc::clone(dialog_open);
        actions.on_toggle_mixer_subview(move || {
            if dialog_open_ref.load(Ordering::Acquire) {
                return;
            }
            if let Some(ui) = ui_weak.upgrade() {
                let is_active = {
                    let mut c = ctrl_ref.borrow_mut();
                    pull_forms_from_ui(&ui, &mut c);
                    c.toggle_mixer_subview();
                    sync_state_to_ui(&ui, &mut c);
                    c.is_diagnostic_spotlight_active()
                };
                update_spotlight_timer(&spotlight_timer_ref, &ui_weak, &ctrl_ref, is_active);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        let spotlight_timer_ref = Rc::clone(spotlight_timer);
        actions.on_navigate_to_diagnostic(move |idx: i32| {
            if let Some(ui) = ui_weak.upgrade() {
                let is_active = {
                    let mut c = ctrl_ref.borrow_mut();
                    pull_forms_from_ui(&ui, &mut c);
                    if let Ok(index) = usize::try_from(idx) {
                        c.navigate_to_diagnostic(index);
                    } else {
                        c.set_status_info(format!("Invalid diagnostic index {idx}."));
                    }
                    sync_state_to_ui(&ui, &mut c);
                    c.is_diagnostic_spotlight_active()
                };
                update_spotlight_timer(&spotlight_timer_ref, &ui_weak, &ctrl_ref, is_active);
                if is_active {
                    let ui_scroll = ui_weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_scroll.upgrade() {
                            let state = ui.global::<AppState>();
                            state.set_spotlight_scroll_tick(
                                state.get_spotlight_scroll_tick().wrapping_add(1),
                            );
                        }
                    });
                }
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        let spotlight_timer_ref = Rc::clone(spotlight_timer);
        actions.on_dismiss_diagnostic_spotlight(move || {
            if let Some(ui) = ui_weak.upgrade() {
                {
                    let mut c = ctrl_ref.borrow_mut();
                    c.clear_diagnostic_spotlight();
                    let _ = sync_spotlight_only_to_ui(&ui, &c);
                }
                update_spotlight_timer(&spotlight_timer_ref, &ui_weak, &ctrl_ref, false);
            }
        });
    }
    bind_action!(
        actions,
        ui,
        ctrl,
        on_toggle_diagnostics_dock,
        |c: &mut DesktopController| c.toggle_diagnostics_dock()
    );

    bind_explorer_and_filters(ctx);
}

fn bind_explorer_and_filters(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;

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
}

pub(super) fn bind_assets_export_and_modal(ctx: &CallbackContext<'_>) {
    let ui = ctx.ui;
    let actions = ctx.actions;
    let ctrl = ctx.ctrl;
    let dialog_open = ctx.dialog_open;

    bind_action!(
        actions,
        ui,
        ctrl,
        on_save_asset,
        |c: &mut DesktopController| c.save_asset()
    );
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
        let dialog_open_ref = Arc::clone(dialog_open);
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
        let ctrl_ref = Rc::clone(ctrl);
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
}
