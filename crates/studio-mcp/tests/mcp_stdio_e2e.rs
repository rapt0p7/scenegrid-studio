//! Real-process end-to-end tests spawning the compiled `studio-mcp` binary over OS
//! `stdin`/`stdout`/`stderr` pipes, verifying M1–M3 authoring, undo/redo, workspace
//! containment, CLI error handling, and byte-for-byte parity with direct `StudioCore`.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use studio_core::StudioCore;
use studio_core::operations::{
    BankUpsertInput, BiquadFilterType, BusFilterConfig, BusSidechainConfig, BusUpsertInput,
    DuckingTarget, EventActionInput, ExportConfigUpdate, LeafSoundUpsertInput, PackagingModeOption,
    ProjectMetadataUpdate, SnapshotBusOverrideInput, SnapshotFilterOverride, SnapshotSendOverride,
    SoundDuckingConfig, SpatialConfig, SpatialDistanceModel, SpatialPanningModel, SpatialSetting,
    WavAssetUpsertInput,
};
use studio_mcp::{SERVER_NAME, SERVER_VERSION};

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let seq = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "scenegrid-mcp-e2e-{label}-{}-{nanos}-{seq}",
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

struct McpChildSession {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    stderr: ChildStderr,
}

impl McpChildSession {
    fn spawn(workspace_dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_studio-mcp"))
            .arg("--workspace")
            .arg(workspace_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("failed to spawn studio-mcp binary");

        let stdin = child.stdin.take().expect("child stdin must be piped");
        let stdout = BufReader::new(child.stdout.take().expect("child stdout must be piped"));
        let stderr = child.stderr.take().expect("child stderr must be piped");

        Self {
            child,
            stdin: Some(stdin),
            stdout,
            stderr,
        }
    }

    fn write_json_line(&mut self, frame: &Value) {
        let line = serde_json::to_string(frame).unwrap();
        let stdin = self.stdin.as_mut().expect("child stdin already closed");
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    }

    fn send_request(&mut self, id: Value, method: &str, params: Option<Value>) -> Value {
        let mut frame = Map::new();
        frame.insert("jsonrpc".to_string(), json!("2.0"));
        frame.insert("id".to_string(), id.clone());
        frame.insert("method".to_string(), json!(method));
        if let Some(params) = params {
            frame.insert("params".to_string(), params);
        }
        self.write_json_line(&Value::Object(frame));

        let mut line = String::new();
        let bytes_read = self.stdout.read_line(&mut line).unwrap();
        assert!(
            bytes_read > 0,
            "studio-mcp closed stdout unexpectedly before responding to '{method}' (id={id})"
        );
        assert!(
            line.ends_with('\n'),
            "stdout JSON-RPC frame must end with newline: {line:?}"
        );
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let resp: Value = serde_json::from_str(trimmed)
            .unwrap_or_else(|err| panic!("non-JSON stdout line ({err}): {trimmed:?}"));
        assert_eq!(resp["jsonrpc"], json!("2.0"));
        assert_eq!(resp["id"], id);
        resp
    }

    fn send_notification(&mut self, method: &str, params: Option<Value>) {
        let mut frame = Map::new();
        frame.insert("jsonrpc".to_string(), json!("2.0"));
        frame.insert("method".to_string(), json!(method));
        if let Some(params) = params {
            frame.insert("params".to_string(), params);
        }
        self.write_json_line(&Value::Object(frame));
    }

    fn call_tool_ok(&mut self, id: i64, name: &str, arguments: Value) -> Value {
        let resp = self.send_request(
            json!(id),
            "tools/call",
            Some(json!({ "name": name, "arguments": arguments })),
        );
        assert!(
            resp.get("error").is_none(),
            "tool '{name}' returned JSON-RPC error: {resp}"
        );
        let result = &resp["result"];
        assert_eq!(
            result["isError"],
            json!(false),
            "tool '{name}' unexpectedly returned isError=true: {result}"
        );
        let content = result["content"].as_array().unwrap();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["type"], json!("text"));
        serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap()
    }

    fn call_tool_err(&mut self, id: i64, name: &str, arguments: Value) -> Value {
        let resp = self.send_request(
            json!(id),
            "tools/call",
            Some(json!({ "name": name, "arguments": arguments })),
        );
        assert!(
            resp.get("error").is_none(),
            "tool '{name}' returned JSON-RPC error instead of isError=true: {resp}"
        );
        let result = &resp["result"];
        assert_eq!(
            result["isError"],
            json!(true),
            "tool '{name}' expected isError=true: {result}"
        );
        let content = result["content"].as_array().unwrap();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["type"], json!("text"));
        serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap()
    }

    fn finish(mut self) -> (ExitStatus, String) {
        drop(self.stdin.take());

        let mut trailing_stdout = Vec::new();
        self.stdout.read_to_end(&mut trailing_stdout).unwrap();
        assert!(
            trailing_stdout.is_empty(),
            "unexpected trailing stdout after EOF: {}",
            String::from_utf8_lossy(&trailing_stdout)
        );

        let mut stderr_bytes = Vec::new();
        self.stderr.read_to_end(&mut stderr_bytes).unwrap();
        let stderr_text = String::from_utf8(stderr_bytes)
            .expect("studio-mcp stderr must be valid UTF-8 on shutdown");

        let status = self.child.wait().unwrap();
        (status, stderr_text)
    }
}

