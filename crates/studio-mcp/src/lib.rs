//! Boundary crate and stdio JSON-RPC 2.0 server for Model Context Protocol (MCP) integration.
//!
//! Provides full M1–M3, M5.1, M6, and M7 `StudioCore` parity via [`McpAdapter`], a strict [`WorkspaceBoundary`],
//! a deterministic typed tool catalog ([`list_tools`]), [`McpToolDispatcher`] for JSON tool
//! invocation, and [`McpStdioServer`] for newline-delimited stdio JSON-RPC 2.0 MCP transport
//! (`studio-mcp` binary). This crate depends only on `studio-core`, `serde`, and `serde_json`
//! (never on Slint or `scenegrid-studio`).

use std::path::{Path, PathBuf};

use studio_core::StudioCore;
use studio_core::operations::{
    ApplicationStatus, BankUpsertInput, BusUpsertInput, ContainerSoundUpsertInput, DiagnosticView,
    EventAction, EventActionInput, ExportConfigUpdate, ExportOutcomeView, ExportPlanPreview,
    HistoryActionOutcome, HistoryStateView, LayeredSoundUpsertInput, LeafSoundUpsertInput,
    MusicFsmInput, OperationError, ProjectMetadataUpdate, ProjectSnapshotView, RenameEntityOutcome,
    RtpcParamUpsertInput, ScattererSoundUpsertInput, SmartLoopSoundInput, SnapshotBusGainInput,
    SnapshotBusOverrideInput, SwitchSoundUpsertInput, WavAssetUpsertInput,
};
use studio_core::scenegrid::export::{
    ExportBundle, ValidatedWavAsset, WavAssetPlan, WavPackageExportPlan, WavPackageExportResult,
};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, EventConfig, ExportPackagingMode, ExportSettings, RtpcBinding,
    RtpcParamConfig, RtpcTargetProperty, SequencerConfig, SnapshotConfig, SoundConfig,
    StudioProject, WavAssetSpec,
};
use studio_core::scenegrid::validation::ValidationReport;

pub mod boundary;
pub mod dispatcher;
pub mod error;
pub mod protocol;
pub mod schema;
pub mod server;

pub use boundary::WorkspaceBoundary;
pub use dispatcher::McpToolDispatcher;
pub use error::McpToolError;
pub use protocol::{
    ERROR_INVALID_PARAMS, ERROR_INVALID_REQUEST, ERROR_METHOD_NOT_FOUND, ERROR_PARSE,
    ERROR_SERVER_NOT_INITIALIZED, JSONRPC_VERSION, JsonRpcError, JsonRpcId, JsonRpcMessage,
    JsonRpcNotification, JsonRpcRequest, JsonRpcResponse, McpCallToolResult, McpTextContent,
    PROTOCOL_VERSION_2024_11_05, PROTOCOL_VERSION_LATEST, SERVER_NAME, SERVER_VERSION,
    SUPPORTED_PROTOCOL_VERSIONS, negotiate_protocol_version,
};
pub use schema::{McpToolDefinition, list_tools};
pub use server::McpStdioServer;

