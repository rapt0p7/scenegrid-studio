//! Integration tests for SceneGrid Studio Milestone 7 RTPC, curves, conditions, and registry compatibility.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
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
        .expect("valid M7 project fixture should export cleanly");
    assert!(
        bundle.warnings.is_empty(),
        "expected 0 export warnings, got {:?}",
        bundle.warnings
    );

    let repeat_bundle = core
        .export_project()
        .expect("repeated M7 project export should succeed");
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
fn m7_rtpc_and_curves_exports_byte_identically_with_zero_diagnostics() {
    let mut core = load_core_from_fixture("m7-rtpc-and-curves/project.studio.json");
    assert!(
        core.project()
            .unwrap()
            .export_settings
            .emit_registry_augmentation,
        "M7 golden fixture should enable emit_registry_augmentation by default"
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
            &fixture_dir("m7-rtpc-and-curves/expected").join(subdir),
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

    let mapping = [
        ("buses", "buses.json"),
        ("snapshots", "snapshots.json"),
        ("soundMap", "sound-map.json"),
        ("events", "events.json"),
        ("banks", "banks.json"),
        ("rtpcManifest", "rtpc-manifest.json"),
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

    // Verify all 4 preset curve types and piecewise Point2D[] are present.
    assert_eq!(
        combined["buses"]["sfx"]["rtpc"]["gain"]["curve"]["type"],
        "s-curve"
    );
    assert_eq!(
        combined["buses"]["sfx"]["rtpc"]["sendLevel"]["curve"]["type"],
        "linear"
    );
    assert_eq!(
        combined["soundMap"]["engine_loop"]["rtpc"]["pitch"]["curve"]["type"],
        "exponential"
    );
    assert_eq!(
        combined["soundMap"]["surface_step"]["rtpc"]["gain"]["curve"]["type"],
        "logarithmic"
    );
    assert!(
        combined["snapshots"]["combat"]["buses"]["sfx"]["rtpc"]["filterFrequency"]["curve"]
            .as_array()
            .is_some_and(|pts| pts.len() >= 3),
        "expected snapshot filterFrequency curve to contain >= 3 Point2D points"
    );
    assert!(
        combined["soundMap"]["engine_loop"]["rtpc"]["pan"]["curve"]
            .as_array()
            .is_some_and(|pts| pts.len() >= 2),
        "expected engine_loop pan curve to contain >= 2 Point2D points"
    );
    assert_eq!(
        combined["events"]["engage_combat"]["actions"][0]["type"],
        "set_rtpc"
    );
    assert!(
        combined["events"]["engage_combat"]["actions"][1]
            .get("condition")
            .is_some()
    );

    // Verify TS Barrel emits RTPCManifest.ts and SceneGridRegistry['GameParamIds'].
    core.set_export_packaging_mode(ExportPackagingMode::EsTypeScriptBarrel)
        .unwrap();
    let ts_bundle = core.export_project().unwrap();
    assert!(ts_bundle.files.contains_key("RTPCManifest.ts"));
    let index_ts = &ts_bundle.files["index.ts"];
    assert!(index_ts.contains("import type RTPCManifest from './RTPCManifest.js';"));
    assert!(index_ts.contains("export { default as RTPCManifest } from './RTPCManifest.js';"));
    assert!(index_ts.contains("SoundIds: keyof typeof SoundMap;"));
    assert!(index_ts.contains("EventIds: keyof typeof Events;"));
    assert!(index_ts.contains("BankIds: keyof typeof BankManifest;"));
    assert!(index_ts.contains("SnapshotIds: keyof typeof Snapshots;"));
    assert!(index_ts.contains("GameParamIds: keyof typeof RTPCManifest;"));

    // Verify disabling emit_registry_augmentation produces a standalone barrel while keeping RTPCManifest.ts.
    let mut settings = core.project().unwrap().export_settings.clone();
    settings.emit_registry_augmentation = false;
    core.set_export_settings(settings).unwrap();
    let standalone_bundle = core.export_project().unwrap();
    let standalone_index = &standalone_bundle.files["index.ts"];
    assert!(!standalone_index.contains("@scene-grid/engine"));
    assert!(!standalone_index.contains("GameParamIds"));
    assert!(
        standalone_index.contains("export { default as RTPCManifest } from './RTPCManifest.js';")
    );
    assert_no_studio_metadata_leaks("index.ts", standalone_index);

    let expected_ts_dir = fixture_dir("m7-rtpc-and-curves/expected/ts-barrel");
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
    let temp_out = std::env::temp_dir().join(format!("sg-m7-wav-pkg-{unique}"));
    let wav_core = load_core_from_fixture("m7-rtpc-and-curves/project.studio.json");
    let pkg_result = wav_core
        .export_wav_package(&temp_out)
        .expect("M7 fixture WAV package export should succeed cleanly");
    assert!(
        pkg_result.plan.warnings.is_empty(),
        "unexpected WAV package warnings: {:?}",
        pkg_result.plan.warnings
    );
    assert_eq!(pkg_result.copied_wavs.len(), 3);
    assert!(temp_out.join("scenegrid.config.json").is_file());
    assert!(temp_out.join("assets").join("engine_loop.wav").is_file());
    assert!(temp_out.join("assets").join("step_dirt.wav").is_file());
    assert!(temp_out.join("assets").join("step_metal.wav").is_file());
    let _ = fs::remove_dir_all(&temp_out);
}

#[test]
fn m7_negative_error_fixtures_produce_expected_diagnostics() {
    type ExpectedDiagnostic = (DiagnosticCode, EntityType, &'static str);
    let cases: [(&str, &[ExpectedDiagnostic]); 3] = [
        (
            "invalid-cases/invalid-rtpc-manifest.studio.json",
            &[
                (
                    DiagnosticCode::EmptyIdentifier,
                    EntityType::RtpcParam,
                    "rtpc_manifest",
                ),
                (
                    DiagnosticCode::InvalidRtpcParamConfig,
                    EntityType::RtpcParam,
                    "rtpc_manifest.bad_attack.attack",
                ),
                (
                    DiagnosticCode::InvalidRtpcParamConfig,
                    EntityType::RtpcParam,
                    "rtpc_manifest.bad_release.release",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-rtpc-curves.studio.json",
            &[
                (
                    DiagnosticCode::InvalidRtpcBinding,
                    EntityType::Bus,
                    "buses.sfx.rtpc.gain.curve",
                ),
                (
                    DiagnosticCode::InvalidRtpcBinding,
                    EntityType::Bus,
                    "buses.sfx.rtpc.filterFrequency.curve[2]",
                ),
                (
                    DiagnosticCode::InvalidRtpcBinding,
                    EntityType::Bus,
                    "buses.sfx.rtpc.sendLevel.sendTargetBus",
                ),
                (
                    DiagnosticCode::InvalidRtpcBinding,
                    EntityType::Sound,
                    "sounds.ping.rtpc.pitch.smoothing",
                ),
                (
                    DiagnosticCode::InvalidRtpcBinding,
                    EntityType::Sound,
                    "sounds.ping.rtpc.pitch.curve",
                ),
                (
                    DiagnosticCode::UnknownRtpcParameter,
                    EntityType::Sound,
                    "sounds.ping.rtpc.gain.gameParam",
                ),
                (
                    DiagnosticCode::InvalidRtpcBinding,
                    EntityType::Sound,
                    "sounds.ping.rtpc.gain.sendTargetBus",
                ),
                (
                    DiagnosticCode::UnsupportedRtpcTarget,
                    EntityType::Sound,
                    "sounds.bad_layered.rtpc",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-rtpc-events.studio.json",
            &[
                (
                    DiagnosticCode::UnknownRtpcParameter,
                    EntityType::Sound,
                    "sounds.bad_switch.switch.switch_group",
                ),
                (
                    DiagnosticCode::UnknownRtpcParameter,
                    EntityType::Event,
                    "events.bad_rtpc_event.actions[0].param",
                ),
                (
                    DiagnosticCode::UnknownRtpcParameter,
                    EntityType::Event,
                    "events.bad_rtpc_event.actions[1].condition.param",
                ),
                (
                    DiagnosticCode::InvalidEventActionOption,
                    EntityType::Event,
                    "events.bad_rtpc_event.actions[1].condition.hysteresis",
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
            .expect_err("invalid M7 fixture must fail export_project()");
        std::assert_matches!(err, OperationError::ValidationFailed(_));
    }
}

#[test]
fn m7_warning_only_fixtures_pass_preflight_with_expected_warnings() {
    // 1. MultiplicativeVetoesRule warnings (0 errors, 2 warnings)
    let veto_core =
        load_core_from_fixture("invalid-cases/rtpc-multiplicative-veto-warnings.studio.json");
    let veto_report = veto_core.preflight_validate().unwrap();
    assert!(veto_report.is_valid(), "unexpected errors: {veto_report:?}");
    assert_eq!(veto_report.errors().count(), 0);
    assert_eq!(
        veto_report.warnings().count(),
        2,
        "expected exactly 2 veto warnings, got {:?}",
        veto_report.diagnostics
    );

    assert!(veto_report.diagnostics.iter().any(|diag| {
        diag.severity == DiagnosticSeverity::Warning
            && diag.code == DiagnosticCode::RtpcBusBaseGainBelowUnity
            && diag.entity_type == EntityType::Bus
            && diag.field_path == "buses.sfx.rtpc.gain"
            && diag.message.contains("[Orchestration Rule]")
    }));
    assert!(veto_report.diagnostics.iter().any(|diag| {
        diag.severity == DiagnosticSeverity::Warning
            && diag.code == DiagnosticCode::RtpcMultiplicativeVeto
            && diag.entity_type == EntityType::Snapshot
            && diag.field_path == "snapshots.combat.buses.sfx.gain"
            && diag.message.contains("[Multiplicative Veto]")
    }));

    let veto_bundle = veto_core
        .export_project()
        .expect("warning-only veto fixture should export cleanly");
    assert_eq!(veto_bundle.warnings.len(), 2);

    // 2. All 5 Console 0.4.0 (5792402d) RTPC runtime quirk warnings (0 errors, 5 warnings)
    let quirk_core =
        load_core_from_fixture("invalid-cases/rtpc-runtime-quirk-warnings.studio.json");
    let quirk_report = quirk_core.preflight_validate().unwrap();
    assert!(
        quirk_report.is_valid(),
        "unexpected errors: {quirk_report:?}"
    );
    assert_eq!(quirk_report.errors().count(), 0);
    assert_eq!(
        quirk_report.warnings().count(),
        5,
        "expected exactly 5 RTPC quirk warnings, got {:?}",
        quirk_report.diagnostics
    );

    let expected_quirks = [
        (
            DiagnosticCode::BusRtpcNoopTargetQuirk,
            EntityType::Bus,
            "buses.sfx.rtpc.pitch",
        ),
        (
            DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk,
            EntityType::Bus,
            "buses.sfx.rtpc.sendLevel",
        ),
        (
            DiagnosticCode::ScattererUnusedRtpcQuirk,
            EntityType::Sound,
            "sounds.ambient_scatterer.rtpc",
        ),
        (
            DiagnosticCode::SoundRtpcUnsupportedTargetQuirk,
            EntityType::Sound,
            "sounds.ping.rtpc.filterFrequency",
        ),
        (
            DiagnosticCode::SoundRtpcPanWithoutPannerQuirk,
            EntityType::Sound,
            "sounds.ping.rtpc.pan",
        ),
    ];

    for (code, entity_type, field_path) in expected_quirks {
        assert!(
            quirk_report.diagnostics.iter().any(|diag| {
                diag.severity == DiagnosticSeverity::Warning
                    && diag.code == code
                    && diag.entity_type == entity_type
                    && diag.field_path == field_path
            }),
            "missing warning ({code:?}, {entity_type:?}, '{field_path}') in {:?}",
            quirk_report.diagnostics
        );
    }

    let quirk_bundle = quirk_core
        .export_project()
        .expect("warning-only quirk fixture should export cleanly");
    assert_eq!(quirk_bundle.warnings.len(), 5);
}
