//! Directed-graph cycle detectors for bus sends, snapshots, composite sounds, and events.

use std::collections::{BTreeMap, BTreeSet};

use crate::scenegrid::model::{
    EventActionKind, SnapshotConfig, SnapshotSendOverride, SoundKind, StudioProject,
};

use super::{DiagnosticCode, EntityType, ValidationReport};

pub(super) fn detect_bus_send_cycles(project: &StudioProject, report: &mut ValidationReport) {
    let mut visited = BTreeSet::<&str>::new();
    let mut visiting = BTreeSet::<&str>::new();
    let mut path = Vec::<&str>::new();

    fn dfs<'a>(
        bus_id: &'a str,
        project: &'a StudioProject,
        visited: &mut BTreeSet<&'a str>,
        visiting: &mut BTreeSet<&'a str>,
        path: &mut Vec<&'a str>,
        report: &mut ValidationReport,
    ) {
        if visiting.contains(bus_id) {
            if let Some(cycle_start) = path.iter().position(|id| *id == bus_id) {
                let mut cycle: Vec<&str> = path[cycle_start..].to_vec();
                cycle.push(bus_id);
                let origin_bus = path.last().copied().unwrap_or(bus_id);
                report.push_error(
                    DiagnosticCode::CyclicBusSend,
                    EntityType::Bus,
                    origin_bus,
                    format!("buses.{origin_bus}.sends.{bus_id}"),
                    format!(
                        "Audio routing loop detected in bus sends: {}.",
                        cycle.join(" -> ")
                    ),
                );
            }
            return;
        }

        if visited.contains(bus_id) {
            return;
        }

        visiting.insert(bus_id);
        path.push(bus_id);

        if let Some(bus) = project.buses.get(bus_id) {
            for target_bus in bus.sends.keys() {
                if target_bus != bus_id && project.buses.contains_key(target_bus) {
                    dfs(target_bus, project, visited, visiting, path, report);
                }
            }
        }

        path.pop();
        visiting.remove(bus_id);
        visited.insert(bus_id);
    }

    for bus_id in project.buses.keys() {
        if !visited.contains(bus_id.as_str()) {
            dfs(
                bus_id.as_str(),
                project,
                &mut visited,
                &mut visiting,
                &mut path,
                report,
            );
        }
    }
}

pub(super) fn detect_composite_sound_cycles(
    project: &StudioProject,
    report: &mut ValidationReport,
) {
    let adjacency = build_composite_sound_adjacency(project, report);
    let mut visited = BTreeSet::<&str>::new();
    let mut visiting = BTreeSet::<&str>::new();
    let mut path = Vec::<&str>::new();

    fn dfs<'a>(
        sound_id: &'a str,
        adjacency: &BTreeMap<&'a str, BTreeMap<&'a str, String>>,
        visited: &mut BTreeSet<&'a str>,
        visiting: &mut BTreeSet<&'a str>,
        path: &mut Vec<&'a str>,
        report: &mut ValidationReport,
    ) {
        if visiting.contains(sound_id) {
            if let Some(cycle_start) = path.iter().position(|id| *id == sound_id) {
                let mut cycle: Vec<&str> = path[cycle_start..].to_vec();
                cycle.push(sound_id);
                let origin_sound = path.last().copied().unwrap_or(sound_id);
                let field_path = adjacency
                    .get(origin_sound)
                    .and_then(|targets| targets.get(sound_id))
                    .cloned()
                    .unwrap_or_else(|| format!("sounds.{origin_sound}"));
                report.push_error(
                    DiagnosticCode::CyclicSoundReference,
                    EntityType::Sound,
                    origin_sound,
                    field_path,
                    format!(
                        "Composite sound cycle detected across composite references: {}.",
                        cycle.join(" -> ")
                    ),
                );
            }
            return;
        }

        if visited.contains(sound_id) {
            return;
        }

        visiting.insert(sound_id);
        path.push(sound_id);

        if let Some(targets) = adjacency.get(sound_id) {
            for target_sound in targets.keys() {
                dfs(target_sound, adjacency, visited, visiting, path, report);
            }
        }

        path.pop();
        visiting.remove(sound_id);
        visited.insert(sound_id);
    }

    for sound_id in adjacency.keys() {
        if !visited.contains(sound_id) {
            dfs(
                sound_id,
                &adjacency,
                &mut visited,
                &mut visiting,
                &mut path,
                report,
            );
        }
    }
}

