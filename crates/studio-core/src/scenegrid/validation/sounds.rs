//! Sound dispatch, leaf sound validation, and shared sound sub-field validators.

use crate::scenegrid::model::{
    ContainerSourceItem, DuckingTarget, SoundConfig, SoundDuckingConfig, SoundKind, SpatialSetting,
    StudioProject, VariationConfig,
};
use crate::scenegrid::pcm;

use super::composites::{
    validate_container_sound, validate_layered_sound, validate_scatterer_sound,
    validate_switch_sound,
};
use super::cycles::detect_composite_sound_cycles;
use super::helpers::{
    SPATIAL_DEFAULT_REF_DISTANCE, SPATIAL_MAX_DISTANCE, SPATIAL_MAX_REF_DISTANCE,
    SPATIAL_MAX_ROLLOFF_FACTOR, SPATIAL_MIN_REF_DISTANCE, SPATIAL_MIN_ROLLOFF_FACTOR,
};
use super::rtpc::{RtpcBindingScope, validate_rtpc_bindings, validate_sound_rtpc_quirks};
use super::smart_loop::validate_smart_loop_sound;
use super::{DiagnosticCode, EntityType, ValidationReport};

pub(super) struct CompositeSourceListCheck<'a> {
    pub(super) sound_id: &'a str,
    pub(super) kind_label: &'a str,
    pub(super) field_prefix: &'a str,
    pub(super) empty_code: DiagnosticCode,
}

pub(super) fn validate_sounds(project: &StudioProject, report: &mut ValidationReport) {
    for (sound_id, sound) in &project.sounds {
        if sound_id.is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                "sounds",
                "Sound identifier must not be empty.",
            );
        }

        match sound.kind {
            SoundKind::SmartLoop => validate_smart_loop_sound(project, sound_id, sound, report),
            SoundKind::Leaf => validate_leaf_sound(project, sound_id, sound, report),
            SoundKind::Container => validate_container_sound(project, sound_id, sound, report),
            SoundKind::Layered => validate_layered_sound(project, sound_id, sound, report),
            SoundKind::Switch => validate_switch_sound(project, sound_id, sound, report),
            SoundKind::Scatterer => validate_scatterer_sound(project, sound_id, sound, report),
        }
    }

    detect_composite_sound_cycles(project, report);
}

fn validate_leaf_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    reject_leaf_disallowed_composites(sound_id, sound, report);

    if !project.buses.contains_key(&sound.bus_id) {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!(
                "Sound '{sound_id}' references unknown bus '{}'.",
                sound.bus_id
            ),
        );
    }

    validate_sound_asset_stem(project, sound_id, "Sound", &sound.asset_stem, report);

    if let Some(ref variation) = sound.variation {
        validate_sound_variation(sound_id, variation, report);
    }

    if let Some(ref voice) = sound.voice
        && let Some(priority) = voice.priority
        && !priority.is_finite()
    {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.voice.priority"),
            format!("Sound '{sound_id}' voice.priority must be finite."),
        );
    }

    if let Some(ref ducking) = sound.ducking {
        validate_sound_ducking(project, sound_id, ducking, report);
    }

    if let Some(ref tail_id) = sound.tail {
        validate_sound_tail(project, sound_id, tail_id, report);
    }

    validate_sound_spatial_and_panner(sound_id, sound, report);

    validate_rtpc_bindings(
        project,
        &RtpcBindingScope {
            entity_type: EntityType::Sound,
            entity_id: sound_id,
            rtpc_path_prefix: &format!("sounds.{sound_id}.rtpc"),
            owning_bus_id: None,
        },
        &sound.rtpc,
        report,
    );
    validate_sound_rtpc_quirks(sound_id, sound, report);
}

