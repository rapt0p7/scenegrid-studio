//! Tool schemas for top-level sequencer timing and Interactive Music FSM (`musicFSM`).

use serde_json::{Value, json};

use super::McpToolDefinition;
use super::common::{
    condition_schema, empty_object_schema, object_schema, quantize_type_schema,
    rename_entity_schema, tool,
};

pub(super) fn sequencer_tools() -> Vec<McpToolDefinition> {
    vec![
        tool(
            "set_sequencer_config",
            "Sets top-level sequencer timing configuration (sequencer.ppqn enum: 96, 192, 480, or 960). Emitted in Combined JSON only.",
            object_schema(
                [(
                    "ppqn",
                    json!({
                        "type": "integer",
                        "enum": [96, 192, 480, 960],
                        "description": "Pulses per quarter note (strictly 96, 192, 480, or 960)."
                    }),
                )],
                &["ppqn"],
            ),
        ),
        tool(
            "clear_sequencer_config",
            "Clears top-level sequencer configuration so 'sequencer' is omitted from Combined JSON exports.",
            empty_object_schema(),
        ),
    ]
}

pub(super) fn music_fsm_tools() -> Vec<McpToolDefinition> {
    vec![
        tool(
            "set_music_fsm",
            "Sets the active project's Interactive Music FSM (musicFSM: initialState, states, globalEdges). Emits musicFSM in Combined JSON, music-fsm.json in Split JSON, and MusicFSM.ts in TS Barrel. Every condition.param MUST exist in rtpcManifest even when empty.",
            music_fsm_schema(),
        ),
        tool(
            "clear_music_fsm",
            "Clears top-level musicFSM configuration so 'musicFSM', music-fsm.json, and MusicFSM.ts are omitted on export.",
            empty_object_schema(),
        ),
        tool(
            "rename_music_state",
            "Atomically renames a state inside musicFSM and updates initialState, node.id, globalEdges[].targetState, and states[].edges[].targetState in 1 Undo/Redo step.",
            rename_entity_schema("musicFSM state", "MusicStateId"),
        ),
    ]
}

fn music_fsm_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "initialState": { "type": "string", "description": "Initial MusicStateId present in states." },
            "globalEdges": {
                "type": "array",
                "items": music_fsm_edge_schema(),
                "default": [],
                "description": "Wildcard edges evaluated before current-state edges."
            },
            "states": {
                "type": "object",
                "additionalProperties": music_fsm_node_schema(),
                "description": "Non-empty map of MusicStateId to IMusicStateNode."
            }
        },
        "required": ["initialState", "states"],
        "additionalProperties": false
    })
}

fn music_fsm_node_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "Optional MusicStateId matching map key (auto-filled from key when omitted/empty)." },
            "soundId": { "type": "string", "description": "Existing SmartLoop SoundId." },
            "sequencerRegion": { "type": "string", "description": "Existing looping RegionId on soundId (should have is_transition=false)." },
            "activeSnapshot": { "type": ["string", "null"], "description": "Optional existing SnapshotId activated on layer 'music_fsm'." },
            "edges": {
                "type": "array",
                "items": music_fsm_edge_schema(),
                "default": [],
                "description": "Ordered outgoing transition edges from this state."
            }
        },
        "required": ["soundId", "sequencerRegion"],
        "additionalProperties": false
    })
}

fn music_fsm_edge_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "targetState": { "type": "string", "description": "Destination MusicStateId in states." },
            "conditions": {
                "type": "array",
                "items": condition_schema(),
                "default": [],
                "description": "Logical AND of RTPC predicates (every param must be declared in rtpcManifest; empty array triggers Console vacuous-true warning)."
            },
            "syncRule": quantize_type_schema(),
            "interruptable": { "type": "boolean", "description": "Required boolean (exact spelling 'interruptable')." },
            "crossfadeDuration": { "type": ["number", "null"], "description": "Optional crossfade duration in ms (>= 0)." },
            "transitionRegionName": { "type": ["string", "null"], "description": "Optional bridge/transition RegionId on the target state's SmartLoop." },
            "stingerId": { "type": ["string", "null"], "description": "Optional SoundId played as a transition stinger." }
        },
        "required": ["targetState", "conditions", "syncRule", "interruptable"],
        "additionalProperties": false
    })
}
