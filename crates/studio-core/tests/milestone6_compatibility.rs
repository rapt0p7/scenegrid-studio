//! Integration tests for SceneGrid Studio Milestone 6 composite sound compatibility.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::OperationError;
use studio_core::scenegrid::model::ExportPackagingMode;
use studio_core::scenegrid::validation::{DiagnosticCode, EntityType};

const COMPOSITE_SOUND_IDS: [&str; 4] = [
    "footstep_container",
    "forest_scatterer",
    "heavy_impact_layered",
    "surface_switch",
];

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
        .expect("valid M6 project fixture should export cleanly");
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
fn m6_composite_sounds_exports_byte_identically_with_zero_diagnostics() {
    let mut core = load_core_from_fixture("m6-composite-sounds/project.studio.json");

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
            &fixture_dir("m6-composite-sounds/expected").join(subdir),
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

    let sound_map = combined["soundMap"].as_object().unwrap();
    assert_eq!(sound_map["footstep_container"]["isContainer"], true);
    assert_eq!(sound_map["forest_scatterer"]["isScatterer"], true);
    assert!(
        sound_map["forest_scatterer"].get("busId").is_none(),
        "scatterer must omit busId in exported soundMap"
    );
    assert_eq!(sound_map["heavy_impact_layered"]["isLayered"], true);
    assert_eq!(sound_map["surface_switch"]["isSwitch"], true);

    let combined_manifest = combined["manifest"].as_object().unwrap();
    let combined_sizes = combined["precalculatedSizes"].as_object().unwrap();
    let split_manifest: Value =
        serde_json::from_str(&split_bundle.files["sound-manifest.json"]).unwrap();
    let split_sizes: Value = serde_json::from_str(&split_bundle.files["audio-sizes.json"]).unwrap();
    let split_manifest_obj = split_manifest.as_object().unwrap();
    let split_sizes_obj = split_sizes.as_object().unwrap();

    for composite_id in COMPOSITE_SOUND_IDS {
        assert!(
            !combined_manifest.contains_key(composite_id),
            "composite sound '{composite_id}' must not appear in combined manifest"
        );
        assert!(
            !combined_sizes.contains_key(composite_id),
            "composite sound '{composite_id}' must not appear in combined precalculatedSizes"
        );
        assert!(
            !split_manifest_obj.contains_key(composite_id),
            "composite sound '{composite_id}' must not appear in split sound-manifest.json"
        );
        assert!(
            !split_sizes_obj.contains_key(composite_id),
            "composite sound '{composite_id}' must not appear in split audio-sizes.json"
        );
    }

    let core_bank_sounds: BTreeSet<&str> = combined["banks"]["core"]["sounds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|val| val.as_str().unwrap())
        .collect();
    assert!(core_bank_sounds.contains("heavy_impact_layered"));
    for exempt_id in ["footstep_container", "forest_scatterer", "surface_switch"] {
        assert!(
            !core_bank_sounds.contains(exempt_id),
            "exempt composite sound '{exempt_id}' must not appear in banks.core.sounds"
        );
    }
}

#[test]
fn m6_negative_fixtures_produce_expected_diagnostics() {
    type ExpectedDiagnostic = (DiagnosticCode, EntityType, &'static str);
    let cases: [(&str, &[ExpectedDiagnostic]); 5] = [
        (
            "invalid-cases/invalid-container.studio.json",
            &[
                (
                    DiagnosticCode::EmptyContainerSources,
                    EntityType::Sound,
                    "sounds.empty_container.container.sources",
                ),
                (
                    DiagnosticCode::InvalidContainerSourceWeight,
                    EntityType::Sound,
                    "sounds.bad_container.container.sources[0].weight",
                ),
                (
                    DiagnosticCode::InvalidContainerRange,
                    EntityType::Sound,
                    "sounds.bad_container.container.volume_range",
                ),
                (
                    DiagnosticCode::InvalidContainerRange,
                    EntityType::Sound,
                    "sounds.bad_container.container.pitch_range",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-layered.studio.json",
            &[
                (
                    DiagnosticCode::SoundMissingFromBanks,
                    EntityType::Sound,
                    "banks",
                ),
                (
                    DiagnosticCode::LayeredNonManifestSource,
                    EntityType::Sound,
                    "sounds.bad_layered.layered.layers[0].src",
                ),
                (
                    DiagnosticCode::InvalidLayerOption,
                    EntityType::Sound,
                    "sounds.bad_layered.layered.layers[0].delay",
                ),
                (
                    DiagnosticCode::InvalidLayerOption,
                    EntityType::Sound,
                    "sounds.bad_layered.layered.layers[0].rate",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-switch.studio.json",
            &[
                (
                    DiagnosticCode::EmptyIdentifier,
                    EntityType::Sound,
                    "sounds.bad_switch.switch.switch_group",
                ),
                (
                    DiagnosticCode::EmptySwitchTargets,
                    EntityType::Sound,
                    "sounds.bad_switch.switch.switches",
                ),
                (
                    DiagnosticCode::InvalidSwitchHysteresis,
                    EntityType::Sound,
                    "sounds.bad_switch.switch.hysteresis",
                ),
            ],
        ),
        (
            "invalid-cases/invalid-scatterer.studio.json",
            &[
                (
                    DiagnosticCode::ScattererForbiddenBusId,
                    EntityType::Sound,
                    "sounds.bad_scatterer.bus_id",
                ),
                (
                    DiagnosticCode::InvalidScattererSpawnRate,
                    EntityType::Sound,
                    "sounds.bad_scatterer.scatterer.spawn_rate",
                ),
                (
                    DiagnosticCode::InvalidScattererDistance,
                    EntityType::Sound,
                    "sounds.bad_scatterer.scatterer.scatter_distance",
                ),
                (
                    DiagnosticCode::InvalidScattererMaxPolyphony,
                    EntityType::Sound,
                    "sounds.bad_scatterer.scatterer.max_polyphony",
                ),
            ],
        ),
        (
            "invalid-cases/cyclic-composite-sounds.studio.json",
            &[(
                DiagnosticCode::CyclicSoundReference,
                EntityType::Sound,
                "sounds.cycle_c_scatterer.scatterer.sources[0]",
            )],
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

        if fixture_path == "invalid-cases/invalid-layered.studio.json" {
            assert!(
                report.diagnostics.iter().any(|diag| {
                    diag.code == DiagnosticCode::SoundMissingFromBanks
                        && diag.entity_type == EntityType::Sound
                        && diag.entity_id == "bad_layered"
                        && diag.field_path == "banks"
                }),
                "expected SoundMissingFromBanks for entity_id 'bad_layered', got {:?}",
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
            .expect_err("invalid M6 fixture must fail export_project()");
        std::assert_matches!(err, OperationError::ValidationFailed(_));
    }
}

#[test]
fn m6_composite_sounds_opt_in_registry_augmentation_emits_expected_index_ts() {
    let mut core = load_core_from_fixture("m6-composite-sounds/project.studio.json");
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

    let sound_map_ts = &aug_bundle.files["SoundMap.ts"];
    for composite_id in COMPOSITE_SOUND_IDS {
        assert!(
            sound_map_ts.contains(&format!("\"{composite_id}\":")),
            "SoundMap.ts missing composite sound key '{composite_id}'"
        );
    }

    let expected_ts_dir = fixture_dir("m6-composite-sounds/expected/ts-barrel");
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
