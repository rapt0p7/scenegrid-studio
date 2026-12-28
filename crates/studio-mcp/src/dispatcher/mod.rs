//! Typed JSON tool dispatcher delegating all M1–M3 operations to `StudioCore`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use studio_core::StudioCore;

use crate::McpAdapter;
use crate::boundary::WorkspaceBoundary;
use crate::error::McpToolError;
use crate::schema::{McpToolDefinition, list_tools};

mod args;
mod events;
mod export;
mod mixer;
mod music;
mod project;
mod rtpc;
mod sounds;

/// Internal dispatch result allowing domain modules to claim a tool or pass arguments forward.
pub(super) enum DispatchOutcome {
    Handled(Result<Value, McpToolError>),
    NotHandled(Value),
}

type DomainDispatchFn = fn(&mut McpToolDispatcher, &str, Value) -> DispatchOutcome;

const DOMAIN_DISPATCHERS: &[DomainDispatchFn] = &[
    McpToolDispatcher::dispatch_project,
    McpToolDispatcher::dispatch_mixer,
    McpToolDispatcher::dispatch_sounds,
    McpToolDispatcher::dispatch_events,
    McpToolDispatcher::dispatch_rtpc,
    McpToolDispatcher::dispatch_music,
    McpToolDispatcher::dispatch_export,
];

/// Stateful MCP tool session combining `StudioCore` with a strict `WorkspaceBoundary`.
#[derive(Debug)]
pub struct McpToolDispatcher {
    pub(super) core: StudioCore,
    pub(super) boundary: WorkspaceBoundary,
}

impl McpToolDispatcher {
    /// Creates a new `McpToolDispatcher` rooted at `workspace_root` with a fresh `StudioCore`.
    pub fn new(workspace_root: impl AsRef<Path>) -> Result<Self, McpToolError> {
        let boundary = WorkspaceBoundary::new(workspace_root)?;
        Ok(Self {
            core: StudioCore::new(),
            boundary,
        })
    }

    /// Creates a dispatcher from an existing `StudioCore` and `WorkspaceBoundary`.
    pub const fn with_core(core: StudioCore, boundary: WorkspaceBoundary) -> Self {
        Self { core, boundary }
    }

    /// Returns the active workspace boundary.
    pub const fn boundary(&self) -> &WorkspaceBoundary {
        &self.boundary
    }

    /// Returns a shared reference to the underlying `StudioCore`.
    pub const fn core(&self) -> &StudioCore {
        &self.core
    }

    /// Returns a mutable reference to the underlying `StudioCore`.
    pub const fn core_mut(&mut self) -> &mut StudioCore {
        &mut self.core
    }

    /// Borrows `StudioCore` through `McpAdapter`.
    pub fn adapter(&mut self) -> McpAdapter<'_> {
        McpAdapter::new(&mut self.core)
    }

    /// Returns the deterministic catalog of MCP tool definitions and Draft-07 input schemas.
    pub fn list_tools(&self) -> Vec<McpToolDefinition> {
        list_tools()
    }

    /// Reports the current MCP transport state.
    pub const fn transport_status() -> &'static str {
        McpAdapter::transport_status()
    }

    /// Validates arguments, enforces workspace path safety, and delegates to `StudioCore`.
    pub fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let mut pending = arguments;
        for dispatch in DOMAIN_DISPATCHERS {
            match dispatch(self, name, pending) {
                DispatchOutcome::Handled(result) => return result,
                DispatchOutcome::NotHandled(unconsumed) => pending = unconsumed,
            }
        }
        Err(McpToolError::UnknownTool {
            name: name.to_string(),
        })
    }

    pub(super) fn active_base_dir(&self) -> PathBuf {
        self.core
            .project_dir()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.boundary.display_root())
    }

    pub(super) fn verify_optional_workspace_path(
        &self,
        raw: Option<&str>,
    ) -> Result<(), McpToolError> {
        let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(());
        };
        let base_dir = self.active_base_dir();
        self.boundary.resolve_target_path_from(&base_dir, trimmed)?;
        Ok(())
    }
}