#[test]
fn stdio_e2e_full_m1_to_m3_authoring_undo_redo_and_byte_parity_with_studio_core() {
    let ws_parent = TempDirGuard::new("stdio-parent");
    let ws_mcp = ws_parent.path.join("workspace");
    fs::create_dir_all(&ws_mcp).unwrap();
    let ws_core = TempDirGuard::new("stdio-core");

    for root in [&ws_mcp, &ws_core.path] {
        write_pcm_wav(&root.join("audio/footstep.wav"), 24_000, 1, 48_000);
        write_pcm_wav(&root.join("audio/footstep_tail.wav"), 12_000, 1, 48_000);
        write_pcm_wav(&root.join("audio/bgm_loop.wav"), 48_000, 2, 48_000);
    }

    let mut session = McpChildSession::spawn(&ws_mcp);

    // 1) MCP lifecycle: initialize -> notifications/initialized -> ping -> tools/list
    let init = session.send_request(
        json!(1),
        "initialize",
        Some(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "stdio-e2e", "version": "1.0.0" }
        })),
    );
    assert!(init.get("error").is_none());
    assert_eq!(init["result"]["protocolVersion"], json!("2025-03-26"));
    assert_eq!(
        init["result"]["capabilities"],
        json!({ "tools": { "listChanged": false } })
    );
    assert_eq!(
        init["result"]["serverInfo"],
        json!({ "name": SERVER_NAME, "version": SERVER_VERSION })
    );

    session.send_notification("notifications/initialized", None);

    let ping = session.send_request(json!(2), "ping", None);
    assert!(ping.get("error").is_none());
    assert_eq!(ping["result"], json!({}));

    let tools_list = session.send_request(json!(3), "tools/list", None);
    assert!(tools_list.get("error").is_none());
    let tools = tools_list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 60);
    for tool in tools {
        let obj = tool.as_object().unwrap();
        assert!(
            obj.contains_key("inputSchema"),
            "tool '{}' missing camelCase inputSchema",
            obj["name"]
        );
        assert!(
            !obj.contains_key("input_schema"),
            "tool '{}' leaked snake_case input_schema",
            obj["name"]
        );
    }

    // 2) Author a full M1–M3 project via stdio tools/call
    let mut next_id = 10i64;
    let mut id = || {
        let current = next_id;
        next_id += 1;
        current
    };

    session.call_tool_ok(
        id(),
        "create_project",
        json!({ "project_name": "stdio-e2e-m3" }),
    );
    session.call_tool_ok(
        id(),
        "update_project_metadata",
        json!({
            "project_name": "stdio-e2e-m3",
            "target_console_version": "0.3.0",
            "target_console_commit": "7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5",
            "source_wav_dir": "audio",
            "export_output_dir": "out_combined"
        }),
    );

    // Buses (biquad lowpass, reverb aux, sidechain receiver, multiple sends)
    session.call_tool_ok(
        id(),
        "upsert_bus",
        json!({
            "id": "master",
            "gain": 1.0,
            "sidechain": { "enabled": true }
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_bus",
        json!({
            "id": "reverb_aux",
            "gain": 0.7,
            "send_target": "master",
            "send_gain": 1.0,
            "filter": { "type": "reverb", "reverbTime": 1.8, "reverbDecay": 0.6 }
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_bus",
        json!({
            "id": "sfx",
            "gain": 0.85,
            "send_target": "master",
            "send_gain": 1.0,
            "filter": { "type": "lowpass", "frequency": 3800.0, "Q": 0.75 }
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_bus",
        json!({
            "id": "sfx",
            "gain": 0.85,
            "send_target": "reverb_aux",
            "send_gain": 0.3,
            "filter": { "type": "lowpass", "frequency": 3800.0, "Q": 0.75 }
        }),
    );

    // WAV asset + leaf sounds (ducking, tail, spatial, hasPanner)
    session.call_tool_ok(
        id(),
        "upsert_wav_asset",
        json!({
            "stem": "footstep_tail",
            "source_path": "audio/footstep_tail.wav"
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_leaf_sound",
        json!({
            "id": "footstep_tail",
            "bus_id": "sfx",
            "asset_stem": "footstep_tail",
            "has_panner": true
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_leaf_sound",
        json!({
            "id": "footstep",
            "bus_id": "sfx",
            "source_path": "audio/footstep.wav",
            "manifest_priority_high": true,
            "pitch_var": 0.05,
            "volume_var": 0.1,
            "voice_priority": 8.0,
            "voice_virtualization": "virtualize",
            "ducking": { "target": "master", "intensity": 0.4 },
            "tail": "footstep_tail",
            "spatial": {
                "distance_model": "inverse",
                "panning_model": "HRTF",
                "ref_distance": 1.5,
                "max_distance": 45.0,
                "rolloff_factor": 1.25
            }
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_leaf_sound",
        json!({
            "id": "bgm_loop",
            "bus_id": "master",
            "source_path": "audio/bgm_loop.wav",
            "is_loop": true,
            "chunk_is_looping": true,
            "spatial": false
        }),
    );

    // Bank + assignment
    session.call_tool_ok(
        id(),
        "upsert_bank",
        json!({
            "id": "core",
            "sounds": ["footstep", "footstep_tail"]
        }),
    );
    session.call_tool_ok(
        id(),
        "assign_sound_to_bank",
        json!({
            "bank_id": "core",
            "sound_id": "bgm_loop"
        }),
    );

    // Snapshot filter + sends overrides
    session.call_tool_ok(
        id(),
        "upsert_snapshot_bus_override",
        json!({
            "snapshot_id": "combat_focus",
            "bus_id": "sfx",
            "gain": 0.5,
            "filter": { "type": "highpass", "frequency": 220.0, "Q": 0.9 },
            "sends": { "reverb_aux": null, "master": 0.6 }
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_snapshot_bus_override",
        json!({
            "snapshot_id": "combat_focus",
            "bus_id": "reverb_aux",
            "gain": 0.4,
            "filter": null,
            "sends": { "master": 0.5 }
        }),
    );

    // Multi-action M3 events (delay, probability, tags)
    session.call_tool_ok(
        id(),
        "append_event_action",
        json!({
            "event_id": "start_encounter",
            "action_type": "load_bank",
            "target": "core"
        }),
    );
    session.call_tool_ok(
        id(),
        "append_event_action",
        json!({
            "event_id": "start_encounter",
            "action_type": "play",
            "target": "footstep",
            "delay": 25.0,
            "probability": 0.85,
            "tags": ["combat", "foley"]
        }),
    );
    session.call_tool_ok(
        id(),
        "append_event_action",
        json!({
            "event_id": "start_encounter",
            "action_type": "set_mixer_state",
            "snapshot_name": "combat_focus",
            "delay": 50.0
        }),
    );
    session.call_tool_ok(
        id(),
        "append_event_action",
        json!({
            "event_id": "stop_encounter",
            "action_type": "cancel_pending",
            "target_tags": ["foley"]
        }),
    );
    session.call_tool_ok(
        id(),
        "append_event_action",
        json!({
            "event_id": "stop_encounter",
            "action_type": "stop",
            "target": "bgm_loop",
            "allow_tail": true,
            "fade_out": 0.25
        }),
    );

    // Undo + Redo over stdio
    let undone = session.call_tool_ok(id(), "undo", json!({}));
    assert_eq!(undone["history"]["can_redo"], json!(true));
    let snap_undone = session.call_tool_ok(id(), "get_project_snapshot", json!({}));
    let stop_after_undo = snap_undone["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == "stop_encounter")
        .unwrap();
    assert_eq!(stop_after_undo["actions"].as_array().unwrap().len(), 1);

    let redone = session.call_tool_ok(id(), "redo", json!({}));
    assert_eq!(redone["history"]["can_undo"], json!(true));
    let snap_redone = session.call_tool_ok(id(), "get_project_snapshot", json!({}));
    let stop_after_redo = snap_redone["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == "stop_encounter")
        .unwrap();
    assert_eq!(stop_after_redo["actions"].as_array().unwrap().len(), 2);

    // Workspace-escape attempts over stdio must return isError=true and write zero external files
    let escape_target = ws_parent.path.join("escape.studio.json");
    let escape_save = session.call_tool_err(
        id(),
        "save_project_file",
        json!({ "path": "../escape.studio.json" }),
    );
    assert_eq!(escape_save["error_kind"], json!("path_outside_workspace"));
    assert!(!escape_target.exists());

    let escape_open = session.call_tool_err(
        id(),
        "open_project_file",
        json!({ "path": "../escape.studio.json" }),
    );
    assert_eq!(escape_open["error_kind"], json!("path_outside_workspace"));

    // Save -> Close -> Open -> Preflight
    let saved = session.call_tool_ok(
        id(),
        "save_project_file",
        json!({ "path": "project.studio.json" }),
    );
    assert_eq!(saved["history"]["is_dirty_from_saved"], json!(false));

    let closed = session.call_tool_ok(id(), "close_project", json!({}));
    assert_eq!(closed["had_active_project"], json!(true));

    session.call_tool_ok(
        id(),
        "open_project_file",
        json!({ "path": "project.studio.json" }),
    );

    let diag = session.call_tool_ok(id(), "preflight_diagnostics", json!({}));
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));
    assert_eq!(diag["diagnostics"], json!([]));

    // 3) Build the exact same project directly via StudioCore for byte-for-byte parity
    let mut core = StudioCore::new();
    core.create_project("stdio-e2e-m3");
    core.set_project_dir(&ws_core.path);
    core.update_project_metadata(ProjectMetadataUpdate {
        project_name: "stdio-e2e-m3".to_string(),
        target_console_version: "0.3.0".to_string(),
        target_console_commit: Some("7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5".to_string()),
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
        id: "reverb_aux".to_string(),
        gain: 0.7,
        send_target: Some("master".to_string()),
        send_gain: Some(1.0),
        filter: Some(BusFilterConfig::reverb(Some(1.8), Some(0.6))),
        sidechain: None,
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.85,
        send_target: Some("master".to_string()),
        send_gain: Some(1.0),
        filter: Some(BusFilterConfig::biquad(
            BiquadFilterType::Lowpass,
            3800.0,
            Some(0.75),
        )),
        sidechain: None,
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.85,
        send_target: Some("reverb_aux".to_string()),
        send_gain: Some(0.3),
        filter: Some(BusFilterConfig::biquad(
            BiquadFilterType::Lowpass,
            3800.0,
            Some(0.75),
        )),
        sidechain: None,
    })
    .unwrap();

    core.upsert_wav_asset_from_input(WavAssetUpsertInput {
        stem: "footstep_tail".to_string(),
        source_path: "audio/footstep_tail.wav".to_string(),
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "footstep_tail".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: Some("footstep_tail".to_string()),
        source_path: None,
        bank_id: None,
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
        id: "footstep".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: None,
        source_path: Some("audio/footstep.wav".to_string()),
        bank_id: None,
        manifest_priority_high: true,
        is_loop: false,
        pitch_var: Some(0.05),
        volume_var: Some(0.1),
        random_offset: None,
        voice_priority: Some(8.0),
        voice_virtualization: Some("virtualize".to_string()),
        chunk_is_looping: false,
        ducking: Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Single("master".to_string())),
            intensity: Some(0.4),
        }),
        tail: Some("footstep_tail".to_string()),
        spatial: Some(SpatialSetting::Config(SpatialConfig {
            distance_model: Some(SpatialDistanceModel::Inverse),
            panning_model: Some(SpatialPanningModel::Hrtf),
            ref_distance: Some(1.5),
            max_distance: Some(45.0),
            rolloff_factor: Some(1.25),
        })),
        has_panner: None,
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "bgm_loop".to_string(),
        bus_id: "master".to_string(),
        asset_stem: None,
        source_path: Some("audio/bgm_loop.wav".to_string()),
        bank_id: None,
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
        spatial: Some(SpatialSetting::Bool(false)),
        has_panner: None,
    })
    .unwrap();

    core.upsert_bank_from_input(BankUpsertInput {
        id: "core".to_string(),
        sounds: vec!["footstep".to_string(), "footstep_tail".to_string()],
    })
    .unwrap();
    core.assign_sound_to_bank("core", "bgm_loop").unwrap();

    let mut sfx_sends = BTreeMap::new();
    sfx_sends.insert("master".to_string(), SnapshotSendOverride::Set(0.6));
    sfx_sends.insert("reverb_aux".to_string(), SnapshotSendOverride::Remove);
    core.upsert_snapshot_bus_override(SnapshotBusOverrideInput {
        snapshot_id: "combat_focus".to_string(),
        bus_id: "sfx".to_string(),
        gain: 0.5,
        filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
            BiquadFilterType::Highpass,
            220.0,
            Some(0.9),
        )),
        sends: sfx_sends,
    })
    .unwrap();

    let mut reverb_sends = BTreeMap::new();
    reverb_sends.insert("master".to_string(), SnapshotSendOverride::Set(0.5));
    core.upsert_snapshot_bus_override(SnapshotBusOverrideInput {
        snapshot_id: "combat_focus".to_string(),
        bus_id: "reverb_aux".to_string(),
        gain: 0.4,
        filter: SnapshotFilterOverride::Clear,
        sends: reverb_sends,
    })
    .unwrap();

    core.append_event_action(EventActionInput {
        event_id: "start_encounter".to_string(),
        action_type: "load_bank".to_string(),
        target: "core".to_string(),
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "start_encounter".to_string(),
        action_type: "play".to_string(),
        target: "footstep".to_string(),
        delay: Some(25.0),
        probability: Some(0.85),
        tags: vec!["combat".to_string(), "foley".to_string()],
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "start_encounter".to_string(),
        action_type: "set_mixer_state".to_string(),
        snapshot_name: Some("combat_focus".to_string()),
        delay: Some(50.0),
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "stop_encounter".to_string(),
        action_type: "cancel_pending".to_string(),
        target_tags: vec!["foley".to_string()],
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "stop_encounter".to_string(),
        action_type: "stop".to_string(),
        target: "bgm_loop".to_string(),
        allow_tail: true,
        fade_out: Some(0.25),
        ..Default::default()
    })
    .unwrap();

    // 4) Plan and export Combined JSON, Split JSON, standalone TS Barrel, and SceneGridRegistry TS Barrel
    let modes = [
        (
            "combined_json",
            PackagingModeOption::CombinedJson,
            false,
            "out_combined",
        ),
        (
            "split_json",
            PackagingModeOption::SplitJson,
            false,
            "out_split",
        ),
        (
            "es_type_script_barrel",
            PackagingModeOption::EsTypeScriptBarrel,
            false,
            "out_ts_standalone",
        ),
        (
            "es_type_script_barrel",
            PackagingModeOption::EsTypeScriptBarrel,
            true,
            "out_ts_registry",
        ),
    ];

    for (mode_str, mode_opt, reg_aug, out_dir) in modes {
        session.call_tool_ok(
            id(),
            "update_export_config",
            json!({
                "packaging_mode": mode_str,
                "asset_base_url": "assets",
                "emit_bank_id": false,
                "emit_cli_handoff": true,
                "emit_registry_augmentation": reg_aug,
                "export_output_dir": out_dir,
                "ram_quota_mb": 32.0,
                "global_voice_limit": 24,
                "seed": 42
            }),
        );
        core.update_export_config(ExportConfigUpdate {
            packaging_mode: mode_opt,
            asset_base_url: "assets".to_string(),
            emit_bank_id: false,
            emit_cli_handoff: true,
            emit_registry_augmentation: reg_aug,
            export_output_dir: Some(out_dir.to_string()),
            ram_quota_mb: Some(32.0),
            global_voice_limit: Some(24),
            seed: Some(42),
        })
        .unwrap();

        session.call_tool_ok(
            id(),
            "save_project_file",
            json!({ "path": "project.studio.json" }),
        );
        core.save_project_file(ws_core.path.join("project.studio.json"))
            .unwrap();

        let mcp_studio_bytes = fs::read(ws_mcp.join("project.studio.json")).unwrap();
        let core_studio_bytes = fs::read(ws_core.path.join("project.studio.json")).unwrap();
        assert_eq!(
            mcp_studio_bytes, core_studio_bytes,
            "saved .studio.json differed for mode '{out_dir}'"
        );

        let plan = session.call_tool_ok(id(), "plan_wav_package_export", json!({}));
        assert_eq!(plan["emit_registry_augmentation"], json!(reg_aug));
        assert!(!plan["planned_files"].as_array().unwrap().is_empty());
        assert!(
            !ws_mcp.join(out_dir).exists(),
            "plan_wav_package_export must not create '{out_dir}'"
        );

        let exported = session.call_tool_ok(id(), "export_wav_package", json!({}));
        assert_eq!(exported["emit_registry_augmentation"], json!(reg_aug));
        core.export_wav_package(ws_core.path.join(out_dir)).unwrap();

        let mcp_files = collect_relative_files(&ws_mcp.join(out_dir));
        let core_files = collect_relative_files(&ws_core.path.join(out_dir));
        assert_eq!(
            mcp_files, core_files,
            "exported package bytes differed for '{out_dir}'"
        );

        if mode_opt == PackagingModeOption::EsTypeScriptBarrel {
            let index_ts = String::from_utf8(mcp_files["index.ts"].clone()).unwrap();
            if reg_aug {
                assert!(index_ts.contains("export interface SceneGridRegistry"));
            } else {
                assert!(!index_ts.contains("SceneGridRegistry"));
            }
        }
    }

    // 5) Closing stdin terminates cleanly with exit code 0 and empty stderr
    let (status, stderr) = session.finish();
    assert_eq!(status.code(), Some(0), "stderr: {stderr}");
    assert!(
        stderr.is_empty(),
        "expected empty stderr on happy path, got: {stderr:?}"
    );
}

#[test]
fn stdio_e2e_cli_error_handling_and_help_version() {
    let temp = TempDirGuard::new("cli-flags");
    let missing_dir = temp.path.join("does-not-exist");
    let regular_file = temp.path.join("not-a-dir.txt");
    fs::write(&regular_file, "hello").unwrap();

    for args in [
        vec![
            "--workspace".to_string(),
            missing_dir.to_string_lossy().into_owned(),
        ],
        vec![
            "--workspace".to_string(),
            regular_file.to_string_lossy().into_owned(),
        ],
        vec!["--unknown-flag".to_string()],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_studio-mcp"))
            .args(&args)
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "expected non-zero exit for args {args:?}"
        );
        assert!(
            output.stdout.is_empty(),
            "expected empty stdout on CLI error for {args:?}, got: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(
            !output.stderr.is_empty(),
            "expected non-empty stderr on CLI error for {args:?}"
        );
    }

    let help = Command::new(env!("CARGO_BIN_EXE_studio-mcp"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success());
    assert!(help.stderr.is_empty());
    let help_stdout = String::from_utf8(help.stdout).unwrap();
    assert!(help_stdout.contains(SERVER_NAME));
    assert!(help_stdout.contains("--workspace"));

    let version = Command::new(env!("CARGO_BIN_EXE_studio-mcp"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success());
    assert!(version.stderr.is_empty());
    let version_stdout = String::from_utf8(version.stdout).unwrap();
    assert_eq!(
        version_stdout.trim(),
        format!("{SERVER_NAME} {SERVER_VERSION}")
    );
}

#[test]
fn stdio_e2e_safe_rename_all_domains_undo_and_collision_error() {
    let ws = TempDirGuard::new("stdio-safe-rename");
    write_pcm_wav(&ws.path.join("audio/step.wav"), 12_000, 1, 48_000);
    write_pcm_wav(&ws.path.join("audio/step_tail.wav"), 12_000, 1, 48_000);

    let mut session = McpChildSession::spawn(&ws.path);
    session.send_request(
        json!(1),
        "initialize",
        Some(json!({ "protocolVersion": "2025-03-26" })),
    );
    session.send_notification("notifications/initialized", None);

    let mut next_id = 10i64;
    let mut id = || {
        let current = next_id;
        next_id += 1;
        current
    };

    session.call_tool_ok(
        id(),
        "create_project",
        json!({ "project_name": "stdio-rename" }),
    );
    session.call_tool_ok(
        id(),
        "upsert_bus",
        json!({ "id": "master", "gain": 1.0, "sidechain": { "enabled": true } }),
    );
    session.call_tool_ok(
        id(),
        "upsert_bus",
        json!({
            "id": "sfx",
            "gain": 0.9,
            "send_target": "master",
            "send_gain": 1.0,
            "sidechain": { "enabled": true }
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_leaf_sound",
        json!({
            "id": "step_tail",
            "bus_id": "sfx",
            "source_path": "audio/step_tail.wav",
            "bank_id": "core"
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_leaf_sound",
        json!({
            "id": "step",
            "bus_id": "sfx",
            "source_path": "audio/step.wav",
            "bank_id": "core",
            "ducking": { "target": "sfx", "intensity": 0.5 },
            "tail": "step_tail"
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_snapshot_bus_override",
        json!({
            "snapshot_id": "paused",
            "bus_id": "sfx",
            "gain": 0.4,
            "sends": { "master": 0.6 }
        }),
    );
    session.call_tool_ok(
        id(),
        "append_event_action",
        json!({
            "event_id": "play_step",
            "action_type": "load_bank",
            "target": "core"
        }),
    );
    session.call_tool_ok(
        id(),
        "append_event_action",
        json!({
            "event_id": "play_step",
            "action_type": "play",
            "target": "step"
        }),
    );
    session.call_tool_ok(
        id(),
        "append_event_action",
        json!({
            "event_id": "play_step",
            "action_type": "set_mixer_state",
            "snapshot_name": "paused"
        }),
    );
    session.call_tool_ok(
        id(),
        "append_event_action",
        json!({
            "event_id": "entry_evt",
            "action_type": "trigger_event",
            "target": "play_step"
        }),
    );

    let pre_snapshot = session.call_tool_ok(id(), "get_project_snapshot", json!({}));

    let r_bus = session.call_tool_ok(
        id(),
        "rename_bus",
        json!({ "old_id": "sfx", "new_id": "combat_sfx" }),
    );
    assert_eq!(r_bus["changed"], json!(true));
    assert_eq!(r_bus["updated_references"], json!(4));

    let r_sound = session.call_tool_ok(
        id(),
        "rename_sound",
        json!({ "old_id": "step", "new_id": "combat_step" }),
    );
    assert_eq!(r_sound["changed"], json!(true));
    assert_eq!(r_sound["updated_references"], json!(2));

    let r_bank = session.call_tool_ok(
        id(),
        "rename_bank",
        json!({ "old_id": "core", "new_id": "combat_bank" }),
    );
    assert_eq!(r_bank["changed"], json!(true));
    assert_eq!(r_bank["updated_references"], json!(1));

    let r_snap = session.call_tool_ok(
        id(),
        "rename_snapshot",
        json!({ "old_id": "paused", "new_id": "combat_paused" }),
    );
    assert_eq!(r_snap["changed"], json!(true));
    assert_eq!(r_snap["updated_references"], json!(1));

    let r_evt = session.call_tool_ok(
        id(),
        "rename_event",
        json!({ "old_id": "play_step", "new_id": "combat_play_step" }),
    );
    assert_eq!(r_evt["changed"], json!(true));
    assert_eq!(r_evt["updated_references"], json!(1));

    let diag = session.call_tool_ok(id(), "preflight_diagnostics", json!({}));
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));

    // Collision returns isError: true with error_kind: "operation_error"
    let collision_err = session.call_tool_err(
        id(),
        "rename_bus",
        json!({ "old_id": "combat_sfx", "new_id": "master" }),
    );
    assert_eq!(collision_err["error_kind"], json!("operation_error"));

    // Undo all 5 renames and verify snapshot matches pre-rename state
    for _ in 0..5 {
        session.call_tool_ok(id(), "undo", json!({}));
    }
    let restored_snapshot = session.call_tool_ok(id(), "get_project_snapshot", json!({}));
    assert_eq!(restored_snapshot, pre_snapshot);

    let (status, stderr) = session.finish();
    assert_eq!(status.code(), Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "expected empty stderr, got: {stderr:?}");
}

#[test]
fn stdio_e2e_container_and_layered_authoring_rename_undo_redo_and_export_parity() {
    use studio_core::operations::{
        ContainerMode, ContainerSoundUpsertInput, ContainerSourceItem, LayerConfig,
        LayeredSoundUpsertInput,
    };

    let ws = TempDirGuard::new("stdio-composite");
    for stem in ["step_a", "step_b", "step_c", "thud"] {
        write_pcm_wav(&ws.path.join(format!("wavs/{stem}.wav")), 24_000, 1, 48_000);
    }

    let mut session = McpChildSession::spawn(&ws.path);
    let init = session.send_request(
        json!(1),
        "initialize",
        Some(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "stdio-composite-e2e", "version": "1.0.0" }
        })),
    );
    assert!(init.get("error").is_none());
    session.send_notification("notifications/initialized", None);

    let mut next_id = 10i64;
    let mut id = || {
        let current = next_id;
        next_id += 1;
        current
    };

    session.call_tool_ok(
        id(),
        "create_project",
        json!({ "project_name": "stdio-comp" }),
    );
    session.call_tool_ok(id(), "upsert_bus", json!({ "id": "master", "gain": 1.0 }));
    session.call_tool_ok(
        id(),
        "upsert_bus",
        json!({ "id": "sfx", "gain": 0.9, "send_target": "master", "send_gain": 1.0 }),
    );
    for stem in ["step_a", "step_b", "step_c", "thud"] {
        session.call_tool_ok(
            id(),
            "upsert_leaf_sound",
            json!({
                "id": stem,
                "bus_id": "sfx",
                "source_path": format!("wavs/{stem}.wav"),
                "bank_id": "core"
            }),
        );
    }
    session.call_tool_ok(
        id(),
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
    );
    session.call_tool_ok(
        id(),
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
    );

    session.call_tool_ok(
        id(),
        "rename_sound",
        json!({ "old_id": "step_a", "new_id": "step_alpha" }),
    );
    session.call_tool_ok(
        id(),
        "rename_bus",
        json!({ "old_id": "sfx", "new_id": "combat_sfx" }),
    );
    session.call_tool_ok(id(), "undo", json!({}));
    session.call_tool_ok(id(), "redo", json!({}));

    let diag = session.call_tool_ok(id(), "preflight_diagnostics", json!({}));
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));

    session.call_tool_ok(
        id(),
        "save_project_file",
        json!({ "path": "stdio-comp.studio.json" }),
    );
    session.call_tool_ok(
        id(),
        "export_wav_package",
        json!({ "output_dir": "out-stdio" }),
    );

    let (status, stderr) = session.finish();
    assert_eq!(status.code(), Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "expected empty stderr, got: {stderr:?}");

    // Verify byte-for-byte parity with direct StudioCore calls.
    let mut core = StudioCore::new();
    core.create_project("stdio-comp");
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
        fs::read_to_string(ws.path.join("stdio-comp.studio.json")).unwrap(),
        core.save_project_to_string().unwrap()
    );
    assert_eq!(
        collect_relative_files(&ws.path.join("out-stdio")),
        collect_relative_files(&direct_out)
    );
}

#[test]
fn stdio_e2e_switch_scatterer_safe_rename_undo_redo_and_export_parity() {
    use studio_core::operations::{
        ContainerSourceItem, ScattererSoundUpsertInput, SwitchSoundUpsertInput,
    };

    let ws = TempDirGuard::new("stdio-sw-sct");
    for stem in ["wood_step", "stone_step", "bird_chirp", "bird_tail"] {
        write_pcm_wav(&ws.path.join(format!("wavs/{stem}.wav")), 2400, 1, 48_000);
    }

    let mut session = McpChildSession::spawn(&ws.path);
    let init = session.send_request(
        json!(1),
        "initialize",
        Some(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "stdio-sw-sct-e2e", "version": "1.0.0" }
        })),
    );
    assert!(init.get("error").is_none());
    session.send_notification("notifications/initialized", None);

    let mut next_id = 10i64;
    let mut id = || {
        let cur = next_id;
        next_id += 1;
        cur
    };

    session.call_tool_ok(
        id(),
        "create_project",
        json!({ "project_name": "stdio-sw-sct" }),
    );
    session.call_tool_ok(id(), "upsert_bus", json!({ "id": "master", "gain": 1.0 }));
    session.call_tool_ok(
        id(),
        "upsert_bus",
        json!({
            "id": "sfx",
            "gain": 0.9,
            "send_target": "master",
            "send_gain": 1.0
        }),
    );
    for stem in ["wood_step", "stone_step", "bird_chirp", "bird_tail"] {
        session.call_tool_ok(
            id(),
            "upsert_leaf_sound",
            json!({
                "id": stem,
                "bus_id": "sfx",
                "source_path": format!("wavs/{stem}.wav"),
                "bank_id": "core"
            }),
        );
    }
    session.call_tool_ok(
        id(),
        "upsert_switch_sound",
        json!({
            "id": "footstep_switch",
            "bus_id": "sfx",
            "switch_group": "surface",
            "switches": { "0": "wood_step", "1": "stone_step" },
            "default_switch": "wood_step",
            "hysteresis": 0.1
        }),
    );
    session.call_tool_ok(
        id(),
        "upsert_scatterer_sound",
        json!({
            "id": "ambient_birds",
            "sources": ["bird_chirp", { "id": "wood_step", "weight": 2.0 }],
            "spawn_rate": [150.0, 450.0],
            "scatter_distance": [2.0, 12.0],
            "max_polyphony": 4,
            "tail": "bird_tail"
        }),
    );

    session.call_tool_ok(
        id(),
        "rename_sound",
        json!({ "old_id": "wood_step", "new_id": "oak_step" }),
    );
    session.call_tool_ok(
        id(),
        "rename_bus",
        json!({ "old_id": "sfx", "new_id": "combat_sfx" }),
    );
    session.call_tool_ok(id(), "undo", json!({}));
    session.call_tool_ok(id(), "redo", json!({}));

    let diag = session.call_tool_ok(id(), "preflight_diagnostics", json!({}));
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));

    session.call_tool_ok(
        id(),
        "save_project_file",
        json!({ "path": "stdio-sw-sct.studio.json" }),
    );
    session.call_tool_ok(
        id(),
        "export_wav_package",
        json!({ "output_dir": "out-stdio" }),
    );

    let (status, stderr) = session.finish();
    assert_eq!(status.code(), Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "expected empty stderr, got: {stderr:?}");

    let mut core = StudioCore::new();
    core.create_project("stdio-sw-sct");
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
        fs::read_to_string(ws.path.join("stdio-sw-sct.studio.json")).unwrap(),
        core.save_project_to_string().unwrap()
    );
    assert_eq!(
        collect_relative_files(&ws.path.join("out-stdio")),
        collect_relative_files(&direct_out)
    );
}

#[test]
fn stdio_e2e_m7_1a_rtpc_manifest_set_rtpc_condition_and_game_param_ids() {
    let ws = TempDirGuard::new("m7-1a-stdio");
    write_pcm_wav(&ws.path.join("audio/wood.wav"), 4800, 1, 48_000);
    write_pcm_wav(&ws.path.join("audio/stone.wav"), 4800, 1, 48_000);

    let mut session = McpChildSession::spawn(&ws.path);
    let init = session.send_request(
        json!(1),
        "initialize",
        Some(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "stdio-m7-1a-e2e", "version": "1.0.0" }
        })),
    );
    assert!(init.get("error").is_none());
    session.send_notification("notifications/initialized", None);

    session.call_tool_ok(
        10,
        "create_project",
        json!({ "project_name": "stdio-m7-1a" }),
    );
    session.call_tool_ok(11, "upsert_bus", json!({ "id": "sfx", "gain": 1.0 }));
    session.call_tool_ok(
        12,
        "upsert_leaf_sound",
        json!({
            "id": "wood_step",
            "bus_id": "sfx",
            "source_path": "audio/wood.wav",
            "bank_id": "foley"
        }),
    );
    session.call_tool_ok(
        13,
        "upsert_leaf_sound",
        json!({
            "id": "stone_step",
            "bus_id": "sfx",
            "source_path": "audio/stone.wav",
            "bank_id": "foley"
        }),
    );
    session.call_tool_ok(
        14,
        "upsert_rtpc_param",
        json!({
            "id": "surface",
            "default_value": 0.0,
            "attack": 5.0,
            "release": 15.0
        }),
    );
    session.call_tool_ok(
        15,
        "upsert_rtpc_param",
        json!({
            "id": "intensity",
            "default_value": 0.5,
            "attack": 20.0,
            "release": 50.0
        }),
    );
    session.call_tool_ok(
        16,
        "upsert_switch_sound",
        json!({
            "id": "footstep_sw",
            "switch_group": "surface",
            "switches": { "0": "wood_step", "1": "stone_step" }
        }),
    );
    session.call_tool_ok(
        17,
        "append_event_action",
        json!({
            "event_id": "step_evt",
            "action_type": "set_rtpc",
            "param": "intensity",
            "value": 0.8
        }),
    );
    session.call_tool_ok(
        18,
        "append_event_action",
        json!({
            "event_id": "step_evt",
            "action_type": "play",
            "target": "footstep_sw",
            "condition": {
                "param": "intensity",
                "operator": ">",
                "value": 0.25,
                "hysteresis": 0.05
            }
        }),
    );
    let rename = session.call_tool_ok(
        19,
        "rename_rtpc",
        json!({ "old_id": "intensity", "new_id": "tension" }),
    );
    assert_eq!(rename["updated_references"], 2);
    session.call_tool_ok(20, "undo", json!({}));
    session.call_tool_ok(21, "redo", json!({}));

    let snap = session.call_tool_ok(22, "get_project_snapshot", json!({}));
    assert_eq!(snap["rtpc_params"].as_array().unwrap().len(), 2);

    let preflight = session.call_tool_ok(23, "preflight_diagnostics", json!({}));
    assert_eq!(preflight["is_valid"], true);
    assert_eq!(preflight["error_count"], 0);
    assert_eq!(preflight["warning_count"], 0);

    session.call_tool_ok(
        24,
        "update_export_config",
        json!({
            "packaging_mode": "es_type_script_barrel",
            "asset_base_url": "assets",
            "emit_registry_augmentation": true
        }),
    );
    session.call_tool_ok(25, "export_wav_package", json!({ "output_dir": "out-ts" }));
    session.call_tool_ok(
        26,
        "save_project_file",
        json!({ "path": "stdio-m7-1a.studio.json" }),
    );

    let (status, stderr) = session.finish();
    assert_eq!(status.code(), Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "expected clean stderr, got: {stderr}");

    let out_ts = ws.path.join("out-ts");
    let rtpc_ts = fs::read_to_string(out_ts.join("RTPCManifest.ts")).unwrap();
    assert!(rtpc_ts.contains("\"surface\""));
    assert!(rtpc_ts.contains("\"tension\""));
    let index_ts = fs::read_to_string(out_ts.join("index.ts")).unwrap();
    assert!(index_ts.contains("GameParamIds: keyof typeof RTPCManifest;"));
}

