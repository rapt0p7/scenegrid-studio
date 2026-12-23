//! Integration tests for SceneGrid Studio Milestone 8 SmartLoop, sequencer, Scatterer.sync,
//! musicFSM, music event actions, and cross-format compatibility.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use studio_core::StudioCore;
use studio_core::operations::OperationError;
use studio_core::scenegrid::model::ExportPackagingMode;
use studio_core::scenegrid::validation::{DiagnosticCode, DiagnosticSeverity, EntityType};

fn fixture_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(relative)
}

fn load_core_from_fixture(fixture_subpath: &str) -> StudioCore {
    let path = fixture_dir(fixture_subpath);
    let mut core = StudioCore::new();
    core.open_project_file(&path)
        .unwrap_or_else(|err| panic!("failed to open fixture '{}': {err}", path.display()));
    core
}

fn read_json_value(path: &Path) -> Value {
    let raw = fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("failed to read '{}': {err}", path.display()));
    serde_json::from_str(&raw)
        .unwrap_or_else(|err| panic!("invalid JSON in '{}': {err}", path.display()))
}

fn assert_no_studio_metadata_leaks(file_name: &str, content: &str) {
    let forbidden_tokens = [
        "studio_format_version",
        "studioFormatVersion",
        "target_console_version",
        "targetConsoleVersion",
        "target_console_commit",
        "targetConsoleCommit",
        "project_name",
        "project_paths",
        "export_settings",
        "source_wav_dir",
        "export_output_dir",
        "emit_registry_augmentation",
        "emitRegistryAugmentation",
        "transition_regions",
        "transitionRegions",
        "is_transition",
        "isTransition",
    ];

    for token in forbidden_tokens {
        assert!(
            !content.contains(token),
            "SceneGrid output '{file_name}' leaked Studio metadata field '{token}'"
        );
    }
}

fn assert_bundle_matches_golden(core: &StudioCore, expected_dir: &Path) {
    let bundle = core
        .export_project()
        .expect("valid M8 project fixture should export cleanly");
    assert!(
        bundle.warnings.is_empty(),
        "expected 0 export warnings, got {:?}",
        bundle.warnings
    );

    let repeat_bundle = core
        .export_project()
        .expect("repeated M8 project export should succeed");
    assert_eq!(
        repeat_bundle.files,
        bundle.files,
        "repeated export was not deterministic for {}",
        expected_dir.display()
    );

    let mut expected_files = BTreeSet::new();
    for entry in fs::read_dir(expected_dir)
        .unwrap_or_else(|err| panic!("failed to read '{}': {err}", expected_dir.display()))
    {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            expected_files.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }

    let actual_files: BTreeSet<String> = bundle.files.keys().cloned().collect();
    assert_eq!(
        actual_files,
        expected_files,
        "emitted file set mismatch for {}",
        expected_dir.display()
    );

    for file_name in expected_files {
        let expected_path = expected_dir.join(&file_name);
        let actual_content = &bundle.files[&file_name];

        if file_name.ends_with(".json") {
            let expected_json = read_json_value(&expected_path);
            let actual_json: Value = serde_json::from_str(actual_content)
                .unwrap_or_else(|err| panic!("emitted '{file_name}' is not valid JSON: {err}"));
            assert_eq!(
                actual_json, expected_json,
                "structural JSON mismatch in '{file_name}'"
            );
        }

        let expected_raw = fs::read_to_string(&expected_path)
            .unwrap()
            .replace("\r\n", "\n");
        let actual_normalized = actual_content.replace("\r\n", "\n");
        assert_eq!(
            actual_normalized, expected_raw,
            "golden snapshot mismatch in '{file_name}'"
        );

        assert_no_studio_metadata_leaks(&file_name, actual_content);
    }
}

