// Prevent console window in addition to Slint window in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod canvas;
mod controller;
mod dialogs;
mod fsm_graph;
mod ui_bridge;
mod window_chrome;

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use controller::DesktopController;

slint::include_modules!();

fn main() -> Result<(), Box<dyn Error>> {
    let ctrl = Rc::new(RefCell::new(DesktopController::with_audio_backend(
        Box::new(audio::CpalAudioBackend::new()),
    )));
    let dialog_open = Arc::new(AtomicBool::new(false));
    let ui = MainWindow::new()?;
    ui_bridge::sync_state_to_ui(&ui, &mut ctrl.borrow_mut());

    let audition_timer = Rc::new(slint::Timer::default());
    let spotlight_timer = Rc::new(slint::Timer::default());
    ui_bridge::bind_all_actions(&ui, &ctrl, &audition_timer, &spotlight_timer, &dialog_open);

    ui.show()?;
    window_chrome::apply_platform_window_chrome(ui.window());
    let run_result = slint::run_event_loop();
    // M10.2d / M13.1: Explicitly stop timers, drop pending dialog closures,
    // and tear down the WASAPI cpal::Stream before TLS destruction on exit.
    audition_timer.stop();
    spotlight_timer.stop();
    ui_bridge::clear_pending_dialog_completions();
    ctrl.borrow_mut().stop_audition();
    let hide_result = ui.hide();
    run_result?;
    hide_result?;
    Ok(())
}
