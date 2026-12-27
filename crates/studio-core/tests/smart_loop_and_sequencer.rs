//! Integration tests for Milestone 8.1a: `SmartLoop`, `QuantizeType`, `Scatterer.sync`,
//! `sequencer.ppqn`, deterministic cross-format exports, Safe Rename, and Undo/Redo.

use std::assert_matches;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use studio_core::StudioCore;
use studio_core::operations::{
    BankUpsertInput, BusUpsertInput, ConditionOperator, ContainerSourceItem, EventActionCondition,
    ExportConfigUpdate, LeafSoundUpsertInput, OperationError, PackagingModeOption,
    RtpcParamUpsertInput, ScattererSoundUpsertInput, SmartLoopMagnetInput, SmartLoopRegionInput,
    SmartLoopSoundInput,
};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, ExportPackagingMode, GridDivision, QuantizeType, RtpcBinding, RtpcCurve,
    RtpcCurvePresetType, RtpcTargetProperty, ScattererConfig, ScattererSyncConfig, SequencerConfig,
    SequencerPpqn, SmartLoopConfig, SmartLoopMagnetConfig, SmartLoopOffsetMode, SmartLoopRegion,
    SoundConfig, SoundDuckingConfig, StudioProject, VariationConfig, VoiceConfig, WavAssetSpec,
};
use studio_core::scenegrid::validation::{DiagnosticCode, validate_project};

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "scenegrid-m8-1a-{label}-{}-{nanos}",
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

