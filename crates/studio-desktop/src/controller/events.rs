//! Typed Event Actions (all 16 action types), action conditions, and pickers.

use studio_core::operations::{
    EventActionCondition, EventActionInput, EventActionView, MusicTransitionOptions,
};

use super::DesktopController;
use super::forms::{
    BLEND_MODE_UNSET_INDEX, CANCEL_STOP_ACTIVE_UNSET_INDEX, CONDITION_OP_EQ_INDEX,
    EVENT_ACTION_LOAD_BANK_INDEX, EVENT_ACTION_MUSIC_TRANSITION_INDEX, EVENT_ACTION_PAUSE_INDEX,
    EVENT_ACTION_PLAY_INDEX, EVENT_ACTION_PLAY_STINGER_INDEX, EVENT_ACTION_RESUME_INDEX,
    EVENT_ACTION_START_LOOP_INDEX, EVENT_ACTION_STOP_INDEX, EVENT_ACTION_STOP_LOOP_INDEX,
    EVENT_ACTION_TRIGGER_EVENT_INDEX, EVENT_ACTION_UNLOAD_BANK_INDEX, EventFormState,
    GRID_DIVISION_QUARTER_INDEX, OPT_QUANTIZE_UNSET_INDEX, RegionPickerRole,
    SMART_LOOP_OFFSET_UNSET_INDEX, TRI_BOOL_UNSET_INDEX,
};
use super::helpers::{
    blend_mode_from_index, build_reference_picker_options,
    build_role_filtered_region_picker_options, condition_operator_from_index,
    decode_reference_picker_selection, decode_role_filtered_region_selection,
    decompose_optional_quantize, event_action_display_target, event_action_type_from_index,
    format_no_transition_regions_hint, format_opt_f64, index_from_blend_mode,
    index_from_condition_operator, index_from_event_action_type, index_from_offset_mode,
    index_from_stop_active_voices, index_from_tri_bool, is_supported_event_action_type,
    offset_mode_from_index, optional_trimmed, parse_comma_separated_list, parse_optional_f64,
    parse_optional_quantize_from_fields, parse_required_f64, stop_active_voices_from_index,
    tri_bool_from_index,
};
use super::views::ReferencePickerOptions;

impl DesktopController {
    pub(crate) fn reset_event_form(&mut self) {
        self.event_form = EventFormState::default();
        self.event_rename_input.clear();
    }

    pub(super) fn clear_event_action_draft(&mut self) {
        self.event_form.selected_action_index = None;
        self.event_form.action_index = EVENT_ACTION_PLAY_INDEX;
        self.event_form.target.clear();
        self.event_form.allow_tail = false;
        self.event_form.fade_out.clear();
        self.event_form.snapshot_name.clear();
        self.event_form.modifier_id.clear();
        self.event_form.priority.clear();
        self.event_form.target_tags.clear();
        self.event_form.stop_active_voices_index = CANCEL_STOP_ACTIVE_UNSET_INDEX;
        self.event_form.delay.clear();
        self.event_form.probability.clear();
        self.event_form.tags.clear();
        self.event_form.rtpc_param.clear();
        self.event_form.rtpc_value.clear();
        self.event_form.condition_enabled = false;
        self.event_form.condition_param.clear();
        self.event_form.condition_operator_index = CONDITION_OP_EQ_INDEX;
        self.event_form.condition_value.clear();
        self.event_form.condition_hysteresis.clear();
        self.event_form.start_region.clear();
        self.event_form.target_region.clear();
        self.event_form.transition_region_name.clear();
        self.event_form.mt_quantize_index = OPT_QUANTIZE_UNSET_INDEX;
        self.event_form.mt_grid_division_index = GRID_DIVISION_QUARTER_INDEX;
        self.event_form.mt_pulse_offset.clear();
        self.event_form.mt_quantize_interval.clear();
        self.event_form.mt_crossfade_duration.clear();
        self.event_form.mt_tail_duration.clear();
        self.event_form.mt_interruptable_index = TRI_BOOL_UNSET_INDEX;
        self.event_form.mt_offset_mode_index = SMART_LOOP_OFFSET_UNSET_INDEX;
        self.event_form.mt_blend_mode_index = BLEND_MODE_UNSET_INDEX;
        self.event_form.stinger_quantize_index = OPT_QUANTIZE_UNSET_INDEX;
        self.event_form.stinger_grid_division_index = GRID_DIVISION_QUARTER_INDEX;
        self.event_form.stinger_pulse_offset.clear();
        self.event_form.stinger_reference_track_id.clear();
    }

