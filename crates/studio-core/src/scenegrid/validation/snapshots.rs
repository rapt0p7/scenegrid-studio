//! Snapshot bus override, filter, send, and RTPC quirk validators.

use crate::scenegrid::model::{
    RtpcTargetProperty, SnapshotBusConfig, SnapshotConfig, SnapshotFilterOverride,
    SnapshotSendOverride, StudioProject,
};

use super::buses::{BusFilterContext, validate_bus_filter};
use super::cycles::detect_snapshot_send_cycles;
use super::helpers::MAX_SNAPSHOT_SEND_MULTIPLIER;
use super::rtpc::{RtpcBindingScope, validate_rtpc_bindings};
use super::{DiagnosticCode, EntityType, ValidationReport};

pub(super) fn validate_snapshots(project: &StudioProject, report: &mut ValidationReport) {
    for (snapshot_id, snapshot) in &project.snapshots {
        validate_snapshot_entry(project, snapshot_id, snapshot, report);
    }
}

fn validate_snapshot_entry(
    project: &StudioProject,
    snapshot_id: &str,
    snapshot: &SnapshotConfig,
    report: &mut ValidationReport,
) {
    if snapshot_id.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Snapshot,
            snapshot_id,
            "snapshots",
            "Snapshot identifier must not be empty.",
        );
    }

    for (bus_id, bus_state) in &snapshot.buses {
        validate_snapshot_bus_override(project, snapshot_id, bus_id, bus_state, report);
    }

    detect_snapshot_send_cycles(project, snapshot_id, snapshot, report);
}

fn validate_snapshot_bus_override(
    project: &StudioProject,
    snapshot_id: &str,
    bus_id: &str,
    bus_state: &SnapshotBusConfig,
    report: &mut ValidationReport,
) {
    let bus_field = format!("snapshots.{snapshot_id}.buses.{bus_id}");
    if !project.buses.contains_key(bus_id) {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Snapshot,
            snapshot_id,
            &bus_field,
            format!("Snapshot '{snapshot_id}' references unknown bus '{bus_id}'."),
        );
    }

    match bus_state.gain {
        None => report.push_error(
            DiagnosticCode::MissingSnapshotBusGain,
            EntityType::Snapshot,
            snapshot_id,
            format!("{bus_field}.gain"),
            format!("Snapshot '{snapshot_id}' bus '{bus_id}' is missing numeric gain."),
        ),
        Some(gain) if !gain.is_finite() || gain < 0.0 => report.push_error(
            DiagnosticCode::InvalidSnapshotBusGain,
            EntityType::Snapshot,
            snapshot_id,
            format!("{bus_field}.gain"),
            format!(
                "Snapshot '{snapshot_id}' bus '{bus_id}' has invalid gain {gain}: expected finite number >= 0.0."
            ),
        ),
        Some(_) => {}
    }

    if let SnapshotFilterOverride::Set(ref filter) = bus_state.filter {
        validate_bus_filter(
            filter,
            &BusFilterContext {
                entity_type: EntityType::Snapshot,
                entity_id: snapshot_id,
                filter_path: &format!("{bus_field}.filter"),
                subject: &format!("Snapshot '{snapshot_id}' bus '{bus_id}'"),
                code: DiagnosticCode::InvalidSnapshotBusFilter,
            },
            report,
        );
    }

    validate_snapshot_bus_sends(project, snapshot_id, bus_id, &bus_field, bus_state, report);

    validate_rtpc_bindings(
        project,
        &RtpcBindingScope {
            entity_type: EntityType::Snapshot,
            entity_id: snapshot_id,
            rtpc_path_prefix: &format!("{bus_field}.rtpc"),
            owning_bus_id: Some(bus_id),
        },
        &bus_state.rtpc,
        report,
    );
    validate_snapshot_rtpc_quirks(project, snapshot_id, bus_id, &bus_field, bus_state, report);
}

