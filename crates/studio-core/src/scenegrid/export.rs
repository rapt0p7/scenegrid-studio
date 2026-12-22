//! Deterministic Milestone 1 WAV asset validation, planning, and atomic package export.
//!
//! All three packaging modes (`CombinedJson`, `SplitJson`, `EsTypeScriptBarrel`) are derived
//! from one validated, normalized `SceneGridCombinedConfig` and never emit Studio metadata.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use super::model::{
    BiquadFilterType, BusFilterConfig, ConditionOperator, ContainerMode, ContainerSourceItem,
    DEFAULT_RAM_QUOTA_MB, DuckingTarget, ExportPackagingMode, LARGE_ASSET_WARNING_MB,
    ManifestPriority, MusicTransitionEdge, QuantizeType, RtpcBindings, SequencerPpqn,
    SmartLoopOffsetMode, SmartLoopRegion, SnapshotFilterOverride, SnapshotSendOverride, SoundKind,
    SpatialDistanceModel, SpatialPanningModel, SpatialSetting, StudioProject, TransitionBlendMode,
};
use super::pcm;
use super::validation::{
    Diagnostic, DiagnosticCode, EntityType, ValidationReport, push_smart_loop_wav_checks,
    validate_project,
};
use super::wav::{self, WavParseError};

/// Planned export location and manifest metadata for one sound's WAV asset.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedWavAsset {
    pub sound_id: String,
    pub stem: String,
    pub relative_path: String,
    pub manifest_url: String,
    pub priority: ManifestPriority,
    pub pcm_size_mib: f64,
    /// Planning-only hint corresponding to `@scene-grid/cli`'s default `--input ./raw-assets`
    /// directory name when `emit_cli_handoff` is enabled. `export_wav_package` writes WAVs only
    /// under `assets/` (pass `--input <export-dir>/assets --aliases <export-dir>/aliases.json`).
    pub raw_asset_path: Option<String>,
    pub source_path: Option<String>,
}

/// Complete deterministic WAV asset plan generated without copying audio bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct WavAssetPlan {
    pub assets: Vec<PlannedWavAsset>,
    /// Indicates whether CLI hand-off (`aliases.json` + planning-only `raw_asset_path` hints) is enabled.
    /// Does not cause `export_wav_package` to create a `raw-assets/` directory on disk.
    pub raw_assets_dir_enabled: bool,
}

/// Complete deterministic text/config export bundle ready for inspection or writing to disk.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportBundle {
    pub packaging_mode: ExportPackagingMode,
    pub files: BTreeMap<String, String>,
    pub wav_plan: WavAssetPlan,
    pub warnings: Vec<Diagnostic>,
}

/// Validated metadata extracted directly from an authored RIFF/WAVE PCM file on disk.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedWavAsset {
    pub stem: String,
    pub source_path: PathBuf,
    pub source_file_name: String,
    pub channels: u16,
    pub sample_rate: u32,
    pub block_align: u16,
    pub bits_per_sample: u16,
    pub sample_frames: u64,
    pub duration_sec: f64,
    pub pcm_size_mib: f64,
    pub file_bytes: u64,
}

/// Planned entry inside a full on-disk WAV package export (dry-run safe).
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedPackageWavAsset {
    pub sound_id: String,
    pub stem: String,
    pub bus_id: String,
    pub bank_id: String,
    pub source_path: PathBuf,
    pub source_file_name: String,
    pub destination_relative_path: String,
    pub destination_path: PathBuf,
    pub manifest_url: String,
    pub priority: ManifestPriority,
    pub channels: u16,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
    pub sample_frames: u64,
    pub duration_sec: f64,
    pub pcm_size_mib: f64,
    pub source_file_bytes: u64,
    pub alias_is_looping: Option<bool>,
}

/// Complete deterministic dry-run plan for an end-to-end WAV package export.
#[derive(Debug, Clone, PartialEq)]
pub struct WavPackageExportPlan {
    pub packaging_mode: ExportPackagingMode,
    pub output_dir: PathBuf,
    pub emit_registry_augmentation: bool,
    pub notes: Vec<String>,
    pub assets: Vec<PlannedPackageWavAsset>,
    pub files: BTreeMap<String, String>,
    pub warnings: Vec<Diagnostic>,
    pub excludes_studio_metadata: bool,
}

/// Returns a concise export plan/preview note when `emit_registry_augmentation` is enabled.
pub fn registry_augmentation_note(
    packaging_mode: ExportPackagingMode,
    emit_registry_augmentation: bool,
) -> Option<String> {
    if !emit_registry_augmentation {
        return None;
    }
    match packaging_mode {
        ExportPackagingMode::EsTypeScriptBarrel => Some(
            "[NOTE] SceneGridRegistry augmentation is enabled in index.ts; TypeScript compilation requires '@scene-grid/engine'."
                .to_string(),
        ),
        ExportPackagingMode::CombinedJson => Some(
            "[NOTE] SceneGridRegistry augmentation is enabled, but applies only to ES / TypeScript Barrel exports (Combined JSON output is unchanged; TypeScript compilation requires '@scene-grid/engine')."
                .to_string(),
        ),
        ExportPackagingMode::SplitJson => Some(
            "[NOTE] SceneGridRegistry augmentation is enabled, but applies only to ES / TypeScript Barrel exports (Split JSON output is unchanged; TypeScript compilation requires '@scene-grid/engine')."
                .to_string(),
        ),
    }
}

