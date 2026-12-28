//! Deterministic MCP tool catalog and Draft-07 / MCP-compatible JSON Schemas.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Metadata and JSON Schema describing a single callable MCP tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpToolDefinition {
    pub name: String,
    pub description: String,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

/// Returns the deterministic catalog of all M1–M8.2a MCP tools exposed by `studio-mcp`.
pub fn list_tools() -> Vec<McpToolDefinition> {
    vec![
        // Lifecycle & Status (8)
        tool(
            "get_application_status",
            "Returns application identity, Studio/Console boundary info, refresh counter, and MCP transport status.",
            object_schema(
                [(
                    "refresh",
                    json!({
                        "type": "boolean",
                        "default": false,
                        "description": "When true, increments the status refresh counter before returning."
                    }),
                )],
                &[],
            ),
        ),
        tool(
            "create_project",
            "Creates a new active empty Studio project in memory and scopes relative asset paths to the workspace root.",
            object_schema(
                [(
                    "project_name",
                    string_schema("Human-readable project name stored in .studio.json metadata."),
                )],
                &["project_name"],
            ),
        ),
        tool(
            "open_project_file",
            "Opens an existing .studio.json project file inside the workspace boundary and sets it active.",
            object_schema(
                [(
                    "path",
                    string_schema(
                        "Workspace-relative or in-workspace path to the .studio.json file.",
                    ),
                )],
                &["path"],
            ),
        ),
        tool(
            "save_project_file",
            "Saves the active Studio project (including Studio-only metadata) to a .studio.json path inside the workspace boundary.",
            object_schema(
                [(
                    "path",
                    string_schema(
                        "Workspace-relative or in-workspace target .studio.json file path.",
                    ),
                )],
                &["path"],
            ),
        ),
        tool(
            "save_active_project",
            "Saves the active Studio project back to its currently associated .studio.json file path inside the workspace boundary.",
            empty_object_schema(),
        ),
        tool(
            "close_project",
            "Closes the currently active Studio project and clears its in-memory undo/redo history.",
            empty_object_schema(),
        ),
        tool(
            "get_project_snapshot",
            "Returns the full read-only snapshot of the active project (summary, buses, sounds, banks, snapshots, events, rtpc_params, sequencer, music_fsm, assets, diagnostics).",
            empty_object_schema(),
        ),
        tool(
            "update_project_metadata",
            "Updates Studio-only project metadata and workspace paths on the active project.",
            object_schema(
                [
                    (
                        "project_name",
                        string_schema("Updated non-empty project name."),
                    ),
                    (
                        "target_console_version",
                        string_schema("Target @scene-grid/engine version string (e.g. '0.4.0')."),
                    ),
                    (
                        "target_console_commit",
                        nullable_string_schema("Optional pinned SceneGrid Console commit SHA."),
                    ),
                    (
                        "source_wav_dir",
                        nullable_string_schema(
                            "Optional in-workspace directory used as default source WAV folder.",
                        ),
                    ),
                    (
                        "export_output_dir",
                        nullable_string_schema(
                            "Optional in-workspace default directory for WAV package exports.",
                        ),
                    ),
                ],
                &["project_name", "target_console_version"],
            ),
        ),
        // History (M3.7a) (3)
        tool(
            "get_history_state",
            "Returns the active project's bounded undo/redo stack summary, labels, revision, and dirty flag.",
            empty_object_schema(),
        ),
        tool(
            "undo",
            "Undoes the most recent project mutation and returns the undone label plus updated history state.",
            empty_object_schema(),
        ),
        tool(
            "redo",
            "Redoes the most recently undone project mutation and returns the redone label plus updated history state.",
            empty_object_schema(),
        ),
        // Buses (M1 + M3.1 + M5.1) (4)
        tool(
            "upsert_bus",
            "Creates or updates a mixer bus with explicit numeric gain, optional send edge, optional biquad/reverb filter, and optional sidechain receiver while preserving existing inline RTPC bindings.",
            object_schema(
                [
                    ("id", string_schema("Canonical BusId.")),
                    ("gain", number_schema("Linear bus gain (>= 0).")),
                    (
                        "send_target",
                        nullable_string_schema(
                            "Optional destination BusId to add or update in sends.",
                        ),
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
        ),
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
        // Sounds & WAV Assets (M1 + M3.4a + M5.1 + M6.1a + M6.2a + M8.1a) (11)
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
                        nullable_string_schema(
                            "Optional in-workspace path to the source .wav file.",
                        ),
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
        ),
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
        ),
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
        ),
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
                        nullable_string_schema(
                            "Optional fallback SoundId when no switch key matches.",
                        ),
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
        ),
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
        ),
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
                        nullable_string_schema(
                            "Optional in-workspace path to the source .wav file.",
                        ),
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
        ),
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
        // Banks (M1 + M5.1) (4)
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
        // Snapshots (M1 + M2 + M3.3a + M5.1) (6)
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
        // Events (M1 + M2 + M3.5a + M5.1 + M7.1a + M8.2a) (6)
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
        // RTPC Parameters & Inline Bindings (M7.1a + M7.2) (9)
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
        // Sequencer (M8.1a) (2)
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
        // Music FSM (M8.2a) (3)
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
        // Validation & Export (M1 + M2 + M3.6) (4)
        tool(
            "preflight_diagnostics",
            "Runs preflight validation (including source WAV inspection) and returns structured diagnostics plus error/warning counts.",
            empty_object_schema(),
        ),
        tool(
            "update_export_config",
            "Updates packaging mode, asset base URL, runtime scalars, CLI hand-off, TypeScript registry augmentation, and default export directory.",
            object_schema(
                [
                    (
                        "packaging_mode",
                        json!({
                            "type": "string",
                            "enum": ["combined_json", "split_json", "es_type_script_barrel"],
                            "description": "Target export package layout."
                        }),
                    ),
                    (
                        "asset_base_url",
                        string_schema(
                            "Forward-slash base URL for exported WAV assets (e.g. 'assets').",
                        ),
                    ),
                    (
                        "emit_bank_id",
                        bool_default_false(
                            "Emit redundant 'id' field inside exported bank objects.",
                        ),
                    ),
                    (
                        "emit_cli_handoff",
                        bool_default_false("Emit aliases.json CLI hand-off metadata."),
                    ),
                    (
                        "emit_registry_augmentation",
                        bool_default_false(
                            "Emit opt-in SceneGridRegistry augmentation in TypeScript barrel index.ts.",
                        ),
                    ),
                    (
                        "export_output_dir",
                        nullable_string_schema("Optional default in-workspace export directory."),
                    ),
                    (
                        "ram_quota_mb",
                        nullable_number_schema(
                            "Optional decoded float32 PCM RAM quota in MiB (> 0).",
                        ),
                    ),
                    (
                        "global_voice_limit",
                        json!({
                            "type": ["integer", "null"],
                            "minimum": 1,
                            "description": "Optional maximum concurrent voice limit (>= 1)."
                        }),
                    ),
                    (
                        "seed",
                        json!({
                            "type": ["integer", "null"],
                            "minimum": 0,
                            "description": "Optional deterministic PRNG seed."
                        }),
                    ),
                ],
                &["packaging_mode", "asset_base_url"],
            ),
        ),
        tool(
            "plan_wav_package_export",
            "Validates the active project and returns a dry-run WAV package export plan without writing files.",
            object_schema(
                [(
                    "output_dir",
                    nullable_string_schema(
                        "Optional in-workspace export destination directory (falls back to configured export_output_dir).",
                    ),
                )],
                &[],
            ),
        ),
        tool(
            "export_wav_package",
            "Validates the active project and atomically exports the SceneGrid package and copied WAV assets inside the workspace boundary.",
            object_schema(
                [(
                    "output_dir",
                    nullable_string_schema(
                        "Optional in-workspace export destination directory (falls back to configured export_output_dir).",
                    ),
                )],
                &[],
            ),
        ),
    ]
}

