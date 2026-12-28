//! Safe rename operations for buses and sounds.

use crate::operations::{OperationError, RenameEntityOutcome};
use crate::scenegrid::model::{
    BankConfig, ContainerConfig, DuckingTarget, EventAction, EventActionKind, LayeredConfig,
    MusicTransitionEdge, ScattererConfig, SoundConfig, SoundDuckingConfig, SoundKind,
    StudioProject, SwitchConfig,
};
use crate::scenegrid::validation::EntityType;

use crate::core::StudioCore;

use super::{noop_rename_outcome, refactor_rtpc_send_target_bus, validate_rename_ids};

impl StudioCore {
    /// Atomically renames a bus and updates every bus send, sound, ducking, and snapshot reference.
    pub fn rename_bus(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::Bus, old_id, new_id)?;
        if !project.buses.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Bus,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::Bus, old_id));
        }
        if project.buses.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Bus,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename bus '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let Some(bus) = project.buses.remove(old_id) else {
                return Err(OperationError::EntityNotFound {
                    entity_type: EntityType::Bus,
                    id: old_id.to_string(),
                });
            };
            project.buses.insert(new_id.to_string(), bus);

            let mut updated_locations = Vec::new();
            rewrite_bus_refs_in_buses(project, old_id, new_id, &mut updated_locations);
            rewrite_bus_refs_in_sounds(project, old_id, new_id, &mut updated_locations);
            rewrite_bus_refs_in_snapshots(project, old_id, new_id, &mut updated_locations);

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Bus,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Atomically renames a sound and updates every tail, bank membership, and event action reference.
    pub fn rename_sound(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::Sound, old_id, new_id)?;
        if !project.sounds.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Sound,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::Sound, old_id));
        }
        if project.sounds.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Sound,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename sound '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let Some(mut sound) = project.sounds.remove(old_id) else {
                return Err(OperationError::EntityNotFound {
                    entity_type: EntityType::Sound,
                    id: old_id.to_string(),
                });
            };
            if sound.kind.owns_wav_asset() {
                sound.explicit_stem_mapping = sound.asset_stem != new_id;
            }
            project.sounds.insert(new_id.to_string(), sound);

            let mut updated_locations = Vec::new();
            rewrite_sound_refs_in_sounds(project, old_id, new_id, &mut updated_locations);
            rewrite_sound_refs_in_banks(project, old_id, new_id, &mut updated_locations);
            rewrite_sound_refs_in_events(project, old_id, new_id, &mut updated_locations);
            rewrite_sound_refs_in_music_fsm(project, old_id, new_id, &mut updated_locations);

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Sound,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }
}

fn rewrite_bus_refs_in_buses(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (bus_id, bus) in &mut project.buses {
        if let Some(send_gain) = bus.sends.remove(old_id) {
            bus.sends.insert(new_id.to_string(), send_gain);
            updated_locations.push(format!("buses.{bus_id}.sends.{new_id}"));
        }
        refactor_rtpc_send_target_bus(
            &mut bus.rtpc,
            &format!("buses.{bus_id}.rtpc"),
            old_id,
            new_id,
            updated_locations,
        );
    }
}

fn rewrite_bus_refs_in_sounds(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (sound_id, sound) in &mut project.sounds {
        if sound.kind != SoundKind::Scatterer && sound.bus_id == old_id {
            sound.bus_id = new_id.to_string();
            updated_locations.push(format!("sounds.{sound_id}.bus_id"));
        }
        if let Some(ducking) = sound.ducking.as_mut() {
            rewrite_ducking_target_bus(sound_id, ducking, old_id, new_id, updated_locations);
        }
        refactor_rtpc_send_target_bus(
            &mut sound.rtpc,
            &format!("sounds.{sound_id}.rtpc"),
            old_id,
            new_id,
            updated_locations,
        );
    }
}