fn build_clean_m8_1a_core(tmp: &TempDirGuard) -> StudioCore {
    write_pcm16_wav(&tmp.path.join("wav/music_bed.wav"), 88_200, 2, 44_100);
    write_pcm16_wav(&tmp.path.join("wav/sparkle.wav"), 44_100, 1, 44_100);

    let mut core = StudioCore::new();
    core.create_project("m8-1a-clean");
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
        gain: 0.9,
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
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "sparkle".to_string(),
        bus_id: "music".to_string(),
        asset_stem: None,
        source_path: Some("wav/sparkle.wav".to_string()),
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
        id: "music_bed".to_string(),
        bus_id: "music".to_string(),
        asset_stem: Some("music_bed".to_string()),
        source_path: Some("wav/music_bed.wav".to_string()),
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
                SmartLoopRegionInput::new(22_050.0, 44_100.0, 50.0, 120.0),
            ),
            (
                "combat".to_string(),
                SmartLoopRegionInput::new(44_100.0, 88_200.0, 100.0, 250.0),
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
    core.upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
        id: "ambient_sparkle".to_string(),
        sources: vec![ContainerSourceItem::SoundId("sparkle".to_string())],
        spawn_rate: [250.0, 1000.0],
        scatter_distance: Some([1.0, 8.0]),
        max_polyphony: Some(3),
        sync: Some(ScattererSyncConfig {
            quantize: QuantizeType::ExactPulse {
                pulse_offset: 240.0,
            },
            reference_track_id: "music_bed".to_string(),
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

    core
}

#[test]
fn region_tuple_input_normalization_exports_exact_4_elements_and_sequencer_combined_only() {
    let tmp = TempDirGuard::new("export-formats");

    // Verify 2-, 3-, and 4-element region arrays all deserialize cleanly and normalize to 4-element export.
    let r2: SmartLoopRegion = serde_json::from_str("[100, 2000]").unwrap();
    assert_eq!(r2, SmartLoopRegion::new(100.0, 2000.0, 0.0, 0.0));
    assert_eq!(
        serde_json::to_value(r2).unwrap(),
        json!([100, 2000, 0.0, 0.0])
    );

    let r3: SmartLoopRegion = serde_json::from_str("[100, 2000, 25.5]").unwrap();
    assert_eq!(r3, SmartLoopRegion::new(100.0, 2000.0, 25.5, 0.0));
    assert_eq!(
        serde_json::to_value(r3).unwrap(),
        json!([100, 2000, 25.5, 0.0])
    );

    let r4: SmartLoopRegion = serde_json::from_str("[100, 2000, 25.5, 80.25]").unwrap();
    assert_eq!(r4, SmartLoopRegion::new(100.0, 2000.0, 25.5, 80.25));
    assert_eq!(
        serde_json::to_value(r4).unwrap(),
        json!([100, 2000, 25.5, 80.25])
    );

    assert!(serde_json::from_str::<SmartLoopRegion>("[100]").is_err());
    assert!(serde_json::from_str::<SmartLoopRegion>("[1, 2, 3, 4, 5]").is_err());

    let mut core = build_clean_m8_1a_core(&tmp);
    let diags = core.preflight_diagnostics_view().unwrap();
    assert!(diags.is_empty(), "expected 0 diagnostics, got {diags:?}");

    // 1) Combined JSON + CLI aliases.json
    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::CombinedJson,
        asset_base_url: "assets".to_string(),
        emit_bank_id: false,
        emit_cli_handoff: true,
        emit_registry_augmentation: false,
        export_output_dir: None,
        ram_quota_mb: Some(32.0),
        global_voice_limit: Some(16),
        seed: Some(7),
    })
    .unwrap();
    let combined_dir = tmp.path.join("out-combined");
    let combined = core.export_wav_package_view(&combined_dir).unwrap();
    assert!(combined.warnings.is_empty());

    let cfg: Value = serde_json::from_str(
        &fs::read_to_string(combined_dir.join("scenegrid.config.json")).unwrap(),
    )
    .unwrap();
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(combined_dir.join("sound-manifest.json")).unwrap(),
    )
    .unwrap();
    let sizes: Value =
        serde_json::from_str(&fs::read_to_string(combined_dir.join("audio-sizes.json")).unwrap())
            .unwrap();
    let aliases: Value =
        serde_json::from_str(&fs::read_to_string(combined_dir.join("aliases.json")).unwrap())
            .unwrap();

    // Sequencer present in Combined JSON.
    assert_eq!(cfg["sequencer"], json!({ "ppqn": 480 }));

    // SmartLoop emitted strictly with busId and smartLoop (no Leaf/Base fields).
    let sl = cfg["soundMap"]["music_bed"].as_object().unwrap();
    assert_eq!(sl.len(), 2);
    assert!(sl.contains_key("busId"));
    assert!(sl.contains_key("smartLoop"));
    assert_eq!(
        sl["smartLoop"]["regions"]["explore"],
        json!([0, 44_100, 0.0, 0.0])
    );
    assert_eq!(
        sl["smartLoop"]["regions"]["bridge"],
        json!([22_050, 44_100, 50.0, 120.0])
    );
    assert_eq!(
        sl["smartLoop"]["regions"]["combat"],
        json!([44_100, 88_200, 100.0, 250.0])
    );
    assert_eq!(sl["smartLoop"]["bpm"], json!(120.0));
    assert_eq!(sl["smartLoop"]["beatsPerBar"], json!(4.0));
    assert_eq!(sl["smartLoop"]["crossfade"], json!(150.0));
    assert_eq!(
        sl["smartLoop"]["magnets"][0]["condition"]["param"],
        json!("tension")
    );
    assert_eq!(
        sl["smartLoop"]["magnets"][0]["quantize"],
        json!({ "type": "NextGridDivision", "division": "1/16" })
    );
    assert_eq!(
        sl["smartLoop"]["magnets"][0]["offsetMode"],
        json!("Relative")
    );

    // SmartLoop included in manifest, audio-sizes, aliases, and banks.
    assert_eq!(
        manifest["music_bed"],
        json!({ "url": "assets/music_bed.wav", "priority": "high" })
    );
    assert!(sizes["music_bed"].as_f64().unwrap() > 0.0);
    assert_eq!(
        aliases["music_bed"],
        json!({ "file": "music_bed", "priority": "high", "isLooping": true })
    );
    assert!(
        cfg["banks"]["music_bank"]["sounds"]
            .as_array()
            .unwrap()
            .contains(&json!("music_bed"))
    );

    // Scatterer.sync emitted cleanly.
    assert_eq!(
        cfg["soundMap"]["ambient_sparkle"]["sync"],
        json!({
            "quantize": { "type": "ExactPulse", "pulseOffset": 240 },
            "referenceTrackId": "music_bed"
        })
    );
    assert!(manifest.get("ambient_sparkle").is_none());

    // 2) Split JSON: NO sequencer.json; sound-map.json matches Combined soundMap identically.
    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_dir = tmp.path.join("out-split");
    core.export_wav_package_view(&split_dir).unwrap();
    assert!(!split_dir.join("sequencer.json").exists());
    let split_sound_map: Value =
        serde_json::from_str(&fs::read_to_string(split_dir.join("sound-map.json")).unwrap())
            .unwrap();
    assert_eq!(split_sound_map, cfg["soundMap"]);

    // 3) ES TypeScript Barrel: NO Sequencer.ts; SceneGridRegistry stays at exact 5 keys.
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
    assert!(!ts_dir.join("Sequencer.ts").exists());
    let index_ts = fs::read_to_string(ts_dir.join("index.ts")).unwrap();
    for expected_key in [
        "SoundIds:",
        "EventIds:",
        "BankIds:",
        "SnapshotIds:",
        "GameParamIds:",
    ] {
        assert!(index_ts.contains(expected_key), "missing {expected_key}");
    }
    assert!(!index_ts.contains("Sequencer"));
    assert!(!index_ts.contains("RegionIds"));
    assert!(!index_ts.contains("MusicStateIds"));
    let sound_map_ts = fs::read_to_string(ts_dir.join("SoundMap.ts")).unwrap();
    assert!(sound_map_ts.contains("\"smartLoop\""));
    assert!(sound_map_ts.contains("\"referenceTrackId\": \"music_bed\""));

    // Clearing sequencer omits "sequencer" from Combined JSON.
    core.clear_sequencer_config().unwrap();
    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let no_seq = core.export_project().unwrap();
    let no_seq_json: Value = serde_json::from_str(&no_seq.files["scenegrid.config.json"]).unwrap();
    assert!(!no_seq_json.as_object().unwrap().contains_key("sequencer"));
}

