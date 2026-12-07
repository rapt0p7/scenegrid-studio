//! End-to-end tests for Milestone 1 WAV source validation, dry-run planning,
//! atomic package export across all three packaging modes, and structured diagnostics.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::OperationError;
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, CliAliasMetadata, EventAction, EventConfig, ExportPackagingMode,
    ManifestPriority, SnapshotBusConfig, SnapshotConfig, SoundConfig, WavAssetSpec,
};
use studio_core::scenegrid::pcm;
use studio_core::scenegrid::validation::{DiagnosticCode, DiagnosticSeverity, EntityType};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempTestDir {
    path: PathBuf,
}

impl TempTestDir {
    fn new(prefix: &str) -> Self {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "scenegrid-studio-{prefix}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn make_pcm_wav(
    audio_format: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    sample_frames: usize,
) -> Vec<u8> {
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_size = sample_frames * usize::from(block_align);
    let riff_size = 4 + (8 + 16) + (8 + data_size);

    let mut out = Vec::with_capacity(8 + riff_size);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");

    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&audio_format.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());

    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.resize(out.len() + data_size, 0x2Au8);
    out
}

fn write_wav(dir: &Path, relative: &str, bytes: &[u8]) -> PathBuf {
    let full = dir.join(relative);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&full, bytes).unwrap();
    full
}

fn setup_basic_core(root: &Path, wav_rel: &str, stem: &str, wav_bytes: &[u8]) -> StudioCore {
    write_wav(root, wav_rel, wav_bytes);

    let mut core = StudioCore::new();
    core.create_project("wav-test");
    core.set_project_dir(root);
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_wav_asset(WavAssetSpec::with_source(stem, wav_rel, 1.0, 2, 48_000))
        .unwrap();
    core.add_sound(stem, SoundConfig::leaf("master", stem))
        .unwrap();
    core.add_bank("core", BankConfig::new(vec![stem.to_string()]))
        .unwrap();
    core
}

fn assert_no_leaks(content: &str, extra_forbidden: &[&str]) {
    let base_forbidden = [
        "studio_format_version",
        "studioFormatVersion",
        "target_console_version",
        "target_console_commit",
        "project_name",
        "project_paths",
        "export_settings",
        "source_wav_dir",
        "export_output_dir",
    ];
    for token in base_forbidden.iter().chain(extra_forbidden.iter()) {
        assert!(
            !content.contains(token),
            "exported payload unexpectedly contained forbidden token '{token}'"
        );
    }
}

#[test]
fn validates_8_16_24_and_32_bit_pcm_wavs_and_computes_decoded_float32_mib() {
    let tmp = TempTestDir::new("bit-depths");

    for bits in [8u16, 16, 24, 32] {
        let wav_bytes = make_pcm_wav(1, 2, 48_000, bits, 48_000);
        let stem = format!("tone_{bits}");
        let rel = format!("sources/{stem}.wav");
        let core = setup_basic_core(tmp.path(), &rel, &stem, &wav_bytes);

        let info = core.validate_wav_asset(&stem).unwrap();
        assert_eq!(info.bits_per_sample, bits);
        assert_eq!(info.channels, 2);
        assert_eq!(info.sample_rate, 48_000);
        assert_eq!(info.sample_frames, 48_000);
        assert_eq!(info.file_bytes, wav_bytes.len() as u64);

        // Must match 32-bit float PCM formula (frames * channels * 4 / 1048576), not file byte size.
        let expected_mib = pcm::calculate_pcm_mib_from_frames(48_000, 2).unwrap();
        assert!((info.pcm_size_mib - expected_mib).abs() < 1e-12);
        let raw_file_mib = (wav_bytes.len() as f64) / 1_048_576.0;
        if bits != 32 {
            assert!((info.pcm_size_mib - raw_file_mib).abs() > 0.01);
        }
    }
}

