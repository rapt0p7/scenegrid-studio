//! Tool schemas for events and ordered SceneGrid event actions.

use serde_json::{Map, Value, json};

use super::McpToolDefinition;
use super::common::{
    bool_default_false, condition_schema, non_negative_int_schema, nullable_number_schema,
    nullable_string_schema, object_schema, quantize_type_schema, rename_entity_schema,
    string_schema, tool,
};

pub(super) fn event_tools() -> Vec<McpToolDefinition> {
    vec![
        tool(
            "append_event_action",
            "Appends an ordered SceneGrid event action (all 16 Console variants including set_rtpc, start_loop, stop_loop, music_transition, play_stinger, and action-level condition) to an existing or newly created event and returns its zero-based index.",
            event_action_schema(false),
        ),
        tool(
            "update_event_action_at",
            "Replaces the event action at action_index inside an existing event without reordering other actions.",
            event_action_schema(true),
        ),
        tool(
            "remove_event_action_at",
            "Removes the event action at action_index from an existing event while preserving remaining action order.",
            object_schema(
                [
                    ("event_id", string_schema("Existing EventId.")),
                    (
                        "action_index",
                        non_negative_int_schema("Zero-based action index to remove."),
                    ),
                ],
                &["event_id", "action_index"],
            ),
        ),
        tool(
            "move_event_action",
            "Moves the action at action_index one slot earlier or later inside an existing event.",
            object_schema(
                [
                    ("event_id", string_schema("Existing EventId.")),
                    (
                        "action_index",
                        non_negative_int_schema("Zero-based action index to move."),
                    ),
                    (
                        "move_earlier",
                        json!({
                            "type": "boolean",
                            "description": "True moves the action toward index 0; false moves it toward the end."
                        }),
                    ),
                ],
                &["event_id", "action_index", "move_earlier"],
            ),
        ),
        tool(
            "rename_event",
            "Atomically renames an existing event and updates all trigger_event action references across events.",
            rename_entity_schema("event", "EventId"),
        ),
        tool(
            "remove_event",
            "Removes an existing event by EventId from the active project.",
            object_schema(
                [("id", string_schema("Existing EventId to remove."))],
                &["id"],
            ),
        ),
    ]
}

fn event_action_schema(include_action_index: bool) -> Value {
    let mut props = Map::new();
    insert_base_action_props(&mut props, include_action_index);
    insert_mixer_and_cancel_props(&mut props);
    insert_rtpc_and_music_props(&mut props);
    insert_scheduling_props(&mut props);

    let required: Vec<Value> = if include_action_index {
        vec![
            json!("event_id"),
            json!("action_index"),
            json!("action_type"),
        ]
    } else {
        vec![json!("event_id"), json!("action_type")]
    };

    json!({
        "type": "object",
        "properties": props,
        "required": required,
        "additionalProperties": false
    })
}

fn insert_base_action_props(props: &mut Map<String, Value>, include_action_index: bool) {
    props.insert("event_id".to_string(), string_schema("Canonical EventId."));
    if include_action_index {
        props.insert(
            "action_index".to_string(),
            non_negative_int_schema("Zero-based index of the existing event action to replace."),
        );
    }
    props.insert(
        "action_type".to_string(),
        json!({
            "type": "string",
            "enum": [
                "play",
                "stop",
                "pause",
                "resume",
                "set_mixer_state",
                "add_mixer_modifier",
                "remove_mixer_modifier",
                "trigger_event",
                "load_bank",
                "unload_bank",
                "cancel_pending",
                "set_rtpc",
                "start_loop",
                "stop_loop",
                "music_transition",
                "play_stinger"
            ],
            "description": "All 16 SceneGrid Console event action types."
        }),
    );
    props.insert(
        "target".to_string(),
        json!({
            "type": "string",
            "default": "",
            "description": "Target SoundId, EventId, or BankId depending on action_type."
        }),
    );
    props.insert(
        "allow_tail".to_string(),
        bool_default_false("For 'stop' actions: allow sound tail to ring out."),
    );
    props.insert(
        "fade_out".to_string(),
        nullable_number_schema("For 'stop' actions: optional fade-out duration in seconds (>= 0)."),
    );
}