#[test]
fn stdio_e2e_m7_2_inline_rtpc_bindings_rename_and_export() {
    let ws = TempDirGuard::new("stdio-m7-2");
    write_pcm_wav(&ws.path.join("hit.wav"), 4800, 1, 48_000);

    let mut session = McpChildSession::spawn(&ws.path);
    let init = session.send_request(
        json!(1),
        "initialize",
        Some(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "stdio-m7-2-e2e", "version": "1.0.0" }
        })),
    );
    assert!(init.get("error").is_none());
    session.send_notification("notifications/initialized", None);

    session.call_tool_ok(2, "create_project", json!({ "project_name": "stdio-m7-2" }));
    session.call_tool_ok(
        3,
        "upsert_rtpc_param",
        json!({ "id": "mood", "default_value": 0.5 }),
    );
    session.call_tool_ok(4, "upsert_bus", json!({ "id": "master", "gain": 1.0 }));
    session.call_tool_ok(
        5,
        "upsert_bus",
        json!({ "id": "sfx", "gain": 1.0, "send_target": "aux", "send_gain": 0.4 }),
    );
    session.call_tool_ok(6, "upsert_bus", json!({ "id": "aux", "gain": 1.0 }));
    session.call_tool_ok(
        7,
        "upsert_leaf_sound",
        json!({
            "id": "hit",
            "bus_id": "sfx",
            "source_path": "hit.wav",
            "bank_id": "core",
            "has_panner": true
        }),
    );
    session.call_tool_ok(
        8,
        "upsert_snapshot_bus_gain",
        json!({ "snapshot_id": "calm", "bus_id": "sfx", "gain": 1.0 }),
    );
    session.call_tool_ok(
        9,
        "upsert_bus_rtpc_binding",
        json!({
            "bus_id": "sfx",
            "target": "gain",
            "binding": {
                "gameParam": "mood",
                "curve": { "type": "linear", "minX": 0.0, "maxX": 1.0, "minY": 0.25, "maxY": 1.0 }
            }
        }),
    );
    session.call_tool_ok(
        10,
        "upsert_bus_rtpc_binding",
        json!({
            "bus_id": "sfx",
            "target": "sendLevel",
            "binding": {
                "gameParam": "mood",
                "curve": { "type": "exponential", "minX": 0.0, "maxX": 1.0, "minY": 0.0, "maxY": 1.0 },
                "sendTargetBus": "aux"
            }
        }),
    );
    session.call_tool_ok(
        11,
        "upsert_snapshot_bus_rtpc_binding",
        json!({
            "snapshot_id": "calm",
            "bus_id": "sfx",
            "target": "filterFrequency",
            "binding": {
                "gameParam": "mood",
                "curve": [{ "x": 0.0, "y": 500.0 }, { "x": 1.0, "y": 4000.0 }]
            }
        }),
    );
    session.call_tool_ok(
        12,
        "upsert_sound_rtpc_binding",
        json!({
            "sound_id": "hit",
            "target": "pan",
            "binding": {
                "gameParam": "mood",
                "curve": { "type": "s-curve", "minX": 0.0, "maxX": 1.0, "minY": -0.5, "maxY": 0.5 }
            }
        }),
    );
    let renamed = session.call_tool_ok(
        13,
        "rename_rtpc",
        json!({ "old_id": "mood", "new_id": "tension" }),
    );
    assert_eq!(renamed["updated_references"], json!(4));
    let bus_renamed = session.call_tool_ok(
        14,
        "rename_bus",
        json!({ "old_id": "aux", "new_id": "verb" }),
    );
    assert!(bus_renamed["updated_references"].as_u64().unwrap() >= 2);
    session.call_tool_ok(
        15,
        "remove_snapshot_bus_rtpc_binding",
        json!({ "snapshot_id": "calm", "bus_id": "sfx", "target": "filterFrequency" }),
    );
    session.call_tool_ok(16, "undo", json!({}));
    session.call_tool_ok(
        17,
        "remove_bus_rtpc_binding",
        json!({ "bus_id": "sfx", "target": "sendLevel" }),
    );
    session.call_tool_ok(18, "undo", json!({}));
    session.call_tool_ok(
        19,
        "remove_sound_rtpc_binding",
        json!({ "sound_id": "hit", "target": "pan" }),
    );
    session.call_tool_ok(20, "undo", json!({}));
    session.call_tool_ok(
        21,
        "export_wav_package",
        json!({ "output_dir": "out-combined" }),
    );

    let (status, stderr) = session.finish();
    assert_eq!(status.code(), Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "expected clean stderr, got: {stderr}");

    let cfg: Value = serde_json::from_str(
        &fs::read_to_string(ws.path.join("out-combined/scenegrid.config.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        cfg["buses"]["sfx"]["rtpc"]["gain"]["gameParam"],
        json!("tension")
    );
    assert_eq!(
        cfg["buses"]["sfx"]["rtpc"]["sendLevel"]["sendTargetBus"],
        json!("verb")
    );
    assert_eq!(
        cfg["snapshots"]["calm"]["buses"]["sfx"]["rtpc"]["filterFrequency"]["gameParam"],
        json!("tension")
    );
    assert_eq!(
        cfg["soundMap"]["hit"]["rtpc"]["pan"]["gameParam"],
        json!("tension")
    );
}

#[test]
fn stdio_e2e_m8_1a_smart_loop_scatterer_sync_sequencer_and_core_parity() {
    use studio_core::operations::{
        ConditionOperator, ContainerSourceItem, EventActionCondition, QuantizeType,
        RtpcParamUpsertInput, ScattererSoundUpsertInput, ScattererSyncConfig, SequencerConfig,
        SequencerPpqn, SmartLoopMagnetInput, SmartLoopRegionInput, SmartLoopSoundInput,
    };

    let ws = TempDirGuard::new("m8-1a-stdio");
    write_pcm_wav(&ws.path.join("audio/loop_bed.wav"), 88_200, 2, 44_100);
    write_pcm_wav(&ws.path.join("audio/sparkle.wav"), 44_100, 1, 44_100);

    let mut session = McpChildSession::spawn(&ws.path);
    let init = session.send_request(
        json!(1),
        "initialize",
        Some(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "stdio-m8-1a-e2e", "version": "1.0.0" }
        })),
    );
    assert!(init.get("error").is_none());
    session.send_notification("notifications/initialized", None);

    session.call_tool_ok(
        10,
        "create_project",
        json!({ "project_name": "stdio-m8-1a" }),
    );
    session.call_tool_ok(11, "upsert_bus", json!({ "id": "music", "gain": 1.0 }));
    session.call_tool_ok(12, "upsert_rtpc_param", json!({ "id": "tension" }));
    session.call_tool_ok(
        13,
        "upsert_leaf_sound",
        json!({
            "id": "sparkle",
            "bus_id": "music",
            "source_path": "audio/sparkle.wav",
            "bank_id": "core"
        }),
    );
    session.call_tool_ok(
        14,
        "upsert_smart_loop_sound",
        json!({
            "id": "loop_bed",
            "bus_id": "music",
            "source_path": "audio/loop_bed.wav",
            "bank_id": "core",
            "manifest_priority_high": true,
            "chunk_is_looping": true,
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
    );
    session.call_tool_ok(
        15,
        "upsert_scatterer_sound",
        json!({
            "id": "sparkles",
            "sources": ["sparkle"],
            "spawn_rate": [200.0, 600.0],
            "sync": {
                "quantize": { "type": "ExactPulse", "pulseOffset": 240 },
                "referenceTrackId": "loop_bed"
            }
        }),
    );
    session.call_tool_ok(16, "set_sequencer_config", json!({ "ppqn": 480 }));
    session.call_tool_ok(
        17,
        "rename_smart_loop_region",
        json!({
            "sound_id": "loop_bed",
            "old_region_id": "combat",
            "new_region_id": "battle"
        }),
    );
    session.call_tool_ok(
        18,
        "rename_rtpc",
        json!({ "old_id": "tension", "new_id": "danger" }),
    );
    session.call_tool_ok(19, "undo", json!({}));
    session.call_tool_ok(20, "redo", json!({}));

    let diag = session.call_tool_ok(21, "preflight_diagnostics", json!({}));
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));

    session.call_tool_ok(
        22,
        "save_project_file",
        json!({ "path": "m8-1a.studio.json" }),
    );
    session.call_tool_ok(
        23,
        "export_wav_package",
        json!({ "output_dir": "out-stdio" }),
    );

    let (status, stderr) = session.finish();
    assert_eq!(status.code(), Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "expected clean stderr, got: {stderr}");

    // Mirror exact sequence in StudioCore and verify byte-for-byte export parity.
    let mut core = StudioCore::new();
    core.create_project("stdio-m8-1a");
    core.set_project_dir(&ws.path);
    core.upsert_bus_from_input(BusUpsertInput {
        id: "music".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "tension".to_string(),
        default_value: None,
        attack: None,
        release: None,
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "sparkle".to_string(),
        bus_id: "music".to_string(),
        asset_stem: None,
        source_path: Some("audio/sparkle.wav".to_string()),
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
    core.upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
        id: "loop_bed".to_string(),
        bus_id: "music".to_string(),
        asset_stem: None,
        source_path: Some("audio/loop_bed.wav".to_string()),
        bank_id: Some("core".to_string()),
        manifest_priority_high: true,
        chunk_is_looping: true,
        regions: BTreeMap::from([
            (
                "explore".to_string(),
                SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
            ),
            (
                "combat".to_string(),
                SmartLoopRegionInput::new(44_100.0, 88_200.0, 100.0, 200.0),
            ),
        ]),
        bpm: Some(120.0),
        beats_per_bar: Some(4.0),
        crossfade: Some(120.0),
        magnets: vec![SmartLoopMagnetInput {
            region: "explore".to_string(),
            target_region: "combat".to_string(),
            condition: EventActionCondition::new("tension", ConditionOperator::Gte, 0.6, None),
            quantize: QuantizeType::NextBar,
            transition_region_name: None,
            crossfade_duration: None,
            tail_duration: None,
            offset_mode: Some(studio_core::operations::SmartLoopOffsetMode::Relative),
        }],
    })
    .unwrap();
    core.upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
        id: "sparkles".to_string(),
        sources: vec![ContainerSourceItem::SoundId("sparkle".to_string())],
        spawn_rate: [200.0, 600.0],
        scatter_distance: None,
        max_polyphony: None,
        sync: Some(ScattererSyncConfig {
            quantize: QuantizeType::ExactPulse {
                pulse_offset: 240.0,
            },
            reference_track_id: "loop_bed".to_string(),
        }),
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();
    core.set_sequencer_config(SequencerConfig::new(SequencerPpqn::Ppqn480))
        .unwrap();
    core.rename_smart_loop_region("loop_bed", "combat", "battle")
        .unwrap();
    core.rename_rtpc("tension", "danger").unwrap();
    core.undo().unwrap();
    core.redo().unwrap();

    let direct_out = ws.path.join("out-direct");
    core.export_wav_package(&direct_out).unwrap();

    assert_eq!(
        fs::read_to_string(ws.path.join("m8-1a.studio.json")).unwrap(),
        core.save_project_to_string().unwrap()
    );
    assert_eq!(
        collect_relative_files(&ws.path.join("out-stdio")),
        collect_relative_files(&direct_out)
    );
}

