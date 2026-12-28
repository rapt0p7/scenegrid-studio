//! Dry-run WAV package export planner and path/staleness checks.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::scenegrid::model::{
    DEFAULT_RAM_QUOTA_MB, ExportPackagingMode, LARGE_ASSET_WARNING_MB, ManifestPriority,
    SoundConfig, StudioProject,
};
use crate::scenegrid::pcm;
use crate::scenegrid::validation::{
    DiagnosticCode, EntityType, ValidationReport, validate_project,
};

use super::combined::{self, to_pretty_json};
use super::normalize::{build_aliases, normalize_project_config};
use super::split::insert_split_json_files;
use super::ts_barrel::{RegistryAugmentation, insert_ts_barrel_files};
use super::wav_inspect::{
    inspect_wav_asset_into_report, revalidate_smart_loop_wav_bounds_and_rate,
};
use super::{
    PlannedPackageWavAsset, PlannedWavAsset, ValidatedWavAsset, WavAssetPlan, WavPackageExportPlan,
    registry_augmentation_note,
};

struct PlannedAssetsAccumulator<'a> {
    dest_stem_owners: BTreeMap<String, (String, PathBuf)>,
    alias_loop_by_canonical_src: BTreeMap<PathBuf, Vec<(&'a str, bool)>>,
    planned_assets: Vec<PlannedPackageWavAsset>,
}

impl PlannedAssetsAccumulator<'_> {
    fn new() -> Self {
        Self {
            dest_stem_owners: BTreeMap::new(),
            alias_loop_by_canonical_src: BTreeMap::new(),
            planned_assets: Vec::new(),
        }
    }
}

/// Builds a complete deterministic WAV package export plan without writing any files.
pub fn plan_wav_package_export(
    project: &StudioProject,
    project_dir: Option<&Path>,
    project_file_path: Option<&Path>,
    output_dir: &Path,
) -> Result<WavPackageExportPlan, ValidationReport> {
    let mut report = validate_project(project);
    // Discard metadata-only RAM quota / large-asset diagnostics; recompute from parsed WAV PCM below.
    report.diagnostics.retain(|diag| {
        !matches!(
            diag.code,
            DiagnosticCode::LargeAssetWarning | DiagnosticCode::RamQuotaBreach
        )
    });

    let Some(clean_base) = validate_output_dir_and_base_url(project, output_dir, &mut report)
    else {
        return Err(report);
    };
    let assets_dir = output_dir.join("assets");
    let sound_to_bank = collect_sound_to_bank_map(project);
    let parsed_by_stem = inspect_registered_wav_assets(project, project_dir, &mut report);

    // Revalidate SmartLoop region bounds and sample-rate quirk against authoritative on-disk WAVs.
    revalidate_smart_loop_wav_bounds_and_rate(project, &parsed_by_stem, &mut report);

    let planned = plan_sound_package_assets(
        project,
        &parsed_by_stem,
        &sound_to_bank,
        &assets_dir,
        clean_base,
        &mut report,
    );
    check_alias_loop_conflicts(planned.alias_loop_by_canonical_src, &mut report);
    check_authoritative_ram_quota(project, &planned.planned_assets, &mut report);

    let files = assemble_package_files(project, &planned.planned_assets);
    validate_planned_destination_paths(
        output_dir,
        project_file_path,
        &files,
        &planned.planned_assets,
        &mut report,
    );

    if output_dir.is_dir() {
        check_existing_export_directory_staleness(
            output_dir,
            project,
            &planned.planned_assets,
            &mut report,
        );
    }

    if !report.is_valid() {
        return Err(report);
    }

    Ok(WavPackageExportPlan {
        packaging_mode: project.export_settings.packaging_mode,
        output_dir: output_dir.to_path_buf(),
        emit_registry_augmentation: project.export_settings.emit_registry_augmentation,
        notes: registry_augmentation_note(
            project.export_settings.packaging_mode,
            project.export_settings.emit_registry_augmentation,
        )
        .into_iter()
        .collect(),
        assets: planned.planned_assets,
        files,
        warnings: report.warnings().cloned().collect(),
        excludes_studio_metadata: true,
    })
}

