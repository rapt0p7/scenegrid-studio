//! Integration tests for M3.6 optional (opt-in) `SceneGridRegistry` TypeScript module
//! augmentation in ES / TypeScript Barrel exports, `.studio.json` backward compatibility,
//! Combined/Split JSON invariance, and dry-run preview notes.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::{ExportConfigUpdate, PackagingModeOption, WavAssetUpsertInput};
use studio_core::scenegrid::model::ExportPackagingMode;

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
            "scenegrid-studio-reg-aug-{tag}-{}-{nanos}-{seq}",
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

fn fixture_dir(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(relative)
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
    out.resize(out.len() + data_size, 0x2Au8);
    out
}

fn load_fixture_with_real_wavs(fixture_name: &str, work_dir: &Path) -> StudioCore {
    let fixture_file = fixture_dir(fixture_name).join("project.studio.json");
    let mut core = StudioCore::new();
    core.open_project_file(&fixture_file).unwrap();
    let staged_project = work_dir.join("project.studio.json");
    core.save_project_file(&staged_project).unwrap();

    let assets: Vec<(String, u16, u32, f64, Option<String>)> = core
        .project()
        .unwrap()
        .assets
        .iter()
        .map(|(stem, spec)| {
            (
                stem.clone(),
                spec.channels,
                spec.sample_rate,
                spec.duration_sec,
                spec.source_path.clone(),
            )
        })
        .collect();

    for (stem, channels, sample_rate, duration_sec, existing_source) in assets {
        let rel_source = existing_source.unwrap_or_else(|| format!("raw-assets/{stem}.wav"));
        let wav_path = work_dir.join(&rel_source);
        if let Some(parent) = wav_path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let frames = (duration_sec * f64::from(sample_rate)).round().max(1.0) as usize;
        fs::write(&wav_path, make_pcm_wav(channels, sample_rate, 16, frames)).unwrap();
        core.upsert_wav_asset_from_input(WavAssetUpsertInput {
            stem,
            source_path: rel_source,
        })
        .unwrap();
    }

    core
}

fn expected_augmented_index_ts() -> &'static str {
    concat!(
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
    )
}