#[test]
fn rejects_malformed_truncated_compressed_and_missing_wav_sources_with_structured_diagnostics() {
    let tmp = TempTestDir::new("wav-errors");

    // 1. Missing source file
    let mut missing_core = StudioCore::new();
    missing_core.create_project("missing");
    missing_core.set_project_dir(tmp.path());
    missing_core
        .add_wav_asset(WavAssetSpec::with_source(
            "ghost",
            "sources/does_not_exist.wav",
            1.0,
            1,
            48_000,
        ))
        .unwrap();
    let Err(OperationError::ValidationFailed(report)) = missing_core.validate_wav_asset("ghost")
    else {
        panic!("expected missing source error");
    };
    assert!(report.has_code_for_entity(DiagnosticCode::AssetSourceMissing, EntityType::Asset));

    // 2. Directory path instead of file -> AssetSourceNotReadable
    let dir_as_wav = tmp.path().join("sources/dir_as_wav.wav");
    fs::create_dir_all(&dir_as_wav).unwrap();
    missing_core
        .update_wav_asset(
            "ghost",
            WavAssetSpec::with_source("ghost", "sources/dir_as_wav.wav", 1.0, 1, 48_000),
        )
        .unwrap();
    let Err(OperationError::ValidationFailed(report)) = missing_core.validate_wav_asset("ghost")
    else {
        panic!("expected unreadable source error");
    };
    assert!(report.has_code_for_entity(DiagnosticCode::AssetSourceNotReadable, EntityType::Asset));

    // 3. Malformed RIFF header
    let bad_core = setup_basic_core(tmp.path(), "sources/bad.wav", "bad", b"OggS\x00\x02badwav");
    let Err(OperationError::ValidationFailed(report)) = bad_core.validate_wav_asset("bad") else {
        panic!("expected invalid header error");
    };
    assert!(report.has_code_for_entity(DiagnosticCode::InvalidRiffWaveHeader, EntityType::Asset));

    // 4. Truncated PCM data
    let mut trunc_bytes = make_pcm_wav(1, 2, 48_000, 16, 4096);
    trunc_bytes.truncate(trunc_bytes.len() - 32);
    let trunc_core = setup_basic_core(tmp.path(), "sources/trunc.wav", "trunc", &trunc_bytes);
    let Err(OperationError::ValidationFailed(report)) = trunc_core.validate_wav_asset("trunc")
    else {
        panic!("expected truncated data error");
    };
    assert!(report.has_code_for_entity(
        DiagnosticCode::MalformedOrTruncatedPcmData,
        EntityType::Asset
    ));

    // 5. Unsupported/compressed WAVE format (IEEE float tag 3 and ADPCM tag 2)
    let float_bytes = make_pcm_wav(3, 2, 48_000, 32, 1024);
    let float_core = setup_basic_core(tmp.path(), "sources/flt.wav", "flt", &float_bytes);
    let Err(OperationError::ValidationFailed(report)) = float_core.validate_wav_asset("flt") else {
        panic!("expected unsupported format error");
    };
    assert!(report.has_code_for_entity(DiagnosticCode::UnsupportedWavFormat, EntityType::Asset));

    let adpcm_bytes = make_pcm_wav(2, 1, 22_050, 4, 0);
    let adpcm_core = setup_basic_core(tmp.path(), "sources/adpcm.wav", "adpcm", &adpcm_bytes);
    let Err(OperationError::ValidationFailed(report)) = adpcm_core.validate_wav_asset("adpcm")
    else {
        panic!("expected unsupported format error");
    };
    assert!(report.has_code_for_entity(DiagnosticCode::UnsupportedWavFormat, EntityType::Asset));
}

