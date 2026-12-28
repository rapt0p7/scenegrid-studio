//! Tool schemas for mixer buses, banks, and snapshots.

use serde_json::{Value, json};

use super::McpToolDefinition;
use super::common::{
    nullable_number_schema, nullable_string_schema, number_schema, object_schema,
    rename_entity_schema, string_schema, tool,
};

pub(super) fn bus_tools() -> Vec<McpToolDefinition> {
    vec![
        upsert_bus_tool(),
        tool(
            "rename_bus",
            "Atomically renames an existing bus and updates every bus send, sound, ducking, snapshot, and inline rtpc.sendLevel.sendTargetBus reference.",
            rename_entity_schema("bus", "BusId"),
        ),
        tool(
            "remove_bus",
            "Removes an existing bus by BusId from the active project.",
            object_schema(
                [("id", string_schema("Existing BusId to remove."))],
                &["id"],
            ),
        ),
        tool(
            "remove_bus_send",
            "Removes a single send edge from an existing bus without removing the bus itself.",
            object_schema(
                [
                    ("bus_id", string_schema("Source BusId.")),
                    (
                        "target_bus",
                        string_schema("Target BusId to remove from sends."),
                    ),
                ],
                &["bus_id", "target_bus"],
            ),
        ),
    ]
}

fn upsert_bus_tool() -> McpToolDefinition {
    tool(
        "upsert_bus",
        "Creates or updates a mixer bus with explicit numeric gain, optional send edge, optional biquad/reverb filter, and optional sidechain receiver while preserving existing inline RTPC bindings.",
        object_schema(
            [
                ("id", string_schema("Canonical BusId.")),
                ("gain", number_schema("Linear bus gain (>= 0).")),
                (
                    "send_target",
                    nullable_string_schema("Optional destination BusId to add or update in sends."),
                ),
                (
                    "send_gain",
                    nullable_number_schema(
                        "Send level for send_target (defaults to 1.0 when send_target is provided).",
                    ),
                ),
                ("filter", nullable_bus_filter_schema()),
                (
                    "sidechain",
                    json!({
                        "oneOf": [
                            {
                                "type": "object",
                                "properties": {
                                    "enabled": { "type": "boolean" }
                                },
                                "required": ["enabled"],
                                "additionalProperties": false
                            },
                            { "type": "null" }
                        ],
                        "description": "Optional bus sidechain receiver toggle."
                    }),
                ),
            ],
            &["id", "gain"],
        ),
    )
}

pub(super) fn bank_tools() -> Vec<McpToolDefinition> {
    vec![
        tool(
            "upsert_bank",
            "Creates or updates a named sound bank with an ordered list of SoundIds.",
            object_schema(
                [
                    ("id", string_schema("Canonical BankId.")),
                    (
                        "sounds",
                        json!({
                            "type": "array",
                            "items": { "type": "string" },
                            "default": [],
                            "description": "Ordered list of SoundIds assigned to this bank."
                        }),
                    ),
                ],
                &["id"],
            ),
        ),
        tool(
            "rename_bank",
            "Atomically renames an existing bank and updates optional bank id plus load_bank/unload_bank event actions.",
            rename_entity_schema("bank", "BankId"),
        ),
        tool(
            "remove_bank",
            "Removes an existing bank by BankId from the active project.",
            object_schema(
                [("id", string_schema("Existing BankId to remove."))],
                &["id"],
            ),
        ),
        tool(
            "assign_sound_to_bank",
            "Assigns an existing SoundId to an existing BankId if not already present.",
            object_schema(
                [
                    ("bank_id", string_schema("Existing BankId.")),
                    ("sound_id", string_schema("Existing SoundId.")),
                ],
                &["bank_id", "sound_id"],
            ),
        ),
    ]
}

