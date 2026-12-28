//! Composite sound validators: Container, Layered, Switch, and Scatterer.

use crate::scenegrid::model::{
    ContainerConfig, ContainerMode, LayerConfig, ScattererConfig, ScattererSyncConfig, SoundConfig,
    SoundKind, StudioProject, SwitchConfig,
};

use super::helpers::validate_quantize;
use super::rtpc::{RtpcBindingScope, validate_rtpc_bindings, validate_sound_rtpc_quirks};
use super::sounds::{
    CompositeSourceListCheck, reject_disallowed_composite_leaf_fields,
    validate_composite_source_list, validate_sound_ducking, validate_sound_spatial_and_panner,
    validate_sound_tail, validate_sound_variation,
};
use super::{DiagnosticCode, EntityType, ValidationReport};

pub(super) fn validate_container_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if let Some(bus_id) = sound.effective_bus_id()
        && !project.buses.contains_key(bus_id)
    {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!("Container sound '{sound_id}' references unknown bus '{bus_id}'."),
        );
    }

    reject_container_disallowed_fields(sound_id, sound, report);

    if let Some(ref variation) = sound.variation {
        validate_sound_variation(sound_id, variation, report);
    }
    if let Some(ref ducking) = sound.ducking {
        validate_sound_ducking(project, sound_id, ducking, report);
    }
    if let Some(ref tail_id) = sound.tail {
        validate_sound_tail(project, sound_id, tail_id, report);
        report.push_warning(
            DiagnosticCode::ContainerUnusedTailQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.tail"),
            format!(
                "Container sound '{sound_id}' sets tail '{tail_id}'; SceneGrid Console 0.4.0 (5792402d) AudioRouter.getTailSoundId() resolves the played leaf child ID and ignores Container.tail."
            ),
        );
    }

    if let Some(ref container) = sound.container {
        validate_container_config(project, sound_id, container, report);
    } else {
        report.push_error(
            DiagnosticCode::MissingCompositeConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.container"),
            format!("Container sound '{sound_id}' is missing its container configuration."),
        );
    }

    validate_sound_rtpc_and_quirks(project, sound_id, sound, report);
}

fn reject_container_disallowed_fields(
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if sound.layered.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("Container sound '{sound_id}' must not define layered configuration."),
        );
    }
    if sound.switch.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("Container sound '{sound_id}' must not define switch configuration."),
        );
    }
    if sound.scatterer.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("Container sound '{sound_id}' must not define scatterer configuration."),
        );
    }
    if sound.smart_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("Container sound '{sound_id}' must not define smart_loop configuration."),
        );
    }
    if !sound.asset_stem.is_empty() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!("Container sound '{sound_id}' does not own a WAV asset_stem."),
        );
    }
    if sound.is_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.is_loop"),
            format!("Container sound '{sound_id}' does not support isLoop."),
        );
    }
    if sound.voice.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.voice"),
            format!("Container sound '{sound_id}' does not support voice settings."),
        );
    }
    if sound.cli_alias.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.cli_alias"),
            format!("Container sound '{sound_id}' does not support CLI alias metadata."),
        );
    }
    if sound.spatial.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.spatial"),
            format!("Container sound '{sound_id}' does not support spatial settings."),
        );
        validate_sound_spatial_and_panner(sound_id, sound, report);
    }
    if sound.has_panner.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.hasPanner"),
            format!("Container sound '{sound_id}' does not support hasPanner."),
        );
    }
}

fn validate_container_config(
    project: &StudioProject,
    sound_id: &str,
    container: &ContainerConfig,
    report: &mut ValidationReport,
) {
    validate_composite_source_list(
        project,
        &CompositeSourceListCheck {
            sound_id,
            kind_label: "Container",
            field_prefix: &format!("sounds.{sound_id}.container.sources"),
            empty_code: DiagnosticCode::EmptyContainerSources,
        },
        &container.sources,
        report,
    );

    if container.mode == ContainerMode::RandomNoRepeat && container.sources.len() == 2 {
        report.push_warning(
            DiagnosticCode::ContainerRandomNoRepeatTwoSourcesQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.container.sources"),
            format!(
                "Container sound '{sound_id}' uses random_no_repeat with exactly 2 sources; SceneGrid Console 0.4.0 (5792402d) ContainerPlaybackPolicy loops infinitely on the 3rd play when history holds both indices."
            ),
        );
    }

    validate_container_range(
        sound_id,
        "volume_range",
        "volumeRange",
        container.volume_range,
        report,
    );
    validate_container_range(
        sound_id,
        "pitch_range",
        "pitchRange",
        container.pitch_range,
        report,
    );
}

