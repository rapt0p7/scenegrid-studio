// Prevent console window in addition to Slint window in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use studio_core::StudioCore;
use studio_core::operations::ApplicationStatus;

slint::include_modules!();

fn apply_status(ui: &MainWindow, status: &ApplicationStatus) {
    let state = ui.global::<AppState>();
    state.set_app_name(status.name.into());
    state.set_app_version(status.version.into());
    state.set_tagline(status.tagline.into());
    state.set_phase_summary(status.phase_summary.into());
    state.set_scenegrid_status(status.scenegrid.status.label().into());
    state.set_scenegrid_summary(status.scenegrid.summary.into());
    state.set_mcp_summary(status.mcp_summary.into());
    state.set_refresh_count(status.refresh_count.min(i32::MAX as u64) as i32);
}

fn main() -> Result<(), Box<dyn Error>> {
    let core = Rc::new(RefCell::new(StudioCore::new()));
    let ui = MainWindow::new()?;

    let initial_status = core.borrow().application_status();
    apply_status(&ui, &initial_status);

    let ui_handle = ui.as_weak();
    let core_for_refresh = Rc::clone(&core);
    ui.global::<AppActions>().on_refresh_status(move || {
        let updated = core_for_refresh.borrow_mut().refresh_status();
        if let Some(ui) = ui_handle.upgrade() {
            apply_status(&ui, &updated);
        }
    });

    ui.run()?;
    Ok(())
}
