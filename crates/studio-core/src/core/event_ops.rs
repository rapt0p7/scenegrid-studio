//! Event CRUD, ordered action list operations, and action builder/view converters.

use crate::operations::{EventActionInput, EventActionView, OperationError};
use crate::scenegrid::model::{
    EventAction, EventActionCondition, EventActionKind, EventConfig, MusicTransitionOptions,
    QuantizeType, StopOptions,
};
use crate::scenegrid::validation::{DiagnosticCode, EntityType, ValidationReport};

use super::StudioCore;
use super::helpers::{ensure_non_empty_id, normalize_optional_trimmed};

impl StudioCore {
    /// Adds a new event to the active project.
    pub fn add_event(
        &mut self,
        id: impl Into<String>,
        event: EventConfig,
    ) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Event, &id)?;
        let label = format!("Add event '{id}'");
        self.mutate_project(label, |project| {
            if project.events.contains_key(&id) {
                return Err(OperationError::EntityAlreadyExists {
                    entity_type: EntityType::Event,
                    id,
                });
            }
            project.events.insert(id, event);
            Ok(())
        })
    }

    /// Updates an existing event in the active project.
    pub fn update_event(&mut self, id: &str, event: EventConfig) -> Result<(), OperationError> {
        self.mutate_project(format!("Update event '{id}'"), |project| {
            let slot =
                project
                    .events
                    .get_mut(id)
                    .ok_or_else(|| OperationError::EntityNotFound {
                        entity_type: EntityType::Event,
                        id: id.to_string(),
                    })?;
            *slot = event;
            Ok(())
        })
    }

    /// Removes an existing event from the active project.
    pub fn remove_event(&mut self, id: &str) -> Result<EventConfig, OperationError> {
        self.mutate_project(format!("Remove event '{id}'"), |project| {
            project
                .events
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Event,
                    id: id.to_string(),
                })
        })
    }

    /// Adds or replaces a `play`/`stop` action on a Milestone 1 event with zero or one existing actions.
    ///
    /// Rejects editing existing events that contain multiple actions when using this unindexed
    /// single-action API; use [`Self::append_event_action`] or [`Self::update_event_action_at`] for
    /// multi-action events.
    pub fn upsert_event_action(&mut self, input: EventActionInput) -> Result<(), OperationError> {
        let event_id = input.event_id.trim().to_string();
        ensure_non_empty_id(EntityType::Event, &event_id)?;

        if let Some(existing) = self.project_ref()?.events.get(&event_id)
            && existing.actions.len() > 1
        {
            let mut report = ValidationReport::default();
            report.push_error(
                DiagnosticCode::UnsupportedMultiActionEventEdit,
                EntityType::Event,
                &event_id,
                format!("events.{event_id}.actions"),
                format!(
                    "Event '{event_id}' has {} actions and cannot be safely edited through the single-action event editor; existing actions were preserved unchanged.",
                    existing.actions.len()
                ),
            );
            return Err(OperationError::ValidationFailed(report));
        }

        let action = build_event_action(&event_id, None, &input)?;
        let label = format!("Upsert event '{event_id}' action");
        self.mutate_project(label, |project| {
            let event = project.events.entry(event_id).or_default();
            event.actions = vec![action];
            Ok(())
        })
    }

    /// Appends a `play` or `stop` action to an existing or newly created Milestone 1 event.
    ///
    /// Returns the zero-based index of the newly appended action.
    pub fn append_event_action(
        &mut self,
        input: EventActionInput,
    ) -> Result<usize, OperationError> {
        let event_id = input.event_id.trim().to_string();
        ensure_non_empty_id(EntityType::Event, &event_id)?;
        let _ = self.project_ref()?;

        let action = build_event_action(&event_id, None, &input)?;
        let label = format!("Append event '{event_id}' action");
        self.mutate_project(label, |project| {
            let event = project.events.entry(event_id).or_default();
            event.actions.push(action);
            Ok(event.actions.len() - 1)
        })
    }

    /// Updates a single `play` or `stop` action at `action_index` inside an existing event without
    /// modifying or reordering any other action in the event.
    pub fn update_event_action_at(
        &mut self,
        action_index: usize,
        input: EventActionInput,
    ) -> Result<(), OperationError> {
        let event_id = input.event_id.trim().to_string();
        ensure_non_empty_id(EntityType::Event, &event_id)?;

        let existing_len = {
            let event = self.project_ref()?.events.get(&event_id).ok_or_else(|| {
                OperationError::EntityNotFound {
                    entity_type: EntityType::Event,
                    id: event_id.clone(),
                }
            })?;
            event.actions.len()
        };

        if action_index >= existing_len {
            return Err(out_of_range_event_action_error(
                &event_id,
                action_index,
                existing_len,
            ));
        }

        let action = build_event_action(&event_id, Some(action_index), &input)?;
        let label = format!("Update event '{event_id}' action #{action_index}");
        self.mutate_project(label, |project| {
            let Some(event) = project.events.get_mut(&event_id) else {
                return Err(OperationError::EntityNotFound {
                    entity_type: EntityType::Event,
                    id: event_id.clone(),
                });
            };
            let len = event.actions.len();
            let Some(slot) = event.actions.get_mut(action_index) else {
                return Err(out_of_range_event_action_error(
                    &event_id,
                    action_index,
                    len,
                ));
            };
            *slot = action;
            Ok(())
        })
    }

    /// Removes the action at `action_index` from an existing event while preserving the event and
    /// the order of all remaining actions.
    pub fn remove_event_action_at(
        &mut self,
        event_id: &str,
        action_index: usize,
    ) -> Result<EventAction, OperationError> {
        let event_id = event_id.trim();
        ensure_non_empty_id(EntityType::Event, event_id)?;

        self.mutate_project(
            format!("Remove event '{event_id}' action #{action_index}"),
            |project| {
                let event = project.events.get_mut(event_id).ok_or_else(|| {
                    OperationError::EntityNotFound {
                        entity_type: EntityType::Event,
                        id: event_id.to_string(),
                    }
                })?;

                if action_index >= event.actions.len() {
                    return Err(out_of_range_event_action_error(
                        event_id,
                        action_index,
                        event.actions.len(),
                    ));
                }

                Ok(event.actions.remove(action_index))
            },
        )
    }

    /// Moves the action at `action_index` one slot earlier (`move_earlier = true`) or later
    /// (`move_earlier = false`).
    ///
    /// Returns `Ok(None)` without mutating when the action is already at the boundary.
    pub fn move_event_action(
        &mut self,
        event_id: &str,
        action_index: usize,
        move_earlier: bool,
    ) -> Result<Option<usize>, OperationError> {
        let event_id = event_id.trim();
        ensure_non_empty_id(EntityType::Event, event_id)?;

        self.mutate_project(format!("Move event '{event_id}' action"), |project| {
            let event =
                project
                    .events
                    .get_mut(event_id)
                    .ok_or_else(|| OperationError::EntityNotFound {
                        entity_type: EntityType::Event,
                        id: event_id.to_string(),
                    })?;

            if action_index >= event.actions.len() {
                return Err(out_of_range_event_action_error(
                    event_id,
                    action_index,
                    event.actions.len(),
                ));
            }

            let new_index = if move_earlier {
                if action_index == 0 {
                    return Ok(None);
                }
                action_index - 1
            } else {
                if action_index + 1 >= event.actions.len() {
                    return Ok(None);
                }
                action_index + 1
            };

            event.actions.swap(action_index, new_index);
            Ok(Some(new_index))
        })
    }
}