#[test]
fn m8_music_and_smartloop_exports_byte_identically_with_zero_diagnostics() {
    let mut core = load_core_from_fixture("m8-music-and-smartloop/project.studio.json");
    assert!(
        core.project()
            .unwrap()
            .export_settings
            .emit_registry_augmentation,
        "M8 golden fixture should enable emit_registry_augmentation by default"
    );

    let report = core.preflight_validate().unwrap();
    assert!(report.is_valid(), "unexpected errors: {report:?}");
    assert_eq!(
        report.errors().count(),
        0,
        "unexpected errors: {:?}",
        report.diagnostics
    );
    assert_eq!(
        report.warnings().count(),
        0,
        "unexpected warnings: {:?}",
        report.diagnostics
    );

    for (mode, subdir) in [
        (ExportPackagingMode::CombinedJson, "combined"),
        (ExportPackagingMode::SplitJson, "split"),
        (ExportPackagingMode::EsTypeScriptBarrel, "ts-barrel"),
    ] {
        core.set_export_packaging_mode(mode).unwrap();
        assert_bundle_matches_golden(
            &core,
            &fixture_dir("m8-music-and-smartloop/expected").join(subdir),
        );
    }

    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let combined_bundle = core.export_project().unwrap();
    let combined_raw = &combined_bundle.files["scenegrid.config.json"];
    let combined: Value = serde_json::from_str(combined_raw).unwrap();

    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_bundle = core.export_project().unwrap();
    assert!(split_bundle.files.contains_key("music-fsm.json"));
    assert!(split_bundle.files.contains_key("rtpc-manifest.json"));
    assert!(!split_bundle.files.contains_key("sequencer.json"));

    let mapping = [
        ("buses", "buses.json"),
        ("snapshots", "snapshots.json"),
        ("soundMap", "sound-map.json"),
        ("events", "events.json"),
        ("banks", "banks.json"),
        ("rtpcManifest", "rtpc-manifest.json"),
        ("musicFSM", "music-fsm.json"),
        ("manifest", "sound-manifest.json"),
        ("precalculatedSizes", "audio-sizes.json"),
    ];

    for (combined_key, split_file) in mapping {
        let split_val: Value = serde_json::from_str(&split_bundle.files[split_file]).unwrap();
        assert_eq!(
            split_val, combined[combined_key],
            "split '{split_file}' diverged from combined.{combined_key}"
        );
    }

    // Combined-only sequencer config.
    assert_eq!(combined["sequencer"], json!({ "ppqn": 480 }));

    // SmartLoop regions must always export as exact 4-element numeric tuples.
    let smart_loop = &combined["soundMap"]["music_theme"]["smartLoop"];
    assert!(smart_loop.get("transition_regions").is_none());
    assert!(smart_loop.get("transitionRegions").is_none());
    let regions = smart_loop["regions"].as_object().unwrap();
    assert_eq!(regions.len(), 3);
    for (region_id, tuple) in regions {
        let arr = tuple
            .as_array()
            .unwrap_or_else(|| panic!("region '{region_id}' must be an array"));
        assert_eq!(
            arr.len(),
            4,
            "region '{region_id}' must serialize as a 4-element tuple, got {arr:?}"
        );
        assert!(
            arr.iter().all(Value::is_number),
            "region '{region_id}' elements must all be numbers, got {arr:?}"
        );
    }
    assert_eq!(regions["bridge"], json!([4410, 6615, 0.0, 0.0]));

    // Scatterer.sync references SmartLoop track.
    assert_eq!(
        combined["soundMap"]["ambient_grains"]["sync"],
        json!({
            "quantize": "NextBeat",
            "referenceTrackId": "music_theme"
        })
    );

    // All 4 typed music event actions are present without options.grid or options.blendMode.
    assert_eq!(
        combined["events"]["start_music"]["actions"][0]["type"],
        "start_loop"
    );
    assert!(
        combined["events"]["start_music"]["actions"][0]
            .get("tags")
            .is_none()
    );
    assert_eq!(
        combined["events"]["stop_music"]["actions"][0]["type"],
        "stop_loop"
    );
    let transition_action = &combined["events"]["enter_combat_music"]["actions"][0];
    assert_eq!(transition_action["type"], "music_transition");
    assert_eq!(transition_action["options"]["interruptable"], true);
    assert!(transition_action["options"].get("grid").is_none());
    assert!(transition_action["options"].get("blendMode").is_none());
    assert_eq!(
        combined["events"]["enter_combat_music"]["actions"][1]["type"],
        "play_stinger"
    );
    assert_eq!(
        combined["events"]["enter_combat_music"]["actions"][1]["quantize"],
        "Immediate"
    );

    // Verify TS Barrel emits MusicFSM.ts, RTPCManifest.ts, NO Sequencer.ts, and exact 5-key SceneGridRegistry.
    core.set_export_packaging_mode(ExportPackagingMode::EsTypeScriptBarrel)
        .unwrap();
    let ts_bundle = core.export_project().unwrap();
    assert!(ts_bundle.files.contains_key("MusicFSM.ts"));
    assert!(ts_bundle.files.contains_key("RTPCManifest.ts"));
    assert!(!ts_bundle.files.contains_key("Sequencer.ts"));
    let index_ts = &ts_bundle.files["index.ts"];
    assert!(index_ts.contains("import type RTPCManifest from './RTPCManifest.js';"));
    assert!(index_ts.contains("export { default as RTPCManifest } from './RTPCManifest.js';"));
    assert!(index_ts.contains("export { default as MusicFSM } from './MusicFSM.js';"));
    assert!(index_ts.contains("SoundIds: keyof typeof SoundMap;"));
    assert!(index_ts.contains("EventIds: keyof typeof Events;"));
    assert!(index_ts.contains("BankIds: keyof typeof BankManifest;"));
    assert!(index_ts.contains("SnapshotIds: keyof typeof Snapshots;"));
    assert!(index_ts.contains("GameParamIds: keyof typeof RTPCManifest;"));
    assert!(!index_ts.contains("MusicStateIds"));

    // Verify disabling emit_registry_augmentation produces a standalone barrel while keeping MusicFSM.ts & RTPCManifest.ts.
    let mut settings = core.project().unwrap().export_settings.clone();
    settings.emit_registry_augmentation = false;
    core.set_export_settings(settings).unwrap();
    let standalone_bundle = core.export_project().unwrap();
    let standalone_index = &standalone_bundle.files["index.ts"];
    assert!(!standalone_index.contains("@scene-grid/engine"));
    assert!(!standalone_index.contains("SceneGridRegistry"));
    assert!(!standalone_index.contains("GameParamIds"));
    assert!(!standalone_index.contains("MusicStateIds"));
    assert!(standalone_index.contains("export { default as MusicFSM } from './MusicFSM.js';"));
    assert!(
        standalone_index.contains("export { default as RTPCManifest } from './RTPCManifest.js';")
    );
    assert_no_studio_metadata_leaks("index.ts", standalone_index);

    let expected_ts_dir = fixture_dir("m8-music-and-smartloop/expected/ts-barrel");
    for (file_name, content) in &standalone_bundle.files {
        if file_name != "index.ts" {
            let expected_raw = fs::read_to_string(expected_ts_dir.join(file_name))
                .unwrap()
                .replace("\r\n", "\n");
            assert_eq!(
                content.replace("\r\n", "\n"),
                expected_raw,
                "non-index TS barrel file '{file_name}' diverged when augmentation disabled"
            );
        }
    }

    // Verify checked-in raw-assets/*.wav files pass full WAV package export cleanly.
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp_out = std::env::temp_dir().join(format!("sg-m8-wav-pkg-{unique}"));
    let wav_core = load_core_from_fixture("m8-music-and-smartloop/project.studio.json");
    let pkg_result = wav_core
        .export_wav_package(&temp_out)
        .expect("M8 fixture WAV package export should succeed cleanly");
    assert!(
        pkg_result.plan.warnings.is_empty(),
        "unexpected WAV package warnings: {:?}",
        pkg_result.plan.warnings
    );
    assert_eq!(pkg_result.copied_wavs.len(), 3);
    assert!(temp_out.join("scenegrid.config.json").is_file());
    assert!(temp_out.join("assets").join("grain_spark.wav").is_file());
    assert!(temp_out.join("assets").join("music_theme.wav").is_file());
    assert!(temp_out.join("assets").join("stinger_hit.wav").is_file());
    let _ = fs::remove_dir_all(&temp_out);
}

