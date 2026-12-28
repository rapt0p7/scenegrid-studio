//! Integration tests covering `studio-mcp` tool schemas, M1–M3 parity, byte-identical
//! `.studio.json`/package exports, workspace boundary security, and error handling.

use std::assert_matches;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use studio_core::StudioCore;
use studio_core::operations::{
    BankUpsertInput, BiquadFilterType, BusFilterConfig, BusSidechainConfig, BusUpsertInput,
    ConditionOperator, ContainerMode, ContainerSoundUpsertInput, ContainerSourceItem,
    DuckingTarget, EventActionCondition, EventActionInput, ExportConfigUpdate, LayerConfig,
    LayeredSoundUpsertInput, LeafSoundUpsertInput, OperationError, PackagingModeOption,
    ProjectMetadataUpdate, RtpcParamUpsertInput, ScattererSoundUpsertInput, SnapshotBusGainInput,
    SnapshotBusOverrideInput, SnapshotFilterOverride, SnapshotSendOverride, SoundDuckingConfig,
    SpatialConfig, SpatialDistanceModel, SpatialPanningModel, SpatialSetting,
    SwitchSoundUpsertInput, WavAssetUpsertInput,
};
use studio_mcp::{McpAdapter, McpToolDispatcher, McpToolError, list_tools};

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "scenegrid-mcp-test-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_pcm_wav(path: &Path, frames: u32, channels: u16, sample_rate: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let data_bytes = frames * u32::from(channels) * 2;
    let byte_rate = sample_rate * u32::from(channels) * 2;
    let block_align = channels * 2;

    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    wav.resize(wav.len() + data_bytes as usize, 0u8);
    fs::write(path, wav).unwrap();
}

fn collect_relative_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, current: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(current).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }

    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[test]
fn list_tools_catalog_is_complete_unique_deterministic_and_dispatchable() {
    let expected_names = [
        "get_application_status",
        "create_project",
        "open_project_file",
        "save_project_file",
        "save_active_project",
        "close_project",
        "get_project_snapshot",
        "update_project_metadata",
        "get_history_state",
        "undo",
        "redo",
        "upsert_bus",
        "rename_bus",
        "remove_bus",
        "remove_bus_send",
        "upsert_leaf_sound",
        "upsert_container_sound",
        "upsert_layered_sound",
        "upsert_switch_sound",
        "upsert_scatterer_sound",
        "upsert_smart_loop_sound",
        "rename_sound",
        "rename_smart_loop_region",
        "remove_sound",
        "upsert_wav_asset",
        "remove_wav_asset",
        "upsert_bank",
        "rename_bank",
        "remove_bank",
        "assign_sound_to_bank",
        "upsert_snapshot_bus_override",
        "upsert_snapshot_bus_gain",
        "remove_snapshot_bus_send",
        "remove_snapshot_bus_gain",
        "rename_snapshot",
        "remove_snapshot",
        "append_event_action",
        "update_event_action_at",
        "remove_event_action_at",
        "move_event_action",
        "rename_event",
        "remove_event",
        "upsert_rtpc_param",
        "rename_rtpc",
        "remove_rtpc_param",
        "upsert_bus_rtpc_binding",
        "remove_bus_rtpc_binding",
        "upsert_snapshot_bus_rtpc_binding",
        "remove_snapshot_bus_rtpc_binding",
        "upsert_sound_rtpc_binding",
        "remove_sound_rtpc_binding",
        "set_sequencer_config",
        "clear_sequencer_config",
        "set_music_fsm",
        "clear_music_fsm",
        "rename_music_state",
        "preflight_diagnostics",
        "update_export_config",
        "plan_wav_package_export",
        "export_wav_package",
    ];

    let tools_first = list_tools();
    let tools_second = list_tools();
    assert_eq!(tools_first, tools_second);

    let names: Vec<&str> = tools_first.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, expected_names);

    let unique: BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(unique.len(), expected_names.len());

    let ws = TempDirGuard::new("catalog");
    let mut dispatcher = McpToolDispatcher::new(&ws.path).unwrap();

    for tool in &tools_first {
        assert!(!tool.description.trim().is_empty());
        let schema = tool.input_schema.as_object().unwrap();
        assert_eq!(schema.get("type").and_then(Value::as_str), Some("object"));
        let props = schema
            .get("properties")
            .and_then(Value::as_object)
            .expect("tool input_schema must define properties");
        assert_eq!(
            schema.get("additionalProperties").and_then(Value::as_bool),
            Some(false)
        );
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for req in required {
                let req_key = req.as_str().unwrap();
                assert!(
                    props.contains_key(req_key),
                    "tool '{}' required field '{}' missing from properties",
                    tool.name,
                    req_key
                );
            }
        }

        // Every cataloged tool must be recognized by call_tool (never UnknownTool).
        let res = dispatcher.call_tool(&tool.name, json!({}));
        assert!(
            !matches!(res, Err(McpToolError::UnknownTool { .. })),
            "tool '{}' returned UnknownTool",
            tool.name
        );
    }
}