pub(super) fn event_action_to_view(action: &EventAction) -> EventActionView {
    let mut view = EventActionView {
        action_type: action.kind.action_type().to_string(),
        target: String::new(),
        allow_tail: None,
        fade_out: None,
        snapshot_name: None,
        modifier_id: None,
        priority: None,
        target_tags: Vec::new(),
        stop_active_voices: None,
        param: None,
        value: None,
        start_region: None,
        target_region: None,
        transition_region_name: None,
        transition_options: None,
        quantize: None,
        reference_track_id: None,
        delay: action.delay,
        probability: action.probability,
        condition: action.condition.clone(),
        tags: action.tags.clone(),
    };

    match &action.kind {
        EventActionKind::Play { target }
        | EventActionKind::Pause { target }
        | EventActionKind::Resume { target }
        | EventActionKind::TriggerEvent { target }
        | EventActionKind::LoadBank { target }
        | EventActionKind::UnloadBank { target } => {
            view.target = target.clone();
        }
        EventActionKind::Stop { target, options } => {
            view.target = target.clone();
            view.allow_tail = options.as_ref().and_then(|o| o.allow_tail);
            view.fade_out = options.as_ref().and_then(|o| o.fade_out);
        }
        EventActionKind::SetMixerState { snapshot_name } => {
            view.snapshot_name = Some(snapshot_name.clone());
        }
        EventActionKind::AddMixerModifier {
            snapshot_name,
            modifier_id,
            priority,
        } => {
            view.snapshot_name = Some(snapshot_name.clone());
            view.modifier_id = Some(modifier_id.clone());
            view.priority = *priority;
        }
        EventActionKind::RemoveMixerModifier { modifier_id } => {
            view.modifier_id = Some(modifier_id.clone());
        }
        EventActionKind::CancelPending {
            target_tags,
            stop_active_voices,
        } => {
            view.target_tags = target_tags.clone();
            view.stop_active_voices = *stop_active_voices;
        }
        EventActionKind::SetRtpc { param, value } => {
            view.param = Some(param.clone());
            view.value = Some(*value);
        }
        EventActionKind::StartLoop {
            target,
            start_region,
        } => {
            view.target = target.clone();
            view.start_region = Some(start_region.clone());
        }
        EventActionKind::StopLoop { target } => {
            view.target = target.clone();
        }
        EventActionKind::MusicTransition {
            target,
            target_region,
            transition_region_name,
            options,
        } => {
            view.target = target.clone();
            view.target_region = Some(target_region.clone());
            view.transition_region_name = transition_region_name.clone();
            view.transition_options = options.clone();
        }
        EventActionKind::PlayStinger {
            target,
            quantize,
            reference_track_id,
        } => {
            view.target = target.clone();
            view.quantize = *quantize;
            view.reference_track_id = reference_track_id.clone();
        }
    }

    view
}

