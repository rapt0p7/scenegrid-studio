//! Typed errors returned by the `studio-mcp` workspace boundary and tool dispatcher.

use std::error::Error;
use std::fmt;

use studio_core::operations::OperationError;

/// Error returned when resolving workspace paths or dispatching MCP tool calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpToolError {
    /// Requested tool name is not registered in the MCP tool catalog.
    UnknownTool { name: String },
    /// Provided JSON arguments failed validation or deserialization for `tool`.
    InvalidArguments { tool: String, message: String },
    /// Requested filesystem path escapes the configured workspace root.
    PathOutsideWorkspace {
        requested: String,
        workspace_root: String,
    },
    /// Requested filesystem path is syntactically invalid or missing when required.
    InvalidPath { path: String, reason: String },
    /// Underlying `studio-core` operation returned a domain, validation, or I/O error.
    Operation(OperationError),
}

impl fmt::Display for McpToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTool { name } => write!(f, "unknown MCP tool '{name}'"),
            Self::InvalidArguments { tool, message } => {
                write!(f, "invalid arguments for tool '{tool}': {message}")
            }
            Self::PathOutsideWorkspace {
                requested,
                workspace_root,
            } => write!(
                f,
                "path '{requested}' escapes workspace root '{workspace_root}'"
            ),
            Self::InvalidPath { path, reason } => {
                write!(f, "invalid path '{path}': {reason}")
            }
            Self::Operation(err) => write!(f, "{err}"),
        }
    }
}

impl Error for McpToolError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Operation(err) => Some(err),
            Self::UnknownTool { .. }
            | Self::InvalidArguments { .. }
            | Self::PathOutsideWorkspace { .. }
            | Self::InvalidPath { .. } => None,
        }
    }
}

impl From<OperationError> for McpToolError {
    fn from(value: OperationError) -> Self {
        Self::Operation(value)
    }
}
