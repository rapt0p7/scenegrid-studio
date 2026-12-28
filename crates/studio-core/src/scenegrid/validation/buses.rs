//! Bus routing, filter, RTPC quirk, and ghost-ducking validators.

use crate::scenegrid::model::{
    BusConfig, BusFilterConfig, RtpcTargetProperty, SoundKind, StudioProject,
};

use super::cycles::detect_bus_send_cycles;
use super::rtpc::{RtpcBindingScope, validate_rtpc_bindings};
use super::{DiagnosticCode, EntityType, ValidationReport};

pub(super) struct BusFilterContext<'a> {
    pub(super) entity_type: EntityType,
    pub(super) entity_id: &'a str,
    pub(super) filter_path: &'a str,
    pub(super) subject: &'a str,
    pub(super) code: DiagnosticCode,
}

pub(super) fn validate_buses(project: &StudioProject, report: &mut ValidationReport) {
    if project.buses.is_empty() {
        report.push_error(
            DiagnosticCode::NoBusesDefined,
            EntityType::Project,
            "project",
            "buses",
            "No buses defined in project. At least one bus is required.",
        );
        return;
    }

    for (bus_id, bus) in &project.buses {
        validate_bus_entry(project, bus_id, bus, report);
    }

    detect_bus_send_cycles(project, report);
}

fn validate_bus_entry(
    project: &StudioProject,
    bus_id: &str,
    bus: &BusConfig,
    report: &mut ValidationReport,
) {
    if bus_id.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Bus,
            bus_id,
            "buses",
            "Bus identifier must not be empty.",
        );
    }

    match bus.gain {
        None => report.push_error(
            DiagnosticCode::MissingBusGain,
            EntityType::Bus,
            bus_id,
            format!("buses.{bus_id}.gain"),
            format!("Bus '{bus_id}' is missing explicit numeric gain."),
        ),
        Some(gain) if !gain.is_finite() || gain < 0.0 => report.push_error(
            DiagnosticCode::InvalidBusGain,
            EntityType::Bus,
            bus_id,
            format!("buses.{bus_id}.gain"),
            format!("Bus '{bus_id}' has invalid gain {gain}: expected finite number >= 0.0."),
        ),
        Some(_) => {}
    }

    if let Some(ref filter) = bus.filter {
        validate_bus_filter(
            filter,
            &BusFilterContext {
                entity_type: EntityType::Bus,
                entity_id: bus_id,
                filter_path: &format!("buses.{bus_id}.filter"),
                subject: &format!("Bus '{bus_id}'"),
                code: DiagnosticCode::InvalidBusFilter,
            },
            report,
        );
    }

    validate_bus_sends(project, bus_id, bus, report);

    validate_rtpc_bindings(
        project,
        &RtpcBindingScope {
            entity_type: EntityType::Bus,
            entity_id: bus_id,
            rtpc_path_prefix: &format!("buses.{bus_id}.rtpc"),
            owning_bus_id: Some(bus_id),
        },
        &bus.rtpc,
        report,
    );
    validate_bus_rtpc_quirks(project, bus_id, bus, report);
}

fn validate_bus_sends(
    project: &StudioProject,
    bus_id: &str,
    bus: &BusConfig,
    report: &mut ValidationReport,
) {
    for (target_bus, send_gain) in &bus.sends {
        let field_path = format!("buses.{bus_id}.sends.{target_bus}");
        if !send_gain.is_finite() || *send_gain < 0.0 {
            report.push_error(
                DiagnosticCode::InvalidSendGain,
                EntityType::Bus,
                bus_id,
                &field_path,
                format!(
                    "Bus '{bus_id}' send to '{target_bus}' has invalid gain {send_gain}: expected finite number >= 0.0."
                ),
            );
        }

        if target_bus == bus_id {
            report.push_error(
                DiagnosticCode::SelfBusSend,
                EntityType::Bus,
                bus_id,
                &field_path,
                format!("Bus '{bus_id}' sends to itself (feedback loop)."),
            );
        } else if !project.buses.contains_key(target_bus) {
            report.push_error(
                DiagnosticCode::UnknownBusReference,
                EntityType::Bus,
                bus_id,
                &field_path,
                format!("Bus '{bus_id}' sends to unknown bus '{target_bus}'."),
            );
        }
    }
}

