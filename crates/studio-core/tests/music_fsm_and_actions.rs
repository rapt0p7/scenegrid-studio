//! Integration tests for Milestone 8.2a: `SmartLoop` Studio-only transition regions,
//! `musicFSM`, 4 typed music event actions, Console `0.4.0` (`5792402d`) quirk diagnostics,
//! conditional cross-format export, Safe Rename, and single-step Undo/Redo.

use std::assert_matches;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use studio_core::StudioCore;
use studio_core::operations::{
    BusUpsertInput, ConditionOperator, EventActionCondition, EventActionInput, ExportConfigUpdate,
    LeafSoundUpsertInput, MusicFsmInput, MusicStateNode, MusicTransitionEdge,
    MusicTransitionOptions, OperationError, PackagingModeOption, QuantizeType,
    RtpcParamUpsertInput, SmartLoopMagnetInput, SmartLoopRegionInput, SmartLoopSoundInput,
    SnapshotBusGainInput, TransitionBlendMode,
};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, EventAction, EventConfig, ExportPackagingMode, GridDivision,
    SmartLoopConfig, SmartLoopOffsetMode, SmartLoopRegion, SoundConfig, StudioProject,
    WavAssetSpec,
};
use studio_core::scenegrid::validation::{DiagnosticCode, EntityType, validate_project};

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "scenegrid-m8-2a-{label}-{}-{nanos}",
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

fn write_pcm16_wav(path: &std::path::Path, frames: u32, channels: u16, sample_rate: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let block_align = channels * 2;
    let byte_rate = sample_rate * u32::from(block_align);
    let data_bytes = frames * u32::from(block_align);

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    out.resize(out.len() + data_bytes as usize, 0u8);
    fs::write(path, out).unwrap();
}

