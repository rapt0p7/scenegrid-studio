//! Integration tests for SceneGrid Studio Milestone 1 compatibility core.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::OperationError;
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, ExportPackagingMode, SnapshotBusConfig, SnapshotConfig, SoundConfig,
    WavAssetSpec,
};
use studio_core::scenegrid::pcm;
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

fn assert_bundle_matches_golden(core: &StudioCore, expected_dir: &Path) {
    let bundle = core
        .export_project()
        .expect("valid project fixture should export cleanly");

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
        } else {
            let expected_raw = fs::read_to_string(&expected_path)
                .unwrap()
                .replace("\r\n", "\n");
            let actual_normalized = actual_content.replace("\r\n", "\n");
            assert_eq!(
                actual_normalized, expected_raw,
                "golden TypeScript snapshot mismatch in '{file_name}'"
            );
        }

        assert_no_studio_metadata_leaks(&file_name, actual_content);
    }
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
    ];

    for token in forbidden_tokens {
        assert!(
            !content.contains(token),
            "SceneGrid output '{file_name}' leaked Studio metadata field '{token}'"
        );
    }
}

#[test]
fn minimal_valid_exports_all_three_packaging_modes_and_handles_empty_snapshots_and_events() {
    let mut core = load_core_from_fixture("minimal-valid/project.studio.json");

    let report = core.preflight_validate().unwrap();
    assert!(report.is_valid(), "unexpected errors: {report:?}");
    assert_eq!(report.warnings().count(), 0);

    for (mode, subdir) in [
        (ExportPackagingMode::CombinedJson, "combined"),
        (ExportPackagingMode::SplitJson, "split"),
        (ExportPackagingMode::EsTypeScriptBarrel, "ts-barrel"),
    ] {
        core.set_export_packaging_mode(mode).unwrap();
        assert_bundle_matches_golden(&core, &fixture_dir("minimal-valid/expected").join(subdir));
    }

    let plan = core.plan_wav_assets().unwrap();
    assert!(!plan.raw_assets_dir_enabled);
    assert_eq!(plan.assets.len(), 1);
    assert_eq!(plan.assets[0].relative_path, "assets/ping.wav");
    assert_eq!(plan.assets[0].manifest_url, "assets/ping.wav");
    assert_eq!(plan.assets[0].raw_asset_path, None);

    // Explicit empty snapshots/events are present in combined JSON.
    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let combined: Value =
        serde_json::from_str(&core.export_project().unwrap().files["scenegrid.config.json"])
            .unwrap();
    assert_eq!(combined["snapshots"], serde_json::json!({}));
    assert_eq!(combined["events"], serde_json::json!({}));
}

#[test]
fn multi_bus_basic_exports_all_three_modes_and_aliases_consistently() {
    let mut core = load_core_from_fixture("multi-bus-basic/project.studio.json");

    let report = core.preflight_validate().unwrap();
    assert!(report.is_valid(), "unexpected errors: {report:?}");
    assert_eq!(report.warnings().count(), 0);

    for (mode, subdir) in [
        (ExportPackagingMode::CombinedJson, "combined"),
        (ExportPackagingMode::SplitJson, "split"),
        (ExportPackagingMode::EsTypeScriptBarrel, "ts-barrel"),
    ] {
        core.set_export_packaging_mode(mode).unwrap();
        assert_bundle_matches_golden(&core, &fixture_dir("multi-bus-basic/expected").join(subdir));
    }

    let plan = core.plan_wav_assets().unwrap();
    assert!(plan.raw_assets_dir_enabled);
    assert_eq!(plan.assets.len(), 2);
    assert_eq!(
        plan.assets[0].raw_asset_path.as_deref(),
        Some("raw-assets/ambient_loop.wav")
    );
    assert_eq!(
        plan.assets[1].raw_asset_path.as_deref(),
        Some("raw-assets/click_sfx.wav")
    );

    // Verify aliases.json preserves priority and isLooping for chunk-routed loops while allowing shorthand for simple entries.
    let aliases: Value =
        serde_json::from_str(&core.export_project().unwrap().files["aliases.json"]).unwrap();
    assert_eq!(
        aliases["ambient_loop"],
        serde_json::json!({
            "file": "ambient_loop",
            "priority": "high",
            "isLooping": true
        })
    );
    assert_eq!(aliases["click_sfx"], serde_json::json!("click_sfx"));
}

