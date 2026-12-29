//! Thin Rust–Slint bridge connecting `MainWindow` / `AppState` / `AppActions`
//! to `DesktopController`.

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::{AppState, MainWindow};

macro_rules! bind_action {
    ($actions:expr, $ui:expr, $ctrl:expr, $setter:ident, $body:expr) => {{
        let ui_weak = $ui.as_weak();
        let ctrl_ref = std::rc::Rc::clone(&$ctrl);
        $actions.$setter(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut ctrl = ctrl_ref.borrow_mut();
                crate::ui_bridge::sync::pull_forms_from_ui(&ui, &mut ctrl);
                $body(&mut ctrl);
                crate::ui_bridge::sync::sync_state_to_ui(&ui, &mut ctrl);
            }
        });
    }};
}

macro_rules! bind_arg_action {
    ($actions:expr, $ui:expr, $ctrl:expr, $setter:ident, $arg_ty:ty, $body:expr) => {{
        let ui_weak = $ui.as_weak();
        let ctrl_ref = std::rc::Rc::clone(&$ctrl);
        $actions.$setter(move |arg: $arg_ty| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut ctrl = ctrl_ref.borrow_mut();
                crate::ui_bridge::sync::pull_forms_from_ui(&ui, &mut ctrl);
                $body(&mut ctrl, arg);
                crate::ui_bridge::sync::sync_state_to_ui(&ui, &mut ctrl);
            }
        });
    }};
}

macro_rules! bind_filter_actions {
    ($actions:expr, $ui:expr, $ctrl:expr, $set_cb:ident, $clear_cb:ident, $set_fn:ident, $clear_fn:ident) => {{
        let ui_weak = $ui.as_weak();
        let ctrl_ref = std::rc::Rc::clone(&$ctrl);
        $actions.$set_cb(move |query: slint::SharedString| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut ctrl = ctrl_ref.borrow_mut();
                ctrl.$set_fn(query.as_str());
                crate::ui_bridge::sync::sync_filtered_lists_to_ui(&ui, &ctrl);
            }
        });
        let ui_weak = $ui.as_weak();
        let ctrl_ref = std::rc::Rc::clone(&$ctrl);
        $actions.$clear_cb(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut ctrl = ctrl_ref.borrow_mut();
                ctrl.$clear_fn();
                crate::ui_bridge::sync::sync_filtered_lists_to_ui(&ui, &ctrl);
                ui.invoke_focus_shortcuts();
            }
        });
    }};
}

mod callbacks;
mod dialog_flows;
mod sync;

pub(crate) use callbacks::bind_all_actions;
pub(crate) use dialog_flows::clear_pending_dialog_completions;
pub(crate) use sync::sync_state_to_ui;

pub(super) fn to_model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

pub(super) fn string_model(items: Vec<String>) -> ModelRc<SharedString> {
    let shared: Vec<SharedString> = items.into_iter().map(Into::into).collect();
    to_model(shared)
}

pub(super) fn window_scale_factor(ui: &MainWindow) -> f64 {
    f64::from(ui.window().scale_factor())
}

