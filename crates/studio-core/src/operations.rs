//! Shared application operation models, DTOs, and error types exposed to UI and MCP adapters.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::scenegrid::SceneGridBoundaryInfo;
pub use crate::scenegrid::model::{
    BiquadFilterType, BusFilterConfig, BusSidechainConfig, ConditionOperator, ContainerConfig,
    ContainerMode, ContainerSourceItem, DuckingTarget, EventAction, EventActionCondition,
    EventActionKind, ExportPackagingMode, LayerConfig, LayeredConfig, RtpcBinding, RtpcBindings,
    RtpcCurve, RtpcCurvePresetType, RtpcParamConfig, RtpcPoint2D, RtpcTargetProperty,
    ScattererConfig, ScattererSyncConfig, SnapshotFilterOverride, SnapshotSendOverride,
    SoundDuckingConfig, SoundKind, SpatialConfig, SpatialDistanceModel, SpatialPanningModel,
    SpatialSetting, StopOptions, SwitchConfig, evaluate_rtpc_curve,
};
use crate::scenegrid::validation::{Diagnostic, EntityType, ValidationReport};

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

/// UI/MCP-neutral packaging mode selector decoupled from internal `scenegrid::model` types.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackagingModeOption {
    #[default]
    CombinedJson,
    SplitJson,
    EsTypeScriptBarrel,
}

impl PackagingModeOption {
    /// Returns the `0..=2` combo-box index for this packaging mode.
    pub const fn to_index(self) -> i32 {
        match self {
            Self::CombinedJson => 0,
            Self::SplitJson => 1,
            Self::EsTypeScriptBarrel => 2,
        }
    }

    /// Maps a combo-box index (`0..=2`) to a `PackagingModeOption`.
    pub const fn from_index(index: i32) -> Self {
        match index {
            1 => Self::SplitJson,
            2 => Self::EsTypeScriptBarrel,
            _ => Self::CombinedJson,
        }
    }

    /// Returns a human-readable label for display.
    pub const fn label(self) -> &'static str {
        match self {
            Self::CombinedJson => "Combined JSON",
            Self::SplitJson => "Split JSON",
            Self::EsTypeScriptBarrel => "ES / TypeScript Barrel",
        }
    }
}

impl From<ExportPackagingMode> for PackagingModeOption {
    fn from(value: ExportPackagingMode) -> Self {
        match value {
            ExportPackagingMode::CombinedJson => Self::CombinedJson,
            ExportPackagingMode::SplitJson => Self::SplitJson,
            ExportPackagingMode::EsTypeScriptBarrel => Self::EsTypeScriptBarrel,
        }
    }
}

impl From<PackagingModeOption> for ExportPackagingMode {
    fn from(value: PackagingModeOption) -> Self {
        match value {
            PackagingModeOption::CombinedJson => Self::CombinedJson,
            PackagingModeOption::SplitJson => Self::SplitJson,
            PackagingModeOption::EsTypeScriptBarrel => Self::EsTypeScriptBarrel,
        }
    }
}

/// Project metadata update payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMetadataUpdate {
    pub project_name: String,
    pub target_console_version: String,
    pub target_console_commit: Option<String>,
    pub source_wav_dir: Option<String>,
    pub export_output_dir: Option<String>,
}

/// Export settings update payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportConfigUpdate {
    pub packaging_mode: PackagingModeOption,
    pub asset_base_url: String,
    pub emit_bank_id: bool,
    pub emit_cli_handoff: bool,
    #[serde(default)]
    pub emit_registry_augmentation: bool,
    pub export_output_dir: Option<String>,
    #[serde(default)]
    pub ram_quota_mb: Option<f64>,
    #[serde(default)]
    pub global_voice_limit: Option<u32>,
    #[serde(default)]
    pub seed: Option<u64>,
}

/// Bus upsert input (explicit gain, optional send edge, optional filter and sidechain).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BusUpsertInput {
    pub id: String,
    pub gain: f64,
    pub send_target: Option<String>,
    pub send_gain: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<BusFilterConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidechain: Option<BusSidechainConfig>,
}

/// Milestone 1 leaf sound upsert input (no unsupported `src` indirection).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeafSoundUpsertInput {
    pub id: String,
    pub bus_id: String,
    pub asset_stem: Option<String>,
    pub source_path: Option<String>,
    pub bank_id: Option<String>,
    pub manifest_priority_high: bool,
    pub is_loop: bool,
    pub pitch_var: Option<f64>,
    pub volume_var: Option<f64>,
    pub random_offset: Option<f64>,
    pub voice_priority: Option<f64>,
    pub voice_virtualization: Option<String>,
    pub chunk_is_looping: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducking: Option<SoundDuckingConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial: Option<SpatialSetting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_panner: Option<bool>,
}

