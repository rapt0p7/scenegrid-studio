//! Tool schemas for project lifecycle, history, preflight diagnostics, and export.

use serde_json::json;

use super::McpToolDefinition;
use super::common::{
    bool_default_false, empty_object_schema, nullable_number_schema, nullable_string_schema,
    object_schema, string_schema, tool,
};

pub(super) fn lifecycle_tools() -> Vec<McpToolDefinition> {
    vec![
        tool(
            "get_application_status",
            "Returns application identity, Studio/Console boundary info, refresh counter, and MCP transport status.",
            object_schema(
                [(
                    "refresh",
                    json!({
                        "type": "boolean",
                        "default": false,
                        "description": "When true, increments the status refresh counter before returning."
                    }),
                )],
                &[],
            ),
        ),
        tool(
            "create_project",
            "Creates a new active empty Studio project in memory and scopes relative asset paths to the workspace root.",
            object_schema(
                [(
                    "project_name",
                    string_schema("Human-readable project name stored in .studio.json metadata."),
                )],
                &["project_name"],
            ),
        ),
        tool(
            "open_project_file",
            "Opens an existing .studio.json project file inside the workspace boundary and sets it active.",
            object_schema(
                [(
                    "path",
                    string_schema(
                        "Workspace-relative or in-workspace path to the .studio.json file.",
                    ),
                )],
                &["path"],
            ),
        ),
        tool(
            "save_project_file",
            "Saves the active Studio project (including Studio-only metadata) to a .studio.json path inside the workspace boundary.",
            object_schema(
                [(
                    "path",
                    string_schema(
                        "Workspace-relative or in-workspace target .studio.json file path.",
                    ),
                )],
                &["path"],
            ),
        ),
        tool(
            "save_active_project",
            "Saves the active Studio project back to its currently associated .studio.json file path inside the workspace boundary.",
            empty_object_schema(),
        ),
        tool(
            "close_project",
            "Closes the currently active Studio project and clears its in-memory undo/redo history.",
            empty_object_schema(),
        ),
        tool(
            "get_project_snapshot",
            "Returns the full read-only snapshot of the active project (summary, buses, sounds, banks, snapshots, events, rtpc_params, sequencer, music_fsm, assets, diagnostics).",
            empty_object_schema(),
        ),
        update_project_metadata_tool(),
    ]
}

fn update_project_metadata_tool() -> McpToolDefinition {
    tool(
        "update_project_metadata",
        "Updates Studio-only project metadata and workspace paths on the active project.",
        object_schema(
            [
                (
                    "project_name",
                    string_schema("Updated non-empty project name."),
                ),
                (
                    "target_console_version",
                    string_schema("Target @scene-grid/engine version string (e.g. '0.4.0')."),
                ),
                (
                    "target_console_commit",
                    nullable_string_schema("Optional pinned SceneGrid Console commit SHA."),
                ),
                (
                    "source_wav_dir",
                    nullable_string_schema(
                        "Optional in-workspace directory used as default source WAV folder.",
                    ),
                ),
                (
                    "export_output_dir",
                    nullable_string_schema(
                        "Optional in-workspace default directory for WAV package exports.",
                    ),
                ),
            ],
            &["project_name", "target_console_version"],
        ),
    )
}

pub(super) fn history_tools() -> Vec<McpToolDefinition> {
    vec![
        tool(
            "get_history_state",
            "Returns the active project's bounded undo/redo stack summary, labels, revision, and dirty flag.",
            empty_object_schema(),
        ),
        tool(
            "undo",
            "Undoes the most recent project mutation and returns the undone label plus updated history state.",
            empty_object_schema(),
        ),
        tool(
            "redo",
            "Redoes the most recently undone project mutation and returns the redone label plus updated history state.",
            empty_object_schema(),
        ),
    ]
}

pub(super) fn export_tools() -> Vec<McpToolDefinition> {
    vec![
        tool(
            "preflight_diagnostics",
            "Runs preflight validation (including source WAV inspection) and returns structured diagnostics plus error/warning counts.",
            empty_object_schema(),
        ),
        update_export_config_tool(),
        tool(
            "plan_wav_package_export",
            "Validates the active project and returns a dry-run WAV package export plan without writing files.",
            object_schema(
                [(
                    "output_dir",
                    nullable_string_schema(
                        "Optional in-workspace export destination directory (falls back to configured export_output_dir).",
                    ),
                )],
                &[],
            ),
        ),
        tool(
            "export_wav_package",
            "Validates the active project and atomically exports the SceneGrid package and copied WAV assets inside the workspace boundary.",
            object_schema(
                [(
                    "output_dir",
                    nullable_string_schema(
                        "Optional in-workspace export destination directory (falls back to configured export_output_dir).",
                    ),
                )],
                &[],
            ),
        ),
    ]
}

fn update_export_config_tool() -> McpToolDefinition {
    tool(
        "update_export_config",
        "Updates packaging mode, asset base URL, runtime scalars, CLI hand-off, TypeScript registry augmentation, and default export directory.",
        object_schema(
            [
                (
                    "packaging_mode",
                    json!({
                        "type": "string",
                        "enum": ["combined_json", "split_json", "es_type_script_barrel"],
                        "description": "Target export package layout."
                    }),
                ),
                (
                    "asset_base_url",
                    string_schema(
                        "Forward-slash base URL for exported WAV assets (e.g. 'assets').",
                    ),
                ),
                (
                    "emit_bank_id",
                    bool_default_false("Emit redundant 'id' field inside exported bank objects."),
                ),
                (
                    "emit_cli_handoff",
                    bool_default_false("Emit aliases.json CLI hand-off metadata."),
                ),
                (
                    "emit_registry_augmentation",
                    bool_default_false(
                        "Emit opt-in SceneGridRegistry augmentation in TypeScript barrel index.ts.",
                    ),
                ),
                (
                    "export_output_dir",
                    nullable_string_schema("Optional default in-workspace export directory."),
                ),
                (
                    "ram_quota_mb",
                    nullable_number_schema("Optional decoded float32 PCM RAM quota in MiB (> 0)."),
                ),
                (
                    "global_voice_limit",
                    json!({
                        "type": ["integer", "null"],
                        "minimum": 1,
                        "description": "Optional maximum concurrent voice limit (>= 1)."
                    }),
                ),
                (
                    "seed",
                    json!({
                        "type": ["integer", "null"],
                        "minimum": 0,
                        "description": "Optional deterministic PRNG seed."
                    }),
                ),
            ],
            &["packaging_mode", "asset_base_url"],
        ),
    )
}