#[test]
fn rejects_single_dot_stem_violations_duplicate_stems_and_source_dest_collisions() {
    let tmp = TempTestDir::new("stem-and-collisions");
    let wav = make_pcm_wav(1, 1, 48_000, 16, 24_000);
    let out_dir = tmp.path().join("pkg");

    // 1. Extra dot stem violation & unmapped sound_id != stem
    write_wav(tmp.path(), "src/kick.v1.wav", &wav);
    let mut bad_stem = StudioCore::new();
    bad_stem.create_project("bad-stem");
    bad_stem.set_project_dir(tmp.path());
    bad_stem.add_bus("master", BusConfig::new(1.0)).unwrap();
    bad_stem
        .add_wav_asset(WavAssetSpec::with_source(
            "kick.v1",
            "src/kick.v1.wav",
            0.5,
            1,
            48_000,
        ))
        .unwrap();
    bad_stem
        .add_sound("kick", SoundConfig::leaf("master", "kick.v1"))
        .unwrap();
    bad_stem
        .add_bank("core", BankConfig::new(vec!["kick".to_string()]))
        .unwrap();
    let Err(OperationError::ValidationFailed(report)) = bad_stem.plan_wav_package_export(&out_dir)
    else {
        panic!("expected stem errors");
    };
    assert!(report.has_code_for_entity(DiagnosticCode::InvalidAssetStem, EntityType::Asset));
    assert!(report.has_code_for_entity(DiagnosticCode::MismatchedAssetStem, EntityType::Sound));

    // 2. Duplicate destination stem (case-insensitive collision on Windows / duplicate stem without CLI alias)
    write_wav(tmp.path(), "src/hit.wav", &wav);
    write_wav(tmp.path(), "src/Hit.wav", &wav);
    let mut dup_dest = StudioCore::new();
    dup_dest.create_project("dup-dest");
    dup_dest.set_project_dir(tmp.path());
    dup_dest.add_bus("master", BusConfig::new(1.0)).unwrap();
    dup_dest
        .add_wav_asset(WavAssetSpec::with_source(
            "hit",
            "src/hit.wav",
            0.5,
            1,
            48_000,
        ))
        .unwrap();
    dup_dest
        .add_wav_asset(WavAssetSpec::with_source(
            "Hit",
            "src/Hit.wav",
            0.5,
            1,
            48_000,
        ))
        .unwrap();
    let mut s1 = SoundConfig::leaf("master", "hit");
    s1.explicit_stem_mapping = true;
    let mut s2 = SoundConfig::leaf("master", "Hit");
    s2.explicit_stem_mapping = true;
    dup_dest.add_sound("sound_a", s1).unwrap();
    dup_dest.add_sound("sound_b", s2).unwrap();
    dup_dest
        .add_bank(
            "core",
            BankConfig::new(vec!["sound_a".to_string(), "sound_b".to_string()]),
        )
        .unwrap();

    let Err(OperationError::ValidationFailed(report)) = dup_dest.plan_wav_package_export(&out_dir)
    else {
        panic!("expected DuplicateDestinationStem");
    };
    assert!(report.has_code(DiagnosticCode::DuplicateDestinationStem));

    // 3. Source/destination collision (source WAV lives at <output_dir>/assets/ping.wav)
    let collision_out = tmp.path().join("inplace_export");
    write_wav(&collision_out, "assets/ping.wav", &wav);
    let mut collision_core = StudioCore::new();
    collision_core.create_project("collision");
    collision_core.set_project_dir(tmp.path());
    collision_core
        .add_bus("master", BusConfig::new(1.0))
        .unwrap();
    collision_core
        .add_wav_asset(WavAssetSpec::with_source(
            "ping",
            "inplace_export/assets/ping.wav",
            0.5,
            1,
            48_000,
        ))
        .unwrap();
    collision_core
        .add_sound("ping", SoundConfig::leaf("master", "ping"))
        .unwrap();
    collision_core
        .add_bank("core", BankConfig::new(vec!["ping".to_string()]))
        .unwrap();

    let Err(OperationError::ValidationFailed(report)) =
        collision_core.export_wav_package(&collision_out)
    else {
        panic!("expected SourceDestinationCollision");
    };
    assert!(report.has_code(DiagnosticCode::SourceDestinationCollision));
    // Verify unrelated generated files were NOT written.
    assert!(!collision_out.join("scenegrid.config.json").exists());
}

