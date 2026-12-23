//! Generates temporary Combined JSON, Split JSON, and ES/TypeScript Barrel packages
//! from checked-in Milestone 1, Milestone 3, Milestone 6, Milestone 7, and Milestone 8 fixtures using `studio_core::StudioCore`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use studio_core::StudioCore;
use studio_core::operations::WavAssetUpsertInput;
use studio_core::scenegrid::model::ExportPackagingMode;

const FIXTURES: [&str; 6] = [
    "minimal-valid",
    "multi-bus-basic",
    "m3-mixing-and-events",
    "m6-composite-sounds",
    "m7-rtpc-and-curves",
    "m8-music-and-smartloop",
];
const REGISTRY_AUGMENTED_FIXTURES: [&str; 4] = [
    "m3-mixing-and-events",
    "m6-composite-sounds",
    "m7-rtpc-and-curves",
    "m8-music-and-smartloop",
];

fn synthesize_pcm16_wav(
    channels: u16,
    sample_rate: u32,
    duration_sec: f64,
) -> Result<Vec<u8>, String> {
    if channels == 0 || sample_rate == 0 || !duration_sec.is_finite() || duration_sec <= 0.0 {
        return Err(format!(
            "Invalid WAV parameters: channels={channels}, sample_rate={sample_rate}, duration_sec={duration_sec}"
        ));
    }

    let frames = (duration_sec * f64::from(sample_rate)).round().max(1.0) as usize;
    let bits_per_sample: u16 = 16;
    let block_align = channels * (bits_per_sample / 8);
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
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.resize(out.len() + data_size, 0x1Au8);
    Ok(out)
}

fn ensure_non_empty_file(path: &Path) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|err| {
        format!(
            "Expected exported file '{}' is missing: {err}",
            path.display()
        )
    })?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(format!(
            "Expected exported file '{}' must be a non-empty regular file",
            path.display()
        ));
    }
    Ok(())
}

fn ensure_absent_file(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Err(format!(
            "Unexpected exported file '{}' must not be emitted",
            path.display()
        ));
    }
    Ok(())
}

fn expected_mode_files(mode: ExportPackagingMode) -> &'static [&'static str] {
    match mode {
        ExportPackagingMode::CombinedJson => &[
            "scenegrid.config.json",
            "sound-manifest.json",
            "audio-sizes.json",
        ],
        ExportPackagingMode::SplitJson => &[
            "buses.json",
            "snapshots.json",
            "sound-map.json",
            "events.json",
            "banks.json",
            "sound-manifest.json",
            "audio-sizes.json",
        ],
        ExportPackagingMode::EsTypeScriptBarrel => &[
            "index.ts",
            "Buses.ts",
            "Snapshots.ts",
            "SoundMap.ts",
            "Events.ts",
            "BankManifest.ts",
            "sound-manifest.json",
            "audio-sizes.json",
        ],
    }
}