#[test]
fn sequencer_ppqn_accepts_only_96_192_480_960() {
    for valid in [96u16, 192, 480, 960] {
        let parsed: SequencerConfig = serde_json::from_str(&format!(r#"{{"ppqn":{valid}}}"#))
            .expect("valid ppqn must deserialize");
        assert_eq!(parsed.ppqn.as_u16(), valid);
    }
    for invalid in [0, 48, 100, 240, 500, 1024, -480] {
        assert!(
            serde_json::from_str::<SequencerConfig>(&format!(r#"{{"ppqn":{invalid}}}"#)).is_err(),
            "expected ppqn={invalid} to fail deserialization"
        );
    }
}

#[test]
fn smart_loop_and_scatterer_sync_validation_errors_and_quirk_warnings() {
    let mut proj = StudioProject::new("validation-matrix");
    proj.buses.insert("master".to_string(), BusConfig::new(1.0));
    proj.rtpc_manifest
        .insert("declared".to_string(), Default::default());
    proj.assets.insert(
        "loop48".to_string(),
        WavAssetSpec::new("loop48", 1.0, 2, 48_000),
    );
    proj.assets.insert(
        "tiny".to_string(),
        WavAssetSpec::new("tiny", 0.5, 1, 44_100),
    );
    proj.sounds
        .insert("leaf".to_string(), SoundConfig::leaf("master", "tiny"));

    // SmartLoop with quirk warnings only (missing bpm + 48 kHz sample rate).
    let quirk_sl = SoundConfig::smart_loop(
        "master",
        "loop48",
        SmartLoopConfig {
            regions: BTreeMap::from([("a".to_string(), SmartLoopRegion::from_samples(0, 24_000))]),
            transition_regions: BTreeSet::new(),
            bpm: None,
            beats_per_bar: Some(4.0),
            crossfade: None,
            magnets: Vec::new(),
        },
    );
    proj.sounds.insert("quirk_sl".to_string(), quirk_sl);

    // Invalid SmartLoop covering every error rule.
    let mut bad_sl = SoundConfig::smart_loop(
        "missing_bus",
        "tiny",
        SmartLoopConfig {
            regions: BTreeMap::from([
                (
                    "bad_range".to_string(),
                    SmartLoopRegion::new(500.0, 100.0, -5.0, -1.0),
                ),
                (
                    "overflow".to_string(),
                    SmartLoopRegion::new(0.5, 99_999.0, 0.0, 0.0),
                ),
            ]),
            transition_regions: BTreeSet::new(),
            bpm: Some(0.0),
            beats_per_bar: Some(-2.0),
            crossfade: Some(-10.0),
            magnets: vec![SmartLoopMagnetConfig {
                region: "ghost_src".to_string(),
                target_region: "ghost_dst".to_string(),
                condition: EventActionCondition::new(
                    "undeclared_param",
                    ConditionOperator::Gt,
                    f64::NAN,
                    Some(-0.2),
                ),
                quantize: QuantizeType::ExactPulse { pulse_offset: 1.5 },
                transition_region_name: Some("ghost_tr".to_string()),
                crossfade_duration: Some(-3.0),
                tail_duration: Some(-4.0),
                offset_mode: None,
            }],
        },
    );
    bad_sl.is_loop = Some(true);
    bad_sl.variation = Some(VariationConfig::default());
    bad_sl.voice = Some(VoiceConfig::default());
    bad_sl.ducking = Some(SoundDuckingConfig::default());
    bad_sl.tail = Some("leaf".to_string());
    bad_sl.has_panner = Some(true);
    bad_sl.rtpc.insert(
        RtpcTargetProperty::Gain,
        RtpcBinding::new(
            "declared",
            RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0),
        ),
    );
    proj.sounds.insert("bad_sl".to_string(), bad_sl);

    // Empty regions SmartLoop.
    proj.sounds.insert(
        "empty_sl".to_string(),
        SoundConfig::smart_loop("master", "tiny", SmartLoopConfig::default()),
    );

    // Scatterer.sync referencing a Leaf sound with Immediate quantize must still fail ScattererSyncNonSmartLoop.
    proj.sounds.insert(
        "bad_sync_sct".to_string(),
        SoundConfig::scatterer(ScattererConfig {
            sources: vec![ContainerSourceItem::SoundId("leaf".to_string())],
            spawn_rate: [100.0, 200.0],
            scatter_distance: None,
            max_polyphony: None,
            sync: Some(ScattererSyncConfig {
                quantize: QuantizeType::Immediate,
                reference_track_id: "leaf".to_string(),
            }),
        }),
    );

    proj.banks.insert(
        "core".to_string(),
        BankConfig::new(vec!["leaf".to_string(), "quirk_sl".to_string()]),
    );

    let report = validate_project(&proj);
    assert!(!report.is_valid());

    // Verify quirk warnings on quirk_sl.
    assert!(
        report.warnings().any(
            |d| d.entity_id == "quirk_sl" && d.code == DiagnosticCode::SmartLoopMissingBpmQuirk
        )
    );
    assert!(
        report.warnings().any(
            |d| d.entity_id == "quirk_sl" && d.code == DiagnosticCode::SmartLoopSampleRateQuirk
        )
    );

    // Verify all expected errors.
    for (entity_id, code) in [
        ("bad_sl", DiagnosticCode::UnknownBusReference),
        ("bad_sl", DiagnosticCode::InvalidSoundOption),
        ("bad_sl", DiagnosticCode::UnsupportedRtpcTarget),
        ("bad_sl", DiagnosticCode::InvalidSmartLoopOption),
        ("bad_sl", DiagnosticCode::InvalidSmartLoopRegion),
        ("bad_sl", DiagnosticCode::UnknownSmartLoopRegion),
        ("bad_sl", DiagnosticCode::UnknownRtpcParameter),
        ("bad_sl", DiagnosticCode::InvalidSmartLoopMagnet),
        ("bad_sl", DiagnosticCode::InvalidQuantize),
        ("bad_sl", DiagnosticCode::SoundMissingFromBanks),
        ("empty_sl", DiagnosticCode::EmptySmartLoopRegions),
        ("bad_sync_sct", DiagnosticCode::ScattererSyncNonSmartLoop),
    ] {
        assert!(
            report
                .errors()
                .any(|d| d.entity_id == entity_id && d.code == code),
            "missing error ({entity_id}, {code:?}) in {:?}",
            report.diagnostics
        );
    }

    // Also verify StudioCore::upsert_sound_rtpc_binding rejects SmartLoop with UnsupportedRtpcTarget.
    let mut core = StudioCore::new();
    core.create_project("rtpc-guard");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_wav_asset(WavAssetSpec::new("tiny", 0.5, 1, 44_100))
        .unwrap();
    core.add_sound(
        "sl",
        SoundConfig::smart_loop(
            "master",
            "tiny",
            SmartLoopConfig {
                regions: BTreeMap::from([("r".to_string(), SmartLoopRegion::from_samples(0, 100))]),
                bpm: Some(120.0),
                ..Default::default()
            },
        ),
    )
    .unwrap();
    let err = core
        .upsert_sound_rtpc_binding(
            "sl",
            RtpcTargetProperty::Gain,
            RtpcBinding::new(
                "declared",
                RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0),
            ),
        )
        .unwrap_err();
    match err {
        OperationError::ValidationFailed(r) => {
            assert!(r.has_code(DiagnosticCode::UnsupportedRtpcTarget));
        }
        other => panic!("expected ValidationFailed(UnsupportedRtpcTarget), got {other:?}"),
    }

    // On-disk WAV bound check catches endSample > actual sample_frames.
    let tmp = TempDirGuard::new("wav-bounds");
    write_pcm16_wav(&tmp.path.join("short.wav"), 1_000, 1, 44_100);
    let mut disk_core = StudioCore::new();
    disk_core.create_project("disk-bounds");
    disk_core.set_project_dir(&tmp.path);
    disk_core.add_bus("master", BusConfig::new(1.0)).unwrap();
    disk_core
        .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "short".to_string(),
            bus_id: "master".to_string(),
            asset_stem: None,
            source_path: Some("short.wav".to_string()),
            bank_id: Some("main".to_string()),
            manifest_priority_high: false,
            chunk_is_looping: false,
            regions: BTreeMap::from([(
                "r".to_string(),
                SmartLoopRegionInput::new(0.0, 2_000.0, 0.0, 0.0),
            )]),
            bpm: Some(120.0),
            beats_per_bar: Some(4.0),
            crossfade: None,
            magnets: Vec::new(),
        })
        .unwrap();
    disk_core
        .upsert_bank_from_input(BankUpsertInput {
            id: "main".to_string(),
            sounds: vec!["short".to_string()],
        })
        .unwrap();
    let disk_err = disk_core
        .plan_wav_package_export(tmp.path.join("out"))
        .unwrap_err();
    match disk_err {
        OperationError::ValidationFailed(r) => {
            assert!(r.has_code(DiagnosticCode::InvalidSmartLoopRegion));
        }
        other => panic!("expected InvalidSmartLoopRegion, got {other:?}"),
    }
}

