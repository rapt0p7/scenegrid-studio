//! On-disk WAV asset inspection, source-path resolution, and planning-only asset plan builder.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::scenegrid::model::{SoundKind, StudioProject};
use crate::scenegrid::pcm;
use crate::scenegrid::validation::{
    DiagnosticCode, EntityType, ValidationReport, push_smart_loop_wav_checks,
};
use crate::scenegrid::wav::{self, WavParseError};

use super::{PlannedWavAsset, ValidatedWavAsset, WavAssetPlan};

/// Resolves a stored WAV source path relative to `project_dir` when relative.
pub fn resolve_asset_source_path(raw_source: &str, project_dir: Option<&Path>) -> PathBuf {
    let raw_path = Path::new(raw_source);
    if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else if let Some(dir) = project_dir {
        dir.join(raw_path)
    } else {
        raw_path.to_path_buf()
    }
}

/// Validates a single registered WAV asset on disk (header, PCM format, frames, and PCM MiB).
pub fn validate_wav_asset(
    project: &StudioProject,
    project_dir: Option<&Path>,
    stem: &str,
) -> Result<ValidatedWavAsset, ValidationReport> {
    let mut report = ValidationReport::default();
    let validated = inspect_wav_asset_into_report(project, project_dir, stem, &mut report);
    if report.is_valid() {
        Ok(validated.expect("valid WAV inspection always returns ValidatedWavAsset"))
    } else {
        Err(report)
    }
}

pub(crate) fn inspect_wav_asset_into_report(
    project: &StudioProject,
    project_dir: Option<&Path>,
    stem: &str,
    report: &mut ValidationReport,
) -> Option<ValidatedWavAsset> {
    let spec = lookup_valid_asset_spec(project, stem, report)?;
    let raw_source = spec.source_path.as_deref()?;
    let resolved_path = resolve_asset_source_path(raw_source, project_dir);
    let actual_file_name = resolved_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();

    if let Some(ref declared_name) = spec.source_file_name
        && !validate_declared_source_filename(stem, declared_name, &actual_file_name, report)
    {
        return None;
    }

    parse_and_record_wav_file(stem, resolved_path, actual_file_name, report)
}

fn lookup_valid_asset_spec<'a>(
    project: &'a StudioProject,
    stem: &str,
    report: &mut ValidationReport,
) -> Option<&'a crate::scenegrid::model::WavAssetSpec> {
    if !pcm::is_valid_single_dot_stem(stem) {
        report.push_error(
            DiagnosticCode::InvalidAssetStem,
            EntityType::Asset,
            stem,
            format!("assets.{stem}"),
            format!("Asset stem '{stem}' must be a valid single-dot identifier ([A-Za-z0-9_-]+)."),
        );
        return None;
    }

    let Some(spec) = project.assets.get(stem) else {
        report.push_error(
            DiagnosticCode::MissingAssetSpec,
            EntityType::Asset,
            stem,
            format!("assets.{stem}"),
            format!("Asset '{stem}' is not registered in project.assets."),
        );
        return None;
    };

    if spec.stem != stem {
        report.push_error(
            DiagnosticCode::MismatchedAssetStem,
            EntityType::Asset,
            stem,
            format!("assets.{stem}.stem"),
            format!(
                "Asset map key '{stem}' does not match spec.stem '{}'.",
                spec.stem
            ),
        );
        return None;
    }

    if spec.source_path.is_none() {
        report.push_error(
            DiagnosticCode::AssetSourceMissing,
            EntityType::Asset,
            stem,
            format!("assets.{stem}.source_path"),
            format!("WAV asset '{stem}' does not specify a source_path."),
        );
        return None;
    }

    Some(spec)
}

fn validate_declared_source_filename(
    stem: &str,
    declared_name: &str,
    actual_file_name: &str,
    report: &mut ValidationReport,
) -> bool {
    if !pcm::is_valid_wav_filename(declared_name) {
        report.push_error(
            DiagnosticCode::InvalidAssetStem,
            EntityType::Asset,
            stem,
            format!("assets.{stem}.source_file_name"),
            format!(
                "Declared source_file_name '{declared_name}' must be a valid single-dot .wav filename."
            ),
        );
        return false;
    }
    if declared_name != actual_file_name {
        report.push_error(
            DiagnosticCode::MismatchedAssetStem,
            EntityType::Asset,
            stem,
            format!("assets.{stem}.source_file_name"),
            format!(
                "Declared source_file_name '{declared_name}' does not match resolved source filename '{actual_file_name}'."
            ),
        );
        return false;
    }
    true
}