fn tool(name: &str, description: &str, input_schema: Value) -> McpToolDefinition {
    McpToolDefinition {
        name: name.to_string(),
        description: description.to_string(),
        input_schema,
    }
}

fn empty_object_schema() -> Value {
    json!({
        "type": "object",
        "properties": {},
        "required": [],
        "additionalProperties": false
    })
}

fn object_schema<const N: usize>(properties: [(&str, Value); N], required: &[&str]) -> Value {
    let mut props = Map::new();
    for (key, value) in properties {
        props.insert(key.to_string(), value);
    }
    let req: Vec<Value> = required
        .iter()
        .map(|name| Value::String((*name).to_string()))
        .collect();
    json!({
        "type": "object",
        "properties": props,
        "required": req,
        "additionalProperties": false
    })
}

fn string_schema(description: &str) -> Value {
    json!({
        "type": "string",
        "description": description
    })
}

fn rename_entity_schema(entity_label: &str, id_label: &str) -> Value {
    object_schema(
        [
            (
                "old_id",
                string_schema(&format!(
                    "Existing {id_label} of the {entity_label} to rename."
                )),
            ),
            (
                "new_id",
                string_schema(&format!("New non-empty {id_label} for the {entity_label}.")),
            ),
        ],
        &["old_id", "new_id"],
    )
}