fn reject_leaf_disallowed_composites(
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if sound.container.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.container"),
            format!("Leaf sound '{sound_id}' must not define container configuration."),
        );
    }
    if sound.layered.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("Leaf sound '{sound_id}' must not define layered configuration."),
        );
    }
    if sound.switch.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("Leaf sound '{sound_id}' must not define switch configuration."),
        );
    }
    if sound.scatterer.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("Leaf sound '{sound_id}' must not define scatterer configuration."),
        );
    }
    if sound.smart_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("Leaf sound '{sound_id}' must not define smart_loop configuration."),
        );
    }
}

pub(super) fn validate_sound_asset_stem<'a>(
    project: &'a StudioProject,
    sound_id: &str,
    label: &str,
    asset_stem: &str,
    report: &mut ValidationReport,
) -> Option<&'a crate::scenegrid::model::WavAssetSpec> {
    if !pcm::is_valid_single_dot_stem(asset_stem) {
        report.push_error(
            DiagnosticCode::InvalidAssetStem,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!(
                "{label} '{sound_id}' has invalid asset_stem '{asset_stem}': expected single-dot stem ([A-Za-z0-9_-]+)."
            ),
        );
        None
    } else if let Some(spec) = project.assets.get(asset_stem) {
        Some(spec)
    } else {
        report.push_error(
            DiagnosticCode::MissingAssetSpec,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!(
                "{label} '{sound_id}' references asset stem '{asset_stem}', which is missing from project assets."
            ),
        );
        None
    }
}

pub(super) fn reject_disallowed_composite_leaf_fields(
    sound_id: &str,
    kind_label: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if !sound.asset_stem.is_empty() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!("{kind_label} sound '{sound_id}' does not own a WAV asset_stem."),
        );
    }
    if sound.is_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.is_loop"),
            format!("{kind_label} sound '{sound_id}' does not support isLoop."),
        );
    }
    if sound.voice.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.voice"),
            format!("{kind_label} sound '{sound_id}' does not support voice settings."),
        );
    }
    if sound.cli_alias.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.cli_alias"),
            format!("{kind_label} sound '{sound_id}' does not support CLI alias metadata."),
        );
    }
    if sound.spatial.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.spatial"),
            format!("{kind_label} sound '{sound_id}' does not support spatial settings."),
        );
    }
    if sound.has_panner.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.hasPanner"),
            format!("{kind_label} sound '{sound_id}' does not support hasPanner."),
        );
    }
}

pub(super) fn validate_composite_source_list(
    project: &StudioProject,
    check: &CompositeSourceListCheck<'_>,
    sources: &[ContainerSourceItem],
    report: &mut ValidationReport,
) {
    if sources.is_empty() {
        report.push_error(
            check.empty_code,
            EntityType::Sound,
            check.sound_id,
            check.field_prefix,
            format!(
                "{} sound '{}' must define at least one source.",
                check.kind_label, check.sound_id
            ),
        );
        return;
    }

    for (idx, item) in sources.iter().enumerate() {
        let item_path = format!("{}[{idx}]", check.field_prefix);
        let target_id = item.sound_id();
        if target_id.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                check.sound_id,
                &item_path,
                format!(
                    "{} sound '{}' source[{idx}] must not be empty.",
                    check.kind_label, check.sound_id
                ),
            );
        } else if !project.sounds.contains_key(target_id) {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::Sound,
                check.sound_id,
                &item_path,
                format!(
                    "{} sound '{}' source[{idx}] references unknown sound '{target_id}'.",
                    check.kind_label, check.sound_id
                ),
            );
        }

        if let ContainerSourceItem::Weighted { weight, .. } = item
            && (!weight.is_finite() || *weight <= 0.0)
        {
            report.push_error(
                DiagnosticCode::InvalidContainerSourceWeight,
                EntityType::Sound,
                check.sound_id,
                format!("{item_path}.weight"),
                format!(
                    "{} sound '{}' source[{idx}] weight must be finite and > 0.0, got {weight}.",
                    check.kind_label, check.sound_id
                ),
            );
        }
    }
}