#[test]
fn full_m1_to_m3_roundtrip_via_call_tool_and_undo_redo() {
    let ws = TempDirGuard::new("roundtrip");
    write_pcm_wav(&ws.path.join("audio/footstep.wav"), 24_000, 1, 48_000);
    write_pcm_wav(&ws.path.join("audio/tail_short.wav"), 12_000, 1, 48_000);
    write_pcm_wav(&ws.path.join("audio/bgm.wav"), 48_000, 2, 48_000);
    write_pcm_wav(&ws.path.join("audio/temp.wav"), 12_000, 1, 48_000);

    let mut dispatcher = McpToolDispatcher::new(&ws.path).unwrap();
    assert_eq!(
        McpToolDispatcher::transport_status(),
        "Active (stdio JSON-RPC 2.0 MCP server)"
    );

    let status = dispatcher
        .call_tool("get_application_status", json!({ "refresh": true }))
        .unwrap();
    assert_eq!(status["refresh_count"], json!(1));
    assert_eq!(
        status["transport_status"],
        json!(McpAdapter::transport_status())
    );

    dispatcher
        .call_tool("create_project", json!({ "project_name": "mcp-m1-m3" }))
        .unwrap();

    dispatcher
        .call_tool(
            "update_project_metadata",
            json!({
                "project_name": "mcp-m1-m3",
                "target_console_version": "0.4.0",
                "target_console_commit": "5792402dde290faf7961af23237f1aff69117c25",
                "source_wav_dir": "audio",
                "export_output_dir": "dist"
            }),
        )
        .unwrap();

    // Buses with biquad filter, reverb filter, sidechain, send + removal
    dispatcher
        .call_tool(
            "upsert_bus",
            json!({
                "id": "master",
                "gain": 1.0
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_bus",
            json!({
                "id": "reverb_aux",
                "gain": 0.7,
                "send_target": "master",
                "send_gain": 1.0,
                "filter": { "type": "reverb", "reverbTime": 1.5, "reverbDecay": 0.4 }
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_bus",
            json!({
                "id": "sfx",
                "gain": 0.9,
                "send_target": "reverb_aux",
                "send_gain": 0.25,
                "filter": { "type": "lowpass", "frequency": 4200.0, "Q": 0.707 },
                "sidechain": { "enabled": true }
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_bus",
            json!({
                "id": "temp_bus",
                "gain": 0.5,
                "send_target": "master",
                "send_gain": 0.8
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "remove_bus_send",
            json!({ "bus_id": "temp_bus", "target_bus": "master" }),
        )
        .unwrap();
    dispatcher
        .call_tool("remove_bus", json!({ "id": "temp_bus" }))
        .unwrap();

    // Assets & leaf sounds with M3.4a ducking, tail, spatial, has_panner
    dispatcher
        .call_tool(
            "upsert_wav_asset",
            json!({ "stem": "footstep", "source_path": "audio/footstep.wav" }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_wav_asset",
            json!({ "stem": "temp", "source_path": "audio/temp.wav" }),
        )
        .unwrap();
    dispatcher
        .call_tool("remove_wav_asset", json!({ "stem": "temp" }))
        .unwrap();

    dispatcher
        .call_tool(
            "upsert_leaf_sound",
            json!({
                "id": "tail_short",
                "bus_id": "sfx",
                "source_path": "audio/tail_short.wav",
                "has_panner": true
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_leaf_sound",
            json!({
                "id": "footstep",
                "bus_id": "sfx",
                "source_path": "audio/footstep.wav",
                "manifest_priority_high": true,
                "pitch_var": 0.05,
                "volume_var": 0.1,
                "voice_priority": 5.0,
                "voice_virtualization": "kill",
                "ducking": { "target": ["sfx"], "intensity": 0.35 },
                "tail": "tail_short",
                "spatial": {
                    "distance_model": "inverse",
                    "panning_model": "HRTF",
                    "ref_distance": 1.0,
                    "max_distance": 40.0,
                    "rolloff_factor": 1.2
                }
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_leaf_sound",
            json!({
                "id": "bgm",
                "bus_id": "master",
                "source_path": "audio/bgm.wav",
                "is_loop": true,
                "chunk_is_looping": true,
                "spatial": false
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_leaf_sound",
            json!({
                "id": "temp_sound",
                "bus_id": "sfx",
                "asset_stem": "footstep"
            }),
        )
        .unwrap();
    dispatcher
        .call_tool("remove_sound", json!({ "id": "temp_sound" }))
        .unwrap();

    // Banks
    dispatcher
        .call_tool(
            "upsert_bank",
            json!({ "id": "core", "sounds": ["footstep", "tail_short"] }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "assign_sound_to_bank",
            json!({ "bank_id": "core", "sound_id": "bgm" }),
        )
        .unwrap();
    dispatcher
        .call_tool("upsert_bank", json!({ "id": "temp_bank", "sounds": [] }))
        .unwrap();
    dispatcher
        .call_tool("remove_bank", json!({ "id": "temp_bank" }))
        .unwrap();

    // Snapshots (gain + filter clear + send override + send remove + bus gain remove + remove_snapshot)
    dispatcher
        .call_tool(
            "upsert_snapshot_bus_override",
            json!({
                "snapshot_id": "paused",
                "bus_id": "sfx",
                "gain": 0.25,
                "filter": null,
                "sends": { "reverb_aux": null, "master": 0.5 }
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_snapshot_bus_gain",
            json!({ "snapshot_id": "paused", "bus_id": "sfx", "gain": 0.3 }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "remove_snapshot_bus_send",
            json!({ "snapshot_id": "paused", "bus_id": "sfx", "target_bus": "master" }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_snapshot_bus_gain",
            json!({ "snapshot_id": "temp_snap", "bus_id": "master", "gain": 0.4 }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "remove_snapshot_bus_gain",
            json!({ "snapshot_id": "temp_snap", "bus_id": "master" }),
        )
        .unwrap();
    dispatcher
        .call_tool("remove_snapshot", json!({ "id": "temp_snap" }))
        .unwrap();

    // Events (M1 + M3 multi-action, update_at, move, remove_at, remove_event)
    let a0 = dispatcher
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "play_step",
                "action_type": "play",
                "target": "footstep",
                "delay": 10.0,
                "probability": 0.9,
                "tags": ["foley"]
            }),
        )
        .unwrap();
    assert_eq!(a0["action_index"], json!(0));

    let a1 = dispatcher
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "play_step",
                "action_type": "set_mixer_state",
                "snapshot_name": "paused"
            }),
        )
        .unwrap();
    assert_eq!(a1["action_index"], json!(1));

    dispatcher
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "play_step",
                "action_type": "cancel_pending",
                "target_tags": ["foley"],
                "stop_active_voices": false
            }),
        )
        .unwrap();

    dispatcher
        .call_tool(
            "update_event_action_at",
            json!({
                "event_id": "play_step",
                "action_index": 0,
                "action_type": "play",
                "target": "footstep",
                "delay": 0.0,
                "probability": 1.0,
                "tags": ["foley"]
            }),
        )
        .unwrap();
    let moved = dispatcher
        .call_tool(
            "move_event_action",
            json!({ "event_id": "play_step", "action_index": 1, "move_earlier": true }),
        )
        .unwrap();
    assert_eq!(moved["moved"], json!(true));
    assert_eq!(moved["new_index"], json!(0));

    dispatcher
        .call_tool(
            "remove_event_action_at",
            json!({ "event_id": "play_step", "action_index": 2 }),
        )
        .unwrap();

    dispatcher
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "temp_event",
                "action_type": "stop",
                "target": "bgm",
                "allow_tail": true,
                "fade_out": 0.2
            }),
        )
        .unwrap();
    dispatcher
        .call_tool("remove_event", json!({ "id": "temp_event" }))
        .unwrap();

    // History undo/redo check
    let history_before = dispatcher
        .call_tool("get_history_state", json!({}))
        .unwrap();
    assert_eq!(history_before["can_undo"], json!(true));
    assert_eq!(history_before["is_dirty_from_saved"], json!(true));

    let undone = dispatcher.call_tool("undo", json!({})).unwrap();
    assert_eq!(undone["action_label"], json!("Remove event 'temp_event'"));
    let snap_after_undo = dispatcher
        .call_tool("get_project_snapshot", json!({}))
        .unwrap();
    assert!(
        snap_after_undo["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == "temp_event")
    );

    let redone = dispatcher.call_tool("redo", json!({})).unwrap();
    assert_eq!(redone["action_label"], json!("Remove event 'temp_event'"));
    let snap_after_redo = dispatcher
        .call_tool("get_project_snapshot", json!({}))
        .unwrap();
    assert!(
        !snap_after_redo["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == "temp_event")
    );

    // Export config + preflight + save/close/open + plan + export
    dispatcher
        .call_tool(
            "update_export_config",
            json!({
                "packaging_mode": "es_type_script_barrel",
                "asset_base_url": "assets",
                "emit_bank_id": true,
                "emit_cli_handoff": true,
                "emit_registry_augmentation": true,
                "export_output_dir": "dist",
                "ram_quota_mb": 32.0,
                "global_voice_limit": 24,
                "seed": 7
            }),
        )
        .unwrap();

    let diag = dispatcher
        .call_tool("preflight_diagnostics", json!({}))
        .unwrap();
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));

    let saved = dispatcher
        .call_tool(
            "save_project_file",
            json!({ "path": "project.studio.json" }),
        )
        .unwrap();
    assert_eq!(saved["history"]["is_dirty_from_saved"], json!(false));

    dispatcher
        .call_tool("save_active_project", json!({}))
        .unwrap();
    let closed = dispatcher.call_tool("close_project", json!({})).unwrap();
    assert_eq!(closed["had_active_project"], json!(true));

    dispatcher
        .call_tool(
            "open_project_file",
            json!({ "path": "project.studio.json" }),
        )
        .unwrap();

    let plan = dispatcher
        .call_tool("plan_wav_package_export", json!({}))
        .unwrap();
    assert_eq!(plan["emit_registry_augmentation"], json!(true));
    assert!(
        plan["planned_files"]
            .as_array()
            .unwrap()
            .contains(&json!("index.ts"))
    );

    let exported = dispatcher
        .call_tool("export_wav_package", json!({}))
        .unwrap();
    assert_eq!(exported["emit_registry_augmentation"], json!(true));
    assert!(ws.path.join("dist/index.ts").is_file());
    assert!(ws.path.join("dist/aliases.json").is_file());
    assert!(ws.path.join("dist/assets/footstep.wav").is_file());
    assert!(ws.path.join("dist/assets/bgm.wav").is_file());
}

#[test]
fn mcp_dispatcher_matches_direct_studio_core_byte_for_byte() {
    let ws_mcp = TempDirGuard::new("parity-mcp");
    let ws_core = TempDirGuard::new("parity-core");

    for root in [&ws_mcp.path, &ws_core.path] {
        write_pcm_wav(&root.join("audio/ping.wav"), 24_000, 1, 48_000);
        write_pcm_wav(&root.join("audio/ping_tail.wav"), 12_000, 1, 48_000);
        write_pcm_wav(&root.join("audio/loop_bed.wav"), 48_000, 2, 48_000);
    }

    // 1) Build project via McpToolDispatcher::call_tool
    let mut mcp = McpToolDispatcher::new(&ws_mcp.path).unwrap();
    mcp.call_tool("create_project", json!({ "project_name": "parity-test" }))
        .unwrap();
    mcp.call_tool(
        "update_project_metadata",
        json!({
            "project_name": "parity-test",
            "target_console_version": "0.4.0",
            "target_console_commit": "5792402dde290faf7961af23237f1aff69117c25",
            "source_wav_dir": "audio",
            "export_output_dir": "out_combined"
        }),
    )
    .unwrap();
    mcp.call_tool(
        "upsert_bus",
        json!({
            "id": "master",
            "gain": 1.0,
            "sidechain": { "enabled": true }
        }),
    )
    .unwrap();
    mcp.call_tool(
        "upsert_bus",
        json!({
            "id": "sfx",
            "gain": 0.85,
            "send_target": "master",
            "send_gain": 0.9,
            "filter": { "type": "highpass", "frequency": 120.0, "Q": 0.8 }
        }),
    )
    .unwrap();
    mcp.call_tool(
        "upsert_leaf_sound",
        json!({
            "id": "ping_tail",
            "bus_id": "sfx",
            "source_path": "audio/ping_tail.wav",
            "bank_id": "core",
            "has_panner": true
        }),
    )
    .unwrap();
    mcp.call_tool(
        "upsert_leaf_sound",
        json!({
            "id": "ping",
            "bus_id": "sfx",
            "source_path": "audio/ping.wav",
            "bank_id": "core",
            "manifest_priority_high": true,
            "pitch_var": 0.04,
            "volume_var": 0.08,
            "voice_priority": 10.0,
            "voice_virtualization": "virtualize",
            "ducking": { "target": "master", "intensity": 0.4 },
            "tail": "ping_tail",
            "spatial": true
        }),
    )
    .unwrap();
    mcp.call_tool(
        "upsert_leaf_sound",
        json!({
            "id": "loop_bed",
            "bus_id": "master",
            "source_path": "audio/loop_bed.wav",
            "bank_id": "core",
            "is_loop": true,
            "chunk_is_looping": true
        }),
    )
    .unwrap();
    mcp.call_tool(
        "upsert_snapshot_bus_override",
        json!({
            "snapshot_id": "quiet",
            "bus_id": "sfx",
            "gain": 0.4,
            "filter": { "type": "lowpass", "frequency": 900.0, "Q": 1.0 },
            "sends": { "master": 0.5 }
        }),
    )
    .unwrap();
    mcp.call_tool(
        "append_event_action",
        json!({
            "event_id": "start_scene",
            "action_type": "play",
            "target": "ping",
            "delay": 5.0,
            "probability": 1.0,
            "tags": ["ui"]
        }),
    )
    .unwrap();
    mcp.call_tool(
        "append_event_action",
        json!({
            "event_id": "start_scene",
            "action_type": "add_mixer_modifier",
            "snapshot_name": "quiet",
            "modifier_id": "ui_duck",
            "priority": 2.0
        }),
    )
    .unwrap();

    // 2) Build exact same project directly via StudioCore
    let mut core = StudioCore::new();
    core.create_project("parity-test");
    core.set_project_dir(&ws_core.path);
    core.update_project_metadata(ProjectMetadataUpdate {
        project_name: "parity-test".to_string(),
        target_console_version: "0.4.0".to_string(),
        target_console_commit: Some("5792402dde290faf7961af23237f1aff69117c25".to_string()),
        source_wav_dir: Some("audio".to_string()),
        export_output_dir: Some("out_combined".to_string()),
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "master".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: Some(BusSidechainConfig { enabled: true }),
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.85,
        send_target: Some("master".to_string()),
        send_gain: Some(0.9),
        filter: Some(BusFilterConfig::biquad(
            BiquadFilterType::Highpass,
            120.0,
            Some(0.8),
        )),
        sidechain: None,
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "ping_tail".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: None,
        source_path: Some("audio/ping_tail.wav".to_string()),
        bank_id: Some("core".to_string()),
        manifest_priority_high: false,
        is_loop: false,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        voice_priority: None,
        voice_virtualization: None,
        chunk_is_looping: false,
        ducking: None,
        tail: None,
        spatial: None,
        has_panner: Some(true),
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "ping".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: None,
        source_path: Some("audio/ping.wav".to_string()),
        bank_id: Some("core".to_string()),
        manifest_priority_high: true,
        is_loop: false,
        pitch_var: Some(0.04),
        volume_var: Some(0.08),
        random_offset: None,
        voice_priority: Some(10.0),
        voice_virtualization: Some("virtualize".to_string()),
        chunk_is_looping: false,
        ducking: Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Single("master".to_string())),
            intensity: Some(0.4),
        }),
        tail: Some("ping_tail".to_string()),
        spatial: Some(SpatialSetting::Bool(true)),
        has_panner: None,
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "loop_bed".to_string(),
        bus_id: "master".to_string(),
        asset_stem: None,
        source_path: Some("audio/loop_bed.wav".to_string()),
        bank_id: Some("core".to_string()),
        manifest_priority_high: false,
        is_loop: true,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        voice_priority: None,
        voice_virtualization: None,
        chunk_is_looping: true,
        ducking: None,
        tail: None,
        spatial: None,
        has_panner: None,
    })
    .unwrap();
    let mut sends = BTreeMap::new();
    sends.insert("master".to_string(), SnapshotSendOverride::Set(0.5));
    core.upsert_snapshot_bus_override(SnapshotBusOverrideInput {
        snapshot_id: "quiet".to_string(),
        bus_id: "sfx".to_string(),
        gain: 0.4,
        filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
            BiquadFilterType::Lowpass,
            900.0,
            Some(1.0),
        )),
        sends,
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "start_scene".to_string(),
        action_type: "play".to_string(),
        target: "ping".to_string(),
        delay: Some(5.0),
        probability: Some(1.0),
        tags: vec!["ui".to_string()],
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "start_scene".to_string(),
        action_type: "add_mixer_modifier".to_string(),
        snapshot_name: Some("quiet".to_string()),
        modifier_id: Some("ui_duck".to_string()),
        priority: Some(2.0),
        ..Default::default()
    })
    .unwrap();

    // Verify byte-identical .studio.json and exported packages across all 3 packaging modes.
    let modes = [
        (
            "combined_json",
            PackagingModeOption::CombinedJson,
            "out_combined",
            false,
        ),
        (
            "split_json",
            PackagingModeOption::SplitJson,
            "out_split",
            false,
        ),
        (
            "es_type_script_barrel",
            PackagingModeOption::EsTypeScriptBarrel,
            "out_ts",
            true,
        ),
    ];

    for (mode_str, mode_opt, out_dir, reg_aug) in modes {
        mcp.call_tool(
            "update_export_config",
            json!({
                "packaging_mode": mode_str,
                "asset_base_url": "assets",
                "emit_bank_id": false,
                "emit_cli_handoff": true,
                "emit_registry_augmentation": reg_aug,
                "export_output_dir": out_dir,
                "ram_quota_mb": 48.0,
                "global_voice_limit": 16,
                "seed": 42
            }),
        )
        .unwrap();
        core.update_export_config(ExportConfigUpdate {
            packaging_mode: mode_opt,
            asset_base_url: "assets".to_string(),
            emit_bank_id: false,
            emit_cli_handoff: true,
            emit_registry_augmentation: reg_aug,
            export_output_dir: Some(out_dir.to_string()),
            ram_quota_mb: Some(48.0),
            global_voice_limit: Some(16),
            seed: Some(42),
        })
        .unwrap();

        mcp.call_tool("save_project_file", json!({ "path": "parity.studio.json" }))
            .unwrap();
        core.save_project_file(ws_core.path.join("parity.studio.json"))
            .unwrap();

        let mcp_studio = fs::read(ws_mcp.path.join("parity.studio.json")).unwrap();
        let core_studio = fs::read(ws_core.path.join("parity.studio.json")).unwrap();
        assert_eq!(
            mcp_studio, core_studio,
            "saved .studio.json differed for mode {mode_str}"
        );

        mcp.call_tool("export_wav_package", json!({})).unwrap();
        core.export_wav_package(ws_core.path.join(out_dir)).unwrap();

        let mcp_files = collect_relative_files(&ws_mcp.path.join(out_dir));
        let core_files = collect_relative_files(&ws_core.path.join(out_dir));
        assert_eq!(
            mcp_files, core_files,
            "exported package bytes differed for mode {mode_str}"
        );
    }

    // Also verify BankUpsertInput, SnapshotBusGainInput, and SpatialConfig parity compiles/runs identically.
    let mut extra_core = StudioCore::new();
    extra_core.create_project("extra");
    extra_core
        .upsert_bank_from_input(BankUpsertInput {
            id: "b".to_string(),
            sounds: vec![],
        })
        .unwrap();
    extra_core
        .upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: "s".to_string(),
            bus_id: "master".to_string(),
            gain: 0.5,
        })
        .unwrap();
    let _ = WavAssetUpsertInput {
        stem: "x".to_string(),
        source_path: "".to_string(),
    };
    let _ = SpatialConfig {
        distance_model: Some(SpatialDistanceModel::Linear),
        panning_model: Some(SpatialPanningModel::Hrtf),
        ref_distance: Some(1.0),
        max_distance: Some(20.0),
        rolloff_factor: Some(1.0),
    };
}

#[test]
fn workspace_boundary_rejects_escapes_without_creating_external_files() {
    let parent = TempDirGuard::new("boundary-sec");
    let ws_dir = parent.path.join("workspace");
    let outside_dir = parent.path.join("outside");
    let sibling_dir = parent.path.join("workspace-sibling");
    fs::create_dir_all(&ws_dir).unwrap();
    fs::create_dir_all(&outside_dir).unwrap();
    fs::create_dir_all(&sibling_dir).unwrap();

    let outside_project = outside_dir.join("secret.studio.json");
    fs::write(&outside_project, "{}").unwrap();
    write_pcm_wav(&outside_dir.join("outside.wav"), 12_000, 1, 48_000);

    let mut dispatcher = McpToolDispatcher::new(&ws_dir).unwrap();
    dispatcher
        .call_tool("create_project", json!({ "project_name": "sec" }))
        .unwrap();
    dispatcher
        .call_tool("upsert_bus", json!({ "id": "master", "gain": 1.0 }))
        .unwrap();

    // Escaping open_project_file
    assert_matches!(
        dispatcher.call_tool(
            "open_project_file",
            json!({ "path": "../outside/secret.studio.json" })
        ),
        Err(McpToolError::PathOutsideWorkspace { .. })
    );
    assert_matches!(
        dispatcher.call_tool(
            "open_project_file",
            json!({ "path": outside_project.to_string_lossy() })
        ),
        Err(McpToolError::PathOutsideWorkspace { .. })
    );

    // Escaping save_project_file must reject and create no external file
    let escaped_save = parent.path.join("outside.studio.json");
    assert_matches!(
        dispatcher.call_tool(
            "save_project_file",
            json!({ "path": "../outside.studio.json" })
        ),
        Err(McpToolError::PathOutsideWorkspace { .. })
    );
    assert!(!escaped_save.exists());

    let sibling_save = sibling_dir.join("escape.studio.json");
    assert_matches!(
        dispatcher.call_tool(
            "save_project_file",
            json!({ "path": "../workspace-sibling/escape.studio.json" })
        ),
        Err(McpToolError::PathOutsideWorkspace { .. })
    );
    assert!(!sibling_save.exists());

    assert_matches!(
        dispatcher.call_tool(
            "save_project_file",
            json!({ "path": sibling_save.to_string_lossy() })
        ),
        Err(McpToolError::PathOutsideWorkspace { .. })
    );
    assert!(!sibling_save.exists());

    // Escaping WAV asset source_path
    assert_matches!(
        dispatcher.call_tool(
            "upsert_wav_asset",
            json!({ "stem": "bad", "source_path": "../outside/outside.wav" })
        ),
        Err(McpToolError::PathOutsideWorkspace { .. })
    );
    assert_matches!(
        dispatcher.call_tool(
            "upsert_leaf_sound",
            json!({
                "id": "bad_sound",
                "bus_id": "master",
                "source_path": "../outside/outside.wav"
            })
        ),
        Err(McpToolError::PathOutsideWorkspace { .. })
    );

    // Escaping plan/export output_dir & root "." output_dir
    let escaped_export = outside_dir.join("export_escape");
    assert_matches!(
        dispatcher.call_tool(
            "plan_wav_package_export",
            json!({ "output_dir": "../outside/export_escape" })
        ),
        Err(McpToolError::PathOutsideWorkspace { .. })
    );
    assert_matches!(
        dispatcher.call_tool(
            "export_wav_package",
            json!({ "output_dir": escaped_export.to_string_lossy() })
        ),
        Err(McpToolError::PathOutsideWorkspace { .. })
    );
    assert!(!escaped_export.exists());

    assert_matches!(
        dispatcher.call_tool("export_wav_package", json!({ "output_dir": "." })),
        Err(McpToolError::PathOutsideWorkspace { .. })
    );

    // Valid relative paths inside workspace succeed
    write_pcm_wav(&ws_dir.join("audio/ok.wav"), 12_000, 1, 48_000);
    dispatcher
        .call_tool(
            "upsert_leaf_sound",
            json!({
                "id": "ok",
                "bus_id": "master",
                "source_path": "audio/ok.wav",
                "bank_id": "core"
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "save_project_file",
            json!({ "path": "nested/inside.studio.json" }),
        )
        .unwrap();
    assert!(ws_dir.join("nested/inside.studio.json").is_file());

    // Symlink escape check when OS permits symlink creation
    #[cfg(unix)]
    let symlink_res = std::os::unix::fs::symlink(&outside_dir, ws_dir.join("link_out"));
    #[cfg(windows)]
    let symlink_res = std::os::windows::fs::symlink_dir(&outside_dir, ws_dir.join("link_out"));
    if symlink_res.is_ok() {
        assert_matches!(
            dispatcher.call_tool(
                "open_project_file",
                json!({ "path": "link_out/secret.studio.json" })
            ),
            Err(McpToolError::PathOutsideWorkspace { .. })
        );
        assert_matches!(
            dispatcher.call_tool(
                "save_project_file",
                json!({ "path": "link_out/new.studio.json" })
            ),
            Err(McpToolError::PathOutsideWorkspace { .. })
        );
        assert!(!outside_dir.join("new.studio.json").exists());
    }
}

#[test]
fn error_handling_for_unknown_tools_malformed_args_history_and_missing_project() {
    let ws = TempDirGuard::new("errors");
    let mut dispatcher = McpToolDispatcher::new(&ws.path).unwrap();

    assert_matches!(
        dispatcher.call_tool("nonexistent_tool", json!({})),
        Err(McpToolError::UnknownTool { .. })
    );

    assert_matches!(
        dispatcher.call_tool("create_project", json!(["not_an_object"])),
        Err(McpToolError::InvalidArguments { .. })
    );
    assert_matches!(
        dispatcher.call_tool("create_project", json!({ "wrong_field": "demo" })),
        Err(McpToolError::InvalidArguments { .. })
    );
    assert_matches!(
        dispatcher.call_tool(
            "get_history_state",
            json!({ "unexpected_extra_field": true })
        ),
        Err(McpToolError::InvalidArguments { .. })
    );

    // No active project errors
    assert_matches!(
        dispatcher.call_tool("get_project_snapshot", json!({})),
        Err(McpToolError::Operation(OperationError::NoActiveProject))
    );
    assert_matches!(
        dispatcher.call_tool("undo", json!({})),
        Err(McpToolError::Operation(OperationError::NoActiveProject))
    );
    assert_matches!(
        dispatcher.call_tool("preflight_diagnostics", json!({})),
        Err(McpToolError::Operation(OperationError::NoActiveProject))
    );

    // Empty undo/redo stack with active project
    dispatcher
        .call_tool("create_project", json!({ "project_name": "empty-history" }))
        .unwrap();
    assert_matches!(
        dispatcher.call_tool("undo", json!({})),
        Err(McpToolError::Operation(OperationError::NothingToUndo))
    );
    assert_matches!(
        dispatcher.call_tool("redo", json!({})),
        Err(McpToolError::Operation(OperationError::NothingToRedo))
    );
}

#[test]
fn safe_rename_tools_refactor_all_domains_support_undo_redo_and_reject_collisions() {
    let ws = TempDirGuard::new("safe-rename-mcp");
    write_pcm_wav(&ws.path.join("audio/step.wav"), 12_000, 1, 48_000);
    write_pcm_wav(&ws.path.join("audio/step_tail.wav"), 12_000, 1, 48_000);

    let mut dispatcher = McpToolDispatcher::new(&ws.path).unwrap();
    dispatcher
        .call_tool("create_project", json!({ "project_name": "mcp-rename" }))
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_bus",
            json!({ "id": "master", "gain": 1.0, "sidechain": { "enabled": true } }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_bus",
            json!({
                "id": "sfx",
                "gain": 0.9,
                "send_target": "master",
                "send_gain": 1.0,
                "sidechain": { "enabled": true }
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_leaf_sound",
            json!({
                "id": "step_tail",
                "bus_id": "sfx",
                "source_path": "audio/step_tail.wav",
                "bank_id": "core"
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_leaf_sound",
            json!({
                "id": "step",
                "bus_id": "sfx",
                "source_path": "audio/step.wav",
                "bank_id": "core",
                "ducking": { "target": ["sfx", "master"], "intensity": 1.0 },
                "tail": "step_tail"
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_snapshot_bus_override",
            json!({
                "snapshot_id": "paused",
                "bus_id": "sfx",
                "gain": 0.35,
                "sends": { "master": 0.5 }
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "play_step",
                "action_type": "load_bank",
                "target": "core"
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "play_step",
                "action_type": "play",
                "target": "step"
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "play_step",
                "action_type": "set_mixer_state",
                "snapshot_name": "paused"
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "entry_evt",
                "action_type": "trigger_event",
                "target": "play_step"
            }),
        )
        .unwrap();

    // 1. Rename all 5 domains via call_tool
    let r_bus = dispatcher
        .call_tool("rename_bus", json!({ "old_id": "sfx", "new_id": "fx" }))
        .unwrap();
    assert_eq!(r_bus["entity_type"], json!("bus"));
    assert_eq!(r_bus["changed"], json!(true));
    assert_eq!(r_bus["updated_references"], json!(4));

    let r_sound = dispatcher
        .call_tool(
            "rename_sound",
            json!({ "old_id": "step", "new_id": "footstep_sfx" }),
        )
        .unwrap();
    assert_eq!(r_sound["entity_type"], json!("sound"));
    assert_eq!(r_sound["changed"], json!(true));
    assert_eq!(r_sound["updated_references"], json!(2));

    let r_bank = dispatcher
        .call_tool(
            "rename_bank",
            json!({ "old_id": "core", "new_id": "gameplay" }),
        )
        .unwrap();
    assert_eq!(r_bank["entity_type"], json!("bank"));
    assert_eq!(r_bank["changed"], json!(true));
    assert_eq!(r_bank["updated_references"], json!(1));

    let r_snap = dispatcher
        .call_tool(
            "rename_snapshot",
            json!({ "old_id": "paused", "new_id": "pause_mix" }),
        )
        .unwrap();
    assert_eq!(r_snap["entity_type"], json!("snapshot"));
    assert_eq!(r_snap["changed"], json!(true));
    assert_eq!(r_snap["updated_references"], json!(1));

    let r_evt = dispatcher
        .call_tool(
            "rename_event",
            json!({ "old_id": "play_step", "new_id": "trigger_step" }),
        )
        .unwrap();
    assert_eq!(r_evt["entity_type"], json!("event"));
    assert_eq!(r_evt["changed"], json!(true));
    assert_eq!(r_evt["updated_references"], json!(1));

    let diag = dispatcher
        .call_tool("preflight_diagnostics", json!({}))
        .unwrap();
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));

    // 2. Undo + no-op preserves redo stack + redo
    dispatcher.call_tool("undo", json!({})).unwrap();
    let noop = dispatcher
        .call_tool("rename_bus", json!({ "old_id": "fx", "new_id": "fx" }))
        .unwrap();
    assert_eq!(noop["changed"], json!(false));
    assert_eq!(noop["history"]["can_redo"], json!(true));
    dispatcher.call_tool("redo", json!({})).unwrap();

    // 3. Collision returns EntityAlreadyExists
    assert_matches!(
        dispatcher.call_tool("rename_bus", json!({ "old_id": "fx", "new_id": "master" })),
        Err(McpToolError::Operation(
            OperationError::EntityAlreadyExists { .. }
        ))
    );

    // 4. Verify McpAdapter parity for all 5 rename methods
    let mut adapter = dispatcher.adapter();
    let adapter_out = adapter
        .rename_event("trigger_step", "play_step_v2")
        .unwrap();
    assert!(adapter_out.changed);
    assert_eq!(adapter_out.updated_references, 1);
    let _ = adapter.rename_snapshot("pause_mix", "pause_v2").unwrap();
    let _ = adapter.rename_bank("gameplay", "gameplay_v2").unwrap();
    let _ = adapter.rename_sound("footstep_sfx", "step_v2").unwrap();
    let _ = adapter.rename_bus("fx", "fx_v2").unwrap();
}

#[test]
fn container_and_layered_mcp_dispatcher_parity_with_rename_and_undo_redo() {
    let ws = TempDirGuard::new("composite-parity");
    for stem in ["step_a", "step_b", "step_c", "thud"] {
        write_pcm_wav(&ws.path.join(format!("wavs/{stem}.wav")), 24_000, 1, 48_000);
    }

    let mut dispatcher = McpToolDispatcher::new(&ws.path).unwrap();
    dispatcher
        .call_tool("create_project", json!({ "project_name": "comp-parity" }))
        .unwrap();
    dispatcher
        .call_tool("upsert_bus", json!({ "id": "master", "gain": 1.0 }))
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_bus",
            json!({ "id": "sfx", "gain": 0.9, "send_target": "master", "send_gain": 1.0 }),
        )
        .unwrap();

    for stem in ["step_a", "step_b", "step_c", "thud"] {
        dispatcher
            .call_tool(
                "upsert_leaf_sound",
                json!({
                    "id": stem,
                    "bus_id": "sfx",
                    "source_path": format!("wavs/{stem}.wav"),
                    "bank_id": "core"
                }),
            )
            .unwrap();
    }

    dispatcher
        .call_tool(
            "upsert_container_sound",
            json!({
                "id": "footsteps",
                "bus_id": null,
                "mode": "random_no_repeat",
                "sources": [
                    "step_a",
                    { "id": "step_b", "weight": 2.0 },
                    "step_c"
                ]
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_layered_sound",
            json!({
                "id": "heavy_hit",
                "bus_id": "sfx",
                "bank_id": "core",
                "layers": [
                    { "src": "step_a", "delay": 0.0, "volume": 1.0, "rate": 1.0 },
                    { "src": "thud", "delay": 10.0, "volume": 1.0, "rate": 0.95 }
                ]
            }),
        )
        .unwrap();

    // Rename referenced leaf sound and bus, then undo/redo.
    let r_sound = dispatcher
        .call_tool(
            "rename_sound",
            json!({ "old_id": "step_a", "new_id": "step_alpha" }),
        )
        .unwrap();
    assert_eq!(r_sound["changed"], json!(true));
    assert_eq!(r_sound["updated_references"], json!(3));

    let r_bus = dispatcher
        .call_tool(
            "rename_bus",
            json!({ "old_id": "sfx", "new_id": "combat_sfx" }),
        )
        .unwrap();
    assert_eq!(r_bus["changed"], json!(true));
    assert_eq!(r_bus["updated_references"], json!(5));

    dispatcher.call_tool("undo", json!({})).unwrap();
    dispatcher.call_tool("redo", json!({})).unwrap();

    let diag = dispatcher
        .call_tool("preflight_diagnostics", json!({}))
        .unwrap();
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));

    let mcp_out = ws.path.join("out-mcp");
    dispatcher
        .call_tool("export_wav_package", json!({ "output_dir": "out-mcp" }))
        .unwrap();

    // Mirror exact sequence via direct StudioCore calls.
    let mut core = StudioCore::new();
    core.create_project("comp-parity");
    core.set_project_dir(&ws.path);
    core.upsert_bus_from_input(BusUpsertInput {
        id: "master".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.9,
        send_target: Some("master".to_string()),
        send_gain: Some(1.0),
        filter: None,
        sidechain: None,
    })
    .unwrap();
    for stem in ["step_a", "step_b", "step_c", "thud"] {
        core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: stem.to_string(),
            bus_id: "sfx".to_string(),
            asset_stem: None,
            source_path: Some(format!("wavs/{stem}.wav")),
            bank_id: Some("core".to_string()),
            manifest_priority_high: false,
            is_loop: false,
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            voice_priority: None,
            voice_virtualization: None,
            chunk_is_looping: false,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
        })
        .unwrap();
    }
    core.upsert_container_sound_from_input(ContainerSoundUpsertInput {
        id: "footsteps".to_string(),
        bus_id: None,
        mode: ContainerMode::RandomNoRepeat,
        sources: vec![
            ContainerSourceItem::SoundId("step_a".to_string()),
            ContainerSourceItem::Weighted {
                id: "step_b".to_string(),
                weight: 2.0,
            },
            ContainerSourceItem::SoundId("step_c".to_string()),
        ],
        volume_range: None,
        pitch_range: None,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();
    core.upsert_layered_sound_from_input(LayeredSoundUpsertInput {
        id: "heavy_hit".to_string(),
        bus_id: "sfx".to_string(),
        bank_id: Some("core".to_string()),
        layers: vec![
            LayerConfig::new("step_a", 0.0, 1.0, 1.0),
            LayerConfig::new("thud", 10.0, 1.0, 0.95),
        ],
        ducking: None,
    })
    .unwrap();
    core.rename_sound("step_a", "step_alpha").unwrap();
    core.rename_bus("sfx", "combat_sfx").unwrap();
    core.undo().unwrap();
    core.redo().unwrap();

    let direct_out = ws.path.join("out-direct");
    core.export_wav_package(&direct_out).unwrap();

    assert_eq!(
        collect_relative_files(&mcp_out),
        collect_relative_files(&direct_out)
    );
    assert_eq!(
        dispatcher.core().save_project_to_string().unwrap(),
        core.save_project_to_string().unwrap()
    );
}

#[test]
fn switch_and_scatterer_tools_author_refactor_undo_redo_and_match_direct_core_byte_for_byte() {
    let ws = TempDirGuard::new("switch-scatterer-parity");
    for stem in ["wood_step", "stone_step", "bird_chirp", "bird_tail"] {
        write_pcm_wav(&ws.path.join(format!("wavs/{stem}.wav")), 2400, 1, 48_000);
    }

    let mut dispatcher = McpToolDispatcher::new(&ws.path).unwrap();
    dispatcher
        .call_tool("create_project", json!({ "project_name": "sw-sct-parity" }))
        .unwrap();
    dispatcher
        .call_tool("upsert_bus", json!({ "id": "master", "gain": 1.0 }))
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_bus",
            json!({
                "id": "sfx",
                "gain": 0.9,
                "send_target": "master",
                "send_gain": 1.0
            }),
        )
        .unwrap();

    for stem in ["wood_step", "stone_step", "bird_chirp", "bird_tail"] {
        dispatcher
            .call_tool(
                "upsert_leaf_sound",
                json!({
                    "id": stem,
                    "bus_id": "sfx",
                    "source_path": format!("wavs/{stem}.wav"),
                    "bank_id": "core"
                }),
            )
            .unwrap();
    }

    dispatcher
        .call_tool(
            "upsert_switch_sound",
            json!({
                "id": "footstep_switch",
                "bus_id": "sfx",
                "switch_group": "surface",
                "switches": { "0": "wood_step", "1": "stone_step" },
                "default_switch": "wood_step",
                "hysteresis": 0.1
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_scatterer_sound",
            json!({
                "id": "ambient_birds",
                "sources": ["bird_chirp", { "id": "wood_step", "weight": 2.0 }],
                "spawn_rate": [150.0, 450.0],
                "scatter_distance": [2.0, 12.0],
                "max_polyphony": 4,
                "tail": "bird_tail"
            }),
        )
        .unwrap();

    // Reject bus_id on upsert_scatterer_sound (deny_unknown_fields).
    let forbidden_bus_err = dispatcher
        .call_tool(
            "upsert_scatterer_sound",
            json!({
                "id": "bad_sct",
                "bus_id": "sfx",
                "sources": ["bird_chirp"],
                "spawn_rate": [100.0, 200.0]
            }),
        )
        .unwrap_err();
    assert_matches!(forbidden_bus_err, McpToolError::InvalidArguments { .. });

    // Safe Rename + Undo/Redo.
    let r_sound = dispatcher
        .call_tool(
            "rename_sound",
            json!({ "old_id": "wood_step", "new_id": "oak_step" }),
        )
        .unwrap();
    assert_eq!(r_sound["changed"], json!(true));
    assert_eq!(r_sound["updated_references"], json!(4));

    let r_bus = dispatcher
        .call_tool(
            "rename_bus",
            json!({ "old_id": "sfx", "new_id": "combat_sfx" }),
        )
        .unwrap();
    assert_eq!(r_bus["changed"], json!(true));
    assert_eq!(r_bus["updated_references"], json!(5));

    dispatcher.call_tool("undo", json!({})).unwrap();
    dispatcher.call_tool("redo", json!({})).unwrap();

    let diag = dispatcher
        .call_tool("preflight_diagnostics", json!({}))
        .unwrap();
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));

    let mcp_out = ws.path.join("out-mcp");
    dispatcher
        .call_tool("export_wav_package", json!({ "output_dir": "out-mcp" }))
        .unwrap();

    // Mirror exact sequence via direct StudioCore calls.
    let mut core = StudioCore::new();
    core.create_project("sw-sct-parity");
    core.set_project_dir(&ws.path);
    core.upsert_bus_from_input(BusUpsertInput {
        id: "master".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.9,
        send_target: Some("master".to_string()),
        send_gain: Some(1.0),
        filter: None,
        sidechain: None,
    })
    .unwrap();
    for stem in ["wood_step", "stone_step", "bird_chirp", "bird_tail"] {
        core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: stem.to_string(),
            bus_id: "sfx".to_string(),
            asset_stem: None,
            source_path: Some(format!("wavs/{stem}.wav")),
            bank_id: Some("core".to_string()),
            manifest_priority_high: false,
            is_loop: false,
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            voice_priority: None,
            voice_virtualization: None,
            chunk_is_looping: false,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
        })
        .unwrap();
    }
    core.upsert_switch_sound_from_input(SwitchSoundUpsertInput {
        id: "footstep_switch".to_string(),
        bus_id: Some("sfx".to_string()),
        switch_group: "surface".to_string(),
        switches: BTreeMap::from([
            ("0".to_string(), "wood_step".to_string()),
            ("1".to_string(), "stone_step".to_string()),
        ]),
        default_switch: Some("wood_step".to_string()),
        hysteresis: Some(0.1),
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();
    core.upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
        id: "ambient_birds".to_string(),
        sources: vec![
            ContainerSourceItem::SoundId("bird_chirp".to_string()),
            ContainerSourceItem::Weighted {
                id: "wood_step".to_string(),
                weight: 2.0,
            },
        ],
        spawn_rate: [150.0, 450.0],
        scatter_distance: Some([2.0, 12.0]),
        max_polyphony: Some(4),
        sync: None,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: Some("bird_tail".to_string()),
    })
    .unwrap();
    core.rename_sound("wood_step", "oak_step").unwrap();
    core.rename_bus("sfx", "combat_sfx").unwrap();
    core.undo().unwrap();
    core.redo().unwrap();

    let direct_out = ws.path.join("out-direct");
    core.export_wav_package(&direct_out).unwrap();

    assert_eq!(
        collect_relative_files(&mcp_out),
        collect_relative_files(&direct_out)
    );
    assert_eq!(
        dispatcher.core().save_project_to_string().unwrap(),
        core.save_project_to_string().unwrap()
    );
}

#[test]
fn dispatcher_m7_1a_rtpc_set_rtpc_condition_rename_undo_redo_and_export_parity() {
    let ws = TempDirGuard::new("m7-1a-rtpc");
    write_pcm_wav(&ws.path.join("audio/wood.wav"), 4800, 1, 48_000);
    write_pcm_wav(&ws.path.join("audio/stone.wav"), 4800, 1, 48_000);

    let mut dispatcher = McpToolDispatcher::new(&ws.path).unwrap();
    dispatcher
        .call_tool("create_project", json!({ "project_name": "m7-1a-parity" }))
        .unwrap();
    dispatcher
        .call_tool("upsert_bus", json!({ "id": "sfx", "gain": 1.0 }))
        .unwrap();
    for (id, file) in [
        ("wood_step", "audio/wood.wav"),
        ("stone_step", "audio/stone.wav"),
    ] {
        dispatcher
            .call_tool(
                "upsert_leaf_sound",
                json!({
                    "id": id,
                    "bus_id": "sfx",
                    "source_path": file,
                    "bank_id": "foley"
                }),
            )
            .unwrap();
    }
    dispatcher
        .call_tool(
            "upsert_rtpc_param",
            json!({
                "id": "surface",
                "default_value": 0.0,
                "attack": 0.0,
                "release": 0.0
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_rtpc_param",
            json!({
                "id": "unused_param",
                "default_value": 1.0
            }),
        )
        .unwrap();
    dispatcher
        .call_tool("remove_rtpc_param", json!({ "id": "unused_param" }))
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_switch_sound",
            json!({
                "id": "footstep_sw",
                "switch_group": "surface",
                "switches": { "0": "wood_step", "1": "stone_step" }
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "step_evt",
                "action_type": "set_rtpc",
                "param": "surface",
                "value": 1.0
            }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "step_evt",
                "action_type": "play",
                "target": "footstep_sw",
                "condition": {
                    "param": "surface",
                    "operator": ">=",
                    "value": 0.5,
                    "hysteresis": 0.1
                }
            }),
        )
        .unwrap();

    let rename = dispatcher
        .call_tool(
            "rename_rtpc",
            json!({ "old_id": "surface", "new_id": "ground_type" }),
        )
        .unwrap();
    assert_eq!(rename["updated_references"], 3);
    assert_eq!(
        rename["updated_locations"],
        json!([
            "sounds.footstep_sw.switch.switch_group",
            "events.step_evt.actions[0].param",
            "events.step_evt.actions[1].condition.param"
        ])
    );
    dispatcher.call_tool("undo", json!({})).unwrap();
    dispatcher.call_tool("redo", json!({})).unwrap();

    // Verify clean preflight and TS barrel export with GameParamIds.
    let preflight = dispatcher
        .call_tool("preflight_diagnostics", json!({}))
        .unwrap();
    assert_eq!(preflight["is_valid"], true);
    assert_eq!(preflight["error_count"], 0);
    assert_eq!(preflight["warning_count"], 0);

    dispatcher
        .call_tool(
            "update_export_config",
            json!({
                "packaging_mode": "es_type_script_barrel",
                "asset_base_url": "assets",
                "emit_registry_augmentation": true
            }),
        )
        .unwrap();
    let mcp_out = ws.path.join("out-mcp");
    dispatcher
        .call_tool("export_wav_package", json!({ "output_dir": "out-mcp" }))
        .unwrap();
    assert!(mcp_out.join("RTPCManifest.ts").is_file());
    let index_ts = fs::read_to_string(mcp_out.join("index.ts")).unwrap();
    assert!(index_ts.contains("GameParamIds: keyof typeof RTPCManifest;"));
    assert!(index_ts.contains("export { default as RTPCManifest } from './RTPCManifest.js';"));

    // Mirror via StudioCore and assert byte-for-byte parity.
    let mut core = StudioCore::new();
    core.create_project("m7-1a-parity");
    core.set_project_dir(&ws.path);
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    for (id, file) in [
        ("wood_step", "audio/wood.wav"),
        ("stone_step", "audio/stone.wav"),
    ] {
        core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: id.to_string(),
            bus_id: "sfx".to_string(),
            asset_stem: None,
            source_path: Some(file.to_string()),
            bank_id: Some("foley".to_string()),
            manifest_priority_high: false,
            is_loop: false,
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            voice_priority: None,
            voice_virtualization: None,
            chunk_is_looping: false,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
        })
        .unwrap();
    }
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "surface".to_string(),
        default_value: Some(0.0),
        attack: Some(0.0),
        release: Some(0.0),
    })
    .unwrap();
    core.upsert_switch_sound_from_input(SwitchSoundUpsertInput {
        id: "footstep_sw".to_string(),
        bus_id: None,
        switch_group: "surface".to_string(),
        switches: BTreeMap::from([
            ("0".to_string(), "wood_step".to_string()),
            ("1".to_string(), "stone_step".to_string()),
        ]),
        default_switch: None,
        hysteresis: None,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "step_evt".to_string(),
        action_type: "set_rtpc".to_string(),
        param: Some("surface".to_string()),
        value: Some(1.0),
        ..EventActionInput::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "step_evt".to_string(),
        action_type: "play".to_string(),
        target: "footstep_sw".to_string(),
        condition: Some(EventActionCondition::new(
            "surface",
            ConditionOperator::Gte,
            0.5,
            Some(0.1),
        )),
        ..EventActionInput::default()
    })
    .unwrap();
    core.rename_rtpc("surface", "ground_type").unwrap();
    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::EsTypeScriptBarrel,
        asset_base_url: "assets".to_string(),
        emit_bank_id: false,
        emit_cli_handoff: false,
        emit_registry_augmentation: true,
        export_output_dir: None,
        ram_quota_mb: None,
        global_voice_limit: None,
        seed: None,
    })
    .unwrap();

    let direct_out = ws.path.join("out-direct");
    core.export_wav_package(&direct_out).unwrap();

    assert_eq!(
        collect_relative_files(&mcp_out),
        collect_relative_files(&direct_out)
    );
    assert_eq!(
        dispatcher.core().save_project_to_string().unwrap(),
        core.save_project_to_string().unwrap()
    );
}