#[test]
fn dry_run_plan_writes_zero_files_and_atomic_export_handles_all_three_modes() {
    let tmp = TempTestDir::new("all-modes");
    let project_file = tmp.path().join("project/studio-project.json");
    let src_dir = tmp.path().join("project/raw");
    let wav_bgm = make_pcm_wav(1, 2, 48_000, 16, 48_000);
    let wav_sfx = make_pcm_wav(1, 1, 44_100, 24, 22_050);
    let abs_sfx = write_wav(&src_dir, "click.wav", &wav_sfx);
    write_wav(&src_dir, "bgm.wav", &wav_bgm);

    let mut core = StudioCore::new();
    core.create_project("wav-package-e2e");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    let mut sfx_bus = BusConfig::new(0.85);
    sfx_bus.sends.insert("master".to_string(), 0.5);
    core.add_bus("sfx", sfx_bus).unwrap();

    // Intentionally supply inaccurate placeholder WAV metadata on WavAssetSpec to prove export uses real parsed WAV frames.
    core.add_wav_asset(WavAssetSpec::with_source(
        "bgm",
        "raw/bgm.wav",
        999.0,
        1,
        11_025,
    ))
    .unwrap();
    core.add_wav_asset(WavAssetSpec::with_source(
        "click",
        abs_sfx.to_string_lossy().into_owned(),
        999.0,
        1,
        11_025,
    ))
    .unwrap();

    let mut bgm = SoundConfig::leaf("master", "bgm");
    bgm.manifest_priority = ManifestPriority::High;
    bgm.is_loop = Some(true);
    bgm.cli_alias = Some(CliAliasMetadata {
        chunk_is_looping: Some(true),
        force_structured: false,
    });
    core.add_sound("bgm", bgm).unwrap();

    // Playback loop sound WITHOUT chunk_is_looping must NOT emit isLooping: true in aliases.json.
    let mut click = SoundConfig::leaf("sfx", "click");
    click.is_loop = Some(true);
    core.add_sound("click", click).unwrap();

    core.add_bank("music", BankConfig::new(vec!["bgm".to_string()]))
        .unwrap();
    core.add_bank("ui", BankConfig::new(vec!["click".to_string()]))
        .unwrap();

    let mut snap = SnapshotConfig::default();
    snap.buses
        .insert("sfx".to_string(), SnapshotBusConfig::new(0.4));
    core.add_snapshot("muted_sfx", snap).unwrap();

    core.add_event(
        "play_click",
        EventConfig {
            actions: vec![EventAction::Play {
                target: "click".to_string(),
            }],
        },
    )
    .unwrap();

    // Save project so relative paths resolve against tmp/project/studio-project.json.
    core.save_project_file(&project_file).unwrap();

    let mut settings = core.project().unwrap().export_settings.clone();
    settings.emit_cli_handoff = true;
    settings.asset_base_url = "assets".to_string();
    core.set_export_settings(settings).unwrap();

    // Dry run must write ZERO files and must NOT create output_dir.
    let dry_out = tmp.path().join("exports/dry");
    let plan = core.plan_wav_package_export(&dry_out).unwrap();
    assert!(!dry_out.exists());
    assert!(plan.excludes_studio_metadata);
    assert_eq!(plan.assets.len(), 2);

    let abs_sfx_str = abs_sfx.to_string_lossy().into_owned();

    // 1. Combined JSON package
    let combined_dir = tmp.path().join("exports/combined");
    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let res_combined = core.export_wav_package(&combined_dir).unwrap();
    assert_eq!(res_combined.copied_wavs.len(), 2);
    for expected in [
        "scenegrid.config.json",
        "sound-manifest.json",
        "audio-sizes.json",
        "aliases.json",
        "assets/bgm.wav",
        "assets/click.wav",
    ] {
        assert!(
            combined_dir.join(expected).is_file(),
            "missing '{expected}' in combined package"
        );
    }
    assert_eq!(
        fs::read(combined_dir.join("assets/bgm.wav")).unwrap(),
        wav_bgm
    );
    assert_eq!(
        fs::read(combined_dir.join("assets/click.wav")).unwrap(),
        wav_sfx
    );

    let combined_json: Value = serde_json::from_str(
        &fs::read_to_string(combined_dir.join("scenegrid.config.json")).unwrap(),
    )
    .unwrap();
    let expected_bgm_mib = pcm::calculate_pcm_mib_from_frames(48_000, 2).unwrap();
    let expected_click_mib = pcm::calculate_pcm_mib_from_frames(22_050, 1).unwrap();
    assert_eq!(
        combined_json["precalculatedSizes"]["bgm"].as_f64().unwrap(),
        expected_bgm_mib
    );
    assert_eq!(
        combined_json["precalculatedSizes"]["click"]
            .as_f64()
            .unwrap(),
        expected_click_mib
    );
    assert_eq!(combined_json["manifest"]["bgm"]["url"], "assets/bgm.wav");
    assert_eq!(combined_json["manifest"]["bgm"]["priority"], "high");
    assert_eq!(combined_json["manifest"]["click"]["priority"], "low");

    let aliases_json: Value =
        serde_json::from_str(&fs::read_to_string(combined_dir.join("aliases.json")).unwrap())
            .unwrap();
    assert_eq!(
        aliases_json["bgm"],
        serde_json::json!({ "file": "bgm", "priority": "high", "isLooping": true })
    );
    assert_eq!(aliases_json["click"], serde_json::json!("click"));

    // 2. Split JSON package
    let split_dir = tmp.path().join("exports/split");
    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    core.export_wav_package(&split_dir).unwrap();
    for expected in [
        "buses.json",
        "snapshots.json",
        "sound-map.json",
        "events.json",
        "banks.json",
        "audio-sizes.json",
        "sound-manifest.json",
        "aliases.json",
        "assets/bgm.wav",
        "assets/click.wav",
    ] {
        assert!(
            split_dir.join(expected).is_file(),
            "missing '{expected}' in split package"
        );
    }

    // 3. ES/TypeScript barrel package
    let ts_dir = tmp.path().join("exports/ts-barrel");
    core.set_export_packaging_mode(ExportPackagingMode::EsTypeScriptBarrel)
        .unwrap();
    core.export_wav_package(&ts_dir).unwrap();
    for expected in [
        "index.ts",
        "Buses.ts",
        "Snapshots.ts",
        "SoundMap.ts",
        "Events.ts",
        "BankManifest.ts",
        "audio-sizes.json",
        "sound-manifest.json",
        "aliases.json",
        "assets/bgm.wav",
        "assets/click.wav",
    ] {
        assert!(
            ts_dir.join(expected).is_file(),
            "missing '{expected}' in ts-barrel package"
        );
    }

    // Verify CLI hand-off emits aliases.json without duplicating WAVs into raw-assets/,
    // and no Studio metadata or absolute source paths leaked into ANY package file.
    for dir in [&combined_dir, &split_dir, &ts_dir] {
        assert!(
            !dir.join("raw-assets").exists(),
            "unexpected raw-assets directory created in {}",
            dir.display()
        );
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_file() {
                let text = fs::read_to_string(entry.path()).unwrap();
                assert_no_leaks(&text, &[abs_sfx_str.as_str(), "studio-project.json"]);
            }
        }
    }

    // Confirm no lingering staging dirs inside exports/
    let staging_leftovers: Vec<_> = fs::read_dir(tmp.path().join("exports"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("staging"))
        .collect();
    assert!(staging_leftovers.is_empty());
}