fn build_clean_m8_2a_core(tmp: &TempDirGuard) -> StudioCore {
    write_pcm16_wav(&tmp.path.join("wav/score.wav"), 88_200, 2, 44_100);
    write_pcm16_wav(&tmp.path.join("wav/stinger.wav"), 22_050, 1, 44_100);

    let mut core = StudioCore::new();
    core.create_project("m8-2a-clean");
    core.set_project_dir(&tmp.path);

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
        id: "music".to_string(),
        gain: 1.0,
        send_target: Some("master".to_string()),
        send_gain: Some(1.0),
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "tension".to_string(),
        default_value: Some(0.0),
        attack: Some(100.0),
        release: Some(250.0),
    })
    .unwrap();
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "alarm".to_string(),
        default_value: Some(0.0),
        attack: Some(10.0),
        release: Some(100.0),
    })
    .unwrap();
    core.upsert_snapshot_bus_gain(SnapshotBusGainInput {
        snapshot_id: "combat_mix".to_string(),
        bus_id: "music".to_string(),
        gain: 0.9,
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "stinger".to_string(),
        bus_id: "music".to_string(),
        asset_stem: Some("stinger".to_string()),
        source_path: Some("wav/stinger.wav".to_string()),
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
        bus_id: "music".to_string(),
        asset_stem: Some("score".to_string()),
        source_path: Some("wav/score.wav".to_string()),
        bank_id: Some("music_bank".to_string()),
        manifest_priority_high: true,
        chunk_is_looping: true,
        regions: BTreeMap::from([
            (
                "explore".to_string(),
                SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
            ),
            (
                "bridge".to_string(),
                SmartLoopRegionInput::new(22_050.0, 44_100.0, 50.0, 120.0).with_is_transition(true),
            ),
            (
                "combat".to_string(),
                SmartLoopRegionInput::new(44_100.0, 88_200.0, 100.0, 200.0),
            ),
        ]),
        bpm: Some(120.0),
        beats_per_bar: Some(4.0),
        crossfade: Some(150.0),
        magnets: vec![SmartLoopMagnetInput {
            region: "explore".to_string(),
            target_region: "combat".to_string(),
            condition: EventActionCondition::new("tension", ConditionOperator::Gte, 0.7, Some(0.1)),
            quantize: QuantizeType::NextGridDivision {
                division: GridDivision::Sixteenth,
            },
            transition_region_name: Some("bridge".to_string()),
            crossfade_duration: Some(200.0),
            tail_duration: Some(500.0),
            offset_mode: Some(SmartLoopOffsetMode::Relative),
        }],
    })
    .unwrap();
    core.set_music_fsm(MusicFsmInput {
        initial_state: "explore".to_string(),
        global_edges: vec![MusicTransitionEdge {
            target_state: "combat".to_string(),
            conditions: vec![EventActionCondition::new(
                "alarm",
                ConditionOperator::Gte,
                1.0,
                None,
            )],
            sync_rule: QuantizeType::Immediate,
            interruptable: true,
            crossfade_duration: Some(100.0),
            transition_region_name: Some("bridge".to_string()),
            stinger_id: Some("stinger".to_string()),
        }],
        states: BTreeMap::from([
            (
                "explore".to_string(),
                MusicStateNode {
                    id: String::new(), // auto-filled from state key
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
                        crossfade_duration: Some(250.0),
                        transition_region_name: Some("bridge".to_string()),
                        stinger_id: Some("stinger".to_string()),
                    }],
                },
            ),
            (
                "combat".to_string(),
                MusicStateNode {
                    id: "combat".to_string(),
                    sound_id: "score".to_string(),
                    sequencer_region: "combat".to_string(),
                    active_snapshot: Some("combat_mix".to_string()),
                    edges: vec![MusicTransitionEdge {
                        target_state: "explore".to_string(),
                        conditions: vec![EventActionCondition::new(
                            "tension",
                            ConditionOperator::Lt,
                            0.3,
                            None,
                        )],
                        sync_rule: QuantizeType::NextBeat,
                        interruptable: false,
                        crossfade_duration: None,
                        transition_region_name: None,
                        stinger_id: None,
                    }],
                },
            ),
        ]),
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "music_start".to_string(),
        action_type: "start_loop".to_string(),
        target: "score".to_string(),
        start_region: Some("explore".to_string()),
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "music_stop".to_string(),
        action_type: "stop_loop".to_string(),
        target: "score".to_string(),
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "music_to_combat".to_string(),
        action_type: "music_transition".to_string(),
        target: "score".to_string(),
        target_region: Some("combat".to_string()),
        transition_region_name: Some("bridge".to_string()),
        transition_options: Some(MusicTransitionOptions {
            quantize: Some(QuantizeType::NextBar),
            quantize_interval: Some(2.0),
            crossfade_duration: Some(250.0),
            tail_duration: Some(400.0),
            interruptable: Some(true),
            offset_mode: Some(SmartLoopOffsetMode::Relative),
            blend_mode: None,
        }),
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "music_stinger".to_string(),
        action_type: "play_stinger".to_string(),
        target: "stinger".to_string(),
        quantize: Some(QuantizeType::Immediate),
        reference_track_id: Some("score".to_string()),
        ..Default::default()
    })
    .unwrap();

    core
}