fn parse_and_record_wav_file(
    stem: &str,
    resolved_path: PathBuf,
    actual_file_name: String,
    report: &mut ValidationReport,
) -> Option<ValidatedWavAsset> {
    match wav::parse_wav_file(&resolved_path) {
        Ok(parsed) => {
            let source_path = fs::canonicalize(&resolved_path).unwrap_or(resolved_path);
            Some(ValidatedWavAsset {
                stem: stem.to_string(),
                source_path,
                source_file_name: actual_file_name,
                channels: parsed.channels,
                sample_rate: parsed.sample_rate,
                block_align: parsed.block_align,
                bits_per_sample: parsed.bits_per_sample,
                sample_frames: parsed.sample_frames,
                duration_sec: parsed.duration_sec,
                pcm_size_mib: parsed.pcm_size_mib,
                file_bytes: parsed.file_bytes,
            })
        }
        Err(err) => {
            let code = wav_parse_error_code(&err);
            report.push_error(
                code,
                EntityType::Asset,
                stem,
                format!("assets.{stem}.source_path"),
                err.to_string(),
            );
            None
        }
    }
}

const fn wav_parse_error_code(err: &WavParseError) -> DiagnosticCode {
    match err {
        WavParseError::SourceMissing(_) => DiagnosticCode::AssetSourceMissing,
        WavParseError::SourceNotReadable(_) => DiagnosticCode::AssetSourceNotReadable,
        WavParseError::InvalidHeader(_) => DiagnosticCode::InvalidRiffWaveHeader,
        WavParseError::UnsupportedFormat(_) => DiagnosticCode::UnsupportedWavFormat,
        WavParseError::MalformedOrTruncatedData(_) => DiagnosticCode::MalformedOrTruncatedPcmData,
        WavParseError::PcmSizeCalculationFailed(_) => DiagnosticCode::PcmSizeCalculationFailure,
    }
}

/// Replaces metadata-derived `SmartLoop` sample-rate quirks and region-bound errors with
/// authoritative checks against parsed on-disk WAV headers.
pub(crate) fn revalidate_smart_loop_wav_bounds_and_rate(
    project: &StudioProject,
    parsed_by_stem: &BTreeMap<String, ValidatedWavAsset>,
    report: &mut ValidationReport,
) {
    let revalidated_sound_ids: BTreeSet<&str> = project
        .sounds
        .iter()
        .filter(|(_, sound)| {
            sound.kind == SoundKind::SmartLoop && parsed_by_stem.contains_key(&sound.asset_stem)
        })
        .map(|(id, _)| id.as_str())
        .collect();

    if revalidated_sound_ids.is_empty() {
        return;
    }

    report.diagnostics.retain(|diag| {
        if diag.entity_type != EntityType::Sound
            || !revalidated_sound_ids.contains(diag.entity_id.as_str())
        {
            return true;
        }
        if diag.code == DiagnosticCode::SmartLoopSampleRateQuirk {
            return false;
        }
        if diag.code == DiagnosticCode::InvalidSmartLoopRegion
            && diag.message.contains("exceeds WAV")
        {
            return false;
        }
        true
    });

    for (sound_id, sound) in &project.sounds {
        if sound.kind != SoundKind::SmartLoop {
            continue;
        }
        let Some(parsed) = parsed_by_stem.get(&sound.asset_stem) else {
            continue;
        };
        push_smart_loop_wav_checks(
            sound_id,
            sound,
            parsed.sample_rate,
            Some(parsed.sample_frames),
            report,
        );
    }
}

pub(super) fn build_wav_plan_unchecked(project: &StudioProject) -> WavAssetPlan {
    let clean_base = project.export_settings.asset_base_url.trim_end_matches('/');
    let raw_assets_dir_enabled = project.export_settings.emit_cli_handoff;

    let mut assets = Vec::with_capacity(project.sounds.len());
    for (sound_id, sound) in &project.sounds {
        if !sound.kind.owns_wav_asset() {
            continue;
        }
        let spec = &project.assets[&sound.asset_stem];
        let pcm_size_mib =
            pcm::calculate_pcm_mib(spec.duration_sec, spec.channels, spec.sample_rate);
        let relative_path = format!("assets/{}.wav", sound.asset_stem);
        let manifest_url = format!("{clean_base}/{}.wav", sound.asset_stem);
        let raw_asset_path = if raw_assets_dir_enabled {
            Some(format!("raw-assets/{}.wav", sound.asset_stem))
        } else {
            None
        };

        assets.push(PlannedWavAsset {
            sound_id: sound_id.clone(),
            stem: sound.asset_stem.clone(),
            relative_path,
            manifest_url,
            priority: sound.manifest_priority,
            pcm_size_mib,
            raw_asset_path,
            source_path: spec.source_path.clone(),
        });
    }

    WavAssetPlan {
        assets,
        raw_assets_dir_enabled,
    }
}
