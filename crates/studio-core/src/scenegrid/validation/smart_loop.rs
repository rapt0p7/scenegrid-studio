//! SmartLoop sound, region, transition-region, and magnet validators.

use crate::scenegrid::model::{
    SmartLoopConfig, SmartLoopMagnetConfig, SmartLoopRegion, SoundConfig, StudioProject,
};

use super::helpers::validate_quantize;
use super::sounds::validate_sound_asset_stem;
use super::{DiagnosticCode, EntityType, ValidationReport};

/// Console `0.4.0` (`5792402d`) `AudioContextManager(44_100)` sample-rate constant used by `Sequencer`.
const CONSOLE_AUDIO_CONTEXT_SAMPLE_RATE: u32 = 44_100;

/// Checks a `SmartLoop`'s `endSample` bounds and sample rate against authoritative WAV parameters.
pub(crate) fn push_smart_loop_wav_checks(
    sound_id: &str,
    sound: &SoundConfig,
    sample_rate: u32,
    sample_frames: Option<u64>,
    report: &mut ValidationReport,
) {
    if sample_rate > 0 && sample_rate != CONSOLE_AUDIO_CONTEXT_SAMPLE_RATE {
        report.push_warning(
            DiagnosticCode::SmartLoopSampleRateQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!(
                "SmartLoop '{sound_id}' WAV sample rate is {sample_rate} Hz; SceneGrid Console 0.4.0 (5792402d) AudioContextManager defaults to {CONSOLE_AUDIO_CONTEXT_SAMPLE_RATE} Hz and Sequencer divides sample indices by AudioContext.sampleRate."
            ),
        );
    }

    if let Some(frames) = sample_frames
        && let Some(ref sl) = sound.smart_loop
    {
        let frames_f64 = frames as f64;
        for (region_id, region) in &sl.regions {
            if region.end_sample.is_finite()
                && region.end_sample >= 0.0
                && region.end_sample.fract() == 0.0
                && region.end_sample > frames_f64
            {
                report.push_error(
                    DiagnosticCode::InvalidSmartLoopRegion,
                    EntityType::Sound,
                    sound_id,
                    format!("sounds.{sound_id}.smart_loop.regions.{region_id}[1]"),
                    format!(
                        "SmartLoop '{sound_id}' region '{region_id}' endSample ({}) exceeds WAV sample frame count ({frames}).",
                        region.end_sample
                    ),
                );
            }
        }
    }
}

pub(super) fn validate_smart_loop_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    validate_smart_loop_disallowed_fields(sound_id, sound, report);

    if !project.buses.contains_key(&sound.bus_id) {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!(
                "SmartLoop sound '{sound_id}' references unknown bus '{}'.",
                sound.bus_id
            ),
        );
    }

    let asset_spec = validate_sound_asset_stem(
        project,
        sound_id,
        "SmartLoop sound",
        &sound.asset_stem,
        report,
    );

    let Some(ref sl) = sound.smart_loop else {
        report.push_error(
            DiagnosticCode::MissingCompositeConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("SmartLoop sound '{sound_id}' is missing its smart_loop configuration."),
        );
        return;
    };

    validate_smart_loop_timing_options(sound_id, sl, report);
    validate_smart_loop_regions(sound_id, sl, report);

    if let Some(spec) = asset_spec {
        let max_frames =
            (spec.duration_sec.is_finite() && spec.duration_sec > 0.0 && spec.sample_rate > 0)
                .then(|| (spec.duration_sec * f64::from(spec.sample_rate)).round() as u64);
        push_smart_loop_wav_checks(sound_id, sound, spec.sample_rate, max_frames, report);
    }

    validate_smart_loop_transition_regions(sound_id, sl, report);
    for (idx, magnet) in sl.magnets.iter().enumerate() {
        validate_smart_loop_magnet(project, sound_id, sl, idx, magnet, report);
    }
}

