//! Lightweight diagnostic spotlight sync and 30 FPS pulse-fade timer helpers.

use std::cell::RefCell;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::controller::DesktopController;
use crate::{AppState, MainWindow};

/// Lightweight spotlight-only sync used on 30 FPS fade timer ticks and dismissal.
///
/// Never triggers `sync_state_to_ui` or `invoke_focus_shortcuts()`, keeping text inputs undisturbed.
pub(in crate::ui_bridge) fn sync_spotlight_only_to_ui(
    ui: &MainWindow,
    ctrl: &DesktopController,
) -> bool {
    let state = ui.global::<AppState>();
    let is_active = ctrl.is_diagnostic_spotlight_active();

    state.set_spotlight_section_id(if is_active {
        ctrl.spotlight_section_id().into()
    } else {
        "".into()
    });
    state.set_spotlight_severity(ctrl.spotlight_severity.as_slint_int());
    state.set_spotlight_intensity(if is_active {
        ctrl.spotlight_intensity
    } else {
        0.0
    });
    state.set_spotlight_pill_opacity(if is_active {
        ctrl.spotlight_pill_opacity
    } else {
        0.0
    });
    state.set_spotlight_label(if is_active {
        ctrl.spotlight_badge_text.clone().into()
    } else {
        "".into()
    });
    state.set_spotlight_nonce(ctrl.spotlight_nonce as i32);

    is_active
}

pub(in crate::ui_bridge) fn update_spotlight_timer(
    timer: &Rc<slint::Timer>,
    ui_weak: &slint::Weak<MainWindow>,
    ctrl_ref: &Rc<RefCell<DesktopController>>,
    is_active: bool,
) {
    if !is_active {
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
                let needs_settle = c.take_spotlight_settle_scroll();
                let still_active = c.advance_diagnostic_spotlight(33);
                let _ = sync_spotlight_only_to_ui(&ui, &c);
                if needs_settle && still_active {
                    let state = ui.global::<AppState>();
                    state.set_spotlight_scroll_tick(
                        state.get_spotlight_scroll_tick().wrapping_add(1),
                    );
                }
                if !still_active {
                    timer_tick.stop();
                }
            }
        },
    );
}
