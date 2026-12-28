//! UI/MCP-neutral service tests for project lifecycle, save/open/export round-trip,
//! relative WAV resolution, dry-run export plans, and negative preflight diagnostics.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::{
    BankUpsertInput, BusUpsertInput, EventActionInput, ExportConfigUpdate, LeafSoundUpsertInput,
    OperationError, PackagingModeOption, ProjectMetadataUpdate, SnapshotBusGainInput,
};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "scenegrid-studio-ui-svc-{tag}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn make_pcm_wav(channels: u16, sample_rate: u32, bits: u16, frames: usize) -> Vec<u8> {
    let block_align = channels * (bits / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_size = frames * usize::from(block_align);
    let riff_size = 4 + 24 + 8 + data_size;
    let mut out = Vec::with_capacity(8 + riff_size);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.resize(out.len() + data_size, 0x33u8);
    out
}

#[test]
fn full_user_workflow_and_save_open_relative_wav_export_round_trip() {
    let tmp = TempDir::new("roundtrip");
    let proj_dir = tmp.path().join("project");
    let raw_wav = proj_dir.join("raw/ping.wav");
    fs::create_dir_all(raw_wav.parent().unwrap()).unwrap();
    let wav_bytes = make_pcm_wav(1, 48_000, 16, 48_000);
    fs::write(&raw_wav, &wav_bytes).unwrap();

    let proj_file = proj_dir.join("game.studio.json");
    let out_dir = tmp.path().join("dist/audio");

    // 1. New project + save so project directory is established
    let mut core = StudioCore::new();
    core.create_project("Milestone1 UI Flow");
    std::assert_matches!(core.save_active_project(), Err(OperationError::Io(_)));
    core.save_project_file(&proj_file).unwrap();

    // 2. Metadata & target console version
    core.update_project_metadata(ProjectMetadataUpdate {
        project_name: "Dungeon Audio".to_string(),
        target_console_version: "0.4.0".to_string(),
        target_console_commit: Some("5792402dde290faf7961af23237f1aff69117c25".to_string()),
        source_wav_dir: Some("raw".to_string()),
        export_output_dir: Some(out_dir.to_string_lossy().into_owned()),
    })
    .unwrap();

    // 3. Buses (master + sfx sending to master)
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
        send_gain: Some(0.5),
        filter: None,
        sidechain: None,
    })
    .unwrap();

    // 4 & 5. Leaf sound with relative WAV path + bank assignment + snapshot + event
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "ping".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: None,
        source_path: Some("raw/ping.wav".to_string()),
        bank_id: Some("core".to_string()),
        manifest_priority_high: true,
        is_loop: true,
        pitch_var: Some(0.05),
        volume_var: None,
        random_offset: None,
        voice_priority: Some(8.0),
        voice_virtualization: Some("kill".to_string()),
        chunk_is_looping: true,
        ducking: None,
        tail: None,
        spatial: None,
        has_panner: None,
    })
    .unwrap();

    core.upsert_snapshot_bus_gain(SnapshotBusGainInput {
        snapshot_id: "paused".to_string(),
        bus_id: "sfx".to_string(),
        gain: 0.25,
    })
    .unwrap();

    core.upsert_event_action(EventActionInput {
        event_id: "stop_ping".to_string(),
        action_type: "stop".to_string(),
        target: "ping".to_string(),
        allow_tail: true,
        fade_out: Some(150.0),
        ..EventActionInput::default()
    })
    .unwrap();

    // 6. Export destination & packaging mode + save active project
    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::CombinedJson,
        asset_base_url: "assets".to_string(),
        emit_bank_id: false,
        emit_cli_handoff: true,
        emit_registry_augmentation: false,
        export_output_dir: Some(out_dir.to_string_lossy().into_owned()),
        ram_quota_mb: None,
        global_voice_limit: None,
        seed: None,
    })
    .unwrap();
    let saved_path = core.save_active_project().unwrap();
    assert_eq!(saved_path, proj_file);

    // Reopen saved .studio.json into a clean StudioCore instance
    let mut reopened = StudioCore::new();
    reopened.open_project_file(&proj_file).unwrap();
    let snap = reopened.project_snapshot_view().unwrap();
    assert_eq!(snap.summary.project_name, "Dungeon Audio");
    assert_eq!(snap.buses.len(), 2);
    assert_eq!(snap.sounds.len(), 1);
    assert_eq!(snap.banks.len(), 1);
    assert_eq!(snap.snapshots.len(), 1);
    assert_eq!(snap.events.len(), 1);
    assert_eq!(snap.assets.len(), 1);
    assert!(snap.assets[0].pcm_mib_display.contains("0.183105 MiB"));

    // 7 & 8. Preflight passes cleanly
    let diags = reopened.preflight_diagnostics_view().unwrap();
    assert!(diags.is_empty(), "expected clean preflight, got {diags:?}");

    // 9 & 10. Dry-run plan preview writes ZERO files
    let plan = reopened.plan_wav_package_preview(&out_dir).unwrap();
    assert!(!out_dir.exists());
    assert!(
        plan.planned_files
            .contains(&"scenegrid.config.json".to_string())
    );
    assert!(plan.planned_files.contains(&"aliases.json".to_string()));
    assert_eq!(plan.assets[0].export_asset_path, "assets/ping.wav");

    // 11 & 12. Real export writes package files + WAV bytes without Studio metadata
    let outcome = reopened.export_wav_package_view(&out_dir).unwrap();
    assert!(out_dir.join("scenegrid.config.json").is_file());
    assert!(out_dir.join("aliases.json").is_file());
    assert_eq!(
        fs::read(out_dir.join("assets/ping.wav")).unwrap(),
        wav_bytes
    );
    assert_eq!(outcome.copied_wavs.len(), 1);

    let cfg_text = fs::read_to_string(out_dir.join("scenegrid.config.json")).unwrap();
    assert!(!cfg_text.contains("studio_format_version"));
    assert!(!cfg_text.contains("Dungeon Audio"));
    let cfg_json: Value = serde_json::from_str(&cfg_text).unwrap();
    assert_eq!(cfg_json["manifest"]["ping"]["url"], "assets/ping.wav");
    assert_eq!(cfg_json["manifest"]["ping"]["priority"], "high");
}