fn build_composite_sound_adjacency<'a>(
    project: &'a StudioProject,
    report: &mut ValidationReport,
) -> BTreeMap<&'a str, BTreeMap<&'a str, String>> {
    let mut adjacency = BTreeMap::<&'a str, BTreeMap<&'a str, String>>::new();

    for (sound_id, sound) in &project.sounds {
        let mut record_edge = |target: &str, field_path: String| {
            if target == sound_id {
                report.push_error(
                    DiagnosticCode::CyclicSoundReference,
                    EntityType::Sound,
                    sound_id,
                    field_path,
                    format!("Composite sound '{sound_id}' cannot reference itself."),
                );
            } else if let Some((existing_target, _)) = project.sounds.get_key_value(target) {
                adjacency
                    .entry(sound_id.as_str())
                    .or_default()
                    .entry(existing_target.as_str())
                    .or_insert(field_path);
            }
        };

        match sound.kind {
            SoundKind::Container => {
                if let Some(ref container) = sound.container {
                    for (idx, item) in container.sources.iter().enumerate() {
                        record_edge(
                            item.sound_id(),
                            format!("sounds.{sound_id}.container.sources[{idx}]"),
                        );
                    }
                }
            }
            SoundKind::Switch => {
                if let Some(ref switch) = sound.switch {
                    for (state_key, target) in &switch.switches {
                        record_edge(
                            target.as_str(),
                            format!("sounds.{sound_id}.switch.switches.{state_key}"),
                        );
                    }
                    if let Some(ref default_id) = switch.default_switch {
                        record_edge(
                            default_id.as_str(),
                            format!("sounds.{sound_id}.switch.default_switch"),
                        );
                    }
                }
            }
            SoundKind::Scatterer => {
                if let Some(ref scatterer) = sound.scatterer {
                    for (idx, item) in scatterer.sources.iter().enumerate() {
                        record_edge(
                            item.sound_id(),
                            format!("sounds.{sound_id}.scatterer.sources[{idx}]"),
                        );
                    }
                }
            }
            SoundKind::Layered => {
                if let Some(ref layered) = sound.layered {
                    for (idx, layer) in layered.layers.iter().enumerate() {
                        record_edge(
                            layer.src.as_str(),
                            format!("sounds.{sound_id}.layered.layers[{idx}].src"),
                        );
                    }
                }
            }
            SoundKind::Leaf | SoundKind::SmartLoop => {}
        }
    }

    adjacency
}

struct SnapshotCycleCtx<'a> {
    snapshot_id: &'a str,
    effective: BTreeMap<&'a str, BTreeSet<&'a str>>,
    introduced_edges: BTreeSet<(&'a str, &'a str)>,
    visited: BTreeSet<&'a str>,
    visiting: BTreeSet<&'a str>,
    path: Vec<&'a str>,
}

/// Checks the effective base-bus + snapshot send graph for routing cycles introduced by this snapshot
/// (closing the Section 10.2 gap where `SnapshotsRule` and `RoutingCyclesRule` inspect base sends only).
pub(super) fn detect_snapshot_send_cycles(
    project: &StudioProject,
    snapshot_id: &str,
    snapshot: &SnapshotConfig,
    report: &mut ValidationReport,
) {
    if snapshot.buses.values().all(|b| {
        !b.sends
            .values()
            .any(|send| matches!(send, SnapshotSendOverride::Set(_)))
    }) {
        return;
    }

    let (effective, introduced_edges) = build_snapshot_effective_graph(project, snapshot);
    if introduced_edges.is_empty() {
        return;
    }

    let mut ctx = SnapshotCycleCtx {
        snapshot_id,
        effective,
        introduced_edges,
        visited: BTreeSet::new(),
        visiting: BTreeSet::new(),
        path: Vec::new(),
    };

    for bus_id in project.buses.keys() {
        if !ctx.visited.contains(bus_id.as_str()) {
            snapshot_cycle_dfs(bus_id.as_str(), &mut ctx, report);
        }
    }
}

#[expect(
    clippy::type_complexity,
    reason = "private graph builder returns adjacency map and introduced-edge set together"
)]
fn build_snapshot_effective_graph<'a>(
    project: &'a StudioProject,
    snapshot: &'a SnapshotConfig,
) -> (
    BTreeMap<&'a str, BTreeSet<&'a str>>,
    BTreeSet<(&'a str, &'a str)>,
) {
    let mut effective = BTreeMap::<&str, BTreeSet<&str>>::new();
    for (bus_id, bus) in &project.buses {
        let targets = effective.entry(bus_id.as_str()).or_default();
        for target_bus in bus.sends.keys() {
            if target_bus != bus_id && project.buses.contains_key(target_bus) {
                targets.insert(target_bus.as_str());
            }
        }
    }

    let mut introduced_edges = BTreeSet::<(&str, &str)>::new();
    for (bus_id, bus_state) in &snapshot.buses {
        let Some(base_bus) = project.buses.get(bus_id) else {
            continue;
        };
        let targets = effective.entry(bus_id.as_str()).or_default();
        for (target_bus, send_override) in &bus_state.sends {
            if target_bus == bus_id || !project.buses.contains_key(target_bus) {
                continue;
            }
            match send_override {
                SnapshotSendOverride::Remove => {
                    targets.remove(target_bus.as_str());
                }
                SnapshotSendOverride::Set(_) => {
                    targets.insert(target_bus.as_str());
                    if !base_bus.sends.contains_key(target_bus) {
                        introduced_edges.insert((bus_id.as_str(), target_bus.as_str()));
                    }
                }
            }
        }
    }

    (effective, introduced_edges)
}

