//! Interactive Music FSM authoring, state/edge/condition forms, and state card projection.
//!
//! Clean extension seam for M13.2 (Visual Music FSM Node Graph).

use studio_core::operations::{
    EventActionCondition, MusicFsmInput, MusicFsmView, MusicStateNode, MusicTransitionEdge,
};

use super::DesktopController;
use super::forms::{
    CONDITION_OP_GTE_INDEX, GRID_DIVISION_QUARTER_INDEX, MUSIC_FSM_EDGE_SCOPE_GLOBAL,
    MUSIC_FSM_EDGE_SCOPE_STATE, MUSIC_FSM_VIEW_CARDS, MUSIC_FSM_VIEW_GRAPH, MusicFsmFormState,
    QUANTIZE_NEXT_BAR_INDEX, RegionPickerRole, TAB_MUSIC_FSM,
};
use super::helpers::{
    build_reference_picker_options, build_role_filtered_region_picker_options,
    condition_operator_from_index, decode_reference_picker_selection,
    decode_role_filtered_region_selection, decompose_quantize, format_condition_summary,
    format_music_edge_chip, format_music_edge_summary, format_no_transition_regions_hint,
    format_opt_f64, format_rename_banner, index_from_condition_operator,
    matches_music_state_filter, optional_trimmed, parse_optional_f64, parse_quantize_from_fields,
    parse_required_f64,
};
use super::views::{
    MusicFsmConditionRowView, MusicFsmEdgeRowView, MusicFsmStateCardView, ReferencePickerOptions,
};

/// Cached world-space Music FSM graph layout invalidated only when FSM data or selection changes.
pub(crate) struct CachedFsmGraphLayout {
    fsm: Option<MusicFsmView>,
    selected_state_id: Option<String>,
    selected_edge_key: Option<(String, usize)>,
    selected_global_edge_index: Option<usize>,
    layout: crate::fsm_graph::FsmGraphLayout,
}

impl DesktopController {
    pub(crate) fn music_fsm_enabled(&self) -> bool {
        self.snapshot.music_fsm.is_some()
    }

    pub(crate) fn available_music_state_ids(&self) -> Vec<String> {
        self.snapshot
            .music_fsm
            .as_ref()
            .map_or_default(|fsm| fsm.states.keys().cloned().collect())
    }

    pub(crate) fn active_music_state_id(&self) -> Option<&str> {
        let fsm = self.snapshot.music_fsm.as_ref()?;
        let trimmed = self.music_fsm_form.state_id.trim();
        if !trimmed.is_empty() && fsm.states.contains_key(trimmed) {
            return Some(trimmed);
        }
        let selected = self
            .music_fsm_form
            .selected_state_id
            .as_deref()
            .map(str::trim)
            .unwrap_or("");
        if !selected.is_empty() && fsm.states.contains_key(selected) {
            return Some(selected);
        }
        None
    }

