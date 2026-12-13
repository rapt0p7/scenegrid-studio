//! Integration tests for SceneGrid Studio Milestone 3 mixing, sound, event, and registry compatibility.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::OperationError;
use studio_core::scenegrid::model::ExportPackagingMode;
use studio_core::scenegrid::validation::{DiagnosticCode, EntityType};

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
        .expect("valid M3 project fixture should export cleanly");
    assert!(
        bundle.warnings.is_empty(),
        "expected 0 export warnings, got {:?}",
        bundle.warnings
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
fn m3_mixing_and_events_exports_byte_identically_with_zero_diagnostics() {
    let mut core = load_core_from_fixture("m3-mixing-and-events/project.studio.json");

    let report = core.preflight_validate().unwrap();
    assert!(report.is_valid(), "unexpected errors: {report:?}");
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
            &fixture_dir("m3-mixing-and-events/expected").join(subdir),
        );
    }

    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let combined_bundle = core.export_project().unwrap();
    let combined: Value =
        serde_json::from_str(&combined_bundle.files["scenegrid.config.json"]).unwrap();

    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_bundle = core.export_project().unwrap();

    let mapping = [
        ("buses", "buses.json"),
        ("snapshots", "snapshots.json"),
        ("soundMap", "sound-map.json"),
        ("events", "events.json"),
        ("banks", "banks.json"),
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
}

#[test]
fn m3_negative_fixtures_produce_expected_diagnostics() {
    type ExpectedDiagnostic = (DiagnosticCode, EntityType, &'static str);
    let cases: [(&str, &[ExpectedDiagnostic]); 5] = [
        (
            "invalid-cases/invalid-bus-filter.studio.json",
            &[
                (
                    DiagnosticCode::InvalidBusFilter,
                    EntityType::Bus,
                    "buses.bad_biquad.filter.frequency",
                ),
                (
                    DiagnosticCode::InvalidBusFilter,
                    EntityType::Bus,
                    "buses.bad_reverb.filter.reverbTime",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-snapshot-override.studio.json",
            &[
                (
                    DiagnosticCode::CyclicBusSend,
                    EntityType::Snapshot,
                    "snapshots.bad_mix.buses.b.sends.a",
                ),
                (
                    DiagnosticCode::InvalidSnapshotSendGain,
                    EntityType::Snapshot,
                    "snapshots.bad_mix.buses.c.sends.a",
                ),
            ],
        ),
        (
            "invalid-cases/ducking-sidechain-disabled.studio.json",
            &[
                (
                    DiagnosticCode::DuckingTargetSidechainDisabled,
                    EntityType::Sound,
                    "sounds.callout.ducking.target",
                ),
                (
                    DiagnosticCode::DuckingTargetSidechainDisabled,
                    EntityType::Sound,
                    "sounds.stinger.ducking.target",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-spatial-config.studio.json",
            &[
                (
                    DiagnosticCode::InvalidSpatialConfig,
                    EntityType::Sound,
                    "sounds.bad_spatial.spatial.maxDistance",
                ),
                (
                    DiagnosticCode::InvalidSpatialConfig,
                    EntityType::Sound,
                    "sounds.bad_spatial.spatial.rolloffFactor",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-m3-events.studio.json",
            &[
                (
                    DiagnosticCode::SelfEventTrigger,
                    EntityType::Event,
                    "events.evt_self.actions[0].target",
                ),
                (
                    DiagnosticCode::CyclicEventTrigger,
                    EntityType::Event,
                    "events.evt_cycle_b.actions[0].target",
                ),
                (
                    DiagnosticCode::UnknownSnapshotReference,
                    EntityType::Event,
                    "events.evt_missing_snap.actions[0].snapshotName",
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

        for (code, entity_type, field_path) in expected {
            assert!(
                report.has_code_for_entity(*code, *entity_type),
                "fixture '{fixture_path}' missing ({code:?}, {entity_type:?}) in {:?}",
                report.diagnostics
            );
            assert!(
                report.diagnostics.iter().any(|diag| diag.code == *code
                    && diag.entity_type == *entity_type
                    && diag.field_path == *field_path),
                "fixture '{fixture_path}' missing field_path '{field_path}' for ({code:?}, {entity_type:?}) in {:?}",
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
            .expect_err("invalid M3 fixture must fail export_project()");
        std::assert_matches!(err, OperationError::ValidationFailed(_));
    }
}

#[test]
fn m3_mixing_and_events_opt_in_registry_augmentation_emits_expected_index_ts() {
    let mut core = load_core_from_fixture("m3-mixing-and-events/project.studio.json");
    assert!(
        !core
            .project()
            .unwrap()
            .export_settings
            .emit_registry_augmentation
    );

    let mut settings = core.project().unwrap().export_settings.clone();
    settings.packaging_mode = ExportPackagingMode::EsTypeScriptBarrel;
    settings.emit_registry_augmentation = false;
    core.set_export_settings(settings.clone()).unwrap();
    let default_bundle = core.export_project().unwrap();
    assert!(!default_bundle.files["index.ts"].contains("@scene-grid/engine"));

    settings.emit_registry_augmentation = true;
    core.set_export_settings(settings).unwrap();
    let aug_bundle = core.export_project().unwrap();
    assert!(aug_bundle.warnings.is_empty());

    let expected_index = concat!(
        "import type {} from '@scene-grid/engine';\n",
        "import type BankManifest from './BankManifest.js';\n",
        "import type Events from './Events.js';\n",
        "import type Snapshots from './Snapshots.js';\n",
        "import type SoundMap from './SoundMap.js';\n",
        "\n",
        "export { default as Buses } from './Buses.js';\n",
        "export { default as Snapshots } from './Snapshots.js';\n",
        "export { default as SoundMap } from './SoundMap.js';\n",
        "export { default as Events } from './Events.js';\n",
        "export { default as BankManifest } from './BankManifest.js';\n",
        "export { default as AudioSizes } from './audio-sizes.json' with { type: 'json' };\n",
        "export { default as SoundManifest } from './sound-manifest.json' with { type: 'json' };\n",
        "\n",
        "declare module '@scene-grid/engine' {\n",
        "    export interface SceneGridRegistry {\n",
        "        SoundIds: keyof typeof SoundMap;\n",
        "        EventIds: keyof typeof Events;\n",
        "        BankIds: keyof typeof BankManifest;\n",
        "        SnapshotIds: keyof typeof Snapshots;\n",
        "    }\n",
        "}\n",
    );

    let aug_index = &aug_bundle.files["index.ts"];
    assert_eq!(aug_index, expected_index);
    assert!(aug_index.contains("SoundIds: keyof typeof SoundMap;"));
    assert!(aug_index.contains("EventIds: keyof typeof Events;"));
    assert!(aug_index.contains("BankIds: keyof typeof BankManifest;"));
    assert!(aug_index.contains("SnapshotIds: keyof typeof Snapshots;"));
    assert!(!aug_index.contains("BusIds"));
    assert!(!aug_index.contains("GameParamIds"));
    assert_no_studio_metadata_leaks("index.ts", aug_index);

    let expected_ts_dir = fixture_dir("m3-mixing-and-events/expected/ts-barrel");
    for (file_name, content) in &aug_bundle.files {
        if file_name != "index.ts" {
            let expected_raw = fs::read_to_string(expected_ts_dir.join(file_name))
                .unwrap()
                .replace("\r\n", "\n");
            assert_eq!(
                content.replace("\r\n", "\n"),
                expected_raw,
                "non-index TS barrel file '{file_name}' diverged when augmentation enabled"
            );
        }
    }
}