fn export_fixture(repo_root: &Path, output_root: &Path, fixture_name: &str) -> Result<(), String> {
    let fixture_file = repo_root
        .join("crates/studio-core/tests/fixtures")
        .join(fixture_name)
        .join("project.studio.json");

    let mut core = StudioCore::new();
    core.open_project_file(&fixture_file)
        .map_err(|err| format!("Failed to open fixture '{}': {err}", fixture_file.display()))?;

    let work_dir = output_root.join("_work").join(fixture_name);
    fs::create_dir_all(&work_dir)
        .map_err(|err| format!("Failed to create work dir '{}': {err}", work_dir.display()))?;
    let work_project = work_dir.join("project.studio.json");
    core.save_project_file(&work_project).map_err(|err| {
        format!(
            "Failed to stage working project '{}': {err}",
            work_project.display()
        )
    })?;

    let asset_specs: Vec<(String, u16, u32, f64, Option<String>)> = core
        .project()
        .ok_or_else(|| "Active project missing after open".to_string())?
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

    let mut asset_stems = Vec::with_capacity(asset_specs.len());
    for (stem, channels, sample_rate, duration_sec, existing_source) in asset_specs {
        let rel_source = existing_source.unwrap_or_else(|| format!("raw-assets/{stem}.wav"));
        let wav_path = work_dir.join(&rel_source);
        if let Some(parent) = wav_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Failed to create WAV dir '{}': {err}", parent.display()))?;
        }
        let wav_bytes = synthesize_pcm16_wav(channels, sample_rate, duration_sec)?;
        fs::write(&wav_path, wav_bytes)
            .map_err(|err| format!("Failed to write WAV '{}': {err}", wav_path.display()))?;

        core.upsert_wav_asset_from_input(WavAssetUpsertInput {
            stem: stem.clone(),
            source_path: rel_source,
        })
        .map_err(|err| format!("Failed to register WAV '{stem}': {err}"))?;
        asset_stems.push(stem);
    }

    let report = core
        .preflight_validate()
        .map_err(|err| format!("Preflight failed for '{fixture_name}': {err}"))?;
    if !report.is_valid() || report.warnings().next().is_some() {
        return Err(format!(
            "Preflight produced diagnostics for '{fixture_name}': {:?}",
            report.diagnostics
        ));
    }

    let emit_aliases = core
        .project()
        .is_some_and(|project| project.export_settings.emit_cli_handoff);
    let has_rtpc_manifest = core
        .project()
        .is_some_and(|project| !project.rtpc_manifest.is_empty());
    let has_music_fsm = core
        .project()
        .is_some_and(|project| project.music_fsm.is_some());

    // Ensure standalone ts-barrel/ exports omit SceneGridRegistry augmentation even if a fixture
    // enables emit_registry_augmentation by default (e.g. m7-rtpc-and-curves).
    let mut standalone_settings = core
        .project()
        .ok_or_else(|| "Active project missing before export".to_string())?
        .export_settings
        .clone();
    if standalone_settings.emit_registry_augmentation {
        standalone_settings.emit_registry_augmentation = false;
        core.set_export_settings(standalone_settings)
            .map_err(|err| {
                format!("Failed to disable registry augmentation for standalone export of '{fixture_name}': {err}")
            })?;
    }

    for (mode, subdir) in [
        (ExportPackagingMode::CombinedJson, "combined"),
        (ExportPackagingMode::SplitJson, "split"),
        (ExportPackagingMode::EsTypeScriptBarrel, "ts-barrel"),
    ] {
        core.set_export_packaging_mode(mode)
            .map_err(|err| format!("Failed to set mode '{subdir}' for '{fixture_name}': {err}"))?;

        let out_dir = output_root.join(fixture_name).join(subdir);
        if out_dir.exists() {
            fs::remove_dir_all(&out_dir)
                .map_err(|err| format!("Failed to clean '{}': {err}", out_dir.display()))?;
        }

        let result = core.export_wav_package(&out_dir).map_err(|err| {
            format!("WAV package export failed for '{fixture_name}/{subdir}': {err}")
        })?;
        if !result.plan.warnings.is_empty() {
            return Err(format!(
                "Package export emitted unexpected warnings for '{fixture_name}/{subdir}': {:?}",
                result.plan.warnings
            ));
        }

        for expected_file in expected_mode_files(mode) {
            ensure_non_empty_file(&out_dir.join(expected_file))?;
        }
        if mode == ExportPackagingMode::SplitJson {
            if has_rtpc_manifest {
                ensure_non_empty_file(&out_dir.join("rtpc-manifest.json"))?;
            }
            if has_music_fsm {
                ensure_non_empty_file(&out_dir.join("music-fsm.json"))?;
            }
            ensure_absent_file(&out_dir.join("sequencer.json"))?;
        }
        if mode == ExportPackagingMode::EsTypeScriptBarrel {
            if has_rtpc_manifest {
                ensure_non_empty_file(&out_dir.join("RTPCManifest.ts"))?;
            }
            if has_music_fsm {
                ensure_non_empty_file(&out_dir.join("MusicFSM.ts"))?;
            }
            ensure_absent_file(&out_dir.join("Sequencer.ts"))?;
        }
        if emit_aliases {
            ensure_non_empty_file(&out_dir.join("aliases.json"))?;
        }
        for stem in &asset_stems {
            ensure_non_empty_file(&out_dir.join("assets").join(format!("{stem}.wav")))?;
        }
    }

    if REGISTRY_AUGMENTED_FIXTURES.contains(&fixture_name) {
        let mut settings = core
            .project()
            .ok_or_else(|| {
                "Active project missing before registry augmentation export".to_string()
            })?
            .export_settings
            .clone();
        settings.packaging_mode = ExportPackagingMode::EsTypeScriptBarrel;
        settings.emit_registry_augmentation = true;
        core.set_export_settings(settings).map_err(|err| {
            format!("Failed to enable registry augmentation for '{fixture_name}': {err}")
        })?;

        let out_dir = output_root.join(fixture_name).join("ts-barrel-registry");
        if out_dir.exists() {
            fs::remove_dir_all(&out_dir)
                .map_err(|err| format!("Failed to clean '{}': {err}", out_dir.display()))?;
        }

        let result = core.export_wav_package(&out_dir).map_err(|err| {
            format!("Registry-augmented TS barrel export failed for '{fixture_name}': {err}")
        })?;
        if !result.plan.warnings.is_empty() {
            return Err(format!(
                "Registry-augmented export emitted unexpected warnings for '{fixture_name}': {:?}",
                result.plan.warnings
            ));
        }
        if result.plan.notes.len() != 1 {
            return Err(format!(
                "Expected 1 SceneGridRegistry export note for '{fixture_name}', got {:?}",
                result.plan.notes
            ));
        }

        for expected_file in expected_mode_files(ExportPackagingMode::EsTypeScriptBarrel) {
            ensure_non_empty_file(&out_dir.join(expected_file))?;
        }
        if has_rtpc_manifest {
            ensure_non_empty_file(&out_dir.join("RTPCManifest.ts"))?;
        }
        if has_music_fsm {
            ensure_non_empty_file(&out_dir.join("MusicFSM.ts"))?;
        }
        ensure_absent_file(&out_dir.join("Sequencer.ts"))?;
        if emit_aliases {
            ensure_non_empty_file(&out_dir.join("aliases.json"))?;
        }
        for stem in &asset_stems {
            ensure_non_empty_file(&out_dir.join("assets").join(format!("{stem}.wav")))?;
        }

        let index_path = out_dir.join("index.ts");
        let index_content = fs::read_to_string(&index_path)
            .map_err(|err| format!("Failed to read '{}': {err}", index_path.display()))?;
        if !index_content.contains("import type {} from '@scene-grid/engine';")
            || !index_content.contains("export interface SceneGridRegistry")
        {
            return Err(format!(
                "Registry-augmented index.ts '{}' is missing SceneGridRegistry augmentation",
                index_path.display()
            ));
        }
        if has_rtpc_manifest && !index_content.contains("GameParamIds: keyof typeof RTPCManifest;")
        {
            return Err(format!(
                "Registry-augmented index.ts '{}' is missing GameParamIds augmentation",
                index_path.display()
            ));
        }
        if has_music_fsm
            && !index_content.contains("export { default as MusicFSM } from './MusicFSM.js';")
        {
            return Err(format!(
                "Registry-augmented index.ts '{}' is missing MusicFSM re-export",
                index_path.display()
            ));
        }
        if index_content.contains("MusicStateIds") {
            return Err(format!(
                "Registry-augmented index.ts '{}' must not emit unsupported MusicStateIds key",
                index_path.display()
            ));
        }
    }

    println!(
        "Exported combined, split, and ts-barrel packages for '{fixture_name}' into '{}'",
        output_root.join(fixture_name).display()
    );
    Ok(())
}

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let Some(raw_out_dir) = args.next() else {
        return Err("Usage: compat-export-helper <temporary-output-dir>".to_string());
    };
    if args.next().is_some() {
        return Err("Expected exactly one argument: <temporary-output-dir>".to_string());
    }

    let output_root = PathBuf::from(&raw_out_dir);
    if output_root.is_empty() {
        return Err("Output directory argument must not be empty".to_string());
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .join("../../..")
        .canonicalize()
        .map_err(|err| format!("Failed to locate repository root: {err}"))?;

    let fixtures_root = repo_root
        .join("crates/studio-core/tests/fixtures")
        .canonicalize()
        .map_err(|err| format!("Failed to locate fixtures directory: {err}"))?;
    let target_root = repo_root.join("target");

    fs::create_dir_all(&output_root).map_err(|err| {
        format!(
            "Failed to create output directory '{}': {err}",
            output_root.display()
        )
    })?;
    let canonical_out = output_root
        .canonicalize()
        .map_err(|err| format!("Failed to canonicalize '{}': {err}", output_root.display()))?;
    if canonical_out.starts_with(&fixtures_root) || canonical_out.starts_with(&target_root) {
        return Err(format!(
            "Refusing to write compatibility exports inside tracked fixtures or target/: '{}'",
            canonical_out.display()
        ));
    }

    for fixture_name in FIXTURES {
        export_fixture(&repo_root, &canonical_out, fixture_name)?;
    }
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("[compat-export-helper] ERROR: {err}");
        process::exit(1);
    }
}