fn event_action_field_path(event_id: &str, action_index: Option<usize>, field: &str) -> String {
    match action_index {
        Some(idx) => format!("events.{event_id}.actions[{idx}].{field}"),
        None => format!("events.{event_id}.actions.{field}"),
    }
}

fn single_event_action_validation_error(
    code: DiagnosticCode,
    event_id: &str,
    action_index: Option<usize>,
    field: &str,
    message: String,
) -> OperationError {
    let mut report = ValidationReport::default();
    report.push_error(
        code,
        EntityType::Event,
        event_id,
        event_action_field_path(event_id, action_index, field),
        message,
    );
    OperationError::ValidationFailed(report)
}

fn out_of_range_event_action_error(
    event_id: &str,
    action_index: usize,
    len: usize,
) -> OperationError {
    let mut report = ValidationReport::default();
    report.push_error(
        DiagnosticCode::InvalidEventActionOption,
        EntityType::Event,
        event_id,
        format!("events.{event_id}.actions[{action_index}]"),
        format!(
            "Event '{event_id}' has {len} action(s); action index {action_index} is out of range."
        ),
    );
    OperationError::ValidationFailed(report)
}

fn build_event_action(
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<EventAction, OperationError> {
    let normalized_tags = validate_action_envelope(event_id, action_index, input)?;
    let action_type = input.action_type.trim().to_ascii_lowercase();
    let kind = build_event_action_kind(&action_type, event_id, action_index, input)?;
    let condition = build_event_action_condition(event_id, action_index, input)?;

    Ok(EventAction {
        kind,
        delay: input.delay,
        probability: input.probability,
        condition,
        tags: normalized_tags,
    })
}

fn validate_action_envelope(
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<Vec<String>, OperationError> {
    if let Some(delay) = input.delay
        && (!delay.is_finite() || delay < 0.0)
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "delay",
            format!("Event '{event_id}' action delay must be finite and >= 0.0, got {delay}."),
        ));
    }

    if let Some(probability) = input.probability
        && (!probability.is_finite() || !(0.0..=1.0).contains(&probability))
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "probability",
            format!(
                "Event '{event_id}' action probability must be finite and in 0.0..=1.0, got {probability}."
            ),
        ));
    }

    let mut normalized_tags = Vec::with_capacity(input.tags.len());
    for (t_idx, raw_tag) in input.tags.iter().enumerate() {
        let trimmed = raw_tag.trim();
        if trimmed.is_empty() {
            return Err(single_event_action_validation_error(
                DiagnosticCode::InvalidEventActionOption,
                event_id,
                action_index,
                &format!("tags[{t_idx}]"),
                format!("Event '{event_id}' action tags[{t_idx}] must not be empty or whitespace."),
            ));
        }
        normalized_tags.push(trimmed.to_string());
    }

    Ok(normalized_tags)
}

