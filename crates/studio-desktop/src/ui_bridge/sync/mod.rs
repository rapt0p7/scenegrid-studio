//! State synchronization and form extraction between `DesktopController` and Slint `AppState`.

mod lists;
mod mixer_sounds;
mod music_events;
mod pull_forms;
mod rtpc_audition;
mod spotlight;

use slint::ComponentHandle;

use crate::controller::DesktopController;
use crate::ui_bridge::{UiStructuralFocusState, should_restore_shortcut_focus};
use crate::{AppState, MainWindow};

pub(super) use lists::sync_filtered_lists_to_ui;
pub(super) use music_events::sync_music_fsm_graph_camera_only_to_ui;
pub(super) use pull_forms::{
    pull_forms_from_ui, pull_rtpc_context_scalars, pull_smart_loop_timing_fields_from_ui,
};
pub(super) use rtpc_audition::{
    sync_audition_controls_to_ui, sync_audition_only_to_ui, sync_rtpc_context_to_ui,
    sync_rtpc_preview_only_to_ui, sync_smart_loop_beat_grid_to_ui, update_audition_timer,
};
pub(super) use spotlight::{sync_spotlight_only_to_ui, update_spotlight_timer};

pub(crate) fn sync_state_to_ui(ui: &MainWindow, ctrl: &mut DesktopController) {
    let state = ui.global::<AppState>();
    let prev_focus_state = UiStructuralFocusState::from_app_state(&state);

    mixer_sounds::sync_header_and_mixer_state(&state, ctrl);
    sync_filtered_lists_to_ui(ui, ctrl);
    mixer_sounds::sync_bank_and_snapshot_state(&state, ctrl);
    music_events::sync_event_state(&state, ctrl);
    music_events::sync_diagnostics_list(&state, ctrl);
    let avail_sounds_len = mixer_sounds::sync_available_and_active_ids(&state, ctrl);
    mixer_sounds::sync_bus_and_sound_forms(&state, ctrl);
    mixer_sounds::sync_smart_loop_state(&state, ctrl);
    mixer_sounds::sync_bank_and_snapshot_forms(&state, ctrl);
    music_events::sync_event_form(&state, ctrl);
    music_events::sync_music_fsm_state(ui, &state, ctrl);
    music_events::sync_rtpc_and_asset_forms(ui, &state, ctrl);
    music_events::sync_reference_pickers(&state, ctrl, avail_sounds_len);
    music_events::sync_export_and_sequencer_state(&state, ctrl);

    sync_audition_controls_to_ui(ui, ctrl);
    let _ = sync_audition_only_to_ui(ui, ctrl);
    let _ = sync_spotlight_only_to_ui(ui, ctrl);

    let next_focus_state = UiStructuralFocusState::from_app_state(&state);
    if should_restore_shortcut_focus(&prev_focus_state, &next_focus_state) {
        ui.invoke_focus_shortcuts();
    }
}
