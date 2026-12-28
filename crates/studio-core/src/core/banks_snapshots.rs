//! Bank and snapshot authoring operations for `StudioCore`.

use std::collections::BTreeMap;

use crate::operations::{
    BankUpsertInput, OperationError, SnapshotBusGainInput, SnapshotBusOverrideInput,
};
use crate::scenegrid::model::{
    BankConfig, SnapshotBusConfig, SnapshotConfig, SnapshotSendOverride,
};
use crate::scenegrid::validation::EntityType;

use super::StudioCore;
use super::helpers::ensure_non_empty_id;

impl StudioCore {
    /// Adds a new named bank to the active project.
    pub fn add_bank(
        &mut self,
        id: impl Into<String>,
        bank: BankConfig,
    ) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Bank, &id)?;
        let label = format!("Add bank '{id}'");
        self.mutate_project(label, |project| {
            if project.banks.contains_key(&id) {
                return Err(OperationError::EntityAlreadyExists {
                    entity_type: EntityType::Bank,
                    id,
                });
            }
            project.banks.insert(id, bank);
            Ok(())
        })
    }

    /// Updates an existing bank in the active project.
    pub fn update_bank(&mut self, id: &str, bank: BankConfig) -> Result<(), OperationError> {
        self.mutate_project(format!("Update bank '{id}'"), |project| {
            let slot = project
                .banks
                .get_mut(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Bank,
                    id: id.to_string(),
                })?;
            *slot = bank;
            Ok(())
        })
    }

    /// Removes an existing bank from the active project.
    pub fn remove_bank(&mut self, id: &str) -> Result<BankConfig, OperationError> {
        self.mutate_project(format!("Remove bank '{id}'"), |project| {
            project
                .banks
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Bank,
                    id: id.to_string(),
                })
        })
    }

    /// Assigns an existing sound ID to an existing bank if not already listed there.
    pub fn assign_sound_to_bank(
        &mut self,
        bank_id: &str,
        sound_id: &str,
    ) -> Result<(), OperationError> {
        self.mutate_project(
            format!("Assign sound '{sound_id}' to bank '{bank_id}'"),
            |project| {
                if !project.sounds.contains_key(sound_id) {
                    return Err(OperationError::EntityNotFound {
                        entity_type: EntityType::Sound,
                        id: sound_id.to_string(),
                    });
                }
                let bank = project.banks.get_mut(bank_id).ok_or_else(|| {
                    OperationError::EntityNotFound {
                        entity_type: EntityType::Bank,
                        id: bank_id.to_string(),
                    }
                })?;
                if !bank.sounds.iter().any(|existing| existing == sound_id) {
                    bank.sounds.push(sound_id.to_string());
                }
                Ok(())
            },
        )
    }

    /// Creates or updates a named bank preserving authoritative map-key identity.
    pub fn upsert_bank_from_input(&mut self, input: BankUpsertInput) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::Bank, &id)?;
        let sounds: Vec<String> = input
            .sounds
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let label = format!("Upsert bank '{id}'");
        self.mutate_project(label, |project| {
            let bank = project.banks.entry(id).or_default();
            bank.sounds = sounds;
            Ok(())
        })
    }

    /// Adds a new snapshot to the active project.
    pub fn add_snapshot(
        &mut self,
        id: impl Into<String>,
        snapshot: SnapshotConfig,
    ) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Snapshot, &id)?;
        let label = format!("Add snapshot '{id}'");
        self.mutate_project(label, |project| {
            if project.snapshots.contains_key(&id) {
                return Err(OperationError::EntityAlreadyExists {
                    entity_type: EntityType::Snapshot,
                    id,
                });
            }
            project.snapshots.insert(id, snapshot);
            Ok(())
        })
    }

    /// Updates an existing snapshot in the active project.
    pub fn update_snapshot(
        &mut self,
        id: &str,
        snapshot: SnapshotConfig,
    ) -> Result<(), OperationError> {
        self.mutate_project(format!("Update snapshot '{id}'"), |project| {
            let slot =
                project
                    .snapshots
                    .get_mut(id)
                    .ok_or_else(|| OperationError::EntityNotFound {
                        entity_type: EntityType::Snapshot,
                        id: id.to_string(),
                    })?;
            *slot = snapshot;
            Ok(())
        })
    }

    /// Removes an existing snapshot from the active project.
    pub fn remove_snapshot(&mut self, id: &str) -> Result<SnapshotConfig, OperationError> {
        self.mutate_project(format!("Remove snapshot '{id}'"), |project| {
            project
                .snapshots
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Snapshot,
                    id: id.to_string(),
                })
        })
    }

    /// Creates or updates a single bus-gain entry inside a snapshot while preserving any existing
    /// `filter` and `sends` overrides on that bus entry.
    pub fn upsert_snapshot_bus_gain(
        &mut self,
        input: SnapshotBusGainInput,
    ) -> Result<(), OperationError> {
        let snapshot_id = input.snapshot_id.trim().to_string();
        ensure_non_empty_id(EntityType::Snapshot, &snapshot_id)?;
        let bus_id = input.bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;

        let label = format!("Upsert snapshot '{snapshot_id}' bus '{bus_id}' gain");
        self.mutate_project(label, |project| {
            let snap = project.snapshots.entry(snapshot_id).or_default();
            let entry = snap
                .buses
                .entry(bus_id)
                .or_insert_with(|| SnapshotBusConfig::new(input.gain));
            entry.gain = Some(input.gain);
            Ok(())
        })
    }

    /// Creates or replaces a full bus override (`gain`, tri-state `filter`, and `sends`) inside a snapshot.
    pub fn upsert_snapshot_bus_override(
        &mut self,
        input: SnapshotBusOverrideInput,
    ) -> Result<(), OperationError> {
        let snapshot_id = input.snapshot_id.trim().to_string();
        ensure_non_empty_id(EntityType::Snapshot, &snapshot_id)?;
        let bus_id = input.bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;

        let mut sends = BTreeMap::<String, SnapshotSendOverride>::new();
        for (raw_target, send_override) in input.sends {
            let trimmed_target = raw_target.trim().to_string();
            ensure_non_empty_id(EntityType::Bus, &trimmed_target)?;
            sends.insert(trimmed_target, send_override);
        }

        let label = format!("Upsert snapshot '{snapshot_id}' bus '{bus_id}' override");
        self.mutate_project(label, |project| {
            let snap = project.snapshots.entry(snapshot_id).or_default();
            let rtpc = snap
                .buses
                .get(&bus_id)
                .map_or_default(|existing| existing.rtpc.clone());
            snap.buses.insert(
                bus_id,
                SnapshotBusConfig {
                    gain: Some(input.gain),
                    filter: input.filter,
                    sends,
                    rtpc,
                },
            );
            Ok(())
        })
    }

    /// Removes a single send override entry from an existing snapshot bus override.
    pub fn remove_snapshot_bus_send(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        target_bus: &str,
    ) -> Result<(), OperationError> {
        let snapshot_id = snapshot_id.trim();
        ensure_non_empty_id(EntityType::Snapshot, snapshot_id)?;
        let bus_id = bus_id.trim();
        ensure_non_empty_id(EntityType::Bus, bus_id)?;
        let target_bus = target_bus.trim();
        ensure_non_empty_id(EntityType::Bus, target_bus)?;

        self.mutate_project(
            format!("Remove snapshot '{snapshot_id}' bus '{bus_id}' send '{target_bus}'"),
            |project| {
                let snap = project.snapshots.get_mut(snapshot_id).ok_or_else(|| {
                    OperationError::EntityNotFound {
                        entity_type: EntityType::Snapshot,
                        id: snapshot_id.to_string(),
                    }
                })?;
                let bus_override =
                    snap.buses
                        .get_mut(bus_id)
                        .ok_or_else(|| OperationError::EntityNotFound {
                            entity_type: EntityType::Bus,
                            id: bus_id.to_string(),
                        })?;
                if bus_override.sends.remove(target_bus).is_none() {
                    return Err(OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: target_bus.to_string(),
                    });
                }
                Ok(())
            },
        )
    }

    /// Removes one bus-gain override from an existing snapshot without deleting the snapshot.
    ///
    /// Returns [`OperationError::EntityNotFound`] if the snapshot does not exist or does not
    /// contain an override for `bus_id`.
    pub fn remove_snapshot_bus_gain(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
    ) -> Result<(), OperationError> {
        let snapshot_id = snapshot_id.trim();
        ensure_non_empty_id(EntityType::Snapshot, snapshot_id)?;
        let bus_id = bus_id.trim();
        ensure_non_empty_id(EntityType::Bus, bus_id)?;

        self.mutate_project(
            format!("Remove snapshot '{snapshot_id}' bus '{bus_id}' override"),
            |project| {
                let snap = project.snapshots.get_mut(snapshot_id).ok_or_else(|| {
                    OperationError::EntityNotFound {
                        entity_type: EntityType::Snapshot,
                        id: snapshot_id.to_string(),
                    }
                })?;
                if snap.buses.remove(bus_id).is_none() {
                    return Err(OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: bus_id.to_string(),
                    });
                }
                Ok(())
            },
        )
    }
}