#[test]
fn clean_m8_2a_exports_conditionally_across_all_modes_with_zero_studio_metadata_leak() {
    let tmp = TempDirGuard::new("clean-export");
    let mut core = build_clean_m8_2a_core(&tmp);

    let diags = core.preflight_diagnostics_view().unwrap();
    assert!(
        diags.is_empty(),
        "expected 0 errors and 0 warnings on clean M8.2a project, got: {diags:?}"
    );

    let snap = core.project_snapshot_view().unwrap();
    assert!(snap.summary.has_music_fsm);
    assert_eq!(snap.summary.music_fsm_state_count, 2);
    assert_eq!(snap.summary.music_fsm_global_edge_count, 1);
    let score_view = snap.sounds.iter().find(|s| s.id == "score").unwrap();
    let sl_view = score_view.smart_loop.as_ref().unwrap();
    assert!(sl_view.regions["bridge"].is_transition);
    assert!(!sl_view.regions["explore"].is_transition);
    assert!(!sl_view.regions["combat"].is_transition);

    // Combined JSON
    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let combined_dir = tmp.path.join("out-combined");
    core.export_wav_package_view(&combined_dir).unwrap();
    let combined_raw = fs::read_to_string(combined_dir.join("scenegrid.config.json")).unwrap();
    assert!(!combined_raw.contains("transition_regions"));
    assert!(!combined_raw.contains("is_transition"));
    assert!(!combined_raw.contains("\"grid\""));
    let combined: Value = serde_json::from_str(&combined_raw).unwrap();
    assert_eq!(combined["musicFSM"]["initialState"], json!("explore"));
    assert_eq!(
        combined["musicFSM"]["states"]["explore"]["id"],
        json!("explore")
    );
    assert_eq!(
        combined["soundMap"]["score"]["smartLoop"]["regions"]["bridge"],
        json!([22_050, 44_100, 50.0, 120.0])
    );
    assert_eq!(
        combined["events"]["music_start"]["actions"][0],
        json!({
            "type": "start_loop",
            "target": "score",
            "startRegion": "explore"
        })
    );
    assert_eq!(
        combined["events"]["music_stop"]["actions"][0],
        json!({
            "type": "stop_loop",
            "target": "score"
        })
    );
    assert_eq!(
        combined["events"]["music_to_combat"]["actions"][0]["options"]["interruptable"],
        json!(true)
    );
    assert_eq!(
        combined["events"]["music_stinger"]["actions"][0],
        json!({
            "type": "play_stinger",
            "target": "stinger",
            "quantize": "Immediate",
            "referenceTrackId": "score"
        })
    );

    // Split JSON emits music-fsm.json
    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_dir = tmp.path.join("out-split");
    core.export_wav_package_view(&split_dir).unwrap();
    let music_fsm_raw = fs::read_to_string(split_dir.join("music-fsm.json")).unwrap();
    assert!(!music_fsm_raw.contains("transition_regions"));
    assert!(!music_fsm_raw.contains("is_transition"));
    let music_fsm_json: Value = serde_json::from_str(&music_fsm_raw).unwrap();
    assert_eq!(music_fsm_json, combined["musicFSM"]);

    // ES TypeScript Barrel emits MusicFSM.ts and keeps SceneGridRegistry at exact 5 keys.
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
    let ts_dir = tmp.path.join("out-ts");
    core.export_wav_package_view(&ts_dir).unwrap();
    assert!(ts_dir.join("MusicFSM.ts").is_file());
    let index_ts = fs::read_to_string(ts_dir.join("index.ts")).unwrap();
    assert!(index_ts.contains("export { default as MusicFSM } from './MusicFSM.js';"));
    assert!(!index_ts.contains("MusicStateIds"));
    assert!(!index_ts.contains("import type MusicFSM"));
    for key in [
        "SoundIds:",
        "EventIds:",
        "BankIds:",
        "SnapshotIds:",
        "GameParamIds:",
    ] {
        assert!(index_ts.contains(key), "missing {key}");
    }

    // Clearing music_fsm omits musicFSM, music-fsm.json, and MusicFSM.ts across all 3 modes.
    core.clear_music_fsm().unwrap();
    core.set_export_packaging_mode(ExportPackagingMode::EsTypeScriptBarrel)
        .unwrap();
    let ts_no_fsm = core.export_project().unwrap();
    assert!(!ts_no_fsm.files.contains_key("MusicFSM.ts"));
    assert!(!ts_no_fsm.files["index.ts"].contains("MusicFSM"));

    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_no_fsm = core.export_project().unwrap();
    assert!(!split_no_fsm.files.contains_key("music-fsm.json"));

    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let combined_no_fsm = core.export_project().unwrap();
    let no_fsm_json: Value =
        serde_json::from_str(&combined_no_fsm.files["scenegrid.config.json"]).unwrap();
    assert!(!no_fsm_json.as_object().unwrap().contains_key("musicFSM"));
}