    pub(crate) fn set_event_action_type_index(&mut self, index: i32) {
        self.event_form.action_index =
            if (EVENT_ACTION_PLAY_INDEX..=EVENT_ACTION_PLAY_STINGER_INDEX).contains(&index) {
                index
            } else {
                EVENT_ACTION_PLAY_INDEX
            };
    }

    pub(crate) fn event_music_transition_interruptable_quirk_active(&self) -> bool {
        if self.event_form.action_index != EVENT_ACTION_MUSIC_TRANSITION_INDEX
            || self.event_form.mt_interruptable_index != TRI_BOOL_UNSET_INDEX
        {
            return false;
        }
        self.event_form.mt_quantize_index != OPT_QUANTIZE_UNSET_INDEX
            || !self.event_form.mt_quantize_interval.trim().is_empty()
            || !self.event_form.mt_crossfade_duration.trim().is_empty()
            || !self.event_form.mt_tail_duration.trim().is_empty()
            || self.event_form.mt_offset_mode_index != SMART_LOOP_OFFSET_UNSET_INDEX
            || self.event_form.mt_blend_mode_index != BLEND_MODE_UNSET_INDEX
    }

    fn selected_event_action_view(&self) -> Option<&EventActionView> {
        let active_id = self.active_event_id()?;
        let idx = self.event_form.selected_action_index?;
        if !self.event_form.selected_event_id.is_empty()
            && self.event_form.selected_event_id != active_id
        {
            return None;
        }
        self.snapshot
            .events
            .iter()
            .find(|evt| evt.id == active_id)
            .and_then(|evt| evt.actions.get(idx))
    }

    pub(crate) fn selected_deferred_event_action_notice(&self) -> String {
        let Some(action) = self.selected_event_action_view() else {
            return String::new();
        };
        if is_supported_event_action_type(&action.action_type) {
            return String::new();
        }
        let target_note = if action.target.is_empty() {
            String::new()
        } else {
            format!(" targeting '{}'", action.target)
        };
        format!(
            "Read-only deferred M8 (Music) action '{}'{} — cannot be overwritten here; existing action is preserved unchanged unless removed or reordered.",
            action.action_type, target_note
        )
    }

    pub(crate) fn active_event_id(&self) -> Option<&str> {
        let trimmed = self.event_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.events.iter().any(|evt| evt.id == trimmed) {
            return Some(trimmed);
        }
        let selected = self.event_form.selected_event_id.trim();
        if !selected.is_empty() && self.snapshot.events.iter().any(|evt| evt.id == selected) {
            return Some(selected);
        }
        None
    }