#[test]
fn m8_negative_error_fixtures_produce_expected_diagnostics() {
    type ExpectedDiagnostic = (DiagnosticCode, EntityType, &'static str);
    let cases: [(&str, &[ExpectedDiagnostic]); 4] = [
        (
            "invalid-cases/invalid-smart-loop.studio.json",
            &[
                (
                    DiagnosticCode::UnsupportedRtpcTarget,
                    EntityType::Sound,
                    "sounds.theme.rtpc",
                ),
                (
                    DiagnosticCode::InvalidSmartLoopOption,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.bpm",
                ),
                (
                    DiagnosticCode::InvalidSmartLoopOption,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.beatsPerBar",
                ),
                (
                    DiagnosticCode::InvalidSmartLoopOption,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.crossfade",
                ),
                (
                    DiagnosticCode::InvalidSmartLoopRegion,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.regions.bad_order",
                ),
                (
                    DiagnosticCode::InvalidSmartLoopRegion,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.regions.out_of_bounds[1]",
                ),
                (
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.transition_regions.ghost_bridge",
                ),
                (
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.magnets[0].region",
                ),
                (
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.magnets[0].targetRegion",
                ),
                (
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.magnets[0].transitionRegionName",
                ),
                (
                    DiagnosticCode::InvalidQuantize,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.magnets[0].quantize.pulseOffset",
                ),
                (
                    DiagnosticCode::InvalidSmartLoopMagnet,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.magnets[0].crossfadeDuration",
                ),
                (
                    DiagnosticCode::UnknownRtpcParameter,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.magnets[0].condition.param",
                ),
                (
                    DiagnosticCode::InvalidSmartLoopMagnet,
                    EntityType::Sound,
                    "sounds.theme.smart_loop.magnets[0].condition.hysteresis",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-scatterer-sync.studio.json",
            &[
                (
                    DiagnosticCode::InvalidQuantize,
                    EntityType::Sound,
                    "sounds.bad_sync_non_smartloop.scatterer.sync.quantize.pulseOffset",
                ),
                (
                    DiagnosticCode::ScattererSyncNonSmartLoop,
                    EntityType::Sound,
                    "sounds.bad_sync_non_smartloop.scatterer.sync.referenceTrackId",
                ),
                (
                    DiagnosticCode::UnknownSoundReference,
                    EntityType::Sound,
                    "sounds.bad_sync_unknown.scatterer.sync.referenceTrackId",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-music-fsm.studio.json",
            &[
                (
                    DiagnosticCode::UnknownMusicStateReference,
                    EntityType::MusicState,
                    "music_fsm.initialState",
                ),
                (
                    DiagnosticCode::MusicStateIdMismatch,
                    EntityType::MusicState,
                    "music_fsm.states.bad_non_smartloop.id",
                ),
                (
                    DiagnosticCode::MusicFsmNonSmartLoop,
                    EntityType::MusicState,
                    "music_fsm.states.bad_non_smartloop.soundId",
                ),
                (
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::MusicState,
                    "music_fsm.states.explore.sequencerRegion",
                ),
                (
                    DiagnosticCode::UnknownSnapshotReference,
                    EntityType::MusicState,
                    "music_fsm.states.explore.activeSnapshot",
                ),
                (
                    DiagnosticCode::UnknownMusicStateReference,
                    EntityType::MusicState,
                    "music_fsm.states.explore.edges[0].targetState",
                ),
                (
                    DiagnosticCode::InvalidQuantize,
                    EntityType::MusicState,
                    "music_fsm.states.explore.edges[0].syncRule.pulseOffset",
                ),
                (
                    DiagnosticCode::InvalidMusicFsmEdge,
                    EntityType::MusicState,
                    "music_fsm.states.explore.edges[0].crossfadeDuration",
                ),
                (
                    DiagnosticCode::UnknownSoundReference,
                    EntityType::MusicState,
                    "music_fsm.states.explore.edges[0].stingerId",
                ),
                (
                    DiagnosticCode::UnknownRtpcParameter,
                    EntityType::MusicState,
                    "music_fsm.states.explore.edges[0].conditions[0].param",
                ),
                (
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::MusicState,
                    "music_fsm.states.explore.edges[1].transitionRegionName",
                ),
                (
                    DiagnosticCode::UnknownRtpcParameter,
                    EntityType::MusicState,
                    "music_fsm.states.explore.edges[1].conditions[0].param",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-music-events.studio.json",
            &[
                (
                    DiagnosticCode::MusicActionNonSmartLoop,
                    EntityType::Event,
                    "events.bad_music_actions.actions[0].target",
                ),
                (
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::Event,
                    "events.bad_music_actions.actions[1].startRegion",
                ),
                (
                    DiagnosticCode::MusicActionNonSmartLoop,
                    EntityType::Event,
                    "events.bad_music_actions.actions[2].target",
                ),
                (
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::Event,
                    "events.bad_music_actions.actions[3].targetRegion",
                ),
                (
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::Event,
                    "events.bad_music_actions.actions[3].transitionRegionName",
                ),
                (
                    DiagnosticCode::InvalidQuantize,
                    EntityType::Event,
                    "events.bad_music_actions.actions[3].options.quantize.pulseOffset",
                ),
                (
                    DiagnosticCode::InvalidEventActionOption,
                    EntityType::Event,
                    "events.bad_music_actions.actions[3].options.quantizeInterval",
                ),
                (
                    DiagnosticCode::InvalidEventActionOption,
                    EntityType::Event,
                    "events.bad_music_actions.actions[3].options.crossfadeDuration",
                ),
                (
                    DiagnosticCode::InvalidEventActionOption,
                    EntityType::Event,
                    "events.bad_music_actions.actions[3].options.tailDuration",
                ),
                (
                    DiagnosticCode::UnknownSoundReference,
                    EntityType::Event,
                    "events.bad_music_actions.actions[4].target",
                ),
                (
                    DiagnosticCode::MusicActionNonSmartLoop,
                    EntityType::Event,
                    "events.bad_music_actions.actions[4].referenceTrackId",
                ),
            ],
        ),
    ];

    for (fixture_path, expected) in cases {
        let core = load_core_from_fixture(fixture_path);
        let report = core.preflight_validate().unwrap();
        assert!(
            !report.is_valid(),
            "expected negative fixture '{fixture_path}' to fail preflight"
        );
        assert_eq!(
            report.warnings().count(),
            0,
            "expected 0 warnings in error fixture '{fixture_path}', got {:?}",
            report.diagnostics
        );
        assert_eq!(
            report.errors().count(),
            expected.len(),
            "unexpected error count in '{fixture_path}': {:?}",
            report.diagnostics
        );

        for (code, entity_type, field_path) in expected {
            assert!(
                report.diagnostics.iter().any(|diag| {
                    diag.severity == DiagnosticSeverity::Error
                        && diag.code == *code
                        && diag.entity_type == *entity_type
                        && diag.field_path == *field_path
                }),
                "fixture '{fixture_path}' missing error ({code:?}, {entity_type:?}, '{field_path}') in {:?}",
                report.diagnostics
            );
        }

        for diag in &report.diagnostics {
            assert!(!diag.entity_id.is_empty(), "empty entity_id in {diag:?}");
            assert!(!diag.field_path.is_empty(), "empty field_path in {diag:?}");
            assert!(!diag.message.is_empty(), "empty message in {diag:?}");
        }

        let err = core
            .export_project()
            .expect_err("invalid M8 fixture must fail export_project()");
        std::assert_matches!(err, OperationError::ValidationFailed(_));
    }
}

#[test]
fn m8_warning_only_fixture_passes_preflight_with_expected_warnings() {
    let quirk_core =
        load_core_from_fixture("invalid-cases/m8-music-quirks-and-role-warnings.studio.json");
    let report = quirk_core.preflight_validate().unwrap();
    assert!(report.is_valid(), "unexpected errors: {report:?}");
    assert_eq!(report.errors().count(), 0);

    let expected_warnings = [
        (
            DiagnosticCode::SmartLoopSampleRateQuirk,
            EntityType::Sound,
            "sounds.theme_a.asset_stem",
        ),
        (
            DiagnosticCode::SmartLoopMissingBpmQuirk,
            EntityType::Sound,
            "sounds.theme_a.smart_loop.bpm",
        ),
        (
            DiagnosticCode::MusicFsmMultiSmartLoopQuirk,
            EntityType::Project,
            "music_fsm.states",
        ),
        (
            DiagnosticCode::SmartLoopRegionRoleMismatch,
            EntityType::MusicState,
            "music_fsm.states.explore.sequencerRegion",
        ),
        (
            DiagnosticCode::MusicFsmEmptyConditionsQuirk,
            EntityType::MusicState,
            "music_fsm.states.explore.edges[0].conditions",
        ),
        (
            DiagnosticCode::MusicFsmHysteresisIgnoredQuirk,
            EntityType::MusicState,
            "music_fsm.globalEdges[0].conditions[0].hysteresis",
        ),
        (
            DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk,
            EntityType::MusicState,
            "music_fsm.globalEdges[0]",
        ),
        (
            DiagnosticCode::StartLoopTaggedCancelPendingQuirk,
            EntityType::Event,
            "events.quirky_music_events.actions[0].tags",
        ),
        (
            DiagnosticCode::MusicTransitionDeadBlendModeQuirk,
            EntityType::Event,
            "events.quirky_music_events.actions[1].options.blendMode",
        ),
        (
            DiagnosticCode::MusicTransitionOptionsDefaultInterruptableQuirk,
            EntityType::Event,
            "events.quirky_music_events.actions[1].options.interruptable",
        ),
        (
            DiagnosticCode::PlayStingerQuantizedTimingQuirk,
            EntityType::Event,
            "events.quirky_music_events.actions[2].quantize",
        ),
    ];

    assert_eq!(
        report.warnings().count(),
        expected_warnings.len(),
        "expected exactly {} M8 quirk/role warnings, got {:?}",
        expected_warnings.len(),
        report.diagnostics
    );

    for (code, entity_type, field_path) in expected_warnings {
        assert!(
            report.diagnostics.iter().any(|diag| {
                diag.severity == DiagnosticSeverity::Warning
                    && diag.code == code
                    && diag.entity_type == entity_type
                    && diag.field_path == field_path
            }),
            "missing warning ({code:?}, {entity_type:?}, '{field_path}') in {:?}",
            report.diagnostics
        );
    }

    let bundle = quirk_core
        .export_project()
        .expect("warning-only M8 quirk fixture should export cleanly");
    assert_eq!(bundle.warnings.len(), expected_warnings.len());
}
