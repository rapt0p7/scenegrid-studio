//! Tool schemas for global RTPC parameters and inline bindings.

use serde_json::{Value, json};

use super::McpToolDefinition;
use super::common::{
    nullable_number_schema, object_schema, rename_entity_schema, string_schema, tool,
};

pub(super) fn rtpc_tools() -> Vec<McpToolDefinition> {
    let mut tools = vec![
        tool(
            "upsert_rtpc_param",
            "Creates or updates a global RTPC parameter declaration in rtpc_manifest (optional default_value, attack ms, and release ms; no min/max).",
            object_schema(
                [
                    ("id", string_schema("Canonical GameParamId.")),
                    (
                        "default_value",
                        nullable_number_schema("Optional initial parameter value."),
                    ),
                    (
                        "attack",
                        nullable_number_schema("Optional rising slew time in milliseconds (>= 0)."),
                    ),
                    (
                        "release",
                        nullable_number_schema(
                            "Optional falling slew time in milliseconds (>= 0).",
                        ),
                    ),
                ],
                &["id"],
            ),
        ),
        tool(
            "rename_rtpc",
            "Atomically renames an existing global RTPC parameter and refactors all 9 M1-M8.2a sites (rtpc_manifest, bus/snapshot/sound inline rtpc.<target>.gameParam, Switch.switchGroup, set_rtpc.param, action.condition.param, SmartLoop.magnets[].condition.param, and musicFSM edge/globalEdge conditions[].param).",
            rename_entity_schema("RTPC parameter", "GameParamId"),
        ),
        tool(
            "remove_rtpc_param",
            "Removes an existing global RTPC parameter declaration by GameParamId from rtpc_manifest.",
            object_schema(
                [("id", string_schema("Existing GameParamId to remove."))],
                &["id"],
            ),
        ),
    ];
    tools.extend(rtpc_binding_tools());
    tools
}

fn rtpc_binding_tools() -> Vec<McpToolDefinition> {
    vec![
        tool(
            "upsert_bus_rtpc_binding",
            "Creates or replaces an inline RTPC binding for one target property on an existing base bus.",
            object_schema(
                [
                    ("bus_id", string_schema("Existing BusId.")),
                    ("target", rtpc_target_property_schema()),
                    ("binding", rtpc_binding_schema()),
                ],
                &["bus_id", "target", "binding"],
            ),
        ),
        tool(
            "remove_bus_rtpc_binding",
            "Removes an inline RTPC binding for one target property from an existing base bus.",
            object_schema(
                [
                    ("bus_id", string_schema("Existing BusId.")),
                    ("target", rtpc_target_property_schema()),
                ],
                &["bus_id", "target"],
            ),
        ),
        tool(
            "upsert_snapshot_bus_rtpc_binding",
            "Creates or replaces an inline RTPC binding for one target property on an existing snapshot bus override.",
            object_schema(
                [
                    ("snapshot_id", string_schema("Existing SnapshotId.")),
                    (
                        "bus_id",
                        string_schema("Existing BusId override inside the snapshot."),
                    ),
                    ("target", rtpc_target_property_schema()),
                    ("binding", rtpc_binding_schema()),
                ],
                &["snapshot_id", "bus_id", "target", "binding"],
            ),
        ),
        tool(
            "remove_snapshot_bus_rtpc_binding",
            "Removes an inline RTPC binding for one target property from an existing snapshot bus override.",
            object_schema(
                [
                    ("snapshot_id", string_schema("Existing SnapshotId.")),
                    (
                        "bus_id",
                        string_schema("Existing BusId override inside the snapshot."),
                    ),
                    ("target", rtpc_target_property_schema()),
                ],
                &["snapshot_id", "bus_id", "target"],
            ),
        ),
        tool(
            "upsert_sound_rtpc_binding",
            "Creates or replaces an inline RTPC binding for one target property on an existing eligible sound (Leaf, Container, Switch; warned on Scatterer; rejected on Layered and SmartLoop).",
            object_schema(
                [
                    ("sound_id", string_schema("Existing SoundId.")),
                    ("target", rtpc_target_property_schema()),
                    ("binding", rtpc_binding_schema()),
                ],
                &["sound_id", "target", "binding"],
            ),
        ),
        tool(
            "remove_sound_rtpc_binding",
            "Removes an inline RTPC binding for one target property from an existing sound.",
            object_schema(
                [
                    ("sound_id", string_schema("Existing SoundId.")),
                    ("target", rtpc_target_property_schema()),
                ],
                &["sound_id", "target"],
            ),
        ),
    ]
}

fn rtpc_target_property_schema() -> Value {
    json!({
        "type": "string",
        "enum": ["gain", "filterFrequency", "pan", "pitch", "sendLevel"],
        "description": "Inline RTPC target property key."
    })
}

fn rtpc_binding_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "gameParam": {
                "type": "string",
                "description": "Referenced GameParamId from rtpcManifest."
            },
            "curve": {
                "oneOf": [
                    {
                        "type": "array",
                        "minItems": 2,
                        "items": {
                            "type": "object",
                            "properties": {
                                "x": { "type": "number" },
                                "y": { "type": "number" }
                            },
                            "required": ["x", "y"],
                            "additionalProperties": false
                        },
                        "description": "Piecewise-linear curve of strictly increasing x Point2D points."
                    },
                    {
                        "type": "object",
                        "properties": {
                            "type": {
                                "type": "string",
                                "enum": ["linear", "logarithmic", "exponential", "s-curve"]
                            },
                            "minX": { "type": "number" },
                            "maxX": { "type": "number" },
                            "minY": { "type": "number" },
                            "maxY": { "type": "number" }
                        },
                        "required": ["type", "minX", "maxX", "minY", "maxY"],
                        "additionalProperties": false,
                        "description": "Parametric preset curve (requires minX < maxX; minY > maxY allowed)."
                    }
                ]
            },
            "sendTargetBus": {
                "type": ["string", "null"],
                "description": "Target BusId (required when target is 'sendLevel'; forbidden for all other targets)."
            },
            "smoothing": {
                "type": ["number", "null"],
                "description": "Optional non-negative smoothing time in milliseconds (>= 0)."
            }
        },
        "required": ["gameParam", "curve"],
        "additionalProperties": false,
        "description": "Inline IRTPCConfig binding."
    })
}