    pub(crate) fn explorer_music_states(&self) -> Vec<(&String, &MusicStateNode)> {
        let Some(ref fsm) = self.snapshot.music_fsm else {
            return Vec::new();
        };
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return fsm.states.iter().collect();
        }
        fsm.states
            .iter()
            .filter(|(state_id, node)| matches_music_state_filter(state_id, node, &needle))
            .collect()
    }

    fn music_fsm_input_from_snapshot(&self) -> MusicFsmInput {
        match self.snapshot.music_fsm {
            Some(ref fsm) => MusicFsmInput {
                initial_state: fsm.initial_state.clone(),
                global_edges: fsm.global_edges.clone(),
                states: fsm.states.clone(),
            },
            None => MusicFsmInput::default(),
        }
    }

    pub(crate) fn reset_music_fsm_form(&mut self) {
        self.music_fsm_form = MusicFsmFormState::default();
        self.music_state_rename_input.clear();
    }

    fn clear_music_fsm_condition_draft(&mut self) {
        self.music_fsm_form.selected_condition_index = None;
        self.music_fsm_form.cond_param_draft.clear();
        self.music_fsm_form.cond_operator_index = CONDITION_OP_GTE_INDEX;
        self.music_fsm_form.cond_value_draft = "0.5".to_string();
        self.music_fsm_form.cond_hysteresis_draft.clear();
    }

    fn clear_music_fsm_edge_draft(&mut self) {
        self.music_fsm_form.selected_edge_index = None;
        self.music_fsm_form.edge_target_state.clear();
        self.music_fsm_form.edge_sync_rule_index = QUANTIZE_NEXT_BAR_INDEX;
        self.music_fsm_form.edge_sync_grid_division_index = GRID_DIVISION_QUARTER_INDEX;
        self.music_fsm_form.edge_sync_pulse_offset.clear();
        self.music_fsm_form.edge_transition_region.clear();
        self.music_fsm_form.edge_stinger_id.clear();
        self.music_fsm_form.edge_crossfade_duration.clear();
        self.music_fsm_form.edge_interruptable = true;
        self.music_fsm_form.edge_conditions.clear();
        self.clear_music_fsm_condition_draft();
    }

    pub(crate) fn enable_music_fsm(&mut self) {
        if self.music_fsm_enabled() {
            self.set_status_info("Music FSM is already enabled.");
            return;
        }
        match self.core.set_music_fsm(MusicFsmInput::default()) {
            Ok(()) => {
                self.music_fsm_graph_has_user_camera = false;
                self.finish_mutation("Enabled Interactive Music FSM.");
                self.start_new_music_state();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn clear_music_fsm(&mut self) {
        if !self.music_fsm_enabled() {
            self.set_status_info("Music FSM is already disabled.");
            return;
        }
        match self.core.clear_music_fsm() {
            Ok(()) => {
                self.music_fsm_graph_has_user_camera = false;
                self.reset_music_fsm_form();
                self.finish_mutation(
                    "Cleared Interactive Music FSM (music-fsm.json / MusicFSM.ts will be omitted on export).",
                );
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn pick_music_fsm_initial_state(&mut self, selection: &str) {
        if !self.music_fsm_enabled() {
            self.set_error_banner("Enable Music FSM before setting an initial state.");
            return;
        }
        let state_ids = self.available_music_state_ids();
        let next_initial = decode_reference_picker_selection(selection, &state_ids);
        let mut input = self.music_fsm_input_from_snapshot();
        input.initial_state = next_initial.clone();
        match self.core.set_music_fsm(input) {
            Ok(()) => {
                self.finish_mutation(format!("Set Music FSM initial state to '{next_initial}'."));
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn start_new_music_state(&mut self) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_MUSIC_FSM;
        self.explorer_music_fsm_expanded = true;
        let default_sound = self
            .snapshot
            .music_fsm
            .as_ref()
            .and_then(|fsm| fsm.states.values().next().map(|n| n.sound_id.clone()))
            .filter(|id| !id.is_empty())
            .or_else(|| self.available_smart_loop_sound_ids().into_iter().next())
            .unwrap_or_default();
        let default_region = if default_sound.is_empty() {
            String::new()
        } else {
            let (loop_ids, _, _) = self.saved_smart_loop_partitioned_regions(&default_sound);
            loop_ids.into_iter().next().unwrap_or_default()
        };
        self.music_fsm_form.state_id.clear();
        self.music_fsm_form.selected_state_id = None;
        self.music_fsm_form.state_sound_id = default_sound;
        self.music_fsm_form.state_sequencer_region = default_region;
        self.music_fsm_form.state_active_snapshot.clear();
        self.music_state_rename_input.clear();
        self.clear_music_fsm_edge_draft();
        self.set_status_info("Ready to add a new Music FSM state.");
    }

    pub(crate) fn select_music_state(&mut self, state_id: &str) {
        let trimmed = state_id.trim();
        let Some(node) = self
            .snapshot
            .music_fsm
            .as_ref()
            .and_then(|fsm| fsm.states.get(trimmed))
            .cloned()
        else {
            return;
        };
        self.music_fsm_form.state_id = trimmed.to_string();
        self.music_fsm_form.selected_state_id = Some(trimmed.to_string());
        self.music_fsm_form.state_sound_id = node.sound_id;
        self.music_fsm_form.state_sequencer_region = node.sequencer_region;
        self.music_fsm_form.state_active_snapshot = node.active_snapshot.unwrap_or_default();
        self.music_fsm_form.edge_scope = MUSIC_FSM_EDGE_SCOPE_STATE;
        self.music_state_rename_input.clear();
        self.clear_music_fsm_edge_draft();
    }

    pub(crate) fn explorer_select_music_state(&mut self, state_id: &str) {
        self.clear_diagnostic_spotlight();
        self.active_tab = TAB_MUSIC_FSM;
        self.explorer_music_fsm_expanded = true;
        if let Some(ref fsm) = self.snapshot.music_fsm
            && let Some(node) = fsm.states.get(state_id)
        {
            let needle = self.explorer_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_music_state_filter(state_id, node, &needle) {
                self.explorer_filter.clear();
            }
            self.select_music_state(state_id);
            self.set_status_info(format!("Selected Music FSM state '{state_id}'."));
        }
    }

    pub(crate) fn save_music_state(&mut self) {
        if !self.music_fsm_enabled() {
            self.set_error_banner("Enable Music FSM before saving a state.");
            return;
        }
        let state_id = self.music_fsm_form.state_id.trim().to_string();
        if state_id.is_empty() {
            self.set_error_banner("Enter a State ID before saving.");
            return;
        }
        let sound_id = self.music_fsm_form.state_sound_id.trim().to_string();
        if sound_id.is_empty() {
            self.set_error_banner("Select a SmartLoop Track for this Music FSM state.");
            return;
        }
        let sequencer_region = self
            .music_fsm_form
            .state_sequencer_region
            .trim()
            .to_string();
        if sequencer_region.is_empty() {
            self.set_error_banner("Select a Sequencer Region for this Music FSM state.");
            return;
        }
        let active_snapshot = optional_trimmed(&self.music_fsm_form.state_active_snapshot);

        let mut input = self.music_fsm_input_from_snapshot();
        let existing_edges = input
            .states
            .get(&state_id)
            .map_or_default(|node| node.edges.clone());
        let is_update = input.states.contains_key(&state_id);
        input.states.insert(
            state_id.clone(),
            MusicStateNode {
                id: state_id.clone(),
                sound_id,
                sequencer_region,
                active_snapshot,
                edges: existing_edges,
            },
        );
        if input.initial_state.trim().is_empty() {
            input.initial_state = state_id.clone();
        }
        match self.core.set_music_fsm(input) {
            Ok(()) => {
                let verb = if is_update { "Updated" } else { "Added" };
                self.finish_mutation(format!("{verb} Music FSM state '{state_id}'."));
                self.select_music_state(&state_id);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn remove_music_state(&mut self, state_id: &str) {
        if !self.music_fsm_enabled() {
            return;
        }
        let trimmed = state_id.trim();
        let mut input = self.music_fsm_input_from_snapshot();
        if input.states.remove(trimmed).is_none() {
            self.set_error_banner(format!("Music FSM state '{trimmed}' was not found."));
            return;
        }
        if input.initial_state == trimmed {
            input.initial_state = input.states.keys().next().cloned().unwrap_or_default();
        }
        let was_selected = self.music_fsm_form.selected_state_id.as_deref() == Some(trimmed)
            || self.music_fsm_form.state_id.trim() == trimmed;
        match self.core.set_music_fsm(input) {
            Ok(()) => {
                self.finish_mutation(format!("Removed Music FSM state '{trimmed}'."));
                if was_selected {
                    if let Some(first_state) = self.available_music_state_ids().into_iter().next() {
                        self.select_music_state(&first_state);
                    } else {
                        self.start_new_music_state();
                    }
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn rename_selected_music_state(&mut self, new_id: &str) {
        let Some(old_id) = self.active_music_state_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing Music FSM state before renaming.");
            return;
        };
        match self.core.rename_music_state(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Music FSM state ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                self.finish_mutation(format_rename_banner("Music FSM state", &outcome));
                if let Some(ref fsm) = self.snapshot.music_fsm
                    && let Some(node) = fsm.states.get(&outcome.new_id)
                {
                    let needle = self.explorer_filter.trim().to_lowercase();
                    if !needle.is_empty()
                        && !matches_music_state_filter(&outcome.new_id, node, &needle)
                    {
                        self.explorer_filter.clear();
                    }
                }
                self.select_music_state(&outcome.new_id);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn select_music_fsm_edge_scope(&mut self, scope: i32) {
        self.music_fsm_form.edge_scope = if scope == MUSIC_FSM_EDGE_SCOPE_GLOBAL {
            MUSIC_FSM_EDGE_SCOPE_GLOBAL
        } else {
            MUSIC_FSM_EDGE_SCOPE_STATE
        };
        self.clear_music_fsm_edge_draft();
    }

    pub(super) fn load_music_fsm_edge_into_draft(&mut self, scope: i32, idx: usize) -> bool {
        let edge = match self.snapshot.music_fsm.as_ref() {
            Some(fsm) if scope == MUSIC_FSM_EDGE_SCOPE_GLOBAL => fsm.global_edges.get(idx).cloned(),
            Some(fsm) => {
                let state_id = self.active_music_state_id();
                state_id.and_then(|id| fsm.states.get(id)?.edges.get(idx).cloned())
            }
            None => None,
        };
        let Some(edge) = edge else {
            return false;
        };
        let (sync_idx, div_idx, pulse) = decompose_quantize(edge.sync_rule);
        self.music_fsm_form.edge_scope = scope;
        self.music_fsm_form.selected_edge_index = Some(idx);
        self.music_fsm_form.edge_target_state = edge.target_state;
        self.music_fsm_form.edge_sync_rule_index = sync_idx;
        self.music_fsm_form.edge_sync_grid_division_index = div_idx;
        self.music_fsm_form.edge_sync_pulse_offset = pulse;
        self.music_fsm_form.edge_transition_region =
            edge.transition_region_name.unwrap_or_default();
        self.music_fsm_form.edge_stinger_id = edge.stinger_id.unwrap_or_default();
        self.music_fsm_form.edge_crossfade_duration = format_opt_f64(edge.crossfade_duration);
        self.music_fsm_form.edge_interruptable = edge.interruptable;
        self.music_fsm_form.edge_conditions = edge.conditions;
        self.clear_music_fsm_condition_draft();
        true
    }

    pub(crate) fn select_music_fsm_edge(&mut self, index: i32) {
        let Ok(idx) = usize::try_from(index) else {
            self.set_error_banner(format!("Invalid Music FSM edge index {index}."));
            return;
        };
        let scope = self.music_fsm_form.edge_scope;
        if self.load_music_fsm_edge_into_draft(scope, idx) {
            self.set_status_info(format!("Editing Music FSM edge #{}.", idx + 1));
        } else {
            self.set_error_banner(format!("Music FSM edge #{} was not found.", idx + 1));
        }
    }

    pub(crate) fn cancel_music_fsm_edge_edit(&mut self) {
        self.clear_music_fsm_edge_draft();
        self.set_status_info("Cancelled Music FSM edge edit.");
    }

    pub(crate) fn commit_music_fsm_edge(&mut self) {
        if !self.music_fsm_enabled() {
            self.set_error_banner("Enable Music FSM before adding or updating edges.");
            return;
        }
        let target_state = self.music_fsm_form.edge_target_state.trim().to_string();
        if target_state.is_empty() {
            self.set_error_banner("Select a Target State for this transition edge.");
            return;
        }
        let sync_rule = match parse_quantize_from_fields(
            self.music_fsm_form.edge_sync_rule_index,
            self.music_fsm_form.edge_sync_grid_division_index,
            &self.music_fsm_form.edge_sync_pulse_offset,
            "Music FSM edge syncRule",
        ) {
            Ok(rule) => rule,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let crossfade_duration = match parse_optional_f64(
            &self.music_fsm_form.edge_crossfade_duration,
            "Music FSM edge crossfade (ms)",
        ) {
            Ok(Some(v)) if !v.is_finite() || v < 0.0 => {
                self.set_error_banner(format!(
                    "Music FSM edge crossfade (ms) must be finite and >= 0.0, got {v}."
                ));
                return;
            }
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let edge = MusicTransitionEdge {
            target_state,
            conditions: self.music_fsm_form.edge_conditions.clone(),
            sync_rule,
            interruptable: self.music_fsm_form.edge_interruptable,
            crossfade_duration,
            transition_region_name: optional_trimmed(&self.music_fsm_form.edge_transition_region),
            stinger_id: optional_trimmed(&self.music_fsm_form.edge_stinger_id),
        };

        let scope = self.music_fsm_form.edge_scope;
        let selected_idx = self.music_fsm_form.selected_edge_index;
        let mut input = self.music_fsm_input_from_snapshot();
        let target_vec = if scope == MUSIC_FSM_EDGE_SCOPE_GLOBAL {
            &mut input.global_edges
        } else {
            let Some(state_id) = self.active_music_state_id().map(ToString::to_string) else {
                self.set_error_banner("Save or select a Music FSM state before editing its edges.");
                return;
            };
            let Some(node) = input.states.get_mut(&state_id) else {
                self.set_error_banner(format!("Music FSM state '{state_id}' was not found."));
                return;
            };
            &mut node.edges
        };

        let action_word = if let Some(idx) = selected_idx
            && idx < target_vec.len()
        {
            target_vec[idx] = edge;
            "Updated"
        } else {
            target_vec.push(edge);
            "Added"
        };

        let scope_label = if scope == MUSIC_FSM_EDGE_SCOPE_GLOBAL {
            "global edge"
        } else {
            "state edge"
        };
        match self.core.set_music_fsm(input) {
            Ok(()) => {
                self.clear_music_fsm_edge_draft();
                self.finish_mutation(format!("{action_word} Music FSM {scope_label}."));
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn remove_music_fsm_edge(&mut self, index: i32) {
        let Ok(idx) = usize::try_from(index) else {
            self.set_error_banner(format!("Invalid Music FSM edge index {index}."));
            return;
        };
        let scope = self.music_fsm_form.edge_scope;
        let mut input = self.music_fsm_input_from_snapshot();
        let target_vec = if scope == MUSIC_FSM_EDGE_SCOPE_GLOBAL {
            &mut input.global_edges
        } else {
            let Some(state_id) = self.active_music_state_id().map(ToString::to_string) else {
                return;
            };
            let Some(node) = input.states.get_mut(&state_id) else {
                return;
            };
            &mut node.edges
        };
        if idx >= target_vec.len() {
            self.set_error_banner(format!("Music FSM edge #{} was not found.", idx + 1));
            return;
        }
        target_vec.remove(idx);
        match self.core.set_music_fsm(input) {
            Ok(()) => {
                if self.music_fsm_form.selected_edge_index == Some(idx) {
                    self.clear_music_fsm_edge_draft();
                } else if let Some(sel) = self.music_fsm_form.selected_edge_index
                    && sel > idx
                {
                    self.music_fsm_form.selected_edge_index = Some(sel - 1);
                }
                self.finish_mutation(format!("Removed Music FSM edge #{}.", idx + 1));
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn move_music_fsm_edge_up(&mut self, index: i32) {
        self.move_music_fsm_edge(index, true);
    }

    pub(crate) fn move_music_fsm_edge_down(&mut self, index: i32) {
        self.move_music_fsm_edge(index, false);
    }

    fn move_music_fsm_edge(&mut self, index: i32, move_earlier: bool) {
        let Ok(idx) = usize::try_from(index) else {
            self.set_error_banner(format!("Invalid Music FSM edge index {index}."));
            return;
        };
        let scope = self.music_fsm_form.edge_scope;
        let mut input = self.music_fsm_input_from_snapshot();
        let target_vec = if scope == MUSIC_FSM_EDGE_SCOPE_GLOBAL {
            &mut input.global_edges
        } else {
            let Some(state_id) = self.active_music_state_id().map(ToString::to_string) else {
                return;
            };
            let Some(node) = input.states.get_mut(&state_id) else {
                return;
            };
            &mut node.edges
        };
        if idx >= target_vec.len() {
            return;
        }
        let new_idx = if move_earlier {
            if idx == 0 {
                return;
            }
            idx - 1
        } else {
            if idx + 1 >= target_vec.len() {
                return;
            }
            idx + 1
        };
        target_vec.swap(idx, new_idx);
        match self.core.set_music_fsm(input) {
            Ok(()) => {
                if self.music_fsm_form.selected_edge_index == Some(idx) {
                    self.music_fsm_form.selected_edge_index = Some(new_idx);
                } else if self.music_fsm_form.selected_edge_index == Some(new_idx) {
                    self.music_fsm_form.selected_edge_index = Some(idx);
                }
                self.finish_mutation(format!(
                    "Moved Music FSM edge #{} to #{}.",
                    idx + 1,
                    new_idx + 1
                ));
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn select_music_fsm_condition(&mut self, index: i32) {
        let Ok(idx) = usize::try_from(index) else {
            return;
        };
        let Some(cond) = self.music_fsm_form.edge_conditions.get(idx).cloned() else {
            return;
        };
        self.music_fsm_form.selected_condition_index = Some(idx);
        self.music_fsm_form.cond_param_draft = cond.param;
        self.music_fsm_form.cond_operator_index = index_from_condition_operator(cond.operator);
        self.music_fsm_form.cond_value_draft = cond.value.to_string();
        self.music_fsm_form.cond_hysteresis_draft = format_opt_f64(cond.hysteresis);
    }

    pub(crate) fn cancel_music_fsm_condition_edit(&mut self) {
        self.clear_music_fsm_condition_draft();
    }

    pub(crate) fn commit_music_fsm_condition(&mut self) {
        let param = self.music_fsm_form.cond_param_draft.trim().to_string();
        if param.is_empty() {
            self.set_error_banner("Condition RTPC Param ID is required.");
            return;
        }
        let operator = match condition_operator_from_index(self.music_fsm_form.cond_operator_index)
        {
            Ok(op) => op,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let value =
            match parse_required_f64(&self.music_fsm_form.cond_value_draft, "Condition value") {
                Ok(v) if v.is_finite() => v,
                Ok(v) => {
                    self.set_error_banner(format!("Condition value must be finite, got {v}."));
                    return;
                }
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };
        let hysteresis = match parse_optional_f64(
            &self.music_fsm_form.cond_hysteresis_draft,
            "Condition hysteresis",
        ) {
            Ok(Some(h)) if !h.is_finite() || h < 0.0 => {
                self.set_error_banner(format!(
                    "Condition hysteresis must be finite and >= 0.0, got {h}."
                ));
                return;
            }
            Ok(h) => h,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let cond = EventActionCondition::new(param, operator, value, hysteresis);
        if let Some(idx) = self.music_fsm_form.selected_condition_index
            && idx < self.music_fsm_form.edge_conditions.len()
        {
            self.music_fsm_form.edge_conditions[idx] = cond;
            self.set_status_info(format!(
                "Updated edge condition #{} (click Update/Add Edge to commit).",
                idx + 1
            ));
        } else {
            self.music_fsm_form.edge_conditions.push(cond);
            self.set_status_info("Added edge condition (click Update/Add Edge to commit).");
        }
        self.clear_music_fsm_condition_draft();
    }

    pub(crate) fn remove_music_fsm_condition(&mut self, index: i32) {
        let Ok(idx) = usize::try_from(index) else {
            return;
        };
        if idx >= self.music_fsm_form.edge_conditions.len() {
            return;
        }
        self.music_fsm_form.edge_conditions.remove(idx);
        if self.music_fsm_form.selected_condition_index == Some(idx) {
            self.clear_music_fsm_condition_draft();
        } else if let Some(sel) = self.music_fsm_form.selected_condition_index
            && sel > idx
        {
            self.music_fsm_form.selected_condition_index = Some(sel - 1);
        }
        self.set_status_info("Removed edge condition (click Update/Add Edge to commit).");
    }

    pub(super) fn reconcile_music_fsm_form(&mut self) {
        let Some(ref fsm) = self.snapshot.music_fsm else {
            self.reset_music_fsm_form();
            return;
        };
        let prev_state_id = self.music_fsm_form.selected_state_id.clone().or_else(|| {
            let id = self.music_fsm_form.state_id.trim();
            (!id.is_empty()).then(|| id.to_string())
        });
        let prev_scope = self.music_fsm_form.edge_scope;
        let prev_edge_idx = self.music_fsm_form.selected_edge_index;

        if let Some(ref state_id) = prev_state_id
            && fsm.states.contains_key(state_id)
        {
            self.select_music_state(state_id);
        } else if let Some(first_state) = fsm.states.keys().next().cloned() {
            self.select_music_state(&first_state);
        } else {
            self.music_fsm_form.state_id.clear();
            self.music_fsm_form.selected_state_id = None;
            self.music_fsm_form.state_sequencer_region.clear();
            self.music_fsm_form.state_active_snapshot.clear();
        }
        self.music_fsm_form.edge_scope = prev_scope;
        if let Some(edge_idx) = prev_edge_idx {
            let _ = self.load_music_fsm_edge_into_draft(prev_scope, edge_idx);
        }
    }

    pub(super) fn reload_music_fsm_after_cross_rename(&mut self) {
        if self.music_fsm_enabled() {
            self.reconcile_music_fsm_form();
        }
    }

    pub(crate) fn music_fsm_initial_state_picker(&self) -> ReferencePickerOptions {
        let current = self
            .snapshot
            .music_fsm
            .as_ref()
            .map_or_default(|fsm| fsm.initial_state.as_str());
        build_reference_picker_options(&self.available_music_state_ids(), current, false)
    }

    pub(crate) fn music_fsm_state_sound_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_smart_loop_sound_ids(),
            &self.music_fsm_form.state_sound_id,
            false,
        )
    }

    pub(crate) fn pick_music_fsm_state_sound(&mut self, selection: &str) {
        let loop_ids = self.available_smart_loop_sound_ids();
        self.music_fsm_form.state_sound_id =
            decode_reference_picker_selection(selection, &loop_ids);
    }

    pub(crate) fn music_fsm_state_region_picker(&self) -> ReferencePickerOptions {
        let (loop_ids, transition_ids, _) =
            self.saved_smart_loop_partitioned_regions(&self.music_fsm_form.state_sound_id);
        build_role_filtered_region_picker_options(
            &loop_ids,
            &transition_ids,
            &self.music_fsm_form.state_sequencer_region,
            RegionPickerRole::Loop,
            false,
        )
    }

    pub(crate) fn pick_music_fsm_state_region(&mut self, selection: &str) {
        let (loop_ids, _, _) =
            self.saved_smart_loop_partitioned_regions(&self.music_fsm_form.state_sound_id);
        self.music_fsm_form.state_sequencer_region =
            decode_role_filtered_region_selection(selection, &loop_ids);
    }

    pub(crate) fn music_fsm_state_snapshot_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_snapshot_ids(),
            &self.music_fsm_form.state_active_snapshot,
            true,
        )
    }

    pub(crate) fn pick_music_fsm_state_snapshot(&mut self, selection: &str) {
        let snap_ids = self.available_snapshot_ids();
        self.music_fsm_form.state_active_snapshot =
            decode_reference_picker_selection(selection, &snap_ids);
    }

    pub(crate) fn music_fsm_edge_target_state_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_music_state_ids(),
            &self.music_fsm_form.edge_target_state,
            false,
        )
    }

    pub(crate) fn pick_music_fsm_edge_target_state(&mut self, selection: &str) {
        let state_ids = self.available_music_state_ids();
        self.music_fsm_form.edge_target_state =
            decode_reference_picker_selection(selection, &state_ids);
    }

    fn music_fsm_edge_target_sound_id(&self) -> Option<&str> {
        let fsm = self.snapshot.music_fsm.as_ref()?;
        let target = self.music_fsm_form.edge_target_state.trim();
        fsm.states.get(target).map(|node| node.sound_id.as_str())
    }

    pub(crate) fn music_fsm_edge_transition_region_picker(&self) -> ReferencePickerOptions {
        let target_sound = self.music_fsm_edge_target_sound_id().unwrap_or("");
        let (loop_ids, transition_ids, _) = self.saved_smart_loop_partitioned_regions(target_sound);
        build_role_filtered_region_picker_options(
            &loop_ids,
            &transition_ids,
            &self.music_fsm_form.edge_transition_region,
            RegionPickerRole::Transition,
            true,
        )
    }

    pub(crate) fn pick_music_fsm_edge_transition_region(&mut self, selection: &str) {
        let target_sound = self.music_fsm_edge_target_sound_id().unwrap_or("");
        let (_, transition_ids, _) = self.saved_smart_loop_partitioned_regions(target_sound);
        self.music_fsm_form.edge_transition_region =
            decode_role_filtered_region_selection(selection, &transition_ids);
    }

    pub(crate) fn music_fsm_edge_no_transition_hint(&self) -> String {
        let Some(target_sound) = self.music_fsm_edge_target_sound_id() else {
            return String::new();
        };
        let (loop_ids, transition_ids, is_sl) =
            self.saved_smart_loop_partitioned_regions(target_sound);
        if !is_sl {
            return String::new();
        }
        format_no_transition_regions_hint(
            target_sound,
            !loop_ids.is_empty() || !transition_ids.is_empty(),
            transition_ids.len(),
        )
    }

    pub(crate) fn music_fsm_edge_stinger_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_sound_ids(),
            &self.music_fsm_form.edge_stinger_id,
            true,
        )
    }

    pub(crate) fn pick_music_fsm_edge_stinger(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.music_fsm_form.edge_stinger_id =
            decode_reference_picker_selection(selection, &sound_ids);
    }

    pub(crate) fn music_fsm_cond_param_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.music_fsm_form.cond_param_draft,
            false,
        )
    }

    pub(crate) fn pick_music_fsm_cond_param(&mut self, selection: &str) {
        let param_ids = self.available_rtpc_param_ids();
        self.music_fsm_form.cond_param_draft =
            decode_reference_picker_selection(selection, &param_ids);
    }

    pub(crate) fn music_fsm_state_cards(&self) -> Vec<MusicFsmStateCardView> {
        let Some(ref fsm) = self.snapshot.music_fsm else {
            return Vec::new();
        };
        let active_id = self.active_music_state_id();
        fsm.states
            .iter()
            .map(|(state_id, node)| {
                let edges_summary = if node.edges.is_empty() {
                    "No outgoing edges".to_string()
                } else {
                    node.edges
                        .iter()
                        .map(format_music_edge_chip)
                        .collect::<Vec<_>>()
                        .join("   ")
                };
                MusicFsmStateCardView {
                    id: state_id.clone(),
                    is_initial: fsm.initial_state == *state_id,
                    sound_id: node.sound_id.clone(),
                    sequencer_region: node.sequencer_region.clone(),
                    active_snapshot: node.active_snapshot.clone().unwrap_or_default(),
                    edge_count: node.edges.len() as i32,
                    edges_summary,
                    selected: active_id == Some(state_id.as_str()),
                }
            })
            .collect()
    }

    pub(crate) fn music_fsm_global_edge_chips(&self) -> Vec<String> {
        self.snapshot.music_fsm.as_ref().map_or_default(|fsm| {
            fsm.global_edges
                .iter()
                .map(format_music_edge_chip)
                .collect()
        })
    }

    pub(crate) fn music_fsm_active_edge_rows(&self) -> Vec<MusicFsmEdgeRowView> {
        let edges: &[MusicTransitionEdge] = match self.snapshot.music_fsm.as_ref() {
            Some(fsm) if self.music_fsm_form.edge_scope == MUSIC_FSM_EDGE_SCOPE_GLOBAL => {
                &fsm.global_edges
            }
            Some(fsm) => self
                .active_music_state_id()
                .and_then(|id| fsm.states.get(id))
                .map_or_default(|node| node.edges.as_slice()),
            None => &[],
        };
        let total = edges.len();
        edges
            .iter()
            .enumerate()
            .map(|(idx, edge)| MusicFsmEdgeRowView {
                index: idx as i32,
                label: format!("#{}", idx + 1),
                summary: format_music_edge_summary(edge),
                selected: self.music_fsm_form.selected_edge_index == Some(idx),
                can_move_up: idx > 0,
                can_move_down: idx + 1 < total,
            })
            .collect()
    }

    pub(crate) fn music_fsm_condition_rows(&self) -> Vec<MusicFsmConditionRowView> {
        self.music_fsm_form
            .edge_conditions
            .iter()
            .enumerate()
            .map(|(idx, cond)| MusicFsmConditionRowView {
                index: idx as i32,
                label: format!("#{}", idx + 1),
                summary: format_condition_summary(cond),
                selected: self.music_fsm_form.selected_condition_index == Some(idx),
            })
            .collect()
    }

    /// Switches between the visual Node Graph (`0`) and legacy State Cards (`1`) view.
    /// Pure UI view state — never mutates project dirty state or Undo/Redo history.
    pub(crate) fn set_music_fsm_view_mode(&mut self, mode: i32) {
        self.music_fsm_view_mode = if mode == MUSIC_FSM_VIEW_CARDS {
            MUSIC_FSM_VIEW_CARDS
        } else {
            MUSIC_FSM_VIEW_GRAPH
        };
    }

    /// Updates cached HiDPI scale factor for the Music FSM graph rasterizer.
    /// Returns `true` when the clamped scale factor changed materially.
    pub(crate) fn set_music_fsm_graph_dpr(&mut self, dpr: f64) -> bool {
        let clamped = if dpr.is_finite() {
            dpr.clamp(1.0, 3.0)
        } else {
            1.0
        };
        if (clamped - self.music_fsm_graph_dpr).abs() > 1e-3 {
            self.music_fsm_graph_dpr = clamped;
            true
        } else {
            false
        }
    }

    /// Selects a node from the visual graph without affecting dirty state or Undo/Redo.
    pub(crate) fn select_music_fsm_graph_node(&mut self, state_id: &str) {
        let trimmed = state_id.trim();
        if self
            .snapshot
            .music_fsm
            .as_ref()
            .is_some_and(|fsm| fsm.states.contains_key(trimmed))
        {
            self.select_music_state(trimmed);
            self.set_status_info(format!("Selected Music FSM state '{trimmed}'."));
        }
    }

    /// Selects a state edge chip from the visual graph: selects its source state,
    /// switches to `State Edges` scope, and focuses that edge in the Edge Editor.
    pub(crate) fn select_music_fsm_graph_edge(&mut self, source_state_id: &str, edge_index: i32) {
        let Ok(idx) = usize::try_from(edge_index) else {
            self.set_error_banner(format!("Invalid Music FSM edge index {edge_index}."));
            return;
        };
        let trimmed = source_state_id.trim();
        let exists = self
            .snapshot
            .music_fsm
            .as_ref()
            .and_then(|fsm| fsm.states.get(trimmed))
            .is_some_and(|node| idx < node.edges.len());
        if !exists {
            self.set_error_banner(format!(
                "Music FSM edge '{trimmed}' #{} was not found.",
                idx + 1
            ));
            return;
        }
        self.select_music_state(trimmed);
        self.music_fsm_form.edge_scope = MUSIC_FSM_EDGE_SCOPE_STATE;
        if self.load_music_fsm_edge_into_draft(MUSIC_FSM_EDGE_SCOPE_STATE, idx) {
            self.set_status_info(format!(
                "Focused edge #{} from Music FSM state '{trimmed}'.",
                idx + 1
            ));
        }
    }

    /// Selects a wildcard global edge chip: switches to `Global Edges` scope
    /// and highlights its target state node on the graph.
    pub(crate) fn select_music_fsm_graph_global_edge(&mut self, edge_index: i32) {
        let Ok(idx) = usize::try_from(edge_index) else {
            self.set_error_banner(format!("Invalid Music FSM global edge index {edge_index}."));
            return;
        };
        let target_state = self
            .snapshot
            .music_fsm
            .as_ref()
            .and_then(|fsm| fsm.global_edges.get(idx))
            .map(|edge| edge.target_state.clone());
        let Some(target_state) = target_state else {
            self.set_error_banner(format!("Music FSM global edge #{} was not found.", idx + 1));
            return;
        };
        self.music_fsm_form.edge_scope = MUSIC_FSM_EDGE_SCOPE_GLOBAL;
        if self.load_music_fsm_edge_into_draft(MUSIC_FSM_EDGE_SCOPE_GLOBAL, idx) {
            self.set_status_info(format!(
                "Focused global edge #{} (* → '{target_state}').",
                idx + 1
            ));
        }
    }

    /// Clears active edge focus without modifying project dirty state or Undo/Redo.
    pub(crate) fn clear_music_fsm_edge_focus(&mut self) {
        self.clear_music_fsm_edge_draft();
        self.set_status_info("Cleared Music FSM edge focus.");
    }

    fn current_music_fsm_selection(
        &self,
    ) -> (Option<String>, Option<(String, usize)>, Option<usize>) {
        let selected_state_id = self.active_music_state_id().map(ToString::to_string);
        let selected_edge_key = if self.music_fsm_form.edge_scope == MUSIC_FSM_EDGE_SCOPE_STATE {
            selected_state_id
                .clone()
                .zip(self.music_fsm_form.selected_edge_index)
        } else {
            None
        };
        let selected_global_edge_index =
            if self.music_fsm_form.edge_scope == MUSIC_FSM_EDGE_SCOPE_GLOBAL {
                self.music_fsm_form.selected_edge_index
            } else {
                None
            };
        (
            selected_state_id,
            selected_edge_key,
            selected_global_edge_index,
        )
    }

    fn cached_music_fsm_graph_layout(&self) -> crate::fsm_graph::FsmGraphLayout {
        let (sel_state, sel_edge, sel_global) = self.current_music_fsm_selection();
        if let Some(ref cached) = *self.music_fsm_graph_layout_cache.borrow()
            && cached.fsm == self.snapshot.music_fsm
            && cached.selected_state_id == sel_state
            && cached.selected_edge_key == sel_edge
            && cached.selected_global_edge_index == sel_global
        {
            return cached.layout.clone();
        }
        let empty = MusicFsmView::default();
        let target = self.snapshot.music_fsm.as_ref().unwrap_or(&empty);
        let sel_edge_ref = sel_edge.as_ref().map(|(s, i)| (s.as_str(), *i));
        let layout = crate::fsm_graph::compute_fsm_graph_layout(
            target,
            sel_state.as_deref(),
            sel_edge_ref,
            sel_global,
        );
        *self.music_fsm_graph_layout_cache.borrow_mut() = Some(CachedFsmGraphLayout {
            fsm: self.snapshot.music_fsm.clone(),
            selected_state_id: sel_state,
            selected_edge_key: sel_edge,
            selected_global_edge_index: sel_global,
            layout: layout.clone(),
        });
        #[cfg(test)]
        self.music_fsm_graph_layout_rebuilds.update(|v| v + 1);
        layout
    }

    #[cfg(test)]
    pub(crate) fn music_fsm_graph_layout_cache_rebuilds(&self) -> usize {
        self.music_fsm_graph_layout_rebuilds.get()
    }

    fn current_music_fsm_world_size(&self) -> (f64, f64) {
        if self.snapshot.music_fsm.is_none() {
            return (
                crate::fsm_graph::MIN_CANVAS_W,
                crate::fsm_graph::MIN_CANVAS_H,
            );
        }
        let layout = self.cached_music_fsm_graph_layout();
        (layout.canvas_width, layout.canvas_height)
    }

    pub(crate) fn effective_music_fsm_graph_camera(
        &self,
        world_w: f64,
        world_h: f64,
    ) -> crate::fsm_graph::FsmGraphCamera {
        if !self.music_fsm_graph_has_user_camera {
            return crate::fsm_graph::compute_fit_camera(
                world_w,
                world_h,
                f64::from(self.music_fsm_graph_viewport_w),
                f64::from(self.music_fsm_graph_viewport_h),
            );
        }
        crate::fsm_graph::FsmGraphCamera {
            zoom: f64::from(self.music_fsm_graph_zoom)
                .clamp(crate::fsm_graph::MIN_ZOOM, crate::fsm_graph::MAX_ZOOM),
            pan_x: f64::from(self.music_fsm_graph_pan_x).round(),
            pan_y: f64::from(self.music_fsm_graph_pan_y).round(),
            viewport_w: f64::from(self.music_fsm_graph_viewport_w).clamp(
                crate::fsm_graph::MIN_VIEWPORT_W,
                crate::fsm_graph::MAX_VIEWPORT_W,
            ),
            viewport_h: f64::from(self.music_fsm_graph_viewport_h).clamp(
                crate::fsm_graph::MIN_VIEWPORT_H,
                crate::fsm_graph::MAX_VIEWPORT_H,
            ),
        }
    }

    /// Fits and centers the entire Music FSM graph inside the visible viewport.
    /// Pure UI camera operation — zero dirty-state or Undo/Redo impact.
    pub(crate) fn fit_music_fsm_graph_to_viewport(&mut self) {
        let (world_w, world_h) = self.current_music_fsm_world_size();
        let cam = crate::fsm_graph::compute_fit_camera(
            world_w,
            world_h,
            f64::from(self.music_fsm_graph_viewport_w),
            f64::from(self.music_fsm_graph_viewport_h),
        );
        self.music_fsm_graph_zoom = cam.zoom as f32;
        self.music_fsm_graph_pan_x = cam.pan_x.round() as f32;
        self.music_fsm_graph_pan_y = cam.pan_y.round() as f32;
        self.music_fsm_graph_has_user_camera = false;
    }

    /// Updates visible graph viewport logical dimensions and HiDPI scale factor.
    /// Returns `true` when size changed by >= 1px or DPR shifted materially.
    pub(crate) fn set_music_fsm_graph_viewport(
        &mut self,
        width: f32,
        height: f32,
        dpr: f64,
    ) -> bool {
        let next_w = if width.is_finite() {
            width.clamp(
                crate::fsm_graph::MIN_VIEWPORT_W as f32,
                crate::fsm_graph::MAX_VIEWPORT_W as f32,
            )
        } else {
            self.music_fsm_graph_viewport_w
        };
        let next_h = if height.is_finite() {
            height.clamp(
                crate::fsm_graph::MIN_VIEWPORT_H as f32,
                crate::fsm_graph::MAX_VIEWPORT_H as f32,
            )
        } else {
            self.music_fsm_graph_viewport_h
        };
        let dpr_changed = self.set_music_fsm_graph_dpr(dpr);
        let size_changed = (next_w - self.music_fsm_graph_viewport_w).abs() >= 1.0
            || (next_h - self.music_fsm_graph_viewport_h).abs() >= 1.0;
        if size_changed {
            self.music_fsm_graph_viewport_w = next_w;
            self.music_fsm_graph_viewport_h = next_h;
            if !self.music_fsm_graph_has_user_camera {
                self.fit_music_fsm_graph_to_viewport();
            }
        }
        size_changed || dpr_changed
    }

    /// Zooms the graph camera around `(pivot_x, pivot_y)` so the world point under
    /// the pivot stays stationary.
    pub(crate) fn zoom_music_fsm_graph_around(
        &mut self,
        target_zoom: f32,
        pivot_x: f32,
        pivot_y: f32,
    ) -> bool {
        if !target_zoom.is_finite() || !pivot_x.is_finite() || !pivot_y.is_finite() {
            return false;
        }
        let (world_w, world_h) = self.current_music_fsm_world_size();
        let cur = self.effective_music_fsm_graph_camera(world_w, world_h);
        let old_zoom = cur.zoom;
        let new_zoom =
            f64::from(target_zoom).clamp(crate::fsm_graph::MIN_ZOOM, crate::fsm_graph::MAX_ZOOM);
        if self.music_fsm_graph_has_user_camera && (new_zoom - old_zoom).abs() < 1e-4 {
            return false;
        }
        let px = f64::from(pivot_x);
        let py = f64::from(pivot_y);
        let world_pivot_x = (px - cur.pan_x) / old_zoom;
        let world_pivot_y = (py - cur.pan_y) / old_zoom;
        self.music_fsm_graph_zoom = new_zoom as f32;
        self.music_fsm_graph_pan_x = (px - world_pivot_x * new_zoom).round() as f32;
        self.music_fsm_graph_pan_y = (py - world_pivot_y * new_zoom).round() as f32;
        self.music_fsm_graph_has_user_camera = true;
        true
    }

    pub(crate) fn zoom_in_music_fsm_graph(&mut self) -> bool {
        let (world_w, world_h) = self.current_music_fsm_world_size();
        let cur = self.effective_music_fsm_graph_camera(world_w, world_h);
        let next = (cur.zoom * crate::fsm_graph::ZOOM_STEP) as f32;
        self.zoom_music_fsm_graph_around(
            next,
            self.music_fsm_graph_viewport_w * 0.5,
            self.music_fsm_graph_viewport_h * 0.5,
        )
    }

    pub(crate) fn zoom_out_music_fsm_graph(&mut self) -> bool {
        let (world_w, world_h) = self.current_music_fsm_world_size();
        let cur = self.effective_music_fsm_graph_camera(world_w, world_h);
        let next = (cur.zoom / crate::fsm_graph::ZOOM_STEP) as f32;
        self.zoom_music_fsm_graph_around(
            next,
            self.music_fsm_graph_viewport_w * 0.5,
            self.music_fsm_graph_viewport_h * 0.5,
        )
    }

    pub(crate) fn reset_music_fsm_graph_zoom(&mut self) -> bool {
        let (world_w, world_h) = self.current_music_fsm_world_size();
        let vw = f64::from(self.music_fsm_graph_viewport_w);
        let vh = f64::from(self.music_fsm_graph_viewport_h);
        self.music_fsm_graph_zoom = 1.0;
        self.music_fsm_graph_pan_x = ((vw - world_w) * 0.5).round() as f32;
        self.music_fsm_graph_pan_y = ((vh - world_h) * 0.5).round() as f32;
        self.music_fsm_graph_has_user_camera = true;
        true
    }

    pub(crate) fn wheel_zoom_music_fsm_graph(
        &mut self,
        delta_y: f32,
        mouse_x: f32,
        mouse_y: f32,
    ) -> bool {
        if !delta_y.is_finite() || delta_y.abs() <= 1e-3 {
            return false;
        }
        let (world_w, world_h) = self.current_music_fsm_world_size();
        let cur = self.effective_music_fsm_graph_camera(world_w, world_h);
        let steps = (delta_y / 60.0).clamp(-2.0, 2.0);
        let factor = (crate::fsm_graph::ZOOM_STEP as f32).powf(steps);
        let next = cur.zoom as f32 * factor;
        self.zoom_music_fsm_graph_around(next, mouse_x, mouse_y)
    }

    pub(crate) fn pan_music_fsm_graph_by(&mut self, dx: f32, dy: f32) -> bool {
        if !dx.is_finite() || !dy.is_finite() {
            return false;
        }
        let snapped_dx = dx.round();
        let snapped_dy = dy.round();
        if snapped_dx.abs() < 1.0 && snapped_dy.abs() < 1.0 {
            return false;
        }
        if !self.music_fsm_graph_has_user_camera {
            let (world_w, world_h) = self.current_music_fsm_world_size();
            let cur = self.effective_music_fsm_graph_camera(world_w, world_h);
            self.music_fsm_graph_zoom = cur.zoom as f32;
            self.music_fsm_graph_pan_x = cur.pan_x.round() as f32;
            self.music_fsm_graph_pan_y = cur.pan_y.round() as f32;
            self.music_fsm_graph_has_user_camera = true;
        }
        self.music_fsm_graph_pan_x = (self.music_fsm_graph_pan_x + snapped_dx).round();
        self.music_fsm_graph_pan_y = (self.music_fsm_graph_pan_y + snapped_dy).round();
        true
    }

    /// Projects the cached world-space layout and renders overscanned transparent edges + dot tile.
    pub(crate) fn music_fsm_graph_projection(
        &self,
        dpr: f32,
    ) -> crate::fsm_graph::FsmGraphProjectionView {
        let layout = self.cached_music_fsm_graph_layout();
        let camera_override = self.music_fsm_graph_has_user_camera.then(|| {
            self.effective_music_fsm_graph_camera(layout.canvas_width, layout.canvas_height)
        });
        crate::fsm_graph::build_fsm_graph_projection_from_layout(
            layout,
            camera_override,
            (
                f64::from(self.music_fsm_graph_viewport_w),
                f64::from(self.music_fsm_graph_viewport_h),
            ),
            f64::from(dpr),
        )
    }
}