#[test]
fn studio_json_backward_compatibility_and_round_trip_for_emit_registry_augmentation() {
    let tmp = TempDir::new("studio-roundtrip");

    for fixture_name in ["minimal-valid", "multi-bus-basic"] {
        let raw_json =
            fs::read_to_string(fixture_dir(fixture_name).join("project.studio.json")).unwrap();
        let mut core = StudioCore::new();
        core.open_project_from_str(&raw_json).unwrap();

        assert!(
            !core
                .project()
                .unwrap()
                .export_settings
                .emit_registry_augmentation
        );
        let summary = core.project_snapshot_view().unwrap().summary;
        assert!(!summary.emit_registry_augmentation);

        // When false, emit_registry_augmentation is omitted from serialized .studio.json.
        let saved_false = core.save_project_to_string().unwrap();
        let saved_false_json: Value = serde_json::from_str(&saved_false).unwrap();
        assert!(
            saved_false_json["export_settings"]
                .get("emit_registry_augmentation")
                .is_none(),
            "expected emit_registry_augmentation to be omitted when false for {fixture_name}"
        );
    }

    // Enabling emit_registry_augmentation via update_export_config persists it and survives save/reopen.
    let mut core = StudioCore::new();
    core.open_project_file(fixture_dir("minimal-valid").join("project.studio.json"))
        .unwrap();
    let proj_file = tmp.path().join("aug.studio.json");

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
    core.save_project_file(&proj_file).unwrap();

    let saved_true_json: Value =
        serde_json::from_str(&fs::read_to_string(&proj_file).unwrap()).unwrap();
    assert_eq!(
        saved_true_json["export_settings"]["emit_registry_augmentation"],
        Value::Bool(true)
    );

    let mut reopened = StudioCore::new();
    reopened.open_project_file(&proj_file).unwrap();
    assert!(
        reopened
            .project()
            .unwrap()
            .export_settings
            .emit_registry_augmentation
    );
    assert!(
        reopened
            .project_snapshot_view()
            .unwrap()
            .summary
            .emit_registry_augmentation
    );

    // Disabling it again omits the field on save.
    reopened
        .update_export_config(ExportConfigUpdate {
            packaging_mode: PackagingModeOption::EsTypeScriptBarrel,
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
    let saved_reverted = reopened.save_project_to_string().unwrap();
    let saved_reverted_json: Value = serde_json::from_str(&saved_reverted).unwrap();
    assert!(
        saved_reverted_json["export_settings"]
            .get("emit_registry_augmentation")
            .is_none()
    );
}

#[test]
fn ts_barrel_augmentation_respects_opt_in_flag_for_populated_and_empty_collections() {
    let tmp = TempDir::new("ts-barrel");

    for fixture_name in ["multi-bus-basic", "minimal-valid"] {
        let work_dir = tmp.path().join(fixture_name);
        let mut core = load_fixture_with_real_wavs(fixture_name, &work_dir);
        let mut settings = core.project().unwrap().export_settings.clone();
        settings.packaging_mode = ExportPackagingMode::EsTypeScriptBarrel;
        settings.emit_registry_augmentation = false;
        core.set_export_settings(settings.clone()).unwrap();

        // Default (false): matches golden index.ts byte-for-byte, no @scene-grid/engine, no notes.
        let golden_index = fs::read_to_string(
            fixture_dir(fixture_name)
                .join("expected")
                .join("ts-barrel")
                .join("index.ts"),
        )
        .unwrap()
        .replace("\r\n", "\n");
        let default_bundle = core.export_project().unwrap();
        assert_eq!(default_bundle.files["index.ts"], golden_index);
        assert!(!default_bundle.files["index.ts"].contains("@scene-grid/engine"));
        assert!(!default_bundle.files["index.ts"].contains("declare module"));

        let default_out = tmp.path().join(format!("{fixture_name}_default_pkg"));
        let default_preview = core.plan_wav_package_preview(&default_out).unwrap();
        assert!(!default_preview.emit_registry_augmentation);
        assert!(default_preview.notes.is_empty());
        let default_outcome = core.export_wav_package_view(&default_out).unwrap();
        assert!(!default_outcome.emit_registry_augmentation);
        assert!(default_outcome.notes.is_empty());
        assert_eq!(
            fs::read_to_string(default_out.join("index.ts")).unwrap(),
            golden_index
        );

        // Opt-in (true): emits exact Section 10.5 augmentation in both export_project and export_wav_package.
        settings.emit_registry_augmentation = true;
        core.set_export_settings(settings).unwrap();

        let aug_bundle = core.export_project().unwrap();
        let aug_index = &aug_bundle.files["index.ts"];
        assert_eq!(aug_index, expected_augmented_index_ts());
        assert!(!aug_index.contains("BusIds"));
        assert!(!aug_index.contains("GameParamIds"));
        assert!(!aug_index.contains("studio_format_version"));
        assert!(!aug_index.contains("emit_registry_augmentation"));

        // Ensure other TS barrel files stay unchanged when augmentation is enabled.
        for (file_name, default_content) in &default_bundle.files {
            if file_name != "index.ts" {
                assert_eq!(
                    &aug_bundle.files[file_name], default_content,
                    "unexpected diff in {file_name} for {fixture_name}"
                );
            }
        }

        let aug_out = tmp.path().join(format!("{fixture_name}_aug_pkg"));
        let aug_preview = core.plan_wav_package_preview(&aug_out).unwrap();
        assert!(aug_preview.emit_registry_augmentation);
        assert_eq!(aug_preview.notes.len(), 1);
        assert!(aug_preview.notes[0].contains("SceneGridRegistry"));
        assert!(aug_preview.notes[0].contains("@scene-grid/engine"));
        assert!(!aug_out.exists(), "dry-run plan must not write files");

        let aug_outcome = core.export_wav_package_view(&aug_out).unwrap();
        assert!(aug_outcome.emit_registry_augmentation);
        assert_eq!(aug_outcome.notes, aug_preview.notes);
        assert_eq!(
            fs::read_to_string(aug_out.join("index.ts")).unwrap(),
            expected_augmented_index_ts()
        );
    }

    // Verify empty-collection files (Snapshots.ts / Events.ts) in minimal-valid remain valid const exports.
    let minimal_dir = tmp.path().join("minimal-valid_aug_pkg");
    assert_eq!(
        fs::read_to_string(minimal_dir.join("Snapshots.ts")).unwrap(),
        "export default {} as const;\n"
    );
    assert_eq!(
        fs::read_to_string(minimal_dir.join("Events.ts")).unwrap(),
        "export default {} as const;\n"
    );
}

#[test]
fn combined_and_split_json_outputs_are_unchanged_when_registry_augmentation_enabled() {
    let tmp = TempDir::new("combined-split-invariant");
    let work_dir = tmp.path().join("work");
    let mut core = load_fixture_with_real_wavs("multi-bus-basic", &work_dir);

    for (mode, pkg_mode, label) in [
        (
            ExportPackagingMode::CombinedJson,
            PackagingModeOption::CombinedJson,
            "Combined JSON",
        ),
        (
            ExportPackagingMode::SplitJson,
            PackagingModeOption::SplitJson,
            "Split JSON",
        ),
    ] {
        let mut base_settings = core.project().unwrap().export_settings.clone();
        base_settings.packaging_mode = mode;
        base_settings.emit_registry_augmentation = false;
        core.set_export_settings(base_settings.clone()).unwrap();

        let bundle_off = core.export_project().unwrap();
        let pkg_off_dir = tmp.path().join(format!("{label}_off"));
        let plan_off = core.plan_wav_package_export(&pkg_off_dir).unwrap();
        assert!(plan_off.notes.is_empty());
        core.export_wav_package(&pkg_off_dir).unwrap();

        base_settings.emit_registry_augmentation = true;
        core.set_export_settings(base_settings).unwrap();

        let bundle_on = core.export_project().unwrap();
        assert_eq!(
            bundle_on.files, bundle_off.files,
            "{label} export_project files must not change when emit_registry_augmentation = true"
        );

        let pkg_on_dir = tmp.path().join(format!("{label}_on"));
        let preview_on = core.plan_wav_package_preview(&pkg_on_dir).unwrap();
        assert_eq!(preview_on.packaging_mode, pkg_mode);
        assert!(preview_on.emit_registry_augmentation);
        assert_eq!(preview_on.notes.len(), 1);
        assert!(preview_on.notes[0].contains("ES / TypeScript Barrel"));
        assert!(preview_on.notes[0].contains(label));
        assert!(preview_on.notes[0].contains("@scene-grid/engine"));

        let outcome_on = core.export_wav_package_view(&pkg_on_dir).unwrap();
        assert_eq!(outcome_on.notes, preview_on.notes);

        for file_name in bundle_off.files.keys() {
            assert_eq!(
                fs::read_to_string(pkg_on_dir.join(file_name)).unwrap(),
                fs::read_to_string(pkg_off_dir.join(file_name)).unwrap(),
                "{label} package file '{file_name}' diverged"
            );
        }
    }
}
