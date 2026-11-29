//! Shared application operation models and error types exposed to UI and MCP adapters.

use std::error::Error;
use std::fmt;

use crate::scenegrid::SceneGridBoundaryInfo;
use crate::scenegrid::validation::{EntityType, ValidationReport};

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

/// Uniform error type returned by `StudioCore` UI/MCP-neutral service operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationError {
    /// Operation requires an open project, but none is currently loaded.
    NoActiveProject,
    /// Attempted to add an entity whose identifier already exists in the active project.
    EntityAlreadyExists { entity_type: EntityType, id: String },
    /// Attempted to update, remove, or link an entity identifier that does not exist.
    EntityNotFound { entity_type: EntityType, id: String },
    /// Supplied entity identifier is empty or malformed for CRUD insertion.
    InvalidIdentifier { entity_type: EntityType, id: String },
    /// Preflight validation failed with one or more structured errors.
    ValidationFailed(ValidationReport),
    /// Project JSON serialization or deserialization failed.
    Serialization(String),
    /// Filesystem read or write failed.
    Io(String),
}

impl fmt::Display for OperationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoActiveProject => write!(f, "no active project is loaded"),
            Self::EntityAlreadyExists { entity_type, id } => {
                write!(f, "{entity_type:?} '{id}' already exists")
            }
            Self::EntityNotFound { entity_type, id } => {
                write!(f, "{entity_type:?} '{id}' was not found")
            }
            Self::InvalidIdentifier { entity_type, id } => {
                write!(f, "invalid {entity_type:?} identifier '{id}'")
            }
            Self::ValidationFailed(report) => {
                let error_count = report.errors().count();
                write!(f, "preflight validation failed with {error_count} error(s)")
            }
            Self::Serialization(msg) => write!(f, "serialization error: {msg}"),
            Self::Io(msg) => write!(f, "I/O error: {msg}"),
        }
    }
}

impl Error for OperationError {}
