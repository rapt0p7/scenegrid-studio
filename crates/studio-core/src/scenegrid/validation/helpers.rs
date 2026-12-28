//! Shared validation constants and cross-domain primitive validators.

use crate::scenegrid::model::QuantizeType;

use super::{DiagnosticCode, EntityType, ValidationReport};

/// Upper bound for numeric snapshot send overrides matching Section 10.2 of
/// `docs/SCENEGRID-COMPATIBILITY.md` (`MixerStateResolver.resolveSends()` clamps
/// resolved send values to `[0, 4]`).
pub(super) const MAX_SNAPSHOT_SEND_MULTIPLIER: f64 = 4.0;
pub(super) const SPATIAL_MIN_REF_DISTANCE: f64 = 0.1;
pub(super) const SPATIAL_MAX_REF_DISTANCE: f64 = 10_000.0;
pub(super) const SPATIAL_DEFAULT_REF_DISTANCE: f64 = 1.0;
pub(super) const SPATIAL_MAX_DISTANCE: f64 = 100_000.0;
pub(super) const SPATIAL_MIN_ROLLOFF_FACTOR: f64 = 0.0;
pub(super) const SPATIAL_MAX_ROLLOFF_FACTOR: f64 = 10.0;

/// Validates a `QuantizeType` value against Console `QuantizeRule` (Section 13.1/13.4).
pub(super) fn validate_quantize(
    quantize: &QuantizeType,
    entity_type: EntityType,
    entity_id: &str,
    field_path: &str,
    report: &mut ValidationReport,
) {
    if let QuantizeType::ExactPulse { pulse_offset } = quantize
        && (!pulse_offset.is_finite() || *pulse_offset < 0.0 || pulse_offset.fract() != 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidQuantize,
            entity_type,
            entity_id,
            format!("{field_path}.pulseOffset"),
            format!(
                "QuantizeType ExactPulse.pulseOffset must be a finite non-negative integer, got {pulse_offset}."
            ),
        );
    }
}
