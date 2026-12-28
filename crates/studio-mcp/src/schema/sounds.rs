//! Tool schemas for sounds (leaf, composite, SmartLoop) and WAV assets.

use serde_json::{Value, json};

use super::McpToolDefinition;
use super::common::{
    bool_default_false, condition_schema, nullable_number_schema, nullable_range_tuple_schema,
    nullable_string_schema, object_schema, quantize_type_schema, range_tuple_schema,
    rename_entity_schema, string_schema, tool,
};

pub(super) fn sound_tools() -> Vec<McpToolDefinition> {
    vec![
        upsert_leaf_sound_tool(),
        upsert_container_sound_tool(),
        upsert_layered_sound_tool(),
        upsert_switch_sound_tool(),
        upsert_scatterer_sound_tool(),
        upsert_smart_loop_sound_tool(),
        tool(
            "rename_sound",
            "Atomically renames an existing sound (updating explicit_stem_mapping for Leaf and SmartLoop) and updates every tail, Container.sources, Layered.layers[].src, Switch.switches/defaultSwitch, Scatterer.sources, Scatterer.sync.referenceTrackId, bank membership, musicFSM node soundId/stingerId, and event action reference (including start_loop, stop_loop, music_transition, play_stinger).",
            rename_entity_schema("sound", "SoundId"),
        ),
        tool(
            "rename_smart_loop_region",
            "Atomically renames a RegionId inside a SmartLoop sound and updates transition_regions, intra-SmartLoop magnet region/targetRegion/transitionRegionName, musicFSM node sequencerRegion & edge transitionRegionName, and start_loop/music_transition event action references.",
            object_schema(
                [
                    (
                        "sound_id",
                        string_schema("Existing SmartLoop SoundId owning the region."),
                    ),
                    (
                        "old_region_id",
                        string_schema("Existing RegionId inside smartLoop.regions."),
                    ),
                    (
                        "new_region_id",
                        string_schema("New non-empty RegionId for the region."),
                    ),
                ],
                &["sound_id", "old_region_id", "new_region_id"],
            ),
        ),
        tool(
            "remove_sound",
            "Removes an existing sound by SoundId from the active project.",
            object_schema(
                [("id", string_schema("Existing SoundId to remove."))],
                &["id"],
            ),
        ),
        tool(
            "upsert_wav_asset",
            "Registers or updates a WAV asset reference and inspects its PCM header if present on disk.",
            object_schema(
                [
                    (
                        "stem",
                        string_schema("Single-dot asset stem (without .wav extension)."),
                    ),
                    (
                        "source_path",
                        string_schema("In-workspace path to the source .wav file."),
                    ),
                ],
                &["stem", "source_path"],
            ),
        ),
        tool(
            "remove_wav_asset",
            "Removes an existing WAV asset reference by stem from the active project.",
            object_schema(
                [("stem", string_schema("Existing asset stem to remove."))],
                &["stem"],
            ),
        ),
    ]
}

fn upsert_leaf_sound_tool() -> McpToolDefinition {
    tool(
        "upsert_leaf_sound",
        "Creates or updates a leaf sound, optional source WAV asset, single-bank membership, and M3.4a ducking/tail/spatial/hasPanner properties.",
        object_schema(
            [
                ("id", string_schema("Canonical SoundId.")),
                ("bus_id", string_schema("Existing target BusId.")),
                (
                    "asset_stem",
                    nullable_string_schema(
                        "Single-dot WAV stem (defaults to sound id when omitted).",
                    ),
                ),
                (
                    "source_path",
                    nullable_string_schema("Optional in-workspace path to the source .wav file."),
                ),
                (
                    "bank_id",
                    nullable_string_schema("Optional BankId for single-bank assignment."),
                ),
                (
                    "manifest_priority_high",
                    bool_default_false(
                        "When true, sets manifest priority to 'high' instead of 'low'.",
                    ),
                ),
                (
                    "is_loop",
                    bool_default_false("Sets sound.isLoop when true."),
                ),
                (
                    "pitch_var",
                    nullable_number_schema("Optional playback pitch randomization range."),
                ),
                (
                    "volume_var",
                    nullable_number_schema("Optional playback volume randomization range."),
                ),
                (
                    "random_offset",
                    nullable_number_schema("Optional random start offset in seconds."),
                ),
                (
                    "voice_priority",
                    nullable_number_schema("Optional voice stealing priority."),
                ),
                (
                    "voice_virtualization",
                    json!({
                        "enum": ["kill", "virtualize", null],
                        "description": "Optional voice virtualization strategy ('kill' or 'virtualize')."
                    }),
                ),
                (
                    "chunk_is_looping",
                    bool_default_false("Sets CLI alias metadata chunk_is_looping when true."),
                ),
                ("ducking", nullable_sound_ducking_schema()),
                ("tail", nullable_string_schema("Optional tail SoundId.")),
                (
                    "spatial",
                    json!({
                        "oneOf": [
                            { "type": "boolean" },
                            {
                                "type": "object",
                                "properties": {
                                    "distance_model": { "enum": ["linear", "inverse", "exponential", null] },
                                    "panning_model": { "enum": ["HRTF", "equalpower", null] },
                                    "ref_distance": { "type": ["number", "null"] },
                                    "max_distance": { "type": ["number", "null"] },
                                    "rolloff_factor": { "type": ["number", "null"] }
                                },
                                "additionalProperties": false
                            },
                            { "type": "null" }
                        ],
                        "description": "Optional 3D spatialization boolean or structured ISpatialConfig."
                    }),
                ),
                (
                    "has_panner",
                    json!({
                        "type": ["boolean", "null"],
                        "description": "Optional stereo panner toggle."
                    }),
                ),
            ],
            &["id", "bus_id"],
        ),
    )
}