#[test]
fn stdio_e2e_m8_2a_music_fsm_actions_transition_regions_and_core_parity() {
    use studio_core::operations::{
        ConditionOperator, EventActionCondition, EventActionInput, MusicFsmInput, MusicStateNode,
        MusicTransitionEdge, MusicTransitionOptions, QuantizeType, RtpcParamUpsertInput,
        SmartLoopRegionInput, SmartLoopSoundInput,
    };

    let ws = TempDirGuard::new("m8-2a-e2e");
    write_pcm_wav(&ws.path.join("audio/score.wav"), 88_200, 2, 44_100);
    write_pcm_wav(&ws.path.join("audio/sting.wav"), 22_050, 1, 44_100);

    let mut session = McpChildSession::spawn(&ws.path);
    let init = session.send_request(
        json!(1),
        "initialize",
        Some(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "stdio-m8-2a-e2e", "version": "1.0.0" }
        })),
    );
    assert!(init.get("error").is_none());
    session.send_notification("notifications/initialized", None);

    session.call_tool_ok(10, "create_project", json!({ "project_name": "m8-2a-e2e" }));
    session.call_tool_ok(11, "upsert_bus", json!({ "id": "master", "gain": 1.0 }));
    session.call_tool_ok(
        12,
        "upsert_rtpc_param",
        json!({ "id": "tension", "default_value": 0.0, "attack": 50.0, "release": 150.0 }),
    );
    session.call_tool_ok(
        13,
        "upsert_leaf_sound",
        json!({
            "id": "sting",
            "bus_id": "master",
            "source_path": "audio/sting.wav",
            "bank_id": "music_bank"
        }),
    );
    session.call_tool_ok(
        14,
        "upsert_smart_loop_sound",
        json!({
            "id": "score",
            "bus_id": "master",
            "source_path": "audio/score.wav",
            "bank_id": "music_bank",
            "bpm": 120.0,
            "beats_per_bar": 4.0,
            "regions": {
                "explore": { "start_sample": 0, "end_sample": 44100, "is_transition": false },
                "bridge": { "start_sample": 22050, "end_sample": 44100, "is_transition": true },
                "combat": { "start_sample": 44100, "end_sample": 88200, "is_transition": false }
            }
        }),
    );
    session.call_tool_ok(
        15,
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
    );
    session.call_tool_ok(
        16,
        "append_event_action",
        json!({
            "event_id": "ev_start",
            "action_type": "start_loop",
            "target": "score",
            "start_region": "explore"
        }),
    );
    session.call_tool_ok(
        17,
        "append_event_action",
        json!({
            "event_id": "ev_stop",
            "action_type": "stop_loop",
            "target": "score"
        }),
    );
    session.call_tool_ok(
        18,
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
    );
    session.call_tool_ok(
        19,
        "append_event_action",
        json!({
            "event_id": "ev_sting",
            "action_type": "play_stinger",
            "target": "sting",
            "quantize": "Immediate",
            "reference_track_id": "score"
        }),
    );
    session.call_tool_ok(
        20,
        "rename_music_state",
        json!({ "old_id": "combat", "new_id": "battle" }),
    );
    session.call_tool_ok(
        21,
        "rename_smart_loop_region",
        json!({ "sound_id": "score", "old_region_id": "bridge", "new_region_id": "fill" }),
    );
    session.call_tool_ok(
        22,
        "rename_rtpc",
        json!({ "old_id": "tension", "new_id": "heat" }),
    );
    let diag = session.call_tool_ok(23, "preflight_diagnostics", json!({}));
    assert_eq!(diag["is_valid"], json!(true));
    assert_eq!(diag["error_count"], json!(0));
    assert_eq!(diag["warning_count"], json!(0));
    session.call_tool_ok(
        24,
        "save_project_file",
        json!({ "path": "m8-2a.studio.json" }),
    );
    session.call_tool_ok(
        25,
        "export_wav_package",
        json!({ "output_dir": "out-stdio" }),
    );
    let (status, stderr) = session.finish();
    assert_eq!(status.code(), Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "expected clean stderr, got: {stderr}");

    // Mirror exact sequence via StudioCore and confirm byte-for-byte parity.
    let mut core = StudioCore::new();
    core.create_project("m8-2a-e2e");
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
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "tension".to_string(),
        default_value: Some(0.0),
        attack: Some(50.0),
        release: Some(150.0),
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "sting".to_string(),
        bus_id: "master".to_string(),
        asset_stem: None,
        source_path: Some("audio/sting.wav".to_string()),
        bank_id: Some("music_bank".to_string()),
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
    core.upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
        id: "score".to_string(),
        bus_id: "master".to_string(),
        asset_stem: None,
        source_path: Some("audio/score.wav".to_string()),
        bank_id: Some("music_bank".to_string()),
        manifest_priority_high: false,
        chunk_is_looping: false,
        regions: BTreeMap::from([
            (
                "explore".to_string(),
                SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
            ),
            (
                "bridge".to_string(),
                SmartLoopRegionInput::new(22_050.0, 44_100.0, 0.0, 0.0).with_is_transition(true),
            ),
            (
                "combat".to_string(),
                SmartLoopRegionInput::new(44_100.0, 88_200.0, 0.0, 0.0),
            ),
        ]),
        bpm: Some(120.0),
        beats_per_bar: Some(4.0),
        crossfade: None,
        magnets: Vec::new(),
    })
    .unwrap();
    core.set_music_fsm(MusicFsmInput {
        initial_state: "explore".to_string(),
        global_edges: Vec::new(),
        states: BTreeMap::from([
            (
                "explore".to_string(),
                MusicStateNode {
                    id: "explore".to_string(),
                    sound_id: "score".to_string(),
                    sequencer_region: "explore".to_string(),
                    active_snapshot: None,
                    edges: vec![MusicTransitionEdge {
                        target_state: "combat".to_string(),
                        conditions: vec![EventActionCondition::new(
                            "tension",
                            ConditionOperator::Gte,
                            0.7,
                            None,
                        )],
                        sync_rule: QuantizeType::NextBar,
                        interruptable: true,
                        crossfade_duration: None,
                        transition_region_name: Some("bridge".to_string()),
                        stinger_id: Some("sting".to_string()),
                    }],
                },
            ),
            (
                "combat".to_string(),
                MusicStateNode {
                    id: "combat".to_string(),
                    sound_id: "score".to_string(),
                    sequencer_region: "combat".to_string(),
                    active_snapshot: None,
                    edges: Vec::new(),
                },
            ),
        ]),
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "ev_start".to_string(),
        action_type: "start_loop".to_string(),
        target: "score".to_string(),
        start_region: Some("explore".to_string()),
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "ev_stop".to_string(),
        action_type: "stop_loop".to_string(),
        target: "score".to_string(),
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "ev_trans".to_string(),
        action_type: "music_transition".to_string(),
        target: "score".to_string(),
        target_region: Some("combat".to_string()),
        transition_region_name: Some("bridge".to_string()),
        transition_options: Some(MusicTransitionOptions {
            quantize: Some(QuantizeType::NextBar),
            interruptable: Some(true),
            ..Default::default()
        }),
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "ev_sting".to_string(),
        action_type: "play_stinger".to_string(),
        target: "sting".to_string(),
        quantize: Some(QuantizeType::Immediate),
        reference_track_id: Some("score".to_string()),
        ..Default::default()
    })
    .unwrap();
    core.rename_music_state("combat", "battle").unwrap();
    core.rename_smart_loop_region("score", "bridge", "fill")
        .unwrap();
    core.rename_rtpc("tension", "heat").unwrap();

    let direct_out = ws.path.join("out-direct");
    core.export_wav_package(&direct_out).unwrap();

    let cfg_raw = fs::read_to_string(ws.path.join("out-stdio/scenegrid.config.json")).unwrap();
    assert!(!cfg_raw.contains("transition_regions"));
    assert!(!cfg_raw.contains("is_transition"));
    assert!(!cfg_raw.contains("\"grid\""));

    assert_eq!(
        fs::read_to_string(ws.path.join("m8-2a.studio.json")).unwrap(),
        core.save_project_to_string().unwrap()
    );
    assert_eq!(
        collect_relative_files(&ws.path.join("out-stdio")),
        collect_relative_files(&direct_out)
    );
}