fn validate_output_dir_and_base_url<'a>(
    project: &'a StudioProject,
    output_dir: &Path,
    report: &mut ValidationReport,
) -> Option<&'a str> {
    if output_dir.is_empty() {
        report.push_error(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "project",
            "export_output_dir",
            "Export output directory path must not be empty.",
        );
        return None;
    }

    if output_dir.exists() && !output_dir.is_dir() {
        report.push_error(
            DiagnosticCode::ExportDirectoryCollision,
            EntityType::Project,
            "project",
            "export_output_dir",
            format!(
                "Export output path '{}' exists and is not a directory.",
                output_dir.display()
            ),
        );
    }

    let assets_dir = output_dir.join("assets");
    if assets_dir.exists() && !assets_dir.is_dir() {
        report.push_error(
            DiagnosticCode::ExportDirectoryCollision,
            EntityType::Asset,
            "assets",
            "assets",
            format!(
                "Export destination '{}' exists and is not a directory.",
                assets_dir.display()
            ),
        );
    }

    let raw_base = project.export_settings.asset_base_url.trim();
    if raw_base.contains('\\') {
        report.push_error(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "project",
            "export_settings.asset_base_url",
            format!(
                "asset_base_url '{}' must use forward slashes ('/') rather than backslashes.",
                project.export_settings.asset_base_url
            ),
        );
    }

    Some(raw_base.trim_end_matches('/'))
}

fn collect_sound_to_bank_map(project: &StudioProject) -> BTreeMap<String, String> {
    let mut sound_to_bank = BTreeMap::<String, String>::new();
    for (bank_id, bank) in &project.banks {
        for sound_id in &bank.sounds {
            sound_to_bank
                .entry(sound_id.clone())
                .or_insert_with(|| bank_id.clone());
        }
    }
    sound_to_bank
}

fn inspect_registered_wav_assets(
    project: &StudioProject,
    project_dir: Option<&Path>,
    report: &mut ValidationReport,
) -> BTreeMap<String, ValidatedWavAsset> {
    let mut parsed_by_stem = BTreeMap::<String, ValidatedWavAsset>::new();
    for stem in project.assets.keys() {
        if let Some(parsed) = inspect_wav_asset_into_report(project, project_dir, stem, report) {
            parsed_by_stem.insert(stem.clone(), parsed);
        }
    }
    parsed_by_stem
}

fn plan_sound_package_assets<'a>(
    project: &'a StudioProject,
    parsed_by_stem: &BTreeMap<String, ValidatedWavAsset>,
    sound_to_bank: &BTreeMap<String, String>,
    assets_dir: &Path,
    clean_base: &str,
    report: &mut ValidationReport,
) -> PlannedAssetsAccumulator<'a> {
    let mut acc = PlannedAssetsAccumulator::new();

    for (sound_id, sound) in &project.sounds {
        if !sound.kind.owns_wav_asset() {
            continue;
        }
        let wav_filename = validate_sound_stem_and_filename(sound_id, sound, report);
        let Some(parsed) = parsed_by_stem.get(&sound.asset_stem) else {
            continue;
        };

        let normalized_source = normalize_path_for_comparison(&parsed.source_path);
        check_destination_stem_collision(
            project.export_settings.emit_cli_handoff,
            sound_id,
            &sound.asset_stem,
            &normalized_source,
            &mut acc.dest_stem_owners,
            report,
        );

        if let Some(ref alias) = sound.cli_alias
            && let Some(is_looping) = alias.chunk_is_looping
        {
            acc.alias_loop_by_canonical_src
                .entry(normalized_source)
                .or_default()
                .push((sound_id.as_str(), is_looping));
        }

        let bank_id = sound_to_bank.get(sound_id).cloned().unwrap_or_default();
        let alias_is_looping = sound
            .cli_alias
            .as_ref()
            .and_then(|meta| meta.chunk_is_looping);

        acc.planned_assets.push(PlannedPackageWavAsset {
            sound_id: sound_id.clone(),
            stem: sound.asset_stem.clone(),
            bus_id: sound.bus_id.clone(),
            bank_id,
            source_path: parsed.source_path.clone(),
            source_file_name: parsed.source_file_name.clone(),
            destination_relative_path: format!("assets/{}.wav", sound.asset_stem),
            destination_path: assets_dir.join(&wav_filename),
            manifest_url: format!("{clean_base}/{}.wav", sound.asset_stem),
            priority: sound.manifest_priority,
            channels: parsed.channels,
            sample_rate: parsed.sample_rate,
            bits_per_sample: parsed.bits_per_sample,
            sample_frames: parsed.sample_frames,
            duration_sec: parsed.duration_sec,
            pcm_size_mib: parsed.pcm_size_mib,
            source_file_bytes: parsed.file_bytes,
            alias_is_looping,
        });
    }

    acc
}

