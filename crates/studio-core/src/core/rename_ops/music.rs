//! Safe rename operations for SmartLoop regions and MusicFSM states.

use std::collections::BTreeMap;

use crate::operations::{OperationError, RenameEntityOutcome};
use crate::scenegrid::model::{EventActionKind, MusicTransitionEdge, SoundKind, StudioProject};
use crate::scenegrid::validation::{DiagnosticCode, EntityType, ValidationReport};

use crate::core::StudioCore;
use crate::core::helpers::ensure_non_empty_id;

use super::{noop_rename_outcome, validate_rename_ids};

impl StudioCore {
    /// Atomically renames a region inside a `SmartLoop` sound and updates all intra-SmartLoop magnet references
    /// (`regions` key, `magnets[i].region`, `target_region`, and `transition_region_name`).
    pub fn rename_smart_loop_region(
        &mut self,
        sound_id: &str,
        old_region_id: &str,
        new_region_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let sound_id = sound_id.trim();
        ensure_non_empty_id(EntityType::Sound, sound_id)?;
        let (old_region_id, new_region_id) =
            validate_rename_ids(EntityType::Sound, old_region_id, new_region_id)?;

        if let Some(noop) =
            validate_smart_loop_region_rename(project, sound_id, old_region_id, new_region_id)?
        {
            return Ok(noop);
        }

        let label =
            format!("Rename smart_loop '{sound_id}' region '{old_region_id}' -> '{new_region_id}'");
        self.mutate_project(label, |project| {
            let mut updated_locations = Vec::new();
            rewrite_region_in_smart_loop(
                project,
                sound_id,
                old_region_id,
                new_region_id,
                &mut updated_locations,
            )?;
            rewrite_region_refs_in_events(
                project,
                sound_id,
                old_region_id,
                new_region_id,
                &mut updated_locations,
            );
            rewrite_region_refs_in_music_fsm(
                project,
                sound_id,
                old_region_id,
                new_region_id,
                &mut updated_locations,
            );

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Sound,
                old_id: old_region_id.to_string(),
                new_id: new_region_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Atomically renames a state inside `musicFSM` and updates `initialState`, `node.id`,
    /// `globalEdges[].targetState`, and `states[].edges[].targetState` in 1 Undo/Redo step.
    pub fn rename_music_state(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::MusicState, old_id, new_id)?;
        let Some(ref fsm) = project.music_fsm else {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::MusicState,
                id: old_id.to_string(),
            });
        };
        if !fsm.states.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::MusicState,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::MusicState, old_id));
        }
        if fsm.states.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::MusicState,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename musicFSM state '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let Some(fsm) = project.music_fsm.as_mut() else {
                return Err(OperationError::EntityNotFound {
                    entity_type: EntityType::MusicState,
                    id: old_id.to_string(),
                });
            };
            let Some(mut node) = fsm.states.remove(old_id) else {
                return Err(OperationError::EntityNotFound {
                    entity_type: EntityType::MusicState,
                    id: old_id.to_string(),
                });
            };
            node.id = new_id.to_string();
            fsm.states.insert(new_id.to_string(), node);

            let mut updated_locations = Vec::new();
            updated_locations.push(format!("music_fsm.states.{new_id}.id"));
            if fsm.initial_state == old_id {
                fsm.initial_state = new_id.to_string();
                updated_locations.push("music_fsm.initialState".to_string());
            }
            rewrite_edges_target_state(
                &mut fsm.global_edges,
                "music_fsm.globalEdges",
                old_id,
                new_id,
                &mut updated_locations,
            );
            for (state_id, state_node) in &mut fsm.states {
                rewrite_edges_target_state(
                    &mut state_node.edges,
                    &format!("music_fsm.states.{state_id}.edges"),
                    old_id,
                    new_id,
                    &mut updated_locations,
                );
            }

            Ok(RenameEntityOutcome {
                entity_type: EntityType::MusicState,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }
}

fn validate_smart_loop_region_rename(
    project: &StudioProject,
    sound_id: &str,
    old_region_id: &str,
    new_region_id: &str,
) -> Result<Option<RenameEntityOutcome>, OperationError> {
    let Some(sound) = project.sounds.get(sound_id) else {
        return Err(OperationError::EntityNotFound {
            entity_type: EntityType::Sound,
            id: sound_id.to_string(),
        });
    };
    if sound.kind != SoundKind::SmartLoop {
        let mut report = ValidationReport::default();
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.kind"),
            format!(
                "Cannot rename SmartLoop region on sound '{sound_id}' of kind {:?}.",
                sound.kind
            ),
        );
        return Err(OperationError::ValidationFailed(report));
    }
    let Some(ref sl) = sound.smart_loop else {
        return Err(OperationError::EntityNotFound {
            entity_type: EntityType::Sound,
            id: format!("{sound_id}.smart_loop"),
        });
    };
    if !sl.regions.contains_key(old_region_id) {
        return Err(OperationError::EntityNotFound {
            entity_type: EntityType::Sound,
            id: format!("{sound_id}.smart_loop.regions.{old_region_id}"),
        });
    }
    if old_region_id == new_region_id {
        return Ok(Some(noop_rename_outcome(EntityType::Sound, old_region_id)));
    }
    if sl.regions.contains_key(new_region_id) {
        return Err(OperationError::EntityAlreadyExists {
            entity_type: EntityType::Sound,
            id: format!("{sound_id}.smart_loop.regions.{new_region_id}"),
        });
    }
    Ok(None)
}

