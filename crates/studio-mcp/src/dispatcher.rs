//! Typed JSON tool dispatcher delegating all M1–M3 operations to `StudioCore`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use studio_core::StudioCore;
use studio_core::operations::{
    ApplicationStatus, BankUpsertInput, BusFilterConfig, BusSidechainConfig, BusUpsertInput,
    ContainerMode, ContainerSoundUpsertInput, ContainerSourceItem, EventActionCondition,
    EventActionInput, ExportConfigUpdate, HistoryStateView, LayerConfig, LayeredSoundUpsertInput,
    LeafSoundUpsertInput, MusicFsmInput, MusicStateNode, MusicTransitionEdge,
    MusicTransitionOptions, OperationError, PackagingModeOption, ProjectMetadataUpdate,
    QuantizeType, RenameEntityOutcome, RtpcBinding, RtpcParamUpsertInput, RtpcTargetProperty,
    ScattererSoundUpsertInput, ScattererSyncConfig, SequencerConfig, SequencerPpqn,
    SmartLoopMagnetInput, SmartLoopOffsetMode, SmartLoopRegionInput, SmartLoopSoundInput,
    SnapshotBusGainInput, SnapshotBusOverrideInput, SnapshotFilterOverride, SnapshotSendOverride,
    SoundDuckingConfig, SpatialSetting, SwitchSoundUpsertInput, TransitionBlendMode,
    WavAssetUpsertInput,
};
use studio_core::scenegrid::CompatibilityStatus;

use crate::McpAdapter;
use crate::boundary::WorkspaceBoundary;
use crate::error::McpToolError;
use crate::schema::{McpToolDefinition, list_tools};