fn validate_smart_loop_disallowed_fields(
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
            format!("SmartLoop sound '{sound_id}' must not define container configuration."),
        );
    }
    if sound.layered.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("SmartLoop sound '{sound_id}' must not define layered configuration."),
        );
    }
    if sound.switch.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("SmartLoop sound '{sound_id}' must not define switch configuration."),
        );
    }
    if sound.scatterer.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("SmartLoop sound '{sound_id}' must not define scatterer configuration."),
        );
    }
    // Section 13.1: ISmartLoopSoundConfig does not extend IBaseSoundConfig; only busId and smartLoop exist.
    if sound.is_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.is_loop"),
            format!("SmartLoop sound '{sound_id}' does not support isLoop."),
        );
    }
    if sound.variation.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation"),
            format!("SmartLoop sound '{sound_id}' does not support variation settings."),
        );
    }
    if sound.voice.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.voice"),
            format!("SmartLoop sound '{sound_id}' does not support voice settings."),
        );
    }
    if sound.ducking.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.ducking"),
            format!("SmartLoop sound '{sound_id}' does not support ducking."),
        );
    }
    if sound.tail.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.tail"),
            format!("SmartLoop sound '{sound_id}' does not support tail."),
        );
    }
    if sound.spatial.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.spatial"),
            format!("SmartLoop sound '{sound_id}' does not support spatial settings."),
        );
    }
    if sound.has_panner.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.hasPanner"),
            format!("SmartLoop sound '{sound_id}' does not support hasPanner."),
        );
    }
    if !sound.rtpc.is_empty() {
        report.push_error(
            DiagnosticCode::UnsupportedRtpcTarget,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.rtpc"),
            format!(
                "SmartLoop sound '{sound_id}' does not support inline rtpc bindings in SceneGrid Console's TS/schema contract (use smartLoop.magnets[].condition)."
            ),
        );
    }
}

fn validate_smart_loop_timing_options(
    sound_id: &str,
    sl: &SmartLoopConfig,
    report: &mut ValidationReport,
) {
    match sl.bpm {
        None => {
            report.push_warning(
                DiagnosticCode::SmartLoopMissingBpmQuirk,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.smart_loop.bpm"),
                format!(
                    "SmartLoop '{sound_id}' omits bpm; SceneGrid Console 0.4.0 (5792402d) Sequencer defaults omitted bpm to 120 in getPlaybackInfo() but 60 in calculateTransitionTargetTime()."
                ),
            );
        }
        Some(bpm) if !bpm.is_finite() || bpm <= 0.0 => {
            report.push_error(
                DiagnosticCode::InvalidSmartLoopOption,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.smart_loop.bpm"),
                format!("SmartLoop '{sound_id}' bpm must be finite and > 0.0, got {bpm}."),
            );
        }
        Some(_) => {}
    }

    if let Some(bpb) = sl.beats_per_bar
        && (!bpb.is_finite() || bpb <= 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop.beatsPerBar"),
            format!("SmartLoop '{sound_id}' beatsPerBar must be finite and > 0.0, got {bpb}."),
        );
    }

    if let Some(cf) = sl.crossfade
        && (!cf.is_finite() || cf < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop.crossfade"),
            format!("SmartLoop '{sound_id}' crossfade must be finite and >= 0.0 ms, got {cf}."),
        );
    }
}

fn validate_smart_loop_regions(
    sound_id: &str,
    sl: &SmartLoopConfig,
    report: &mut ValidationReport,
) {
    if sl.regions.is_empty() {
        report.push_error(
            DiagnosticCode::EmptySmartLoopRegions,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop.regions"),
            format!("SmartLoop '{sound_id}' must define at least one region."),
        );
        return;
    }

    for (region_id, region) in &sl.regions {
        validate_smart_loop_region(sound_id, region_id, region, report);
    }
}