pub(super) fn snapshot_tools() -> Vec<McpToolDefinition> {
    vec![
        tool(
            "upsert_snapshot_bus_override",
            "Creates or replaces a full bus override (gain, tri-state filter, and sends) inside a mixer snapshot while preserving existing inline RTPC bindings.",
            object_schema(
                [
                    ("snapshot_id", string_schema("Canonical SnapshotId.")),
                    ("bus_id", string_schema("Target BusId.")),
                    ("gain", number_schema("Override linear bus gain.")),
                    ("filter", bus_filter_override_schema()),
                    (
                        "sends",
                        json!({
                            "type": "object",
                            "additionalProperties": { "type": ["number", "null"] },
                            "description": "Map of target BusId to override send gain (number) or null to explicitly remove the send."
                        }),
                    ),
                ],
                &["snapshot_id", "bus_id", "gain"],
            ),
        ),
        tool(
            "upsert_snapshot_bus_gain",
            "Creates or updates only a bus gain inside a snapshot while preserving existing filter, sends, and inline RTPC bindings.",
            object_schema(
                [
                    ("snapshot_id", string_schema("Canonical SnapshotId.")),
                    ("bus_id", string_schema("Target BusId.")),
                    ("gain", number_schema("Override linear bus gain.")),
                ],
                &["snapshot_id", "bus_id", "gain"],
            ),
        ),
        tool(
            "remove_snapshot_bus_send",
            "Removes a single send override entry from an existing snapshot bus override.",
            object_schema(
                [
                    ("snapshot_id", string_schema("Existing SnapshotId.")),
                    (
                        "bus_id",
                        string_schema("Existing BusId inside the snapshot."),
                    ),
                    (
                        "target_bus",
                        string_schema("Target BusId send override key to remove."),
                    ),
                ],
                &["snapshot_id", "bus_id", "target_bus"],
            ),
        ),
        tool(
            "remove_snapshot_bus_gain",
            "Removes an entire bus override entry from an existing snapshot without deleting the snapshot.",
            object_schema(
                [
                    ("snapshot_id", string_schema("Existing SnapshotId.")),
                    ("bus_id", string_schema("BusId override entry to remove.")),
                ],
                &["snapshot_id", "bus_id"],
            ),
        ),
        tool(
            "rename_snapshot",
            "Atomically renames an existing snapshot and updates set_mixer_state, add_mixer_modifier, and musicFSM node activeSnapshot references.",
            rename_entity_schema("snapshot", "SnapshotId"),
        ),
        tool(
            "remove_snapshot",
            "Removes an existing snapshot by SnapshotId from the active project.",
            object_schema(
                [("id", string_schema("Existing SnapshotId to remove."))],
                &["id"],
            ),
        ),
    ]
}

fn biquad_filter_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "type": {
                "type": "string",
                "enum": [
                    "lowpass",
                    "highpass",
                    "bandpass",
                    "lowshelf",
                    "highshelf",
                    "peaking",
                    "notch",
                    "allpass"
                ]
            },
            "frequency": { "type": "number" },
            "Q": { "type": ["number", "null"] }
        },
        "required": ["type", "frequency"],
        "additionalProperties": false
    })
}

fn reverb_filter_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "type": { "const": "reverb" },
            "reverbTime": { "type": ["number", "null"] },
            "reverbDecay": { "type": ["number", "null"] }
        },
        "required": ["type"],
        "additionalProperties": false
    })
}

fn nullable_bus_filter_schema() -> Value {
    json!({
        "oneOf": [
            biquad_filter_schema(),
            reverb_filter_schema(),
            { "type": "null" }
        ],
        "description": "Optional bus biquad or reverb filter."
    })
}

fn bus_filter_override_schema() -> Value {
    json!({
        "oneOf": [
            biquad_filter_schema(),
            reverb_filter_schema(),
            { "type": "null" }
        ],
        "description": "Omit to inherit base bus filter, pass null to explicitly clear/bypass, or supply a filter object to override."
    })
}