#[test]
fn split_and_combined_exports_are_structurally_equivalent() {
    let mut core = load_core_from_fixture("multi-bus-basic/project.studio.json");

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
fn studio_metadata_persists_in_project_file_only_never_in_runtime_payloads() {
    let mut core = StudioCore::new();
    core.create_project("metadata-roundtrip");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_wav_asset(WavAssetSpec::new("tone", 0.5, 1, 44_100))
        .unwrap();
    core.add_sound("tone", SoundConfig::leaf("master", "tone"))
        .unwrap();
    core.add_bank("main", BankConfig::new(vec!["tone".to_string()]))
        .unwrap();

    let saved = core.save_project_to_string().unwrap();
    let saved_json: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved_json["metadata"]["studio_format_version"], "1.0.0");
    assert_eq!(saved_json["metadata"]["target_console_version"], "0.4.0");
    assert_eq!(
        saved_json["metadata"]["target_console_commit"],
        "5792402dde290faf7961af23237f1aff69117c25"
    );

    let mut reopened = StudioCore::new();
    reopened.open_project_from_str(&saved).unwrap();
    assert_eq!(reopened.project(), core.project());

    for mode in [
        ExportPackagingMode::CombinedJson,
        ExportPackagingMode::SplitJson,
        ExportPackagingMode::EsTypeScriptBarrel,
    ] {
        reopened.set_export_packaging_mode(mode).unwrap();
        let bundle = reopened.export_project().unwrap();
        for (name, content) in &bundle.files {
            assert_no_studio_metadata_leaks(name, content);
        }
    }
}

#[test]
fn negative_fixtures_produce_structured_diagnostics() {
    let cases: [(&str, &[(DiagnosticCode, EntityType)]); 10] = [
        (
            "invalid-cases/no-buses.studio.json",
            &[
                (DiagnosticCode::NoBusesDefined, EntityType::Project),
                (DiagnosticCode::NoBanksDefined, EntityType::Project),
            ],
        ),
        (
            "invalid-cases/missing-bus-gain.studio.json",
            &[(DiagnosticCode::MissingBusGain, EntityType::Bus)],
        ),
        (
            "invalid-cases/cyclic-bus-sends.studio.json",
            &[(DiagnosticCode::CyclicBusSend, EntityType::Bus)],
        ),
        (
            "invalid-cases/no-bank-membership.studio.json",
            &[(DiagnosticCode::SoundMissingFromBanks, EntityType::Sound)],
        ),
        (
            "invalid-cases/duplicated-bank-membership.studio.json",
            &[(DiagnosticCode::SoundInMultipleBanks, EntityType::Sound)],
        ),
        (
            "invalid-cases/unknown-references.studio.json",
            &[
                (DiagnosticCode::UnknownBusReference, EntityType::Bus),
                (DiagnosticCode::UnknownBusReference, EntityType::Sound),
                (DiagnosticCode::UnknownBusReference, EntityType::Snapshot),
                (DiagnosticCode::UnknownSoundReference, EntityType::Bank),
                (DiagnosticCode::UnknownSoundReference, EntityType::Event),
                (DiagnosticCode::UnknownBankReference, EntityType::Bank),
            ],
        ),
        (
            "invalid-cases/mismatched-asset-stem.studio.json",
            &[
                (DiagnosticCode::InvalidAssetStem, EntityType::Sound),
                (DiagnosticCode::MismatchedAssetStem, EntityType::Asset),
            ],
        ),
        (
            "invalid-cases/deferred-switch-and-scatterer.studio.json",
            &[
                (DiagnosticCode::MissingCompositeConfig, EntityType::Sound),
                (DiagnosticCode::ScattererForbiddenBusId, EntityType::Sound),
                (DiagnosticCode::InvalidSoundOption, EntityType::Sound),
            ],
        ),
        (
            "invalid-cases/ram-quota-breach.studio.json",
            &[
                (DiagnosticCode::RamQuotaBreach, EntityType::Project),
                (DiagnosticCode::LargeAssetWarning, EntityType::Sound),
            ],
        ),
        (
            "invalid-cases/conflicting-alias-looping.studio.json",
            &[(DiagnosticCode::ConflictingAliasLooping, EntityType::Alias)],
        ),
    ];

    for (fixture_path, expected_pairs) in cases {
        let core = load_core_from_fixture(fixture_path);
        let report = core.preflight_validate().unwrap();
        for (code, entity_type) in expected_pairs {
            assert!(
                report.has_code_for_entity(*code, *entity_type),
                "fixture '{fixture_path}' missing ({code:?}, {entity_type:?}) in {:?}",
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
            .expect_err("invalid fixture must fail export_project()");
        std::assert_matches!(err, OperationError::ValidationFailed(_));
    }
}

#[test]
fn service_operations_enforce_duplicate_sound_id_and_unknown_references() {
    let mut core = StudioCore::new();
    core.create_project("crud-checks");

    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_wav_asset(WavAssetSpec::new("kick", 0.5, 1, 48_000))
        .unwrap();
    core.add_sound("kick", SoundConfig::leaf("master", "kick"))
        .unwrap();

    // Duplicate sound ID rejected cleanly.
    let dup = core.add_sound("kick", SoundConfig::leaf("master", "kick"));
    assert_eq!(
        dup,
        Err(OperationError::EntityAlreadyExists {
            entity_type: EntityType::Sound,
            id: "kick".to_string(),
        })
    );

    // Unknown bank / sound IDs rejected cleanly.
    assert_eq!(
        core.assign_sound_to_bank("missing_bank", "kick"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Bank,
            id: "missing_bank".to_string(),
        })
    );
    assert_eq!(
        core.assign_sound_to_bank("main", "missing_sound"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Sound,
            id: "missing_sound".to_string(),
        })
    );

    // Duplicate entry inside the same bank rejected by preflight.
    core.add_bank("main", BankConfig::new(vec!["kick".to_string()]))
        .unwrap();
    core.update_bank(
        "main",
        BankConfig {
            id: Some("main".to_string()),
            sounds: vec!["kick".to_string(), "kick".to_string()],
        },
    )
    .unwrap();
    let report = core.preflight_validate().unwrap();
    assert!(report.has_code_for_entity(DiagnosticCode::DuplicateSoundInBank, EntityType::Bank));

    // Shared PCM formula agreement between validation warning calculation and exported audio-sizes.json.
    core.update_bank("main", BankConfig::new(vec!["kick".to_string()]))
        .unwrap();
    let mut large_asset = WavAssetSpec::new("kick", 90.0, 2, 48_000);
    large_asset.source_path = Some("source/kick.wav".to_string());
    core.update_wav_asset("kick", large_asset).unwrap();
    let mut snap = SnapshotConfig::default();
    snap.buses
        .insert("master".to_string(), SnapshotBusConfig::new(0.8));
    core.add_snapshot("ducked", snap).unwrap();

    let valid_with_warning = core.preflight_validate().unwrap();
    assert!(valid_with_warning.is_valid());
    assert!(
        valid_with_warning
            .warnings()
            .any(|d| d.severity == DiagnosticSeverity::Warning
                && d.code == DiagnosticCode::LargeAssetWarning)
    );

    let mut settings = core.project().unwrap().export_settings.clone();
    settings.emit_bank_id = true;
    settings.packaging_mode = ExportPackagingMode::SplitJson;
    core.set_export_settings(settings).unwrap();

    let bundle = core.export_project().unwrap();
    assert_eq!(bundle.warnings.len(), 1);
    let audio_sizes: Value = serde_json::from_str(&bundle.files["audio-sizes.json"]).unwrap();
    assert_eq!(
        audio_sizes["kick"].as_f64().unwrap(),
        pcm::calculate_pcm_mib(90.0, 2, 48_000)
    );
    let banks_json: Value = serde_json::from_str(&bundle.files["banks.json"]).unwrap();
    assert_eq!(banks_json["main"]["id"], "main");
}