fn build_event_action_kind(
    action_type: &str,
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<EventActionKind, OperationError> {
    match action_type {
        "play" => build_sound_target_kind(input, |target| EventActionKind::Play { target }),
        "pause" => build_sound_target_kind(input, |target| EventActionKind::Pause { target }),
        "resume" => build_sound_target_kind(input, |target| EventActionKind::Resume { target }),
        "stop" => build_stop_event_action(event_id, action_index, input),
        "set_mixer_state" | "add_mixer_modifier" | "remove_mixer_modifier" => {
            build_snapshot_event_action(action_type, event_id, action_index, input)
        }
        "trigger_event" => build_trigger_event_action(input),
        "load_bank" | "unload_bank" => build_bank_event_action(action_type, input),
        "cancel_pending" => build_cancel_pending_action(event_id, action_index, input),
        "set_rtpc" => build_rtpc_event_action(event_id, action_index, input),
        "start_loop" | "stop_loop" | "music_transition" | "play_stinger" => {
            build_music_event_action(action_type, event_id, action_index, input)
        }
        other => Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Event,
            id: other.to_string(),
        }),
    }
}

fn build_sound_target_kind(
    input: &EventActionInput,
    wrap: impl FnOnce(String) -> EventActionKind,
) -> Result<EventActionKind, OperationError> {
    let target = input.target.trim().to_string();
    ensure_non_empty_id(EntityType::Sound, &target)?;
    Ok(wrap(target))
}

fn build_stop_event_action(
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<EventActionKind, OperationError> {
    let target = input.target.trim().to_string();
    ensure_non_empty_id(EntityType::Sound, &target)?;
    if let Some(fade_out) = input.fade_out
        && (!fade_out.is_finite() || fade_out < 0.0)
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "options.fade_out",
            format!(
                "Event '{event_id}' stop action fade_out must be finite and >= 0.0, got {fade_out}."
            ),
        ));
    }

    let options = if input.allow_tail || input.fade_out.is_some() {
        Some(StopOptions {
            allow_tail: if input.allow_tail { Some(true) } else { None },
            fade_out: input.fade_out,
        })
    } else {
        None
    };
    Ok(EventActionKind::Stop { target, options })
}