    fn parse_event_action_input(&self) -> Result<EventActionInput, String> {
        let action_type = event_action_type_from_index(self.event_form.action_index)?;
        let delay = parse_optional_f64(&self.event_form.delay, "Action delay (ms)")?;
        let probability = parse_optional_f64(&self.event_form.probability, "Action probability")?;
        let tags =
            parse_comma_separated_list(&self.event_form.tags, "Action tags", "'ui' or 'ui, sfx'")?;
        let condition = if self.event_form.condition_enabled {
            let param = self.event_form.condition_param.trim().to_string();
            if param.is_empty() {
                return Err(
                    "Action condition Param ID is required when condition is enabled.".to_string(),
                );
            }
            let operator = condition_operator_from_index(self.event_form.condition_operator_index)?;
            let value =
                parse_required_f64(&self.event_form.condition_value, "Action condition value")?;
            let hysteresis = parse_optional_f64(
                &self.event_form.condition_hysteresis,
                "Action condition hysteresis",
            )?;
            Some(EventActionCondition::new(
                param, operator, value, hysteresis,
            ))
        } else {
            None
        };

        let mut input = EventActionInput {
            event_id: self.event_form.id.clone(),
            action_type: action_type.to_string(),
            delay,
            probability,
            condition,
            tags,
            ..EventActionInput::default()
        };

        match action_type {
            "play" | "pause" | "resume" | "trigger_event" | "load_bank" | "unload_bank" => {
                input.target = self.event_form.target.clone();
            }
            "stop" => {
                input.target = self.event_form.target.clone();
                input.allow_tail = self.event_form.allow_tail;
                input.fade_out = parse_optional_f64(&self.event_form.fade_out, "Fade-out ms")?;
            }
            "set_mixer_state" => {
                input.snapshot_name = Some(self.event_form.snapshot_name.clone());
            }
            "add_mixer_modifier" => {
                input.snapshot_name = Some(self.event_form.snapshot_name.clone());
                input.modifier_id = Some(self.event_form.modifier_id.clone());
                input.priority =
                    parse_optional_f64(&self.event_form.priority, "Modifier priority")?;
            }
            "remove_mixer_modifier" => {
                input.modifier_id = Some(self.event_form.modifier_id.clone());
            }
            "cancel_pending" => {
                input.target_tags = parse_comma_separated_list(
                    &self.event_form.target_tags,
                    "Target tags",
                    "'intro' or 'intro, dialogue'",
                )?;
                input.stop_active_voices =
                    stop_active_voices_from_index(self.event_form.stop_active_voices_index)?;
            }
            "set_rtpc" => {
                let param = self.event_form.rtpc_param.trim().to_string();
                if param.is_empty() {
                    return Err("set_rtpc Param ID is required.".to_string());
                }
                let value = parse_required_f64(&self.event_form.rtpc_value, "set_rtpc value")?;
                input.param = Some(param);
                input.value = Some(value);
            }
            "start_loop" => {
                let target = self.event_form.target.trim().to_string();
                if target.is_empty() {
                    return Err("start_loop target SmartLoop Sound ID is required.".to_string());
                }
                let start_region = self.event_form.start_region.trim().to_string();
                if start_region.is_empty() {
                    return Err("start_loop startRegion is required.".to_string());
                }
                input.target = target;
                input.start_region = Some(start_region);
            }
            "stop_loop" => {
                let target = self.event_form.target.trim().to_string();
                if target.is_empty() {
                    return Err("stop_loop target SmartLoop Sound ID is required.".to_string());
                }
                input.target = target;
            }
            "music_transition" => {
                let target = self.event_form.target.trim().to_string();
                if target.is_empty() {
                    return Err(
                        "music_transition target SmartLoop Sound ID is required.".to_string()
                    );
                }
                let target_region = self.event_form.target_region.trim().to_string();
                if target_region.is_empty() {
                    return Err("music_transition targetRegion is required.".to_string());
                }
                let quantize = parse_optional_quantize_from_fields(
                    self.event_form.mt_quantize_index,
                    self.event_form.mt_grid_division_index,
                    &self.event_form.mt_pulse_offset,
                    "music_transition options.quantize",
                )?;
                let quantize_interval = parse_optional_f64(
                    &self.event_form.mt_quantize_interval,
                    "music_transition options.quantizeInterval",
                )?;
                let crossfade_duration = parse_optional_f64(
                    &self.event_form.mt_crossfade_duration,
                    "music_transition options.crossfadeDuration",
                )?;
                let tail_duration = parse_optional_f64(
                    &self.event_form.mt_tail_duration,
                    "music_transition options.tailDuration",
                )?;
                let interruptable = tri_bool_from_index(
                    self.event_form.mt_interruptable_index,
                    "music_transition options.interruptable",
                )?;
                let offset_mode = offset_mode_from_index(self.event_form.mt_offset_mode_index)?;
                let blend_mode = blend_mode_from_index(self.event_form.mt_blend_mode_index)?;

                input.target = target;
                input.target_region = Some(target_region);
                input.transition_region_name =
                    optional_trimmed(&self.event_form.transition_region_name);
                if quantize.is_some()
                    || quantize_interval.is_some()
                    || crossfade_duration.is_some()
                    || tail_duration.is_some()
                    || interruptable.is_some()
                    || offset_mode.is_some()
                    || blend_mode.is_some()
                {
                    input.transition_options = Some(MusicTransitionOptions {
                        quantize,
                        quantize_interval,
                        crossfade_duration,
                        tail_duration,
                        interruptable,
                        offset_mode,
                        blend_mode,
                    });
                }
            }
            "play_stinger" => {
                let target = self.event_form.target.trim().to_string();
                if target.is_empty() {
                    return Err("play_stinger target Sound ID is required.".to_string());
                }
                let quantize = parse_optional_quantize_from_fields(
                    self.event_form.stinger_quantize_index,
                    self.event_form.stinger_grid_division_index,
                    &self.event_form.stinger_pulse_offset,
                    "play_stinger quantize",
                )?;
                input.target = target;
                input.quantize = quantize;
                input.reference_track_id =
                    optional_trimmed(&self.event_form.stinger_reference_track_id);
            }
            other => return Err(format!("Unsupported event action type '{other}'.")),
        }

        Ok(input)
    }

