//! SceneGrid Console compatibility contract, validation, asset planning, and export modules.
//!
//! Targets the audited `rapt0p7/scenegrid-console` Milestone 1 contract at commit
//! `5792402dde290faf7961af23237f1aff69117c25` (`@scene-grid/engine@0.4.0`).
//! External `@scene-grid/engine` compatibility checks remain decoupled in `tools/compat-verify/`.

pub mod export;
pub mod model;
pub mod pcm;
pub mod validation;
pub mod wav;

/// Tracks whether SceneGrid Console format compatibility has been verified for exported payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompatibilityStatus {
    /// Schemas and export contracts are not implemented.
    Unverified,
    /// Milestone 1 pure-Rust preflight validation targets the pinned commit; external Node verification runs separately.
    LocalPreflightOnly,
}

impl CompatibilityStatus {
    /// Human-readable status label suitable for UI display and MCP responses.
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Unverified => "Unverified (not implemented)",
            Self::LocalPreflightOnly => "Milestone 1 (local preflight; external check separate)",
        }
    }
}

/// Summary of the current SceneGrid integration boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneGridBoundaryInfo {
    /// Verification state of SceneGrid Console compatibility.
    pub status: CompatibilityStatus,
    /// Target SceneGrid engine version this core aligns with.
    pub target_console_version: &'static str,
    /// Pinned upstream commit SHA for contract parity.
    pub pinned_commit_sha: &'static str,
    /// Explanation of supported and deferred scope at this boundary.
    pub summary: &'static str,
}

/// Returns the current SceneGrid boundary status for Milestone 1.
pub const fn boundary_info() -> SceneGridBoundaryInfo {
    SceneGridBoundaryInfo {
        status: CompatibilityStatus::LocalPreflightOnly,
        target_console_version: model::PINNED_SCENEGRID_ENGINE_VERSION,
        pinned_commit_sha: model::PINNED_SCENEGRID_COMMIT_SHA,
        summary: "Milestone 1 core (buses, leaf sounds, banks, snapshots, events, WAV manifests, and 3 export formats) runs pure-Rust preflight checks against the pinned 0.4.0 contract. Run external @scene-grid/engine verification separately.",
    }
}