fn snapshot_cycle_dfs<'a>(
    bus_id: &'a str,
    ctx: &mut SnapshotCycleCtx<'a>,
    report: &mut ValidationReport,
) {
    if ctx.visiting.contains(bus_id) {
        if let Some(cycle_start) = ctx.path.iter().position(|id| *id == bus_id) {
            let mut cycle: Vec<&str> = ctx.path[cycle_start..].to_vec();
            cycle.push(bus_id);
            if let Some(&[origin, target]) = cycle
                .array_windows::<2>()
                .find(|[u, v]| ctx.introduced_edges.contains(&(*u, *v)))
            {
                report.push_error(
                    DiagnosticCode::CyclicBusSend,
                    EntityType::Snapshot,
                    ctx.snapshot_id,
                    format!(
                        "snapshots.{}.buses.{origin}.sends.{target}",
                        ctx.snapshot_id
                    ),
                    format!(
                        "Audio routing loop detected in snapshot '{}' effective sends: {}.",
                        ctx.snapshot_id,
                        cycle.join(" -> ")
                    ),
                );
            }
        }
        return;
    }

    if ctx.visited.contains(bus_id) {
        return;
    }

    ctx.visiting.insert(bus_id);
    ctx.path.push(bus_id);

    if let Some(targets) = ctx.effective.get(bus_id).cloned() {
        for target_bus in targets {
            snapshot_cycle_dfs(target_bus, ctx, report);
        }
    }

    ctx.path.pop();
    ctx.visiting.remove(bus_id);
    ctx.visited.insert(bus_id);
}

pub(super) fn detect_event_trigger_cycles(project: &StudioProject, report: &mut ValidationReport) {
    let mut adjacency = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
    for (event_id, event) in &project.events {
        let edges = adjacency.entry(event_id.as_str()).or_default();
        for (idx, action) in event.actions.iter().enumerate() {
            if let EventActionKind::TriggerEvent { target } = &action.kind
                && target != event_id
                && project.events.contains_key(target)
            {
                edges.entry(target.as_str()).or_insert(idx);
            }
        }
    }

    let mut visited = BTreeSet::<&str>::new();
    let mut visiting = BTreeSet::<&str>::new();
    let mut path = Vec::<&str>::new();

    fn dfs<'a>(
        event_id: &'a str,
        adjacency: &BTreeMap<&'a str, BTreeMap<&'a str, usize>>,
        visited: &mut BTreeSet<&'a str>,
        visiting: &mut BTreeSet<&'a str>,
        path: &mut Vec<&'a str>,
        report: &mut ValidationReport,
    ) {
        if visiting.contains(event_id) {
            if let Some(cycle_start) = path.iter().position(|id| *id == event_id) {
                let mut cycle: Vec<&str> = path[cycle_start..].to_vec();
                cycle.push(event_id);
                let origin_event = path.last().copied().unwrap_or(event_id);
                let action_idx = adjacency
                    .get(origin_event)
                    .and_then(|targets| targets.get(event_id))
                    .copied()
                    .unwrap_or(0);
                report.push_error(
                    DiagnosticCode::CyclicEventTrigger,
                    EntityType::Event,
                    origin_event,
                    format!("events.{origin_event}.actions[{action_idx}].target"),
                    format!(
                        "Event trigger cycle detected across trigger_event actions: {}.",
                        cycle.join(" -> ")
                    ),
                );
            }
            return;
        }

        if visited.contains(event_id) {
            return;
        }

        visiting.insert(event_id);
        path.push(event_id);

        if let Some(targets) = adjacency.get(event_id) {
            for target_event in targets.keys() {
                dfs(target_event, adjacency, visited, visiting, path, report);
            }
        }

        path.pop();
        visiting.remove(event_id);
        visited.insert(event_id);
    }

    for event_id in project.events.keys() {
        if !visited.contains(event_id.as_str()) {
            dfs(
                event_id.as_str(),
                &adjacency,
                &mut visited,
                &mut visiting,
                &mut path,
                report,
            );
        }
    }
}