/// Composite `Container` sound upsert input (`isContainer: true`, optional `bus_id`, bank-exempt).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerSoundUpsertInput {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_id: Option<String>,
    pub mode: ContainerMode,
    pub sources: Vec<ContainerSourceItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_range: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_range: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_var: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_var: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_offset: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducking: Option<SoundDuckingConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<String>,
}

/// Composite `Layered` sound upsert input (`isLayered: true`, required `bus_id`, single-bank membership).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayeredSoundUpsertInput {
    pub id: String,
    pub bus_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bank_id: Option<String>,
    pub layers: Vec<LayerConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducking: Option<SoundDuckingConfig>,
}

/// Composite `Switch` sound upsert input (`isSwitch: true`, optional `bus_id`, bank-exempt).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwitchSoundUpsertInput {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_id: Option<String>,
    pub switch_group: String,
    #[serde(default)]
    pub switches: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_switch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hysteresis: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_var: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_var: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_offset: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducking: Option<SoundDuckingConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<String>,
}

/// Composite `Scatterer` sound upsert input (`isScatterer: true`, forbids `bus_id`, bank-exempt).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScattererSoundUpsertInput {
    pub id: String,
    pub sources: Vec<ContainerSourceItem>,
    pub spawn_rate: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scatter_distance: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_polyphony: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_var: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_var: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_offset: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducking: Option<SoundDuckingConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<String>,
}

/// Milestone 1 bank upsert input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankUpsertInput {
    pub id: String,
    pub sounds: Vec<String>,
}

/// Snapshot bus-gain upsert input (updates `gain` while preserving existing `filter` and `sends` overrides).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotBusGainInput {
    pub snapshot_id: String,
    pub bus_id: String,
    pub gain: f64,
}

/// Full snapshot bus override upsert input (`gain`, tri-state `filter`, and `sends` overrides).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotBusOverrideInput {
    pub snapshot_id: String,
    pub bus_id: String,
    pub gain: f64,
    #[serde(default, skip_serializing_if = "SnapshotFilterOverride::is_inherit")]
    pub filter: SnapshotFilterOverride,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sends: BTreeMap<String, SnapshotSendOverride>,
}

/// Global RTPC parameter upsert input (`IGlobalRTPCParameterConfig`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RtpcParamUpsertInput {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<f64>,
}

/// Event action upsert input supporting M1 (`play`, `stop`), M3, and M7.1a (`set_rtpc` + `condition`)
/// actions plus action-level metadata (`delay`, `probability`, `tags`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EventActionInput {
    pub event_id: String,
    pub action_type: String,
    pub target: String,
    pub allow_tail: bool,
    pub fade_out: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_active_voices: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<EventActionCondition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// Milestone 1 WAV asset reference upsert input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WavAssetUpsertInput {
    pub stem: String,
    pub source_path: String,
}

/// UI/MCP-neutral summary of the active project metadata and export settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectSummaryView {
    pub project_name: String,
    pub studio_format_version: String,
    pub target_console_version: String,
    pub target_console_commit: String,
    pub project_file_path: String,
    pub source_wav_dir: String,
    pub export_output_dir: String,
    pub packaging_mode: PackagingModeOption,
    pub asset_base_url: String,
    pub emit_bank_id: bool,
    pub emit_cli_handoff: bool,
    #[serde(default)]
    pub emit_registry_augmentation: bool,
    pub ram_quota_mb: Option<f64>,
    pub global_voice_limit: Option<u32>,
    pub seed: Option<u64>,
}

/// Read-only view of one bus.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BusView {
    pub id: String,
    pub gain: Option<f64>,
    pub sends: Vec<(String, f64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<BusFilterConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidechain: Option<BusSidechainConfig>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rtpc: RtpcBindings,
}

/// Read-only view of one sound entry (leaf or composite).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundView {
    pub id: String,
    #[serde(default)]
    pub kind: SoundKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_stem: Option<String>,
    pub source_path: String,
    pub bank_id: String,
    pub manifest_priority: String,
    pub is_loop: bool,
    pub pitch_var: Option<f64>,
    pub volume_var: Option<f64>,
    pub random_offset: Option<f64>,
    pub voice_priority: Option<f64>,
    pub voice_virtualization: String,
    pub chunk_is_looping: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducking: Option<SoundDuckingConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial: Option<SpatialSetting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_panner: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<ContainerConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layered: Option<LayeredConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch: Option<SwitchConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scatterer: Option<ScattererConfig>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rtpc: RtpcBindings,
}

/// Read-only view of one bank.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankView {
    pub id: String,
    pub declared_id: Option<String>,
    pub sounds: Vec<String>,
}

/// Read-only view of one bus override inside a snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotBusOverrideView {
    pub bus_id: String,
    pub gain: Option<f64>,
    #[serde(default, skip_serializing_if = "SnapshotFilterOverride::is_inherit")]
    pub filter: SnapshotFilterOverride,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sends: Vec<(String, SnapshotSendOverride)>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rtpc: RtpcBindings,
}