#[test]
fn service_negative_preflight_surfaces_structured_diagnostics() {
    let tmp = TempDir::new("neg");
    let mut core = StudioCore::new();
    core.create_project("Broken");
    core.set_project_dir(tmp.path());

    // Cyclic bus sends + sound with missing WAV source + unassigned sound
    core.upsert_bus_from_input(BusUpsertInput {
        id: "a".to_string(),
        gain: 1.0,
        send_target: Some("b".to_string()),
        send_gain: Some(0.5),
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "b".to_string(),
        gain: 1.0,
        send_target: Some("a".to_string()),
        send_gain: Some(0.5),
        filter: None,
        sidechain: None,
    })
    .unwrap();

    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "orphan".to_string(),
        bus_id: "a".to_string(),
        asset_stem: None,
        source_path: Some("raw/missing.wav".to_string()),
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
        has_panner: None,
    })
    .unwrap();

    // Bank referencing non-existent sound ID
    core.upsert_bank_from_input(BankUpsertInput {
        id: "core".to_string(),
        sounds: vec!["nonexistent".to_string()],
    })
    .unwrap();

    let diags = core.preflight_diagnostics_view().unwrap();
    assert!(diags.iter().any(|d| d.code == "cyclic_bus_send"));
    assert!(diags.iter().any(|d| d.code == "sound_missing_from_banks"));
    assert!(diags.iter().any(|d| d.code == "unknown_sound_reference"));
    assert!(diags.iter().any(|d| {
        d.code == "asset_source_missing"
            && d.entity_type == "asset"
            && d.entity_id == "orphan"
            && d.field_path == "assets.orphan.source_path"
    }));
    assert!(!diags.iter().any(|d| d.code == "invalid_wav_metadata"));

    let out_dir = tmp.path().join("never_written");
    let Err(OperationError::ValidationFailed(report)) = core.plan_wav_package_preview(&out_dir)
    else {
        panic!("expected ValidationFailed on broken project");
    };
    let codes: Vec<String> = studio_core::operations::diagnostics_to_views(&report)
        .into_iter()
        .map(|d| d.code)
        .collect();
    assert!(codes.contains(&"asset_source_missing".to_string()));
    assert!(!out_dir.exists());
}

#[test]
fn quoted_directory_and_missing_project_paths_return_clear_errors_or_normalize_cleanly() {
    let tmp = TempDir::new("path-handling");
    let proj_file = tmp.path().join("nested/my_game.studio.json");
    let quoted_path = format!("\"{}\"", proj_file.display());

    let mut core = StudioCore::new();
    core.create_project("Quoted Path Test");
    core.save_project_file(&quoted_path).unwrap();
    assert!(proj_file.is_file());

    let mut reopened = StudioCore::new();
    reopened.open_project_file(&quoted_path).unwrap();
    assert_eq!(
        reopened.project().unwrap().metadata.project_name,
        "Quoted Path Test"
    );

    // Passing a directory or trailing separator gives a clear message instead of Windows os error 5.
    let Err(OperationError::Io(dir_err)) = reopened.save_project_file(tmp.path()) else {
        panic!("expected Io error for directory");
    };
    assert!(dir_err.contains("is a directory"));

    let trailing = format!("{}\\", tmp.path().display());
    let Err(OperationError::Io(trail_err)) = reopened.open_project_file(&trailing) else {
        panic!("expected Io error for trailing slash");
    };
    assert!(trail_err.contains("directory path"));

    let missing_file = tmp.path().join("missing.studio.json");
    let Err(OperationError::Io(missing_err)) = reopened.open_project_file(&missing_file) else {
        panic!("expected Io error for missing file");
    };
    assert!(missing_err.contains("missing.studio.json"));
}