fn validate_sound_stem_and_filename(
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) -> String {
    let has_explicit_mapping = sound.explicit_stem_mapping || sound.cli_alias.is_some();
    if sound_id != sound.asset_stem && !has_explicit_mapping {
        report.push_error(
            DiagnosticCode::MismatchedAssetStem,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!(
                "Sound '{sound_id}' uses asset_stem '{}' which does not match sound ID and has no explicit mapping or alias.",
                sound.asset_stem
            ),
        );
    }

    let wav_filename = format!("{}.wav", sound.asset_stem);
    if !pcm::is_valid_wav_filename(&wav_filename) {
        report.push_error(
            DiagnosticCode::InvalidAssetStem,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!(
                "Sound '{sound_id}' asset filename '{wav_filename}' violates single-dot .wav naming rules."
            ),
        );
    }
    wav_filename
}

fn check_destination_stem_collision(
    emit_cli_handoff: bool,
    sound_id: &str,
    asset_stem: &str,
    normalized_source: &Path,
    dest_stem_owners: &mut BTreeMap<String, (String, PathBuf)>,
    report: &mut ValidationReport,
) {
    let dest_key = asset_stem.to_ascii_lowercase();
    if let Some((first_stem, first_source)) = dest_stem_owners.get(&dest_key) {
        let shared_cli_file =
            emit_cli_handoff && first_stem == asset_stem && first_source == normalized_source;
        if !shared_cli_file {
            report.push_error(
                DiagnosticCode::DuplicateDestinationStem,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.asset_stem"),
                format!(
                    "Destination stem '{asset_stem}' for sound '{sound_id}' collides with existing destination stem '{first_stem}'."
                ),
            );
        }
    } else {
        dest_stem_owners.insert(
            dest_key,
            (asset_stem.to_string(), normalized_source.to_path_buf()),
        );
    }
}

fn check_alias_loop_conflicts(
    alias_loop_by_canonical_src: BTreeMap<PathBuf, Vec<(&str, bool)>>,
    report: &mut ValidationReport,
) {
    for (src_path, entries) in alias_loop_by_canonical_src {
        let has_true = entries.iter().any(|(_, val)| *val);
        let has_false = entries.iter().any(|(_, val)| !*val);
        if has_true && has_false && !report.has_code(DiagnosticCode::ConflictingAliasLooping) {
            let names: Vec<&str> = entries.iter().map(|(id, _)| *id).collect();
            report.push_error(
                DiagnosticCode::ConflictingAliasLooping,
                EntityType::Alias,
                src_path.to_string_lossy().into_owned(),
                "aliases",
                format!(
                    "Conflicting CLI alias isLooping values for shared physical WAV '{}' across sounds [{}].",
                    src_path.display(),
                    names.join(", ")
                ),
            );
        }
    }
}

fn check_authoritative_ram_quota(
    project: &StudioProject,
    planned_assets: &[PlannedPackageWavAsset],
    report: &mut ValidationReport,
) {
    let effective_quota = project
        .export_settings
        .ram_quota_mb
        .unwrap_or(DEFAULT_RAM_QUOTA_MB);
    let mut total_high_priority_mib = 0.0_f64;

    for planned in planned_assets {
        if planned.pcm_size_mib > LARGE_ASSET_WARNING_MB {
            report.push_warning(
                DiagnosticCode::LargeAssetWarning,
                EntityType::Sound,
                &planned.sound_id,
                format!("sounds.{}.asset_stem", planned.sound_id),
                format!(
                    "Asset '{}' for sound '{}' is ~{:.2} MiB decoded PCM (> {LARGE_ASSET_WARNING_MB:.1} MiB).",
                    planned.stem, planned.sound_id, planned.pcm_size_mib
                ),
            );
        }
        if planned.priority == ManifestPriority::High {
            total_high_priority_mib += planned.pcm_size_mib;
        }
    }

    if effective_quota.is_finite()
        && effective_quota > 0.0
        && total_high_priority_mib > effective_quota
    {
        report.push_error(
            DiagnosticCode::RamQuotaBreach,
            EntityType::Project,
            "project",
            "export_settings.ram_quota_mb",
            format!(
                "RAM quota breach: high-priority WAV assets require {total_high_priority_mib:.2} MiB decoded PCM, exceeding quota of {effective_quota:.2} MiB."
            ),
        );
    }
}