fn rewrite_ducking_target_bus(
    sound_id: &str,
    ducking: &mut SoundDuckingConfig,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    let Some(target) = ducking.target.as_mut() else {
        return;
    };
    match target {
        DuckingTarget::Single(bus_ref) if bus_ref == old_id => {
            *bus_ref = new_id.to_string();
            updated_locations.push(format!("sounds.{sound_id}.ducking.target"));
        }
        DuckingTarget::Single(_) => {}
        DuckingTarget::Multiple(bus_refs) => {
            for (idx, bus_ref) in bus_refs.iter_mut().enumerate() {
                if bus_ref == old_id {
                    *bus_ref = new_id.to_string();
                    updated_locations.push(format!("sounds.{sound_id}.ducking.target[{idx}]"));
                }
            }
        }
    }
}

fn rewrite_bus_refs_in_snapshots(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (snapshot_id, snapshot) in &mut project.snapshots {
        if let Some(bus_override) = snapshot.buses.remove(old_id) {
            snapshot.buses.insert(new_id.to_string(), bus_override);
            updated_locations.push(format!("snapshots.{snapshot_id}.buses.{new_id}"));
        }
        for (bus_id, bus_override) in &mut snapshot.buses {
            if let Some(send_override) = bus_override.sends.remove(old_id) {
                bus_override.sends.insert(new_id.to_string(), send_override);
                updated_locations.push(format!(
                    "snapshots.{snapshot_id}.buses.{bus_id}.sends.{new_id}"
                ));
            }
            refactor_rtpc_send_target_bus(
                &mut bus_override.rtpc,
                &format!("snapshots.{snapshot_id}.buses.{bus_id}.rtpc"),
                old_id,
                new_id,
                updated_locations,
            );
        }
    }
}

fn rewrite_sound_refs_in_sounds(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (sound_id, sound) in &mut project.sounds {
        rewrite_single_sound_refs(sound_id, sound, old_id, new_id, updated_locations);
    }
}

fn rewrite_single_sound_refs(
    sound_id: &str,
    sound: &mut SoundConfig,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    if sound.tail.as_deref() == Some(old_id) {
        sound.tail = Some(new_id.to_string());
        updated_locations.push(format!("sounds.{sound_id}.tail"));
    }
    if let Some(container) = sound.container.as_mut() {
        rewrite_container_sound_refs(sound_id, container, old_id, new_id, updated_locations);
    }
    if let Some(layered) = sound.layered.as_mut() {
        rewrite_layered_sound_refs(sound_id, layered, old_id, new_id, updated_locations);
    }
    if let Some(switch) = sound.switch.as_mut() {
        rewrite_switch_sound_refs(sound_id, switch, old_id, new_id, updated_locations);
    }
    if let Some(scatterer) = sound.scatterer.as_mut() {
        rewrite_scatterer_sound_refs(sound_id, scatterer, old_id, new_id, updated_locations);
    }
}

fn rewrite_container_sound_refs(
    sound_id: &str,
    container: &mut ContainerConfig,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (idx, item) in container.sources.iter_mut().enumerate() {
        if item.sound_id() == old_id {
            *item.sound_id_mut() = new_id.to_string();
            updated_locations.push(format!("sounds.{sound_id}.container.sources[{idx}]"));
        }
    }
}

fn rewrite_layered_sound_refs(
    sound_id: &str,
    layered: &mut LayeredConfig,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (idx, layer) in layered.layers.iter_mut().enumerate() {
        if layer.src == old_id {
            layer.src = new_id.to_string();
            updated_locations.push(format!("sounds.{sound_id}.layered.layers[{idx}].src"));
        }
    }
}

fn rewrite_switch_sound_refs(
    sound_id: &str,
    switch: &mut SwitchConfig,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (state_key, target) in &mut switch.switches {
        if target == old_id {
            *target = new_id.to_string();
            updated_locations.push(format!("sounds.{sound_id}.switch.switches.{state_key}"));
        }
    }
    if switch.default_switch.as_deref() == Some(old_id) {
        switch.default_switch = Some(new_id.to_string());
        updated_locations.push(format!("sounds.{sound_id}.switch.default_switch"));
    }
}

fn rewrite_scatterer_sound_refs(
    sound_id: &str,
    scatterer: &mut ScattererConfig,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (idx, item) in scatterer.sources.iter_mut().enumerate() {
        if item.sound_id() == old_id {
            *item.sound_id_mut() = new_id.to_string();
            updated_locations.push(format!("sounds.{sound_id}.scatterer.sources[{idx}]"));
        }
    }
    if let Some(sync) = scatterer.sync.as_mut()
        && sync.reference_track_id == old_id
    {
        sync.reference_track_id = new_id.to_string();
        updated_locations.push(format!("sounds.{sound_id}.scatterer.sync.referenceTrackId"));
    }
}