#[test]
fn upsert_event_action_rejects_multi_action_event_and_preserves_actions() {
    use studio_core::scenegrid::model::{EventAction, EventConfig, StopOptions};
    use studio_core::scenegrid::validation::{DiagnosticCode, EntityType};

    let fixture_json = include_str!("fixtures/multi-bus-basic/project.studio.json");
    let mut core = StudioCore::new();
    core.open_project_from_str(fixture_json).unwrap();

    let original_event = core.project().unwrap().events["ui_click"].clone();
    assert_eq!(original_event.actions.len(), 2);

    // Editing a multi-action event through the single-action operation must reject before mutating.
    let err = core
        .upsert_event_action(EventActionInput {
            event_id: " ui_click ".to_string(),
            action_type: "play".to_string(),
            target: "ambient_loop".to_string(),
            allow_tail: false,
            fade_out: None,
            ..EventActionInput::default()
        })
        .unwrap_err();

    let OperationError::ValidationFailed(report) = err else {
        panic!("expected ValidationFailed for multi-action event edit, got {err:?}");
    };
    assert_eq!(report.diagnostics.len(), 1);
    let diag = &report.diagnostics[0];
    assert_eq!(diag.code, DiagnosticCode::UnsupportedMultiActionEventEdit);
    assert_eq!(diag.entity_type, EntityType::Event);
    assert_eq!(diag.entity_id, "ui_click");
    assert_eq!(diag.field_path, "events.ui_click.actions");
    assert!(diag.message.contains("2 actions"));
    assert!(diag.message.contains("single-action"));

    assert_eq!(core.project().unwrap().events["ui_click"], original_event);

    // Creating a new single-action event still works.
    core.upsert_event_action(EventActionInput {
        event_id: "start_music".to_string(),
        action_type: "play".to_string(),
        target: "ambient_loop".to_string(),
        allow_tail: false,
        fade_out: None,
        ..EventActionInput::default()
    })
    .unwrap();
    assert_eq!(
        core.project().unwrap().events["start_music"].actions,
        vec![EventAction::play("ambient_loop")]
    );

    // Updating an existing single-action event still works.
    core.upsert_event_action(EventActionInput {
        event_id: "start_music".to_string(),
        action_type: "stop".to_string(),
        target: "ambient_loop".to_string(),
        allow_tail: true,
        fade_out: Some(150.0),
        ..EventActionInput::default()
    })
    .unwrap();
    assert_eq!(
        core.project().unwrap().events["start_music"].actions,
        vec![EventAction::stop(
            "ambient_loop",
            Some(StopOptions {
                allow_tail: Some(true),
                fade_out: Some(150.0),
            }),
        )]
    );

    // Updating an existing 0-action event also still works.
    core.add_event("empty_evt", EventConfig::default()).unwrap();
    core.upsert_event_action(EventActionInput {
        event_id: "empty_evt".to_string(),
        action_type: "play".to_string(),
        target: "click_sfx".to_string(),
        allow_tail: false,
        fade_out: None,
        ..EventActionInput::default()
    })
    .unwrap();
    assert_eq!(core.project().unwrap().events["empty_evt"].actions.len(), 1);
    assert_eq!(core.project().unwrap().events["ui_click"], original_event);
}

#[test]
fn remove_snapshot_bus_gain_preserves_snapshot_other_overrides_and_rejects_missing() {
    use studio_core::scenegrid::model::SnapshotBusConfig;
    use studio_core::scenegrid::validation::EntityType;

    let tmp = TempDir::new("snap-bus-remove");
    let proj_file = tmp.path().join("snap_remove.studio.json");

    let fixture_json = include_str!("fixtures/multi-bus-basic/project.studio.json");
    let mut core = StudioCore::new();
    core.open_project_from_str(fixture_json).unwrap();
    core.upsert_snapshot_bus_gain(SnapshotBusGainInput {
        snapshot_id: "combat".to_string(),
        bus_id: "sfx".to_string(),
        gain: 0.75,
    })
    .unwrap();

    // Missing snapshot is rejected without creating snapshots or altering existing ones.
    let before_missing_snap = core.project().unwrap().clone();
    let err = core
        .remove_snapshot_bus_gain("nonexistent_snap", "master")
        .unwrap_err();
    assert_eq!(
        err,
        OperationError::EntityNotFound {
            entity_type: EntityType::Snapshot,
            id: "nonexistent_snap".to_string(),
        }
    );
    assert_eq!(core.project().unwrap(), &before_missing_snap);

    // Missing override in an existing snapshot returns EntityNotFound(Bus) without side effects.
    let err = core
        .remove_snapshot_bus_gain("combat", "master")
        .unwrap_err();
    assert_eq!(
        err,
        OperationError::EntityNotFound {
            entity_type: EntityType::Bus,
            id: "master".to_string(),
        }
    );
    assert_eq!(core.project().unwrap(), &before_missing_snap);

    // Removing one override preserves the snapshot, its other override, other snapshots, and buses.
    core.remove_snapshot_bus_gain(" quiet ", " sfx ").unwrap();
    let proj = core.project().unwrap();
    assert_eq!(
        proj.snapshots["quiet"].buses.get("master"),
        Some(&SnapshotBusConfig::new(0.5))
    );
    assert!(!proj.snapshots["quiet"].buses.contains_key("sfx"));
    assert_eq!(
        proj.snapshots["combat"].buses.get("sfx"),
        Some(&SnapshotBusConfig::new(0.75))
    );
    assert!(proj.buses.contains_key("sfx"));
    assert!(proj.buses.contains_key("master"));

    // Save/reopen & export_project continue to succeed after removing one override.
    core.save_project_file(&proj_file).unwrap();
    let mut reopened = StudioCore::new();
    reopened.open_project_file(&proj_file).unwrap();
    assert_eq!(
        reopened.project().unwrap().snapshots["quiet"].buses.len(),
        1
    );
    let bundle = reopened.export_project().unwrap();
    let cfg: Value = serde_json::from_str(&bundle.files["scenegrid.config.json"]).unwrap();
    assert_eq!(cfg["snapshots"]["quiet"]["buses"]["master"]["gain"], 0.5);
    assert!(cfg["snapshots"]["quiet"]["buses"].get("sfx").is_none());

    // Removing the last override preserves the snapshot with an empty buses map and still exports cleanly.
    reopened
        .remove_snapshot_bus_gain("quiet", "master")
        .unwrap();
    let quiet_after = &reopened.project().unwrap().snapshots["quiet"];
    assert!(quiet_after.buses.is_empty());
    let bundle_empty = reopened.export_project().unwrap();
    let cfg_empty: Value =
        serde_json::from_str(&bundle_empty.files["scenegrid.config.json"]).unwrap();
    assert_eq!(
        cfg_empty["snapshots"]["quiet"]["buses"],
        serde_json::json!({})
    );
}