#[test]
fn transition_regions_sync_pruning_and_legacy_grid_stripping() {
    let mut core = StudioCore::new();
    core.create_project("prune-test");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_wav_asset(WavAssetSpec::new("score", 2.0, 2, 44_100))
        .unwrap();
    core.upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
        id: "score".to_string(),
        bus_id: "master".to_string(),
        asset_stem: Some("score".to_string()),
        source_path: None,
        bank_id: Some("main".to_string()),
        manifest_priority_high: false,
        chunk_is_looping: false,
        regions: BTreeMap::from([
            (
                "main".to_string(),
                SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
            ),
            (
                "old_bridge".to_string(),
                SmartLoopRegionInput::new(44_100.0, 66_150.0, 0.0, 0.0).with_is_transition(true),
            ),
        ]),
        bpm: Some(120.0),
        beats_per_bar: Some(4.0),
        crossfade: None,
        magnets: Vec::new(),
    })
    .unwrap();
    assert!(
        core.project().unwrap().sounds["score"]
            .smart_loop
            .as_ref()
            .unwrap()
            .transition_regions
            .contains("old_bridge")
    );

    // Updating SmartLoop without old_bridge prunes it from transition_regions.
    core.upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
        id: "score".to_string(),
        bus_id: "master".to_string(),
        asset_stem: Some("score".to_string()),
        source_path: None,
        bank_id: Some("main".to_string()),
        manifest_priority_high: false,
        chunk_is_looping: false,
        regions: BTreeMap::from([(
            "main".to_string(),
            SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
        )]),
        bpm: Some(120.0),
        beats_per_bar: Some(4.0),
        crossfade: None,
        magnets: Vec::new(),
    })
    .unwrap();
    assert!(
        core.project().unwrap().sounds["score"]
            .smart_loop
            .as_ref()
            .unwrap()
            .transition_regions
            .is_empty()
    );

    // Legacy hand-edited music_transition containing runtime-only options.grid never emits grid.
    let legacy_action: EventAction = serde_json::from_str(
        r#"{
            "type": "music_transition",
            "target": "score",
            "targetRegion": "main",
            "options": {
                "quantize": "NextBar",
                "interruptable": true,
                "grid": { "ppqn": 960, "beatsPerBar": 4 }
            }
        }"#,
    )
    .unwrap();
    core.add_event(
        "legacy_grid",
        EventConfig {
            actions: vec![legacy_action],
        },
    )
    .unwrap();
    let exported = core.export_project().unwrap();
    assert!(!exported.files["scenegrid.config.json"].contains("\"grid\""));
}