fn upsert_container_sound_tool() -> McpToolDefinition {
    tool(
        "upsert_container_sound",
        "Creates or updates a bank-exempt Container composite sound (isContainer: true) with playback mode, bare or weighted sources, and optional bus/ranges/variation/ducking/tail.",
        object_schema(
            [
                ("id", string_schema("Canonical SoundId.")),
                (
                    "bus_id",
                    nullable_string_schema(
                        "Optional BusId override (when omitted, inherits selected child bus).",
                    ),
                ),
                (
                    "mode",
                    json!({
                        "type": "string",
                        "enum": ["random", "random_no_repeat", "sequence"],
                        "description": "Container playback selection mode."
                    }),
                ),
                (
                    "sources",
                    container_sources_schema(
                        "Non-empty list of bare SoundId strings or weighted { id, weight } items.",
                    ),
                ),
                (
                    "volume_range",
                    nullable_range_tuple_schema("Optional [min, max] volume range tuple."),
                ),
                (
                    "pitch_range",
                    nullable_range_tuple_schema("Optional [min, max] pitch range tuple."),
                ),
                (
                    "pitch_var",
                    nullable_number_schema("Optional playback pitch randomization range."),
                ),
                (
                    "volume_var",
                    nullable_number_schema("Optional playback volume randomization range."),
                ),
                (
                    "random_offset",
                    nullable_number_schema("Optional random start offset in seconds."),
                ),
                ("ducking", nullable_sound_ducking_schema()),
                ("tail", nullable_string_schema("Optional tail SoundId.")),
            ],
            &["id", "mode", "sources"],
        ),
    )
}

fn upsert_layered_sound_tool() -> McpToolDefinition {
    tool(
        "upsert_layered_sound",
        "Creates or updates a Layered composite sound (isLayered: true) with required BusId, single-bank assignment, ordered layer entries, and optional ducking.",
        object_schema(
            [
                ("id", string_schema("Canonical SoundId.")),
                ("bus_id", string_schema("Existing target BusId.")),
                (
                    "bank_id",
                    nullable_string_schema("Optional BankId for single-bank assignment."),
                ),
                (
                    "layers",
                    json!({
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "src": { "type": "string", "description": "Referenced manifest-backed leaf SoundId." },
                                "delay": { "type": "number", "description": "Layer delay in milliseconds (>= 0)." },
                                "volume": { "type": "number", "description": "Layer linear volume (>= 0, default 1.0)." },
                                "rate": { "type": "number", "description": "Layer playback rate (> 0, default 1.0)." }
                            },
                            "required": ["src", "delay", "volume", "rate"],
                            "additionalProperties": false
                        },
                        "description": "Non-empty list of layered leaf sound entries."
                    }),
                ),
                ("ducking", nullable_sound_ducking_schema()),
            ],
            &["id", "bus_id", "layers"],
        ),
    )
}