#[test]
fn dispatcher_m7_2_inline_rtpc_bindings_7site_rename_bus_rename_and_export_parity() {
    use studio_core::operations::{
        RtpcBinding, RtpcCurve, RtpcCurvePresetType, RtpcPoint2D, RtpcTargetProperty,
    };

    let ws = TempDirGuard::new("m7-2-rtpc");
    let wav_path = ws.path.join("step.wav");
    write_pcm_wav(&wav_path, 4800, 1, 48_000);

    let mut d = McpToolDispatcher::new(&ws.path).unwrap();
    d.call_tool("create_project", json!({ "project_name": "m7-2-mcp" }))
        .unwrap();
    d.call_tool(
        "upsert_rtpc_param",
        json!({ "id": "energy", "default_value": 0.5, "attack": 10.0, "release": 20.0 }),
    )
    .unwrap();
    d.call_tool("upsert_bus", json!({ "id": "master", "gain": 1.0 }))
        .unwrap();
    d.call_tool(
        "upsert_bus",
        json!({ "id": "sfx", "gain": 1.0, "send_target": "reverb_aux", "send_gain": 0.5 }),
    )
    .unwrap();
    d.call_tool("upsert_bus", json!({ "id": "reverb_aux", "gain": 1.0 }))
        .unwrap();
    d.call_tool(
        "upsert_leaf_sound",
        json!({
            "id": "step",
            "bus_id": "sfx",
            "source_path": "step.wav",
            "bank_id": "core",
            "has_panner": true
        }),
    )
    .unwrap();
    d.call_tool(
        "upsert_layered_sound",
        json!({
            "id": "step_lyr",
            "bus_id": "sfx",
            "bank_id": "core",
            "layers": [{ "src": "step", "delay": 0.0, "volume": 1.0, "rate": 1.0 }]
        }),
    )
    .unwrap();
    d.call_tool(
        "upsert_switch_sound",
        json!({
            "id": "step_sw",
            "switch_group": "energy",
            "switches": { "0": "step" }
        }),
    )
    .unwrap();
    d.call_tool(
        "upsert_snapshot_bus_gain",
        json!({ "snapshot_id": "combat", "bus_id": "sfx", "gain": 1.0 }),
    )
    .unwrap();
    d.call_tool(
        "append_event_action",
        json!({
            "event_id": "evt",
            "action_type": "set_rtpc",
            "param": "energy",
            "value": 1.0,
            "condition": { "param": "energy", "operator": ">=", "value": 0.25 }
        }),
    )
    .unwrap();

    // Layered sound inline RTPC is rejected.
    let err = d
        .call_tool(
            "upsert_sound_rtpc_binding",
            json!({
                "sound_id": "step_lyr",
                "target": "gain",
                "binding": {
                    "gameParam": "energy",
                    "curve": { "type": "linear", "minX": 0.0, "maxX": 1.0, "minY": 0.0, "maxY": 1.0 }
                }
            }),
        )
        .unwrap_err();
    assert_matches!(
        err,
        McpToolError::Operation(OperationError::ValidationFailed(_))
    );

    // Add inline RTPC bindings across bus, snapshot bus, and sound.
    d.call_tool(
        "upsert_bus_rtpc_binding",
        json!({
            "bus_id": "sfx",
            "target": "gain",
            "binding": {
                "gameParam": "energy",
                "curve": { "type": "linear", "minX": 0.0, "maxX": 1.0, "minY": 0.2, "maxY": 1.0 },
                "smoothing": 30.0
            }
        }),
    )
    .unwrap();
    d.call_tool(
        "upsert_bus_rtpc_binding",
        json!({
            "bus_id": "sfx",
            "target": "sendLevel",
            "binding": {
                "gameParam": "energy",
                "curve": { "type": "exponential", "minX": 0.0, "maxX": 1.0, "minY": 0.0, "maxY": 1.0 },
                "sendTargetBus": "reverb_aux"
            }
        }),
    )
    .unwrap();
    d.call_tool(
        "upsert_snapshot_bus_rtpc_binding",
        json!({
            "snapshot_id": "combat",
            "bus_id": "sfx",
            "target": "filterFrequency",
            "binding": {
                "gameParam": "energy",
                "curve": [{ "x": 0.0, "y": 400.0 }, { "x": 1.0, "y": 3200.0 }]
            }
        }),
    )
    .unwrap();
    d.call_tool(
        "upsert_sound_rtpc_binding",
        json!({
            "sound_id": "step",
            "target": "pan",
            "binding": {
                "gameParam": "energy",
                "curve": { "type": "s-curve", "minX": 0.0, "maxX": 1.0, "minY": -0.5, "maxY": 0.5 }
            }
        }),
    )
    .unwrap();

    let renamed = d
        .call_tool(
            "rename_rtpc",
            json!({ "old_id": "energy", "new_id": "tension" }),
        )
        .unwrap();
    assert_eq!(renamed["updated_references"], json!(7));

    let bus_renamed = d
        .call_tool(
            "rename_bus",
            json!({ "old_id": "reverb_aux", "new_id": "verb" }),
        )
        .unwrap();
    assert!(
        bus_renamed["updated_locations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "buses.sfx.rtpc.sendLevel.sendTargetBus")
    );

    // Add & remove round-trip + Undo/Redo.
    d.call_tool(
        "upsert_sound_rtpc_binding",
        json!({
            "sound_id": "step",
            "target": "pitch",
            "binding": {
                "gameParam": "tension",
                "curve": { "type": "logarithmic", "minX": 0.0, "maxX": 1.0, "minY": 0.9, "maxY": 1.1 }
            }
        }),
    )
    .unwrap();
    d.call_tool(
        "remove_sound_rtpc_binding",
        json!({ "sound_id": "step", "target": "pitch" }),
    )
    .unwrap();
    d.call_tool("undo", json!({})).unwrap();
    assert!(
        d.core().project().unwrap().sounds["step"]
            .rtpc
            .contains_key(&RtpcTargetProperty::Pitch)
    );
    d.call_tool("redo", json!({})).unwrap();
    assert!(
        !d.core().project().unwrap().sounds["step"]
            .rtpc
            .contains_key(&RtpcTargetProperty::Pitch)
    );

    let mcp_out = ws.path.join("out-mcp");
    d.call_tool(
        "update_export_config",
        json!({
            "packaging_mode": "combined_json",
            "asset_base_url": "assets"
        }),
    )
    .unwrap();
    d.call_tool("export_wav_package", json!({ "output_dir": "out-mcp" }))
        .unwrap();

    // Equivalent StudioCore authoring produces byte-identical .studio.json and export package.
    let mut core = StudioCore::new();
    core.create_project("m7-2-mcp");
    core.set_project_dir(&ws.path);
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "energy".to_string(),
        default_value: Some(0.5),
        attack: Some(10.0),
        release: Some(20.0),
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "master".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 1.0,
        send_target: Some("reverb_aux".to_string()),
        send_gain: Some(0.5),
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "reverb_aux".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "step".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: None,
        source_path: Some("step.wav".to_string()),
        bank_id: Some("core".to_string()),
        manifest_priority_high: false,
        is_loop: false,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        voice_priority: None,
        voice_virtualization: None,
        chunk_is_looping: false,
        ducking: None,
        tail: None,
        spatial: None,
        has_panner: Some(true),
    })
    .unwrap();
    core.upsert_layered_sound_from_input(LayeredSoundUpsertInput {
        id: "step_lyr".to_string(),
        bus_id: "sfx".to_string(),
        bank_id: Some("core".to_string()),
        layers: vec![LayerConfig::new("step", 0.0, 1.0, 1.0)],
        ducking: None,
    })
    .unwrap();
    core.upsert_switch_sound_from_input(SwitchSoundUpsertInput {
        id: "step_sw".to_string(),
        bus_id: None,
        switch_group: "energy".to_string(),
        switches: BTreeMap::from([("0".to_string(), "step".to_string())]),
        default_switch: None,
        hysteresis: None,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();
    core.upsert_snapshot_bus_gain(SnapshotBusGainInput {
        snapshot_id: "combat".to_string(),
        bus_id: "sfx".to_string(),
        gain: 1.0,
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "evt".to_string(),
        action_type: "set_rtpc".to_string(),
        param: Some("energy".to_string()),
        value: Some(1.0),
        condition: Some(EventActionCondition::new(
            "energy",
            ConditionOperator::Gte,
            0.25,
            None,
        )),
        ..EventActionInput::default()
    })
    .unwrap();
    core.upsert_bus_rtpc_binding(
        "sfx",
        RtpcTargetProperty::Gain,
        RtpcBinding::new(
            "energy",
            RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.2, 1.0),
        )
        .with_smoothing(30.0),
    )
    .unwrap();
    core.upsert_bus_rtpc_binding(
        "sfx",
        RtpcTargetProperty::SendLevel,
        RtpcBinding::new(
            "energy",
            RtpcCurve::preset(RtpcCurvePresetType::Exponential, 0.0, 1.0, 0.0, 1.0),
        )
        .with_send_target_bus("reverb_aux"),
    )
    .unwrap();
    core.upsert_snapshot_bus_rtpc_binding(
        "combat",
        "sfx",
        RtpcTargetProperty::FilterFrequency,
        RtpcBinding::new(
            "energy",
            RtpcCurve::points(vec![
                RtpcPoint2D::new(0.0, 400.0),
                RtpcPoint2D::new(1.0, 3200.0),
            ]),
        ),
    )
    .unwrap();
    core.upsert_sound_rtpc_binding(
        "step",
        RtpcTargetProperty::Pan,
        RtpcBinding::new(
            "energy",
            RtpcCurve::preset(RtpcCurvePresetType::SCurve, 0.0, 1.0, -0.5, 0.5),
        ),
    )
    .unwrap();
    core.rename_rtpc("energy", "tension").unwrap();
    core.rename_bus("reverb_aux", "verb").unwrap();

    let direct_out = ws.path.join("out-direct");
    core.export_wav_package(&direct_out).unwrap();

    assert_eq!(
        collect_relative_files(&mcp_out),
        collect_relative_files(&direct_out)
    );
    assert_eq!(
        d.core().save_project_to_string().unwrap(),
        core.save_project_to_string().unwrap()
    );
}