    pub(super) fn load_event_action_into_form(&mut self, event_id: &str, idx: usize) -> bool {
        let Some(act) = self
            .snapshot
            .events
            .iter()
            .find(|e| e.id == event_id)
            .and_then(|e| e.actions.get(idx))
            .cloned()
        else {
            return false;
        };

        self.event_form.id = event_id.to_string();
        self.event_form.selected_event_id = event_id.to_string();
        self.clear_event_action_draft();
        self.event_form.selected_action_index = Some(idx);

        self.event_form.delay = format_opt_f64(act.delay);
        self.event_form.probability = format_opt_f64(act.probability);
        self.event_form.tags = act.tags.join(", ");
        if let Some(ref cond) = act.condition {
            self.event_form.condition_enabled = true;
            self.event_form.condition_param = cond.param.clone();
            self.event_form.condition_operator_index = index_from_condition_operator(cond.operator);
            self.event_form.condition_value = cond.value.to_string();
            self.event_form.condition_hysteresis = format_opt_f64(cond.hysteresis);
        }

        if let Some(action_idx) = index_from_event_action_type(&act.action_type) {
            self.event_form.action_index = action_idx;
            match act.action_type.as_str() {
                "play" | "pause" | "resume" | "trigger_event" | "load_bank" | "unload_bank" => {
                    self.event_form.target = act.target;
                }
                "stop" => {
                    self.event_form.target = act.target;
                    self.event_form.allow_tail = act.allow_tail.unwrap_or(false);
                    self.event_form.fade_out = format_opt_f64(act.fade_out);
                }
                "set_mixer_state" => {
                    self.event_form.snapshot_name = act.snapshot_name.unwrap_or_default();
                }
                "add_mixer_modifier" => {
                    self.event_form.snapshot_name = act.snapshot_name.unwrap_or_default();
                    self.event_form.modifier_id = act.modifier_id.unwrap_or_default();
                    self.event_form.priority = format_opt_f64(act.priority);
                }
                "remove_mixer_modifier" => {
                    self.event_form.modifier_id = act.modifier_id.unwrap_or_default();
                }
                "cancel_pending" => {
                    self.event_form.target_tags = act.target_tags.join(", ");
                    self.event_form.stop_active_voices_index =
                        index_from_stop_active_voices(act.stop_active_voices);
                }
                "set_rtpc" => {
                    self.event_form.rtpc_param = act.param.unwrap_or(act.target);
                    self.event_form.rtpc_value = format_opt_f64(act.value);
                }
                "start_loop" => {
                    self.event_form.target = act.target;
                    self.event_form.start_region = act.start_region.unwrap_or_default();
                }
                "stop_loop" => {
                    self.event_form.target = act.target;
                }
                "music_transition" => {
                    self.event_form.target = act.target;
                    self.event_form.target_region = act.target_region.unwrap_or_default();
                    self.event_form.transition_region_name =
                        act.transition_region_name.unwrap_or_default();
                    if let Some(opts) = act.transition_options {
                        let (q_idx, div_idx, pulse) = decompose_optional_quantize(opts.quantize);
                        self.event_form.mt_quantize_index = q_idx;
                        self.event_form.mt_grid_division_index = div_idx;
                        self.event_form.mt_pulse_offset = pulse;
                        self.event_form.mt_quantize_interval =
                            format_opt_f64(opts.quantize_interval);
                        self.event_form.mt_crossfade_duration =
                            format_opt_f64(opts.crossfade_duration);
                        self.event_form.mt_tail_duration = format_opt_f64(opts.tail_duration);
                        self.event_form.mt_interruptable_index =
                            index_from_tri_bool(opts.interruptable);
                        self.event_form.mt_offset_mode_index =
                            index_from_offset_mode(opts.offset_mode);
                        self.event_form.mt_blend_mode_index =
                            index_from_blend_mode(opts.blend_mode);
                    }
                }
                "play_stinger" => {
                    self.event_form.target = act.target;
                    let (q_idx, div_idx, pulse) = decompose_optional_quantize(act.quantize);
                    self.event_form.stinger_quantize_index = q_idx;
                    self.event_form.stinger_grid_division_index = div_idx;
                    self.event_form.stinger_pulse_offset = pulse;
                    self.event_form.stinger_reference_track_id =
                        act.reference_track_id.unwrap_or_default();
                }
                _ => {}
            }
        } else {
            self.event_form.action_index = EVENT_ACTION_PLAY_INDEX;
            self.event_form.target = event_action_display_target(&act);
        }
        true
    }