fn upsert_switch_sound_tool() -> McpToolDefinition {
    tool(
        "upsert_switch_sound",
        "Creates or updates a bank-exempt Switch composite sound (isSwitch: true) with switchGroup, switches map, optional defaultSwitch, hysteresis, busId override, variation, ducking, and tail.",
        object_schema(
            [
                ("id", string_schema("Canonical SoundId.")),
                (
                    "bus_id",
                    nullable_string_schema(
                        "Optional BusId override (when omitted, inherits selected child bus).",
                    ),
                ),
                (
                    "switch_group",
                    string_schema("Non-empty GameParamId / switch group identifier."),
                ),
                (
                    "switches",
                    json!({
                        "type": "object",
                        "additionalProperties": { "type": "string" },
                        "default": {},
                        "description": "Map of state key strings to target SoundIds."
                    }),
                ),
                (
                    "default_switch",
                    nullable_string_schema("Optional fallback SoundId when no switch key matches."),
                ),
                (
                    "hysteresis",
                    nullable_number_schema(
                        "Optional non-negative numeric hysteresis threshold (>= 0).",
                    ),
                ),
                (
                    "pitch_var",
                    nullable_number_schema("Optional playback pitch randomization range."),
                ),
                (
                    "volume_var",
                    nullable_number_schema("Optional playback volume randomization range."),
                ),
                (
                    "random_offset",
                    nullable_number_schema("Optional random start offset in seconds."),
                ),
                ("ducking", nullable_sound_ducking_schema()),
                ("tail", nullable_string_schema("Optional tail SoundId.")),
            ],
            &["id", "switch_group"],
        ),
    )
}

fn upsert_scatterer_sound_tool() -> McpToolDefinition {
    tool(
        "upsert_scatterer_sound",
        "Creates or updates a bank-exempt Scatterer composite sound (isScatterer: true, forbids bus_id) with sources, spawn_rate [minMs, maxMs], optional scatter_distance, max_polyphony, sync (quantize + SmartLoop referenceTrackId), variation, ducking, and tail.",
        object_schema(
            [
                ("id", string_schema("Canonical SoundId.")),
                (
                    "sources",
                    container_sources_schema(
                        "Non-empty list of bare SoundId strings or weighted { id, weight } items.",
                    ),
                ),
                (
                    "spawn_rate",
                    range_tuple_schema(
                        "Required [minMs, maxMs] spawn interval tuple (min >= 0, max > 0, min <= max).",
                    ),
                ),
                (
                    "scatter_distance",
                    nullable_range_tuple_schema(
                        "Optional [min, max] 3D scatter distance tuple (min >= 0, min <= max).",
                    ),
                ),
                (
                    "max_polyphony",
                    json!({
                        "type": ["integer", "null"],
                        "minimum": 1,
                        "description": "Optional maximum concurrent spawned voices (>= 1)."
                    }),
                ),
                ("sync", nullable_scatterer_sync_schema()),
                (
                    "pitch_var",
                    nullable_number_schema("Optional playback pitch randomization range."),
                ),
                (
                    "volume_var",
                    nullable_number_schema("Optional playback volume randomization range."),
                ),
                (
                    "random_offset",
                    nullable_number_schema("Optional random start offset in seconds."),
                ),
                ("ducking", nullable_sound_ducking_schema()),
                ("tail", nullable_string_schema("Optional tail SoundId.")),
            ],
            &["id", "sources", "spawn_rate"],
        ),
    )
}

