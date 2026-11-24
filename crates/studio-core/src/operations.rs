//! Shared application operation models exposed to both the desktop UI and future MCP adapters.

use crate::scenegrid::SceneGridBoundaryInfo;

/// Snapshot of application identity, scope, and boundary status returned by core operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicationStatus {
    pub name: &'static str,
    pub version: &'static str,
    pub tagline: &'static str,
    pub phase_summary: &'static str,
    pub refresh_count: u64,
    pub scenegrid: SceneGridBoundaryInfo,
    pub mcp_summary: &'static str,
}
