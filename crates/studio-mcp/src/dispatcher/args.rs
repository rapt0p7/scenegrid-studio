//! Shared argument parsing, JSON serialization, and common DTOs for MCP dispatchers.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use studio_core::operations::{
    ApplicationStatus, HistoryStateView, OperationError, RenameEntityOutcome,
};
use studio_core::scenegrid::CompatibilityStatus;

use crate::McpAdapter;
use crate::error::McpToolError;

pub(super) fn parse_args<T: DeserializeOwned>(
    tool: &str,
    arguments: Value,
) -> Result<T, McpToolError> {
    let normalized = match arguments {
        Value::Null => Value::Object(Map::new()),
        Value::Object(_) => arguments,
        other => {
            return Err(McpToolError::InvalidArguments {
                tool: tool.to_string(),
                message: format!("expected JSON object arguments, got {other}"),
            });
        }
    };
    serde_json::from_value(normalized).map_err(|err| McpToolError::InvalidArguments {
        tool: tool.to_string(),
        message: err.to_string(),
    })
}

pub(super) fn to_json_value<T: Serialize>(value: T) -> Result<Value, McpToolError> {
    serde_json::to_value(value).map_err(|err| OperationError::Serialization(err.to_string()).into())
}

pub(super) fn rename_outcome_json(
    outcome: RenameEntityOutcome,
    history: HistoryStateView,
) -> Value {
    json!({
        "entity_type": outcome.entity_type,
        "old_id": outcome.old_id,
        "new_id": outcome.new_id,
        "changed": outcome.changed,
        "updated_references": outcome.updated_references,
        "updated_locations": outcome.updated_locations,
        "history": history,
    })
}

#[derive(Serialize)]
pub(super) struct ApplicationStatusView {
    name: &'static str,
    version: &'static str,
    tagline: &'static str,
    phase_summary: &'static str,
    refresh_count: u64,
    scenegrid: SceneGridBoundaryView,
    mcp_summary: &'static str,
    transport_status: &'static str,
}

#[derive(Serialize)]
pub(super) struct SceneGridBoundaryView {
    status: &'static str,
    status_label: &'static str,
    target_console_version: &'static str,
    pinned_commit_sha: &'static str,
    summary: &'static str,
}

impl ApplicationStatusView {
    pub(super) fn from_core(status: ApplicationStatus) -> Self {
        let status_token = match status.scenegrid.status {
            CompatibilityStatus::Unverified => "unverified",
            CompatibilityStatus::LocalPreflightOnly => "local_preflight_only",
        };
        Self {
            name: status.name,
            version: status.version,
            tagline: status.tagline,
            phase_summary: status.phase_summary,
            refresh_count: status.refresh_count,
            scenegrid: SceneGridBoundaryView {
                status: status_token,
                status_label: status.scenegrid.status.label(),
                target_console_version: status.scenegrid.target_console_version,
                pinned_commit_sha: status.scenegrid.pinned_commit_sha,
                summary: status.scenegrid.summary,
            },
            mcp_summary: status.mcp_summary,
            transport_status: McpAdapter::transport_status(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EmptyArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PathArg {
    pub(super) path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IdArg {
    pub(super) id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RenameEntityArgs {
    pub(super) old_id: String,
    pub(super) new_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StemArg {
    pub(super) stem: String,
}