fn upsert_smart_loop_sound_tool() -> McpToolDefinition {
    tool(
        "upsert_smart_loop_sound",
        "Creates or updates a SmartLoop sound (direct 1:1 WAV asset ownership, required bus_id, single-bank membership, 4-element exported region tuples [startSample, endSample, preEntryMs, tailMs], optional bpm/beatsPerBar/crossfade, and reactive magnets).",
        object_schema(
            [
                ("id", string_schema("Canonical SoundId.")),
                ("bus_id", string_schema("Existing target BusId.")),
                (
                    "asset_stem",
                    nullable_string_schema(
                        "Single-dot WAV stem (defaults to sound id when omitted).",
                    ),
                ),
                (
                    "source_path",
                    nullable_string_schema("Optional in-workspace path to the source .wav file."),
                ),
                (
                    "bank_id",
                    nullable_string_schema("Optional BankId for single-bank assignment."),
                ),
                (
                    "manifest_priority_high",
                    bool_default_false(
                        "When true, sets manifest priority to 'high' instead of 'low'.",
                    ),
                ),
                (
                    "chunk_is_looping",
                    bool_default_false("Sets CLI alias metadata chunk_is_looping when true."),
                ),
                (
                    "regions",
                    json!({
                        "type": "object",
                        "additionalProperties": smart_loop_region_schema(),
                        "description": "Map of RegionId to [startSample, endSample, preEntryMs?, tailMs?] (2-4 elements accepted, always exported as 4-element tuple) or { start_sample, end_sample, pre_entry?, tail?, is_transition? }. Mark bridge/transition segments with is_transition: true and keep looping state regions false (Studio-only metadata, never leaked to Console exports)."
                    }),
                ),
                (
                    "bpm",
                    nullable_number_schema(
                        "Optional tempo in beats per minute (> 0; omitting triggers Console 120 vs 60 BPM quirk warning).",
                    ),
                ),
                (
                    "beats_per_bar",
                    nullable_number_schema("Optional beats per bar (> 0)."),
                ),
                (
                    "crossfade",
                    nullable_number_schema("Optional default crossfade duration in ms (>= 0)."),
                ),
                (
                    "magnets",
                    json!({
                        "type": "array",
                        "items": smart_loop_magnet_schema(),
                        "default": [],
                        "description": "Optional reactive SmartLoop transition magnets."
                    }),
                ),
            ],
            &["id", "bus_id", "regions"],
        ),
    )
}

fn nullable_sound_ducking_schema() -> Value {
    json!({
        "oneOf": [
            {
                "type": "object",
                "properties": {
                    "target": {
                        "oneOf": [
                            { "type": "string" },
                            { "type": "array", "items": { "type": "string" } },
                            { "type": "null" }
                        ]
                    },
                    "intensity": { "type": ["number", "null"] }
                },
                "additionalProperties": false
            },
            { "type": "null" }
        ],
        "description": "Optional sidechain ducking trigger targeting one or more buses."
    })
}

fn container_sources_schema(description: &str) -> Value {
    json!({
        "type": "array",
        "items": {
            "oneOf": [
                { "type": "string" },
                {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "weight": { "type": "number" }
                    },
                    "required": ["id", "weight"],
                    "additionalProperties": false
                }
            ]
        },
        "description": description
    })
}

fn nullable_scatterer_sync_schema() -> Value {
    json!({
        "oneOf": [
            {
                "type": "object",
                "properties": {
                    "quantize": quantize_type_schema(),
                    "referenceTrackId": {
                        "type": "string",
                        "description": "Existing SmartLoop SoundId used as timing grid reference."
                    }
                },
                "required": ["quantize", "referenceTrackId"],
                "additionalProperties": false
            },
            { "type": "null" }
        ],
        "description": "Optional SmartLoop synchronization config (IScattererSyncConfig)."
    })
}

fn smart_loop_region_schema() -> Value {
    json!({
        "oneOf": [
            {
                "type": "array",
                "items": { "type": "number" },
                "minItems": 2,
                "maxItems": 4
            },
            {
                "type": "object",
                "properties": {
                    "start_sample": { "type": "number" },
                    "end_sample": { "type": "number" },
                    "pre_entry": { "type": "number" },
                    "tail": { "type": "number" },
                    "is_transition": {
                        "type": "boolean",
                        "default": false,
                        "description": "Studio-only role flag marking this region as a bridge/transition segment (true) vs looping state segment (false). Never exported to SceneGrid Console."
                    }
                },
                "required": ["start_sample", "end_sample"],
                "additionalProperties": false
            }
        ],
        "description": "SmartLoop region [startSample, endSample, preEntryMs?, tailMs?] or object with optional Studio-only is_transition role flag; always exported as 4-element tuple."
    })
}

fn smart_loop_magnet_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "region": { "type": "string", "description": "Source RegionId." },
            "targetRegion": { "type": "string", "description": "Destination RegionId." },
            "condition": condition_schema(),
            "quantize": quantize_type_schema(),
            "transitionRegionName": { "type": ["string", "null"], "description": "Optional transition RegionId." },
            "crossfadeDuration": { "type": ["number", "null"], "description": "Optional crossfade duration in ms (>= 0)." },
            "tailDuration": { "type": ["number", "null"], "description": "Optional tail duration in ms (>= 0)." },
            "offsetMode": {
                "enum": ["None", "Relative", "Inverted", null],
                "description": "Optional phase-offset matching mode."
            }
        },
        "required": ["region", "targetRegion", "condition", "quantize"],
        "additionalProperties": false
    })
}
