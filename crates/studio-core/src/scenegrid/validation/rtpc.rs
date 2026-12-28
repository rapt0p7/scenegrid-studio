//! RTPC manifest, inline binding, sound quirk, and multiplicative-veto validators.

use std::collections::BTreeSet;

use crate::scenegrid::model::{
    MAX_RTPC_PARAMS, RtpcBinding, RtpcBindings, RtpcCurve, RtpcParamConfig, RtpcTargetProperty,
    SoundConfig, SoundKind, SpatialSetting, StudioProject,
};

use super::{DiagnosticCode, EntityType, ValidationReport};

pub(super) struct RtpcBindingScope<'a> {
    pub(super) entity_type: EntityType,
    pub(super) entity_id: &'a str,
    pub(super) rtpc_path_prefix: &'a str,
    pub(super) owning_bus_id: Option<&'a str>,
}

pub(super) fn validate_rtpc_manifest(project: &StudioProject, report: &mut ValidationReport) {
    if project.rtpc_manifest.len() > MAX_RTPC_PARAMS {
        report.push_error(
            DiagnosticCode::RtpcParamLimitExceeded,
            EntityType::Project,
            "project",
            "rtpc_manifest",
            format!(
                "RTPC manifest defines {} parameters, exceeding RTPCManager::MAX_PARAMS ({MAX_RTPC_PARAMS}).",
                project.rtpc_manifest.len()
            ),
        );
    }

    for (param_id, cfg) in &project.rtpc_manifest {
        validate_rtpc_param_entry(param_id, cfg, report);
    }
}

fn validate_rtpc_param_entry(param_id: &str, cfg: &RtpcParamConfig, report: &mut ValidationReport) {
    if param_id.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::RtpcParam,
            param_id,
            "rtpc_manifest",
            "RTPC parameter identifier must not be empty or whitespace.",
        );
    }

    if let Some(default_value) = cfg.default_value
        && !default_value.is_finite()
    {
        report.push_error(
            DiagnosticCode::InvalidRtpcParamConfig,
            EntityType::RtpcParam,
            param_id,
            format!("rtpc_manifest.{param_id}.defaultValue"),
            format!(
                "RTPC parameter '{param_id}' defaultValue must be finite, got {default_value}."
            ),
        );
    }

    if let Some(attack) = cfg.attack
        && (!attack.is_finite() || attack < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidRtpcParamConfig,
            EntityType::RtpcParam,
            param_id,
            format!("rtpc_manifest.{param_id}.attack"),
            format!(
                "RTPC parameter '{param_id}' attack must be finite and >= 0.0 ms, got {attack}."
            ),
        );
    }

    if let Some(release) = cfg.release
        && (!release.is_finite() || release < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidRtpcParamConfig,
            EntityType::RtpcParam,
            param_id,
            format!("rtpc_manifest.{param_id}.release"),
            format!(
                "RTPC parameter '{param_id}' release must be finite and >= 0.0 ms, got {release}."
            ),
        );
    }
}

pub(super) fn validate_rtpc_bindings(
    project: &StudioProject,
    scope: &RtpcBindingScope<'_>,
    bindings: &RtpcBindings,
    report: &mut ValidationReport,
) {
    for (target, binding) in bindings {
        validate_rtpc_binding_entry(project, scope, *target, binding, report);
    }
}

fn validate_rtpc_binding_entry(
    project: &StudioProject,
    scope: &RtpcBindingScope<'_>,
    target: RtpcTargetProperty,
    binding: &RtpcBinding,
    report: &mut ValidationReport,
) {
    let target_key = target.as_str();
    let binding_path = format!("{}.{target_key}", scope.rtpc_path_prefix);

    if binding.game_param.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            scope.entity_type,
            scope.entity_id,
            format!("{binding_path}.gameParam"),
            format!("Inline RTPC binding '{binding_path}' gameParam must not be empty."),
        );
    } else if !project.rtpc_manifest.is_empty()
        && !project.rtpc_manifest.contains_key(&binding.game_param)
    {
        report.push_error(
            DiagnosticCode::UnknownRtpcParameter,
            scope.entity_type,
            scope.entity_id,
            format!("{binding_path}.gameParam"),
            format!(
                "Inline RTPC binding '{binding_path}' references unknown RTPC param '{}'; declare it in rtpc_manifest.",
                binding.game_param
            ),
        );
    }

    if let Some(smoothing) = binding.smoothing
        && (!smoothing.is_finite() || smoothing < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidRtpcBinding,
            scope.entity_type,
            scope.entity_id,
            format!("{binding_path}.smoothing"),
            format!(
                "Inline RTPC binding '{binding_path}' smoothing must be finite and >= 0.0 ms, got {smoothing}."
            ),
        );
    }

    validate_rtpc_send_target_bus(project, scope, target, binding, &binding_path, report);
    validate_rtpc_curve(scope, &binding.curve, &binding_path, report);
}