#[test]
fn safe_rename_region_rtpc_bus_sound_and_single_step_undo_redo() {
    let tmp = TempDirGuard::new("safe-rename");
    let mut core = build_clean_m8_1a_core(&tmp);
    let before_all = core.project().unwrap().clone();

    // 1. rename_smart_loop_region updates region key + magnet targetRegion + transitionRegionName.
    let reg_outcome = core
        .rename_smart_loop_region("music_bed", "bridge", "fill")
        .unwrap();
    assert!(reg_outcome.changed);
    assert_eq!(reg_outcome.updated_references, 1);
    assert_eq!(
        reg_outcome.updated_locations,
        vec!["sounds.music_bed.smart_loop.magnets[0].transitionRegionName"]
    );
    let sl = core.project().unwrap().sounds["music_bed"]
        .smart_loop
        .as_ref()
        .unwrap();
    assert!(sl.regions.contains_key("fill"));
    assert!(!sl.regions.contains_key("bridge"));
    assert_eq!(
        sl.magnets[0].transition_region_name.as_deref(),
        Some("fill")
    );

    // Undo restores bridge in 1 step.
    core.undo().unwrap();
    assert_eq!(core.project().unwrap(), &before_all);
    core.redo().unwrap();

    // 2. rename_rtpc updates SmartLoop.magnets[].condition.param.
    let rtpc_outcome = core.rename_rtpc("tension", "heat").unwrap();
    assert!(rtpc_outcome.changed);
    assert!(
        rtpc_outcome
            .updated_locations
            .contains(&"sounds.music_bed.smart_loop.magnets[0].condition.param".to_string())
    );
    assert_eq!(
        core.project().unwrap().sounds["music_bed"]
            .smart_loop
            .as_ref()
            .unwrap()
            .magnets[0]
            .condition
            .param,
        "heat"
    );

    // 3. rename_sound updates SmartLoop explicit_stem_mapping, banks, and Scatterer.sync.referenceTrackId.
    let snd_outcome = core.rename_sound("music_bed", "theme_loop").unwrap();
    assert!(snd_outcome.changed);
    assert!(core.project().unwrap().sounds["theme_loop"].explicit_stem_mapping);
    assert_eq!(
        core.project().unwrap().sounds["theme_loop"].asset_stem,
        "music_bed"
    );
    assert_eq!(
        core.project().unwrap().sounds["ambient_sparkle"]
            .scatterer
            .as_ref()
            .unwrap()
            .sync
            .as_ref()
            .unwrap()
            .reference_track_id,
        "theme_loop"
    );
    assert!(
        snd_outcome
            .updated_locations
            .contains(&"sounds.ambient_sparkle.scatterer.sync.referenceTrackId".to_string())
    );

    // 4. rename_bus updates SmartLoop.bus_id.
    let bus_outcome = core.rename_bus("music", "bgm").unwrap();
    assert!(bus_outcome.changed);
    assert_eq!(core.project().unwrap().sounds["theme_loop"].bus_id, "bgm");

    // 5. Undo all 4 renames cleanly back to exact baseline.
    for _ in 0..4 {
        core.undo().unwrap();
    }
    assert_eq!(core.project().unwrap(), &before_all);

    // Non-SmartLoop sound rejected by rename_smart_loop_region.
    assert_matches!(
        core.rename_smart_loop_region("sparkle", "a", "b"),
        Err(OperationError::ValidationFailed(_))
    );
}