/// Summary of files and WAV assets written during an atomic package export transaction.
#[derive(Debug, Clone, PartialEq)]
pub struct WavPackageExportResult {
    pub plan: WavPackageExportPlan,
    pub written_files: Vec<PathBuf>,
    pub copied_wavs: Vec<PathBuf>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ManifestEntryDto {
    url: String,
    priority: ManifestPriority,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum BusFilterDto {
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
struct BusSidechainDto {
    enabled: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BusDto {
    gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<BusFilterDto>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    sends: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sidechain: Option<BusSidechainDto>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotBusDto {
    gain: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<Option<BusFilterDto>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    sends: BTreeMap<String, Option<f64>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotDto {
    buses: BTreeMap<String, SnapshotBusDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VariationDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pitch_var: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    volume_var: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    random_offset: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VoiceDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    priority: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    virtualization: Option<super::model::VoiceVirtualization>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SoundDuckingDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<DuckingTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    intensity: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SpatialConfigDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    distance_model: Option<SpatialDistanceModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    panning_model: Option<SpatialPanningModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ref_distance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_distance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rolloff_factor: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum SpatialSettingDto {
    Bool(bool),
    Config(SpatialConfigDto),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LeafSoundDto {
    bus_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_loop: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    variation: Option<VariationDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice: Option<VoiceDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ducking: Option<SoundDuckingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    spatial: Option<SpatialSettingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    has_panner: Option<bool>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ContainerSoundDto {
    is_container: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    bus_id: Option<String>,
    mode: ContainerMode,
    sources: Vec<ContainerSourceItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    volume_range: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pitch_range: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    variation: Option<VariationDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ducking: Option<SoundDuckingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tail: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LayerDto {
    src: String,
    delay: f64,
    volume: f64,
    rate: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LayeredSoundDto {
    is_layered: bool,
    bus_id: String,
    layers: Vec<LayerDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ducking: Option<SoundDuckingDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SwitchSoundDto {
    is_switch: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    bus_id: Option<String>,
    switch_group: String,
    switches: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_switch: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hysteresis: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    variation: Option<VariationDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ducking: Option<SoundDuckingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tail: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScattererSyncDto {
    quantize: QuantizeType,
    reference_track_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScattererSoundDto {
    is_scatterer: bool,
    sources: Vec<ContainerSourceItem>,
    spawn_rate: [f64; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    scatter_distance: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_polyphony: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sync: Option<ScattererSyncDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    variation: Option<VariationDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ducking: Option<SoundDuckingDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tail: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rtpc: RtpcBindings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SmartLoopMagnetDto {
    region: String,
    target_region: String,
    condition: EventActionConditionDto,
    quantize: QuantizeType,
    #[serde(skip_serializing_if = "Option::is_none")]
    transition_region_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crossfade_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tail_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset_mode: Option<SmartLoopOffsetMode>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SmartLoopConfigDto {
    regions: BTreeMap<String, SmartLoopRegion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bpm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    beats_per_bar: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crossfade: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    magnets: Vec<SmartLoopMagnetDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SmartLoopSoundDto {
    bus_id: String,
    smart_loop: SmartLoopConfigDto,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum SoundMapEntryDto {
    Leaf(LeafSoundDto),
    Container(ContainerSoundDto),
    Layered(LayeredSoundDto),
    Switch(SwitchSoundDto),
    Scatterer(ScattererSoundDto),
    SmartLoop(SmartLoopSoundDto),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RtpcParamDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    attack: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    release: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_value: Option<f64>,
}

#[derive(Debug, Serialize)]
struct EventActionConditionDto {
    param: String,
    operator: ConditionOperator,
    value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    hysteresis: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StopOptionsDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    allow_tail: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fade_out: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MusicTransitionOptionsDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    quantize: Option<QuantizeType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quantize_interval: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crossfade_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tail_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    interruptable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset_mode: Option<SmartLoopOffsetMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    blend_mode: Option<TransitionBlendMode>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MusicTransitionEdgeDto {
    target_state: String,
    conditions: Vec<EventActionConditionDto>,
    sync_rule: QuantizeType,
    interruptable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    crossfade_duration: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transition_region_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stinger_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MusicStateNodeDto {
    id: String,
    sound_id: String,
    sequencer_region: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    active_snapshot: Option<String>,
    // Never skip empty edges: Draft-07 schema.json L1704 requires `edges` on every state node.
    edges: Vec<MusicTransitionEdgeDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MusicFsmDto {
    initial_state: String,
    global_edges: Vec<MusicTransitionEdgeDto>,
    states: BTreeMap<String, MusicStateNodeDto>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum EventActionKindDto {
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
struct EventActionDto {
    #[serde(flatten)]
    kind: EventActionKindDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    delay: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    probability: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    condition: Option<EventActionConditionDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tags: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EventDto {
    actions: Vec<EventActionDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BankDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    sounds: Vec<String>,
}

#[derive(Debug, Serialize)]
struct SequencerDto {
    ppqn: SequencerPpqn,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SceneGridCombinedConfig {
    manifest: BTreeMap<String, ManifestEntryDto>,
    buses: BTreeMap<String, BusDto>,
    snapshots: BTreeMap<String, SnapshotDto>,
    sound_map: BTreeMap<String, SoundMapEntryDto>,
    events: BTreeMap<String, EventDto>,
    banks: BTreeMap<String, BankDto>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rtpc_manifest: BTreeMap<String, RtpcParamDto>,
    #[serde(rename = "musicFSM", skip_serializing_if = "Option::is_none")]
    music_fsm: Option<MusicFsmDto>,
    precalculated_sizes: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sequencer: Option<SequencerDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ram_quota_mb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    global_voice_limit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seed: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum AliasEntryDto {
    Shorthand(String),
    Structured {
        file: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        priority: Option<ManifestPriority>,
        #[serde(rename = "isLooping", skip_serializing_if = "Option::is_none")]
        is_looping: Option<bool>,
    },
}

/// Validates the project and constructs a deterministic WAV asset plan without copying audio files.
pub fn plan_wav_assets(project: &StudioProject) -> Result<WavAssetPlan, ValidationReport> {
    let report = validate_project(project);
    if !report.is_valid() {
        return Err(report);
    }
    Ok(build_wav_plan_unchecked(project))
}

/// Validates and exports the project config/manifests in the configured packaging mode.
pub fn export_project(project: &StudioProject) -> Result<ExportBundle, ValidationReport> {
    let report = validate_project(project);
    if !report.is_valid() {
        return Err(report);
    }

    let wav_plan = build_wav_plan_unchecked(project);
    let combined = normalize_project_config(project, &wav_plan);
    let mut files = BTreeMap::<String, String>::new();

    match project.export_settings.packaging_mode {
        ExportPackagingMode::CombinedJson => {
            files.insert(
                "scenegrid.config.json".to_string(),
                to_pretty_json(&combined),
            );
        }
        ExportPackagingMode::SplitJson => {
            insert_split_json_files(&combined, &mut files);
        }
        ExportPackagingMode::EsTypeScriptBarrel => {
            insert_ts_barrel_files(
                &combined,
                project.export_settings.emit_registry_augmentation,
                &mut files,
            );
        }
    }

    if project.export_settings.emit_cli_handoff {
        let aliases = build_aliases(project);
        files.insert("aliases.json".to_string(), to_pretty_json(&aliases));
    }

    Ok(ExportBundle {
        packaging_mode: project.export_settings.packaging_mode,
        files,
        wav_plan,
        warnings: report.warnings().cloned().collect(),
    })
}

/// Writes an `ExportBundle`'s generated configuration and manifest files to `output_dir`.
///
/// Audio bytes are intentionally not copied; `bundle.wav_plan` holds the planned asset layout.
pub fn write_export_bundle_to_dir(
    bundle: &ExportBundle,
    output_dir: &Path,
) -> std::io::Result<Vec<PathBuf>> {
    fs::create_dir_all(output_dir)?;
    let mut written = Vec::with_capacity(bundle.files.len());
    for (relative_name, content) in &bundle.files {
        let target_path = output_dir.join(relative_name);
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target_path, content)?;
        written.push(target_path);
    }
    Ok(written)
}

/// Resolves a stored WAV source path relative to `project_dir` when relative.
pub fn resolve_asset_source_path(raw_source: &str, project_dir: Option<&Path>) -> PathBuf {
    let raw_path = Path::new(raw_source);
    if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else if let Some(dir) = project_dir {
        dir.join(raw_path)
    } else {
        raw_path.to_path_buf()
    }
}

/// Validates a single registered WAV asset on disk (header, PCM format, frames, and PCM MiB).
pub fn validate_wav_asset(
    project: &StudioProject,
    project_dir: Option<&Path>,
    stem: &str,
) -> Result<ValidatedWavAsset, ValidationReport> {
    let mut report = ValidationReport::default();
    let validated = inspect_wav_asset_into_report(project, project_dir, stem, &mut report);
    if report.is_valid() {
        Ok(validated.expect("valid WAV inspection always returns ValidatedWavAsset"))
    } else {
        Err(report)
    }
}

/// Builds a complete deterministic WAV package export plan without writing any files.
pub fn plan_wav_package_export(
    project: &StudioProject,
    project_dir: Option<&Path>,
    project_file_path: Option<&Path>,
    output_dir: &Path,
) -> Result<WavPackageExportPlan, ValidationReport> {
    let mut report = validate_project(project);
    // Discard metadata-only RAM quota / large-asset diagnostics; recompute from parsed WAV PCM below.
    report.diagnostics.retain(|diag| {
        !matches!(
            diag.code,
            DiagnosticCode::LargeAssetWarning | DiagnosticCode::RamQuotaBreach
        )
    });

    if output_dir.is_empty() {
        report.push_error(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "project",
            "export_output_dir",
            "Export output directory path must not be empty.",
        );
        return Err(report);
    }

    if output_dir.exists() && !output_dir.is_dir() {
        report.push_error(
            DiagnosticCode::ExportDirectoryCollision,
            EntityType::Project,
            "project",
            "export_output_dir",
            format!(
                "Export output path '{}' exists and is not a directory.",
                output_dir.display()
            ),
        );
    }

    let assets_dir = output_dir.join("assets");
    if assets_dir.exists() && !assets_dir.is_dir() {
        report.push_error(
            DiagnosticCode::ExportDirectoryCollision,
            EntityType::Asset,
            "assets",
            "assets",
            format!(
                "Export destination '{}' exists and is not a directory.",
                assets_dir.display()
            ),
        );
    }

    let raw_base = project.export_settings.asset_base_url.trim();
    if raw_base.contains('\\') {
        report.push_error(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "project",
            "export_settings.asset_base_url",
            format!(
                "asset_base_url '{}' must use forward slashes ('/') rather than backslashes.",
                project.export_settings.asset_base_url
            ),
        );
    }
    let clean_base = raw_base.trim_end_matches('/');

    // Map sound_id -> bank_id for sounds that belong to a bank.
    let mut sound_to_bank = BTreeMap::<String, String>::new();
    for (bank_id, bank) in &project.banks {
        for sound_id in &bank.sounds {
            sound_to_bank
                .entry(sound_id.clone())
                .or_insert_with(|| bank_id.clone());
        }
    }

    // Validate & parse each unique registered stem once, preserving deterministic BTreeMap order.
    let mut parsed_by_stem = BTreeMap::<String, ValidatedWavAsset>::new();
    for stem in project.assets.keys() {
        if let Some(parsed) = inspect_wav_asset_into_report(project, project_dir, stem, &mut report)
        {
            parsed_by_stem.insert(stem.clone(), parsed);
        }
    }

    // Revalidate SmartLoop region bounds and sample-rate quirk against authoritative on-disk WAVs.
    revalidate_smart_loop_wav_bounds_and_rate(project, &parsed_by_stem, &mut report);

    // Build planned package asset records per WAV-owning sound (Leaf, SmartLoop) and check destination stem collisions.
    let mut dest_stem_owners = BTreeMap::<String, (String, PathBuf)>::new();
    let mut alias_loop_by_canonical_src = BTreeMap::<PathBuf, Vec<(&str, bool)>>::new();
    let mut planned_assets = Vec::<PlannedPackageWavAsset>::new();
    let mut size_by_stem = BTreeMap::<String, f64>::new();

    for (sound_id, sound) in &project.sounds {
        if !sound.kind.owns_wav_asset() {
            continue;
        }

        let has_explicit_mapping = sound.explicit_stem_mapping || sound.cli_alias.is_some();
        if sound_id != &sound.asset_stem && !has_explicit_mapping {
            report.push_error(
                DiagnosticCode::MismatchedAssetStem,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.asset_stem"),
                format!(
                    "Sound '{sound_id}' uses asset_stem '{}' which does not match sound ID and has no explicit mapping or alias.",
                    sound.asset_stem
                ),
            );
        }

        let wav_filename = format!("{}.wav", sound.asset_stem);
        if !pcm::is_valid_wav_filename(&wav_filename) {
            report.push_error(
                DiagnosticCode::InvalidAssetStem,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.asset_stem"),
                format!(
                    "Sound '{sound_id}' asset filename '{wav_filename}' violates single-dot .wav naming rules."
                ),
            );
        }

        let Some(parsed) = parsed_by_stem.get(&sound.asset_stem) else {
            continue;
        };

        let normalized_source = normalize_path_for_comparison(&parsed.source_path);
        let dest_key = sound.asset_stem.to_ascii_lowercase();
        if let Some((first_stem, first_source)) = dest_stem_owners.get(&dest_key) {
            let shared_cli_file = project.export_settings.emit_cli_handoff
                && first_stem == &sound.asset_stem
                && first_source == &normalized_source;
            if !shared_cli_file {
                report.push_error(
                    DiagnosticCode::DuplicateDestinationStem,
                    EntityType::Sound,
                    sound_id,
                    format!("sounds.{sound_id}.asset_stem"),
                    format!(
                        "Destination stem '{}' for sound '{sound_id}' collides with existing destination stem '{first_stem}'.",
                        sound.asset_stem
                    ),
                );
            }
        } else {
            dest_stem_owners.insert(
                dest_key,
                (sound.asset_stem.clone(), normalized_source.clone()),
            );
        }

        if let Some(ref alias) = sound.cli_alias
            && let Some(is_looping) = alias.chunk_is_looping
        {
            alias_loop_by_canonical_src
                .entry(normalized_source)
                .or_default()
                .push((sound_id.as_str(), is_looping));
        }

        let dest_relative = format!("assets/{}.wav", sound.asset_stem);
        let dest_path = assets_dir.join(&wav_filename);
        let manifest_url = format!("{clean_base}/{}.wav", sound.asset_stem);

        size_by_stem.insert(sound.asset_stem.clone(), parsed.pcm_size_mib);

        let bank_id = sound_to_bank.get(sound_id).cloned().unwrap_or_default();
        let alias_is_looping = sound
            .cli_alias
            .as_ref()
            .and_then(|meta| meta.chunk_is_looping);

        planned_assets.push(PlannedPackageWavAsset {
            sound_id: sound_id.clone(),
            stem: sound.asset_stem.clone(),
            bus_id: sound.bus_id.clone(),
            bank_id,
            source_path: parsed.source_path.clone(),
            source_file_name: parsed.source_file_name.clone(),
            destination_relative_path: dest_relative,
            destination_path: dest_path,
            manifest_url,
            priority: sound.manifest_priority,
            channels: parsed.channels,
            sample_rate: parsed.sample_rate,
            bits_per_sample: parsed.bits_per_sample,
            sample_frames: parsed.sample_frames,
            duration_sec: parsed.duration_sec,
            pcm_size_mib: parsed.pcm_size_mib,
            source_file_bytes: parsed.file_bytes,
            alias_is_looping,
        });
    }

    // Check alias looping consistency by canonical physical source path (in case two different paths or aliases conflict).
    for (src_path, entries) in alias_loop_by_canonical_src {
        let has_true = entries.iter().any(|(_, val)| *val);
        let has_false = entries.iter().any(|(_, val)| !*val);
        if has_true && has_false {
            let names: Vec<&str> = entries.iter().map(|(id, _)| *id).collect();
            let already_reported = report.has_code(DiagnosticCode::ConflictingAliasLooping);
            if !already_reported {
                report.push_error(
                    DiagnosticCode::ConflictingAliasLooping,
                    EntityType::Alias,
                    src_path.to_string_lossy().into_owned(),
                    "aliases",
                    format!(
                        "Conflicting CLI alias isLooping values for shared physical WAV '{}' across sounds [{}].",
                        src_path.display(),
                        names.join(", ")
                    ),
                );
            }
        }
    }

    // Recompute authoritative RAM quota & large-asset warning from parsed WAV PCM MiB.
    let effective_quota = project
        .export_settings
        .ram_quota_mb
        .unwrap_or(DEFAULT_RAM_QUOTA_MB);
    let mut total_high_priority_mib = 0.0_f64;

    for planned in &planned_assets {
        if planned.pcm_size_mib > LARGE_ASSET_WARNING_MB {
            report.push_warning(
                DiagnosticCode::LargeAssetWarning,
                EntityType::Sound,
                &planned.sound_id,
                format!("sounds.{}.asset_stem", planned.sound_id),
                format!(
                    "Asset '{}' for sound '{}' is ~{:.2} MiB decoded PCM (> {LARGE_ASSET_WARNING_MB:.1} MiB).",
                    planned.stem, planned.sound_id, planned.pcm_size_mib
                ),
            );
        }
        if planned.priority == ManifestPriority::High {
            total_high_priority_mib += planned.pcm_size_mib;
        }
    }

    if effective_quota.is_finite()
        && effective_quota > 0.0
        && total_high_priority_mib > effective_quota
    {
        report.push_error(
            DiagnosticCode::RamQuotaBreach,
            EntityType::Project,
            "project",
            "export_settings.ram_quota_mb",
            format!(
                "RAM quota breach: high-priority WAV assets require {total_high_priority_mib:.2} MiB decoded PCM, exceeding quota of {effective_quota:.2} MiB."
            ),
        );
    }

    // Assemble SceneGrid package files using parsed WAV PCM sizes.
    let wav_plan_view = WavAssetPlan {
        assets: planned_assets
            .iter()
            .map(|asset| PlannedWavAsset {
                sound_id: asset.sound_id.clone(),
                stem: asset.stem.clone(),
                relative_path: asset.destination_relative_path.clone(),
                manifest_url: asset.manifest_url.clone(),
                priority: asset.priority,
                pcm_size_mib: asset.pcm_size_mib,
                raw_asset_path: if project.export_settings.emit_cli_handoff {
                    Some(format!("raw-assets/{}.wav", asset.stem))
                } else {
                    None
                },
                source_path: Some(asset.source_path.to_string_lossy().into_owned()),
            })
            .collect(),
        raw_assets_dir_enabled: project.export_settings.emit_cli_handoff,
    };

    let combined = normalize_project_config(project, &wav_plan_view);
    let mut files = BTreeMap::<String, String>::new();

    match project.export_settings.packaging_mode {
        ExportPackagingMode::CombinedJson => {
            files.insert(
                "scenegrid.config.json".to_string(),
                to_pretty_json(&combined),
            );
            files.insert(
                "sound-manifest.json".to_string(),
                to_pretty_json(&combined.manifest),
            );
            files.insert(
                "audio-sizes.json".to_string(),
                to_pretty_json(&combined.precalculated_sizes),
            );
        }
        ExportPackagingMode::SplitJson => {
            insert_split_json_files(&combined, &mut files);
        }
        ExportPackagingMode::EsTypeScriptBarrel => {
            insert_ts_barrel_files(
                &combined,
                project.export_settings.emit_registry_augmentation,
                &mut files,
            );
        }
    }

    if project.export_settings.emit_cli_handoff {
        let aliases = build_aliases(project);
        files.insert("aliases.json".to_string(), to_pretty_json(&aliases));
    }

    // Validate destination path safety, source/destination collisions, and existing output dir collisions.
    let mut protected_inputs = Vec::<PathBuf>::new();
    for asset in &planned_assets {
        protected_inputs.push(normalize_path_for_comparison(&asset.source_path));
    }
    if let Some(proj_file) = project_file_path {
        protected_inputs.push(normalize_path_for_comparison(proj_file));
    }

    for relative_file in files.keys() {
        if !is_safe_relative_package_path(relative_file) {
            report.push_error(
                DiagnosticCode::InvalidExportSetting,
                EntityType::Project,
                "project",
                relative_file,
                format!("Planned export file path '{relative_file}' escapes export directory."),
            );
            continue;
        }

        let target_path = output_dir.join(relative_file);
        if target_path.exists() && target_path.is_dir() {
            report.push_error(
                DiagnosticCode::ExportDirectoryCollision,
                EntityType::Project,
                relative_file,
                relative_file,
                format!(
                    "Export destination '{}' already exists as a directory.",
                    target_path.display()
                ),
            );
        }

        let normalized_dest = normalize_path_for_comparison(&target_path);
        if protected_inputs.contains(&normalized_dest) {
            report.push_error(
                DiagnosticCode::SourceDestinationCollision,
                EntityType::Project,
                relative_file,
                relative_file,
                format!(
                    "Export target '{}' would overwrite an input source WAV or Studio project file.",
                    target_path.display()
                ),
            );
        }
    }

    for asset in &planned_assets {
        if !is_safe_relative_package_path(&asset.destination_relative_path) {
            report.push_error(
                DiagnosticCode::InvalidAssetStem,
                EntityType::Sound,
                &asset.sound_id,
                format!("sounds.{}.asset_stem", asset.sound_id),
                format!(
                    "Planned WAV destination '{}' escapes export directory.",
                    asset.destination_relative_path
                ),
            );
            continue;
        }

        if asset.destination_path.exists() && asset.destination_path.is_dir() {
            report.push_error(
                DiagnosticCode::ExportDirectoryCollision,
                EntityType::Asset,
                &asset.stem,
                &asset.destination_relative_path,
                format!(
                    "WAV export destination '{}' exists as a directory.",
                    asset.destination_path.display()
                ),
            );
        }

        let normalized_dest = normalize_path_for_comparison(&asset.destination_path);
        if protected_inputs.contains(&normalized_dest) {
            report.push_error(
                DiagnosticCode::SourceDestinationCollision,
                EntityType::Asset,
                &asset.stem,
                &asset.destination_relative_path,
                format!(
                    "WAV destination '{}' collides with a source WAV or Studio project file.",
                    asset.destination_path.display()
                ),
            );
        }
    }

    if output_dir.is_dir() {
        check_existing_export_directory_staleness(
            output_dir,
            project,
            &planned_assets,
            &mut report,
        );
    }

    if !report.is_valid() {
        return Err(report);
    }

    Ok(WavPackageExportPlan {
        packaging_mode: project.export_settings.packaging_mode,
        output_dir: output_dir.to_path_buf(),
        emit_registry_augmentation: project.export_settings.emit_registry_augmentation,
        notes: registry_augmentation_note(
            project.export_settings.packaging_mode,
            project.export_settings.emit_registry_augmentation,
        )
        .into_iter()
        .collect(),
        assets: planned_assets,
        files,
        warnings: report.warnings().cloned().collect(),
        excludes_studio_metadata: true,
    })
}

/// Executes an atomic/transactional WAV package export into `output_dir`.
///
/// Validates and plans before writing anything, stages all package files and copied WAV assets
/// into a temporary staging directory, verifies written sizes, and swaps/merges into `output_dir`
/// without leaving a partial package if any step fails.
pub fn export_wav_package(
    project: &StudioProject,
    project_dir: Option<&Path>,
    project_file_path: Option<&Path>,
    output_dir: &Path,
) -> Result<WavPackageExportResult, ValidationReport> {
    let plan = plan_wav_package_export(project, project_dir, project_file_path, output_dir)?;

    let parent_dir = match output_dir.parent() {
        Some(parent) if !parent.is_empty() => parent,
        _ => Path::new("."),
    };
    if let Err(err) = fs::create_dir_all(parent_dir) {
        return Err(single_write_error_report(
            "project",
            "export_output_dir",
            format!(
                "Failed to prepare export parent directory '{}': {err}",
                parent_dir.display()
            ),
        ));
    }

    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging_name = format!(".scenegrid-export-staging-{}-{unique}", std::process::id());
    let staging_dir = parent_dir.join(staging_name);
    let mut staging_guard = StagingDirGuard::create(&staging_dir).map_err(|err| {
        single_write_error_report(
            "project",
            "export_output_dir",
            format!(
                "Failed to create staging directory '{}': {err}",
                staging_dir.display()
            ),
        )
    })?;

    // Write generated config/manifest/TS files into staging directory and verify byte sizes.
    for (relative_name, content) in &plan.files {
        let staged_path = staging_dir.join(relative_name);
        if let Some(parent) = staged_path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                single_write_error_report(
                    relative_name,
                    relative_name,
                    format!(
                        "Failed to create directory for '{}': {err}",
                        staged_path.display()
                    ),
                )
            })?;
        }
        fs::write(&staged_path, content.as_bytes()).map_err(|err| {
            single_write_error_report(
                relative_name,
                relative_name,
                format!("Failed to write '{}': {err}", staged_path.display()),
            )
        })?;
        verify_written_size(&staged_path, content.len() as u64, relative_name)?;
    }

    // Copy unique destination WAV files into staging/assets/ and verify byte sizes.
    let mut unique_wavs = BTreeMap::<String, &PlannedPackageWavAsset>::new();
    for asset in &plan.assets {
        unique_wavs
            .entry(asset.destination_relative_path.clone())
            .or_insert(asset);
    }

    for (dest_rel, asset) in &unique_wavs {
        let staged_wav = staging_dir.join(dest_rel);
        if let Some(parent) = staged_wav.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                single_write_error_report(
                    &asset.stem,
                    dest_rel,
                    format!(
                        "Failed to create staged assets directory '{}': {err}",
                        parent.display()
                    ),
                )
            })?;
        }

        let copied_bytes = fs::copy(&asset.source_path, &staged_wav).map_err(|err| {
            single_write_error_report(
                &asset.stem,
                dest_rel,
                format!(
                    "Failed to copy WAV '{}' to '{}': {err}",
                    asset.source_path.display(),
                    staged_wav.display()
                ),
            )
        })?;

        if copied_bytes != asset.source_file_bytes {
            return Err(single_write_error_report(
                &asset.stem,
                dest_rel,
                format!(
                    "Copied WAV byte count mismatch for '{}': expected {} bytes, copied {} bytes.",
                    asset.stem, asset.source_file_bytes, copied_bytes
                ),
            ));
        }

        verify_written_size(&staged_wav, asset.source_file_bytes, dest_rel)?;
    }

    let mut written_files = Vec::with_capacity(plan.files.len());
    let mut copied_wavs = Vec::with_capacity(unique_wavs.len());

    if !output_dir.exists() {
        // Whole-directory atomic commit when target does not yet exist.
        fs::rename(&staging_dir, output_dir).map_err(|err| {
            single_write_error_report(
                "project",
                "export_output_dir",
                format!(
                    "Failed to commit staged export directory to '{}': {err}",
                    output_dir.display()
                ),
            )
        })?;
        staging_guard.disarm();

        for relative_name in plan.files.keys() {
            written_files.push(output_dir.join(relative_name));
        }
        for dest_rel in unique_wavs.keys() {
            copied_wavs.push(output_dir.join(dest_rel));
        }
    } else {
        // Existing export directory: replace required targets while preserving unrelated files.
        for (relative_name, content) in &plan.files {
            let staged_path = staging_dir.join(relative_name);
            let final_path = output_dir.join(relative_name);
            replace_file_from_staging(
                &staged_path,
                &final_path,
                content.len() as u64,
                relative_name,
            )?;
            written_files.push(final_path);
        }

        if !unique_wavs.is_empty() {
            let assets_dir = output_dir.join("assets");
            fs::create_dir_all(&assets_dir).map_err(|err| {
                single_write_error_report(
                    "assets",
                    "assets",
                    format!(
                        "Failed to create destination assets directory '{}': {err}",
                        assets_dir.display()
                    ),
                )
            })?;
        }

        for (dest_rel, asset) in &unique_wavs {
            let staged_wav = staging_dir.join(dest_rel);
            let final_wav = output_dir.join(dest_rel);
            replace_file_from_staging(&staged_wav, &final_wav, asset.source_file_bytes, dest_rel)?;
            copied_wavs.push(final_wav);
        }
    }

    Ok(WavPackageExportResult {
        plan,
        written_files,
        copied_wavs,
    })
}

pub(crate) fn inspect_wav_asset_into_report(
    project: &StudioProject,
    project_dir: Option<&Path>,
    stem: &str,
    report: &mut ValidationReport,
) -> Option<ValidatedWavAsset> {
    if !pcm::is_valid_single_dot_stem(stem) {
        report.push_error(
            DiagnosticCode::InvalidAssetStem,
            EntityType::Asset,
            stem,
            format!("assets.{stem}"),
            format!("Asset stem '{stem}' must be a valid single-dot identifier ([A-Za-z0-9_-]+)."),
        );
        return None;
    }

    let Some(spec) = project.assets.get(stem) else {
        report.push_error(
            DiagnosticCode::MissingAssetSpec,
            EntityType::Asset,
            stem,
            format!("assets.{stem}"),
            format!("Asset '{stem}' is not registered in project.assets."),
        );
        return None;
    };

    if spec.stem != stem {
        report.push_error(
            DiagnosticCode::MismatchedAssetStem,
            EntityType::Asset,
            stem,
            format!("assets.{stem}.stem"),
            format!(
                "Asset map key '{stem}' does not match spec.stem '{}'.",
                spec.stem
            ),
        );
        return None;
    }

    let Some(ref raw_source) = spec.source_path else {
        report.push_error(
            DiagnosticCode::AssetSourceMissing,
            EntityType::Asset,
            stem,
            format!("assets.{stem}.source_path"),
            format!("WAV asset '{stem}' does not specify a source_path."),
        );
        return None;
    };

    let resolved_path = resolve_asset_source_path(raw_source, project_dir);
    let actual_file_name = resolved_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();

    if let Some(ref declared_name) = spec.source_file_name {
        if !pcm::is_valid_wav_filename(declared_name) {
            report.push_error(
                DiagnosticCode::InvalidAssetStem,
                EntityType::Asset,
                stem,
                format!("assets.{stem}.source_file_name"),
                format!(
                    "Declared source_file_name '{declared_name}' must be a valid single-dot .wav filename."
                ),
            );
            return None;
        }
        if declared_name != &actual_file_name {
            report.push_error(
                DiagnosticCode::MismatchedAssetStem,
                EntityType::Asset,
                stem,
                format!("assets.{stem}.source_file_name"),
                format!(
                    "Declared source_file_name '{declared_name}' does not match resolved source filename '{actual_file_name}'."
                ),
            );
            return None;
        }
    }

    match wav::parse_wav_file(&resolved_path) {
        Ok(parsed) => {
            let source_path = fs::canonicalize(&resolved_path).unwrap_or(resolved_path);
            Some(ValidatedWavAsset {
                stem: stem.to_string(),
                source_path,
                source_file_name: actual_file_name,
                channels: parsed.channels,
                sample_rate: parsed.sample_rate,
                block_align: parsed.block_align,
                bits_per_sample: parsed.bits_per_sample,
                sample_frames: parsed.sample_frames,
                duration_sec: parsed.duration_sec,
                pcm_size_mib: parsed.pcm_size_mib,
                file_bytes: parsed.file_bytes,
            })
        }
        Err(err) => {
            let code = match err {
                WavParseError::SourceMissing(_) => DiagnosticCode::AssetSourceMissing,
                WavParseError::SourceNotReadable(_) => DiagnosticCode::AssetSourceNotReadable,
                WavParseError::InvalidHeader(_) => DiagnosticCode::InvalidRiffWaveHeader,
                WavParseError::UnsupportedFormat(_) => DiagnosticCode::UnsupportedWavFormat,
                WavParseError::MalformedOrTruncatedData(_) => {
                    DiagnosticCode::MalformedOrTruncatedPcmData
                }
                WavParseError::PcmSizeCalculationFailed(_) => {
                    DiagnosticCode::PcmSizeCalculationFailure
                }
            };
            report.push_error(
                code,
                EntityType::Asset,
                stem,
                format!("assets.{stem}.source_path"),
                err.to_string(),
            );
            None
        }
    }
}

/// Replaces metadata-derived `SmartLoop` sample-rate quirks and region-bound errors with
/// authoritative checks against parsed on-disk WAV headers.
pub(crate) fn revalidate_smart_loop_wav_bounds_and_rate(
    project: &StudioProject,
    parsed_by_stem: &BTreeMap<String, ValidatedWavAsset>,
    report: &mut ValidationReport,
) {
    let revalidated_sound_ids: BTreeSet<&str> = project
        .sounds
        .iter()
        .filter(|(_, sound)| {
            sound.kind == SoundKind::SmartLoop && parsed_by_stem.contains_key(&sound.asset_stem)
        })
        .map(|(id, _)| id.as_str())
        .collect();

    if revalidated_sound_ids.is_empty() {
        return;
    }

    report.diagnostics.retain(|diag| {
        if diag.entity_type != EntityType::Sound
            || !revalidated_sound_ids.contains(diag.entity_id.as_str())
        {
            return true;
        }
        if diag.code == DiagnosticCode::SmartLoopSampleRateQuirk {
            return false;
        }
        if diag.code == DiagnosticCode::InvalidSmartLoopRegion
            && diag.message.contains("exceeds WAV")
        {
            return false;
        }
        true
    });

    for (sound_id, sound) in &project.sounds {
        if sound.kind != SoundKind::SmartLoop {
            continue;
        }
        let Some(parsed) = parsed_by_stem.get(&sound.asset_stem) else {
            continue;
        };
        push_smart_loop_wav_checks(
            sound_id,
            sound,
            parsed.sample_rate,
            Some(parsed.sample_frames),
            report,
        );
    }
}

fn check_existing_export_directory_staleness(
    output_dir: &Path,
    project: &StudioProject,
    planned_assets: &[PlannedPackageWavAsset],
    report: &mut ValidationReport,
) {
    let manifest_path = output_dir.join("sound-manifest.json");
    if manifest_path.is_file()
        && let Ok(raw) = fs::read_to_string(&manifest_path)
        && let Ok(serde_json::Value::Object(entries)) =
            serde_json::from_str::<serde_json::Value>(&raw)
    {
        for existing_sound_id in entries.keys() {
            if !project
                .sounds
                .get(existing_sound_id)
                .is_some_and(|s| s.kind.owns_wav_asset())
            {
                report.push_warning(
                    DiagnosticCode::StaleExportArtifact,
                    EntityType::Project,
                    existing_sound_id,
                    "sound-manifest.json",
                    format!(
                        "Existing sound-manifest.json contains stale sound '{existing_sound_id}' not present in the current project."
                    ),
                );
            }
        }
    }

    let assets_dir = output_dir.join("assets");
    if assets_dir.is_dir()
        && let Ok(read_dir) = fs::read_dir(&assets_dir)
    {
        let expected_names: BTreeSet<String> = planned_assets
            .iter()
            .map(|asset| format!("{}.wav", asset.stem))
            .collect();

        let mut existing_names = Vec::new();
        for entry in read_dir.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.to_ascii_lowercase().ends_with(".wav") && !expected_names.contains(&name) {
                existing_names.push(name);
            }
        }
        existing_names.sort();
        for stale_wav in existing_names {
            report.push_warning(
                DiagnosticCode::StaleExportArtifact,
                EntityType::Asset,
                &stale_wav,
                format!("assets/{stale_wav}"),
                format!(
                    "Existing export assets directory contains stale WAV '{stale_wav}' not produced by the current project."
                ),
            );
        }
    }
}

fn verify_written_size(
    path: &Path,
    expected_bytes: u64,
    target_id: &str,
) -> Result<(), ValidationReport> {
    let meta = fs::metadata(path).map_err(|err| {
        single_write_error_report(
            target_id,
            target_id,
            format!("Failed to verify written file '{}': {err}", path.display()),
        )
    })?;
    // cargo-modernize: keep bool-ok-or — early-return guard with multi-line formatted error is clearer than bool::ok_or_else
    if meta.len() != expected_bytes {
        return Err(single_write_error_report(
            target_id,
            target_id,
            format!(
                "Size verification failed for '{}': expected {expected_bytes} bytes, found {} bytes.",
                path.display(),
                meta.len()
            ),
        ));
    }
    Ok(())
}

fn replace_file_from_staging(
    staged_path: &Path,
    final_path: &Path,
    expected_bytes: u64,
    target_id: &str,
) -> Result<(), ValidationReport> {
    if let Some(parent) = final_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            single_write_error_report(
                target_id,
                target_id,
                format!("Failed to create directory '{}': {err}", parent.display()),
            )
        })?;
    }

    if final_path.exists() {
        fs::remove_file(final_path).map_err(|err| {
            single_write_error_report(
                target_id,
                target_id,
                format!(
                    "Failed to replace existing file '{}': {err}",
                    final_path.display()
                ),
            )
        })?;
    }

    if let Err(_rename_err) = fs::rename(staged_path, final_path) {
        fs::copy(staged_path, final_path).map_err(|err| {
            single_write_error_report(
                target_id,
                target_id,
                format!("Failed to write '{}': {err}", final_path.display()),
            )
        })?;
    }

    verify_written_size(final_path, expected_bytes, target_id)
}

fn single_write_error_report(
    entity_id: &str,
    field_path: &str,
    message: String,
) -> ValidationReport {
    let mut report = ValidationReport::default();
    report.push_error(
        DiagnosticCode::WriteOrCopyFailure,
        EntityType::Project,
        entity_id,
        field_path,
        message,
    );
    report
}

struct StagingDirGuard {
    path: PathBuf,
    armed: bool,
}

impl StagingDirGuard {
    fn create(path: &Path) -> std::io::Result<Self> {
        fs::create_dir_all(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            armed: true,
        })
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for StagingDirGuard {
    fn drop(&mut self) {
        if self.armed && self.path.exists() {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn is_safe_relative_package_path(relative: &str) -> bool {
    let path = Path::new(relative);
    !path.is_absolute()
        && path
            .components()
            .all(|comp| matches!(comp, Component::Normal(_)))
}

fn normalize_path_for_comparison(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    };

    let mut suffix = Vec::new();
    let mut cursor = abs.as_path();
    while !cursor.exists() {
        let Some(name) = cursor.file_name() else {
            break;
        };
        suffix.push(name.to_os_string());
        let Some(parent) = cursor.parent() else {
            break;
        };
        cursor = parent;
    }

    let mut resolved = fs::canonicalize(cursor).unwrap_or_else(|_| cursor.to_path_buf());
    for part in suffix.into_iter().rev() {
        resolved.push(part);
    }

    if cfg!(windows) {
        PathBuf::from(resolved.to_string_lossy().to_ascii_lowercase())
    } else {
        resolved
    }
}

fn build_wav_plan_unchecked(project: &StudioProject) -> WavAssetPlan {
    let clean_base = project.export_settings.asset_base_url.trim_end_matches('/');
    let raw_assets_dir_enabled = project.export_settings.emit_cli_handoff;

    let mut assets = Vec::with_capacity(project.sounds.len());
    for (sound_id, sound) in &project.sounds {
        if !sound.kind.owns_wav_asset() {
            continue;
        }
        let spec = &project.assets[&sound.asset_stem];
        let pcm_size_mib =
            pcm::calculate_pcm_mib(spec.duration_sec, spec.channels, spec.sample_rate);
        let relative_path = format!("assets/{}.wav", sound.asset_stem);
        let manifest_url = format!("{clean_base}/{}.wav", sound.asset_stem);
        let raw_asset_path = if raw_assets_dir_enabled {
            Some(format!("raw-assets/{}.wav", sound.asset_stem))
        } else {
            None
        };

        assets.push(PlannedWavAsset {
            sound_id: sound_id.clone(),
            stem: sound.asset_stem.clone(),
            relative_path,
            manifest_url,
            priority: sound.manifest_priority,
            pcm_size_mib,
            raw_asset_path,
            source_path: spec.source_path.clone(),
        });
    }

    WavAssetPlan {
        assets,
        raw_assets_dir_enabled,
    }
}

fn insert_split_json_files(
    combined: &SceneGridCombinedConfig,
    files: &mut BTreeMap<String, String>,
) {
    files.insert("buses.json".to_string(), to_pretty_json(&combined.buses));
    files.insert(
        "snapshots.json".to_string(),
        to_pretty_json(&combined.snapshots),
    );
    files.insert(
        "sound-map.json".to_string(),
        to_pretty_json(&combined.sound_map),
    );
    files.insert("events.json".to_string(), to_pretty_json(&combined.events));
    files.insert("banks.json".to_string(), to_pretty_json(&combined.banks));
    if !combined.rtpc_manifest.is_empty() {
        files.insert(
            "rtpc-manifest.json".to_string(),
            to_pretty_json(&combined.rtpc_manifest),
        );
    }
    if let Some(ref music_fsm) = combined.music_fsm {
        files.insert("music-fsm.json".to_string(), to_pretty_json(music_fsm));
    }
    files.insert(
        "sound-manifest.json".to_string(),
        to_pretty_json(&combined.manifest),
    );
    files.insert(
        "audio-sizes.json".to_string(),
        to_pretty_json(&combined.precalculated_sizes),
    );
}

fn insert_ts_barrel_files(
    combined: &SceneGridCombinedConfig,
    emit_registry_augmentation: bool,
    files: &mut BTreeMap<String, String>,
) {
    let has_rtpc_manifest = !combined.rtpc_manifest.is_empty();
    let has_music_fsm = combined.music_fsm.is_some();
    files.insert(
        "Buses.ts".to_string(),
        to_ts_default_export(&combined.buses),
    );
    files.insert(
        "Snapshots.ts".to_string(),
        to_ts_default_export(&combined.snapshots),
    );
    files.insert(
        "SoundMap.ts".to_string(),
        to_ts_default_export(&combined.sound_map),
    );
    files.insert(
        "Events.ts".to_string(),
        to_ts_default_export(&combined.events),
    );
    files.insert(
        "BankManifest.ts".to_string(),
        to_ts_default_export(&combined.banks),
    );
    if has_rtpc_manifest {
        files.insert(
            "RTPCManifest.ts".to_string(),
            to_ts_default_export(&combined.rtpc_manifest),
        );
    }
    if let Some(ref music_fsm) = combined.music_fsm {
        files.insert("MusicFSM.ts".to_string(), to_ts_default_export(music_fsm));
    }
    files.insert(
        "sound-manifest.json".to_string(),
        to_pretty_json(&combined.manifest),
    );
    files.insert(
        "audio-sizes.json".to_string(),
        to_pretty_json(&combined.precalculated_sizes),
    );
    files.insert(
        "index.ts".to_string(),
        ts_barrel_index(emit_registry_augmentation, has_rtpc_manifest, has_music_fsm),
    );
}

fn bus_filter_to_dto(cfg: &BusFilterConfig) -> BusFilterDto {
    match cfg {
        BusFilterConfig::Biquad {
            filter_type,
            frequency,
            q,
        } => BusFilterDto::Biquad {
            filter_type: *filter_type,
            frequency: *frequency,
            q: *q,
        },
        BusFilterConfig::Reverb {
            reverb_time,
            reverb_decay,
        } => BusFilterDto::Reverb {
            filter_type: "reverb",
            reverb_time: *reverb_time,
            reverb_decay: *reverb_decay,
        },
    }
}

fn normalize_project_config(
    project: &StudioProject,
    wav_plan: &WavAssetPlan,
) -> SceneGridCombinedConfig {
    let mut manifest = BTreeMap::new();
    let mut precalculated_sizes = BTreeMap::new();

    for planned in &wav_plan.assets {
        manifest.insert(
            planned.sound_id.clone(),
            ManifestEntryDto {
                url: planned.manifest_url.clone(),
                priority: planned.priority,
            },
        );
        precalculated_sizes.insert(planned.stem.clone(), planned.pcm_size_mib);
    }

    let buses = project
        .buses
        .iter()
        .map(|(bus_id, bus)| {
            let filter = bus.filter.as_ref().map(bus_filter_to_dto);
            let sidechain = bus
                .sidechain
                .filter(|sc| sc.enabled)
                .map(|_| BusSidechainDto { enabled: true });
            (
                bus_id.clone(),
                BusDto {
                    gain: bus.gain.unwrap_or(1.0),
                    filter,
                    sends: bus.sends.clone(),
                    sidechain,
                    rtpc: bus.rtpc.clone(),
                },
            )
        })
        .collect();

    let snapshots = project
        .snapshots
        .iter()
        .map(|(snapshot_id, snapshot)| {
            let snap_buses = snapshot
                .buses
                .iter()
                .map(|(bus_id, bus_cfg)| {
                    let filter = match &bus_cfg.filter {
                        SnapshotFilterOverride::Inherit => None,
                        SnapshotFilterOverride::Clear => Some(None),
                        SnapshotFilterOverride::Set(cfg) => Some(Some(bus_filter_to_dto(cfg))),
                    };
                    let sends = bus_cfg
                        .sends
                        .iter()
                        .map(|(target_bus, send_override)| {
                            let wire_val = match send_override {
                                SnapshotSendOverride::Set(multiplier) => Some(*multiplier),
                                SnapshotSendOverride::Remove => None,
                            };
                            (target_bus.clone(), wire_val)
                        })
                        .collect();
                    (
                        bus_id.clone(),
                        SnapshotBusDto {
                            gain: bus_cfg.gain.unwrap_or(1.0),
                            filter,
                            sends,
                            rtpc: bus_cfg.rtpc.clone(),
                        },
                    )
                })
                .collect();
            (snapshot_id.clone(), SnapshotDto { buses: snap_buses })
        })
        .collect();

    let sound_map = project
        .sounds
        .iter()
        .map(|(sound_id, sound)| {
            let variation = sound.variation.as_ref().map(|v| VariationDto {
                pitch_var: v.pitch_var,
                volume_var: v.volume_var,
                random_offset: v.random_offset,
            });
            let ducking = sound.ducking.as_ref().map(|d| SoundDuckingDto {
                target: d.target.clone(),
                intensity: d.intensity,
            });

            let entry = match sound.kind {
                SoundKind::Leaf => {
                    let voice = sound.voice.as_ref().map(|v| VoiceDto {
                        priority: v.priority,
                        virtualization: v.virtualization,
                    });
                    let spatial = sound.spatial.as_ref().map(|s| match s {
                        SpatialSetting::Bool(flag) => SpatialSettingDto::Bool(*flag),
                        SpatialSetting::Config(cfg) => {
                            SpatialSettingDto::Config(SpatialConfigDto {
                                distance_model: cfg.distance_model,
                                panning_model: cfg.panning_model,
                                ref_distance: cfg.ref_distance,
                                max_distance: cfg.max_distance,
                                rolloff_factor: cfg.rolloff_factor,
                            })
                        }
                    });
                    let has_panner = sound.has_panner.filter(|enabled| *enabled);
                    SoundMapEntryDto::Leaf(LeafSoundDto {
                        bus_id: sound.bus_id.clone(),
                        is_loop: sound.is_loop,
                        variation,
                        voice,
                        ducking,
                        tail: sound.tail.clone(),
                        spatial,
                        has_panner,
                        rtpc: sound.rtpc.clone(),
                    })
                }
                SoundKind::Container => {
                    let cfg = sound
                        .container
                        .as_ref()
                        .expect("validated container sound has container config");
                    SoundMapEntryDto::Container(ContainerSoundDto {
                        is_container: true,
                        bus_id: sound.effective_bus_id().map(ToString::to_string),
                        mode: cfg.mode,
                        sources: cfg.sources.clone(),
                        volume_range: cfg.volume_range,
                        pitch_range: cfg.pitch_range,
                        variation,
                        ducking,
                        tail: sound.tail.clone(),
                        rtpc: sound.rtpc.clone(),
                    })
                }
                SoundKind::Layered => {
                    let cfg = sound
                        .layered
                        .as_ref()
                        .expect("validated layered sound has layered config");
                    SoundMapEntryDto::Layered(LayeredSoundDto {
                        is_layered: true,
                        bus_id: sound.bus_id.clone(),
                        layers: cfg
                            .layers
                            .iter()
                            .map(|layer| LayerDto {
                                src: layer.src.clone(),
                                delay: layer.delay,
                                volume: layer.volume,
                                rate: layer.rate,
                            })
                            .collect(),
                        ducking,
                    })
                }
                SoundKind::Switch => {
                    let cfg = sound
                        .switch
                        .as_ref()
                        .expect("validated switch sound has switch config");
                    SoundMapEntryDto::Switch(SwitchSoundDto {
                        is_switch: true,
                        bus_id: sound.effective_bus_id().map(ToString::to_string),
                        switch_group: cfg.switch_group.clone(),
                        switches: cfg.switches.clone(),
                        default_switch: cfg.default_switch.clone(),
                        hysteresis: cfg.hysteresis,
                        variation,
                        ducking,
                        tail: sound.tail.clone(),
                        rtpc: sound.rtpc.clone(),
                    })
                }
                SoundKind::Scatterer => {
                    let cfg = sound
                        .scatterer
                        .as_ref()
                        .expect("validated scatterer sound has scatterer config");
                    SoundMapEntryDto::Scatterer(ScattererSoundDto {
                        is_scatterer: true,
                        sources: cfg.sources.clone(),
                        spawn_rate: cfg.spawn_rate,
                        scatter_distance: cfg.scatter_distance,
                        max_polyphony: cfg.max_polyphony,
                        sync: cfg.sync.as_ref().map(|sync| ScattererSyncDto {
                            quantize: sync.quantize,
                            reference_track_id: sync.reference_track_id.clone(),
                        }),
                        variation,
                        ducking,
                        tail: sound.tail.clone(),
                        rtpc: sound.rtpc.clone(),
                    })
                }
                SoundKind::SmartLoop => {
                    let cfg = sound
                        .smart_loop
                        .as_ref()
                        .expect("validated smart_loop sound has smart_loop config");
                    SoundMapEntryDto::SmartLoop(SmartLoopSoundDto {
                        bus_id: sound.bus_id.clone(),
                        smart_loop: SmartLoopConfigDto {
                            regions: cfg.regions.clone(),
                            bpm: cfg.bpm,
                            beats_per_bar: cfg.beats_per_bar,
                            crossfade: cfg.crossfade,
                            magnets: cfg
                                .magnets
                                .iter()
                                .map(|magnet| SmartLoopMagnetDto {
                                    region: magnet.region.clone(),
                                    target_region: magnet.target_region.clone(),
                                    condition: EventActionConditionDto {
                                        param: magnet.condition.param.clone(),
                                        operator: magnet.condition.operator,
                                        value: magnet.condition.value,
                                        hysteresis: magnet.condition.hysteresis,
                                    },
                                    quantize: magnet.quantize,
                                    transition_region_name: magnet.transition_region_name.clone(),
                                    crossfade_duration: magnet.crossfade_duration,
                                    tail_duration: magnet.tail_duration,
                                    offset_mode: magnet.offset_mode,
                                })
                                .collect(),
                        },
                    })
                }
            };

            (sound_id.clone(), entry)
        })
        .collect();

    let events = project
        .events
        .iter()
        .map(|(event_id, event)| {
            let actions = event
                .actions
                .iter()
                .map(|action| {
                    let kind = match &action.kind {
                        super::model::EventActionKind::Play { target } => {
                            EventActionKindDto::Play {
                                target: target.clone(),
                            }
                        }
                        super::model::EventActionKind::Stop { target, options } => {
                            EventActionKindDto::Stop {
                                target: target.clone(),
                                options: options.as_ref().map(|opts| StopOptionsDto {
                                    allow_tail: opts.allow_tail,
                                    fade_out: opts.fade_out,
                                }),
                            }
                        }
                        super::model::EventActionKind::Pause { target } => {
                            EventActionKindDto::Pause {
                                target: target.clone(),
                            }
                        }
                        super::model::EventActionKind::Resume { target } => {
                            EventActionKindDto::Resume {
                                target: target.clone(),
                            }
                        }
                        super::model::EventActionKind::SetMixerState { snapshot_name } => {
                            EventActionKindDto::SetMixerState {
                                snapshot_name: snapshot_name.clone(),
                            }
                        }
                        super::model::EventActionKind::AddMixerModifier {
                            snapshot_name,
                            modifier_id,
                            priority,
                        } => EventActionKindDto::AddMixerModifier {
                            snapshot_name: snapshot_name.clone(),
                            modifier_id: modifier_id.clone(),
                            priority: *priority,
                        },
                        super::model::EventActionKind::RemoveMixerModifier { modifier_id } => {
                            EventActionKindDto::RemoveMixerModifier {
                                modifier_id: modifier_id.clone(),
                            }
                        }
                        super::model::EventActionKind::TriggerEvent { target } => {
                            EventActionKindDto::TriggerEvent {
                                target: target.clone(),
                            }
                        }
                        super::model::EventActionKind::LoadBank { target } => {
                            EventActionKindDto::LoadBank {
                                target: target.clone(),
                            }
                        }
                        super::model::EventActionKind::UnloadBank { target } => {
                            EventActionKindDto::UnloadBank {
                                target: target.clone(),
                            }
                        }
                        super::model::EventActionKind::CancelPending {
                            target_tags,
                            stop_active_voices,
                        } => EventActionKindDto::CancelPending {
                            target_tags: target_tags.clone(),
                            stop_active_voices: *stop_active_voices,
                        },
                        super::model::EventActionKind::SetRtpc { param, value } => {
                            EventActionKindDto::SetRtpc {
                                param: param.clone(),
                                value: *value,
                            }
                        }
                        super::model::EventActionKind::StartLoop {
                            target,
                            start_region,
                        } => EventActionKindDto::StartLoop {
                            target: target.clone(),
                            start_region: start_region.clone(),
                        },
                        super::model::EventActionKind::StopLoop { target } => {
                            EventActionKindDto::StopLoop {
                                target: target.clone(),
                            }
                        }
                        super::model::EventActionKind::MusicTransition {
                            target,
                            target_region,
                            transition_region_name,
                            options,
                        } => EventActionKindDto::MusicTransition {
                            target: target.clone(),
                            target_region: target_region.clone(),
                            transition_region_name: transition_region_name.clone(),
                            options: options.as_ref().map(|opts| MusicTransitionOptionsDto {
                                quantize: opts.quantize,
                                quantize_interval: opts.quantize_interval,
                                crossfade_duration: opts.crossfade_duration,
                                tail_duration: opts.tail_duration,
                                interruptable: opts.interruptable,
                                offset_mode: opts.offset_mode,
                                blend_mode: opts.blend_mode,
                            }),
                        },
                        super::model::EventActionKind::PlayStinger {
                            target,
                            quantize,
                            reference_track_id,
                        } => EventActionKindDto::PlayStinger {
                            target: target.clone(),
                            quantize: *quantize,
                            reference_track_id: reference_track_id.clone(),
                        },
                    };
                    let condition = action
                        .condition
                        .as_ref()
                        .map(|cond| EventActionConditionDto {
                            param: cond.param.clone(),
                            operator: cond.operator,
                            value: cond.value,
                            hysteresis: cond.hysteresis,
                        });
                    EventActionDto {
                        kind,
                        delay: action.delay,
                        probability: action.probability,
                        condition,
                        tags: action.tags.clone(),
                    }
                })
                .collect();
            (event_id.clone(), EventDto { actions })
        })
        .collect();

    let banks = project
        .banks
        .iter()
        .map(|(bank_id, bank)| {
            let emitted_id = if project.export_settings.emit_bank_id {
                Some(bank_id.clone())
            } else {
                None
            };
            (
                bank_id.clone(),
                BankDto {
                    id: emitted_id,
                    sounds: bank.sounds.clone(),
                },
            )
        })
        .collect();

    let rtpc_manifest = project
        .rtpc_manifest
        .iter()
        .map(|(param_id, cfg)| {
            (
                param_id.clone(),
                RtpcParamDto {
                    attack: cfg.attack,
                    release: cfg.release,
                    default_value: cfg.default_value,
                },
            )
        })
        .collect();

    let music_fsm = project.music_fsm.as_ref().map(|fsm| MusicFsmDto {
        initial_state: fsm.initial_state.clone(),
        global_edges: fsm.global_edges.iter().map(music_edge_to_dto).collect(),
        states: fsm
            .states
            .iter()
            .map(|(state_id, node)| {
                (
                    state_id.clone(),
                    MusicStateNodeDto {
                        id: node.id.clone(),
                        sound_id: node.sound_id.clone(),
                        sequencer_region: node.sequencer_region.clone(),
                        active_snapshot: node.active_snapshot.clone(),
                        edges: node.edges.iter().map(music_edge_to_dto).collect(),
                    },
                )
            })
            .collect(),
    });

    SceneGridCombinedConfig {
        manifest,
        buses,
        snapshots,
        sound_map,
        events,
        banks,
        rtpc_manifest,
        music_fsm,
        precalculated_sizes,
        sequencer: project.sequencer.map(|seq| SequencerDto { ppqn: seq.ppqn }),
        ram_quota_mb: project.export_settings.ram_quota_mb,
        global_voice_limit: project.export_settings.global_voice_limit,
        seed: project.export_settings.seed,
    }
}

fn music_edge_to_dto(edge: &MusicTransitionEdge) -> MusicTransitionEdgeDto {
    MusicTransitionEdgeDto {
        target_state: edge.target_state.clone(),
        conditions: edge
            .conditions
            .iter()
            .map(|cond| EventActionConditionDto {
                param: cond.param.clone(),
                operator: cond.operator,
                value: cond.value,
                hysteresis: cond.hysteresis,
            })
            .collect(),
        sync_rule: edge.sync_rule,
        interruptable: edge.interruptable,
        crossfade_duration: edge.crossfade_duration,
        transition_region_name: edge.transition_region_name.clone(),
        stinger_id: edge.stinger_id.clone(),
    }
}

fn build_aliases(project: &StudioProject) -> BTreeMap<String, AliasEntryDto> {
    let mut aliases = BTreeMap::new();

    for (sound_id, sound) in &project.sounds {
        if !sound.kind.owns_wav_asset() {
            continue;
        }
        let force_structured = sound
            .cli_alias
            .as_ref()
            .is_some_and(|meta| meta.force_structured);
        let is_looping_true = sound
            .cli_alias
            .as_ref()
            .and_then(|meta| meta.chunk_is_looping)
            == Some(true);
        let has_non_default_priority = sound.manifest_priority == ManifestPriority::High;

        let entry = if is_looping_true || has_non_default_priority || force_structured {
            AliasEntryDto::Structured {
                file: sound.asset_stem.clone(),
                priority: Some(sound.manifest_priority),
                is_looping: if is_looping_true { Some(true) } else { None },
            }
        } else {
            AliasEntryDto::Shorthand(sound.asset_stem.clone())
        };

        aliases.insert(sound_id.clone(), entry);
    }

    aliases
}

fn to_pretty_json<T: Serialize>(value: &T) -> String {
    let mut json =
        serde_json::to_string_pretty(value).expect("SceneGrid export DTOs are always JSON-valid");
    json.push('\n');
    json
}

fn to_ts_default_export<T: Serialize>(value: &T) -> String {
    let json =
        serde_json::to_string_pretty(value).expect("SceneGrid export DTOs are always JSON-valid");
    format!("export default {json} as const;\n")
}

fn ts_barrel_index(
    emit_registry_augmentation: bool,
    has_rtpc_manifest: bool,
    has_music_fsm: bool,
) -> String {
    if !emit_registry_augmentation {
        let mut lines = vec![
            "export { default as Buses } from './Buses.js';",
            "export { default as Snapshots } from './Snapshots.js';",
            "export { default as SoundMap } from './SoundMap.js';",
            "export { default as Events } from './Events.js';",
            "export { default as BankManifest } from './BankManifest.js';",
        ];
        if has_rtpc_manifest {
            lines.push("export { default as RTPCManifest } from './RTPCManifest.js';");
        }
        if has_music_fsm {
            lines.push("export { default as MusicFSM } from './MusicFSM.js';");
        }
        lines.push(
            "export { default as AudioSizes } from './audio-sizes.json' with { type: 'json' };",
        );
        lines.push("export { default as SoundManifest } from './sound-manifest.json' with { type: 'json' };");
        lines.push("");
        return lines.join("\n");
    }

    let mut lines = vec![
        "import type {} from '@scene-grid/engine';",
        "import type BankManifest from './BankManifest.js';",
        "import type Events from './Events.js';",
    ];
    if has_rtpc_manifest {
        lines.push("import type RTPCManifest from './RTPCManifest.js';");
    }
    lines.extend([
        "import type Snapshots from './Snapshots.js';",
        "import type SoundMap from './SoundMap.js';",
        "",
        "export { default as Buses } from './Buses.js';",
        "export { default as Snapshots } from './Snapshots.js';",
        "export { default as SoundMap } from './SoundMap.js';",
        "export { default as Events } from './Events.js';",
        "export { default as BankManifest } from './BankManifest.js';",
    ]);
    if has_rtpc_manifest {
        lines.push("export { default as RTPCManifest } from './RTPCManifest.js';");
    }
    if has_music_fsm {
        lines.push("export { default as MusicFSM } from './MusicFSM.js';");
    }
    lines.extend([
        "export { default as AudioSizes } from './audio-sizes.json' with { type: 'json' };",
        "export { default as SoundManifest } from './sound-manifest.json' with { type: 'json' };",
        "",
        "declare module '@scene-grid/engine' {",
        "    export interface SceneGridRegistry {",
        "        SoundIds: keyof typeof SoundMap;",
        "        EventIds: keyof typeof Events;",
        "        BankIds: keyof typeof BankManifest;",
        "        SnapshotIds: keyof typeof Snapshots;",
    ]);
    if has_rtpc_manifest {
        lines.push("        GameParamIds: keyof typeof RTPCManifest;");
    }
    lines.extend(["    }", "}", ""]);
    lines.join("\n")
}
