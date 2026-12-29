//! Slint `AppActions` and window lifecycle callback registration.

mod events_audition;
mod mixer_sounds;
mod project;
mod rtpc_music;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::ComponentHandle;

use crate::controller::DesktopController;
use crate::ui_bridge::sync::sync_state_to_ui;
use crate::{AppActions, AppState, MainWindow};

pub(super) struct CallbackContext<'a> {
    pub(super) ui: &'a MainWindow,
    pub(super) actions: &'a AppActions<'a>,
    pub(super) ctrl: &'a Rc<RefCell<DesktopController>>,
    pub(super) audition_timer: &'a Rc<slint::Timer>,
    pub(super) spotlight_timer: &'a Rc<slint::Timer>,
    pub(super) dialog_open: &'a Arc<AtomicBool>,
}

pub(crate) fn bind_all_actions(
    ui: &MainWindow,
    ctrl: &Rc<RefCell<DesktopController>>,
    audition_timer: &Rc<slint::Timer>,
    spotlight_timer: &Rc<slint::Timer>,
    dialog_open: &Arc<AtomicBool>,
) {
    let actions = ui.global::<AppActions>();
    let ctx = CallbackContext {
        ui,
        actions: &actions,
        ctrl,
        audition_timer,
        spotlight_timer,
        dialog_open,
    };

    project::bind_lifecycle_and_navigation(&ctx);
    mixer_sounds::bind_buses_and_mixer(&ctx);
    mixer_sounds::bind_sounds_and_smart_loop(&ctx);
    mixer_sounds::bind_banks_and_snapshots(&ctx);
    events_audition::bind_events(&ctx);
    rtpc_music::bind_music_fsm(&ctx);
    rtpc_music::bind_rtpc_params(&ctx);
    project::bind_assets_export_and_modal(&ctx);
    rtpc_music::bind_inline_rtpc_editors(&ctx);
    events_audition::bind_audition_controls(&ctx);

    bind_window_close_and_initial_layout_sync(
        ui,
        ctrl,
        audition_timer,
        spotlight_timer,
        dialog_open,
    );
}

fn bind_window_close_and_initial_layout_sync(
    ui: &MainWindow,
    ctrl: &Rc<RefCell<DesktopController>>,
    audition_timer: &Rc<slint::Timer>,
    spotlight_timer: &Rc<slint::Timer>,
    dialog_open: &Arc<AtomicBool>,
) {
    {
        let ui_weak = ui.as_weak();
        let ctrl_ref = Rc::clone(ctrl);
        let timer_ref = Rc::clone(audition_timer);
        let spotlight_timer_ref = Rc::clone(spotlight_timer);
        let dialog_open_ref = Arc::clone(dialog_open);
        ui.window().on_close_requested(move || {
            if dialog_open_ref.load(Ordering::Acquire) {
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            let mut c = ctrl_ref.borrow_mut();
            if c.request_close_window() {
                timer_ref.stop();
                spotlight_timer_ref.stop();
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
                crate::window_chrome::apply_platform_window_chrome(ui.window());
                let state = ui.global::<AppState>();
                state.set_rtpc_layout_sync_tick(state.get_rtpc_layout_sync_tick().wrapping_add(1));
                state.set_music_fsm_graph_layout_sync_tick(
                    state.get_music_fsm_graph_layout_sync_tick().wrapping_add(1),
                );
                ui.global::<AppActions>().invoke_music_fsm_graph_sync_dpr();
            }
        });
    }
}