fn rewrite_sound_refs_in_banks(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (bank_id, bank) in &mut project.banks {
        rewrite_bank_sound_list(bank_id, bank, old_id, new_id, updated_locations);
    }
}

fn rewrite_bank_sound_list(
    bank_id: &str,
    bank: &mut BankConfig,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    if !bank.sounds.iter().any(|s| s == old_id) {
        return;
    }
    let mut rebuilt = Vec::with_capacity(bank.sounds.len());
    let mut saw_new_id = false;
    for (idx, entry) in bank.sounds.iter().enumerate() {
        if entry == old_id {
            updated_locations.push(format!("banks.{bank_id}.sounds[{idx}]"));
            if !saw_new_id {
                rebuilt.push(new_id.to_string());
                saw_new_id = true;
            }
        } else if entry == new_id {
            if !saw_new_id {
                rebuilt.push(entry.clone());
                saw_new_id = true;
            }
        } else {
            rebuilt.push(entry.clone());
        }
    }
    bank.sounds = rebuilt;
}

fn rewrite_sound_refs_in_events(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (event_id, event) in &mut project.events {
        for (idx, action) in event.actions.iter_mut().enumerate() {
            rewrite_event_action_sound_refs(
                event_id,
                idx,
                action,
                old_id,
                new_id,
                updated_locations,
            );
        }
    }
}

fn rewrite_event_action_sound_refs(
    event_id: &str,
    idx: usize,
    action: &mut EventAction,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    match &mut action.kind {
        EventActionKind::Play { target }
        | EventActionKind::Stop { target, .. }
        | EventActionKind::Pause { target }
        | EventActionKind::Resume { target }
        | EventActionKind::StartLoop { target, .. }
        | EventActionKind::StopLoop { target }
        | EventActionKind::MusicTransition { target, .. } => {
            if target == old_id {
                *target = new_id.to_string();
                updated_locations.push(format!("events.{event_id}.actions[{idx}].target"));
            }
        }
        EventActionKind::PlayStinger {
            target,
            reference_track_id,
            ..
        } => {
            if target == old_id {
                *target = new_id.to_string();
                updated_locations.push(format!("events.{event_id}.actions[{idx}].target"));
            }
            if reference_track_id.as_deref() == Some(old_id) {
                *reference_track_id = Some(new_id.to_string());
                updated_locations
                    .push(format!("events.{event_id}.actions[{idx}].referenceTrackId"));
            }
        }
        EventActionKind::SetMixerState { .. }
        | EventActionKind::AddMixerModifier { .. }
        | EventActionKind::RemoveMixerModifier { .. }
        | EventActionKind::TriggerEvent { .. }
        | EventActionKind::LoadBank { .. }
        | EventActionKind::UnloadBank { .. }
        | EventActionKind::CancelPending { .. }
        | EventActionKind::SetRtpc { .. } => {}
    }
}

fn rewrite_sound_refs_in_music_fsm(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    let Some(fsm) = project.music_fsm.as_mut() else {
        return;
    };
    for (state_id, node) in &mut fsm.states {
        if node.sound_id == old_id {
            node.sound_id = new_id.to_string();
            updated_locations.push(format!("music_fsm.states.{state_id}.soundId"));
        }
        rewrite_edges_stinger_id(
            &mut node.edges,
            &format!("music_fsm.states.{state_id}.edges"),
            old_id,
            new_id,
            updated_locations,
        );
    }
    rewrite_edges_stinger_id(
        &mut fsm.global_edges,
        "music_fsm.globalEdges",
        old_id,
        new_id,
        updated_locations,
    );
}

fn rewrite_edges_stinger_id(
    edges: &mut [MusicTransitionEdge],
    prefix: &str,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (edge_idx, edge) in edges.iter_mut().enumerate() {
        if edge.stinger_id.as_deref() == Some(old_id) {
            edge.stinger_id = Some(new_id.to_string());
            updated_locations.push(format!("{prefix}[{edge_idx}].stingerId"));
        }
    }
}
