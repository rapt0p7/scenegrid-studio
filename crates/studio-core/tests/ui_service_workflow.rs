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
    assert!(matches!(
        core.save_active_project(),
        Err(OperationError::Io(_))
    ));
    core.save_project_file(&proj_file).unwrap();

    // 2. Metadata & target console version
    core.update_project_metadata(ProjectMetadataUpdate {
        project_name: "Dungeon Audio".to_string(),
        target_console_version: "0.3.0".to_string(),
        target_console_commit: Some("7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5".to_string()),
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
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.9,
        send_target: Some("master".to_string()),
        send_gain: Some(0.5),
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
    })
    .unwrap();

    // 6. Export destination & packaging mode + save active project
    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::CombinedJson,
        asset_base_url: "assets".to_string(),
        emit_bank_id: false,
        emit_cli_handoff: true,
        export_output_dir: Some(out_dir.to_string_lossy().into_owned()),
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
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "b".to_string(),
        gain: 1.0,
        send_target: Some("a".to_string()),
        send_gain: Some(0.5),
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
