//! Deterministic MCP tool catalog and Draft-07 / MCP-compatible JSON Schemas.

use serde::{Deserialize, Serialize};
use serde_json::Value;

mod common;
mod events;
mod mixer;
mod music;
mod project_export;
mod rtpc;
mod sounds;

/// Metadata and JSON Schema describing a single callable MCP tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpToolDefinition {
    pub name: String,
    pub description: String,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

/// Returns the deterministic catalog of all M1–M8.2a MCP tools exposed by `studio-mcp`.
pub fn list_tools() -> Vec<McpToolDefinition> {
    let mut tools = Vec::with_capacity(60);
    // Lifecycle & Status (8)
    tools.extend(project_export::lifecycle_tools());
    // History (M3.7a) (3)
    tools.extend(project_export::history_tools());
    // Buses (M1 + M3.1 + M5.1) (4)
    tools.extend(mixer::bus_tools());
    // Sounds & WAV Assets (M1 + M3.4a + M5.1 + M6.1a + M6.2a + M8.1a) (11)
    tools.extend(sounds::sound_tools());
    // Banks (M1 + M5.1) (4)
    tools.extend(mixer::bank_tools());
    // Snapshots (M1 + M2 + M3.3a + M5.1) (6)
    tools.extend(mixer::snapshot_tools());
    // Events (M1 + M2 + M3.5a + M5.1 + M7.1a + M8.2a) (6)
    tools.extend(events::event_tools());
    // RTPC Parameters & Inline Bindings (M7.1a + M7.2) (9)
    tools.extend(rtpc::rtpc_tools());
    // Sequencer (M8.1a) (2)
    tools.extend(music::sequencer_tools());
    // Music FSM (M8.2a) (3)
    tools.extend(music::music_fsm_tools());
    // Validation & Export (M1 + M2 + M3.6) (4)
    tools.extend(project_export::export_tools());
    tools
}
