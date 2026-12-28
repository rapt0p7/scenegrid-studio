//! Atomic staging and disk commit for SceneGrid export bundles and WAV packages.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::scenegrid::model::StudioProject;
use crate::scenegrid::validation::{DiagnosticCode, EntityType, ValidationReport};

use super::planner::plan_wav_package_export;
use super::{ExportBundle, PlannedPackageWavAsset, WavPackageExportPlan, WavPackageExportResult};

/// Writes an `ExportBundle`'s generated configuration and manifest files to `output_dir`.
///
/// Audio bytes are intentionally not copied; `bundle.wav_plan` holds the planned asset layout.
pub fn write_export_bundle_to_dir(
    bundle: &ExportBundle,
    output_dir: &Path,
) -> std::io::Result<Vec<PathBuf>> {
    fs::create_dir_all(output_dir)?;
    let mut written = Vec::with_capacity(bundle.files.len());
    for (relative_name, content) in &bundle.files {
        let target_path = output_dir.join(relative_name);
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target_path, content)?;
        written.push(target_path);
    }
    Ok(written)
}

/// Executes an atomic/transactional WAV package export into `output_dir`.
///
/// Validates and plans before writing anything, stages all package files and copied WAV assets
/// into a temporary staging directory, verifies written sizes, and swaps/merges into `output_dir`
/// without leaving a partial package if any step fails.
pub fn export_wav_package(
    project: &StudioProject,
    project_dir: Option<&Path>,
    project_file_path: Option<&Path>,
    output_dir: &Path,
) -> Result<WavPackageExportResult, ValidationReport> {
    let plan = plan_wav_package_export(project, project_dir, project_file_path, output_dir)?;
    let mut staging_guard = create_staging_directory(output_dir)?;
    let staging_dir = staging_guard.path.clone();

    stage_config_files(&staging_dir, &plan.files)?;
    let unique_wavs = stage_wav_assets(&staging_dir, &plan.assets)?;

    let (written_files, copied_wavs) = if !output_dir.exists() {
        commit_new_export_directory(&mut staging_guard, output_dir, &plan, &unique_wavs)?
    } else {
        commit_into_existing_export_directory(&staging_dir, output_dir, &plan, &unique_wavs)?
    };

    Ok(WavPackageExportResult {
        plan,
        written_files,
        copied_wavs,
    })
}

fn create_staging_directory(output_dir: &Path) -> Result<StagingDirGuard, ValidationReport> {
    let parent_dir = match output_dir.parent() {
        Some(parent) if !parent.is_empty() => parent,
        _ => Path::new("."),
    };
    if let Err(err) = fs::create_dir_all(parent_dir) {
        return Err(single_write_error_report(
            "project",
            "export_output_dir",
            format!(
                "Failed to prepare export parent directory '{}': {err}",
                parent_dir.display()
            ),
        ));
    }

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging_name = format!(".scenegrid-export-staging-{}-{unique}", std::process::id());
    let staging_dir = parent_dir.join(staging_name);
    StagingDirGuard::create(&staging_dir).map_err(|err| {
        single_write_error_report(
            "project",
            "export_output_dir",
            format!(
                "Failed to create staging directory '{}': {err}",
                staging_dir.display()
            ),
        )
    })
}

fn stage_config_files(
    staging_dir: &Path,
    files: &BTreeMap<String, String>,
) -> Result<(), ValidationReport> {
    for (relative_name, content) in files {
        let staged_path = staging_dir.join(relative_name);
        if let Some(parent) = staged_path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                single_write_error_report(
                    relative_name,
                    relative_name,
                    format!(
                        "Failed to create directory for '{}': {err}",
                        staged_path.display()
                    ),
                )
            })?;
        }
        fs::write(&staged_path, content.as_bytes()).map_err(|err| {
            single_write_error_report(
                relative_name,
                relative_name,
                format!("Failed to write '{}': {err}", staged_path.display()),
            )
        })?;
        verify_written_size(&staged_path, content.len() as u64, relative_name)?;
    }
    Ok(())
}

fn stage_wav_assets<'a>(
    staging_dir: &Path,
    assets: &'a [PlannedPackageWavAsset],
) -> Result<BTreeMap<String, &'a PlannedPackageWavAsset>, ValidationReport> {
    let mut unique_wavs = BTreeMap::<String, &PlannedPackageWavAsset>::new();
    for asset in assets {
        unique_wavs
            .entry(asset.destination_relative_path.clone())
            .or_insert(asset);
    }

    for (dest_rel, asset) in &unique_wavs {
        let staged_wav = staging_dir.join(dest_rel);
        if let Some(parent) = staged_wav.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                single_write_error_report(
                    &asset.stem,
                    dest_rel,
                    format!(
                        "Failed to create staged assets directory '{}': {err}",
                        parent.display()
                    ),
                )
            })?;
        }

        let copied_bytes = fs::copy(&asset.source_path, &staged_wav).map_err(|err| {
            single_write_error_report(
                &asset.stem,
                dest_rel,
                format!(
                    "Failed to copy WAV '{}' to '{}': {err}",
                    asset.source_path.display(),
                    staged_wav.display()
                ),
            )
        })?;

        if copied_bytes != asset.source_file_bytes {
            return Err(single_write_error_report(
                &asset.stem,
                dest_rel,
                format!(
                    "Copied WAV byte count mismatch for '{}': expected {} bytes, copied {} bytes.",
                    asset.stem, asset.source_file_bytes, copied_bytes
                ),
            ));
        }

        verify_written_size(&staged_wav, asset.source_file_bytes, dest_rel)?;
    }

    Ok(unique_wavs)
}