fn validate_container_range(
    sound_id: &str,
    field_name: &str,
    wire_name: &str,
    range: Option<[f64; 2]>,
    report: &mut ValidationReport,
) {
    let Some([min, max]) = range else {
        return;
    };
    let field_path = format!("sounds.{sound_id}.container.{field_name}");
    if !min.is_finite() || !max.is_finite() || min > max {
        report.push_error(
            DiagnosticCode::InvalidContainerRange,
            EntityType::Sound,
            sound_id,
            field_path,
            format!(
                "Container sound '{sound_id}' {field_name} [{min}, {max}] must be finite with min <= max."
            ),
        );
    } else {
        report.push_warning(
            DiagnosticCode::ContainerUnusedRangeQuirk,
            EntityType::Sound,
            sound_id,
            field_path,
            format!(
                "Container sound '{sound_id}' sets {wire_name} [{min}, {max}], which is unread at runtime in SceneGrid Console 0.4.0 (5792402d)."
            ),
        );
    }
}

pub(super) fn validate_layered_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if sound.bus_id.trim().is_empty() || !project.buses.contains_key(&sound.bus_id) {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!(
                "Layered sound '{sound_id}' references unknown or missing bus '{}'.",
                sound.bus_id
            ),
        );
    }

    reject_layered_disallowed_fields(sound_id, sound, report);

    if let Some(ref ducking) = sound.ducking {
        validate_sound_ducking(project, sound_id, ducking, report);
    }

    let Some(ref layered) = sound.layered else {
        report.push_error(
            DiagnosticCode::MissingCompositeConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("Layered sound '{sound_id}' is missing its layered configuration."),
        );
        return;
    };

    if layered.layers.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyLayeredLayers,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered.layers"),
            format!("Layered sound '{sound_id}' must define at least one layer."),
        );
        return;
    }

    for (idx, layer) in layered.layers.iter().enumerate() {
        validate_layer_entry(project, sound_id, idx, layer, report);
    }
}

fn reject_layered_disallowed_fields(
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
            format!("Layered sound '{sound_id}' must not define container configuration."),
        );
    }
    if sound.switch.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("Layered sound '{sound_id}' must not define switch configuration."),
        );
    }
    if sound.scatterer.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("Layered sound '{sound_id}' must not define scatterer configuration."),
        );
    }
    if sound.smart_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("Layered sound '{sound_id}' must not define smart_loop configuration."),
        );
    }
    reject_disallowed_composite_leaf_fields(sound_id, "Layered", sound, report);
    if sound.variation.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation"),
            format!("Layered sound '{sound_id}' does not support variation settings."),
        );
    }
    if sound.tail.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.tail"),
            format!("Layered sound '{sound_id}' does not support tail."),
        );
    }
    if !sound.rtpc.is_empty() {
        report.push_error(
            DiagnosticCode::UnsupportedRtpcTarget,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.rtpc"),
            format!(
                "Layered sound '{sound_id}' does not support inline rtpc bindings in SceneGrid Console's TS/schema contract."
            ),
        );
    }
}

