//! Boundary crate for future Model Context Protocol (MCP) integration.
//!
//! No MCP server, protocol framing, or network transport is implemented in this foundation
//! phase. This crate depends only on `studio-core` (never on Slint or `scenegrid-studio`) so
//! future MCP tool handlers will invoke the exact same application operations as the desktop UI.

use studio_core::StudioCore;
use studio_core::operations::ApplicationStatus;

/// Adapter boundary through which future MCP tool handlers will call `StudioCore`.
pub struct McpAdapter<'a> {
    core: &'a mut StudioCore,
}

impl<'a> McpAdapter<'a> {
    /// Wraps a mutable reference to `StudioCore`.
    pub fn new(core: &'a mut StudioCore) -> Self {
        Self { core }
    }

    /// Reads the current application status via `StudioCore`.
    pub fn application_status(&self) -> ApplicationStatus {
        self.core.application_status()
    }

    /// Invokes `StudioCore::refresh_status` on behalf of a future MCP tool call.
    pub fn refresh_status(&mut self) -> ApplicationStatus {
        self.core.refresh_status()
    }

    /// Reports the current MCP transport state.
    pub const fn transport_status() -> &'static str {
        "Not implemented (adapter boundary only)"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_adapter_delegates_to_same_core_operations() {
        let mut core = StudioCore::new();
        let expected_initial = core.application_status();

        {
            let mut adapter = McpAdapter::new(&mut core);
            assert_eq!(adapter.application_status(), expected_initial);

            let refreshed = adapter.refresh_status();
            assert_eq!(refreshed.refresh_count, 1);
        }

        assert_eq!(core.application_status().refresh_count, 1);
        assert_eq!(
            McpAdapter::transport_status(),
            "Not implemented (adapter boundary only)"
        );
    }
}