fn validate_bus_rtpc_quirks(
    project: &StudioProject,
    bus_id: &str,
    bus: &BusConfig,
    report: &mut ValidationReport,
) {
    for (target, binding) in &bus.rtpc {
        let binding_path = format!("buses.{bus_id}.rtpc.{}", target.as_str());
        match target {
            RtpcTargetProperty::Pan | RtpcTargetProperty::Pitch => {
                report.push_warning(
                    DiagnosticCode::BusRtpcNoopTargetQuirk,
                    EntityType::Bus,
                    bus_id,
                    binding_path,
                    format!(
                        "Bus '{bus_id}' binds rtpc.{}; on buses this target is a no-op in SceneGrid Console 0.4.0 (5792402d).",
                        target.as_str()
                    ),
                );
            }
            RtpcTargetProperty::SendLevel => {
                if let Some(ref target_bus) = binding.send_target_bus
                    && !target_bus.trim().is_empty()
                    && target_bus != bus_id
                    && project.buses.contains_key(target_bus)
                    && !bus
                        .sends
                        .get(target_bus)
                        .is_some_and(|g| g.is_finite() && *g > 0.0)
                {
                    report.push_warning(
                        DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk,
                        EntityType::Bus,
                        bus_id,
                        binding_path,
                        format!(
                            "Bus '{bus_id}' binds rtpc.sendLevel targeting '{target_bus}', which has no non-zero static send on '{bus_id}'; SceneGrid Console 0.4.0 (5792402d) only modulates existing non-zero sends."
                        ),
                    );
                }
            }
            RtpcTargetProperty::Gain | RtpcTargetProperty::FilterFrequency => {}
        }
    }
}

pub(super) fn validate_bus_filter(
    filter: &BusFilterConfig,
    ctx: &BusFilterContext<'_>,
    report: &mut ValidationReport,
) {
    match filter {
        BusFilterConfig::Biquad { frequency, q, .. } => {
            if !frequency.is_finite() || *frequency <= 0.0 {
                report.push_error(
                    ctx.code,
                    ctx.entity_type,
                    ctx.entity_id,
                    format!("{}.frequency", ctx.filter_path),
                    format!(
                        "{} filter frequency must be a finite number > 0.0, got {frequency}.",
                        ctx.subject
                    ),
                );
            }
            if let Some(q_val) = q
                && (!q_val.is_finite() || *q_val <= 0.0)
            {
                report.push_error(
                    ctx.code,
                    ctx.entity_type,
                    ctx.entity_id,
                    format!("{}.Q", ctx.filter_path),
                    format!(
                        "{} filter Q must be a finite number > 0.0, got {q_val}.",
                        ctx.subject
                    ),
                );
            }
        }
        BusFilterConfig::Reverb {
            reverb_time,
            reverb_decay,
        } => {
            if let Some(time) = reverb_time
                && (!time.is_finite() || *time <= 0.0)
            {
                report.push_error(
                    ctx.code,
                    ctx.entity_type,
                    ctx.entity_id,
                    format!("{}.reverbTime", ctx.filter_path),
                    format!(
                        "{} filter reverbTime must be a finite number > 0.0, got {time}.",
                        ctx.subject
                    ),
                );
            }
            if let Some(decay) = reverb_decay
                && (!decay.is_finite() || *decay <= 0.0)
            {
                report.push_error(
                    ctx.code,
                    ctx.entity_type,
                    ctx.entity_id,
                    format!("{}.reverbDecay", ctx.filter_path),
                    format!(
                        "{} filter reverbDecay must be a finite number > 0.0, got {decay}.",
                        ctx.subject
                    ),
                );
            }
        }
    }
}

/// Mirrors Console `GhostDuckingRule` (Section 10.2): warns when a sound with `ducking`
/// routes to a bus whose resolved `logicalGain == 0.0` in any snapshot.
pub(super) fn validate_ghost_ducking(project: &StudioProject, report: &mut ValidationReport) {
    if project.snapshots.is_empty() || project.sounds.is_empty() || project.buses.is_empty() {
        return;
    }

    for (sound_id, sound) in &project.sounds {
        if !matches!(
            sound.kind,
            SoundKind::Leaf | SoundKind::Container | SoundKind::Layered | SoundKind::Switch
        ) {
            continue;
        }
        let Some(ref ducking) = sound.ducking else {
            continue;
        };
        let Some(bus_id) = sound.effective_bus_id() else {
            continue;
        };
        let Some(parent_bus) = project.buses.get(bus_id) else {
            continue;
        };

        let targets_str = ducking
            .target
            .as_ref()
            .map_or_default(|t| t.as_slice().join(", "));

        for (snapshot_id, snapshot) in &project.snapshots {
            let logical_gain = snapshot
                .buses
                .get(bus_id)
                .and_then(|b| b.gain)
                .or(parent_bus.gain)
                .unwrap_or(1.0);

            if logical_gain == 0.0 {
                report.push_warning(
                    DiagnosticCode::GhostDuckingRisk,
                    EntityType::Sound,
                    sound_id,
                    format!("sounds.{sound_id}.ducking"),
                    format!(
                        "Ghost Ducking Risk: Sound '{sound_id}' on bus '{bus_id}' triggers ducking on [{targets_str}]. However, bus '{bus_id}' has a logical gain of 0 in snapshot '{snapshot_id}'. This will cause silent ducking."
                    ),
                );
            }
        }
    }
}