#[test]
fn runtime_export_settings_update_validate_round_trip_and_export_modes() {
    use studio_core::scenegrid::validation::{DiagnosticCode, EntityType};

    let tmp = TempDir::new("runtime-export-settings");
    let proj_dir = tmp.path().join("project");
    let raw_wav = proj_dir.join("raw/ping.wav");
    fs::create_dir_all(raw_wav.parent().unwrap()).unwrap();
    fs::write(&raw_wav, make_pcm_wav(1, 48_000, 16, 48_000)).unwrap();
    let proj_file = proj_dir.join("runtime_settings.studio.json");

    let mut core = StudioCore::new();
    std::assert_matches!(
        core.update_export_config(ExportConfigUpdate {
            packaging_mode: PackagingModeOption::CombinedJson,
            asset_base_url: "assets".to_string(),
            emit_bank_id: false,
            emit_cli_handoff: false,
            emit_registry_augmentation: false,
            export_output_dir: None,
            ram_quota_mb: Some(24.0),
            global_voice_limit: Some(16),
            seed: Some(42),
        }),
        Err(OperationError::NoActiveProject)
    );

    core.create_project("Runtime Settings Flow");
    core.save_project_file(&proj_file).unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "master".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "ping".to_string(),
        bus_id: "master".to_string(),
        asset_stem: None,
        source_path: Some("raw/ping.wav".to_string()),
        bank_id: Some("core".to_string()),
        manifest_priority_high: true,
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

    // Unconfigured defaults omit top-level scalars in Combined JSON.
    let default_bundle = core.export_project().unwrap();
    let default_cfg: Value =
        serde_json::from_str(&default_bundle.files["scenegrid.config.json"]).unwrap();
    assert!(default_cfg.get("ramQuotaMb").is_none());
    assert!(default_cfg.get("globalVoiceLimit").is_none());
    assert!(default_cfg.get("seed").is_none());

    // Valid update sets all three runtime scalars and projects them in summary.
    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::CombinedJson,
        asset_base_url: "assets".to_string(),
        emit_bank_id: false,
        emit_cli_handoff: false,
        emit_registry_augmentation: false,
        export_output_dir: Some(
            tmp.path()
                .join("out_combined")
                .to_string_lossy()
                .into_owned(),
        ),
        ram_quota_mb: Some(24.5),
        global_voice_limit: Some(48),
        seed: Some(0),
    })
    .unwrap();
    let summary = core.project_snapshot_view().unwrap().summary;
    assert_eq!(summary.ram_quota_mb, Some(24.5));
    assert_eq!(summary.global_voice_limit, Some(48));
    assert_eq!(summary.seed, Some(0));

    // Invalid ram_quota_mb values and zero global_voice_limit fail cleanly without mutating state.
    let before_invalid = core.project().unwrap().clone();
    for bad_quota in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        let err = core
            .update_export_config(ExportConfigUpdate {
                packaging_mode: PackagingModeOption::CombinedJson,
                asset_base_url: "assets".to_string(),
                emit_bank_id: false,
                emit_cli_handoff: false,
                emit_registry_augmentation: false,
                export_output_dir: None,
                ram_quota_mb: Some(bad_quota),
                global_voice_limit: Some(12),
                seed: Some(99),
            })
            .unwrap_err();
        match err {
            OperationError::ValidationFailed(report) => {
                assert!(report.errors().any(|d| {
                    d.code == DiagnosticCode::InvalidExportSetting
                        && d.entity_type == EntityType::Project
                        && d.field_path == "export_settings.ram_quota_mb"
                }));
            }
            other => panic!("expected ValidationFailed for quota {bad_quota}, got {other:?}"),
        }
        assert_eq!(core.project().unwrap(), &before_invalid);
    }

    let err = core
        .update_export_config(ExportConfigUpdate {
            packaging_mode: PackagingModeOption::CombinedJson,
            asset_base_url: "assets".to_string(),
            emit_bank_id: false,
            emit_cli_handoff: false,
            emit_registry_augmentation: false,
            export_output_dir: None,
            ram_quota_mb: Some(10.0),
            global_voice_limit: Some(0),
            seed: Some(99),
        })
        .unwrap_err();
    match err {
        OperationError::ValidationFailed(report) => {
            assert!(report.errors().any(|d| {
                d.code == DiagnosticCode::InvalidExportSetting
                    && d.field_path == "export_settings.global_voice_limit"
            }));
        }
        other => panic!("expected ValidationFailed for voice limit 0, got {other:?}"),
    }
    assert_eq!(core.project().unwrap(), &before_invalid);

    // Save/open round-trip preserves all three runtime export settings.
    core.save_active_project().unwrap();
    let mut reopened = StudioCore::new();
    reopened.open_project_file(&proj_file).unwrap();
    let reopened_summary = reopened.project_snapshot_view().unwrap().summary;
    assert_eq!(reopened_summary.ram_quota_mb, Some(24.5));
    assert_eq!(reopened_summary.global_voice_limit, Some(48));
    assert_eq!(reopened_summary.seed, Some(0));

    // Combined JSON emits ramQuotaMb, globalVoiceLimit, seed without leaking Studio metadata.
    let combined_dir = tmp.path().join("pkg_combined");
    reopened.export_wav_package_view(&combined_dir).unwrap();
    let combined_text = fs::read_to_string(combined_dir.join("scenegrid.config.json")).unwrap();
    let combined_json: Value = serde_json::from_str(&combined_text).unwrap();
    assert_eq!(combined_json["ramQuotaMb"], 24.5);
    assert_eq!(combined_json["globalVoiceLimit"], 48);
    assert_eq!(combined_json["seed"], 0);

    // Split JSON preserves the exact 7-file contract and omits top-level runtime scalars.
    reopened
        .update_export_config(ExportConfigUpdate {
            packaging_mode: PackagingModeOption::SplitJson,
            asset_base_url: "assets".to_string(),
            emit_bank_id: false,
            emit_cli_handoff: false,
            emit_registry_augmentation: false,
            export_output_dir: None,
            ram_quota_mb: Some(24.5),
            global_voice_limit: Some(48),
            seed: Some(777),
        })
        .unwrap();
    let split_dir = tmp.path().join("pkg_split");
    reopened.export_wav_package_view(&split_dir).unwrap();
    assert!(!split_dir.join("scenegrid.config.json").exists());
    for expected in [
        "buses.json",
        "snapshots.json",
        "sound-map.json",
        "events.json",
        "banks.json",
        "sound-manifest.json",
        "audio-sizes.json",
    ] {
        let content = fs::read_to_string(split_dir.join(expected)).unwrap();
        assert!(!content.contains("ramQuotaMb"));
        assert!(!content.contains("globalVoiceLimit"));
        assert!(!content.contains("\"seed\""));
    }

    // ES / TypeScript Barrel preserves the exact 8-file contract without inventing runtime scalar exports.
    reopened
        .update_export_config(ExportConfigUpdate {
            packaging_mode: PackagingModeOption::EsTypeScriptBarrel,
            asset_base_url: "assets".to_string(),
            emit_bank_id: false,
            emit_cli_handoff: false,
            emit_registry_augmentation: false,
            export_output_dir: None,
            ram_quota_mb: Some(24.5),
            global_voice_limit: Some(48),
            seed: Some(777),
        })
        .unwrap();
    let ts_dir = tmp.path().join("pkg_ts");
    reopened.export_wav_package_view(&ts_dir).unwrap();
    let ts_index = fs::read_to_string(ts_dir.join("index.ts")).unwrap();
    assert!(!ts_index.contains("ramQuotaMb"));
    assert!(!ts_index.contains("globalVoiceLimit"));
    assert!(!ts_index.contains("seed"));
    assert!(!ts_dir.join("scenegrid.config.json").exists());

    // Clearing settings back to None removes the top-level runtime keys in Combined JSON again.
    reopened
        .update_export_config(ExportConfigUpdate {
            packaging_mode: PackagingModeOption::CombinedJson,
            asset_base_url: "assets".to_string(),
            emit_bank_id: false,
            emit_cli_handoff: false,
            emit_registry_augmentation: false,
            export_output_dir: None,
            ram_quota_mb: None,
            global_voice_limit: None,
            seed: None,
        })
        .unwrap();
    let cleared_bundle = reopened.export_project().unwrap();
    let cleared_cfg: Value =
        serde_json::from_str(&cleared_bundle.files["scenegrid.config.json"]).unwrap();
    assert!(cleared_cfg.get("ramQuotaMb").is_none());
    assert!(cleared_cfg.get("globalVoiceLimit").is_none());
    assert!(cleared_cfg.get("seed").is_none());
}