fn validate_rtpc_send_target_bus(
    project: &StudioProject,
    scope: &RtpcBindingScope<'_>,
    target: RtpcTargetProperty,
    binding: &RtpcBinding,
    binding_path: &str,
    report: &mut ValidationReport,
) {
    if target == RtpcTargetProperty::SendLevel {
        match binding.send_target_bus.as_deref() {
            None => report.push_error(
                DiagnosticCode::InvalidRtpcBinding,
                scope.entity_type,
                scope.entity_id,
                format!("{binding_path}.sendTargetBus"),
                format!("Inline RTPC binding '{binding_path}' is missing required 'sendTargetBus'."),
            ),
            Some(target_bus) if target_bus.trim().is_empty() => report.push_error(
                DiagnosticCode::EmptyIdentifier,
                scope.entity_type,
                scope.entity_id,
                format!("{binding_path}.sendTargetBus"),
                format!("Inline RTPC binding '{binding_path}' sendTargetBus must not be empty."),
            ),
            Some(target_bus) if scope.owning_bus_id == Some(target_bus) => report.push_error(
                DiagnosticCode::SelfBusSend,
                scope.entity_type,
                scope.entity_id,
                format!("{binding_path}.sendTargetBus"),
                format!(
                    "Inline RTPC binding '{binding_path}' sendTargetBus '{target_bus}' cannot target its own bus."
                ),
            ),
            Some(target_bus) if !project.buses.contains_key(target_bus) => report.push_error(
                DiagnosticCode::UnknownBusReference,
                scope.entity_type,
                scope.entity_id,
                format!("{binding_path}.sendTargetBus"),
                format!(
                    "Inline RTPC binding '{binding_path}' references unknown bus '{target_bus}'."
                ),
            ),
            Some(_) => {}
        }
    } else if binding.send_target_bus.is_some() {
        report.push_error(
            DiagnosticCode::InvalidRtpcBinding,
            scope.entity_type,
            scope.entity_id,
            format!("{binding_path}.sendTargetBus"),
            format!(
                "Inline RTPC binding '{binding_path}' specifies 'sendTargetBus', but target property is '{}', not 'sendLevel'.",
                target.as_str()
            ),
        );
    }
}

fn validate_rtpc_curve(
    scope: &RtpcBindingScope<'_>,
    curve: &RtpcCurve,
    binding_path: &str,
    report: &mut ValidationReport,
) {
    match curve {
        RtpcCurve::Points(points) => {
            if points.len() < 2 {
                report.push_error(
                    DiagnosticCode::InvalidRtpcBinding,
                    scope.entity_type,
                    scope.entity_id,
                    format!("{binding_path}.curve"),
                    format!(
                        "Inline RTPC binding '{binding_path}' curve needs at least 2 points, got {}.",
                        points.len()
                    ),
                );
                return;
            }
            let mut all_finite = true;
            for (idx, pt) in points.iter().enumerate() {
                if !pt.x.is_finite() || !pt.y.is_finite() {
                    all_finite = false;
                    report.push_error(
                        DiagnosticCode::InvalidRtpcBinding,
                        scope.entity_type,
                        scope.entity_id,
                        format!("{binding_path}.curve[{idx}]"),
                        format!(
                            "Inline RTPC binding '{binding_path}' curve point[{idx}] must have finite x and y, got ({}, {}).",
                            pt.x, pt.y
                        ),
                    );
                }
            }
            if all_finite {
                for (idx, &[p1, p2]) in points.array_windows::<2>().enumerate() {
                    if p1.x >= p2.x {
                        report.push_error(
                            DiagnosticCode::InvalidRtpcBinding,
                            scope.entity_type,
                            scope.entity_id,
                            format!("{binding_path}.curve[{}]", idx + 1),
                            format!(
                                "Inline RTPC binding '{binding_path}' curve points must have strictly increasing x values (got {} then {}) to prevent unsorted curves and 0/0 = NaN.",
                                p1.x, p2.x
                            ),
                        );
                    }
                }
            }
        }
        RtpcCurve::Preset {
            min_x,
            max_x,
            min_y,
            max_y,
            ..
        } => {
            for (field, value) in [
                ("minX", *min_x),
                ("maxX", *max_x),
                ("minY", *min_y),
                ("maxY", *max_y),
            ] {
                if !value.is_finite() {
                    report.push_error(
                        DiagnosticCode::InvalidRtpcBinding,
                        scope.entity_type,
                        scope.entity_id,
                        format!("{binding_path}.curve.{field}"),
                        format!(
                            "Inline RTPC binding '{binding_path}' curve.{field} must be finite, got {value}."
                        ),
                    );
                }
            }
            if min_x.is_finite() && max_x.is_finite() && min_x >= max_x {
                report.push_error(
                    DiagnosticCode::InvalidRtpcBinding,
                    scope.entity_type,
                    scope.entity_id,
                    format!("{binding_path}.curve"),
                    format!(
                        "Inline RTPC binding '{binding_path}' preset curve requires minX < maxX (got minX={min_x}, maxX={max_x})."
                    ),
                );
            }
        }
    }
}