fn assemble_package_files(
    project: &StudioProject,
    planned_assets: &[PlannedPackageWavAsset],
) -> BTreeMap<String, String> {
    let wav_plan_view = WavAssetPlan {
        assets: planned_assets
            .iter()
            .map(|asset| PlannedWavAsset {
                sound_id: asset.sound_id.clone(),
                stem: asset.stem.clone(),
                relative_path: asset.destination_relative_path.clone(),
                manifest_url: asset.manifest_url.clone(),
                priority: asset.priority,
                pcm_size_mib: asset.pcm_size_mib,
                raw_asset_path: if project.export_settings.emit_cli_handoff {
                    Some(format!("raw-assets/{}.wav", asset.stem))
                } else {
                    None
                },
                source_path: Some(asset.source_path.to_string_lossy().into_owned()),
            })
            .collect(),
        raw_assets_dir_enabled: project.export_settings.emit_cli_handoff,
    };

    let combined = normalize_project_config(project, &wav_plan_view);
    let mut files = BTreeMap::<String, String>::new();

    match project.export_settings.packaging_mode {
        ExportPackagingMode::CombinedJson => {
            combined::insert_combined_package_files(&combined, &mut files);
        }
        ExportPackagingMode::SplitJson => {
            insert_split_json_files(&combined, &mut files);
        }
        ExportPackagingMode::EsTypeScriptBarrel => {
            let augmentation = RegistryAugmentation::from_enabled(
                project.export_settings.emit_registry_augmentation,
            );
            insert_ts_barrel_files(&combined, augmentation, &mut files);
        }
    }

    if project.export_settings.emit_cli_handoff {
        let aliases = build_aliases(project);
        files.insert("aliases.json".to_string(), to_pretty_json(&aliases));
    }

    files
}

fn validate_planned_destination_paths(
    output_dir: &Path,
    project_file_path: Option<&Path>,
    files: &BTreeMap<String, String>,
    planned_assets: &[PlannedPackageWavAsset],
    report: &mut ValidationReport,
) {
    let mut protected_inputs: Vec<PathBuf> = planned_assets
        .iter()
        .map(|asset| normalize_path_for_comparison(&asset.source_path))
        .collect();
    if let Some(proj_file) = project_file_path {
        protected_inputs.push(normalize_path_for_comparison(proj_file));
    }

    validate_config_destination_paths(output_dir, files, &protected_inputs, report);
    validate_wav_destination_paths(planned_assets, &protected_inputs, report);
}

fn validate_config_destination_paths(
    output_dir: &Path,
    files: &BTreeMap<String, String>,
    protected_inputs: &[PathBuf],
    report: &mut ValidationReport,
) {
    for relative_file in files.keys() {
        if !is_safe_relative_package_path(relative_file) {
            report.push_error(
                DiagnosticCode::InvalidExportSetting,
                EntityType::Project,
                "project",
                relative_file,
                format!("Planned export file path '{relative_file}' escapes export directory."),
            );
            continue;
        }

        let target_path = output_dir.join(relative_file);
        if target_path.exists() && target_path.is_dir() {
            report.push_error(
                DiagnosticCode::ExportDirectoryCollision,
                EntityType::Project,
                relative_file,
                relative_file,
                format!(
                    "Export destination '{}' already exists as a directory.",
                    target_path.display()
                ),
            );
        }

        let normalized_dest = normalize_path_for_comparison(&target_path);
        if protected_inputs.contains(&normalized_dest) {
            report.push_error(
                DiagnosticCode::SourceDestinationCollision,
                EntityType::Project,
                relative_file,
                relative_file,
                format!(
                    "Export target '{}' would overwrite an input source WAV or Studio project file.",
                    target_path.display()
                ),
            );
        }
    }
}