#[test]
fn source_wav_dir_update_validation_round_trip_and_relative_path_preservation() {
    let tmp = TempDir::new("source-wav-dir");
    let proj_dir = tmp.path().join("project");
    let raw_wav = proj_dir.join("raw/ping.wav");
    fs::create_dir_all(raw_wav.parent().unwrap()).unwrap();
    fs::write(&raw_wav, make_pcm_wav(1, 48_000, 16, 48_000)).unwrap();
    let proj_file = proj_dir.join("paths.studio.json");

    let mut core = StudioCore::new();
    core.create_project("Source Dir Project");
    core.save_project_file(&proj_file).unwrap();

    // Preserves relative path verbatim after trimming/unquoting (does not convert to absolute).
    core.update_project_metadata(ProjectMetadataUpdate {
        project_name: "Source Dir Project".to_string(),
        target_console_version: "0.4.0".to_string(),
        target_console_commit: None,
        source_wav_dir: Some("  \"raw/wavs\"  ".to_string()),
        export_output_dir: None,
    })
    .unwrap();
    assert_eq!(
        core.project()
            .unwrap()
            .metadata
            .project_paths
            .source_wav_dir
            .as_deref(),
        Some("raw/wavs")
    );
    assert_eq!(
        core.project_snapshot_view().unwrap().summary.source_wav_dir,
        "raw/wavs"
    );

    // Invalid inputs reject cleanly and preserve the previous source_wav_dir value.
    for bad in ["raw\0bad", "raw\nwavs"] {
        std::assert_matches!(
            core.update_project_metadata(ProjectMetadataUpdate {
                project_name: "Source Dir Project".to_string(),
                target_console_version: "0.4.0".to_string(),
                target_console_commit: None,
                source_wav_dir: Some(bad.to_string()),
                export_output_dir: None,
            }),
            Err(OperationError::Io(_))
        );
        assert_eq!(
            core.project()
                .unwrap()
                .metadata
                .project_paths
                .source_wav_dir
                .as_deref(),
            Some("raw/wavs")
        );
    }

    for file_path in [
        "raw/ping.wav".to_string(),
        raw_wav.to_string_lossy().into_owned(),
    ] {
        let err = core
            .update_project_metadata(ProjectMetadataUpdate {
                project_name: "Source Dir Project".to_string(),
                target_console_version: "0.4.0".to_string(),
                target_console_commit: None,
                source_wav_dir: Some(file_path),
                export_output_dir: None,
            })
            .unwrap_err();
        assert!(err.to_string().contains("points to a file"));
        assert_eq!(
            core.project()
                .unwrap()
                .metadata
                .project_paths
                .source_wav_dir
                .as_deref(),
            Some("raw/wavs")
        );
    }

    // Save/open round-trips the relative path in .studio.json while keeping it out of runtime exports.
    core.upsert_bus_from_input(BusUpsertInput {
        id: "master".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "ping".to_string(),
        bus_id: "master".to_string(),
        asset_stem: None,
        source_path: Some("raw/ping.wav".to_string()),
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
    core.save_active_project().unwrap();

    let saved_json: Value = serde_json::from_str(&fs::read_to_string(&proj_file).unwrap()).unwrap();
    assert_eq!(
        saved_json["metadata"]["project_paths"]["source_wav_dir"],
        "raw/wavs"
    );

    let mut reopened = StudioCore::new();
    reopened.open_project_file(&proj_file).unwrap();
    assert_eq!(
        reopened
            .project_snapshot_view()
            .unwrap()
            .summary
            .source_wav_dir,
        "raw/wavs"
    );

    let export_cfg = reopened.export_project().unwrap().files["scenegrid.config.json"].clone();
    assert!(!export_cfg.contains("source_wav_dir"));
    assert!(!export_cfg.contains("raw/wavs"));

    // Clearing source_wav_dir removes the optional field on save.
    reopened
        .update_project_metadata(ProjectMetadataUpdate {
            project_name: "Source Dir Project".to_string(),
            target_console_version: "0.4.0".to_string(),
            target_console_commit: None,
            source_wav_dir: Some("   ".to_string()),
            export_output_dir: None,
        })
        .unwrap();
    assert_eq!(
        reopened
            .project()
            .unwrap()
            .metadata
            .project_paths
            .source_wav_dir,
        None
    );
    reopened.save_active_project().unwrap();
    let cleared_json: Value =
        serde_json::from_str(&fs::read_to_string(&proj_file).unwrap()).unwrap();
    assert!(
        cleared_json["metadata"]["project_paths"]
            .get("source_wav_dir")
            .is_none()
    );
}

#[test]
fn multi_action_event_list_operations_validation_round_trip_and_export() {
    use studio_core::scenegrid::model::{EventAction, ExportPackagingMode, StopOptions};
    use studio_core::scenegrid::validation::{DiagnosticCode, EntityType};

    let tmp = TempDir::new("multi-action-events");
    let proj_dir = tmp.path().join("project");
    fs::create_dir_all(proj_dir.join("raw-assets")).unwrap();
    fs::write(
        proj_dir.join("raw-assets/ambient_loop.wav"),
        make_pcm_wav(2, 48_000, 16, 48_000),
    )
    .unwrap();
    fs::write(
        proj_dir.join("raw-assets/click_sfx.wav"),
        make_pcm_wav(1, 48_000, 16, 12_000),
    )
    .unwrap();

    let proj_file = proj_dir.join("project.studio.json");
    fs::write(
        &proj_file,
        include_str!("fixtures/multi-bus-basic/project.studio.json"),
    )
    .unwrap();

    let mut core = StudioCore::new();
    core.open_project_file(&proj_file).unwrap();
    assert_eq!(
        core.project().unwrap().events["ui_click"].actions,
        vec![
            EventAction::play("click_sfx"),
            EventAction::stop(
                "ambient_loop",
                Some(StopOptions {
                    allow_tail: Some(true),
                    fade_out: Some(250.0),
                }),
            ),
        ]
    );

    // Append a third action without disturbing existing order.
    let new_idx = core
        .append_event_action(EventActionInput {
            event_id: " ui_click ".to_string(),
            action_type: "play".to_string(),
            target: "ambient_loop".to_string(),
            allow_tail: false,
            fade_out: None,
            ..EventActionInput::default()
        })
        .unwrap();
    assert_eq!(new_idx, 2);
    assert_eq!(core.project().unwrap().events["ui_click"].actions.len(), 3);

    // Edit action [1] only, leaving [0] and [2] untouched.
    core.update_event_action_at(
        1,
        EventActionInput {
            event_id: "ui_click".to_string(),
            action_type: "stop".to_string(),
            target: "ambient_loop".to_string(),
            allow_tail: false,
            fade_out: Some(120.0),
            ..EventActionInput::default()
        },
    )
    .unwrap();
    assert_eq!(
        core.project().unwrap().events["ui_click"].actions,
        vec![
            EventAction::play("click_sfx"),
            EventAction::stop(
                "ambient_loop",
                Some(StopOptions {
                    allow_tail: None,
                    fade_out: Some(120.0),
                }),
            ),
            EventAction::play("ambient_loop"),
        ]
    );

    // Move [2] earlier, then check boundary no-ops, then move [0] later.
    assert_eq!(
        core.move_event_action("ui_click", 2, true).unwrap(),
        Some(1)
    );
    assert_eq!(core.move_event_action("ui_click", 0, true).unwrap(), None);
    assert_eq!(core.move_event_action("ui_click", 2, false).unwrap(), None);
    assert_eq!(
        core.move_event_action("ui_click", 0, false).unwrap(),
        Some(1)
    );
    assert_eq!(
        core.project().unwrap().events["ui_click"].actions,
        vec![
            EventAction::play("ambient_loop"),
            EventAction::play("click_sfx"),
            EventAction::stop(
                "ambient_loop",
                Some(StopOptions {
                    allow_tail: None,
                    fade_out: Some(120.0),
                }),
            ),
        ]
    );

    // Remove middle action [1] and preserve remaining order.
    let removed = core.remove_event_action_at("ui_click", 1).unwrap();
    assert_eq!(removed, EventAction::play("click_sfx"));
    assert_eq!(
        core.project().unwrap().events["ui_click"].actions,
        vec![
            EventAction::play("ambient_loop"),
            EventAction::stop(
                "ambient_loop",
                Some(StopOptions {
                    allow_tail: None,
                    fade_out: Some(120.0),
                }),
            ),
        ]
    );

    // Invalid IDs, indices, action types, or fade_out reject without mutating project state.
    let snapshot_before_err = core.project().unwrap().events["ui_click"].clone();
    std::assert_matches!(
        core.append_event_action(EventActionInput {
            event_id: "  ".to_string(),
            action_type: "play".to_string(),
            target: "click_sfx".to_string(),
            allow_tail: false,
            fade_out: None,
            ..EventActionInput::default()
        }),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Event,
            ..
        })
    );
    std::assert_matches!(
        core.update_event_action_at(
            0,
            EventActionInput {
                event_id: "missing_event".to_string(),
                action_type: "play".to_string(),
                target: "click_sfx".to_string(),
                allow_tail: false,
                fade_out: None,
                ..EventActionInput::default()
            }
        ),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Event,
            ..
        })
    );
    std::assert_matches!(
        core.append_event_action(EventActionInput {
            event_id: "ui_click".to_string(),
            action_type: "play".to_string(),
            target: " ".to_string(),
            allow_tail: false,
            fade_out: None,
            ..EventActionInput::default()
        }),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Sound,
            ..
        })
    );
    std::assert_matches!(
        core.append_event_action(EventActionInput {
            event_id: "ui_click".to_string(),
            action_type: "unknown_action".to_string(),
            target: "click_sfx".to_string(),
            allow_tail: false,
            fade_out: None,
            ..EventActionInput::default()
        }),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Event,
            ..
        })
    );
    for bad_fade in [-1.0, f64::NAN, f64::INFINITY] {
        let Err(OperationError::ValidationFailed(report)) = core.update_event_action_at(
            1,
            EventActionInput {
                event_id: "ui_click".to_string(),
                action_type: "stop".to_string(),
                target: "ambient_loop".to_string(),
                allow_tail: true,
                fade_out: Some(bad_fade),
                ..EventActionInput::default()
            },
        ) else {
            panic!("expected ValidationFailed for fade_out {bad_fade}");
        };
        assert!(
            report
                .errors()
                .any(|d| d.code == DiagnosticCode::InvalidEventActionOption)
        );
    }
    for out_of_range in [
        core.update_event_action_at(
            5,
            EventActionInput {
                event_id: "ui_click".to_string(),
                action_type: "play".to_string(),
                target: "click_sfx".to_string(),
                allow_tail: false,
                fade_out: None,
                ..EventActionInput::default()
            },
        )
        .unwrap_err(),
        core.remove_event_action_at("ui_click", 5).unwrap_err(),
        core.move_event_action("ui_click", 5, true).unwrap_err(),
    ] {
        let OperationError::ValidationFailed(report) = out_of_range else {
            panic!("expected out-of-range ValidationFailed, got {out_of_range:?}");
        };
        assert!(
            report
                .errors()
                .any(|d| d.code == DiagnosticCode::InvalidEventActionOption)
        );
    }
    assert_eq!(
        core.project().unwrap().events["ui_click"],
        snapshot_before_err
    );

    // Save/open round-trip and Combined/Split/TS exports preserve ordered action list & shape.
    core.save_active_project().unwrap();
    let mut reopened = StudioCore::new();
    reopened.open_project_file(&proj_file).unwrap();
    assert_eq!(
        reopened.project().unwrap().events["ui_click"],
        snapshot_before_err
    );

    let out_dir = tmp.path().join("pkg_combined");
    reopened.export_wav_package_view(&out_dir).unwrap();
    let combined_cfg: Value =
        serde_json::from_str(&fs::read_to_string(out_dir.join("scenegrid.config.json")).unwrap())
            .unwrap();
    assert_eq!(
        combined_cfg["events"]["ui_click"]["actions"],
        serde_json::json!([
            { "type": "play", "target": "ambient_loop" },
            { "type": "stop", "target": "ambient_loop", "options": { "fadeOut": 120.0 } },
        ])
    );

    reopened
        .set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_bundle = reopened.export_project().unwrap();
    let split_events: Value = serde_json::from_str(&split_bundle.files["events.json"]).unwrap();
    assert_eq!(split_events, combined_cfg["events"]);
}

