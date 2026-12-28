//! Bus CRUD and send-edge operations for `StudioCore`.

use crate::operations::{BusUpsertInput, OperationError};
use crate::scenegrid::model::BusConfig;
use crate::scenegrid::validation::EntityType;

use super::StudioCore;
use super::helpers::ensure_non_empty_id;

impl StudioCore {
    /// Adds a new bus to the active project.
    pub fn add_bus(&mut self, id: impl Into<String>, bus: BusConfig) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Bus, &id)?;
        let label = format!("Add bus '{id}'");
        self.mutate_project(label, |project| {
            if project.buses.contains_key(&id) {
                return Err(OperationError::EntityAlreadyExists {
                    entity_type: EntityType::Bus,
                    id,
                });
            }
            project.buses.insert(id, bus);
            Ok(())
        })
    }

    /// Updates an existing bus in the active project.
    pub fn update_bus(&mut self, id: &str, bus: BusConfig) -> Result<(), OperationError> {
        self.mutate_project(format!("Update bus '{id}'"), |project| {
            let slot = project
                .buses
                .get_mut(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Bus,
                    id: id.to_string(),
                })?;
            *slot = bus;
            Ok(())
        })
    }

    /// Removes an existing bus from the active project.
    pub fn remove_bus(&mut self, id: &str) -> Result<BusConfig, OperationError> {
        self.mutate_project(format!("Remove bus '{id}'"), |project| {
            project
                .buses
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Bus,
                    id: id.to_string(),
                })
        })
    }

    /// Creates or updates a bus with explicit gain, optional send edge, filter, and sidechain.
    pub fn upsert_bus_from_input(&mut self, input: BusUpsertInput) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &id)?;
        let label = format!("Upsert bus '{id}'");
        self.mutate_project(label, |project| {
            let bus = project
                .buses
                .entry(id)
                .or_insert_with(|| BusConfig::new(input.gain));
            bus.gain = Some(input.gain);
            bus.filter = input.filter;
            bus.sidechain = input.sidechain;

            if let Some(target) = input
                .send_target
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let send_gain = input.send_gain.unwrap_or(1.0);
                bus.sends.insert(target.to_string(), send_gain);
            }
            Ok(())
        })
    }

    /// Removes one send edge from an existing bus.
    pub fn remove_bus_send(
        &mut self,
        bus_id: &str,
        target_bus: &str,
    ) -> Result<(), OperationError> {
        self.mutate_project(
            format!("Remove send '{target_bus}' from bus '{bus_id}'"),
            |project| {
                let bus = project.buses.get_mut(bus_id).ok_or_else(|| {
                    OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: bus_id.to_string(),
                    }
                })?;
                if bus.sends.remove(target_bus).is_none() {
                    return Err(OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: target_bus.to_string(),
                    });
                }
                Ok(())
            },
        )
    }
}
