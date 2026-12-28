//! Deterministic Milestone 1 WAV asset validation, planning, and atomic package export.
//!
//! All three packaging modes (`CombinedJson`, `SplitJson`, `EsTypeScriptBarrel`) are derived
//! from one validated, normalized `SceneGridCombinedConfig` and never emit Studio metadata.

mod combined;
mod dtos;
mod normalize;
mod package;
mod planner;
mod split;
mod ts_barrel;
mod wav_inspect;

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::model::{ExportPackagingMode, ManifestPriority, StudioProject};
use super::validation::{Diagnostic, ValidationReport, validate_project};

pub use package::{export_wav_package, write_export_bundle_to_dir};
pub use planner::plan_wav_package_export;
pub(crate) use wav_inspect::{
    inspect_wav_asset_into_report, revalidate_smart_loop_wav_bounds_and_rate,
};
pub use wav_inspect::{resolve_asset_source_path, validate_wav_asset};

/// Planned export location and manifest metadata for one sound's WAV asset.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedWavAsset {
    pub sound_id: String,
    pub stem: String,
    pub relative_path: String,
    pub manifest_url: String,
    pub priority: ManifestPriority,
    pub pcm_size_mib: f64,
    /// Planning-only hint corresponding to `@scene-grid/cli`'s default `--input ./raw-assets`
    /// directory name when `emit_cli_handoff` is enabled. `export_wav_package` writes WAVs only
    /// under `assets/` (pass `--input <export-dir>/assets --aliases <export-dir>/aliases.json`).
    pub raw_asset_path: Option<String>,
    pub source_path: Option<String>,
}

/// Complete deterministic WAV asset plan generated without copying audio bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct WavAssetPlan {
    pub assets: Vec<PlannedWavAsset>,
    /// Indicates whether CLI hand-off (`aliases.json` + planning-only `raw_asset_path` hints) is enabled.
    /// Does not cause `export_wav_package` to create a `raw-assets/` directory on disk.
    pub raw_assets_dir_enabled: bool,
}

/// Complete deterministic text/config export bundle ready for inspection or writing to disk.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportBundle {
    pub packaging_mode: ExportPackagingMode,
    pub files: BTreeMap<String, String>,
    pub wav_plan: WavAssetPlan,
    pub warnings: Vec<Diagnostic>,
}

/// Validated metadata extracted directly from an authored RIFF/WAVE PCM file on disk.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedWavAsset {
    pub stem: String,
    pub source_path: PathBuf,
    pub source_file_name: String,
    pub channels: u16,
    pub sample_rate: u32,
    pub block_align: u16,
    pub bits_per_sample: u16,
    pub sample_frames: u64,
    pub duration_sec: f64,
    pub pcm_size_mib: f64,
    pub file_bytes: u64,
}

/// Planned entry inside a full on-disk WAV package export (dry-run safe).
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedPackageWavAsset {
    pub sound_id: String,
    pub stem: String,
    pub bus_id: String,
    pub bank_id: String,
    pub source_path: PathBuf,
    pub source_file_name: String,
    pub destination_relative_path: String,
    pub destination_path: PathBuf,
    pub manifest_url: String,
    pub priority: ManifestPriority,
    pub channels: u16,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
    pub sample_frames: u64,
    pub duration_sec: f64,
    pub pcm_size_mib: f64,
    pub source_file_bytes: u64,
    pub alias_is_looping: Option<bool>,
}

/// Complete deterministic dry-run plan for an end-to-end WAV package export.
#[derive(Debug, Clone, PartialEq)]
pub struct WavPackageExportPlan {
    pub packaging_mode: ExportPackagingMode,
    pub output_dir: PathBuf,
    pub emit_registry_augmentation: bool,
    pub notes: Vec<String>,
    pub assets: Vec<PlannedPackageWavAsset>,
    pub files: BTreeMap<String, String>,
    pub warnings: Vec<Diagnostic>,
    pub excludes_studio_metadata: bool,
}

/// Returns a concise export plan/preview note when `emit_registry_augmentation` is enabled.
pub fn registry_augmentation_note(
    packaging_mode: ExportPackagingMode,
    emit_registry_augmentation: bool,
) -> Option<String> {
    if !emit_registry_augmentation {
        return None;
    }
    match packaging_mode {
        ExportPackagingMode::EsTypeScriptBarrel => Some(
            "[NOTE] SceneGridRegistry augmentation is enabled in index.ts; TypeScript compilation requires '@scene-grid/engine'."
                .to_string(),
        ),
        ExportPackagingMode::CombinedJson => Some(
            "[NOTE] SceneGridRegistry augmentation is enabled, but applies only to ES / TypeScript Barrel exports (Combined JSON output is unchanged; TypeScript compilation requires '@scene-grid/engine')."
                .to_string(),
        ),
        ExportPackagingMode::SplitJson => Some(
            "[NOTE] SceneGridRegistry augmentation is enabled, but applies only to ES / TypeScript Barrel exports (Split JSON output is unchanged; TypeScript compilation requires '@scene-grid/engine')."
                .to_string(),
        ),
    }
}

/// Summary of files and WAV assets written during an atomic package export transaction.
#[derive(Debug, Clone, PartialEq)]
pub struct WavPackageExportResult {
    pub plan: WavPackageExportPlan,
    pub written_files: Vec<PathBuf>,
    pub copied_wavs: Vec<PathBuf>,
}

/// Validates the project and constructs a deterministic WAV asset plan without copying audio files.
pub fn plan_wav_assets(project: &StudioProject) -> Result<WavAssetPlan, ValidationReport> {
    let report = validate_project(project);
    if !report.is_valid() {
        return Err(report);
    }
    Ok(wav_inspect::build_wav_plan_unchecked(project))
}

/// Validates and exports the project config/manifests in the configured packaging mode.
pub fn export_project(project: &StudioProject) -> Result<ExportBundle, ValidationReport> {
    let report = validate_project(project);
    if !report.is_valid() {
        return Err(report);
    }

    let wav_plan = wav_inspect::build_wav_plan_unchecked(project);
    let combined = normalize::normalize_project_config(project, &wav_plan);
    let mut files = BTreeMap::<String, String>::new();

    match project.export_settings.packaging_mode {
        ExportPackagingMode::CombinedJson => {
            combined::insert_combined_config_only(&combined, &mut files);
        }
        ExportPackagingMode::SplitJson => {
            split::insert_split_json_files(&combined, &mut files);
        }
        ExportPackagingMode::EsTypeScriptBarrel => {
            let augmentation = ts_barrel::RegistryAugmentation::from_enabled(
                project.export_settings.emit_registry_augmentation,
            );
            ts_barrel::insert_ts_barrel_files(&combined, augmentation, &mut files);
        }
    }

    if project.export_settings.emit_cli_handoff {
        let aliases = normalize::build_aliases(project);
        files.insert(
            "aliases.json".to_string(),
            combined::to_pretty_json(&aliases),
        );
    }

    Ok(ExportBundle {
        packaging_mode: project.export_settings.packaging_mode,
        files,
        wav_plan,
        warnings: report.warnings().cloned().collect(),
    })
}