#[test]
fn existing_export_dir_preserves_unrelated_files_warns_on_stale_and_leaves_no_partial_on_error() {
    let tmp = TempTestDir::new("existing-dir");
    let wav = make_pcm_wav(1, 1, 48_000, 16, 24_000);
    let mut core = setup_basic_core(tmp.path(), "raw/ping.wav", "ping", &wav);

    let out_dir = tmp.path().join("existing_out");
    fs::create_dir_all(out_dir.join("assets")).unwrap();
    fs::write(out_dir.join("README.user.txt"), "keep me intact").unwrap();
    fs::write(out_dir.join("assets/old_removed.wav"), b"old wav bytes").unwrap();
    fs::write(
        out_dir.join("sound-manifest.json"),
        serde_json::to_string_pretty(&BTreeMap::from([(
            "old_removed",
            serde_json::json!({ "url": "assets/old_removed.wav", "priority": "low" }),
        )]))
        .unwrap(),
    )
    .unwrap();

    let res = core.export_wav_package(&out_dir).unwrap();
    // Unrelated user file must remain untouched.
    assert_eq!(
        fs::read_to_string(out_dir.join("README.user.txt")).unwrap(),
        "keep me intact"
    );
    // Old manifest overwritten, new files written cleanly.
    let new_manifest: Value =
        serde_json::from_str(&fs::read_to_string(out_dir.join("sound-manifest.json")).unwrap())
            .unwrap();
    assert!(new_manifest.get("old_removed").is_none());
    assert!(new_manifest.get("ping").is_some());
    // Stale artifacts reported via structured warnings.
    assert!(
        res.plan
            .warnings
            .iter()
            .filter(|w| w.severity == DiagnosticSeverity::Warning)
            .any(|w| w.code == DiagnosticCode::StaleExportArtifact)
    );

    // Failed export on a fresh non-existent directory must leave zero partial files.
    let failing_dir = tmp.path().join("failed_atomic_out");
    core.add_wav_asset(WavAssetSpec::with_source(
        "broken",
        "raw/does_not_exist.wav",
        1.0,
        1,
        48_000,
    ))
    .unwrap();
    core.add_sound("broken", SoundConfig::leaf("master", "broken"))
        .unwrap();
    core.assign_sound_to_bank("core", "broken").unwrap();

    let Err(OperationError::ValidationFailed(err_report)) = core.export_wav_package(&failing_dir)
    else {
        panic!("expected missing asset failure");
    };
    assert!(err_report.has_code(DiagnosticCode::AssetSourceMissing));
    assert!(!failing_dir.exists());

    // Conflicting CLI alias loop metadata on two sounds sharing the same physical WAV file fails cleanly.
    let mut alias_core = StudioCore::new();
    alias_core.create_project("alias-conflict");
    alias_core.set_project_dir(tmp.path());
    let mut settings = alias_core.project().unwrap().export_settings.clone();
    settings.emit_cli_handoff = true;
    alias_core.set_export_settings(settings).unwrap();
    alias_core.add_bus("master", BusConfig::new(1.0)).unwrap();
    alias_core
        .add_wav_asset(WavAssetSpec::with_source(
            "shared",
            "raw/ping.wav",
            0.5,
            1,
            48_000,
        ))
        .unwrap();

    let mut s1 = SoundConfig::leaf("master", "shared");
    s1.explicit_stem_mapping = true;
    s1.cli_alias = Some(CliAliasMetadata {
        chunk_is_looping: Some(true),
        force_structured: false,
    });
    let mut s2 = SoundConfig::leaf("master", "shared");
    s2.explicit_stem_mapping = true;
    s2.cli_alias = Some(CliAliasMetadata {
        chunk_is_looping: Some(false),
        force_structured: false,
    });
    alias_core.add_sound("a", s1).unwrap();
    alias_core.add_sound("b", s2).unwrap();
    alias_core
        .add_bank(
            "core",
            BankConfig::new(vec!["a".to_string(), "b".to_string()]),
        )
        .unwrap();

    let Err(OperationError::ValidationFailed(alias_err)) =
        alias_core.plan_wav_package_export(tmp.path().join("alias_out"))
    else {
        panic!("expected ConflictingAliasLooping");
    };
    assert!(alias_err.has_code(DiagnosticCode::ConflictingAliasLooping));
}