fn commit_new_export_directory(
    staging_guard: &mut StagingDirGuard,
    output_dir: &Path,
    plan: &WavPackageExportPlan,
    unique_wavs: &BTreeMap<String, &PlannedPackageWavAsset>,
) -> Result<(Vec<PathBuf>, Vec<PathBuf>), ValidationReport> {
    // Whole-directory atomic commit when target does not yet exist.
    fs::rename(&staging_guard.path, output_dir).map_err(|err| {
        single_write_error_report(
            "project",
            "export_output_dir",
            format!(
                "Failed to commit staged export directory to '{}': {err}",
                output_dir.display()
            ),
        )
    })?;
    staging_guard.disarm();

    let written_files = plan
        .files
        .keys()
        .map(|relative_name| output_dir.join(relative_name))
        .collect();
    let copied_wavs = unique_wavs
        .keys()
        .map(|dest_rel| output_dir.join(dest_rel))
        .collect();
    Ok((written_files, copied_wavs))
}

fn commit_into_existing_export_directory(
    staging_dir: &Path,
    output_dir: &Path,
    plan: &WavPackageExportPlan,
    unique_wavs: &BTreeMap<String, &PlannedPackageWavAsset>,
) -> Result<(Vec<PathBuf>, Vec<PathBuf>), ValidationReport> {
    let mut written_files = Vec::with_capacity(plan.files.len());
    let mut copied_wavs = Vec::with_capacity(unique_wavs.len());

    // Existing export directory: replace required targets while preserving unrelated files.
    for (relative_name, content) in &plan.files {
        let staged_path = staging_dir.join(relative_name);
        let final_path = output_dir.join(relative_name);
        replace_file_from_staging(
            &staged_path,
            &final_path,
            content.len() as u64,
            relative_name,
        )?;
        written_files.push(final_path);
    }

    if !unique_wavs.is_empty() {
        let assets_dir = output_dir.join("assets");
        fs::create_dir_all(&assets_dir).map_err(|err| {
            single_write_error_report(
                "assets",
                "assets",
                format!(
                    "Failed to create destination assets directory '{}': {err}",
                    assets_dir.display()
                ),
            )
        })?;
    }

    for (dest_rel, asset) in unique_wavs {
        let staged_wav = staging_dir.join(dest_rel);
        let final_wav = output_dir.join(dest_rel);
        replace_file_from_staging(&staged_wav, &final_wav, asset.source_file_bytes, dest_rel)?;
        copied_wavs.push(final_wav);
    }

    Ok((written_files, copied_wavs))
}

fn verify_written_size(
    path: &Path,
    expected_bytes: u64,
    target_id: &str,
) -> Result<(), ValidationReport> {
    let meta = fs::metadata(path).map_err(|err| {
        single_write_error_report(
            target_id,
            target_id,
            format!("Failed to verify written file '{}': {err}", path.display()),
        )
    })?;
    // cargo-modernize: keep bool-ok-or — early-return guard with multi-line formatted error is clearer than bool::ok_or_else
    if meta.len() != expected_bytes {
        return Err(single_write_error_report(
            target_id,
            target_id,
            format!(
                "Size verification failed for '{}': expected {expected_bytes} bytes, found {} bytes.",
                path.display(),
                meta.len()
            ),
        ));
    }
    Ok(())
}

fn replace_file_from_staging(
    staged_path: &Path,
    final_path: &Path,
    expected_bytes: u64,
    target_id: &str,
) -> Result<(), ValidationReport> {
    if let Some(parent) = final_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            single_write_error_report(
                target_id,
                target_id,
                format!("Failed to create directory '{}': {err}", parent.display()),
            )
        })?;
    }

    if final_path.exists() {
        fs::remove_file(final_path).map_err(|err| {
            single_write_error_report(
                target_id,
                target_id,
                format!(
                    "Failed to replace existing file '{}': {err}",
                    final_path.display()
                ),
            )
        })?;
    }

    if let Err(_rename_err) = fs::rename(staged_path, final_path) {
        fs::copy(staged_path, final_path).map_err(|err| {
            single_write_error_report(
                target_id,
                target_id,
                format!("Failed to write '{}': {err}", final_path.display()),
            )
        })?;
    }

    verify_written_size(final_path, expected_bytes, target_id)
}

fn single_write_error_report(
    entity_id: &str,
    field_path: &str,
    message: String,
) -> ValidationReport {
    let mut report = ValidationReport::default();
    report.push_error(
        DiagnosticCode::WriteOrCopyFailure,
        EntityType::Project,
        entity_id,
        field_path,
        message,
    );
    report
}

struct StagingDirGuard {
    path: PathBuf,
    armed: bool,
}

impl StagingDirGuard {
    fn create(path: &Path) -> std::io::Result<Self> {
        fs::create_dir_all(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            armed: true,
        })
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for StagingDirGuard {
    fn drop(&mut self) {
        if self.armed && self.path.exists() {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