fn insert_mixer_and_cancel_props(props: &mut Map<String, Value>) {
    props.insert(
        "snapshot_name".to_string(),
        nullable_string_schema("Target SnapshotId for 'set_mixer_state' or 'add_mixer_modifier'."),
    );
    props.insert(
        "modifier_id".to_string(),
        nullable_string_schema(
            "Dynamic modifier layer ID for 'add_mixer_modifier' or 'remove_mixer_modifier'.",
        ),
    );
    props.insert(
        "priority".to_string(),
        nullable_number_schema("Optional modifier stack priority for 'add_mixer_modifier'."),
    );
    props.insert(
        "target_tags".to_string(),
        json!({
            "type": "array",
            "items": { "type": "string" },
            "default": [],
            "description": "Target action tags for 'cancel_pending'."
        }),
    );
    props.insert(
        "stop_active_voices".to_string(),
        json!({
            "type": ["boolean", "null"],
            "description": "Optional active-voice stop flag for 'cancel_pending'."
        }),
    );
}

fn insert_rtpc_and_music_props(props: &mut Map<String, Value>) {
    props.insert(
        "param".to_string(),
        nullable_string_schema("Target GameParamId for 'set_rtpc' actions."),
    );
    props.insert(
        "value".to_string(),
        nullable_number_schema("Finite numeric target value for 'set_rtpc' actions."),
    );
    props.insert(
        "start_region".to_string(),
        nullable_string_schema(
            "Starting RegionId on the target SmartLoop for 'start_loop' actions.",
        ),
    );
    props.insert(
        "target_region".to_string(),
        nullable_string_schema(
            "Destination RegionId on the target SmartLoop for 'music_transition' actions.",
        ),
    );
    props.insert(
        "transition_region_name".to_string(),
        nullable_string_schema("Optional bridge/transition RegionId on the target SmartLoop for 'music_transition' actions."),
    );
    props.insert(
        "transition_options".to_string(),
        nullable_music_transition_options_schema(),
    );
    props.insert(
        "quantize".to_string(),
        json!({
            "oneOf": [quantize_type_schema(), { "type": "null" }],
            "description": "Optional QuantizeType for 'play_stinger' (omitted defaults to 'NextBeat'; 'Immediate' avoids Console 0.4.0 (5792402d) double-currentTime quirk)."
        }),
    );
    props.insert(
        "reference_track_id".to_string(),
        nullable_string_schema("Optional reference SmartLoop SoundId for 'play_stinger' actions."),
    );
}

fn insert_scheduling_props(props: &mut Map<String, Value>) {
    props.insert(
        "condition".to_string(),
        json!({
            "oneOf": [condition_schema(), { "type": "null" }],
            "description": "Optional action-level RTPC condition predicate."
        }),
    );
    props.insert(
        "delay".to_string(),
        nullable_number_schema("Optional action delay in milliseconds (>= 0)."),
    );
    props.insert(
        "probability".to_string(),
        nullable_number_schema("Optional trigger probability in 0.0..=1.0."),
    );
    props.insert(
        "tags".to_string(),
        json!({
            "type": "array",
            "items": { "type": "string" },
            "default": [],
            "description": "Optional action tags matched by 'cancel_pending'."
        }),
    );
}

fn nullable_music_transition_options_schema() -> Value {
    json!({
        "oneOf": [
            {
                "type": "object",
                "properties": {
                    "quantize": quantize_type_schema(),
                    "quantizeInterval": { "type": ["number", "null"], "description": "Optional beat/bar multiplier (> 0)." },
                    "crossfadeDuration": { "type": ["number", "null"], "description": "Optional crossfade duration in ms (>= 0)." },
                    "tailDuration": { "type": ["number", "null"], "description": "Optional tail duration in ms (>= 0)." },
                    "interruptable": { "type": ["boolean", "null"], "description": "Explicitly recommended when options is present (Console defaults missing interruptable to false)." },
                    "offsetMode": { "enum": ["None", "Relative", "Inverted", null] },
                    "blendMode": { "enum": ["overlap", "crossfade", null], "description": "Dead field in Console 0.4.0 (5792402d) (triggers warning)." }
                },
                "additionalProperties": false,
                "description": "TransitionOptions for music_transition (runtime-only 'grid' is intentionally excluded and rejected)."
            },
            { "type": "null" }
        ]
    })
}