/// Read-only view of one snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotView {
    pub id: String,
    pub bus_gains: Vec<(String, Option<f64>)>,
    #[serde(default)]
    pub bus_overrides: Vec<SnapshotBusOverrideView>,
}

/// Read-only view of one global RTPC parameter declaration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RtpcParamView {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<f64>,
}

/// Read-only view of one event action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventActionView {
    pub action_type: String,
    pub target: String,
    pub allow_tail: Option<bool>,
    pub fade_out: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_active_voices: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<EventActionCondition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// Read-only view of one event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventView {
    pub id: String,
    pub actions: Vec<EventActionView>,
}

/// Read-only view of one WAV asset / CLI preview row computed inside `studio-core`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetPreviewView {
    pub sound_id: String,
    pub stem: String,
    pub source_path: String,
    pub resolved_path: String,
    pub export_asset_path: String,
    pub pcm_mib_display: String,
    pub manifest_entry: String,
    pub alias_entry: String,
    pub loop_metadata: String,
}

/// Structured preflight/export diagnostic projection suitable for UI and MCP consumers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticView {
    pub severity: String,
    pub code: String,
    pub entity_type: String,
    pub entity_id: String,
    pub field_path: String,
    pub message: String,
}

/// Dry-run export plan summary returned without writing files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPlanPreview {
    pub packaging_mode: PackagingModeOption,
    pub output_dir: String,
    #[serde(default)]
    pub emit_registry_augmentation: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub planned_files: Vec<String>,
    pub assets: Vec<AssetPreviewView>,
    pub warnings: Vec<DiagnosticView>,
}

/// Result summary returned after an atomic WAV package export succeeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportOutcomeView {
    pub packaging_mode: PackagingModeOption,
    pub output_dir: String,
    #[serde(default)]
    pub emit_registry_augmentation: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub written_files: Vec<String>,
    pub copied_wavs: Vec<String>,
    pub warnings: Vec<DiagnosticView>,
}

/// Outcome returned after a successful `StudioCore::undo` or `StudioCore::redo` step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryActionOutcome {
    /// Human-readable label of the edit that was undone or redone.
    pub action_label: String,
    /// Updated history state immediately following the undo or redo step.
    pub history: HistoryStateView,
}

/// Refactoring summary returned after an atomic entity rename in `StudioCore`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenameEntityOutcome {
    pub entity_type: EntityType,
    pub old_id: String,
    pub new_id: String,
    pub changed: bool,
    pub updated_references: usize,
    pub updated_locations: Vec<String>,
}

/// Read-only view of the active project's bounded undo/redo history state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryStateView {
    pub can_undo: bool,
    pub can_redo: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redo_label: Option<String>,
    pub undo_depth: usize,
    pub redo_depth: usize,
    pub max_depth: usize,
    pub current_revision: u64,
    pub is_dirty_from_saved: bool,
}

/// Full UI/MCP-neutral snapshot of the currently open Milestone 1 project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectSnapshotView {
    pub summary: ProjectSummaryView,
    pub buses: Vec<BusView>,
    pub sounds: Vec<SoundView>,
    pub banks: Vec<BankView>,
    pub snapshots: Vec<SnapshotView>,
    pub events: Vec<EventView>,
    #[serde(default)]
    pub rtpc_params: Vec<RtpcParamView>,
    pub assets: Vec<AssetPreviewView>,
    pub diagnostics: Vec<DiagnosticView>,
}

/// Converts a core `ValidationReport` into `DiagnosticView` records without raw string heuristics.
pub fn diagnostics_to_views(report: &ValidationReport) -> Vec<DiagnosticView> {
    report.diagnostics.iter().map(diagnostic_to_view).collect()
}

/// Converts a single `Diagnostic` into a `DiagnosticView`.
pub fn diagnostic_to_view(diag: &Diagnostic) -> DiagnosticView {
    DiagnosticView {
        severity: serde_enum_token(&diag.severity),
        code: serde_enum_token(&diag.code),
        entity_type: serde_enum_token(&diag.entity_type),
        entity_id: diag.entity_id.clone(),
        field_path: diag.field_path.clone(),
        message: diag.message.clone(),
    }
}

fn serde_enum_token<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).map_or_default(|s| s.trim_matches('"').to_string())
}

/// Uniform error type returned by `StudioCore` UI/MCP-neutral service operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationError {
    /// Operation requires an open project, but none is currently loaded.
    NoActiveProject,
    /// Undo requested when the active project's undo stack is empty.
    NothingToUndo,
    /// Redo requested when the active project's redo stack is empty.
    NothingToRedo,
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
            Self::NothingToUndo => write!(f, "nothing to undo"),
            Self::NothingToRedo => write!(f, "nothing to redo"),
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
