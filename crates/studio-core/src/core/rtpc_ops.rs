//! Global RTPC parameter and inline RTPC binding operations for `StudioCore`.

use crate::operations::{OperationError, RtpcParamUpsertInput};
use crate::scenegrid::model::{RtpcBinding, RtpcParamConfig, RtpcTargetProperty, SoundKind};
use crate::scenegrid::validation::{DiagnosticCode, EntityType, ValidationReport};

use super::StudioCore;
use super::helpers::{ensure_non_empty_id, normalize_rtpc_binding};

impl StudioCore {
    /// Creates or updates a global RTPC parameter declaration (`IGlobalRTPCParameterConfig`).
    pub fn upsert_rtpc_param_from_input(
        &mut self,
        input: RtpcParamUpsertInput,
    ) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::RtpcParam, &id)?;
        if id.chars().any(char::is_control) {
            return Err(OperationError::InvalidIdentifier {
                entity_type: EntityType::RtpcParam,
                id: input.id,
            });
        }
        let cfg = RtpcParamConfig::new(input.default_value, input.attack, input.release);
        let label = format!("Upsert RTPC param '{id}'");
        self.mutate_project(label, |project| {
            project.rtpc_manifest.insert(id, cfg);
            Ok(())
        })
    }

    /// Removes an existing global RTPC parameter declaration from `rtpc_manifest`.
    pub fn remove_rtpc_param(&mut self, id: &str) -> Result<RtpcParamConfig, OperationError> {
        let id = id.trim();
        ensure_non_empty_id(EntityType::RtpcParam, id)?;
        self.mutate_project(format!("Remove RTPC param '{id}'"), |project| {
            project
                .rtpc_manifest
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::RtpcParam,
                    id: id.to_string(),
                })
        })
    }

    /// Inserts or replaces an inline RTPC binding on an existing base bus (1 atomic Undo/Redo step).
    pub fn upsert_bus_rtpc_binding(
        &mut self,
        bus_id: &str,
        target: RtpcTargetProperty,
        binding: RtpcBinding,
    ) -> Result<(), OperationError> {
        let bus_id = bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;
        let binding = normalize_rtpc_binding(binding);
        let label = format!("Upsert bus '{bus_id}' rtpc.{}", target.as_str());
        self.mutate_project(label, |project| {
            let bus = project
                .buses
                .get_mut(&bus_id)
                .ok_or(OperationError::EntityNotFound {
                    entity_type: EntityType::Bus,
                    id: bus_id,
                })?;
            bus.rtpc.insert(target, binding);
            Ok(())
        })
    }

    /// Removes an inline RTPC binding from an existing base bus (1 atomic Undo/Redo step).
    pub fn remove_bus_rtpc_binding(
        &mut self,
        bus_id: &str,
        target: RtpcTargetProperty,
    ) -> Result<RtpcBinding, OperationError> {
        let bus_id = bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;
        let label = format!("Remove bus '{bus_id}' rtpc.{}", target.as_str());
        self.mutate_project(label, |project| {
            let bus = project
                .buses
                .get_mut(&bus_id)
                .ok_or(OperationError::EntityNotFound {
                    entity_type: EntityType::Bus,
                    id: bus_id,
                })?;
            bus.rtpc
                .remove(&target)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::RtpcParam,
                    id: target.as_str().to_string(),
                })
        })
    }

    /// Inserts or replaces an inline RTPC binding on an existing snapshot bus override
    /// (requires an existing snapshot and bus override so required numeric `gain` is never missing).
    pub fn upsert_snapshot_bus_rtpc_binding(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        target: RtpcTargetProperty,
        binding: RtpcBinding,
    ) -> Result<(), OperationError> {
        let snapshot_id = snapshot_id.trim().to_string();
        ensure_non_empty_id(EntityType::Snapshot, &snapshot_id)?;
        let bus_id = bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;
        let binding = normalize_rtpc_binding(binding);
        let label = format!(
            "Upsert snapshot '{snapshot_id}' bus '{bus_id}' rtpc.{}",
            target.as_str()
        );
        self.mutate_project(label, |project| {
            let snap =
                project
                    .snapshots
                    .get_mut(&snapshot_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Snapshot,
                        id: snapshot_id,
                    })?;
            let bus_override =
                snap.buses
                    .get_mut(&bus_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: bus_id,
                    })?;
            bus_override.rtpc.insert(target, binding);
            Ok(())
        })
    }

    /// Removes an inline RTPC binding from an existing snapshot bus override.
    pub fn remove_snapshot_bus_rtpc_binding(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        target: RtpcTargetProperty,
    ) -> Result<RtpcBinding, OperationError> {
        let snapshot_id = snapshot_id.trim().to_string();
        ensure_non_empty_id(EntityType::Snapshot, &snapshot_id)?;
        let bus_id = bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;
        let label = format!(
            "Remove snapshot '{snapshot_id}' bus '{bus_id}' rtpc.{}",
            target.as_str()
        );
        self.mutate_project(label, |project| {
            let snap =
                project
                    .snapshots
                    .get_mut(&snapshot_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Snapshot,
                        id: snapshot_id,
                    })?;
            let bus_override =
                snap.buses
                    .get_mut(&bus_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: bus_id,
                    })?;
            bus_override
                .rtpc
                .remove(&target)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::RtpcParam,
                    id: target.as_str().to_string(),
                })
        })
    }

    /// Inserts or replaces an inline RTPC binding on an existing eligible sound.
    ///
    /// Rejects `Layered` (`UnsupportedRtpcTarget`) and deferred `SmartLoop`
    /// (`DeferredFeatureUnsupported`) before mutating.
    pub fn upsert_sound_rtpc_binding(
        &mut self,
        sound_id: &str,
        target: RtpcTargetProperty,
        binding: RtpcBinding,
    ) -> Result<(), OperationError> {
        let sound_id = sound_id.trim().to_string();
        ensure_non_empty_id(EntityType::Sound, &sound_id)?;
        let kind = self
            .project_ref()?
            .sounds
            .get(&sound_id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Sound,
                id: sound_id.clone(),
            })?
            .kind;
        match kind {
            SoundKind::Layered => {
                let mut report = ValidationReport::default();
                report.push_error(
                    DiagnosticCode::UnsupportedRtpcTarget,
                    EntityType::Sound,
                    &sound_id,
                    format!("sounds.{sound_id}.rtpc.{}", target.as_str()),
                    format!(
                        "Layered sound '{sound_id}' does not support inline rtpc bindings in SceneGrid Console's TS/schema contract."
                    ),
                );
                return Err(OperationError::ValidationFailed(report));
            }
            SoundKind::SmartLoop => {
                let mut report = ValidationReport::default();
                report.push_error(
                    DiagnosticCode::UnsupportedRtpcTarget,
                    EntityType::Sound,
                    &sound_id,
                    format!("sounds.{sound_id}.rtpc.{}", target.as_str()),
                    format!(
                        "SmartLoop sound '{sound_id}' does not support inline rtpc bindings in SceneGrid Console's TS/schema contract (use smartLoop.magnets[].condition)."
                    ),
                );
                return Err(OperationError::ValidationFailed(report));
            }
            SoundKind::Leaf | SoundKind::Container | SoundKind::Switch | SoundKind::Scatterer => {}
        }

        let binding = normalize_rtpc_binding(binding);
        let label = format!("Upsert sound '{sound_id}' rtpc.{}", target.as_str());
        self.mutate_project(label, |project| {
            let sound =
                project
                    .sounds
                    .get_mut(&sound_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Sound,
                        id: sound_id,
                    })?;
            sound.rtpc.insert(target, binding);
            Ok(())
        })
    }

    /// Removes an inline RTPC binding from an existing sound.
    pub fn remove_sound_rtpc_binding(
        &mut self,
        sound_id: &str,
        target: RtpcTargetProperty,
    ) -> Result<RtpcBinding, OperationError> {
        let sound_id = sound_id.trim().to_string();
        ensure_non_empty_id(EntityType::Sound, &sound_id)?;
        let label = format!("Remove sound '{sound_id}' rtpc.{}", target.as_str());
        self.mutate_project(label, |project| {
            let sound =
                project
                    .sounds
                    .get_mut(&sound_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Sound,
                        id: sound_id,
                    })?;
            sound
                .rtpc
                .remove(&target)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::RtpcParam,
                    id: target.as_str().to_string(),
                })
        })
    }
}