fn build_snapshot_event_action(
    action_type: &str,
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<EventActionKind, OperationError> {
    match action_type {
        "set_mixer_state" => {
            let snapshot_name = input
                .snapshot_name
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            ensure_non_empty_id(EntityType::Snapshot, &snapshot_name)?;
            Ok(EventActionKind::SetMixerState { snapshot_name })
        }
        "add_mixer_modifier" => {
            let snapshot_name = input
                .snapshot_name
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            ensure_non_empty_id(EntityType::Snapshot, &snapshot_name)?;
            let modifier_id = input
                .modifier_id
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            ensure_non_empty_id(EntityType::Event, &modifier_id)?;
            if let Some(priority) = input.priority
                && !priority.is_finite()
            {
                return Err(single_event_action_validation_error(
                    DiagnosticCode::InvalidEventActionOption,
                    event_id,
                    action_index,
                    "priority",
                    format!(
                        "Event '{event_id}' add_mixer_modifier priority must be finite, got {priority}."
                    ),
                ));
            }
            Ok(EventActionKind::AddMixerModifier {
                snapshot_name,
                modifier_id,
                priority: input.priority,
            })
        }
        _ => {
            let modifier_id = input
                .modifier_id
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            ensure_non_empty_id(EntityType::Event, &modifier_id)?;
            Ok(EventActionKind::RemoveMixerModifier { modifier_id })
        }
    }
}

fn build_trigger_event_action(input: &EventActionInput) -> Result<EventActionKind, OperationError> {
    let target = input.target.trim().to_string();
    ensure_non_empty_id(EntityType::Event, &target)?;
    Ok(EventActionKind::TriggerEvent { target })
}

fn build_bank_event_action(
    action_type: &str,
    input: &EventActionInput,
) -> Result<EventActionKind, OperationError> {
    let target = input.target.trim().to_string();
    ensure_non_empty_id(EntityType::Bank, &target)?;
    if action_type == "load_bank" {
        Ok(EventActionKind::LoadBank { target })
    } else {
        Ok(EventActionKind::UnloadBank { target })
    }
}

fn build_cancel_pending_action(
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<EventActionKind, OperationError> {
    if input.target_tags.is_empty() {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "targetTags",
            format!("Event '{event_id}' cancel_pending action requires at least one target tag."),
        ));
    }
    let mut normalized_target_tags = Vec::with_capacity(input.target_tags.len());
    for (t_idx, raw_tag) in input.target_tags.iter().enumerate() {
        let trimmed = raw_tag.trim();
        if trimmed.is_empty() {
            return Err(single_event_action_validation_error(
                DiagnosticCode::InvalidEventActionOption,
                event_id,
                action_index,
                &format!("targetTags[{t_idx}]"),
                format!(
                    "Event '{event_id}' cancel_pending targetTags[{t_idx}] must not be empty or whitespace."
                ),
            ));
        }
        normalized_target_tags.push(trimmed.to_string());
    }
    Ok(EventActionKind::CancelPending {
        target_tags: normalized_target_tags,
        stop_active_voices: input.stop_active_voices,
    })
}

fn build_rtpc_event_action(
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<EventActionKind, OperationError> {
    let param = input.param.as_deref().unwrap_or("").trim().to_string();
    ensure_non_empty_id(EntityType::RtpcParam, &param)?;
    let Some(value) = input.value else {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "value",
            format!("Event '{event_id}' set_rtpc action requires a finite numeric value."),
        ));
    };
    if !value.is_finite() {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "value",
            format!("Event '{event_id}' set_rtpc action value must be finite, got {value}."),
        ));
    }
    Ok(EventActionKind::SetRtpc { param, value })
}

fn build_music_event_action(
    action_type: &str,
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<EventActionKind, OperationError> {
    match action_type {
        "start_loop" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Sound, &target)?;
            let start_region = input
                .start_region
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            if start_region.is_empty() {
                return Err(single_event_action_validation_error(
                    DiagnosticCode::EmptyIdentifier,
                    event_id,
                    action_index,
                    "startRegion",
                    format!(
                        "Event '{event_id}' start_loop action requires a non-empty startRegion."
                    ),
                ));
            }
            Ok(EventActionKind::StartLoop {
                target,
                start_region,
            })
        }
        "stop_loop" => {
            build_sound_target_kind(input, |target| EventActionKind::StopLoop { target })
        }
        "music_transition" => build_music_transition_action(event_id, action_index, input),
        _ => build_play_stinger_action(event_id, action_index, input),
    }
}