fn nullable_string_schema(description: &str) -> Value {
    json!({
        "type": ["string", "null"],
        "description": description
    })
}

fn number_schema(description: &str) -> Value {
    json!({
        "type": "number",
        "description": description
    })
}

fn nullable_number_schema(description: &str) -> Value {
    json!({
        "type": ["number", "null"],
        "description": description
    })
}

fn bool_default_false(description: &str) -> Value {
    json!({
        "type": "boolean",
        "default": false,
        "description": description
    })
}

fn non_negative_int_schema(description: &str) -> Value {
    json!({
        "type": "integer",
        "minimum": 0,
        "description": description
    })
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

fn range_tuple_schema(description: &str) -> Value {
    json!({
        "type": "array",
        "items": { "type": "number" },
        "minItems": 2,
        "maxItems": 2,
        "description": description
    })
}

fn nullable_range_tuple_schema(description: &str) -> Value {
    json!({
        "oneOf": [
            {
                "type": "array",
                "items": { "type": "number" },
                "minItems": 2,
                "maxItems": 2
            },
            { "type": "null" }
        ],
        "description": description
    })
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

fn condition_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "param": { "type": "string", "description": "GameParamId to evaluate." },
            "operator": {
                "type": "string",
                "enum": ["==", "!=", ">", ">=", "<", "<="],
                "description": "Comparison operator."
            },
            "value": { "type": "number", "description": "Finite comparison threshold." },
            "hysteresis": { "type": ["number", "null"], "description": "Optional non-negative hysteresis dead-band (>= 0)." }
        },
        "required": ["param", "operator", "value"],
        "additionalProperties": false
    })
}

fn quantize_type_schema() -> Value {
    json!({
        "oneOf": [
            {
                "type": "string",
                "enum": ["Immediate", "NextBeat", "NextBar"]
            },
            {
                "type": "object",
                "properties": {
                    "type": { "const": "NextGridDivision" },
                    "division": { "type": "string", "enum": ["1/4", "1/8", "1/16", "1/32"] }
                },
                "required": ["type", "division"],
                "additionalProperties": false
            },
            {
                "type": "object",
                "properties": {
                    "type": { "const": "ExactPulse" },
                    "pulseOffset": { "type": "integer", "minimum": 0 }
                },
                "required": ["type", "pulseOffset"],
                "additionalProperties": false
            }
        ],
        "description": "Musical quantization rule (QuantizeType)."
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

fn event_action_schema(include_action_index: bool) -> Value {
    let mut props = Map::new();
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
    props.insert(
        "condition".to_string(),
        json!({
            "oneOf": [
                {
                    "type": "object",
                    "properties": {
                        "param": { "type": "string", "description": "GameParamId to evaluate." },
                        "operator": {
                            "type": "string",
                            "enum": ["==", "!=", ">", ">=", "<", "<="],
                            "description": "Comparison operator."
                        },
                        "value": { "type": "number", "description": "Finite comparison threshold." },
                        "hysteresis": { "type": ["number", "null"], "description": "Optional non-negative hysteresis dead-band (>= 0)." }
                    },
                    "required": ["param", "operator", "value"],
                    "additionalProperties": false
                },
                { "type": "null" }
            ],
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
