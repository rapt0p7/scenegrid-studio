//! Safe rename operation for global RTPC parameters.

use crate::operations::{OperationError, RenameEntityOutcome};
use crate::scenegrid::model::{EventActionKind, MusicTransitionEdge, StudioProject};
use crate::scenegrid::validation::EntityType;

use crate::core::StudioCore;

use super::{noop_rename_outcome, refactor_rtpc_game_param, validate_rename_ids};

impl StudioCore {
    /// Atomically renames a global RTPC parameter and refactors all 7 M1–M7 `GameParamId` references
    /// (`rtpc_manifest`, bus/snapshot/sound inline `rtpc.<target>.gameParam`, `Switch.switch_group`,
    /// `set_rtpc.param`, and `action.condition.param`).
    pub fn rename_rtpc(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::RtpcParam, old_id, new_id)?;
        if !project.rtpc_manifest.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::RtpcParam,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::RtpcParam, old_id));
        }
        if project.rtpc_manifest.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::RtpcParam,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename RTPC param '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let Some(cfg) = project.rtpc_manifest.remove(old_id) else {
                return Err(OperationError::EntityNotFound {
                    entity_type: EntityType::RtpcParam,
                    id: old_id.to_string(),
                });
            };
            project.rtpc_manifest.insert(new_id.to_string(), cfg);

            let mut updated_locations = Vec::new();
            rewrite_rtpc_refs_in_buses_and_snapshots(
                project,
                old_id,
                new_id,
                &mut updated_locations,
            );
            rewrite_rtpc_refs_in_sounds(project, old_id, new_id, &mut updated_locations);
            rewrite_rtpc_refs_in_events(project, old_id, new_id, &mut updated_locations);
            rewrite_rtpc_refs_in_music_fsm(project, old_id, new_id, &mut updated_locations);

            Ok(RenameEntityOutcome {
                entity_type: EntityType::RtpcParam,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }
}

fn rewrite_rtpc_refs_in_buses_and_snapshots(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (bus_id, bus) in &mut project.buses {
        refactor_rtpc_game_param(
            &mut bus.rtpc,
            &format!("buses.{bus_id}.rtpc"),
            old_id,
            new_id,
            updated_locations,
        );
    }

    for (snapshot_id, snapshot) in &mut project.snapshots {
        for (bus_id, bus_override) in &mut snapshot.buses {
            refactor_rtpc_game_param(
                &mut bus_override.rtpc,
                &format!("snapshots.{snapshot_id}.buses.{bus_id}.rtpc"),
                old_id,
                new_id,
                updated_locations,
            );
        }
    }
}

fn rewrite_rtpc_refs_in_sounds(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (sound_id, sound) in &mut project.sounds {
        refactor_rtpc_game_param(
            &mut sound.rtpc,
            &format!("sounds.{sound_id}.rtpc"),
            old_id,
            new_id,
            updated_locations,
        );
        if let Some(switch) = sound.switch.as_mut()
            && switch.switch_group == old_id
        {
            switch.switch_group = new_id.to_string();
            updated_locations.push(format!("sounds.{sound_id}.switch.switch_group"));
        }
        if let Some(smart_loop) = sound.smart_loop.as_mut() {
            for (idx, magnet) in smart_loop.magnets.iter_mut().enumerate() {
                if magnet.condition.param == old_id {
                    magnet.condition.param = new_id.to_string();
                    updated_locations.push(format!(
                        "sounds.{sound_id}.smart_loop.magnets[{idx}].condition.param"
                    ));
                }
            }
        }
    }
}

fn rewrite_rtpc_refs_in_events(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (event_id, event) in &mut project.events {
        for (idx, action) in event.actions.iter_mut().enumerate() {
            if let EventActionKind::SetRtpc { param, .. } = &mut action.kind
                && param == old_id
            {
                *param = new_id.to_string();
                updated_locations.push(format!("events.{event_id}.actions[{idx}].param"));
            }
            if let Some(condition) = action.condition.as_mut()
                && condition.param == old_id
            {
                condition.param = new_id.to_string();
                updated_locations.push(format!("events.{event_id}.actions[{idx}].condition.param"));
            }
        }
    }
}

fn rewrite_rtpc_refs_in_music_fsm(
    project: &mut StudioProject,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    let Some(fsm) = project.music_fsm.as_mut() else {
        return;
    };
    for (state_id, node) in &mut fsm.states {
        rewrite_edge_conditions_param(
            &mut node.edges,
            &format!("music_fsm.states.{state_id}.edges"),
            old_id,
            new_id,
            updated_locations,
        );
    }
    rewrite_edge_conditions_param(
        &mut fsm.global_edges,
        "music_fsm.globalEdges",
        old_id,
        new_id,
        updated_locations,
    );
}

fn rewrite_edge_conditions_param(
    edges: &mut [MusicTransitionEdge],
    prefix: &str,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (edge_idx, edge) in edges.iter_mut().enumerate() {
        for (c_idx, cond) in edge.conditions.iter_mut().enumerate() {
            if cond.param == old_id {
                cond.param = new_id.to_string();
                updated_locations.push(format!("{prefix}[{edge_idx}].conditions[{c_idx}].param"));
            }
        }
    }
}