fn validate_smart_loop_region(
    sound_id: &str,
    region_id: &str,
    region: &SmartLoopRegion,
    report: &mut ValidationReport,
) {
    let region_path = format!("sounds.{sound_id}.smart_loop.regions.{region_id}");
    if region_id.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop.regions"),
            format!("SmartLoop '{sound_id}' contains an empty region identifier."),
        );
    }

    let start_ok = region.start_sample.is_finite()
        && region.start_sample >= 0.0
        && region.start_sample.fract() == 0.0;
    if !start_ok {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopRegion,
            EntityType::Sound,
            sound_id,
            format!("{region_path}[0]"),
            format!(
                "SmartLoop '{sound_id}' region '{region_id}' startSample must be a finite non-negative integer, got {}.",
                region.start_sample
            ),
        );
    }

    let end_ok = region.end_sample.is_finite()
        && region.end_sample >= 0.0
        && region.end_sample.fract() == 0.0;
    if !end_ok {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopRegion,
            EntityType::Sound,
            sound_id,
            format!("{region_path}[1]"),
            format!(
                "SmartLoop '{sound_id}' region '{region_id}' endSample must be a finite non-negative integer, got {}.",
                region.end_sample
            ),
        );
    }

    if start_ok && end_ok && region.start_sample >= region.end_sample {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopRegion,
            EntityType::Sound,
            sound_id,
            region_path.clone(),
            format!(
                "SmartLoop '{sound_id}' region '{region_id}' requires startSample ({}) < endSample ({}).",
                region.start_sample, region.end_sample
            ),
        );
    }

    if !region.pre_entry.is_finite() || region.pre_entry < 0.0 {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopRegion,
            EntityType::Sound,
            sound_id,
            format!("{region_path}[2]"),
            format!(
                "SmartLoop '{sound_id}' region '{region_id}' preEntry must be finite and >= 0.0 ms, got {}.",
                region.pre_entry
            ),
        );
    }

    if !region.tail.is_finite() || region.tail < 0.0 {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopRegion,
            EntityType::Sound,
            sound_id,
            format!("{region_path}[3]"),
            format!(
                "SmartLoop '{sound_id}' region '{region_id}' tail must be finite and >= 0.0 ms, got {}.",
                region.tail
            ),
        );
    }
}

fn validate_smart_loop_transition_regions(
    sound_id: &str,
    sl: &SmartLoopConfig,
    report: &mut ValidationReport,
) {
    for region_id in &sl.transition_regions {
        if !sl.regions.contains_key(region_id) {
            report.push_error(
                DiagnosticCode::UnknownSmartLoopRegion,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.smart_loop.transition_regions.{region_id}"),
                format!(
                    "SmartLoop '{sound_id}' transition_regions lists unknown region '{region_id}'."
                ),
            );
        }
    }
}

fn validate_smart_loop_magnet(
    project: &StudioProject,
    sound_id: &str,
    sl: &SmartLoopConfig,
    idx: usize,
    magnet: &SmartLoopMagnetConfig,
    report: &mut ValidationReport,
) {
    let magnet_path = format!("sounds.{sound_id}.smart_loop.magnets[{idx}]");
    validate_magnet_loop_slot(
        &MagnetSlotCheck {
            sound_id,
            sl,
            idx,
            field_name: "region",
            role_label: "source",
            region_name: &magnet.region,
            magnet_path: &magnet_path,
        },
        report,
    );
    validate_magnet_loop_slot(
        &MagnetSlotCheck {
            sound_id,
            sl,
            idx,
            field_name: "targetRegion",
            role_label: "target",
            region_name: &magnet.target_region,
            magnet_path: &magnet_path,
        },
        report,
    );

    if let Some(ref transition_region) = magnet.transition_region_name {
        validate_magnet_transition_region(
            sound_id,
            sl,
            idx,
            transition_region,
            &magnet_path,
            report,
        );
    }

    validate_quantize(
        &magnet.quantize,
        EntityType::Sound,
        sound_id,
        &format!("{magnet_path}.quantize"),
        report,
    );

    if let Some(cf) = magnet.crossfade_duration
        && (!cf.is_finite() || cf < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopMagnet,
            EntityType::Sound,
            sound_id,
            format!("{magnet_path}.crossfadeDuration"),
            format!(
                "SmartLoop '{sound_id}' magnet[{idx}].crossfadeDuration must be finite and >= 0.0 ms, got {cf}."
            ),
        );
    }

    if let Some(tail) = magnet.tail_duration
        && (!tail.is_finite() || tail < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopMagnet,
            EntityType::Sound,
            sound_id,
            format!("{magnet_path}.tailDuration"),
            format!(
                "SmartLoop '{sound_id}' magnet[{idx}].tailDuration must be finite and >= 0.0 ms, got {tail}."
            ),
        );
    }

    validate_smart_loop_magnet_condition(project, sound_id, idx, magnet, &magnet_path, report);
}

struct MagnetSlotCheck<'a> {
    sound_id: &'a str,
    sl: &'a SmartLoopConfig,
    idx: usize,
    field_name: &'a str,
    role_label: &'a str,
    region_name: &'a str,
    magnet_path: &'a str,
}