pub(super) fn validate_sound_variation(
    sound_id: &str,
    variation: &VariationConfig,
    report: &mut ValidationReport,
) {
    if let Some(pitch) = variation.pitch_var
        && (!pitch.is_finite() || pitch < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation.pitch_var"),
            format!("Sound '{sound_id}' pitch_var must be finite and >= 0.0, got {pitch}."),
        );
    }
    if let Some(vol) = variation.volume_var
        && (!vol.is_finite() || vol < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation.volume_var"),
            format!("Sound '{sound_id}' volume_var must be finite and >= 0.0, got {vol}."),
        );
    }
    if let Some(offset) = variation.random_offset
        && (!offset.is_finite() || offset < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation.random_offset"),
            format!("Sound '{sound_id}' random_offset must be finite and >= 0.0, got {offset}."),
        );
    }
}

pub(super) fn validate_sound_tail(
    project: &StudioProject,
    sound_id: &str,
    tail_id: &str,
    report: &mut ValidationReport,
) {
    let tail_path = format!("sounds.{sound_id}.tail");
    if tail_id.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Sound,
            sound_id,
            tail_path,
            format!("Sound '{sound_id}' tail SoundId must not be empty."),
        );
    } else if tail_id == sound_id {
        report.push_error(
            DiagnosticCode::SelfSoundTail,
            EntityType::Sound,
            sound_id,
            tail_path,
            format!("Sound '{sound_id}' cannot reference itself as its own tail."),
        );
    } else if !project.sounds.contains_key(tail_id) {
        report.push_error(
            DiagnosticCode::UnknownSoundReference,
            EntityType::Sound,
            sound_id,
            tail_path,
            format!("Sound '{sound_id}' references unknown tail sound '{tail_id}'."),
        );
    }
}

pub(super) fn validate_sound_ducking(
    project: &StudioProject,
    sound_id: &str,
    ducking: &SoundDuckingConfig,
    report: &mut ValidationReport,
) {
    if let Some(ref target) = ducking.target {
        validate_ducking_targets(project, sound_id, target, report);
    }

    if let Some(intensity) = ducking.intensity {
        let intensity_path = format!("sounds.{sound_id}.ducking.intensity");
        if !intensity.is_finite() || intensity < 0.0 {
            report.push_error(
                DiagnosticCode::InvalidDuckingConfig,
                EntityType::Sound,
                sound_id,
                intensity_path,
                format!(
                    "Sound '{sound_id}' ducking.intensity must be a finite number >= 0.0, got {intensity}."
                ),
            );
        } else if ducking
            .target
            .as_ref()
            .is_some_and(|t| t.as_slice().len() > 1)
            && (intensity - 1.0).abs() > f64::EPSILON
        {
            report.push_warning(
                DiagnosticCode::DuckingMultiTargetIntensityQuirk,
                EntityType::Sound,
                sound_id,
                intensity_path,
                format!(
                    "Sound '{sound_id}' sets ducking.intensity ({intensity}) with multiple target buses; SceneGrid Console 0.4.0 (5792402d) DuckingManager applies numeric intensity only to target[0] and defaults subsequent targets to 1.0."
                ),
            );
        }
    }
}

fn validate_ducking_targets(
    project: &StudioProject,
    sound_id: &str,
    target: &DuckingTarget,
    report: &mut ValidationReport,
) {
    let is_multiple = matches!(target, DuckingTarget::Multiple(_));
    for (idx, target_bus) in target.as_slice().iter().enumerate() {
        let field_path = if is_multiple {
            format!("sounds.{sound_id}.ducking.target[{idx}]")
        } else {
            format!("sounds.{sound_id}.ducking.target")
        };

        let Some(bus_cfg) = project.buses.get(target_bus) else {
            report.push_error(
                DiagnosticCode::UnknownBusReference,
                EntityType::Sound,
                sound_id,
                field_path,
                format!("Sound '{sound_id}' has invalid ducking target '{target_bus}'."),
            );
            continue;
        };

        if !bus_cfg.sidechain.is_some_and(|sc| sc.enabled) {
            report.push_error(
                DiagnosticCode::DuckingTargetSidechainDisabled,
                EntityType::Sound,
                sound_id,
                field_path,
                format!(
                    "Sound '{sound_id}' targets bus '{target_bus}' for ducking, but sidechain is not enabled on '{target_bus}' bus."
                ),
            );
        }
    }
}