    pub(crate) fn save_event_action(&mut self) {
        let trimmed_id = self.event_form.id.trim().to_string();

        if let Some(idx) = self.event_form.selected_action_index
            && self.event_form.selected_event_id == trimmed_id
        {
            let existing_action = self
                .snapshot
                .events
                .iter()
                .find(|e| e.id == trimmed_id)
                .and_then(|e| e.actions.get(idx))
                .cloned();
            if let Some(ref existing) = existing_action
                && !is_supported_event_action_type(&existing.action_type)
            {
                self.set_error_banner(format!(
                    "Action #{} in event '{trimmed_id}' is deferred '{}', which is read-only; existing action was preserved unchanged.",
                    idx + 1,
                    existing.action_type
                ));
                return;
            }

            let input = match self.parse_event_action_input() {
                Ok(v) => v,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };

            match self.core.update_event_action_at(idx, input) {
                Ok(()) => {
                    self.finish_mutation(format!(
                        "Updated action #{} in event '{trimmed_id}'.",
                        idx + 1
                    ));
                    let _ = self.load_event_action_into_form(&trimmed_id, idx);
                }
                Err(err) => self.handle_operation_error(err),
            }
            return;
        }

        let single_existing_action = self
            .snapshot
            .events
            .iter()
            .find(|e| e.id == trimmed_id)
            .filter(|evt| evt.actions.len() == 1)
            .map(|evt| evt.actions[0].clone());
        if let Some(ref existing) = single_existing_action
            && !is_supported_event_action_type(&existing.action_type)
        {
            self.set_error_banner(format!(
                "Event '{trimmed_id}' contains deferred '{}' action, which is read-only and cannot be overwritten; existing action was preserved unchanged.",
                existing.action_type
            ));
            return;
        }

        let input = match self.parse_event_action_input() {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        match self.core.upsert_event_action(input) {
            Ok(()) => {
                self.event_form.id = trimmed_id.clone();
                self.event_form.selected_event_id = trimmed_id.clone();
                self.event_form.selected_action_index = Some(0);
                self.finish_mutation("Saved event action.");
                let _ = self.load_event_action_into_form(&trimmed_id, 0);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn add_event_action(&mut self) {
        let input = match self.parse_event_action_input() {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let trimmed_id = self.event_form.id.trim().to_string();
        match self.core.append_event_action(input) {
            Ok(new_idx) => {
                self.event_form.id = trimmed_id.clone();
                self.event_form.selected_event_id = trimmed_id.clone();
                self.event_form.selected_action_index = Some(new_idx);
                self.finish_mutation(format!(
                    "Added action #{} to event '{trimmed_id}'.",
                    new_idx + 1
                ));
                let _ = self.load_event_action_into_form(&trimmed_id, new_idx);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn select_event(&mut self, id: &str) {
        if let Some(evt) = self.snapshot.events.iter().find(|e| e.id == id) {
            self.event_rename_input.clear();
            let evt_id = evt.id.clone();
            let has_actions = !evt.actions.is_empty();
            self.event_form.id = evt_id.clone();
            self.event_form.selected_event_id = evt_id.clone();
            if has_actions {
                let _ = self.load_event_action_into_form(&evt_id, 0);
            } else {
                self.clear_event_action_draft();
            }
        }
    }

    pub(crate) fn select_event_action(&mut self, action_index: i32) {
        let Ok(idx) = usize::try_from(action_index) else {
            self.set_error_banner(format!(
                "Invalid event action index {action_index}: index must be non-negative."
            ));
            return;
        };
        let Some(event_id) = self.active_event_id().map(ToString::to_string) else {
            self.set_error_banner("Select or save an event before choosing an action.");
            return;
        };
        if self.load_event_action_into_form(&event_id, idx) {
            let action_type = self
                .snapshot
                .events
                .iter()
                .find(|e| e.id == event_id)
                .and_then(|e| e.actions.get(idx))
                .map_or_default(|a| a.action_type.as_str());
            if is_supported_event_action_type(action_type) {
                self.set_status_info(format!(
                    "Selected action #{} ({action_type}) in event '{event_id}' for editing.",
                    idx + 1
                ));
            } else {
                self.set_status_info(format!(
                    "Selected deferred {action_type} action #{} in event '{event_id}' (read-only).",
                    idx + 1
                ));
            }
        } else {
            self.set_error_banner(format!(
                "Action #{} was not found in event '{event_id}'.",
                idx + 1
            ));
        }
    }

    pub(crate) fn remove_event_action(&mut self, action_index: i32) {
        let Ok(idx) = usize::try_from(action_index) else {
            self.set_error_banner(format!(
                "Invalid event action index {action_index}: index must be non-negative."
            ));
            return;
        };
        let Some(event_id) = self.active_event_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing event before removing an action.");
            return;
        };
        match self.core.remove_event_action_at(&event_id, idx) {
            Ok(_) => {
                self.finish_mutation(format!(
                    "Removed action #{} from event '{event_id}'.",
                    idx + 1
                ));
                let remaining_len = self
                    .snapshot
                    .events
                    .iter()
                    .find(|e| e.id == event_id)
                    .map_or(0, |e| e.actions.len());
                self.event_form.id = event_id.clone();
                self.event_form.selected_event_id = event_id.clone();
                if remaining_len > 0 {
                    let next_idx = idx.min(remaining_len - 1);
                    let _ = self.load_event_action_into_form(&event_id, next_idx);
                } else {
                    self.clear_event_action_draft();
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn move_event_action_up(&mut self, action_index: i32) {
        self.move_event_action(action_index, true);
    }

    pub(crate) fn move_event_action_down(&mut self, action_index: i32) {
        self.move_event_action(action_index, false);
    }

    fn move_event_action(&mut self, action_index: i32, move_earlier: bool) {
        let Ok(idx) = usize::try_from(action_index) else {
            self.set_error_banner(format!(
                "Invalid event action index {action_index}: index must be non-negative."
            ));
            return;
        };
        let Some(event_id) = self.active_event_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing event before reordering actions.");
            return;
        };
        match self.core.move_event_action(&event_id, idx, move_earlier) {
            Ok(Some(new_idx)) => {
                self.event_form.id = event_id.clone();
                self.event_form.selected_event_id = event_id.clone();
                self.event_form.selected_action_index = Some(new_idx);
                self.finish_mutation(format!(
                    "Moved action #{} to #{} in event '{event_id}'.",
                    idx + 1,
                    new_idx + 1
                ));
                let _ = self.load_event_action_into_form(&event_id, new_idx);
            }
            Ok(None) => {
                let edge = if move_earlier { "first" } else { "last" };
                self.set_status_info(format!(
                    "Action #{} is already the {edge} action in event '{event_id}'.",
                    idx + 1
                ));
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub(crate) fn remove_event(&mut self, id: &str) {
        match self.core.remove_event(id) {
            Ok(_) => {
                let removed_id = id.trim();
                let should_reselect = self.event_form.selected_event_id == removed_id
                    || self.event_form.id.trim() == removed_id;
                self.finish_mutation(format!("Removed event '{id}'."));
                if should_reselect {
                    if let Some(first_evt) = self.snapshot.events.first().map(|e| e.id.clone()) {
                        self.select_event(&first_evt);
                    } else {
                        self.reset_event_form();
                    }
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    fn event_target_available_ids(&self) -> Vec<String> {
        match self.event_form.action_index {
            EVENT_ACTION_PLAY_INDEX
            | EVENT_ACTION_STOP_INDEX
            | EVENT_ACTION_PAUSE_INDEX
            | EVENT_ACTION_RESUME_INDEX
            | EVENT_ACTION_PLAY_STINGER_INDEX => self.available_sound_ids(),
            EVENT_ACTION_START_LOOP_INDEX
            | EVENT_ACTION_STOP_LOOP_INDEX
            | EVENT_ACTION_MUSIC_TRANSITION_INDEX => self.available_smart_loop_sound_ids(),
            EVENT_ACTION_TRIGGER_EVENT_INDEX => self.available_event_ids(),
            EVENT_ACTION_LOAD_BANK_INDEX | EVENT_ACTION_UNLOAD_BANK_INDEX => {
                self.available_bank_ids()
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn event_target_picker(&self) -> ReferencePickerOptions {
        let available_ids = self.event_target_available_ids();
        build_reference_picker_options(&available_ids, &self.event_form.target, false)
    }

    pub(crate) fn pick_event_target(&mut self, selection: &str) {
        let available_ids = self.event_target_available_ids();
        self.event_form.target = decode_reference_picker_selection(selection, &available_ids);
    }

    pub(crate) fn event_start_region_picker(&self) -> ReferencePickerOptions {
        let (loop_ids, transition_ids, _) =
            self.saved_smart_loop_partitioned_regions(&self.event_form.target);
        build_role_filtered_region_picker_options(
            &loop_ids,
            &transition_ids,
            &self.event_form.start_region,
            RegionPickerRole::Loop,
            false,
        )
    }

    pub(crate) fn pick_event_start_region(&mut self, selection: &str) {
        let (loop_ids, _, _) = self.saved_smart_loop_partitioned_regions(&self.event_form.target);
        self.event_form.start_region = decode_role_filtered_region_selection(selection, &loop_ids);
    }

    pub(crate) fn event_target_region_picker(&self) -> ReferencePickerOptions {
        let (loop_ids, transition_ids, _) =
            self.saved_smart_loop_partitioned_regions(&self.event_form.target);
        build_role_filtered_region_picker_options(
            &loop_ids,
            &transition_ids,
            &self.event_form.target_region,
            RegionPickerRole::Loop,
            false,
        )
    }

    pub(crate) fn pick_event_target_region(&mut self, selection: &str) {
        let (loop_ids, _, _) = self.saved_smart_loop_partitioned_regions(&self.event_form.target);
        self.event_form.target_region = decode_role_filtered_region_selection(selection, &loop_ids);
    }

    pub(crate) fn event_transition_region_picker(&self) -> ReferencePickerOptions {
        let (loop_ids, transition_ids, _) =
            self.saved_smart_loop_partitioned_regions(&self.event_form.target);
        build_role_filtered_region_picker_options(
            &loop_ids,
            &transition_ids,
            &self.event_form.transition_region_name,
            RegionPickerRole::Transition,
            true,
        )
    }

    pub(crate) fn pick_event_transition_region(&mut self, selection: &str) {
        let (_, transition_ids, _) =
            self.saved_smart_loop_partitioned_regions(&self.event_form.target);
        self.event_form.transition_region_name =
            decode_role_filtered_region_selection(selection, &transition_ids);
    }

    pub(crate) fn event_music_transition_no_transition_hint(&self) -> String {
        let (loop_ids, transition_ids, is_sl) =
            self.saved_smart_loop_partitioned_regions(&self.event_form.target);
        if !is_sl {
            return String::new();
        }
        format_no_transition_regions_hint(
            self.event_form.target.trim(),
            !loop_ids.is_empty() || !transition_ids.is_empty(),
            transition_ids.len(),
        )
    }

    pub(crate) fn event_stinger_ref_track_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_smart_loop_sound_ids(),
            &self.event_form.stinger_reference_track_id,
            true,
        )
    }

    pub(crate) fn pick_event_stinger_ref_track(&mut self, selection: &str) {
        let loop_ids = self.available_smart_loop_sound_ids();
        self.event_form.stinger_reference_track_id =
            decode_reference_picker_selection(selection, &loop_ids);
    }

    pub(crate) fn event_snapshot_name_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_snapshot_ids(),
            &self.event_form.snapshot_name,
            false,
        )
    }

    pub(crate) fn pick_event_snapshot_name(&mut self, selection: &str) {
        let snapshot_ids = self.available_snapshot_ids();
        self.event_form.snapshot_name = decode_reference_picker_selection(selection, &snapshot_ids);
    }

    pub(crate) fn event_rtpc_param_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.event_form.rtpc_param,
            false,
        )
    }

    pub(crate) fn pick_event_rtpc_param(&mut self, selection: &str) {
        let rtpc_ids = self.available_rtpc_param_ids();
        self.event_form.rtpc_param = decode_reference_picker_selection(selection, &rtpc_ids);
    }

    pub(crate) fn event_condition_param_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.event_form.condition_param,
            false,
        )
    }

    pub(crate) fn pick_event_condition_param(&mut self, selection: &str) {
        let rtpc_ids = self.available_rtpc_param_ids();
        self.event_form.condition_param = decode_reference_picker_selection(selection, &rtpc_ids);
    }
}