pub(super) fn validate_sound_rtpc_quirks(
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if !matches!(
        sound.kind,
        SoundKind::Leaf | SoundKind::Container | SoundKind::Switch
    ) {
        return;
    }

    for target in sound.rtpc.keys() {
        let binding_path = format!("sounds.{sound_id}.rtpc.{}", target.as_str());
        match target {
            RtpcTargetProperty::FilterFrequency => {
                report.push_warning(
                    DiagnosticCode::SoundRtpcUnsupportedTargetQuirk,
                    EntityType::Sound,
                    sound_id,
                    binding_path,
                    format!(
                        "Sound '{sound_id}' binds rtpc.filterFrequency; config-driven voices have no filter in SceneGrid Console 0.4.0 (5792402d)."
                    ),
                );
            }
            RtpcTargetProperty::SendLevel => {
                report.push_warning(
                    DiagnosticCode::SoundRtpcUnsupportedTargetQuirk,
                    EntityType::Sound,
                    sound_id,
                    binding_path,
                    format!(
                        "Sound '{sound_id}' binds rtpc.sendLevel; InstanceRTPCBinder ignores sendLevel on sound instances in SceneGrid Console 0.4.0 (5792402d)."
                    ),
                );
            }
            RtpcTargetProperty::Pan if sound.kind == SoundKind::Leaf => {
                let has_spatial = sound
                    .spatial
                    .as_ref()
                    .is_some_and(SpatialSetting::is_enabled);
                if sound.has_panner != Some(true) || has_spatial {
                    report.push_warning(
                        DiagnosticCode::SoundRtpcPanWithoutPannerQuirk,
                        EntityType::Sound,
                        sound_id,
                        binding_path,
                        format!(
                            "Sound '{sound_id}' binds rtpc.pan, which requires hasPanner=true without truthy 3D spatial in SceneGrid Console 0.4.0 (5792402d)."
                        ),
                    );
                }
            }
            RtpcTargetProperty::Gain | RtpcTargetProperty::Pitch | RtpcTargetProperty::Pan => {}
        }
    }
}

/// Mirrors Console `MultiplicativeVetoesRule` (Section 12.2): inspects base bus `rtpc.gain` only.
pub(super) fn validate_multiplicative_vetoes(
    project: &StudioProject,
    report: &mut ValidationReport,
) {
    let rtpc_gain_buses = collect_rtpc_gain_buses_and_warn(project, report);
    if rtpc_gain_buses.is_empty() {
        return;
    }

    for (snapshot_id, snapshot) in &project.snapshots {
        for (bus_id, bus_state) in &snapshot.buses {
            if rtpc_gain_buses.contains(bus_id.as_str())
                && let Some(gain) = bus_state.gain
                && gain.is_finite()
                && gain >= 0.0
                && gain != 1.0
            {
                let action = if gain == 0.0 { "MUTES" } else { "SCALES" };
                report.push_warning(
                    DiagnosticCode::RtpcMultiplicativeVeto,
                    EntityType::Snapshot,
                    snapshot_id,
                    format!("snapshots.{snapshot_id}.buses.{bus_id}.gain"),
                    format!(
                        "[Multiplicative Veto] Snapshot \"{snapshot_id}\" explicitly {action} gain ({gain}) for bus \"{bus_id}\", which is RTPC-driven. This overrides the RTPC curve (Final = {gain} * RTPC)."
                    ),
                );
            }
        }
    }
}

fn collect_rtpc_gain_buses_and_warn<'a>(
    project: &'a StudioProject,
    report: &mut ValidationReport,
) -> BTreeSet<&'a str> {
    let mut rtpc_gain_buses = BTreeSet::<&str>::new();

    for (bus_id, bus_cfg) in &project.buses {
        if bus_cfg.rtpc.contains_key(&RtpcTargetProperty::Gain) {
            rtpc_gain_buses.insert(bus_id.as_str());
            if let Some(gain) = bus_cfg.gain
                && gain.is_finite()
                && (0.0..1.0).contains(&gain)
            {
                report.push_warning(
                    DiagnosticCode::RtpcBusBaseGainBelowUnity,
                    EntityType::Bus,
                    bus_id,
                    format!("buses.{bus_id}.rtpc.gain"),
                    format!(
                        "[Orchestration Rule] Bus \"{bus_id}\" is RTPC-driven for gain, but its base gain is {gain}. RTPC values will be scaled down. Consider setting base gain to 1.0."
                    ),
                );
            }
        }
    }

    rtpc_gain_buses
}
