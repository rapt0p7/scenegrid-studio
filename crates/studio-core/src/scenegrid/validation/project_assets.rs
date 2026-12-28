//! Project export settings, asset metadata, RAM quota, and CLI alias looping validators.

use std::collections::BTreeMap;

use crate::scenegrid::model::{
    DEFAULT_RAM_QUOTA_MB, LARGE_ASSET_WARNING_MB, ManifestPriority, StudioProject, WavAssetSpec,
};
use crate::scenegrid::pcm;

use super::{DiagnosticCode, EntityType, ValidationReport};

pub(super) fn validate_export_settings(project: &StudioProject, report: &mut ValidationReport) {
    let base_url = project.export_settings.asset_base_url.trim();
    let lower = base_url.to_ascii_lowercase();
    let has_invalid_scheme = lower.starts_with("http://localhost")
        || lower.starts_with("https://localhost")
        || lower.starts_with("http://127.0.0.1")
        || lower.starts_with("https://127.0.0.1")
        || lower.starts_with("http://[::1]")
        || lower.starts_with("https://[::1]");

    if base_url.is_empty()
        || base_url.starts_with("//")
        || base_url.contains("..")
        || base_url.chars().any(char::is_whitespace)
        || has_invalid_scheme
    {
        report.push_error(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "project",
            "export_settings.asset_base_url",
            format!(
                "Invalid asset_base_url '{}': must be a non-empty relative or allowed base path without whitespace, '..', protocol-relative '//', or loopback URLs.",
                project.export_settings.asset_base_url
            ),
        );
    }

    if let Some(quota) = project.export_settings.ram_quota_mb
        && (!quota.is_finite() || quota <= 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "project",
            "export_settings.ram_quota_mb",
            format!("ram_quota_mb must be a finite positive number, got {quota}."),
        );
    }

    if let Some(limit) = project.export_settings.global_voice_limit
        && limit == 0
    {
        report.push_error(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "project",
            "export_settings.global_voice_limit",
            "global_voice_limit must be greater than 0 when specified.",
        );
    }
}

pub(super) fn validate_assets(project: &StudioProject, report: &mut ValidationReport) {
    for (asset_key, spec) in &project.assets {
        validate_asset_entry(asset_key, spec, report);
    }
}

fn validate_asset_entry(asset_key: &str, spec: &WavAssetSpec, report: &mut ValidationReport) {
    if !pcm::is_valid_single_dot_stem(asset_key) {
        report.push_error(
            DiagnosticCode::InvalidAssetStem,
            EntityType::Asset,
            asset_key,
            format!("assets.{asset_key}"),
            format!(
                "Asset map key '{asset_key}' must be a valid single-dot stem ([A-Za-z0-9_-]+, no spaces or dots)."
            ),
        );
    }

    if !pcm::is_valid_single_dot_stem(&spec.stem) {
        report.push_error(
            DiagnosticCode::InvalidAssetStem,
            EntityType::Asset,
            asset_key,
            format!("assets.{asset_key}.stem"),
            format!(
                "Asset spec stem '{}' must be a valid single-dot stem ([A-Za-z0-9_-]+, no spaces or dots).",
                spec.stem
            ),
        );
    }

    if asset_key != spec.stem {
        report.push_error(
            DiagnosticCode::MismatchedAssetStem,
            EntityType::Asset,
            asset_key,
            format!("assets.{asset_key}.stem"),
            format!(
                "Asset entry key '{asset_key}' does not match spec.stem '{}'.",
                spec.stem
            ),
        );
    }

    if !spec.duration_sec.is_finite() || spec.duration_sec <= 0.0 {
        report.push_error(
            DiagnosticCode::InvalidWavMetadata,
            EntityType::Asset,
            asset_key,
            format!("assets.{asset_key}.duration_sec"),
            format!(
                "WAV asset '{asset_key}' must have finite duration_sec > 0.0, got {}.",
                spec.duration_sec
            ),
        );
    }

    if spec.channels == 0 {
        report.push_error(
            DiagnosticCode::InvalidWavMetadata,
            EntityType::Asset,
            asset_key,
            format!("assets.{asset_key}.channels"),
            format!("WAV asset '{asset_key}' must have channels > 0."),
        );
    }

    if spec.sample_rate == 0 {
        report.push_error(
            DiagnosticCode::InvalidWavMetadata,
            EntityType::Asset,
            asset_key,
            format!("assets.{asset_key}.sample_rate"),
            format!("WAV asset '{asset_key}' must have sample_rate > 0."),
        );
    }
}

pub(super) fn validate_ram_quota(project: &StudioProject, report: &mut ValidationReport) {
    let effective_quota = project
        .export_settings
        .ram_quota_mb
        .unwrap_or(DEFAULT_RAM_QUOTA_MB);

    let mut total_high_priority_mib = 0.0_f64;

    for (sound_id, sound) in &project.sounds {
        if !sound.kind.owns_wav_asset() {
            continue;
        }
        let Some(spec) = project.assets.get(&sound.asset_stem) else {
            continue;
        };
        if !spec.duration_sec.is_finite()
            || spec.duration_sec <= 0.0
            || spec.channels == 0
            || spec.sample_rate == 0
        {
            continue;
        }

        let size_mib = pcm::calculate_pcm_mib(spec.duration_sec, spec.channels, spec.sample_rate);
        if size_mib > LARGE_ASSET_WARNING_MB {
            report.push_warning(
                DiagnosticCode::LargeAssetWarning,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.asset_stem"),
                format!(
                    "Asset '{}' for sound '{sound_id}' is ~{size_mib:.1} MB (> {LARGE_ASSET_WARNING_MB:.1} MB threshold).",
                    spec.stem
                ),
            );
        }

        if sound.manifest_priority == ManifestPriority::High {
            total_high_priority_mib += size_mib;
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
                "RAM quota breach: high-priority assets require {total_high_priority_mib:.2} MiB, exceeding quota of {effective_quota:.2} MiB."
            ),
        );
    }
}

pub(super) fn validate_alias_looping(project: &StudioProject, report: &mut ValidationReport) {
    let mut looping_by_stem = BTreeMap::<&str, Vec<(&str, bool)>>::new();

    for (sound_id, sound) in &project.sounds {
        if !sound.kind.owns_wav_asset() {
            continue;
        }
        if let Some(ref alias) = sound.cli_alias
            && let Some(is_looping) = alias.chunk_is_looping
        {
            looping_by_stem
                .entry(sound.asset_stem.as_str())
                .or_default()
                .push((sound_id.as_str(), is_looping));
        }
    }

    for (stem, entries) in looping_by_stem {
        let has_true = entries.iter().any(|(_, val)| *val);
        let has_false = entries.iter().any(|(_, val)| !*val);
        if has_true && has_false {
            let names: Vec<&str> = entries.iter().map(|(id, _)| *id).collect();
            report.push_error(
                DiagnosticCode::ConflictingAliasLooping,
                EntityType::Alias,
                stem,
                format!("aliases.{stem}.isLooping"),
                format!(
                    "Conflicting CLI alias isLooping values for shared asset stem '{stem}' across sounds [{}].",
                    names.join(", ")
                ),
            );
        }
    }
}
