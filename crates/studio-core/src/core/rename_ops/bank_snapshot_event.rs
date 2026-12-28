//! Safe rename operations for banks, snapshots, and events.

use crate::operations::{OperationError, RenameEntityOutcome};
use crate::scenegrid::model::{EventActionKind, StudioProject};
use crate::scenegrid::validation::EntityType;

use crate::core::StudioCore;

use super::{noop_rename_outcome, validate_rename_ids};

impl StudioCore {
    /// Atomically renames a bank and updates its optional declared `id` plus `load_bank`/`unload_bank` event actions.
    pub fn rename_bank(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::Bank, old_id, new_id)?;
        if !project.banks.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Bank,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::Bank, old_id));
        }
        if project.banks.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Bank,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename bank '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let Some(mut bank) = project.banks.remove(old_id) else {
                return Err(OperationError::EntityNotFound {
                    entity_type: EntityType::Bank,
                    id: old_id.to_string(),
                });
            };
            let mut updated_locations = Vec::new();
            if bank.id.as_deref() == Some(old_id) {
                bank.id = Some(new_id.to_string());
                updated_locations.push(format!("banks.{new_id}.id"));
            }
            project.banks.insert(new_id.to_string(), bank);
            rewrite_bank_refs_in_events(project, old_id, new_id, &mut updated_locations);

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Bank,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Atomically renames a snapshot and updates `set_mixer_state` / `add_mixer_modifier` event actions.
    pub fn rename_snapshot(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::Snapshot, old_id, new_id)?;
        if !project.snapshots.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Snapshot,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::Snapshot, old_id));
        }
        if project.snapshots.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Snapshot,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename snapshot '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let Some(snapshot) = project.snapshots.remove(old_id) else {
                return Err(OperationError::EntityNotFound {
                    entity_type: EntityType::Snapshot,
                    id: old_id.to_string(),
                });
            };
            project.snapshots.insert(new_id.to_string(), snapshot);

            let mut updated_locations = Vec::new();
            rewrite_snapshot_refs_in_events(project, old_id, new_id, &mut updated_locations);
            rewrite_snapshot_refs_in_music_fsm(project, old_id, new_id, &mut updated_locations);

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Snapshot,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Atomically renames an event and updates all `trigger_event` action references across events.
    pub fn rename_event(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::Event, old_id, new_id)?;
        if !project.events.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Event,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::Event, old_id));
        }
        if project.events.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Event,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename event '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let Some(event) = project.events.remove(old_id) else {
                return Err(OperationError::EntityNotFound {
                    entity_type: EntityType::Event,
                    id: old_id.to_string(),
                });
            };
            project.events.insert(new_id.to_string(), event);

            let mut updated_locations = Vec::new();
            rewrite_event_refs_in_events(project, old_id, new_id, &mut updated_locations);

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Event,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }
}

fn rewrite_bank_refs_in_events(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (event_id, event) in &mut project.events {
        for (idx, action) in event.actions.iter_mut().enumerate() {
            if let EventActionKind::LoadBank { target } | EventActionKind::UnloadBank { target } =
                &mut action.kind
                && target == old_id
            {
                *target = new_id.to_string();
                updated_locations.push(format!("events.{event_id}.actions[{idx}].target"));
            }
        }
    }
}

fn rewrite_snapshot_refs_in_events(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (event_id, event) in &mut project.events {
        for (idx, action) in event.actions.iter_mut().enumerate() {
            if let EventActionKind::SetMixerState { snapshot_name }
            | EventActionKind::AddMixerModifier { snapshot_name, .. } = &mut action.kind
                && snapshot_name == old_id
            {
                *snapshot_name = new_id.to_string();
                updated_locations.push(format!("events.{event_id}.actions[{idx}].snapshotName"));
            }
        }
    }
}

fn rewrite_snapshot_refs_in_music_fsm(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    let Some(fsm) = project.music_fsm.as_mut() else {
        return;
    };
    for (state_id, node) in &mut fsm.states {
        if node.active_snapshot.as_deref() == Some(old_id) {
            node.active_snapshot = Some(new_id.to_string());
            updated_locations.push(format!("music_fsm.states.{state_id}.activeSnapshot"));
        }
    }
}

fn rewrite_event_refs_in_events(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (event_id, event) in &mut project.events {
        for (idx, action) in event.actions.iter_mut().enumerate() {
            if let EventActionKind::TriggerEvent { target } = &mut action.kind
                && target == old_id
            {
                *target = new_id.to_string();
                updated_locations.push(format!("events.{event_id}.actions[{idx}].target"));
            }
        }
    }
}