fn validate_wav_destination_paths(
    planned_assets: &[PlannedPackageWavAsset],
    protected_inputs: &[PathBuf],
    report: &mut ValidationReport,
) {
    for asset in planned_assets {
        if !is_safe_relative_package_path(&asset.destination_relative_path) {
            report.push_error(
                DiagnosticCode::InvalidAssetStem,
                EntityType::Sound,
                &asset.sound_id,
                format!("sounds.{}.asset_stem", asset.sound_id),
                format!(
                    "Planned WAV destination '{}' escapes export directory.",
                    asset.destination_relative_path
                ),
            );
            continue;
        }

        if asset.destination_path.exists() && asset.destination_path.is_dir() {
            report.push_error(
                DiagnosticCode::ExportDirectoryCollision,
                EntityType::Asset,
                &asset.stem,
                &asset.destination_relative_path,
                format!(
                    "WAV export destination '{}' exists as a directory.",
                    asset.destination_path.display()
                ),
            );
        }

        let normalized_dest = normalize_path_for_comparison(&asset.destination_path);
        if protected_inputs.contains(&normalized_dest) {
            report.push_error(
                DiagnosticCode::SourceDestinationCollision,
                EntityType::Asset,
                &asset.stem,
                &asset.destination_relative_path,
                format!(
                    "WAV destination '{}' collides with a source WAV or Studio project file.",
                    asset.destination_path.display()
                ),
            );
        }
    }
}

fn check_existing_export_directory_staleness(
    output_dir: &Path,
    project: &StudioProject,
    planned_assets: &[PlannedPackageWavAsset],
    report: &mut ValidationReport,
) {
    check_stale_manifest_entries(output_dir, project, report);
    check_stale_wav_files(output_dir, planned_assets, report);
}

fn check_stale_manifest_entries(
    output_dir: &Path,
    project: &StudioProject,
    report: &mut ValidationReport,
) {
    let manifest_path = output_dir.join("sound-manifest.json");
    if !manifest_path.is_file() {
        return;
    }
    let Ok(raw) = fs::read_to_string(&manifest_path) else {
        return;
    };
    let Ok(serde_json::Value::Object(entries)) = serde_json::from_str::<serde_json::Value>(&raw)
    else {
        return;
    };

    for existing_sound_id in entries.keys() {
        if !project
            .sounds
            .get(existing_sound_id)
            .is_some_and(|s| s.kind.owns_wav_asset())
        {
            report.push_warning(
                DiagnosticCode::StaleExportArtifact,
                EntityType::Project,
                existing_sound_id,
                "sound-manifest.json",
                format!(
                    "Existing sound-manifest.json contains stale sound '{existing_sound_id}' not present in the current project."
                ),
            );
        }
    }
}

fn check_stale_wav_files(
    output_dir: &Path,
    planned_assets: &[PlannedPackageWavAsset],
    report: &mut ValidationReport,
) {
    let assets_dir = output_dir.join("assets");
    if !assets_dir.is_dir() {
        return;
    }
    let Ok(read_dir) = fs::read_dir(&assets_dir) else {
        return;
    };

    let expected_names: BTreeSet<String> = planned_assets
        .iter()
        .map(|asset| format!("{}.wav", asset.stem))
        .collect();

    let mut existing_names = Vec::new();
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_ascii_lowercase().ends_with(".wav") && !expected_names.contains(&name) {
            existing_names.push(name);
        }
    }
    existing_names.sort();
    for stale_wav in existing_names {
        report.push_warning(
            DiagnosticCode::StaleExportArtifact,
            EntityType::Asset,
            &stale_wav,
            format!("assets/{stale_wav}"),
            format!(
                "Existing export assets directory contains stale WAV '{stale_wav}' not produced by the current project."
            ),
        );
    }
}

fn is_safe_relative_package_path(relative: &str) -> bool {
    let path = Path::new(relative);
    !path.is_absolute()
        && path
            .components()
            .all(|comp| matches!(comp, Component::Normal(_)))
}

fn normalize_path_for_comparison(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    };

    let mut suffix = Vec::new();
    let mut cursor = abs.as_path();
    while !cursor.exists() {
        let Some(name) = cursor.file_name() else {
            break;
        };
        suffix.push(name.to_os_string());
        let Some(parent) = cursor.parent() else {
            break;
        };
        cursor = parent;
    }

    let mut resolved = fs::canonicalize(cursor).unwrap_or_else(|_| cursor.to_path_buf());
    for part in suffix.into_iter().rev() {
        resolved.push(part);
    }

    if cfg!(windows) {
        PathBuf::from(resolved.to_string_lossy().to_ascii_lowercase())
    } else {
        resolved
    }
}