fn build_music_transition_action(
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<EventActionKind, OperationError> {
    let target = input.target.trim().to_string();
    ensure_non_empty_id(EntityType::Sound, &target)?;
    let target_region = input
        .target_region
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    if target_region.is_empty() {
        return Err(single_event_action_validation_error(
            DiagnosticCode::EmptyIdentifier,
            event_id,
            action_index,
            "targetRegion",
            format!(
                "Event '{event_id}' music_transition action requires a non-empty targetRegion."
            ),
        ));
    }
    let transition_region_name = normalize_optional_trimmed(input.transition_region_name.clone());
    let options =
        build_music_transition_options(event_id, action_index, input.transition_options.as_ref())?;
    Ok(EventActionKind::MusicTransition {
        target,
        target_region,
        transition_region_name,
        options,
    })
}

fn build_music_transition_options(
    event_id: &str,
    action_index: Option<usize>,
    raw_opts: Option<&MusicTransitionOptions>,
) -> Result<Option<MusicTransitionOptions>, OperationError> {
    let Some(raw_opts) = raw_opts else {
        return Ok(None);
    };
    if let Some(QuantizeType::ExactPulse { pulse_offset }) = raw_opts.quantize
        && (!pulse_offset.is_finite() || pulse_offset < 0.0 || pulse_offset.fract() != 0.0)
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidQuantize,
            event_id,
            action_index,
            "options.quantize.pulseOffset",
            format!(
                "Event '{event_id}' music_transition options.quantize.pulseOffset must be a finite non-negative integer, got {pulse_offset}."
            ),
        ));
    }
    if let Some(interval) = raw_opts.quantize_interval
        && (!interval.is_finite() || interval <= 0.0)
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "options.quantizeInterval",
            format!(
                "Event '{event_id}' music_transition options.quantizeInterval must be finite and > 0.0, got {interval}."
            ),
        ));
    }
    if let Some(cf) = raw_opts.crossfade_duration
        && (!cf.is_finite() || cf < 0.0)
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "options.crossfadeDuration",
            format!(
                "Event '{event_id}' music_transition options.crossfadeDuration must be finite and >= 0.0, got {cf}."
            ),
        ));
    }
    if let Some(tail) = raw_opts.tail_duration
        && (!tail.is_finite() || tail < 0.0)
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "options.tailDuration",
            format!(
                "Event '{event_id}' music_transition options.tailDuration must be finite and >= 0.0, got {tail}."
            ),
        ));
    }
    Ok(Some(MusicTransitionOptions {
        quantize: raw_opts.quantize,
        quantize_interval: raw_opts.quantize_interval,
        crossfade_duration: raw_opts.crossfade_duration,
        tail_duration: raw_opts.tail_duration,
        interruptable: raw_opts.interruptable,
        offset_mode: raw_opts.offset_mode,
        blend_mode: raw_opts.blend_mode,
    }))
}

fn build_play_stinger_action(
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<EventActionKind, OperationError> {
    let target = input.target.trim().to_string();
    ensure_non_empty_id(EntityType::Sound, &target)?;
    if let Some(QuantizeType::ExactPulse { pulse_offset }) = input.quantize
        && (!pulse_offset.is_finite() || pulse_offset < 0.0 || pulse_offset.fract() != 0.0)
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidQuantize,
            event_id,
            action_index,
            "quantize.pulseOffset",
            format!(
                "Event '{event_id}' play_stinger quantize.pulseOffset must be a finite non-negative integer, got {pulse_offset}."
            ),
        ));
    }
    let reference_track_id = normalize_optional_trimmed(input.reference_track_id.clone());
    Ok(EventActionKind::PlayStinger {
        target,
        quantize: input.quantize,
        reference_track_id,
    })
}

fn build_event_action_condition(
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<Option<EventActionCondition>, OperationError> {
    let Some(ref raw_cond) = input.condition else {
        return Ok(None);
    };
    let param = raw_cond.param.trim().to_string();
    ensure_non_empty_id(EntityType::RtpcParam, &param)?;
    if !raw_cond.value.is_finite() {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "condition.value",
            format!(
                "Event '{event_id}' action condition.value must be finite, got {}.",
                raw_cond.value
            ),
        ));
    }
    if let Some(hysteresis) = raw_cond.hysteresis
        && (!hysteresis.is_finite() || hysteresis < 0.0)
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "condition.hysteresis",
            format!(
                "Event '{event_id}' action condition.hysteresis must be finite and >= 0.0, got {hysteresis}."
            ),
        ));
    }
    Ok(Some(EventActionCondition::new(
        param,
        raw_cond.operator,
        raw_cond.value,
        raw_cond.hysteresis,
    )))
}