/// Stateful MCP tool session combining `StudioCore` with a strict `WorkspaceBoundary`.
#[derive(Debug)]
pub struct McpToolDispatcher {
    core: StudioCore,
    boundary: WorkspaceBoundary,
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
        match name {
            // Lifecycle & Status
            "get_application_status" => {
                let args: GetApplicationStatusArgs = parse_args(name, arguments)?;
                let status = if args.refresh {
                    self.core.refresh_status()
                } else {
                    self.core.application_status()
                };
                to_json_value(ApplicationStatusView::from_core(status))
            }
            "create_project" => {
                let args: CreateProjectArgs = parse_args(name, arguments)?;
                self.core.create_project(&args.project_name);
                self.core.set_project_dir(self.boundary.display_root());
                to_json_value(self.core.project_snapshot_view()?)
            }
            "open_project_file" => {
                let args: PathArg = parse_args(name, arguments)?;
                let resolved = self.boundary.resolve_existing_path(&args.path)?;
                self.core.open_project_file(&resolved)?;
                to_json_value(self.core.project_snapshot_view()?)
            }
            "save_project_file" => {
                let args: PathArg = parse_args(name, arguments)?;
                let resolved = self.boundary.resolve_target_path(&args.path)?;
                self.core.save_project_file(&resolved)?;
                Ok(json!({
                    "saved_path": resolved.to_string_lossy(),
                    "history": self.core.history_state(),
                }))
            }
            "save_active_project" => {
                let _: EmptyArgs = parse_args(name, arguments)?;
                if let Some(existing) = self.core.project_file_path() {
                    self.boundary.resolve_target_path(existing)?;
                }
                let saved = self.core.save_active_project()?;
                Ok(json!({
                    "saved_path": saved.to_string_lossy(),
                    "history": self.core.history_state(),
                }))
            }
            "close_project" => {
                let _: EmptyArgs = parse_args(name, arguments)?;
                let had_active_project = self.core.project().is_some();
                self.core.close_project();
                Ok(json!({
                    "closed": true,
                    "had_active_project": had_active_project,
                }))
            }
            "get_project_snapshot" => {
                let _: EmptyArgs = parse_args(name, arguments)?;
                to_json_value(self.core.project_snapshot_view()?)
            }
            "update_project_metadata" => {
                let args: UpdateProjectMetadataArgs = parse_args(name, arguments)?;
                let base_dir = self.active_base_dir();
                if let Some(source_dir) = args
                    .source_wav_dir
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    self.boundary
                        .resolve_target_path_from(&base_dir, source_dir)?;
                }
                if let Some(export_dir) = args
                    .export_output_dir
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    self.boundary
                        .resolve_target_path_from(&base_dir, export_dir)?;
                }
                self.core.update_project_metadata(ProjectMetadataUpdate {
                    project_name: args.project_name,
                    target_console_version: args.target_console_version,
                    target_console_commit: args.target_console_commit,
                    source_wav_dir: args.source_wav_dir,
                    export_output_dir: args.export_output_dir,
                })?;
                to_json_value(self.core.project_snapshot_view()?.summary)
            }

            // History (M3.7a)
            "get_history_state" => {
                let _: EmptyArgs = parse_args(name, arguments)?;
                to_json_value(self.core.history_state())
            }
            "undo" => {
                let _: EmptyArgs = parse_args(name, arguments)?;
                to_json_value(self.core.undo()?)
            }
            "redo" => {
                let _: EmptyArgs = parse_args(name, arguments)?;
                to_json_value(self.core.redo()?)
            }

            // Buses (M1 + M3.1 + M5.1)
            "upsert_bus" => {
                let args: BusUpsertInputArgs = parse_args(name, arguments)?;
                let id = args.id.trim().to_string();
                self.core.upsert_bus_from_input(BusUpsertInput {
                    id: args.id,
                    gain: args.gain,
                    send_target: args.send_target,
                    send_gain: args.send_gain,
                    filter: args.filter,
                    sidechain: args.sidechain,
                })?;
                Ok(json!({
                    "id": id,
                    "history": self.core.history_state(),
                }))
            }
            "rename_bus" => {
                let args: RenameEntityArgs = parse_args(name, arguments)?;
                let outcome = self.core.rename_bus(&args.old_id, &args.new_id)?;
                Ok(rename_outcome_json(outcome, self.core.history_state()))
            }
            "remove_bus" => {
                let args: IdArg = parse_args(name, arguments)?;
                let removed = self.core.remove_bus(&args.id)?;
                Ok(json!({
                    "id": args.id,
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }
            "remove_bus_send" => {
                let args: RemoveBusSendArgs = parse_args(name, arguments)?;
                self.core.remove_bus_send(&args.bus_id, &args.target_bus)?;
                Ok(json!({
                    "bus_id": args.bus_id,
                    "target_bus": args.target_bus,
                    "history": self.core.history_state(),
                }))
            }

            // Sounds & WAV Assets (M1 + M3.4a)
            "upsert_leaf_sound" => {
                let args: UpsertLeafSoundArgs = parse_args(name, arguments)?;
                let base_dir = self.active_base_dir();
                if let Some(source_path) = args
                    .source_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    self.boundary
                        .resolve_target_path_from(&base_dir, source_path)?;
                }
                let id = args.id.trim().to_string();
                self.core
                    .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                        id: args.id,
                        bus_id: args.bus_id,
                        asset_stem: args.asset_stem,
                        source_path: args.source_path,
                        bank_id: args.bank_id,
                        manifest_priority_high: args.manifest_priority_high,
                        is_loop: args.is_loop,
                        pitch_var: args.pitch_var,
                        volume_var: args.volume_var,
                        random_offset: args.random_offset,
                        voice_priority: args.voice_priority,
                        voice_virtualization: args.voice_virtualization,
                        chunk_is_looping: args.chunk_is_looping,
                        ducking: args.ducking,
                        tail: args.tail,
                        spatial: args.spatial,
                        has_panner: args.has_panner,
                    })?;
                Ok(json!({
                    "id": id,
                    "history": self.core.history_state(),
                }))
            }
            "upsert_container_sound" => {
                let args: UpsertContainerSoundArgs = parse_args(name, arguments)?;
                let id = args.id.trim().to_string();
                self.core
                    .upsert_container_sound_from_input(ContainerSoundUpsertInput {
                        id: args.id,
                        bus_id: args.bus_id,
                        mode: args.mode,
                        sources: args.sources,
                        volume_range: args.volume_range,
                        pitch_range: args.pitch_range,
                        pitch_var: args.pitch_var,
                        volume_var: args.volume_var,
                        random_offset: args.random_offset,
                        ducking: args.ducking,
                        tail: args.tail,
                    })?;
                Ok(json!({
                    "id": id,
                    "history": self.core.history_state(),
                }))
            }
            "upsert_layered_sound" => {
                let args: UpsertLayeredSoundArgs = parse_args(name, arguments)?;
                let id = args.id.trim().to_string();
                self.core
                    .upsert_layered_sound_from_input(LayeredSoundUpsertInput {
                        id: args.id,
                        bus_id: args.bus_id,
                        bank_id: args.bank_id,
                        layers: args.layers,
                        ducking: args.ducking,
                    })?;
                Ok(json!({
                    "id": id,
                    "history": self.core.history_state(),
                }))
            }
            "upsert_switch_sound" => {
                let args: UpsertSwitchSoundArgs = parse_args(name, arguments)?;
                let id = args.id.trim().to_string();
                self.core
                    .upsert_switch_sound_from_input(SwitchSoundUpsertInput {
                        id: args.id,
                        bus_id: args.bus_id,
                        switch_group: args.switch_group,
                        switches: args.switches,
                        default_switch: args.default_switch,
                        hysteresis: args.hysteresis,
                        pitch_var: args.pitch_var,
                        volume_var: args.volume_var,
                        random_offset: args.random_offset,
                        ducking: args.ducking,
                        tail: args.tail,
                    })?;
                Ok(json!({
                    "id": id,
                    "history": self.core.history_state(),
                }))
            }
            "upsert_scatterer_sound" => {
                let args: UpsertScattererSoundArgs = parse_args(name, arguments)?;
                let id = args.id.trim().to_string();
                self.core
                    .upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
                        id: args.id,
                        sources: args.sources,
                        spawn_rate: args.spawn_rate,
                        scatter_distance: args.scatter_distance,
                        max_polyphony: args.max_polyphony,
                        sync: args.sync,
                        pitch_var: args.pitch_var,
                        volume_var: args.volume_var,
                        random_offset: args.random_offset,
                        ducking: args.ducking,
                        tail: args.tail,
                    })?;
                Ok(json!({
                    "id": id,
                    "history": self.core.history_state(),
                }))
            }
            "upsert_smart_loop_sound" => {
                let args: UpsertSmartLoopSoundArgs = parse_args(name, arguments)?;
                let base_dir = self.active_base_dir();
                if let Some(source_path) = args
                    .source_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    self.boundary
                        .resolve_target_path_from(&base_dir, source_path)?;
                }
                let id = args.id.trim().to_string();
                self.core
                    .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
                        id: args.id,
                        bus_id: args.bus_id,
                        asset_stem: args.asset_stem,
                        source_path: args.source_path,
                        bank_id: args.bank_id,
                        manifest_priority_high: args.manifest_priority_high,
                        chunk_is_looping: args.chunk_is_looping,
                        regions: args.regions,
                        bpm: args.bpm,
                        beats_per_bar: args.beats_per_bar,
                        crossfade: args.crossfade,
                        magnets: args.magnets,
                    })?;
                Ok(json!({
                    "id": id,
                    "history": self.core.history_state(),
                }))
            }
            "rename_sound" => {
                let args: RenameEntityArgs = parse_args(name, arguments)?;
                let outcome = self.core.rename_sound(&args.old_id, &args.new_id)?;
                Ok(rename_outcome_json(outcome, self.core.history_state()))
            }
            "rename_smart_loop_region" => {
                let args: RenameSmartLoopRegionArgs = parse_args(name, arguments)?;
                let sound_id = args.sound_id.trim().to_string();
                let outcome = self.core.rename_smart_loop_region(
                    &args.sound_id,
                    &args.old_region_id,
                    &args.new_region_id,
                )?;
                let mut value = rename_outcome_json(outcome, self.core.history_state());
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("sound_id".to_string(), json!(sound_id));
                }
                Ok(value)
            }
            "remove_sound" => {
                let args: IdArg = parse_args(name, arguments)?;
                let removed = self.core.remove_sound(&args.id)?;
                Ok(json!({
                    "id": args.id,
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }
            "upsert_wav_asset" => {
                let args: UpsertWavAssetArgs = parse_args(name, arguments)?;
                let base_dir = self.active_base_dir();
                let trimmed_source = args.source_path.trim();
                if !trimmed_source.is_empty() {
                    self.boundary
                        .resolve_target_path_from(&base_dir, trimmed_source)?;
                }
                let stem = args.stem.trim().to_string();
                self.core.upsert_wav_asset_from_input(WavAssetUpsertInput {
                    stem: args.stem,
                    source_path: args.source_path,
                })?;
                Ok(json!({
                    "stem": stem,
                    "history": self.core.history_state(),
                }))
            }
            "remove_wav_asset" => {
                let args: StemArg = parse_args(name, arguments)?;
                let removed = self.core.remove_wav_asset(&args.stem)?;
                Ok(json!({
                    "stem": args.stem,
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }

            // Banks
            "upsert_bank" => {
                let args: UpsertBankArgs = parse_args(name, arguments)?;
                let id = args.id.trim().to_string();
                self.core.upsert_bank_from_input(BankUpsertInput {
                    id: args.id,
                    sounds: args.sounds,
                })?;
                Ok(json!({
                    "id": id,
                    "history": self.core.history_state(),
                }))
            }
            "rename_bank" => {
                let args: RenameEntityArgs = parse_args(name, arguments)?;
                let outcome = self.core.rename_bank(&args.old_id, &args.new_id)?;
                Ok(rename_outcome_json(outcome, self.core.history_state()))
            }
            "remove_bank" => {
                let args: IdArg = parse_args(name, arguments)?;
                let removed = self.core.remove_bank(&args.id)?;
                Ok(json!({
                    "id": args.id,
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }
            "assign_sound_to_bank" => {
                let args: AssignSoundToBankArgs = parse_args(name, arguments)?;
                self.core
                    .assign_sound_to_bank(&args.bank_id, &args.sound_id)?;
                Ok(json!({
                    "bank_id": args.bank_id,
                    "sound_id": args.sound_id,
                    "history": self.core.history_state(),
                }))
            }

            // Snapshots (M1 + M2 + M3.3a)
            "upsert_snapshot_bus_override" => {
                let args: UpsertSnapshotBusOverrideArgs = parse_args(name, arguments)?;
                let snapshot_id = args.snapshot_id.trim().to_string();
                let bus_id = args.bus_id.trim().to_string();
                self.core
                    .upsert_snapshot_bus_override(SnapshotBusOverrideInput {
                        snapshot_id: args.snapshot_id,
                        bus_id: args.bus_id,
                        gain: args.gain,
                        filter: args.filter,
                        sends: args.sends,
                    })?;
                Ok(json!({
                    "snapshot_id": snapshot_id,
                    "bus_id": bus_id,
                    "history": self.core.history_state(),
                }))
            }
            "upsert_snapshot_bus_gain" => {
                let args: UpsertSnapshotBusGainArgs = parse_args(name, arguments)?;
                let snapshot_id = args.snapshot_id.trim().to_string();
                let bus_id = args.bus_id.trim().to_string();
                self.core.upsert_snapshot_bus_gain(SnapshotBusGainInput {
                    snapshot_id: args.snapshot_id,
                    bus_id: args.bus_id,
                    gain: args.gain,
                })?;
                Ok(json!({
                    "snapshot_id": snapshot_id,
                    "bus_id": bus_id,
                    "history": self.core.history_state(),
                }))
            }
            "remove_snapshot_bus_send" => {
                let args: RemoveSnapshotBusSendArgs = parse_args(name, arguments)?;
                self.core.remove_snapshot_bus_send(
                    &args.snapshot_id,
                    &args.bus_id,
                    &args.target_bus,
                )?;
                Ok(json!({
                    "snapshot_id": args.snapshot_id.trim(),
                    "bus_id": args.bus_id.trim(),
                    "target_bus": args.target_bus.trim(),
                    "history": self.core.history_state(),
                }))
            }
            "remove_snapshot_bus_gain" => {
                let args: RemoveSnapshotBusGainArgs = parse_args(name, arguments)?;
                self.core
                    .remove_snapshot_bus_gain(&args.snapshot_id, &args.bus_id)?;
                Ok(json!({
                    "snapshot_id": args.snapshot_id.trim(),
                    "bus_id": args.bus_id.trim(),
                    "history": self.core.history_state(),
                }))
            }
            "rename_snapshot" => {
                let args: RenameEntityArgs = parse_args(name, arguments)?;
                let outcome = self.core.rename_snapshot(&args.old_id, &args.new_id)?;
                Ok(rename_outcome_json(outcome, self.core.history_state()))
            }
            "remove_snapshot" => {
                let args: IdArg = parse_args(name, arguments)?;
                let removed = self.core.remove_snapshot(&args.id)?;
                Ok(json!({
                    "id": args.id,
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }

            // Events (M1 + M2 + M3.5a)
            "append_event_action" => {
                let args: AppendEventActionArgs = parse_args(name, arguments)?;
                let event_id = args.event_id.trim().to_string();
                let index = self.core.append_event_action(args.into_input())?;
                Ok(json!({
                    "event_id": event_id,
                    "action_index": index,
                    "history": self.core.history_state(),
                }))
            }
            "update_event_action_at" => {
                let args: UpdateEventActionAtArgs = parse_args(name, arguments)?;
                let action_index = args.action_index;
                let input = args.into_input();
                let event_id = input.event_id.trim().to_string();
                self.core.update_event_action_at(action_index, input)?;
                Ok(json!({
                    "event_id": event_id,
                    "action_index": action_index,
                    "history": self.core.history_state(),
                }))
            }
            "remove_event_action_at" => {
                let args: RemoveEventActionAtArgs = parse_args(name, arguments)?;
                let removed = self
                    .core
                    .remove_event_action_at(&args.event_id, args.action_index)?;
                Ok(json!({
                    "event_id": args.event_id.trim(),
                    "action_index": args.action_index,
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }
            "move_event_action" => {
                let args: MoveEventActionArgs = parse_args(name, arguments)?;
                let new_index = self.core.move_event_action(
                    &args.event_id,
                    args.action_index,
                    args.move_earlier,
                )?;
                Ok(json!({
                    "event_id": args.event_id.trim(),
                    "moved": new_index.is_some(),
                    "new_index": new_index,
                    "history": self.core.history_state(),
                }))
            }
            "rename_event" => {
                let args: RenameEntityArgs = parse_args(name, arguments)?;
                let outcome = self.core.rename_event(&args.old_id, &args.new_id)?;
                Ok(rename_outcome_json(outcome, self.core.history_state()))
            }
            "remove_event" => {
                let args: IdArg = parse_args(name, arguments)?;
                let removed = self.core.remove_event(&args.id)?;
                Ok(json!({
                    "id": args.id,
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }

            // RTPC Parameters (M7.1a)
            "upsert_rtpc_param" => {
                let args: UpsertRtpcParamArgs = parse_args(name, arguments)?;
                let id = args.id.trim().to_string();
                self.core
                    .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
                        id: args.id,
                        default_value: args.default_value,
                        attack: args.attack,
                        release: args.release,
                    })?;
                Ok(json!({
                    "id": id,
                    "history": self.core.history_state(),
                }))
            }
            "rename_rtpc" => {
                let args: RenameEntityArgs = parse_args(name, arguments)?;
                let outcome = self.core.rename_rtpc(&args.old_id, &args.new_id)?;
                Ok(rename_outcome_json(outcome, self.core.history_state()))
            }
            "remove_rtpc_param" => {
                let args: IdArg = parse_args(name, arguments)?;
                let id = args.id.trim().to_string();
                let removed = self.core.remove_rtpc_param(&args.id)?;
                Ok(json!({
                    "id": id,
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }
            "upsert_bus_rtpc_binding" => {
                let args: UpsertBusRtpcBindingArgs = parse_args(name, arguments)?;
                let bus_id = args.bus_id.trim().to_string();
                self.core
                    .upsert_bus_rtpc_binding(&args.bus_id, args.target, args.binding)?;
                Ok(json!({
                    "bus_id": bus_id,
                    "target": args.target.as_str(),
                    "history": self.core.history_state(),
                }))
            }
            "remove_bus_rtpc_binding" => {
                let args: RemoveBusRtpcBindingArgs = parse_args(name, arguments)?;
                let removed = self
                    .core
                    .remove_bus_rtpc_binding(&args.bus_id, args.target)?;
                Ok(json!({
                    "bus_id": args.bus_id.trim(),
                    "target": args.target.as_str(),
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }
            "upsert_snapshot_bus_rtpc_binding" => {
                let args: UpsertSnapshotBusRtpcBindingArgs = parse_args(name, arguments)?;
                let snapshot_id = args.snapshot_id.trim().to_string();
                let bus_id = args.bus_id.trim().to_string();
                self.core.upsert_snapshot_bus_rtpc_binding(
                    &args.snapshot_id,
                    &args.bus_id,
                    args.target,
                    args.binding,
                )?;
                Ok(json!({
                    "snapshot_id": snapshot_id,
                    "bus_id": bus_id,
                    "target": args.target.as_str(),
                    "history": self.core.history_state(),
                }))
            }
            "remove_snapshot_bus_rtpc_binding" => {
                let args: RemoveSnapshotBusRtpcBindingArgs = parse_args(name, arguments)?;
                let removed = self.core.remove_snapshot_bus_rtpc_binding(
                    &args.snapshot_id,
                    &args.bus_id,
                    args.target,
                )?;
                Ok(json!({
                    "snapshot_id": args.snapshot_id.trim(),
                    "bus_id": args.bus_id.trim(),
                    "target": args.target.as_str(),
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }
            "upsert_sound_rtpc_binding" => {
                let args: UpsertSoundRtpcBindingArgs = parse_args(name, arguments)?;
                let sound_id = args.sound_id.trim().to_string();
                self.core
                    .upsert_sound_rtpc_binding(&args.sound_id, args.target, args.binding)?;
                Ok(json!({
                    "sound_id": sound_id,
                    "target": args.target.as_str(),
                    "history": self.core.history_state(),
                }))
            }
            "remove_sound_rtpc_binding" => {
                let args: RemoveSoundRtpcBindingArgs = parse_args(name, arguments)?;
                let removed = self
                    .core
                    .remove_sound_rtpc_binding(&args.sound_id, args.target)?;
                Ok(json!({
                    "sound_id": args.sound_id.trim(),
                    "target": args.target.as_str(),
                    "removed": removed,
                    "history": self.core.history_state(),
                }))
            }

            // Sequencer (M8.1a)
            "set_sequencer_config" => {
                let args: SetSequencerConfigArgs = parse_args(name, arguments)?;
                self.core
                    .set_sequencer_config(SequencerConfig::new(args.ppqn))?;
                Ok(json!({
                    "sequencer": { "ppqn": args.ppqn },
                    "history": self.core.history_state(),
                }))
            }
            "clear_sequencer_config" => {
                let _: EmptyArgs = parse_args(name, arguments)?;
                self.core.clear_sequencer_config()?;
                Ok(json!({
                    "sequencer": null,
                    "history": self.core.history_state(),
                }))
            }

            // Music FSM (M8.2a)
            "set_music_fsm" => {
                let args: SetMusicFsmArgs = parse_args(name, arguments)?;
                let state_count = args.states.len();
                let global_edge_count = args.global_edges.len();
                let initial_state = args.initial_state.trim().to_string();
                self.core.set_music_fsm(MusicFsmInput {
                    initial_state: args.initial_state,
                    global_edges: args.global_edges,
                    states: args.states,
                })?;
                Ok(json!({
                    "initial_state": initial_state,
                    "state_count": state_count,
                    "global_edge_count": global_edge_count,
                    "history": self.core.history_state(),
                }))
            }
            "clear_music_fsm" => {
                let _: EmptyArgs = parse_args(name, arguments)?;
                self.core.clear_music_fsm()?;
                Ok(json!({
                    "music_fsm": null,
                    "history": self.core.history_state(),
                }))
            }
            "rename_music_state" => {
                let args: RenameEntityArgs = parse_args(name, arguments)?;
                let outcome = self.core.rename_music_state(&args.old_id, &args.new_id)?;
                Ok(rename_outcome_json(outcome, self.core.history_state()))
            }

            // Validation & Export (M1 + M2 + M3.6)
            "preflight_diagnostics" => {
                let _: EmptyArgs = parse_args(name, arguments)?;
                let diagnostics = self.core.preflight_diagnostics_view()?;
                let error_count = diagnostics.iter().filter(|d| d.severity == "error").count();
                let warning_count = diagnostics
                    .iter()
                    .filter(|d| d.severity == "warning")
                    .count();
                Ok(json!({
                    "is_valid": error_count == 0,
                    "error_count": error_count,
                    "warning_count": warning_count,
                    "diagnostics": diagnostics,
                }))
            }
            "update_export_config" => {
                let args: UpdateExportConfigArgs = parse_args(name, arguments)?;
                let base_dir = self.active_base_dir();
                if let Some(export_dir) = args
                    .export_output_dir
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    self.boundary
                        .resolve_target_path_from(&base_dir, export_dir)?;
                }
                self.core.update_export_config(ExportConfigUpdate {
                    packaging_mode: args.packaging_mode,
                    asset_base_url: args.asset_base_url,
                    emit_bank_id: args.emit_bank_id,
                    emit_cli_handoff: args.emit_cli_handoff,
                    emit_registry_augmentation: args.emit_registry_augmentation,
                    export_output_dir: args.export_output_dir,
                    ram_quota_mb: args.ram_quota_mb,
                    global_voice_limit: args.global_voice_limit,
                    seed: args.seed,
                })?;
                to_json_value(self.core.project_snapshot_view()?.summary)
            }
            "plan_wav_package_export" => {
                let args: ExportDirArg = parse_args(name, arguments)?;
                let resolved_out = self.resolve_package_export_dir(name, args.output_dir)?;
                self.verify_project_asset_sources_in_workspace()?;
                to_json_value(self.core.plan_wav_package_preview(&resolved_out)?)
            }
            "export_wav_package" => {
                let args: ExportDirArg = parse_args(name, arguments)?;
                let resolved_out = self.resolve_package_export_dir(name, args.output_dir)?;
                self.verify_project_asset_sources_in_workspace()?;
                to_json_value(self.core.export_wav_package_view(&resolved_out)?)
            }

            _ => Err(McpToolError::UnknownTool {
                name: name.to_string(),
            }),
        }
    }

    fn active_base_dir(&self) -> PathBuf {
        self.core
            .project_dir()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.boundary.display_root())
    }

    fn resolve_package_export_dir(
        &self,
        tool: &str,
        explicit_output_dir: Option<String>,
    ) -> Result<PathBuf, McpToolError> {
        if let Some(raw) = explicit_output_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let resolved = self.boundary.resolve_export_dir(raw)?;
            if self.core.project().is_none() {
                return Err(OperationError::NoActiveProject.into());
            }
            return Ok(resolved);
        }

        let project = self.core.project().ok_or(OperationError::NoActiveProject)?;
        let configured = project
            .metadata
            .project_paths
            .export_output_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| McpToolError::InvalidArguments {
                tool: tool.to_string(),
                message: "output_dir is required when project export_output_dir is not configured"
                    .to_string(),
            })?;
        self.boundary.resolve_export_dir(configured)
    }

    fn verify_project_asset_sources_in_workspace(&self) -> Result<(), McpToolError> {
        let project = self.core.project().ok_or(OperationError::NoActiveProject)?;
        let base_dir = self.active_base_dir();
        for spec in project.assets.values() {
            if let Some(source_path) = spec
                .source_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.boundary
                    .resolve_target_path_from(&base_dir, source_path)?;
            }
        }
        Ok(())
    }
}

fn parse_args<T: DeserializeOwned>(tool: &str, arguments: Value) -> Result<T, McpToolError> {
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

fn to_json_value<T: Serialize>(value: T) -> Result<Value, McpToolError> {
    serde_json::to_value(value).map_err(|err| OperationError::Serialization(err.to_string()).into())
}

fn rename_outcome_json(outcome: RenameEntityOutcome, history: HistoryStateView) -> Value {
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
struct ApplicationStatusView {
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
struct SceneGridBoundaryView {
    status: &'static str,
    status_label: &'static str,
    target_console_version: &'static str,
    pinned_commit_sha: &'static str,
    summary: &'static str,
}

impl ApplicationStatusView {
    fn from_core(status: ApplicationStatus) -> Self {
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
struct EmptyArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetApplicationStatusArgs {
    #[serde(default)]
    refresh: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateProjectArgs {
    project_name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PathArg {
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdArg {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenameEntityArgs {
    old_id: String,
    new_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StemArg {
    stem: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateProjectMetadataArgs {
    project_name: String,
    target_console_version: String,
    #[serde(default)]
    target_console_commit: Option<String>,
    #[serde(default)]
    source_wav_dir: Option<String>,
    #[serde(default)]
    export_output_dir: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BusUpsertInputArgs {
    id: String,
    gain: f64,
    #[serde(default)]
    send_target: Option<String>,
    #[serde(default)]
    send_gain: Option<f64>,
    #[serde(default)]
    filter: Option<BusFilterConfig>,
    #[serde(default)]
    sidechain: Option<BusSidechainConfig>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveBusSendArgs {
    bus_id: String,
    target_bus: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertLeafSoundArgs {
    id: String,
    bus_id: String,
    #[serde(default)]
    asset_stem: Option<String>,
    #[serde(default)]
    source_path: Option<String>,
    #[serde(default)]
    bank_id: Option<String>,
    #[serde(default)]
    manifest_priority_high: bool,
    #[serde(default)]
    is_loop: bool,
    #[serde(default)]
    pitch_var: Option<f64>,
    #[serde(default)]
    volume_var: Option<f64>,
    #[serde(default)]
    random_offset: Option<f64>,
    #[serde(default)]
    voice_priority: Option<f64>,
    #[serde(default)]
    voice_virtualization: Option<String>,
    #[serde(default)]
    chunk_is_looping: bool,
    #[serde(default)]
    ducking: Option<SoundDuckingConfig>,
    #[serde(default)]
    tail: Option<String>,
    #[serde(default)]
    spatial: Option<SpatialSetting>,
    #[serde(default)]
    has_panner: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertContainerSoundArgs {
    id: String,
    #[serde(default)]
    bus_id: Option<String>,
    mode: ContainerMode,
    sources: Vec<ContainerSourceItem>,
    #[serde(default)]
    volume_range: Option<[f64; 2]>,
    #[serde(default)]
    pitch_range: Option<[f64; 2]>,
    #[serde(default)]
    pitch_var: Option<f64>,
    #[serde(default)]
    volume_var: Option<f64>,
    #[serde(default)]
    random_offset: Option<f64>,
    #[serde(default)]
    ducking: Option<SoundDuckingConfig>,
    #[serde(default)]
    tail: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertLayeredSoundArgs {
    id: String,
    bus_id: String,
    #[serde(default)]
    bank_id: Option<String>,
    layers: Vec<LayerConfig>,
    #[serde(default)]
    ducking: Option<SoundDuckingConfig>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertSwitchSoundArgs {
    id: String,
    #[serde(default)]
    bus_id: Option<String>,
    switch_group: String,
    #[serde(default)]
    switches: BTreeMap<String, String>,
    #[serde(default)]
    default_switch: Option<String>,
    #[serde(default)]
    hysteresis: Option<f64>,
    #[serde(default)]
    pitch_var: Option<f64>,
    #[serde(default)]
    volume_var: Option<f64>,
    #[serde(default)]
    random_offset: Option<f64>,
    #[serde(default)]
    ducking: Option<SoundDuckingConfig>,
    #[serde(default)]
    tail: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertScattererSoundArgs {
    id: String,
    sources: Vec<ContainerSourceItem>,
    spawn_rate: [f64; 2],
    #[serde(default)]
    scatter_distance: Option<[f64; 2]>,
    #[serde(default)]
    max_polyphony: Option<u32>,
    #[serde(default)]
    sync: Option<ScattererSyncConfig>,
    #[serde(default)]
    pitch_var: Option<f64>,
    #[serde(default)]
    volume_var: Option<f64>,
    #[serde(default)]
    random_offset: Option<f64>,
    #[serde(default)]
    ducking: Option<SoundDuckingConfig>,
    #[serde(default)]
    tail: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertSmartLoopSoundArgs {
    id: String,
    bus_id: String,
    #[serde(default)]
    asset_stem: Option<String>,
    #[serde(default)]
    source_path: Option<String>,
    #[serde(default)]
    bank_id: Option<String>,
    #[serde(default)]
    manifest_priority_high: bool,
    #[serde(default)]
    chunk_is_looping: bool,
    regions: BTreeMap<String, SmartLoopRegionInput>,
    #[serde(default)]
    bpm: Option<f64>,
    #[serde(default, alias = "beatsPerBar")]
    beats_per_bar: Option<f64>,
    #[serde(default)]
    crossfade: Option<f64>,
    #[serde(default)]
    magnets: Vec<SmartLoopMagnetInput>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenameSmartLoopRegionArgs {
    sound_id: String,
    old_region_id: String,
    new_region_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetSequencerConfigArgs {
    ppqn: SequencerPpqn,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetMusicFsmArgs {
    #[serde(alias = "initialState")]
    initial_state: String,
    #[serde(default, alias = "globalEdges")]
    global_edges: Vec<MusicTransitionEdge>,
    #[serde(default)]
    states: BTreeMap<String, MusicStateNode>,
}

/// Strict `TransitionOptions` argument struct that rejects runtime-only `grid` via `deny_unknown_fields`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MusicTransitionOptionsArgs {
    #[serde(default)]
    quantize: Option<QuantizeType>,
    #[serde(default, alias = "quantizeInterval")]
    quantize_interval: Option<f64>,
    #[serde(default, alias = "crossfadeDuration")]
    crossfade_duration: Option<f64>,
    #[serde(default, alias = "tailDuration")]
    tail_duration: Option<f64>,
    #[serde(default)]
    interruptable: Option<bool>,
    #[serde(default, alias = "offsetMode")]
    offset_mode: Option<SmartLoopOffsetMode>,
    #[serde(default, alias = "blendMode")]
    blend_mode: Option<TransitionBlendMode>,
}

impl From<MusicTransitionOptionsArgs> for MusicTransitionOptions {
    fn from(value: MusicTransitionOptionsArgs) -> Self {
        Self {
            quantize: value.quantize,
            quantize_interval: value.quantize_interval,
            crossfade_duration: value.crossfade_duration,
            tail_duration: value.tail_duration,
            interruptable: value.interruptable,
            offset_mode: value.offset_mode,
            blend_mode: value.blend_mode,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertWavAssetArgs {
    stem: String,
    source_path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertBankArgs {
    id: String,
    #[serde(default)]
    sounds: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssignSoundToBankArgs {
    bank_id: String,
    sound_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertSnapshotBusOverrideArgs {
    snapshot_id: String,
    bus_id: String,
    gain: f64,
    #[serde(default)]
    filter: SnapshotFilterOverride,
    #[serde(default)]
    sends: BTreeMap<String, SnapshotSendOverride>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertSnapshotBusGainArgs {
    snapshot_id: String,
    bus_id: String,
    gain: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveSnapshotBusSendArgs {
    snapshot_id: String,
    bus_id: String,
    target_bus: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveSnapshotBusGainArgs {
    snapshot_id: String,
    bus_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertRtpcParamArgs {
    id: String,
    #[serde(default)]
    default_value: Option<f64>,
    #[serde(default)]
    attack: Option<f64>,
    #[serde(default)]
    release: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertBusRtpcBindingArgs {
    bus_id: String,
    target: RtpcTargetProperty,
    binding: RtpcBinding,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveBusRtpcBindingArgs {
    bus_id: String,
    target: RtpcTargetProperty,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertSnapshotBusRtpcBindingArgs {
    snapshot_id: String,
    bus_id: String,
    target: RtpcTargetProperty,
    binding: RtpcBinding,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveSnapshotBusRtpcBindingArgs {
    snapshot_id: String,
    bus_id: String,
    target: RtpcTargetProperty,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertSoundRtpcBindingArgs {
    sound_id: String,
    target: RtpcTargetProperty,
    binding: RtpcBinding,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveSoundRtpcBindingArgs {
    sound_id: String,
    target: RtpcTargetProperty,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppendEventActionArgs {
    event_id: String,
    action_type: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    allow_tail: bool,
    #[serde(default)]
    fade_out: Option<f64>,
    #[serde(default)]
    snapshot_name: Option<String>,
    #[serde(default)]
    modifier_id: Option<String>,
    #[serde(default)]
    priority: Option<f64>,
    #[serde(default)]
    target_tags: Vec<String>,
    #[serde(default)]
    stop_active_voices: Option<bool>,
    #[serde(default)]
    param: Option<String>,
    #[serde(default)]
    value: Option<f64>,
    #[serde(default, alias = "startRegion")]
    start_region: Option<String>,
    #[serde(default, alias = "targetRegion")]
    target_region: Option<String>,
    #[serde(default, alias = "transitionRegionName")]
    transition_region_name: Option<String>,
    #[serde(default, alias = "options")]
    transition_options: Option<MusicTransitionOptionsArgs>,
    #[serde(default)]
    quantize: Option<QuantizeType>,
    #[serde(default, alias = "referenceTrackId")]
    reference_track_id: Option<String>,
    #[serde(default)]
    delay: Option<f64>,
    #[serde(default)]
    probability: Option<f64>,
    #[serde(default)]
    condition: Option<EventActionCondition>,
    #[serde(default)]
    tags: Vec<String>,
}

impl AppendEventActionArgs {
    fn into_input(self) -> EventActionInput {
        EventActionInput {
            event_id: self.event_id,
            action_type: self.action_type,
            target: self.target,
            allow_tail: self.allow_tail,
            fade_out: self.fade_out,
            snapshot_name: self.snapshot_name,
            modifier_id: self.modifier_id,
            priority: self.priority,
            target_tags: self.target_tags,
            stop_active_voices: self.stop_active_voices,
            param: self.param,
            value: self.value,
            start_region: self.start_region,
            target_region: self.target_region,
            transition_region_name: self.transition_region_name,
            transition_options: self.transition_options.map(Into::into),
            quantize: self.quantize,
            reference_track_id: self.reference_track_id,
            delay: self.delay,
            probability: self.probability,
            condition: self.condition,
            tags: self.tags,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateEventActionAtArgs {
    action_index: usize,
    event_id: String,
    action_type: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    allow_tail: bool,
    #[serde(default)]
    fade_out: Option<f64>,
    #[serde(default)]
    snapshot_name: Option<String>,
    #[serde(default)]
    modifier_id: Option<String>,
    #[serde(default)]
    priority: Option<f64>,
    #[serde(default)]
    target_tags: Vec<String>,
    #[serde(default)]
    stop_active_voices: Option<bool>,
    #[serde(default)]
    param: Option<String>,
    #[serde(default)]
    value: Option<f64>,
    #[serde(default, alias = "startRegion")]
    start_region: Option<String>,
    #[serde(default, alias = "targetRegion")]
    target_region: Option<String>,
    #[serde(default, alias = "transitionRegionName")]
    transition_region_name: Option<String>,
    #[serde(default, alias = "options")]
    transition_options: Option<MusicTransitionOptionsArgs>,
    #[serde(default)]
    quantize: Option<QuantizeType>,
    #[serde(default, alias = "referenceTrackId")]
    reference_track_id: Option<String>,
    #[serde(default)]
    delay: Option<f64>,
    #[serde(default)]
    probability: Option<f64>,
    #[serde(default)]
    condition: Option<EventActionCondition>,
    #[serde(default)]
    tags: Vec<String>,
}

impl UpdateEventActionAtArgs {
    fn into_input(self) -> EventActionInput {
        EventActionInput {
            event_id: self.event_id,
            action_type: self.action_type,
            target: self.target,
            allow_tail: self.allow_tail,
            fade_out: self.fade_out,
            snapshot_name: self.snapshot_name,
            modifier_id: self.modifier_id,
            priority: self.priority,
            target_tags: self.target_tags,
            stop_active_voices: self.stop_active_voices,
            param: self.param,
            value: self.value,
            start_region: self.start_region,
            target_region: self.target_region,
            transition_region_name: self.transition_region_name,
            transition_options: self.transition_options.map(Into::into),
            quantize: self.quantize,
            reference_track_id: self.reference_track_id,
            delay: self.delay,
            probability: self.probability,
            condition: self.condition,
            tags: self.tags,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveEventActionAtArgs {
    event_id: String,
    action_index: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveEventActionArgs {
    event_id: String,
    action_index: usize,
    move_earlier: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateExportConfigArgs {
    packaging_mode: PackagingModeOption,
    asset_base_url: String,
    #[serde(default)]
    emit_bank_id: bool,
    #[serde(default)]
    emit_cli_handoff: bool,
    #[serde(default)]
    emit_registry_augmentation: bool,
    #[serde(default)]
    export_output_dir: Option<String>,
    #[serde(default)]
    ram_quota_mb: Option<f64>,
    #[serde(default)]
    global_voice_limit: Option<u32>,
    #[serde(default)]
    seed: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportDirArg {
    #[serde(default)]
    output_dir: Option<String>,
}