pub(super) fn format_bus_sidechain_summary(
    sidechain: Option<studio_core::operations::BusSidechainConfig>,
) -> &'static str {
    if sidechain.is_some_and(|sc| sc.enabled) {
        "on"
    } else {
        "off"
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct UiStructuralFocusState {
    active_tab: i32,
    mixer_subview_mode: i32,
    music_fsm_enabled: bool,
    music_fsm_view_mode: i32,
    music_fsm_edge_scope: i32,
    sound_kind_index: i32,
    event_action_index: i32,
    bus_filter_type_index: i32,
    snap_filter_type_index: i32,
    sound_spatial_mode_index: i32,
    sequencer_configured: bool,
    unsaved_prompt_open: bool,

    active_bus_empty: bool,
    active_sound_empty: bool,
    active_bank_empty: bool,
    active_snapshot_empty: bool,
    active_event_empty: bool,
    active_rtpc_empty: bool,
    active_music_state_empty: bool,
    smart_loop_region_unselected: bool,
    container_source_selected: bool,
    layered_layer_selected: bool,
    switch_entry_unselected: bool,
    scatterer_source_selected: bool,
    smart_loop_magnet_selected: bool,
    music_fsm_edge_selected: bool,
    music_fsm_cond_selected: bool,

    diagnostics_dock_expanded: bool,
    explorer_buses_expanded: bool,
    explorer_sounds_expanded: bool,
    explorer_banks_expanded: bool,
    explorer_snapshots_expanded: bool,
    explorer_events_expanded: bool,
    explorer_rtpc_expanded: bool,
    explorer_music_fsm_expanded: bool,
    explorer_assets_expanded: bool,

    list_lengths: [usize; 22],
}

impl UiStructuralFocusState {
    pub(super) fn from_app_state(state: &AppState<'_>) -> Self {
        use slint::Model;
        Self {
            active_tab: state.get_active_tab(),
            mixer_subview_mode: state.get_mixer_subview_mode(),
            music_fsm_enabled: state.get_music_fsm_enabled(),
            music_fsm_view_mode: state.get_music_fsm_view_mode(),
            music_fsm_edge_scope: state.get_music_fsm_edge_scope(),
            sound_kind_index: state.get_sound_form_kind_index(),
            event_action_index: state.get_event_form_action_index(),
            bus_filter_type_index: state.get_bus_form_filter_type_index(),
            snap_filter_type_index: state.get_snap_form_filter_type_index(),
            sound_spatial_mode_index: state.get_sound_form_spatial_mode_index(),
            sequencer_configured: state.get_sequencer_is_configured(),
            unsaved_prompt_open: !state.get_unsaved_prompt_message().is_empty(),

            active_bus_empty: state.get_active_bus_id().is_empty(),
            active_sound_empty: state.get_active_sound_id().is_empty(),
            active_bank_empty: state.get_active_bank_id().is_empty(),
            active_snapshot_empty: state.get_active_snapshot_id().is_empty(),
            active_event_empty: state.get_active_event_id().is_empty(),
            active_rtpc_empty: state.get_active_rtpc_id().is_empty(),
            active_music_state_empty: state.get_active_music_state_id().is_empty(),
            smart_loop_region_unselected: state.get_smart_loop_selected_region_id().is_empty(),
            container_source_selected: state.get_container_selected_source_index() >= 0,
            layered_layer_selected: state.get_layered_selected_layer_index() >= 0,
            switch_entry_unselected: state.get_switch_selected_entry_key().is_empty(),
            scatterer_source_selected: state.get_scatterer_selected_source_index() >= 0,
            smart_loop_magnet_selected: state.get_smart_loop_selected_magnet_index() >= 0,
            music_fsm_edge_selected: state.get_music_fsm_selected_edge_index() >= 0,
            music_fsm_cond_selected: state.get_music_fsm_selected_condition_index() >= 0,

            diagnostics_dock_expanded: state.get_diagnostics_dock_expanded(),
            explorer_buses_expanded: state.get_explorer_buses_expanded(),
            explorer_sounds_expanded: state.get_explorer_sounds_expanded(),
            explorer_banks_expanded: state.get_explorer_banks_expanded(),
            explorer_snapshots_expanded: state.get_explorer_snapshots_expanded(),
            explorer_events_expanded: state.get_explorer_events_expanded(),
            explorer_rtpc_expanded: state.get_explorer_rtpc_expanded(),
            explorer_music_fsm_expanded: state.get_explorer_music_fsm_expanded(),
            explorer_assets_expanded: state.get_explorer_assets_expanded(),

            list_lengths: [
                state.get_buses().row_count(),
                state.get_sounds().row_count(),
                state.get_banks().row_count(),
                state.get_snapshots().row_count(),
                state.get_events().row_count(),
                state.get_rtpc_rows().row_count(),
                state.get_assets().row_count(),
                state.get_active_snapshot_bus_overrides().row_count(),
                state.get_active_snapshot_bus_sends().row_count(),
                state.get_active_event_actions().row_count(),
                state.get_container_sources().row_count(),
                state.get_layered_layers().row_count(),
                state.get_switch_entries().row_count(),
                state.get_scatterer_sources().row_count(),
                state.get_smart_loop_regions().row_count(),
                state.get_smart_loop_magnets().row_count(),
                state.get_music_fsm_state_cards().row_count(),
                state.get_music_fsm_edges().row_count(),
                state.get_music_fsm_edge_conditions().row_count(),
                state.get_bus_rtpc_bindings().row_count(),
                state.get_snap_rtpc_bindings().row_count(),
                state.get_sound_rtpc_bindings().row_count(),
            ],
        }
    }

    fn branch_key(
        &self,
    ) -> (
        i32,
        i32,
        bool,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        i32,
        bool,
        bool,
    ) {
        (
            self.active_tab,
            self.mixer_subview_mode,
            self.music_fsm_enabled,
            self.music_fsm_view_mode,
            self.music_fsm_edge_scope,
            self.sound_kind_index,
            self.event_action_index,
            self.bus_filter_type_index,
            self.snap_filter_type_index,
            self.sound_spatial_mode_index,
            self.sequencer_configured,
            self.unsaved_prompt_open,
        )
    }

    fn active_selection_flags(&self) -> [bool; 15] {
        [
            !self.active_bus_empty,
            !self.active_sound_empty,
            !self.active_bank_empty,
            !self.active_snapshot_empty,
            !self.active_event_empty,
            !self.active_rtpc_empty,
            !self.active_music_state_empty,
            !self.smart_loop_region_unselected,
            self.container_source_selected,
            self.layered_layer_selected,
            !self.switch_entry_unselected,
            self.scatterer_source_selected,
            self.smart_loop_magnet_selected,
            self.music_fsm_edge_selected,
            self.music_fsm_cond_selected,
        ]
    }

    fn expanded_panel_flags(&self) -> [bool; 9] {
        [
            self.diagnostics_dock_expanded,
            self.explorer_buses_expanded,
            self.explorer_sounds_expanded,
            self.explorer_banks_expanded,
            self.explorer_snapshots_expanded,
            self.explorer_events_expanded,
            self.explorer_rtpc_expanded,
            self.explorer_music_fsm_expanded,
            self.explorer_assets_expanded,
        ]
    }
}

fn any_flag_cleared(prev: &[bool], next: &[bool]) -> bool {
    prev.iter()
        .zip(next)
        .any(|(before, after)| *before && !*after)
}

pub(super) fn should_restore_shortcut_focus(
    prev: &UiStructuralFocusState,
    next: &UiStructuralFocusState,
) -> bool {
    let branch_toggled = prev.branch_key() != next.branch_key();
    let became_empty_or_unselected = any_flag_cleared(
        &prev.active_selection_flags(),
        &next.active_selection_flags(),
    );
    let panel_collapsed =
        any_flag_cleared(&prev.expanded_panel_flags(), &next.expanded_panel_flags());
    let row_removed = prev
        .list_lengths
        .iter()
        .zip(&next.list_lengths)
        .any(|(before, after)| after < before);

    branch_toggled || became_empty_or_unselected || panel_collapsed || row_removed
}

#[cfg(test)]
mod tests {
    use super::{UiStructuralFocusState, should_restore_shortcut_focus};

    fn base_state() -> UiStructuralFocusState {
        UiStructuralFocusState {
            active_tab: 8,
            mixer_subview_mode: 0,
            music_fsm_enabled: true,
            music_fsm_view_mode: 0,
            music_fsm_edge_scope: 0,
            sound_kind_index: 0,
            event_action_index: 0,
            bus_filter_type_index: 0,
            snap_filter_type_index: 0,
            sound_spatial_mode_index: 0,
            sequencer_configured: true,
            unsaved_prompt_open: false,

            active_bus_empty: false,
            active_sound_empty: false,
            active_bank_empty: false,
            active_snapshot_empty: false,
            active_event_empty: false,
            active_rtpc_empty: false,
            active_music_state_empty: false,
            smart_loop_region_unselected: false,
            container_source_selected: true,
            layered_layer_selected: true,
            switch_entry_unselected: false,
            scatterer_source_selected: true,
            smart_loop_magnet_selected: true,
            music_fsm_edge_selected: true,
            music_fsm_cond_selected: true,

            diagnostics_dock_expanded: true,
            explorer_buses_expanded: true,
            explorer_sounds_expanded: true,
            explorer_banks_expanded: true,
            explorer_snapshots_expanded: true,
            explorer_events_expanded: true,
            explorer_rtpc_expanded: true,
            explorer_music_fsm_expanded: true,
            explorer_assets_expanded: true,

            list_lengths: [2; 22],
        }
    }

    #[test]
    fn restores_shortcut_focus_on_clear_and_enable_music_fsm() {
        let active = base_state();
        let mut cleared = active.clone();
        cleared.music_fsm_enabled = false;
        assert!(should_restore_shortcut_focus(&active, &cleared));
        assert!(should_restore_shortcut_focus(&cleared, &active));

        let mut cards = active.clone();
        cards.music_fsm_view_mode = 1;
        assert!(should_restore_shortcut_focus(&active, &cards));
        assert!(should_restore_shortcut_focus(&cards, &active));
    }

    #[test]
    fn restores_shortcut_focus_on_tab_sequencer_modal_and_unmount_transitions() {
        let prev = base_state();

        let mut tab_switched = prev.clone();
        tab_switched.active_tab = 4;
        assert!(should_restore_shortcut_focus(&prev, &tab_switched));

        let mut seq_cleared = prev.clone();
        seq_cleared.sequencer_configured = false;
        assert!(should_restore_shortcut_focus(&prev, &seq_cleared));

        let mut row_removed = prev.clone();
        row_removed.list_lengths[16] = 1;
        assert!(should_restore_shortcut_focus(&prev, &row_removed));

        let mut edge_cancelled = prev.clone();
        edge_cancelled.music_fsm_edge_selected = false;
        assert!(should_restore_shortcut_focus(&prev, &edge_cancelled));

        let mut dock_collapsed = prev.clone();
        dock_collapsed.diagnostics_dock_expanded = false;
        assert!(should_restore_shortcut_focus(&prev, &dock_collapsed));

        let mut modal_open = prev.clone();
        modal_open.unsaved_prompt_open = true;
        assert!(should_restore_shortcut_focus(&prev, &modal_open));
        assert!(should_restore_shortcut_focus(&modal_open, &prev));
    }

    #[test]
    fn does_not_steal_focus_when_structural_state_is_unchanged() {
        let prev = base_state();
        let next = prev.clone();
        assert!(!should_restore_shortcut_focus(&prev, &next));

        let mut row_added = prev.clone();
        row_added.list_lengths[16] = 3;
        assert!(!should_restore_shortcut_focus(&prev, &row_added));

        let mut selected_item = prev.clone();
        selected_item.music_fsm_edge_selected = false;
        assert!(!should_restore_shortcut_focus(&selected_item, &prev));
    }
}