fn validate_snapshot_bus_sends(
    project: &StudioProject,
    snapshot_id: &str,
    bus_id: &str,
    bus_field: &str,
    bus_state: &SnapshotBusConfig,
    report: &mut ValidationReport,
) {
    for (target_bus, send_override) in &bus_state.sends {
        let send_field = format!("{bus_field}.sends.{target_bus}");
        // Section 10.2: MixerStateResolver.resolveSends() clamps numeric send levels to [0, 4].
        if let SnapshotSendOverride::Set(multiplier) = send_override
            && (!multiplier.is_finite()
                || !(0.0..=MAX_SNAPSHOT_SEND_MULTIPLIER).contains(multiplier))
        {
            report.push_error(
                DiagnosticCode::InvalidSnapshotSendGain,
                EntityType::Snapshot,
                snapshot_id,
                &send_field,
                format!(
                    "Snapshot '{snapshot_id}' bus '{bus_id}' send to '{target_bus}' has invalid multiplier {multiplier}: expected finite number in 0.0..={MAX_SNAPSHOT_SEND_MULTIPLIER}."
                ),
            );
        }

        // Section 10.2: SnapshotsRule requires every targetBus (numeric or null) to exist in buses,
        // and Studio defensively rejects snapshot self-sends (feedback loops).
        if !project.buses.contains_key(target_bus) {
            report.push_error(
                DiagnosticCode::UnknownBusReference,
                EntityType::Snapshot,
                snapshot_id,
                &send_field,
                format!(
                    "Snapshot '{snapshot_id}' bus '{bus_id}' sends to unknown bus '{target_bus}'."
                ),
            );
        } else if target_bus == bus_id {
            report.push_error(
                DiagnosticCode::SelfBusSend,
                EntityType::Snapshot,
                snapshot_id,
                &send_field,
                format!("Snapshot '{snapshot_id}' bus '{bus_id}' sends to itself (feedback loop)."),
            );
        }
    }
}

fn validate_snapshot_rtpc_quirks(
    project: &StudioProject,
    snapshot_id: &str,
    bus_id: &str,
    bus_field: &str,
    bus_state: &SnapshotBusConfig,
    report: &mut ValidationReport,
) {
    for (target, binding) in &bus_state.rtpc {
        let binding_path = format!("{bus_field}.rtpc.{}", target.as_str());
        match target {
            RtpcTargetProperty::Pan | RtpcTargetProperty::Pitch => {
                report.push_warning(
                    DiagnosticCode::BusRtpcNoopTargetQuirk,
                    EntityType::Snapshot,
                    snapshot_id,
                    binding_path,
                    format!(
                        "Snapshot '{snapshot_id}' bus '{bus_id}' binds rtpc.{}; on buses this target is a no-op in SceneGrid Console 0.4.0 (5792402d).",
                        target.as_str()
                    ),
                );
            }
            RtpcTargetProperty::SendLevel => {
                check_snapshot_send_level_quirk(
                    project,
                    snapshot_id,
                    bus_id,
                    bus_state,
                    &binding_path,
                    binding.send_target_bus.as_deref(),
                    report,
                );
            }
            RtpcTargetProperty::Gain | RtpcTargetProperty::FilterFrequency => {}
        }
    }
}

fn check_snapshot_send_level_quirk(
    project: &StudioProject,
    snapshot_id: &str,
    bus_id: &str,
    bus_state: &SnapshotBusConfig,
    binding_path: &str,
    send_target_bus: Option<&str>,
    report: &mut ValidationReport,
) {
    let Some(target_bus) = send_target_bus else {
        return;
    };
    if target_bus.trim().is_empty()
        || target_bus == bus_id
        || !project.buses.contains_key(target_bus)
    {
        return;
    }

    let has_effective_send = match bus_state.sends.get(target_bus) {
        Some(SnapshotSendOverride::Set(g)) => g.is_finite() && *g > 0.0,
        Some(SnapshotSendOverride::Remove) => false,
        None => project
            .buses
            .get(bus_id)
            .and_then(|b| b.sends.get(target_bus))
            .is_some_and(|g| g.is_finite() && *g > 0.0),
    };
    if !has_effective_send {
        report.push_warning(
            DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk,
            EntityType::Snapshot,
            snapshot_id,
            binding_path,
            format!(
                "Snapshot '{snapshot_id}' bus '{bus_id}' binds rtpc.sendLevel targeting '{target_bus}', which has no effective non-zero send; SceneGrid Console 0.4.0 (5792402d) only modulates existing non-zero sends."
            ),
        );
    }
}