#[test]
fn m8_1a_smart_loop_scatterer_sync_sequencer_and_boundary_checks() {
    let ws = TempDirGuard::new("m8-1a-dispatcher");
    write_pcm_wav(&ws.path.join("audio/loop_bed.wav"), 88_200, 2, 44_100);
    write_pcm_wav(&ws.path.join("audio/sparkle.wav"), 44_100, 1, 44_100);

    let mut d = McpToolDispatcher::new(&ws.path).unwrap();
    d.call_tool("create_project", json!({ "project_name": "m8-1a-mcp" }))
        .unwrap();
    d.call_tool("upsert_bus", json!({ "id": "music", "gain": 1.0 }))
        .unwrap();
    d.call_tool("upsert_rtpc_param", json!({ "id": "tension" }))
        .unwrap();

    // WorkspaceBoundary rejects out-of-workspace source_path on upsert_smart_loop_sound.
    let escape = d
        .call_tool(
            "upsert_smart_loop_sound",
            json!({
                "id": "escape_sl",
                "bus_id": "music",
                "source_path": "../escape.wav",
                "regions": { "a": [0, 100] }
            }),
        )
        .unwrap_err();
    assert_matches!(escape, McpToolError::PathOutsideWorkspace { .. });

    // Invalid sequencer.ppqn rejected at deserialization.
    let bad_ppqn = d
        .call_tool("set_sequencer_config", json!({ "ppqn": 123 }))
        .unwrap_err();
    assert_matches!(bad_ppqn, McpToolError::InvalidArguments { .. });

    d.call_tool(
        "upsert_leaf_sound",
        json!({
            "id": "sparkle",
            "bus_id": "music",
            "source_path": "audio/sparkle.wav",
            "bank_id": "core"
        }),
    )
    .unwrap();
    d.call_tool(
        "upsert_smart_loop_sound",
        json!({
            "id": "loop_bed",
            "bus_id": "music",
            "source_path": "audio/loop_bed.wav",
            "bank_id": "core",
            "regions": {
                "explore": [0, 44100],
                "combat": [44100, 88200, 100.0, 200.0]
            },
            "bpm": 120.0,
            "beats_per_bar": 4.0,
            "crossfade": 120.0,
            "magnets": [{
                "region": "explore",
                "targetRegion": "combat",
                "condition": { "param": "tension", "operator": ">=", "value": 0.6 },
                "quantize": "NextBar",
                "offsetMode": "Relative"
            }]
        }),
    )
    .unwrap();
    d.call_tool(
        "upsert_scatterer_sound",
        json!({
            "id": "sparkles",
            "sources": ["sparkle"],
            "spawn_rate": [200.0, 600.0],
            "sync": {
                "quantize": { "type": "NextGridDivision", "division": "1/8" },
                "referenceTrackId": "loop_bed"
            }
        }),
    )
    .unwrap();
    d.call_tool("set_sequencer_config", json!({ "ppqn": 480 }))
        .unwrap();

    let renamed = d
        .call_tool(
            "rename_smart_loop_region",
            json!({
                "sound_id": "loop_bed",
                "old_region_id": "combat",
                "new_region_id": "battle"
            }),
        )
        .unwrap();
    assert_eq!(renamed["changed"], json!(true));
    assert_eq!(renamed["sound_id"], json!("loop_bed"));
    assert_eq!(renamed["updated_references"], json!(1));

    let diag = d.call_tool("preflight_diagnostics", json!({})).unwrap();
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));

    let out_dir = ws.path.join("out");
    d.call_tool("export_wav_package", json!({ "output_dir": "out" }))
        .unwrap();
    let cfg: Value =
        serde_json::from_str(&fs::read_to_string(out_dir.join("scenegrid.config.json")).unwrap())
            .unwrap();
    assert_eq!(cfg["sequencer"], json!({ "ppqn": 480 }));
    assert_eq!(
        cfg["soundMap"]["loop_bed"]["smartLoop"]["regions"]["explore"],
        json!([0, 44100, 0.0, 0.0])
    );
    assert_eq!(
        cfg["soundMap"]["loop_bed"]["smartLoop"]["regions"]["battle"],
        json!([44100, 88200, 100.0, 200.0])
    );

    d.call_tool("clear_sequencer_config", json!({})).unwrap();
    let snap = d.call_tool("get_project_snapshot", json!({})).unwrap();
    assert!(snap.get("sequencer").is_none());
}