fn rewrite_region_in_smart_loop(
    project: &mut StudioProject,
    sound_id: &str,
    old_region_id: &str,
    new_region_id: &str,
    updated_locations: &mut Vec<String>,
) -> Result<(), OperationError> {
    let Some(sl) = project
        .sounds
        .get_mut(sound_id)
        .and_then(|s| s.smart_loop.as_mut())
    else {
        return Err(OperationError::EntityNotFound {
            entity_type: EntityType::Sound,
            id: format!("{sound_id}.smart_loop"),
        });
    };
    let Some(region) = sl.regions.remove(old_region_id) else {
        return Err(OperationError::EntityNotFound {
            entity_type: EntityType::Sound,
            id: format!("{sound_id}.smart_loop.regions.{old_region_id}"),
        });
    };
    sl.regions.insert(new_region_id.to_string(), region);

    if sl.transition_regions.remove(old_region_id) {
        sl.transition_regions.insert(new_region_id.to_string());
        updated_locations.push(format!("sounds.{sound_id}.smart_loop.transition_regions"));
    }
    for (idx, magnet) in sl.magnets.iter_mut().enumerate() {
        if magnet.region == old_region_id {
            magnet.region = new_region_id.to_string();
            updated_locations.push(format!(
                "sounds.{sound_id}.smart_loop.magnets[{idx}].region"
            ));
        }
        if magnet.target_region == old_region_id {
            magnet.target_region = new_region_id.to_string();
            updated_locations.push(format!(
                "sounds.{sound_id}.smart_loop.magnets[{idx}].targetRegion"
            ));
        }
        if magnet.transition_region_name.as_deref() == Some(old_region_id) {
            magnet.transition_region_name = Some(new_region_id.to_string());
            updated_locations.push(format!(
                "sounds.{sound_id}.smart_loop.magnets[{idx}].transitionRegionName"
            ));
        }
    }
    Ok(())
}

fn rewrite_region_refs_in_events(
    project: &mut StudioProject,
    sound_id: &str,
    old_region_id: &str,
    new_region_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (event_id, event) in &mut project.events {
        for (idx, action) in event.actions.iter_mut().enumerate() {
            match &mut action.kind {
                EventActionKind::StartLoop {
                    target,
                    start_region,
                } if target == sound_id && start_region == old_region_id => {
                    *start_region = new_region_id.to_string();
                    updated_locations.push(format!("events.{event_id}.actions[{idx}].startRegion"));
                }
                EventActionKind::MusicTransition {
                    target,
                    target_region,
                    transition_region_name,
                    ..
                } if target == sound_id => {
                    if target_region == old_region_id {
                        *target_region = new_region_id.to_string();
                        updated_locations
                            .push(format!("events.{event_id}.actions[{idx}].targetRegion"));
                    }
                    if transition_region_name.as_deref() == Some(old_region_id) {
                        *transition_region_name = Some(new_region_id.to_string());
                        updated_locations.push(format!(
                            "events.{event_id}.actions[{idx}].transitionRegionName"
                        ));
                    }
                }
                _ => {}
            }
        }
    }
}

struct RegionEdgeRewrite<'a> {
    sound_id: &'a str,
    old_region_id: &'a str,
    new_region_id: &'a str,
    state_sound_ids: &'a BTreeMap<String, String>,
}

fn rewrite_region_refs_in_music_fsm(
    project: &mut StudioProject,
    sound_id: &str,
    old_region_id: &str,
    new_region_id: &str,
    updated_locations: &mut Vec<String>,
) {
    let Some(fsm) = project.music_fsm.as_mut() else {
        return;
    };
    let state_sound_ids: BTreeMap<String, String> = fsm
        .states
        .iter()
        .map(|(k, v)| (k.clone(), v.sound_id.clone()))
        .collect();
    let rewrite = RegionEdgeRewrite {
        sound_id,
        old_region_id,
        new_region_id,
        state_sound_ids: &state_sound_ids,
    };

    for (state_id, node) in &mut fsm.states {
        if node.sound_id == sound_id && node.sequencer_region == old_region_id {
            node.sequencer_region = new_region_id.to_string();
            updated_locations.push(format!("music_fsm.states.{state_id}.sequencerRegion"));
        }
        rewrite_edges_transition_region(
            &mut node.edges,
            &format!("music_fsm.states.{state_id}.edges"),
            &rewrite,
            updated_locations,
        );
    }
    rewrite_edges_transition_region(
        &mut fsm.global_edges,
        "music_fsm.globalEdges",
        &rewrite,
        updated_locations,
    );
}

fn rewrite_edges_transition_region(
    edges: &mut [MusicTransitionEdge],
    prefix: &str,
    rewrite: &RegionEdgeRewrite<'_>,
    updated_locations: &mut Vec<String>,
) {
    for (edge_idx, edge) in edges.iter_mut().enumerate() {
        if edge.transition_region_name.as_deref() == Some(rewrite.old_region_id)
            && rewrite
                .state_sound_ids
                .get(&edge.target_state)
                .is_some_and(|sid| sid == rewrite.sound_id)
        {
            edge.transition_region_name = Some(rewrite.new_region_id.to_string());
            updated_locations.push(format!("{prefix}[{edge_idx}].transitionRegionName"));
        }
    }
}

fn rewrite_edges_target_state(
    edges: &mut [MusicTransitionEdge],
    prefix: &str,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (edge_idx, edge) in edges.iter_mut().enumerate() {
        if edge.target_state == old_id {
            edge.target_state = new_id.to_string();
            updated_locations.push(format!("{prefix}[{edge_idx}].targetState"));
        }
    }
}
