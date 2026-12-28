//! Event and ordered action tool dispatch handlers.

use serde::Deserialize;
use serde_json::{Value, json};

use studio_core::operations::{
    EventActionCondition, EventActionInput, MusicTransitionOptions, QuantizeType,
    SmartLoopOffsetMode, TransitionBlendMode,
};

use super::args::{IdArg, RenameEntityArgs, parse_args, rename_outcome_json};
use super::{DispatchOutcome, McpToolDispatcher};
use crate::error::McpToolError;

impl McpToolDispatcher {
    pub(super) fn dispatch_events(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "append_event_action" => self.handle_append_event_action(name, arguments),
            "update_event_action_at" => self.handle_update_event_action_at(name, arguments),
            "remove_event_action_at" => self.handle_remove_event_action_at(name, arguments),
            "move_event_action" => self.handle_move_event_action(name, arguments),
            "rename_event" => self.handle_rename_event(name, arguments),
            "remove_event" => self.handle_remove_event(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn handle_append_event_action(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: AppendEventActionArgs = parse_args(name, arguments)?;
        let event_id = args.event_id.trim().to_string();
        let index = self.core.append_event_action(args.into_input())?;
        Ok(json!({
            "event_id": event_id,
            "action_index": index,
            "history": self.core.history_state(),
        }))
    }

    fn handle_update_event_action_at(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpdateEventActionAtArgs = parse_args(name, arguments)?;
        let action_index = args.action_index;
        let input = args.into_input();
        let event_id = input.event_id.trim().to_string();
        self.core.update_event_action_at(action_index, input)?;
        Ok(json!({
            "event_id": event_id,
            "action_index": action_index,
            "history": self.core.history_state(),
        }))
    }

    fn handle_remove_event_action_at(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: RemoveEventActionAtArgs = parse_args(name, arguments)?;
        let removed = self
            .core
            .remove_event_action_at(&args.event_id, args.action_index)?;
        Ok(json!({
            "event_id": args.event_id.trim(),
            "action_index": args.action_index,
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }

    fn handle_move_event_action(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: MoveEventActionArgs = parse_args(name, arguments)?;
        let new_index =
            self.core
                .move_event_action(&args.event_id, args.action_index, args.move_earlier)?;
        Ok(json!({
            "event_id": args.event_id.trim(),
            "moved": new_index.is_some(),
            "new_index": new_index,
            "history": self.core.history_state(),
        }))
    }

    fn handle_rename_event(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: RenameEntityArgs = parse_args(name, arguments)?;
        let outcome = self.core.rename_event(&args.old_id, &args.new_id)?;
        Ok(rename_outcome_json(outcome, self.core.history_state()))
    }

    fn handle_remove_event(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: IdArg = parse_args(name, arguments)?;
        let removed = self.core.remove_event(&args.id)?;
        Ok(json!({
            "id": args.id,
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }
}

/// Strict `TransitionOptions` argument struct that rejects runtime-only `grid` via `deny_unknown_fields`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MusicTransitionOptionsArgs {
    #[serde(default)]
    quantize: Option<QuantizeType>,
    #[serde(default, alias = "quantizeInterval")]
    quantize_interval: Option<f64>,
    #[serde(default, alias = "crossfadeDuration")]
    crossfade_duration: Option<f64>,
    #[serde(default, alias = "tailDuration")]
    tail_duration: Option<f64>,
    #[serde(default)]
    interruptable: Option<bool>,
    #[serde(default, alias = "offsetMode")]
    offset_mode: Option<SmartLoopOffsetMode>,
    #[serde(default, alias = "blendMode")]
    blend_mode: Option<TransitionBlendMode>,
}

impl From<MusicTransitionOptionsArgs> for MusicTransitionOptions {
    fn from(value: MusicTransitionOptionsArgs) -> Self {
        Self {
            quantize: value.quantize,
            quantize_interval: value.quantize_interval,
            crossfade_duration: value.crossfade_duration,
            tail_duration: value.tail_duration,
            interruptable: value.interruptable,
            offset_mode: value.offset_mode,
            blend_mode: value.blend_mode,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppendEventActionArgs {
    event_id: String,
    action_type: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    allow_tail: bool,
    #[serde(default)]
    fade_out: Option<f64>,
    #[serde(default)]
    snapshot_name: Option<String>,
    #[serde(default)]
    modifier_id: Option<String>,
    #[serde(default)]
    priority: Option<f64>,
    #[serde(default)]
    target_tags: Vec<String>,
    #[serde(default)]
    stop_active_voices: Option<bool>,
    #[serde(default)]
    param: Option<String>,
    #[serde(default)]
    value: Option<f64>,
    #[serde(default, alias = "startRegion")]
    start_region: Option<String>,
    #[serde(default, alias = "targetRegion")]
    target_region: Option<String>,
    #[serde(default, alias = "transitionRegionName")]
    transition_region_name: Option<String>,
    #[serde(default, alias = "options")]
    transition_options: Option<MusicTransitionOptionsArgs>,
    #[serde(default)]
    quantize: Option<QuantizeType>,
    #[serde(default, alias = "referenceTrackId")]
    reference_track_id: Option<String>,
    #[serde(default)]
    delay: Option<f64>,
    #[serde(default)]
    probability: Option<f64>,
    #[serde(default)]
    condition: Option<EventActionCondition>,
    #[serde(default)]
    tags: Vec<String>,
}

impl AppendEventActionArgs {
    fn into_input(self) -> EventActionInput {
        EventActionInput {
            event_id: self.event_id,
            action_type: self.action_type,
            target: self.target,
            allow_tail: self.allow_tail,
            fade_out: self.fade_out,
            snapshot_name: self.snapshot_name,
            modifier_id: self.modifier_id,
            priority: self.priority,
            target_tags: self.target_tags,
            stop_active_voices: self.stop_active_voices,
            param: self.param,
            value: self.value,
            start_region: self.start_region,
            target_region: self.target_region,
            transition_region_name: self.transition_region_name,
            transition_options: self.transition_options.map(Into::into),
            quantize: self.quantize,
            reference_track_id: self.reference_track_id,
            delay: self.delay,
            probability: self.probability,
            condition: self.condition,
            tags: self.tags,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateEventActionAtArgs {
    action_index: usize,
    event_id: String,
    action_type: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    allow_tail: bool,
    #[serde(default)]
    fade_out: Option<f64>,
    #[serde(default)]
    snapshot_name: Option<String>,
    #[serde(default)]
    modifier_id: Option<String>,
    #[serde(default)]
    priority: Option<f64>,
    #[serde(default)]
    target_tags: Vec<String>,
    #[serde(default)]
    stop_active_voices: Option<bool>,
    #[serde(default)]
    param: Option<String>,
    #[serde(default)]
    value: Option<f64>,
    #[serde(default, alias = "startRegion")]
    start_region: Option<String>,
    #[serde(default, alias = "targetRegion")]
    target_region: Option<String>,
    #[serde(default, alias = "transitionRegionName")]
    transition_region_name: Option<String>,
    #[serde(default, alias = "options")]
    transition_options: Option<MusicTransitionOptionsArgs>,
    #[serde(default)]
    quantize: Option<QuantizeType>,
    #[serde(default, alias = "referenceTrackId")]
    reference_track_id: Option<String>,
    #[serde(default)]
    delay: Option<f64>,
    #[serde(default)]
    probability: Option<f64>,
    #[serde(default)]
    condition: Option<EventActionCondition>,
    #[serde(default)]
    tags: Vec<String>,
}

impl UpdateEventActionAtArgs {
    fn into_input(self) -> EventActionInput {
        EventActionInput {
            event_id: self.event_id,
            action_type: self.action_type,
            target: self.target,
            allow_tail: self.allow_tail,
            fade_out: self.fade_out,
            snapshot_name: self.snapshot_name,
            modifier_id: self.modifier_id,
            priority: self.priority,
            target_tags: self.target_tags,
            stop_active_voices: self.stop_active_voices,
            param: self.param,
            value: self.value,
            start_region: self.start_region,
            target_region: self.target_region,
            transition_region_name: self.transition_region_name,
            transition_options: self.transition_options.map(Into::into),
            quantize: self.quantize,
            reference_track_id: self.reference_track_id,
            delay: self.delay,
            probability: self.probability,
            condition: self.condition,
            tags: self.tags,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveEventActionAtArgs {
    event_id: String,
    action_index: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveEventActionArgs {
    event_id: String,
    action_index: usize,
    move_earlier: bool,
}