fn validate_layer_entry(
    project: &StudioProject,
    sound_id: &str,
    idx: usize,
    layer: &LayerConfig,
    report: &mut ValidationReport,
) {
    let layer_path = format!("sounds.{sound_id}.layered.layers[{idx}]");
    if layer.src.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Sound,
            sound_id,
            format!("{layer_path}.src"),
            format!("Layered sound '{sound_id}' layer[{idx}].src must not be empty."),
        );
    } else if let Some(target_sound) = project.sounds.get(&layer.src) {
        if !target_sound.kind.owns_wav_asset() {
            report.push_error(
                DiagnosticCode::LayeredNonManifestSource,
                EntityType::Sound,
                sound_id,
                format!("{layer_path}.src"),
                format!(
                    "Layered sound '{sound_id}' layer[{idx}].src '{}' is {:?}; Console AudioRouter.handleLayering() requires a manifest-backed sound (Leaf or SmartLoop).",
                    layer.src, target_sound.kind
                ),
            );
        }
    } else {
        report.push_error(
            DiagnosticCode::UnknownSoundReference,
            EntityType::Sound,
            sound_id,
            format!("{layer_path}.src"),
            format!(
                "Layered sound '{sound_id}' layer[{idx}] references unknown sound '{}'.",
                layer.src
            ),
        );
    }

    if !layer.delay.is_finite() || layer.delay < 0.0 {
        report.push_error(
            DiagnosticCode::InvalidLayerOption,
            EntityType::Sound,
            sound_id,
            format!("{layer_path}.delay"),
            format!(
                "Layered sound '{sound_id}' layer[{idx}].delay must be finite and >= 0.0, got {}.",
                layer.delay
            ),
        );
    }

    if !layer.volume.is_finite() || layer.volume < 0.0 {
        report.push_error(
            DiagnosticCode::InvalidLayerOption,
            EntityType::Sound,
            sound_id,
            format!("{layer_path}.volume"),
            format!(
                "Layered sound '{sound_id}' layer[{idx}].volume must be finite and >= 0.0, got {}.",
                layer.volume
            ),
        );
    } else if (layer.volume - 1.0).abs() > f64::EPSILON {
        report.push_warning(
            DiagnosticCode::LayeredUnusedVolumeQuirk,
            EntityType::Sound,
            sound_id,
            format!("{layer_path}.volume"),
            format!(
                "Layered sound '{sound_id}' layer[{idx}].volume ({}) is not 1.0; SceneGrid Console 0.4.0 (5792402d) AudioRouter.handleLayering() does not apply per-layer volume at runtime.",
                layer.volume
            ),
        );
    }

    if !layer.rate.is_finite() || layer.rate <= 0.0 {
        report.push_error(
            DiagnosticCode::InvalidLayerOption,
            EntityType::Sound,
            sound_id,
            format!("{layer_path}.rate"),
            format!(
                "Layered sound '{sound_id}' layer[{idx}].rate must be finite and > 0.0, got {}.",
                layer.rate
            ),
        );
    }
}

pub(super) fn validate_switch_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if let Some(bus_id) = sound.effective_bus_id()
        && !project.buses.contains_key(bus_id)
    {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!("Switch sound '{sound_id}' references unknown bus '{bus_id}'."),
        );
    }

    reject_switch_disallowed_fields(sound_id, sound, report);

    if let Some(ref variation) = sound.variation {
        validate_sound_variation(sound_id, variation, report);
    }
    if let Some(ref ducking) = sound.ducking {
        validate_sound_ducking(project, sound_id, ducking, report);
    }
    if let Some(ref tail_id) = sound.tail {
        validate_sound_tail(project, sound_id, tail_id, report);
        report.push_warning(
            DiagnosticCode::SwitchUnusedTailQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.tail"),
            format!(
                "Switch sound '{sound_id}' sets tail '{tail_id}'; SceneGrid Console 0.4.0 (5792402d) AudioRouter.getTailSoundId() resolves the played leaf child ID and ignores Switch.tail."
            ),
        );
    }

    if let Some(ref switch) = sound.switch {
        validate_switch_config(project, sound_id, switch, report);
    } else {
        report.push_error(
            DiagnosticCode::MissingCompositeConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("Switch sound '{sound_id}' is missing its switch configuration."),
        );
    }

    validate_sound_rtpc_and_quirks(project, sound_id, sound, report);
}

fn reject_switch_disallowed_fields(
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
            format!("Switch sound '{sound_id}' must not define container configuration."),
        );
    }
    if sound.layered.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("Switch sound '{sound_id}' must not define layered configuration."),
        );
    }
    if sound.scatterer.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("Switch sound '{sound_id}' must not define scatterer configuration."),
        );
    }
    if sound.smart_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("Switch sound '{sound_id}' must not define smart_loop configuration."),
        );
    }
    reject_disallowed_composite_leaf_fields(sound_id, "Switch", sound, report);
}