fn make_extensible_pcm_wav(
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    sample_frames: usize,
    subformat_guid: [u8; 16],
) -> Vec<u8> {
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_size = sample_frames * usize::from(block_align);
    let fmt_size = 40usize;
    let riff_size = 4 + (8 + fmt_size) + (8 + data_size);

    let mut out = Vec::with_capacity(8 + riff_size);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");

    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&(fmt_size as u32).to_le_bytes());
    out.extend_from_slice(&0xFFFEu16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(&22u16.to_le_bytes()); // cbSize
    out.extend_from_slice(&bits_per_sample.to_le_bytes()); // wValidBitsPerSample
    out.extend_from_slice(&0u32.to_le_bytes()); // dwChannelMask
    out.extend_from_slice(&subformat_guid);

    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.resize(out.len() + data_size, 0x3Cu8);
    out
}

#[test]
fn validates_pcm_wav_format_matrix_channels_rates_block_align_and_frames() {
    let tmp = TempTestDir::new("wav-format-matrix");
    let cases = [
        (8u16, 1u16, 22_050u32, 1_102usize),
        (8, 2, 44_100, 2_205),
        (16, 1, 44_100, 4_410),
        (16, 2, 48_000, 12_000),
        (24, 1, 48_000, 8_000),
        (24, 2, 96_000, 16_000),
        (32, 1, 48_000, 6_000),
        (32, 2, 96_000, 24_000),
    ];

    for (bits, channels, sample_rate, frames) in cases {
        let wav_bytes = make_pcm_wav(1, channels, sample_rate, bits, frames);
        let stem = format!("pcm_{bits}b_{channels}ch_{sample_rate}");
        let rel = format!("sources/{stem}.wav");
        let core = setup_basic_core(tmp.path(), &rel, &stem, &wav_bytes);

        let info = core.validate_wav_asset(&stem).unwrap();
        assert_eq!(info.bits_per_sample, bits);
        assert_eq!(info.channels, channels);
        assert_eq!(info.sample_rate, sample_rate);
        assert_eq!(info.block_align, channels * (bits / 8));
        assert_eq!(info.sample_frames, frames as u64);

        let expected_mib = pcm::calculate_pcm_mib_from_frames(frames as u64, channels).unwrap();
        assert!(
            (info.pcm_size_mib - expected_mib).abs() < 1e-12,
            "unexpected pcm_size_mib for {stem}"
        );
    }
}

