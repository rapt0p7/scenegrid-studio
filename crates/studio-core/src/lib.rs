//! Pure Rust application core for SceneGrid Studio.
//!
//! This crate is intentionally independent of Slint and MCP transport details so every
//! domain operation can be invoked identically by the desktop UI, a future MCP adapter,
//! and headless unit tests.

mod core;
pub mod operations;
pub mod scenegrid;

pub use core::{DEFAULT_MAX_HISTORY_DEPTH, StudioCore};
pub use scenegrid::model::evaluate_rtpc_curve;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenegrid::CompatibilityStatus;

    #[test]
    fn initial_status_reports_local_preflight_boundary() {
        let core = StudioCore::new();
        let status = core.application_status();

        assert_eq!(status.name, "SceneGrid Studio");
        assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(status.refresh_count, 0);
        assert!(status.phase_summary.contains("Milestone 1 MVP active"));
        assert!(status.phase_summary.contains("Slint desktop shell"));
        assert!(
            !status
                .phase_summary
                .contains("desktop editor UI remains deferred")
        );
        assert_eq!(
            status.scenegrid.status,
            CompatibilityStatus::LocalPreflightOnly
        );
        assert_eq!(
            status.scenegrid.status.label(),
            "Milestone 1 (local preflight; external check separate)"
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