#[test]
fn export_to_dir_writes_deterministic_files_without_copying_audio_bytes() {
    let core = load_core_from_fixture("minimal-valid/project.studio.json");
    let unique = format!(
        "scenegrid-studio-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let out_dir = std::env::temp_dir().join(unique);

    let bundle = core.export_project_to_dir(&out_dir).unwrap();
    assert!(out_dir.join("scenegrid.config.json").is_file());
    assert!(!out_dir.join("assets").exists());
    assert_eq!(bundle.files.len(), 1);

    fs::remove_dir_all(&out_dir).unwrap();
}

#[test]
fn legacy_0_3_0_studio_json_loads_validates_and_exports_losslessly() {
    let mut core = load_core_from_fixture("minimal-valid/project.studio.json");

    let saved = core.save_project_to_string().unwrap();
    let saved_json: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved_json["metadata"]["target_console_version"], "0.3.0");
    assert_eq!(
        saved_json["metadata"]["target_console_commit"],
        "7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5"
    );

    let report = core.preflight_validate().unwrap();
    assert!(report.is_valid(), "unexpected errors: {report:?}");
    assert_eq!(report.errors().count(), 0);
    assert_eq!(report.warnings().count(), 0);

    for (mode, subdir) in [
        (ExportPackagingMode::CombinedJson, "combined"),
        (ExportPackagingMode::SplitJson, "split"),
        (ExportPackagingMode::EsTypeScriptBarrel, "ts-barrel"),
    ] {
        core.set_export_packaging_mode(mode).unwrap();
        assert_bundle_matches_golden(&core, &fixture_dir("minimal-valid/expected").join(subdir));
    }
}