/// Adapter boundary through which MCP tool handlers call `StudioCore`.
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

    /// Invokes `StudioCore::refresh_status` on behalf of an MCP tool call.
    pub fn refresh_status(&mut self) -> ApplicationStatus {
        self.core.refresh_status()
    }

    /// Creates a new active Studio project via `StudioCore`.
    pub fn create_project(&mut self, project_name: impl Into<String>) -> &StudioProject {
        self.core.create_project(project_name)
    }

    /// Opens a Studio project from JSON via `StudioCore`.
    pub fn open_project_from_str(&mut self, json: &str) -> Result<&StudioProject, OperationError> {
        self.core.open_project_from_str(json)
    }

    /// Reads and opens a Studio project JSON file from disk via `StudioCore`.
    pub fn open_project_file(
        &mut self,
        path: impl AsRef<Path>,
    ) -> Result<&StudioProject, OperationError> {
        self.core.open_project_file(path)
    }

    /// Saves the active Studio project JSON via `StudioCore`.
    pub fn save_project_to_string(&self) -> Result<String, OperationError> {
        self.core.save_project_to_string()
    }

    /// Writes the active Studio project JSON file to disk via `StudioCore`.
    pub fn save_project_file(&mut self, path: impl AsRef<Path>) -> Result<(), OperationError> {
        self.core.save_project_file(path)
    }

    /// Saves the active project to its associated `.studio.json` file path via `StudioCore`.
    pub fn save_active_project(&mut self) -> Result<PathBuf, OperationError> {
        self.core.save_active_project()
    }

    /// Closes the currently open project via `StudioCore`.
    pub fn close_project(&mut self) {
        self.core.close_project();
    }

    /// Returns a read-only view of the currently open project, if any.
    pub fn project(&self) -> Option<&StudioProject> {
        self.core.project()
    }

    /// Returns the base directory used to resolve relative WAV asset source paths, if any.
    pub fn project_dir(&self) -> Option<&Path> {
        self.core.project_dir()
    }

    /// Overrides the base directory used to resolve relative WAV asset source paths.
    pub fn set_project_dir(&mut self, dir: impl Into<PathBuf>) {
        self.core.set_project_dir(dir);
    }

    /// Returns the currently loaded or saved `.studio.json` file path, if any.
    pub fn project_file_path(&self) -> Option<&Path> {
        self.core.project_file_path()
    }

    /// Returns a complete UI/MCP-neutral snapshot of the active project via `StudioCore`.
    pub fn project_snapshot_view(&self) -> Result<ProjectSnapshotView, OperationError> {
        self.core.project_snapshot_view()
    }

    /// Updates Studio project metadata via `StudioCore`.
    pub fn update_project_metadata(
        &mut self,
        update: ProjectMetadataUpdate,
    ) -> Result<(), OperationError> {
        self.core.update_project_metadata(update)
    }

    /// Returns the active project's bounded undo/redo history state via `StudioCore`.
    pub fn history_state(&self) -> HistoryStateView {
        self.core.history_state()
    }

    /// Returns the configured maximum undo history depth via `StudioCore`.
    pub const fn max_history_depth(&self) -> usize {
        self.core.max_history_depth()
    }

    /// Undoes the most recent project mutation via `StudioCore`.
    pub fn undo(&mut self) -> Result<HistoryActionOutcome, OperationError> {
        self.core.undo()
    }

    /// Redoes the most recently undone project mutation via `StudioCore`.
    pub fn redo(&mut self) -> Result<HistoryActionOutcome, OperationError> {
        self.core.redo()
    }

    /// Creates or updates a bus via `StudioCore`.
    pub fn upsert_bus_from_input(&mut self, input: BusUpsertInput) -> Result<(), OperationError> {
        self.core.upsert_bus_from_input(input)
    }

    /// Removes an existing bus via `StudioCore`.
    pub fn remove_bus(&mut self, id: &str) -> Result<BusConfig, OperationError> {
        self.core.remove_bus(id)
    }

    /// Atomically renames a bus and updates all cross-references via `StudioCore`.
    pub fn rename_bus(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        self.core.rename_bus(old_id, new_id)
    }

    /// Removes one send edge from an existing bus via `StudioCore`.
    pub fn remove_bus_send(
        &mut self,
        bus_id: &str,
        target_bus: &str,
    ) -> Result<(), OperationError> {
        self.core.remove_bus_send(bus_id, target_bus)
    }

    /// Creates or updates a leaf sound, optional WAV asset, and bank membership via `StudioCore`.
    pub fn upsert_leaf_sound_from_input(
        &mut self,
        input: LeafSoundUpsertInput,
    ) -> Result<(), OperationError> {
        self.core.upsert_leaf_sound_from_input(input)
    }

    /// Creates or updates a `Container` composite sound via `StudioCore`.
    pub fn upsert_container_sound_from_input(
        &mut self,
        input: ContainerSoundUpsertInput,
    ) -> Result<(), OperationError> {
        self.core.upsert_container_sound_from_input(input)
    }

    /// Creates or updates a `Layered` composite sound and optional single-bank membership via `StudioCore`.
    pub fn upsert_layered_sound_from_input(
        &mut self,
        input: LayeredSoundUpsertInput,
    ) -> Result<(), OperationError> {
        self.core.upsert_layered_sound_from_input(input)
    }

    /// Creates or updates a `Switch` composite sound via `StudioCore`.
    pub fn upsert_switch_sound_from_input(
        &mut self,
        input: SwitchSoundUpsertInput,
    ) -> Result<(), OperationError> {
        self.core.upsert_switch_sound_from_input(input)
    }

    /// Creates or updates a `Scatterer` composite sound via `StudioCore`.
    pub fn upsert_scatterer_sound_from_input(
        &mut self,
        input: ScattererSoundUpsertInput,
    ) -> Result<(), OperationError> {
        self.core.upsert_scatterer_sound_from_input(input)
    }

    /// Creates or updates a `SmartLoop` sound via `StudioCore`.
    pub fn upsert_smart_loop_sound_from_input(
        &mut self,
        input: SmartLoopSoundInput,
    ) -> Result<(), OperationError> {
        self.core.upsert_smart_loop_sound_from_input(input)
    }

    /// Atomically renames a region inside a `SmartLoop` sound via `StudioCore`.
    pub fn rename_smart_loop_region(
        &mut self,
        sound_id: &str,
        old_region_id: &str,
        new_region_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        self.core
            .rename_smart_loop_region(sound_id, old_region_id, new_region_id)
    }

    /// Sets the optional top-level sequencer timing configuration via `StudioCore`.
    pub fn set_sequencer_config(&mut self, config: SequencerConfig) -> Result<(), OperationError> {
        self.core.set_sequencer_config(config)
    }

    /// Clears the optional top-level sequencer timing configuration via `StudioCore`.
    pub fn clear_sequencer_config(&mut self) -> Result<(), OperationError> {
        self.core.clear_sequencer_config()
    }

    /// Sets the optional top-level Interactive Music FSM (`musicFSM`) via `StudioCore`.
    pub fn set_music_fsm(&mut self, input: MusicFsmInput) -> Result<(), OperationError> {
        self.core.set_music_fsm(input)
    }

    /// Clears the optional top-level Interactive Music FSM (`musicFSM`) via `StudioCore`.
    pub fn clear_music_fsm(&mut self) -> Result<(), OperationError> {
        self.core.clear_music_fsm()
    }

    /// Atomically renames a state inside `musicFSM` via `StudioCore`.
    pub fn rename_music_state(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        self.core.rename_music_state(old_id, new_id)
    }

    /// Removes an existing sound via `StudioCore`.
    pub fn remove_sound(&mut self, id: &str) -> Result<SoundConfig, OperationError> {
        self.core.remove_sound(id)
    }

    /// Atomically renames a sound and updates all cross-references via `StudioCore`.
    pub fn rename_sound(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        self.core.rename_sound(old_id, new_id)
    }

    /// Registers or updates an authored WAV source asset reference via `StudioCore`.
    pub fn upsert_wav_asset_from_input(
        &mut self,
        input: WavAssetUpsertInput,
    ) -> Result<(), OperationError> {
        self.core.upsert_wav_asset_from_input(input)
    }

    /// Removes an existing WAV asset reference via `StudioCore`.
    pub fn remove_wav_asset(&mut self, stem: &str) -> Result<WavAssetSpec, OperationError> {
        self.core.remove_wav_asset(stem)
    }

    /// Creates or updates a named bank via `StudioCore`.
    pub fn upsert_bank_from_input(&mut self, input: BankUpsertInput) -> Result<(), OperationError> {
        self.core.upsert_bank_from_input(input)
    }

    /// Removes an existing bank via `StudioCore`.
    pub fn remove_bank(&mut self, id: &str) -> Result<BankConfig, OperationError> {
        self.core.remove_bank(id)
    }

    /// Atomically renames a bank and updates all cross-references via `StudioCore`.
    pub fn rename_bank(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        self.core.rename_bank(old_id, new_id)
    }

    /// Assigns an existing sound ID to an existing bank via `StudioCore`.
    pub fn assign_sound_to_bank(
        &mut self,
        bank_id: &str,
        sound_id: &str,
    ) -> Result<(), OperationError> {
        self.core.assign_sound_to_bank(bank_id, sound_id)
    }

    /// Creates or replaces a full snapshot bus override via `StudioCore`.
    pub fn upsert_snapshot_bus_override(
        &mut self,
        input: SnapshotBusOverrideInput,
    ) -> Result<(), OperationError> {
        self.core.upsert_snapshot_bus_override(input)
    }

    /// Creates or updates a single bus gain inside a snapshot via `StudioCore`.
    pub fn upsert_snapshot_bus_gain(
        &mut self,
        input: SnapshotBusGainInput,
    ) -> Result<(), OperationError> {
        self.core.upsert_snapshot_bus_gain(input)
    }

    /// Removes a single send override entry from an existing snapshot bus override via `StudioCore`.
    pub fn remove_snapshot_bus_send(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        target_bus: &str,
    ) -> Result<(), OperationError> {
        self.core
            .remove_snapshot_bus_send(snapshot_id, bus_id, target_bus)
    }

    /// Removes one bus override from an existing snapshot via `StudioCore`.
    pub fn remove_snapshot_bus_gain(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
    ) -> Result<(), OperationError> {
        self.core.remove_snapshot_bus_gain(snapshot_id, bus_id)
    }

    /// Removes an existing snapshot via `StudioCore`.
    pub fn remove_snapshot(&mut self, id: &str) -> Result<SnapshotConfig, OperationError> {
        self.core.remove_snapshot(id)
    }

    /// Atomically renames a snapshot and updates all cross-references via `StudioCore`.
    pub fn rename_snapshot(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        self.core.rename_snapshot(old_id, new_id)
    }

    /// Adds or replaces an event action via `StudioCore`'s single-action helper.
    pub fn upsert_event_action(&mut self, input: EventActionInput) -> Result<(), OperationError> {
        self.core.upsert_event_action(input)
    }

    /// Appends an action to an event via `StudioCore`, returning its zero-based index.
    pub fn append_event_action(
        &mut self,
        input: EventActionInput,
    ) -> Result<usize, OperationError> {
        self.core.append_event_action(input)
    }

    /// Replaces the event action at `action_index` via `StudioCore`.
    pub fn update_event_action_at(
        &mut self,
        action_index: usize,
        input: EventActionInput,
    ) -> Result<(), OperationError> {
        self.core.update_event_action_at(action_index, input)
    }

    /// Removes the event action at `action_index` via `StudioCore`.
    pub fn remove_event_action_at(
        &mut self,
        event_id: &str,
        action_index: usize,
    ) -> Result<EventAction, OperationError> {
        self.core.remove_event_action_at(event_id, action_index)
    }

    /// Moves the event action at `action_index` one slot earlier or later via `StudioCore`.
    pub fn move_event_action(
        &mut self,
        event_id: &str,
        action_index: usize,
        move_earlier: bool,
    ) -> Result<Option<usize>, OperationError> {
        self.core
            .move_event_action(event_id, action_index, move_earlier)
    }

    /// Removes an existing event via `StudioCore`.
    pub fn remove_event(&mut self, id: &str) -> Result<EventConfig, OperationError> {
        self.core.remove_event(id)
    }

    /// Atomically renames an event and updates all cross-references via `StudioCore`.
    pub fn rename_event(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        self.core.rename_event(old_id, new_id)
    }

    /// Creates or updates a global RTPC parameter declaration via `StudioCore`.
    pub fn upsert_rtpc_param_from_input(
        &mut self,
        input: RtpcParamUpsertInput,
    ) -> Result<(), OperationError> {
        self.core.upsert_rtpc_param_from_input(input)
    }

    /// Removes an existing global RTPC parameter declaration via `StudioCore`.
    pub fn remove_rtpc_param(&mut self, id: &str) -> Result<RtpcParamConfig, OperationError> {
        self.core.remove_rtpc_param(id)
    }

    /// Atomically renames a global RTPC parameter and updates all cross-references via `StudioCore`.
    pub fn rename_rtpc(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        self.core.rename_rtpc(old_id, new_id)
    }

    /// Inserts or replaces an inline RTPC binding on a base bus via `StudioCore`.
    pub fn upsert_bus_rtpc_binding(
        &mut self,
        bus_id: &str,
        target: RtpcTargetProperty,
        binding: RtpcBinding,
    ) -> Result<(), OperationError> {
        self.core.upsert_bus_rtpc_binding(bus_id, target, binding)
    }

    /// Removes an inline RTPC binding from a base bus via `StudioCore`.
    pub fn remove_bus_rtpc_binding(
        &mut self,
        bus_id: &str,
        target: RtpcTargetProperty,
    ) -> Result<RtpcBinding, OperationError> {
        self.core.remove_bus_rtpc_binding(bus_id, target)
    }

    /// Inserts or replaces an inline RTPC binding on an existing snapshot bus override via `StudioCore`.
    pub fn upsert_snapshot_bus_rtpc_binding(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        target: RtpcTargetProperty,
        binding: RtpcBinding,
    ) -> Result<(), OperationError> {
        self.core
            .upsert_snapshot_bus_rtpc_binding(snapshot_id, bus_id, target, binding)
    }

    /// Removes an inline RTPC binding from an existing snapshot bus override via `StudioCore`.
    pub fn remove_snapshot_bus_rtpc_binding(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        target: RtpcTargetProperty,
    ) -> Result<RtpcBinding, OperationError> {
        self.core
            .remove_snapshot_bus_rtpc_binding(snapshot_id, bus_id, target)
    }

    /// Inserts or replaces an inline RTPC binding on an eligible sound via `StudioCore`.
    pub fn upsert_sound_rtpc_binding(
        &mut self,
        sound_id: &str,
        target: RtpcTargetProperty,
        binding: RtpcBinding,
    ) -> Result<(), OperationError> {
        self.core
            .upsert_sound_rtpc_binding(sound_id, target, binding)
    }

    /// Removes an inline RTPC binding from a sound via `StudioCore`.
    pub fn remove_sound_rtpc_binding(
        &mut self,
        sound_id: &str,
        target: RtpcTargetProperty,
    ) -> Result<RtpcBinding, OperationError> {
        self.core.remove_sound_rtpc_binding(sound_id, target)
    }

    /// Sets the export packaging mode via `StudioCore`.
    pub fn set_export_packaging_mode(
        &mut self,
        mode: ExportPackagingMode,
    ) -> Result<(), OperationError> {
        self.core.set_export_packaging_mode(mode)
    }

    /// Replaces the export settings on the active project via `StudioCore`.
    pub fn set_export_settings(&mut self, settings: ExportSettings) -> Result<(), OperationError> {
        self.core.set_export_settings(settings)
    }

    /// Updates export packaging settings, runtime scalars, and destination directory via `StudioCore`.
    pub fn update_export_config(
        &mut self,
        update: ExportConfigUpdate,
    ) -> Result<(), OperationError> {
        self.core.update_export_config(update)
    }

    /// Runs Milestone 1 preflight validation via `StudioCore`.
    pub fn preflight_validate(&self) -> Result<ValidationReport, OperationError> {
        self.core.preflight_validate()
    }

    /// Runs preflight validation and returns structured `DiagnosticView` records via `StudioCore`.
    pub fn preflight_diagnostics_view(&self) -> Result<Vec<DiagnosticView>, OperationError> {
        self.core.preflight_diagnostics_view()
    }

    /// Plans deterministic WAV assets via `StudioCore`.
    pub fn plan_wav_assets(&self) -> Result<WavAssetPlan, OperationError> {
        self.core.plan_wav_assets()
    }

    /// Exports the active project via `StudioCore`.
    pub fn export_project(&self) -> Result<ExportBundle, OperationError> {
        self.core.export_project()
    }

    /// Validates, exports, and writes generated files (without copying WAVs) via `StudioCore`.
    pub fn export_project_to_dir(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<ExportBundle, OperationError> {
        self.core.export_project_to_dir(output_dir)
    }

    /// Validates an authored WAV asset on disk via `StudioCore`.
    pub fn validate_wav_asset(&self, stem: &str) -> Result<ValidatedWavAsset, OperationError> {
        self.core.validate_wav_asset(stem)
    }

    /// Builds a dry-run WAV package export plan via `StudioCore`.
    pub fn plan_wav_package_export(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<WavPackageExportPlan, OperationError> {
        self.core.plan_wav_package_export(output_dir)
    }

    /// Builds a dry-run WAV package export preview via `StudioCore`.
    pub fn plan_wav_package_preview(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<ExportPlanPreview, OperationError> {
        self.core.plan_wav_package_preview(output_dir)
    }

    /// Executes an atomic WAV package export via `StudioCore`.
    pub fn export_wav_package(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<WavPackageExportResult, OperationError> {
        self.core.export_wav_package(output_dir)
    }

    /// Executes preflight validation and transactional WAV package export via `StudioCore`.
    pub fn export_wav_package_view(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<ExportOutcomeView, OperationError> {
        self.core.export_wav_package_view(output_dir)
    }

    /// Reports the current MCP transport state.
    pub const fn transport_status() -> &'static str {
        "Active (stdio JSON-RPC 2.0 MCP server)"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_core::scenegrid::model::{BankConfig, BusConfig, SoundConfig, WavAssetSpec};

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
            "Active (stdio JSON-RPC 2.0 MCP server)"
        );
    }

    #[test]
    fn mcp_adapter_delegates_project_validation_and_export() {
        let mut core = StudioCore::new();
        core.create_project("mcp-roundtrip");
        core.add_bus("master", BusConfig::new(1.0)).unwrap();
        core.add_wav_asset(WavAssetSpec::new("ping", 1.0, 1, 48_000))
            .unwrap();
        core.add_sound("ping", SoundConfig::leaf("master", "ping"))
            .unwrap();
        core.add_bank("core", BankConfig::new(vec!["ping".to_string()]))
            .unwrap();

        let direct_export = core.export_project().unwrap();

        let adapter = McpAdapter::new(&mut core);
        let report = adapter.preflight_validate().unwrap();
        assert!(report.is_valid());

        let plan = adapter.plan_wav_assets().unwrap();
        assert_eq!(plan.assets.len(), 1);
        assert_eq!(plan.assets[0].relative_path, "assets/ping.wav");

        let mcp_export = adapter.export_project().unwrap();
        assert_eq!(mcp_export, direct_export);
    }

    #[test]
    fn mcp_adapter_delegates_wav_package_validation_and_planning() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp_dir = std::env::temp_dir().join(format!(
            "scenegrid-studio-mcp-wav-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let mut wav = Vec::new();
        let data_bytes = 48_000u32 * 2;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(4 + 24 + 8 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&48_000u32.to_le_bytes());
        wav.extend_from_slice(&96_000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.resize(wav.len() + data_bytes as usize, 0u8);
        std::fs::write(tmp_dir.join("ping.wav"), wav).unwrap();

        let mut core = StudioCore::new();
        core.create_project("mcp-wav");
        core.set_project_dir(&tmp_dir);
        core.add_bus("master", BusConfig::new(1.0)).unwrap();
        core.add_wav_asset(WavAssetSpec::with_source(
            "ping", "ping.wav", 1.0, 1, 48_000,
        ))
        .unwrap();
        core.add_sound("ping", SoundConfig::leaf("master", "ping"))
            .unwrap();
        core.add_bank("core", BankConfig::new(vec!["ping".to_string()]))
            .unwrap();

        let export_out = tmp_dir.join("out");
        let direct_plan = core.plan_wav_package_export(&export_out).unwrap();
        let adapter = McpAdapter::new(&mut core);
        assert_eq!(
            adapter.validate_wav_asset("ping").unwrap().sample_frames,
            48_000
        );
        assert_eq!(
            adapter.plan_wav_package_export(&export_out).unwrap(),
            direct_plan
        );
        let result = adapter.export_wav_package(&export_out).unwrap();
        assert!(export_out.join("assets/ping.wav").is_file());
        assert_eq!(result.copied_wavs.len(), 1);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
