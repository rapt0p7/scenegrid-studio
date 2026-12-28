//! Wire-format serde DTOs for SceneGrid Console runtime exports.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::scenegrid::model::{
    BiquadFilterType, ConditionOperator, ContainerMode, ContainerSourceItem, DuckingTarget,
    ManifestPriority, QuantizeType, RtpcBindings, SequencerPpqn, SmartLoopOffsetMode,
    SmartLoopRegion, SpatialDistanceModel, SpatialPanningModel, TransitionBlendMode,
    VoiceVirtualization,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ManifestEntryDto {
    pub(super) url: String,
    pub(super) priority: ManifestPriority,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(super) enum BusFilterDto {
    Biquad {
        #[serde(rename = "type")]
        filter_type: BiquadFilterType,
        frequency: f64,
        #[serde(rename = "Q", skip_serializing_if = "Option::is_none")]
        q: Option<f64>,
    },
    Reverb {
        #[serde(rename = "type")]
        filter_type: &'static str,
        #[serde(rename = "reverbTime", skip_serializing_if = "Option::is_none")]
        reverb_time: Option<f64>,
        #[serde(rename = "reverbDecay", skip_serializing_if = "Option::is_none")]
        reverb_decay: Option<f64>,
    },
}

#[derive(Debug, Serialize)]
pub(super) struct BusSidechainDto {
    pub(super) enabled: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BusDto {
    pub(super) gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) filter: Option<BusFilterDto>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) sends: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) sidechain: Option<BusSidechainDto>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SnapshotBusDto {
    pub(super) gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) filter: Option<Option<BusFilterDto>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) sends: BTreeMap<String, Option<f64>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SnapshotDto {
    pub(super) buses: BTreeMap<String, SnapshotBusDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct VariationDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) pitch_var: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) volume_var: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) random_offset: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct VoiceDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) priority: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) virtualization: Option<VoiceVirtualization>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SoundDuckingDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) target: Option<DuckingTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) intensity: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SpatialConfigDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) distance_model: Option<SpatialDistanceModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) panning_model: Option<SpatialPanningModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ref_distance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) max_distance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) rolloff_factor: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(super) enum SpatialSettingDto {
    Bool(bool),
    Config(SpatialConfigDto),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LeafSoundDto {
    pub(super) bus_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) is_loop: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) variation: Option<VariationDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) voice: Option<VoiceDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ducking: Option<SoundDuckingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) tail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) spatial: Option<SpatialSettingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) has_panner: Option<bool>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ContainerSoundDto {
    pub(super) is_container: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) bus_id: Option<String>,
    pub(super) mode: ContainerMode,
    pub(super) sources: Vec<ContainerSourceItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) volume_range: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) pitch_range: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) variation: Option<VariationDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ducking: Option<SoundDuckingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) tail: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LayerDto {
    pub(super) src: String,
    pub(super) delay: f64,
    pub(super) volume: f64,
    pub(super) rate: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LayeredSoundDto {
    pub(super) is_layered: bool,
    pub(super) bus_id: String,
    pub(super) layers: Vec<LayerDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ducking: Option<SoundDuckingDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SwitchSoundDto {
    pub(super) is_switch: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) bus_id: Option<String>,
    pub(super) switch_group: String,
    pub(super) switches: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) default_switch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) hysteresis: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) variation: Option<VariationDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ducking: Option<SoundDuckingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) tail: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ScattererSyncDto {
    pub(super) quantize: QuantizeType,
    pub(super) reference_track_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ScattererSoundDto {
    pub(super) is_scatterer: bool,
    pub(super) sources: Vec<ContainerSourceItem>,
    pub(super) spawn_rate: [f64; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) scatter_distance: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) max_polyphony: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) sync: Option<ScattererSyncDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) variation: Option<VariationDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ducking: Option<SoundDuckingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) tail: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SmartLoopMagnetDto {
    pub(super) region: String,
    pub(super) target_region: String,
    pub(super) condition: EventActionConditionDto,
    pub(super) quantize: QuantizeType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) transition_region_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) crossfade_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) tail_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) offset_mode: Option<SmartLoopOffsetMode>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SmartLoopConfigDto {
    pub(super) regions: BTreeMap<String, SmartLoopRegion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) bpm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) beats_per_bar: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) crossfade: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) magnets: Vec<SmartLoopMagnetDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SmartLoopSoundDto {
    pub(super) bus_id: String,
    pub(super) smart_loop: SmartLoopConfigDto,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(super) enum SoundMapEntryDto {
    Leaf(LeafSoundDto),
    Container(ContainerSoundDto),
    Layered(LayeredSoundDto),
    Switch(SwitchSoundDto),
    Scatterer(ScattererSoundDto),
    SmartLoop(SmartLoopSoundDto),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RtpcParamDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) attack: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) release: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) default_value: Option<f64>,
}

