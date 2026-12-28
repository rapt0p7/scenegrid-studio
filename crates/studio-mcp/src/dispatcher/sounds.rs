//! Sound (leaf, composite, SmartLoop) and WAV asset tool dispatch handlers.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use studio_core::operations::{
    ContainerMode, ContainerSoundUpsertInput, ContainerSourceItem, LayerConfig,
    LayeredSoundUpsertInput, LeafSoundUpsertInput, ScattererSoundUpsertInput, ScattererSyncConfig,
    SmartLoopMagnetInput, SmartLoopRegionInput, SmartLoopSoundInput, SoundDuckingConfig,
    SpatialSetting, SwitchSoundUpsertInput, WavAssetUpsertInput,
};

use super::args::{IdArg, RenameEntityArgs, StemArg, parse_args, rename_outcome_json};
use super::{DispatchOutcome, McpToolDispatcher};
use crate::error::McpToolError;

impl McpToolDispatcher {
    pub(super) fn dispatch_sounds(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let pending = match self.dispatch_sound_upserts(name, arguments) {
            DispatchOutcome::Handled(res) => return DispatchOutcome::Handled(res),
            DispatchOutcome::NotHandled(val) => val,
        };
        self.dispatch_sound_mgmt_and_wav(name, pending)
    }

    fn dispatch_sound_upserts(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "upsert_leaf_sound" => self.handle_upsert_leaf_sound(name, arguments),
            "upsert_container_sound" => self.handle_upsert_container_sound(name, arguments),
            "upsert_layered_sound" => self.handle_upsert_layered_sound(name, arguments),
            "upsert_switch_sound" => self.handle_upsert_switch_sound(name, arguments),
            "upsert_scatterer_sound" => self.handle_upsert_scatterer_sound(name, arguments),
            "upsert_smart_loop_sound" => self.handle_upsert_smart_loop_sound(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn dispatch_sound_mgmt_and_wav(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "rename_sound" => self.handle_rename_sound(name, arguments),
            "rename_smart_loop_region" => self.handle_rename_smart_loop_region(name, arguments),
            "remove_sound" => self.handle_remove_sound(name, arguments),
            "upsert_wav_asset" => self.handle_upsert_wav_asset(name, arguments),
            "remove_wav_asset" => self.handle_remove_wav_asset(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn handle_upsert_leaf_sound(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpsertLeafSoundArgs = parse_args(name, arguments)?;
        self.verify_optional_workspace_path(args.source_path.as_deref())?;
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

    fn handle_upsert_container_sound(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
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

    fn handle_upsert_layered_sound(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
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

    fn handle_upsert_switch_sound(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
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

    fn handle_upsert_scatterer_sound(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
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

    fn handle_upsert_smart_loop_sound(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpsertSmartLoopSoundArgs = parse_args(name, arguments)?;
        self.verify_optional_workspace_path(args.source_path.as_deref())?;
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

    fn handle_rename_sound(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: RenameEntityArgs = parse_args(name, arguments)?;
        let outcome = self.core.rename_sound(&args.old_id, &args.new_id)?;
        Ok(rename_outcome_json(outcome, self.core.history_state()))
    }

    fn handle_rename_smart_loop_region(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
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

    fn handle_remove_sound(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: IdArg = parse_args(name, arguments)?;
        let removed = self.core.remove_sound(&args.id)?;
        Ok(json!({
            "id": args.id,
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }

    fn handle_upsert_wav_asset(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpsertWavAssetArgs = parse_args(name, arguments)?;
        self.verify_optional_workspace_path(Some(&args.source_path))?;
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

    fn handle_remove_wav_asset(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: StemArg = parse_args(name, arguments)?;
        let removed = self.core.remove_wav_asset(&args.stem)?;
        Ok(json!({
            "stem": args.stem,
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }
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
struct UpsertWavAssetArgs {
    stem: String,
    source_path: String,
}
