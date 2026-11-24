//! Explicit boundary for future SceneGrid Console configuration models and export formats.
//!
//! No SceneGrid schemas, validators, or WAV/manifest exporters are implemented in this
//! initialization foundation. Compatibility remains unverified until real SceneGrid Console
//! formats and fixtures are inspected and tested in a subsequent task.

/// Tracks whether SceneGrid Console format compatibility has been verified against real schemas/fixtures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompatibilityStatus {
    /// Schemas and export contracts are intentionally unimplemented and unverified.
    Unverified,
}

impl CompatibilityStatus {
    /// Human-readable status label suitable for UI display and MCP responses.
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Unverified => "Unverified (not implemented)",
        }
    }
}

/// Summary of the current SceneGrid integration boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneGridBoundaryInfo {
    /// Verification state of SceneGrid Console compatibility.
    pub status: CompatibilityStatus,
    /// Explanation of what is deferred at this boundary.
    pub summary: &'static str,
}

/// Returns the current SceneGrid boundary status without inventing schemas or export contracts.
pub const fn boundary_info() -> SceneGridBoundaryInfo {
    SceneGridBoundaryInfo {
        status: CompatibilityStatus::Unverified,
        summary: "SceneGrid configuration schemas, validation rules, and WAV/manifest export are intentionally deferred until real SceneGrid Console formats and fixtures are verified.",
    }
}