fn validate_magnet_loop_slot(check: &MagnetSlotCheck<'_>, report: &mut ValidationReport) {
    let field_path = format!("{}.{}", check.magnet_path, check.field_name);
    if check.region_name.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Sound,
            check.sound_id,
            field_path,
            format!(
                "SmartLoop '{}' magnet[{}].{} must not be empty.",
                check.sound_id, check.idx, check.field_name
            ),
        );
    } else if !check.sl.regions.contains_key(check.region_name) {
        report.push_error(
            DiagnosticCode::UnknownSmartLoopRegion,
            EntityType::Sound,
            check.sound_id,
            field_path,
            format!(
                "SmartLoop '{}' magnet[{}].{} references unknown region '{}'.",
                check.sound_id, check.idx, check.field_name, check.region_name
            ),
        );
    } else if check.sl.transition_regions.contains(check.region_name) {
        report.push_warning(
            DiagnosticCode::SmartLoopRegionRoleMismatch,
            EntityType::Sound,
            check.sound_id,
            field_path,
            format!(
                "SmartLoop '{}' magnet[{}].{} '{}' is marked as a transition region (is_transition=true) but used as a loop {} slot.",
                check.sound_id, check.idx, check.field_name, check.region_name, check.role_label
            ),
        );
    }
}

fn validate_magnet_transition_region(
    sound_id: &str,
    sl: &SmartLoopConfig,
    idx: usize,
    transition_region: &str,
    magnet_path: &str,
    report: &mut ValidationReport,
) {
    let field_path = format!("{magnet_path}.transitionRegionName");
    if transition_region.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Sound,
            sound_id,
            field_path,
            format!("SmartLoop '{sound_id}' magnet[{idx}].transitionRegionName must not be empty."),
        );
    } else if !sl.regions.contains_key(transition_region) {
        report.push_error(
            DiagnosticCode::UnknownSmartLoopRegion,
            EntityType::Sound,
            sound_id,
            field_path,
            format!(
                "SmartLoop '{sound_id}' magnet[{idx}].transitionRegionName references unknown region '{transition_region}'."
            ),
        );
    } else if !sl.transition_regions.is_empty()
        && !sl.transition_regions.contains(transition_region)
    {
        report.push_warning(
            DiagnosticCode::SmartLoopRegionRoleMismatch,
            EntityType::Sound,
            sound_id,
            field_path,
            format!(
                "SmartLoop '{sound_id}' magnet[{idx}].transitionRegionName '{transition_region}' is not marked as a transition region (is_transition=false) while this SmartLoop defines transition regions."
            ),
        );
    }
}

fn validate_smart_loop_magnet_condition(
    project: &StudioProject,
    sound_id: &str,
    idx: usize,
    magnet: &SmartLoopMagnetConfig,
    magnet_path: &str,
    report: &mut ValidationReport,
) {
    let cond_path = format!("{magnet_path}.condition");
    if magnet.condition.param.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Sound,
            sound_id,
            format!("{cond_path}.param"),
            format!("SmartLoop '{sound_id}' magnet[{idx}].condition.param must not be empty."),
        );
    } else if !project.rtpc_manifest.is_empty()
        && !project.rtpc_manifest.contains_key(&magnet.condition.param)
    {
        report.push_error(
            DiagnosticCode::UnknownRtpcParameter,
            EntityType::Sound,
            sound_id,
            format!("{cond_path}.param"),
            format!(
                "SmartLoop '{sound_id}' magnet[{idx}] uses unknown RTPC param '{}'; declare it in rtpc_manifest.",
                magnet.condition.param
            ),
        );
    }

    if !magnet.condition.value.is_finite() {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopMagnet,
            EntityType::Sound,
            sound_id,
            format!("{cond_path}.value"),
            format!(
                "SmartLoop '{sound_id}' magnet[{idx}].condition.value must be finite, got {}.",
                magnet.condition.value
            ),
        );
    }

    if let Some(hysteresis) = magnet.condition.hysteresis
        && (!hysteresis.is_finite() || hysteresis < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopMagnet,
            EntityType::Sound,
            sound_id,
            format!("{cond_path}.hysteresis"),
            format!(
                "SmartLoop '{sound_id}' magnet[{idx}].condition.hysteresis must be finite and >= 0.0, got {hysteresis}."
            ),
        );
    }
}
