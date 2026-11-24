//! Pure Rust application core for SceneGrid Studio.
//!
//! This crate is intentionally independent of Slint and MCP transport details so every
//! domain operation can be invoked identically by the desktop UI, a future MCP adapter,
//! and headless unit tests.

pub mod operations;
pub mod scenegrid;

use operations::ApplicationStatus;

/// Stateful application core shared across UI and MCP adapters.
#[derive(Debug, Default)]
pub struct StudioCore {
    refresh_count: u64,
}

impl StudioCore {
    /// Creates a new `StudioCore` instance in its initial foundation state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current application status snapshot.
    pub fn application_status(&self) -> ApplicationStatus {
        ApplicationStatus {
            name: "SceneGrid Studio",
            version: env!("CARGO_PKG_VERSION"),
            tagline: "Authoring and export workstation for SceneGrid Console (foundation shell)",
            phase_summary: "Initial project foundation only: configuration editors, WAV asset pipelines, validation rules, and audio playback are not implemented yet.",
            refresh_count: self.refresh_count,
            scenegrid: scenegrid::boundary_info(),
            mcp_summary: "UI actions and future MCP tools route through this shared studio-core boundary. No MCP server or transport is active in this phase.",
        }
    }

    /// Refreshes and returns the application status snapshot, incrementing the check counter.
    pub fn refresh_status(&mut self) -> ApplicationStatus {
        self.refresh_count += 1;
        self.application_status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenegrid::CompatibilityStatus;

    #[test]
    fn initial_status_reports_unverified_scenegrid_boundary() {
        let core = StudioCore::new();
        let status = core.application_status();

        assert_eq!(status.name, "SceneGrid Studio");
        assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(status.refresh_count, 0);
        assert_eq!(status.scenegrid.status, CompatibilityStatus::Unverified);
        assert_eq!(
            status.scenegrid.status.label(),
            "Unverified (not implemented)"
        );
    }

    #[test]
    fn refresh_status_increments_counter() {
        let mut core = StudioCore::new();

        let first = core.refresh_status();
        assert_eq!(first.refresh_count, 1);

        let second = core.refresh_status();
        assert_eq!(second.refresh_count, 2);
        assert_eq!(core.application_status().refresh_count, 2);
    }
}