#[derive(Debug, Serialize)]
pub(super) struct EventActionConditionDto {
    pub(super) param: String,
    pub(super) operator: ConditionOperator,
    pub(super) value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) hysteresis: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct StopOptionsDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) allow_tail: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) fade_out: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MusicTransitionOptionsDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) quantize: Option<QuantizeType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) quantize_interval: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) crossfade_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) tail_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) interruptable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) offset_mode: Option<SmartLoopOffsetMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) blend_mode: Option<TransitionBlendMode>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MusicTransitionEdgeDto {
    pub(super) target_state: String,
    pub(super) conditions: Vec<EventActionConditionDto>,
    pub(super) sync_rule: QuantizeType,
    pub(super) interruptable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) crossfade_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) transition_region_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) stinger_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MusicStateNodeDto {
    pub(super) id: String,
    pub(super) sound_id: String,
    pub(super) sequencer_region: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) active_snapshot: Option<String>,
    // Never skip empty edges: Draft-07 schema.json L1704 requires `edges` on every state node.
    pub(super) edges: Vec<MusicTransitionEdgeDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MusicFsmDto {
    pub(super) initial_state: String,
    pub(super) global_edges: Vec<MusicTransitionEdgeDto>,
    pub(super) states: BTreeMap<String, MusicStateNodeDto>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum EventActionKindDto {
    Play {
        target: String,
    },
    Stop {
        target: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        options: Option<StopOptionsDto>,
    },
    Pause {
        target: String,
    },
    Resume {
        target: String,
    },
    SetMixerState {
        #[serde(rename = "snapshotName")]
        snapshot_name: String,
    },
    AddMixerModifier {
        #[serde(rename = "snapshotName")]
        snapshot_name: String,
        #[serde(rename = "modifierId")]
        modifier_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        priority: Option<f64>,
    },
    RemoveMixerModifier {
        #[serde(rename = "modifierId")]
        modifier_id: String,
    },
    TriggerEvent {
        target: String,
    },
    LoadBank {
        target: String,
    },
    UnloadBank {
        target: String,
    },
    CancelPending {
        #[serde(rename = "targetTags")]
        target_tags: Vec<String>,
        #[serde(rename = "stopActiveVoices", skip_serializing_if = "Option::is_none")]
        stop_active_voices: Option<bool>,
    },
    SetRtpc {
        param: String,
        value: f64,
    },
    StartLoop {
        target: String,
        #[serde(rename = "startRegion")]
        start_region: String,
    },
    StopLoop {
        target: String,
    },
    MusicTransition {
        target: String,
        #[serde(rename = "targetRegion")]
        target_region: String,
        #[serde(
            rename = "transitionRegionName",
            skip_serializing_if = "Option::is_none"
        )]
        transition_region_name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        options: Option<MusicTransitionOptionsDto>,
    },
    PlayStinger {
        target: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        quantize: Option<QuantizeType>,
        #[serde(rename = "referenceTrackId", skip_serializing_if = "Option::is_none")]
        reference_track_id: Option<String>,
    },
}

#[derive(Debug, Serialize)]
pub(super) struct EventActionDto {
    #[serde(flatten)]
    pub(super) kind: EventActionKindDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) delay: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) probability: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) condition: Option<EventActionConditionDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) tags: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct EventDto {
    pub(super) actions: Vec<EventActionDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BankDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) id: Option<String>,
    pub(super) sounds: Vec<String>,
}

#[derive(Debug, Serialize)]
pub(super) struct SequencerDto {
    pub(super) ppqn: SequencerPpqn,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SceneGridCombinedConfig {
    pub(super) manifest: BTreeMap<String, ManifestEntryDto>,
    pub(super) buses: BTreeMap<String, BusDto>,
    pub(super) snapshots: BTreeMap<String, SnapshotDto>,
    pub(super) sound_map: BTreeMap<String, SoundMapEntryDto>,
    pub(super) events: BTreeMap<String, EventDto>,
    pub(super) banks: BTreeMap<String, BankDto>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) rtpc_manifest: BTreeMap<String, RtpcParamDto>,
    #[serde(rename = "musicFSM", skip_serializing_if = "Option::is_none")]
    pub(super) music_fsm: Option<MusicFsmDto>,
    pub(super) precalculated_sizes: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) sequencer: Option<SequencerDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ram_quota_mb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) global_voice_limit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) seed: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(super) enum AliasEntryDto {
    Shorthand(String),
    Structured {
        file: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        priority: Option<ManifestPriority>,
        #[serde(rename = "isLooping", skip_serializing_if = "Option::is_none")]
        is_looping: Option<bool>,
    },
}