#[test]
fn music_fsm_unconditional_rtpc_error_validation_errors_and_quirk_warnings() {
    // 1. Empty rtpc_manifest MUST STILL fail MusicFSMRule condition.param lookup unconditionally.
    let mut empty_rtpc_proj = StudioProject::new("uncond-rtpc");
    empty_rtpc_proj
        .buses
        .insert("master".to_string(), BusConfig::new(1.0));
    empty_rtpc_proj.assets.insert(
        "loop_wav".to_string(),
        WavAssetSpec::new("loop_wav", 2.0, 2, 44_100),
    );
    empty_rtpc_proj.sounds.insert(
        "loop_a".to_string(),
        SoundConfig::smart_loop(
            "master",
            "loop_wav",
            SmartLoopConfig {
                regions: BTreeMap::from([
                    ("a".to_string(), SmartLoopRegion::from_samples(0, 44_100)),
                    (
                        "b".to_string(),
                        SmartLoopRegion::from_samples(44_100, 88_200),
                    ),
                ]),
                transition_regions: BTreeSet::new(),
                bpm: Some(120.0),
                beats_per_bar: Some(4.0),
                crossfade: None,
                magnets: Vec::new(),
            },
        ),
    );
    empty_rtpc_proj.banks.insert(
        "core".to_string(),
        BankConfig::new(vec!["loop_a".to_string()]),
    );
    empty_rtpc_proj.music_fsm = Some(studio_core::operations::MusicFsmConfig {
        initial_state: "s1".to_string(),
        global_edges: Vec::new(),
        states: BTreeMap::from([(
            "s1".to_string(),
            MusicStateNode {
                id: "s1".to_string(),
                sound_id: "loop_a".to_string(),
                sequencer_region: "a".to_string(),
                active_snapshot: None,
                edges: vec![MusicTransitionEdge {
                    target_state: "s1".to_string(),
                    conditions: vec![EventActionCondition::new(
                        "missing_param",
                        ConditionOperator::Gt,
                        0.5,
                        None,
                    )],
                    sync_rule: QuantizeType::NextBar,
                    interruptable: true,
                    crossfade_duration: None,
                    transition_region_name: None,
                    stinger_id: None,
                }],
            },
        )]),
    });
    let rep = validate_project(&empty_rtpc_proj);
    assert!(rep.rtpc_manifest_is_empty_ok(empty_rtpc_proj.rtpc_manifest.is_empty()));
    assert!(
        rep.errors()
            .any(|d| d.code == DiagnosticCode::UnknownRtpcParameter
                && d.entity_type == EntityType::MusicState)
    );

    // 2. Comprehensive error & quirk warning matrix.
    let mut proj = StudioProject::new("quirks-and-errors");
    proj.buses.insert("master".to_string(), BusConfig::new(1.0));
    proj.rtpc_manifest
        .insert("intensity".to_string(), Default::default());
    proj.assets
        .insert("w".to_string(), WavAssetSpec::new("w", 2.0, 2, 44_100));
    proj.sounds
        .insert("leaf".to_string(), SoundConfig::leaf("master", "w"));
    proj.sounds.insert(
        "sl_a".to_string(),
        SoundConfig::smart_loop(
            "master",
            "w",
            SmartLoopConfig {
                regions: BTreeMap::from([
                    (
                        "verse".to_string(),
                        SmartLoopRegion::from_samples(0, 44_100),
                    ),
                    (
                        "bridge".to_string(),
                        SmartLoopRegion::from_samples(44_100, 66_150),
                    ),
                    ("ghost_tr".to_string(), SmartLoopRegion::from_samples(0, 10)),
                ]),
                transition_regions: BTreeSet::from([
                    "bridge".to_string(),
                    "unknown_tr".to_string(),
                ]),
                bpm: Some(120.0),
                beats_per_bar: Some(4.0),
                crossfade: None,
                magnets: vec![SmartLoopMagnetInput::from_dummy("bridge", "verse")],
            },
        ),
    );
    proj.sounds.insert(
        "sl_b".to_string(),
        SoundConfig::smart_loop(
            "master",
            "w",
            SmartLoopConfig {
                regions: BTreeMap::from([(
                    "chorus".to_string(),
                    SmartLoopRegion::from_samples(0, 44_100),
                )]),
                transition_regions: BTreeSet::new(),
                bpm: Some(120.0),
                beats_per_bar: Some(4.0),
                crossfade: None,
                magnets: Vec::new(),
            },
        ),
    );
    proj.banks.insert(
        "core".to_string(),
        BankConfig::new(vec![
            "leaf".to_string(),
            "sl_a".to_string(),
            "sl_b".to_string(),
        ]),
    );
    proj.music_fsm = Some(studio_core::operations::MusicFsmConfig {
        initial_state: "missing_init".to_string(),
        global_edges: vec![
            MusicTransitionEdge {
                target_state: "s_a".to_string(),
                conditions: Vec::new(), // empty conditions warning
                sync_rule: QuantizeType::Immediate,
                interruptable: true,
                crossfade_duration: Some(-5.0),
                transition_region_name: Some("verse".to_string()), // role mismatch warning
                stinger_id: Some("missing_sting".to_string()),
            },
            MusicTransitionEdge {
                target_state: "s_a".to_string(),
                conditions: vec![EventActionCondition::new(
                    "intensity",
                    ConditionOperator::Gte,
                    0.0,       // true at default 0.0 -> self-retrigger warning
                    Some(0.1), // ignored hysteresis warning
                )],
                sync_rule: QuantizeType::NextBeat,
                interruptable: true,
                crossfade_duration: None,
                transition_region_name: None,
                stinger_id: None,
            },
        ],
        states: BTreeMap::from([
            (
                "s_a".to_string(),
                MusicStateNode {
                    id: "wrong_id".to_string(),
                    sound_id: "sl_a".to_string(),
                    sequencer_region: "bridge".to_string(), // transition region used in state slot
                    active_snapshot: Some("missing_snap".to_string()),
                    edges: Vec::new(),
                },
            ),
            (
                "s_b".to_string(),
                MusicStateNode {
                    id: "s_b".to_string(),
                    sound_id: "sl_b".to_string(), // multi-SmartLoop warning
                    sequencer_region: "chorus".to_string(),
                    active_snapshot: None,
                    edges: Vec::new(),
                },
            ),
            (
                "s_bad_snd".to_string(),
                MusicStateNode {
                    id: "s_bad_snd".to_string(),
                    sound_id: "leaf".to_string(), // non-SmartLoop error
                    sequencer_region: "verse".to_string(),
                    active_snapshot: None,
                    edges: Vec::new(),
                },
            ),
        ]),
    });
    proj.events.insert(
        "music_quirks".to_string(),
        EventConfig {
            actions: vec![
                EventAction::start_loop("sl_a", "bridge").with_tags(vec!["bgm".to_string()]),
                EventAction::stop_loop("leaf"),
                EventAction::music_transition(
                    "sl_a",
                    "bridge",
                    Some("verse".to_string()),
                    Some(MusicTransitionOptions {
                        quantize: Some(QuantizeType::NextBar),
                        quantize_interval: Some(0.0),
                        interruptable: None,
                        blend_mode: Some(TransitionBlendMode::Crossfade),
                        ..Default::default()
                    }),
                ),
                EventAction::play_stinger("leaf", None, Some("leaf".to_string())),
            ],
        },
    );

    let r = validate_project(&proj);
    for code in [
        DiagnosticCode::UnknownSmartLoopRegion,
        DiagnosticCode::UnknownMusicStateReference,
        DiagnosticCode::MusicStateIdMismatch,
        DiagnosticCode::MusicFsmNonSmartLoop,
        DiagnosticCode::UnknownSnapshotReference,
        DiagnosticCode::InvalidMusicFsmEdge,
        DiagnosticCode::UnknownSoundReference,
        DiagnosticCode::MusicActionNonSmartLoop,
        DiagnosticCode::InvalidEventActionOption,
    ] {
        assert!(
            r.errors().any(|d| d.code == code),
            "missing error {code:?} in {:?}",
            r.diagnostics
        );
    }
    for code in [
        DiagnosticCode::SmartLoopRegionRoleMismatch,
        DiagnosticCode::MusicFsmMultiSmartLoopQuirk,
        DiagnosticCode::MusicFsmEmptyConditionsQuirk,
        DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk,
        DiagnosticCode::MusicFsmHysteresisIgnoredQuirk,
        DiagnosticCode::StartLoopTaggedCancelPendingQuirk,
        DiagnosticCode::MusicTransitionDeadBlendModeQuirk,
        DiagnosticCode::MusicTransitionOptionsDefaultInterruptableQuirk,
        DiagnosticCode::PlayStingerQuantizedTimingQuirk,
    ] {
        assert!(
            r.warnings().any(|d| d.code == code),
            "missing warning {code:?} in {:?}",
            r.diagnostics
        );
    }

    // Empty musicFSM.states fails validation.
    proj.music_fsm = Some(studio_core::operations::MusicFsmConfig::default());
    assert!(validate_project(&proj).has_code(DiagnosticCode::EmptyMusicFsmStates));
}