fn validate_switch_config(
    project: &StudioProject,
    sound_id: &str,
    switch: &SwitchConfig,
    report: &mut ValidationReport,
) {
    if switch.switch_group.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch.switch_group"),
            format!("Switch sound '{sound_id}' switch_group must not be empty."),
        );
    } else if !project.rtpc_manifest.is_empty()
        && !project.rtpc_manifest.contains_key(&switch.switch_group)
    {
        report.push_error(
            DiagnosticCode::UnknownRtpcParameter,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch.switch_group"),
            format!(
                "Switch sound '{sound_id}' uses unknown switchGroup (RTPC param) '{}'; declare it in rtpc_manifest.",
                switch.switch_group
            ),
        );
    }

    for (state_key, target_id) in &switch.switches {
        if state_key.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.switch.switches"),
                format!("Switch sound '{sound_id}' contains an empty switch key."),
            );
        }
        let target_path = format!("sounds.{sound_id}.switch.switches.{state_key}");
        if target_id.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                target_path,
                format!("Switch sound '{sound_id}' switch '{state_key}' target must not be empty."),
            );
        } else if !project.sounds.contains_key(target_id) {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::Sound,
                sound_id,
                target_path,
                format!(
                    "Switch sound '{sound_id}' switch '{state_key}' references unknown sound '{target_id}'."
                ),
            );
        }
    }

    if let Some(ref default_id) = switch.default_switch {
        let default_path = format!("sounds.{sound_id}.switch.default_switch");
        if default_id.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                default_path,
                format!("Switch sound '{sound_id}' default_switch must not be empty."),
            );
        } else if !project.sounds.contains_key(default_id) {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::Sound,
                sound_id,
                default_path,
                format!(
                    "Switch sound '{sound_id}' default_switch references unknown sound '{default_id}'."
                ),
            );
        }
    }

    if switch.switches.is_empty()
        && switch
            .default_switch
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
    {
        report.push_error(
            DiagnosticCode::EmptySwitchTargets,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch.switches"),
            format!(
                "Switch sound '{sound_id}' must define at least one switch mapping or a default_switch."
            ),
        );
    }

    if let Some(hysteresis) = switch.hysteresis
        && (!hysteresis.is_finite() || hysteresis < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSwitchHysteresis,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch.hysteresis"),
            format!(
                "Switch sound '{sound_id}' hysteresis must be finite and >= 0.0, got {hysteresis}."
            ),
        );
    }
}

pub(super) fn validate_scatterer_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if !sound.bus_id.is_empty() {
        report.push_error(
            DiagnosticCode::ScattererForbiddenBusId,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!(
                "Scatterer sound '{sound_id}' does not support bus_id; scatterer voices inherit routing from child sounds."
            ),
        );
    }

    reject_scatterer_disallowed_fields(sound_id, sound, report);

    if let Some(ref variation) = sound.variation {
        validate_sound_variation(sound_id, variation, report);
        report.push_warning(
            DiagnosticCode::ScattererUnusedVariationQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation"),
            format!(
                "Scatterer sound '{sound_id}' sets variation, which is unused at runtime in SceneGrid Console 0.4.0 (5792402d) AudioRouter.handleScatterer()."
            ),
        );
    }
    if let Some(ref ducking) = sound.ducking {
        validate_sound_ducking(project, sound_id, ducking, report);
        report.push_warning(
            DiagnosticCode::ScattererUnusedDuckingQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.ducking"),
            format!(
                "Scatterer sound '{sound_id}' sets ducking, which is unused at runtime in SceneGrid Console 0.4.0 (5792402d) AudioRouter.handleScatterer()."
            ),
        );
    }
    if let Some(ref tail_id) = sound.tail {
        validate_sound_tail(project, sound_id, tail_id, report);
    }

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
    if !sound.rtpc.is_empty() {
        report.push_warning(
            DiagnosticCode::ScattererUnusedRtpcQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.rtpc"),
            format!(
                "Scatterer sound '{sound_id}' defines inline rtpc bindings, which are ignored at runtime in SceneGrid Console 0.4.0 (5792402d) AudioRouter.handleScatterer()."
            ),
        );
    }

    if let Some(ref scatterer) = sound.scatterer {
        validate_scatterer_config(project, sound_id, scatterer, report);
    } else {
        report.push_error(
            DiagnosticCode::MissingCompositeConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("Scatterer sound '{sound_id}' is missing its scatterer configuration."),
        );
    }
}