#[test]
fn service_upsert_bus_exposes_and_updates_filter_and_sidechain_views() {
    use studio_core::operations::{BiquadFilterType, BusFilterConfig, BusSidechainConfig};

    let mut core = StudioCore::new();
    core.create_project("Bus Filter Service Flow");

    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.9,
        send_target: None,
        send_gain: None,
        filter: Some(BusFilterConfig::biquad(
            BiquadFilterType::Notch,
            1500.0,
            Some(2.0),
        )),
        sidechain: Some(BusSidechainConfig { enabled: true }),
    })
    .unwrap();

    let snapshot = core.project_snapshot_view().unwrap();
    let sfx = snapshot.buses.iter().find(|b| b.id == "sfx").unwrap();
    assert_eq!(
        sfx.filter,
        Some(BusFilterConfig::biquad(
            BiquadFilterType::Notch,
            1500.0,
            Some(2.0)
        ))
    );
    assert_eq!(sfx.sidechain, Some(BusSidechainConfig { enabled: true }));

    // Update to reverb and disable sidechain, then clear both.
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.75,
        send_target: None,
        send_gain: None,
        filter: Some(BusFilterConfig::reverb(Some(1.8), Some(2.2))),
        sidechain: Some(BusSidechainConfig { enabled: false }),
    })
    .unwrap();
    let updated = core.project_snapshot_view().unwrap();
    let sfx_updated = updated.buses.iter().find(|b| b.id == "sfx").unwrap();
    assert_eq!(sfx_updated.gain, Some(0.75));
    assert_eq!(
        sfx_updated.filter,
        Some(BusFilterConfig::reverb(Some(1.8), Some(2.2)))
    );
    assert_eq!(
        sfx_updated.sidechain,
        Some(BusSidechainConfig { enabled: false })
    );

    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    let cleared = core.project_snapshot_view().unwrap();
    let sfx_cleared = cleared.buses.iter().find(|b| b.id == "sfx").unwrap();
    assert_eq!(sfx_cleared.filter, None);
    assert_eq!(sfx_cleared.sidechain, None);
}