pub(super) fn validate_sound_spatial_and_panner(
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if let Some(SpatialSetting::Config(ref cfg)) = sound.spatial {
        let ref_valid = validate_spatial_ref_distance(sound_id, cfg.ref_distance, report);
        validate_spatial_max_distance(sound_id, cfg.max_distance, ref_valid, report);

        if let Some(rolloff) = cfg.rolloff_factor
            && (!rolloff.is_finite()
                || !(SPATIAL_MIN_ROLLOFF_FACTOR..=SPATIAL_MAX_ROLLOFF_FACTOR).contains(&rolloff))
        {
            report.push_error(
                DiagnosticCode::InvalidSpatialConfig,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.spatial.rolloffFactor"),
                format!(
                    "Sound '{sound_id}' spatial.rolloffFactor must be a finite number in {SPATIAL_MIN_ROLLOFF_FACTOR}..={SPATIAL_MAX_ROLLOFF_FACTOR}, got {rolloff}."
                ),
            );
        }
    }

    if sound
        .spatial
        .as_ref()
        .is_some_and(SpatialSetting::is_enabled)
        && sound.has_panner == Some(true)
    {
        report.push_warning(
            DiagnosticCode::ShadowedHasPanner,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.hasPanner"),
            format!(
                "Sound '{sound_id}' enables both 3D spatialization ('spatial') and 2D panner ('hasPanner: true'); Console creates a 3D PannerNode and ignores hasPanner."
            ),
        );
    }
}

fn validate_spatial_ref_distance(
    sound_id: &str,
    ref_distance: Option<f64>,
    report: &mut ValidationReport,
) -> Option<f64> {
    let Some(ref_dist) = ref_distance else {
        return Some(SPATIAL_DEFAULT_REF_DISTANCE);
    };
    if !ref_dist.is_finite()
        || !(SPATIAL_MIN_REF_DISTANCE..=SPATIAL_MAX_REF_DISTANCE).contains(&ref_dist)
    {
        report.push_error(
            DiagnosticCode::InvalidSpatialConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.spatial.refDistance"),
            format!(
                "Sound '{sound_id}' spatial.refDistance must be a finite number in {SPATIAL_MIN_REF_DISTANCE}..={SPATIAL_MAX_REF_DISTANCE}, got {ref_dist}."
            ),
        );
        None
    } else {
        Some(ref_dist)
    }
}

fn validate_spatial_max_distance(
    sound_id: &str,
    max_distance: Option<f64>,
    ref_valid: Option<f64>,
    report: &mut ValidationReport,
) {
    let Some(max_dist) = max_distance else {
        return;
    };
    let max_path = format!("sounds.{sound_id}.spatial.maxDistance");
    if !max_dist.is_finite()
        || !(SPATIAL_MIN_REF_DISTANCE..=SPATIAL_MAX_DISTANCE).contains(&max_dist)
    {
        report.push_error(
            DiagnosticCode::InvalidSpatialConfig,
            EntityType::Sound,
            sound_id,
            max_path,
            format!(
                "Sound '{sound_id}' spatial.maxDistance must be a finite number in {SPATIAL_MIN_REF_DISTANCE}..={SPATIAL_MAX_DISTANCE}, got {max_dist}."
            ),
        );
    } else if let Some(effective_ref) = ref_valid
        && max_dist < effective_ref
    {
        report.push_error(
            DiagnosticCode::InvalidSpatialConfig,
            EntityType::Sound,
            sound_id,
            max_path,
            format!(
                "Sound '{sound_id}' spatial.maxDistance ({max_dist}) must be >= effective refDistance ({effective_ref})."
            ),
        );
    }
}
