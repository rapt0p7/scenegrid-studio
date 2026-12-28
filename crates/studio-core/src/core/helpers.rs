//! Shared identifier and normalization helpers for `StudioCore` operations.

use crate::operations::OperationError;
use crate::scenegrid::model::RtpcBinding;
use crate::scenegrid::validation::EntityType;

pub(super) fn ensure_non_empty_id(entity_type: EntityType, id: &str) -> Result<(), OperationError> {
    if id.trim().is_empty() {
        return Err(OperationError::InvalidIdentifier {
            entity_type,
            id: id.to_string(),
        });
    }
    Ok(())
}

pub(super) fn normalize_optional_trimmed(raw: Option<String>) -> Option<String> {
    raw.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

pub(super) fn normalize_rtpc_binding(mut binding: RtpcBinding) -> RtpcBinding {
    binding.game_param = binding.game_param.trim().to_string();
    binding.send_target_bus = binding.send_target_bus.map(|s| s.trim().to_string());
    binding
}