fn reject_scatterer_disallowed_fields(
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
            format!("Scatterer sound '{sound_id}' must not define container configuration."),
        );
    }
    if sound.layered.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("Scatterer sound '{sound_id}' must not define layered configuration."),
        );
    }
    if sound.switch.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("Scatterer sound '{sound_id}' must not define switch configuration."),
        );
    }
    if sound.smart_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("Scatterer sound '{sound_id}' must not define smart_loop configuration."),
        );
    }
    reject_disallowed_composite_leaf_fields(sound_id, "Scatterer", sound, report);
}

fn validate_scatterer_config(
    project: &StudioProject,
    sound_id: &str,
    scatterer: &ScattererConfig,
    report: &mut ValidationReport,
) {
    validate_composite_source_list(
        project,
        &CompositeSourceListCheck {
            sound_id,
            kind_label: "Scatterer",
            field_prefix: &format!("sounds.{sound_id}.scatterer.sources"),
            empty_code: DiagnosticCode::EmptyScattererSources,
        },
        &scatterer.sources,
        report,
    );

    let [spawn_min, spawn_max] = scatterer.spawn_rate;
    if !spawn_min.is_finite()
        || !spawn_max.is_finite()
        || spawn_min < 0.0
        || spawn_max <= 0.0
        || spawn_min > spawn_max
    {
        report.push_error(
            DiagnosticCode::InvalidScattererSpawnRate,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer.spawn_rate"),
            format!(
                "Scatterer sound '{sound_id}' spawn_rate [{spawn_min}, {spawn_max}] must be finite with min >= 0.0, max > 0.0, and min <= max."
            ),
        );
    }

    if let Some([dist_min, dist_max]) = scatterer.scatter_distance
        && (!dist_min.is_finite() || !dist_max.is_finite() || dist_min < 0.0 || dist_min > dist_max)
    {
        report.push_error(
            DiagnosticCode::InvalidScattererDistance,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer.scatter_distance"),
            format!(
                "Scatterer sound '{sound_id}' scatter_distance [{dist_min}, {dist_max}] must be finite with min >= 0.0 and min <= max."
            ),
        );
    }

    if let Some(max_polyphony) = scatterer.max_polyphony
        && max_polyphony == 0
    {
        report.push_error(
            DiagnosticCode::InvalidScattererMaxPolyphony,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer.max_polyphony"),
            format!("Scatterer sound '{sound_id}' max_polyphony must be > 0, got 0."),
        );
    }

    if let Some(ref sync) = scatterer.sync {
        validate_scatterer_sync(project, sound_id, sync, report);
    }
}

fn validate_scatterer_sync(
    project: &StudioProject,
    sound_id: &str,
    sync: &ScattererSyncConfig,
    report: &mut ValidationReport,
) {
    let sync_prefix = format!("sounds.{sound_id}.scatterer.sync");
    validate_quantize(
        &sync.quantize,
        EntityType::Sound,
        sound_id,
        &format!("{sync_prefix}.quantize"),
        report,
    );

    let ref_id = sync.reference_track_id.trim();
    let ref_path = format!("{sync_prefix}.referenceTrackId");
    if ref_id.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Sound,
            sound_id,
            ref_path,
            format!("Scatterer sound '{sound_id}' sync.referenceTrackId must not be empty."),
        );
    } else if let Some(target_sound) = project.sounds.get(ref_id) {
        if target_sound.kind != SoundKind::SmartLoop {
            report.push_error(
                DiagnosticCode::ScattererSyncNonSmartLoop,
                EntityType::Sound,
                sound_id,
                ref_path,
                format!(
                    "Scatterer sound '{sound_id}' sync.referenceTrackId '{ref_id}' is {:?}; ScattererSoundRule requires a SmartLoop sound.",
                    target_sound.kind
                ),
            );
        }
    } else {
        report.push_error(
            DiagnosticCode::UnknownSoundReference,
            EntityType::Sound,
            sound_id,
            ref_path,
            format!(
                "Scatterer sound '{sound_id}' sync.referenceTrackId references unknown sound '{ref_id}'."
            ),
        );
    }
}

fn validate_sound_rtpc_and_quirks(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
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