#[test]
fn exports_multi_asset_distinct_pcm_formats_without_collisions() {
    let tmp = TempTestDir::new("multi-asset-export");

    let assets = [
        ("tone_8m", 8u16, 1u16, 22_050u32, 11_025usize, "sfx_bus"),
        ("pad_16s", 16, 2, 44_100, 22_050, "music_bus"),
        ("lead_24m", 24, 1, 48_000, 12_000, "sfx_bus"),
        ("sub_32s", 32, 2, 96_000, 19_200, "music_bus"),
    ];

    let mut core = StudioCore::new();
    core.create_project("multi-wav");
    core.set_project_dir(tmp.path());
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_bus("sfx_bus", BusConfig::new(0.85)).unwrap();
    core.add_bus("music_bus", BusConfig::new(0.75)).unwrap();

    let mut raw_by_stem = BTreeMap::<String, Vec<u8>>::new();
    let mut expected_mib_by_stem = BTreeMap::<String, f64>::new();
    let mut bank_sounds = Vec::<String>::new();

    for (stem, bits, channels, rate, frames, bus_id) in assets {
        let bytes = make_pcm_wav(1, channels, rate, bits, frames);
        let rel = format!("raw/{stem}.wav");
        write_wav(tmp.path(), &rel, &bytes);
        raw_by_stem.insert(stem.to_string(), bytes);
        expected_mib_by_stem.insert(
            stem.to_string(),
            pcm::calculate_pcm_mib_from_frames(frames as u64, channels).unwrap(),
        );

        let duration_sec = (frames as f64) / f64::from(rate);
        core.add_wav_asset(WavAssetSpec::with_source(
            stem,
            rel,
            duration_sec,
            channels,
            rate,
        ))
        .unwrap();
        core.add_sound(stem, SoundConfig::leaf(bus_id, stem))
            .unwrap();
        bank_sounds.push(stem.to_string());
    }
    core.add_bank("core", BankConfig::new(bank_sounds)).unwrap();

    for (mode, dir_name, manifest_file, sizes_file) in [
        (
            ExportPackagingMode::CombinedJson,
            "exports/combined",
            "sound-manifest.json",
            "audio-sizes.json",
        ),
        (
            ExportPackagingMode::SplitJson,
            "exports/split",
            "sound-manifest.json",
            "audio-sizes.json",
        ),
        (
            ExportPackagingMode::EsTypeScriptBarrel,
            "exports/ts-barrel",
            "sound-manifest.json",
            "audio-sizes.json",
        ),
    ] {
        core.set_export_packaging_mode(mode).unwrap();
        let out_dir = tmp.path().join(dir_name);
        let res = core.export_wav_package(&out_dir).unwrap();
        assert_eq!(res.plan.assets.len(), 4);
        assert_eq!(res.copied_wavs.len(), 4);

        let manifest: Value =
            serde_json::from_str(&fs::read_to_string(out_dir.join(manifest_file)).unwrap())
                .unwrap();
        let sizes: Value =
            serde_json::from_str(&fs::read_to_string(out_dir.join(sizes_file)).unwrap()).unwrap();

        for (stem, expected_bytes) in &raw_by_stem {
            let copied = fs::read(out_dir.join(format!("assets/{stem}.wav"))).unwrap();
            assert_eq!(&copied, expected_bytes, "copied bytes mismatch for {stem}");
            assert_eq!(manifest[stem]["url"], format!("assets/{stem}.wav"));
            let actual_mib = sizes[stem].as_f64().unwrap();
            let expected_mib = expected_mib_by_stem[stem];
            assert!((actual_mib - expected_mib).abs() < 1e-12);
        }
    }
}