#[test]
fn m8_2a_music_fsm_music_actions_transition_regions_and_rejects_grid() {
    let ws = TempDirGuard::new("m8-2a");
    write_pcm_wav(&ws.path.join("score.wav"), 88_200, 2, 44_100);
    write_pcm_wav(&ws.path.join("sting.wav"), 22_050, 1, 44_100);

    let mut d = McpToolDispatcher::new(&ws.path).unwrap();
    d.call_tool("create_project", json!({ "project_name": "m8-2a-mcp" }))
        .unwrap();
    d.call_tool("upsert_bus", json!({ "id": "master", "gain": 1.0 }))
        .unwrap();
    d.call_tool(
        "upsert_rtpc_param",
        json!({ "id": "tension", "default_value": 0.0, "attack": 50.0, "release": 150.0 }),
    )
    .unwrap();
    d.call_tool(
        "upsert_leaf_sound",
        json!({
            "id": "sting",
            "bus_id": "master",
            "source_path": "sting.wav",
            "bank_id": "music_bank"
        }),
    )
    .unwrap();
    d.call_tool(
        "upsert_smart_loop_sound",
        json!({
            "id": "score",
            "bus_id": "master",
            "source_path": "score.wav",
            "bank_id": "music_bank",
            "bpm": 120.0,
            "beats_per_bar": 4.0,
            "regions": {
                "explore": { "start_sample": 0, "end_sample": 44100, "is_transition": false },
                "bridge": { "start_sample": 22050, "end_sample": 44100, "is_transition": true },
                "combat": { "start_sample": 44100, "end_sample": 88200, "is_transition": false }
            }
        }),
    )
    .unwrap();
    d.call_tool(
        "set_music_fsm",
        json!({
            "initialState": "explore",
            "globalEdges": [],
            "states": {
                "explore": {
                    "soundId": "score",
                    "sequencerRegion": "explore",
                    "edges": [{
                        "targetState": "combat",
                        "conditions": [{ "param": "tension", "operator": ">=", "value": 0.7 }],
                        "syncRule": "NextBar",
                        "interruptable": true,
                        "transitionRegionName": "bridge",
                        "stingerId": "sting"
                    }]
                },
                "combat": {
                    "soundId": "score",
                    "sequencerRegion": "combat",
                    "edges": []
                }
            }
        }),
    )
    .unwrap();
    d.call_tool(
        "append_event_action",
        json!({
            "event_id": "ev_start",
            "action_type": "start_loop",
            "target": "score",
            "start_region": "explore"
        }),
    )
    .unwrap();
    d.call_tool(
        "append_event_action",
        json!({
            "event_id": "ev_stop",
            "action_type": "stop_loop",
            "target": "score"
        }),
    )
    .unwrap();
    d.call_tool(
        "append_event_action",
        json!({
            "event_id": "ev_trans",
            "action_type": "music_transition",
            "target": "score",
            "target_region": "combat",
            "transition_region_name": "bridge",
            "transition_options": {
                "quantize": "NextBar",
                "interruptable": true
            }
        }),
    )
    .unwrap();
    d.call_tool(
        "append_event_action",
        json!({
            "event_id": "ev_sting",
            "action_type": "play_stinger",
            "target": "sting",
            "quantize": "Immediate",
            "reference_track_id": "score"
        }),
    )
    .unwrap();

    // Runtime-only options.grid MUST be rejected by MCP dispatcher.
    let grid_err = d
        .call_tool(
            "append_event_action",
            json!({
                "event_id": "ev_bad",
                "action_type": "music_transition",
                "target": "score",
                "target_region": "combat",
                "transition_options": {
                    "grid": { "ppqn": 960, "beatsPerBar": 4 }
                }
            }),
        )
        .unwrap_err();
    std::assert_matches!(grid_err, McpToolError::InvalidArguments { .. });

    let renamed = d
        .call_tool(
            "rename_music_state",
            json!({ "old_id": "combat", "new_id": "battle" }),
        )
        .unwrap();
    assert_eq!(renamed["changed"], json!(true));
    assert_eq!(renamed["entity_type"], json!("music_state"));

    let diag = d.call_tool("preflight_diagnostics", json!({})).unwrap();
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));

    d.call_tool("clear_music_fsm", json!({})).unwrap();
    let snap = d.call_tool("get_project_snapshot", json!({})).unwrap();
    assert!(snap.get("music_fsm").is_none());
    assert_eq!(snap["summary"]["has_music_fsm"], json!(false));
}
