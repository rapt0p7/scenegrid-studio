//! Atomic cross-reference safe rename operations for `StudioCore`.

mod bank_snapshot_event;
mod bus_sound;
mod music;
mod rtpc;

use crate::operations::{OperationError, RenameEntityOutcome};
use crate::scenegrid::model::RtpcBindings;
use crate::scenegrid::validation::EntityType;

fn refactor_rtpc_game_param(
    bindings: &mut RtpcBindings,
    prefix: &str,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (target, binding) in bindings {
        if binding.game_param == old_id {
            binding.game_param = new_id.to_string();
            updated_locations.push(format!("{prefix}.{}.gameParam", target.as_str()));
        }
    }
}

fn refactor_rtpc_send_target_bus(
    bindings: &mut RtpcBindings,
    prefix: &str,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (target, binding) in bindings {
        if binding.send_target_bus.as_deref() == Some(old_id) {
            binding.send_target_bus = Some(new_id.to_string());
            updated_locations.push(format!("{prefix}.{}.sendTargetBus", target.as_str()));
        }
    }
}

fn validate_rename_ids<'a>(
    entity_type: EntityType,
    raw_old_id: &'a str,
    raw_new_id: &'a str,
) -> Result<(&'a str, &'a str), OperationError> {
    let old_id = raw_old_id.trim();
    if old_id.is_empty() {
        return Err(OperationError::InvalidIdentifier {
            entity_type,
            id: raw_old_id.to_string(),
        });
    }
    let new_id = raw_new_id.trim();
    if new_id.is_empty() || new_id.chars().any(char::is_control) {
        return Err(OperationError::InvalidIdentifier {
            entity_type,
            id: raw_new_id.to_string(),
        });
    }
    Ok((old_id, new_id))
}

fn noop_rename_outcome(entity_type: EntityType, id: &str) -> RenameEntityOutcome {
    RenameEntityOutcome {
        entity_type,
        old_id: id.to_string(),
        new_id: id.to_string(),
        changed: false,
        updated_references: 0,
        updated_locations: Vec::new(),
    }
}