#[test]
fn rejects_additional_malformed_and_extensible_wav_edge_cases() {
    let tmp = TempTestDir::new("wav-edge-cases");

    // 1. Zero-byte data chunk
    let zero_frames = make_pcm_wav(1, 2, 48_000, 16, 0);
    let zero_core = setup_basic_core(tmp.path(), "src/zero.wav", "zero", &zero_frames);
    let Err(OperationError::ValidationFailed(report)) = zero_core.validate_wav_asset("zero") else {
        panic!("expected zero-byte data rejection");
    };
    assert!(report.has_code_for_entity(
        DiagnosticCode::MalformedOrTruncatedPcmData,
        EntityType::Asset
    ));

    // 2. Missing fmt chunk (RIFF/WAVE + data only)
    let mut no_fmt = Vec::new();
    no_fmt.extend_from_slice(b"RIFF");
    no_fmt.extend_from_slice(&(4u32 + 8 + 4).to_le_bytes());
    no_fmt.extend_from_slice(b"WAVE");
    no_fmt.extend_from_slice(b"data");
    no_fmt.extend_from_slice(&4u32.to_le_bytes());
    no_fmt.extend_from_slice(&[0u8; 4]);
    let no_fmt_core = setup_basic_core(tmp.path(), "src/nofmt.wav", "nofmt", &no_fmt);
    let Err(OperationError::ValidationFailed(report)) = no_fmt_core.validate_wav_asset("nofmt")
    else {
        panic!("expected missing fmt rejection");
    };
    assert!(report.has_code_for_entity(DiagnosticCode::InvalidRiffWaveHeader, EntityType::Asset));

    // 3. Missing data chunk (RIFF/WAVE + fmt only)
    let mut no_data = make_pcm_wav(1, 1, 48_000, 16, 1);
    no_data.truncate(12 + 24);
    let riff_len = (no_data.len() - 8) as u32;
    no_data[4..8].copy_from_slice(&riff_len.to_le_bytes());
    let no_data_core = setup_basic_core(tmp.path(), "src/nodata.wav", "nodata", &no_data);
    let Err(OperationError::ValidationFailed(report)) = no_data_core.validate_wav_asset("nodata")
    else {
        panic!("expected missing data rejection");
    };
    assert!(report.has_code_for_entity(
        DiagnosticCode::MalformedOrTruncatedPcmData,
        EntityType::Asset
    ));

    // 4. Unaligned data chunk size (3 bytes for 16-bit stereo block_align=4)
    let mut unaligned = make_pcm_wav(1, 2, 48_000, 16, 1);
    unaligned.pop();
    let unaligned_riff = (unaligned.len() - 8) as u32;
    unaligned[4..8].copy_from_slice(&unaligned_riff.to_le_bytes());
    let data_size_offset = 12 + 24 + 4;
    unaligned[data_size_offset..data_size_offset + 4].copy_from_slice(&3u32.to_le_bytes());
    let unaligned_core = setup_basic_core(tmp.path(), "src/unaligned.wav", "unaligned", &unaligned);
    let Err(OperationError::ValidationFailed(report)) =
        unaligned_core.validate_wav_asset("unaligned")
    else {
        panic!("expected unaligned data rejection");
    };
    assert!(report.has_code_for_entity(
        DiagnosticCode::MalformedOrTruncatedPcmData,
        EntityType::Asset
    ));

    // 5. Mismatched block_align in fmt chunk
    let mut bad_align = make_pcm_wav(1, 2, 48_000, 16, 64);
    bad_align[12 + 8 + 12..12 + 8 + 14].copy_from_slice(&6u16.to_le_bytes());
    let bad_align_core = setup_basic_core(tmp.path(), "src/badalign.wav", "badalign", &bad_align);
    let Err(OperationError::ValidationFailed(report)) =
        bad_align_core.validate_wav_asset("badalign")
    else {
        panic!("expected invalid block_align rejection");
    };
    assert!(report.has_code_for_entity(DiagnosticCode::InvalidRiffWaveHeader, EntityType::Asset));

    // 6. Compressed A-law (0x0006), mu-law (0x0007), and 12-bit PCM -> UnsupportedWavFormat
    for (stem, bytes) in [
        ("alaw", make_pcm_wav(0x0006, 1, 8_000, 8, 64)),
        ("mulaw", make_pcm_wav(0x0007, 1, 8_000, 8, 64)),
        ("pcm12", {
            let mut b = make_pcm_wav(1, 1, 48_000, 16, 8);
            b[12 + 8 + 14..12 + 8 + 16].copy_from_slice(&12u16.to_le_bytes());
            b
        }),
    ] {
        let rel = format!("src/{stem}.wav");
        let core = setup_basic_core(tmp.path(), &rel, stem, &bytes);
        let Err(OperationError::ValidationFailed(report)) = core.validate_wav_asset(stem) else {
            panic!("expected UnsupportedWavFormat for {stem}");
        };
        assert!(
            report.has_code_for_entity(DiagnosticCode::UnsupportedWavFormat, EntityType::Asset)
        );
    }

    // 7. WAVE_FORMAT_EXTENSIBLE: integer PCM GUID succeeds, IEEE float GUID rejected
    let pcm_guid = [
        0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B,
        0x71,
    ];
    let ext_pcm = make_extensible_pcm_wav(2, 48_000, 24, 4_800, pcm_guid);
    let ext_core = setup_basic_core(tmp.path(), "src/extpcm.wav", "extpcm", &ext_pcm);
    let ext_info = ext_core.validate_wav_asset("extpcm").unwrap();
    assert_eq!(ext_info.channels, 2);
    assert_eq!(ext_info.bits_per_sample, 24);
    assert_eq!(ext_info.block_align, 6);
    assert_eq!(ext_info.sample_frames, 4_800);

    let float_guid = [
        0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B,
        0x71,
    ];
    let ext_flt = make_extensible_pcm_wav(2, 48_000, 32, 4_800, float_guid);
    let ext_flt_core = setup_basic_core(tmp.path(), "src/extflt.wav", "extflt", &ext_flt);
    let Err(OperationError::ValidationFailed(report)) = ext_flt_core.validate_wav_asset("extflt")
    else {
        panic!("expected non-PCM extensible subformat rejection");
    };
    assert!(report.has_code_for_entity(DiagnosticCode::UnsupportedWavFormat, EntityType::Asset));
}