#[test]
fn exact_pulse_zero_boundary_is_valid_and_invalid_values_rejected() {
    let tmp = TempDirGuard::new("quantize-boundary");
    let core = build_clean_m8_1a_core(&tmp);
    let base_project = core.project().unwrap().clone();

    // ExactPulse { pulse_offset: 0.0 } is valid on both Scatterer sync and SmartLoop magnet.
    let mut valid_zero = base_project.clone();
    valid_zero
        .sounds
        .get_mut("ambient_sparkle")
        .unwrap()
        .scatterer
        .as_mut()
        .unwrap()
        .sync
        .as_mut()
        .unwrap()
        .quantize = QuantizeType::ExactPulse { pulse_offset: 0.0 };
    valid_zero
        .sounds
        .get_mut("music_bed")
        .unwrap()
        .smart_loop
        .as_mut()
        .unwrap()
        .magnets[0]
        .quantize = QuantizeType::ExactPulse { pulse_offset: 0.0 };
    let valid_report = validate_project(&valid_zero);
    assert!(
        valid_report.is_valid(),
        "expected ExactPulse(0.0) to be valid, got errors: {:?}",
        valid_report.errors().collect::<Vec<_>>()
    );
    assert!(!valid_report.has_code(DiagnosticCode::InvalidQuantize));

    // Negative, fractional, and non-finite pulseOffset values must be rejected.
    for bad_offset in [-1.0, 0.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut invalid = base_project.clone();
        invalid
            .sounds
            .get_mut("ambient_sparkle")
            .unwrap()
            .scatterer
            .as_mut()
            .unwrap()
            .sync
            .as_mut()
            .unwrap()
            .quantize = QuantizeType::ExactPulse {
            pulse_offset: bad_offset,
        };
        let report = validate_project(&invalid);
        assert!(
            report.errors().any(|d| {
                d.code == DiagnosticCode::InvalidQuantize
                    && d.field_path == "sounds.ambient_sparkle.scatterer.sync.quantize.pulseOffset"
            }),
            "expected InvalidQuantize for pulse_offset={bad_offset:?}, got: {:?}",
            report.diagnostics
        );
    }
}