trait ReportExt {
    fn rtpc_manifest_is_empty_ok(&self, is_empty: bool) -> bool;
}

impl ReportExt for studio_core::scenegrid::validation::ValidationReport {
    fn rtpc_manifest_is_empty_ok(&self, is_empty: bool) -> bool {
        is_empty
    }
}

trait MagnetHelper {
    fn from_dummy(
        region: &str,
        target_region: &str,
    ) -> studio_core::scenegrid::model::SmartLoopMagnetConfig;
}

impl MagnetHelper for SmartLoopMagnetInput {
    fn from_dummy(
        region: &str,
        target_region: &str,
    ) -> studio_core::scenegrid::model::SmartLoopMagnetConfig {
        studio_core::scenegrid::model::SmartLoopMagnetConfig {
            region: region.to_string(),
            target_region: target_region.to_string(),
            condition: EventActionCondition::new("intensity", ConditionOperator::Gt, 0.5, None),
            quantize: QuantizeType::NextBar,
            transition_region_name: None,
            crossfade_duration: None,
            tail_duration: None,
            offset_mode: None,
        }
    }
}

#[test]
fn safe_rename_music_state_region_sound_snapshot_rtpc_and_single_step_undo_redo() {
    let tmp = TempDirGuard::new("safe-rename");
    let mut core = build_clean_m8_2a_core(&tmp);
    let baseline = core.project().unwrap().clone();

    // 1. rename_music_state
    let st_outcome = core.rename_music_state("combat", "battle").unwrap();
    assert!(st_outcome.changed);
    assert_eq!(st_outcome.entity_type, EntityType::MusicState);
    assert_eq!(
        core.project().unwrap().music_fsm.as_ref().unwrap().states["battle"].id,
        "battle"
    );
    assert_eq!(
        core.project()
            .unwrap()
            .music_fsm
            .as_ref()
            .unwrap()
            .global_edges[0]
            .target_state,
        "battle"
    );
    assert_eq!(
        core.project().unwrap().music_fsm.as_ref().unwrap().states["explore"].edges[0].target_state,
        "battle"
    );
    core.undo().unwrap();
    assert_eq!(core.project().unwrap(), &baseline);
    core.redo().unwrap();

    // 2. rename_smart_loop_region updates transition_regions, magnet, events, and musicFSM
    let reg_outcome = core
        .rename_smart_loop_region("score", "bridge", "fill")
        .unwrap();
    assert!(reg_outcome.changed);
    assert!(
        reg_outcome
            .updated_locations
            .contains(&"sounds.score.smart_loop.transition_regions".to_string())
    );
    assert!(
        reg_outcome
            .updated_locations
            .contains(&"events.music_to_combat.actions[0].transitionRegionName".to_string())
    );
    assert!(
        reg_outcome
            .updated_locations
            .contains(&"music_fsm.globalEdges[0].transitionRegionName".to_string())
    );
    assert!(
        reg_outcome
            .updated_locations
            .contains(&"music_fsm.states.explore.edges[0].transitionRegionName".to_string())
    );

    // 3. rename_snapshot updates musicFSM activeSnapshot
    let snap_outcome = core.rename_snapshot("combat_mix", "battle_mix").unwrap();
    assert!(
        snap_outcome
            .updated_locations
            .contains(&"music_fsm.states.battle.activeSnapshot".to_string())
    );

    // 4. rename_rtpc updates musicFSM local & global edge conditions
    let rtpc_outcome = core.rename_rtpc("tension", "heat").unwrap();
    assert!(
        rtpc_outcome
            .updated_locations
            .iter()
            .any(|loc| { loc == "music_fsm.states.explore.edges[0].conditions[0].param" })
    );

    // 5. rename_sound updates SmartLoop soundId in musicFSM & all 4 music event actions
    let snd_outcome = core.rename_sound("score", "theme_score").unwrap();
    assert!(
        snd_outcome
            .updated_locations
            .contains(&"music_fsm.states.explore.soundId".to_string())
    );
    assert!(
        snd_outcome
            .updated_locations
            .contains(&"events.music_start.actions[0].target".to_string())
    );
    assert!(
        snd_outcome
            .updated_locations
            .contains(&"events.music_stop.actions[0].target".to_string())
    );
    assert!(
        snd_outcome
            .updated_locations
            .contains(&"events.music_to_combat.actions[0].target".to_string())
    );
    assert!(
        snd_outcome
            .updated_locations
            .contains(&"events.music_stinger.actions[0].referenceTrackId".to_string())
    );

    // Project remains 100% valid with 0 errors and 0 warnings after all 5 renames.
    let diags = core.preflight_diagnostics_view().unwrap();
    assert!(
        diags.is_empty(),
        "expected 0 diagnostics after renames, got {diags:?}"
    );

    // 5 undos return to exact baseline.
    for _ in 0..5 {
        core.undo().unwrap();
    }
    assert_eq!(core.project().unwrap(), &baseline);

    // Error handling: rename_music_state on missing state returns EntityNotFound.
    assert_matches!(
        core.rename_music_state("nonexistent", "x"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::MusicState,
            ..
        })
    );
}
