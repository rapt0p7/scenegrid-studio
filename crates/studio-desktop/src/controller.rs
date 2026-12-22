//! Thin UI state controller mediating between Slint bindings and `studio-core`.
//!
//! Uses only `StudioCore` and `studio_core::operations::*` — never parses WAVs,
//! never computes PCM MiB, never builds SceneGrid JSON, and never calls filesystem APIs directly.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

#[cfg(test)]
use crate::dialogs::DesktopDialogs;
use crate::dialogs::{
    self, FolderDialogResult, MultiFileDialogResult, OpenFileDialogResult, SaveFileDialogResult,
};

use studio_core::StudioCore;
#[cfg(test)]
use studio_core::operations::SnapshotBusGainInput;
use studio_core::operations::{
    ApplicationStatus, AssetPreviewView, BankUpsertInput, BankView, BiquadFilterType,
    BusFilterConfig, BusSidechainConfig, BusUpsertInput, BusView, ConditionConfig,
    ConditionOperator, ContainerMode, ContainerSoundUpsertInput, ContainerSourceItem,
    DiagnosticView, DuckingTarget, EventActionCondition, EventActionInput, EventActionView,
    EventView, ExportConfigUpdate, GridDivision, HistoryStateView, LayerConfig,
    LayeredSoundUpsertInput, LeafSoundUpsertInput, OperationError, PackagingModeOption,
    ProjectMetadataUpdate, ProjectSnapshotView, QuantizeType, RenameEntityOutcome, RtpcBinding,
    RtpcBindings, RtpcCurve, RtpcCurvePresetType, RtpcParamUpsertInput, RtpcParamView, RtpcPoint2D,
    RtpcTargetProperty, ScattererSoundUpsertInput, ScattererSyncConfig, SequencerConfig,
    SequencerConfigView, SequencerPpqn, SmartLoopMagnetConfig, SmartLoopMagnetInput,
    SmartLoopOffsetMode, SmartLoopRegion, SmartLoopRegionInput, SmartLoopSoundInput,
    SnapshotBusOverrideInput, SnapshotBusOverrideView, SnapshotFilterOverride,
    SnapshotSendOverride, SnapshotView, SoundDuckingConfig, SoundKind, SoundView, SpatialConfig,
    SpatialDistanceModel, SpatialPanningModel, SpatialSetting, SwitchSoundUpsertInput,
    WavAssetUpsertInput, diagnostics_to_views, evaluate_rtpc_curve,
};

pub const TAB_BUSES: i32 = 0;
pub const TAB_SOUNDS: i32 = 1;
pub const TAB_BANKS: i32 = 2;
pub const TAB_SNAPSHOTS: i32 = 3;
pub const TAB_EVENTS: i32 = 4;
pub const TAB_ASSETS: i32 = 5;
pub const TAB_EXPORT: i32 = 6;
pub const TAB_RTPC: i32 = 7;

pub const MIXER_SUBVIEW_CONSOLE: i32 = 0;
pub const MIXER_SUBVIEW_INSPECTOR: i32 = 1;
pub const MIXER_PREVIEW_BASE_LABEL: &str = "Base Mix (none)";
pub const MIN_MIXER_FADER_GAIN: f64 = 0.0;
pub const MAX_MIXER_FADER_GAIN: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingProjectAction {
    NewProject,
    OpenProject(String),
    ReloadProject,
    CloseWindow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenProjectDialogAction {
    PromptDialog { initial_path: String },
    OpenDirectly(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveProjectDialogAction {
    PromptDialog {
        initial_path: String,
        default_project_name: String,
    },
    SaveDirectly(String),
}

const BUS_FILTER_NONE_INDEX: i32 = 0;
const BUS_FILTER_REVERB_INDEX: i32 = 9;
const SNAP_FILTER_INHERIT_INDEX: i32 = 0;
const SNAP_FILTER_CLEAR_INDEX: i32 = 1;
const SNAP_FILTER_REVERB_INDEX: i32 = 10;
const SNAP_SEND_MODE_MULTIPLY: i32 = 0;
const SNAP_SEND_MODE_REMOVE: i32 = 1;
const DEFAULT_BIQUAD_FREQUENCY: &str = "1000";

const SOUND_SPATIAL_MODE_NONE: i32 = 0;
const SOUND_SPATIAL_MODE_FALSE: i32 = 1;
const SOUND_SPATIAL_MODE_TRUE: i32 = 2;
const SOUND_SPATIAL_MODE_CUSTOM: i32 = 3;

const SPATIAL_DIST_DEFAULT_INDEX: i32 = 0;
const SPATIAL_DIST_LINEAR_INDEX: i32 = 1;
const SPATIAL_DIST_INVERSE_INDEX: i32 = 2;
const SPATIAL_DIST_EXPONENTIAL_INDEX: i32 = 3;

const SPATIAL_PAN_DEFAULT_INDEX: i32 = 0;
const SPATIAL_PAN_HRTF_INDEX: i32 = 1;
const SPATIAL_PAN_EQUALPOWER_INDEX: i32 = 2;

const EVENT_ACTION_PLAY_INDEX: i32 = 0;
const EVENT_ACTION_STOP_INDEX: i32 = 1;
const EVENT_ACTION_PAUSE_INDEX: i32 = 2;
const EVENT_ACTION_RESUME_INDEX: i32 = 3;
const EVENT_ACTION_SET_MIXER_STATE_INDEX: i32 = 4;
const EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX: i32 = 5;
const EVENT_ACTION_REMOVE_MIXER_MODIFIER_INDEX: i32 = 6;
const EVENT_ACTION_TRIGGER_EVENT_INDEX: i32 = 7;
const EVENT_ACTION_LOAD_BANK_INDEX: i32 = 8;
const EVENT_ACTION_UNLOAD_BANK_INDEX: i32 = 9;
const EVENT_ACTION_CANCEL_PENDING_INDEX: i32 = 10;
const EVENT_ACTION_SET_RTPC_INDEX: i32 = 11;

const CONDITION_OP_EQ_INDEX: i32 = 0;
const CONDITION_OP_NE_INDEX: i32 = 1;
const CONDITION_OP_GT_INDEX: i32 = 2;
const CONDITION_OP_GTE_INDEX: i32 = 3;
const CONDITION_OP_LT_INDEX: i32 = 4;
const CONDITION_OP_LTE_INDEX: i32 = 5;

const CANCEL_STOP_ACTIVE_UNSET_INDEX: i32 = 0;
const CANCEL_STOP_ACTIVE_TRUE_INDEX: i32 = 1;
const CANCEL_STOP_ACTIVE_FALSE_INDEX: i32 = 2;

pub const SOUND_KIND_LEAF_INDEX: i32 = 0;
pub const SOUND_KIND_CONTAINER_INDEX: i32 = 1;
pub const SOUND_KIND_LAYERED_INDEX: i32 = 2;
pub const SOUND_KIND_SWITCH_INDEX: i32 = 3;
pub const SOUND_KIND_SCATTERER_INDEX: i32 = 4;
pub const SOUND_KIND_SMART_LOOP_INDEX: i32 = 5;

pub const QUANTIZE_IMMEDIATE_INDEX: i32 = 0;
pub const QUANTIZE_NEXT_BEAT_INDEX: i32 = 1;
pub const QUANTIZE_NEXT_BAR_INDEX: i32 = 2;
pub const QUANTIZE_NEXT_GRID_INDEX: i32 = 3;
pub const QUANTIZE_EXACT_PULSE_INDEX: i32 = 4;

pub const GRID_DIVISION_QUARTER_INDEX: i32 = 0;
pub const GRID_DIVISION_EIGHTH_INDEX: i32 = 1;
pub const GRID_DIVISION_SIXTEENTH_INDEX: i32 = 2;
pub const GRID_DIVISION_THIRTY_SECOND_INDEX: i32 = 3;

pub const SMART_LOOP_OFFSET_UNSET_INDEX: i32 = 0;
pub const SMART_LOOP_OFFSET_NONE_INDEX: i32 = 1;
pub const SMART_LOOP_OFFSET_RELATIVE_INDEX: i32 = 2;
pub const SMART_LOOP_OFFSET_INVERTED_INDEX: i32 = 3;

pub const SEQUENCER_PPQN_UNSET_INDEX: i32 = 0;
pub const SEQUENCER_PPQN_96_INDEX: i32 = 1;
pub const SEQUENCER_PPQN_192_INDEX: i32 = 2;
pub const SEQUENCER_PPQN_480_INDEX: i32 = 3;
pub const SEQUENCER_PPQN_960_INDEX: i32 = 4;

const CONSOLE_DEFAULT_SAMPLE_RATE: u32 = 44_100;

const DEFAULT_SCATTERER_SPAWN_MIN: &str = "500";
const DEFAULT_SCATTERER_SPAWN_MAX: &str = "2000";

const CONTAINER_MODE_RANDOM_INDEX: i32 = 0;
const CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX: i32 = 1;
const CONTAINER_MODE_SEQUENCE_INDEX: i32 = 2;

pub const PICKER_NONE_LABEL: &str = "(none)";
pub const PICKER_MISSING_PREFIX: &str = "(missing) ";
const DUCKING_SIDECHAIN_SUFFIX: &str = " [SC]";

pub const RTPC_CONTEXT_BUS: i32 = 0;
pub const RTPC_CONTEXT_SNAPSHOT_BUS: i32 = 1;
pub const RTPC_CONTEXT_SOUND: i32 = 2;

pub const RTPC_TARGET_GAIN_INDEX: i32 = 0;
pub const RTPC_TARGET_FILTER_FREQ_INDEX: i32 = 1;
pub const RTPC_TARGET_PAN_INDEX: i32 = 2;
pub const RTPC_TARGET_PITCH_INDEX: i32 = 3;
pub const RTPC_TARGET_SEND_LEVEL_INDEX: i32 = 4;

pub const RTPC_CURVE_MODE_PRESET: i32 = 0;
pub const RTPC_CURVE_MODE_POINTS: i32 = 1;

pub const RTPC_PRESET_LINEAR_INDEX: i32 = 0;
pub const RTPC_PRESET_LOG_INDEX: i32 = 1;
pub const RTPC_PRESET_EXP_INDEX: i32 = 2;
pub const RTPC_PRESET_SCURVE_INDEX: i32 = 3;

const RTPC_CURVE_SAMPLE_SEGMENTS: usize = 48;
const RTPC_PRESET_SEED_POINT_COUNT: usize = 5;
const RTPC_VIEWBOX_MIN: f64 = 4.0;
const RTPC_VIEWBOX_SPAN: f64 = 92.0;

const RTPC_CANVAS_DEFAULT_LOGICAL_WIDTH: u32 = 720;
const RTPC_CANVAS_DEFAULT_LOGICAL_HEIGHT: u32 = 138;
const RTPC_CANVAS_MIN_LOGICAL_WIDTH: u32 = 160;
const RTPC_CANVAS_MAX_LOGICAL_WIDTH: u32 = 4096;
const RTPC_CANVAS_MIN_LOGICAL_HEIGHT: u32 = 80;
const RTPC_CANVAS_MAX_LOGICAL_HEIGHT: u32 = 600;
const RTPC_CANVAS_MIN_DPR: f64 = 1.0;
const RTPC_CANVAS_MAX_DPR: f64 = 3.0;
const RTPC_CANVAS_MAX_BUFFER_DIM: f64 = 3840.0;
const RTPC_CANVAS_PAD_X_LOGICAL: f64 = 12.0;
const RTPC_CANVAS_PAD_Y_LOGICAL: f64 = 10.0;
const RTPC_AA_WIDTH_PX: f64 = 1.25;

// RGB palette matching centralized tokens in crates/studio-desktop/ui/theme.slint.
const RTPC_COLOR_BG_INPUT: [u8; 3] = [14, 14, 13];
const RTPC_COLOR_BG_BOARD: [u8; 3] = [11, 11, 10];
const RTPC_COLOR_BORDER_SUBTLE: [u8; 3] = [34, 34, 32];
const RTPC_COLOR_BORDER_DEFAULT: [u8; 3] = [42, 42, 39];
const RTPC_COLOR_BORDER_WIRE: [u8; 3] = [82, 82, 77];
const RTPC_COLOR_ACCENT: [u8; 3] = [255, 106, 26];
const RTPC_COLOR_ACCENT_BORDER: [u8; 3] = [154, 62, 13];
const RTPC_COLOR_INFO: [u8; 3] = [63, 169, 245];
const RTPC_COLOR_INK_WHITE: [u8; 3] = [255, 255, 255];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtpcEditorContext {
    Bus,
    SnapshotBus,
    Sound,
}

impl RtpcEditorContext {
    pub const fn from_index(index: i32) -> Option<Self> {
        match index {
            RTPC_CONTEXT_BUS => Some(Self::Bus),
            RTPC_CONTEXT_SNAPSHOT_BUS => Some(Self::SnapshotBus),
            RTPC_CONTEXT_SOUND => Some(Self::Sound),
            _ => None,
        }
    }
}

pub const fn rtpc_target_from_index(index: i32) -> Option<RtpcTargetProperty> {
    match index {
        RTPC_TARGET_GAIN_INDEX => Some(RtpcTargetProperty::Gain),
        RTPC_TARGET_FILTER_FREQ_INDEX => Some(RtpcTargetProperty::FilterFrequency),
        RTPC_TARGET_PAN_INDEX => Some(RtpcTargetProperty::Pan),
        RTPC_TARGET_PITCH_INDEX => Some(RtpcTargetProperty::Pitch),
        RTPC_TARGET_SEND_LEVEL_INDEX => Some(RtpcTargetProperty::SendLevel),
        _ => None,
    }
}

pub const fn index_from_rtpc_target(target: RtpcTargetProperty) -> i32 {
    match target {
        RtpcTargetProperty::Gain => RTPC_TARGET_GAIN_INDEX,
        RtpcTargetProperty::FilterFrequency => RTPC_TARGET_FILTER_FREQ_INDEX,
        RtpcTargetProperty::Pan => RTPC_TARGET_PAN_INDEX,
        RtpcTargetProperty::Pitch => RTPC_TARGET_PITCH_INDEX,
        RtpcTargetProperty::SendLevel => RTPC_TARGET_SEND_LEVEL_INDEX,
    }
}

pub const fn rtpc_preset_from_index(index: i32) -> Option<RtpcCurvePresetType> {
    match index {
        RTPC_PRESET_LINEAR_INDEX => Some(RtpcCurvePresetType::Linear),
        RTPC_PRESET_LOG_INDEX => Some(RtpcCurvePresetType::Logarithmic),
        RTPC_PRESET_EXP_INDEX => Some(RtpcCurvePresetType::Exponential),
        RTPC_PRESET_SCURVE_INDEX => Some(RtpcCurvePresetType::SCurve),
        _ => None,
    }
}

pub const fn index_from_rtpc_preset(preset: RtpcCurvePresetType) -> i32 {
    match preset {
        RtpcCurvePresetType::Linear => RTPC_PRESET_LINEAR_INDEX,
        RtpcCurvePresetType::Logarithmic => RTPC_PRESET_LOG_INDEX,
        RtpcCurvePresetType::Exponential => RTPC_PRESET_EXP_INDEX,
        RtpcCurvePresetType::SCurve => RTPC_PRESET_SCURVE_INDEX,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtpcPointDraft {
    pub x: String,
    pub y: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RtpcBindingEditorState {
    pub target_index: i32,
    pub game_param: String,
    pub send_target_bus: String,
    pub smoothing: String,
    pub curve_mode_index: i32,
    pub preset_type_index: i32,
    pub preset_min_x: String,
    pub preset_max_x: String,
    pub preset_min_y: String,
    pub preset_max_y: String,
    pub points: Vec<RtpcPointDraft>,
    pub points_are_unedited_default: bool,
    pub probe_u: Option<f64>,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub canvas_dpr: f64,
}

impl Default for RtpcBindingEditorState {
    fn default() -> Self {
        Self::default_for_target(RtpcTargetProperty::Gain)
    }
}

impl RtpcBindingEditorState {
    pub fn default_for_target(target: RtpcTargetProperty) -> Self {
        Self {
            target_index: index_from_rtpc_target(target),
            game_param: String::new(),
            send_target_bus: String::new(),
            smoothing: String::new(),
            curve_mode_index: RTPC_CURVE_MODE_PRESET,
            preset_type_index: RTPC_PRESET_LINEAR_INDEX,
            preset_min_x: "0".to_string(),
            preset_max_x: "1".to_string(),
            preset_min_y: "0".to_string(),
            preset_max_y: "1".to_string(),
            points: default_rtpc_points(),
            points_are_unedited_default: true,
            probe_u: None,
            canvas_width: RTPC_CANVAS_DEFAULT_LOGICAL_WIDTH,
            canvas_height: RTPC_CANVAS_DEFAULT_LOGICAL_HEIGHT,
            canvas_dpr: 1.0,
        }
    }

    pub fn from_binding(target: RtpcTargetProperty, binding: &RtpcBinding) -> Self {
        let mut state = Self::default_for_target(target);
        state.game_param = binding.game_param.clone();
        state.send_target_bus = binding.send_target_bus.clone().unwrap_or_default();
        state.smoothing = format_opt_f64(binding.smoothing);
        match &binding.curve {
            RtpcCurve::Preset {
                curve_type,
                min_x,
                max_x,
                min_y,
                max_y,
            } => {
                state.curve_mode_index = RTPC_CURVE_MODE_PRESET;
                state.preset_type_index = index_from_rtpc_preset(*curve_type);
                state.preset_min_x = format_rtpc_number(*min_x);
                state.preset_max_x = format_rtpc_number(*max_x);
                state.preset_min_y = format_rtpc_number(*min_y);
                state.preset_max_y = format_rtpc_number(*max_y);
                state.points = default_rtpc_points();
                state.points_are_unedited_default = true;
            }
            RtpcCurve::Points(pts) => {
                state.curve_mode_index = RTPC_CURVE_MODE_POINTS;
                state.points = pts
                    .iter()
                    .map(|p| RtpcPointDraft {
                        x: format_rtpc_number(p.x),
                        y: format_rtpc_number(p.y),
                    })
                    .collect();
                state.points_are_unedited_default = false;
            }
        }
        state
    }
}

fn default_rtpc_points() -> Vec<RtpcPointDraft> {
    vec![
        RtpcPointDraft {
            x: "0".to_string(),
            y: "0".to_string(),
        },
        RtpcPointDraft {
            x: "1".to_string(),
            y: "1".to_string(),
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtpcBindingRowView {
    pub target_key: String,
    pub target_index: i32,
    pub game_param: String,
    pub curve_summary: String,
    pub send_target_bus: String,
    pub smoothing_label: String,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtpcCurveImageBuffer {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RtpcCurveMarkerView {
    pub x_pct: f32,
    pub y_pct: f32,
    pub px: f64,
    pub py: f64,
    pub is_control_point: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RtpcCurvePreviewView {
    pub valid: bool,
    pub error_message: String,
    pub svg_commands: String,
    pub x_range_label: String,
    pub y_range_label: String,
    pub y_max_label: String,
    pub y_min_label: String,
    pub markers: Vec<RtpcCurveMarkerView>,
    pub image: Option<RtpcCurveImageBuffer>,
    pub probe_active: bool,
    pub probe_x_pct: f32,
    pub probe_y_pct: f32,
    pub probe_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtpcSectionMetaView {
    pub enabled: bool,
    pub guard_message: String,
    pub context_note: String,
    pub context_note_is_warning: bool,
    pub binding_count: i32,
    pub editing_existing: bool,
    pub target_quirk_hint: String,
    pub curve_mode_index: i32,
}

/// Precomputed combo-box model and selection state for a single-entity reference picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferencePickerOptions {
    pub options: Vec<String>,
    pub selected_index: i32,
    pub is_missing: bool,
}

/// Visual Mixer channel-strip view model resolved under Base Mix or active Snapshot Preview.
#[derive(Debug, Clone, PartialEq)]
pub struct MixerChannelView {
    pub bus_id: String,
    pub is_selected: bool,
    pub effective_gain: f64,
    pub base_gain: f64,
    pub gain_label: String,
    pub has_filter: bool,
    pub filter_badge: String,
    pub filter_detail: String,
    pub sidechain_enabled: bool,
    pub is_overridden: bool,
    pub has_rtpc: bool,
    pub rtpc_is_override: bool,
    pub rtpc_badge: String,
    pub sends_summary: String,
    pub sound_count: i32,
}

/// One proportional block rendered inside the `SmartLoop` Region Timeline Strip.
#[derive(Debug, Clone, PartialEq)]
pub struct SmartLoopTimelineSegmentView {
    pub region_id: String,
    pub label: String,
    pub start_pct: f32,
    pub width_pct: f32,
    pub pre_start_pct: f32,
    pub pre_width_pct: f32,
    pub has_pre_entry: bool,
    pub tail_width_pct: f32,
    pub has_tail: bool,
    pub lane_index: i32,
    pub color_index: i32,
    pub selected: bool,
}

/// Projected timeline view model for the currently edited `SmartLoop` sound.
#[derive(Debug, Clone, PartialEq)]
pub struct SmartLoopTimelineView {
    pub total_samples: f64,
    pub wav_frames: Option<u64>,
    pub wav_sample_rate: Option<u32>,
    pub sample_rate_note: String,
    pub summary_label: String,
    pub end_label: String,
    pub lane_count: i32,
    pub segments: Vec<SmartLoopTimelineSegmentView>,
}

fn grid_division_from_index(index: i32) -> Result<GridDivision, String> {
    match index {
        GRID_DIVISION_QUARTER_INDEX => Ok(GridDivision::Quarter),
        GRID_DIVISION_EIGHTH_INDEX => Ok(GridDivision::Eighth),
        GRID_DIVISION_SIXTEENTH_INDEX => Ok(GridDivision::Sixteenth),
        GRID_DIVISION_THIRTY_SECOND_INDEX => Ok(GridDivision::ThirtySecond),
        other => Err(format!("Invalid grid division index {other}.")),
    }
}

const fn index_from_grid_division(division: GridDivision) -> i32 {
    match division {
        GridDivision::Quarter => GRID_DIVISION_QUARTER_INDEX,
        GridDivision::Eighth => GRID_DIVISION_EIGHTH_INDEX,
        GridDivision::Sixteenth => GRID_DIVISION_SIXTEENTH_INDEX,
        GridDivision::ThirtySecond => GRID_DIVISION_THIRTY_SECOND_INDEX,
    }
}

fn parse_quantize_from_fields(
    quantize_index: i32,
    grid_div_index: i32,
    pulse_offset_raw: &str,
    label: &str,
) -> Result<QuantizeType, String> {
    match quantize_index {
        QUANTIZE_IMMEDIATE_INDEX => Ok(QuantizeType::Immediate),
        QUANTIZE_NEXT_BEAT_INDEX => Ok(QuantizeType::NextBeat),
        QUANTIZE_NEXT_BAR_INDEX => Ok(QuantizeType::NextBar),
        QUANTIZE_NEXT_GRID_INDEX => {
            let division = grid_division_from_index(grid_div_index)?;
            Ok(QuantizeType::NextGridDivision { division })
        }
        QUANTIZE_EXACT_PULSE_INDEX => {
            let pulse_offset =
                parse_required_f64(pulse_offset_raw, &format!("{label} pulse offset"))?;
            if !pulse_offset.is_finite() || pulse_offset < 0.0 || pulse_offset.fract() != 0.0 {
                return Err(format!(
                    "{label} pulse offset must be a finite non-negative integer, got {pulse_offset}."
                ));
            }
            Ok(QuantizeType::ExactPulse { pulse_offset })
        }
        other => Err(format!("Invalid {label} quantize index {other}.")),
    }
}

fn decompose_quantize(q: QuantizeType) -> (i32, i32, String) {
    match q {
        QuantizeType::Immediate => (
            QUANTIZE_IMMEDIATE_INDEX,
            GRID_DIVISION_QUARTER_INDEX,
            String::new(),
        ),
        QuantizeType::NextBeat => (
            QUANTIZE_NEXT_BEAT_INDEX,
            GRID_DIVISION_QUARTER_INDEX,
            String::new(),
        ),
        QuantizeType::NextBar => (
            QUANTIZE_NEXT_BAR_INDEX,
            GRID_DIVISION_QUARTER_INDEX,
            String::new(),
        ),
        QuantizeType::NextGridDivision { division } => (
            QUANTIZE_NEXT_GRID_INDEX,
            index_from_grid_division(division),
            String::new(),
        ),
        QuantizeType::ExactPulse { pulse_offset } => (
            QUANTIZE_EXACT_PULSE_INDEX,
            GRID_DIVISION_QUARTER_INDEX,
            format_delay_ms_display(pulse_offset),
        ),
    }
}

/// Formats a `QuantizeType` rule for compact UI lists and summaries.
pub fn format_quantize_summary(q: QuantizeType) -> String {
    match q {
        QuantizeType::Immediate => "Immediate".to_string(),
        QuantizeType::NextBeat => "NextBeat".to_string(),
        QuantizeType::NextBar => "NextBar".to_string(),
        QuantizeType::NextGridDivision { division } => format!("Grid {}", division.as_str()),
        QuantizeType::ExactPulse { pulse_offset } => {
            format!("Pulse {}", format_delay_ms_display(pulse_offset))
        }
    }
}

fn offset_mode_from_index(index: i32) -> Result<Option<SmartLoopOffsetMode>, String> {
    match index {
        SMART_LOOP_OFFSET_UNSET_INDEX => Ok(None),
        SMART_LOOP_OFFSET_NONE_INDEX => Ok(Some(SmartLoopOffsetMode::None)),
        SMART_LOOP_OFFSET_RELATIVE_INDEX => Ok(Some(SmartLoopOffsetMode::Relative)),
        SMART_LOOP_OFFSET_INVERTED_INDEX => Ok(Some(SmartLoopOffsetMode::Inverted)),
        other => Err(format!("Invalid SmartLoop offset mode index {other}.")),
    }
}

const fn index_from_offset_mode(mode: Option<SmartLoopOffsetMode>) -> i32 {
    match mode {
        None => SMART_LOOP_OFFSET_UNSET_INDEX,
        Some(SmartLoopOffsetMode::None) => SMART_LOOP_OFFSET_NONE_INDEX,
        Some(SmartLoopOffsetMode::Relative) => SMART_LOOP_OFFSET_RELATIVE_INDEX,
        Some(SmartLoopOffsetMode::Inverted) => SMART_LOOP_OFFSET_INVERTED_INDEX,
    }
}

fn sequencer_ppqn_from_index(index: i32) -> Result<Option<SequencerPpqn>, String> {
    match index {
        SEQUENCER_PPQN_UNSET_INDEX => Ok(None),
        SEQUENCER_PPQN_96_INDEX => Ok(Some(SequencerPpqn::Ppqn96)),
        SEQUENCER_PPQN_192_INDEX => Ok(Some(SequencerPpqn::Ppqn192)),
        SEQUENCER_PPQN_480_INDEX => Ok(Some(SequencerPpqn::Ppqn480)),
        SEQUENCER_PPQN_960_INDEX => Ok(Some(SequencerPpqn::Ppqn960)),
        other => Err(format!("Invalid sequencer PPQN index {other}.")),
    }
}

const fn index_from_sequencer_config(seq: Option<SequencerConfigView>) -> i32 {
    match seq {
        None => SEQUENCER_PPQN_UNSET_INDEX,
        Some(cfg) => match cfg.ppqn {
            SequencerPpqn::Ppqn96 => SEQUENCER_PPQN_96_INDEX,
            SequencerPpqn::Ppqn192 => SEQUENCER_PPQN_192_INDEX,
            SequencerPpqn::Ppqn480 => SEQUENCER_PPQN_480_INDEX,
            SequencerPpqn::Ppqn960 => SEQUENCER_PPQN_960_INDEX,
        },
    }
}

fn format_sample_display(value: f64) -> String {
    if value.is_finite() && value >= 0.0 && value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}

/// Formats one `SmartLoopRegion` entry for the Regions list.
pub fn format_smart_loop_region_summary(region: &SmartLoopRegion) -> String {
    format!(
        "[{} .. {}] | pre: {} ms | tail: {} ms",
        format_sample_display(region.start_sample),
        format_sample_display(region.end_sample),
        format_delay_ms_display(region.pre_entry),
        format_delay_ms_display(region.tail),
    )
}

/// Formats one `SmartLoopMagnetConfig` transition rule for the Magnets list.
pub fn format_smart_loop_magnet_summary(magnet: &SmartLoopMagnetConfig) -> String {
    let via = magnet
        .transition_region_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .map_or_default(|name| format!(" (via {name})"));
    let cond = match magnet.condition.hysteresis {
        Some(h) => format!(
            "if {} {} {} (hyst={h})",
            magnet.condition.param,
            magnet.condition.operator.as_str(),
            magnet.condition.value
        ),
        None => format!(
            "if {} {} {}",
            magnet.condition.param,
            magnet.condition.operator.as_str(),
            magnet.condition.value
        ),
    };
    let mut extras = Vec::new();
    if let Some(cf) = magnet.crossfade_duration {
        extras.push(format!("xfade={}ms", format_delay_ms_display(cf)));
    }
    if let Some(tail) = magnet.tail_duration {
        extras.push(format!("tail={}ms", format_delay_ms_display(tail)));
    }
    if let Some(offset) = magnet.offset_mode {
        extras.push(format!("offset={}", offset.as_str()));
    }
    let q_str = format_quantize_summary(magnet.quantize);
    if extras.is_empty() {
        format!(
            "{} -> {}{via} [{q_str}] {cond}",
            magnet.region, magnet.target_region
        )
    } else {
        format!(
            "{} -> {}{via} [{q_str}] {cond} [{}]",
            magnet.region,
            magnet.target_region,
            extras.join(", ")
        )
    }
}

const fn biquad_type_from_index(index: i32) -> Option<BiquadFilterType> {
    match index {
        1 => Some(BiquadFilterType::Lowpass),
        2 => Some(BiquadFilterType::Highpass),
        3 => Some(BiquadFilterType::Bandpass),
        4 => Some(BiquadFilterType::Lowshelf),
        5 => Some(BiquadFilterType::Highshelf),
        6 => Some(BiquadFilterType::Peaking),
        7 => Some(BiquadFilterType::Notch),
        8 => Some(BiquadFilterType::Allpass),
        _ => None,
    }
}

const fn index_from_bus_filter(filter: Option<&BusFilterConfig>) -> i32 {
    match filter {
        None => BUS_FILTER_NONE_INDEX,
        Some(BusFilterConfig::Biquad { filter_type, .. }) => match filter_type {
            BiquadFilterType::Lowpass => 1,
            BiquadFilterType::Highpass => 2,
            BiquadFilterType::Bandpass => 3,
            BiquadFilterType::Lowshelf => 4,
            BiquadFilterType::Highshelf => 5,
            BiquadFilterType::Peaking => 6,
            BiquadFilterType::Notch => 7,
            BiquadFilterType::Allpass => 8,
        },
        Some(BusFilterConfig::Reverb { .. }) => BUS_FILTER_REVERB_INDEX,
    }
}

const fn snapshot_biquad_type_from_index(index: i32) -> Option<BiquadFilterType> {
    if index >= 2 && index <= 9 {
        biquad_type_from_index(index - 1)
    } else {
        None
    }
}

const fn index_from_snapshot_filter(filter: &SnapshotFilterOverride) -> i32 {
    match filter {
        SnapshotFilterOverride::Inherit => SNAP_FILTER_INHERIT_INDEX,
        SnapshotFilterOverride::Clear => SNAP_FILTER_CLEAR_INDEX,
        SnapshotFilterOverride::Set(cfg) => match cfg {
            BusFilterConfig::Biquad { .. } => index_from_bus_filter(Some(cfg)) + 1,
            BusFilterConfig::Reverb { .. } => SNAP_FILTER_REVERB_INDEX,
        },
    }
}

const fn index_from_spatial_setting(spatial: Option<&SpatialSetting>) -> i32 {
    match spatial {
        None => SOUND_SPATIAL_MODE_NONE,
        Some(SpatialSetting::Bool(false)) => SOUND_SPATIAL_MODE_FALSE,
        Some(SpatialSetting::Bool(true)) => SOUND_SPATIAL_MODE_TRUE,
        Some(SpatialSetting::Config(_)) => SOUND_SPATIAL_MODE_CUSTOM,
    }
}

const fn index_from_spatial_distance_model(model: Option<SpatialDistanceModel>) -> i32 {
    match model {
        None => SPATIAL_DIST_DEFAULT_INDEX,
        Some(SpatialDistanceModel::Linear) => SPATIAL_DIST_LINEAR_INDEX,
        Some(SpatialDistanceModel::Inverse) => SPATIAL_DIST_INVERSE_INDEX,
        Some(SpatialDistanceModel::Exponential) => SPATIAL_DIST_EXPONENTIAL_INDEX,
    }
}

fn spatial_distance_model_from_index(index: i32) -> Result<Option<SpatialDistanceModel>, String> {
    match index {
        SPATIAL_DIST_DEFAULT_INDEX => Ok(None),
        SPATIAL_DIST_LINEAR_INDEX => Ok(Some(SpatialDistanceModel::Linear)),
        SPATIAL_DIST_INVERSE_INDEX => Ok(Some(SpatialDistanceModel::Inverse)),
        SPATIAL_DIST_EXPONENTIAL_INDEX => Ok(Some(SpatialDistanceModel::Exponential)),
        other => Err(format!("Invalid spatial distance model index {other}.")),
    }
}

const fn index_from_spatial_panning_model(model: Option<SpatialPanningModel>) -> i32 {
    match model {
        None => SPATIAL_PAN_DEFAULT_INDEX,
        Some(SpatialPanningModel::Hrtf) => SPATIAL_PAN_HRTF_INDEX,
        Some(SpatialPanningModel::Equalpower) => SPATIAL_PAN_EQUALPOWER_INDEX,
    }
}

fn spatial_panning_model_from_index(index: i32) -> Result<Option<SpatialPanningModel>, String> {
    match index {
        SPATIAL_PAN_DEFAULT_INDEX => Ok(None),
        SPATIAL_PAN_HRTF_INDEX => Ok(Some(SpatialPanningModel::Hrtf)),
        SPATIAL_PAN_EQUALPOWER_INDEX => Ok(Some(SpatialPanningModel::Equalpower)),
        other => Err(format!("Invalid spatial panning model index {other}.")),
    }
}

/// Formats any M1, M3, or deferred `EventActionView` (plus action-level metadata) for UI lists.
pub fn format_event_action_summary(action: &EventActionView) -> String {
    let mut details = Vec::new();
    let base = match action.action_type.as_str() {
        "stop" => {
            if action.allow_tail == Some(true) {
                details.push("allowTail=true".to_string());
            }
            if let Some(ms) = action.fade_out {
                details.push(format!("fadeOut={ms}ms"));
            }
            format!("stop({})", action.target)
        }
        "set_mixer_state" => format!(
            "set_mixer_state({})",
            action.snapshot_name.as_deref().unwrap_or("")
        ),
        "add_mixer_modifier" => {
            let snap = action.snapshot_name.as_deref().unwrap_or("");
            let mod_id = action.modifier_id.as_deref().unwrap_or("");
            if let Some(prio) = action.priority {
                details.push(format!("priority={prio}"));
            }
            format!("add_mixer_modifier({snap}, id={mod_id})")
        }
        "remove_mixer_modifier" => format!(
            "remove_mixer_modifier({})",
            action.modifier_id.as_deref().unwrap_or("")
        ),
        "cancel_pending" => {
            if let Some(stop_active) = action.stop_active_voices {
                details.push(format!("stopActiveVoices={stop_active}"));
            }
            format!("cancel_pending([{}])", action.target_tags.join(", "))
        }
        "set_rtpc" => {
            let param = action.param.as_deref().unwrap_or(action.target.as_str());
            match action.value {
                Some(value) => format!("set_rtpc({param} = {value})"),
                None => format!("set_rtpc({param})"),
            }
        }
        "start_loop" | "stop_loop" | "music_transition" | "play_stinger" => {
            if action.target.is_empty() {
                format!("{} (deferred)", action.action_type)
            } else {
                format!("{}({}) (deferred)", action.action_type, action.target)
            }
        }
        _ => format!("{}({})", action.action_type, action.target),
    };

    if let Some(ref cond) = action.condition {
        match cond.hysteresis {
            Some(h) => details.push(format!(
                "if {} {} {} (hyst={h})",
                cond.param,
                cond.operator.as_str(),
                cond.value
            )),
            None => details.push(format!(
                "if {} {} {}",
                cond.param,
                cond.operator.as_str(),
                cond.value
            )),
        }
    }
    if let Some(delay) = action.delay {
        details.push(format!("delay={delay}ms"));
    }
    if let Some(probability) = action.probability {
        details.push(format!("p={probability}"));
    }
    if !action.tags.is_empty() {
        details.push(format!("tags=[{}]", action.tags.join(", ")));
    }

    if details.is_empty() {
        base
    } else {
        format!("{base} [{}]", details.join(", "))
    }
}

fn event_action_type_from_index(index: i32) -> Result<&'static str, String> {
    match index {
        EVENT_ACTION_PLAY_INDEX => Ok("play"),
        EVENT_ACTION_STOP_INDEX => Ok("stop"),
        EVENT_ACTION_PAUSE_INDEX => Ok("pause"),
        EVENT_ACTION_RESUME_INDEX => Ok("resume"),
        EVENT_ACTION_SET_MIXER_STATE_INDEX => Ok("set_mixer_state"),
        EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX => Ok("add_mixer_modifier"),
        EVENT_ACTION_REMOVE_MIXER_MODIFIER_INDEX => Ok("remove_mixer_modifier"),
        EVENT_ACTION_TRIGGER_EVENT_INDEX => Ok("trigger_event"),
        EVENT_ACTION_LOAD_BANK_INDEX => Ok("load_bank"),
        EVENT_ACTION_UNLOAD_BANK_INDEX => Ok("unload_bank"),
        EVENT_ACTION_CANCEL_PENDING_INDEX => Ok("cancel_pending"),
        EVENT_ACTION_SET_RTPC_INDEX => Ok("set_rtpc"),
        other => Err(format!("Invalid event action type index {other}.")),
    }
}

fn index_from_event_action_type(action_type: &str) -> Option<i32> {
    match action_type {
        "play" => Some(EVENT_ACTION_PLAY_INDEX),
        "stop" => Some(EVENT_ACTION_STOP_INDEX),
        "pause" => Some(EVENT_ACTION_PAUSE_INDEX),
        "resume" => Some(EVENT_ACTION_RESUME_INDEX),
        "set_mixer_state" => Some(EVENT_ACTION_SET_MIXER_STATE_INDEX),
        "add_mixer_modifier" => Some(EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX),
        "remove_mixer_modifier" => Some(EVENT_ACTION_REMOVE_MIXER_MODIFIER_INDEX),
        "trigger_event" => Some(EVENT_ACTION_TRIGGER_EVENT_INDEX),
        "load_bank" => Some(EVENT_ACTION_LOAD_BANK_INDEX),
        "unload_bank" => Some(EVENT_ACTION_UNLOAD_BANK_INDEX),
        "cancel_pending" => Some(EVENT_ACTION_CANCEL_PENDING_INDEX),
        "set_rtpc" => Some(EVENT_ACTION_SET_RTPC_INDEX),
        _ => None,
    }
}

fn condition_operator_from_index(index: i32) -> Result<ConditionOperator, String> {
    match index {
        CONDITION_OP_EQ_INDEX => Ok(ConditionOperator::Eq),
        CONDITION_OP_NE_INDEX => Ok(ConditionOperator::Ne),
        CONDITION_OP_GT_INDEX => Ok(ConditionOperator::Gt),
        CONDITION_OP_GTE_INDEX => Ok(ConditionOperator::Gte),
        CONDITION_OP_LT_INDEX => Ok(ConditionOperator::Lt),
        CONDITION_OP_LTE_INDEX => Ok(ConditionOperator::Lte),
        other => Err(format!("Invalid condition operator index {other}.")),
    }
}

const fn index_from_condition_operator(op: ConditionOperator) -> i32 {
    match op {
        ConditionOperator::Eq => CONDITION_OP_EQ_INDEX,
        ConditionOperator::Ne => CONDITION_OP_NE_INDEX,
        ConditionOperator::Gt => CONDITION_OP_GT_INDEX,
        ConditionOperator::Gte => CONDITION_OP_GTE_INDEX,
        ConditionOperator::Lt => CONDITION_OP_LT_INDEX,
        ConditionOperator::Lte => CONDITION_OP_LTE_INDEX,
    }
}

fn is_supported_event_action_type(action_type: &str) -> bool {
    index_from_event_action_type(action_type).is_some()
}

const fn index_from_stop_active_voices(value: Option<bool>) -> i32 {
    match value {
        None => CANCEL_STOP_ACTIVE_UNSET_INDEX,
        Some(true) => CANCEL_STOP_ACTIVE_TRUE_INDEX,
        Some(false) => CANCEL_STOP_ACTIVE_FALSE_INDEX,
    }
}

fn stop_active_voices_from_index(index: i32) -> Result<Option<bool>, String> {
    match index {
        CANCEL_STOP_ACTIVE_UNSET_INDEX => Ok(None),
        CANCEL_STOP_ACTIVE_TRUE_INDEX => Ok(Some(true)),
        CANCEL_STOP_ACTIVE_FALSE_INDEX => Ok(Some(false)),
        other => Err(format!(
            "Invalid cancel_pending stopActiveVoices index {other}."
        )),
    }
}

fn event_action_display_target(action: &EventActionView) -> String {
    if !action.target.is_empty() {
        action.target.clone()
    } else if let Some(ref param) = action.param {
        param.clone()
    } else if let Some(ref snapshot_name) = action.snapshot_name {
        snapshot_name.clone()
    } else if let Some(ref modifier_id) = action.modifier_id {
        modifier_id.clone()
    } else if !action.target_tags.is_empty() {
        action.target_tags.join(", ")
    } else {
        String::new()
    }
}

/// Formats active M3 leaf sound fields (`ducking`, `tail`, `spatial`, `hasPanner`) and M6
/// composite sound kind summaries (`Container`, `Layered`) for the Sounds list.
/// Returns an empty string for plain M1/M2 leaf sounds so the list stays uncluttered.
pub fn format_sound_m3_summary(sound: &SoundView) -> String {
    let mut parts = Vec::new();

    match sound.kind {
        SoundKind::Leaf => {}
        SoundKind::Container => {
            let summary = sound.container.as_ref().map_or_else(
                || "Container".to_string(),
                |cfg| {
                    format!(
                        "Container ({}, {} source{})",
                        cfg.mode.as_str(),
                        cfg.sources.len(),
                        if cfg.sources.len() == 1 { "" } else { "s" }
                    )
                },
            );
            parts.push(summary);
        }
        SoundKind::Layered => {
            let summary = sound.layered.as_ref().map_or_else(
                || "Layered".to_string(),
                |cfg| {
                    format!(
                        "Layered ({} layer{})",
                        cfg.layers.len(),
                        if cfg.layers.len() == 1 { "" } else { "s" }
                    )
                },
            );
            parts.push(summary);
        }
        SoundKind::Switch => {
            let summary = sound.switch.as_ref().map_or_else(
                || "Switch".to_string(),
                |cfg| {
                    format!(
                        "Switch ({}, {} case{})",
                        cfg.switch_group,
                        cfg.switches.len(),
                        if cfg.switches.len() == 1 { "" } else { "s" }
                    )
                },
            );
            parts.push(summary);
        }
        SoundKind::Scatterer => {
            let summary = sound.scatterer.as_ref().map_or_else(
                || "Scatterer".to_string(),
                |cfg| {
                    let base = format!(
                        "Scatterer ({} source{}, {}-{}ms)",
                        cfg.sources.len(),
                        if cfg.sources.len() == 1 { "" } else { "s" },
                        format_delay_ms_display(cfg.spawn_rate[0]),
                        format_delay_ms_display(cfg.spawn_rate[1]),
                    );
                    if let Some(ref sync) = cfg.sync {
                        format!(
                            "{base} | sync: {} ({})",
                            sync.reference_track_id,
                            format_quantize_summary(sync.quantize)
                        )
                    } else {
                        base
                    }
                },
            );
            parts.push(summary);
        }
        SoundKind::SmartLoop => {
            let summary = sound.smart_loop.as_ref().map_or_else(
                || "SmartLoop".to_string(),
                |cfg| {
                    let bpm_part = cfg.bpm.map_or_default(|bpm| format!(", {bpm} BPM"));
                    format!(
                        "SmartLoop ({} region{}, {} magnet{}{bpm_part})",
                        cfg.regions.len(),
                        if cfg.regions.len() == 1 { "" } else { "s" },
                        cfg.magnets.len(),
                        if cfg.magnets.len() == 1 { "" } else { "s" },
                    )
                },
            );
            parts.push(summary);
        }
    }

    if let Some(ref duck) = sound.ducking {
        let targets = duck
            .target
            .as_ref()
            .map(|t| t.as_slice())
            .filter(|slice| !slice.is_empty())
            .map_or_else(|| "(no target)".to_string(), |slice| slice.join(", "));
        if let Some(intensity) = duck.intensity {
            parts.push(format!("ducking: {targets} ({intensity})"));
        } else {
            parts.push(format!("ducking: {targets}"));
        }
    }

    if let Some(ref tail) = sound.tail
        && !tail.is_empty()
    {
        parts.push(format!("tail: {tail}"));
    }

    if let Some(ref spatial) = sound.spatial {
        let spatial_str = match spatial {
            SpatialSetting::Bool(false) => "spatial: false".to_string(),
            SpatialSetting::Bool(true) => "spatial: true".to_string(),
            SpatialSetting::Config(cfg) => {
                let mut details = Vec::new();
                if let Some(panning) = cfg.panning_model {
                    details.push(panning.as_str().to_string());
                }
                if let Some(distance) = cfg.distance_model {
                    details.push(distance.as_str().to_string());
                }
                if let Some(r) = cfg.ref_distance {
                    details.push(format!("ref={r}"));
                }
                if let Some(m) = cfg.max_distance {
                    details.push(format!("max={m}"));
                }
                if let Some(ro) = cfg.rolloff_factor {
                    details.push(format!("rolloff={ro}"));
                }
                if details.is_empty() {
                    "spatial: 3D (defaults)".to_string()
                } else {
                    format!("spatial: 3D ({})", details.join(", "))
                }
            }
        };
        parts.push(spatial_str);
    }

    if sound.has_panner == Some(true) {
        parts.push("panner: stereo".to_string());
    }

    parts.join("  |  ")
}

/// Formats the bus column display for any sound row (handling bus-less `Container`/`Switch` and `Scatterer` safely).
pub fn format_sound_bus_display(sound: &SoundView) -> String {
    if sound.kind == SoundKind::Scatterer {
        return "(inherit child)".to_string();
    }
    sound
        .bus_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .map_or_else(
            || {
                if matches!(sound.kind, SoundKind::Container | SoundKind::Switch) {
                    "(inherit child)".to_string()
                } else {
                    String::new()
                }
            },
            ToString::to_string,
        )
}

/// Formats the stem/kind column display for any sound row without assuming a leaf WAV stem.
pub fn format_sound_stem_display(sound: &SoundView) -> String {
    match sound.kind {
        SoundKind::Leaf => sound.asset_stem.clone().unwrap_or_default(),
        SoundKind::Container => sound.container.as_ref().map_or_else(
            || "[Container]".to_string(),
            |cfg| format!("[Container: {}]", cfg.mode.as_str()),
        ),
        SoundKind::Layered => sound.layered.as_ref().map_or_else(
            || "[Layered]".to_string(),
            |cfg| format!("[Layered: {}]", cfg.layers.len()),
        ),
        SoundKind::Switch => sound.switch.as_ref().map_or_else(
            || "[Switch]".to_string(),
            |cfg| format!("[Switch: {}]", cfg.switch_group),
        ),
        SoundKind::Scatterer => sound.scatterer.as_ref().map_or_else(
            || "[Scatterer]".to_string(),
            |cfg| format!("[Scatterer: {}]", cfg.sources.len()),
        ),
        SoundKind::SmartLoop => sound.asset_stem.clone().unwrap_or_default(),
    }
}

/// Formats the Explorer subtitle for any sound row.
pub fn format_sound_explorer_subtitle(sound: &SoundView) -> String {
    match sound.kind {
        SoundKind::Leaf => sound.bus_id.clone().unwrap_or_default(),
        SoundKind::Container => match sound.bus_id.as_deref().filter(|id| !id.is_empty()) {
            Some(bus_id) => format!("container · {bus_id}"),
            None => "container".to_string(),
        },
        SoundKind::Layered => match sound.bus_id.as_deref().filter(|id| !id.is_empty()) {
            Some(bus_id) => format!("layered · {bus_id}"),
            None => "layered".to_string(),
        },
        SoundKind::Switch => match sound.bus_id.as_deref().filter(|id| !id.is_empty()) {
            Some(bus_id) => format!("switch · {bus_id}"),
            None => "switch".to_string(),
        },
        SoundKind::Scatterer => "scatterer".to_string(),
        SoundKind::SmartLoop => match sound.bus_id.as_deref().filter(|id| !id.is_empty()) {
            Some(bus_id) => format!("loop · {bus_id}"),
            None => "smart_loop".to_string(),
        },
    }
}

/// Compact badge label shown on Explorer and Configured Sounds rows (`""` for Leaf).
pub const fn format_sound_kind_badge(kind: SoundKind) -> &'static str {
    match kind {
        SoundKind::Leaf => "",
        SoundKind::Container => "CNT",
        SoundKind::Layered => "LYR",
        SoundKind::Switch => "SW",
        SoundKind::Scatterer => "SCT",
        SoundKind::SmartLoop => "LOOP",
    }
}

/// Badge label shown in the locked Sound Kind display when editing an existing sound.
pub const fn format_sound_locked_kind_badge(kind: SoundKind) -> &'static str {
    match kind {
        SoundKind::Leaf => "LEAF",
        _ => format_sound_kind_badge(kind),
    }
}

/// Human-readable kind label shown next to the locked kind badge when editing an existing sound.
pub const fn format_sound_locked_kind_label(kind: SoundKind) -> &'static str {
    match kind {
        SoundKind::Leaf => "Leaf Sound",
        SoundKind::Container => "Container",
        SoundKind::Layered => "Layered",
        SoundKind::Switch => "Switch",
        SoundKind::Scatterer => "Scatterer",
        SoundKind::SmartLoop => "SmartLoop",
    }
}

const fn index_from_sound_kind(kind: SoundKind) -> i32 {
    match kind {
        SoundKind::Leaf => SOUND_KIND_LEAF_INDEX,
        SoundKind::Container => SOUND_KIND_CONTAINER_INDEX,
        SoundKind::Layered => SOUND_KIND_LAYERED_INDEX,
        SoundKind::Switch => SOUND_KIND_SWITCH_INDEX,
        SoundKind::Scatterer => SOUND_KIND_SCATTERER_INDEX,
        SoundKind::SmartLoop => SOUND_KIND_SMART_LOOP_INDEX,
    }
}

const fn is_editable_sound_kind(kind: SoundKind) -> bool {
    matches!(
        kind,
        SoundKind::Leaf
            | SoundKind::Container
            | SoundKind::Layered
            | SoundKind::Switch
            | SoundKind::Scatterer
            | SoundKind::SmartLoop
    )
}

const fn index_from_container_mode(mode: ContainerMode) -> i32 {
    match mode {
        ContainerMode::Random => CONTAINER_MODE_RANDOM_INDEX,
        ContainerMode::RandomNoRepeat => CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX,
        ContainerMode::Sequence => CONTAINER_MODE_SEQUENCE_INDEX,
    }
}

fn container_mode_from_index(index: i32) -> Result<ContainerMode, String> {
    match index {
        CONTAINER_MODE_RANDOM_INDEX => Ok(ContainerMode::Random),
        CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX => Ok(ContainerMode::RandomNoRepeat),
        CONTAINER_MODE_SEQUENCE_INDEX => Ok(ContainerMode::Sequence),
        other => Err(format!("Invalid container mode index {other}.")),
    }
}

fn format_decimal_display(value: f64) -> String {
    if value.is_finite() && (value - value.trunc()).abs() < 1e-9 {
        format!("{value:.1}")
    } else {
        value.to_string()
    }
}

fn format_delay_ms_display(delay: f64) -> String {
    if delay.is_finite() && (delay - delay.trunc()).abs() < 1e-9 {
        format!("{delay:.0}")
    } else {
        delay.to_string()
    }
}

/// Formats a single `ContainerSourceItem` for the Container Sources draft list.
pub fn format_container_source_summary(item: &ContainerSourceItem) -> String {
    match item {
        ContainerSourceItem::SoundId(id) => id.clone(),
        ContainerSourceItem::Weighted { id, weight } => {
            format!("{id} (w: {})", format_decimal_display(*weight))
        }
    }
}

/// Formats a single `LayerConfig` for the Layered Layers draft list.
pub fn format_layered_layer_summary(layer: &LayerConfig) -> String {
    format!(
        "src: {} | delay: {} ms | vol: {} | rate: {}",
        layer.src,
        format_delay_ms_display(layer.delay),
        format_decimal_display(layer.volume),
        format_decimal_display(layer.rate)
    )
}

/// Formats a concrete `BusFilterConfig` for bus and snapshot summaries.
pub fn format_filter_config_summary(filter: &BusFilterConfig) -> String {
    match filter {
        BusFilterConfig::Biquad {
            filter_type,
            frequency,
            q,
        } => match q {
            Some(q_val) => format!("{} ({frequency} Hz, Q={q_val})", filter_type.as_str()),
            None => format!("{} ({frequency} Hz)", filter_type.as_str()),
        },
        BusFilterConfig::Reverb {
            reverb_time,
            reverb_decay,
        } => {
            let mut parts = Vec::new();
            if let Some(time) = reverb_time {
                parts.push(format!("time={time}s"));
            }
            if let Some(decay) = reverb_decay {
                parts.push(format!("decay={decay}"));
            }
            if parts.is_empty() {
                "reverb (defaults)".to_string()
            } else {
                format!("reverb ({})", parts.join(", "))
            }
        }
    }
}

/// Formats an optional bus filter for the Buses table.
pub fn format_bus_filter_summary(filter: Option<&BusFilterConfig>) -> String {
    filter.map_or_else(|| "none".to_string(), format_filter_config_summary)
}

/// Formats a tri-state snapshot bus filter override.
pub fn format_snapshot_filter_summary(filter: &SnapshotFilterOverride) -> String {
    match filter {
        SnapshotFilterOverride::Inherit => "inherit".to_string(),
        SnapshotFilterOverride::Clear => "clear (null)".to_string(),
        SnapshotFilterOverride::Set(cfg) => format_filter_config_summary(cfg),
    }
}

/// Formats a single snapshot send override value for the send override list.
pub fn format_snapshot_send_value(send: SnapshotSendOverride) -> String {
    match send {
        SnapshotSendOverride::Set(val) => format!("x{val}"),
        SnapshotSendOverride::Remove => "remove base send (null)".to_string(),
    }
}

/// Formats a bus override's snapshot send overrides as a compact comma-separated summary.
pub fn format_snapshot_sends_summary(sends: &[(String, SnapshotSendOverride)]) -> String {
    if sends.is_empty() {
        return "inherit".to_string();
    }
    sends
        .iter()
        .map(|(target, ov)| match ov {
            SnapshotSendOverride::Set(val) => format!("{target}=x{val}"),
            SnapshotSendOverride::Remove => format!("{target}=remove"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Formats one snapshot bus override row showing gain, optional filter, and optional sends.
pub fn format_snapshot_bus_override_summary(bo: &SnapshotBusOverrideView) -> String {
    let gain_str = bo
        .gain
        .map_or_else(|| "<missing>".to_string(), |g| g.to_string());
    let mut parts = vec![format!("gain={gain_str}")];
    if !bo.filter.is_inherit() {
        parts.push(format!(
            "filter: {}",
            format_snapshot_filter_summary(&bo.filter)
        ));
    }
    if !bo.sends.is_empty() {
        parts.push(format!(
            "sends: {}",
            format_snapshot_sends_summary(&bo.sends)
        ));
    }
    parts.join("  |  ")
}

/// Formats a snapshot summary row for the Configured Snapshots list.
pub fn format_snapshot_row_summary(snap: &SnapshotView) -> String {
    if snap.bus_overrides.is_empty() {
        return "none".to_string();
    }
    snap.bus_overrides
        .iter()
        .map(|bo| {
            let gain_str = bo
                .gain
                .map_or_else(|| "<missing>".to_string(), |g| g.to_string());
            let mut extras = Vec::new();
            if !bo.filter.is_inherit() {
                extras.push(format!(
                    "filter: {}",
                    format_snapshot_filter_summary(&bo.filter)
                ));
            }
            if !bo.sends.is_empty() {
                extras.push(format!(
                    "sends: {}",
                    format_snapshot_sends_summary(&bo.sends)
                ));
            }
            if extras.is_empty() {
                format!("{}={gain_str}", bo.bus_id)
            } else {
                format!("{}={gain_str} [{}]", bo.bus_id, extras.join("; "))
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Debug, Clone, Default)]
pub struct BusFormState {
    pub id: String,
    pub gain: String,
    pub send_target: String,
    pub send_gain: String,
    pub sidechain_enabled: bool,
    pub filter_type_index: i32,
    pub filter_frequency: String,
    pub filter_q: String,
    pub filter_reverb_time: String,
    pub filter_reverb_decay: String,
}

fn default_bus_form() -> BusFormState {
    BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        send_target: String::new(),
        send_gain: "0.5".to_string(),
        ..BusFormState::default()
    }
}

struct ParsedVariation {
    pitch_var: Option<f64>,
    volume_var: Option<f64>,
    random_offset: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct SoundFormState {
    pub kind_index: i32,
    pub id: String,
    pub bus_id: String,
    pub source_path: String,
    pub stem: String,
    pub bank_id: String,
    pub priority_index: i32,
    pub is_loop: bool,
    pub chunk_loop: bool,
    pub pitch_var: String,
    pub volume_var: String,
    pub random_offset: String,
    pub voice_priority: String,
    pub voice_virt_index: i32,
    pub tail: String,
    pub has_panner: bool,
    pub ducking_enabled: bool,
    pub ducking_targets: String,
    pub ducking_intensity: String,
    pub spatial_mode_index: i32,
    pub spatial_distance_model_index: i32,
    pub spatial_panning_model_index: i32,
    pub spatial_ref_distance: String,
    pub spatial_max_distance: String,
    pub spatial_rolloff_factor: String,
    pub container_mode_index: i32,
    pub container_sources: Vec<ContainerSourceItem>,
    pub container_selected_source_index: Option<usize>,
    pub container_source_id_draft: String,
    pub container_source_weight_draft: String,
    pub container_volume_min: String,
    pub container_volume_max: String,
    pub container_pitch_min: String,
    pub container_pitch_max: String,
    pub layered_layers: Vec<LayerConfig>,
    pub layered_selected_layer_index: Option<usize>,
    pub layered_src_draft: String,
    pub layered_delay_draft: String,
    pub layered_volume_draft: String,
    pub layered_rate_draft: String,
    pub switch_group: String,
    pub switch_entries: BTreeMap<String, String>,
    pub switch_selected_entry_key: Option<String>,
    pub switch_entry_key_draft: String,
    pub switch_entry_target_draft: String,
    pub switch_default: String,
    pub switch_hysteresis: String,
    pub scatterer_sources: Vec<ContainerSourceItem>,
    pub scatterer_selected_source_index: Option<usize>,
    pub scatterer_source_id_draft: String,
    pub scatterer_source_weight_draft: String,
    pub scatterer_spawn_min: String,
    pub scatterer_spawn_max: String,
    pub scatterer_dist_min: String,
    pub scatterer_dist_max: String,
    pub scatterer_max_polyphony: String,
    pub scatterer_sync_enabled: bool,
    pub scatterer_sync_reference_track_id: String,
    pub scatterer_sync_quantize_index: i32,
    pub scatterer_sync_grid_division_index: i32,
    pub scatterer_sync_pulse_offset: String,
    pub smart_loop_bpm: String,
    pub smart_loop_beats_per_bar: String,
    pub smart_loop_crossfade: String,
    pub smart_loop_regions: BTreeMap<String, SmartLoopRegion>,
    /// Studio-only transition region IDs preserved non-destructively until M8.2b UI lands.
    pub smart_loop_transition_regions: BTreeSet<String>,
    pub smart_loop_selected_region_id: Option<String>,
    pub smart_loop_region_id_draft: String,
    pub smart_loop_region_start_draft: String,
    pub smart_loop_region_end_draft: String,
    pub smart_loop_region_pre_entry_draft: String,
    pub smart_loop_region_tail_draft: String,
    pub smart_loop_region_rename_input: String,
    pub smart_loop_magnets: Vec<SmartLoopMagnetConfig>,
    pub smart_loop_selected_magnet_index: Option<usize>,
    pub smart_loop_magnet_region_draft: String,
    pub smart_loop_magnet_target_region_draft: String,
    pub smart_loop_magnet_transition_region_draft: String,
    pub smart_loop_magnet_quantize_index: i32,
    pub smart_loop_magnet_grid_division_index: i32,
    pub smart_loop_magnet_pulse_offset_draft: String,
    pub smart_loop_magnet_cond_param_draft: String,
    pub smart_loop_magnet_cond_operator_index: i32,
    pub smart_loop_magnet_cond_value_draft: String,
    pub smart_loop_magnet_cond_hysteresis_draft: String,
    pub smart_loop_magnet_crossfade_draft: String,
    pub smart_loop_magnet_tail_draft: String,
    pub smart_loop_magnet_offset_mode_index: i32,
}

fn default_sound_form() -> SoundFormState {
    SoundFormState {
        bus_id: "master".to_string(),
        bank_id: "core".to_string(),
        layered_delay_draft: "0".to_string(),
        layered_volume_draft: "1.0".to_string(),
        layered_rate_draft: "1.0".to_string(),
        scatterer_spawn_min: DEFAULT_SCATTERER_SPAWN_MIN.to_string(),
        scatterer_spawn_max: DEFAULT_SCATTERER_SPAWN_MAX.to_string(),
        scatterer_sync_quantize_index: QUANTIZE_NEXT_BEAT_INDEX,
        smart_loop_region_pre_entry_draft: "0".to_string(),
        smart_loop_region_tail_draft: "0".to_string(),
        smart_loop_magnet_quantize_index: QUANTIZE_NEXT_BAR_INDEX,
        smart_loop_magnet_cond_operator_index: CONDITION_OP_GTE_INDEX,
        smart_loop_magnet_cond_value_draft: "0.5".to_string(),
        ..SoundFormState::default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct BankFormState {
    pub id: String,
    pub sounds: String,
}

#[derive(Debug, Clone, Default)]
pub struct SnapshotFormState {
    pub id: String,
    pub bus_id: String,
    pub gain: String,
    pub filter_type_index: i32,
    pub filter_frequency: String,
    pub filter_q: String,
    pub filter_reverb_time: String,
    pub filter_reverb_decay: String,
    pub send_target: String,
    pub send_mode_index: i32,
    pub send_multiplier: String,
}

fn default_snapshot_form() -> SnapshotFormState {
    SnapshotFormState {
        bus_id: "master".to_string(),
        gain: "0.5".to_string(),
        send_multiplier: "1.0".to_string(),
        ..SnapshotFormState::default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct EventFormState {
    pub id: String,
    pub selected_event_id: String,
    pub selected_action_index: Option<usize>,
    pub action_index: i32,
    pub target: String,
    pub allow_tail: bool,
    pub fade_out: String,
    pub snapshot_name: String,
    pub modifier_id: String,
    pub priority: String,
    pub target_tags: String,
    pub stop_active_voices_index: i32,
    pub delay: String,
    pub probability: String,
    pub tags: String,
    pub rtpc_param: String,
    pub rtpc_value: String,
    pub condition_enabled: bool,
    pub condition_param: String,
    pub condition_operator_index: i32,
    pub condition_value: String,
    pub condition_hysteresis: String,
}

#[derive(Debug, Clone, Default)]
pub struct RtpcParamFormState {
    pub id: String,
    pub default_value: String,
    pub attack: String,
    pub release: String,
}

#[derive(Debug, Clone, Default)]
pub struct AssetFormState {
    pub stem: String,
    pub source_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchWavImportState {
    pub auto_create_sounds: bool,
    pub bus_id: String,
    pub bank_id: String,
}

impl Default for BatchWavImportState {
    fn default() -> Self {
        Self {
            auto_create_sounds: false,
            bus_id: "master".to_string(),
            bank_id: String::new(),
        }
    }
}

/// Pure-Rust view-model backing `MainWindow` without owning any domain logic.
pub struct DesktopController {
    core: StudioCore,
    pub active_tab: i32,
    pub mixer_subview_mode: i32,
    pub mixer_preview_snapshot_id: String,
    pub project_path_input: String,
    pub project_name_input: String,
    pub target_console_version_input: String,
    pub target_console_commit_input: String,
    pub source_wav_dir_input: String,
    pub export_output_dir_input: String,
    pub packaging_mode_index: i32,
    pub asset_base_url_input: String,
    pub emit_cli_handoff: bool,
    pub emit_bank_id: bool,
    pub emit_registry_augmentation: bool,
    pub ram_quota_mb_input: String,
    pub global_voice_limit_input: String,
    pub seed_input: String,
    pub sequencer_ppqn_index: i32,
    pub bus_form: BusFormState,
    pub sound_form: SoundFormState,
    pub bank_form: BankFormState,
    pub snapshot_form: SnapshotFormState,
    pub event_form: EventFormState,
    pub rtpc_form: RtpcParamFormState,
    pub bus_rtpc_draft: RtpcBindingEditorState,
    pub snapshot_rtpc_draft: RtpcBindingEditorState,
    pub sound_rtpc_draft: RtpcBindingEditorState,
    pub asset_form: AssetFormState,
    pub batch_import: BatchWavImportState,
    pub bus_rename_input: String,
    pub sound_rename_input: String,
    pub bank_rename_input: String,
    pub snapshot_rename_input: String,
    pub event_rename_input: String,
    pub rtpc_rename_input: String,
    pub bus_filter: String,
    pub sound_filter: String,
    pub bank_filter: String,
    pub snapshot_filter: String,
    pub event_filter: String,
    pub rtpc_filter: String,
    pub asset_filter: String,
    pub explorer_filter: String,
    pub explorer_buses_expanded: bool,
    pub explorer_sounds_expanded: bool,
    pub explorer_banks_expanded: bool,
    pub explorer_snapshots_expanded: bool,
    pub explorer_events_expanded: bool,
    pub explorer_rtpc_expanded: bool,
    pub explorer_assets_expanded: bool,
    pub diagnostics_dock_expanded: bool,
    pub status_banner: String,
    pub status_is_error: bool,
    pub has_unsaved_changes: bool,
    pub pending_unsaved_action: Option<PendingProjectAction>,
    allow_close_once: bool,
    pub export_preview_title: String,
    pub export_preview_lines: Vec<String>,
    pub snapshot: ProjectSnapshotView,
    pub diagnostics: Vec<DiagnosticView>,
}

impl Default for DesktopController {
    fn default() -> Self {
        Self::new()
    }
}

impl DesktopController {
    /// Initializes `StudioCore` with a fresh Milestone 1 project ready for editing.
    pub fn new() -> Self {
        let mut core = StudioCore::new();
        core.create_project("Untitled Project");
        let is_dirty = core.history_state().is_dirty_from_saved;
        let snapshot = core
            .project_snapshot_view()
            .expect("new project always produces a valid snapshot view");

        let diagnostics = snapshot.diagnostics.clone();
        let diagnostics_dock_expanded = !diagnostics.is_empty();

        let mut controller = Self {
            core,
            active_tab: TAB_BUSES,
            mixer_subview_mode: MIXER_SUBVIEW_CONSOLE,
            mixer_preview_snapshot_id: String::new(),
            project_path_input: String::new(),
            project_name_input: snapshot.summary.project_name.clone(),
            target_console_version_input: snapshot.summary.target_console_version.clone(),
            target_console_commit_input: snapshot.summary.target_console_commit.clone(),
            source_wav_dir_input: snapshot.summary.source_wav_dir.clone(),
            export_output_dir_input: "export_out".to_string(),
            packaging_mode_index: snapshot.summary.packaging_mode.to_index(),
            asset_base_url_input: snapshot.summary.asset_base_url.clone(),
            emit_cli_handoff: snapshot.summary.emit_cli_handoff,
            emit_bank_id: snapshot.summary.emit_bank_id,
            emit_registry_augmentation: snapshot.summary.emit_registry_augmentation,
            ram_quota_mb_input: format_opt_f64(snapshot.summary.ram_quota_mb),
            global_voice_limit_input: format_opt_display(snapshot.summary.global_voice_limit),
            seed_input: format_opt_display(snapshot.summary.seed),
            sequencer_ppqn_index: index_from_sequencer_config(snapshot.sequencer),
            bus_form: default_bus_form(),
            sound_form: default_sound_form(),
            bank_form: BankFormState {
                id: "core".to_string(),
                sounds: String::new(),
            },
            snapshot_form: default_snapshot_form(),
            event_form: EventFormState::default(),
            rtpc_form: RtpcParamFormState::default(),
            bus_rtpc_draft: RtpcBindingEditorState::default(),
            snapshot_rtpc_draft: RtpcBindingEditorState::default(),
            sound_rtpc_draft: RtpcBindingEditorState::default(),
            asset_form: AssetFormState::default(),
            batch_import: BatchWavImportState::default(),
            bus_rename_input: String::new(),
            sound_rename_input: String::new(),
            bank_rename_input: String::new(),
            snapshot_rename_input: String::new(),
            event_rename_input: String::new(),
            rtpc_rename_input: String::new(),
            bus_filter: String::new(),
            sound_filter: String::new(),
            bank_filter: String::new(),
            snapshot_filter: String::new(),
            event_filter: String::new(),
            rtpc_filter: String::new(),
            asset_filter: String::new(),
            explorer_filter: String::new(),
            explorer_buses_expanded: true,
            explorer_sounds_expanded: true,
            explorer_banks_expanded: true,
            explorer_snapshots_expanded: true,
            explorer_events_expanded: true,
            explorer_rtpc_expanded: true,
            explorer_assets_expanded: true,
            diagnostics_dock_expanded,
            status_banner: "New Milestone 1 project initialized.".to_string(),
            status_is_error: false,
            has_unsaved_changes: is_dirty,
            pending_unsaved_action: None,
            allow_close_once: false,
            export_preview_title: "No dry-run export planned yet.".to_string(),
            export_preview_lines: Vec::new(),
            diagnostics,
            snapshot,
        };
        controller.sync_forms_from_snapshot();
        controller
    }

    pub fn application_status(&self) -> ApplicationStatus {
        self.core.application_status()
    }

    pub fn history_state(&self) -> HistoryStateView {
        self.core.history_state()
    }

    fn sync_dirty_from_core(&mut self) {
        self.has_unsaved_changes = self.core.history_state().is_dirty_from_saved;
    }

    pub fn project_file_path(&self) -> Option<&Path> {
        self.core.project_file_path()
    }

    pub fn project_dir(&self) -> Option<&Path> {
        self.core.project_dir()
    }

    pub fn set_status_info(&mut self, msg: impl Into<String>) {
        self.status_banner = msg.into();
        self.status_is_error = false;
    }

    pub fn preferred_wav_input_for(&self, chosen_path: &str) -> String {
        let cleaned = sanitize_path_input(chosen_path);
        if let Some(proj_dir) = self.core.project_dir()
            && let Ok(rel) = Path::new(&cleaned).strip_prefix(proj_dir)
        {
            return rel.to_string_lossy().replace('\\', "/");
        }
        cleaned
    }

    pub fn unsaved_prompt_message(&self) -> String {
        match &self.pending_unsaved_action {
            None => String::new(),
            Some(PendingProjectAction::NewProject) => {
                "You have unsaved changes. Save before creating a new project?".to_string()
            }
            Some(PendingProjectAction::OpenProject(path)) => {
                format!("You have unsaved changes. Save before opening '{path}'?")
            }
            Some(PendingProjectAction::ReloadProject) => {
                "You have unsaved changes. Save before reloading from disk (or Discard to reload disk changes)?".to_string()
            }
            Some(PendingProjectAction::CloseWindow) => {
                "You have unsaved changes. Save before closing SceneGrid Studio?".to_string()
            }
        }
    }

    pub fn request_new_project(&mut self) {
        if self.has_unsaved_changes {
            self.pending_unsaved_action = Some(PendingProjectAction::NewProject);
            self.set_status_info("Unsaved changes pending: choose Save, Discard, or Cancel.");
        } else {
            self.new_project();
        }
    }

    pub fn request_open_project(&mut self, target_path: Option<String>) -> bool {
        let candidate = match target_path {
            Some(raw) => sanitize_path_input(&raw),
            None => sanitize_path_input(&self.project_path_input),
        };
        if candidate.is_empty() {
            self.project_path_input.clear();
            self.set_error_banner("Enter a .studio.json file path before clicking Open.");
            return false;
        }
        if self.has_unsaved_changes {
            self.pending_unsaved_action = Some(PendingProjectAction::OpenProject(candidate));
            self.set_status_info("Unsaved changes pending: choose Save, Discard, or Cancel.");
            return false;
        }
        self.open_project_path(&candidate);
        !self.status_is_error
    }

    pub fn request_close_window(&mut self) -> bool {
        if !self.has_unsaved_changes || self.allow_close_once {
            self.allow_close_once = false;
            true
        } else {
            self.pending_unsaved_action = Some(PendingProjectAction::CloseWindow);
            self.set_status_info(
                "Unsaved changes pending: choose Save, Discard, or Cancel before closing.",
            );
            false
        }
    }

    pub fn request_reload_project(&mut self) -> bool {
        if self.pending_unsaved_action.is_some() {
            return false;
        }
        let Some(active_path) = self.project_file_path().map(Path::to_path_buf) else {
            self.set_error_banner("Cannot reload from disk: no project file is currently open.");
            return false;
        };
        if self.has_unsaved_changes {
            self.pending_unsaved_action = Some(PendingProjectAction::ReloadProject);
            self.set_status_info(
                "Unsaved changes pending: choose Save, Discard, or Cancel before reloading.",
            );
            return false;
        }
        self.reload_active_project_from_disk(&active_path);
        !self.status_is_error
    }

    pub fn confirm_unsaved_discard(&mut self) -> bool {
        let Some(action) = self.pending_unsaved_action.take() else {
            return false;
        };
        self.has_unsaved_changes = false;
        self.execute_pending_action(action)
    }

    pub fn confirm_unsaved_save(&mut self) -> bool {
        let Some(action) = self.pending_unsaved_action.clone() else {
            return false;
        };
        self.save_project();
        if self.status_is_error || self.has_unsaved_changes {
            self.pending_unsaved_action = Some(action);
            return false;
        }
        self.pending_unsaved_action = None;
        self.execute_pending_action(action)
    }

    pub fn confirm_unsaved_cancel(&mut self) {
        self.pending_unsaved_action = None;
        self.set_status_info("Cancelled action; unsaved edits preserved.");
    }

    pub fn prepare_browse_open_project(&self) -> String {
        let cleaned = sanitize_path_input(&self.project_path_input);
        if cleaned.is_empty() {
            self.project_file_path()
                .map_or_default(|p| p.to_string_lossy().into_owned())
        } else {
            cleaned
        }
    }

    pub fn prepare_open_project(&self) -> OpenProjectDialogAction {
        let cleaned = sanitize_path_input(&self.project_path_input);
        let same_as_current = self.project_file_path().is_some_and(|cur| {
            !cleaned.is_empty() && dialogs::paths_refer_to_same_file(cur, Path::new(&cleaned))
        });
        if cleaned.is_empty() || Path::new(&cleaned).is_dir() || same_as_current {
            let initial_path = if cleaned.is_empty() {
                self.project_file_path()
                    .map_or_default(|p| p.to_string_lossy().into_owned())
            } else {
                cleaned
            };
            OpenProjectDialogAction::PromptDialog { initial_path }
        } else {
            OpenProjectDialogAction::OpenDirectly(cleaned)
        }
    }

    pub fn apply_open_project_dialog_result(&mut self, result: OpenFileDialogResult) {
        match result {
            OpenFileDialogResult::Selected(chosen) => {
                if sanitize_path_input(&chosen).is_empty() {
                    self.set_error_banner("Open project dialog returned an empty file path.");
                } else {
                    let _ = self.request_open_project(Some(chosen));
                }
            }
            OpenFileDialogResult::Cancelled => {
                self.set_status_info("Open project cancelled.");
            }
            OpenFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
            }
        }
    }

    #[cfg(test)]
    pub fn browse_open_project(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_path = self.prepare_browse_open_project();
        let result = dialogs.pick_open_studio_project(&initial_path);
        self.apply_open_project_dialog_result(result);
    }

    #[cfg(test)]
    pub fn open_project_with_dialogs(&mut self, dialogs: &dyn DesktopDialogs) {
        match self.prepare_open_project() {
            OpenProjectDialogAction::PromptDialog { initial_path } => {
                let result = dialogs.pick_open_studio_project(&initial_path);
                self.apply_open_project_dialog_result(result);
            }
            OpenProjectDialogAction::OpenDirectly(cleaned) => {
                let _ = self.request_open_project(Some(cleaned));
            }
        }
    }

    pub fn open_wav_initial_dir(&self) -> Option<std::path::PathBuf> {
        dialogs::resolve_source_wav_initial_dir(&self.source_wav_dir_input, self.project_dir())
    }

    fn apply_selected_wav_result(
        &mut self,
        result: OpenFileDialogResult,
        assign: impl FnOnce(&mut Self, String),
    ) {
        match result {
            OpenFileDialogResult::Selected(chosen) => {
                let preferred = self.preferred_wav_input_for(&chosen);
                if preferred.is_empty() {
                    self.set_error_banner("Selected WAV file path is empty.");
                    return;
                }
                assign(self, preferred.clone());
                self.set_status_info(format!("Selected WAV '{preferred}'."));
            }
            OpenFileDialogResult::Cancelled => {
                self.set_status_info("WAV file selection cancelled.");
            }
            OpenFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
            }
        }
    }

    pub fn apply_selected_wav_for_sound(&mut self, result: OpenFileDialogResult) {
        self.apply_selected_wav_result(result, |c, preferred| {
            c.sound_form.source_path = preferred;
        });
    }

    pub fn apply_selected_wav_for_asset(&mut self, result: OpenFileDialogResult) {
        self.apply_selected_wav_result(result, |c, preferred| {
            c.asset_form.source_path = preferred;
        });
    }

    #[cfg(test)]
    pub fn browse_wav_for_sound(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_dir = self.open_wav_initial_dir();
        let result = dialogs.pick_open_wav_file(initial_dir.as_deref());
        self.apply_selected_wav_for_sound(result);
    }

    #[cfg(test)]
    pub fn browse_wav_for_asset(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_dir = self.open_wav_initial_dir();
        let result = dialogs.pick_open_wav_file(initial_dir.as_deref());
        self.apply_selected_wav_for_asset(result);
    }

    pub fn prepare_save_project(&self) -> SaveProjectDialogAction {
        let cleaned = sanitize_path_input(&self.project_path_input);
        if self.project_file_path().is_none()
            && (cleaned.is_empty() || Path::new(&cleaned).is_dir())
        {
            SaveProjectDialogAction::PromptDialog {
                initial_path: cleaned,
                default_project_name: self.project_name_input.clone(),
            }
        } else {
            SaveProjectDialogAction::SaveDirectly(cleaned)
        }
    }

    pub fn apply_save_project_dialog_result(&mut self, result: SaveFileDialogResult) {
        match result {
            SaveFileDialogResult::Selected(chosen) => {
                let _ = self.save_project_as_to_path(&chosen);
            }
            SaveFileDialogResult::Cancelled => {
                self.set_status_info("Save cancelled.");
            }
            SaveFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
            }
        }
    }

    #[cfg(test)]
    pub fn save_project_with_dialogs(&mut self, dialogs: &dyn DesktopDialogs) {
        match self.prepare_save_project() {
            SaveProjectDialogAction::PromptDialog {
                initial_path,
                default_project_name,
            } => {
                let result = dialogs.pick_save_studio_project(&initial_path, &default_project_name);
                self.apply_save_project_dialog_result(result);
            }
            SaveProjectDialogAction::SaveDirectly(cleaned) => {
                self.save_project_directly(&cleaned);
            }
        }
    }

    pub fn save_project_directly(&mut self, cleaned_path_input: &str) {
        if self.project_file_path().is_none() {
            let _ = self.save_project_as_to_path(cleaned_path_input);
        } else {
            self.save_project();
        }
    }

    pub fn prepare_save_project_as(&self) -> SaveProjectDialogAction {
        let cleaned = sanitize_path_input(&self.project_path_input);
        let same_as_current = self.project_file_path().is_some_and(|cur| {
            !cleaned.is_empty() && dialogs::paths_refer_to_same_file(cur, Path::new(&cleaned))
        });
        if cleaned.is_empty() || Path::new(&cleaned).is_dir() || same_as_current {
            let initial_path = if cleaned.is_empty() {
                self.project_file_path()
                    .map_or_default(|p| p.to_string_lossy().into_owned())
            } else {
                cleaned
            };
            SaveProjectDialogAction::PromptDialog {
                initial_path,
                default_project_name: self.project_name_input.clone(),
            }
        } else {
            SaveProjectDialogAction::SaveDirectly(cleaned)
        }
    }

    pub fn apply_save_project_as_dialog_result(&mut self, result: SaveFileDialogResult) {
        match result {
            SaveFileDialogResult::Selected(chosen) => {
                let _ = self.save_project_as_to_path(&chosen);
            }
            SaveFileDialogResult::Cancelled => {
                self.set_status_info("Save As cancelled.");
            }
            SaveFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
            }
        }
    }

    #[cfg(test)]
    pub fn save_project_as_with_dialogs(&mut self, dialogs: &dyn DesktopDialogs) {
        match self.prepare_save_project_as() {
            SaveProjectDialogAction::PromptDialog {
                initial_path,
                default_project_name,
            } => {
                let result = dialogs.pick_save_studio_project(&initial_path, &default_project_name);
                self.apply_save_project_as_dialog_result(result);
            }
            SaveProjectDialogAction::SaveDirectly(cleaned) => {
                let _ = self.save_project_as_to_path(&cleaned);
            }
        }
    }

    pub fn apply_confirm_unsaved_save_dialog_result(
        &mut self,
        result: SaveFileDialogResult,
    ) -> bool {
        if self.pending_unsaved_action.is_none() {
            return false;
        }
        match result {
            SaveFileDialogResult::Selected(chosen) => {
                let Some(action) = self.pending_unsaved_action.clone() else {
                    return false;
                };
                if !self.save_project_as_to_path(&chosen)
                    || self.status_is_error
                    || self.has_unsaved_changes
                {
                    self.pending_unsaved_action = Some(action);
                    return false;
                }
                self.pending_unsaved_action = None;
                self.execute_pending_action(action)
            }
            SaveFileDialogResult::Cancelled => {
                self.set_status_info("Save cancelled; unsaved edits preserved.");
                false
            }
            SaveFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
                false
            }
        }
    }

    #[cfg(test)]
    pub fn confirm_unsaved_save_with_dialogs(&mut self, dialogs: &dyn DesktopDialogs) -> bool {
        match self.prepare_save_project() {
            SaveProjectDialogAction::PromptDialog {
                initial_path,
                default_project_name,
            } => {
                let result = dialogs.pick_save_studio_project(&initial_path, &default_project_name);
                self.apply_confirm_unsaved_save_dialog_result(result)
            }
            SaveProjectDialogAction::SaveDirectly(cleaned) => {
                self.confirm_unsaved_save_directly(&cleaned)
            }
        }
    }

    pub fn confirm_unsaved_save_directly(&mut self, cleaned_path_input: &str) -> bool {
        let Some(action) = self.pending_unsaved_action.clone() else {
            return false;
        };
        if self.project_file_path().is_none() {
            if !self.save_project_as_to_path(cleaned_path_input)
                || self.status_is_error
                || self.has_unsaved_changes
            {
                self.pending_unsaved_action = Some(action);
                return false;
            }
            self.pending_unsaved_action = None;
            self.execute_pending_action(action)
        } else {
            self.confirm_unsaved_save()
        }
    }

    fn execute_pending_action(&mut self, action: PendingProjectAction) -> bool {
        match action {
            PendingProjectAction::NewProject => {
                self.new_project();
                false
            }
            PendingProjectAction::OpenProject(path) => {
                self.open_project_path(&path);
                false
            }
            PendingProjectAction::ReloadProject => {
                if let Some(active_path) = self.project_file_path().map(Path::to_path_buf) {
                    self.reload_active_project_from_disk(&active_path);
                } else {
                    self.set_error_banner(
                        "Cannot reload from disk: no project file is currently open.",
                    );
                }
                false
            }
            PendingProjectAction::CloseWindow => {
                self.allow_close_once = true;
                true
            }
        }
    }

    fn finish_mutation(&mut self, banner: impl Into<String>) {
        self.sync_dirty_from_core();
        self.refresh_snapshot(banner, false);
    }

    pub fn undo(&mut self) {
        if self.pending_unsaved_action.is_some() {
            self.set_status_info("Resolve the pending unsaved-changes prompt before using Undo.");
            return;
        }
        match self.core.undo() {
            Ok(outcome) => {
                self.has_unsaved_changes = outcome.history.is_dirty_from_saved;
                self.refresh_snapshot(format!("Undid: {}", outcome.action_label), false);
                self.follow_rename_history(&outcome.action_label, true);
                self.reconcile_forms_after_history_change();
            }
            Err(OperationError::NothingToUndo) => {
                self.sync_dirty_from_core();
                self.set_status_info("Nothing to undo.");
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn redo(&mut self) {
        if self.pending_unsaved_action.is_some() {
            self.set_status_info("Resolve the pending unsaved-changes prompt before using Redo.");
            return;
        }
        match self.core.redo() {
            Ok(outcome) => {
                self.has_unsaved_changes = outcome.history.is_dirty_from_saved;
                self.refresh_snapshot(format!("Redid: {}", outcome.action_label), false);
                self.follow_rename_history(&outcome.action_label, false);
                self.reconcile_forms_after_history_change();
            }
            Err(OperationError::NothingToRedo) => {
                self.sync_dirty_from_core();
                self.set_status_info("Nothing to redo.");
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn new_project(&mut self) {
        self.core.create_project("Untitled Project");
        self.mixer_preview_snapshot_id.clear();
        self.project_path_input.clear();
        self.export_output_dir_input = "export_out".to_string();
        self.export_preview_title = "No dry-run export planned yet.".to_string();
        self.export_preview_lines.clear();
        self.clear_all_filters();
        self.reset_bus_form();
        self.reset_sound_form();
        self.bank_form = BankFormState {
            id: "core".to_string(),
            sounds: String::new(),
        };
        self.reset_snapshot_form();
        self.reset_event_form();
        self.reset_rtpc_form();
        self.asset_form = AssetFormState::default();
        self.batch_import = BatchWavImportState::default();
        self.clear_rename_inputs();
        self.sync_dirty_from_core();
        self.pending_unsaved_action = None;
        self.refresh_snapshot("Created new Milestone 1 project.", false);
        self.diagnostics_dock_expanded = !self.diagnostics.is_empty();
        self.sync_forms_from_snapshot();
    }

    fn open_project_path(&mut self, raw_path: &str) {
        let cleaned = sanitize_path_input(raw_path);
        if cleaned.is_empty() {
            self.set_error_banner("Enter a .studio.json file path before clicking Open.");
            return;
        }
        match self.core.open_project_file(&cleaned) {
            Ok(_) => {
                self.mixer_preview_snapshot_id.clear();
                self.project_path_input = cleaned.clone();
                self.export_preview_title =
                    "Opened project (run Plan Export to preview).".to_string();
                self.export_preview_lines.clear();
                self.clear_all_filters();
                self.clear_rename_inputs();
                self.sync_dirty_from_core();
                self.pending_unsaved_action = None;
                self.refresh_snapshot(format!("Opened project '{cleaned}'."), false);
                self.diagnostics_dock_expanded = !self.diagnostics.is_empty();
                self.sync_forms_from_snapshot();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    fn reload_active_project_from_disk(&mut self, path: &Path) {
        match self.core.open_project_file(path) {
            Ok(_) => {
                let path_display = path.to_string_lossy().into_owned();
                let filename = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("project");
                self.mixer_preview_snapshot_id.clear();
                self.project_path_input = path_display;
                self.export_preview_title =
                    "Reloaded project from disk (run Plan Export to preview).".to_string();
                self.export_preview_lines.clear();
                self.clear_all_filters();
                self.clear_rename_inputs();
                self.sync_dirty_from_core();
                self.pending_unsaved_action = None;
                self.refresh_snapshot(format!("Reloaded '{filename}' from disk."), false);
                self.diagnostics_dock_expanded = !self.diagnostics.is_empty();
                self.sync_forms_from_snapshot();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    #[cfg(test)]
    pub fn open_project(&mut self) {
        let raw_path = sanitize_path_input(&self.project_path_input);
        self.project_path_input = raw_path.clone();
        self.open_project_path(&raw_path);
    }

    fn restore_project_path_input_from_active(&mut self) {
        if let Some(active) = self.core.project_file_path() {
            self.project_path_input = active.to_string_lossy().into_owned();
        }
    }

    pub fn save_project(&mut self) {
        let sanitized = sanitize_path_input(&self.project_path_input);
        match self.core.save_active_project() {
            Ok(path) => {
                self.project_path_input = path.to_string_lossy().into_owned();
                self.sync_dirty_from_core();
                self.pending_unsaved_action = None;
                self.refresh_snapshot(format!("Saved project to '{}'.", path.display()), false);
            }
            Err(_) if !sanitized.is_empty() => {
                let _ = self.save_project_as_to_path(&sanitized);
            }
            Err(err) => {
                self.restore_project_path_input_from_active();
                self.handle_operation_error(err);
            }
        }
    }

    #[cfg(test)]
    pub fn save_project_as(&mut self) {
        let raw_path = sanitize_path_input(&self.project_path_input);
        let _ = self.save_project_as_to_path(&raw_path);
    }

    pub fn save_project_as_to_path(&mut self, target_path: &str) -> bool {
        let raw_path = sanitize_path_input(target_path);
        if raw_path.is_empty() {
            self.restore_project_path_input_from_active();
            self.set_error_banner("Enter a destination .studio.json path for Save As.");
            return false;
        }
        match self.core.save_project_file(Path::new(&raw_path)) {
            Ok(()) => {
                self.project_path_input = raw_path.clone();
                self.sync_dirty_from_core();
                self.pending_unsaved_action = None;
                self.refresh_snapshot(format!("Saved project as '{raw_path}'."), false);
                true
            }
            Err(err) => {
                self.restore_project_path_input_from_active();
                self.handle_operation_error(err);
                false
            }
        }
    }

    pub fn apply_metadata(&mut self) {
        let target_commit = optional_trimmed(&self.target_console_commit_input);
        let cleaned_source_wav_dir = sanitize_path_input(&self.source_wav_dir_input);
        let source_wav_dir = optional_trimmed(&cleaned_source_wav_dir);
        let export_output_dir = optional_trimmed(&self.export_output_dir_input);

        let update = ProjectMetadataUpdate {
            project_name: self.project_name_input.clone(),
            target_console_version: self.target_console_version_input.clone(),
            target_console_commit: target_commit,
            source_wav_dir: source_wav_dir.clone(),
            export_output_dir,
        };
        match self.core.update_project_metadata(update) {
            Ok(()) => {
                self.source_wav_dir_input = source_wav_dir.unwrap_or_default();
                self.sync_dirty_from_core();
                self.refresh_snapshot("Updated Studio project metadata.", false);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn source_wav_folder_initial_dir(&self) -> Option<std::path::PathBuf> {
        dialogs::resolve_source_wav_initial_dir(&self.source_wav_dir_input, self.project_dir())
    }

    pub fn apply_selected_source_wav_folder(&mut self, result: FolderDialogResult) {
        let chosen = match result {
            FolderDialogResult::Selected(path) => path,
            FolderDialogResult::Cancelled => {
                self.set_status_info("Source WAV folder selection cancelled.");
                return;
            }
            FolderDialogResult::Error(msg) => {
                self.diagnostics = vec![invalid_metadata_diagnostic("source_wav_dir", msg.clone())];
                self.set_error_banner(msg);
                return;
            }
        };

        let cleaned = match dialogs::validate_selected_folder_for(&chosen, "source WAV directory") {
            Ok(path) => path,
            Err(msg) => {
                self.diagnostics = vec![invalid_metadata_diagnostic("source_wav_dir", msg.clone())];
                self.set_error_banner(msg);
                return;
            }
        };

        let configured = self.snapshot.summary.source_wav_dir.clone();
        let effective_path = if dialogs::source_wav_paths_refer_to_same_dir(
            &cleaned,
            &configured,
            self.project_dir(),
        ) {
            configured
        } else {
            cleaned
        };

        let previous_source_input = self.source_wav_dir_input.clone();
        let previous_export_input = self.export_output_dir_input.clone();
        let was_dirty = self.has_unsaved_changes;

        // Preserve stored `export_output_dir` rather than letting the Export tab's default input overwrite None.
        self.export_output_dir_input = self.snapshot.summary.export_output_dir.clone();
        self.source_wav_dir_input = effective_path.clone();
        self.apply_metadata();
        self.export_output_dir_input = previous_export_input;

        if self.status_is_error {
            self.source_wav_dir_input = previous_source_input;
            self.has_unsaved_changes = was_dirty;
        } else if !was_dirty && !self.has_unsaved_changes {
            self.set_status_info(format!(
                "Source WAV directory unchanged ('{effective_path}')."
            ));
        } else {
            self.set_status_info(format!("Selected source WAV directory '{effective_path}'."));
        }
    }

    #[cfg(test)]
    pub fn browse_source_wav_dir(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_dir = self.source_wav_folder_initial_dir();
        let result = dialogs.pick_source_wav_folder(initial_dir.as_deref());
        self.apply_selected_source_wav_folder(result);
    }

    pub fn reset_bus_form(&mut self) {
        self.bus_form = default_bus_form();
        self.bus_rename_input.clear();
        self.bus_rtpc_draft = RtpcBindingEditorState::default();
    }

    pub fn set_bus_filter_type_index(&mut self, index: i32) {
        let normalized = if (BUS_FILTER_NONE_INDEX..=BUS_FILTER_REVERB_INDEX).contains(&index) {
            index
        } else {
            BUS_FILTER_NONE_INDEX
        };
        self.bus_form.filter_type_index = normalized;
        if biquad_type_from_index(normalized).is_some()
            && self.bus_form.filter_frequency.trim().is_empty()
        {
            self.bus_form.filter_frequency = DEFAULT_BIQUAD_FREQUENCY.to_string();
        }
    }

    pub fn save_bus(&mut self) {
        let gain = match parse_required_f64(&self.bus_form.gain, "Bus gain") {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let send_target = optional_trimmed(&self.bus_form.send_target);
        let send_gain = if send_target.is_some() {
            match parse_required_f64(&self.bus_form.send_gain, "Send gain") {
                Ok(v) => Some(v),
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            }
        } else {
            None
        };

        let filter = if self.bus_form.filter_type_index == BUS_FILTER_NONE_INDEX {
            None
        } else if let Some(filter_type) = biquad_type_from_index(self.bus_form.filter_type_index) {
            match parse_biquad_filter(
                filter_type,
                &self.bus_form.filter_frequency,
                &self.bus_form.filter_q,
            ) {
                Ok(f) => Some(f),
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            }
        } else if self.bus_form.filter_type_index == BUS_FILTER_REVERB_INDEX {
            match parse_reverb_filter(
                &self.bus_form.filter_reverb_time,
                &self.bus_form.filter_reverb_decay,
            ) {
                Ok(f) => Some(f),
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            }
        } else {
            self.set_error_banner(format!(
                "Invalid bus filter mode index {}.",
                self.bus_form.filter_type_index
            ));
            return;
        };

        let sidechain = if self.bus_form.sidechain_enabled {
            Some(BusSidechainConfig { enabled: true })
        } else {
            None
        };

        let trimmed_id = self.bus_form.id.trim().to_string();
        let input = BusUpsertInput {
            id: self.bus_form.id.clone(),
            gain,
            send_target,
            send_gain,
            filter,
            sidechain,
        };
        match self.core.upsert_bus_from_input(input) {
            Ok(()) => {
                self.bus_form.id = trimmed_id;
                self.finish_mutation("Saved bus configuration.");
                self.sync_rtpc_draft_for_context(RtpcEditorContext::Bus, None);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn select_bus(&mut self, id: &str) {
        if let Some(bus) = self.snapshot.buses.iter().find(|b| b.id == id) {
            self.bus_rename_input.clear();
            self.bus_form.id = bus.id.clone();
            self.bus_form.gain = bus.gain.map_or_default(|g| g.to_string());
            if let Some((target, sg)) = bus.sends.first() {
                self.bus_form.send_target = target.clone();
                self.bus_form.send_gain = sg.to_string();
            } else {
                self.bus_form.send_target.clear();
            }
            self.bus_form.sidechain_enabled = bus.sidechain.is_some_and(|sc| sc.enabled);
            self.bus_form.filter_type_index = index_from_bus_filter(bus.filter.as_ref());
            match &bus.filter {
                None => {
                    self.bus_form.filter_frequency.clear();
                    self.bus_form.filter_q.clear();
                    self.bus_form.filter_reverb_time.clear();
                    self.bus_form.filter_reverb_decay.clear();
                }
                Some(BusFilterConfig::Biquad { frequency, q, .. }) => {
                    self.bus_form.filter_frequency = frequency.to_string();
                    self.bus_form.filter_q = format_opt_f64(*q);
                    self.bus_form.filter_reverb_time.clear();
                    self.bus_form.filter_reverb_decay.clear();
                }
                Some(BusFilterConfig::Reverb {
                    reverb_time,
                    reverb_decay,
                }) => {
                    self.bus_form.filter_frequency.clear();
                    self.bus_form.filter_q.clear();
                    self.bus_form.filter_reverb_time = format_opt_f64(*reverb_time);
                    self.bus_form.filter_reverb_decay = format_opt_f64(*reverb_decay);
                }
            }
            self.sync_rtpc_draft_for_context(RtpcEditorContext::Bus, None);
        }
    }

    pub fn remove_bus(&mut self, id: &str) {
        match self.core.remove_bus(id) {
            Ok(_) => {
                self.finish_mutation(format!("Removed bus '{id}'."));
                if self.bus_form.id.trim() == id.trim() {
                    if let Some(first_bus) = self.snapshot.buses.first().map(|b| b.id.clone()) {
                        self.select_bus(&first_bus);
                    } else {
                        self.bus_rename_input.clear();
                        self.bus_form = BusFormState {
                            id: String::new(),
                            gain: "1.0".to_string(),
                            send_gain: "0.5".to_string(),
                            ..BusFormState::default()
                        };
                        self.bus_rtpc_draft = RtpcBindingEditorState::default();
                    }
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn remove_bus_send(&mut self, bus_id: &str, target: &str) {
        let bus_id = bus_id.trim();
        let target = target.trim();
        if bus_id.is_empty() || target.is_empty() {
            self.set_error_banner("Enter both Bus ID and Send Target Bus before removing a send.");
            return;
        }
        match self.core.remove_bus_send(bus_id, target) {
            Ok(()) => {
                if self.bus_form.id == bus_id && self.bus_form.send_target == target {
                    self.bus_form.send_target.clear();
                }
                self.finish_mutation(format!("Removed send '{bus_id}' -> '{target}'."));
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn reset_sound_form(&mut self) {
        self.sound_form = default_sound_form();
        self.sound_rename_input.clear();
        self.sound_rtpc_draft = RtpcBindingEditorState::default();
    }

    pub fn active_sound_kind(&self) -> Option<SoundKind> {
        let trimmed = self.sound_form.id.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.snapshot
            .sounds
            .iter()
            .find(|s| s.id == trimmed)
            .map(|s| s.kind)
    }

    pub fn selected_deferred_sound_notice(&self) -> String {
        let Some(kind) = self.active_sound_kind() else {
            return String::new();
        };
        if is_editable_sound_kind(kind) {
            return String::new();
        }
        let id = self.sound_form.id.trim();
        format!(
            "Read-only deferred M8 (SmartLoop) sound '{id}' ({kind:?}) — editing arrives in M8 (SmartLoop); existing sound is preserved unchanged."
        )
    }

    fn default_bus_id_for_new_sound(&self) -> String {
        if self.snapshot.buses.is_empty() || self.snapshot.buses.iter().any(|b| b.id == "master") {
            "master".to_string()
        } else {
            self.snapshot.buses.first().map_or_default(|b| b.id.clone())
        }
    }

    fn default_bank_id_for_new_sound(&self) -> String {
        if self.snapshot.banks.is_empty() || self.snapshot.banks.iter().any(|b| b.id == "core") {
            "core".to_string()
        } else {
            self.snapshot.banks.first().map_or_default(|b| b.id.clone())
        }
    }

    pub fn set_sound_kind_index(&mut self, index: i32) {
        if let Some(existing_kind) = self.active_sound_kind() {
            self.sound_form.kind_index = index_from_sound_kind(existing_kind);
            self.set_status_info(
                "Sound kind is locked for existing sounds; click + New Sound to create a different kind.",
            );
            return;
        }
        let normalized = if (SOUND_KIND_LEAF_INDEX..=SOUND_KIND_SMART_LOOP_INDEX).contains(&index) {
            index
        } else {
            SOUND_KIND_LEAF_INDEX
        };
        let prev = self.sound_form.kind_index;
        self.sound_form.kind_index = normalized;

        let prev_bus_optional = matches!(
            prev,
            SOUND_KIND_CONTAINER_INDEX | SOUND_KIND_SWITCH_INDEX | SOUND_KIND_SCATTERER_INDEX
        );
        match normalized {
            SOUND_KIND_CONTAINER_INDEX | SOUND_KIND_SWITCH_INDEX => {
                if !matches!(prev, SOUND_KIND_CONTAINER_INDEX | SOUND_KIND_SWITCH_INDEX)
                    && self.sound_form.bus_id.trim() == "master"
                {
                    self.sound_form.bus_id.clear();
                }
            }
            SOUND_KIND_SCATTERER_INDEX => {
                self.sound_form.bus_id.clear();
                if self.sound_form.scatterer_spawn_min.trim().is_empty() {
                    self.sound_form.scatterer_spawn_min = DEFAULT_SCATTERER_SPAWN_MIN.to_string();
                }
                if self.sound_form.scatterer_spawn_max.trim().is_empty() {
                    self.sound_form.scatterer_spawn_max = DEFAULT_SCATTERER_SPAWN_MAX.to_string();
                }
            }
            _ => {
                if prev_bus_optional && self.sound_form.bus_id.trim().is_empty() {
                    self.sound_form.bus_id = self.default_bus_id_for_new_sound();
                }
            }
        }

        if normalized == SOUND_KIND_LAYERED_INDEX || normalized == SOUND_KIND_SMART_LOOP_INDEX {
            if self.sound_form.bank_id.trim().is_empty() {
                self.sound_form.bank_id = self.default_bank_id_for_new_sound();
            }
            if normalized == SOUND_KIND_LAYERED_INDEX {
                if self.sound_form.layered_delay_draft.trim().is_empty() {
                    self.sound_form.layered_delay_draft = "0".to_string();
                }
                if self.sound_form.layered_volume_draft.trim().is_empty() {
                    self.sound_form.layered_volume_draft = "1.0".to_string();
                }
                if self.sound_form.layered_rate_draft.trim().is_empty() {
                    self.sound_form.layered_rate_draft = "1.0".to_string();
                }
            }
            if normalized == SOUND_KIND_SMART_LOOP_INDEX {
                if self
                    .sound_form
                    .smart_loop_region_pre_entry_draft
                    .trim()
                    .is_empty()
                {
                    self.sound_form.smart_loop_region_pre_entry_draft = "0".to_string();
                }
                if self
                    .sound_form
                    .smart_loop_region_tail_draft
                    .trim()
                    .is_empty()
                {
                    self.sound_form.smart_loop_region_tail_draft = "0".to_string();
                }
            }
        }
        self.sound_rtpc_draft = RtpcBindingEditorState::default();
    }

    fn clear_container_source_draft(&mut self) {
        self.sound_form.container_selected_source_index = None;
        self.sound_form.container_source_id_draft.clear();
        self.sound_form.container_source_weight_draft.clear();
    }

    fn clear_scatterer_source_draft(&mut self) {
        self.sound_form.scatterer_selected_source_index = None;
        self.sound_form.scatterer_source_id_draft.clear();
        self.sound_form.scatterer_source_weight_draft.clear();
    }

    fn clear_scatterer_sync_fields(&mut self) {
        self.sound_form.scatterer_sync_enabled = false;
        self.sound_form.scatterer_sync_reference_track_id.clear();
        self.sound_form.scatterer_sync_quantize_index = QUANTIZE_NEXT_BEAT_INDEX;
        self.sound_form.scatterer_sync_grid_division_index = GRID_DIVISION_QUARTER_INDEX;
        self.sound_form.scatterer_sync_pulse_offset.clear();
    }

    fn clear_smart_loop_region_draft(&mut self) {
        self.sound_form.smart_loop_selected_region_id = None;
        self.sound_form.smart_loop_region_id_draft.clear();
        self.sound_form.smart_loop_region_start_draft.clear();
        self.sound_form.smart_loop_region_end_draft.clear();
        self.sound_form.smart_loop_region_pre_entry_draft = "0".to_string();
        self.sound_form.smart_loop_region_tail_draft = "0".to_string();
        self.sound_form.smart_loop_region_rename_input.clear();
    }

    fn clear_smart_loop_magnet_draft(&mut self) {
        self.sound_form.smart_loop_selected_magnet_index = None;
        self.sound_form.smart_loop_magnet_region_draft.clear();
        self.sound_form
            .smart_loop_magnet_target_region_draft
            .clear();
        self.sound_form
            .smart_loop_magnet_transition_region_draft
            .clear();
        self.sound_form.smart_loop_magnet_quantize_index = QUANTIZE_NEXT_BAR_INDEX;
        self.sound_form.smart_loop_magnet_grid_division_index = GRID_DIVISION_QUARTER_INDEX;
        self.sound_form.smart_loop_magnet_pulse_offset_draft.clear();
        self.sound_form.smart_loop_magnet_cond_param_draft.clear();
        self.sound_form.smart_loop_magnet_cond_operator_index = CONDITION_OP_GTE_INDEX;
        self.sound_form.smart_loop_magnet_cond_value_draft = "0.5".to_string();
        self.sound_form
            .smart_loop_magnet_cond_hysteresis_draft
            .clear();
        self.sound_form.smart_loop_magnet_crossfade_draft.clear();
        self.sound_form.smart_loop_magnet_tail_draft.clear();
        self.sound_form.smart_loop_magnet_offset_mode_index = SMART_LOOP_OFFSET_UNSET_INDEX;
    }

    fn clear_smart_loop_fields(&mut self) {
        self.sound_form.smart_loop_bpm.clear();
        self.sound_form.smart_loop_beats_per_bar.clear();
        self.sound_form.smart_loop_crossfade.clear();
        self.sound_form.smart_loop_regions.clear();
        self.sound_form.smart_loop_transition_regions.clear();
        self.sound_form.smart_loop_magnets.clear();
        self.clear_smart_loop_region_draft();
        self.clear_smart_loop_magnet_draft();
    }

    fn clear_switch_entry_draft(&mut self) {
        self.sound_form.switch_selected_entry_key = None;
        self.sound_form.switch_entry_key_draft.clear();
        self.sound_form.switch_entry_target_draft.clear();
    }

    fn clear_layered_layer_draft(&mut self) {
        self.sound_form.layered_selected_layer_index = None;
        self.sound_form.layered_src_draft.clear();
        self.sound_form.layered_delay_draft = "0".to_string();
        self.sound_form.layered_volume_draft = "1.0".to_string();
        self.sound_form.layered_rate_draft = "1.0".to_string();
    }

    fn commit_source_list_item(
        kind_label: &str,
        sources: &mut Vec<ContainerSourceItem>,
        selected_index: &mut Option<usize>,
        id_draft: &mut String,
        weight_draft: &mut String,
    ) -> Result<String, String> {
        let source_id = id_draft.trim().to_string();
        if source_id.is_empty() {
            return Err(format!(
                "Select a Source Sound before adding a {kind_label} source."
            ));
        }
        let weight_label = format!(
            "{} source weight",
            kind_label.get(..1).map_or_default(str::to_uppercase)
                + kind_label.get(1..).unwrap_or_default()
        );
        let weight = parse_optional_f64(weight_draft, &weight_label)?;
        if let Some(w) = weight
            && w <= 0.0
        {
            return Err(format!(
                "{weight_label} must be > 0.0 when specified, got {w}."
            ));
        }

        let item = match weight {
            Some(w) => ContainerSourceItem::Weighted {
                id: source_id,
                weight: w,
            },
            None => ContainerSourceItem::SoundId(source_id),
        };

        let msg = if let Some(idx) = *selected_index
            && idx < sources.len()
        {
            sources[idx] = item;
            format!("Updated {kind_label} source #{}.", idx + 1)
        } else {
            sources.push(item);
            format!("Added {kind_label} source #{}.", sources.len())
        };
        *selected_index = None;
        id_draft.clear();
        weight_draft.clear();
        Ok(msg)
    }

    fn select_source_list_item(
        kind_label: &str,
        sources: &[ContainerSourceItem],
        selected_index: &mut Option<usize>,
        id_draft: &mut String,
        weight_draft: &mut String,
        index: i32,
    ) -> Result<String, String> {
        let idx = usize::try_from(index)
            .map_err(|_| format!("Invalid {kind_label} source index {index}."))?;
        let item = sources
            .get(idx)
            .cloned()
            .ok_or_else(|| format!("{kind_label} source #{} was not found.", idx + 1))?;
        *selected_index = Some(idx);
        match item {
            ContainerSourceItem::SoundId(id) => {
                *id_draft = id;
                weight_draft.clear();
            }
            ContainerSourceItem::Weighted { id, weight } => {
                *id_draft = id;
                *weight_draft = format_decimal_display(weight);
            }
        }
        Ok(format!("Editing {kind_label} source #{}.", idx + 1))
    }

    fn remove_source_list_item(
        kind_label: &str,
        sources: &mut Vec<ContainerSourceItem>,
        selected_index: &mut Option<usize>,
        id_draft: &mut String,
        weight_draft: &mut String,
        index: i32,
    ) -> Result<String, String> {
        let idx = usize::try_from(index)
            .map_err(|_| format!("Invalid {kind_label} source index {index}."))?;
        if idx >= sources.len() {
            return Err(format!("{kind_label} source #{} was not found.", idx + 1));
        }
        sources.remove(idx);
        match *selected_index {
            Some(sel) if sel == idx => {
                *selected_index = None;
                id_draft.clear();
                weight_draft.clear();
            }
            Some(sel) if sel > idx => {
                *selected_index = Some(sel - 1);
            }
            _ => {}
        }
        Ok(format!("Removed {kind_label} source #{}.", idx + 1))
    }

    fn move_source_list_item(
        kind_label: &str,
        sources: &mut [ContainerSourceItem],
        selected_index: &mut Option<usize>,
        index: i32,
        move_earlier: bool,
    ) -> Result<Option<String>, String> {
        let idx = usize::try_from(index)
            .map_err(|_| format!("Invalid {kind_label} source index {index}."))?;
        let len = sources.len();
        if idx >= len {
            return Err(format!("{kind_label} source #{} was not found.", idx + 1));
        }
        let new_idx = if move_earlier {
            if idx == 0 {
                return Ok(None);
            }
            idx - 1
        } else {
            if idx + 1 >= len {
                return Ok(None);
            }
            idx + 1
        };
        sources.swap(idx, new_idx);
        if let Some(sel) = *selected_index {
            if sel == idx {
                *selected_index = Some(new_idx);
            } else if sel == new_idx {
                *selected_index = Some(idx);
            }
        }
        Ok(Some(format!(
            "Moved {kind_label} source #{} to #{}.",
            idx + 1,
            new_idx + 1
        )))
    }

    pub fn commit_container_source(&mut self) {
        let f = &mut self.sound_form;
        match Self::commit_source_list_item(
            "container",
            &mut f.container_sources,
            &mut f.container_selected_source_index,
            &mut f.container_source_id_draft,
            &mut f.container_source_weight_draft,
        ) {
            Ok(msg) => self.set_status_info(msg),
            Err(msg) => self.set_error_banner(msg),
        }
    }

    pub fn select_container_source(&mut self, index: i32) {
        let f = &mut self.sound_form;
        match Self::select_source_list_item(
            "container",
            &f.container_sources,
            &mut f.container_selected_source_index,
            &mut f.container_source_id_draft,
            &mut f.container_source_weight_draft,
            index,
        ) {
            Ok(msg) => self.set_status_info(msg),
            Err(msg) => self.set_error_banner(msg),
        }
    }

    pub fn cancel_container_source_edit(&mut self) {
        self.clear_container_source_draft();
        self.set_status_info("Cancelled container source edit.");
    }

    pub fn remove_container_source(&mut self, index: i32) {
        let f = &mut self.sound_form;
        match Self::remove_source_list_item(
            "container",
            &mut f.container_sources,
            &mut f.container_selected_source_index,
            &mut f.container_source_id_draft,
            &mut f.container_source_weight_draft,
            index,
        ) {
            Ok(msg) => self.set_status_info(msg),
            Err(msg) => self.set_error_banner(msg),
        }
    }

    pub fn move_container_source_up(&mut self, index: i32) {
        self.move_container_source(index, true);
    }

    pub fn move_container_source_down(&mut self, index: i32) {
        self.move_container_source(index, false);
    }

    fn move_container_source(&mut self, index: i32, move_earlier: bool) {
        let f = &mut self.sound_form;
        match Self::move_source_list_item(
            "container",
            &mut f.container_sources,
            &mut f.container_selected_source_index,
            index,
            move_earlier,
        ) {
            Ok(Some(msg)) => self.set_status_info(msg),
            Ok(None) => {}
            Err(msg) => self.set_error_banner(msg),
        }
    }

    pub fn commit_scatterer_source(&mut self) {
        let f = &mut self.sound_form;
        match Self::commit_source_list_item(
            "scatterer",
            &mut f.scatterer_sources,
            &mut f.scatterer_selected_source_index,
            &mut f.scatterer_source_id_draft,
            &mut f.scatterer_source_weight_draft,
        ) {
            Ok(msg) => self.set_status_info(msg),
            Err(msg) => self.set_error_banner(msg),
        }
    }

    pub fn select_scatterer_source(&mut self, index: i32) {
        let f = &mut self.sound_form;
        match Self::select_source_list_item(
            "scatterer",
            &f.scatterer_sources,
            &mut f.scatterer_selected_source_index,
            &mut f.scatterer_source_id_draft,
            &mut f.scatterer_source_weight_draft,
            index,
        ) {
            Ok(msg) => self.set_status_info(msg),
            Err(msg) => self.set_error_banner(msg),
        }
    }

    pub fn cancel_scatterer_source_edit(&mut self) {
        self.clear_scatterer_source_draft();
        self.set_status_info("Cancelled scatterer source edit.");
    }

    pub fn remove_scatterer_source(&mut self, index: i32) {
        let f = &mut self.sound_form;
        match Self::remove_source_list_item(
            "scatterer",
            &mut f.scatterer_sources,
            &mut f.scatterer_selected_source_index,
            &mut f.scatterer_source_id_draft,
            &mut f.scatterer_source_weight_draft,
            index,
        ) {
            Ok(msg) => self.set_status_info(msg),
            Err(msg) => self.set_error_banner(msg),
        }
    }

    pub fn move_scatterer_source_up(&mut self, index: i32) {
        self.move_scatterer_source(index, true);
    }

    pub fn move_scatterer_source_down(&mut self, index: i32) {
        self.move_scatterer_source(index, false);
    }

    fn move_scatterer_source(&mut self, index: i32, move_earlier: bool) {
        let f = &mut self.sound_form;
        match Self::move_source_list_item(
            "scatterer",
            &mut f.scatterer_sources,
            &mut f.scatterer_selected_source_index,
            index,
            move_earlier,
        ) {
            Ok(Some(msg)) => self.set_status_info(msg),
            Ok(None) => {}
            Err(msg) => self.set_error_banner(msg),
        }
    }

    pub fn commit_switch_entry(&mut self) {
        let key = self.sound_form.switch_entry_key_draft.trim().to_string();
        if key.is_empty() {
            self.set_error_banner("Enter a Switch Key before adding a switch entry.");
            return;
        }
        let target = self.sound_form.switch_entry_target_draft.trim().to_string();
        if target.is_empty() {
            self.set_error_banner("Select a Target Sound before adding a switch entry.");
            return;
        }

        let status = if let Some(old_key) = self.sound_form.switch_selected_entry_key.take() {
            if old_key != key && self.sound_form.switch_entries.contains_key(&key) {
                self.sound_form.switch_selected_entry_key = Some(old_key);
                self.set_error_banner(format!(
                    "Switch key '{key}' already exists; remove or edit that entry instead."
                ));
                return;
            }
            self.sound_form.switch_entries.remove(&old_key);
            self.sound_form
                .switch_entries
                .insert(key.clone(), target.clone());
            format!("Updated switch entry '{key}' -> '{target}'.")
        } else {
            let replaced = self
                .sound_form
                .switch_entries
                .insert(key.clone(), target.clone())
                .is_some();
            if replaced {
                format!("Updated switch entry '{key}' -> '{target}'.")
            } else {
                format!("Added switch entry '{key}' -> '{target}'.")
            }
        };

        self.clear_switch_entry_draft();
        self.set_status_info(status);
    }

    pub fn select_switch_entry(&mut self, key: &str) {
        let trimmed = key.trim();
        let Some(target) = self.sound_form.switch_entries.get(trimmed).cloned() else {
            self.set_error_banner(format!("Switch entry '{trimmed}' was not found."));
            return;
        };
        self.sound_form.switch_selected_entry_key = Some(trimmed.to_string());
        self.sound_form.switch_entry_key_draft = trimmed.to_string();
        self.sound_form.switch_entry_target_draft = target;
        self.set_status_info(format!("Editing switch entry '{trimmed}'."));
    }

    pub fn cancel_switch_entry_edit(&mut self) {
        self.clear_switch_entry_draft();
        self.set_status_info("Cancelled switch entry edit.");
    }

    pub fn remove_switch_entry(&mut self, key: &str) {
        let trimmed = key.trim();
        if self.sound_form.switch_entries.remove(trimmed).is_none() {
            self.set_error_banner(format!("Switch entry '{trimmed}' was not found."));
            return;
        }
        if self.sound_form.switch_selected_entry_key.as_deref() == Some(trimmed) {
            self.clear_switch_entry_draft();
        }
        self.set_status_info(format!("Removed switch entry '{trimmed}'."));
    }

    pub fn commit_layered_layer(&mut self) {
        let src = self.sound_form.layered_src_draft.trim().to_string();
        if src.is_empty() {
            self.set_error_banner("Select a Layer Source before adding a layer.");
            return;
        }
        let delay =
            match parse_required_f64(&self.sound_form.layered_delay_draft, "Layer delay (ms)") {
                Ok(v) => v,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };
        let volume = match parse_required_f64(&self.sound_form.layered_volume_draft, "Layer volume")
        {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let rate = match parse_required_f64(&self.sound_form.layered_rate_draft, "Layer rate") {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let layer = LayerConfig::new(src, delay, volume, rate);
        if let Some(idx) = self.sound_form.layered_selected_layer_index
            && idx < self.sound_form.layered_layers.len()
        {
            self.sound_form.layered_layers[idx] = layer;
            self.clear_layered_layer_draft();
            self.set_status_info(format!("Updated layer #{}.", idx + 1));
        } else {
            self.sound_form.layered_layers.push(layer);
            let count = self.sound_form.layered_layers.len();
            self.clear_layered_layer_draft();
            self.set_status_info(format!("Added layer #{count}."));
        }
    }

    pub fn select_layered_layer(&mut self, index: i32) {
        let Ok(idx) = usize::try_from(index) else {
            self.set_error_banner(format!("Invalid layer index {index}."));
            return;
        };
        let Some(layer) = self.sound_form.layered_layers.get(idx).cloned() else {
            self.set_error_banner(format!("Layer #{} was not found.", idx + 1));
            return;
        };
        self.sound_form.layered_selected_layer_index = Some(idx);
        self.sound_form.layered_src_draft = layer.src;
        self.sound_form.layered_delay_draft = format_delay_ms_display(layer.delay);
        self.sound_form.layered_volume_draft = format_decimal_display(layer.volume);
        self.sound_form.layered_rate_draft = format_decimal_display(layer.rate);
        self.set_status_info(format!("Editing layer #{}.", idx + 1));
    }

    pub fn cancel_layered_layer_edit(&mut self) {
        self.clear_layered_layer_draft();
        self.set_status_info("Cancelled layer edit.");
    }

    pub fn remove_layered_layer(&mut self, index: i32) {
        let Ok(idx) = usize::try_from(index) else {
            self.set_error_banner(format!("Invalid layer index {index}."));
            return;
        };
        if idx >= self.sound_form.layered_layers.len() {
            self.set_error_banner(format!("Layer #{} was not found.", idx + 1));
            return;
        }
        self.sound_form.layered_layers.remove(idx);
        match self.sound_form.layered_selected_layer_index {
            Some(sel) if sel == idx => self.clear_layered_layer_draft(),
            Some(sel) if sel > idx => {
                self.sound_form.layered_selected_layer_index = Some(sel - 1);
            }
            _ => {}
        }
        self.set_status_info(format!("Removed layer #{}.", idx + 1));
    }

    pub fn move_layered_layer_up(&mut self, index: i32) {
        self.move_layered_layer(index, true);
    }

    pub fn move_layered_layer_down(&mut self, index: i32) {
        self.move_layered_layer(index, false);
    }

    fn move_layered_layer(&mut self, index: i32, move_earlier: bool) {
        let Ok(idx) = usize::try_from(index) else {
            self.set_error_banner(format!("Invalid layer index {index}."));
            return;
        };
        let len = self.sound_form.layered_layers.len();
        if idx >= len {
            self.set_error_banner(format!("Layer #{} was not found.", idx + 1));
            return;
        }
        let new_idx = if move_earlier {
            if idx == 0 {
                return;
            }
            idx - 1
        } else {
            if idx + 1 >= len {
                return;
            }
            idx + 1
        };
        self.sound_form.layered_layers.swap(idx, new_idx);
        if let Some(sel) = self.sound_form.layered_selected_layer_index {
            if sel == idx {
                self.sound_form.layered_selected_layer_index = Some(new_idx);
            } else if sel == new_idx {
                self.sound_form.layered_selected_layer_index = Some(idx);
            }
        }
        self.set_status_info(format!("Moved layer #{} to #{}.", idx + 1, new_idx + 1));
    }

    pub fn set_sound_spatial_mode_index(&mut self, index: i32) {
        self.sound_form.spatial_mode_index =
            if (SOUND_SPATIAL_MODE_NONE..=SOUND_SPATIAL_MODE_CUSTOM).contains(&index) {
                index
            } else {
                SOUND_SPATIAL_MODE_NONE
            };
    }

    fn clear_sound_spatial_custom_fields(&mut self) {
        self.sound_form.spatial_distance_model_index = SPATIAL_DIST_DEFAULT_INDEX;
        self.sound_form.spatial_panning_model_index = SPATIAL_PAN_DEFAULT_INDEX;
        self.sound_form.spatial_ref_distance.clear();
        self.sound_form.spatial_max_distance.clear();
        self.sound_form.spatial_rolloff_factor.clear();
    }

    fn parse_sound_ducking_from_form(&self) -> Result<Option<SoundDuckingConfig>, String> {
        if !self.sound_form.ducking_enabled {
            return Ok(None);
        }
        let target = parse_ducking_targets(&self.sound_form.ducking_targets)?;
        let intensity =
            parse_optional_f64(&self.sound_form.ducking_intensity, "Ducking intensity")?;
        Ok(Some(SoundDuckingConfig { target, intensity }))
    }

    fn parse_sound_spatial_from_form(&self) -> Result<Option<SpatialSetting>, String> {
        match self.sound_form.spatial_mode_index {
            SOUND_SPATIAL_MODE_NONE => Ok(None),
            SOUND_SPATIAL_MODE_FALSE => Ok(Some(SpatialSetting::Bool(false))),
            SOUND_SPATIAL_MODE_TRUE => Ok(Some(SpatialSetting::Bool(true))),
            SOUND_SPATIAL_MODE_CUSTOM => {
                let distance_model = spatial_distance_model_from_index(
                    self.sound_form.spatial_distance_model_index,
                )?;
                let panning_model =
                    spatial_panning_model_from_index(self.sound_form.spatial_panning_model_index)?;
                let ref_distance = parse_optional_f64(
                    &self.sound_form.spatial_ref_distance,
                    "Spatial Ref Distance",
                )?;
                let max_distance = parse_optional_f64(
                    &self.sound_form.spatial_max_distance,
                    "Spatial Max Distance",
                )?;
                let rolloff_factor = parse_optional_f64(
                    &self.sound_form.spatial_rolloff_factor,
                    "Spatial Rolloff Factor",
                )?;
                Ok(Some(SpatialSetting::Config(SpatialConfig {
                    distance_model,
                    panning_model,
                    ref_distance,
                    max_distance,
                    rolloff_factor,
                })))
            }
            other => Err(format!("Invalid spatial mode index {other}.")),
        }
    }

    pub fn save_sound(&mut self) {
        let trimmed_id = self.sound_form.id.trim().to_string();
        if let Some(existing) = self.snapshot.sounds.iter().find(|s| s.id == trimmed_id) {
            if !is_editable_sound_kind(existing.kind) {
                self.set_error_banner(format!(
                    "Sound '{trimmed_id}' is a read-only deferred {:?} sound; existing sound was preserved unchanged.",
                    existing.kind
                ));
                return;
            }
            let expected_kind_index = index_from_sound_kind(existing.kind);
            if self.sound_form.kind_index != expected_kind_index {
                self.set_error_banner(format!(
                    "Sound '{trimmed_id}' already exists as {:?}; sound kind is locked and cannot be overwritten across kinds.",
                    existing.kind
                ));
                return;
            }
        }

        match self.sound_form.kind_index {
            SOUND_KIND_LEAF_INDEX => self.save_leaf_sound(&trimmed_id),
            SOUND_KIND_CONTAINER_INDEX => self.save_container_sound(&trimmed_id),
            SOUND_KIND_LAYERED_INDEX => self.save_layered_sound(&trimmed_id),
            SOUND_KIND_SWITCH_INDEX => self.save_switch_sound(&trimmed_id),
            SOUND_KIND_SCATTERER_INDEX => self.save_scatterer_sound(&trimmed_id),
            SOUND_KIND_SMART_LOOP_INDEX => self.save_smart_loop_sound(&trimmed_id),
            other => {
                self.set_error_banner(format!("Unsupported sound kind index {other}."));
            }
        }
    }

    fn save_leaf_sound(&mut self, trimmed_id: &str) {
        let pitch_var = match parse_optional_f64(&self.sound_form.pitch_var, "Variation pitchVar") {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let volume_var =
            match parse_optional_f64(&self.sound_form.volume_var, "Variation volumeVar") {
                Ok(v) => v,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };
        let random_offset =
            match parse_optional_f64(&self.sound_form.random_offset, "Variation randomOffset") {
                Ok(v) => v,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };
        let voice_priority =
            match parse_optional_f64(&self.sound_form.voice_priority, "Voice priority") {
                Ok(v) => v,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };

        let voice_virtualization = match self.sound_form.voice_virt_index {
            1 => Some("kill".to_string()),
            2 => Some("virtualize".to_string()),
            _ => None,
        };

        let ducking = match self.parse_sound_ducking_from_form() {
            Ok(d) => d,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let spatial = match self.parse_sound_spatial_from_form() {
            Ok(s) => s,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let tail = optional_trimmed(&self.sound_form.tail);
        let has_panner = self.sound_form.has_panner.then_some(true);

        let sound = LeafSoundUpsertInput {
            id: self.sound_form.id.clone(),
            bus_id: self.sound_form.bus_id.clone(),
            asset_stem: optional_trimmed(&self.sound_form.stem),
            source_path: optional_trimmed(&sanitize_path_input(&self.sound_form.source_path)),
            bank_id: optional_trimmed(&self.sound_form.bank_id),
            manifest_priority_high: self.sound_form.priority_index == 1,
            is_loop: self.sound_form.is_loop,
            pitch_var,
            volume_var,
            random_offset,
            voice_priority,
            voice_virtualization,
            chunk_is_looping: self.sound_form.chunk_loop,
            ducking,
            tail,
            spatial,
            has_panner,
        };

        match self.core.upsert_leaf_sound_from_input(sound) {
            Ok(()) => {
                self.sound_form.id = trimmed_id.to_string();
                self.finish_mutation("Saved leaf sound configuration.");
                self.sync_rtpc_draft_for_context(RtpcEditorContext::Sound, None);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    fn save_container_sound(&mut self, trimmed_id: &str) {
        let mode = match container_mode_from_index(self.sound_form.container_mode_index) {
            Ok(m) => m,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let volume_range = match parse_optional_range(
            &self.sound_form.container_volume_min,
            &self.sound_form.container_volume_max,
            "Container volume range",
        ) {
            Ok(r) => r,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let pitch_range = match parse_optional_range(
            &self.sound_form.container_pitch_min,
            &self.sound_form.container_pitch_max,
            "Container pitch range",
        ) {
            Ok(r) => r,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let pitch_var = match parse_optional_f64(&self.sound_form.pitch_var, "Variation pitchVar") {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let volume_var =
            match parse_optional_f64(&self.sound_form.volume_var, "Variation volumeVar") {
                Ok(v) => v,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };
        let random_offset =
            match parse_optional_f64(&self.sound_form.random_offset, "Variation randomOffset") {
                Ok(v) => v,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };
        let ducking = match self.parse_sound_ducking_from_form() {
            Ok(d) => d,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let tail = optional_trimmed(&self.sound_form.tail);

        let input = ContainerSoundUpsertInput {
            id: self.sound_form.id.clone(),
            bus_id: optional_trimmed(&self.sound_form.bus_id),
            mode,
            sources: self.sound_form.container_sources.clone(),
            volume_range,
            pitch_range,
            pitch_var,
            volume_var,
            random_offset,
            ducking,
            tail,
        };

        match self.core.upsert_container_sound_from_input(input) {
            Ok(()) => {
                self.sound_form.id = trimmed_id.to_string();
                self.finish_mutation("Saved container sound configuration.");
                self.select_sound(trimmed_id);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    fn save_layered_sound(&mut self, trimmed_id: &str) {
        let ducking = match self.parse_sound_ducking_from_form() {
            Ok(d) => d,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let input = LayeredSoundUpsertInput {
            id: self.sound_form.id.clone(),
            bus_id: self.sound_form.bus_id.clone(),
            bank_id: optional_trimmed(&self.sound_form.bank_id),
            layers: self.sound_form.layered_layers.clone(),
            ducking,
        };

        match self.core.upsert_layered_sound_from_input(input) {
            Ok(()) => {
                self.sound_form.id = trimmed_id.to_string();
                self.finish_mutation("Saved layered sound configuration.");
                self.select_sound(trimmed_id);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    fn parse_sound_variation_from_form(&self) -> Result<ParsedVariation, String> {
        Ok(ParsedVariation {
            pitch_var: parse_optional_f64(&self.sound_form.pitch_var, "Variation pitchVar")?,
            volume_var: parse_optional_f64(&self.sound_form.volume_var, "Variation volumeVar")?,
            random_offset: parse_optional_f64(
                &self.sound_form.random_offset,
                "Variation randomOffset",
            )?,
        })
    }

    fn save_switch_sound(&mut self, trimmed_id: &str) {
        let hysteresis =
            match parse_optional_f64(&self.sound_form.switch_hysteresis, "Switch hysteresis") {
                Ok(h) => h,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };
        let variation = match self.parse_sound_variation_from_form() {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let ducking = match self.parse_sound_ducking_from_form() {
            Ok(d) => d,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let input = SwitchSoundUpsertInput {
            id: self.sound_form.id.clone(),
            bus_id: optional_trimmed(&self.sound_form.bus_id),
            switch_group: self.sound_form.switch_group.clone(),
            switches: self.sound_form.switch_entries.clone(),
            default_switch: optional_trimmed(&self.sound_form.switch_default),
            hysteresis,
            pitch_var: variation.pitch_var,
            volume_var: variation.volume_var,
            random_offset: variation.random_offset,
            ducking,
            tail: optional_trimmed(&self.sound_form.tail),
        };

        match self.core.upsert_switch_sound_from_input(input) {
            Ok(()) => {
                self.sound_form.id = trimmed_id.to_string();
                self.finish_mutation("Saved switch sound configuration.");
                self.select_sound(trimmed_id);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    fn save_scatterer_sound(&mut self, trimmed_id: &str) {
        let spawn_min = match parse_required_f64(
            &self.sound_form.scatterer_spawn_min,
            "Scatterer spawn rate min (ms)",
        ) {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let spawn_max = match parse_required_f64(
            &self.sound_form.scatterer_spawn_max,
            "Scatterer spawn rate max (ms)",
        ) {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let scatter_distance = match parse_optional_range(
            &self.sound_form.scatterer_dist_min,
            &self.sound_form.scatterer_dist_max,
            "Scatterer scatter distance",
        ) {
            Ok(r) => r,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let max_polyphony = match parse_optional_u32(
            &self.sound_form.scatterer_max_polyphony,
            "Scatterer max polyphony",
        ) {
            Ok(p) => p,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let variation = match self.parse_sound_variation_from_form() {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let ducking = match self.parse_sound_ducking_from_form() {
            Ok(d) => d,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let sync = if self.sound_form.scatterer_sync_enabled {
            let reference_track_id = self
                .sound_form
                .scatterer_sync_reference_track_id
                .trim()
                .to_string();
            if reference_track_id.is_empty() {
                self.set_error_banner(
                    "Select a Reference Track (SmartLoop) before enabling Scatterer musical sync.",
                );
                return;
            }
            let quantize = match parse_quantize_from_fields(
                self.sound_form.scatterer_sync_quantize_index,
                self.sound_form.scatterer_sync_grid_division_index,
                &self.sound_form.scatterer_sync_pulse_offset,
                "Scatterer sync",
            ) {
                Ok(q) => q,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };
            Some(ScattererSyncConfig {
                quantize,
                reference_track_id,
            })
        } else {
            None
        };

        let input = ScattererSoundUpsertInput {
            id: self.sound_form.id.clone(),
            sources: self.sound_form.scatterer_sources.clone(),
            spawn_rate: [spawn_min, spawn_max],
            scatter_distance,
            max_polyphony,
            sync,
            pitch_var: variation.pitch_var,
            volume_var: variation.volume_var,
            random_offset: variation.random_offset,
            ducking,
            tail: optional_trimmed(&self.sound_form.tail),
        };

        match self.core.upsert_scatterer_sound_from_input(input) {
            Ok(()) => {
                self.sound_form.id = trimmed_id.to_string();
                self.finish_mutation("Saved scatterer sound configuration.");
                self.select_sound(trimmed_id);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    fn save_smart_loop_sound(&mut self, trimmed_id: &str) {
        let bpm = match parse_optional_f64(&self.sound_form.smart_loop_bpm, "SmartLoop BPM") {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let beats_per_bar = match parse_optional_f64(
            &self.sound_form.smart_loop_beats_per_bar,
            "SmartLoop Beats Per Bar",
        ) {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let crossfade = match parse_optional_f64(
            &self.sound_form.smart_loop_crossfade,
            "SmartLoop Crossfade (ms)",
        ) {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let regions: BTreeMap<String, SmartLoopRegionInput> = self
            .sound_form
            .smart_loop_regions
            .iter()
            .map(|(k, v)| {
                let is_transition = self.sound_form.smart_loop_transition_regions.contains(k);
                (
                    k.clone(),
                    SmartLoopRegionInput::from(*v).with_is_transition(is_transition),
                )
            })
            .collect();
        let magnets: Vec<SmartLoopMagnetInput> = self
            .sound_form
            .smart_loop_magnets
            .iter()
            .map(|m| SmartLoopMagnetInput {
                region: m.region.clone(),
                target_region: m.target_region.clone(),
                condition: m.condition.clone(),
                quantize: m.quantize,
                transition_region_name: m.transition_region_name.clone(),
                crossfade_duration: m.crossfade_duration,
                tail_duration: m.tail_duration,
                offset_mode: m.offset_mode,
            })
            .collect();

        let input = SmartLoopSoundInput {
            id: self.sound_form.id.clone(),
            bus_id: self.sound_form.bus_id.clone(),
            asset_stem: optional_trimmed(&self.sound_form.stem),
            source_path: optional_trimmed(&self.sound_form.source_path)
                .map(|p| sanitize_path_input(&p)),
            bank_id: optional_trimmed(&self.sound_form.bank_id),
            manifest_priority_high: self.sound_form.priority_index == 1,
            chunk_is_looping: self.sound_form.chunk_loop,
            regions,
            bpm,
            beats_per_bar,
            crossfade,
            magnets,
        };

        match self.core.upsert_smart_loop_sound_from_input(input) {
            Ok(()) => {
                self.sound_form.id = trimmed_id.to_string();
                self.finish_mutation("Saved SmartLoop sound configuration.");
                self.select_sound(trimmed_id);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn smart_loop_can_rename_selected_region(&self) -> bool {
        let Some(sound_id) = self.active_sound_id() else {
            return false;
        };
        let Some(ref region_id) = self.sound_form.smart_loop_selected_region_id else {
            return false;
        };
        self.snapshot
            .sounds
            .iter()
            .find(|s| s.id == sound_id && s.kind == SoundKind::SmartLoop)
            .and_then(|s| s.smart_loop.as_ref())
            .is_some_and(|sl| sl.regions.contains_key(region_id))
    }

    fn load_smart_loop_region_draft(&mut self, region_id: &str) -> bool {
        let trimmed = region_id.trim();
        let Some(region) = self.sound_form.smart_loop_regions.get(trimmed).copied() else {
            return false;
        };
        self.sound_form.smart_loop_selected_region_id = Some(trimmed.to_string());
        self.sound_form.smart_loop_region_id_draft = trimmed.to_string();
        self.sound_form.smart_loop_region_start_draft = format_sample_display(region.start_sample);
        self.sound_form.smart_loop_region_end_draft = format_sample_display(region.end_sample);
        self.sound_form.smart_loop_region_pre_entry_draft =
            format_delay_ms_display(region.pre_entry);
        self.sound_form.smart_loop_region_tail_draft = format_delay_ms_display(region.tail);
        self.sound_form.smart_loop_region_rename_input.clear();
        true
    }

    pub fn select_smart_loop_region(&mut self, region_id: &str) {
        let trimmed = region_id.trim();
        if self.load_smart_loop_region_draft(trimmed) {
            self.set_status_info(format!("Editing SmartLoop region '{trimmed}'."));
        } else {
            self.set_error_banner(format!("SmartLoop region '{trimmed}' was not found."));
        }
    }

    pub fn cancel_smart_loop_region_edit(&mut self) {
        self.clear_smart_loop_region_draft();
        self.set_status_info("Cancelled SmartLoop region edit.");
    }

    pub fn commit_smart_loop_region(&mut self) {
        let new_id = self
            .sound_form
            .smart_loop_region_id_draft
            .trim()
            .to_string();
        if new_id.is_empty() {
            self.set_error_banner("Enter a Region ID before adding or updating a region.");
            return;
        }
        let start_sample = match parse_required_f64(
            &self.sound_form.smart_loop_region_start_draft,
            "Region start sample",
        ) {
            Ok(v) if v.is_finite() && v >= 0.0 && v.fract() == 0.0 => v,
            Ok(v) => {
                self.set_error_banner(format!(
                    "Region start sample must be a finite non-negative integer, got {v}."
                ));
                return;
            }
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let end_sample = match parse_required_f64(
            &self.sound_form.smart_loop_region_end_draft,
            "Region end sample",
        ) {
            Ok(v) if v.is_finite() && v >= 0.0 && v.fract() == 0.0 => v,
            Ok(v) => {
                self.set_error_banner(format!(
                    "Region end sample must be a finite non-negative integer, got {v}."
                ));
                return;
            }
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        if start_sample >= end_sample {
            self.set_error_banner(format!(
                "Region start sample ({start_sample}) must be less than end sample ({end_sample})."
            ));
            return;
        }
        let pre_entry = match parse_optional_f64(
            &self.sound_form.smart_loop_region_pre_entry_draft,
            "Region pre-entry (ms)",
        ) {
            Ok(Some(v)) if v >= 0.0 => v,
            Ok(Some(v)) => {
                self.set_error_banner(format!("Region pre-entry (ms) must be >= 0.0, got {v}."));
                return;
            }
            Ok(None) => 0.0,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let tail = match parse_optional_f64(
            &self.sound_form.smart_loop_region_tail_draft,
            "Region tail (ms)",
        ) {
            Ok(Some(v)) if v >= 0.0 => v,
            Ok(Some(v)) => {
                self.set_error_banner(format!("Region tail (ms) must be >= 0.0, got {v}."));
                return;
            }
            Ok(None) => 0.0,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let region = SmartLoopRegion::new(start_sample, end_sample, pre_entry, tail);
        let status = if let Some(old_id) = self.sound_form.smart_loop_selected_region_id.take() {
            if old_id != new_id && self.sound_form.smart_loop_regions.contains_key(&new_id) {
                self.sound_form.smart_loop_selected_region_id = Some(old_id);
                self.set_error_banner(format!(
                    "SmartLoop region '{new_id}' already exists; edit or remove that region instead."
                ));
                return;
            }
            self.sound_form.smart_loop_regions.remove(&old_id);
            self.sound_form
                .smart_loop_regions
                .insert(new_id.clone(), region);
            if self
                .sound_form
                .smart_loop_transition_regions
                .remove(&old_id)
            {
                self.sound_form
                    .smart_loop_transition_regions
                    .insert(new_id.clone());
            }
            format!("Updated SmartLoop region '{new_id}'.")
        } else {
            let replaced = self
                .sound_form
                .smart_loop_regions
                .insert(new_id.clone(), region)
                .is_some();
            if replaced {
                format!("Updated SmartLoop region '{new_id}'.")
            } else {
                format!("Added SmartLoop region '{new_id}'.")
            }
        };

        self.clear_smart_loop_region_draft();
        self.set_status_info(status);
    }

    pub fn remove_smart_loop_region(&mut self, region_id: &str) {
        let trimmed = region_id.trim();
        if self.sound_form.smart_loop_regions.remove(trimmed).is_none() {
            self.set_error_banner(format!("SmartLoop region '{trimmed}' was not found."));
            return;
        }
        self.sound_form
            .smart_loop_transition_regions
            .remove(trimmed);
        if self.sound_form.smart_loop_selected_region_id.as_deref() == Some(trimmed) {
            self.clear_smart_loop_region_draft();
        }
        self.set_status_info(format!("Removed SmartLoop region '{trimmed}'."));
    }

    pub fn rename_selected_smart_loop_region(&mut self, new_region_id: &str) {
        let Some(sound_id) = self.active_sound_id().map(ToString::to_string) else {
            self.set_error_banner("Save the SmartLoop sound before renaming a region.");
            return;
        };
        if !self.smart_loop_can_rename_selected_region() {
            self.set_error_banner(
                "Select a saved SmartLoop region before renaming (save newly added regions first).",
            );
            return;
        }
        let Some(old_region_id) = self.sound_form.smart_loop_selected_region_id.clone() else {
            return;
        };
        match self
            .core
            .rename_smart_loop_region(&sound_id, &old_region_id, new_region_id)
        {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "SmartLoop region ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let banner = format_rename_banner("SmartLoop region", &outcome);
                self.finish_mutation(banner);
                self.select_sound(&sound_id);
                let _ = self.load_smart_loop_region_draft(&outcome.new_id);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn smart_loop_region_ids(&self) -> Vec<String> {
        self.sound_form.smart_loop_regions.keys().cloned().collect()
    }

    pub fn smart_loop_timeline_view(&self) -> SmartLoopTimelineView {
        let effective_stem = {
            let stem = self.sound_form.stem.trim();
            if stem.is_empty() {
                self.sound_form.id.trim()
            } else {
                stem
            }
        };
        let asset_spec = (!effective_stem.is_empty())
            .then(|| {
                self.core
                    .project()
                    .and_then(|p| p.assets.get(effective_stem))
            })
            .flatten();

        let wav_sample_rate =
            asset_spec.and_then(|spec| (spec.sample_rate > 0).then_some(spec.sample_rate));
        let wav_frames = asset_spec.and_then(|spec| {
            (spec.duration_sec.is_finite() && spec.duration_sec > 0.0 && spec.sample_rate > 0)
                .then(|| (spec.duration_sec * f64::from(spec.sample_rate)).round() as u64)
        });
        let sample_rate_note = match wav_sample_rate {
            Some(sr) if sr != CONSOLE_DEFAULT_SAMPLE_RATE => format!(
                "WAV sample rate is {sr} Hz (Console 7dfbcb35 AudioContext defaults to {CONSOLE_DEFAULT_SAMPLE_RATE} Hz; sample indices divide by AudioContext.sampleRate)."
            ),
            _ => String::new(),
        };

        let rate_f64 = f64::from(wav_sample_rate.unwrap_or(CONSOLE_DEFAULT_SAMPLE_RATE));
        let mut max_region_span = 0.0_f64;
        for region in self.sound_form.smart_loop_regions.values() {
            if region.start_sample.is_finite() && region.start_sample > max_region_span {
                max_region_span = region.start_sample;
            }
            if region.end_sample.is_finite() && region.end_sample > 0.0 {
                let tail_samples = if region.tail.is_finite() && region.tail > 0.0 {
                    region.tail * rate_f64 / 1000.0
                } else {
                    0.0
                };
                let span = region.end_sample + tail_samples;
                if span > max_region_span {
                    max_region_span = span;
                }
            }
        }
        let total_samples = wav_frames.map_or(max_region_span, |f| (f as f64).max(max_region_span));

        let mut ordered: Vec<(&String, &SmartLoopRegion)> =
            self.sound_form.smart_loop_regions.iter().collect();
        ordered.sort_by(|(id_a, a), (id_b, b)| {
            a.start_sample
                .total_cmp(&b.start_sample)
                .then_with(|| id_a.cmp(id_b))
        });

        let mut lane_ends: Vec<f64> = Vec::new();
        let mut segments = Vec::with_capacity(ordered.len());
        let selected_id = self.sound_form.smart_loop_selected_region_id.as_deref();

        for (idx, (region_id, region)) in ordered.into_iter().enumerate() {
            let start = if region.start_sample.is_finite() && region.start_sample >= 0.0 {
                region.start_sample
            } else {
                0.0
            };
            let end = if region.end_sample.is_finite() && region.end_sample > start {
                region.end_sample
            } else {
                start
            };

            let lane_index =
                if let Some(pos) = lane_ends.iter().position(|&lane_end| lane_end <= start) {
                    lane_ends[pos] = end;
                    pos as i32
                } else {
                    let pos = lane_ends.len();
                    lane_ends.push(end);
                    pos as i32
                };

            let (
                start_pct,
                width_pct,
                pre_start_pct,
                pre_width_pct,
                has_pre_entry,
                tail_width_pct,
                has_tail,
            ) = if total_samples > 0.0 {
                let s_pct = (start / total_samples).clamp(0.0, 1.0);
                let e_pct = (end / total_samples).clamp(s_pct, 1.0);
                let w_pct = (e_pct - s_pct).clamp(0.0, 1.0);

                let pre_samples = if region.pre_entry.is_finite() && region.pre_entry > 0.0 {
                    region.pre_entry * rate_f64 / 1000.0
                } else {
                    0.0
                };
                let p_start = ((start - pre_samples).max(0.0) / total_samples).clamp(0.0, s_pct);
                let p_width = (s_pct - p_start).clamp(0.0, 1.0);

                let tail_samples = if region.tail.is_finite() && region.tail > 0.0 {
                    region.tail * rate_f64 / 1000.0
                } else {
                    0.0
                };
                let t_end = ((end + tail_samples) / total_samples).clamp(e_pct, 1.0);
                let t_width = (t_end - e_pct).clamp(0.0, 1.0);

                (
                    s_pct as f32,
                    w_pct as f32,
                    p_start as f32,
                    p_width as f32,
                    pre_samples > 0.0 && p_width > 0.0,
                    t_width as f32,
                    tail_samples > 0.0 && t_width > 0.0,
                )
            } else {
                (0.0, 0.0, 0.0, 0.0, false, 0.0, false)
            };

            segments.push(SmartLoopTimelineSegmentView {
                region_id: region_id.clone(),
                label: format!(
                    "{region_id} ({}..{})",
                    format_sample_display(start),
                    format_sample_display(end)
                ),
                start_pct,
                width_pct,
                pre_start_pct,
                pre_width_pct,
                has_pre_entry,
                tail_width_pct,
                has_tail,
                lane_index,
                color_index: (idx % 4) as i32,
                selected: selected_id == Some(region_id.as_str()),
            });
        }

        let region_count = segments.len();
        let region_word = if region_count == 1 {
            "region"
        } else {
            "regions"
        };
        let summary_label = if let (Some(frames), Some(sr)) = (wav_frames, wav_sample_rate) {
            format!("{frames} frames @ {sr} Hz · {region_count} {region_word}")
        } else if total_samples > 0.0 {
            format!(
                "Range: 0..{} samples · {region_count} {region_word}",
                format_sample_display(total_samples)
            )
        } else {
            "No regions defined".to_string()
        };
        let end_label = if total_samples > 0.0 {
            format!("{} samples", format_sample_display(total_samples))
        } else {
            String::new()
        };

        SmartLoopTimelineView {
            total_samples,
            wav_frames,
            wav_sample_rate,
            sample_rate_note,
            summary_label,
            end_label,
            lane_count: lane_ends.len().max(1) as i32,
            segments,
        }
    }

    fn load_smart_loop_magnet_draft(&mut self, idx: usize) -> bool {
        let Some(magnet) = self.sound_form.smart_loop_magnets.get(idx).cloned() else {
            return false;
        };
        let (q_idx, div_idx, pulse) = decompose_quantize(magnet.quantize);
        self.sound_form.smart_loop_selected_magnet_index = Some(idx);
        self.sound_form.smart_loop_magnet_region_draft = magnet.region;
        self.sound_form.smart_loop_magnet_target_region_draft = magnet.target_region;
        self.sound_form.smart_loop_magnet_transition_region_draft =
            magnet.transition_region_name.unwrap_or_default();
        self.sound_form.smart_loop_magnet_quantize_index = q_idx;
        self.sound_form.smart_loop_magnet_grid_division_index = div_idx;
        self.sound_form.smart_loop_magnet_pulse_offset_draft = pulse;
        self.sound_form.smart_loop_magnet_cond_param_draft = magnet.condition.param;
        self.sound_form.smart_loop_magnet_cond_operator_index =
            index_from_condition_operator(magnet.condition.operator);
        self.sound_form.smart_loop_magnet_cond_value_draft = magnet.condition.value.to_string();
        self.sound_form.smart_loop_magnet_cond_hysteresis_draft =
            format_opt_f64(magnet.condition.hysteresis);
        self.sound_form.smart_loop_magnet_crossfade_draft =
            format_opt_f64(magnet.crossfade_duration);
        self.sound_form.smart_loop_magnet_tail_draft = format_opt_f64(magnet.tail_duration);
        self.sound_form.smart_loop_magnet_offset_mode_index =
            index_from_offset_mode(magnet.offset_mode);
        true
    }

    pub fn commit_smart_loop_magnet(&mut self) {
        let region = self
            .sound_form
            .smart_loop_magnet_region_draft
            .trim()
            .to_string();
        if region.is_empty() {
            self.set_error_banner("Select a Source Region before adding a magnet.");
            return;
        }
        let target_region = self
            .sound_form
            .smart_loop_magnet_target_region_draft
            .trim()
            .to_string();
        if target_region.is_empty() {
            self.set_error_banner("Select a Target Region before adding a magnet.");
            return;
        }
        let transition_region_name =
            optional_trimmed(&self.sound_form.smart_loop_magnet_transition_region_draft);
        let quantize = match parse_quantize_from_fields(
            self.sound_form.smart_loop_magnet_quantize_index,
            self.sound_form.smart_loop_magnet_grid_division_index,
            &self.sound_form.smart_loop_magnet_pulse_offset_draft,
            "SmartLoop magnet",
        ) {
            Ok(q) => q,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let param = self
            .sound_form
            .smart_loop_magnet_cond_param_draft
            .trim()
            .to_string();
        if param.is_empty() {
            self.set_error_banner("Enter or select an RTPC Param for the magnet condition.");
            return;
        }
        let operator = match condition_operator_from_index(
            self.sound_form.smart_loop_magnet_cond_operator_index,
        ) {
            Ok(op) => op,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let value = match parse_required_f64(
            &self.sound_form.smart_loop_magnet_cond_value_draft,
            "Magnet condition value",
        ) {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let hysteresis = match parse_optional_f64(
            &self.sound_form.smart_loop_magnet_cond_hysteresis_draft,
            "Magnet condition hysteresis",
        ) {
            Ok(Some(v)) if v < 0.0 => {
                self.set_error_banner(format!(
                    "Magnet condition hysteresis must be >= 0.0, got {v}."
                ));
                return;
            }
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let crossfade_duration = match parse_optional_f64(
            &self.sound_form.smart_loop_magnet_crossfade_draft,
            "Magnet crossfade duration (ms)",
        ) {
            Ok(Some(v)) if v < 0.0 => {
                self.set_error_banner(format!(
                    "Magnet crossfade duration (ms) must be >= 0.0, got {v}."
                ));
                return;
            }
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let tail_duration = match parse_optional_f64(
            &self.sound_form.smart_loop_magnet_tail_draft,
            "Magnet tail duration (ms)",
        ) {
            Ok(Some(v)) if v < 0.0 => {
                self.set_error_banner(format!(
                    "Magnet tail duration (ms) must be >= 0.0, got {v}."
                ));
                return;
            }
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let offset_mode =
            match offset_mode_from_index(self.sound_form.smart_loop_magnet_offset_mode_index) {
                Ok(m) => m,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };

        let magnet = SmartLoopMagnetConfig {
            region,
            target_region,
            condition: ConditionConfig::new(param, operator, value, hysteresis),
            quantize,
            transition_region_name,
            crossfade_duration,
            tail_duration,
            offset_mode,
        };

        if let Some(idx) = self.sound_form.smart_loop_selected_magnet_index
            && idx < self.sound_form.smart_loop_magnets.len()
        {
            self.sound_form.smart_loop_magnets[idx] = magnet;
            self.clear_smart_loop_magnet_draft();
            self.set_status_info(format!("Updated SmartLoop magnet #{}.", idx + 1));
        } else {
            self.sound_form.smart_loop_magnets.push(magnet);
            let count = self.sound_form.smart_loop_magnets.len();
            self.clear_smart_loop_magnet_draft();
            self.set_status_info(format!("Added SmartLoop magnet #{count}."));
        }
    }

    pub fn select_smart_loop_magnet(&mut self, index: i32) {
        let Ok(idx) = usize::try_from(index) else {
            self.set_error_banner(format!("Invalid magnet index {index}."));
            return;
        };
        if self.load_smart_loop_magnet_draft(idx) {
            self.set_status_info(format!("Editing SmartLoop magnet #{}.", idx + 1));
        } else {
            self.set_error_banner(format!("SmartLoop magnet #{} was not found.", idx + 1));
        }
    }

    pub fn cancel_smart_loop_magnet_edit(&mut self) {
        self.clear_smart_loop_magnet_draft();
        self.set_status_info("Cancelled SmartLoop magnet edit.");
    }

    pub fn remove_smart_loop_magnet(&mut self, index: i32) {
        let Ok(idx) = usize::try_from(index) else {
            self.set_error_banner(format!("Invalid magnet index {index}."));
            return;
        };
        if idx >= self.sound_form.smart_loop_magnets.len() {
            self.set_error_banner(format!("SmartLoop magnet #{} was not found.", idx + 1));
            return;
        }
        self.sound_form.smart_loop_magnets.remove(idx);
        match self.sound_form.smart_loop_selected_magnet_index {
            Some(sel) if sel == idx => self.clear_smart_loop_magnet_draft(),
            Some(sel) if sel > idx => {
                self.sound_form.smart_loop_selected_magnet_index = Some(sel - 1);
            }
            _ => {}
        }
        self.set_status_info(format!("Removed SmartLoop magnet #{}.", idx + 1));
    }

    pub fn move_smart_loop_magnet_up(&mut self, index: i32) {
        self.move_smart_loop_magnet(index, true);
    }

    pub fn move_smart_loop_magnet_down(&mut self, index: i32) {
        self.move_smart_loop_magnet(index, false);
    }

    fn move_smart_loop_magnet(&mut self, index: i32, move_earlier: bool) {
        let Ok(idx) = usize::try_from(index) else {
            self.set_error_banner(format!("Invalid magnet index {index}."));
            return;
        };
        let len = self.sound_form.smart_loop_magnets.len();
        if idx >= len {
            self.set_error_banner(format!("SmartLoop magnet #{} was not found.", idx + 1));
            return;
        }
        let new_idx = if move_earlier {
            if idx == 0 {
                return;
            }
            idx - 1
        } else {
            if idx + 1 >= len {
                return;
            }
            idx + 1
        };
        self.sound_form.smart_loop_magnets.swap(idx, new_idx);
        if let Some(sel) = self.sound_form.smart_loop_selected_magnet_index {
            if sel == idx {
                self.sound_form.smart_loop_selected_magnet_index = Some(new_idx);
            } else if sel == new_idx {
                self.sound_form.smart_loop_selected_magnet_index = Some(idx);
            }
        }
        self.set_status_info(format!(
            "Moved SmartLoop magnet #{} to #{}.",
            idx + 1,
            new_idx + 1
        ));
    }

    pub fn select_sound(&mut self, id: &str) {
        if let Some(s) = self.snapshot.sounds.iter().find(|s| s.id == id).cloned() {
            self.sound_rename_input.clear();
            self.sound_form.kind_index = index_from_sound_kind(s.kind);
            self.sound_form.id = s.id;
            self.sound_form.bus_id = s.bus_id.unwrap_or_default();
            self.sound_form.source_path = s.source_path;
            self.sound_form.stem = s.asset_stem.unwrap_or_default();
            self.sound_form.bank_id = s.bank_id;
            self.sound_form.priority_index = i32::from(s.manifest_priority == "high");
            self.sound_form.is_loop = s.is_loop;
            self.sound_form.chunk_loop = s.chunk_is_looping;
            self.sound_form.pitch_var = format_opt_f64(s.pitch_var);
            self.sound_form.volume_var = format_opt_f64(s.volume_var);
            self.sound_form.random_offset = format_opt_f64(s.random_offset);
            self.sound_form.voice_priority = format_opt_f64(s.voice_priority);
            self.sound_form.voice_virt_index = match s.voice_virtualization.as_str() {
                "kill" => 1,
                "virtualize" => 2,
                _ => 0,
            };
            self.sound_form.tail = s.tail.unwrap_or_default();
            self.sound_form.has_panner = s.has_panner == Some(true);

            if let Some(duck) = s.ducking {
                self.sound_form.ducking_enabled = true;
                self.sound_form.ducking_targets =
                    duck.target.map_or_default(|t| t.as_slice().join(", "));
                self.sound_form.ducking_intensity = format_opt_f64(duck.intensity);
            } else {
                self.sound_form.ducking_enabled = false;
                self.sound_form.ducking_targets.clear();
                self.sound_form.ducking_intensity.clear();
            }

            self.sound_form.spatial_mode_index = index_from_spatial_setting(s.spatial.as_ref());
            if let Some(SpatialSetting::Config(cfg)) = s.spatial {
                self.sound_form.spatial_distance_model_index =
                    index_from_spatial_distance_model(cfg.distance_model);
                self.sound_form.spatial_panning_model_index =
                    index_from_spatial_panning_model(cfg.panning_model);
                self.sound_form.spatial_ref_distance = format_opt_f64(cfg.ref_distance);
                self.sound_form.spatial_max_distance = format_opt_f64(cfg.max_distance);
                self.sound_form.spatial_rolloff_factor = format_opt_f64(cfg.rolloff_factor);
            } else {
                self.clear_sound_spatial_custom_fields();
            }

            if let Some(container) = s.container {
                self.sound_form.container_mode_index = index_from_container_mode(container.mode);
                self.sound_form.container_sources = container.sources;
                if let Some([min, max]) = container.volume_range {
                    self.sound_form.container_volume_min = min.to_string();
                    self.sound_form.container_volume_max = max.to_string();
                } else {
                    self.sound_form.container_volume_min.clear();
                    self.sound_form.container_volume_max.clear();
                }
                if let Some([min, max]) = container.pitch_range {
                    self.sound_form.container_pitch_min = min.to_string();
                    self.sound_form.container_pitch_max = max.to_string();
                } else {
                    self.sound_form.container_pitch_min.clear();
                    self.sound_form.container_pitch_max.clear();
                }
            } else {
                self.sound_form.container_mode_index = CONTAINER_MODE_RANDOM_INDEX;
                self.sound_form.container_sources.clear();
                self.sound_form.container_volume_min.clear();
                self.sound_form.container_volume_max.clear();
                self.sound_form.container_pitch_min.clear();
                self.sound_form.container_pitch_max.clear();
            }
            self.clear_container_source_draft();

            if let Some(layered) = s.layered {
                self.sound_form.layered_layers = layered.layers;
            } else {
                self.sound_form.layered_layers.clear();
            }
            self.clear_layered_layer_draft();

            if let Some(switch) = s.switch {
                self.sound_form.switch_group = switch.switch_group;
                self.sound_form.switch_entries = switch.switches;
                self.sound_form.switch_default = switch.default_switch.unwrap_or_default();
                self.sound_form.switch_hysteresis = format_opt_f64(switch.hysteresis);
            } else {
                self.sound_form.switch_group.clear();
                self.sound_form.switch_entries.clear();
                self.sound_form.switch_default.clear();
                self.sound_form.switch_hysteresis.clear();
            }
            self.clear_switch_entry_draft();

            if let Some(scatterer) = s.scatterer {
                self.sound_form.scatterer_sources = scatterer.sources;
                self.sound_form.scatterer_spawn_min =
                    format_delay_ms_display(scatterer.spawn_rate[0]);
                self.sound_form.scatterer_spawn_max =
                    format_delay_ms_display(scatterer.spawn_rate[1]);
                if let Some([min, max]) = scatterer.scatter_distance {
                    self.sound_form.scatterer_dist_min = min.to_string();
                    self.sound_form.scatterer_dist_max = max.to_string();
                } else {
                    self.sound_form.scatterer_dist_min.clear();
                    self.sound_form.scatterer_dist_max.clear();
                }
                self.sound_form.scatterer_max_polyphony =
                    format_opt_display(scatterer.max_polyphony);
                if let Some(sync) = scatterer.sync {
                    let (q_idx, div_idx, pulse) = decompose_quantize(sync.quantize);
                    self.sound_form.scatterer_sync_enabled = true;
                    self.sound_form.scatterer_sync_reference_track_id = sync.reference_track_id;
                    self.sound_form.scatterer_sync_quantize_index = q_idx;
                    self.sound_form.scatterer_sync_grid_division_index = div_idx;
                    self.sound_form.scatterer_sync_pulse_offset = pulse;
                } else {
                    self.clear_scatterer_sync_fields();
                }
            } else {
                self.sound_form.scatterer_sources.clear();
                self.sound_form.scatterer_spawn_min = DEFAULT_SCATTERER_SPAWN_MIN.to_string();
                self.sound_form.scatterer_spawn_max = DEFAULT_SCATTERER_SPAWN_MAX.to_string();
                self.sound_form.scatterer_dist_min.clear();
                self.sound_form.scatterer_dist_max.clear();
                self.sound_form.scatterer_max_polyphony.clear();
                self.clear_scatterer_sync_fields();
            }
            self.clear_scatterer_source_draft();

            if let Some(smart_loop) = s.smart_loop {
                self.sound_form.smart_loop_bpm = format_opt_f64(smart_loop.bpm);
                self.sound_form.smart_loop_beats_per_bar = format_opt_f64(smart_loop.beats_per_bar);
                self.sound_form.smart_loop_crossfade = format_opt_f64(smart_loop.crossfade);
                let mut regions = BTreeMap::new();
                let mut transition_regions = BTreeSet::new();
                for (region_id, region_view) in smart_loop.regions {
                    if region_view.is_transition {
                        transition_regions.insert(region_id.clone());
                    }
                    regions.insert(region_id, region_view.into());
                }
                self.sound_form.smart_loop_regions = regions;
                self.sound_form.smart_loop_transition_regions = transition_regions;
                self.sound_form.smart_loop_magnets = smart_loop.magnets;
                self.clear_smart_loop_region_draft();
                self.clear_smart_loop_magnet_draft();
            } else {
                self.clear_smart_loop_fields();
            }
            self.sync_rtpc_draft_for_context(RtpcEditorContext::Sound, None);
        }
    }

    pub fn remove_sound(&mut self, id: &str) {
        match self.core.remove_sound(id) {
            Ok(_) => {
                self.finish_mutation(format!("Removed sound '{id}'."));
                if self.sound_form.id.trim() == id.trim() {
                    if let Some(first_sound) = self.snapshot.sounds.first().map(|s| s.id.clone()) {
                        self.select_sound(&first_sound);
                    } else {
                        self.reset_sound_form();
                    }
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn save_bank(&mut self) {
        let sounds: Vec<String> = self
            .bank_form
            .sounds
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let trimmed_id = self.bank_form.id.trim().to_string();
        let input = BankUpsertInput {
            id: self.bank_form.id.clone(),
            sounds,
        };
        match self.core.upsert_bank_from_input(input) {
            Ok(()) => {
                self.bank_form.id = trimmed_id;
                self.finish_mutation("Saved bank configuration.");
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn select_bank(&mut self, id: &str) {
        if let Some(bank) = self.snapshot.banks.iter().find(|b| b.id == id) {
            self.bank_rename_input.clear();
            self.bank_form.id = bank.id.clone();
            self.bank_form.sounds = bank.sounds.join(", ");
        }
    }

    pub fn remove_bank(&mut self, id: &str) {
        match self.core.remove_bank(id) {
            Ok(_) => {
                self.finish_mutation(format!("Removed bank '{id}'."));
                if self.bank_form.id.trim() == id.trim() {
                    if let Some(first_bank) = self.snapshot.banks.first().map(|b| b.id.clone()) {
                        self.select_bank(&first_bank);
                    } else {
                        self.reset_bank_form();
                    }
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn reset_snapshot_form(&mut self) {
        self.snapshot_form = default_snapshot_form();
        self.snapshot_rename_input.clear();
        self.snapshot_rtpc_draft = RtpcBindingEditorState::default();
    }

    pub fn active_snapshot_id(&self) -> Option<&str> {
        let trimmed = self.snapshot_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.snapshots.iter().any(|s| s.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    pub fn set_snapshot_filter_type_index(&mut self, index: i32) {
        let normalized = if (SNAP_FILTER_INHERIT_INDEX..=SNAP_FILTER_REVERB_INDEX).contains(&index)
        {
            index
        } else {
            SNAP_FILTER_INHERIT_INDEX
        };
        self.snapshot_form.filter_type_index = normalized;
        if snapshot_biquad_type_from_index(normalized).is_some()
            && self.snapshot_form.filter_frequency.trim().is_empty()
        {
            self.snapshot_form.filter_frequency = DEFAULT_BIQUAD_FREQUENCY.to_string();
        }
    }

    fn clear_snapshot_filter_draft(&mut self) {
        self.snapshot_form.filter_type_index = SNAP_FILTER_INHERIT_INDEX;
        self.snapshot_form.filter_frequency.clear();
        self.snapshot_form.filter_q.clear();
        self.snapshot_form.filter_reverb_time.clear();
        self.snapshot_form.filter_reverb_decay.clear();
    }

    fn clear_snapshot_send_draft(&mut self) {
        self.snapshot_form.send_target.clear();
        self.snapshot_form.send_mode_index = SNAP_SEND_MODE_MULTIPLY;
        self.snapshot_form.send_multiplier = "1.0".to_string();
    }

    fn populate_snapshot_send_draft(&mut self, target: &str, send_override: SnapshotSendOverride) {
        self.snapshot_form.send_target = target.to_string();
        match send_override {
            SnapshotSendOverride::Set(val) => {
                self.snapshot_form.send_mode_index = SNAP_SEND_MODE_MULTIPLY;
                self.snapshot_form.send_multiplier = val.to_string();
            }
            SnapshotSendOverride::Remove => {
                self.snapshot_form.send_mode_index = SNAP_SEND_MODE_REMOVE;
                self.snapshot_form.send_multiplier.clear();
            }
        }
    }

    fn load_snapshot_bus_override_into_form(&mut self, snapshot_id: &str, bus_id: &str) -> bool {
        let Some(bo) = self
            .snapshot
            .snapshots
            .iter()
            .find(|s| s.id == snapshot_id)
            .and_then(|s| s.bus_overrides.iter().find(|bo| bo.bus_id == bus_id))
            .cloned()
        else {
            return false;
        };

        self.snapshot_form.id = snapshot_id.to_string();
        self.snapshot_form.bus_id = bo.bus_id.clone();
        self.snapshot_form.gain = bo.gain.map_or_default(|g| g.to_string());
        self.snapshot_form.filter_type_index = index_from_snapshot_filter(&bo.filter);
        match &bo.filter {
            SnapshotFilterOverride::Inherit | SnapshotFilterOverride::Clear => {
                self.snapshot_form.filter_frequency.clear();
                self.snapshot_form.filter_q.clear();
                self.snapshot_form.filter_reverb_time.clear();
                self.snapshot_form.filter_reverb_decay.clear();
            }
            SnapshotFilterOverride::Set(BusFilterConfig::Biquad { frequency, q, .. }) => {
                self.snapshot_form.filter_frequency = frequency.to_string();
                self.snapshot_form.filter_q = format_opt_f64(*q);
                self.snapshot_form.filter_reverb_time.clear();
                self.snapshot_form.filter_reverb_decay.clear();
            }
            SnapshotFilterOverride::Set(BusFilterConfig::Reverb {
                reverb_time,
                reverb_decay,
            }) => {
                self.snapshot_form.filter_frequency.clear();
                self.snapshot_form.filter_q.clear();
                self.snapshot_form.filter_reverb_time = format_opt_f64(*reverb_time);
                self.snapshot_form.filter_reverb_decay = format_opt_f64(*reverb_decay);
            }
        }

        if let Some((target, send_ov)) = bo.sends.first() {
            self.populate_snapshot_send_draft(target, *send_ov);
        } else {
            self.clear_snapshot_send_draft();
        }
        self.sync_rtpc_draft_for_context(RtpcEditorContext::SnapshotBus, None);
        true
    }

    fn parse_snapshot_filter_from_form(&self) -> Result<SnapshotFilterOverride, String> {
        let idx = self.snapshot_form.filter_type_index;
        if idx == SNAP_FILTER_INHERIT_INDEX {
            Ok(SnapshotFilterOverride::Inherit)
        } else if idx == SNAP_FILTER_CLEAR_INDEX {
            Ok(SnapshotFilterOverride::Clear)
        } else if let Some(filter_type) = snapshot_biquad_type_from_index(idx) {
            parse_biquad_filter(
                filter_type,
                &self.snapshot_form.filter_frequency,
                &self.snapshot_form.filter_q,
            )
            .map(SnapshotFilterOverride::Set)
        } else if idx == SNAP_FILTER_REVERB_INDEX {
            parse_reverb_filter(
                &self.snapshot_form.filter_reverb_time,
                &self.snapshot_form.filter_reverb_decay,
            )
            .map(SnapshotFilterOverride::Set)
        } else {
            Err(format!("Invalid snapshot filter mode index {idx}."))
        }
    }

    fn existing_snapshot_bus_override(
        &self,
        snapshot_id: &str,
        bus_id: &str,
    ) -> Option<&SnapshotBusOverrideView> {
        self.snapshot
            .snapshots
            .iter()
            .find(|s| s.id == snapshot_id)
            .and_then(|s| s.bus_overrides.iter().find(|bo| bo.bus_id == bus_id))
    }

    pub fn save_snapshot_bus_override(&mut self) {
        let gain = match parse_required_f64(&self.snapshot_form.gain, "Snapshot bus gain") {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let filter = match self.parse_snapshot_filter_from_form() {
            Ok(f) => f,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let snapshot_id = self.snapshot_form.id.trim().to_string();
        let bus_id = self.snapshot_form.bus_id.trim().to_string();
        let existing_sends: BTreeMap<String, SnapshotSendOverride> = self
            .existing_snapshot_bus_override(&snapshot_id, &bus_id)
            .map_or_default(|bo| bo.sends.iter().map(|(t, s)| (t.clone(), *s)).collect());

        let input = SnapshotBusOverrideInput {
            snapshot_id: snapshot_id.clone(),
            bus_id: bus_id.clone(),
            gain,
            filter,
            sends: existing_sends,
        };
        match self.core.upsert_snapshot_bus_override(input) {
            Ok(()) => {
                self.snapshot_form.id = snapshot_id.clone();
                self.snapshot_form.bus_id = bus_id.clone();
                self.finish_mutation(format!(
                    "Saved bus override '{bus_id}' in snapshot '{snapshot_id}'."
                ));
                self.sync_rtpc_draft_for_context(RtpcEditorContext::SnapshotBus, None);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    #[cfg(test)]
    pub fn save_snapshot_gain(&mut self) {
        let gain = match parse_required_f64(&self.snapshot_form.gain, "Snapshot bus gain") {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let input = SnapshotBusGainInput {
            snapshot_id: self.snapshot_form.id.clone(),
            bus_id: self.snapshot_form.bus_id.clone(),
            gain,
        };
        match self.core.upsert_snapshot_bus_gain(input) {
            Ok(()) => self.finish_mutation("Saved snapshot bus gain."),
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn select_snapshot(&mut self, id: &str) {
        if let Some(snap) = self.snapshot.snapshots.iter().find(|s| s.id == id) {
            self.snapshot_rename_input.clear();
            let snap_id = snap.id.clone();
            if let Some(first_bus) = snap.bus_overrides.first().map(|bo| bo.bus_id.clone()) {
                let _ = self.load_snapshot_bus_override_into_form(&snap_id, &first_bus);
            } else {
                self.snapshot_form.id = snap_id;
                self.snapshot_form.bus_id.clear();
                self.clear_snapshot_filter_draft();
                self.clear_snapshot_send_draft();
                self.snapshot_rtpc_draft = RtpcBindingEditorState::default();
            }
        }
    }

    pub fn select_snapshot_bus_override(&mut self, snapshot_id: &str, bus_id: &str) {
        let snapshot_id = snapshot_id.trim();
        let bus_id = bus_id.trim();
        if snapshot_id.is_empty() || bus_id.is_empty() {
            return;
        }
        if self.load_snapshot_bus_override_into_form(snapshot_id, bus_id) {
            self.set_status_info(format!(
                "Selected bus override '{bus_id}' in snapshot '{snapshot_id}'."
            ));
        } else {
            self.set_status_info(format!(
                "Bus '{bus_id}' has no override in snapshot '{snapshot_id}' yet."
            ));
        }
    }

    pub fn select_snapshot_bus_send(&mut self, target_bus: &str) {
        let target_bus = target_bus.trim();
        let snapshot_id = self.snapshot_form.id.trim().to_string();
        let bus_id = self.snapshot_form.bus_id.trim().to_string();
        let Some(send_ov) = self
            .existing_snapshot_bus_override(&snapshot_id, &bus_id)
            .and_then(|bo| bo.sends.iter().find(|(t, _)| t == target_bus))
            .map(|(_, s)| *s)
        else {
            return;
        };
        self.populate_snapshot_send_draft(target_bus, send_ov);
        self.set_status_info(format!(
            "Selected send override '-> {target_bus}' on '{snapshot_id}.{bus_id}'."
        ));
    }

    pub fn save_snapshot_bus_send(&mut self) {
        let snapshot_id = self.snapshot_form.id.trim().to_string();
        let bus_id = self.snapshot_form.bus_id.trim().to_string();
        let target_bus = self.snapshot_form.send_target.trim().to_string();
        if snapshot_id.is_empty() || bus_id.is_empty() {
            self.set_error_banner(
                "Enter both Snapshot ID and Bus ID before saving a send override.",
            );
            return;
        }
        if target_bus.is_empty() {
            self.set_error_banner("Enter a Target Bus ID before saving a send override.");
            return;
        }

        let send_override = match self.snapshot_form.send_mode_index {
            SNAP_SEND_MODE_MULTIPLY => {
                match parse_required_f64(&self.snapshot_form.send_multiplier, "Send multiplier") {
                    Ok(v) => SnapshotSendOverride::Set(v),
                    Err(msg) => {
                        self.set_error_banner(msg);
                        return;
                    }
                }
            }
            SNAP_SEND_MODE_REMOVE => SnapshotSendOverride::Remove,
            other => {
                self.set_error_banner(format!(
                    "Invalid snapshot send override mode index {other}."
                ));
                return;
            }
        };

        let (gain, filter, mut sends) = if let Some(existing) =
            self.existing_snapshot_bus_override(&snapshot_id, &bus_id)
        {
            let gain = match existing.gain {
                Some(g) => g,
                None => match parse_required_f64(&self.snapshot_form.gain, "Snapshot bus gain") {
                    Ok(v) => v,
                    Err(msg) => {
                        self.set_error_banner(msg);
                        return;
                    }
                },
            };
            let sends: BTreeMap<String, SnapshotSendOverride> = existing
                .sends
                .iter()
                .map(|(t, s)| (t.clone(), *s))
                .collect();
            (gain, existing.filter.clone(), sends)
        } else {
            let gain = match parse_required_f64(&self.snapshot_form.gain, "Snapshot bus gain") {
                Ok(v) => v,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };
            (gain, SnapshotFilterOverride::Inherit, BTreeMap::new())
        };

        sends.insert(target_bus.clone(), send_override);

        let input = SnapshotBusOverrideInput {
            snapshot_id: snapshot_id.clone(),
            bus_id: bus_id.clone(),
            gain,
            filter,
            sends,
        };
        match self.core.upsert_snapshot_bus_override(input) {
            Ok(()) => {
                self.snapshot_form.id = snapshot_id.clone();
                self.snapshot_form.bus_id = bus_id.clone();
                self.snapshot_form.send_target = target_bus.clone();
                self.finish_mutation(format!(
                    "Saved send override '-> {target_bus}' on '{snapshot_id}.{bus_id}'."
                ));
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn delete_snapshot_bus_send(&mut self, target_bus: &str) {
        let snapshot_id = self.snapshot_form.id.trim().to_string();
        let bus_id = self.snapshot_form.bus_id.trim().to_string();
        let target_bus = target_bus.trim().to_string();
        if snapshot_id.is_empty() || bus_id.is_empty() || target_bus.is_empty() {
            self.set_error_banner(
                "Enter Snapshot ID, Bus ID, and Target Bus ID before deleting a send override.",
            );
            return;
        }
        match self
            .core
            .remove_snapshot_bus_send(&snapshot_id, &bus_id, &target_bus)
        {
            Ok(()) => {
                self.finish_mutation(format!(
                    "Deleted send override '-> {target_bus}' on '{snapshot_id}.{bus_id}' (reverted to inherit)."
                ));
                if self.snapshot_form.send_target.trim() == target_bus {
                    if let Some((next_target, next_ov)) = self
                        .existing_snapshot_bus_override(&snapshot_id, &bus_id)
                        .and_then(|bo| bo.sends.first())
                        .map(|(t, s)| (t.clone(), *s))
                    {
                        self.populate_snapshot_send_draft(&next_target, next_ov);
                    } else {
                        self.clear_snapshot_send_draft();
                    }
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn remove_snapshot_bus_gain(&mut self, snapshot_id: &str, bus_id: &str) {
        let snapshot_id = snapshot_id.trim();
        let bus_id = bus_id.trim();
        if snapshot_id.is_empty() || bus_id.is_empty() {
            self.set_error_banner(
                "Enter both Snapshot ID and Bus ID before removing a snapshot bus override.",
            );
            return;
        }
        match self.core.remove_snapshot_bus_gain(snapshot_id, bus_id) {
            Ok(()) => {
                self.finish_mutation(format!(
                    "Removed bus override '{bus_id}' from snapshot '{snapshot_id}'."
                ));
                if self.snapshot_form.id.trim() == snapshot_id
                    && self.snapshot_form.bus_id.trim() == bus_id
                {
                    if let Some(next_bus) = self
                        .snapshot
                        .snapshots
                        .iter()
                        .find(|s| s.id == snapshot_id)
                        .and_then(|s| s.bus_overrides.first())
                        .map(|bo| bo.bus_id.clone())
                    {
                        let _ = self.load_snapshot_bus_override_into_form(snapshot_id, &next_bus);
                    } else {
                        self.snapshot_form.bus_id.clear();
                        self.clear_snapshot_filter_draft();
                        self.clear_snapshot_send_draft();
                        self.snapshot_rtpc_draft = RtpcBindingEditorState::default();
                    }
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn remove_snapshot(&mut self, id: &str) {
        match self.core.remove_snapshot(id) {
            Ok(_) => {
                let removed_id = id.trim();
                if self.mixer_preview_snapshot_id.trim() == removed_id {
                    self.mixer_preview_snapshot_id.clear();
                }
                self.finish_mutation(format!("Removed snapshot '{id}'."));
                if self.snapshot_form.id.trim() == removed_id {
                    if let Some(first_snap) = self.snapshot.snapshots.first().map(|s| s.id.clone())
                    {
                        self.select_snapshot(&first_snap);
                    } else {
                        self.reset_snapshot_form();
                    }
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn reset_event_form(&mut self) {
        self.event_form = EventFormState::default();
        self.event_rename_input.clear();
    }

    fn clear_event_action_draft(&mut self) {
        self.event_form.selected_action_index = None;
        self.event_form.action_index = EVENT_ACTION_PLAY_INDEX;
        self.event_form.target.clear();
        self.event_form.allow_tail = false;
        self.event_form.fade_out.clear();
        self.event_form.snapshot_name.clear();
        self.event_form.modifier_id.clear();
        self.event_form.priority.clear();
        self.event_form.target_tags.clear();
        self.event_form.stop_active_voices_index = CANCEL_STOP_ACTIVE_UNSET_INDEX;
        self.event_form.delay.clear();
        self.event_form.probability.clear();
        self.event_form.tags.clear();
        self.event_form.rtpc_param.clear();
        self.event_form.rtpc_value.clear();
        self.event_form.condition_enabled = false;
        self.event_form.condition_param.clear();
        self.event_form.condition_operator_index = CONDITION_OP_EQ_INDEX;
        self.event_form.condition_value.clear();
        self.event_form.condition_hysteresis.clear();
    }

    pub fn set_event_action_type_index(&mut self, index: i32) {
        self.event_form.action_index =
            if (EVENT_ACTION_PLAY_INDEX..=EVENT_ACTION_SET_RTPC_INDEX).contains(&index) {
                index
            } else {
                EVENT_ACTION_PLAY_INDEX
            };
    }

    fn selected_event_action_view(&self) -> Option<&EventActionView> {
        let active_id = self.active_event_id()?;
        let idx = self.event_form.selected_action_index?;
        if !self.event_form.selected_event_id.is_empty()
            && self.event_form.selected_event_id != active_id
        {
            return None;
        }
        self.snapshot
            .events
            .iter()
            .find(|evt| evt.id == active_id)
            .and_then(|evt| evt.actions.get(idx))
    }

    pub fn selected_deferred_event_action_notice(&self) -> String {
        let Some(action) = self.selected_event_action_view() else {
            return String::new();
        };
        if is_supported_event_action_type(&action.action_type) {
            return String::new();
        }
        let target_note = if action.target.is_empty() {
            String::new()
        } else {
            format!(" targeting '{}'", action.target)
        };
        format!(
            "Read-only deferred M8 (Music) action '{}'{} — cannot be overwritten here; existing action is preserved unchanged unless removed or reordered.",
            action.action_type, target_note
        )
    }

    pub fn active_event_id(&self) -> Option<&str> {
        let trimmed = self.event_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.events.iter().any(|evt| evt.id == trimmed) {
            return Some(trimmed);
        }
        let selected = self.event_form.selected_event_id.trim();
        if !selected.is_empty() && self.snapshot.events.iter().any(|evt| evt.id == selected) {
            return Some(selected);
        }
        None
    }

    fn parse_event_action_input(&self) -> Result<EventActionInput, String> {
        let action_type = event_action_type_from_index(self.event_form.action_index)?;
        let delay = parse_optional_f64(&self.event_form.delay, "Action delay (ms)")?;
        let probability = parse_optional_f64(&self.event_form.probability, "Action probability")?;
        let tags =
            parse_comma_separated_list(&self.event_form.tags, "Action tags", "'ui' or 'ui, sfx'")?;
        let condition = if self.event_form.condition_enabled {
            let param = self.event_form.condition_param.trim().to_string();
            if param.is_empty() {
                return Err(
                    "Action condition Param ID is required when condition is enabled.".to_string(),
                );
            }
            let operator = condition_operator_from_index(self.event_form.condition_operator_index)?;
            let value =
                parse_required_f64(&self.event_form.condition_value, "Action condition value")?;
            let hysteresis = parse_optional_f64(
                &self.event_form.condition_hysteresis,
                "Action condition hysteresis",
            )?;
            Some(EventActionCondition::new(
                param, operator, value, hysteresis,
            ))
        } else {
            None
        };

        let mut input = EventActionInput {
            event_id: self.event_form.id.clone(),
            action_type: action_type.to_string(),
            delay,
            probability,
            condition,
            tags,
            ..EventActionInput::default()
        };

        match action_type {
            "play" | "pause" | "resume" | "trigger_event" | "load_bank" | "unload_bank" => {
                input.target = self.event_form.target.clone();
            }
            "stop" => {
                input.target = self.event_form.target.clone();
                input.allow_tail = self.event_form.allow_tail;
                input.fade_out = parse_optional_f64(&self.event_form.fade_out, "Fade-out ms")?;
            }
            "set_mixer_state" => {
                input.snapshot_name = Some(self.event_form.snapshot_name.clone());
            }
            "add_mixer_modifier" => {
                input.snapshot_name = Some(self.event_form.snapshot_name.clone());
                input.modifier_id = Some(self.event_form.modifier_id.clone());
                input.priority =
                    parse_optional_f64(&self.event_form.priority, "Modifier priority")?;
            }
            "remove_mixer_modifier" => {
                input.modifier_id = Some(self.event_form.modifier_id.clone());
            }
            "cancel_pending" => {
                input.target_tags = parse_comma_separated_list(
                    &self.event_form.target_tags,
                    "Target tags",
                    "'intro' or 'intro, dialogue'",
                )?;
                input.stop_active_voices =
                    stop_active_voices_from_index(self.event_form.stop_active_voices_index)?;
            }
            "set_rtpc" => {
                let param = self.event_form.rtpc_param.trim().to_string();
                if param.is_empty() {
                    return Err("set_rtpc Param ID is required.".to_string());
                }
                let value = parse_required_f64(&self.event_form.rtpc_value, "set_rtpc value")?;
                input.param = Some(param);
                input.value = Some(value);
            }
            _ => unreachable!("event_action_type_from_index only returns the 12 supported types"),
        }

        Ok(input)
    }

    fn load_event_action_into_form(&mut self, event_id: &str, idx: usize) -> bool {
        let Some(act) = self
            .snapshot
            .events
            .iter()
            .find(|e| e.id == event_id)
            .and_then(|e| e.actions.get(idx))
            .cloned()
        else {
            return false;
        };

        self.event_form.id = event_id.to_string();
        self.event_form.selected_event_id = event_id.to_string();
        self.clear_event_action_draft();
        self.event_form.selected_action_index = Some(idx);

        self.event_form.delay = format_opt_f64(act.delay);
        self.event_form.probability = format_opt_f64(act.probability);
        self.event_form.tags = act.tags.join(", ");
        if let Some(ref cond) = act.condition {
            self.event_form.condition_enabled = true;
            self.event_form.condition_param = cond.param.clone();
            self.event_form.condition_operator_index = index_from_condition_operator(cond.operator);
            self.event_form.condition_value = cond.value.to_string();
            self.event_form.condition_hysteresis = format_opt_f64(cond.hysteresis);
        }

        if let Some(action_idx) = index_from_event_action_type(&act.action_type) {
            self.event_form.action_index = action_idx;
            match act.action_type.as_str() {
                "play" | "pause" | "resume" | "trigger_event" | "load_bank" | "unload_bank" => {
                    self.event_form.target = act.target;
                }
                "stop" => {
                    self.event_form.target = act.target;
                    self.event_form.allow_tail = act.allow_tail.unwrap_or(false);
                    self.event_form.fade_out = format_opt_f64(act.fade_out);
                }
                "set_mixer_state" => {
                    self.event_form.snapshot_name = act.snapshot_name.unwrap_or_default();
                }
                "add_mixer_modifier" => {
                    self.event_form.snapshot_name = act.snapshot_name.unwrap_or_default();
                    self.event_form.modifier_id = act.modifier_id.unwrap_or_default();
                    self.event_form.priority = format_opt_f64(act.priority);
                }
                "remove_mixer_modifier" => {
                    self.event_form.modifier_id = act.modifier_id.unwrap_or_default();
                }
                "cancel_pending" => {
                    self.event_form.target_tags = act.target_tags.join(", ");
                    self.event_form.stop_active_voices_index =
                        index_from_stop_active_voices(act.stop_active_voices);
                }
                "set_rtpc" => {
                    self.event_form.rtpc_param = act.param.unwrap_or(act.target);
                    self.event_form.rtpc_value = format_opt_f64(act.value);
                }
                _ => {}
            }
        } else {
            self.event_form.action_index = EVENT_ACTION_PLAY_INDEX;
            self.event_form.target = event_action_display_target(&act);
        }
        true
    }

    pub fn save_event_action(&mut self) {
        let trimmed_id = self.event_form.id.trim().to_string();

        if let Some(idx) = self.event_form.selected_action_index
            && self.event_form.selected_event_id == trimmed_id
        {
            let existing_action = self
                .snapshot
                .events
                .iter()
                .find(|e| e.id == trimmed_id)
                .and_then(|e| e.actions.get(idx))
                .cloned();
            if let Some(ref existing) = existing_action
                && !is_supported_event_action_type(&existing.action_type)
            {
                self.set_error_banner(format!(
                    "Action #{} in event '{trimmed_id}' is deferred '{}', which is read-only; existing action was preserved unchanged.",
                    idx + 1,
                    existing.action_type
                ));
                return;
            }

            let input = match self.parse_event_action_input() {
                Ok(v) => v,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };

            match self.core.update_event_action_at(idx, input) {
                Ok(()) => {
                    self.finish_mutation(format!(
                        "Updated action #{} in event '{trimmed_id}'.",
                        idx + 1
                    ));
                    let _ = self.load_event_action_into_form(&trimmed_id, idx);
                }
                Err(err) => self.handle_operation_error(err),
            }
            return;
        }

        let single_existing_action = self
            .snapshot
            .events
            .iter()
            .find(|e| e.id == trimmed_id)
            .filter(|evt| evt.actions.len() == 1)
            .map(|evt| evt.actions[0].clone());
        if let Some(ref existing) = single_existing_action
            && !is_supported_event_action_type(&existing.action_type)
        {
            self.set_error_banner(format!(
                "Event '{trimmed_id}' contains deferred '{}' action, which is read-only and cannot be overwritten; existing action was preserved unchanged.",
                existing.action_type
            ));
            return;
        }

        let input = match self.parse_event_action_input() {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        match self.core.upsert_event_action(input) {
            Ok(()) => {
                self.event_form.id = trimmed_id.clone();
                self.event_form.selected_event_id = trimmed_id.clone();
                self.event_form.selected_action_index = Some(0);
                self.finish_mutation("Saved event action.");
                let _ = self.load_event_action_into_form(&trimmed_id, 0);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn add_event_action(&mut self) {
        let input = match self.parse_event_action_input() {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let trimmed_id = self.event_form.id.trim().to_string();
        match self.core.append_event_action(input) {
            Ok(new_idx) => {
                self.event_form.id = trimmed_id.clone();
                self.event_form.selected_event_id = trimmed_id.clone();
                self.event_form.selected_action_index = Some(new_idx);
                self.finish_mutation(format!(
                    "Added action #{} to event '{trimmed_id}'.",
                    new_idx + 1
                ));
                let _ = self.load_event_action_into_form(&trimmed_id, new_idx);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn select_event(&mut self, id: &str) {
        if let Some(evt) = self.snapshot.events.iter().find(|e| e.id == id) {
            self.event_rename_input.clear();
            let evt_id = evt.id.clone();
            let has_actions = !evt.actions.is_empty();
            self.event_form.id = evt_id.clone();
            self.event_form.selected_event_id = evt_id.clone();
            if has_actions {
                let _ = self.load_event_action_into_form(&evt_id, 0);
            } else {
                self.clear_event_action_draft();
            }
        }
    }

    pub fn select_event_action(&mut self, action_index: i32) {
        let Ok(idx) = usize::try_from(action_index) else {
            self.set_error_banner(format!(
                "Invalid event action index {action_index}: index must be non-negative."
            ));
            return;
        };
        let Some(event_id) = self.active_event_id().map(ToString::to_string) else {
            self.set_error_banner("Select or save an event before choosing an action.");
            return;
        };
        if self.load_event_action_into_form(&event_id, idx) {
            let action_type = self
                .snapshot
                .events
                .iter()
                .find(|e| e.id == event_id)
                .and_then(|e| e.actions.get(idx))
                .map_or_default(|a| a.action_type.as_str());
            if is_supported_event_action_type(action_type) {
                self.set_status_info(format!(
                    "Selected action #{} ({action_type}) in event '{event_id}' for editing.",
                    idx + 1
                ));
            } else {
                self.set_status_info(format!(
                    "Selected deferred {action_type} action #{} in event '{event_id}' (read-only).",
                    idx + 1
                ));
            }
        } else {
            self.set_error_banner(format!(
                "Action #{} was not found in event '{event_id}'.",
                idx + 1
            ));
        }
    }

    pub fn remove_event_action(&mut self, action_index: i32) {
        let Ok(idx) = usize::try_from(action_index) else {
            self.set_error_banner(format!(
                "Invalid event action index {action_index}: index must be non-negative."
            ));
            return;
        };
        let Some(event_id) = self.active_event_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing event before removing an action.");
            return;
        };
        match self.core.remove_event_action_at(&event_id, idx) {
            Ok(_) => {
                self.finish_mutation(format!(
                    "Removed action #{} from event '{event_id}'.",
                    idx + 1
                ));
                let remaining_len = self
                    .snapshot
                    .events
                    .iter()
                    .find(|e| e.id == event_id)
                    .map_or(0, |e| e.actions.len());
                self.event_form.id = event_id.clone();
                self.event_form.selected_event_id = event_id.clone();
                if remaining_len > 0 {
                    let next_idx = idx.min(remaining_len - 1);
                    let _ = self.load_event_action_into_form(&event_id, next_idx);
                } else {
                    self.clear_event_action_draft();
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn move_event_action_up(&mut self, action_index: i32) {
        self.move_event_action(action_index, true);
    }

    pub fn move_event_action_down(&mut self, action_index: i32) {
        self.move_event_action(action_index, false);
    }

    fn move_event_action(&mut self, action_index: i32, move_earlier: bool) {
        let Ok(idx) = usize::try_from(action_index) else {
            self.set_error_banner(format!(
                "Invalid event action index {action_index}: index must be non-negative."
            ));
            return;
        };
        let Some(event_id) = self.active_event_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing event before reordering actions.");
            return;
        };
        match self.core.move_event_action(&event_id, idx, move_earlier) {
            Ok(Some(new_idx)) => {
                self.event_form.id = event_id.clone();
                self.event_form.selected_event_id = event_id.clone();
                self.event_form.selected_action_index = Some(new_idx);
                self.finish_mutation(format!(
                    "Moved action #{} to #{} in event '{event_id}'.",
                    idx + 1,
                    new_idx + 1
                ));
                let _ = self.load_event_action_into_form(&event_id, new_idx);
            }
            Ok(None) => {
                let edge = if move_earlier { "first" } else { "last" };
                self.set_status_info(format!(
                    "Action #{} is already the {edge} action in event '{event_id}'.",
                    idx + 1
                ));
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn remove_event(&mut self, id: &str) {
        match self.core.remove_event(id) {
            Ok(_) => {
                let removed_id = id.trim();
                let should_reselect = self.event_form.selected_event_id == removed_id
                    || self.event_form.id.trim() == removed_id;
                self.finish_mutation(format!("Removed event '{id}'."));
                if should_reselect {
                    if let Some(first_evt) = self.snapshot.events.first().map(|e| e.id.clone()) {
                        self.select_event(&first_evt);
                    } else {
                        self.reset_event_form();
                    }
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn reset_rtpc_form(&mut self) {
        self.rtpc_form = RtpcParamFormState::default();
        self.rtpc_rename_input.clear();
    }

    pub fn save_rtpc_param(&mut self) {
        let default_value =
            match parse_optional_f64(&self.rtpc_form.default_value, "RTPC default value") {
                Ok(v) => v,
                Err(msg) => {
                    self.set_error_banner(msg);
                    return;
                }
            };
        let attack = match parse_optional_f64(&self.rtpc_form.attack, "RTPC attack (ms)") {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let release = match parse_optional_f64(&self.rtpc_form.release, "RTPC release (ms)") {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let trimmed_id = self.rtpc_form.id.trim().to_string();
        let input = RtpcParamUpsertInput {
            id: self.rtpc_form.id.clone(),
            default_value,
            attack,
            release,
        };
        match self.core.upsert_rtpc_param_from_input(input) {
            Ok(()) => {
                self.finish_mutation(format!("Saved RTPC parameter '{trimmed_id}'."));
                self.select_rtpc_param(&trimmed_id);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn select_rtpc_param(&mut self, id: &str) {
        if let Some(param) = self.snapshot.rtpc_params.iter().find(|p| p.id == id) {
            self.rtpc_rename_input.clear();
            self.rtpc_form.id = param.id.clone();
            self.rtpc_form.default_value = format_opt_f64(param.default_value);
            self.rtpc_form.attack = format_opt_f64(param.attack);
            self.rtpc_form.release = format_opt_f64(param.release);
        }
    }

    pub fn remove_rtpc_param(&mut self, id: &str) {
        match self.core.remove_rtpc_param(id) {
            Ok(_) => {
                let removed_id = id.trim();
                let should_reselect = self.rtpc_form.id.trim() == removed_id;
                self.finish_mutation(format!("Removed RTPC parameter '{id}'."));
                if should_reselect {
                    if let Some(first_id) = self.snapshot.rtpc_params.first().map(|p| p.id.clone())
                    {
                        self.select_rtpc_param(&first_id);
                    } else {
                        self.reset_rtpc_form();
                    }
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn save_asset(&mut self) {
        let cleaned = sanitize_path_input(&self.asset_form.source_path);
        self.asset_form.source_path = cleaned.clone();
        let input = WavAssetUpsertInput {
            stem: self.asset_form.stem.clone(),
            source_path: cleaned,
        };
        match self.core.upsert_wav_asset_from_input(input) {
            Ok(()) => self.finish_mutation("Saved WAV asset reference."),
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn select_asset(&mut self, stem: &str) {
        if let Some(asset) = self.snapshot.assets.iter().find(|a| a.stem == stem) {
            self.asset_form.stem = asset.stem.clone();
            self.asset_form.source_path = asset.source_path.clone();
        }
    }

    pub fn validate_asset(&mut self, stem: &str) {
        match self.core.validate_wav_asset(stem) {
            Ok(info) => {
                self.refresh_snapshot(
                    format!(
                        "WAV '{stem}' valid: {}ch, {} Hz, {}-bit PCM, {} frames ({:.6} MiB).",
                        info.channels,
                        info.sample_rate,
                        info.bits_per_sample,
                        info.sample_frames,
                        info.pcm_size_mib
                    ),
                    false,
                );
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn remove_asset(&mut self, stem: &str) {
        match self.core.remove_wav_asset(stem) {
            Ok(_) => self.finish_mutation(format!("Removed WAV asset '{stem}'.")),
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn batch_import_bus_id_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(&self.available_bus_ids(), &self.batch_import.bus_id, false)
    }

    pub fn pick_batch_import_bus_id(&mut self, selection: &str) {
        let bus_ids = self.available_bus_ids();
        self.batch_import.bus_id = decode_reference_picker_selection(selection, &bus_ids);
    }

    pub fn batch_import_bank_id_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(&self.available_bank_ids(), &self.batch_import.bank_id, true)
    }

    pub fn pick_batch_import_bank_id(&mut self, selection: &str) {
        let bank_ids = self.available_bank_ids();
        self.batch_import.bank_id = decode_reference_picker_selection(selection, &bank_ids);
    }

    pub fn complete_batch_wav_import(&mut self, result: MultiFileDialogResult) {
        let paths = match result {
            MultiFileDialogResult::Selected(paths) => paths,
            MultiFileDialogResult::Cancelled => {
                self.set_status_info("Batch WAV import cancelled.");
                return;
            }
            MultiFileDialogResult::Error(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        if paths.is_empty() {
            self.set_error_banner("No WAV files were selected.");
            return;
        }

        let auto_create_sounds = self.batch_import.auto_create_sounds;
        let target_bus = self.batch_import.bus_id.trim().to_string();
        let target_bank = optional_trimmed(&self.batch_import.bank_id);

        if auto_create_sounds {
            if target_bus.is_empty() || !self.snapshot.buses.iter().any(|b| b.id == target_bus) {
                self.set_error_banner(
                    "Select a valid target Bus ID before importing with Auto-create Leaf Sounds.",
                );
                return;
            }
            if let Some(ref bank_id) = target_bank
                && !self.snapshot.banks.iter().any(|b| b.id == *bank_id)
            {
                self.set_error_banner(format!(
                    "Target Bank ID '{bank_id}' does not exist; choose '(none)' or an existing bank."
                ));
                return;
            }
        }

        let mut seen_stems = BTreeSet::new();
        let mut imported_assets = 0usize;
        let mut created_sounds = 0usize;
        let mut last_imported_stem: Option<String> = None;
        let mut failures = Vec::new();

        for raw_path in paths {
            let stem = match derive_wav_batch_stem(&raw_path) {
                Ok(stem) => stem,
                Err(msg) => {
                    failures.push(msg);
                    continue;
                }
            };
            if !seen_stems.insert(stem.clone()) {
                failures.push(format!(
                    "Skipped '{raw_path}': duplicate derived stem '{stem}' in selection."
                ));
                continue;
            }

            let source_path = self.preferred_wav_input_for(&raw_path);
            let asset_input = WavAssetUpsertInput {
                stem: stem.clone(),
                source_path,
            };
            if let Err(err) = self.core.upsert_wav_asset_from_input(asset_input) {
                failures.push(format!("Asset '{stem}': {err}"));
                continue;
            }
            imported_assets += 1;
            last_imported_stem = Some(stem.clone());

            if auto_create_sounds {
                let sound_input = LeafSoundUpsertInput {
                    id: stem.clone(),
                    bus_id: target_bus.clone(),
                    asset_stem: Some(stem.clone()),
                    source_path: None,
                    bank_id: target_bank.clone(),
                    manifest_priority_high: false,
                    is_loop: false,
                    pitch_var: None,
                    volume_var: None,
                    random_offset: None,
                    voice_priority: None,
                    voice_virtualization: None,
                    chunk_is_looping: false,
                    ducking: None,
                    tail: None,
                    spatial: None,
                    has_panner: None,
                };
                match self.core.upsert_leaf_sound_from_input(sound_input) {
                    Ok(()) => created_sounds += 1,
                    Err(err) => failures.push(format!("Sound '{stem}': {err}")),
                }
            }
        }

        if imported_assets > 0 {
            self.sync_dirty_from_core();
            let mut summary = if auto_create_sounds {
                format!(
                    "Imported {imported_assets} WAV asset(s) ({created_sounds} leaf sound(s) created)."
                )
            } else {
                format!("Imported {imported_assets} WAV asset(s).")
            };
            let has_failures = !failures.is_empty();
            if has_failures {
                let _ = write!(
                    summary,
                    " {} skipped/failed: {}",
                    failures.len(),
                    failures[0]
                );
            }
            self.refresh_snapshot(summary, has_failures);
            if let Some(stem) = last_imported_stem {
                self.select_asset(&stem);
            }
        } else {
            self.set_error_banner(format!(
                "Batch WAV import failed ({} error(s)): {}",
                failures.len(),
                failures
                    .first()
                    .map_or("no valid WAV files", String::as_str)
            ));
        }
    }

    #[cfg(test)]
    pub fn batch_import_wavs_with_dialogs(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_dir = self.open_wav_initial_dir();
        let result = dialogs.pick_open_wav_files(initial_dir.as_deref());
        self.complete_batch_wav_import(result);
    }

    pub fn apply_export_settings(&mut self) {
        let mode = PackagingModeOption::from_index(self.packaging_mode_index);
        let export_output_dir = optional_trimmed(&self.export_output_dir_input);
        let mut parse_errors = Vec::new();

        let ram_quota_mb = match parse_optional_f64(&self.ram_quota_mb_input, "RAM quota (MiB)") {
            Ok(v) => v,
            Err(msg) => {
                parse_errors.push(invalid_export_diagnostic(
                    "export_settings.ram_quota_mb",
                    msg,
                ));
                None
            }
        };
        let global_voice_limit =
            match parse_optional_u32(&self.global_voice_limit_input, "Global voice limit") {
                Ok(v) => v,
                Err(msg) => {
                    parse_errors.push(invalid_export_diagnostic(
                        "export_settings.global_voice_limit",
                        msg,
                    ));
                    None
                }
            };
        let seed = match parse_optional_u64(&self.seed_input, "PRNG seed") {
            Ok(v) => v,
            Err(msg) => {
                parse_errors.push(invalid_export_diagnostic("export_settings.seed", msg));
                None
            }
        };

        if let Some(first) = parse_errors.first() {
            let banner = if parse_errors.len() == 1 {
                first.message.clone()
            } else {
                format!(
                    "Invalid export settings ({} errors); see Diagnostics.",
                    parse_errors.len()
                )
            };
            self.diagnostics = parse_errors;
            self.set_error_banner(banner);
            return;
        }

        let update = ExportConfigUpdate {
            packaging_mode: mode,
            asset_base_url: self.asset_base_url_input.clone(),
            emit_bank_id: self.emit_bank_id,
            emit_cli_handoff: self.emit_cli_handoff,
            emit_registry_augmentation: self.emit_registry_augmentation,
            export_output_dir,
            ram_quota_mb,
            global_voice_limit,
            seed,
        };
        match self.core.update_export_config(update) {
            Ok(()) => {
                self.ram_quota_mb_input = format_opt_f64(ram_quota_mb);
                self.global_voice_limit_input = format_opt_display(global_voice_limit);
                self.seed_input = format_opt_display(seed);
                self.sync_dirty_from_core();
                self.refresh_snapshot("Updated export packaging settings.", false);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn apply_sequencer_config(&mut self) {
        let target = match sequencer_ppqn_from_index(self.sequencer_ppqn_index) {
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        match target {
            None => {
                if self.snapshot.sequencer.is_none() {
                    self.set_status_info("Sequencer PPQN is already unset (default 960).");
                    return;
                }
                match self.core.clear_sequencer_config() {
                    Ok(()) => {
                        self.finish_mutation("Cleared sequencer PPQN (using Console default 960).");
                    }
                    Err(err) => self.handle_operation_error(err),
                }
            }
            Some(ppqn) => {
                if self.snapshot.sequencer.map(|s| s.ppqn) == Some(ppqn) {
                    self.set_status_info(format!("Sequencer PPQN is already {}.", ppqn.as_u16()));
                    return;
                }
                match self.core.set_sequencer_config(SequencerConfig::new(ppqn)) {
                    Ok(()) => {
                        self.finish_mutation(format!("Set sequencer PPQN to {}.", ppqn.as_u16()));
                    }
                    Err(err) => self.handle_operation_error(err),
                }
            }
        }
    }

    pub fn clear_sequencer_config(&mut self) {
        self.sequencer_ppqn_index = SEQUENCER_PPQN_UNSET_INDEX;
        self.apply_sequencer_config();
    }

    pub fn export_output_folder_initial_dir(&self) -> Option<std::path::PathBuf> {
        dialogs::resolve_folder_initial_dir(&self.export_output_dir_input, self.project_dir())
    }

    pub fn apply_selected_export_output_folder(&mut self, result: FolderDialogResult) {
        let chosen = match result {
            FolderDialogResult::Selected(path) => path,
            FolderDialogResult::Cancelled => {
                self.set_status_info("Export folder selection cancelled.");
                return;
            }
            FolderDialogResult::Error(msg) => {
                self.diagnostics =
                    vec![invalid_export_diagnostic("export_output_dir", msg.clone())];
                self.set_error_banner(msg);
                return;
            }
        };

        let cleaned = match dialogs::validate_selected_folder(&chosen) {
            Ok(path) => path,
            Err(msg) => {
                self.diagnostics =
                    vec![invalid_export_diagnostic("export_output_dir", msg.clone())];
                self.set_error_banner(msg);
                return;
            }
        };

        let configured = self.snapshot.summary.export_output_dir.clone();
        let effective_path = if dialogs::paths_refer_to_same_dir(&cleaned, &configured) {
            configured
        } else {
            cleaned
        };

        let previous_input = self.export_output_dir_input.clone();
        let was_dirty = self.has_unsaved_changes;
        self.export_output_dir_input = effective_path.clone();
        self.apply_export_settings();

        if self.status_is_error {
            self.export_output_dir_input = previous_input;
            self.has_unsaved_changes = was_dirty;
        } else if !was_dirty && !self.has_unsaved_changes {
            self.set_status_info(format!(
                "Export destination unchanged ('{effective_path}')."
            ));
        } else {
            self.set_status_info(format!("Selected export destination '{effective_path}'."));
        }
    }

    #[cfg(test)]
    pub fn browse_export_output_dir(&mut self, dialogs: &dyn DesktopDialogs) {
        let initial_dir = self.export_output_folder_initial_dir();
        let result = dialogs.pick_export_output_folder(initial_dir.as_deref());
        self.apply_selected_export_output_folder(result);
    }

    pub fn run_preflight(&mut self) {
        match self.core.preflight_diagnostics_view() {
            Ok(diags) => {
                let err_count = diags.iter().filter(|d| d.severity == "error").count();
                let warn_count = diags.iter().filter(|d| d.severity == "warning").count();
                self.diagnostics = diags;
                if !self.diagnostics.is_empty() {
                    self.diagnostics_dock_expanded = true;
                }
                if let Ok(snap) = self.core.project_snapshot_view() {
                    self.snapshot = snap;
                }
                if err_count == 0 {
                    self.status_banner =
                        format!("Preflight passed with 0 errors and {warn_count} warning(s).");
                    self.status_is_error = false;
                } else {
                    self.status_banner = format!(
                        "Preflight found {err_count} error(s) and {warn_count} warning(s)."
                    );
                    self.status_is_error = true;
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn plan_export(&mut self) {
        self.export_output_dir_input = sanitize_path_input(&self.export_output_dir_input);
        self.apply_export_settings();
        if self.status_is_error {
            return;
        }
        let dest = self.export_output_dir_input.clone();
        if dest.is_empty() {
            self.set_error_banner("Specify an export destination directory before planning.");
            return;
        }
        match self.core.plan_wav_package_preview(&dest) {
            Ok(preview) => {
                self.export_preview_title = format!(
                    "Dry-Run Export Plan ({}) -> {} (no files written)",
                    preview.packaging_mode.label(),
                    preview.output_dir
                );
                let mut lines = Vec::new();
                if let Some(note) = self.runtime_scalar_omission_note() {
                    lines.push(note);
                }
                lines.extend(preview.notes.iter().cloned());
                for file in &preview.planned_files {
                    lines.push(format!("[FILE] {file}"));
                }
                for asset in &preview.assets {
                    lines.push(format!(
                        "[WAV] {} -> {} | {} | manifest={}",
                        asset.sound_id,
                        asset.export_asset_path,
                        asset.pcm_mib_display,
                        asset.manifest_entry
                    ));
                }
                self.export_preview_lines = lines;
                self.refresh_snapshot(
                    format!(
                        "Dry-run plan ready ({} file(s), {} WAV asset(s)); 0 files written.",
                        preview.planned_files.len(),
                        preview.assets.len()
                    ),
                    false,
                );
                if !preview.warnings.is_empty() {
                    self.diagnostics = preview.warnings;
                }
            }
            Err(err) => {
                self.export_preview_title =
                    "Dry-run plan blocked by validation diagnostics.".to_string();
                self.export_preview_lines.clear();
                self.handle_operation_error(err);
            }
        }
    }

    pub fn export_package(&mut self) {
        self.export_output_dir_input = sanitize_path_input(&self.export_output_dir_input);
        self.apply_export_settings();
        if self.status_is_error {
            return;
        }
        let dest = self.export_output_dir_input.clone();
        if dest.is_empty() {
            self.set_error_banner("Specify an export destination directory before exporting.");
            return;
        }

        // Run preflight automatically and fail cleanly on project diagnostics.
        if let Ok(diags) = self.core.preflight_diagnostics_view()
            && diags.iter().any(|d| d.severity == "error")
        {
            self.diagnostics = diags;
            self.set_error_banner("Export aborted: resolve preflight diagnostics first.");
            self.export_preview_title = "Export aborted due to preflight errors.".to_string();
            self.export_preview_lines.clear();
            return;
        }

        match self.core.export_wav_package_view(&dest) {
            Ok(outcome) => {
                self.export_preview_title = format!(
                    "Exported {} Package -> {}",
                    outcome.packaging_mode.label(),
                    outcome.output_dir
                );
                let mut lines = Vec::new();
                if let Some(note) = self.runtime_scalar_omission_note() {
                    lines.push(note);
                }
                lines.extend(outcome.notes.iter().cloned());
                for file in &outcome.written_files {
                    lines.push(format!("[WRITTEN] {file}"));
                }
                for wav in &outcome.copied_wavs {
                    lines.push(format!("[WAV COPIED] {wav}"));
                }
                self.export_preview_lines = lines;
                self.refresh_snapshot(
                    format!(
                        "Export succeeded to '{}': {} file(s), {} WAV(s).",
                        outcome.output_dir,
                        outcome.written_files.len(),
                        outcome.copied_wavs.len()
                    ),
                    false,
                );
                if !outcome.warnings.is_empty() {
                    self.diagnostics = outcome.warnings;
                }
            }
            Err(err) => {
                self.export_preview_title = "Package export failed.".to_string();
                self.export_preview_lines.clear();
                self.handle_operation_error(err);
            }
        }
    }

    pub fn set_bus_filter(&mut self, query: impl Into<String>) {
        self.bus_filter = query.into();
    }

    pub fn clear_bus_filter(&mut self) {
        self.bus_filter.clear();
    }

    pub fn set_sound_filter(&mut self, query: impl Into<String>) {
        self.sound_filter = query.into();
    }

    pub fn clear_sound_filter(&mut self) {
        self.sound_filter.clear();
    }

    pub fn set_bank_filter(&mut self, query: impl Into<String>) {
        self.bank_filter = query.into();
    }

    pub fn clear_bank_filter(&mut self) {
        self.bank_filter.clear();
    }

    pub fn set_snapshot_filter(&mut self, query: impl Into<String>) {
        self.snapshot_filter = query.into();
    }

    pub fn clear_snapshot_filter(&mut self) {
        self.snapshot_filter.clear();
    }

    pub fn set_event_filter(&mut self, query: impl Into<String>) {
        self.event_filter = query.into();
    }

    pub fn clear_event_filter(&mut self) {
        self.event_filter.clear();
    }

    pub fn set_rtpc_filter(&mut self, query: impl Into<String>) {
        self.rtpc_filter = query.into();
    }

    pub fn clear_rtpc_filter(&mut self) {
        self.rtpc_filter.clear();
    }

    pub fn set_asset_filter(&mut self, query: impl Into<String>) {
        self.asset_filter = query.into();
    }

    pub fn clear_asset_filter(&mut self) {
        self.asset_filter.clear();
    }

    pub fn clear_all_filters(&mut self) {
        self.bus_filter.clear();
        self.sound_filter.clear();
        self.bank_filter.clear();
        self.snapshot_filter.clear();
        self.event_filter.clear();
        self.rtpc_filter.clear();
        self.asset_filter.clear();
        self.explorer_filter.clear();
    }

    pub fn set_explorer_filter(&mut self, query: impl Into<String>) {
        self.explorer_filter = query.into();
    }

    pub fn clear_explorer_filter(&mut self) {
        self.explorer_filter.clear();
    }

    pub fn toggle_diagnostics_dock(&mut self) {
        self.diagnostics_dock_expanded = !self.diagnostics_dock_expanded;
    }

    #[cfg(test)]
    pub fn set_diagnostics_dock_expanded(&mut self, expanded: bool) {
        self.diagnostics_dock_expanded = expanded;
    }

    pub fn toggle_explorer_section(&mut self, tab: i32) {
        match tab {
            TAB_BUSES => self.explorer_buses_expanded = !self.explorer_buses_expanded,
            TAB_SOUNDS => self.explorer_sounds_expanded = !self.explorer_sounds_expanded,
            TAB_BANKS => self.explorer_banks_expanded = !self.explorer_banks_expanded,
            TAB_SNAPSHOTS => self.explorer_snapshots_expanded = !self.explorer_snapshots_expanded,
            TAB_EVENTS => self.explorer_events_expanded = !self.explorer_events_expanded,
            TAB_RTPC => self.explorer_rtpc_expanded = !self.explorer_rtpc_expanded,
            TAB_ASSETS => self.explorer_assets_expanded = !self.explorer_assets_expanded,
            _ => {}
        }
    }

    #[cfg(test)]
    pub fn set_explorer_section_expanded(&mut self, tab: i32, expanded: bool) {
        match tab {
            TAB_BUSES => self.explorer_buses_expanded = expanded,
            TAB_SOUNDS => self.explorer_sounds_expanded = expanded,
            TAB_BANKS => self.explorer_banks_expanded = expanded,
            TAB_SNAPSHOTS => self.explorer_snapshots_expanded = expanded,
            TAB_EVENTS => self.explorer_events_expanded = expanded,
            TAB_RTPC => self.explorer_rtpc_expanded = expanded,
            TAB_ASSETS => self.explorer_assets_expanded = expanded,
            _ => {}
        }
    }

    pub fn reset_bank_form(&mut self) {
        self.bank_form = BankFormState::default();
        self.bank_rename_input.clear();
    }

    pub fn reset_asset_form(&mut self) {
        self.asset_form = AssetFormState::default();
    }

    pub fn start_new_bus(&mut self) {
        self.active_tab = TAB_BUSES;
        self.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
        self.explorer_buses_expanded = true;
        self.bus_rename_input.clear();
        self.bus_form = BusFormState {
            id: String::new(),
            gain: "1.0".to_string(),
            send_gain: "0.5".to_string(),
            ..BusFormState::default()
        };
        self.bus_rtpc_draft = RtpcBindingEditorState::default();
        self.set_status_info("Ready to author a new bus.");
    }

    pub fn start_new_sound(&mut self) {
        self.active_tab = TAB_SOUNDS;
        self.explorer_sounds_expanded = true;
        self.reset_sound_form();
        self.set_status_info("Ready to author a new sound.");
    }

    pub fn start_new_bank(&mut self) {
        self.active_tab = TAB_BANKS;
        self.explorer_banks_expanded = true;
        self.reset_bank_form();
        self.set_status_info("Ready to author a new bank.");
    }

    pub fn start_new_snapshot(&mut self) {
        self.active_tab = TAB_SNAPSHOTS;
        self.explorer_snapshots_expanded = true;
        self.reset_snapshot_form();
        self.set_status_info("Ready to author a new snapshot.");
    }

    pub fn start_new_event(&mut self) {
        self.active_tab = TAB_EVENTS;
        self.explorer_events_expanded = true;
        self.reset_event_form();
        self.set_status_info("Ready to author a new event.");
    }

    pub fn start_new_rtpc_param(&mut self) {
        self.active_tab = TAB_RTPC;
        self.explorer_rtpc_expanded = true;
        self.reset_rtpc_form();
        self.set_status_info("Ready to declare a new global RTPC parameter.");
    }

    pub fn start_new_asset(&mut self) {
        self.active_tab = TAB_ASSETS;
        self.explorer_assets_expanded = true;
        self.reset_asset_form();
        self.set_status_info("Ready to register a new WAV asset reference.");
    }

    pub fn start_new_entity(&mut self, tab: i32) {
        match tab {
            TAB_BUSES => self.start_new_bus(),
            TAB_SOUNDS => self.start_new_sound(),
            TAB_BANKS => self.start_new_bank(),
            TAB_SNAPSHOTS => self.start_new_snapshot(),
            TAB_EVENTS => self.start_new_event(),
            TAB_RTPC => self.start_new_rtpc_param(),
            TAB_ASSETS => self.start_new_asset(),
            TAB_EXPORT => self.active_tab = TAB_EXPORT,
            _ => {}
        }
    }

    pub fn explorer_select_bus(&mut self, id: &str) {
        self.active_tab = TAB_BUSES;
        self.explorer_buses_expanded = true;
        if let Some(bus) = self.snapshot.buses.iter().find(|b| b.id == id) {
            let needle = self.bus_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_bus_filter(bus, &needle) {
                self.bus_filter.clear();
            }
            self.select_bus(id);
            self.set_status_info(format!("Selected bus '{id}'."));
        }
    }

    pub fn explorer_select_sound(&mut self, id: &str) {
        self.active_tab = TAB_SOUNDS;
        self.explorer_sounds_expanded = true;
        if let Some(sound) = self.snapshot.sounds.iter().find(|s| s.id == id) {
            let needle = self.sound_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_sound_filter(sound, &needle) {
                self.sound_filter.clear();
            }
            self.select_sound(id);
            self.set_status_info(format!("Selected sound '{id}'."));
        }
    }

    pub fn explorer_select_bank(&mut self, id: &str) {
        self.active_tab = TAB_BANKS;
        self.explorer_banks_expanded = true;
        if let Some(bank) = self.snapshot.banks.iter().find(|b| b.id == id) {
            let needle = self.bank_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_bank_filter(bank, &needle) {
                self.bank_filter.clear();
            }
            self.select_bank(id);
            self.set_status_info(format!("Selected bank '{id}'."));
        }
    }

    pub fn explorer_select_snapshot(&mut self, id: &str) {
        self.active_tab = TAB_SNAPSHOTS;
        self.explorer_snapshots_expanded = true;
        if let Some(snap) = self.snapshot.snapshots.iter().find(|s| s.id == id) {
            let needle = self.snapshot_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_snapshot_filter(snap, &needle) {
                self.snapshot_filter.clear();
            }
            self.select_snapshot(id);
            self.set_status_info(format!("Selected snapshot '{id}'."));
        }
    }

    pub fn explorer_select_event(&mut self, id: &str) {
        self.active_tab = TAB_EVENTS;
        self.explorer_events_expanded = true;
        if let Some(evt) = self.snapshot.events.iter().find(|e| e.id == id) {
            let needle = self.event_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_event_filter(evt, &needle) {
                self.event_filter.clear();
            }
            self.select_event(id);
            self.set_status_info(format!("Selected event '{id}'."));
        }
    }

    pub fn explorer_select_rtpc_param(&mut self, id: &str) {
        self.active_tab = TAB_RTPC;
        self.explorer_rtpc_expanded = true;
        if let Some(param) = self.snapshot.rtpc_params.iter().find(|p| p.id == id) {
            let needle = self.rtpc_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_rtpc_filter(param, &needle) {
                self.rtpc_filter.clear();
            }
            self.select_rtpc_param(id);
            self.set_status_info(format!("Selected RTPC parameter '{id}'."));
        }
    }

    pub fn explorer_select_asset(&mut self, stem: &str) {
        self.active_tab = TAB_ASSETS;
        self.explorer_assets_expanded = true;
        if let Some(asset) = self.snapshot.assets.iter().find(|a| a.stem == stem) {
            let needle = self.asset_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_asset_filter(asset, &needle) {
                self.asset_filter.clear();
            }
            self.select_asset(stem);
            self.set_status_info(format!("Selected WAV asset '{stem}'."));
        }
    }

    pub fn selected_explorer_entity_id(&self) -> Option<String> {
        match self.active_tab {
            TAB_BUSES => {
                let id = self.bus_form.id.trim();
                self.snapshot
                    .buses
                    .iter()
                    .find(|b| b.id == id)
                    .map(|b| b.id.clone())
            }
            TAB_SOUNDS => {
                let id = self.sound_form.id.trim();
                self.snapshot
                    .sounds
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.id.clone())
            }
            TAB_BANKS => {
                let id = self.bank_form.id.trim();
                self.snapshot
                    .banks
                    .iter()
                    .find(|b| b.id == id)
                    .map(|b| b.id.clone())
            }
            TAB_SNAPSHOTS => self.active_snapshot_id().map(ToString::to_string),
            TAB_EVENTS => self.active_event_id().map(ToString::to_string),
            TAB_RTPC => self.active_rtpc_id().map(ToString::to_string),
            TAB_ASSETS => {
                let stem = self.asset_form.stem.trim();
                self.snapshot
                    .assets
                    .iter()
                    .find(|a| a.stem == stem)
                    .map(|a| a.stem.clone())
            }
            _ => None,
        }
    }

    pub fn explorer_buses(&self) -> Vec<&BusView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.buses.iter().collect();
        }
        self.snapshot
            .buses
            .iter()
            .filter(|bus| matches_bus_filter(bus, &needle))
            .collect()
    }

    pub fn explorer_sounds(&self) -> Vec<&SoundView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.sounds.iter().collect();
        }
        self.snapshot
            .sounds
            .iter()
            .filter(|sound| matches_sound_filter(sound, &needle))
            .collect()
    }

    pub fn explorer_banks(&self) -> Vec<&BankView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.banks.iter().collect();
        }
        self.snapshot
            .banks
            .iter()
            .filter(|bank| matches_bank_filter(bank, &needle))
            .collect()
    }

    pub fn explorer_snapshots(&self) -> Vec<&SnapshotView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.snapshots.iter().collect();
        }
        self.snapshot
            .snapshots
            .iter()
            .filter(|snap| matches_snapshot_filter(snap, &needle))
            .collect()
    }

    pub fn explorer_events(&self) -> Vec<&EventView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.events.iter().collect();
        }
        self.snapshot
            .events
            .iter()
            .filter(|evt| matches_event_filter(evt, &needle))
            .collect()
    }

    pub fn explorer_rtpc_params(&self) -> Vec<&RtpcParamView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.rtpc_params.iter().collect();
        }
        self.snapshot
            .rtpc_params
            .iter()
            .filter(|param| matches_rtpc_filter(param, &needle))
            .collect()
    }

    pub fn explorer_assets(&self) -> Vec<&AssetPreviewView> {
        let needle = self.explorer_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.assets.iter().collect();
        }
        self.snapshot
            .assets
            .iter()
            .filter(|asset| matches_asset_filter(asset, &needle))
            .collect()
    }

    pub fn filtered_buses(&self) -> Vec<&BusView> {
        let needle = self.bus_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.buses.iter().collect();
        }
        self.snapshot
            .buses
            .iter()
            .filter(|bus| matches_bus_filter(bus, &needle))
            .collect()
    }

    pub fn filtered_sounds(&self) -> Vec<&SoundView> {
        let needle = self.sound_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.sounds.iter().collect();
        }
        self.snapshot
            .sounds
            .iter()
            .filter(|sound| matches_sound_filter(sound, &needle))
            .collect()
    }

    pub fn filtered_banks(&self) -> Vec<&BankView> {
        let needle = self.bank_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.banks.iter().collect();
        }
        self.snapshot
            .banks
            .iter()
            .filter(|bank| matches_bank_filter(bank, &needle))
            .collect()
    }

    pub fn filtered_snapshots(&self) -> Vec<&SnapshotView> {
        let needle = self.snapshot_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.snapshots.iter().collect();
        }
        self.snapshot
            .snapshots
            .iter()
            .filter(|snap| matches_snapshot_filter(snap, &needle))
            .collect()
    }

    pub fn filtered_events(&self) -> Vec<&EventView> {
        let needle = self.event_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.events.iter().collect();
        }
        self.snapshot
            .events
            .iter()
            .filter(|evt| matches_event_filter(evt, &needle))
            .collect()
    }

    pub fn filtered_rtpc_params(&self) -> Vec<&RtpcParamView> {
        let needle = self.rtpc_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.rtpc_params.iter().collect();
        }
        self.snapshot
            .rtpc_params
            .iter()
            .filter(|param| matches_rtpc_filter(param, &needle))
            .collect()
    }

    pub fn filtered_assets(&self) -> Vec<&AssetPreviewView> {
        let needle = self.asset_filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.snapshot.assets.iter().collect();
        }
        self.snapshot
            .assets
            .iter()
            .filter(|asset| matches_asset_filter(asset, &needle))
            .collect()
    }

    pub fn navigate_to_diagnostic(&mut self, index: usize) {
        let Some(diag) = self.diagnostics.get(index).cloned() else {
            self.set_status_info(format!(
                "Diagnostic #{index} is no longer active; run Preflight to refresh."
            ));
            return;
        };

        let entity_type = diag.entity_type.trim().to_ascii_lowercase();
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();

        let explorer_needle = self.explorer_filter.trim().to_lowercase();

        match entity_type.as_str() {
            "bus" => {
                self.active_tab = TAB_BUSES;
                self.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
                self.explorer_buses_expanded = true;
                if let Some(bus) = self.snapshot.buses.iter().find(|b| b.id == entity_id) {
                    let needle = self.bus_filter.trim().to_lowercase();
                    if !needle.is_empty() && !matches_bus_filter(bus, &needle) {
                        self.bus_filter.clear();
                    }
                    if !explorer_needle.is_empty() && !matches_bus_filter(bus, &explorer_needle) {
                        self.explorer_filter.clear();
                    }
                    self.select_bus(entity_id);
                    if let Some(target) = parse_rtpc_target_from_field_path(field_path) {
                        self.select_rtpc_target(RtpcEditorContext::Bus, target);
                        self.set_status_info(format!(
                            "Jumped to bus '{entity_id}' rtpc.{} ({}).",
                            target.as_str(),
                            diag.code
                        ));
                    } else {
                        self.set_status_info(format!(
                            "Jumped to bus '{entity_id}' ({}).",
                            diag.code
                        ));
                    }
                } else {
                    self.set_status_info(format!(
                        "Switched to Buses tab; bus '{entity_id}' is not in the current project ({}).",
                        diag.code
                    ));
                }
            }
            "sound" => {
                self.active_tab = TAB_SOUNDS;
                self.explorer_sounds_expanded = true;
                if let Some(sound) = self.snapshot.sounds.iter().find(|s| s.id == entity_id) {
                    let needle = self.sound_filter.trim().to_lowercase();
                    if !needle.is_empty() && !matches_sound_filter(sound, &needle) {
                        self.sound_filter.clear();
                    }
                    if !explorer_needle.is_empty() && !matches_sound_filter(sound, &explorer_needle)
                    {
                        self.explorer_filter.clear();
                    }
                    self.select_sound(entity_id);
                    if let Some(region_id) =
                        parse_smart_loop_region_from_field_path(field_path, entity_id)
                        && self.load_smart_loop_region_draft(&region_id)
                    {
                        self.set_status_info(format!(
                            "Jumped to SmartLoop '{entity_id}' region '{region_id}' ({}).",
                            diag.code
                        ));
                    } else if let Some(magnet_idx) =
                        parse_smart_loop_magnet_index_from_field_path(field_path, entity_id)
                        && self.load_smart_loop_magnet_draft(magnet_idx)
                    {
                        self.set_status_info(format!(
                            "Jumped to SmartLoop '{entity_id}' magnet #{} ({}).",
                            magnet_idx + 1,
                            diag.code
                        ));
                    } else if field_path.contains(".scatterer.sync.") {
                        self.set_status_info(format!(
                            "Jumped to Scatterer '{entity_id}' musical sync ({}).",
                            diag.code
                        ));
                    } else if let Some(target) = parse_rtpc_target_from_field_path(field_path) {
                        self.select_rtpc_target(RtpcEditorContext::Sound, target);
                        self.set_status_info(format!(
                            "Jumped to sound '{entity_id}' rtpc.{} ({}).",
                            target.as_str(),
                            diag.code
                        ));
                    } else {
                        self.set_status_info(format!(
                            "Jumped to sound '{entity_id}' ({}).",
                            diag.code
                        ));
                    }
                } else {
                    self.set_status_info(format!(
                        "Switched to Sounds tab; sound '{entity_id}' is not in the current project ({}).",
                        diag.code
                    ));
                }
            }
            "bank" => {
                self.active_tab = TAB_BANKS;
                self.explorer_banks_expanded = true;
                if let Some(bank) = self.snapshot.banks.iter().find(|b| b.id == entity_id) {
                    let needle = self.bank_filter.trim().to_lowercase();
                    if !needle.is_empty() && !matches_bank_filter(bank, &needle) {
                        self.bank_filter.clear();
                    }
                    if !explorer_needle.is_empty() && !matches_bank_filter(bank, &explorer_needle) {
                        self.explorer_filter.clear();
                    }
                    self.select_bank(entity_id);
                    self.set_status_info(format!("Jumped to bank '{entity_id}' ({}).", diag.code));
                } else {
                    self.set_status_info(format!(
                        "Switched to Banks tab; bank '{entity_id}' is not in the current project ({}).",
                        diag.code
                    ));
                }
            }
            "snapshot" => {
                self.active_tab = TAB_SNAPSHOTS;
                self.explorer_snapshots_expanded = true;
                let snap_match = self
                    .snapshot
                    .snapshots
                    .iter()
                    .find(|s| s.id == entity_id)
                    .cloned();
                if let Some(snap) = snap_match {
                    let needle = self.snapshot_filter.trim().to_lowercase();
                    if !needle.is_empty() && !matches_snapshot_filter(&snap, &needle) {
                        self.snapshot_filter.clear();
                    }
                    if !explorer_needle.is_empty()
                        && !matches_snapshot_filter(&snap, &explorer_needle)
                    {
                        self.explorer_filter.clear();
                    }
                    if let Some((bus_id, maybe_send_target)) =
                        parse_snapshot_bus_and_send_from_field_path(field_path, entity_id, &snap)
                        && self.load_snapshot_bus_override_into_form(entity_id, &bus_id)
                    {
                        if let Some(send_target) = maybe_send_target.as_deref()
                            && let Some(send_ov) = self
                                .existing_snapshot_bus_override(entity_id, &bus_id)
                                .and_then(|bo| bo.sends.iter().find(|(t, _)| t == send_target))
                                .map(|(_, s)| *s)
                        {
                            self.populate_snapshot_send_draft(send_target, send_ov);
                            self.set_status_info(format!(
                                "Jumped to snapshot '{entity_id}' bus override '{bus_id}' -> '{send_target}' ({}).",
                                diag.code
                            ));
                        } else if let Some(target) = parse_rtpc_target_from_field_path(field_path) {
                            self.select_rtpc_target(RtpcEditorContext::SnapshotBus, target);
                            self.set_status_info(format!(
                                "Jumped to snapshot '{entity_id}' bus override '{bus_id}' rtpc.{} ({}).",
                                target.as_str(),
                                diag.code
                            ));
                        } else {
                            self.set_status_info(format!(
                                "Jumped to snapshot '{entity_id}' bus override '{bus_id}' ({}).",
                                diag.code
                            ));
                        }
                    } else {
                        self.select_snapshot(entity_id);
                        self.set_status_info(format!(
                            "Jumped to snapshot '{entity_id}' ({}).",
                            diag.code
                        ));
                    }
                } else {
                    self.set_status_info(format!(
                        "Switched to Snapshots tab; snapshot '{entity_id}' is not in the current project ({}).",
                        diag.code
                    ));
                }
            }
            "event" => {
                self.active_tab = TAB_EVENTS;
                self.explorer_events_expanded = true;
                if let Some(evt) = self.snapshot.events.iter().find(|e| e.id == entity_id) {
                    let needle = self.event_filter.trim().to_lowercase();
                    if !needle.is_empty() && !matches_event_filter(evt, &needle) {
                        self.event_filter.clear();
                    }
                    if !explorer_needle.is_empty() && !matches_event_filter(evt, &explorer_needle) {
                        self.explorer_filter.clear();
                    }
                    if let Some(action_idx) =
                        parse_event_action_index_from_field_path(field_path, entity_id)
                        && self.load_event_action_into_form(entity_id, action_idx)
                    {
                        self.set_status_info(format!(
                            "Jumped to event '{entity_id}' action #{} ({}).",
                            action_idx + 1,
                            diag.code
                        ));
                    } else {
                        self.select_event(entity_id);
                        self.set_status_info(format!(
                            "Jumped to event '{entity_id}' ({}).",
                            diag.code
                        ));
                    }
                } else {
                    self.set_status_info(format!(
                        "Switched to Events tab; event '{entity_id}' is not in the current project ({}).",
                        diag.code
                    ));
                }
            }
            "asset" | "wav_asset" | "alias" => {
                self.active_tab = TAB_ASSETS;
                self.explorer_assets_expanded = true;
                let asset_match = self
                    .snapshot
                    .assets
                    .iter()
                    .find(|a| a.stem == entity_id)
                    .or_else(|| {
                        self.snapshot
                            .assets
                            .iter()
                            .find(|a| a.sound_id == entity_id)
                    })
                    .cloned();
                if let Some(asset) = asset_match {
                    let needle = self.asset_filter.trim().to_lowercase();
                    if !needle.is_empty() && !matches_asset_filter(&asset, &needle) {
                        self.asset_filter.clear();
                    }
                    if !explorer_needle.is_empty()
                        && !matches_asset_filter(&asset, &explorer_needle)
                    {
                        self.explorer_filter.clear();
                    }
                    self.select_asset(&asset.stem);
                    self.set_status_info(format!(
                        "Jumped to WAV asset '{}' ({}).",
                        asset.stem, diag.code
                    ));
                } else {
                    self.set_status_info(format!(
                        "Switched to Assets tab; asset '{entity_id}' is not in the current project ({}).",
                        diag.code
                    ));
                }
            }
            "rtpc_param" => {
                self.active_tab = TAB_RTPC;
                self.explorer_rtpc_expanded = true;
                if let Some(param) = self.snapshot.rtpc_params.iter().find(|p| p.id == entity_id) {
                    let needle = self.rtpc_filter.trim().to_lowercase();
                    if !needle.is_empty() && !matches_rtpc_filter(param, &needle) {
                        self.rtpc_filter.clear();
                    }
                    if !explorer_needle.is_empty() && !matches_rtpc_filter(param, &explorer_needle)
                    {
                        self.explorer_filter.clear();
                    }
                    self.select_rtpc_param(entity_id);
                    self.set_status_info(format!(
                        "Jumped to RTPC parameter '{entity_id}' ({}).",
                        diag.code
                    ));
                } else if entity_id.is_empty() {
                    self.set_status_info(format!(
                        "Switched to RTPC Params tab for diagnostic '{}' ({field_path}).",
                        diag.code
                    ));
                } else {
                    self.set_status_info(format!(
                        "Switched to RTPC Params tab; parameter '{entity_id}' is not in the current project ({}).",
                        diag.code
                    ));
                }
            }
            _ => {
                self.active_tab = TAB_EXPORT;
                if field_path.starts_with("sequencer") {
                    self.set_status_info(format!(
                        "Jumped to Project & Export sequencer settings ({field_path}) ({}).",
                        diag.code
                    ));
                } else if field_path.is_empty() {
                    self.set_status_info(format!(
                        "Switched to Export tab for diagnostic '{}'.",
                        diag.code
                    ));
                } else {
                    self.set_status_info(format!(
                        "Switched to Export tab for diagnostic '{}' ({field_path}).",
                        diag.code
                    ));
                }
            }
        }
    }

    fn refresh_snapshot(&mut self, banner: impl Into<String>, is_error: bool) {
        if let Ok(snap) = self.core.project_snapshot_view() {
            self.diagnostics = snap.diagnostics.clone();
            self.snapshot = snap;
        }
        self.status_banner = banner.into();
        self.status_is_error = is_error;
    }

    fn sync_forms_from_snapshot(&mut self) {
        let s = &self.snapshot.summary;
        if !s.project_file_path.is_empty() {
            self.project_path_input = s.project_file_path.clone();
        }
        self.project_name_input = s.project_name.clone();
        self.target_console_version_input = s.target_console_version.clone();
        self.target_console_commit_input = s.target_console_commit.clone();
        self.source_wav_dir_input = s.source_wav_dir.clone();
        if !s.export_output_dir.is_empty() {
            self.export_output_dir_input = s.export_output_dir.clone();
        }
        self.packaging_mode_index = s.packaging_mode.to_index();
        self.asset_base_url_input = s.asset_base_url.clone();
        self.emit_cli_handoff = s.emit_cli_handoff;
        self.emit_bank_id = s.emit_bank_id;
        self.emit_registry_augmentation = s.emit_registry_augmentation;
        self.ram_quota_mb_input = format_opt_f64(s.ram_quota_mb);
        self.global_voice_limit_input = format_opt_display(s.global_voice_limit);
        self.seed_input = format_opt_display(s.seed);
        self.sequencer_ppqn_index = index_from_sequencer_config(self.snapshot.sequencer);

        if let Some(first_bus) = self.snapshot.buses.first().map(|b| b.id.clone()) {
            self.select_bus(&first_bus);
        } else {
            self.reset_bus_form();
        }
        if let Some(first_sound) = self.snapshot.sounds.first().map(|s| s.id.clone()) {
            self.select_sound(&first_sound);
        } else {
            self.reset_sound_form();
        }
        if let Some(first_bank) = self.snapshot.banks.first().map(|b| b.id.clone()) {
            self.select_bank(&first_bank);
        }
        if let Some(first_snap) = self.snapshot.snapshots.first().map(|s| s.id.clone()) {
            self.select_snapshot(&first_snap);
        } else {
            self.reset_snapshot_form();
        }
        if let Some(first_evt) = self.snapshot.events.first().map(|e| e.id.clone()) {
            self.select_event(&first_evt);
        } else {
            self.reset_event_form();
        }
        if let Some(first_rtpc) = self.snapshot.rtpc_params.first().map(|p| p.id.clone()) {
            self.select_rtpc_param(&first_rtpc);
        } else {
            self.reset_rtpc_form();
        }
        if let Some(first_asset) = self.snapshot.assets.first().map(|a| a.stem.clone()) {
            self.select_asset(&first_asset);
        }

        let current_batch_bus = self.batch_import.bus_id.trim();
        if current_batch_bus.is_empty()
            || !self
                .snapshot
                .buses
                .iter()
                .any(|b| b.id == current_batch_bus)
        {
            self.batch_import.bus_id = if self.snapshot.buses.iter().any(|b| b.id == "master") {
                "master".to_string()
            } else {
                self.snapshot
                    .buses
                    .first()
                    .map_or_else(|| "master".to_string(), |b| b.id.clone())
            };
        }
        let current_batch_bank = self.batch_import.bank_id.trim();
        if !current_batch_bank.is_empty()
            && !self
                .snapshot
                .banks
                .iter()
                .any(|b| b.id == current_batch_bank)
        {
            self.batch_import.bank_id.clear();
        }
    }

    fn reconcile_forms_after_history_change(&mut self) {
        let s = &self.snapshot.summary;
        if !s.project_file_path.is_empty() {
            self.project_path_input = s.project_file_path.clone();
        }
        self.project_name_input = s.project_name.clone();
        self.target_console_version_input = s.target_console_version.clone();
        self.target_console_commit_input = s.target_console_commit.clone();
        self.source_wav_dir_input = s.source_wav_dir.clone();
        self.export_output_dir_input = if s.export_output_dir.is_empty() {
            "export_out".to_string()
        } else {
            s.export_output_dir.clone()
        };
        self.packaging_mode_index = s.packaging_mode.to_index();
        self.asset_base_url_input = s.asset_base_url.clone();
        self.emit_cli_handoff = s.emit_cli_handoff;
        self.emit_bank_id = s.emit_bank_id;
        self.emit_registry_augmentation = s.emit_registry_augmentation;
        self.ram_quota_mb_input = format_opt_f64(s.ram_quota_mb);
        self.global_voice_limit_input = format_opt_display(s.global_voice_limit);
        self.seed_input = format_opt_display(s.seed);
        self.sequencer_ppqn_index = index_from_sequencer_config(self.snapshot.sequencer);

        let prev_bus_rtpc_target = rtpc_target_from_index(self.bus_rtpc_draft.target_index);
        let prev_snap_rtpc_target = rtpc_target_from_index(self.snapshot_rtpc_draft.target_index);
        let prev_sound_rtpc_target = rtpc_target_from_index(self.sound_rtpc_draft.target_index);
        let prev_sl_region = self.sound_form.smart_loop_selected_region_id.clone();

        let prev_bus_id = self.bus_form.id.trim().to_string();
        if !prev_bus_id.is_empty() && self.snapshot.buses.iter().any(|b| b.id == prev_bus_id) {
            self.select_bus(&prev_bus_id);
        } else if let Some(first_bus) = self.snapshot.buses.first().map(|b| b.id.clone()) {
            self.select_bus(&first_bus);
        } else {
            self.reset_bus_form();
        }

        let prev_sound_id = self.sound_form.id.trim().to_string();
        if !prev_sound_id.is_empty() && self.snapshot.sounds.iter().any(|s| s.id == prev_sound_id) {
            self.select_sound(&prev_sound_id);
            if let Some(reg_id) = prev_sl_region {
                let _ = self.load_smart_loop_region_draft(&reg_id);
            }
        } else if let Some(first_sound) = self.snapshot.sounds.first().map(|s| s.id.clone()) {
            self.select_sound(&first_sound);
        } else {
            self.reset_sound_form();
        }

        let prev_bank_id = self.bank_form.id.trim().to_string();
        if !prev_bank_id.is_empty() && self.snapshot.banks.iter().any(|b| b.id == prev_bank_id) {
            self.select_bank(&prev_bank_id);
        } else if let Some(first_bank) = self.snapshot.banks.first().map(|b| b.id.clone()) {
            self.select_bank(&first_bank);
        } else {
            self.bank_form = BankFormState {
                id: "core".to_string(),
                sounds: String::new(),
            };
        }

        let prev_snap_id = self.snapshot_form.id.trim().to_string();
        let prev_snap_bus_id = self.snapshot_form.bus_id.trim().to_string();
        let prev_send_target = self.snapshot_form.send_target.trim().to_string();
        if !prev_snap_id.is_empty() && self.snapshot.snapshots.iter().any(|s| s.id == prev_snap_id)
        {
            if !prev_snap_bus_id.is_empty()
                && self.load_snapshot_bus_override_into_form(&prev_snap_id, &prev_snap_bus_id)
            {
                if !prev_send_target.is_empty()
                    && let Some(send_ov) = self
                        .existing_snapshot_bus_override(&prev_snap_id, &prev_snap_bus_id)
                        .and_then(|bo| bo.sends.iter().find(|(t, _)| t == &prev_send_target))
                        .map(|(_, s)| *s)
                {
                    self.populate_snapshot_send_draft(&prev_send_target, send_ov);
                }
            } else {
                self.select_snapshot(&prev_snap_id);
            }
        } else if let Some(first_snap) = self.snapshot.snapshots.first().map(|s| s.id.clone()) {
            self.select_snapshot(&first_snap);
        } else {
            self.reset_snapshot_form();
        }
        if !self.mixer_preview_snapshot_id.is_empty()
            && !self
                .snapshot
                .snapshots
                .iter()
                .any(|s| s.id == self.mixer_preview_snapshot_id)
        {
            self.mixer_preview_snapshot_id.clear();
        }

        let prev_event_id = self.event_form.id.trim().to_string();
        let prev_action_idx = self.event_form.selected_action_index;
        if !prev_event_id.is_empty() && self.snapshot.events.iter().any(|e| e.id == prev_event_id) {
            if !prev_action_idx
                .is_some_and(|idx| self.load_event_action_into_form(&prev_event_id, idx))
            {
                self.select_event(&prev_event_id);
            }
        } else if let Some(first_evt) = self.snapshot.events.first().map(|e| e.id.clone()) {
            self.select_event(&first_evt);
        } else {
            self.reset_event_form();
        }

        let prev_rtpc_id = self.rtpc_form.id.trim().to_string();
        if !prev_rtpc_id.is_empty()
            && self
                .snapshot
                .rtpc_params
                .iter()
                .any(|p| p.id == prev_rtpc_id)
        {
            self.select_rtpc_param(&prev_rtpc_id);
        } else if let Some(first_rtpc) = self.snapshot.rtpc_params.first().map(|p| p.id.clone()) {
            self.select_rtpc_param(&first_rtpc);
        } else {
            self.reset_rtpc_form();
        }

        let prev_asset_stem = self.asset_form.stem.trim().to_string();
        if !prev_asset_stem.is_empty()
            && self
                .snapshot
                .assets
                .iter()
                .any(|a| a.stem == prev_asset_stem)
        {
            self.select_asset(&prev_asset_stem);
        } else if let Some(first_asset) = self.snapshot.assets.first().map(|a| a.stem.clone()) {
            self.select_asset(&first_asset);
        } else {
            self.asset_form = AssetFormState::default();
        }
        self.sync_rtpc_draft_for_context(RtpcEditorContext::Bus, prev_bus_rtpc_target);
        self.sync_rtpc_draft_for_context(RtpcEditorContext::SnapshotBus, prev_snap_rtpc_target);
        self.sync_rtpc_draft_for_context(RtpcEditorContext::Sound, prev_sound_rtpc_target);
        self.clear_rename_inputs();
    }

    fn clear_rename_inputs(&mut self) {
        self.bus_rename_input.clear();
        self.sound_rename_input.clear();
        self.sound_form.smart_loop_region_rename_input.clear();
        self.bank_rename_input.clear();
        self.snapshot_rename_input.clear();
        self.event_rename_input.clear();
        self.rtpc_rename_input.clear();
    }

    pub fn active_bus_id(&self) -> Option<&str> {
        let trimmed = self.bus_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.buses.iter().any(|b| b.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    pub fn active_sound_id(&self) -> Option<&str> {
        let trimmed = self.sound_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.sounds.iter().any(|s| s.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    pub fn active_bank_id(&self) -> Option<&str> {
        let trimmed = self.bank_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.banks.iter().any(|b| b.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    pub fn active_rtpc_id(&self) -> Option<&str> {
        let trimmed = self.rtpc_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.rtpc_params.iter().any(|p| p.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    fn selected_existing_event_id(&self) -> Option<&str> {
        let trimmed = self.event_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.events.iter().any(|e| e.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    pub fn available_bus_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.snapshot.buses.iter().map(|b| b.id.clone()).collect();
        ids.sort();
        ids
    }

    pub fn available_sound_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.snapshot.sounds.iter().map(|s| s.id.clone()).collect();
        ids.sort();
        ids
    }

    pub fn available_leaf_sound_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .snapshot
            .sounds
            .iter()
            .filter(|s| s.kind == SoundKind::Leaf)
            .map(|s| s.id.clone())
            .collect();
        ids.sort();
        ids
    }

    pub fn available_smart_loop_sound_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .snapshot
            .sounds
            .iter()
            .filter(|s| s.kind == SoundKind::SmartLoop)
            .map(|s| s.id.clone())
            .collect();
        ids.sort();
        ids
    }

    pub fn available_bank_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.snapshot.banks.iter().map(|b| b.id.clone()).collect();
        ids.sort();
        ids
    }

    pub fn available_snapshot_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .snapshot
            .snapshots
            .iter()
            .map(|s| s.id.clone())
            .collect();
        ids.sort();
        ids
    }

    pub fn available_event_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.snapshot.events.iter().map(|e| e.id.clone()).collect();
        ids.sort();
        ids
    }

    pub fn available_rtpc_param_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .snapshot
            .rtpc_params
            .iter()
            .map(|p| p.id.clone())
            .collect();
        ids.sort();
        ids
    }

    fn reload_snapshot_form_selection(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        send_target: &str,
    ) {
        if !bus_id.is_empty() && self.load_snapshot_bus_override_into_form(snapshot_id, bus_id) {
            if !send_target.is_empty()
                && let Some(send_ov) = self
                    .existing_snapshot_bus_override(snapshot_id, bus_id)
                    .and_then(|bo| bo.sends.iter().find(|(t, _)| t == send_target))
                    .map(|(_, s)| *s)
            {
                self.populate_snapshot_send_draft(send_target, send_ov);
            }
        } else {
            self.select_snapshot(snapshot_id);
            if !bus_id.is_empty() && self.snapshot.buses.iter().any(|b| b.id == bus_id) {
                self.snapshot_form.bus_id = bus_id.to_string();
            }
        }
    }

    fn reload_selected_event_after_cross_rename(&mut self) {
        let Some(event_id) = self.selected_existing_event_id().map(ToString::to_string) else {
            return;
        };
        let action_idx = self.event_form.selected_action_index;
        if !action_idx.is_some_and(|idx| self.load_event_action_into_form(&event_id, idx)) {
            self.select_event(&event_id);
        }
    }

    fn follow_rename_history(&mut self, label: &str, is_undo: bool) {
        if let Some((sound_id, old_region_id, new_region_id)) =
            parse_smart_loop_region_rename_history_label(label)
        {
            let (from, to) = if is_undo {
                (new_region_id, old_region_id)
            } else {
                (old_region_id, new_region_id)
            };
            if self.sound_form.id.trim() == sound_id
                && self.sound_form.smart_loop_selected_region_id.as_deref() == Some(from)
            {
                self.sound_form.smart_loop_selected_region_id = Some(to.to_string());
            }
            return;
        }
        let Some((kind, old_id, new_id)) = parse_rename_history_label(label) else {
            return;
        };
        let (from, to) = if is_undo {
            (new_id, old_id)
        } else {
            (old_id, new_id)
        };
        match kind {
            "bus" => {
                if self.bus_form.id.trim() == from {
                    self.bus_form.id = to.to_string();
                }
                if self.snapshot_form.bus_id.trim() == from {
                    self.snapshot_form.bus_id = to.to_string();
                }
                if self.snapshot_form.send_target.trim() == from {
                    self.snapshot_form.send_target = to.to_string();
                }
                if self.batch_import.bus_id.trim() == from {
                    self.batch_import.bus_id = to.to_string();
                }
            }
            "sound" => {
                if self.sound_form.id.trim() == from {
                    self.sound_form.id = to.to_string();
                }
                if self.sound_form.scatterer_sync_reference_track_id.trim() == from {
                    self.sound_form.scatterer_sync_reference_track_id = to.to_string();
                }
            }
            "bank" => {
                if self.bank_form.id.trim() == from {
                    self.bank_form.id = to.to_string();
                }
                if self.batch_import.bank_id.trim() == from {
                    self.batch_import.bank_id = to.to_string();
                }
            }
            "snapshot" => {
                if self.snapshot_form.id.trim() == from {
                    self.snapshot_form.id = to.to_string();
                }
                if self.mixer_preview_snapshot_id.trim() == from {
                    self.mixer_preview_snapshot_id = to.to_string();
                }
            }
            "event" => {
                if self.event_form.id.trim() == from {
                    self.event_form.id = to.to_string();
                }
                if self.event_form.selected_event_id.trim() == from {
                    self.event_form.selected_event_id = to.to_string();
                }
            }
            "RTPC param" => {
                if self.rtpc_form.id.trim() == from {
                    self.rtpc_form.id = to.to_string();
                }
                if self.sound_form.switch_group.trim() == from {
                    self.sound_form.switch_group = to.to_string();
                }
                if self.sound_form.smart_loop_magnet_cond_param_draft.trim() == from {
                    self.sound_form.smart_loop_magnet_cond_param_draft = to.to_string();
                }
                if self.event_form.rtpc_param.trim() == from {
                    self.event_form.rtpc_param = to.to_string();
                }
                if self.event_form.condition_param.trim() == from {
                    self.event_form.condition_param = to.to_string();
                }
            }
            _ => {}
        }
    }

    pub fn rename_selected_bus(&mut self, new_id: &str) {
        let Some(old_id) = self.active_bus_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing bus before renaming.");
            return;
        };
        match self.core.rename_bus(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Bus ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_bus_rtpc_target = rtpc_target_from_index(self.bus_rtpc_draft.target_index);
                let prev_snap_rtpc_target =
                    rtpc_target_from_index(self.snapshot_rtpc_draft.target_index);
                let prev_sound_rtpc_target =
                    rtpc_target_from_index(self.sound_rtpc_draft.target_index);
                let prev_sound_id = self.active_sound_id().map(ToString::to_string);
                let prev_snap_id = self.active_snapshot_id().map(ToString::to_string);
                let prev_snap_bus_id = self.snapshot_form.bus_id.trim().to_string();
                let prev_snap_send_target = self.snapshot_form.send_target.trim().to_string();

                self.finish_mutation(format_rename_banner("bus", &outcome));

                if let Some(bus) = self.snapshot.buses.iter().find(|b| b.id == outcome.new_id) {
                    let tab_needle = self.bus_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_bus_filter(bus, &tab_needle) {
                        self.bus_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty() && !matches_bus_filter(bus, &explorer_needle) {
                        self.explorer_filter.clear();
                    }
                }

                self.select_bus(&outcome.new_id);
                if let Some(sid) = prev_sound_id {
                    self.select_sound(&sid);
                } else if self.sound_form.bus_id.trim() == old_id {
                    self.sound_form.bus_id = outcome.new_id.clone();
                }

                let remapped_snap_bus = if prev_snap_bus_id == old_id {
                    outcome.new_id.as_str()
                } else {
                    prev_snap_bus_id.as_str()
                };
                let remapped_snap_send = if prev_snap_send_target == old_id {
                    outcome.new_id.as_str()
                } else {
                    prev_snap_send_target.as_str()
                };
                if let Some(snap_id) = prev_snap_id {
                    self.reload_snapshot_form_selection(
                        &snap_id,
                        remapped_snap_bus,
                        remapped_snap_send,
                    );
                } else {
                    if prev_snap_bus_id == old_id {
                        self.snapshot_form.bus_id = outcome.new_id.clone();
                    }
                    if prev_snap_send_target == old_id {
                        self.snapshot_form.send_target = outcome.new_id.clone();
                    }
                }
                if self.batch_import.bus_id.trim() == old_id {
                    self.batch_import.bus_id = outcome.new_id.clone();
                }
                for draft in [
                    &mut self.bus_rtpc_draft,
                    &mut self.snapshot_rtpc_draft,
                    &mut self.sound_rtpc_draft,
                ] {
                    if draft.send_target_bus.trim() == old_id {
                        draft.send_target_bus = outcome.new_id.clone();
                    }
                }
                self.sync_rtpc_draft_for_context(RtpcEditorContext::Bus, prev_bus_rtpc_target);
                self.sync_rtpc_draft_for_context(
                    RtpcEditorContext::SnapshotBus,
                    prev_snap_rtpc_target,
                );
                self.sync_rtpc_draft_for_context(RtpcEditorContext::Sound, prev_sound_rtpc_target);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn rename_selected_sound(&mut self, new_id: &str) {
        let Some(old_id) = self.active_sound_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing sound before renaming.");
            return;
        };
        match self.core.rename_sound(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Sound ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_bank_id = self.active_bank_id().map(ToString::to_string);

                self.finish_mutation(format_rename_banner("sound", &outcome));

                if let Some(sound) = self.snapshot.sounds.iter().find(|s| s.id == outcome.new_id) {
                    let tab_needle = self.sound_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_sound_filter(sound, &tab_needle) {
                        self.sound_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty() && !matches_sound_filter(sound, &explorer_needle)
                    {
                        self.explorer_filter.clear();
                    }
                }

                self.select_sound(&outcome.new_id);
                if let Some(bank_id) = prev_bank_id {
                    self.select_bank(&bank_id);
                }
                self.reload_selected_event_after_cross_rename();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn rename_selected_bank(&mut self, new_id: &str) {
        let Some(old_id) = self.active_bank_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing bank before renaming.");
            return;
        };
        match self.core.rename_bank(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Bank ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_sound_id = self.active_sound_id().map(ToString::to_string);

                self.finish_mutation(format_rename_banner("bank", &outcome));

                if let Some(bank) = self.snapshot.banks.iter().find(|b| b.id == outcome.new_id) {
                    let tab_needle = self.bank_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_bank_filter(bank, &tab_needle) {
                        self.bank_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty() && !matches_bank_filter(bank, &explorer_needle) {
                        self.explorer_filter.clear();
                    }
                }

                self.select_bank(&outcome.new_id);
                if let Some(sid) = prev_sound_id {
                    self.select_sound(&sid);
                } else if self.sound_form.bank_id.trim() == old_id {
                    self.sound_form.bank_id = outcome.new_id.clone();
                }
                if self.batch_import.bank_id.trim() == old_id {
                    self.batch_import.bank_id = outcome.new_id;
                }
                self.reload_selected_event_after_cross_rename();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn rename_selected_snapshot(&mut self, new_id: &str) {
        let Some(old_id) = self.active_snapshot_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing snapshot before renaming.");
            return;
        };
        match self.core.rename_snapshot(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Snapshot ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_bus_id = self.snapshot_form.bus_id.trim().to_string();
                let prev_send_target = self.snapshot_form.send_target.trim().to_string();

                self.finish_mutation(format_rename_banner("snapshot", &outcome));

                if self.mixer_preview_snapshot_id.trim() == old_id {
                    self.mixer_preview_snapshot_id = outcome.new_id.clone();
                }

                if let Some(snap) = self
                    .snapshot
                    .snapshots
                    .iter()
                    .find(|s| s.id == outcome.new_id)
                {
                    let tab_needle = self.snapshot_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_snapshot_filter(snap, &tab_needle) {
                        self.snapshot_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty()
                        && !matches_snapshot_filter(snap, &explorer_needle)
                    {
                        self.explorer_filter.clear();
                    }
                }

                self.reload_snapshot_form_selection(
                    &outcome.new_id,
                    &prev_bus_id,
                    &prev_send_target,
                );
                self.snapshot_rename_input.clear();
                self.reload_selected_event_after_cross_rename();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn rename_selected_event(&mut self, new_id: &str) {
        let Some(old_id) = self.selected_existing_event_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing event before renaming.");
            return;
        };
        match self.core.rename_event(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "Event ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_action_idx = self.event_form.selected_action_index;

                self.finish_mutation(format_rename_banner("event", &outcome));

                if let Some(evt) = self.snapshot.events.iter().find(|e| e.id == outcome.new_id) {
                    let tab_needle = self.event_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_event_filter(evt, &tab_needle) {
                        self.event_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty() && !matches_event_filter(evt, &explorer_needle) {
                        self.explorer_filter.clear();
                    }
                }

                if !prev_action_idx
                    .is_some_and(|idx| self.load_event_action_into_form(&outcome.new_id, idx))
                {
                    self.select_event(&outcome.new_id);
                }
                self.event_rename_input.clear();
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn rename_selected_rtpc(&mut self, new_id: &str) {
        let Some(old_id) = self.active_rtpc_id().map(ToString::to_string) else {
            self.set_error_banner("Select an existing RTPC parameter before renaming.");
            return;
        };
        match self.core.rename_rtpc(&old_id, new_id) {
            Ok(outcome) if !outcome.changed => {
                self.set_status_info(format!(
                    "RTPC parameter ID is already '{}' (no changes made).",
                    outcome.old_id
                ));
            }
            Ok(outcome) => {
                let prev_bus_rtpc_target = rtpc_target_from_index(self.bus_rtpc_draft.target_index);
                let prev_snap_rtpc_target =
                    rtpc_target_from_index(self.snapshot_rtpc_draft.target_index);
                let prev_sound_rtpc_target =
                    rtpc_target_from_index(self.sound_rtpc_draft.target_index);
                let prev_sound_id = self.active_sound_id().map(ToString::to_string);

                self.finish_mutation(format_rename_banner("RTPC param", &outcome));

                if let Some(param) = self
                    .snapshot
                    .rtpc_params
                    .iter()
                    .find(|p| p.id == outcome.new_id)
                {
                    let tab_needle = self.rtpc_filter.trim().to_lowercase();
                    if !tab_needle.is_empty() && !matches_rtpc_filter(param, &tab_needle) {
                        self.rtpc_filter.clear();
                    }
                    let explorer_needle = self.explorer_filter.trim().to_lowercase();
                    if !explorer_needle.is_empty() && !matches_rtpc_filter(param, &explorer_needle)
                    {
                        self.explorer_filter.clear();
                    }
                }

                self.select_rtpc_param(&outcome.new_id);
                if let Some(sid) = prev_sound_id {
                    self.select_sound(&sid);
                } else {
                    if self.sound_form.switch_group.trim() == old_id {
                        self.sound_form.switch_group = outcome.new_id.clone();
                    }
                    if self.sound_form.smart_loop_magnet_cond_param_draft.trim() == old_id {
                        self.sound_form.smart_loop_magnet_cond_param_draft = outcome.new_id.clone();
                    }
                    for magnet in &mut self.sound_form.smart_loop_magnets {
                        if magnet.condition.param.trim() == old_id {
                            magnet.condition.param = outcome.new_id.clone();
                        }
                    }
                }

                if self.selected_existing_event_id().is_some() {
                    self.reload_selected_event_after_cross_rename();
                } else {
                    if self.event_form.rtpc_param.trim() == old_id {
                        self.event_form.rtpc_param = outcome.new_id.clone();
                    }
                    if self.event_form.condition_param.trim() == old_id {
                        self.event_form.condition_param = outcome.new_id.clone();
                    }
                }
                for draft in [
                    &mut self.bus_rtpc_draft,
                    &mut self.snapshot_rtpc_draft,
                    &mut self.sound_rtpc_draft,
                ] {
                    if draft.game_param.trim() == old_id {
                        draft.game_param = outcome.new_id.clone();
                    }
                }
                self.sync_rtpc_draft_for_context(RtpcEditorContext::Bus, prev_bus_rtpc_target);
                self.sync_rtpc_draft_for_context(
                    RtpcEditorContext::SnapshotBus,
                    prev_snap_rtpc_target,
                );
                self.sync_rtpc_draft_for_context(RtpcEditorContext::Sound, prev_sound_rtpc_target);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn bus_send_target_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(&self.available_bus_ids(), &self.bus_form.send_target, true)
    }

    pub fn pick_bus_send_target(&mut self, selection: &str) {
        let bus_ids = self.available_bus_ids();
        self.bus_form.send_target = decode_reference_picker_selection(selection, &bus_ids);
    }

    pub fn sound_bus_id_picker(&self) -> ReferencePickerOptions {
        let optional = matches!(
            self.sound_form.kind_index,
            SOUND_KIND_CONTAINER_INDEX | SOUND_KIND_SWITCH_INDEX
        );
        build_reference_picker_options(&self.available_bus_ids(), &self.sound_form.bus_id, optional)
    }

    pub fn pick_sound_bus_id(&mut self, selection: &str) {
        let bus_ids = self.available_bus_ids();
        self.sound_form.bus_id = decode_reference_picker_selection(selection, &bus_ids);
    }

    pub fn sound_bank_id_picker(&self) -> ReferencePickerOptions {
        let optional = self.sound_form.kind_index != SOUND_KIND_LAYERED_INDEX;
        build_reference_picker_options(
            &self.available_bank_ids(),
            &self.sound_form.bank_id,
            optional,
        )
    }

    pub fn pick_sound_bank_id(&mut self, selection: &str) {
        let bank_ids = self.available_bank_ids();
        self.sound_form.bank_id = decode_reference_picker_selection(selection, &bank_ids);
    }

    pub fn sound_tail_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(&self.available_sound_ids(), &self.sound_form.tail, true)
    }

    pub fn pick_sound_tail(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.sound_form.tail = decode_reference_picker_selection(selection, &sound_ids);
    }

    pub fn container_source_id_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_sound_ids(),
            &self.sound_form.container_source_id_draft,
            false,
        )
    }

    pub fn pick_container_source_id(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.sound_form.container_source_id_draft =
            decode_reference_picker_selection(selection, &sound_ids);
    }

    pub fn layered_layer_src_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_leaf_sound_ids(),
            &self.sound_form.layered_src_draft,
            false,
        )
    }

    pub fn pick_layered_layer_src(&mut self, selection: &str) {
        let leaf_ids = self.available_leaf_sound_ids();
        self.sound_form.layered_src_draft = decode_reference_picker_selection(selection, &leaf_ids);
    }

    pub fn switch_group_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.sound_form.switch_group,
            false,
        )
    }

    pub fn pick_switch_group(&mut self, selection: &str) {
        let rtpc_ids = self.available_rtpc_param_ids();
        self.sound_form.switch_group = decode_reference_picker_selection(selection, &rtpc_ids);
    }

    pub fn switch_default_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_sound_ids(),
            &self.sound_form.switch_default,
            true,
        )
    }

    pub fn pick_switch_default(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.sound_form.switch_default = decode_reference_picker_selection(selection, &sound_ids);
    }

    pub fn switch_entry_target_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_sound_ids(),
            &self.sound_form.switch_entry_target_draft,
            false,
        )
    }

    pub fn pick_switch_entry_target(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.sound_form.switch_entry_target_draft =
            decode_reference_picker_selection(selection, &sound_ids);
    }

    pub fn scatterer_source_id_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_sound_ids(),
            &self.sound_form.scatterer_source_id_draft,
            false,
        )
    }

    pub fn pick_scatterer_source_id(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.sound_form.scatterer_source_id_draft =
            decode_reference_picker_selection(selection, &sound_ids);
    }

    pub fn scatterer_sync_reference_track_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_smart_loop_sound_ids(),
            &self.sound_form.scatterer_sync_reference_track_id,
            false,
        )
    }

    pub fn pick_scatterer_sync_reference_track(&mut self, selection: &str) {
        let loop_ids = self.available_smart_loop_sound_ids();
        self.sound_form.scatterer_sync_reference_track_id =
            decode_reference_picker_selection(selection, &loop_ids);
    }

    pub fn smart_loop_magnet_region_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.smart_loop_region_ids(),
            &self.sound_form.smart_loop_magnet_region_draft,
            false,
        )
    }

    pub fn pick_smart_loop_magnet_region(&mut self, selection: &str) {
        let region_ids = self.smart_loop_region_ids();
        self.sound_form.smart_loop_magnet_region_draft =
            decode_reference_picker_selection(selection, &region_ids);
    }

    pub fn smart_loop_magnet_target_region_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.smart_loop_region_ids(),
            &self.sound_form.smart_loop_magnet_target_region_draft,
            false,
        )
    }

    pub fn pick_smart_loop_magnet_target_region(&mut self, selection: &str) {
        let region_ids = self.smart_loop_region_ids();
        self.sound_form.smart_loop_magnet_target_region_draft =
            decode_reference_picker_selection(selection, &region_ids);
    }

    pub fn smart_loop_magnet_transition_region_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.smart_loop_region_ids(),
            &self.sound_form.smart_loop_magnet_transition_region_draft,
            true,
        )
    }

    pub fn pick_smart_loop_magnet_transition_region(&mut self, selection: &str) {
        let region_ids = self.smart_loop_region_ids();
        self.sound_form.smart_loop_magnet_transition_region_draft =
            decode_reference_picker_selection(selection, &region_ids);
    }

    pub fn smart_loop_magnet_cond_param_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.sound_form.smart_loop_magnet_cond_param_draft,
            false,
        )
    }

    pub fn pick_smart_loop_magnet_cond_param(&mut self, selection: &str) {
        let rtpc_ids = self.available_rtpc_param_ids();
        self.sound_form.smart_loop_magnet_cond_param_draft =
            decode_reference_picker_selection(selection, &rtpc_ids);
    }

    pub fn snapshot_bus_id_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(&self.available_bus_ids(), &self.snapshot_form.bus_id, false)
    }

    pub fn pick_snapshot_bus_id(&mut self, selection: &str) {
        let bus_ids = self.available_bus_ids();
        let decoded = decode_reference_picker_selection(selection, &bus_ids);
        self.snapshot_form.bus_id = decoded.clone();
        if let Some(snap_id) = self.active_snapshot_id().map(ToString::to_string)
            && !decoded.is_empty()
        {
            self.select_snapshot_bus_override(&snap_id, &decoded);
        }
        self.sync_rtpc_draft_for_context(RtpcEditorContext::SnapshotBus, None);
    }

    pub fn snapshot_send_target_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_bus_ids(),
            &self.snapshot_form.send_target,
            true,
        )
    }

    pub fn pick_snapshot_send_target(&mut self, selection: &str) {
        let bus_ids = self.available_bus_ids();
        let decoded = decode_reference_picker_selection(selection, &bus_ids);
        self.snapshot_form.send_target = decoded.clone();
        if !decoded.is_empty()
            && let Some(snap_id) = self.active_snapshot_id().map(ToString::to_string)
        {
            let bus_id = self.snapshot_form.bus_id.trim().to_string();
            if self
                .existing_snapshot_bus_override(&snap_id, &bus_id)
                .is_some_and(|bo| bo.sends.iter().any(|(t, _)| t == &decoded))
            {
                self.select_snapshot_bus_send(&decoded);
            }
        }
    }

    fn event_target_available_ids(&self) -> Vec<String> {
        match self.event_form.action_index {
            EVENT_ACTION_PLAY_INDEX
            | EVENT_ACTION_STOP_INDEX
            | EVENT_ACTION_PAUSE_INDEX
            | EVENT_ACTION_RESUME_INDEX => self.available_sound_ids(),
            EVENT_ACTION_TRIGGER_EVENT_INDEX => self.available_event_ids(),
            EVENT_ACTION_LOAD_BANK_INDEX | EVENT_ACTION_UNLOAD_BANK_INDEX => {
                self.available_bank_ids()
            }
            _ => Vec::new(),
        }
    }

    pub fn event_target_picker(&self) -> ReferencePickerOptions {
        let available_ids = self.event_target_available_ids();
        build_reference_picker_options(&available_ids, &self.event_form.target, false)
    }

    pub fn pick_event_target(&mut self, selection: &str) {
        let available_ids = self.event_target_available_ids();
        self.event_form.target = decode_reference_picker_selection(selection, &available_ids);
    }

    pub fn event_snapshot_name_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_snapshot_ids(),
            &self.event_form.snapshot_name,
            false,
        )
    }

    pub fn pick_event_snapshot_name(&mut self, selection: &str) {
        let snapshot_ids = self.available_snapshot_ids();
        self.event_form.snapshot_name = decode_reference_picker_selection(selection, &snapshot_ids);
    }

    pub fn event_rtpc_param_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.event_form.rtpc_param,
            false,
        )
    }

    pub fn pick_event_rtpc_param(&mut self, selection: &str) {
        let rtpc_ids = self.available_rtpc_param_ids();
        self.event_form.rtpc_param = decode_reference_picker_selection(selection, &rtpc_ids);
    }

    pub fn event_condition_param_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.event_form.condition_param,
            false,
        )
    }

    pub fn pick_event_condition_param(&mut self, selection: &str) {
        let rtpc_ids = self.available_rtpc_param_ids();
        self.event_form.condition_param = decode_reference_picker_selection(selection, &rtpc_ids);
    }

    // ------------------------------------------------------------------
    // Inline RTPC Binding & Curve Editor (Milestone 7.3)
    // ------------------------------------------------------------------

    pub fn rtpc_draft(&self, ctx: RtpcEditorContext) -> &RtpcBindingEditorState {
        match ctx {
            RtpcEditorContext::Bus => &self.bus_rtpc_draft,
            RtpcEditorContext::SnapshotBus => &self.snapshot_rtpc_draft,
            RtpcEditorContext::Sound => &self.sound_rtpc_draft,
        }
    }

    pub fn rtpc_draft_mut(&mut self, ctx: RtpcEditorContext) -> &mut RtpcBindingEditorState {
        match ctx {
            RtpcEditorContext::Bus => &mut self.bus_rtpc_draft,
            RtpcEditorContext::SnapshotBus => &mut self.snapshot_rtpc_draft,
            RtpcEditorContext::Sound => &mut self.sound_rtpc_draft,
        }
    }

    fn active_rtpc_bindings(&self, ctx: RtpcEditorContext) -> Option<&RtpcBindings> {
        match ctx {
            RtpcEditorContext::Bus => {
                let bus_id = self.active_bus_id()?;
                self.snapshot
                    .buses
                    .iter()
                    .find(|b| b.id == bus_id)
                    .map(|b| &b.rtpc)
            }
            RtpcEditorContext::SnapshotBus => {
                let snap_id = self.active_snapshot_id()?;
                let bus_id = self.snapshot_form.bus_id.trim();
                self.existing_snapshot_bus_override(snap_id, bus_id)
                    .map(|bo| &bo.rtpc)
            }
            RtpcEditorContext::Sound => {
                let sound_id = self.active_sound_id()?;
                let sound = self.snapshot.sounds.iter().find(|s| s.id == sound_id)?;
                if matches!(
                    sound.kind,
                    SoundKind::Leaf
                        | SoundKind::Container
                        | SoundKind::Switch
                        | SoundKind::Scatterer
                ) {
                    Some(&sound.rtpc)
                } else {
                    None
                }
            }
        }
    }

    pub fn rtpc_section_meta(&self, ctx: RtpcEditorContext) -> RtpcSectionMetaView {
        let draft = self.rtpc_draft(ctx);
        let target = rtpc_target_from_index(draft.target_index).unwrap_or(RtpcTargetProperty::Gain);
        let curve_mode_index = draft.curve_mode_index;

        match ctx {
            RtpcEditorContext::Bus => {
                if self.active_bus_id().is_none() {
                    return RtpcSectionMetaView {
                        enabled: false,
                        guard_message: "Save this bus first to attach RTPC bindings.".to_string(),
                        context_note: String::new(),
                        context_note_is_warning: false,
                        binding_count: 0,
                        editing_existing: false,
                        target_quirk_hint: String::new(),
                        curve_mode_index,
                    };
                }
                let bindings = self.active_rtpc_bindings(ctx);
                let count = bindings.map_or(0, |b| b.len() as i32);
                let editing_existing = bindings.is_some_and(|b| b.contains_key(&target));
                RtpcSectionMetaView {
                    enabled: true,
                    guard_message: String::new(),
                    context_note: String::new(),
                    context_note_is_warning: false,
                    binding_count: count,
                    editing_existing,
                    target_quirk_hint: rtpc_target_quirk_hint(ctx, target).to_string(),
                    curve_mode_index,
                }
            }
            RtpcEditorContext::SnapshotBus => {
                if self.active_snapshot_id().is_none() {
                    return RtpcSectionMetaView {
                        enabled: false,
                        guard_message: "Save this snapshot first to attach RTPC bindings."
                            .to_string(),
                        context_note: String::new(),
                        context_note_is_warning: false,
                        binding_count: 0,
                        editing_existing: false,
                        target_quirk_hint: String::new(),
                        curve_mode_index,
                    };
                }
                let Some(bindings) = self.active_rtpc_bindings(ctx) else {
                    return RtpcSectionMetaView {
                        enabled: false,
                        guard_message: "Save this bus override first to attach RTPC bindings."
                            .to_string(),
                        context_note: String::new(),
                        context_note_is_warning: false,
                        binding_count: 0,
                        editing_existing: false,
                        target_quirk_hint: String::new(),
                        curve_mode_index,
                    };
                };
                RtpcSectionMetaView {
                    enabled: true,
                    guard_message: String::new(),
                    context_note: "Note: instant snapshot transitions (duration <= 0) skip bus RTPC binding at runtime.".to_string(),
                    context_note_is_warning: false,
                    binding_count: bindings.len() as i32,
                    editing_existing: bindings.contains_key(&target),
                    target_quirk_hint: rtpc_target_quirk_hint(ctx, target).to_string(),
                    curve_mode_index,
                }
            }
            RtpcEditorContext::Sound => {
                let active_kind = self.active_sound_kind();
                if active_kind == Some(SoundKind::Layered)
                    || (self.active_sound_id().is_none()
                        && self.sound_form.kind_index == SOUND_KIND_LAYERED_INDEX)
                {
                    return RtpcSectionMetaView {
                        enabled: false,
                        guard_message: "Layered sounds do not support inline RTPC bindings."
                            .to_string(),
                        context_note: String::new(),
                        context_note_is_warning: false,
                        binding_count: 0,
                        editing_existing: false,
                        target_quirk_hint: String::new(),
                        curve_mode_index,
                    };
                }
                if active_kind == Some(SoundKind::SmartLoop)
                    || (self.active_sound_id().is_none()
                        && self.sound_form.kind_index == SOUND_KIND_SMART_LOOP_INDEX)
                {
                    return RtpcSectionMetaView {
                        enabled: false,
                        guard_message:
                            "SmartLoop sounds do not support inline RTPC bindings — use SmartLoop Magnets instead."
                                .to_string(),
                        context_note: String::new(),
                        context_note_is_warning: false,
                        binding_count: 0,
                        editing_existing: false,
                        target_quirk_hint: String::new(),
                        curve_mode_index,
                    };
                }
                if self.active_sound_id().is_none() {
                    return RtpcSectionMetaView {
                        enabled: false,
                        guard_message: "Save this sound first to attach RTPC bindings.".to_string(),
                        context_note: String::new(),
                        context_note_is_warning: false,
                        binding_count: 0,
                        editing_existing: false,
                        target_quirk_hint: String::new(),
                        curve_mode_index,
                    };
                }
                let bindings = self.active_rtpc_bindings(ctx);
                let count = bindings.map_or(0, |b| b.len() as i32);
                let editing_existing = bindings.is_some_and(|b| b.contains_key(&target));
                let (context_note, context_note_is_warning) = if active_kind
                    == Some(SoundKind::Scatterer)
                {
                    (
                            "Warning: Scatterer RTPC bindings are accepted by schema/export but ignored at runtime."
                                .to_string(),
                            true,
                        )
                } else {
                    (String::new(), false)
                };
                RtpcSectionMetaView {
                    enabled: true,
                    guard_message: String::new(),
                    context_note,
                    context_note_is_warning,
                    binding_count: count,
                    editing_existing,
                    target_quirk_hint: rtpc_target_quirk_hint(ctx, target).to_string(),
                    curve_mode_index,
                }
            }
        }
    }

    pub fn rtpc_binding_rows(&self, ctx: RtpcEditorContext) -> Vec<RtpcBindingRowView> {
        let selected_target = rtpc_target_from_index(self.rtpc_draft(ctx).target_index)
            .unwrap_or(RtpcTargetProperty::Gain);
        let Some(bindings) = self.active_rtpc_bindings(ctx) else {
            return Vec::new();
        };
        bindings
            .iter()
            .map(|(target, binding)| RtpcBindingRowView {
                target_key: target.as_str().to_string(),
                target_index: index_from_rtpc_target(*target),
                game_param: binding.game_param.clone(),
                curve_summary: format_rtpc_curve_summary(&binding.curve),
                send_target_bus: binding.send_target_bus.clone().unwrap_or_default(),
                smoothing_label: binding
                    .smoothing
                    .map_or_default(|ms| format!("{} ms", format_rtpc_number(ms))),
                selected: *target == selected_target,
            })
            .collect()
    }

    pub fn rtpc_game_param_picker(&self, ctx: RtpcEditorContext) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.rtpc_draft(ctx).game_param,
            false,
        )
    }

    pub fn rtpc_send_target_picker(&self, ctx: RtpcEditorContext) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_bus_ids(),
            &self.rtpc_draft(ctx).send_target_bus,
            false,
        )
    }

    #[cfg(test)]
    pub fn rtpc_curve_preview(&self, ctx: RtpcEditorContext) -> RtpcCurvePreviewView {
        let draft = self.rtpc_draft(ctx);
        compute_rtpc_curve_preview_with_dpr(draft, draft.canvas_dpr)
    }

    pub fn rtpc_curve_preview_with_dpr(
        &self,
        ctx: RtpcEditorContext,
        dpr: f64,
    ) -> RtpcCurvePreviewView {
        compute_rtpc_curve_preview_with_dpr(self.rtpc_draft(ctx), dpr)
    }

    fn sync_rtpc_draft_for_context(
        &mut self,
        ctx: RtpcEditorContext,
        preferred_target: Option<RtpcTargetProperty>,
    ) {
        let prev = self.rtpc_draft(ctx);
        let prev_w = prev.canvas_width;
        let prev_h = prev.canvas_height;
        let prev_dpr = prev.canvas_dpr;
        let current_target =
            rtpc_target_from_index(prev.target_index).unwrap_or(RtpcTargetProperty::Gain);
        let mut next_state = match self.active_rtpc_bindings(ctx) {
            None => RtpcBindingEditorState::default(),
            Some(bindings) => {
                let target = if let Some(pref) = preferred_target {
                    pref
                } else if bindings.contains_key(&current_target) {
                    current_target
                } else if let Some(first) = bindings.keys().next().copied() {
                    first
                } else {
                    RtpcTargetProperty::Gain
                };
                match bindings.get(&target) {
                    Some(binding) => RtpcBindingEditorState::from_binding(target, binding),
                    None => RtpcBindingEditorState::default_for_target(target),
                }
            }
        };
        next_state.canvas_width = prev_w;
        next_state.canvas_height = prev_h;
        next_state.canvas_dpr = prev_dpr;
        *self.rtpc_draft_mut(ctx) = next_state;
    }

    pub fn select_rtpc_target(&mut self, ctx: RtpcEditorContext, target: RtpcTargetProperty) {
        let prev = self.rtpc_draft(ctx);
        let prev_w = prev.canvas_width;
        let prev_h = prev.canvas_height;
        let prev_dpr = prev.canvas_dpr;
        let mut next_state = match self.active_rtpc_bindings(ctx).and_then(|b| b.get(&target)) {
            Some(binding) => RtpcBindingEditorState::from_binding(target, binding),
            None => RtpcBindingEditorState::default_for_target(target),
        };
        next_state.canvas_width = prev_w;
        next_state.canvas_height = prev_h;
        next_state.canvas_dpr = prev_dpr;
        *self.rtpc_draft_mut(ctx) = next_state;
    }

    pub fn select_rtpc_target_index(&mut self, ctx: RtpcEditorContext, index: i32) {
        if let Some(target) = rtpc_target_from_index(index) {
            self.select_rtpc_target(ctx, target);
        }
    }

    pub fn pick_rtpc_game_param(&mut self, ctx: RtpcEditorContext, selection: &str) {
        let rtpc_ids = self.available_rtpc_param_ids();
        self.rtpc_draft_mut(ctx).game_param =
            decode_reference_picker_selection(selection, &rtpc_ids);
    }

    pub fn pick_rtpc_send_target(&mut self, ctx: RtpcEditorContext, selection: &str) {
        let bus_ids = self.available_bus_ids();
        self.rtpc_draft_mut(ctx).send_target_bus =
            decode_reference_picker_selection(selection, &bus_ids);
    }

    pub fn set_rtpc_curve_mode(&mut self, ctx: RtpcEditorContext, mode_index: i32) {
        let normalized = if mode_index == RTPC_CURVE_MODE_POINTS {
            RTPC_CURVE_MODE_POINTS
        } else {
            RTPC_CURVE_MODE_PRESET
        };
        let draft = self.rtpc_draft_mut(ctx);
        if normalized == RTPC_CURVE_MODE_POINTS
            && draft.curve_mode_index != RTPC_CURVE_MODE_POINTS
            && draft.points_are_unedited_default
            && let Ok(preset) = parse_rtpc_draft_curve(draft)
            && let RtpcCurve::Preset { min_x, max_x, .. } = preset
        {
            let mut seeded = Vec::with_capacity(RTPC_PRESET_SEED_POINT_COUNT);
            let denom = (RTPC_PRESET_SEED_POINT_COUNT - 1) as f64;
            let mut all_ok = true;
            for i in 0..RTPC_PRESET_SEED_POINT_COUNT {
                let x = min_x + ((i as f64) / denom) * (max_x - min_x);
                if let Some(y) = evaluate_rtpc_curve(&preset, x)
                    && y.is_finite()
                {
                    seeded.push(RtpcPointDraft {
                        x: format_rtpc_number(x),
                        y: format_rtpc_number(y),
                    });
                } else {
                    all_ok = false;
                    break;
                }
            }
            if all_ok && seeded.len() >= 2 {
                draft.points = seeded;
            }
        }
        draft.curve_mode_index = normalized;
        draft.probe_u = None;
    }

    pub fn set_rtpc_preset_type(&mut self, ctx: RtpcEditorContext, preset_index: i32) {
        if rtpc_preset_from_index(preset_index).is_some() {
            self.rtpc_draft_mut(ctx).preset_type_index = preset_index;
        }
    }

    pub fn edit_rtpc_point_x(&mut self, ctx: RtpcEditorContext, index: usize, value: String) {
        let draft = self.rtpc_draft_mut(ctx);
        if let Some(pt) = draft.points.get_mut(index) {
            pt.x = value;
            draft.points_are_unedited_default = false;
        }
    }

    pub fn edit_rtpc_point_y(&mut self, ctx: RtpcEditorContext, index: usize, value: String) {
        let draft = self.rtpc_draft_mut(ctx);
        if let Some(pt) = draft.points.get_mut(index) {
            pt.y = value;
            draft.points_are_unedited_default = false;
        }
    }

    pub fn add_rtpc_point(&mut self, ctx: RtpcEditorContext) {
        let draft = self.rtpc_draft_mut(ctx);
        let parsed_xs: Vec<f64> = draft
            .points
            .iter()
            .filter_map(|p| p.x.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
            .collect();
        let next_x = match parsed_xs.as_slice() {
            [] => 0.0,
            [only] => only + 1.0,
            [.., prev, last] => {
                let step = last - prev;
                if step.is_finite() && step > 0.0 {
                    last + step
                } else {
                    last + 1.0
                }
            }
        };
        let next_y = draft
            .points
            .last()
            .map_or_else(|| "1".to_string(), |p| p.y.clone());
        draft.points.push(RtpcPointDraft {
            x: format_rtpc_number(next_x),
            y: next_y,
        });
        draft.points_are_unedited_default = false;
    }

    pub fn remove_rtpc_point(&mut self, ctx: RtpcEditorContext, index: usize) {
        let draft = self.rtpc_draft_mut(ctx);
        if draft.points.len() <= 2 {
            self.set_error_banner("Points curve requires at least 2 control points.");
            return;
        }
        if index < draft.points.len() {
            draft.points.remove(index);
            draft.points_are_unedited_default = false;
        }
    }

    pub fn update_rtpc_probe(&mut self, ctx: RtpcEditorContext, u: f64) {
        if u.is_finite() {
            self.rtpc_draft_mut(ctx).probe_u = Some(u.clamp(0.0, 1.0));
        }
    }

    pub fn clear_rtpc_probe(&mut self, ctx: RtpcEditorContext) {
        self.rtpc_draft_mut(ctx).probe_u = None;
    }

    pub fn set_rtpc_canvas_size(
        &mut self,
        ctx: RtpcEditorContext,
        width: u32,
        height: u32,
        dpr: f64,
    ) -> bool {
        let clamped_w = width.clamp(RTPC_CANVAS_MIN_LOGICAL_WIDTH, RTPC_CANVAS_MAX_LOGICAL_WIDTH);
        let clamped_h = height.clamp(
            RTPC_CANVAS_MIN_LOGICAL_HEIGHT,
            RTPC_CANVAS_MAX_LOGICAL_HEIGHT,
        );
        let clamped_dpr = if dpr.is_finite() {
            dpr.clamp(RTPC_CANVAS_MIN_DPR, RTPC_CANVAS_MAX_DPR)
        } else {
            1.0
        };
        let draft = self.rtpc_draft_mut(ctx);
        if clamped_w != draft.canvas_width
            || clamped_h != draft.canvas_height
            || (clamped_dpr - draft.canvas_dpr).abs() > 1e-3
        {
            draft.canvas_width = clamped_w;
            draft.canvas_height = clamped_h;
            draft.canvas_dpr = clamped_dpr;
            true
        } else {
            false
        }
    }

    pub fn set_rtpc_canvas_dpr_all(&mut self, dpr: f64) -> bool {
        let clamped_dpr = if dpr.is_finite() {
            dpr.clamp(RTPC_CANVAS_MIN_DPR, RTPC_CANVAS_MAX_DPR)
        } else {
            1.0
        };
        let mut changed = false;
        for draft in [
            &mut self.bus_rtpc_draft,
            &mut self.snapshot_rtpc_draft,
            &mut self.sound_rtpc_draft,
        ] {
            if (clamped_dpr - draft.canvas_dpr).abs() > 1e-3 {
                draft.canvas_dpr = clamped_dpr;
                changed = true;
            }
        }
        changed
    }

    pub fn save_rtpc_binding(&mut self, ctx: RtpcEditorContext) {
        let meta = self.rtpc_section_meta(ctx);
        if !meta.enabled {
            self.set_error_banner(meta.guard_message);
            return;
        }
        let draft = self.rtpc_draft(ctx).clone();
        let Some(target) = rtpc_target_from_index(draft.target_index) else {
            self.set_error_banner(format!(
                "Invalid RTPC target property index {}.",
                draft.target_index
            ));
            return;
        };
        let game_param = draft.game_param.trim().to_string();
        if game_param.is_empty() {
            self.set_error_banner("Select or enter a Game Parameter ID before saving.");
            return;
        }
        let smoothing = match parse_optional_f64(&draft.smoothing, "RTPC smoothing (ms)") {
            Ok(Some(v)) if v < 0.0 => {
                self.set_error_banner("RTPC smoothing (ms) must be >= 0.");
                return;
            }
            Ok(v) => v,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let send_target_bus = if target == RtpcTargetProperty::SendLevel {
            let trimmed = draft.send_target_bus.trim().to_string();
            if trimmed.is_empty() {
                self.set_error_banner("Select a Send Target Bus for sendLevel RTPC bindings.");
                return;
            }
            Some(trimmed)
        } else {
            None
        };
        let curve = match parse_rtpc_draft_curve(&draft) {
            Ok(c) => c,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };
        let mut binding = RtpcBinding::new(game_param, curve);
        if let Some(bus_target) = send_target_bus {
            binding = binding.with_send_target_bus(bus_target);
        }
        if let Some(ms) = smoothing {
            binding = binding.with_smoothing(ms);
        }

        let (result, banner) = match ctx {
            RtpcEditorContext::Bus => {
                let bus_id = self.active_bus_id().unwrap_or_default().to_string();
                let res = self.core.upsert_bus_rtpc_binding(&bus_id, target, binding);
                (
                    res,
                    format!("Saved rtpc.{} binding on bus '{bus_id}'.", target.as_str()),
                )
            }
            RtpcEditorContext::SnapshotBus => {
                let snap_id = self.active_snapshot_id().unwrap_or_default().to_string();
                let bus_id = self.snapshot_form.bus_id.trim().to_string();
                let res = self
                    .core
                    .upsert_snapshot_bus_rtpc_binding(&snap_id, &bus_id, target, binding);
                (
                    res,
                    format!(
                        "Saved rtpc.{} binding on snapshot '{snap_id}' bus '{bus_id}'.",
                        target.as_str()
                    ),
                )
            }
            RtpcEditorContext::Sound => {
                let sound_id = self.active_sound_id().unwrap_or_default().to_string();
                let res = self
                    .core
                    .upsert_sound_rtpc_binding(&sound_id, target, binding);
                (
                    res,
                    format!(
                        "Saved rtpc.{} binding on sound '{sound_id}'.",
                        target.as_str()
                    ),
                )
            }
        };
        match result {
            Ok(()) => {
                self.finish_mutation(banner);
                self.sync_rtpc_draft_for_context(ctx, Some(target));
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn remove_rtpc_binding(&mut self, ctx: RtpcEditorContext, target: RtpcTargetProperty) {
        let meta = self.rtpc_section_meta(ctx);
        if !meta.enabled {
            self.set_error_banner(meta.guard_message);
            return;
        }
        let (result, banner) = match ctx {
            RtpcEditorContext::Bus => {
                let bus_id = self.active_bus_id().unwrap_or_default().to_string();
                let res = self.core.remove_bus_rtpc_binding(&bus_id, target);
                (
                    res,
                    format!(
                        "Removed rtpc.{} binding from bus '{bus_id}'.",
                        target.as_str()
                    ),
                )
            }
            RtpcEditorContext::SnapshotBus => {
                let snap_id = self.active_snapshot_id().unwrap_or_default().to_string();
                let bus_id = self.snapshot_form.bus_id.trim().to_string();
                let res = self
                    .core
                    .remove_snapshot_bus_rtpc_binding(&snap_id, &bus_id, target);
                (
                    res,
                    format!(
                        "Removed rtpc.{} binding from snapshot '{snap_id}' bus '{bus_id}'.",
                        target.as_str()
                    ),
                )
            }
            RtpcEditorContext::Sound => {
                let sound_id = self.active_sound_id().unwrap_or_default().to_string();
                let res = self.core.remove_sound_rtpc_binding(&sound_id, target);
                (
                    res,
                    format!(
                        "Removed rtpc.{} binding from sound '{sound_id}'.",
                        target.as_str()
                    ),
                )
            }
        };
        match result {
            Ok(_) => {
                self.finish_mutation(banner);
                self.sync_rtpc_draft_for_context(ctx, None);
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    pub fn remove_rtpc_binding_index(&mut self, ctx: RtpcEditorContext, target_index: i32) {
        if let Some(target) = rtpc_target_from_index(target_index) {
            self.remove_rtpc_binding(ctx, target);
        }
    }

    pub fn ducking_bus_picker_options(&self) -> Vec<String> {
        let mut sidechain_buses = Vec::new();
        let mut other_buses = Vec::new();
        for bus in &self.snapshot.buses {
            if bus.sidechain.is_some_and(|sc| sc.enabled) {
                sidechain_buses.push(bus.id.clone());
            } else {
                other_buses.push(bus.id.clone());
            }
        }
        sidechain_buses.sort();
        other_buses.sort();

        let mut options: Vec<String> = sidechain_buses
            .into_iter()
            .map(|id| format!("{id}{DUCKING_SIDECHAIN_SUFFIX}"))
            .collect();
        options.extend(other_buses);
        options
    }

    pub fn append_sound_ducking_bus(&mut self, selection: &str) {
        let trimmed = selection.trim();
        if trimmed.is_empty() {
            return;
        }
        let bus_id = if self.snapshot.buses.iter().any(|b| b.id == trimmed) {
            trimmed
        } else {
            trimmed.trim_suffix(DUCKING_SIDECHAIN_SUFFIX).trim()
        };
        if bus_id.is_empty() {
            return;
        }

        let mut entries: Vec<String> = self
            .sound_form
            .ducking_targets
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if entries.iter().any(|existing| existing == bus_id) {
            self.set_status_info(format!(
                "Bus '{bus_id}' is already in Ducking Target Bus(es)."
            ));
            return;
        }
        entries.push(bus_id.to_string());
        self.sound_form.ducking_targets = entries.join(", ");
        self.set_status_info(format!("Added bus '{bus_id}' to Ducking Target Bus(es)."));
    }

    pub fn append_bank_sound(&mut self, selection: &str) {
        let sound_id = selection.trim();
        if sound_id.is_empty() {
            return;
        }
        let mut entries: Vec<String> = self
            .bank_form
            .sounds
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if entries.iter().any(|existing| existing == sound_id) {
            self.set_status_info(format!("Sound '{sound_id}' is already in Bank Sound IDs."));
            return;
        }
        entries.push(sound_id.to_string());
        self.bank_form.sounds = entries.join(", ");
        self.set_status_info(format!("Added sound '{sound_id}' to Bank Sound IDs."));
    }

    fn runtime_scalar_omission_note(&self) -> Option<String> {
        let summary = &self.snapshot.summary;
        if summary.packaging_mode == PackagingModeOption::CombinedJson {
            return None;
        }

        let mut configured = Vec::new();
        if let Some(quota) = summary.ram_quota_mb {
            configured.push(format!("ram_quota_mb={quota}"));
        }
        if let Some(limit) = summary.global_voice_limit {
            configured.push(format!("global_voice_limit={limit}"));
        }
        if let Some(seed) = summary.seed {
            configured.push(format!("seed={seed}"));
        }
        if configured.is_empty() {
            return None;
        }

        Some(format!(
            "[NOTE] {} omits runtime scalar(s) ({}); pass ramQuotaMb/globalVoiceLimit/seed directly to new AudioEngine(config) in host code. (ram_quota_mb still applies to Studio preflight checks.)",
            summary.packaging_mode.label(),
            configured.join(", "),
        ))
    }

    fn handle_operation_error(&mut self, err: OperationError) {
        match err {
            OperationError::ValidationFailed(report) => {
                let err_count = report.errors().count();
                self.diagnostics = diagnostics_to_views(&report);
                if !self.diagnostics.is_empty() {
                    self.diagnostics_dock_expanded = true;
                }
                if let Ok(snap) = self.core.project_snapshot_view() {
                    self.snapshot = snap;
                }
                self.set_error_banner(format!(
                    "Validation failed with {err_count} structured error(s); see Diagnostics."
                ));
            }
            other => self.set_error_banner(other.to_string()),
        }
    }

    pub fn set_mixer_subview_mode(&mut self, mode: i32) {
        self.mixer_subview_mode = if mode == MIXER_SUBVIEW_INSPECTOR {
            MIXER_SUBVIEW_INSPECTOR
        } else {
            MIXER_SUBVIEW_CONSOLE
        };
    }

    pub fn select_tab(&mut self, tab: i32) {
        if (TAB_BUSES..=TAB_RTPC).contains(&tab) {
            self.active_tab = tab;
        }
    }

    pub fn toggle_mixer_subview(&mut self) {
        if self.active_tab == TAB_BUSES {
            if self.mixer_subview_mode == MIXER_SUBVIEW_CONSOLE {
                self.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
                self.set_status_info("Switched to Bus Inspector.");
            } else {
                self.mixer_subview_mode = MIXER_SUBVIEW_CONSOLE;
                self.set_status_info("Switched to Mixer Console.");
            }
        } else {
            self.active_tab = TAB_BUSES;
            self.mixer_subview_mode = MIXER_SUBVIEW_CONSOLE;
            self.set_status_info("Switched to Mixer Console.");
        }
    }

    pub fn mcp_config_state(&self) -> (String, bool) {
        let current_exe = std::env::current_exe().ok();
        let (command, resolved) = resolve_mcp_command_from_exe(current_exe.as_deref());
        (
            format_mcp_config_snippet(&command, self.project_dir()),
            resolved,
        )
    }

    #[cfg(test)]
    pub fn mcp_config_snippet(&self) -> String {
        self.mcp_config_state().0
    }

    #[cfg(test)]
    pub fn mcp_binary_resolved(&self) -> bool {
        self.mcp_config_state().1
    }

    pub fn notify_mcp_snippet_copied(&mut self) {
        self.set_status_info("Copied MCP client config JSON to clipboard.");
    }

    pub fn set_mixer_preview_snapshot(&mut self, selection: &str) {
        let trimmed = selection.trim();
        if trimmed.is_empty() || trimmed == MIXER_PREVIEW_BASE_LABEL {
            self.mixer_preview_snapshot_id.clear();
            self.set_status_info("Mixer Console showing Base Mix.");
            return;
        }
        if self.snapshot.snapshots.iter().any(|s| s.id == trimmed) {
            self.mixer_preview_snapshot_id = trimmed.to_string();
            self.set_status_info(format!("Mixer Console previewing snapshot '{trimmed}'."));
        } else {
            self.mixer_preview_snapshot_id.clear();
            self.set_error_banner(format!(
                "Snapshot '{trimmed}' was not found; reverted to Base Mix."
            ));
        }
    }

    pub fn mixer_snapshot_options(&self) -> Vec<String> {
        let mut options = vec![MIXER_PREVIEW_BASE_LABEL.to_string()];
        options.extend(self.available_snapshot_ids());
        options
    }

    pub fn mixer_snapshot_selected_index(&self) -> i32 {
        let trimmed = self.mixer_preview_snapshot_id.trim();
        if trimmed.is_empty() {
            return 0;
        }
        self.available_snapshot_ids()
            .iter()
            .position(|id| id == trimmed)
            .map_or(0, |pos| (1 + pos) as i32)
    }

    pub fn mixer_channels(&self) -> Vec<MixerChannelView> {
        let mut ordered_buses: Vec<&BusView> = self.snapshot.buses.iter().collect();
        ordered_buses.sort_by(|a, b| match (a.id == "master", b.id == "master") {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.id.cmp(&b.id),
        });

        let mut sound_counts = BTreeMap::<&str, i32>::new();
        for sound in &self.snapshot.sounds {
            if sound.kind != SoundKind::Scatterer
                && let Some(bus_id) = sound.bus_id.as_deref()
                && !bus_id.is_empty()
            {
                *sound_counts.entry(bus_id).or_insert(0) += 1;
            }
        }

        let preview_snap = if self.mixer_preview_snapshot_id.is_empty() {
            None
        } else {
            self.snapshot
                .snapshots
                .iter()
                .find(|s| s.id == self.mixer_preview_snapshot_id)
        };
        let selected_bus_id = self.bus_form.id.trim();

        ordered_buses
            .into_iter()
            .map(|bus| {
                let base_gain = bus.gain.unwrap_or(1.0);
                let bus_override = preview_snap
                    .and_then(|snap| snap.bus_overrides.iter().find(|bo| bo.bus_id == bus.id));
                let is_overridden = bus_override.is_some();
                let effective_gain = bus_override.and_then(|bo| bo.gain).unwrap_or(base_gain);
                let gain_label = format_mixer_gain_label(effective_gain);

                let (has_filter, filter_badge, filter_detail) =
                    match bus_override.map(|bo| &bo.filter) {
                        Some(SnapshotFilterOverride::Clear) => {
                            (false, "FX CLR".to_string(), "cleared".to_string())
                        }
                        Some(SnapshotFilterOverride::Set(cfg)) => (
                            true,
                            "FX OVR".to_string(),
                            format_compact_mixer_filter_detail(cfg),
                        ),
                        Some(SnapshotFilterOverride::Inherit) | None => match &bus.filter {
                            Some(cfg) => (
                                true,
                                "FX".to_string(),
                                format_compact_mixer_filter_detail(cfg),
                            ),
                            None => (false, String::new(), String::new()),
                        },
                    };

                let rtpc_is_override = bus_override.is_some_and(|bo| !bo.rtpc.is_empty());
                let has_rtpc = rtpc_is_override || !bus.rtpc.is_empty();
                let rtpc_badge = if rtpc_is_override {
                    "RTPC OVR".to_string()
                } else if has_rtpc {
                    "RTPC".to_string()
                } else {
                    String::new()
                };

                MixerChannelView {
                    bus_id: bus.id.clone(),
                    is_selected: bus.id == selected_bus_id,
                    effective_gain,
                    base_gain,
                    gain_label,
                    has_filter,
                    filter_badge,
                    filter_detail,
                    sidechain_enabled: bus.sidechain.is_some_and(|sc| sc.enabled),
                    is_overridden,
                    has_rtpc,
                    rtpc_is_override,
                    rtpc_badge,
                    sends_summary: resolve_mixer_sends_summary(bus, bus_override),
                    sound_count: sound_counts.get(bus.id.as_str()).copied().unwrap_or(0),
                }
            })
            .collect()
    }

    pub fn mixer_select_bus(&mut self, id: &str) {
        self.active_tab = TAB_BUSES;
        if self.snapshot.buses.iter().any(|b| b.id == id) {
            self.select_bus(id);
            self.set_status_info(format!("Selected bus '{id}'."));
        }
    }

    pub fn mixer_edit_bus(&mut self, id: &str) {
        self.active_tab = TAB_BUSES;
        self.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
        self.explorer_buses_expanded = true;
        if let Some(bus) = self.snapshot.buses.iter().find(|b| b.id == id) {
            let needle = self.bus_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_bus_filter(bus, &needle) {
                self.bus_filter.clear();
            }
            self.select_bus(id);
            self.set_status_info(format!("Editing bus '{id}' in Bus Inspector."));
        }
    }

    pub fn open_mixer_preview_snapshot(&mut self) {
        let snap_id = self.mixer_preview_snapshot_id.trim().to_string();
        if snap_id.is_empty() {
            self.set_status_info("Select a snapshot in Snapshot Preview first.");
            return;
        }
        if let Some(snap) = self
            .snapshot
            .snapshots
            .iter()
            .find(|s| s.id == snap_id)
            .cloned()
        {
            self.active_tab = TAB_SNAPSHOTS;
            self.explorer_snapshots_expanded = true;
            let tab_needle = self.snapshot_filter.trim().to_lowercase();
            if !tab_needle.is_empty() && !matches_snapshot_filter(&snap, &tab_needle) {
                self.snapshot_filter.clear();
            }
            let explorer_needle = self.explorer_filter.trim().to_lowercase();
            if !explorer_needle.is_empty() && !matches_snapshot_filter(&snap, &explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_snapshot(&snap_id);
            self.set_status_info(format!("Opened previewed snapshot '{snap_id}'."));
        } else {
            self.mixer_preview_snapshot_id.clear();
            self.set_error_banner(format!(
                "Snapshot '{snap_id}' no longer exists; reset preview to Base Mix."
            ));
        }
    }

    pub fn commit_mixer_bus_gain(&mut self, bus_id: &str, new_gain: f64) {
        let bus_id = bus_id.trim();
        let Some(existing_bus) = self.snapshot.buses.iter().find(|b| b.id == bus_id).cloned()
        else {
            self.set_error_banner(format!("Bus '{bus_id}' was not found."));
            return;
        };

        if !new_gain.is_finite() {
            self.set_error_banner(format!("Bus '{bus_id}' gain must be finite."));
            return;
        }

        let clamped = new_gain.clamp(MIN_MIXER_FADER_GAIN, MAX_MIXER_FADER_GAIN);
        let rounded = (clamped * 100.0).round() / 100.0;
        let prev_rev = self.core.history_state().current_revision;

        if self.mixer_preview_snapshot_id.is_empty() {
            let input = BusUpsertInput {
                id: bus_id.to_string(),
                gain: rounded,
                send_target: None,
                send_gain: None,
                filter: existing_bus.filter,
                sidechain: existing_bus.sidechain,
            };
            match self.core.upsert_bus_from_input(input) {
                Ok(()) => {
                    let changed = self.core.history_state().current_revision != prev_rev;
                    let banner = if changed {
                        format!(
                            "Set bus '{bus_id}' gain to {}.",
                            format_mixer_gain_label(rounded)
                        )
                    } else {
                        format!(
                            "Bus '{bus_id}' gain unchanged ({}).",
                            format_mixer_gain_label(rounded)
                        )
                    };
                    self.finish_mutation(banner);
                    self.select_bus(bus_id);
                }
                Err(err) => self.handle_operation_error(err),
            }
        } else {
            let snapshot_id = self.mixer_preview_snapshot_id.clone();
            if !self.snapshot.snapshots.iter().any(|s| s.id == snapshot_id) {
                self.mixer_preview_snapshot_id.clear();
                self.set_error_banner(format!(
                    "Previewed snapshot '{snapshot_id}' no longer exists; reset to Base Mix."
                ));
                return;
            }

            let (filter, sends) = if let Some(existing_ov) =
                self.existing_snapshot_bus_override(&snapshot_id, bus_id)
            {
                let sends: BTreeMap<String, SnapshotSendOverride> = existing_ov
                    .sends
                    .iter()
                    .map(|(t, s)| (t.clone(), *s))
                    .collect();
                (existing_ov.filter.clone(), sends)
            } else {
                (SnapshotFilterOverride::Inherit, BTreeMap::new())
            };

            let input = SnapshotBusOverrideInput {
                snapshot_id: snapshot_id.clone(),
                bus_id: bus_id.to_string(),
                gain: rounded,
                filter,
                sends,
            };
            match self.core.upsert_snapshot_bus_override(input) {
                Ok(()) => {
                    let changed = self.core.history_state().current_revision != prev_rev;
                    let banner = if changed {
                        format!(
                            "Set snapshot '{snapshot_id}' bus '{bus_id}' gain to {}.",
                            format_mixer_gain_label(rounded)
                        )
                    } else {
                        format!(
                            "Snapshot '{snapshot_id}' bus '{bus_id}' gain unchanged ({}).",
                            format_mixer_gain_label(rounded)
                        )
                    };
                    self.finish_mutation(banner);
                    if self.snapshot_form.id.trim() == snapshot_id
                        && self.snapshot_form.bus_id.trim() == bus_id
                    {
                        let _ = self.load_snapshot_bus_override_into_form(&snapshot_id, bus_id);
                    }
                    self.select_bus(bus_id);
                }
                Err(err) => self.handle_operation_error(err),
            }
        }
    }

    fn set_error_banner(&mut self, msg: impl Into<String>) {
        self.status_banner = msg.into();
        self.status_is_error = true;
    }
}

/// Formats a linear bus gain into a compact `linear  dB` readout (`0.00  -inf dB`, `1.00  0.0 dB`).
pub fn format_mixer_gain_label(gain: f64) -> String {
    if !gain.is_finite() || gain <= 0.0 {
        return "0.00  -inf dB".to_string();
    }
    let db = 20.0 * gain.log10();
    if db.abs() < 0.05 {
        format!("{gain:.2}  0.0 dB")
    } else if db > 0.0 {
        format!("{gain:.2}  +{db:.1} dB")
    } else {
        format!("{gain:.2}  {db:.1} dB")
    }
}

fn format_compact_number(val: f64) -> String {
    let rounded = (val * 100.0).round() / 100.0;
    let s = format!("{rounded:.2}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

fn format_compact_mixer_filter_detail(filter: &BusFilterConfig) -> String {
    match filter {
        BusFilterConfig::Biquad {
            filter_type,
            frequency,
            ..
        } => format!(
            "{} {}Hz",
            filter_type.as_str(),
            format_compact_number(*frequency)
        ),
        BusFilterConfig::Reverb { reverb_time, .. } => {
            let t = reverb_time.unwrap_or(2.0);
            if (t - t.round()).abs() < 1e-6 {
                format!("reverb {t:.1}s")
            } else {
                format!("reverb {}s", format_compact_number(t))
            }
        }
    }
}

fn resolve_mixer_sends_summary(
    bus: &BusView,
    bus_override: Option<&SnapshotBusOverrideView>,
) -> String {
    let mut parts = Vec::new();
    let mut seen_targets = std::collections::BTreeSet::<&str>::new();

    for (target, base_gain) in &bus.sends {
        seen_targets.insert(target.as_str());
        let override_entry = bus_override
            .and_then(|bo| bo.sends.iter().find(|(t, _)| t == target))
            .map(|(_, ov)| *ov);
        match override_entry {
            None => parts.push(format!("{target}:{}", format_compact_number(*base_gain))),
            Some(SnapshotSendOverride::Remove) => parts.push(format!("{target} (off)")),
            Some(SnapshotSendOverride::Set(mult)) => {
                let eff = (*base_gain * mult).clamp(0.0, 4.0);
                parts.push(format!(
                    "{target}:{} (x{})",
                    format_compact_number(eff),
                    format_compact_number(mult)
                ));
            }
        }
    }

    if let Some(bo) = bus_override {
        for (target, send_ov) in &bo.sends {
            if !seen_targets.insert(target.as_str()) {
                continue;
            }
            match send_ov {
                SnapshotSendOverride::Remove => parts.push(format!("{target} (off)")),
                SnapshotSendOverride::Set(val) => {
                    let eff = val.clamp(0.0, 4.0);
                    parts.push(format!("{target}:{} (ovr)", format_compact_number(eff)));
                }
            }
        }
    }

    if parts.is_empty() {
        "Direct".to_string()
    } else {
        parts.join(", ")
    }
}

fn format_rename_banner(entity_label: &str, outcome: &RenameEntityOutcome) -> String {
    let ref_word = if outcome.updated_references == 1 {
        "reference"
    } else {
        "references"
    };
    format!(
        "Renamed {entity_label} '{}' -> '{}' (updated {} {ref_word}).",
        outcome.old_id, outcome.new_id, outcome.updated_references
    )
}

fn parse_rename_history_label(label: &str) -> Option<(&str, &str, &str)> {
    let rest = label.strip_prefix("Rename ")?;
    let (kind, ids_part) = rest.split_once(" '")?;
    let ids_inner = ids_part.strip_suffix('\'')?;
    let (old_id, new_id) = ids_inner.split_once("' -> '")?;
    Some((kind, old_id, new_id))
}

fn parse_smart_loop_region_rename_history_label(label: &str) -> Option<(&str, &str, &str)> {
    let rest = label.strip_prefix("Rename smart_loop '")?;
    let (sound_id, after_sound) = rest.split_once("' region '")?;
    let ids_inner = after_sound.strip_suffix('\'')?;
    let (old_id, new_id) = ids_inner.split_once("' -> '")?;
    Some((sound_id, old_id, new_id))
}

pub fn build_reference_picker_options(
    available_ids: &[String],
    current_value: &str,
    optional: bool,
) -> ReferencePickerOptions {
    let trimmed = current_value.trim();
    if optional {
        let mut options = Vec::with_capacity(available_ids.len() + 2);
        options.push(PICKER_NONE_LABEL.to_string());
        if trimmed.is_empty() {
            options.extend(available_ids.iter().cloned());
            return ReferencePickerOptions {
                options,
                selected_index: 0,
                is_missing: false,
            };
        }
        if let Some(pos) = available_ids.iter().position(|id| id == trimmed) {
            options.extend(available_ids.iter().cloned());
            return ReferencePickerOptions {
                options,
                selected_index: (1 + pos) as i32,
                is_missing: false,
            };
        }
        options.push(format!("{PICKER_MISSING_PREFIX}{trimmed}"));
        options.extend(available_ids.iter().cloned());
        return ReferencePickerOptions {
            options,
            selected_index: 1,
            is_missing: true,
        };
    }

    if trimmed.is_empty() {
        let mut options = Vec::with_capacity(available_ids.len() + 1);
        options.push(PICKER_NONE_LABEL.to_string());
        options.extend(available_ids.iter().cloned());
        return ReferencePickerOptions {
            options,
            selected_index: 0,
            is_missing: false,
        };
    }

    if let Some(pos) = available_ids.iter().position(|id| id == trimmed) {
        return ReferencePickerOptions {
            options: available_ids.to_vec(),
            selected_index: pos as i32,
            is_missing: false,
        };
    }

    let mut options = Vec::with_capacity(available_ids.len() + 1);
    options.push(format!("{PICKER_MISSING_PREFIX}{trimmed}"));
    options.extend(available_ids.iter().cloned());
    ReferencePickerOptions {
        options,
        selected_index: 0,
        is_missing: true,
    }
}

fn decode_reference_picker_selection(selection: &str, available_ids: &[String]) -> String {
    if available_ids.iter().any(|id| id == selection) {
        selection.to_string()
    } else if selection == PICKER_NONE_LABEL {
        String::new()
    } else if let Some(missing) = selection.strip_prefix(PICKER_MISSING_PREFIX) {
        missing.to_string()
    } else {
        selection.trim().to_string()
    }
}

fn contains_case_insensitive(haystack: &str, needle_lower: &str) -> bool {
    haystack.to_lowercase().contains(needle_lower)
}

fn matches_bus_filter(bus: &BusView, needle_lower: &str) -> bool {
    let filter_summary = format_bus_filter_summary(bus.filter.as_ref());
    let sidechain_summary = if bus.sidechain.is_some_and(|sc| sc.enabled) {
        "sidechain: on"
    } else {
        "sidechain: off"
    };
    contains_case_insensitive(&bus.id, needle_lower)
        || bus.sends.iter().any(|(target, gain)| {
            contains_case_insensitive(target, needle_lower)
                || contains_case_insensitive(&format!("{target}:{gain}"), needle_lower)
        })
        || contains_case_insensitive(&filter_summary, needle_lower)
        || contains_case_insensitive(sidechain_summary, needle_lower)
        || matches_rtpc_bindings_filter(&bus.rtpc, needle_lower)
}

fn sound_kind_filter_token(kind: SoundKind) -> &'static str {
    match kind {
        SoundKind::Leaf => "leaf",
        SoundKind::Container => "container",
        SoundKind::Layered => "layered",
        SoundKind::Switch => "switch",
        SoundKind::Scatterer => "scatterer",
        SoundKind::SmartLoop => "smart_loop",
    }
}

fn matches_sound_filter(sound: &SoundView, needle_lower: &str) -> bool {
    let m3_summary = format_sound_m3_summary(sound);
    let kind_token = sound_kind_filter_token(sound.kind);
    let kind_badge = format_sound_kind_badge(sound.kind);
    let matches_container = sound.container.as_ref().is_some_and(|cfg| {
        contains_case_insensitive(cfg.mode.as_str(), needle_lower)
            || cfg
                .sources
                .iter()
                .any(|item| contains_case_insensitive(item.sound_id(), needle_lower))
    });
    let matches_layered = sound.layered.as_ref().is_some_and(|cfg| {
        cfg.layers
            .iter()
            .any(|layer| contains_case_insensitive(&layer.src, needle_lower))
    });
    let matches_switch = sound.switch.as_ref().is_some_and(|cfg| {
        contains_case_insensitive(&cfg.switch_group, needle_lower)
            || cfg.switches.iter().any(|(k, v)| {
                contains_case_insensitive(k, needle_lower)
                    || contains_case_insensitive(v, needle_lower)
            })
            || cfg
                .default_switch
                .as_deref()
                .is_some_and(|def| contains_case_insensitive(def, needle_lower))
    });
    let matches_scatterer = sound.scatterer.as_ref().is_some_and(|cfg| {
        cfg.sources
            .iter()
            .any(|item| contains_case_insensitive(item.sound_id(), needle_lower))
            || cfg.sync.as_ref().is_some_and(|sync| {
                contains_case_insensitive(&sync.reference_track_id, needle_lower)
            })
    });
    let matches_smart_loop = sound.smart_loop.as_ref().is_some_and(|cfg| {
        cfg.regions
            .keys()
            .any(|region_id| contains_case_insensitive(region_id, needle_lower))
            || cfg.magnets.iter().any(|m| {
                contains_case_insensitive(&m.region, needle_lower)
                    || contains_case_insensitive(&m.target_region, needle_lower)
                    || m.transition_region_name
                        .as_deref()
                        .is_some_and(|t| contains_case_insensitive(t, needle_lower))
                    || contains_case_insensitive(&m.condition.param, needle_lower)
            })
    });
    contains_case_insensitive(&sound.id, needle_lower)
        || contains_case_insensitive(kind_token, needle_lower)
        || (!kind_badge.is_empty() && contains_case_insensitive(kind_badge, needle_lower))
        || sound
            .bus_id
            .as_deref()
            .is_some_and(|bus_id| contains_case_insensitive(bus_id, needle_lower))
        || contains_case_insensitive(&sound.bank_id, needle_lower)
        || sound
            .asset_stem
            .as_deref()
            .is_some_and(|stem| contains_case_insensitive(stem, needle_lower))
        || contains_case_insensitive(&sound.source_path, needle_lower)
        || matches_container
        || matches_layered
        || matches_switch
        || matches_scatterer
        || matches_smart_loop
        || (!m3_summary.is_empty() && contains_case_insensitive(&m3_summary, needle_lower))
        || matches_rtpc_bindings_filter(&sound.rtpc, needle_lower)
}

fn matches_bank_filter(bank: &BankView, needle_lower: &str) -> bool {
    contains_case_insensitive(&bank.id, needle_lower)
        || bank
            .declared_id
            .as_deref()
            .is_some_and(|declared| contains_case_insensitive(declared, needle_lower))
        || bank
            .sounds
            .iter()
            .any(|sound_id| contains_case_insensitive(sound_id, needle_lower))
}

fn matches_snapshot_filter(snap: &SnapshotView, needle_lower: &str) -> bool {
    let summary = format_snapshot_row_summary(snap);
    contains_case_insensitive(&snap.id, needle_lower)
        || contains_case_insensitive(&summary, needle_lower)
        || snap
            .bus_overrides
            .iter()
            .any(|bo| matches_rtpc_bindings_filter(&bo.rtpc, needle_lower))
}

fn matches_rtpc_bindings_filter(bindings: &RtpcBindings, needle_lower: &str) -> bool {
    !bindings.is_empty()
        && ("rtpc".contains(needle_lower)
            || bindings.iter().any(|(target, binding)| {
                contains_case_insensitive(target.as_str(), needle_lower)
                    || contains_case_insensitive(&binding.game_param, needle_lower)
                    || binding
                        .send_target_bus
                        .as_deref()
                        .is_some_and(|bus| contains_case_insensitive(bus, needle_lower))
            }))
}

fn matches_event_filter(evt: &EventView, needle_lower: &str) -> bool {
    contains_case_insensitive(&evt.id, needle_lower)
        || evt.actions.iter().any(|act| {
            let summary = format_event_action_summary(act);
            contains_case_insensitive(&summary, needle_lower)
        })
}

/// Formats a compact summary of a global RTPC parameter for workspace rows.
pub fn format_rtpc_param_summary(param: &RtpcParamView) -> String {
    let default_val = param
        .default_value
        .map_or_else(|| "0 (def)".to_string(), |v| v.to_string());
    let attack = param
        .attack
        .map_or_else(|| "0ms (def)".to_string(), |v| format!("{v}ms"));
    let release = param
        .release
        .map_or_else(|| "0ms (def)".to_string(), |v| format!("{v}ms"));
    format!("default: {default_val}   |   attack: {attack}   |   release: {release}")
}

/// Formats a compact subtitle for an RTPC parameter in `ProjectExplorer`.
pub fn format_rtpc_explorer_subtitle(param: &RtpcParamView) -> String {
    param
        .default_value
        .map_or_else(|| "def 0".to_string(), |v| format!("def {v}"))
}

fn matches_rtpc_filter(param: &RtpcParamView, needle_lower: &str) -> bool {
    let summary = format_rtpc_param_summary(param);
    contains_case_insensitive(&param.id, needle_lower)
        || contains_case_insensitive(&summary, needle_lower)
}

fn matches_asset_filter(asset: &AssetPreviewView, needle_lower: &str) -> bool {
    contains_case_insensitive(&asset.stem, needle_lower)
        || contains_case_insensitive(&asset.sound_id, needle_lower)
        || contains_case_insensitive(&asset.source_path, needle_lower)
        || contains_case_insensitive(&asset.resolved_path, needle_lower)
        || contains_case_insensitive(&asset.export_asset_path, needle_lower)
}

fn parse_snapshot_bus_and_send_from_field_path(
    field_path: &str,
    snapshot_id: &str,
    snap: &SnapshotView,
) -> Option<(String, Option<String>)> {
    let expected_prefix = format!("snapshots.{snapshot_id}.buses.");
    let rest = if let Some(stripped) = field_path.strip_prefix(&expected_prefix) {
        stripped
    } else {
        let (_, tail) = field_path.split_once(".buses.")?;
        tail
    };
    if rest.is_empty() {
        return None;
    }

    let matched_existing = snap
        .bus_overrides
        .iter()
        .filter(|bo| {
            rest == bo.bus_id
                || rest
                    .strip_prefix(&bo.bus_id)
                    .is_some_and(|after| after.starts_with('.'))
        })
        .max_by_key(|bo| bo.bus_id.len())
        .map(|bo| bo.bus_id.clone());

    let bus_id = match matched_existing {
        Some(id) => id,
        None => {
            let segment = rest.split('.').next().unwrap_or("");
            if segment.is_empty() {
                return None;
            }
            segment.to_string()
        }
    };

    let after_bus = rest.strip_prefix(&bus_id).unwrap_or("");
    let send_target = after_bus
        .strip_prefix(".sends.")
        .filter(|target| !target.is_empty())
        .map(ToString::to_string);

    Some((bus_id, send_target))
}

fn parse_event_action_index_from_field_path(field_path: &str, event_id: &str) -> Option<usize> {
    let expected_prefix = format!("events.{event_id}.actions[");
    let after_bracket = if let Some(stripped) = field_path.strip_prefix(&expected_prefix) {
        stripped
    } else {
        let (_, tail) = field_path.split_once(".actions[")?;
        tail
    };
    let (idx_str, _) = after_bracket.split_once(']')?;
    idx_str.parse::<usize>().ok()
}

fn parse_rtpc_target_from_field_path(field_path: &str) -> Option<RtpcTargetProperty> {
    let (_, tail) = field_path.rsplit_once(".rtpc.")?;
    let segment = tail.split('.').next()?;
    RtpcTargetProperty::parse(segment)
}

fn parse_smart_loop_region_from_field_path(field_path: &str, sound_id: &str) -> Option<String> {
    let expected_prefix = format!("sounds.{sound_id}.smart_loop.regions.");
    let rest = if let Some(stripped) = field_path.strip_prefix(&expected_prefix) {
        stripped
    } else {
        let (_, tail) = field_path.split_once(".smart_loop.regions.")?;
        tail
    };
    let region_id = match rest.split_once('[') {
        Some((name, _)) => name,
        None => rest,
    };
    let trimmed = region_id.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn parse_smart_loop_magnet_index_from_field_path(
    field_path: &str,
    sound_id: &str,
) -> Option<usize> {
    let expected_prefix = format!("sounds.{sound_id}.smart_loop.magnets[");
    let after_bracket = if let Some(stripped) = field_path.strip_prefix(&expected_prefix) {
        stripped
    } else {
        let (_, tail) = field_path.split_once(".smart_loop.magnets[")?;
        tail
    };
    let (idx_str, _) = after_bracket.split_once(']')?;
    idx_str.parse::<usize>().ok()
}

pub fn format_rtpc_number(value: f64) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let normalized = if value.abs() < 1e-12 { 0.0 } else { value };
    let rounded = (normalized * 10_000.0).round() / 10_000.0;
    let rounded = if rounded.abs() < 1e-12 { 0.0 } else { rounded };
    let formatted = format!("{rounded:.4}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn format_rtpc_curve_summary(curve: &RtpcCurve) -> String {
    match curve {
        RtpcCurve::Preset {
            curve_type,
            min_x,
            max_x,
            min_y,
            max_y,
        } => format!(
            "{} [{}..{}] -> [{}..{}]",
            curve_type.as_str(),
            format_rtpc_number(*min_x),
            format_rtpc_number(*max_x),
            format_rtpc_number(*min_y),
            format_rtpc_number(*max_y),
        ),
        RtpcCurve::Points(points) => {
            if points.len() < 2 || points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
                return format!("{} pts (invalid)", points.len());
            }
            let (mut x_min, mut x_max) = (points[0].x, points[0].x);
            let (mut y_min, mut y_max) = (points[0].y, points[0].y);
            for pt in &points[1..] {
                x_min = x_min.min(pt.x);
                x_max = x_max.max(pt.x);
                y_min = y_min.min(pt.y);
                y_max = y_max.max(pt.y);
            }
            format!(
                "{} pts [{}..{}] -> [{}..{}]",
                points.len(),
                format_rtpc_number(x_min),
                format_rtpc_number(x_max),
                format_rtpc_number(y_min),
                format_rtpc_number(y_max),
            )
        }
    }
}

pub fn parse_rtpc_draft_curve(draft: &RtpcBindingEditorState) -> Result<RtpcCurve, String> {
    if draft.curve_mode_index == RTPC_CURVE_MODE_POINTS {
        if draft.points.len() < 2 {
            return Err("Points curve requires at least 2 control points.".to_string());
        }
        let mut parsed = Vec::with_capacity(draft.points.len());
        for (idx, pt) in draft.points.iter().enumerate() {
            let x = parse_required_f64(&pt.x, &format!("Point #{} X", idx + 1))?;
            let y = parse_required_f64(&pt.y, &format!("Point #{} Y", idx + 1))?;
            parsed.push(RtpcPoint2D::new(x, y));
        }
        for [a, b] in parsed.array_windows::<2>() {
            if a.x >= b.x {
                return Err(format!(
                    "Points must have strictly increasing X values ({} >= {}).",
                    format_rtpc_number(a.x),
                    format_rtpc_number(b.x),
                ));
            }
        }
        Ok(RtpcCurve::points(parsed))
    } else {
        let curve_type = rtpc_preset_from_index(draft.preset_type_index).ok_or_else(|| {
            format!(
                "Invalid preset curve type index {}.",
                draft.preset_type_index
            )
        })?;
        let min_x = parse_required_f64(&draft.preset_min_x, "Preset Min X")?;
        let max_x = parse_required_f64(&draft.preset_max_x, "Preset Max X")?;
        let min_y = parse_required_f64(&draft.preset_min_y, "Preset Min Y")?;
        let max_y = parse_required_f64(&draft.preset_max_y, "Preset Max Y")?;
        if min_x >= max_x {
            return Err(format!(
                "Preset Min X ({}) must be strictly less than Max X ({}).",
                format_rtpc_number(min_x),
                format_rtpc_number(max_x),
            ));
        }
        Ok(RtpcCurve::preset(curve_type, min_x, max_x, min_y, max_y))
    }
}

fn invalid_rtpc_curve_preview(message: String) -> RtpcCurvePreviewView {
    RtpcCurvePreviewView {
        valid: false,
        error_message: message,
        svg_commands: String::new(),
        x_range_label: "X: —".to_string(),
        y_range_label: "Y: —".to_string(),
        y_max_label: "—".to_string(),
        y_min_label: "—".to_string(),
        markers: Vec::new(),
        image: None,
        probe_active: false,
        probe_x_pct: 0.0,
        probe_y_pct: 0.0,
        probe_label: String::new(),
    }
}

#[inline]
fn srgb_u8_to_linear(c: u8) -> f32 {
    let s = f32::from(c) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn srgb_rgb_to_linear(rgb: [u8; 3]) -> [f32; 3] {
    [
        srgb_u8_to_linear(rgb[0]),
        srgb_u8_to_linear(rgb[1]),
        srgb_u8_to_linear(rgb[2]),
    ]
}

#[inline]
fn linear_to_srgb_u8(lin: f32) -> u8 {
    let c = lin.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

#[inline]
fn smoothstep_aa(dist: f64, radius: f64, aa_width: f64) -> f32 {
    let t = ((radius + aa_width * 0.5 - dist) / aa_width).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t)) as f32
}

struct LinearCanvas {
    pixels: Vec<[f32; 3]>,
    width: u32,
    height: u32,
}

impl LinearCanvas {
    fn new(width: u32, height: u32, bg_srgb: [u8; 3]) -> Self {
        let bg_lin = srgb_rgb_to_linear(bg_srgb);
        Self {
            pixels: vec![bg_lin; (width as usize) * (height as usize)],
            width,
            height,
        }
    }

    #[inline]
    fn blend_pixel(&mut self, pixel_idx: usize, color_lin: [f32; 3], alpha: f32) {
        let a = alpha.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let inv = 1.0 - a;
        let dst = &mut self.pixels[pixel_idx];
        dst[0] = dst[0] * inv + color_lin[0] * a;
        dst[1] = dst[1] * inv + color_lin[1] * a;
        dst[2] = dst[2] * inv + color_lin[2] * a;
    }

    fn draw_aa_disc(&mut self, cx: f64, cy: f64, radius: f64, color_lin: [f32; 3], opacity: f32) {
        let pad = radius + RTPC_AA_WIDTH_PX * 0.5 + 1.0;
        let x0 = (cx - pad).floor().max(0.0) as u32;
        let x1 = ((cx + pad).ceil().max(0.0) as u32).min(self.width.saturating_sub(1));
        let y0 = (cy - pad).floor().max(0.0) as u32;
        let y1 = ((cy + pad).ceil().max(0.0) as u32).min(self.height.saturating_sub(1));
        let w = self.width as usize;
        for iy in y0..=y1 {
            let dy = (iy as f64 + 0.5) - cy;
            let row = iy as usize * w;
            for ix in x0..=x1 {
                let dx = (ix as f64 + 0.5) - cx;
                let dist = dx.hypot(dy);
                let cov = smoothstep_aa(dist, radius, RTPC_AA_WIDTH_PX) * opacity;
                if cov > 0.0 {
                    self.blend_pixel(row + ix as usize, color_lin, cov);
                }
            }
        }
    }

    fn draw_aa_hline(
        &mut self,
        x_start: f64,
        x_end: f64,
        y_center: f64,
        half_thickness: f64,
        color_lin: [f32; 3],
        opacity: f32,
    ) {
        let x0 = x_start.floor().max(0.0) as u32;
        let x1 = (x_end.ceil().max(0.0) as u32).min(self.width.saturating_sub(1));
        let pad_y = half_thickness + RTPC_AA_WIDTH_PX * 0.5 + 1.0;
        let y0 = (y_center - pad_y).floor().max(0.0) as u32;
        let y1 = ((y_center + pad_y).ceil().max(0.0) as u32).min(self.height.saturating_sub(1));
        let w = self.width as usize;
        for iy in y0..=y1 {
            let dy = ((iy as f64 + 0.5) - y_center).abs();
            let cov_y = smoothstep_aa(dy, half_thickness, RTPC_AA_WIDTH_PX);
            if cov_y <= 0.0 {
                continue;
            }
            let row = iy as usize * w;
            for ix in x0..=x1 {
                let px = ix as f64 + 0.5;
                let cov_x = (px - (x_start - 0.5))
                    .min((x_end + 0.5) - px)
                    .clamp(0.0, 1.0) as f32;
                let cov = cov_x * cov_y * opacity;
                if cov > 0.0 {
                    self.blend_pixel(row + ix as usize, color_lin, cov);
                }
            }
        }
    }

    fn draw_aa_vline(
        &mut self,
        x_center: f64,
        y_start: f64,
        y_end: f64,
        half_thickness: f64,
        color_lin: [f32; 3],
        opacity: f32,
    ) {
        let pad_x = half_thickness + RTPC_AA_WIDTH_PX * 0.5 + 1.0;
        let x0 = (x_center - pad_x).floor().max(0.0) as u32;
        let x1 = ((x_center + pad_x).ceil().max(0.0) as u32).min(self.width.saturating_sub(1));
        let y0 = y_start.floor().max(0.0) as u32;
        let y1 = (y_end.ceil().max(0.0) as u32).min(self.height.saturating_sub(1));
        let w = self.width as usize;
        for iy in y0..=y1 {
            let py = iy as f64 + 0.5;
            let cov_y = (py - (y_start - 0.5))
                .min((y_end + 0.5) - py)
                .clamp(0.0, 1.0) as f32;
            if cov_y <= 0.0 {
                continue;
            }
            let row = iy as usize * w;
            for ix in x0..=x1 {
                let dx = ((ix as f64 + 0.5) - x_center).abs();
                let cov_x = smoothstep_aa(dx, half_thickness, RTPC_AA_WIDTH_PX);
                let cov = cov_x * cov_y * opacity;
                if cov > 0.0 {
                    self.blend_pixel(row + ix as usize, color_lin, cov);
                }
            }
        }
    }

    fn into_rgba_buffer(self) -> RtpcCurveImageBuffer {
        let mut rgba = Vec::with_capacity(self.pixels.len() * 4);
        for px in self.pixels {
            rgba.extend_from_slice(&[
                linear_to_srgb_u8(px[0]),
                linear_to_srgb_u8(px[1]),
                linear_to_srgb_u8(px[2]),
                255,
            ]);
        }
        RtpcCurveImageBuffer {
            width: self.width,
            height: self.height,
            rgba,
        }
    }
}

fn distance_point_to_segment(px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let len_sq = vx * vx + vy * vy;
    if len_sq <= 1e-12 {
        return (px - x0).hypot(py - y0);
    }
    let t = (((px - x0) * vx + (py - y0) * vy) / len_sq).clamp(0.0, 1.0);
    let proj_x = x0 + t * vx;
    let proj_y = y0 + t * vy;
    (px - proj_x).hypot(py - proj_y)
}

#[expect(
    clippy::too_many_arguments,
    reason = "self-contained RGBA curve rasterizer keeps all geometry parameters explicit in one place"
)]
fn render_rtpc_curve_rgba(
    buf_w: u32,
    buf_h: u32,
    scale: f64,
    plot_left: f64,
    plot_right: f64,
    plot_top: f64,
    plot_bottom: f64,
    polyline_px: &[(f64, f64)],
    markers_px: &[(f64, f64, bool)],
    probe_px: Option<(f64, f64)>,
) -> RtpcCurveImageBuffer {
    let pixel_count = (buf_w as usize) * (buf_h as usize);
    let mut canvas = LinearCanvas::new(buf_w, buf_h, RTPC_COLOR_BG_INPUT);

    let bg_board_lin = srgb_rgb_to_linear(RTPC_COLOR_BG_BOARD);
    let bg_input_lin = srgb_rgb_to_linear(RTPC_COLOR_BG_INPUT);
    let border_subtle_lin = srgb_rgb_to_linear(RTPC_COLOR_BORDER_SUBTLE);
    let border_default_lin = srgb_rgb_to_linear(RTPC_COLOR_BORDER_DEFAULT);
    let border_wire_lin = srgb_rgb_to_linear(RTPC_COLOR_BORDER_WIRE);
    let accent_lin = srgb_rgb_to_linear(RTPC_COLOR_ACCENT);
    let accent_border_lin = srgb_rgb_to_linear(RTPC_COLOR_ACCENT_BORDER);
    let info_lin = srgb_rgb_to_linear(RTPC_COLOR_INFO);
    let ink_white_lin = srgb_rgb_to_linear(RTPC_COLOR_INK_WHITE);

    let plot_w = (plot_right - plot_left).max(1.0);
    let plot_h = (plot_bottom - plot_top).max(1.0);
    // Crisp 1-physical-px grid lines (half-thickness 0.5px) inside plot bounds.
    let grid_half_w = 0.5;

    for (idx, frac) in [0.0_f64, 0.25, 0.5, 0.75, 1.0].into_iter().enumerate() {
        let color_lin = if idx == 2 {
            border_default_lin
        } else {
            border_subtle_lin
        };
        let gy = plot_top + frac * plot_h;
        let gx = plot_left + frac * plot_w;
        canvas.draw_aa_hline(plot_left, plot_right, gy, grid_half_w, color_lin, 1.0);
        canvas.draw_aa_vline(gx, plot_top, plot_bottom, grid_half_w, color_lin, 1.0);
    }

    // Subtle vertical gradient fill under the curve down to plot_bottom.
    if polyline_px.len() >= 2 {
        let col_start = plot_left.floor().max(0.0) as u32;
        let col_end = (plot_right.ceil().max(0.0) as u32).min(buf_w.saturating_sub(1));
        let row_start = plot_top.floor().max(0.0) as u32;
        let row_end = (plot_bottom.ceil().max(0.0) as u32).min(buf_h.saturating_sub(1));
        let mut seg_idx = 0usize;
        let w = buf_w as usize;

        for ix in col_start..=col_end {
            let x = ix as f64 + 0.5;
            if x < plot_left - 0.5 || x > plot_right + 0.5 {
                continue;
            }
            while seg_idx + 2 < polyline_px.len() && polyline_px[seg_idx + 1].0 < x {
                seg_idx += 1;
            }
            let (x0, y0) = polyline_px[seg_idx];
            let (x1, y1) = polyline_px[seg_idx + 1];
            let curve_y = if (x1 - x0).abs() <= 1e-12 {
                y0.min(y1)
            } else {
                let t = ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                y0 + t * (y1 - y0)
            };
            let fill_top = curve_y.clamp(plot_top, plot_bottom);
            for iy in row_start..=row_end {
                let y = iy as f64 + 0.5;
                if y < fill_top - 0.5 || y > plot_bottom + 0.5 {
                    continue;
                }
                let cov = (y - (fill_top - 0.5))
                    .min((plot_bottom + 0.5) - y)
                    .clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let v_t = ((plot_bottom - y) / plot_h).clamp(0.0, 1.0);
                let alpha = ((0.015 + 0.095 * v_t) * cov) as f32;
                canvas.blend_pixel(iy as usize * w + ix as usize, accent_lin, alpha);
            }
        }
    }

    // Unified single-pass minimum-distance field stroke (eliminates joint artifacts & aliasing).
    let mut min_dist = vec![f32::INFINITY; pixel_count];
    let stroke_half_w = 1.0 * scale;
    let margin = stroke_half_w + RTPC_AA_WIDTH_PX * 0.5 + 1.0;
    let w = buf_w as usize;
    for &[p0, p1] in polyline_px.array_windows::<2>() {
        let min_x = p0.0.min(p1.0) - margin;
        let max_x = p0.0.max(p1.0) + margin;
        let min_y = p0.1.min(p1.1) - margin;
        let max_y = p0.1.max(p1.1) + margin;
        let ix0 = min_x.floor().max(0.0) as u32;
        let ix1 = (max_x.ceil().max(0.0) as u32).min(buf_w.saturating_sub(1));
        let iy0 = min_y.floor().max(0.0) as u32;
        let iy1 = (max_y.ceil().max(0.0) as u32).min(buf_h.saturating_sub(1));
        for iy in iy0..=iy1 {
            let py = iy as f64 + 0.5;
            let row = iy as usize * w;
            for ix in ix0..=ix1 {
                let px = ix as f64 + 0.5;
                let dist = distance_point_to_segment(px, py, p0.0, p0.1, p1.0, p1.1) as f32;
                let slot = &mut min_dist[row + ix as usize];
                if dist < *slot {
                    *slot = dist;
                }
            }
        }
    }
    for (pixel_idx, &d_min) in min_dist.iter().enumerate() {
        if d_min.is_finite() {
            let cov = smoothstep_aa(f64::from(d_min), stroke_half_w, RTPC_AA_WIDTH_PX);
            if cov > 0.0 {
                canvas.blend_pixel(pixel_idx, accent_lin, cov);
            }
        }
    }

    // True circular smoothstep-AA markers centered on exact floating-point vertex coordinates.
    for &(mx, my, is_control_point) in markers_px {
        if is_control_point {
            canvas.draw_aa_disc(mx, my, 5.0 * scale, bg_board_lin, 1.0);
            canvas.draw_aa_disc(mx, my, 4.0 * scale, accent_lin, 1.0);
            canvas.draw_aa_disc(mx, my, 1.8 * scale, bg_input_lin, 1.0);
        } else {
            canvas.draw_aa_disc(mx, my, 4.5 * scale, bg_board_lin, 1.0);
            canvas.draw_aa_disc(mx, my, 3.5 * scale, info_lin, 1.0);
            canvas.draw_aa_disc(mx, my, 1.5 * scale, bg_input_lin, 1.0);
        }
    }

    // Non-mutating hover/scrub probe crosshair + dot.
    if let Some((px, py)) = probe_px {
        canvas.draw_aa_vline(
            px,
            plot_top,
            plot_bottom,
            0.55 * scale,
            accent_border_lin,
            0.75,
        );
        canvas.draw_aa_hline(
            plot_left,
            plot_right,
            py,
            0.55 * scale,
            border_wire_lin,
            0.45,
        );
        canvas.draw_aa_disc(px, py, 5.8 * scale, bg_board_lin, 1.0);
        canvas.draw_aa_disc(px, py, 4.8 * scale, accent_lin, 1.0);
        canvas.draw_aa_disc(px, py, 2.4 * scale, ink_white_lin, 1.0);
    }

    canvas.into_rgba_buffer()
}

#[cfg(test)]
pub fn compute_rtpc_curve_preview(draft: &RtpcBindingEditorState) -> RtpcCurvePreviewView {
    compute_rtpc_curve_preview_with_dpr(draft, draft.canvas_dpr)
}

pub fn compute_rtpc_curve_preview_with_dpr(
    draft: &RtpcBindingEditorState,
    dpr_override: f64,
) -> RtpcCurvePreviewView {
    let curve = match parse_rtpc_draft_curve(draft) {
        Ok(c) => c,
        Err(msg) => return invalid_rtpc_curve_preview(msg),
    };

    let (x_min, x_max) = match &curve {
        RtpcCurve::Preset { min_x, max_x, .. } => (*min_x, *max_x),
        RtpcCurve::Points(pts) => (pts[0].x, pts[pts.len() - 1].x),
    };
    let x_span = x_max - x_min;
    if !x_span.is_finite() || x_span <= 0.0 {
        return invalid_rtpc_curve_preview(
            "Curve X range must be finite and positive.".to_string(),
        );
    }

    let mut samples = Vec::with_capacity(RTPC_CURVE_SAMPLE_SEGMENTS + 1);
    for i in 0..=RTPC_CURVE_SAMPLE_SEGMENTS {
        let t = (i as f64) / (RTPC_CURVE_SAMPLE_SEGMENTS as f64);
        let x = x_min + t * x_span;
        let Some(y) = evaluate_rtpc_curve(&curve, x) else {
            return invalid_rtpc_curve_preview(
                "Unable to evaluate RTPC curve across the X range.".to_string(),
            );
        };
        if !y.is_finite() {
            return invalid_rtpc_curve_preview(
                "RTPC curve produced a non-finite Y value.".to_string(),
            );
        }
        samples.push((x, y));
    }

    let mut y_lo = samples[0].1;
    let mut y_hi = samples[0].1;
    for &(_, y) in &samples[1..] {
        y_lo = y_lo.min(y);
        y_hi = y_hi.max(y);
    }
    match &curve {
        RtpcCurve::Preset { min_y, max_y, .. } => {
            y_lo = y_lo.min(*min_y).min(*max_y);
            y_hi = y_hi.max(*min_y).max(*max_y);
        }
        RtpcCurve::Points(pts) => {
            for pt in pts {
                y_lo = y_lo.min(pt.y);
                y_hi = y_hi.max(pt.y);
            }
        }
    }

    let is_flat = (y_hi - y_lo).abs() <= 1e-12;
    let map_x = |x: f64| -> f64 { RTPC_VIEWBOX_MIN + ((x - x_min) / x_span) * RTPC_VIEWBOX_SPAN };
    let map_y = |y: f64| -> f64 {
        if is_flat {
            50.0
        } else {
            (RTPC_VIEWBOX_MIN + RTPC_VIEWBOX_SPAN)
                - ((y - y_lo) / (y_hi - y_lo)) * RTPC_VIEWBOX_SPAN
        }
    };

    let mut svg_commands = String::with_capacity(samples.len() * 16);
    for (idx, &(x, y)) in samples.iter().enumerate() {
        let sx = map_x(x);
        let sy = map_y(y);
        if !sx.is_finite() || !sy.is_finite() {
            return invalid_rtpc_curve_preview(
                "RTPC curve coordinates overflowed preview bounds.".to_string(),
            );
        }
        if idx == 0 {
            let _ = write!(svg_commands, "M {sx:.2} {sy:.2}");
        } else {
            let _ = write!(svg_commands, " L {sx:.2} {sy:.2}");
        }
    }

    // Exact 1:1 physical pixel coordinate system (uniform safety cap preserves aspect ratio).
    let logical_w = f64::from(
        draft
            .canvas_width
            .clamp(RTPC_CANVAS_MIN_LOGICAL_WIDTH, RTPC_CANVAS_MAX_LOGICAL_WIDTH),
    );
    let logical_h = f64::from(draft.canvas_height.clamp(
        RTPC_CANVAS_MIN_LOGICAL_HEIGHT,
        RTPC_CANVAS_MAX_LOGICAL_HEIGHT,
    ));
    let dpr = if dpr_override.is_finite() {
        dpr_override.clamp(RTPC_CANVAS_MIN_DPR, RTPC_CANVAS_MAX_DPR)
    } else {
        1.0
    };
    let raw_w = logical_w * dpr;
    let raw_h = logical_h * dpr;
    let max_raw = raw_w.max(raw_h);
    let uniform_cap = if max_raw > RTPC_CANVAS_MAX_BUFFER_DIM {
        RTPC_CANVAS_MAX_BUFFER_DIM / max_raw
    } else {
        1.0
    };
    let scale = dpr * uniform_cap;
    let buf_w = (logical_w * scale).round().max(1.0) as u32;
    let buf_h = (logical_h * scale).round().max(1.0) as u32;
    let pad_x = RTPC_CANVAS_PAD_X_LOGICAL * scale;
    let pad_y = RTPC_CANVAS_PAD_Y_LOGICAL * scale;
    let plot_left = pad_x;
    let plot_right = (f64::from(buf_w) - pad_x).max(plot_left + 1.0);
    let plot_top = pad_y;
    let plot_bottom = (f64::from(buf_h) - pad_y).max(plot_top + 1.0);
    let plot_w = plot_right - plot_left;
    let plot_h = plot_bottom - plot_top;

    let map_px = |x: f64| -> f64 { plot_left + ((x - x_min) / x_span) * plot_w };
    let map_py = |y: f64| -> f64 {
        if is_flat {
            plot_top + 0.5 * plot_h
        } else {
            plot_bottom - ((y - y_lo) / (y_hi - y_lo)) * plot_h
        }
    };

    let preset_segments = ((buf_w / 2) as usize).clamp(160, 640);
    let polyline_px: Vec<(f64, f64)> = match &curve {
        RtpcCurve::Preset { .. } => {
            let mut pts = Vec::with_capacity(preset_segments + 1);
            for i in 0..=preset_segments {
                let t = (i as f64) / (preset_segments as f64);
                let x = x_min + t * x_span;
                let Some(y) = evaluate_rtpc_curve(&curve, x) else {
                    return invalid_rtpc_curve_preview(
                        "Unable to evaluate RTPC curve across the X range.".to_string(),
                    );
                };
                if !y.is_finite() {
                    return invalid_rtpc_curve_preview(
                        "RTPC curve produced a non-finite Y value.".to_string(),
                    );
                }
                pts.push((map_px(x), map_py(y)));
            }
            pts
        }
        RtpcCurve::Points(pts) => {
            let mut verts = Vec::with_capacity(pts.len());
            for pt in pts {
                let Some(y) = evaluate_rtpc_curve(&curve, pt.x) else {
                    return invalid_rtpc_curve_preview(
                        "Unable to evaluate RTPC curve at a control point.".to_string(),
                    );
                };
                if !y.is_finite() {
                    return invalid_rtpc_curve_preview(
                        "RTPC curve produced a non-finite Y value.".to_string(),
                    );
                }
                verts.push((map_px(pt.x), map_py(y)));
            }
            verts
        }
    };

    let (markers, markers_px): (Vec<RtpcCurveMarkerView>, Vec<(f64, f64, bool)>) = match &curve {
        RtpcCurve::Points(pts) => {
            let mut views = Vec::with_capacity(pts.len());
            let mut raw = Vec::with_capacity(pts.len());
            for &(mx, my) in &polyline_px {
                views.push(RtpcCurveMarkerView {
                    x_pct: (mx / f64::from(buf_w)) as f32,
                    y_pct: (my / f64::from(buf_h)) as f32,
                    px: mx,
                    py: my,
                    is_control_point: true,
                });
                raw.push((mx, my, true));
            }
            (views, raw)
        }
        RtpcCurve::Preset { .. } => {
            let first_px = polyline_px[0];
            let last_px = polyline_px[polyline_px.len() - 1];
            let views = vec![
                RtpcCurveMarkerView {
                    x_pct: (first_px.0 / f64::from(buf_w)) as f32,
                    y_pct: (first_px.1 / f64::from(buf_h)) as f32,
                    px: first_px.0,
                    py: first_px.1,
                    is_control_point: false,
                },
                RtpcCurveMarkerView {
                    x_pct: (last_px.0 / f64::from(buf_w)) as f32,
                    y_pct: (last_px.1 / f64::from(buf_h)) as f32,
                    px: last_px.0,
                    py: last_px.1,
                    is_control_point: false,
                },
            ];
            let raw = vec![
                (first_px.0, first_px.1, false),
                (last_px.0, last_px.1, false),
            ];
            (views, raw)
        }
    };

    let (probe_active, probe_x_pct, probe_y_pct, probe_label, probe_px) = if let Some(u) =
        draft.probe_u
        && u.is_finite()
    {
        let u_clamped = u.clamp(0.0, 1.0);
        let px = x_min + u_clamped * x_span;
        if let Some(py) = evaluate_rtpc_curve(&curve, px)
            && py.is_finite()
        {
            let pbx = map_px(px);
            let pby = map_py(py);
            (
                true,
                (pbx / f64::from(buf_w)) as f32,
                (pby / f64::from(buf_h)) as f32,
                format!(
                    "x={} -> y={}",
                    format_rtpc_number(px),
                    format_rtpc_number(py)
                ),
                Some((pbx, pby)),
            )
        } else {
            (false, 0.0, 0.0, String::new(), None)
        }
    } else {
        (false, 0.0, 0.0, String::new(), None)
    };

    let image = Some(render_rtpc_curve_rgba(
        buf_w,
        buf_h,
        scale,
        plot_left,
        plot_right,
        plot_top,
        plot_bottom,
        &polyline_px,
        &markers_px,
        probe_px,
    ));

    RtpcCurvePreviewView {
        valid: true,
        error_message: String::new(),
        svg_commands,
        x_range_label: format!(
            "X: {}..{}",
            format_rtpc_number(x_min),
            format_rtpc_number(x_max)
        ),
        y_range_label: format!(
            "Y: {}..{}",
            format_rtpc_number(y_lo),
            format_rtpc_number(y_hi)
        ),
        y_max_label: format_rtpc_number(y_hi),
        y_min_label: format_rtpc_number(y_lo),
        markers,
        image,
        probe_active,
        probe_x_pct,
        probe_y_pct,
        probe_label,
    }
}

fn rtpc_target_quirk_hint(ctx: RtpcEditorContext, target: RtpcTargetProperty) -> &'static str {
    match ctx {
        RtpcEditorContext::Bus | RtpcEditorContext::SnapshotBus => match target {
            RtpcTargetProperty::Pan | RtpcTargetProperty::Pitch => {
                "Runtime quirk: on buses, pan and pitch RTPC targets are no-ops in SceneGrid Console."
            }
            RtpcTargetProperty::SendLevel => {
                "Runtime note: sendLevel modulates an existing non-zero static send to sendTargetBus."
            }
            RtpcTargetProperty::Gain | RtpcTargetProperty::FilterFrequency => "",
        },
        RtpcEditorContext::Sound => match target {
            RtpcTargetProperty::FilterFrequency => {
                "Runtime quirk: config-driven sound voices have no filter; filterFrequency is ignored at runtime."
            }
            RtpcTargetProperty::SendLevel => {
                "Runtime quirk: sound instances ignore sendLevel RTPC bindings at runtime."
            }
            RtpcTargetProperty::Pan => {
                "Runtime note: sound pan RTPC requires hasPanner=true without 3D spatial enabled."
            }
            RtpcTargetProperty::Gain | RtpcTargetProperty::Pitch => "",
        },
    }
}

pub fn sanitize_path_input(raw: &str) -> String {
    let mut trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
    }
    trimmed.to_string()
}

pub fn derive_wav_batch_stem(raw_path: &str) -> Result<String, String> {
    let cleaned = sanitize_path_input(raw_path);
    if cleaned.is_empty() {
        return Err("Selected WAV file path is empty.".to_string());
    }
    let file_name = cleaned.rsplit(['/', '\\']).next().unwrap_or("").trim();
    if file_name.len() <= 4 || !file_name[file_name.len() - 4..].eq_ignore_ascii_case(".wav") {
        return Err(format!(
            "Skipped '{file_name}': batch import only accepts .wav files."
        ));
    }
    let raw_stem = &file_name[..file_name.len() - 4];
    let mut normalized = String::with_capacity(raw_stem.len());
    let mut prev_underscore = false;
    for ch in raw_stem.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            normalized.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !normalized.is_empty() {
            normalized.push('_');
            prev_underscore = true;
        }
    }
    while normalized.ends_with('_') {
        normalized.pop();
    }
    if normalized.is_empty()
        || !normalized
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(format!(
            "Skipped '{file_name}': could not derive a valid single-dot stem."
        ));
    }
    Ok(normalized)
}

pub fn json_escape_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

const MCP_FALLBACK_COMMAND: &str = "studio-mcp";
const MCP_BINARY_NAME: &str = if cfg!(windows) {
    "studio-mcp.exe"
} else {
    "studio-mcp"
};

fn strip_windows_verbatim_prefix(path: &str) -> String {
    if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = path.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        path.to_string()
    }
}

pub fn resolve_mcp_command_from_exe(current_exe: Option<&Path>) -> (String, bool) {
    if let Some(dir) = current_exe.and_then(Path::parent)
        && !dir.is_empty()
    {
        let candidate = dir.join(MCP_BINARY_NAME);
        if candidate.is_file() {
            return (
                strip_windows_verbatim_prefix(&candidate.to_string_lossy()),
                true,
            );
        }
    }
    (MCP_FALLBACK_COMMAND.to_string(), false)
}

pub fn format_mcp_config_snippet(command: &str, project_dir: Option<&Path>) -> String {
    let command = if command.trim().is_empty() {
        MCP_FALLBACK_COMMAND
    } else {
        command
    };
    let workspace = match project_dir {
        Some(dir) if !dir.is_empty() => dir.to_string_lossy().into_owned(),
        _ => "<project-dir>".to_string(),
    };
    let escaped_command = json_escape_string(command);
    let escaped_workspace = json_escape_string(&workspace);
    format!(
        "{{\n  \"mcpServers\": {{\n    \"scenegrid-studio\": {{\n      \"command\": \"{escaped_command}\",\n      \"args\": [\"--workspace\", \"{escaped_workspace}\"]\n    }}\n  }}\n}}"
    )
}

fn optional_trimmed(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn parse_comma_separated_list(
    raw: &str,
    label: &str,
    example: &str,
) -> Result<Vec<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for segment in trimmed.split(',') {
        let token = segment.trim();
        if token.is_empty() {
            return Err(format!(
                "{label} contains an empty entry; use comma-separated values (e.g., {example})."
            ));
        }
        items.push(token.to_string());
    }
    Ok(items)
}

fn parse_ducking_targets(raw: &str) -> Result<Option<DuckingTarget>, String> {
    let mut buses = parse_comma_separated_list(
        raw,
        "Ducking Target Bus(es)",
        "'music' or 'music, ambience'",
    )?;
    if buses.is_empty() {
        Ok(None)
    } else if buses.len() == 1 {
        Ok(Some(DuckingTarget::Single(buses.remove(0))))
    } else {
        Ok(Some(DuckingTarget::Multiple(buses)))
    }
}

fn parse_biquad_filter(
    filter_type: BiquadFilterType,
    freq_raw: &str,
    q_raw: &str,
) -> Result<BusFilterConfig, String> {
    let frequency = parse_required_f64(freq_raw, "Filter frequency (Hz)")?;
    let q = parse_optional_f64(q_raw, "Filter Q")?;
    Ok(BusFilterConfig::biquad(filter_type, frequency, q))
}

fn parse_reverb_filter(time_raw: &str, decay_raw: &str) -> Result<BusFilterConfig, String> {
    let reverb_time = parse_optional_f64(time_raw, "Reverb time (s)")?;
    let reverb_decay = parse_optional_f64(decay_raw, "Reverb decay")?;
    Ok(BusFilterConfig::reverb(reverb_time, reverb_decay))
}

fn parse_required_f64(raw: &str, label: &str) -> Result<f64, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("{label} is required and must be a finite number."));
    }
    let val: f64 = trimmed
        .parse()
        .map_err(|_| format!("{label} '{trimmed}' is not a valid number."))?;
    if !val.is_finite() {
        return Err(format!("{label} must be finite."));
    }
    Ok(val)
}

fn parse_optional_f64(raw: &str, label: &str) -> Result<Option<f64>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let val: f64 = trimmed
        .parse()
        .map_err(|_| format!("{label} '{trimmed}' is not a valid number."))?;
    if !val.is_finite() {
        return Err(format!("{label} must be finite."));
    }
    Ok(Some(val))
}

fn parse_optional_range(
    min_raw: &str,
    max_raw: &str,
    label: &str,
) -> Result<Option<[f64; 2]>, String> {
    let min_trimmed = min_raw.trim();
    let max_trimmed = max_raw.trim();
    if min_trimmed.is_empty() && max_trimmed.is_empty() {
        return Ok(None);
    }
    if min_trimmed.is_empty() || max_trimmed.is_empty() {
        return Err(format!(
            "{label} requires both min and max values (or leave both blank)."
        ));
    }
    let min_val = parse_required_f64(min_trimmed, &format!("{label} min"))?;
    let max_val = parse_required_f64(max_trimmed, &format!("{label} max"))?;
    Ok(Some([min_val, max_val]))
}

fn parse_optional_u32(raw: &str, label: &str) -> Result<Option<u32>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<u32>()
        .map(Some)
        .map_err(|_| format!("{label} '{trimmed}' must be a positive whole number (e.g., 32)."))
}

fn parse_optional_u64(raw: &str, label: &str) -> Result<Option<u64>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed.parse::<u64>().map(Some).map_err(|_| {
        format!("{label} '{trimmed}' must be a non-negative whole number (0 or greater).")
    })
}

fn format_opt_f64(v: Option<f64>) -> String {
    v.map_or_default(|val| val.to_string())
}

fn format_opt_display<T: ToString>(v: Option<T>) -> String {
    v.map_or_default(|val| val.to_string())
}

fn invalid_export_diagnostic(field_path: &str, message: String) -> DiagnosticView {
    DiagnosticView {
        severity: "error".to_string(),
        code: "invalid_export_setting".to_string(),
        entity_type: "project".to_string(),
        entity_id: "project".to_string(),
        field_path: field_path.to_string(),
        message,
    }
}

fn invalid_metadata_diagnostic(field_path: &str, message: String) -> DiagnosticView {
    DiagnosticView {
        severity: "error".to_string(),
        code: "invalid_metadata_setting".to_string(),
        entity_type: "project".to_string(),
        entity_id: "project".to_string(),
        field_path: field_path.to_string(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_test_wav(channels: u16, sample_rate: u32, bits: u16, frames: usize) -> Vec<u8> {
        let block_align = channels * (bits / 8);
        let byte_rate = sample_rate * u32::from(block_align);
        let data_size = frames * usize::from(block_align);
        let riff_size = 4 + 24 + 8 + data_size;
        let mut out = Vec::with_capacity(8 + riff_size);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(riff_size as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data_size as u32).to_le_bytes());
        out.resize(out.len() + data_size, 0x1Au8);
        out
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!(
            "scenegrid-studio-ui-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn desktop_controller_smoke_workflow_exercises_save_open_preflight_plan_and_export() {
        let root = temp_dir("smoke");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 48_000)).unwrap();

        let proj_path = root.join("smoke.studio.json");
        let out_dir = root.join("dist");

        let mut ctrl = DesktopController::new();
        ctrl.project_name_input = "UI Smoke Project".to_string();
        ctrl.target_console_version_input = "0.3.0".to_string();
        ctrl.apply_metadata();

        // Save As first so relative WAV path resolves against smoke.studio.json.
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            send_target: String::new(),
            send_gain: String::new(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.sound_form = SoundFormState {
            id: "ping".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/ping.wav".to_string(),
            stem: String::new(),
            bank_id: "core".to_string(),
            priority_index: 0,
            is_loop: false,
            chunk_loop: false,
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.snapshot_form = SnapshotFormState {
            id: "quiet".to_string(),
            bus_id: "master".to_string(),
            gain: "0.5".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_gain();

        ctrl.event_form = EventFormState {
            id: "play_ping".to_string(),
            action_index: 0,
            target: "ping".to_string(),
            allow_tail: false,
            fade_out: String::new(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();

        ctrl.packaging_mode_index = 1; // Split JSON
        ctrl.emit_cli_handoff = true;
        ctrl.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        ctrl.apply_export_settings();
        ctrl.save_project();
        assert!(!ctrl.status_is_error);

        // Reopen into a fresh controller and run preflight + dry-run plan + export.
        let mut reopened = DesktopController::new();
        reopened.project_path_input = proj_path.to_string_lossy().into_owned();
        reopened.open_project();
        assert!(!reopened.status_is_error);

        reopened.run_preflight();
        assert!(!reopened.status_is_error);
        assert_eq!(reopened.diagnostics.len(), 0);

        reopened.plan_export();
        assert!(!reopened.status_is_error);
        assert!(!out_dir.exists());

        reopened.export_package();
        assert!(!reopened.status_is_error);
        assert!(out_dir.join("buses.json").is_file());
        assert!(out_dir.join("aliases.json").is_file());
        assert!(out_dir.join("assets/ping.wav").is_file());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_surfaces_validation_failures_without_writing() {
        let root = temp_dir("neg");
        let out_dir = root.join("blocked_out");

        let mut ctrl = DesktopController::new();
        ctrl.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        ctrl.export_package();

        assert!(ctrl.status_is_error);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "no_buses_defined")
        );
        assert!(!out_dir.exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_sanitizes_quoted_paths_and_rejects_directories_cleanly() {
        let root = temp_dir("quotes");
        let proj_path = root.join("quoted.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = format!("  \"{}\"  ", proj_path.display());
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);
        assert!(proj_path.is_file());

        let mut opener = DesktopController::new();
        opener.project_path_input = root.to_string_lossy().into_owned();
        opener.open_project();
        assert!(opener.status_is_error);
        assert!(opener.status_banner.contains("is a directory"));

        opener.project_path_input = format!("\"{}\"", proj_path.display());
        opener.open_project();
        assert!(!opener.status_is_error);
        assert_eq!(opener.project_path_input, proj_path.to_string_lossy());

        let _ = fs::remove_dir_all(&root);
    }

    fn make_raw_wav(
        audio_format: u16,
        channels: u16,
        sample_rate: u32,
        bits: u16,
        frames: usize,
    ) -> Vec<u8> {
        let block_align = channels * (bits / 8);
        let byte_rate = sample_rate * u32::from(block_align);
        let data_size = frames * usize::from(block_align);
        let riff_size = 4 + 24 + 8 + data_size;
        let mut out = Vec::with_capacity(8 + riff_size);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(riff_size as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&audio_format.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data_size as u32).to_le_bytes());
        out.resize(out.len() + data_size, 0x2Bu8);
        out
    }

    #[test]
    fn desktop_controller_full_mvp_combined_json_workflow_and_relative_paths() {
        let root = temp_dir("mvp-combined");
        let wav_bytes = make_raw_wav(1, 2, 48_000, 16, 48_000);
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, &wav_bytes).unwrap();

        let proj_path = root.join("dungeon.studio.json");
        let out_dir = root.join("export_combined");

        let mut ctrl = DesktopController::new();
        assert!(!ctrl.has_unsaved_changes);

        ctrl.project_name_input = "MVP Combined".to_string();
        ctrl.target_console_version_input = "0.3.0".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);

        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        // Master bus + SFX bus with send -> master
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            send_target: String::new(),
            send_gain: String::new(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.85".to_string(),
            send_target: "master".to_string(),
            send_gain: "0.6".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        // Leaf sound + relative WAV + bank + snapshot + event
        ctrl.sound_form = SoundFormState {
            id: "ping".to_string(),
            bus_id: "sfx".to_string(),
            source_path: "raw/ping.wav".to_string(),
            stem: String::new(),
            bank_id: "core".to_string(),
            priority_index: 1,
            is_loop: false,
            chunk_loop: false,
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.snapshot_form = SnapshotFormState {
            id: "duck".to_string(),
            bus_id: "sfx".to_string(),
            gain: "0.35".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_gain();

        ctrl.event_form = EventFormState {
            id: "play_ping".to_string(),
            action_index: 0,
            target: "ping".to_string(),
            allow_tail: false,
            fade_out: String::new(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();

        ctrl.packaging_mode_index = 0; // Combined JSON
        ctrl.asset_base_url_input = "assets".to_string();
        ctrl.emit_cli_handoff = false;
        ctrl.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        ctrl.apply_export_settings();
        assert!(ctrl.has_unsaved_changes);
        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        // Reopen into fresh controller -> relative WAV resolves cleanly -> Plan -> Export
        let mut reopened = DesktopController::new();
        assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!reopened.has_unsaved_changes);
        assert!(reopened.diagnostics.is_empty());
        assert!(reopened.snapshot.assets[0].pcm_mib_display.contains("MiB"));

        reopened.plan_export();
        assert!(!reopened.status_is_error);
        assert!(!out_dir.exists());
        assert!(!reopened.has_unsaved_changes);

        reopened.export_package();
        assert!(!reopened.status_is_error);
        assert!(out_dir.join("scenegrid.config.json").is_file());
        assert!(out_dir.join("sound-manifest.json").is_file());
        assert!(out_dir.join("audio-sizes.json").is_file());
        assert_eq!(
            fs::read(out_dir.join("assets/ping.wav")).unwrap(),
            wav_bytes
        );

        let cfg_text = fs::read_to_string(out_dir.join("scenegrid.config.json")).unwrap();
        assert!(!cfg_text.contains("studio_format_version"));
        assert!(!cfg_text.contains("MVP Combined"));
        assert!(!cfg_text.contains("raw/ping.wav"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_full_entity_list_crud_including_bus_sends() {
        let root = temp_dir("crud");
        let wav_bytes = make_raw_wav(1, 1, 48_000, 16, 4_800);
        fs::create_dir_all(root.join("raw")).unwrap();
        fs::write(root.join("raw/hit.wav"), &wav_bytes).unwrap();

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = root.join("crud.studio.json").to_string_lossy().into_owned();
        ctrl.save_project_as();

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            send_target: String::new(),
            send_gain: String::new(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "fx".to_string(),
            gain: "0.9".to_string(),
            send_target: "master".to_string(),
            send_gain: "0.5".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert_eq!(ctrl.snapshot.buses.len(), 2);

        // Removing send with empty target gives helpful banner
        ctrl.remove_bus_send("fx", "");
        assert!(ctrl.status_is_error);

        ctrl.select_bus("fx");
        assert_eq!(ctrl.bus_form.send_target, "master");
        ctrl.remove_bus_send("fx", "master");
        assert!(!ctrl.status_is_error);
        assert!(ctrl.bus_form.send_target.is_empty());
        assert!(
            ctrl.snapshot
                .buses
                .iter()
                .find(|b| b.id == "fx")
                .unwrap()
                .sends
                .is_empty()
        );

        // Add then remove asset, sound, bank, snapshot, event, bus
        ctrl.asset_form = AssetFormState {
            stem: "hit".to_string(),
            source_path: "raw/hit.wav".to_string(),
        };
        ctrl.save_asset();
        assert_eq!(ctrl.snapshot.assets.len(), 1);
        ctrl.validate_asset("hit");
        assert!(!ctrl.status_is_error);

        ctrl.sound_form = SoundFormState {
            id: "hit".to_string(),
            bus_id: "fx".to_string(),
            source_path: "raw/hit.wav".to_string(),
            stem: "hit".to_string(),
            bank_id: "main".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        assert_eq!(ctrl.snapshot.sounds.len(), 1);
        assert_eq!(ctrl.snapshot.banks.len(), 1);

        ctrl.snapshot_form = SnapshotFormState {
            id: "pause".to_string(),
            bus_id: "fx".to_string(),
            gain: "0.2".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_gain();
        assert_eq!(ctrl.snapshot.snapshots.len(), 1);

        ctrl.event_form = EventFormState {
            id: "on_hit".to_string(),
            action_index: 0,
            target: "hit".to_string(),
            allow_tail: false,
            fade_out: String::new(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();
        assert_eq!(ctrl.snapshot.events.len(), 1);

        ctrl.remove_event("on_hit");
        assert!(ctrl.snapshot.events.is_empty());
        ctrl.remove_snapshot("pause");
        assert!(ctrl.snapshot.snapshots.is_empty());
        ctrl.remove_bank("main");
        assert!(ctrl.snapshot.banks.is_empty());
        ctrl.remove_sound("hit");
        assert!(ctrl.snapshot.sounds.is_empty());
        ctrl.remove_asset("hit");
        assert!(ctrl.snapshot.assets.is_empty());
        ctrl.remove_bus("fx");
        assert_eq!(ctrl.snapshot.buses.len(), 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_unsaved_changes_guard_handles_save_discard_and_cancel() {
        let root = temp_dir("unsaved-guard");
        let saved_a = root.join("a.studio.json");
        let saved_b = root.join("b.studio.json");

        // Prepare saved project B on disk first.
        let mut prep = DesktopController::new();
        prep.project_name_input = "Project B".to_string();
        prep.apply_metadata();
        prep.project_path_input = saved_b.to_string_lossy().into_owned();
        prep.save_project_as();
        assert!(!prep.status_is_error);

        // Work on Project A
        let mut ctrl = DesktopController::new();
        assert!(!ctrl.has_unsaved_changes);
        assert!(ctrl.request_close_window());

        // Edit marks dirty; unchanged export apply/plan does not falsely re-dirty after save.
        ctrl.project_name_input = "Project A".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);

        // Failed Save inside Close guard keeps pending action intact.
        assert!(!ctrl.request_close_window());
        assert_eq!(
            ctrl.pending_unsaved_action,
            Some(PendingProjectAction::CloseWindow)
        );
        assert!(!ctrl.confirm_unsaved_save());
        assert!(ctrl.status_is_error);
        assert_eq!(
            ctrl.pending_unsaved_action,
            Some(PendingProjectAction::CloseWindow)
        );

        // Cancel clears prompt while keeping edits.
        ctrl.confirm_unsaved_cancel();
        assert!(ctrl.pending_unsaved_action.is_none());
        assert!(ctrl.has_unsaved_changes);

        // Request Open -> Save completes after setting valid path.
        assert!(!ctrl.request_open_project(Some(saved_b.to_string_lossy().into_owned())));
        std::assert_matches!(
            ctrl.pending_unsaved_action,
            Some(PendingProjectAction::OpenProject(_))
        );
        ctrl.project_path_input = saved_a.to_string_lossy().into_owned();
        assert!(!ctrl.confirm_unsaved_save()); // opens B instead of closing
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_name_input, "Project B");
        assert!(saved_a.is_file());

        // Unchanged apply_metadata / apply_export_settings leave project clean.
        ctrl.apply_metadata();
        ctrl.apply_export_settings();
        assert!(!ctrl.has_unsaved_changes);

        // Dirty -> Request New -> Discard resets cleanly.
        ctrl.bus_form.id = "sfx".to_string();
        ctrl.save_bus();
        assert!(ctrl.has_unsaved_changes);
        ctrl.request_new_project();
        assert_eq!(
            ctrl.pending_unsaved_action,
            Some(PendingProjectAction::NewProject)
        );
        assert!(!ctrl.confirm_unsaved_discard());
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_name_input, "Untitled Project");

        // Dirty -> Close -> Discard allows close once.
        ctrl.bus_form.id = "sfx".to_string();
        ctrl.save_bus();
        assert!(!ctrl.request_close_window());
        assert!(ctrl.confirm_unsaved_discard());
        assert!(ctrl.request_close_window());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_wav_diagnostic_lifecycle_missing_unsupported_then_fixed() {
        let root = temp_dir("wav-diag-lifecycle");
        let wav_path = root.join("raw/tone.wav");

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = root.join("diag.studio.json").to_string_lossy().into_owned();
        ctrl.save_project_as();

        ctrl.bus_form.id = "master".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();

        ctrl.sound_form = SoundFormState {
            id: "tone".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/tone.wav".to_string(),
            stem: "tone".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        // 1. Missing WAV reports actionable asset_source_missing, never placeholder invalid_wav_metadata.
        assert!(ctrl.diagnostics.iter().any(|d| {
            d.code == "asset_source_missing"
                && d.entity_id == "tone"
                && d.field_path == "assets.tone.source_path"
        }));
        assert!(
            !ctrl
                .diagnostics
                .iter()
                .any(|d| d.code == "invalid_wav_metadata")
        );

        // 2. Write IEEE float (non-PCM tag 3) WAV -> preflight surfaces unsupported_wav_format.
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_raw_wav(3, 1, 48_000, 32, 1024)).unwrap();
        ctrl.run_preflight();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "unsupported_wav_format" && d.entity_id == "tone")
        );

        // 3. Replace with valid 16-bit PCM WAV -> save_asset + run_preflight clears all diagnostics cleanly.
        fs::write(&wav_path, make_raw_wav(1, 1, 48_000, 16, 4_800)).unwrap();
        ctrl.asset_form = AssetFormState {
            stem: "tone".to_string(),
            source_path: "raw/tone.wav".to_string(),
        };
        ctrl.save_asset();
        ctrl.run_preflight();
        assert!(!ctrl.status_is_error);
        assert!(
            ctrl.diagnostics.is_empty(),
            "expected clean diagnostics after fixing WAV, got {:?}",
            ctrl.diagnostics
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_rejects_multi_action_event_edit_and_preserves_actions() {
        let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../studio-core/tests/fixtures/multi-bus-basic/project.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = fixture_path.to_string_lossy().into_owned();
        ctrl.open_project();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        let original_events = ctrl.snapshot.events.clone();
        let ui_click = original_events
            .iter()
            .find(|evt| evt.id == "ui_click")
            .expect("multi-bus-basic fixture defines ui_click event");
        assert_eq!(ui_click.actions.len(), 2);

        ctrl.event_form = EventFormState {
            id: "ui_click".to_string(),
            action_index: 0,
            target: "ambient_loop".to_string(),
            allow_tail: false,
            fade_out: String::new(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();

        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert!(ctrl.diagnostics.iter().any(|d| {
            d.code == "unsupported_multi_action_event_edit"
                && d.entity_type == "event"
                && d.entity_id == "ui_click"
                && d.field_path == "events.ui_click.actions"
                && d.message.contains("single-action")
        }));
        assert_eq!(ctrl.snapshot.events, original_events);

        // Creating and editing a single-action event still succeeds without affecting ui_click.
        ctrl.event_form = EventFormState {
            id: "play_click_only".to_string(),
            action_index: 0,
            target: "click_sfx".to_string(),
            allow_tail: false,
            fade_out: String::new(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(
            ctrl.snapshot
                .events
                .iter()
                .find(|evt| evt.id == "ui_click")
                .unwrap(),
            ui_click
        );
        assert_eq!(
            ctrl.snapshot
                .events
                .iter()
                .find(|evt| evt.id == "play_click_only")
                .unwrap()
                .actions
                .len(),
            1
        );
    }

    #[test]
    fn desktop_controller_removes_snapshot_bus_override_refreshes_diagnostics_and_guards_errors() {
        let root = temp_dir("snap-override-remove");
        let wav_path = root.join("raw-assets/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_raw_wav(1, 1, 48_000, 16, 4_800)).unwrap();

        let proj_path = root.join("snap_override.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();

        for bus_id in ["master", "sfx"] {
            ctrl.bus_form = BusFormState {
                id: bus_id.to_string(),
                gain: "1.0".to_string(),
                send_target: String::new(),
                send_gain: String::new(),
                ..BusFormState::default()
            };
            ctrl.save_bus();
        }
        ctrl.sound_form = SoundFormState {
            id: "ping".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw-assets/ping.wav".to_string(),
            stem: String::new(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        // Snapshot with master, sfx, and an unknown bus override (triggers unknown_bus_reference).
        ctrl.snapshot_form = SnapshotFormState {
            id: "quiet".to_string(),
            bus_id: "master".to_string(),
            gain: "0.5".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_gain();
        ctrl.snapshot_form = SnapshotFormState {
            id: "quiet".to_string(),
            bus_id: "sfx".to_string(),
            gain: "0.25".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_gain();
        ctrl.snapshot_form = SnapshotFormState {
            id: "quiet".to_string(),
            bus_id: "ghost_bus".to_string(),
            gain: "0.1".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_gain();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "unknown_bus_reference" && d.entity_id == "quiet")
        );

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        let before_err_snapshots = ctrl.snapshot.snapshots.clone();

        // Validation guards: empty inputs, missing snapshot, and missing override fail cleanly without mutating or dirtying.
        ctrl.remove_snapshot_bus_gain("quiet", "");
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.snapshots, before_err_snapshots);

        ctrl.remove_snapshot_bus_gain("missing_snap", "master");
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.snapshots, before_err_snapshots);

        ctrl.remove_snapshot_bus_gain("quiet", "unconfigured_bus");
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.snapshots, before_err_snapshots);

        // Removing the bad override clears the unknown_bus_reference diagnostic and marks dirty.
        ctrl.select_snapshot("quiet");
        assert_eq!(ctrl.snapshot_form.bus_id, "ghost_bus");
        ctrl.remove_snapshot_bus_gain("quiet", "ghost_bus");
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert!(
            !ctrl
                .diagnostics
                .iter()
                .any(|d| d.code == "unknown_bus_reference")
        );
        assert_eq!(ctrl.snapshot_form.bus_id, "master");
        assert_eq!(
            ctrl.snapshot.snapshots[0].bus_gains,
            vec![
                ("master".to_string(), Some(0.5)),
                ("sfx".to_string(), Some(0.25)),
            ]
        );
        assert_eq!(ctrl.snapshot.buses.len(), 2);

        // Removing remaining overrides leaves the snapshot present with an empty override list.
        ctrl.remove_snapshot_bus_gain("quiet", "master");
        assert_eq!(
            ctrl.snapshot.snapshots[0].bus_gains,
            vec![("sfx".to_string(), Some(0.25))]
        );
        ctrl.remove_snapshot_bus_gain("quiet", "sfx");
        assert_eq!(ctrl.snapshot.snapshots.len(), 1);
        assert!(ctrl.snapshot.snapshots[0].bus_gains.is_empty());
        assert!(ctrl.snapshot_form.bus_id.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_runtime_export_settings_validation_dirty_state_and_export_modes() {
        let root = temp_dir("runtime-export-settings");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        // 1 sec stereo 48 kHz = ~0.366 MiB decoded float32 PCM
        fs::write(&wav_path, make_test_wav(2, 48_000, 16, 48_000)).unwrap();

        let proj_path = root.join("runtime_ui.studio.json");
        let out_combined = root.join("out_combined");
        let out_split = root.join("out_split");
        let out_ts = root.join("out_ts");

        let mut ctrl = DesktopController::new();
        assert!(ctrl.ram_quota_mb_input.is_empty());
        assert!(ctrl.global_voice_limit_input.is_empty());
        assert!(ctrl.seed_input.is_empty());

        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            send_target: String::new(),
            send_gain: String::new(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.sound_form = SoundFormState {
            id: "ping".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/ping.wav".to_string(),
            stem: String::new(),
            bank_id: "core".to_string(),
            priority_index: 1, // high priority for RAM quota test
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        // Updating each setting via controller sets summary and marks project dirty.
        ctrl.ram_quota_mb_input = " 16.5 ".to_string();
        ctrl.global_voice_limit_input = " 24 ".to_string();
        ctrl.seed_input = " 0 ".to_string();
        ctrl.export_output_dir_input = out_combined.to_string_lossy().into_owned();
        ctrl.apply_export_settings();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.ram_quota_mb_input, "16.5");
        assert_eq!(ctrl.global_voice_limit_input, "24");
        assert_eq!(ctrl.seed_input, "0");
        assert_eq!(ctrl.snapshot.summary.ram_quota_mb, Some(16.5));
        assert_eq!(ctrl.snapshot.summary.global_voice_limit, Some(24));
        assert_eq!(ctrl.snapshot.summary.seed, Some(0));

        // Save cleanly resets dirty flag.
        ctrl.save_project();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        // Re-applying unchanged export settings (even with whitespace) keeps dirty flag false.
        ctrl.ram_quota_mb_input = " 16.5 ".to_string();
        ctrl.global_voice_limit_input = " 24 ".to_string();
        ctrl.seed_input = " 0 ".to_string();
        ctrl.apply_export_settings();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        // Invalid inputs for each setting fail cleanly without mutating summary or marking dirty.
        let invalid_cases = [
            ("abc", "24", "0", "export_settings.ram_quota_mb"),
            ("0", "24", "0", "export_settings.ram_quota_mb"),
            ("-4.2", "24", "0", "export_settings.ram_quota_mb"),
            ("NaN", "24", "0", "export_settings.ram_quota_mb"),
            (
                "16.5",
                "not-an-int",
                "0",
                "export_settings.global_voice_limit",
            ),
            ("16.5", "0", "0", "export_settings.global_voice_limit"),
            ("16.5", "-3", "0", "export_settings.global_voice_limit"),
            ("16.5", "12.5", "0", "export_settings.global_voice_limit"),
            ("16.5", "24", "bad-seed", "export_settings.seed"),
            ("16.5", "24", "-1", "export_settings.seed"),
            ("16.5", "24", "1.5", "export_settings.seed"),
            (
                "16.5",
                "24",
                "999999999999999999999999",
                "export_settings.seed",
            ),
        ];

        for (bad_ram, bad_voices, bad_seed, expected_field) in invalid_cases {
            ctrl.ram_quota_mb_input = bad_ram.to_string();
            ctrl.global_voice_limit_input = bad_voices.to_string();
            ctrl.seed_input = bad_seed.to_string();
            ctrl.export_output_dir_input = out_combined.to_string_lossy().into_owned();
            ctrl.plan_export();

            assert!(
                ctrl.status_is_error,
                "expected error for ({bad_ram}, {bad_voices}, {bad_seed})"
            );
            assert!(!ctrl.has_unsaved_changes);
            assert!(
                ctrl.diagnostics
                    .iter()
                    .any(|d| d.code == "invalid_export_setting" && d.field_path == expected_field),
                "expected invalid_export_setting on {expected_field}, got {:?}",
                ctrl.diagnostics
            );
            assert_eq!(ctrl.snapshot.summary.ram_quota_mb, Some(16.5));
            assert_eq!(ctrl.snapshot.summary.global_voice_limit, Some(24));
            assert_eq!(ctrl.snapshot.summary.seed, Some(0));
            assert!(!out_combined.exists());
        }

        // Open saved project in fresh controller and verify UI form inputs initialize from stored values.
        let mut reopened = DesktopController::new();
        reopened.project_path_input = proj_path.to_string_lossy().into_owned();
        reopened.open_project();
        assert!(!reopened.status_is_error);
        assert_eq!(reopened.ram_quota_mb_input, "16.5");
        assert_eq!(reopened.global_voice_limit_input, "24");
        assert_eq!(reopened.seed_input, "0");
        assert_eq!(reopened.snapshot.summary.ram_quota_mb, Some(16.5));
        assert_eq!(reopened.snapshot.summary.global_voice_limit, Some(24));
        assert_eq!(reopened.snapshot.summary.seed, Some(0));

        // Combined JSON dry-run & export omit the non-Combined [NOTE] and write scalars to scenegrid.config.json.
        reopened.packaging_mode_index = 0;
        reopened.export_output_dir_input = out_combined.to_string_lossy().into_owned();
        reopened.plan_export();
        assert!(!reopened.status_is_error);
        assert!(
            !reopened
                .export_preview_lines
                .iter()
                .any(|line| line.starts_with("[NOTE]"))
        );
        reopened.export_package();
        assert!(!reopened.status_is_error);
        let combined_text = fs::read_to_string(out_combined.join("scenegrid.config.json")).unwrap();
        assert!(combined_text.contains("\"ramQuotaMb\": 16.5"));
        assert!(combined_text.contains("\"globalVoiceLimit\": 24"));
        assert!(combined_text.contains("\"seed\": 0"));

        // Split JSON & TS Barrel communicate scalar omission in preview/export output while keeping contract files intact.
        for (mode_idx, out_dir, label) in [
            (1, &out_split, "Split JSON"),
            (2, &out_ts, "ES / TypeScript Barrel"),
        ] {
            reopened.packaging_mode_index = mode_idx;
            reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
            reopened.plan_export();
            assert!(!reopened.status_is_error);
            assert!(
                reopened
                    .export_preview_lines
                    .iter()
                    .any(|line| line.starts_with("[NOTE]") && line.contains(label)),
                "expected omission note for {label}, got {:?}",
                reopened.export_preview_lines
            );
            reopened.export_package();
            assert!(!reopened.status_is_error);
            assert!(
                reopened
                    .export_preview_lines
                    .iter()
                    .any(|line| line.starts_with("[NOTE]") && line.contains(label))
            );
            assert!(!out_dir.join("scenegrid.config.json").exists());
        }

        // Lowering ram_quota_mb below high-priority PCM MiB triggers ram_quota_breach and blocks export even in Split mode.
        reopened.packaging_mode_index = 1;
        reopened.ram_quota_mb_input = "0.1".to_string();
        reopened.export_output_dir_input =
            root.join("blocked_quota").to_string_lossy().into_owned();
        reopened.export_package();
        assert!(reopened.status_is_error);
        assert!(
            reopened
                .diagnostics
                .iter()
                .any(|d| d.code == "ram_quota_breach")
        );
        assert!(!root.join("blocked_quota").exists());

        // Clearing runtime scalars resets them to None and new_project() clears UI inputs cleanly.
        reopened.ram_quota_mb_input.clear();
        reopened.global_voice_limit_input.clear();
        reopened.seed_input.clear();
        reopened.apply_export_settings();
        assert!(!reopened.status_is_error);
        assert_eq!(reopened.snapshot.summary.ram_quota_mb, None);
        assert_eq!(reopened.snapshot.summary.global_voice_limit, None);
        assert_eq!(reopened.snapshot.summary.seed, None);

        reopened.new_project();
        assert!(reopened.ram_quota_mb_input.is_empty());
        assert!(reopened.global_voice_limit_input.is_empty());
        assert!(reopened.seed_input.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_source_wav_dir_init_update_validation_dirty_state_and_round_trip() {
        let root = temp_dir("source-wav-dir");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 48_000)).unwrap();

        let proj_path = root.join("source_dir.studio.json");

        // Fresh project initializes source_wav_dir_input to empty.
        let mut ctrl = DesktopController::new();
        assert!(ctrl.source_wav_dir_input.is_empty());
        assert!(ctrl.snapshot.summary.source_wav_dir.is_empty());

        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        // Valid relative path update normalizes quotes/whitespace, stays relative, and marks dirty.
        ctrl.source_wav_dir_input = "  \"raw/sub\"  ".to_string();
        ctrl.apply_metadata();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.source_wav_dir_input, "raw/sub");
        assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw/sub");

        // Saving clears dirty state; re-applying identical value keeps dirty false.
        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);
        ctrl.source_wav_dir_input = " raw/sub ".to_string();
        ctrl.apply_metadata();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.source_wav_dir_input, "raw/sub");

        // Invalid updates (existing file path, control char, empty project name) fail cleanly without mutating or dirtying.
        ctrl.source_wav_dir_input = "raw/ping.wav".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("points to a file"));
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw/sub");

        ctrl.source_wav_dir_input = "raw\nwavs".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("control characters"));
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw/sub");

        ctrl.project_name_input = "   ".to_string();
        ctrl.source_wav_dir_input = "other_raw".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw/sub");

        // Save/open round-trip initializes controller UI state from persisted project value.
        let mut reopened = DesktopController::new();
        reopened.project_path_input = proj_path.to_string_lossy().into_owned();
        reopened.open_project();
        assert!(!reopened.status_is_error);
        assert_eq!(reopened.source_wav_dir_input, "raw/sub");
        assert_eq!(reopened.snapshot.summary.source_wav_dir, "raw/sub");

        // Existing fixture with source_wav_dir also populates controller UI state on open.
        let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../studio-core/tests/fixtures/multi-bus-basic/project.studio.json");
        let mut fixture_ctrl = DesktopController::new();
        fixture_ctrl.project_path_input = fixture_path.to_string_lossy().into_owned();
        fixture_ctrl.open_project();
        assert!(!fixture_ctrl.status_is_error);
        assert_eq!(fixture_ctrl.source_wav_dir_input, "raw-assets");
        assert_eq!(fixture_ctrl.snapshot.summary.source_wav_dir, "raw-assets");

        // Clearing back to empty marks dirty and clears persisted value; new_project resets UI state.
        reopened.source_wav_dir_input = "   ".to_string();
        reopened.apply_metadata();
        assert!(!reopened.status_is_error);
        assert!(reopened.has_unsaved_changes);
        assert!(reopened.source_wav_dir_input.is_empty());
        assert!(reopened.snapshot.summary.source_wav_dir.is_empty());

        reopened.request_new_project();
        let _ = reopened.confirm_unsaved_discard();
        assert!(reopened.source_wav_dir_input.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_multi_action_event_editor_add_edit_remove_reorder_and_export() {
        let root = temp_dir("multi-action-ui");
        fs::create_dir_all(root.join("raw-assets")).unwrap();
        fs::write(
            root.join("raw-assets/ambient_loop.wav"),
            make_test_wav(2, 48_000, 16, 48_000),
        )
        .unwrap();
        fs::write(
            root.join("raw-assets/click_sfx.wav"),
            make_test_wav(1, 48_000, 16, 12_000),
        )
        .unwrap();
        let proj_path = root.join("project.studio.json");
        fs::write(
            &proj_path,
            include_str!("../../studio-core/tests/fixtures/multi-bus-basic/project.studio.json"),
        )
        .unwrap();
        let out_dir = root.join("export_out");

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.open_project();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        // 1. Opening a multi-action event loads action #0 cleanly without mutating or dirtying.
        assert_eq!(ctrl.active_event_id(), Some("ui_click"));
        assert_eq!(ctrl.event_form.selected_action_index, Some(0));
        assert_eq!(ctrl.event_form.action_index, 0);
        assert_eq!(ctrl.event_form.target, "click_sfx");
        assert!(!ctrl.has_unsaved_changes);

        ctrl.select_event_action(1);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.event_form.selected_action_index, Some(1));
        assert_eq!(ctrl.event_form.action_index, 1);
        assert_eq!(ctrl.event_form.target, "ambient_loop");
        assert!(ctrl.event_form.allow_tail);
        assert_eq!(ctrl.event_form.fade_out, "250");

        // 2. Appending a supported action preserves existing actions and order.
        ctrl.event_form.action_index = 0;
        ctrl.event_form.target = "ambient_loop".to_string();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.event_form.selected_action_index, Some(2));
        let actions_after_add = &ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "ui_click")
            .unwrap()
            .actions;
        assert_eq!(actions_after_add.len(), 3);
        assert_eq!(actions_after_add[0].target, "click_sfx");
        assert_eq!(actions_after_add[1].target, "ambient_loop");
        assert_eq!(actions_after_add[2].target, "ambient_loop");

        // 3. Editing selected action [1] changes only [1].
        ctrl.select_event_action(1);
        ctrl.event_form.fade_out = "150".to_string();
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error);
        let actions_after_edit = &ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "ui_click")
            .unwrap()
            .actions;
        assert_eq!(actions_after_edit[0].target, "click_sfx");
        assert_eq!(actions_after_edit[1].fade_out, Some(150.0));
        assert_eq!(actions_after_edit[2].action_type, "play");

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        // 5 & 6. Boundary moves are safe no-ops (not dirty); valid moves reorder and mark dirty.
        let before_moves = ctrl.snapshot.events.clone();
        ctrl.move_event_action_up(0);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.events, before_moves);

        ctrl.move_event_action_down(2);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.events, before_moves);

        ctrl.move_event_action_up(2);
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.event_form.selected_action_index, Some(1));
        let actions_after_up = &ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "ui_click")
            .unwrap()
            .actions;
        assert_eq!(actions_after_up[0].action_type, "play");
        assert_eq!(actions_after_up[0].target, "click_sfx");
        assert_eq!(actions_after_up[1].action_type, "play");
        assert_eq!(actions_after_up[1].target, "ambient_loop");
        assert_eq!(actions_after_up[2].action_type, "stop");

        ctrl.move_event_action_down(1);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.event_form.selected_action_index, Some(2));
        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        // 7 & 8. Invalid IDs, indices, or action data fail cleanly without mutating or dirtying.
        let stable_events = ctrl.snapshot.events.clone();
        ctrl.select_event_action(-1);
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        ctrl.select_event_action(99);
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        ctrl.remove_event_action(99);
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        ctrl.move_event_action_up(99);
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        ctrl.select_event_action(1);
        ctrl.event_form.fade_out = "not-a-number".to_string();
        ctrl.save_event_action();
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        ctrl.event_form.fade_out = "-25".to_string();
        ctrl.save_event_action();
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        ctrl.event_form.action_index = 0;
        ctrl.event_form.target = "  ".to_string();
        ctrl.add_event_action();
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.events, stable_events);

        // 4. Removing a selected action preserves remaining actions and order.
        ctrl.remove_event_action(0);
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        let actions_after_remove = &ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "ui_click")
            .unwrap()
            .actions;
        assert_eq!(actions_after_remove.len(), 2);
        assert_eq!(actions_after_remove[0].action_type, "stop");
        assert_eq!(actions_after_remove[0].fade_out, Some(150.0));
        assert_eq!(actions_after_remove[1].action_type, "play");
        assert_eq!(actions_after_remove[1].target, "ambient_loop");

        // 9 & 10. Save/open round-trip and export preserve ordered multi-action list and shape.
        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        let mut reopened = DesktopController::new();
        reopened.project_path_input = proj_path.to_string_lossy().into_owned();
        reopened.open_project();
        assert!(!reopened.status_is_error);
        let reopened_actions = &reopened
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "ui_click")
            .unwrap()
            .actions;
        assert_eq!(reopened_actions.len(), 2);
        assert_eq!(reopened_actions[0].action_type, "stop");
        assert_eq!(reopened_actions[0].fade_out, Some(150.0));
        assert_eq!(reopened_actions[1].action_type, "play");
        assert_eq!(reopened_actions[1].target, "ambient_loop");

        reopened.packaging_mode_index = 0;
        reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        reopened.export_package();
        assert!(!reopened.status_is_error);
        let cfg_text = fs::read_to_string(out_dir.join("scenegrid.config.json")).unwrap();
        let stop_pos = cfg_text.find("\"fadeOut\": 150.0").unwrap();
        let play_pos = cfg_text[stop_pos..].find("\"target\": \"ambient_loop\"");
        assert!(play_pos.is_some());

        // Removing all actions leaves the event intact with 0 actions and clears action selection.
        reopened.remove_event_action(0);
        reopened.remove_event_action(0);
        assert!(!reopened.status_is_error);
        assert_eq!(reopened.event_form.selected_action_index, None);
        assert!(
            reopened
                .snapshot
                .events
                .iter()
                .find(|e| e.id == "ui_click")
                .unwrap()
                .actions
                .is_empty()
        );

        let _ = fs::remove_dir_all(&root);
    }

    struct MockDialogs {
        open_project_result: RefCell<OpenFileDialogResult>,
        open_wav_result: RefCell<OpenFileDialogResult>,
        open_wavs_result: RefCell<MultiFileDialogResult>,
        save_project_result: RefCell<SaveFileDialogResult>,
        folder_result: RefCell<FolderDialogResult>,
        source_wav_folder_result: RefCell<FolderDialogResult>,
        last_open_project_initial_path: RefCell<Option<String>>,
        last_open_wav_initial_dir: RefCell<Option<PathBuf>>,
        last_open_wavs_initial_dir: RefCell<Option<PathBuf>>,
        last_save_initial_path: RefCell<Option<String>>,
        last_save_default_name: RefCell<Option<String>>,
        last_folder_initial_dir: RefCell<Option<PathBuf>>,
        last_source_wav_initial_dir: RefCell<Option<PathBuf>>,
        open_calls: std::cell::Cell<usize>,
        open_wav_calls: std::cell::Cell<usize>,
        open_wavs_calls: std::cell::Cell<usize>,
        save_calls: std::cell::Cell<usize>,
        folder_calls: std::cell::Cell<usize>,
        source_wav_folder_calls: std::cell::Cell<usize>,
    }

    impl MockDialogs {
        fn new() -> Self {
            Self {
                open_project_result: RefCell::new(OpenFileDialogResult::Cancelled),
                open_wav_result: RefCell::new(OpenFileDialogResult::Cancelled),
                open_wavs_result: RefCell::new(MultiFileDialogResult::Cancelled),
                save_project_result: RefCell::new(SaveFileDialogResult::Cancelled),
                folder_result: RefCell::new(FolderDialogResult::Cancelled),
                source_wav_folder_result: RefCell::new(FolderDialogResult::Cancelled),
                last_open_project_initial_path: RefCell::new(None),
                last_open_wav_initial_dir: RefCell::new(None),
                last_open_wavs_initial_dir: RefCell::new(None),
                last_save_initial_path: RefCell::new(None),
                last_save_default_name: RefCell::new(None),
                last_folder_initial_dir: RefCell::new(None),
                last_source_wav_initial_dir: RefCell::new(None),
                open_calls: std::cell::Cell::new(0),
                open_wav_calls: std::cell::Cell::new(0),
                open_wavs_calls: std::cell::Cell::new(0),
                save_calls: std::cell::Cell::new(0),
                folder_calls: std::cell::Cell::new(0),
                source_wav_folder_calls: std::cell::Cell::new(0),
            }
        }
    }

    impl DesktopDialogs for MockDialogs {
        fn pick_open_studio_project(&self, initial_path: &str) -> OpenFileDialogResult {
            self.open_calls.update(|v| v + 1);
            *self.last_open_project_initial_path.borrow_mut() = Some(initial_path.to_string());
            self.open_project_result.borrow().clone()
        }

        fn pick_open_wav_file(&self, initial_dir_hint: Option<&Path>) -> OpenFileDialogResult {
            self.open_wav_calls.update(|v| v + 1);
            *self.last_open_wav_initial_dir.borrow_mut() = initial_dir_hint.map(Path::to_path_buf);
            self.open_wav_result.borrow().clone()
        }

        fn pick_open_wav_files(&self, initial_dir_hint: Option<&Path>) -> MultiFileDialogResult {
            self.open_wavs_calls.update(|v| v + 1);
            *self.last_open_wavs_initial_dir.borrow_mut() = initial_dir_hint.map(Path::to_path_buf);
            self.open_wavs_result.borrow().clone()
        }

        fn pick_save_studio_project(
            &self,
            initial_path: &str,
            default_project_name: &str,
        ) -> SaveFileDialogResult {
            self.save_calls.update(|v| v + 1);
            *self.last_save_initial_path.borrow_mut() = Some(initial_path.to_string());
            *self.last_save_default_name.borrow_mut() = Some(default_project_name.to_string());
            self.save_project_result.borrow().clone()
        }

        fn pick_export_output_folder(&self, initial_dir: Option<&Path>) -> FolderDialogResult {
            self.folder_calls.update(|v| v + 1);
            *self.last_folder_initial_dir.borrow_mut() = initial_dir.map(Path::to_path_buf);
            self.folder_result.borrow().clone()
        }

        fn pick_source_wav_folder(&self, initial_dir: Option<&Path>) -> FolderDialogResult {
            self.source_wav_folder_calls.update(|v| v + 1);
            *self.last_source_wav_initial_dir.borrow_mut() = initial_dir.map(Path::to_path_buf);
            self.source_wav_folder_result.borrow().clone()
        }
    }

    use std::cell::RefCell;

    #[test]
    fn desktop_controller_browse_export_output_dir_applies_selected_dir_and_initial_fallback() {
        let root = temp_dir("browse-export-select");
        let out_a = root.join("dist_a");
        let out_b = root.join("dist_b");
        fs::create_dir_all(&out_a).unwrap();
        fs::create_dir_all(&out_b).unwrap();

        let proj_path = root.join("project.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        let dialogs = MockDialogs::new();
        *dialogs.folder_result.borrow_mut() =
            FolderDialogResult::Selected(out_a.to_string_lossy().into_owned());
        ctrl.browse_export_output_dir(&dialogs);

        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(dialogs.folder_calls.get(), 1);
        // Default "export_out" is absent, so chooser initializes from project_dir.
        assert_eq!(
            *dialogs.last_folder_initial_dir.borrow(),
            Some(root.clone())
        );
        assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());
        assert_eq!(
            ctrl.snapshot.summary.export_output_dir,
            out_a.to_string_lossy()
        );

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        // Next browse uses the currently configured usable out_a as initial_dir.
        *dialogs.folder_result.borrow_mut() =
            FolderDialogResult::Selected(out_b.to_string_lossy().into_owned());
        ctrl.browse_export_output_dir(&dialogs);

        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(*dialogs.last_folder_initial_dir.borrow(), Some(out_a));
        assert_eq!(ctrl.export_output_dir_input, out_b.to_string_lossy());
        assert_eq!(
            ctrl.snapshot.summary.export_output_dir,
            out_b.to_string_lossy()
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_browse_export_output_dir_cancel_preserves_state_and_dirty_flag() {
        let root = temp_dir("browse-export-cancel");
        let out_a = root.join("dist_a");
        fs::create_dir_all(&out_a).unwrap();
        let proj_path = root.join("project.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.export_output_dir_input = out_a.to_string_lossy().into_owned();
        ctrl.apply_export_settings();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.has_unsaved_changes);

        let dialogs = MockDialogs::new();
        *dialogs.folder_result.borrow_mut() = FolderDialogResult::Cancelled;
        ctrl.browse_export_output_dir(&dialogs);

        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());
        assert_eq!(
            ctrl.snapshot.summary.export_output_dir,
            out_a.to_string_lossy()
        );

        // Also preserve pre-existing dirty state on cancellation.
        ctrl.project_name_input = "Dirty Project".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);
        ctrl.browse_export_output_dir(&dialogs);
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_browse_export_output_dir_errors_leave_prior_setting_unchanged() {
        let root = temp_dir("browse-export-error");
        let out_a = root.join("dist_a");
        fs::create_dir_all(&out_a).unwrap();
        let not_a_dir = root.join("existing_file.txt");
        fs::write(&not_a_dir, b"not a directory").unwrap();
        let proj_path = root.join("project.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.export_output_dir_input = out_a.to_string_lossy().into_owned();
        ctrl.apply_export_settings();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.has_unsaved_changes);

        let dialogs = MockDialogs::new();
        let bad_cases = vec![
            FolderDialogResult::Error("Native Linux folder dialog failed: no display".to_string()),
            FolderDialogResult::Selected(String::new()),
            FolderDialogResult::Selected("bad\nfolder".to_string()),
            FolderDialogResult::Selected(not_a_dir.to_string_lossy().into_owned()),
            FolderDialogResult::Selected(root.join("missing_dir").to_string_lossy().into_owned()),
        ];

        for bad in bad_cases {
            *dialogs.folder_result.borrow_mut() = bad;
            ctrl.browse_export_output_dir(&dialogs);
            assert!(ctrl.status_is_error);
            assert!(!ctrl.has_unsaved_changes);
            assert!(
                ctrl.diagnostics
                    .iter()
                    .any(|d| d.field_path == "export_output_dir")
            );
            assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());
            assert_eq!(
                ctrl.snapshot.summary.export_output_dir,
                out_a.to_string_lossy()
            );
        }

        // Downstream apply_export_settings validation errors also roll back export_output_dir_input cleanly.
        let out_b = root.join("dist_b");
        fs::create_dir_all(&out_b).unwrap();
        ctrl.ram_quota_mb_input = "not-a-number".to_string();
        *dialogs.folder_result.borrow_mut() =
            FolderDialogResult::Selected(out_b.to_string_lossy().into_owned());
        ctrl.browse_export_output_dir(&dialogs);
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());
        assert_eq!(
            ctrl.snapshot.summary.export_output_dir,
            out_a.to_string_lossy()
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_browse_export_output_dir_same_dir_does_not_mark_dirty() {
        let root = temp_dir("browse-export-same");
        let out_a = root.join("dist_a");
        fs::create_dir_all(&out_a).unwrap();
        let proj_path = root.join("project.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.export_output_dir_input = out_a.to_string_lossy().into_owned();
        ctrl.apply_export_settings();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.has_unsaved_changes);

        let dialogs = MockDialogs::new();
        *dialogs.folder_result.borrow_mut() =
            FolderDialogResult::Selected(out_a.to_string_lossy().into_owned());
        ctrl.browse_export_output_dir(&dialogs);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());

        // Trailing separator variant of the same directory also stays clean.
        *dialogs.folder_result.borrow_mut() =
            FolderDialogResult::Selected(format!("{}/", out_a.display()));
        ctrl.browse_export_output_dir(&dialogs);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_existing_open_and_save_dialog_routing_remains_intact() {
        let root = temp_dir("open-save-routing");
        let proj_a = root.join("alpha.studio.json");
        let proj_b = root.join("beta.studio.json");

        let dialogs = MockDialogs::new();

        // Save when project has no active path opens the Save file picker.
        let mut saver = DesktopController::new();
        saver.project_name_input = "Alpha Project".to_string();
        saver.apply_metadata();
        saver.save_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.save_calls.get(), 1);
        assert!(!saver.status_is_error);
        assert!(saver.status_banner.contains("Save cancelled"));
        assert!(saver.has_unsaved_changes);

        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        saver.save_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.save_calls.get(), 2);
        assert!(!saver.status_is_error);
        assert!(!saver.has_unsaved_changes);
        assert!(proj_a.is_file());

        // Save As with same path prompts Save file picker and writes proj_b.
        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        saver.save_project_as_with_dialogs(&dialogs);
        assert_eq!(dialogs.save_calls.get(), 3);
        assert!(!saver.status_is_error);
        assert!(proj_b.is_file());

        // Browse Open Project prompts Open file picker and opens the chosen project.
        let mut opener = DesktopController::new();
        opener.browse_open_project(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 1);
        assert!(!opener.status_is_error);
        assert!(opener.status_banner.contains("Open project cancelled"));

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        opener.browse_open_project(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 2);
        assert!(!opener.status_is_error);
        assert_eq!(opener.snapshot.summary.project_name, "Alpha Project");
        assert_eq!(opener.project_path_input, proj_a.to_string_lossy());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_browse_source_wav_dir_updates_metadata_preserves_fields_and_round_trips()
    {
        let root = temp_dir("browse-source-select");
        let proj_dir = root.join("proj");
        let wav_dir_a = proj_dir.join("raw");
        let wav_dir_b = root.join("shared_wavs");
        fs::create_dir_all(&wav_dir_a).unwrap();
        fs::create_dir_all(&wav_dir_b).unwrap();
        let proj_path = proj_dir.join("game.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.project_name_input = "Combat Audio".to_string();
        ctrl.target_console_version_input = "0.3.0".to_string();
        ctrl.target_console_commit_input = "7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5".to_string();
        ctrl.export_output_dir_input.clear();
        ctrl.source_wav_dir_input = "raw".to_string();
        ctrl.apply_metadata();
        ctrl.export_output_dir_input = "export_out".to_string();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert!(ctrl.snapshot.summary.export_output_dir.is_empty());

        let dialogs = MockDialogs::new();
        // Relative usable "raw" initializes chooser to resolved proj_dir/raw; picking wav_dir_b updates and marks dirty.
        *dialogs.source_wav_folder_result.borrow_mut() =
            FolderDialogResult::Selected(wav_dir_b.to_string_lossy().into_owned());
        ctrl.browse_source_wav_dir(&dialogs);

        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(dialogs.source_wav_folder_calls.get(), 1);
        assert_eq!(
            *dialogs.last_source_wav_initial_dir.borrow(),
            Some(wav_dir_a)
        );
        assert_eq!(ctrl.source_wav_dir_input, wav_dir_b.to_string_lossy());
        assert_eq!(
            ctrl.snapshot.summary.source_wav_dir,
            wav_dir_b.to_string_lossy()
        );
        // Unrelated metadata and unset export_output_dir are preserved intact.
        assert_eq!(ctrl.snapshot.summary.project_name, "Combat Audio");
        assert_eq!(ctrl.snapshot.summary.target_console_version, "0.3.0");
        assert_eq!(
            ctrl.snapshot.summary.target_console_commit,
            "7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5"
        );
        assert!(ctrl.snapshot.summary.export_output_dir.is_empty());

        // Save and reopen preserves the selected source_wav_dir.
        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);
        let mut reopened = DesktopController::new();
        reopened.project_path_input = proj_path.to_string_lossy().into_owned();
        reopened.open_project();
        assert!(!reopened.status_is_error);
        assert_eq!(reopened.source_wav_dir_input, wav_dir_b.to_string_lossy());
        assert_eq!(
            reopened.snapshot.summary.source_wav_dir,
            wav_dir_b.to_string_lossy()
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_browse_source_wav_dir_fallback_and_cancel_preserve_relative_value() {
        let root = temp_dir("browse-source-cancel");
        let proj_dir = root.join("proj");
        fs::create_dir_all(&proj_dir).unwrap();
        let proj_path = proj_dir.join("game.studio.json");

        let mut ctrl = DesktopController::new();
        // Configure relative path whose directory does not exist on disk yet.
        ctrl.source_wav_dir_input = "missing_raw".to_string();
        ctrl.apply_metadata();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.has_unsaved_changes);

        let dialogs = MockDialogs::new();
        *dialogs.source_wav_folder_result.borrow_mut() = FolderDialogResult::Cancelled;
        ctrl.browse_source_wav_dir(&dialogs);

        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        // Unusable configured dir falls back to project_dir without rewriting stored relative value.
        assert_eq!(
            *dialogs.last_source_wav_initial_dir.borrow(),
            Some(proj_dir.clone())
        );
        assert_eq!(ctrl.source_wav_dir_input, "missing_raw");
        assert_eq!(ctrl.snapshot.summary.source_wav_dir, "missing_raw");

        // Pre-existing dirty state is also preserved on cancellation.
        ctrl.project_name_input = "Dirty Name".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);
        ctrl.browse_source_wav_dir(&dialogs);
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.source_wav_dir_input, "missing_raw");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_browse_source_wav_dir_errors_leave_prior_setting_unchanged() {
        let root = temp_dir("browse-source-error");
        let proj_dir = root.join("proj");
        let wav_dir = proj_dir.join("raw");
        fs::create_dir_all(&wav_dir).unwrap();
        let not_a_dir = proj_dir.join("sample.wav");
        fs::write(&not_a_dir, b"wav").unwrap();
        let proj_path = proj_dir.join("game.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.source_wav_dir_input = "raw".to_string();
        ctrl.apply_metadata();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.has_unsaved_changes);

        let dialogs = MockDialogs::new();
        let bad_cases = vec![
            FolderDialogResult::Error("Linux folder dialog failed: no display".to_string()),
            FolderDialogResult::Selected(String::new()),
            FolderDialogResult::Selected("bad\npath".to_string()),
            FolderDialogResult::Selected(not_a_dir.to_string_lossy().into_owned()),
            FolderDialogResult::Selected(
                root.join("missing_folder").to_string_lossy().into_owned(),
            ),
        ];

        for bad in bad_cases {
            *dialogs.source_wav_folder_result.borrow_mut() = bad;
            ctrl.browse_source_wav_dir(&dialogs);
            assert!(ctrl.status_is_error);
            assert!(!ctrl.has_unsaved_changes);
            assert!(
                ctrl.diagnostics
                    .iter()
                    .any(|d| d.field_path == "source_wav_dir")
            );
            assert_eq!(ctrl.source_wav_dir_input, "raw");
            assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw");
        }

        // Downstream apply_metadata failure (e.g. blank project name) rolls back input cleanly.
        let valid_alt = root.join("alt_raw");
        fs::create_dir_all(&valid_alt).unwrap();
        ctrl.project_name_input = "   ".to_string();
        *dialogs.source_wav_folder_result.borrow_mut() =
            FolderDialogResult::Selected(valid_alt.to_string_lossy().into_owned());
        ctrl.browse_source_wav_dir(&dialogs);
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.source_wav_dir_input, "raw");
        assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_browse_source_wav_dir_same_dir_does_not_mark_dirty() {
        let root = temp_dir("browse-source-same");
        let proj_dir = root.join("proj");
        let rel_wav_dir = proj_dir.join("raw");
        let abs_wav_dir = root.join("abs_raw");
        fs::create_dir_all(&rel_wav_dir).unwrap();
        fs::create_dir_all(&abs_wav_dir).unwrap();
        let proj_path = proj_dir.join("game.studio.json");

        // Relative configured directory matching resolved absolute selection stays clean and relative.
        let mut rel_ctrl = DesktopController::new();
        rel_ctrl.source_wav_dir_input = "raw".to_string();
        rel_ctrl.apply_metadata();
        rel_ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        rel_ctrl.save_project_as();
        assert!(!rel_ctrl.has_unsaved_changes);

        let dialogs = MockDialogs::new();
        *dialogs.source_wav_folder_result.borrow_mut() =
            FolderDialogResult::Selected(format!("{}/", rel_wav_dir.display()));
        rel_ctrl.browse_source_wav_dir(&dialogs);
        assert!(!rel_ctrl.status_is_error);
        assert!(!rel_ctrl.has_unsaved_changes);
        assert_eq!(rel_ctrl.source_wav_dir_input, "raw");
        assert_eq!(rel_ctrl.snapshot.summary.source_wav_dir, "raw");

        // Absolute configured directory matching exact or trailing-slash selection stays clean.
        rel_ctrl.source_wav_dir_input = abs_wav_dir.to_string_lossy().into_owned();
        rel_ctrl.apply_metadata();
        rel_ctrl.save_project();
        assert!(!rel_ctrl.has_unsaved_changes);

        *dialogs.source_wav_folder_result.borrow_mut() =
            FolderDialogResult::Selected(format!("{}/", abs_wav_dir.display()));
        rel_ctrl.browse_source_wav_dir(&dialogs);
        assert!(!rel_ctrl.status_is_error);
        assert!(!rel_ctrl.has_unsaved_changes);
        assert_eq!(rel_ctrl.source_wav_dir_input, abs_wav_dir.to_string_lossy());
        assert_eq!(
            rel_ctrl.snapshot.summary.source_wav_dir,
            abs_wav_dir.to_string_lossy()
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_two_phase_folder_dialog_releases_refcell_borrow_while_open() {
        let root = temp_dir("two-phase-borrow");
        let wav_dir = root.join("raw_wavs");
        let export_dir = root.join("dist_out");
        fs::create_dir_all(&wav_dir).unwrap();
        fs::create_dir_all(&export_dir).unwrap();

        let ctrl = std::rc::Rc::new(RefCell::new(DesktopController::new()));

        // Phase 1 computes initial_dir without keeping RefCell borrowed across the modal dialog.
        let src_initial = ctrl.borrow().source_wav_folder_initial_dir();
        assert!(src_initial.is_some());
        {
            // Simulated re-entrant callback while dialog is active succeeds without BorrowMutError.
            let mut reentrant = ctrl.borrow_mut();
            reentrant.run_preflight();
        }
        // Prior state remains untouched until Phase 2 applies the dialog outcome.
        assert!(ctrl.borrow().source_wav_dir_input.is_empty());

        ctrl.borrow_mut()
            .apply_selected_source_wav_folder(FolderDialogResult::Selected(
                wav_dir.to_string_lossy().into_owned(),
            ));
        assert_eq!(
            ctrl.borrow().source_wav_dir_input,
            wav_dir.to_string_lossy()
        );
        assert!(ctrl.borrow().has_unsaved_changes);

        let exp_initial = ctrl.borrow().export_output_folder_initial_dir();
        assert!(exp_initial.is_some());
        assert!(ctrl.try_borrow_mut().is_ok());

        ctrl.borrow_mut()
            .apply_selected_export_output_folder(FolderDialogResult::Selected(
                export_dir.to_string_lossy().into_owned(),
            ));
        assert_eq!(
            ctrl.borrow().export_output_dir_input,
            export_dir.to_string_lossy()
        );

        let _ = fs::remove_dir_all(&root);
    }

    fn copy_minimal_fixture_project(dest: &Path) {
        let src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../studio-core/tests/fixtures/minimal-valid/project.studio.json");
        fs::copy(src, dest).unwrap();
    }

    #[test]
    fn desktop_controller_save_as_same_and_different_paths_succeed_and_preserve_unselected() {
        let root = temp_dir("save-as-same-and-diff");
        let proj_a = root.join("alpha.studio.json");
        let proj_b = root.join("beta_new.studio.json");
        let proj_c = root.join("gamma_existing.studio.json");
        copy_minimal_fixture_project(&proj_a);
        copy_minimal_fixture_project(&proj_c);

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_a.to_string_lossy().into_owned();
        ctrl.open_project();
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert!(!ctrl.has_unsaved_changes);

        // 1. Save As to the same currently open project path.
        ctrl.project_name_input = "Updated Alpha".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);

        let dialogs = MockDialogs::new();
        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        ctrl.save_project_as_with_dialogs(&dialogs);

        assert_eq!(dialogs.save_calls.get(), 1);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());
        assert!(
            fs::read_to_string(&proj_a)
                .unwrap()
                .contains("Updated Alpha")
        );

        // 2a. Save As to a different new path leaves proj_a intact and switches active path.
        ctrl.project_name_input = "Beta Copy".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);

        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        ctrl.save_project_as_with_dialogs(&dialogs);

        assert_eq!(dialogs.save_calls.get(), 2);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));
        assert_eq!(ctrl.project_path_input, proj_b.to_string_lossy());
        assert!(fs::read_to_string(&proj_b).unwrap().contains("Beta Copy"));
        assert!(
            fs::read_to_string(&proj_a)
                .unwrap()
                .contains("Updated Alpha")
        );

        // 2b. Save As to a different existing file updates active path cleanly.
        ctrl.project_name_input = "Gamma Overwrite".to_string();
        ctrl.apply_metadata();
        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(proj_c.to_string_lossy().into_owned());
        ctrl.save_project_as_with_dialogs(&dialogs);

        assert_eq!(dialogs.save_calls.get(), 3);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_c.as_path()));
        assert_eq!(ctrl.project_path_input, proj_c.to_string_lossy());
        assert!(
            fs::read_to_string(&proj_c)
                .unwrap()
                .contains("Gamma Overwrite")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_save_as_cancel_and_failure_preserve_active_path_and_dirty_state() {
        let root = temp_dir("save-as-cancel-fail");
        let proj_a = root.join("alpha.studio.json");
        let existing_dir = root.join("not_a_file_dir");
        fs::create_dir_all(&existing_dir).unwrap();
        copy_minimal_fixture_project(&proj_a);
        let original_bytes = fs::read(&proj_a).unwrap();

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_a.to_string_lossy().into_owned();
        ctrl.open_project();
        ctrl.project_name_input = "Edited Name".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);

        let dialogs = MockDialogs::new();

        // 3. Cancellation keeps active path, project_path_input, file contents, and dirty state.
        *dialogs.save_project_result.borrow_mut() = SaveFileDialogResult::Cancelled;
        ctrl.save_project_as_with_dialogs(&dialogs);
        assert_eq!(dialogs.save_calls.get(), 1);
        assert!(!ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("Save As cancelled"));
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());
        assert_eq!(fs::read(&proj_a).unwrap(), original_bytes);

        // 4a. Native Save As dialog error reports error and preserves active path + dirty state.
        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Error("Windows Save As dialog failed: COM error".to_string());
        ctrl.save_project_as_with_dialogs(&dialogs);
        assert_eq!(dialogs.save_calls.get(), 2);
        assert!(ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("COM error"));
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());

        // 4b. Persistence failure from dialog-selected invalid destination preserves prior path & dirty state.
        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(existing_dir.to_string_lossy().into_owned());
        ctrl.save_project_as_with_dialogs(&dialogs);
        assert_eq!(dialogs.save_calls.get(), 3);
        assert!(ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());
        assert_eq!(fs::read(&proj_a).unwrap(), original_bytes);

        // 4c. Direct Save As failure after editing project_path_input restores active path & dirty state.
        ctrl.project_path_input = existing_dir.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_two_phase_save_as_releases_refcell_and_updates_only_after_persistence() {
        let root = temp_dir("two-phase-save-as");
        let proj_a = root.join("alpha.studio.json");
        let proj_b = root.join("beta.studio.json");
        copy_minimal_fixture_project(&proj_a);

        let ctrl = std::rc::Rc::new(RefCell::new(DesktopController::new()));
        {
            let mut c = ctrl.borrow_mut();
            c.project_path_input = proj_a.to_string_lossy().into_owned();
            c.open_project();
            c.project_name_input = "Two-Phase Renamed".to_string();
            c.apply_metadata();
            assert!(c.has_unsaved_changes);
        }

        // Phase 1: prepare Save As without holding RefCell across the modal dialog.
        let action = ctrl.borrow().prepare_save_project_as();
        assert_eq!(
            action,
            SaveProjectDialogAction::PromptDialog {
                initial_path: proj_a.to_string_lossy().into_owned(),
                default_project_name: "Two-Phase Renamed".to_string(),
            }
        );

        // While dialog is open: controller borrow is released and active path/dirty flag remain unchanged.
        assert!(ctrl.try_borrow_mut().is_ok());
        assert_eq!(ctrl.borrow().project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.borrow().project_path_input, proj_a.to_string_lossy());
        assert!(ctrl.borrow().has_unsaved_changes);
        {
            let mut reentrant = ctrl.borrow_mut();
            reentrant.run_preflight();
        }

        // Phase 2: apply selected destination; state updates only after persistence succeeds.
        ctrl.borrow_mut()
            .apply_save_project_as_dialog_result(SaveFileDialogResult::Selected(
                proj_b.to_string_lossy().into_owned(),
            ));
        {
            let c = ctrl.borrow();
            assert!(!c.status_is_error);
            assert!(!c.has_unsaved_changes);
            assert_eq!(c.project_file_path(), Some(proj_b.as_path()));
            assert_eq!(c.project_path_input, proj_b.to_string_lossy());
            assert!(
                fs::read_to_string(&proj_b)
                    .unwrap()
                    .contains("Two-Phase Renamed")
            );
        }

        // Unsaved-changes confirmation on an unsaved project also handles cancel/save cleanly.
        let proj_c = root.join("unsaved_saved.studio.json");
        let mut unsaved = DesktopController::new();
        unsaved.project_name_input = "Unsaved Guard Test".to_string();
        unsaved.apply_metadata();
        assert!(unsaved.has_unsaved_changes);
        unsaved.request_new_project();
        let dialogs = MockDialogs::new();
        assert!(!unsaved.confirm_unsaved_save_with_dialogs(&dialogs));
        assert!(!unsaved.status_is_error);
        assert!(unsaved.has_unsaved_changes);

        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(proj_c.to_string_lossy().into_owned());
        assert!(!unsaved.confirm_unsaved_save_with_dialogs(&dialogs));
        assert!(!unsaved.status_is_error);
        assert!(!unsaved.has_unsaved_changes);
        assert!(
            fs::read_to_string(&proj_c)
                .unwrap()
                .contains("Unsaved Guard Test")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_open_project_dialogs_handle_selected_cancel_error_and_unsaved_guard() {
        let root = temp_dir("open-proj-dialogs");
        let proj_a = root.join("alpha.studio.json");
        let proj_b = root.join("beta.studio.json");
        copy_minimal_fixture_project(&proj_a);
        copy_minimal_fixture_project(&proj_b);

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_a.to_string_lossy().into_owned();
        ctrl.open_project();
        assert!(!ctrl.status_is_error);
        ctrl.project_name_input = "Unsaved Alpha".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);

        let dialogs = MockDialogs::new();

        // 1. Cancellation preserves active project, input, and dirty flag.
        *dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Cancelled;
        ctrl.browse_open_project(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 1);
        assert_eq!(
            dialogs.last_open_project_initial_path.borrow().as_deref(),
            Some(proj_a.to_string_lossy().as_ref())
        );
        assert!(!ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("Open project cancelled"));
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());

        // 2. Native dialog error reports error and preserves active project, input, and dirty flag.
        *dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Error(
            "No supported Linux native open project dialog binary was found".to_string(),
        );
        ctrl.browse_open_project(&dialogs);
        assert!(ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("open project dialog"));
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());

        // 3. Empty Selected path surfaces explicit error without clearing active path/dirty flag.
        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected("   ".to_string());
        ctrl.browse_open_project(&dialogs);
        assert!(ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("empty file path"));
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());

        // 4. Selecting another project while dirty triggers the unsaved-changes guard.
        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        ctrl.browse_open_project(&dialogs);
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        std::assert_matches!(
            ctrl.pending_unsaved_action,
            Some(PendingProjectAction::OpenProject(ref path)) if path == &proj_b.to_string_lossy()
        );

        // Discarding pending edits completes opening proj_b cleanly.
        assert!(!ctrl.confirm_unsaved_discard());
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));

        // 5. open_project_with_dialogs prompts when input is a directory and opens directly on file path.
        ctrl.project_path_input = root.to_string_lossy().into_owned();
        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        let calls_before = dialogs.open_calls.get();
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), calls_before + 1);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));

        ctrl.project_path_input = proj_b.to_string_lossy().into_owned();
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), calls_before + 1);
        assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_open_wav_dialogs_cover_hints_relative_paths_cancel_and_errors() {
        let root = temp_dir("open-wav-dialogs");
        let proj_dir = root.join("proj");
        let raw_dir = proj_dir.join("raw");
        let outside_dir = root.join("outside");
        fs::create_dir_all(&raw_dir).unwrap();
        fs::create_dir_all(&outside_dir).unwrap();

        let proj_path = proj_dir.join("audio.studio.json");
        let inside_wav = raw_dir.join("ping.wav");
        let outside_wav = outside_dir.join("boom.wav");
        fs::write(&inside_wav, make_test_wav(1, 48_000, 16, 128)).unwrap();
        fs::write(&outside_wav, make_test_wav(1, 48_000, 16, 128)).unwrap();

        let dialogs = MockDialogs::new();

        // Unsaved project without source_wav_dir falls back to cwd.
        let mut unsaved = DesktopController::new();
        *dialogs.open_wav_result.borrow_mut() = OpenFileDialogResult::Cancelled;
        unsaved.browse_wav_for_sound(&dialogs);
        assert_eq!(
            *dialogs.last_open_wav_initial_dir.borrow(),
            std::env::current_dir().ok().filter(|p| p.is_dir())
        );
        assert!(!unsaved.status_is_error);
        assert!(unsaved.status_banner.contains("cancelled"));

        // Saved project with valid relative source_wav_dir initializes chooser to proj_dir/raw.
        let mut ctrl = DesktopController::new();
        ctrl.source_wav_dir_input = "raw".to_string();
        ctrl.apply_metadata();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.has_unsaved_changes);

        *dialogs.open_wav_result.borrow_mut() =
            OpenFileDialogResult::Selected(inside_wav.to_string_lossy().into_owned());
        ctrl.browse_wav_for_sound(&dialogs);
        assert_eq!(
            *dialogs.last_open_wav_initial_dir.borrow(),
            Some(raw_dir.clone())
        );
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.sound_form.source_path, "raw/ping.wav");
        assert!(!ctrl.has_unsaved_changes);

        // Outside WAV stays absolute for Assets form.
        *dialogs.open_wav_result.borrow_mut() =
            OpenFileDialogResult::Selected(outside_wav.to_string_lossy().into_owned());
        ctrl.browse_wav_for_asset(&dialogs);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.asset_form.source_path, outside_wav.to_string_lossy());
        assert!(!ctrl.has_unsaved_changes);

        // Missing source_wav_dir falls back to project_dir.
        ctrl.source_wav_dir_input = "missing_raw".to_string();
        *dialogs.open_wav_result.borrow_mut() = OpenFileDialogResult::Cancelled;
        ctrl.browse_wav_for_asset(&dialogs);
        assert_eq!(*dialogs.last_open_wav_initial_dir.borrow(), Some(proj_dir));
        assert_eq!(ctrl.asset_form.source_path, outside_wav.to_string_lossy());

        // Error preserves prior form paths and dirty flag.
        *dialogs.open_wav_result.borrow_mut() =
            OpenFileDialogResult::Error("macOS open WAV dialog failed: display error".to_string());
        ctrl.browse_wav_for_sound(&dialogs);
        assert!(ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("display error"));
        assert_eq!(ctrl.sound_form.source_path, "raw/ping.wav");
        assert!(!ctrl.has_unsaved_changes);

        *dialogs.open_wav_result.borrow_mut() = OpenFileDialogResult::Selected("   ".to_string());
        ctrl.browse_wav_for_asset(&dialogs);
        assert!(ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("empty"));
        assert_eq!(ctrl.asset_form.source_path, outside_wav.to_string_lossy());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_save_as_initializes_from_active_project_when_input_cleared_and_keeps_guard_on_error()
     {
        let root = temp_dir("save-as-init-and-guard-err");
        let proj_a = root.join("alpha.studio.json");
        copy_minimal_fixture_project(&proj_a);

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_a.to_string_lossy().into_owned();
        ctrl.open_project();
        ctrl.project_name_input = "Cleared Input Test".to_string();
        ctrl.apply_metadata();

        ctrl.project_path_input.clear();
        let dialogs = MockDialogs::new();
        *dialogs.save_project_result.borrow_mut() = SaveFileDialogResult::Cancelled;
        ctrl.save_project_as_with_dialogs(&dialogs);
        assert_eq!(
            dialogs.last_save_initial_path.borrow().as_deref(),
            Some(proj_a.to_string_lossy().as_ref())
        );
        assert_eq!(
            dialogs.last_save_default_name.borrow().as_deref(),
            Some("Cleared Input Test")
        );

        let mut unsaved = DesktopController::new();
        unsaved.project_name_input = "Guard Error".to_string();
        unsaved.apply_metadata();
        unsaved.request_new_project();
        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Error("Linux Save As dialog failed: missing zenity".to_string());
        assert!(!unsaved.confirm_unsaved_save_with_dialogs(&dialogs));
        assert!(unsaved.status_is_error);
        assert!(unsaved.status_banner.contains("missing zenity"));
        assert!(unsaved.has_unsaved_changes);
        assert_eq!(
            unsaved.pending_unsaved_action,
            Some(PendingProjectAction::NewProject)
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_editing_bus_gain_and_sends_preserves_filter_and_sidechain() {
        let root = temp_dir("bus-filter-sidechain-preserve");
        let proj_path = root.join("buses.studio.json");

        let project_json = r#"{
  "metadata": {
    "studio_format_version": "1.0.0",
    "target_console_version": "0.3.0",
    "target_console_commit": "7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5",
    "project_name": "Bus Preservation"
  },
  "buses": {
    "master": {
      "gain": 1.0
    },
    "reverb_bus": {
      "gain": 0.6,
      "filter": {
        "type": "reverb",
        "reverbTime": 2.4,
        "reverbDecay": 3.0
      },
      "sends": {
        "master": 1.0
      }
    },
    "sfx": {
      "gain": 0.8,
      "filter": {
        "type": "lowpass",
        "frequency": 2200.0,
        "Q": 1.5
      },
      "sends": {
        "master": 0.9
      },
      "sidechain": {
        "enabled": true
      }
    }
  }
}
"#;
        fs::write(&proj_path, project_json).unwrap();

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.open_project();
        assert!(!ctrl.status_is_error);

        // Edit `sfx` gain and send via the M1/M2 bus form.
        ctrl.select_bus("sfx");
        ctrl.bus_form.gain = "0.65".to_string();
        ctrl.bus_form.send_target = "reverb_bus".to_string();
        ctrl.bus_form.send_gain = "0.4".to_string();
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);

        // Edit `reverb_bus` gain and remove its send edge.
        ctrl.select_bus("reverb_bus");
        ctrl.bus_form.gain = "0.55".to_string();
        ctrl.bus_form.send_target.clear();
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);
        ctrl.remove_bus_send("reverb_bus", "master");
        assert!(!ctrl.status_is_error);

        // Verify snapshot views still hold untouched filter and sidechain values.
        let sfx_view = ctrl.snapshot.buses.iter().find(|b| b.id == "sfx").unwrap();
        assert_eq!(sfx_view.gain, Some(0.65));
        assert_eq!(
            sfx_view.sends,
            vec![("master".to_string(), 0.9), ("reverb_bus".to_string(), 0.4),]
        );
        assert!(sfx_view.filter.is_some());
        assert_eq!(sfx_view.sidechain.map(|s| s.enabled), Some(true));

        // Save to disk, reopen into a fresh controller, and verify exact fields survived round-trip.
        ctrl.save_project();
        assert!(!ctrl.status_is_error);

        let saved_raw = fs::read_to_string(&proj_path).unwrap();
        assert!(saved_raw.contains("\"type\": \"lowpass\""));
        assert!(saved_raw.contains("\"Q\": 1.5"));
        assert!(saved_raw.contains("\"enabled\": true"));
        assert!(saved_raw.contains("\"type\": \"reverb\""));
        assert!(saved_raw.contains("\"reverbTime\": 2.4"));
        assert!(saved_raw.contains("\"reverbDecay\": 3.0"));

        let mut reopened = DesktopController::new();
        reopened.project_path_input = proj_path.to_string_lossy().into_owned();
        reopened.open_project();
        assert!(!reopened.status_is_error);

        let reopened_sfx = reopened
            .snapshot
            .buses
            .iter()
            .find(|b| b.id == "sfx")
            .unwrap();
        assert_eq!(reopened_sfx.gain, Some(0.65));
        assert_eq!(
            reopened_sfx.filter,
            Some(studio_core::operations::BusFilterConfig::biquad(
                studio_core::operations::BiquadFilterType::Lowpass,
                2200.0,
                Some(1.5),
            ))
        );
        assert_eq!(
            reopened_sfx.sidechain,
            Some(studio_core::operations::BusSidechainConfig { enabled: true })
        );

        let reopened_reverb = reopened
            .snapshot
            .buses
            .iter()
            .find(|b| b.id == "reverb_bus")
            .unwrap();
        assert_eq!(reopened_reverb.gain, Some(0.55));
        assert!(reopened_reverb.sends.is_empty());
        assert_eq!(
            reopened_reverb.filter,
            Some(studio_core::operations::BusFilterConfig::reverb(
                Some(2.4),
                Some(3.0),
            ))
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_select_bus_and_reset_populate_filter_and_sidechain_draft_fields() {
        let root = temp_dir("bus-select-filter-drafts");
        let proj_path = root.join("select_bus.studio.json");

        let project_json = r#"{
  "metadata": {
    "studio_format_version": "1.0.0",
    "target_console_version": "0.3.0",
    "target_console_commit": "7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5",
    "project_name": "Select Bus Drafts"
  },
  "buses": {
    "b_none": {
      "gain": 1.0
    },
    "b_bq_q": {
      "gain": 0.9,
      "filter": {
        "type": "peaking",
        "frequency": 1800.0,
        "Q": 2.5
      },
      "sidechain": {
        "enabled": true
      }
    },
    "b_bq_no_q": {
      "gain": 0.85,
      "filter": {
        "type": "allpass",
        "frequency": 640.0
      }
    },
    "b_rev_full": {
      "gain": 0.6,
      "filter": {
        "type": "reverb",
        "reverbTime": 2.5,
        "reverbDecay": 3.5
      }
    },
    "b_rev_defaults": {
      "gain": 0.5,
      "filter": {
        "type": "reverb"
      }
    }
  }
}
"#;
        fs::write(&proj_path, project_json).unwrap();

        let mut ctrl = DesktopController::new();
        assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!ctrl.status_is_error);

        // Select biquad with Q + sidechain enabled.
        ctrl.select_bus("b_bq_q");
        assert!(ctrl.bus_form.sidechain_enabled);
        assert_eq!(ctrl.bus_form.filter_type_index, 6);
        assert_eq!(ctrl.bus_form.filter_frequency, "1800");
        assert_eq!(ctrl.bus_form.filter_q, "2.5");
        assert!(ctrl.bus_form.filter_reverb_time.is_empty());
        assert!(ctrl.bus_form.filter_reverb_decay.is_empty());

        // Select biquad without Q.
        ctrl.select_bus("b_bq_no_q");
        assert!(!ctrl.bus_form.sidechain_enabled);
        assert_eq!(ctrl.bus_form.filter_type_index, 8);
        assert_eq!(ctrl.bus_form.filter_frequency, "640");
        assert!(ctrl.bus_form.filter_q.is_empty());
        assert!(ctrl.bus_form.filter_reverb_time.is_empty());
        assert!(ctrl.bus_form.filter_reverb_decay.is_empty());

        // Select reverb with parameters.
        ctrl.select_bus("b_rev_full");
        assert!(!ctrl.bus_form.sidechain_enabled);
        assert_eq!(ctrl.bus_form.filter_type_index, 9);
        assert!(ctrl.bus_form.filter_frequency.is_empty());
        assert!(ctrl.bus_form.filter_q.is_empty());
        assert_eq!(ctrl.bus_form.filter_reverb_time, "2.5");
        assert_eq!(ctrl.bus_form.filter_reverb_decay, "3.5");

        // Select reverb with defaults.
        ctrl.select_bus("b_rev_defaults");
        assert_eq!(ctrl.bus_form.filter_type_index, 9);
        assert!(ctrl.bus_form.filter_reverb_time.is_empty());
        assert!(ctrl.bus_form.filter_reverb_decay.is_empty());

        // Select bus with no filter clears all filter/sidechain fields.
        ctrl.select_bus("b_bq_q");
        ctrl.select_bus("b_none");
        assert!(!ctrl.bus_form.sidechain_enabled);
        assert_eq!(ctrl.bus_form.filter_type_index, 0);
        assert!(ctrl.bus_form.filter_frequency.is_empty());
        assert!(ctrl.bus_form.filter_q.is_empty());
        assert!(ctrl.bus_form.filter_reverb_time.is_empty());
        assert!(ctrl.bus_form.filter_reverb_decay.is_empty());

        // Switching to biquad from none/reverb populates default 1000 Hz only when empty, without marking dirty.
        ctrl.set_bus_filter_type_index(1);
        assert_eq!(ctrl.bus_form.filter_frequency, "1000");
        assert!(!ctrl.has_unsaved_changes);

        ctrl.bus_form.filter_frequency = "2400".to_string();
        ctrl.set_bus_filter_type_index(2);
        assert_eq!(ctrl.bus_form.filter_frequency, "2400");

        // Creating a new project resets the bus form cleanly.
        ctrl.select_bus("b_bq_q");
        ctrl.new_project();
        assert_eq!(ctrl.bus_form.id, "master");
        assert_eq!(ctrl.bus_form.gain, "1.0");
        assert!(!ctrl.bus_form.sidechain_enabled);
        assert_eq!(ctrl.bus_form.filter_type_index, 0);
        assert!(ctrl.bus_form.filter_frequency.is_empty());
        assert!(ctrl.bus_form.filter_q.is_empty());
        assert!(ctrl.bus_form.filter_reverb_time.is_empty());
        assert!(ctrl.bus_form.filter_reverb_decay.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_bus_filter_and_sidechain_authoring_round_trips_and_exports() {
        let root = temp_dir("bus-filter-authoring-export");
        let wav_path = root.join("raw/tone.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

        let proj_path = root.join("authoring.studio.json");
        let out_combined = root.join("out_combined");
        let out_split = root.join("out_split");
        let out_ts = root.join("out_ts");

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.has_unsaved_changes);

        // Save master bus with default none/off.
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert!(ctrl.has_unsaved_changes);

        // Save sfx bus with biquad + sidechain enabled.
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.85".to_string(),
            send_target: "master".to_string(),
            send_gain: "0.9".to_string(),
            sidechain_enabled: true,
            filter_type_index: 3, // bandpass
            filter_frequency: "1400".to_string(),
            filter_q: "1.2".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);

        // Switch sfx to reverb and toggle sidechain off, then back on.
        ctrl.select_bus("sfx");
        ctrl.bus_form.filter_type_index = 9; // reverb
        ctrl.bus_form.filter_reverb_time = "2.25".to_string();
        ctrl.bus_form.filter_reverb_decay = "3.0".to_string();
        ctrl.bus_form.sidechain_enabled = false;
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);
        let after_reverb = ctrl
            .snapshot
            .buses
            .iter()
            .find(|b| b.id == "sfx")
            .unwrap()
            .clone();
        assert_eq!(
            after_reverb.filter,
            Some(BusFilterConfig::reverb(Some(2.25), Some(3.0)))
        );
        assert_eq!(after_reverb.sidechain, None);

        // Toggle sidechain back on and clear filter back to none.
        ctrl.select_bus("sfx");
        ctrl.bus_form.filter_type_index = 0;
        ctrl.bus_form.sidechain_enabled = true;
        ctrl.save_bus();
        let after_clear = ctrl
            .snapshot
            .buses
            .iter()
            .find(|b| b.id == "sfx")
            .unwrap()
            .clone();
        assert_eq!(after_clear.filter, None);
        assert_eq!(
            after_clear.sidechain,
            Some(BusSidechainConfig { enabled: true })
        );

        // Add an aux bus with highshelf (no Q) and a reverb bus with defaults for export verification.
        ctrl.bus_form = BusFormState {
            id: "fx_bq".to_string(),
            gain: "0.75".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            sidechain_enabled: false,
            filter_type_index: 5, // highshelf
            filter_frequency: "4200".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "fx_rev".to_string(),
            gain: "0.6".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            sidechain_enabled: true,
            filter_type_index: 9, // reverb
            filter_reverb_time: "1.75".to_string(),
            filter_reverb_decay: String::new(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        // Add leaf sound so export succeeds cleanly.
        ctrl.sound_form = SoundFormState {
            id: "tone".to_string(),
            bus_id: "sfx".to_string(),
            source_path: "raw/tone.wav".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        // Reopen into fresh controller and verify all buses round-tripped.
        let mut reopened = DesktopController::new();
        assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!reopened.status_is_error);
        let bq = reopened
            .snapshot
            .buses
            .iter()
            .find(|b| b.id == "fx_bq")
            .unwrap();
        assert_eq!(
            bq.filter,
            Some(BusFilterConfig::biquad(
                BiquadFilterType::Highshelf,
                4200.0,
                None
            ))
        );
        let rev = reopened
            .snapshot
            .buses
            .iter()
            .find(|b| b.id == "fx_rev")
            .unwrap();
        assert_eq!(rev.filter, Some(BusFilterConfig::reverb(Some(1.75), None)));
        assert_eq!(rev.sidechain, Some(BusSidechainConfig { enabled: true }));

        // Export across all 3 packaging modes.
        for (mode_idx, out_dir, target_file) in [
            (0, &out_combined, "scenegrid.config.json"),
            (1, &out_split, "buses.json"),
            (2, &out_ts, "Buses.ts"),
        ] {
            reopened.packaging_mode_index = mode_idx;
            reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
            reopened.export_package();
            assert!(!reopened.status_is_error, "{}", reopened.status_banner);
            let exported = fs::read_to_string(out_dir.join(target_file)).unwrap();
            assert!(exported.contains("\"highshelf\""));
            assert!(exported.contains("4200"));
            assert!(exported.contains("\"reverb\""));
            assert!(exported.contains("\"reverbTime\": 1.75"));
            assert!(exported.contains("\"enabled\": true"));
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_rejects_malformed_filter_inputs_and_surfaces_bound_diagnostics() {
        let mut ctrl = DesktopController::new();
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.8".to_string(),
            sidechain_enabled: true,
            filter_type_index: 1, // lowpass
            filter_frequency: "1200".to_string(),
            filter_q: "0.707".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);
        ctrl.has_unsaved_changes = false;

        let saved_before_errors = ctrl.snapshot.buses.clone();

        // Non-numeric / blank required / non-finite strings must fail cleanly without mutating or dirtying.
        let malformed_cases = [
            (1, "", "", "", ""),
            (1, "abc", "", "", ""),
            (1, "NaN", "", "", ""),
            (1, "1200", "bad_q", "", ""),
            (1, "1200", "inf", "", ""),
            (9, "", "", "bad_time", ""),
            (9, "", "", "2.0", "bad_decay"),
        ];

        for (mode, freq, q, rev_time, rev_decay) in malformed_cases {
            ctrl.select_bus("sfx");
            ctrl.bus_form.filter_type_index = mode;
            ctrl.bus_form.filter_frequency = freq.to_string();
            ctrl.bus_form.filter_q = q.to_string();
            ctrl.bus_form.filter_reverb_time = rev_time.to_string();
            ctrl.bus_form.filter_reverb_decay = rev_decay.to_string();
            ctrl.save_bus();
            assert!(
                ctrl.status_is_error,
                "expected error for mode={mode} freq={freq} q={q}"
            );
            assert!(!ctrl.has_unsaved_changes);
            assert_eq!(ctrl.snapshot.buses, saved_before_errors);
        }

        // Invalid numeric bounds (e.g., frequency=0, reverbTime=-1) route to studio-core and surface `invalid_bus_filter`.
        ctrl.select_bus("sfx");
        ctrl.bus_form.filter_type_index = 1;
        ctrl.bus_form.filter_frequency = "0".to_string();
        ctrl.bus_form.filter_q.clear();
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.diagnostics.iter().any(|d| {
            d.code == "invalid_bus_filter"
                && d.entity_type == "bus"
                && d.entity_id == "sfx"
                && d.field_path == "buses.sfx.filter.frequency"
        }));

        ctrl.select_bus("sfx");
        ctrl.bus_form.filter_type_index = 9;
        ctrl.bus_form.filter_reverb_time = "-1".to_string();
        ctrl.bus_form.filter_reverb_decay = "0".to_string();
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.diagnostics.iter().any(|d| {
            d.code == "invalid_bus_filter"
                && d.entity_type == "bus"
                && d.entity_id == "sfx"
                && d.field_path == "buses.sfx.filter.reverbTime"
        }));
        assert!(ctrl.diagnostics.iter().any(|d| {
            d.code == "invalid_bus_filter"
                && d.entity_type == "bus"
                && d.entity_id == "sfx"
                && d.field_path == "buses.sfx.filter.reverbDecay"
        }));
    }

    fn write_named_fixture_project(dest: &Path, project_name: &str) {
        let src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../studio-core/tests/fixtures/minimal-valid/project.studio.json");
        let raw = fs::read_to_string(src).unwrap();
        let updated = raw.replace("\"minimal-valid\"", &format!("\"{project_name}\""));
        assert_ne!(updated, raw);
        fs::write(dest, updated).unwrap();
    }

    #[test]
    fn desktop_controller_open_project_button_reopens_dialog_repeatedly_across_all_exit_paths() {
        let root = temp_dir("open-btn-repeat");
        let sub_dir = root.join("sub");
        fs::create_dir_all(&sub_dir).unwrap();
        let proj_a = root.join("alpha.studio.json");
        let proj_b = root.join("beta.studio.json");
        let corrupt = root.join("corrupt.studio.json");
        write_named_fixture_project(&proj_a, "Alpha Project");
        write_named_fixture_project(&proj_b, "Beta Project");
        fs::write(&corrupt, "{ not valid json").unwrap();

        // 1. Selected -> Selected -> Selected re-opens the dialog every time via Open .studio.json.
        let mut ctrl = DesktopController::new();
        let dialogs = MockDialogs::new();

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 1);
        assert_eq!(
            dialogs.last_open_project_initial_path.borrow().as_deref(),
            Some("")
        );
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());
        assert_eq!(ctrl.snapshot.summary.project_name, "Alpha Project");

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 2);
        assert_eq!(
            dialogs.last_open_project_initial_path.borrow().as_deref(),
            Some(proj_a.to_string_lossy().as_ref())
        );
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));
        assert_eq!(ctrl.project_path_input, proj_b.to_string_lossy());
        assert_eq!(ctrl.snapshot.summary.project_name, "Beta Project");

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 3);
        assert_eq!(
            dialogs.last_open_project_initial_path.borrow().as_deref(),
            Some(proj_b.to_string_lossy().as_ref())
        );
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.snapshot.summary.project_name, "Alpha Project");

        // Canonical/relative equivalent input matching the active file still prompts the dialog.
        ctrl.project_path_input = sub_dir
            .join("../alpha.studio.json")
            .to_string_lossy()
            .into_owned();
        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 4);
        assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));

        // 2. Cancelled -> Selected -> Cancelled -> Selected prompts cleanly every time.
        let mut cancel_ctrl = DesktopController::new();
        let cancel_dialogs = MockDialogs::new();

        *cancel_dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Cancelled;
        cancel_ctrl.open_project_with_dialogs(&cancel_dialogs);
        assert_eq!(cancel_dialogs.open_calls.get(), 1);
        assert!(!cancel_ctrl.status_is_error);
        assert!(cancel_ctrl.project_file_path().is_none());

        *cancel_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        cancel_ctrl.open_project_with_dialogs(&cancel_dialogs);
        assert_eq!(cancel_dialogs.open_calls.get(), 2);
        assert_eq!(cancel_ctrl.project_file_path(), Some(proj_a.as_path()));

        *cancel_dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Cancelled;
        cancel_ctrl.open_project_with_dialogs(&cancel_dialogs);
        assert_eq!(cancel_dialogs.open_calls.get(), 3);
        assert!(!cancel_ctrl.status_is_error);
        assert_eq!(cancel_ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(cancel_ctrl.project_path_input, proj_a.to_string_lossy());

        *cancel_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        cancel_ctrl.open_project_with_dialogs(&cancel_dialogs);
        assert_eq!(cancel_dialogs.open_calls.get(), 4);
        assert_eq!(cancel_ctrl.project_file_path(), Some(proj_b.as_path()));

        // 3. Dialog Error -> Selected -> Dialog Error -> Selected preserves state and keeps prompting.
        let mut err_ctrl = DesktopController::new();
        let err_dialogs = MockDialogs::new();

        *err_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Error("simulated dialog error 1".to_string());
        err_ctrl.open_project_with_dialogs(&err_dialogs);
        assert_eq!(err_dialogs.open_calls.get(), 1);
        assert!(err_ctrl.status_is_error);
        assert!(err_ctrl.project_file_path().is_none());
        assert!(err_ctrl.project_path_input.is_empty());

        *err_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        err_ctrl.open_project_with_dialogs(&err_dialogs);
        assert_eq!(err_dialogs.open_calls.get(), 2);
        assert!(!err_ctrl.status_is_error);
        assert_eq!(err_ctrl.project_file_path(), Some(proj_a.as_path()));

        *err_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Error("simulated dialog error 2".to_string());
        err_ctrl.open_project_with_dialogs(&err_dialogs);
        assert_eq!(err_dialogs.open_calls.get(), 3);
        assert!(err_ctrl.status_is_error);
        assert_eq!(err_ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(err_ctrl.project_path_input, proj_a.to_string_lossy());

        *err_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        err_ctrl.open_project_with_dialogs(&err_dialogs);
        assert_eq!(err_dialogs.open_calls.get(), 4);
        assert!(!err_ctrl.status_is_error);
        assert_eq!(err_ctrl.project_file_path(), Some(proj_b.as_path()));

        // 4. Selecting a corrupt file (both from fresh state and with an active project) does not
        // poison `project_path_input`, so the next Open click still prompts the dialog.
        let mut corrupt_ctrl = DesktopController::new();
        let corrupt_dialogs = MockDialogs::new();

        *corrupt_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(corrupt.to_string_lossy().into_owned());
        corrupt_ctrl.open_project_with_dialogs(&corrupt_dialogs);
        assert_eq!(corrupt_dialogs.open_calls.get(), 1);
        assert!(corrupt_ctrl.status_is_error);
        assert!(corrupt_ctrl.project_file_path().is_none());
        assert!(corrupt_ctrl.project_path_input.is_empty());

        *corrupt_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        corrupt_ctrl.open_project_with_dialogs(&corrupt_dialogs);
        assert_eq!(corrupt_dialogs.open_calls.get(), 2);
        assert!(!corrupt_ctrl.status_is_error);
        assert_eq!(corrupt_ctrl.project_file_path(), Some(proj_a.as_path()));

        *corrupt_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(corrupt.to_string_lossy().into_owned());
        corrupt_ctrl.open_project_with_dialogs(&corrupt_dialogs);
        assert_eq!(corrupt_dialogs.open_calls.get(), 3);
        assert!(corrupt_ctrl.status_is_error);
        assert_eq!(corrupt_ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(corrupt_ctrl.project_path_input, proj_a.to_string_lossy());

        *corrupt_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        corrupt_ctrl.open_project_with_dialogs(&corrupt_dialogs);
        assert_eq!(corrupt_dialogs.open_calls.get(), 4);
        assert!(!corrupt_ctrl.status_is_error);
        assert_eq!(corrupt_ctrl.project_file_path(), Some(proj_b.as_path()));

        // 5. After Save As on a new project, Open .studio.json immediately prompts the dialog.
        let saved_new = root.join("saved_new.studio.json");
        let mut saver = DesktopController::new();
        let save_open_dialogs = MockDialogs::new();
        *save_open_dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(saved_new.to_string_lossy().into_owned());
        saver.save_project_as_with_dialogs(&save_open_dialogs);
        assert!(!saver.status_is_error);
        assert_eq!(saver.project_file_path(), Some(saved_new.as_path()));
        assert_eq!(saver.project_path_input, saved_new.to_string_lossy());

        *save_open_dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        saver.open_project_with_dialogs(&save_open_dialogs);
        assert_eq!(save_open_dialogs.open_calls.get(), 1);
        assert_eq!(saver.project_file_path(), Some(proj_a.as_path()));

        // 6. Clearing project_path_input while proj_a is active initializes dialog from proj_a.
        saver.project_path_input.clear();
        *save_open_dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Cancelled;
        saver.open_project_with_dialogs(&save_open_dialogs);
        assert_eq!(save_open_dialogs.open_calls.get(), 2);
        assert_eq!(
            save_open_dialogs
                .last_open_project_initial_path
                .borrow()
                .as_deref(),
            Some(proj_a.to_string_lossy().as_ref())
        );

        saver.browse_open_project(&save_open_dialogs);
        assert_eq!(save_open_dialogs.open_calls.get(), 3);
        assert_eq!(
            save_open_dialogs
                .last_open_project_initial_path
                .borrow()
                .as_deref(),
            Some(proj_a.to_string_lossy().as_ref())
        );

        // 7. Typing a different explicit file path opens directly without prompting the dialog.
        saver.project_path_input = proj_b.to_string_lossy().into_owned();
        let calls_before_direct = save_open_dialogs.open_calls.get();
        saver.open_project_with_dialogs(&save_open_dialogs);
        assert_eq!(save_open_dialogs.open_calls.get(), calls_before_direct);
        assert!(!saver.status_is_error);
        assert_eq!(saver.project_file_path(), Some(proj_b.as_path()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_open_project_button_repeated_dirty_unsaved_prompt_flows() {
        let root = temp_dir("open-btn-dirty");
        let proj_a = root.join("alpha.studio.json");
        let proj_b = root.join("beta.studio.json");
        let saved_new = root.join("fresh_saved.studio.json");
        let corrupt = root.join("corrupt.studio.json");
        write_named_fixture_project(&proj_a, "Alpha Project");
        write_named_fixture_project(&proj_b, "Beta Project");
        fs::write(&corrupt, "{ invalid").unwrap();

        let dialogs = MockDialogs::new();

        // 1. Dirty saved project -> Open #1 (Cancel prompt) -> Open #2 (Discard) -> Open #3 succeeds.
        let mut ctrl = DesktopController::new();
        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 1);

        ctrl.project_name_input = "Alpha Dirty Edits".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 2);
        std::assert_matches!(
            ctrl.pending_unsaved_action,
            Some(PendingProjectAction::OpenProject(ref p)) if p == &proj_b.to_string_lossy()
        );

        ctrl.confirm_unsaved_cancel();
        assert!(ctrl.pending_unsaved_action.is_none());
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));

        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 3);
        assert!(!ctrl.confirm_unsaved_discard());
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 4);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));

        // 2. Dirty saved project -> Open #1 (Save prompt) -> Open #2 succeeds and edits persisted.
        ctrl.project_name_input = "Alpha Persisted Edits".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 5);
        assert!(!ctrl.confirm_unsaved_save());
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));
        assert!(
            fs::read_to_string(&proj_a)
                .unwrap()
                .contains("Alpha Persisted Edits")
        );

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        ctrl.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 6);
        assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
        assert_eq!(ctrl.snapshot.summary.project_name, "Alpha Persisted Edits");

        // 3. Dirty unsaved fresh project -> Open #1 -> Save via Save dialog -> Open #2 succeeds.
        let mut unsaved = DesktopController::new();
        unsaved.project_name_input = "Fresh Unsaved".to_string();
        unsaved.apply_metadata();
        assert!(unsaved.has_unsaved_changes);

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        unsaved.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 7);
        std::assert_matches!(
            unsaved.pending_unsaved_action,
            Some(PendingProjectAction::OpenProject(_))
        );

        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(saved_new.to_string_lossy().into_owned());
        assert!(!unsaved.confirm_unsaved_save_with_dialogs(&dialogs));
        assert!(!unsaved.status_is_error);
        assert!(!unsaved.has_unsaved_changes);
        assert!(saved_new.is_file());
        assert_eq!(unsaved.project_file_path(), Some(proj_a.as_path()));

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        unsaved.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 8);
        assert_eq!(unsaved.project_file_path(), Some(proj_b.as_path()));

        // 4. Dirty project -> Open #1 (corrupt file) -> Discard -> open fails cleanly, input stays
        // on proj_b, and Open #2 prompts dialog and opens proj_a cleanly.
        unsaved.project_name_input = "Will Discard To Corrupt".to_string();
        unsaved.apply_metadata();
        assert!(unsaved.has_unsaved_changes);

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(corrupt.to_string_lossy().into_owned());
        unsaved.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 9);
        assert!(!unsaved.confirm_unsaved_discard());
        assert!(unsaved.status_is_error);
        assert!(unsaved.pending_unsaved_action.is_none());
        assert_eq!(unsaved.project_file_path(), Some(proj_b.as_path()));
        assert_eq!(unsaved.project_path_input, proj_b.to_string_lossy());

        *dialogs.open_project_result.borrow_mut() =
            OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        unsaved.open_project_with_dialogs(&dialogs);
        assert_eq!(dialogs.open_calls.get(), 10);
        assert!(!unsaved.status_is_error);
        assert_eq!(unsaved.project_file_path(), Some(proj_a.as_path()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_sibling_dialogs_support_repeated_invocations() {
        let root = temp_dir("sibling-repeat");
        let proj_dir = root.join("proj");
        let raw_dir = proj_dir.join("raw");
        let alt_raw_dir = root.join("alt_raw");
        let out_dir_a = root.join("out_a");
        let out_dir_b = root.join("out_b");
        fs::create_dir_all(&raw_dir).unwrap();
        fs::create_dir_all(&alt_raw_dir).unwrap();
        fs::create_dir_all(&out_dir_a).unwrap();
        fs::create_dir_all(&out_dir_b).unwrap();

        let wav_a = raw_dir.join("ping.wav");
        let wav_b = raw_dir.join("pong.wav");
        fs::write(&wav_a, make_test_wav(1, 48_000, 16, 128)).unwrap();
        fs::write(&wav_b, make_test_wav(1, 48_000, 16, 128)).unwrap();

        let proj_a = proj_dir.join("a.studio.json");
        let proj_b = proj_dir.join("b.studio.json");

        let mut ctrl = DesktopController::new();
        let dialogs = MockDialogs::new();

        // Save As repeated across Selected -> Cancelled -> Error -> Selected.
        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
        ctrl.save_project_as_with_dialogs(&dialogs);
        assert_eq!(dialogs.save_calls.get(), 1);
        assert!(!ctrl.status_is_error);

        *dialogs.save_project_result.borrow_mut() = SaveFileDialogResult::Cancelled;
        ctrl.save_project_as_with_dialogs(&dialogs);
        assert_eq!(dialogs.save_calls.get(), 2);
        assert!(!ctrl.status_is_error);

        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Error("save dialog error".to_string());
        ctrl.save_project_as_with_dialogs(&dialogs);
        assert_eq!(dialogs.save_calls.get(), 3);
        assert!(ctrl.status_is_error);

        *dialogs.save_project_result.borrow_mut() =
            SaveFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
        ctrl.save_project_as_with_dialogs(&dialogs);
        assert_eq!(dialogs.save_calls.get(), 4);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));

        // Open WAV (Sound & Asset) repeated across Selected -> Cancelled -> Error -> Selected.
        *dialogs.open_wav_result.borrow_mut() =
            OpenFileDialogResult::Selected(wav_a.to_string_lossy().into_owned());
        ctrl.browse_wav_for_sound(&dialogs);
        assert_eq!(dialogs.open_wav_calls.get(), 1);
        assert_eq!(ctrl.sound_form.source_path, "raw/ping.wav");

        *dialogs.open_wav_result.borrow_mut() = OpenFileDialogResult::Cancelled;
        ctrl.browse_wav_for_sound(&dialogs);
        assert_eq!(dialogs.open_wav_calls.get(), 2);
        assert_eq!(ctrl.sound_form.source_path, "raw/ping.wav");

        *dialogs.open_wav_result.borrow_mut() =
            OpenFileDialogResult::Error("wav dialog error".to_string());
        ctrl.browse_wav_for_asset(&dialogs);
        assert_eq!(dialogs.open_wav_calls.get(), 3);
        assert!(ctrl.status_is_error);

        *dialogs.open_wav_result.borrow_mut() =
            OpenFileDialogResult::Selected(wav_b.to_string_lossy().into_owned());
        ctrl.browse_wav_for_asset(&dialogs);
        assert_eq!(dialogs.open_wav_calls.get(), 4);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.asset_form.source_path, "raw/pong.wav");

        // Folder pickers (source WAV dir & export output dir) repeated across Selected -> Cancelled -> Error -> Selected.
        *dialogs.source_wav_folder_result.borrow_mut() =
            FolderDialogResult::Selected(raw_dir.to_string_lossy().into_owned());
        ctrl.browse_source_wav_dir(&dialogs);
        assert_eq!(dialogs.source_wav_folder_calls.get(), 1);
        assert!(!ctrl.status_is_error);

        *dialogs.source_wav_folder_result.borrow_mut() = FolderDialogResult::Cancelled;
        ctrl.browse_source_wav_dir(&dialogs);
        assert_eq!(dialogs.source_wav_folder_calls.get(), 2);

        *dialogs.source_wav_folder_result.borrow_mut() =
            FolderDialogResult::Error("source folder dialog error".to_string());
        ctrl.browse_source_wav_dir(&dialogs);
        assert_eq!(dialogs.source_wav_folder_calls.get(), 3);
        assert!(ctrl.status_is_error);

        *dialogs.source_wav_folder_result.borrow_mut() =
            FolderDialogResult::Selected(alt_raw_dir.to_string_lossy().into_owned());
        ctrl.browse_source_wav_dir(&dialogs);
        assert_eq!(dialogs.source_wav_folder_calls.get(), 4);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.source_wav_dir_input, alt_raw_dir.to_string_lossy());

        *dialogs.folder_result.borrow_mut() =
            FolderDialogResult::Selected(out_dir_a.to_string_lossy().into_owned());
        ctrl.browse_export_output_dir(&dialogs);
        assert_eq!(dialogs.folder_calls.get(), 1);
        assert!(!ctrl.status_is_error);

        *dialogs.folder_result.borrow_mut() = FolderDialogResult::Cancelled;
        ctrl.browse_export_output_dir(&dialogs);
        assert_eq!(dialogs.folder_calls.get(), 2);

        *dialogs.folder_result.borrow_mut() =
            FolderDialogResult::Error("export folder dialog error".to_string());
        ctrl.browse_export_output_dir(&dialogs);
        assert_eq!(dialogs.folder_calls.get(), 3);
        assert!(ctrl.status_is_error);

        *dialogs.folder_result.borrow_mut() =
            FolderDialogResult::Selected(out_dir_b.to_string_lossy().into_owned());
        ctrl.browse_export_output_dir(&dialogs);
        assert_eq!(dialogs.folder_calls.get(), 4);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.export_output_dir_input, out_dir_b.to_string_lossy());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_save_snapshot_gain_preserves_existing_filter_and_sends_overrides() {
        use studio_core::operations::{
            SnapshotBusOverrideView, SnapshotFilterOverride, SnapshotSendOverride,
        };

        let root = temp_dir("snapshot-preserve");
        let proj_path = root.join("snapshot_overrides.studio.json");

        let studio_json = r#"{
  "metadata": {
    "studio_format_version": "1.0.0",
    "target_console_version": "0.3.0",
    "target_console_commit": "7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5",
    "project_name": "Snapshot Preserve",
    "project_paths": {}
  },
  "export_settings": {
    "packaging_mode": "combined_json",
    "asset_base_url": "assets",
    "emit_bank_id": false,
    "emit_cli_handoff": false
  },
  "buses": {
    "master": {
      "gain": 1.0,
      "filter": {
        "type": "lowpass",
        "frequency": 12000.0
      }
    },
    "reverb_aux": {
      "gain": 0.9,
      "sends": {
        "master": 1.0
      }
    },
    "sfx": {
      "gain": 0.85,
      "sends": {
        "master": 0.5,
        "reverb_aux": 0.3
      }
    }
  },
  "sounds": {
    "click": {
      "kind": "leaf",
      "bus_id": "sfx",
      "asset_stem": "click",
      "manifest_priority": "low"
    }
  },
  "banks": {
    "core": {
      "sounds": ["click"]
    }
  },
  "snapshots": {
    "underwater": {
      "buses": {
        "master": {
          "gain": 0.8,
          "filter": null
        },
        "sfx": {
          "gain": 0.5,
          "filter": {
            "type": "lowpass",
            "frequency": 450.0,
            "Q": 1.5
          },
          "sends": {
            "master": null,
            "reverb_aux": 1.25
          }
        }
      }
    }
  },
  "events": {},
  "assets": {
    "click": {
      "stem": "click",
      "duration_sec": 0.5,
      "channels": 1,
      "sample_rate": 48000
    }
  }
}
"#;
        fs::write(&proj_path, studio_json).unwrap();

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.open_project();
        assert!(!ctrl.status_is_error, "open failed: {}", ctrl.status_banner);

        let expected_master = SnapshotBusOverrideView {
            bus_id: "master".to_string(),
            gain: Some(0.8),
            filter: SnapshotFilterOverride::Clear,
            sends: Vec::new(),
            rtpc: BTreeMap::new(),
        };
        let expected_sfx_before = SnapshotBusOverrideView {
            bus_id: "sfx".to_string(),
            gain: Some(0.5),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
                BiquadFilterType::Lowpass,
                450.0,
                Some(1.5),
            )),
            sends: vec![
                ("master".to_string(), SnapshotSendOverride::Remove),
                ("reverb_aux".to_string(), SnapshotSendOverride::Set(1.25)),
            ],
            rtpc: BTreeMap::new(),
        };
        assert_eq!(
            ctrl.snapshot.snapshots[0].bus_overrides,
            vec![expected_master.clone(), expected_sfx_before]
        );

        // Edit only gain on both buses via the existing M1/M2 Snapshots UI action.
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "sfx".to_string(),
            gain: "0.35".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_gain();
        assert!(
            !ctrl.status_is_error,
            "save_snapshot_gain failed: {}",
            ctrl.status_banner
        );

        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "master".to_string(),
            gain: "0.65".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_gain();
        assert!(
            !ctrl.status_is_error,
            "save_snapshot_gain failed: {}",
            ctrl.status_banner
        );

        let expected_master_after = SnapshotBusOverrideView {
            gain: Some(0.65),
            ..expected_master
        };
        let expected_sfx_after = SnapshotBusOverrideView {
            bus_id: "sfx".to_string(),
            gain: Some(0.35),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
                BiquadFilterType::Lowpass,
                450.0,
                Some(1.5),
            )),
            sends: vec![
                ("master".to_string(), SnapshotSendOverride::Remove),
                ("reverb_aux".to_string(), SnapshotSendOverride::Set(1.25)),
            ],
            rtpc: BTreeMap::new(),
        };
        assert_eq!(
            ctrl.snapshot.snapshots[0].bus_overrides,
            vec![expected_master_after.clone(), expected_sfx_after.clone()]
        );

        ctrl.save_project();
        assert!(!ctrl.status_is_error);

        let saved_raw = fs::read_to_string(&proj_path).unwrap();
        assert!(saved_raw.contains("\"filter\": null"));
        assert!(saved_raw.contains("\"master\": null"));
        assert!(saved_raw.contains("\"reverb_aux\": 1.25"));

        let mut reopened = DesktopController::new();
        reopened.project_path_input = proj_path.to_string_lossy().into_owned();
        reopened.open_project();
        assert!(!reopened.status_is_error);
        assert_eq!(
            reopened.snapshot.snapshots[0].bus_overrides,
            vec![expected_master_after, expected_sfx_after]
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_snapshot_override_selection_autofill_summaries_and_resets() {
        let root = temp_dir("snap-select-summaries");
        let proj_path = root.join("snap_select.studio.json");

        let studio_json = r#"{
  "metadata": {
    "studio_format_version": "1.0.0",
    "target_console_version": "0.3.0",
    "target_console_commit": "7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5",
    "project_name": "Snapshot Selection",
    "project_paths": {}
  },
  "export_settings": {
    "packaging_mode": "combined_json",
    "asset_base_url": "assets",
    "emit_bank_id": false,
    "emit_cli_handoff": false
  },
  "buses": {
    "master": { "gain": 1.0 },
    "delay_aux": { "gain": 0.8, "sends": { "master": 1.0 } },
    "reverb_aux": { "gain": 0.9, "sends": { "master": 1.0 } },
    "sfx": { "gain": 0.85, "sends": { "master": 0.5, "reverb_aux": 0.4, "delay_aux": 0.2 } },
    "voice": { "gain": 1.0 }
  },
  "sounds": {},
  "banks": {},
  "snapshots": {
    "complex": {
      "buses": {
        "master": { "gain": 0.9, "filter": null },
        "reverb_aux": { "gain": 0.75, "filter": { "type": "reverb", "reverbTime": 2.5, "reverbDecay": 1.8 } },
        "sfx": {
          "gain": 0.6,
          "filter": { "type": "bandpass", "frequency": 800.0, "Q": 1.25 },
          "sends": { "delay_aux": null, "reverb_aux": 0.5 }
        },
        "voice": { "gain": 1.1 }
      }
    }
  },
  "events": {},
  "assets": {}
}
"#;
        fs::write(&proj_path, studio_json).unwrap();

        let mut ctrl = DesktopController::new();
        assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(!ctrl.has_unsaved_changes);

        let snap = &ctrl.snapshot.snapshots[0];
        assert_eq!(ctrl.active_snapshot_id(), Some("complex"));
        assert_eq!(
            format_snapshot_row_summary(snap),
            "master=0.9 [filter: clear (null)], reverb_aux=0.75 [filter: reverb (time=2.5s, decay=1.8)], sfx=0.6 [filter: bandpass (800 Hz, Q=1.25); sends: delay_aux=remove, reverb_aux=x0.5], voice=1.1"
        );
        assert_eq!(
            format_snapshot_bus_override_summary(&snap.bus_overrides[0]),
            "gain=0.9  |  filter: clear (null)"
        );
        assert_eq!(
            format_snapshot_bus_override_summary(&snap.bus_overrides[2]),
            "gain=0.6  |  filter: bandpass (800 Hz, Q=1.25)  |  sends: delay_aux=remove, reverb_aux=x0.5"
        );
        assert_eq!(
            format_snapshot_bus_override_summary(&snap.bus_overrides[3]),
            "gain=1.1"
        );

        // Opening auto-selected snapshot 'complex' and first bus 'master' (Clear).
        assert_eq!(ctrl.snapshot_form.id, "complex");
        assert_eq!(ctrl.snapshot_form.bus_id, "master");
        assert_eq!(ctrl.snapshot_form.gain, "0.9");
        assert_eq!(ctrl.snapshot_form.filter_type_index, 1);
        assert!(ctrl.snapshot_form.filter_frequency.is_empty());

        // Select 'sfx' (biquad + 2 sends: delay_aux=null, reverb_aux=0.5).
        ctrl.select_snapshot_bus_override("complex", "sfx");
        assert_eq!(ctrl.snapshot_form.bus_id, "sfx");
        assert_eq!(ctrl.snapshot_form.gain, "0.6");
        assert_eq!(ctrl.snapshot_form.filter_type_index, 4); // bandpass (2 + 2)
        assert_eq!(ctrl.snapshot_form.filter_frequency, "800");
        assert_eq!(ctrl.snapshot_form.filter_q, "1.25");
        assert_eq!(ctrl.snapshot_form.send_target, "delay_aux");
        assert_eq!(ctrl.snapshot_form.send_mode_index, 1); // remove base send (null)
        assert!(ctrl.snapshot_form.send_multiplier.is_empty());

        // Select second send override ('reverb_aux' = x0.5).
        ctrl.select_snapshot_bus_send("reverb_aux");
        assert_eq!(ctrl.snapshot_form.send_target, "reverb_aux");
        assert_eq!(ctrl.snapshot_form.send_mode_index, 0);
        assert_eq!(ctrl.snapshot_form.send_multiplier, "0.5");

        // Select 'reverb_aux' bus override (reverb).
        ctrl.select_snapshot_bus_override("complex", "reverb_aux");
        assert_eq!(ctrl.snapshot_form.filter_type_index, 10);
        assert_eq!(ctrl.snapshot_form.filter_reverb_time, "2.5");
        assert_eq!(ctrl.snapshot_form.filter_reverb_decay, "1.8");
        assert!(ctrl.snapshot_form.filter_frequency.is_empty());
        assert!(ctrl.snapshot_form.send_target.is_empty());

        // Switching to a biquad type when Frequency is empty fills "1000" without dirtying.
        ctrl.set_snapshot_filter_type_index(2); // lowpass
        assert_eq!(ctrl.snapshot_form.filter_type_index, 2);
        assert_eq!(ctrl.snapshot_form.filter_frequency, "1000");
        assert!(!ctrl.has_unsaved_changes);

        // User-entered frequency is preserved when switching between biquad types.
        ctrl.snapshot_form.filter_frequency = "650".to_string();
        ctrl.set_snapshot_filter_type_index(7); // peaking
        assert_eq!(ctrl.snapshot_form.filter_frequency, "650");
        assert!(!ctrl.has_unsaved_changes);

        // Select 'voice' (Inherit) resets filter/sends fields.
        ctrl.select_snapshot_bus_override("complex", "voice");
        assert_eq!(ctrl.snapshot_form.filter_type_index, 0);
        assert!(ctrl.snapshot_form.filter_frequency.is_empty());
        assert!(ctrl.snapshot_form.filter_q.is_empty());
        assert!(ctrl.snapshot_form.filter_reverb_time.is_empty());
        assert!(ctrl.snapshot_form.filter_reverb_decay.is_empty());

        // Deleting snapshot resets snapshot form cleanly.
        ctrl.remove_snapshot("complex");
        assert!(ctrl.snapshot.snapshots.is_empty());
        assert!(ctrl.snapshot_form.id.is_empty());
        assert_eq!(ctrl.snapshot_form.bus_id, "master");
        assert_eq!(ctrl.snapshot_form.filter_type_index, 0);

        // new_project resets snapshot form cleanly.
        ctrl.snapshot_form.id = "temp".to_string();
        ctrl.snapshot_form.filter_type_index = 3;
        ctrl.snapshot_form.filter_frequency = "250".to_string();
        ctrl.has_unsaved_changes = false;
        ctrl.new_project();
        assert!(ctrl.snapshot_form.id.is_empty());
        assert_eq!(ctrl.snapshot_form.filter_type_index, 0);
        assert!(ctrl.snapshot_form.filter_frequency.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_snapshot_filter_and_sends_authoring_round_trips_and_exports() {
        let root = temp_dir("snap-authoring-export");
        let wav_path = root.join("raw/tone.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

        let proj_path = root.join("snap_authoring.studio.json");
        let out_combined = root.join("out_combined");
        let out_split = root.join("out_split");
        let out_ts = root.join("out_ts");

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);

        // Setup buses: master (lowpass), reverb_aux -> master, sfx -> master + reverb_aux.
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            filter_type_index: 1,
            filter_frequency: "12000".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "reverb_aux".to_string(),
            gain: "0.9".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.85".to_string(),
            send_target: "master".to_string(),
            send_gain: "0.5".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form.send_target = "reverb_aux".to_string();
        ctrl.bus_form.send_gain = "0.4".to_string();
        ctrl.save_bus();

        ctrl.sound_form = SoundFormState {
            id: "tone".to_string(),
            bus_id: "sfx".to_string(),
            source_path: "raw/tone.wav".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        // 1. Add snapshot 'underwater' -> 'sfx' with Biquad (Q omitted) and two send overrides.
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "sfx".to_string(),
            gain: "0.5".to_string(),
            filter_type_index: 2, // lowpass
            filter_frequency: "700".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.snapshot_form.send_target = "reverb_aux".to_string();
        ctrl.snapshot_form.send_mode_index = 0;
        ctrl.snapshot_form.send_multiplier = "1.5".to_string();
        ctrl.save_snapshot_bus_send();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.snapshot_form.send_target = "master".to_string();
        ctrl.snapshot_form.send_mode_index = 1; // remove base send (null)
        ctrl.save_snapshot_bus_send();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Update filter to Clear (null), then Reverb, then Biquad with Q, verifying sends are preserved.
        ctrl.snapshot_form.filter_type_index = 1; // clear (null)
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error);
        let sfx_clear = ctrl
            .snapshot
            .snapshots
            .iter()
            .find(|s| s.id == "underwater")
            .unwrap()
            .bus_overrides
            .iter()
            .find(|bo| bo.bus_id == "sfx")
            .unwrap()
            .clone();
        assert_eq!(sfx_clear.filter, SnapshotFilterOverride::Clear);
        assert_eq!(sfx_clear.sends.len(), 2);

        ctrl.snapshot_form.filter_type_index = 10; // reverb
        ctrl.snapshot_form.filter_reverb_time = "2.0".to_string();
        ctrl.snapshot_form.filter_reverb_decay = "2.5".to_string();
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error);

        ctrl.snapshot_form.filter_type_index = 2; // lowpass
        ctrl.snapshot_form.filter_frequency = "550".to_string();
        ctrl.snapshot_form.filter_q = "1.2".to_string();
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error);

        // Switch 'master' override to Clear (null), then Inherit, then back to Clear (null).
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "master".to_string(),
            gain: "0.8".to_string(),
            filter_type_index: 1, // clear (null)
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error);

        ctrl.snapshot_form.filter_type_index = 0; // inherit
        ctrl.save_snapshot_bus_override();
        assert_eq!(
            ctrl.snapshot
                .snapshots
                .iter()
                .find(|s| s.id == "underwater")
                .unwrap()
                .bus_overrides
                .iter()
                .find(|bo| bo.bus_id == "master")
                .unwrap()
                .filter,
            SnapshotFilterOverride::Inherit
        );

        ctrl.snapshot_form.filter_type_index = 1; // clear (null)
        ctrl.save_snapshot_bus_override();

        // Add send override directly to 'reverb_aux' (not yet in snapshot) -> requires valid Gain.
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "reverb_aux".to_string(),
            gain: "0.95".to_string(),
            send_target: "master".to_string(),
            send_mode_index: 0,
            send_multiplier: "0.75".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_send();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Update multiplier, switch to remove (null), then delete send override back to inherit.
        ctrl.snapshot_form.send_multiplier = "0.6".to_string();
        ctrl.save_snapshot_bus_send();
        ctrl.snapshot_form.send_mode_index = 1; // remove (null)
        ctrl.save_snapshot_bus_send();
        assert_eq!(
            ctrl.snapshot
                .snapshots
                .iter()
                .find(|s| s.id == "underwater")
                .unwrap()
                .bus_overrides
                .iter()
                .find(|bo| bo.bus_id == "reverb_aux")
                .unwrap()
                .sends,
            vec![("master".to_string(), SnapshotSendOverride::Remove)]
        );
        ctrl.delete_snapshot_bus_send("master");
        assert!(!ctrl.status_is_error);
        let rev_after_delete = ctrl
            .snapshot
            .snapshots
            .iter()
            .find(|s| s.id == "underwater")
            .unwrap()
            .bus_overrides
            .iter()
            .find(|bo| bo.bus_id == "reverb_aux")
            .unwrap()
            .clone();
        assert_eq!(rev_after_delete.gain, Some(0.95));
        assert!(rev_after_delete.sends.is_empty());

        // Remove Bus Override still deletes entire bus override entry cleanly.
        ctrl.remove_snapshot_bus_gain("underwater", "reverb_aux");
        assert!(!ctrl.status_is_error);
        assert!(
            !ctrl
                .snapshot
                .snapshots
                .iter()
                .find(|s| s.id == "underwater")
                .unwrap()
                .bus_overrides
                .iter()
                .any(|bo| bo.bus_id == "reverb_aux")
        );

        // Save .studio.json, reopen, and verify round-trip + all 3 export modes.
        ctrl.save_project();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        let mut reopened = DesktopController::new();
        assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!reopened.status_is_error);
        let sfx_reopened = reopened
            .snapshot
            .snapshots
            .iter()
            .find(|s| s.id == "underwater")
            .unwrap()
            .bus_overrides
            .iter()
            .find(|bo| bo.bus_id == "sfx")
            .unwrap();
        assert_eq!(
            sfx_reopened.filter,
            SnapshotFilterOverride::Set(BusFilterConfig::biquad(
                BiquadFilterType::Lowpass,
                550.0,
                Some(1.2),
            ))
        );
        assert_eq!(
            sfx_reopened.sends,
            vec![
                ("master".to_string(), SnapshotSendOverride::Remove),
                ("reverb_aux".to_string(), SnapshotSendOverride::Set(1.5)),
            ]
        );

        for (mode_idx, out_dir, target_file) in [
            (0, &out_combined, "scenegrid.config.json"),
            (1, &out_split, "snapshots.json"),
            (2, &out_ts, "Snapshots.ts"),
        ] {
            reopened.packaging_mode_index = mode_idx;
            reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
            reopened.export_package();
            assert!(!reopened.status_is_error, "{}", reopened.status_banner);
            let exported = fs::read_to_string(out_dir.join(target_file)).unwrap();
            assert!(exported.contains("\"filter\": null"));
            assert!(exported.contains("\"master\": null"));
            assert!(exported.contains("\"reverb_aux\": 1.5"));
            assert!(exported.contains("\"Q\": 1.2"));
            assert!(exported.contains("550"));
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_rejects_malformed_snapshot_inputs_and_surfaces_live_diagnostics() {
        let mut ctrl = DesktopController::new();
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.8".to_string(),
            send_target: "master".to_string(),
            send_gain: "0.5".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "sfx".to_string(),
            gain: "0.5".to_string(),
            filter_type_index: 2, // lowpass
            filter_frequency: "800".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error);
        ctrl.has_unsaved_changes = false;

        let before_errors = ctrl.snapshot.snapshots.clone();

        // Malformed bus override inputs (blank/non-numeric/non-finite) must error with zero mutation.
        let bad_filter_cases = [
            ("", 0, "", "", "", ""),
            ("bad_gain", 0, "", "", "", ""),
            ("NaN", 0, "", "", "", ""),
            ("0.5", 2, "", "", "", ""),
            ("0.5", 2, "bad_freq", "", "", ""),
            ("0.5", 2, "800", "bad_q", "", ""),
            ("0.5", 2, "800", "inf", "", ""),
            ("0.5", 10, "", "", "bad_time", ""),
            ("0.5", 10, "", "", "2.0", "bad_decay"),
        ];
        for (gain, mode, freq, q, rev_time, rev_decay) in bad_filter_cases {
            ctrl.select_snapshot_bus_override("underwater", "sfx");
            ctrl.snapshot_form.gain = gain.to_string();
            ctrl.snapshot_form.filter_type_index = mode;
            ctrl.snapshot_form.filter_frequency = freq.to_string();
            ctrl.snapshot_form.filter_q = q.to_string();
            ctrl.snapshot_form.filter_reverb_time = rev_time.to_string();
            ctrl.snapshot_form.filter_reverb_decay = rev_decay.to_string();
            ctrl.save_snapshot_bus_override();
            assert!(ctrl.status_is_error);
            assert!(!ctrl.has_unsaved_changes);
            assert_eq!(ctrl.snapshot.snapshots, before_errors);
        }

        // Malformed send override inputs must error with zero mutation.
        for (target, mode, mult, gain) in [
            ("", 0, "0.5", "0.5"),
            ("master", 0, "", "0.5"),
            ("master", 0, "bad_mult", "0.5"),
            ("master", 0, "inf", "0.5"),
        ] {
            ctrl.select_snapshot_bus_override("underwater", "sfx");
            ctrl.snapshot_form.send_target = target.to_string();
            ctrl.snapshot_form.send_mode_index = mode;
            ctrl.snapshot_form.send_multiplier = mult.to_string();
            ctrl.snapshot_form.gain = gain.to_string();
            ctrl.save_snapshot_bus_send();
            assert!(ctrl.status_is_error);
            assert!(!ctrl.has_unsaved_changes);
            assert_eq!(ctrl.snapshot.snapshots, before_errors);
        }

        // Adding a send override to a new bus in snapshot requires valid Gain.
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "master".to_string(),
            gain: String::new(),
            send_target: "sfx".to_string(),
            send_mode_index: 0,
            send_multiplier: "0.5".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_send();
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.snapshots, before_errors);

        // Out-of-bounds filter frequency = 0 surfaces `invalid_snapshot_bus_filter`.
        ctrl.select_snapshot_bus_override("underwater", "sfx");
        ctrl.snapshot_form.filter_type_index = 2;
        ctrl.snapshot_form.filter_frequency = "0".to_string();
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.diagnostics.iter().any(|d| {
            d.code == "invalid_snapshot_bus_filter"
                && d.entity_type == "snapshot"
                && d.entity_id == "underwater"
        }));

        // Restore valid filter, then test invalid_snapshot_send_gain (multiplier = 5.0).
        ctrl.snapshot_form.filter_frequency = "800".to_string();
        ctrl.save_snapshot_bus_override();
        ctrl.snapshot_form.send_target = "master".to_string();
        ctrl.snapshot_form.send_mode_index = 0;
        ctrl.snapshot_form.send_multiplier = "5.0".to_string();
        ctrl.save_snapshot_bus_send();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.diagnostics.iter().any(|d| {
            d.code == "invalid_snapshot_send_gain"
                && d.entity_type == "snapshot"
                && d.entity_id == "underwater"
        }));

        // Self-send surfaces `self_bus_send`.
        ctrl.snapshot_form.send_target = "sfx".to_string();
        ctrl.snapshot_form.send_multiplier = "0.5".to_string();
        ctrl.save_snapshot_bus_send();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "self_bus_send" && d.entity_id == "underwater")
        );

        // Unknown target bus surfaces `unknown_bus_reference`.
        ctrl.snapshot_form.send_target = "missing_bus".to_string();
        ctrl.save_snapshot_bus_send();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "unknown_bus_reference" && d.entity_id == "underwater")
        );

        // Snapshot-introduced cycle (master -> sfx while sfx -> master) surfaces `cyclic_bus_send`.
        ctrl.delete_snapshot_bus_send("sfx");
        ctrl.delete_snapshot_bus_send("missing_bus");
        ctrl.snapshot_form.send_target = "master".to_string();
        ctrl.snapshot_form.send_multiplier = "1.0".to_string();
        ctrl.save_snapshot_bus_send();
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "master".to_string(),
            gain: "1.0".to_string(),
            send_target: "sfx".to_string(),
            send_mode_index: 0,
            send_multiplier: "0.5".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_send();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "cyclic_bus_send" && d.entity_id == "underwater")
        );
    }

    #[test]
    fn desktop_controller_save_sound_preserves_m3_leaf_sound_fields() {
        let mut ctrl = DesktopController::new();
        let mut core = StudioCore::new();
        core.create_project("preserve-m3-sound");

        let mut music = studio_core::scenegrid::model::BusConfig::new(0.8);
        music.sidechain = Some(BusSidechainConfig { enabled: true });
        core.add_bus("music", music).unwrap();
        core.add_bus("sfx", studio_core::scenegrid::model::BusConfig::new(1.0))
            .unwrap();
        core.add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
            "impact", 1.0, 1, 48_000,
        ))
        .unwrap();
        core.add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
            "impact_tail",
            1.0,
            1,
            48_000,
        ))
        .unwrap();
        core.add_sound(
            "impact_tail",
            studio_core::scenegrid::model::SoundConfig::leaf("sfx", "impact_tail"),
        )
        .unwrap();

        let expected_ducking = studio_core::operations::SoundDuckingConfig {
            target: Some(studio_core::operations::DuckingTarget::Single(
                "music".to_string(),
            )),
            intensity: Some(0.55),
        };
        let expected_spatial = studio_core::operations::SpatialSetting::Config(
            studio_core::operations::SpatialConfig {
                distance_model: Some(studio_core::operations::SpatialDistanceModel::Exponential),
                panning_model: Some(studio_core::operations::SpatialPanningModel::Hrtf),
                ref_distance: Some(1.5),
                max_distance: Some(75.0),
                rolloff_factor: Some(1.25),
            },
        );

        let mut impact = studio_core::scenegrid::model::SoundConfig::leaf("sfx", "impact");
        impact.ducking = Some(expected_ducking.clone());
        impact.tail = Some("impact_tail".to_string());
        impact.spatial = Some(expected_spatial.clone());
        impact.has_panner = Some(true);
        core.add_sound("impact", impact).unwrap();
        core.add_bank(
            "core",
            studio_core::scenegrid::model::BankConfig::new(vec![
                "impact".to_string(),
                "impact_tail".to_string(),
            ]),
        )
        .unwrap();

        let tmp_dir = temp_dir("preserve-m3-sound");
        let proj_path = tmp_dir.join("project.studio.json");
        core.save_project_file(&proj_path).unwrap();

        ctrl.open_project_path(&proj_path.to_string_lossy());
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Edit basic M1/M2 sound fields through DesktopController::save_sound.
        ctrl.select_sound("impact");
        ctrl.sound_form.is_loop = true;
        ctrl.sound_form.pitch_var = "0.08".to_string();
        ctrl.sound_form.priority_index = 1;
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let edited = ctrl
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == "impact")
            .unwrap();
        assert!(edited.is_loop);
        assert_eq!(edited.pitch_var, Some(0.08));
        assert_eq!(edited.manifest_priority, "high");
        assert_eq!(edited.ducking, Some(expected_ducking.clone()));
        assert_eq!(edited.tail.as_deref(), Some("impact_tail"));
        assert_eq!(edited.spatial, Some(expected_spatial.clone()));
        assert_eq!(edited.has_panner, Some(true));

        // Verify persistence after re-saving and re-opening.
        ctrl.save_project();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        let mut reopened = StudioCore::new();
        reopened.open_project_file(&proj_path).unwrap();
        let persisted = &reopened.project().unwrap().sounds["impact"];
        assert_eq!(persisted.ducking, Some(expected_ducking));
        assert_eq!(persisted.tail.as_deref(), Some("impact_tail"));
        assert_eq!(persisted.spatial, Some(expected_spatial));
        assert_eq!(persisted.has_panner, Some(true));

        // Brand-new sound created via DesktopController starts with None for M3 fields.
        ctrl.sound_form = SoundFormState {
            id: "fresh_sfx".to_string(),
            bus_id: "sfx".to_string(),
            stem: "impact".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        let fresh = ctrl
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == "fresh_sfx")
            .unwrap();
        assert_eq!(fresh.ducking, None);
        assert_eq!(fresh.tail, None);
        assert_eq!(fresh.spatial, None);
        assert_eq!(fresh.has_panner, None);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn desktop_controller_sound_m3_selection_summaries_and_reset() {
        let root = temp_dir("sound-m3-select");
        let wav_path = root.join("raw/tone.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

        let mut core = StudioCore::new();
        core.create_project("sound-m3-select");
        let mut music = studio_core::scenegrid::model::BusConfig::new(0.8);
        music.sidechain = Some(BusSidechainConfig { enabled: true });
        core.add_bus("music", music).unwrap();
        let mut ambience = studio_core::scenegrid::model::BusConfig::new(0.7);
        ambience.sidechain = Some(BusSidechainConfig { enabled: true });
        core.add_bus("ambience", ambience).unwrap();
        core.add_bus("sfx", studio_core::scenegrid::model::BusConfig::new(1.0))
            .unwrap();
        core.add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::with_source(
            "tone",
            "raw/tone.wav",
            0.1,
            1,
            48_000,
        ))
        .unwrap();

        // 1. Plain M1/M2 sound -> empty M3 summary.
        core.add_sound(
            "plain",
            studio_core::scenegrid::model::SoundConfig::leaf("sfx", "tone"),
        )
        .unwrap();

        // 2. Ducking enabled with omitted target & intensity + spatial: false.
        let mut duck_empty = studio_core::scenegrid::model::SoundConfig::leaf("sfx", "tone");
        duck_empty.ducking = Some(SoundDuckingConfig {
            target: None,
            intensity: None,
        });
        duck_empty.spatial = Some(SpatialSetting::Bool(false));
        core.add_sound("duck_empty", duck_empty).unwrap();

        // 3. Single ducking target + intensity + tail + spatial: true + hasPanner: true.
        let mut single_duck = studio_core::scenegrid::model::SoundConfig::leaf("sfx", "tone");
        single_duck.ducking = Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Single("music".to_string())),
            intensity: Some(0.5),
        });
        single_duck.tail = Some("plain".to_string());
        single_duck.spatial = Some(SpatialSetting::Bool(true));
        single_duck.has_panner = Some(true);
        core.add_sound("single_duck", single_duck).unwrap();

        // 4. Multi ducking target + intensity + custom spatial (all 5 fields).
        let mut custom_spatial = studio_core::scenegrid::model::SoundConfig::leaf("sfx", "tone");
        custom_spatial.ducking = Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Multiple(vec![
                "music".to_string(),
                "ambience".to_string(),
            ])),
            intensity: Some(0.4),
        });
        custom_spatial.spatial = Some(SpatialSetting::Config(SpatialConfig {
            distance_model: Some(SpatialDistanceModel::Exponential),
            panning_model: Some(SpatialPanningModel::Hrtf),
            ref_distance: Some(2.0),
            max_distance: Some(150.0),
            rolloff_factor: Some(1.5),
        }));
        core.add_sound("custom_spatial", custom_spatial).unwrap();

        // 5. Custom spatial with empty defaults.
        let mut custom_defaults = studio_core::scenegrid::model::SoundConfig::leaf("sfx", "tone");
        custom_defaults.spatial = Some(SpatialSetting::Config(SpatialConfig::default()));
        core.add_sound("custom_defaults", custom_defaults).unwrap();

        core.add_bank(
            "core",
            studio_core::scenegrid::model::BankConfig::new(vec![
                "plain".to_string(),
                "duck_empty".to_string(),
                "single_duck".to_string(),
                "custom_spatial".to_string(),
                "custom_defaults".to_string(),
            ]),
        )
        .unwrap();

        let proj_path = root.join("project.studio.json");
        core.save_project_file(&proj_path).unwrap();

        let mut ctrl = DesktopController::new();
        assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let summary_of = |ctrl: &DesktopController, id: &str| {
            let view = ctrl.snapshot.sounds.iter().find(|s| s.id == id).unwrap();
            format_sound_m3_summary(view)
        };
        assert_eq!(summary_of(&ctrl, "plain"), "");
        assert_eq!(
            summary_of(&ctrl, "duck_empty"),
            "ducking: (no target)  |  spatial: false"
        );
        assert_eq!(
            summary_of(&ctrl, "single_duck"),
            "ducking: music (0.5)  |  tail: plain  |  spatial: true  |  panner: stereo"
        );
        assert_eq!(
            summary_of(&ctrl, "custom_spatial"),
            "ducking: music, ambience (0.4)  |  spatial: 3D (HRTF, exponential, ref=2, max=150, rolloff=1.5)"
        );
        assert_eq!(
            summary_of(&ctrl, "custom_defaults"),
            "spatial: 3D (defaults)"
        );

        // Selecting plain resets all M3 form fields.
        ctrl.select_sound("plain");
        assert!(ctrl.sound_form.tail.is_empty());
        assert!(!ctrl.sound_form.has_panner);
        assert!(!ctrl.sound_form.ducking_enabled);
        assert!(ctrl.sound_form.ducking_targets.is_empty());
        assert!(ctrl.sound_form.ducking_intensity.is_empty());
        assert_eq!(ctrl.sound_form.spatial_mode_index, 0);
        assert_eq!(ctrl.sound_form.spatial_distance_model_index, 0);
        assert_eq!(ctrl.sound_form.spatial_panning_model_index, 0);
        assert!(ctrl.sound_form.spatial_ref_distance.is_empty());
        assert!(ctrl.sound_form.spatial_max_distance.is_empty());
        assert!(ctrl.sound_form.spatial_rolloff_factor.is_empty());

        // Selecting duck_empty distinguishes enabled ducking with empty inputs & spatial: false.
        ctrl.select_sound("duck_empty");
        assert!(ctrl.sound_form.ducking_enabled);
        assert!(ctrl.sound_form.ducking_targets.is_empty());
        assert!(ctrl.sound_form.ducking_intensity.is_empty());
        assert_eq!(ctrl.sound_form.spatial_mode_index, 1);

        // Selecting single_duck populates single target, intensity, tail, spatial: true, hasPanner.
        ctrl.select_sound("single_duck");
        assert_eq!(ctrl.sound_form.tail, "plain");
        assert!(ctrl.sound_form.has_panner);
        assert!(ctrl.sound_form.ducking_enabled);
        assert_eq!(ctrl.sound_form.ducking_targets, "music");
        assert_eq!(ctrl.sound_form.ducking_intensity, "0.5");
        assert_eq!(ctrl.sound_form.spatial_mode_index, 2);

        // Selecting custom_spatial populates multi targets + all 5 custom spatial fields.
        ctrl.select_sound("custom_spatial");
        assert!(!ctrl.sound_form.has_panner);
        assert!(ctrl.sound_form.ducking_enabled);
        assert_eq!(ctrl.sound_form.ducking_targets, "music, ambience");
        assert_eq!(ctrl.sound_form.ducking_intensity, "0.4");
        assert_eq!(ctrl.sound_form.spatial_mode_index, 3);
        assert_eq!(ctrl.sound_form.spatial_distance_model_index, 3);
        assert_eq!(ctrl.sound_form.spatial_panning_model_index, 1);
        assert_eq!(ctrl.sound_form.spatial_ref_distance, "2");
        assert_eq!(ctrl.sound_form.spatial_max_distance, "150");
        assert_eq!(ctrl.sound_form.spatial_rolloff_factor, "1.5");

        // Changing spatial mode clamps invalid values without marking dirty.
        ctrl.has_unsaved_changes = false;
        ctrl.set_sound_spatial_mode_index(99);
        assert_eq!(ctrl.sound_form.spatial_mode_index, 0);
        assert!(!ctrl.has_unsaved_changes);

        // Reset form clears all M3 draft fields back to defaults.
        ctrl.select_sound("custom_spatial");
        ctrl.reset_sound_form();
        assert!(ctrl.sound_form.id.is_empty());
        assert_eq!(ctrl.sound_form.bus_id, "master");
        assert_eq!(ctrl.sound_form.bank_id, "core");
        assert!(ctrl.sound_form.tail.is_empty());
        assert!(!ctrl.sound_form.has_panner);
        assert!(!ctrl.sound_form.ducking_enabled);
        assert!(ctrl.sound_form.ducking_targets.is_empty());
        assert!(ctrl.sound_form.ducking_intensity.is_empty());
        assert_eq!(ctrl.sound_form.spatial_mode_index, 0);
        assert!(ctrl.sound_form.spatial_ref_distance.is_empty());

        // Removing currently selected sound selects remaining or resets cleanly.
        for id in [
            "custom_spatial",
            "custom_defaults",
            "duck_empty",
            "single_duck",
            "plain",
        ] {
            ctrl.select_sound(id);
            ctrl.remove_sound(id);
            assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        }
        assert!(ctrl.snapshot.sounds.is_empty());
        assert!(ctrl.sound_form.id.is_empty());
        assert!(!ctrl.sound_form.ducking_enabled);
        assert_eq!(ctrl.sound_form.spatial_mode_index, 0);

        // new_project resets sound form cleanly.
        ctrl.sound_form.tail = "ghost".to_string();
        ctrl.sound_form.ducking_enabled = true;
        ctrl.sound_form.spatial_mode_index = 3;
        ctrl.has_unsaved_changes = false;
        ctrl.new_project();
        assert!(ctrl.sound_form.tail.is_empty());
        assert!(!ctrl.sound_form.ducking_enabled);
        assert_eq!(ctrl.sound_form.spatial_mode_index, 0);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_sound_m3_authoring_round_trips_and_exports() {
        let root = temp_dir("sound-m3-authoring");
        let wav_hit = root.join("raw/hit.wav");
        let wav_tail = root.join("raw/hit_tail.wav");
        fs::create_dir_all(wav_hit.parent().unwrap()).unwrap();
        fs::write(&wav_hit, make_test_wav(1, 48_000, 16, 4_800)).unwrap();
        fs::write(&wav_tail, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

        let proj_path = root.join("sound_m3.studio.json");
        let out_combined = root.join("out_combined");
        let out_split = root.join("out_split");
        let out_ts = root.join("out_ts");

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);

        // Setup buses: master, music (sidechain enabled), ambience (sidechain enabled), sfx.
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        for bus_id in ["music", "ambience"] {
            ctrl.bus_form = BusFormState {
                id: bus_id.to_string(),
                gain: "0.8".to_string(),
                send_target: "master".to_string(),
                send_gain: "1.0".to_string(),
                sidechain_enabled: true,
                ..BusFormState::default()
            };
            ctrl.save_bus();
        }
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.9".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        // Save tail sound with hasPanner = true and spatial = false.
        ctrl.sound_form = SoundFormState {
            id: "hit_tail".to_string(),
            bus_id: "sfx".to_string(),
            source_path: "raw/hit_tail.wav".to_string(),
            bank_id: "core".to_string(),
            has_panner: true,
            spatial_mode_index: 1, // disabled (false)
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Save main sound with single ducking target, tail, custom spatial (all 5 fields).
        ctrl.sound_form = SoundFormState {
            id: "hit".to_string(),
            bus_id: "sfx".to_string(),
            source_path: "raw/hit.wav".to_string(),
            bank_id: "core".to_string(),
            tail: "hit_tail".to_string(),
            has_panner: false,
            ducking_enabled: true,
            ducking_targets: "music".to_string(),
            ducking_intensity: "0.35".to_string(),
            spatial_mode_index: 3,           // custom config
            spatial_distance_model_index: 2, // inverse
            spatial_panning_model_index: 2,  // equalpower
            spatial_ref_distance: "1.5".to_string(),
            spatial_max_distance: "90".to_string(),
            spatial_rolloff_factor: "1.2".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(ctrl.has_unsaved_changes);

        let hit_view = ctrl
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == "hit")
            .unwrap()
            .clone();
        assert_eq!(hit_view.tail.as_deref(), Some("hit_tail"));
        assert_eq!(hit_view.has_panner, None);
        assert_eq!(
            hit_view.ducking,
            Some(SoundDuckingConfig {
                target: Some(DuckingTarget::Single("music".to_string())),
                intensity: Some(0.35),
            })
        );
        assert_eq!(
            hit_view.spatial,
            Some(SpatialSetting::Config(SpatialConfig {
                distance_model: Some(SpatialDistanceModel::Inverse),
                panning_model: Some(SpatialPanningModel::Equalpower),
                ref_distance: Some(1.5),
                max_distance: Some(90.0),
                rolloff_factor: Some(1.2),
            }))
        );

        // Disable M3 fields back to None and verify clean clearing.
        ctrl.select_sound("hit");
        ctrl.sound_form.tail.clear();
        ctrl.sound_form.ducking_enabled = false;
        ctrl.sound_form.spatial_mode_index = 0; // none
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        let cleared = ctrl.snapshot.sounds.iter().find(|s| s.id == "hit").unwrap();
        assert_eq!(cleared.ducking, None);
        assert_eq!(cleared.tail, None);
        assert_eq!(cleared.spatial, None);
        assert_eq!(cleared.has_panner, None);

        // Re-apply multi-target ducking + custom spatial + tail for round-trip & export.
        ctrl.select_sound("hit");
        ctrl.sound_form.tail = "hit_tail".to_string();
        ctrl.sound_form.ducking_enabled = true;
        ctrl.sound_form.ducking_targets = "music, ambience".to_string();
        ctrl.sound_form.ducking_intensity = "1".to_string();
        ctrl.sound_form.spatial_mode_index = 3;
        ctrl.sound_form.spatial_distance_model_index = 1; // linear
        ctrl.sound_form.spatial_panning_model_index = 1; // HRTF
        ctrl.sound_form.spatial_ref_distance = "2.5".to_string();
        ctrl.sound_form.spatial_max_distance = "120".to_string();
        ctrl.sound_form.spatial_rolloff_factor = "0.8".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.save_project();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let mut reopened = DesktopController::new();
        assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        reopened.select_sound("hit");
        assert_eq!(reopened.sound_form.tail, "hit_tail");
        assert!(reopened.sound_form.ducking_enabled);
        assert_eq!(reopened.sound_form.ducking_targets, "music, ambience");
        assert_eq!(reopened.sound_form.ducking_intensity, "1");
        assert_eq!(reopened.sound_form.spatial_mode_index, 3);
        assert_eq!(reopened.sound_form.spatial_distance_model_index, 1);
        assert_eq!(reopened.sound_form.spatial_panning_model_index, 1);
        assert_eq!(reopened.sound_form.spatial_ref_distance, "2.5");
        assert_eq!(reopened.sound_form.spatial_max_distance, "120");
        assert_eq!(reopened.sound_form.spatial_rolloff_factor, "0.8");

        reopened.select_sound("hit_tail");
        assert!(reopened.sound_form.has_panner);
        assert_eq!(reopened.sound_form.spatial_mode_index, 1);

        // Export across all 3 packaging modes and verify M3 fields in payloads.
        for (mode_idx, out_dir, target_file) in [
            (0, &out_combined, "scenegrid.config.json"),
            (1, &out_split, "sound-map.json"),
            (2, &out_ts, "SoundMap.ts"),
        ] {
            reopened.packaging_mode_index = mode_idx;
            reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
            reopened.export_package();
            assert!(!reopened.status_is_error, "{}", reopened.status_banner);
            let exported = fs::read_to_string(out_dir.join(target_file)).unwrap();
            assert!(exported.contains("\"ducking\""));
            assert!(exported.contains("\"music\""));
            assert!(exported.contains("\"ambience\""));
            assert!(exported.contains("\"tail\": \"hit_tail\""));
            assert!(exported.contains("\"distanceModel\": \"linear\""));
            assert!(exported.contains("\"panningModel\": \"HRTF\""));
            assert!(exported.contains("\"refDistance\": 2.5"));
            assert!(exported.contains("\"maxDistance\": 120"));
            assert!(exported.contains("\"rolloffFactor\": 0.8"));
            assert!(exported.contains("\"spatial\": false"));
            assert!(exported.contains("\"hasPanner\": true"));
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_rejects_malformed_sound_m3_inputs_and_surfaces_live_diagnostics() {
        let root = temp_dir("sound-m3-diags");
        let wav_path = root.join("raw/tone.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

        let proj_path = root.join("sound_m3_diags.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "music".to_string(),
            gain: "0.8".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            sidechain_enabled: true,
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "ambience".to_string(),
            gain: "0.8".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            sidechain_enabled: true,
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "1.0".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.sound_form = SoundFormState {
            id: "tone".to_string(),
            bus_id: "sfx".to_string(),
            source_path: "raw/tone.wav".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);
        ctrl.has_unsaved_changes = false;

        let before_sounds = ctrl.snapshot.sounds.clone();

        // Malformed numeric inputs and malformed comma-separated targets must error with zero mutation.
        let malformed_cases = [
            ("music", "bad_int", 0, 0, 0, "", "", ""),
            ("music", "NaN", 0, 0, 0, "", "", ""),
            ("music", "inf", 0, 0, 0, "", "", ""),
            (",", "", 0, 0, 0, "", "", ""),
            ("music,", "", 0, 0, 0, "", "", ""),
            (",music", "", 0, 0, 0, "", "", ""),
            ("music, , ambience", "", 0, 0, 0, "", "", ""),
            ("", "", 3, 0, 0, "bad_ref", "", ""),
            ("", "", 3, 0, 0, "1.0", "bad_max", ""),
            ("", "", 3, 0, 0, "1.0", "100", "inf"),
            ("", "", 3, 99, 0, "", "", ""),
            ("", "", 3, 0, 99, "", "", ""),
            ("", "", 99, 0, 0, "", "", ""),
        ];

        for (targets, intensity, mode, dist, pan, ref_d, max_d, rolloff) in malformed_cases {
            ctrl.select_sound("tone");
            ctrl.sound_form.ducking_enabled = true;
            ctrl.sound_form.ducking_targets = targets.to_string();
            ctrl.sound_form.ducking_intensity = intensity.to_string();
            ctrl.sound_form.spatial_mode_index = mode;
            ctrl.sound_form.spatial_distance_model_index = dist;
            ctrl.sound_form.spatial_panning_model_index = pan;
            ctrl.sound_form.spatial_ref_distance = ref_d.to_string();
            ctrl.sound_form.spatial_max_distance = max_d.to_string();
            ctrl.sound_form.spatial_rolloff_factor = rolloff.to_string();
            ctrl.save_sound();
            assert!(ctrl.status_is_error);
            assert!(!ctrl.has_unsaved_changes);
            assert_eq!(ctrl.snapshot.sounds, before_sounds);
        }

        // Hidden invalid inputs must be ignored when ducking is unchecked and spatial is not custom.
        ctrl.select_sound("tone");
        ctrl.sound_form.ducking_enabled = false;
        ctrl.sound_form.ducking_targets = "music,".to_string();
        ctrl.sound_form.ducking_intensity = "bad".to_string();
        ctrl.sound_form.spatial_mode_index = 2; // enabled (true)
        ctrl.sound_form.spatial_ref_distance = "bad".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Live diagnostic errors: ducking_target_sidechain_disabled + invalid_ducking_config + self_sound_tail + invalid_spatial_config
        ctrl.select_sound("tone");
        ctrl.sound_form.tail = "tone".to_string();
        ctrl.sound_form.ducking_enabled = true;
        ctrl.sound_form.ducking_targets = "master".to_string(); // master has sidechain disabled
        ctrl.sound_form.ducking_intensity = "-0.2".to_string();
        ctrl.sound_form.spatial_mode_index = 3;
        ctrl.sound_form.spatial_ref_distance = "50".to_string();
        ctrl.sound_form.spatial_max_distance = "10".to_string(); // < ref_distance
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);
        for expected_code in [
            "ducking_target_sidechain_disabled",
            "invalid_ducking_config",
            "self_sound_tail",
            "invalid_spatial_config",
        ] {
            assert!(
                ctrl.diagnostics
                    .iter()
                    .any(|d| d.code == expected_code && d.entity_id == "tone"),
                "missing diagnostic {expected_code}: {:?}",
                ctrl.diagnostics
            );
        }

        // Unknown tail sound surfaces unknown_sound_reference.
        ctrl.sound_form.tail = "missing_tail".to_string();
        ctrl.save_sound();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "unknown_sound_reference" && d.entity_id == "tone")
        );

        // Live diagnostic warnings: ghost_ducking_risk, ducking_multi_target_intensity_quirk, shadowed_has_panner.
        ctrl.snapshot_form = SnapshotFormState {
            id: "mute_sfx".to_string(),
            bus_id: "sfx".to_string(),
            gain: "0".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error);

        ctrl.select_sound("tone");
        ctrl.sound_form.tail.clear();
        ctrl.sound_form.has_panner = true;
        ctrl.sound_form.ducking_enabled = true;
        ctrl.sound_form.ducking_targets = "music, ambience".to_string();
        ctrl.sound_form.ducking_intensity = "0.5".to_string();
        ctrl.sound_form.spatial_mode_index = 2; // enabled (true) -> shadows hasPanner
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);

        for expected_warning in [
            "ghost_ducking_risk",
            "ducking_multi_target_intensity_quirk",
            "shadowed_has_panner",
        ] {
            assert!(
                ctrl.diagnostics.iter().any(|d| {
                    d.severity == "warning" && d.code == expected_warning && d.entity_id == "tone"
                }),
                "missing warning {expected_warning}: {:?}",
                ctrl.diagnostics
            );
        }

        // Spatial disabled (false) + hasPanner = true must NOT emit shadowed_has_panner.
        ctrl.sound_form.spatial_mode_index = 1; // disabled (false)
        ctrl.save_sound();
        assert!(
            !ctrl
                .diagnostics
                .iter()
                .any(|d| d.code == "shadowed_has_panner")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_preserves_metadata_and_guards_deferred_m5_m6_event_actions() {
        let root = temp_dir("deferred-event-guard");
        let proj_path = root.join("deferred_events.studio.json");
        let project_json = r#"{
  "metadata": {
    "studio_format_version": "1.0.0",
    "target_console_version": "0.3.0",
    "project_name": "deferred-event-guard"
  },
  "export_settings": {
    "packaging_mode": "combined_json",
    "asset_base_url": "assets",
    "emit_bank_id": false,
    "emit_cli_handoff": false
  },
  "buses": {
    "master": { "gain": 1.0 }
  },
  "sounds": {
    "click": {
      "kind": "leaf",
      "bus_id": "master",
      "asset_stem": "click",
      "manifest_priority": "low"
    }
  },
  "banks": {
    "core": { "sounds": ["click"] }
  },
  "snapshots": {
    "quiet": { "buses": { "master": { "gain": 0.5 } } }
  },
  "events": {
    "mixed_evt": {
      "actions": [
        {
          "type": "play",
          "target": "click",
          "delay": 50.0,
          "probability": 0.75,
          "tags": ["ui", "sfx"]
        },
        {
          "type": "set_rtpc",
          "param": "health",
          "value": 80,
          "delay": 15.0
        },
        {
          "type": "start_loop",
          "target": "bgm_loop",
          "startRegion": "intro"
        },
        {
          "type": "stop_loop",
          "target": "bgm_loop"
        },
        {
          "type": "music_transition",
          "target": "bgm_loop",
          "targetRegion": "combat"
        },
        {
          "type": "play_stinger",
          "target": "sting"
        }
      ]
    },
    "single_deferred": {
      "actions": [
        {
          "type": "start_loop",
          "target": "bgm_loop",
          "startRegion": "intro"
        }
      ]
    }
  },
  "assets": {
    "click": {
      "stem": "click",
      "duration_sec": 0.5,
      "channels": 1,
      "sample_rate": 48000
    }
  }
}"#;
        fs::write(&proj_path, project_json).unwrap();

        let mut ctrl = DesktopController::new();
        assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(!ctrl.has_unsaved_changes);

        // Summary formatting for metadata + deferred actions succeeds cleanly.
        let mixed_view = ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "mixed_evt")
            .unwrap()
            .clone();
        assert_eq!(
            format_event_action_summary(&mixed_view.actions[0]),
            "play(click) [delay=50ms, p=0.75, tags=[ui, sfx]]"
        );
        assert_eq!(
            format_event_action_summary(&mixed_view.actions[1]),
            "set_rtpc(health = 80) [delay=15ms]"
        );
        assert_eq!(
            format_event_action_summary(&mixed_view.actions[2]),
            "start_loop(bgm_loop) (deferred)"
        );

        // Selecting set_rtpc now loads into the M7.1b editor; only the 4 M8 music actions remain guarded read-only.
        ctrl.select_event("mixed_evt");
        ctrl.select_event_action(1);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_SET_RTPC_INDEX);
        assert_eq!(ctrl.event_form.rtpc_param, "health");
        assert_eq!(ctrl.event_form.rtpc_value, "80");
        assert!(ctrl.selected_deferred_event_action_notice().is_empty());

        for (idx, expected_target, expected_type) in [
            (2, "bgm_loop", "start_loop"),
            (3, "bgm_loop", "stop_loop"),
            (4, "bgm_loop", "music_transition"),
            (5, "sting", "play_stinger"),
        ] {
            ctrl.select_event_action(idx);
            assert!(!ctrl.status_is_error);
            assert!(!ctrl.has_unsaved_changes);
            assert_eq!(ctrl.event_form.target, expected_target);
            let notice = ctrl.selected_deferred_event_action_notice();
            assert!(
                notice.contains(expected_type),
                "expected deferred notice for {expected_type}, got: {notice}"
            );

            // Attempting to save over a deferred action refuses cleanly with zero mutation.
            let before_events = ctrl.snapshot.events.clone();
            ctrl.save_event_action();
            assert!(ctrl.status_is_error);
            assert!(!ctrl.has_unsaved_changes);
            assert_eq!(ctrl.snapshot.events, before_events);
        }

        // Attempting unindexed save over a single-action deferred event also refuses with zero mutation.
        let before_events = ctrl.snapshot.events.clone();
        ctrl.event_form.id = "single_deferred".to_string();
        ctrl.event_form.selected_action_index = None;
        ctrl.event_form.action_index = EVENT_ACTION_PLAY_INDEX;
        ctrl.event_form.target = "click".to_string();
        ctrl.save_event_action();
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.events, before_events);

        // Editing play/stop action #0 in mixed_evt preserves or updates delay, probability, and tags.
        ctrl.select_event("mixed_evt");
        ctrl.select_event_action(0);
        assert!(ctrl.selected_deferred_event_action_notice().is_empty());
        ctrl.event_form.action_index = EVENT_ACTION_STOP_INDEX;
        ctrl.event_form.allow_tail = true;
        ctrl.event_form.fade_out = "120".to_string();
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(ctrl.has_unsaved_changes);

        let updated_evt = ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "mixed_evt")
            .unwrap();
        assert_eq!(updated_evt.actions.len(), 6);
        assert_eq!(updated_evt.actions[0].action_type, "stop");
        assert_eq!(updated_evt.actions[0].allow_tail, Some(true));
        assert_eq!(updated_evt.actions[0].fade_out, Some(120.0));
        assert_eq!(updated_evt.actions[0].delay, Some(50.0));
        assert_eq!(updated_evt.actions[0].probability, Some(0.75));
        assert_eq!(
            updated_evt.actions[0].tags,
            vec!["ui".to_string(), "sfx".to_string()]
        );
        assert_eq!(updated_evt.actions[1].action_type, "set_rtpc");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_event_m3_select_populate_and_reset_all_11_actions() {
        let mut ctrl = DesktopController::new();
        ctrl.core
            .add_bus("master", studio_core::scenegrid::model::BusConfig::new(1.0))
            .unwrap();
        ctrl.core
            .add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
                "click", 0.5, 1, 48_000,
            ))
            .unwrap();
        ctrl.core
            .add_sound(
                "click",
                studio_core::scenegrid::model::SoundConfig::leaf("master", "click"),
            )
            .unwrap();
        ctrl.core
            .add_bank(
                "core",
                studio_core::scenegrid::model::BankConfig::new(vec!["click".to_string()]),
            )
            .unwrap();
        ctrl.core
            .add_snapshot(
                "underwater",
                studio_core::scenegrid::model::SnapshotConfig::default(),
            )
            .unwrap();
        ctrl.core
            .add_event(
                "follow_up",
                studio_core::scenegrid::model::EventConfig::default(),
            )
            .unwrap();

        let mut evt = studio_core::scenegrid::model::EventConfig::default();
        evt.actions.push(
            studio_core::operations::EventAction::play("click")
                .with_delay(10.0)
                .with_probability(0.9)
                .with_tags(vec!["ui".to_string()]),
        );
        evt.actions.push(studio_core::operations::EventAction::stop(
            "click",
            Some(studio_core::operations::StopOptions {
                allow_tail: Some(true),
                fade_out: Some(250.0),
            }),
        ));
        evt.actions
            .push(studio_core::operations::EventAction::pause("click"));
        evt.actions
            .push(studio_core::operations::EventAction::resume("click"));
        evt.actions
            .push(studio_core::operations::EventAction::set_mixer_state(
                "underwater",
            ));
        evt.actions
            .push(studio_core::operations::EventAction::add_mixer_modifier(
                "underwater",
                "water_mod",
                Some(200.0),
            ));
        evt.actions
            .push(studio_core::operations::EventAction::add_mixer_modifier(
                "underwater",
                "water_default",
                None,
            ));
        evt.actions
            .push(studio_core::operations::EventAction::remove_mixer_modifier(
                "water_mod",
            ));
        evt.actions
            .push(studio_core::operations::EventAction::trigger_event(
                "follow_up",
            ));
        evt.actions
            .push(studio_core::operations::EventAction::load_bank("core"));
        evt.actions
            .push(studio_core::operations::EventAction::unload_bank("core"));
        evt.actions
            .push(studio_core::operations::EventAction::cancel_pending(
                vec!["intro".to_string(), "vo".to_string()],
                None,
            ));
        evt.actions
            .push(studio_core::operations::EventAction::cancel_pending(
                vec!["intro".to_string()],
                Some(true),
            ));
        evt.actions.push(
            studio_core::operations::EventAction::cancel_pending(
                vec!["intro".to_string()],
                Some(false),
            )
            .with_delay(25.0)
            .with_probability(0.5)
            .with_tags(vec!["cancel".to_string(), "cleanup".to_string()]),
        );
        ctrl.core.add_event("all_actions", evt).unwrap();

        ctrl.refresh_snapshot("Loaded all 11 event action types.", false);
        ctrl.has_unsaved_changes = false;

        ctrl.select_event("all_actions");
        assert!(!ctrl.has_unsaved_changes);

        // #0: play + metadata
        assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_PLAY_INDEX);
        assert_eq!(ctrl.event_form.target, "click");
        assert_eq!(ctrl.event_form.delay, "10");
        assert_eq!(ctrl.event_form.probability, "0.9");
        assert_eq!(ctrl.event_form.tags, "ui");

        // #1: stop clears metadata from #0 and populates allowTail/fadeOut
        ctrl.select_event_action(1);
        assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_STOP_INDEX);
        assert_eq!(ctrl.event_form.target, "click");
        assert!(ctrl.event_form.allow_tail);
        assert_eq!(ctrl.event_form.fade_out, "250");
        assert!(ctrl.event_form.delay.is_empty());
        assert!(ctrl.event_form.probability.is_empty());
        assert!(ctrl.event_form.tags.is_empty());

        // #2: pause clears stop options
        ctrl.select_event_action(2);
        assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_PAUSE_INDEX);
        assert_eq!(ctrl.event_form.target, "click");
        assert!(!ctrl.event_form.allow_tail);
        assert!(ctrl.event_form.fade_out.is_empty());

        // #3: resume
        ctrl.select_event_action(3);
        assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_RESUME_INDEX);
        assert_eq!(ctrl.event_form.target, "click");

        // #4: set_mixer_state populates snapshot_name and clears target
        ctrl.select_event_action(4);
        assert_eq!(
            ctrl.event_form.action_index,
            EVENT_ACTION_SET_MIXER_STATE_INDEX
        );
        assert_eq!(ctrl.event_form.snapshot_name, "underwater");
        assert!(ctrl.event_form.target.is_empty());

        // #5: add_mixer_modifier with priority
        ctrl.select_event_action(5);
        assert_eq!(
            ctrl.event_form.action_index,
            EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX
        );
        assert_eq!(ctrl.event_form.snapshot_name, "underwater");
        assert_eq!(ctrl.event_form.modifier_id, "water_mod");
        assert_eq!(ctrl.event_form.priority, "200");

        // #6: add_mixer_modifier without priority clears priority
        ctrl.select_event_action(6);
        assert_eq!(
            ctrl.event_form.action_index,
            EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX
        );
        assert_eq!(ctrl.event_form.modifier_id, "water_default");
        assert!(ctrl.event_form.priority.is_empty());

        // #7: remove_mixer_modifier clears snapshot_name
        ctrl.select_event_action(7);
        assert_eq!(
            ctrl.event_form.action_index,
            EVENT_ACTION_REMOVE_MIXER_MODIFIER_INDEX
        );
        assert_eq!(ctrl.event_form.modifier_id, "water_mod");
        assert!(ctrl.event_form.snapshot_name.is_empty());

        // #8: trigger_event clears modifier_id
        ctrl.select_event_action(8);
        assert_eq!(
            ctrl.event_form.action_index,
            EVENT_ACTION_TRIGGER_EVENT_INDEX
        );
        assert_eq!(ctrl.event_form.target, "follow_up");
        assert!(ctrl.event_form.modifier_id.is_empty());

        // #9: load_bank
        ctrl.select_event_action(9);
        assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_LOAD_BANK_INDEX);
        assert_eq!(ctrl.event_form.target, "core");

        // #10: unload_bank
        ctrl.select_event_action(10);
        assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_UNLOAD_BANK_INDEX);
        assert_eq!(ctrl.event_form.target, "core");

        // #11: cancel_pending (stopActiveVoices = None)
        ctrl.select_event_action(11);
        assert_eq!(
            ctrl.event_form.action_index,
            EVENT_ACTION_CANCEL_PENDING_INDEX
        );
        assert_eq!(ctrl.event_form.target_tags, "intro, vo");
        assert_eq!(
            ctrl.event_form.stop_active_voices_index,
            CANCEL_STOP_ACTIVE_UNSET_INDEX
        );
        assert!(ctrl.event_form.target.is_empty());

        // #12: cancel_pending (stopActiveVoices = Some(true))
        ctrl.select_event_action(12);
        assert_eq!(
            ctrl.event_form.stop_active_voices_index,
            CANCEL_STOP_ACTIVE_TRUE_INDEX
        );

        // #13: cancel_pending (stopActiveVoices = Some(false) + metadata)
        ctrl.select_event_action(13);
        assert_eq!(
            ctrl.event_form.stop_active_voices_index,
            CANCEL_STOP_ACTIVE_FALSE_INDEX
        );
        assert_eq!(ctrl.event_form.delay, "25");
        assert_eq!(ctrl.event_form.probability, "0.5");
        assert_eq!(ctrl.event_form.tags, "cancel, cleanup");

        // Clamping action type index does not mark dirty.
        ctrl.set_event_action_type_index(99);
        assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_PLAY_INDEX);
        assert!(!ctrl.has_unsaved_changes);

        // reset_event_form clears all draft fields cleanly.
        ctrl.select_event_action(13);
        ctrl.reset_event_form();
        assert!(ctrl.event_form.id.is_empty());
        assert!(ctrl.event_form.selected_event_id.is_empty());
        assert_eq!(ctrl.event_form.selected_action_index, None);
        assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_PLAY_INDEX);
        assert!(ctrl.event_form.target_tags.is_empty());
        assert_eq!(
            ctrl.event_form.stop_active_voices_index,
            CANCEL_STOP_ACTIVE_UNSET_INDEX
        );
        assert!(ctrl.event_form.delay.is_empty());
        assert!(ctrl.event_form.probability.is_empty());
        assert!(ctrl.event_form.tags.is_empty());

        // Removing the last action from an event clears action draft fields cleanly.
        ctrl.select_event("all_actions");
        while ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "all_actions")
            .is_some_and(|e| !e.actions.is_empty())
        {
            ctrl.remove_event_action(0);
            assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        }
        assert_eq!(ctrl.event_form.selected_action_index, None);
        assert!(ctrl.event_form.target_tags.is_empty());
        assert!(ctrl.event_form.delay.is_empty());

        // Removing remaining events resets event_form cleanly.
        ctrl.remove_event("all_actions");
        ctrl.remove_event("follow_up");
        assert!(ctrl.snapshot.events.is_empty());
        assert!(ctrl.event_form.id.is_empty());
        assert!(ctrl.event_form.selected_event_id.is_empty());

        // new_project clears draft fields cleanly.
        ctrl.event_form.snapshot_name = "stale".to_string();
        ctrl.event_form.modifier_id = "stale_mod".to_string();
        ctrl.event_form.delay = "99".to_string();
        ctrl.event_form.tags = "a, b".to_string();
        ctrl.has_unsaved_changes = false;
        ctrl.new_project();
        assert!(ctrl.event_form.snapshot_name.is_empty());
        assert!(ctrl.event_form.modifier_id.is_empty());
        assert!(ctrl.event_form.delay.is_empty());
        assert!(ctrl.event_form.tags.is_empty());
    }

    #[test]
    fn desktop_controller_event_m3_mixed_authoring_round_trip_and_three_mode_export() {
        let root = temp_dir("event-m3-authoring");
        let wav_path = root.join("raw/click.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

        let proj_path = root.join("event_m3.studio.json");
        let out_combined = root.join("out_combined");
        let out_split = root.join("out_split");
        let out_ts = root.join("out_ts");

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.sound_form = SoundFormState {
            id: "click".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/click.wav".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        ctrl.snapshot_form = SnapshotFormState {
            id: "ducked".to_string(),
            bus_id: "master".to_string(),
            gain: "0.4".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error);

        // Target event for trigger_event.
        ctrl.event_form = EventFormState {
            id: "follow_up".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "click".to_string(),
            ..EventFormState::default()
        };
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Mixed multi-action event exercising append across M3 actions + metadata.
        ctrl.reset_event_form();
        ctrl.event_form.id = "scene_cue".to_string();
        ctrl.event_form.action_index = EVENT_ACTION_LOAD_BANK_INDEX;
        ctrl.event_form.target = "core".to_string();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.event_form.action_index = EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX;
        ctrl.event_form.snapshot_name = "ducked".to_string();
        ctrl.event_form.modifier_id = "cue_layer".to_string();
        ctrl.event_form.priority = "150".to_string();
        ctrl.event_form.delay = "20".to_string();
        ctrl.event_form.probability = "0.85".to_string();
        ctrl.event_form.tags = "cue, mixer".to_string();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.event_form.action_index = EVENT_ACTION_PAUSE_INDEX;
        ctrl.event_form.target = "click".to_string();
        ctrl.event_form.delay.clear();
        ctrl.event_form.probability.clear();
        ctrl.event_form.tags.clear();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.event_form.action_index = EVENT_ACTION_CANCEL_PENDING_INDEX;
        ctrl.event_form.target_tags = "cue, temp".to_string();
        ctrl.event_form.stop_active_voices_index = CANCEL_STOP_ACTIVE_UNSET_INDEX;
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.event_form.action_index = EVENT_ACTION_TRIGGER_EVENT_INDEX;
        ctrl.event_form.target = "follow_up".to_string();
        ctrl.event_form.target_tags.clear();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Update #2 (pause -> resume) in place.
        ctrl.select_event_action(2);
        ctrl.event_form.action_index = EVENT_ACTION_RESUME_INDEX;
        ctrl.event_form.target = "click".to_string();
        ctrl.event_form.tags = "resumed".to_string();
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Reorder: move #2 up to #1, move #3 down to #4, remove #4 (was cancel_pending? Wait: track order).
        // Order before move: [0: load_bank, 1: add_mixer_modifier, 2: resume, 3: cancel_pending, 4: trigger_event]
        ctrl.move_event_action_up(2);
        assert!(!ctrl.status_is_error);
        // Now: [0: load_bank, 1: resume, 2: add_mixer_modifier, 3: cancel_pending, 4: trigger_event]
        ctrl.move_event_action_down(2);
        assert!(!ctrl.status_is_error);
        // Now: [0: load_bank, 1: resume, 2: cancel_pending, 3: add_mixer_modifier, 4: trigger_event]
        ctrl.remove_event_action(4); // remove trigger_event, then re-add remove_mixer_modifier cleanly
        assert!(!ctrl.status_is_error);

        ctrl.reset_event_form();
        ctrl.event_form.id = "scene_cue".to_string();
        ctrl.event_form.action_index = EVENT_ACTION_REMOVE_MIXER_MODIFIER_INDEX;
        ctrl.event_form.modifier_id = "cue_layer".to_string();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.event_form.action_index = EVENT_ACTION_TRIGGER_EVENT_INDEX;
        ctrl.event_form.target = "follow_up".to_string();
        ctrl.event_form.modifier_id.clear();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.save_project();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Reopen in a fresh DesktopController and verify exact round-trip.
        let mut reopened = DesktopController::new();
        assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        reopened.select_event("scene_cue");
        let actions = &reopened
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "scene_cue")
            .unwrap()
            .actions;
        assert_eq!(actions.len(), 6);
        assert_eq!(actions[0].action_type, "load_bank");
        assert_eq!(actions[1].action_type, "resume");
        assert_eq!(actions[1].tags, vec!["resumed".to_string()]);
        assert_eq!(actions[2].action_type, "cancel_pending");
        assert_eq!(
            actions[2].target_tags,
            vec!["cue".to_string(), "temp".to_string()]
        );
        assert_eq!(actions[2].stop_active_voices, None);
        assert_eq!(actions[3].action_type, "add_mixer_modifier");
        assert_eq!(actions[3].snapshot_name.as_deref(), Some("ducked"));
        assert_eq!(actions[3].modifier_id.as_deref(), Some("cue_layer"));
        assert_eq!(actions[3].priority, Some(150.0));
        assert_eq!(actions[3].delay, Some(20.0));
        assert_eq!(actions[3].probability, Some(0.85));
        assert_eq!(
            actions[3].tags,
            vec!["cue".to_string(), "mixer".to_string()]
        );
        assert_eq!(actions[4].action_type, "remove_mixer_modifier");
        assert_eq!(actions[5].action_type, "trigger_event");

        // Export across all 3 packaging modes; verify M3 action types, metadata, and omitted stopActiveVoices.
        for (mode_idx, out_dir, target_file) in [
            (0, &out_combined, "scenegrid.config.json"),
            (1, &out_split, "events.json"),
            (2, &out_ts, "Events.ts"),
        ] {
            reopened.packaging_mode_index = mode_idx;
            reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
            reopened.export_package();
            assert!(!reopened.status_is_error, "{}", reopened.status_banner);
            let exported = fs::read_to_string(out_dir.join(target_file)).unwrap();
            assert!(exported.contains("\"load_bank\""));
            assert!(exported.contains("\"resume\""));
            assert!(exported.contains("\"cancel_pending\""));
            assert!(exported.contains("\"add_mixer_modifier\""));
            assert!(exported.contains("\"remove_mixer_modifier\""));
            assert!(exported.contains("\"trigger_event\""));
            assert!(exported.contains("\"snapshotName\": \"ducked\""));
            assert!(exported.contains("\"modifierId\": \"cue_layer\""));
            assert!(exported.contains("\"targetTags\""));
            assert!(exported.contains("\"delay\": 20.0"));
            assert!(exported.contains("\"probability\": 0.85"));
            assert!(!exported.contains("stopActiveVoices"));
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_rejects_malformed_event_m3_inputs_and_surfaces_live_diagnostics() {
        let root = temp_dir("event-m3-diags");
        let wav_path = root.join("raw/tone.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

        let proj_path = root.join("event_m3_diags.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.sound_form = SoundFormState {
            id: "tone".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/tone.wav".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        ctrl.snapshot_form = SnapshotFormState {
            id: "quiet".to_string(),
            bus_id: "master".to_string(),
            gain: "0.5".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();

        ctrl.event_form = EventFormState {
            id: "evt_a".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "tone".to_string(),
            ..EventFormState::default()
        };
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error);
        ctrl.has_unsaved_changes = false;

        let before_events = ctrl.snapshot.events.clone();

        // Malformed numeric inputs, invalid indices, and malformed comma lists fail with zero mutation.
        let malformed_cases = [
            (
                EVENT_ACTION_PLAY_INDEX,
                "tone",
                "",
                "",
                "bad_delay",
                "",
                "",
                "",
                0,
            ),
            (
                EVENT_ACTION_PLAY_INDEX,
                "tone",
                "",
                "",
                "NaN",
                "",
                "",
                "",
                0,
            ),
            (
                EVENT_ACTION_PLAY_INDEX,
                "tone",
                "",
                "",
                "",
                "inf",
                "",
                "",
                0,
            ),
            (
                EVENT_ACTION_STOP_INDEX,
                "tone",
                "bad_fade",
                "",
                "",
                "",
                "",
                "",
                0,
            ),
            (
                EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX,
                "",
                "",
                "bad_prio",
                "",
                "",
                "",
                "",
                0,
            ),
            (EVENT_ACTION_PLAY_INDEX, "tone", "", "", "", "", ",", "", 0),
            (
                EVENT_ACTION_PLAY_INDEX,
                "tone",
                "",
                "",
                "",
                "",
                "ui,",
                "",
                0,
            ),
            (
                EVENT_ACTION_PLAY_INDEX,
                "tone",
                "",
                "",
                "",
                "",
                ",ui",
                "",
                0,
            ),
            (
                EVENT_ACTION_PLAY_INDEX,
                "tone",
                "",
                "",
                "",
                "",
                "ui, , sfx",
                "",
                0,
            ),
            (
                EVENT_ACTION_CANCEL_PENDING_INDEX,
                "",
                "",
                "",
                "",
                "",
                "",
                ",",
                0,
            ),
            (
                EVENT_ACTION_CANCEL_PENDING_INDEX,
                "",
                "",
                "",
                "",
                "",
                "",
                "a,",
                0,
            ),
            (
                EVENT_ACTION_CANCEL_PENDING_INDEX,
                "",
                "",
                "",
                "",
                "",
                "",
                ",a",
                0,
            ),
            (
                EVENT_ACTION_CANCEL_PENDING_INDEX,
                "",
                "",
                "",
                "",
                "",
                "",
                "a, , b",
                0,
            ),
            (
                EVENT_ACTION_CANCEL_PENDING_INDEX,
                "",
                "",
                "",
                "",
                "",
                "",
                "a",
                99,
            ),
            (99, "tone", "", "", "", "", "", "", 0),
        ];

        for (action_idx, target, fade_out, prio, delay, prob, tags, target_tags, stop_active_idx) in
            malformed_cases
        {
            ctrl.select_event("evt_a");
            ctrl.select_event_action(0);
            ctrl.event_form.action_index = action_idx;
            ctrl.event_form.target = target.to_string();
            ctrl.event_form.fade_out = fade_out.to_string();
            ctrl.event_form.snapshot_name = "quiet".to_string();
            ctrl.event_form.modifier_id = "mod_a".to_string();
            ctrl.event_form.priority = prio.to_string();
            ctrl.event_form.delay = delay.to_string();
            ctrl.event_form.probability = prob.to_string();
            ctrl.event_form.tags = tags.to_string();
            ctrl.event_form.target_tags = target_tags.to_string();
            ctrl.event_form.stop_active_voices_index = stop_active_idx;
            ctrl.save_event_action();
            assert!(ctrl.status_is_error);
            assert!(!ctrl.has_unsaved_changes);
            assert_eq!(ctrl.snapshot.events, before_events);
        }

        // Hidden invalid inputs from inactive action types do not block saving an active action.
        ctrl.select_event("evt_a");
        ctrl.select_event_action(0);
        ctrl.event_form.action_index = EVENT_ACTION_SET_MIXER_STATE_INDEX;
        ctrl.event_form.snapshot_name = "quiet".to_string();
        ctrl.event_form.fade_out = "bad_fade".to_string();
        ctrl.event_form.priority = "bad_prio".to_string();
        ctrl.event_form.target_tags = "bad,".to_string();
        ctrl.event_form.stop_active_voices_index = 99;
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Live preflight diagnostics: unknown_snapshot_reference, unknown_bank_reference,
        // self_event_trigger, cyclic_event_trigger, invalid_event_action_option, and quirk warning.
        ctrl.reset_event_form();
        ctrl.event_form.id = "diag_evt".to_string();
        ctrl.event_form.action_index = EVENT_ACTION_SET_MIXER_STATE_INDEX;
        ctrl.event_form.snapshot_name = "missing_snap".to_string();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "unknown_snapshot_reference" && d.entity_id == "diag_evt")
        );

        ctrl.event_form.action_index = EVENT_ACTION_LOAD_BANK_INDEX;
        ctrl.event_form.target = "missing_bank".to_string();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "unknown_bank_reference" && d.entity_id == "diag_evt")
        );

        ctrl.event_form.action_index = EVENT_ACTION_TRIGGER_EVENT_INDEX;
        ctrl.event_form.target = "diag_evt".to_string();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "self_event_trigger" && d.entity_id == "diag_evt")
        );

        // Multi-hop cycle: evt_a -> evt_b -> evt_a surfaces cyclic_event_trigger.
        ctrl.reset_event_form();
        ctrl.event_form.id = "evt_a".to_string();
        ctrl.event_form.action_index = EVENT_ACTION_TRIGGER_EVENT_INDEX;
        ctrl.event_form.target = "evt_b".to_string();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error);

        ctrl.reset_event_form();
        ctrl.event_form.id = "evt_b".to_string();
        ctrl.event_form.action_index = EVENT_ACTION_TRIGGER_EVENT_INDEX;
        ctrl.event_form.target = "evt_a".to_string();
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "cyclic_event_trigger")
        );

        // Invalid action options rejected cleanly by studio-core with InvalidEventActionOption.
        ctrl.reset_event_form();
        ctrl.event_form.id = "opt_err".to_string();
        ctrl.event_form.action_index = EVENT_ACTION_PLAY_INDEX;
        ctrl.event_form.target = "tone".to_string();
        ctrl.event_form.delay = "-5".to_string();
        ctrl.add_event_action();
        assert!(ctrl.status_is_error);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "invalid_event_action_option")
        );

        ctrl.event_form.delay.clear();
        ctrl.event_form.probability = "1.5".to_string();
        ctrl.add_event_action();
        assert!(ctrl.status_is_error);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "invalid_event_action_option")
        );

        // cancel_pending with stopActiveVoices = false emits cancel_pending_stop_active_voices_quirk warning;
        // stopActiveVoices = true does not emit it.
        ctrl.reset_event_form();
        ctrl.event_form.id = "cancel_evt".to_string();
        ctrl.event_form.action_index = EVENT_ACTION_CANCEL_PENDING_INDEX;
        ctrl.event_form.target_tags = "ui".to_string();
        ctrl.event_form.stop_active_voices_index = CANCEL_STOP_ACTIVE_FALSE_INDEX;
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.diagnostics.iter().any(|d| {
            d.severity == "warning"
                && d.code == "cancel_pending_stop_active_voices_quirk"
                && d.entity_id == "cancel_evt"
        }));

        ctrl.event_form.stop_active_voices_index = CANCEL_STOP_ACTIVE_TRUE_INDEX;
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error);
        assert!(
            !ctrl
                .diagnostics
                .iter()
                .any(|d| d.code == "cancel_pending_stop_active_voices_quirk")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_registry_augmentation_toggle_round_trip_notes_and_export() {
        let root = temp_dir("registry-augmentation");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 48_000)).unwrap();

        let proj_path = root.join("reg_aug.studio.json");
        let out_combined = root.join("out_combined");
        let out_split = root.join("out_split");
        let out_ts = root.join("out_ts");
        let out_ts_default = root.join("out_ts_default");

        let mut ctrl = DesktopController::new();
        assert!(!ctrl.emit_registry_augmentation);
        assert!(!ctrl.snapshot.summary.emit_registry_augmentation);

        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.sound_form = SoundFormState {
            id: "ping".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/ping.wav".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.snapshot_form = SnapshotFormState {
            id: "quiet".to_string(),
            bus_id: "master".to_string(),
            gain: "0.5".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();

        ctrl.event_form = EventFormState {
            id: "play_ping".to_string(),
            target: "ping".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        // Toggle opt-in augmentation on -> marks dirty, updates summary, persists in .studio.json.
        ctrl.emit_registry_augmentation = true;
        ctrl.packaging_mode_index = 2;
        ctrl.apply_export_settings();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(ctrl.has_unsaved_changes);
        assert!(ctrl.snapshot.summary.emit_registry_augmentation);

        ctrl.save_project();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(!ctrl.has_unsaved_changes);

        let saved_raw = fs::read_to_string(&proj_path).unwrap();
        assert!(saved_raw.contains("\"emit_registry_augmentation\": true"));

        // Reopen in fresh controller -> restores emit_registry_augmentation = true.
        let mut reopened = DesktopController::new();
        reopened.project_path_input = proj_path.to_string_lossy().into_owned();
        reopened.open_project();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        assert!(reopened.emit_registry_augmentation);
        assert!(reopened.snapshot.summary.emit_registry_augmentation);

        // Plan & export Combined JSON and Split JSON -> outputs unchanged, preview notes warn TS Barrel only.
        for (mode_idx, out_dir, label) in [
            (0, &out_combined, "Combined JSON"),
            (1, &out_split, "Split JSON"),
        ] {
            reopened.packaging_mode_index = mode_idx;
            reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
            reopened.plan_export();
            assert!(!reopened.status_is_error, "{}", reopened.status_banner);
            assert!(
                reopened.export_preview_lines.iter().any(|line| {
                    line.starts_with("[NOTE]")
                        && line.contains(label)
                        && line.contains("ES / TypeScript Barrel")
                        && line.contains("@scene-grid/engine")
                }),
                "expected TS Barrel-only note for {label}, got {:?}",
                reopened.export_preview_lines
            );
            reopened.export_package();
            assert!(!reopened.status_is_error, "{}", reopened.status_banner);
            assert!(!out_dir.join("index.ts").exists());
        }

        // Plan & export TS Barrel -> preview note mentions SceneGridRegistry + @scene-grid/engine and index.ts matches Section 10.5.
        reopened.packaging_mode_index = 2;
        reopened.export_output_dir_input = out_ts.to_string_lossy().into_owned();
        reopened.plan_export();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        assert!(
            reopened.export_preview_lines.iter().any(|line| {
                line.starts_with("[NOTE]")
                    && line.contains("SceneGridRegistry")
                    && line.contains("@scene-grid/engine")
            }),
            "expected SceneGridRegistry note for TS Barrel, got {:?}",
            reopened.export_preview_lines
        );

        reopened.export_package();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        let index_ts = fs::read_to_string(out_ts.join("index.ts")).unwrap();
        assert!(index_ts.contains("import type {} from '@scene-grid/engine';"));
        assert!(index_ts.contains("declare module '@scene-grid/engine'"));
        assert!(index_ts.contains("SoundIds: keyof typeof SoundMap;"));
        assert!(index_ts.contains("EventIds: keyof typeof Events;"));
        assert!(index_ts.contains("BankIds: keyof typeof BankManifest;"));
        assert!(index_ts.contains("SnapshotIds: keyof typeof Snapshots;"));
        assert!(!index_ts.contains("BusIds"));
        assert!(!index_ts.contains("GameParamIds"));

        // Toggle back off -> save omits field, TS Barrel reverts to standalone index.ts without notes.
        reopened.emit_registry_augmentation = false;
        reopened.export_output_dir_input = out_ts_default.to_string_lossy().into_owned();
        reopened.plan_export();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        assert!(
            !reopened
                .export_preview_lines
                .iter()
                .any(|line| line.contains("SceneGridRegistry"))
        );
        reopened.export_package();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        let default_index_ts = fs::read_to_string(out_ts_default.join("index.ts")).unwrap();
        assert!(!default_index_ts.contains("@scene-grid/engine"));
        assert!(!default_index_ts.contains("declare module"));

        reopened.save_project();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        let reverted_raw = fs::read_to_string(&proj_path).unwrap();
        assert!(!reverted_raw.contains("emit_registry_augmentation"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_undo_redo_syncs_dirty_state_forms_and_diagnostics() {
        let root = temp_dir("undo-redo-sync");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();
        let proj_path = root.join("history.studio.json");

        let mut ctrl = DesktopController::new();
        assert!(!ctrl.has_unsaved_changes);
        assert!(!ctrl.history_state().can_undo);
        assert!(!ctrl.history_state().can_redo);

        // Empty stack calls return clean info banners without panicking or dirtying.
        ctrl.undo();
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.status_banner, "Nothing to undo.");
        assert!(!ctrl.has_unsaved_changes);

        ctrl.redo();
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.status_banner, "Nothing to redo.");
        assert!(!ctrl.has_unsaved_changes);

        // Author initial baseline and save -> clean saved baseline.
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.sound_form = SoundFormState {
            id: "ping".to_string(),
            bus_id: "master".to_string(),
            source_path: wav_path.to_string_lossy().into_owned(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(!ctrl.has_unsaved_changes);

        // Edit 1: metadata update -> dirty, can_undo.
        ctrl.project_name_input = "Edited Name".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.has_unsaved_changes);
        assert!(ctrl.history_state().can_undo);
        assert_eq!(
            ctrl.history_state().undo_label.as_deref(),
            Some("Update project metadata")
        );

        // Edit 2: update bus gain to an invalid negative value to also verify diagnostics restore.
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "-0.5".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert!(ctrl.has_unsaved_changes);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "invalid_bus_gain" && d.entity_id == "master")
        );

        // Edit 3: add an extra bus 'sfx' while selecting it.
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.75".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert_eq!(ctrl.snapshot.buses.len(), 2);

        // Undo Edit 3 -> 'sfx' disappears, form reconciles back to 'master', still dirty.
        ctrl.undo();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.status_banner.starts_with("Undid:"));
        assert_eq!(ctrl.snapshot.buses.len(), 1);
        assert_eq!(ctrl.bus_form.id, "master");
        assert_eq!(ctrl.bus_form.gain, "-0.5");
        assert!(ctrl.has_unsaved_changes);
        assert!(ctrl.history_state().can_redo);

        // Undo Edit 2 -> bus gain restored to 1, invalid_bus_gain diagnostic cleared, still dirty.
        ctrl.undo();
        assert_eq!(ctrl.bus_form.gain, "1");
        assert!(
            !ctrl
                .diagnostics
                .iter()
                .any(|d| d.code == "invalid_bus_gain")
        );
        assert!(ctrl.has_unsaved_changes);

        // Undo Edit 1 -> back at saved revision -> has_unsaved_changes clears cleanly!
        ctrl.undo();
        assert_eq!(ctrl.project_name_input, "Untitled Project");
        assert!(!ctrl.has_unsaved_changes);
        assert!(!ctrl.history_state().is_dirty_from_saved);
        assert!(ctrl.history_state().can_redo);

        // Redo Edit 1 -> re-dirties and restores project name.
        ctrl.redo();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.status_banner.starts_with("Redid:"));
        assert_eq!(ctrl.project_name_input, "Edited Name");
        assert!(ctrl.has_unsaved_changes);

        // Pending unsaved-changes prompt blocks undo/redo until resolved.
        ctrl.request_new_project();
        assert!(ctrl.pending_unsaved_action.is_some());
        let rev_before = ctrl.history_state().current_revision;
        ctrl.undo();
        assert_eq!(ctrl.history_state().current_revision, rev_before);
        assert!(ctrl.status_banner.contains("pending unsaved-changes"));
        ctrl.redo();
        assert_eq!(ctrl.history_state().current_revision, rev_before);
        ctrl.confirm_unsaved_cancel();

        // Redo remaining edits -> 'sfx' and invalid bus gain return cleanly.
        ctrl.redo();
        assert_eq!(ctrl.bus_form.gain, "-0.5");
        ctrl.redo();
        assert_eq!(ctrl.snapshot.buses.len(), 2);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_navigate_to_diagnostic_routes_selects_and_clears_active_filter() {
        let root = temp_dir("diag-nav");
        let missing_wav = root.join("raw/missing.wav");

        let mut ctrl = DesktopController::new();
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "bad_bus".to_string(),
            gain: "-1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        // Sound with missing WAV + invalid tail reference.
        ctrl.sound_form = SoundFormState {
            id: "bad_sound".to_string(),
            bus_id: "master".to_string(),
            source_path: missing_wav.to_string_lossy().into_owned(),
            bank_id: "core".to_string(),
            tail: "bad_sound".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        // Empty bank triggers `empty_bank` warning.
        ctrl.bank_form = BankFormState {
            id: "empty_b".to_string(),
            sounds: String::new(),
        };
        ctrl.save_bank();

        // Snapshot with two bus overrides and a send override error on 'master' -> 'ghost_target'.
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "bad_bus".to_string(),
            gain: "0.8".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "master".to_string(),
            gain: "-0.2".to_string(),
            send_target: "ghost_target".to_string(),
            send_mode_index: SNAP_SEND_MODE_MULTIPLY,
            send_multiplier: "9.0".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.save_snapshot_bus_send();

        // Multi-action event where action #1 (index 1) has `cancel_pending_stop_active_voices_quirk`.
        ctrl.event_form = EventFormState {
            id: "combo_evt".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "bad_sound".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();
        ctrl.event_form = EventFormState {
            id: "combo_evt".to_string(),
            action_index: EVENT_ACTION_CANCEL_PENDING_INDEX,
            target_tags: "ui".to_string(),
            stop_active_voices_index: CANCEL_STOP_ACTIVE_FALSE_INDEX,
            ..EventFormState::default()
        };
        ctrl.add_event_action();

        ctrl.run_preflight();
        ctrl.has_unsaved_changes = false;

        // Pre-seed filters that hide targets; navigation must clear only the target tab's filter.
        ctrl.set_bus_filter("only_unrelated");
        ctrl.set_sound_filter("only_unrelated");
        ctrl.set_bank_filter("only_unrelated");
        ctrl.set_snapshot_filter("only_unrelated");
        ctrl.set_event_filter("only_unrelated");
        ctrl.set_asset_filter("only_unrelated");

        // 1. Bus diagnostic
        let bus_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_type == "bus" && d.entity_id == "bad_bus")
            .expect("expected bus diagnostic");
        ctrl.navigate_to_diagnostic(bus_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert_eq!(ctrl.bus_form.id, "bad_bus");
        assert!(ctrl.bus_filter.is_empty());
        assert_eq!(ctrl.sound_filter, "only_unrelated");

        // 2. Sound diagnostic
        let sound_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_type == "sound" && d.entity_id == "bad_sound")
            .expect("expected sound diagnostic");
        ctrl.navigate_to_diagnostic(sound_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.sound_form.id, "bad_sound");
        assert!(ctrl.sound_filter.is_empty());

        // 3. Bank diagnostic
        let bank_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_type == "bank" && d.entity_id == "empty_b")
            .expect("expected bank diagnostic");
        ctrl.navigate_to_diagnostic(bank_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_BANKS);
        assert_eq!(ctrl.bank_form.id, "empty_b");
        assert!(ctrl.bank_filter.is_empty());

        // 4. Snapshot send diagnostic -> selects snapshot, bus override 'master', and send target 'ghost_target'
        let snap_send_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| {
                d.entity_type == "snapshot"
                    && d.entity_id == "underwater"
                    && d.field_path == "snapshots.underwater.buses.master.sends.ghost_target"
            })
            .expect("expected snapshot send diagnostic");
        ctrl.navigate_to_diagnostic(snap_send_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
        assert_eq!(ctrl.snapshot_form.id, "underwater");
        assert_eq!(ctrl.snapshot_form.bus_id, "master");
        assert_eq!(ctrl.snapshot_form.send_target, "ghost_target");
        assert!(ctrl.snapshot_filter.is_empty());

        // 5. Event action[1] diagnostic -> selects event and action index 1
        let evt_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| {
                d.entity_type == "event"
                    && d.entity_id == "combo_evt"
                    && d.code == "cancel_pending_stop_active_voices_quirk"
            })
            .expect("expected cancel_pending quirk diagnostic");
        ctrl.navigate_to_diagnostic(evt_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_EVENTS);
        assert_eq!(ctrl.event_form.id, "combo_evt");
        assert_eq!(ctrl.event_form.selected_action_index, Some(1));
        assert_eq!(
            ctrl.event_form.action_index,
            EVENT_ACTION_CANCEL_PENDING_INDEX
        );
        assert!(ctrl.event_filter.is_empty());

        // 6. Asset diagnostic
        let asset_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_type == "asset" && d.entity_id == "bad_sound")
            .expect("expected asset diagnostic");
        ctrl.navigate_to_diagnostic(asset_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_ASSETS);
        assert_eq!(ctrl.asset_form.stem, "bad_sound");
        assert!(ctrl.asset_filter.is_empty());

        // 7. Synthetic Project / WavAsset / stale / out-of-bounds diagnostics behave gracefully
        ctrl.diagnostics.push(DiagnosticView {
            severity: "error".to_string(),
            code: "ram_quota_breach".to_string(),
            entity_type: "project".to_string(),
            entity_id: "project".to_string(),
            field_path: "export_settings.ram_quota_mb".to_string(),
            message: "RAM quota exceeded.".to_string(),
        });
        let proj_idx = ctrl.diagnostics.len() - 1;
        ctrl.navigate_to_diagnostic(proj_idx);
        assert_eq!(ctrl.active_tab, TAB_EXPORT);
        assert!(ctrl.status_banner.contains("ram_quota_breach"));

        ctrl.diagnostics.push(DiagnosticView {
            severity: "warning".to_string(),
            code: "stale_bus_diag".to_string(),
            entity_type: "bus".to_string(),
            entity_id: "nonexistent_bus".to_string(),
            field_path: "buses.nonexistent_bus.gain".to_string(),
            message: "Stale diagnostic.".to_string(),
        });
        let stale_idx = ctrl.diagnostics.len() - 1;
        ctrl.navigate_to_diagnostic(stale_idx);
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert!(!ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("nonexistent_bus"));

        ctrl.navigate_to_diagnostic(9999);
        assert!(!ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("no longer active"));
        assert!(!ctrl.has_unsaved_changes);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_entity_list_filtering_is_case_insensitive_view_only_and_id_safe() {
        let root = temp_dir("entity-filtering");
        let wav_ping = root.join("raw/ping_sfx.wav");
        let wav_boom = root.join("raw/boom_amb.wav");
        fs::create_dir_all(wav_ping.parent().unwrap()).unwrap();
        fs::write(&wav_ping, make_test_wav(1, 48_000, 16, 4_800)).unwrap();
        fs::write(&wav_boom, make_test_wav(1, 48_000, 16, 4_800)).unwrap();
        let proj_path = root.join("filter.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            sidechain_enabled: true,
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "reverb_bus".to_string(),
            gain: "0.7".to_string(),
            send_target: "master".to_string(),
            send_gain: "0.4".to_string(),
            filter_type_index: 1, // lowpass
            filter_frequency: "900".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.sound_form = SoundFormState {
            id: "alpha_ping".to_string(),
            bus_id: "master".to_string(),
            source_path: wav_ping.to_string_lossy().into_owned(),
            bank_id: "ui_bank".to_string(),
            ducking_enabled: true,
            ducking_targets: "reverb_bus".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        ctrl.sound_form = SoundFormState {
            id: "zeta_boom".to_string(),
            bus_id: "reverb_bus".to_string(),
            source_path: wav_boom.to_string_lossy().into_owned(),
            bank_id: "combat_bank".to_string(),
            tail: "alpha_ping".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.snapshot_form = SnapshotFormState {
            id: "calm_mix".to_string(),
            bus_id: "master".to_string(),
            gain: "0.9".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater_mix".to_string(),
            bus_id: "reverb_bus".to_string(),
            gain: "0.5".to_string(),
            filter_type_index: 2, // lowpass
            filter_frequency: "600".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();

        ctrl.event_form = EventFormState {
            id: "evt_one".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "alpha_ping".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();
        ctrl.event_form = EventFormState {
            id: "evt_two".to_string(),
            action_index: EVENT_ACTION_STOP_INDEX,
            target: "zeta_boom".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();

        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.has_unsaved_changes);

        let rev_saved = ctrl.history_state().current_revision;

        // Case-insensitive filtering across all 6 tabs leaves history & dirty state untouched.
        ctrl.set_bus_filter("LOWPASS");
        assert_eq!(ctrl.filtered_buses().len(), 1);
        assert_eq!(ctrl.filtered_buses()[0].id, "reverb_bus");

        ctrl.set_sound_filter("DUCKING");
        assert_eq!(ctrl.filtered_sounds().len(), 1);
        assert_eq!(ctrl.filtered_sounds()[0].id, "alpha_ping");

        ctrl.set_bank_filter("ZETA_BOOM");
        assert_eq!(ctrl.filtered_banks().len(), 1);
        assert_eq!(ctrl.filtered_banks()[0].id, "combat_bank");

        ctrl.set_snapshot_filter("REVERB_BUS");
        assert_eq!(ctrl.filtered_snapshots().len(), 1);
        assert_eq!(ctrl.filtered_snapshots()[0].id, "underwater_mix");

        ctrl.set_event_filter("STOP(ZETA_BOOM)");
        assert_eq!(ctrl.filtered_events().len(), 1);
        assert_eq!(ctrl.filtered_events()[0].id, "evt_two");

        ctrl.set_asset_filter("BOOM_AMB");
        assert_eq!(ctrl.filtered_assets().len(), 1);
        assert_eq!(ctrl.filtered_assets()[0].stem, "zeta_boom");

        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().current_revision, rev_saved);

        // Selecting and removing by ID while filtered operates on the exact entity (never index 0).
        let filtered_sound_id = ctrl.filtered_sounds()[0].id.clone();
        ctrl.select_sound(&filtered_sound_id);
        assert_eq!(ctrl.sound_form.id, "alpha_ping");

        let filtered_event_id = ctrl.filtered_events()[0].id.clone();
        ctrl.remove_event(&filtered_event_id);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.snapshot.events.len(), 1);
        assert_eq!(ctrl.snapshot.events[0].id, "evt_one");
        assert!(ctrl.filtered_events().is_empty());

        ctrl.clear_event_filter();
        assert_eq!(ctrl.filtered_events().len(), 1);

        // open_project resets all 6 filters cleanly.
        ctrl.undo(); // revert remove_event back to clean saved state
        assert!(!ctrl.has_unsaved_changes);
        ctrl.open_project();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(ctrl.bus_filter.is_empty());
        assert!(ctrl.sound_filter.is_empty());
        assert!(ctrl.bank_filter.is_empty());
        assert!(ctrl.snapshot_filter.is_empty());
        assert!(ctrl.event_filter.is_empty());
        assert!(ctrl.asset_filter.is_empty());

        // new_project also resets all 6 filters cleanly.
        ctrl.set_bus_filter("x");
        ctrl.set_sound_filter("x");
        ctrl.set_bank_filter("x");
        ctrl.set_snapshot_filter("x");
        ctrl.set_event_filter("x");
        ctrl.set_asset_filter("x");
        ctrl.new_project();
        assert!(ctrl.bus_filter.is_empty());
        assert!(ctrl.sound_filter.is_empty());
        assert!(ctrl.bank_filter.is_empty());
        assert!(ctrl.snapshot_filter.is_empty());
        assert!(ctrl.event_filter.is_empty());
        assert!(ctrl.asset_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn explorer_select_switches_domain_and_populates_forms() {
        let root = temp_dir("explorer-select");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

        let proj_path = root.join("explorer_select.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "sfx_bus".to_string(),
            gain: "0.8".to_string(),
            sidechain_enabled: true,
            filter_type_index: 1,
            filter_frequency: "1400".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.sound_form = SoundFormState {
            id: "ping_sfx".to_string(),
            bus_id: "sfx_bus".to_string(),
            source_path: "raw/ping.wav".to_string(),
            stem: "ping_asset".to_string(),
            bank_id: "combat_bank".to_string(),
            priority_index: 1,
            is_loop: true,
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.snapshot_form = SnapshotFormState {
            id: "battle_mix".to_string(),
            bus_id: "sfx_bus".to_string(),
            gain: "0.65".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();

        ctrl.event_form = EventFormState {
            id: "evt_ping".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "ping_sfx".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        for tab in [
            TAB_BUSES,
            TAB_SOUNDS,
            TAB_BANKS,
            TAB_SNAPSHOTS,
            TAB_EVENTS,
            TAB_ASSETS,
        ] {
            ctrl.set_explorer_section_expanded(tab, false);
        }

        ctrl.explorer_select_bus("sfx_bus");
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert!(ctrl.explorer_buses_expanded);
        assert_eq!(ctrl.bus_form.id, "sfx_bus");
        assert_eq!(ctrl.bus_form.gain, "0.8");
        assert!(ctrl.bus_form.sidechain_enabled);
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("sfx_bus")
        );

        ctrl.explorer_select_sound("ping_sfx");
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert!(ctrl.explorer_sounds_expanded);
        assert_eq!(ctrl.sound_form.id, "ping_sfx");
        assert_eq!(ctrl.sound_form.stem, "ping_asset");
        assert!(ctrl.sound_form.is_loop);
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("ping_sfx")
        );

        ctrl.explorer_select_bank("combat_bank");
        assert_eq!(ctrl.active_tab, TAB_BANKS);
        assert!(ctrl.explorer_banks_expanded);
        assert_eq!(ctrl.bank_form.id, "combat_bank");
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("combat_bank")
        );

        ctrl.explorer_select_snapshot("battle_mix");
        assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
        assert!(ctrl.explorer_snapshots_expanded);
        assert_eq!(ctrl.snapshot_form.id, "battle_mix");
        assert_eq!(ctrl.snapshot_form.bus_id, "sfx_bus");
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("battle_mix")
        );

        ctrl.explorer_select_event("evt_ping");
        assert_eq!(ctrl.active_tab, TAB_EVENTS);
        assert!(ctrl.explorer_events_expanded);
        assert_eq!(ctrl.event_form.id, "evt_ping");
        assert_eq!(ctrl.event_form.target, "ping_sfx");
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("evt_ping")
        );

        ctrl.explorer_select_asset("ping_asset");
        assert_eq!(ctrl.active_tab, TAB_ASSETS);
        assert!(ctrl.explorer_assets_expanded);
        assert_eq!(ctrl.asset_form.stem, "ping_asset");
        assert_eq!(ctrl.asset_form.source_path, "raw/ping.wav");
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("ping_asset")
        );

        ctrl.start_new_entity(TAB_EXPORT);
        assert_eq!(ctrl.active_tab, TAB_EXPORT);
        assert_eq!(ctrl.selected_explorer_entity_id(), None);
        assert!(!ctrl.has_unsaved_changes);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn explorer_quick_new_switches_domain_and_resets_forms_without_marking_dirty() {
        let root = temp_dir("explorer-quick-new");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

        let proj_path = root.join("quick_new.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.sound_form = SoundFormState {
            id: "ping".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/ping.wav".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.snapshot_form = SnapshotFormState {
            id: "quiet".to_string(),
            bus_id: "master".to_string(),
            gain: "0.4".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();

        ctrl.event_form = EventFormState {
            id: "play_ping".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "ping".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);
        let saved_rev = ctrl.history_state().current_revision;

        for tab in [
            TAB_BUSES,
            TAB_SOUNDS,
            TAB_BANKS,
            TAB_SNAPSHOTS,
            TAB_EVENTS,
            TAB_ASSETS,
        ] {
            ctrl.set_explorer_section_expanded(tab, false);
        }

        ctrl.start_new_entity(TAB_BUSES);
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert!(ctrl.explorer_buses_expanded);
        assert!(ctrl.bus_form.id.is_empty());
        assert_eq!(ctrl.bus_form.gain, "1.0");
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().current_revision, saved_rev);

        ctrl.start_new_entity(TAB_SOUNDS);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert!(ctrl.explorer_sounds_expanded);
        assert!(ctrl.sound_form.id.is_empty());
        assert_eq!(ctrl.sound_form.bus_id, "master");
        assert!(!ctrl.has_unsaved_changes);

        ctrl.start_new_entity(TAB_BANKS);
        assert_eq!(ctrl.active_tab, TAB_BANKS);
        assert!(ctrl.explorer_banks_expanded);
        assert!(ctrl.bank_form.id.is_empty());
        assert!(ctrl.bank_form.sounds.is_empty());
        assert!(!ctrl.has_unsaved_changes);

        ctrl.start_new_entity(TAB_SNAPSHOTS);
        assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
        assert!(ctrl.explorer_snapshots_expanded);
        assert!(ctrl.snapshot_form.id.is_empty());
        assert_eq!(ctrl.snapshot_form.bus_id, "master");
        assert!(!ctrl.has_unsaved_changes);

        ctrl.start_new_entity(TAB_EVENTS);
        assert_eq!(ctrl.active_tab, TAB_EVENTS);
        assert!(ctrl.explorer_events_expanded);
        assert!(ctrl.event_form.id.is_empty());
        assert_eq!(ctrl.event_form.selected_action_index, None);
        assert!(!ctrl.has_unsaved_changes);

        ctrl.start_new_entity(TAB_ASSETS);
        assert_eq!(ctrl.active_tab, TAB_ASSETS);
        assert!(ctrl.explorer_assets_expanded);
        assert!(ctrl.asset_form.stem.is_empty());
        assert!(ctrl.asset_form.source_path.is_empty());
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().current_revision, saved_rev);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn explorer_section_collapse_filter_and_diagnostics_dock_toggle() {
        let mut ctrl = DesktopController::new();
        assert!(ctrl.explorer_buses_expanded);
        assert!(ctrl.explorer_sounds_expanded);
        assert!(ctrl.explorer_banks_expanded);
        assert!(ctrl.explorer_snapshots_expanded);
        assert!(ctrl.explorer_events_expanded);
        assert!(ctrl.explorer_assets_expanded);
        assert_eq!(ctrl.diagnostics_dock_expanded, !ctrl.diagnostics.is_empty());

        for tab in [
            TAB_BUSES,
            TAB_SOUNDS,
            TAB_BANKS,
            TAB_SNAPSHOTS,
            TAB_EVENTS,
            TAB_ASSETS,
        ] {
            ctrl.toggle_explorer_section(tab);
        }
        assert!(!ctrl.explorer_buses_expanded);
        assert!(!ctrl.explorer_sounds_expanded);
        assert!(!ctrl.explorer_banks_expanded);
        assert!(!ctrl.explorer_snapshots_expanded);
        assert!(!ctrl.explorer_events_expanded);
        assert!(!ctrl.explorer_assets_expanded);

        ctrl.set_diagnostics_dock_expanded(false);
        assert!(!ctrl.diagnostics_dock_expanded);
        ctrl.toggle_diagnostics_dock();
        assert!(ctrl.diagnostics_dock_expanded);
        ctrl.set_diagnostics_dock_expanded(false);
        assert!(!ctrl.diagnostics_dock_expanded);

        // Preflight diagnostics auto-expand the Diagnostics Dock.
        ctrl.run_preflight();
        assert!(!ctrl.diagnostics.is_empty());
        assert!(ctrl.diagnostics_dock_expanded);

        // Explorer quick filter filters across domains without marking dirty.
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "ambience_bus".to_string(),
            gain: "0.7".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.set_explorer_filter("AMBIENCE");
        assert_eq!(ctrl.explorer_buses().len(), 1);
        assert_eq!(ctrl.explorer_buses()[0].id, "ambience_bus");

        ctrl.clear_explorer_filter();
        assert_eq!(ctrl.explorer_buses().len(), 2);

        ctrl.set_explorer_filter("foo");
        ctrl.new_project();
        assert!(ctrl.explorer_filter.is_empty());
        assert_eq!(ctrl.diagnostics_dock_expanded, !ctrl.diagnostics.is_empty());
    }

    #[test]
    fn diagnostic_navigation_expands_explorer_clears_hiding_filters_and_syncs_selection() {
        let root = temp_dir("diag-explorer-sync");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

        let proj_path = root.join("diag_sync.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        // Sound with self-referential tail triggers a preflight diagnostic on the sound entity.
        ctrl.sound_form = SoundFormState {
            id: "bad_tail_snd".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/ping.wav".to_string(),
            bank_id: "core".to_string(),
            tail: "bad_tail_snd".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        ctrl.run_preflight();
        assert!(ctrl.diagnostics_dock_expanded);
        let sound_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_type == "sound" && d.entity_id == "bad_tail_snd")
            .expect("self-referential tail should emit a sound diagnostic");

        // Collapse Sounds section and set hiding per-tab & explorer filters.
        ctrl.set_explorer_section_expanded(TAB_SOUNDS, false);
        ctrl.set_sound_filter("unrelated_query");
        ctrl.set_explorer_filter("unrelated_query");
        ctrl.active_tab = TAB_EXPORT;

        ctrl.navigate_to_diagnostic(sound_diag_idx);

        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert!(ctrl.explorer_sounds_expanded);
        assert!(ctrl.sound_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());
        assert_eq!(ctrl.sound_form.id, "bad_tail_snd");
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("bad_tail_snd")
        );
        assert!(!ctrl.has_unsaved_changes);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_safe_rename_all_five_domains_updates_references_follows_selection_and_undoes()
     {
        let root = temp_dir("m53-safe-rename-all");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

        let proj_path = root.join("rename_all.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();

        // Buses: master, reverb_aux, sfx (send -> reverb_aux, sidechain enabled)
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "reverb_aux".to_string(),
            gain: "0.8".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.9".to_string(),
            send_target: "reverb_aux".to_string(),
            send_gain: "0.4".to_string(),
            sidechain_enabled: true,
            ..BusFormState::default()
        };
        ctrl.save_bus();

        // Sounds: ping_tail and ping (bus=sfx, bank=core, tail=ping_tail, ducking=sfx)
        ctrl.sound_form = SoundFormState {
            id: "ping_tail".to_string(),
            bus_id: "sfx".to_string(),
            source_path: "raw/ping.wav".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.sound_form = SoundFormState {
            id: "ping".to_string(),
            bus_id: "sfx".to_string(),
            source_path: "raw/ping.wav".to_string(),
            bank_id: "core".to_string(),
            tail: "ping_tail".to_string(),
            ducking_enabled: true,
            ducking_targets: "sfx".to_string(),
            ducking_intensity: "0.6".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        // Snapshot: underwater overriding sfx gain + send reverb_aux
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "sfx".to_string(),
            gain: "0.35".to_string(),
            send_target: "reverb_aux".to_string(),
            send_mode_index: SNAP_SEND_MODE_MULTIPLY,
            send_multiplier: "1.5".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.save_snapshot_bus_send();

        // Events: play_ping (play/stop ping, set_mixer_state/add_mixer_modifier underwater, load/unload core)
        ctrl.event_form = EventFormState {
            id: "play_ping".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "ping".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();

        ctrl.event_form.action_index = EVENT_ACTION_STOP_INDEX;
        ctrl.event_form.target = "ping".to_string();
        ctrl.add_event_action();

        ctrl.event_form.action_index = EVENT_ACTION_SET_MIXER_STATE_INDEX;
        ctrl.event_form.snapshot_name = "underwater".to_string();
        ctrl.add_event_action();

        ctrl.event_form.action_index = EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX;
        ctrl.event_form.snapshot_name = "underwater".to_string();
        ctrl.event_form.modifier_id = "water_mod".to_string();
        ctrl.add_event_action();

        ctrl.event_form.action_index = EVENT_ACTION_LOAD_BANK_INDEX;
        ctrl.event_form.target = "core".to_string();
        ctrl.add_event_action();

        ctrl.event_form.action_index = EVENT_ACTION_UNLOAD_BANK_INDEX;
        ctrl.event_form.target = "core".to_string();
        ctrl.add_event_action();

        ctrl.reset_event_form();
        ctrl.event_form = EventFormState {
            id: "trigger_combo".to_string(),
            action_index: EVENT_ACTION_TRIGGER_EVENT_INDEX,
            target: "play_ping".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        // 1. Bus rename: sfx -> combat_sfx (4 refs: 2 sounds.bus_id + 1 ducking.target + 1 snapshot.buses)
        ctrl.active_tab = TAB_BUSES;
        ctrl.select_bus("sfx");
        assert_eq!(ctrl.active_bus_id(), Some("sfx"));
        assert_eq!(ctrl.selected_explorer_entity_id().as_deref(), Some("sfx"));
        ctrl.set_bus_filter("only_other");
        ctrl.set_explorer_filter("only_other");
        ctrl.bus_rename_input = "combat_sfx".to_string();
        ctrl.rename_selected_bus("combat_sfx");

        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert!(ctrl.bus_rename_input.is_empty());
        assert!(ctrl.bus_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());
        assert_eq!(ctrl.bus_form.id, "combat_sfx");
        assert_eq!(ctrl.active_bus_id(), Some("combat_sfx"));
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("combat_sfx")
        );
        assert_eq!(
            ctrl.status_banner,
            "Renamed bus 'sfx' -> 'combat_sfx' (updated 4 references)."
        );
        assert_eq!(ctrl.sound_form.bus_id, "combat_sfx");
        assert_eq!(ctrl.snapshot_form.bus_id, "combat_sfx");
        assert!(
            ctrl.snapshot
                .sounds
                .iter()
                .all(|s| s.bus_id.as_deref() == Some("combat_sfx"))
        );
        assert!(
            ctrl.snapshot
                .snapshots
                .iter()
                .find(|s| s.id == "underwater")
                .is_some_and(|s| s.bus_overrides.iter().any(|bo| bo.bus_id == "combat_sfx"))
        );

        ctrl.undo();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.bus_form.id, "sfx");
        assert_eq!(ctrl.selected_explorer_entity_id().as_deref(), Some("sfx"));
        assert!(
            ctrl.snapshot
                .sounds
                .iter()
                .all(|s| s.bus_id.as_deref() == Some("sfx"))
        );

        ctrl.redo();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.bus_form.id, "combat_sfx");
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("combat_sfx")
        );
        assert!(
            ctrl.snapshot
                .sounds
                .iter()
                .all(|s| s.bus_id.as_deref() == Some("combat_sfx"))
        );

        // 2. Sound rename: ping -> laser_ping (3 refs: bank.sounds[0], event play, event stop)
        ctrl.active_tab = TAB_SOUNDS;
        ctrl.select_sound("ping");
        assert_eq!(ctrl.active_sound_id(), Some("ping"));
        ctrl.set_sound_filter("only_other");
        ctrl.set_explorer_filter("only_other");
        ctrl.sound_rename_input = "laser_ping".to_string();
        ctrl.rename_selected_sound("laser_ping");

        assert!(!ctrl.status_is_error);
        assert!(ctrl.sound_rename_input.is_empty());
        assert!(ctrl.sound_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());
        assert_eq!(ctrl.sound_form.id, "laser_ping");
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("laser_ping")
        );
        assert_eq!(
            ctrl.status_banner,
            "Renamed sound 'ping' -> 'laser_ping' (updated 3 references)."
        );
        assert!(
            ctrl.snapshot
                .banks
                .iter()
                .find(|b| b.id == "core")
                .is_some_and(|b| b.sounds.iter().any(|s| s == "laser_ping"))
        );

        ctrl.undo();
        assert_eq!(ctrl.sound_form.id, "ping");
        assert_eq!(ctrl.selected_explorer_entity_id().as_deref(), Some("ping"));
        ctrl.redo();
        assert_eq!(ctrl.sound_form.id, "laser_ping");

        // 3. Bank rename: core -> sfx_bank (2 refs: load_bank, unload_bank)
        ctrl.active_tab = TAB_BANKS;
        ctrl.select_bank("core");
        assert_eq!(ctrl.active_bank_id(), Some("core"));
        ctrl.set_bank_filter("only_other");
        ctrl.set_explorer_filter("only_other");
        ctrl.bank_rename_input = "sfx_bank".to_string();
        ctrl.rename_selected_bank("sfx_bank");

        assert!(!ctrl.status_is_error);
        assert!(ctrl.bank_rename_input.is_empty());
        assert!(ctrl.bank_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());
        assert_eq!(ctrl.bank_form.id, "sfx_bank");
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("sfx_bank")
        );
        assert_eq!(
            ctrl.status_banner,
            "Renamed bank 'core' -> 'sfx_bank' (updated 2 references)."
        );
        assert_eq!(ctrl.sound_form.bank_id, "sfx_bank");

        ctrl.undo();
        assert_eq!(ctrl.bank_form.id, "core");
        ctrl.redo();
        assert_eq!(ctrl.bank_form.id, "sfx_bank");

        // 4. Snapshot rename: underwater -> submerged (2 refs: set_mixer_state, add_mixer_modifier)
        ctrl.active_tab = TAB_SNAPSHOTS;
        ctrl.select_snapshot("underwater");
        assert_eq!(ctrl.active_snapshot_id(), Some("underwater"));
        ctrl.set_snapshot_filter("only_other");
        ctrl.set_explorer_filter("only_other");
        ctrl.snapshot_rename_input = "submerged".to_string();
        ctrl.rename_selected_snapshot("submerged");

        assert!(!ctrl.status_is_error);
        assert!(ctrl.snapshot_rename_input.is_empty());
        assert!(ctrl.snapshot_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());
        assert_eq!(ctrl.snapshot_form.id, "submerged");
        assert_eq!(ctrl.active_snapshot_id(), Some("submerged"));
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("submerged")
        );
        assert_eq!(
            ctrl.status_banner,
            "Renamed snapshot 'underwater' -> 'submerged' (updated 2 references)."
        );

        ctrl.undo();
        assert_eq!(ctrl.snapshot_form.id, "underwater");
        ctrl.redo();
        assert_eq!(ctrl.snapshot_form.id, "submerged");

        // 5. Event rename: play_ping -> fire_laser (1 ref: trigger_combo -> trigger_event)
        ctrl.active_tab = TAB_EVENTS;
        ctrl.select_event("play_ping");
        assert_eq!(ctrl.active_event_id(), Some("play_ping"));
        ctrl.set_event_filter("only_other");
        ctrl.set_explorer_filter("only_other");
        ctrl.event_rename_input = "fire_laser".to_string();
        ctrl.rename_selected_event("fire_laser");

        assert!(!ctrl.status_is_error);
        assert!(ctrl.event_rename_input.is_empty());
        assert!(ctrl.event_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());
        assert_eq!(ctrl.event_form.id, "fire_laser");
        assert_eq!(ctrl.active_event_id(), Some("fire_laser"));
        assert_eq!(
            ctrl.selected_explorer_entity_id().as_deref(),
            Some("fire_laser")
        );
        assert_eq!(
            ctrl.status_banner,
            "Renamed event 'play_ping' -> 'fire_laser' (updated 1 reference)."
        );
        assert!(
            ctrl.snapshot
                .events
                .iter()
                .find(|e| e.id == "trigger_combo")
                .is_some_and(|e| e.actions[0].target == "fire_laser")
        );

        ctrl.undo();
        assert_eq!(ctrl.event_form.id, "play_ping");
        assert!(
            ctrl.snapshot
                .events
                .iter()
                .find(|e| e.id == "trigger_combo")
                .is_some_and(|e| e.actions[0].target == "play_ping")
        );
        ctrl.redo();
        assert_eq!(ctrl.event_form.id, "fire_laser");
        assert!(
            ctrl.snapshot
                .events
                .iter()
                .find(|e| e.id == "trigger_combo")
                .is_some_and(|e| e.actions[0].target == "fire_laser")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_safe_rename_handles_noop_invalid_collision_and_unsaved_draft() {
        let root = temp_dir("m53-safe-rename-errors");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

        let proj_path = root.join("rename_errors.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();

        for bus_id in ["master", "sfx"] {
            ctrl.bus_form = BusFormState {
                id: bus_id.to_string(),
                gain: "1.0".to_string(),
                ..BusFormState::default()
            };
            ctrl.save_bus();
        }
        ctrl.sound_form = SoundFormState {
            id: "ping".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/ping.wav".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
        ctrl.snapshot_form = SnapshotFormState {
            id: "quiet".to_string(),
            bus_id: "master".to_string(),
            gain: "0.5".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.event_form = EventFormState {
            id: "play_ping".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "ping".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();
        ctrl.save_project();

        let clean_depth = ctrl.history_state().undo_depth;
        assert!(!ctrl.has_unsaved_changes);

        // Same-ID no-op must not mark dirty or push history.
        ctrl.select_bus("master");
        ctrl.rename_selected_bus("master");
        assert!(!ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("already 'master'"));
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().undo_depth, clean_depth);

        // Empty / whitespace target ID must fail cleanly with zero mutation.
        ctrl.rename_selected_bus("   ");
        assert!(ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("invalid"));
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().undo_depth, clean_depth);
        assert_eq!(ctrl.available_bus_ids(), vec!["master", "sfx"]);

        // Collision with existing entity ID must fail cleanly with zero mutation.
        ctrl.rename_selected_bus("sfx");
        assert!(ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("already exists"));
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().undo_depth, clean_depth);
        assert_eq!(ctrl.bus_form.id, "master");

        // Authoring a new unsaved entity hides active ID and rejects rename without mutating state.
        ctrl.start_new_bus();
        assert_eq!(ctrl.active_bus_id(), None);
        ctrl.rename_selected_bus("draft_bus");
        assert!(ctrl.status_is_error);
        assert!(ctrl.status_banner.contains("Select an existing bus"));
        assert!(!ctrl.has_unsaved_changes);

        ctrl.bus_form.id = "unsaved_typed_id".to_string();
        assert_eq!(ctrl.active_bus_id(), None);
        ctrl.rename_selected_bus("other_id");
        assert!(ctrl.status_is_error);

        ctrl.start_new_sound();
        assert_eq!(ctrl.active_sound_id(), None);
        ctrl.rename_selected_sound("new_snd");
        assert!(ctrl.status_is_error);

        ctrl.start_new_bank();
        assert_eq!(ctrl.active_bank_id(), None);
        ctrl.rename_selected_bank("new_bank");
        assert!(ctrl.status_is_error);

        ctrl.start_new_snapshot();
        assert_eq!(ctrl.active_snapshot_id(), None);
        ctrl.rename_selected_snapshot("new_snap");
        assert!(ctrl.status_is_error);

        ctrl.start_new_event();
        assert_eq!(ctrl.active_event_id(), None);
        ctrl.rename_selected_event("new_evt");
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.history_state().undo_depth, clean_depth);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_reference_pickers_stay_sorted_handle_none_dangling_and_multi_append() {
        let root = temp_dir("m53-ref-pickers");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

        let proj_path = root.join("pickers.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();

        // Add buses out of alphabetical order; verify sorted available_bus_ids + ducking ordering.
        for (id, sc) in [("zeta_bus", false), ("alpha_sc", true), ("master", false)] {
            ctrl.bus_form = BusFormState {
                id: id.to_string(),
                gain: "1.0".to_string(),
                sidechain_enabled: sc,
                ..BusFormState::default()
            };
            ctrl.save_bus();
        }
        assert_eq!(
            ctrl.available_bus_ids(),
            vec!["alpha_sc", "master", "zeta_bus"]
        );
        assert_eq!(
            ctrl.ducking_bus_picker_options(),
            vec!["alpha_sc [SC]", "master", "zeta_bus"]
        );

        // Add sounds & banks out of alphabetical order.
        for id in ["z_boom", "a_ping"] {
            ctrl.sound_form = SoundFormState {
                id: id.to_string(),
                bus_id: "master".to_string(),
                source_path: "raw/ping.wav".to_string(),
                bank_id: "z_bank".to_string(),
                ..SoundFormState::default()
            };
            ctrl.save_sound();
        }
        ctrl.bank_form = BankFormState {
            id: "a_bank".to_string(),
            sounds: String::new(),
        };
        ctrl.save_bank();
        assert_eq!(ctrl.available_sound_ids(), vec!["a_ping", "z_boom"]);
        assert_eq!(ctrl.available_bank_ids(), vec!["a_bank", "z_bank"]);

        // Snapshot + Event creation & sorting.
        ctrl.snapshot_form = SnapshotFormState {
            id: "underwater".to_string(),
            bus_id: "master".to_string(),
            gain: "0.4".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.snapshot_form = SnapshotFormState {
            id: "combat".to_string(),
            bus_id: "zeta_bus".to_string(),
            gain: "0.7".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        assert_eq!(ctrl.available_snapshot_ids(), vec!["combat", "underwater"]);

        ctrl.event_form = EventFormState {
            id: "play_z".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "z_boom".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();
        ctrl.event_form = EventFormState {
            id: "play_a".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "a_ping".to_string(),
            ..EventFormState::default()
        };
        ctrl.save_event_action();
        assert_eq!(ctrl.available_event_ids(), vec!["play_a", "play_z"]);

        // Renaming and undoing updates sorted available IDs dynamically.
        ctrl.select_bus("zeta_bus");
        ctrl.rename_selected_bus("beta_bus");
        assert_eq!(
            ctrl.available_bus_ids(),
            vec!["alpha_sc", "beta_bus", "master"]
        );
        ctrl.undo();
        assert_eq!(
            ctrl.available_bus_ids(),
            vec!["alpha_sc", "master", "zeta_bus"]
        );

        // Picking valid references & "(none)" optional clearing.
        ctrl.pick_bus_send_target("zeta_bus");
        assert_eq!(ctrl.bus_form.send_target, "zeta_bus");
        assert_eq!(ctrl.bus_send_target_picker().selected_index, 3);
        ctrl.pick_bus_send_target(PICKER_NONE_LABEL);
        assert!(ctrl.bus_form.send_target.is_empty());
        assert_eq!(ctrl.bus_send_target_picker().selected_index, 0);

        ctrl.pick_sound_bus_id("alpha_sc");
        assert_eq!(ctrl.sound_form.bus_id, "alpha_sc");
        ctrl.pick_sound_bank_id("a_bank");
        assert_eq!(ctrl.sound_form.bank_id, "a_bank");
        ctrl.pick_sound_bank_id(PICKER_NONE_LABEL);
        assert!(ctrl.sound_form.bank_id.is_empty());
        ctrl.pick_sound_tail("z_boom");
        assert_eq!(ctrl.sound_form.tail, "z_boom");
        ctrl.pick_sound_tail(PICKER_NONE_LABEL);
        assert!(ctrl.sound_form.tail.is_empty());

        // Snapshot Bus ID picker loads configured override when present.
        ctrl.select_snapshot("underwater");
        assert_eq!(ctrl.snapshot_form.gain, "0.4");
        ctrl.select_snapshot("combat");
        assert_eq!(ctrl.snapshot_form.bus_id, "zeta_bus");
        assert_eq!(ctrl.snapshot_form.gain, "0.7");
        ctrl.pick_snapshot_bus_id("master");
        assert_eq!(ctrl.snapshot_form.bus_id, "master");
        assert!(ctrl.status_banner.contains("no override"));
        ctrl.select_snapshot("underwater");
        ctrl.snapshot_form.gain = "9.9".to_string();
        ctrl.pick_snapshot_bus_id("master");
        assert_eq!(ctrl.snapshot_form.gain, "0.4");

        // Event target picker switches between Sound, Snapshot, Event, and Bank lists.
        ctrl.set_event_action_type_index(EVENT_ACTION_PLAY_INDEX);
        assert_eq!(ctrl.event_target_picker().options, vec!["a_ping", "z_boom"]);
        ctrl.set_event_action_type_index(EVENT_ACTION_TRIGGER_EVENT_INDEX);
        assert_eq!(
            ctrl.event_target_picker().options,
            vec!["(missing) a_ping", "play_a", "play_z"]
        );
        ctrl.pick_event_target("play_z");
        assert_eq!(ctrl.event_form.target, "play_z");
        assert!(!ctrl.event_target_picker().is_missing);

        ctrl.set_event_action_type_index(EVENT_ACTION_LOAD_BANK_INDEX);
        ctrl.pick_event_target("a_bank");
        assert_eq!(ctrl.event_form.target, "a_bank");
        assert_eq!(ctrl.event_target_picker().options, vec!["a_bank", "z_bank"]);

        ctrl.set_event_action_type_index(EVENT_ACTION_SET_MIXER_STATE_INDEX);
        ctrl.pick_event_snapshot_name("underwater");
        assert_eq!(ctrl.event_form.snapshot_name, "underwater");
        assert_eq!(
            ctrl.event_snapshot_name_picker().options,
            vec!["combat", "underwater"]
        );

        // Multi-ref append helpers: sidechain suffix stripping & no duplicates.
        ctrl.sound_form.ducking_targets.clear();
        ctrl.append_sound_ducking_bus("alpha_sc [SC]");
        assert_eq!(ctrl.sound_form.ducking_targets, "alpha_sc");
        ctrl.append_sound_ducking_bus("alpha_sc [SC]");
        assert_eq!(ctrl.sound_form.ducking_targets, "alpha_sc");
        ctrl.append_sound_ducking_bus("master");
        assert_eq!(ctrl.sound_form.ducking_targets, "alpha_sc, master");

        ctrl.select_bank("a_bank");
        ctrl.append_bank_sound("a_ping");
        assert_eq!(ctrl.bank_form.sounds, "a_ping");
        ctrl.append_bank_sound("a_ping");
        assert_eq!(ctrl.bank_form.sounds, "a_ping");
        ctrl.append_bank_sound("z_boom");
        assert_eq!(ctrl.bank_form.sounds, "a_ping, z_boom");

        // Dangling / missing references loaded from external .studio.json must stay visible & repairable.
        let broken_path = root.join("broken_refs.studio.json");
        let mut author_broken = DesktopController::new();
        author_broken.project_path_input = broken_path.to_string_lossy().into_owned();
        author_broken.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            send_target: "ghost_send".to_string(),
            send_gain: "0.25".to_string(),
            ..BusFormState::default()
        };
        author_broken.save_bus();
        author_broken.sound_form = SoundFormState {
            id: "broken_snd".to_string(),
            bus_id: "ghost_bus".to_string(),
            source_path: "raw/ping.wav".to_string(),
            stem: "ping".to_string(),
            bank_id: "core".to_string(),
            tail: "ghost_tail".to_string(),
            ..SoundFormState::default()
        };
        author_broken.save_sound();
        author_broken.snapshot_form = SnapshotFormState {
            id: "broken_snap".to_string(),
            bus_id: "ghost_snap_bus".to_string(),
            gain: "0.5".to_string(),
            ..SnapshotFormState::default()
        };
        author_broken.save_snapshot_bus_override();
        author_broken.event_form = EventFormState {
            id: "broken_evt".to_string(),
            action_index: EVENT_ACTION_PLAY_INDEX,
            target: "ghost_evt_snd".to_string(),
            ..EventFormState::default()
        };
        author_broken.save_event_action();
        author_broken.event_form.action_index = EVENT_ACTION_SET_MIXER_STATE_INDEX;
        author_broken.event_form.snapshot_name = "ghost_snap".to_string();
        author_broken.add_event_action();
        author_broken.save_project_as();
        assert!(!author_broken.status_is_error);

        let mut broken_ctrl = DesktopController::new();
        broken_ctrl.project_path_input = broken_path.to_string_lossy().into_owned();
        broken_ctrl.open_project();
        assert!(!broken_ctrl.status_is_error);

        let bus_send = broken_ctrl.bus_send_target_picker();
        assert!(bus_send.is_missing);
        assert_eq!(bus_send.selected_index, 1);
        assert_eq!(
            bus_send.options,
            vec!["(none)", "(missing) ghost_send", "master"]
        );
        broken_ctrl.pick_bus_send_target("(missing) ghost_send");
        assert_eq!(broken_ctrl.bus_form.send_target, "ghost_send");

        let snd_bus = broken_ctrl.sound_bus_id_picker();
        assert!(snd_bus.is_missing);
        assert_eq!(snd_bus.selected_index, 0);
        assert_eq!(snd_bus.options, vec!["(missing) ghost_bus", "master"]);
        broken_ctrl.pick_sound_bus_id("master");
        assert_eq!(broken_ctrl.sound_form.bus_id, "master");
        assert!(!broken_ctrl.sound_bus_id_picker().is_missing);

        let snd_tail = broken_ctrl.sound_tail_picker();
        assert!(snd_tail.is_missing);
        assert_eq!(snd_tail.selected_index, 1);
        assert_eq!(
            snd_tail.options,
            vec!["(none)", "(missing) ghost_tail", "broken_snd"]
        );

        let snap_bus = broken_ctrl.snapshot_bus_id_picker();
        assert!(snap_bus.is_missing);
        assert_eq!(snap_bus.options, vec!["(missing) ghost_snap_bus", "master"]);

        let evt_tgt = broken_ctrl.event_target_picker();
        assert!(evt_tgt.is_missing);
        assert_eq!(
            evt_tgt.options,
            vec!["(missing) ghost_evt_snd", "broken_snd"]
        );

        broken_ctrl.select_event_action(1);
        let evt_snap = broken_ctrl.event_snapshot_name_picker();
        assert!(evt_snap.is_missing);
        assert_eq!(
            evt_snap.options,
            vec!["(missing) ghost_snap", "broken_snap"]
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_locked_id_and_new_entity_lifecycle_across_all_five_editors() {
        let root = temp_dir("m53b-locked-id-new-mode");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

        let proj_path = root.join("project.studio.json");
        let mut ctrl = DesktopController::new();
        // New project starts with unsaved form defaults ("master" bus, "core" bank) in creation mode.
        assert_eq!(ctrl.active_bus_id(), None);
        assert_eq!(ctrl.active_bank_id(), None);
        ctrl.save_bus();
        ctrl.save_bank();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.has_unsaved_changes);
        let saved_rev = ctrl.history_state().current_revision;

        // 1. Bus: Edit Existing (locked) -> + New Bus (unlocked, clean) -> Save -> Delete transition
        assert_eq!(ctrl.active_bus_id(), Some("master"));
        ctrl.start_new_entity(TAB_BUSES);
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert_eq!(ctrl.active_bus_id(), None);
        assert!(ctrl.bus_form.id.is_empty());
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().current_revision, saved_rev);

        ctrl.bus_form.id = "  sfx  ".to_string();
        ctrl.bus_form.gain = "0.8".to_string();
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.bus_form.id, "sfx");
        assert_eq!(ctrl.active_bus_id(), Some("sfx"));

        ctrl.remove_bus("sfx");
        assert_eq!(ctrl.active_bus_id(), Some("master"));
        ctrl.remove_bus("master");
        assert_eq!(ctrl.active_bus_id(), None);
        assert!(ctrl.bus_form.id.is_empty());

        // Restore master bus for subsequent domains.
        ctrl.bus_form.id = "master".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();
        assert_eq!(ctrl.active_bus_id(), Some("master"));

        // 2. Sound: + New Sound -> Save -> Clear Form -> Select Existing -> Delete transition
        ctrl.save_project();
        let saved_rev = ctrl.history_state().current_revision;
        assert!(!ctrl.has_unsaved_changes);

        ctrl.start_new_entity(TAB_SOUNDS);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.active_sound_id(), None);
        assert!(ctrl.sound_form.id.is_empty());
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().current_revision, saved_rev);

        ctrl.sound_form.id = "  ping  ".to_string();
        ctrl.sound_form.bus_id = "master".to_string();
        ctrl.sound_form.source_path = "raw/ping.wav".to_string();
        ctrl.sound_form.bank_id = "core".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.sound_form.id, "ping");
        assert_eq!(ctrl.active_sound_id(), Some("ping"));

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);
        ctrl.reset_sound_form();
        assert_eq!(ctrl.active_sound_id(), None);
        assert!(ctrl.sound_form.id.is_empty());
        assert!(!ctrl.has_unsaved_changes);

        ctrl.select_sound("ping");
        assert_eq!(ctrl.active_sound_id(), Some("ping"));
        ctrl.remove_sound("ping");
        assert_eq!(ctrl.active_sound_id(), None);
        assert!(ctrl.sound_form.id.is_empty());

        // 3. Bank: Edit Existing (locked) -> + New Bank -> Save -> Delete transition
        assert_eq!(ctrl.active_bank_id(), Some("core"));
        ctrl.save_project();
        let saved_rev = ctrl.history_state().current_revision;
        assert!(!ctrl.has_unsaved_changes);

        ctrl.start_new_entity(TAB_BANKS);
        assert_eq!(ctrl.active_tab, TAB_BANKS);
        assert_eq!(ctrl.active_bank_id(), None);
        assert!(ctrl.bank_form.id.is_empty());
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().current_revision, saved_rev);

        ctrl.bank_form.id = "  sfx_bank  ".to_string();
        ctrl.save_bank();
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.bank_form.id, "sfx_bank");
        assert_eq!(ctrl.active_bank_id(), Some("sfx_bank"));

        ctrl.remove_bank("sfx_bank");
        assert_eq!(ctrl.active_bank_id(), Some("core"));
        ctrl.remove_bank("core");
        assert_eq!(ctrl.active_bank_id(), None);
        assert!(ctrl.bank_form.id.is_empty());

        // 4. Snapshot: + New Snapshot -> Save -> Select -> Delete transition
        ctrl.save_project();
        let saved_rev = ctrl.history_state().current_revision;
        assert!(!ctrl.has_unsaved_changes);

        ctrl.start_new_entity(TAB_SNAPSHOTS);
        assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
        assert_eq!(ctrl.active_snapshot_id(), None);
        assert!(ctrl.snapshot_form.id.is_empty());
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().current_revision, saved_rev);

        ctrl.snapshot_form.id = "  underwater  ".to_string();
        ctrl.snapshot_form.bus_id = "master".to_string();
        ctrl.snapshot_form.gain = "0.4".to_string();
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.snapshot_form.id, "underwater");
        assert_eq!(ctrl.active_snapshot_id(), Some("underwater"));

        ctrl.start_new_entity(TAB_SNAPSHOTS);
        ctrl.snapshot_form.id = "pause".to_string();
        ctrl.snapshot_form.bus_id = "master".to_string();
        ctrl.snapshot_form.gain = "0.2".to_string();
        ctrl.save_snapshot_bus_override();
        assert_eq!(ctrl.active_snapshot_id(), Some("pause"));

        ctrl.remove_snapshot("pause");
        assert_eq!(ctrl.active_snapshot_id(), Some("underwater"));
        ctrl.remove_snapshot("underwater");
        assert_eq!(ctrl.active_snapshot_id(), None);
        assert!(ctrl.snapshot_form.id.is_empty());

        // 5. Event: + New Event -> Save -> Clear Form -> Select -> Delete transition
        ctrl.save_project();
        let saved_rev = ctrl.history_state().current_revision;
        assert!(!ctrl.has_unsaved_changes);

        ctrl.start_new_entity(TAB_EVENTS);
        assert_eq!(ctrl.active_tab, TAB_EVENTS);
        assert_eq!(ctrl.active_event_id(), None);
        assert!(ctrl.event_form.id.is_empty());
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().current_revision, saved_rev);

        ctrl.event_form.id = "  play_ping  ".to_string();
        ctrl.event_form.action_index = EVENT_ACTION_PLAY_INDEX;
        ctrl.event_form.target = "ping".to_string();
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.event_form.id, "play_ping");
        assert_eq!(ctrl.active_event_id(), Some("play_ping"));

        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);
        ctrl.reset_event_form();
        assert_eq!(ctrl.active_event_id(), None);
        assert!(ctrl.event_form.id.is_empty());
        assert!(!ctrl.has_unsaved_changes);

        ctrl.select_event("play_ping");
        assert_eq!(ctrl.active_event_id(), Some("play_ping"));
        ctrl.remove_event("play_ping");
        assert_eq!(ctrl.active_event_id(), None);
        assert!(ctrl.event_form.id.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn mixer_channels_ordering_sound_counts_badges_sends_and_gain_formatting() {
        let mut ctrl = DesktopController::new();

        // Create reverb, music (sidechain + send -> reverb), and master (filter) in non-sorted order.
        ctrl.bus_form = BusFormState {
            id: "reverb".to_string(),
            gain: "0.5".to_string(),
            filter_type_index: BUS_FILTER_REVERB_INDEX,
            filter_reverb_time: "2.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "music".to_string(),
            gain: "0.0".to_string(),
            send_target: "reverb".to_string(),
            send_gain: "0.4".to_string(),
            sidechain_enabled: true,
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            filter_type_index: 1, // lowpass
            filter_frequency: "1000".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "ambience".to_string(),
            gain: "2.0".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        // Route two leaf sounds to music and one to ambience (no WAV needed for model view).
        for (sid, bus) in [("bgm_a", "music"), ("bgm_b", "music"), ("wind", "ambience")] {
            ctrl.sound_form = SoundFormState {
                id: sid.to_string(),
                bus_id: bus.to_string(),
                bank_id: "core".to_string(),
                ..SoundFormState::default()
            };
            ctrl.save_sound();
        }

        ctrl.select_bus("music");
        let base_channels = ctrl.mixer_channels();
        let ids: Vec<&str> = base_channels.iter().map(|c| c.bus_id.as_str()).collect();
        assert_eq!(ids, vec!["master", "ambience", "music", "reverb"]);

        let master = &base_channels[0];
        assert!(!master.is_selected);
        assert_eq!(master.gain_label, "1.00  0.0 dB");
        assert!(master.has_filter);
        assert_eq!(master.filter_badge, "FX");
        assert_eq!(master.filter_detail, "lowpass 1000Hz");
        assert!(!master.sidechain_enabled);
        assert!(!master.is_overridden);
        assert_eq!(master.sends_summary, "Direct");
        assert_eq!(master.sound_count, 0);

        let ambience = &base_channels[1];
        assert_eq!(ambience.gain_label, "2.00  +6.0 dB");
        assert_eq!(ambience.sends_summary, "master:1");
        assert_eq!(ambience.sound_count, 1);

        let music = &base_channels[2];
        assert!(music.is_selected);
        assert_eq!(music.gain_label, "0.00  -inf dB");
        assert!(music.sidechain_enabled);
        assert_eq!(music.sends_summary, "reverb:0.4");
        assert_eq!(music.sound_count, 2);

        let reverb = &base_channels[3];
        assert_eq!(reverb.gain_label, "0.50  -6.0 dB");
        assert_eq!(reverb.filter_badge, "FX");
        assert_eq!(reverb.filter_detail, "reverb 2.0s");

        // Author snapshot overrides: master clears filter, music multiplies send, ambience removes send.
        ctrl.snapshot_form = SnapshotFormState {
            id: "pause".to_string(),
            bus_id: "master".to_string(),
            gain: "0.5".to_string(),
            filter_type_index: SNAP_FILTER_CLEAR_INDEX,
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();

        ctrl.snapshot_form = SnapshotFormState {
            id: "pause".to_string(),
            bus_id: "music".to_string(),
            gain: "0.25".to_string(),
            filter_type_index: 2, // highpass in snapshot combo (index 1 is Clear, 2 is Lowpass, 3 is Highpass)
            filter_frequency: "500".to_string(),
            send_target: "reverb".to_string(),
            send_mode_index: SNAP_SEND_MODE_MULTIPLY,
            send_multiplier: "0.5".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.save_snapshot_bus_send();

        ctrl.snapshot_form = SnapshotFormState {
            id: "pause".to_string(),
            bus_id: "ambience".to_string(),
            gain: "0.8".to_string(),
            send_target: "master".to_string(),
            send_mode_index: SNAP_SEND_MODE_REMOVE,
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.save_snapshot_bus_send();

        assert_eq!(
            ctrl.mixer_snapshot_options(),
            vec![MIXER_PREVIEW_BASE_LABEL, "pause"]
        );
        ctrl.set_mixer_preview_snapshot("pause");
        assert_eq!(ctrl.mixer_snapshot_selected_index(), 1);

        let snap_channels = ctrl.mixer_channels();
        let s_master = &snap_channels[0];
        assert!(s_master.is_overridden);
        assert_eq!(s_master.effective_gain, 0.5);
        assert_eq!(s_master.base_gain, 1.0);
        assert_eq!(s_master.gain_label, "0.50  -6.0 dB");
        assert!(!s_master.has_filter);
        assert_eq!(s_master.filter_badge, "FX CLR");
        assert_eq!(s_master.filter_detail, "cleared");

        let s_ambience = &snap_channels[1];
        assert!(s_ambience.is_overridden);
        assert_eq!(s_ambience.sends_summary, "master (off)");

        let s_music = &snap_channels[2];
        assert!(s_music.is_overridden);
        assert_eq!(s_music.filter_badge, "FX OVR");
        assert_eq!(s_music.sends_summary, "reverb:0.2 (x0.5)");

        let s_reverb = &snap_channels[3];
        assert!(!s_reverb.is_overridden);
        assert_eq!(s_reverb.effective_gain, 0.5);
        assert_eq!(s_reverb.filter_badge, "FX");
    }

    #[test]
    fn commit_mixer_bus_gain_base_mix_preserves_fields_noop_guard_and_single_undo() {
        let root = temp_dir("m54-base-mix-fader");
        fs::create_dir_all(&root).unwrap();
        let proj_path = root.join("mixer.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "1.0".to_string(),
            send_target: "master".to_string(),
            send_gain: "0.35".to_string(),
            sidechain_enabled: true,
            filter_type_index: 1, // lowpass
            filter_frequency: "1200".to_string(),
            filter_q: "0.7".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));
        assert!(!ctrl.has_unsaved_changes);

        let rev_before = ctrl.history_state().current_revision;
        let undo_before = ctrl.history_state().undo_depth;

        // No-op commit at exact same gain produces zero undo entry and stays clean.
        ctrl.commit_mixer_bus_gain("sfx", 1.0);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.history_state().current_revision, rev_before);
        assert_eq!(ctrl.history_state().undo_depth, undo_before);
        assert!(!ctrl.has_unsaved_changes);

        // Commit clamped & rounded gain (> MAX_MIXER_FADER_GAIN clamps to 2.0; 0.746 -> 0.75).
        ctrl.commit_mixer_bus_gain("sfx", 0.746);
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state().undo_depth, undo_before + 1);
        assert_eq!(ctrl.bus_form.id, "sfx");
        assert_eq!(ctrl.bus_form.gain, "0.75");

        let sfx = ctrl.snapshot.buses.iter().find(|b| b.id == "sfx").unwrap();
        assert_eq!(sfx.gain, Some(0.75));
        assert_eq!(sfx.sends, vec![("master".to_string(), 0.35)]);
        assert!(sfx.sidechain.is_some_and(|sc| sc.enabled));
        std::assert_matches!(
            sfx.filter,
            Some(BusFilterConfig::Biquad {
                filter_type: BiquadFilterType::Lowpass,
                frequency,
                q: Some(q_val),
            }) if (frequency - 1200.0).abs() < 1e-9 && (q_val - 0.7).abs() < 1e-9
        );

        // Clamp upper bound to 2.0 in a second commit, then undo once back to 0.75 and once back to 1.0.
        ctrl.commit_mixer_bus_gain("sfx", 3.5);
        assert_eq!(ctrl.bus_form.gain, "2");
        ctrl.undo();
        assert_eq!(ctrl.bus_form.gain, "0.75");
        ctrl.undo();
        assert_eq!(ctrl.bus_form.gain, "1");
        assert!(!ctrl.has_unsaved_changes);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn commit_mixer_bus_gain_snapshot_preview_preserves_override_triggers_ghost_ducking_and_single_undo()
     {
        let mut ctrl = DesktopController::new();

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "music".to_string(),
            gain: "1.0".to_string(),
            sidechain_enabled: true,
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "vo".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        // Sound on `vo` bus ducks `music` bus.
        ctrl.sound_form = SoundFormState {
            id: "line_01".to_string(),
            bus_id: "vo".to_string(),
            bank_id: "core".to_string(),
            ducking_enabled: true,
            ducking_targets: "music".to_string(),
            ducking_intensity: "0.5".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        // Snapshot `cutscene` already overrides `music` with filter + send.
        ctrl.snapshot_form = SnapshotFormState {
            id: "cutscene".to_string(),
            bus_id: "music".to_string(),
            gain: "0.6".to_string(),
            filter_type_index: 2, // lowpass
            filter_frequency: "800".to_string(),
            send_target: "master".to_string(),
            send_mode_index: SNAP_SEND_MODE_MULTIPLY,
            send_multiplier: "0.75".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.save_snapshot_bus_send();

        ctrl.set_mixer_preview_snapshot("cutscene");
        let undo_before = ctrl.history_state().undo_depth;

        // 1. Dragging `music` in Snapshot Preview updates gain while preserving filter & sends.
        ctrl.commit_mixer_bus_gain("music", 0.3);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.history_state().undo_depth, undo_before + 1);
        assert_eq!(ctrl.snapshot_form.gain, "0.3");

        let music_ov = ctrl
            .snapshot
            .snapshots
            .iter()
            .find(|s| s.id == "cutscene")
            .unwrap()
            .bus_overrides
            .iter()
            .find(|bo| bo.bus_id == "music")
            .unwrap();
        assert_eq!(music_ov.gain, Some(0.3));
        std::assert_matches!(
            music_ov.filter,
            SnapshotFilterOverride::Set(BusFilterConfig::Biquad {
                filter_type: BiquadFilterType::Lowpass,
                frequency,
                ..
            }) if (frequency - 800.0).abs() < 1e-9
        );
        assert_eq!(
            music_ov.sends,
            vec![("master".to_string(), SnapshotSendOverride::Set(0.75))]
        );

        // 2. Dragging `vo` (which had no override yet) to 0.0 creates an override and triggers live GhostDuckingRisk.
        assert!(
            !ctrl
                .diagnostics
                .iter()
                .any(|d| d.code == "ghost_ducking_risk")
        );
        ctrl.commit_mixer_bus_gain("vo", 0.0);
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.history_state().undo_depth, undo_before + 2);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "ghost_ducking_risk" && d.entity_id == "line_01")
        );

        let vo_channel = ctrl
            .mixer_channels()
            .into_iter()
            .find(|c| c.bus_id == "vo")
            .unwrap();
        assert!(vo_channel.is_overridden);
        assert_eq!(vo_channel.effective_gain, 0.0);
        assert_eq!(vo_channel.base_gain, 1.0);
        assert_eq!(vo_channel.gain_label, "0.00  -inf dB");

        // 3. Single undo removes `vo` override and clears GhostDuckingRisk; second undo restores `music` to 0.6.
        ctrl.undo();
        assert!(
            !ctrl
                .diagnostics
                .iter()
                .any(|d| d.code == "ghost_ducking_risk")
        );
        let vo_channel_after = ctrl
            .mixer_channels()
            .into_iter()
            .find(|c| c.bus_id == "vo")
            .unwrap();
        assert!(!vo_channel_after.is_overridden);
        assert_eq!(vo_channel_after.effective_gain, 1.0);

        ctrl.undo();
        let music_channel_after = ctrl
            .mixer_channels()
            .into_iter()
            .find(|c| c.bus_id == "music")
            .unwrap();
        assert_eq!(music_channel_after.effective_gain, 0.6);
    }

    #[test]
    fn mixer_preview_snapshot_follows_rename_resets_on_delete_and_project_reset() {
        let mut ctrl = DesktopController::new();
        ctrl.save_bus();

        ctrl.snapshot_form = SnapshotFormState {
            id: "combat".to_string(),
            bus_id: "master".to_string(),
            gain: "0.7".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();

        ctrl.set_mixer_preview_snapshot("combat");
        assert_eq!(ctrl.mixer_preview_snapshot_id, "combat");

        ctrl.rename_selected_snapshot("boss_fight");
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.mixer_preview_snapshot_id, "boss_fight");

        ctrl.undo();
        assert_eq!(ctrl.mixer_preview_snapshot_id, "combat");

        ctrl.redo();
        assert_eq!(ctrl.mixer_preview_snapshot_id, "boss_fight");

        ctrl.remove_snapshot("boss_fight");
        assert_eq!(ctrl.mixer_preview_snapshot_id, "");
        assert_eq!(ctrl.mixer_snapshot_selected_index(), 0);

        ctrl.snapshot_form = SnapshotFormState {
            id: "stealth".to_string(),
            bus_id: "master".to_string(),
            gain: "0.4".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.set_mixer_preview_snapshot("stealth");
        assert_eq!(ctrl.mixer_preview_snapshot_id, "stealth");

        ctrl.new_project();
        assert_eq!(ctrl.mixer_preview_snapshot_id, "");
    }

    #[test]
    fn mixer_navigation_modes_edit_bus_open_snapshot_and_bus_diagnostic() {
        let mut ctrl = DesktopController::new();
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.9".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        // Selecting a bus on the Console keeps Console active.
        ctrl.mixer_select_bus("master");
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);
        assert_eq!(ctrl.bus_form.id, "master");

        // Clicking Edit on a channel strip selects the bus and switches to Inspector.
        ctrl.mixer_edit_bus("sfx");
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);
        assert_eq!(ctrl.bus_form.id, "sfx");

        // Switching back to Console, then starting a new bus switches to Inspector.
        ctrl.set_mixer_subview_mode(MIXER_SUBVIEW_CONSOLE);
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);
        ctrl.start_new_entity(TAB_BUSES);
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);

        // Open Snapshot jumps to Snapshots tab with previewed snapshot selected.
        ctrl.snapshot_form = SnapshotFormState {
            id: "menu".to_string(),
            bus_id: "master".to_string(),
            gain: "0.5".to_string(),
            ..SnapshotFormState::default()
        };
        ctrl.save_snapshot_bus_override();
        ctrl.set_mixer_preview_snapshot("menu");
        ctrl.open_mixer_preview_snapshot();
        assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
        assert_eq!(ctrl.active_snapshot_id(), Some("menu"));

        // Navigating to a Bus diagnostic switches to Buses tab in Bus Inspector mode.
        ctrl.set_mixer_subview_mode(MIXER_SUBVIEW_CONSOLE);
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "1.0".to_string(),
            send_target: "missing_bus".to_string(),
            send_gain: "0.5".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.run_preflight();
        let bus_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_type == "bus" && d.entity_id == "sfx")
            .expect("expected diagnostic on sfx bus");
        ctrl.navigate_to_diagnostic(bus_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);
        assert_eq!(ctrl.bus_form.id, "sfx");
    }

    #[test]
    fn batch_wav_stem_derivation_sanitizes_and_rejects_invalid_inputs() {
        assert_eq!(
            derive_wav_batch_stem("C:\\raw\\Kick Drum (v2).WAV").unwrap(),
            "kick_drum_v2"
        );
        assert_eq!(
            derive_wav_batch_stem("/tmp/audio/laser-01.my.take.wav").unwrap(),
            "laser-01_my_take"
        );
        assert!(derive_wav_batch_stem("").is_err());
        assert!(derive_wav_batch_stem("C:\\raw\\notes.ogg").is_err());
        assert!(derive_wav_batch_stem("/tmp/raw/...wav").is_err());
    }

    #[test]
    fn batch_wav_import_registers_assets_and_optionally_creates_sounds_and_handles_cancel_error() {
        let root = temp_dir("batch-wav-import");
        let raw_dir = root.join("raw");
        fs::create_dir_all(&raw_dir).unwrap();
        let kick = raw_dir.join("Kick 01.wav");
        let snare = raw_dir.join("Snare-Dry.wav");
        let hihat = raw_dir.join("hihat.wav");
        let bad_ext = raw_dir.join("readme.txt");
        let wav_bytes = make_test_wav(1, 48_000, 16, 4_800);
        fs::write(&kick, &wav_bytes).unwrap();
        fs::write(&snare, &wav_bytes).unwrap();
        fs::write(&hihat, &wav_bytes).unwrap();
        fs::write(&bad_ext, b"not wav").unwrap();

        let proj_path = root.join("batch.studio.json");
        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.85".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bank_form = BankFormState {
            id: "combat".to_string(),
            sounds: String::new(),
        };
        ctrl.save_bank();
        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        // Cancelled & Error dialogs do not mutate state or dirty flag.
        let dialogs = MockDialogs::new();
        *dialogs.open_wavs_result.borrow_mut() = MultiFileDialogResult::Cancelled;
        ctrl.batch_import_wavs_with_dialogs(&dialogs);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert!(ctrl.snapshot.assets.is_empty());

        *dialogs.open_wavs_result.borrow_mut() =
            MultiFileDialogResult::Error("simulated dialog error".to_string());
        ctrl.batch_import_wavs_with_dialogs(&dialogs);
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert!(ctrl.snapshot.assets.is_empty());

        // Assets-only mode: imports WAVs without creating leaf sounds.
        ctrl.batch_import.auto_create_sounds = false;
        *dialogs.open_wavs_result.borrow_mut() = MultiFileDialogResult::Selected(vec![
            kick.to_string_lossy().into_owned(),
            snare.to_string_lossy().into_owned(),
        ]);
        ctrl.batch_import_wavs_with_dialogs(&dialogs);
        assert!(!ctrl.status_is_error);
        assert!(ctrl.has_unsaved_changes);
        assert!(ctrl.status_banner.contains("Imported 2 WAV asset(s)."));
        assert_eq!(ctrl.snapshot.assets.len(), 2);
        assert!(ctrl.snapshot.sounds.is_empty());
        assert!(
            ctrl.snapshot
                .assets
                .iter()
                .any(|a| a.stem == "kick_01" && a.source_path == "raw/Kick 01.wav")
        );
        assert!(
            ctrl.snapshot
                .assets
                .iter()
                .any(|a| a.stem == "snare-dry" && a.source_path == "raw/Snare-Dry.wav")
        );

        // Refuses cleanly without mutation if auto_create_sounds is enabled with invalid bus.
        ctrl.batch_import.auto_create_sounds = true;
        ctrl.batch_import.bus_id = "missing_bus".to_string();
        ctrl.complete_batch_wav_import(MultiFileDialogResult::Selected(vec![
            hihat.to_string_lossy().into_owned(),
        ]));
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.snapshot.assets.len(), 2);
        assert!(ctrl.snapshot.sounds.is_empty());

        // Auto-create Leaf Sounds routed to 'sfx' bus and 'combat' bank, skipping bad_ext.
        ctrl.pick_batch_import_bus_id("sfx");
        ctrl.pick_batch_import_bank_id("combat");
        ctrl.complete_batch_wav_import(MultiFileDialogResult::Selected(vec![
            hihat.to_string_lossy().into_owned(),
            bad_ext.to_string_lossy().into_owned(),
        ]));
        assert!(ctrl.status_is_error); // partial failure reported cleanly
        assert!(
            ctrl.status_banner
                .contains("Imported 1 WAV asset(s) (1 leaf sound(s) created).")
        );
        assert!(ctrl.status_banner.contains("1 skipped/failed"));
        assert_eq!(ctrl.snapshot.assets.len(), 3);
        let hihat_sound = ctrl
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == "hihat")
            .expect("hihat leaf sound should be created");
        assert_eq!(hihat_sound.bus_id.as_deref(), Some("sfx"));
        assert_eq!(hihat_sound.asset_stem.as_deref(), Some("hihat"));
        assert_eq!(hihat_sound.bank_id, "combat");

        let sfx_channel = ctrl
            .mixer_channels()
            .into_iter()
            .find(|c| c.bus_id == "sfx")
            .unwrap();
        assert_eq!(sfx_channel.sound_count, 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reload_project_from_disk_handles_unsaved_guard_clean_reload_and_unopened_project() {
        let root = temp_dir("reload-disk");
        let proj_path = root.join("live_mcp.studio.json");

        // Refuses cleanly when no project file path is open.
        let mut unsaved_ctrl = DesktopController::new();
        assert!(!unsaved_ctrl.request_reload_project());
        assert!(unsaved_ctrl.status_is_error);
        assert!(unsaved_ctrl.status_banner.contains("no project file"));

        // Save an initial project to disk.
        let mut ctrl = DesktopController::new();
        ctrl.project_name_input = "Initial Name".to_string();
        ctrl.apply_metadata();
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        // Simulate external studio-mcp write on disk.
        let mut disk_core = StudioCore::new();
        disk_core.open_project_file(&proj_path).unwrap();
        disk_core
            .upsert_bus_from_input(BusUpsertInput {
                id: "ambience".to_string(),
                gain: 0.65,
                send_target: None,
                send_gain: None,
                filter: None,
                sidechain: None,
            })
            .unwrap();
        disk_core.save_active_project().unwrap();

        // Clean reload picks up disk edits immediately.
        assert!(ctrl.request_reload_project());
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert!(
            ctrl.status_banner
                .contains("Reloaded 'live_mcp.studio.json'")
        );
        assert!(ctrl.snapshot.buses.iter().any(|b| b.id == "ambience"));

        // Dirty reload triggers unsaved guard; Cancel preserves in-memory edits.
        ctrl.bus_form = BusFormState {
            id: "ui_temp".to_string(),
            gain: "0.9".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert!(ctrl.has_unsaved_changes);
        assert!(!ctrl.request_reload_project());
        assert_eq!(
            ctrl.pending_unsaved_action,
            Some(PendingProjectAction::ReloadProject)
        );
        assert!(
            ctrl.unsaved_prompt_message()
                .contains("reloading from disk")
        );

        ctrl.confirm_unsaved_cancel();
        assert_eq!(ctrl.pending_unsaved_action, None);
        assert!(ctrl.has_unsaved_changes);
        assert!(ctrl.snapshot.buses.iter().any(|b| b.id == "ui_temp"));

        // External disk edit while still dirty -> Discard loads disk state cleanly.
        disk_core
            .upsert_bus_from_input(BusUpsertInput {
                id: "dialogue".to_string(),
                gain: 1.0,
                send_target: None,
                send_gain: None,
                filter: None,
                sidechain: None,
            })
            .unwrap();
        disk_core.save_active_project().unwrap();

        assert!(!ctrl.request_reload_project());
        assert!(!ctrl.confirm_unsaved_discard());
        assert!(!ctrl.has_unsaved_changes);
        assert!(!ctrl.snapshot.buses.iter().any(|b| b.id == "ui_temp"));
        assert!(ctrl.snapshot.buses.iter().any(|b| b.id == "dialogue"));

        // Dirty -> Save writes local edits and reloads cleanly.
        ctrl.bus_form = BusFormState {
            id: "music".to_string(),
            gain: "0.75".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert!(ctrl.has_unsaved_changes);
        assert!(!ctrl.request_reload_project());
        assert!(!ctrl.confirm_unsaved_save());
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert!(ctrl.snapshot.buses.iter().any(|b| b.id == "music"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn mcp_config_snippet_and_navigation_shortcuts_behave_cleanly() {
        assert_eq!(
            format_mcp_config_snippet("studio-mcp", None),
            concat!(
                "{\n",
                "  \"mcpServers\": {\n",
                "    \"scenegrid-studio\": {\n",
                "      \"command\": \"studio-mcp\",\n",
                "      \"args\": [\"--workspace\", \"<project-dir>\"]\n",
                "    }\n",
                "  }\n",
                "}"
            )
        );

        let unsaved = DesktopController::new();
        let (expected_cmd, expected_resolved) =
            resolve_mcp_command_from_exe(std::env::current_exe().ok().as_deref());
        let expected_snippet = format_mcp_config_snippet(&expected_cmd, None);
        assert_eq!(
            unsaved.mcp_config_state(),
            (expected_snippet.clone(), expected_resolved)
        );
        assert_eq!(unsaved.mcp_config_snippet(), expected_snippet);
        assert_eq!(unsaved.mcp_binary_resolved(), expected_resolved);

        let win_snippet = format_mcp_config_snippet(
            r#"C:\Audio Tools\My "Studio"\studio-mcp.exe"#,
            Some(Path::new(r#"C:\Audio\My "Game" Project"#)),
        );
        assert_eq!(
            win_snippet,
            concat!(
                "{\n",
                "  \"mcpServers\": {\n",
                "    \"scenegrid-studio\": {\n",
                "      \"command\": \"C:\\\\Audio Tools\\\\My \\\"Studio\\\"\\\\studio-mcp.exe\",\n",
                "      \"args\": [\"--workspace\", \"C:\\\\Audio\\\\My \\\"Game\\\" Project\"]\n",
                "    }\n",
                "  }\n",
                "}"
            )
        );
        assert_eq!(
            format_mcp_config_snippet(
                "studio-mcp",
                Some(Path::new(r#"C:\Audio\My "Game" Project"#))
            ),
            concat!(
                "{\n",
                "  \"mcpServers\": {\n",
                "    \"scenegrid-studio\": {\n",
                "      \"command\": \"studio-mcp\",\n",
                "      \"args\": [\"--workspace\", \"C:\\\\Audio\\\\My \\\"Game\\\" Project\"]\n",
                "    }\n",
                "  }\n",
                "}"
            )
        );
        assert_eq!(json_escape_string("a\tb\nc\u{0007}"), "a\\tb\\nc\\u0007");

        let mut ctrl = DesktopController::new();
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);

        // Toggle Console <-> Inspector while on TAB_BUSES.
        ctrl.toggle_mixer_subview();
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);

        ctrl.toggle_mixer_subview();
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);

        // From another tab, Ctrl+M switches to TAB_BUSES Console; Ctrl+1..7 switches valid tabs only.
        ctrl.select_tab(TAB_EVENTS);
        assert_eq!(ctrl.active_tab, TAB_EVENTS);
        ctrl.select_tab(99);
        assert_eq!(ctrl.active_tab, TAB_EVENTS);

        ctrl.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
        ctrl.toggle_mixer_subview();
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);
    }

    #[test]
    fn resolve_mcp_command_from_exe_handles_sibling_binary_fallback_and_verbatim_prefix() {
        let root = temp_dir("mcp-resolver");
        let fake_exe = root.join(if cfg!(windows) {
            "scenegrid-studio.exe"
        } else {
            "scenegrid-studio"
        });
        let sibling = root.join(MCP_BINARY_NAME);

        // Fallback when current_exe is missing, has no parent, or sibling binary does not exist.
        assert_eq!(
            resolve_mcp_command_from_exe(None),
            ("studio-mcp".to_string(), false)
        );
        assert_eq!(
            resolve_mcp_command_from_exe(Some(Path::new("scenegrid-studio"))),
            ("studio-mcp".to_string(), false)
        );
        assert_eq!(
            resolve_mcp_command_from_exe(Some(&fake_exe)),
            ("studio-mcp".to_string(), false)
        );

        // A directory matching the binary name must not be treated as a binary file.
        fs::create_dir_all(&sibling).unwrap();
        assert_eq!(
            resolve_mcp_command_from_exe(Some(&fake_exe)),
            ("studio-mcp".to_string(), false)
        );
        fs::remove_dir(&sibling).unwrap();

        // When the sibling binary file exists, resolve its full path without Windows verbatim prefix.
        fs::write(&sibling, b"").unwrap();
        let (resolved_cmd, resolved) = resolve_mcp_command_from_exe(Some(&fake_exe));
        assert!(resolved);
        assert!(!resolved_cmd.starts_with(r"\\?\"));
        let expected_path = strip_windows_verbatim_prefix(&sibling.to_string_lossy());
        assert_eq!(resolved_cmd, expected_path);

        let snippet = format_mcp_config_snippet(&resolved_cmd, Some(&root));
        let expected_escaped_cmd = json_escape_string(&resolved_cmd);
        let expected_escaped_ws = json_escape_string(&root.to_string_lossy());
        assert!(snippet.contains(&format!("\"command\": \"{expected_escaped_cmd}\"")));
        assert!(snippet.contains(&format!(
            "\"args\": [\"--workspace\", \"{expected_escaped_ws}\"]"
        )));

        assert_eq!(
            strip_windows_verbatim_prefix(r"\\?\C:\target\debug\studio-mcp.exe"),
            r"C:\target\debug\studio-mcp.exe"
        );
        assert_eq!(
            strip_windows_verbatim_prefix(r"\\?\UNC\server\share\studio-mcp.exe"),
            r"\\server\share\studio-mcp.exe"
        );
        assert_eq!(
            strip_windows_verbatim_prefix("/usr/local/bin/studio-mcp"),
            "/usr/local/bin/studio-mcp"
        );

        #[cfg(windows)]
        {
            let canonical_root = fs::canonicalize(&root).unwrap();
            let verbatim_exe = canonical_root.join("scenegrid-studio.exe");
            let (win_cmd, win_resolved) = resolve_mcp_command_from_exe(Some(&verbatim_exe));
            assert!(win_resolved);
            assert!(!win_cmd.starts_with(r"\\?\"));
            assert!(win_cmd.ends_with("studio-mcp.exe"));
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn loaded_container_layered_and_deferred_sounds_format_count_and_guard_safely() {
        use studio_core::operations::{
            ContainerMode, ContainerSoundUpsertInput, ContainerSourceItem, LayerConfig,
            LayeredSoundUpsertInput,
        };

        let root = temp_dir("composite-and-deferred-guard");
        let proj_path = root.join("composite_guard.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.core
            .upsert_bus_from_input(BusUpsertInput {
                id: "master".to_string(),
                gain: 1.0,
                send_target: None,
                send_gain: None,
                filter: None,
                sidechain: None,
            })
            .unwrap();
        ctrl.core
            .upsert_bus_from_input(BusUpsertInput {
                id: "sfx".to_string(),
                gain: 0.9,
                send_target: Some("master".to_string()),
                send_gain: Some(0.5),
                filter: None,
                sidechain: None,
            })
            .unwrap();
        ctrl.core
            .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                id: "step_a".to_string(),
                bus_id: "sfx".to_string(),
                asset_stem: None,
                source_path: None,
                bank_id: Some("core".to_string()),
                manifest_priority_high: false,
                is_loop: false,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                voice_priority: None,
                voice_virtualization: None,
                chunk_is_looping: false,
                ducking: None,
                tail: None,
                spatial: None,
                has_panner: None,
            })
            .unwrap();
        ctrl.core
            .upsert_container_sound_from_input(ContainerSoundUpsertInput {
                id: "footsteps".to_string(),
                bus_id: None,
                mode: ContainerMode::RandomNoRepeat,
                sources: vec![ContainerSourceItem::SoundId("step_a".to_string())],
                volume_range: None,
                pitch_range: None,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.core
            .upsert_container_sound_from_input(ContainerSoundUpsertInput {
                id: "routed_container".to_string(),
                bus_id: Some("sfx".to_string()),
                mode: ContainerMode::Sequence,
                sources: vec![ContainerSourceItem::Weighted {
                    id: "step_a".to_string(),
                    weight: 2.0,
                }],
                volume_range: None,
                pitch_range: None,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.core
            .upsert_layered_sound_from_input(LayeredSoundUpsertInput {
                id: "impact_layer".to_string(),
                bus_id: "sfx".to_string(),
                bank_id: Some("core".to_string()),
                layers: vec![LayerConfig::new("step_a", 0.0, 1.0, 1.0)],
                ducking: None,
            })
            .unwrap();
        ctrl.refresh_snapshot("Loaded composite sounds.", false);

        let leaf_view = ctrl
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == "step_a")
            .unwrap();
        assert_eq!(format_sound_kind_badge(leaf_view.kind), "");

        let container_view = ctrl
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == "footsteps")
            .unwrap();
        assert_eq!(container_view.kind, SoundKind::Container);
        assert_eq!(format_sound_kind_badge(container_view.kind), "CNT");
        assert_eq!(container_view.bus_id, None);
        assert_eq!(format_sound_bus_display(container_view), "(inherit child)");
        assert_eq!(
            format_sound_stem_display(container_view),
            "[Container: random_no_repeat]"
        );
        assert_eq!(format_sound_explorer_subtitle(container_view), "container");
        assert!(
            format_sound_m3_summary(container_view)
                .contains("Container (random_no_repeat, 1 source)")
        );

        let layered_view = ctrl
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == "impact_layer")
            .unwrap();
        assert_eq!(layered_view.kind, SoundKind::Layered);
        assert_eq!(format_sound_kind_badge(layered_view.kind), "LYR");
        assert_eq!(format_sound_bus_display(layered_view), "sfx");
        assert_eq!(format_sound_stem_display(layered_view), "[Layered: 1]");
        assert_eq!(
            format_sound_explorer_subtitle(layered_view),
            "layered · sfx"
        );
        assert!(format_sound_m3_summary(layered_view).contains("Layered (1 layer)"));

        // Explorer & Sounds filters match by kind, badge, source/layer target ID, and bus.
        ctrl.set_sound_filter("cnt");
        assert_eq!(
            ctrl.filtered_sounds()
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            vec!["footsteps", "routed_container"]
        );
        ctrl.set_sound_filter("layered");
        assert_eq!(
            ctrl.filtered_sounds()
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            vec!["impact_layer"]
        );
        ctrl.set_explorer_filter("step_a");
        assert_eq!(ctrl.explorer_sounds().len(), 4);
        ctrl.clear_sound_filter();
        ctrl.clear_explorer_filter();

        // Mixer channel count includes leaf (step_a) + routed_container + impact_layer = 3 on sfx,
        // and excludes bus-less footsteps container.
        let channels = ctrl.mixer_channels();
        let sfx = channels.iter().find(|c| c.bus_id == "sfx").unwrap();
        let master = channels.iter().find(|c| c.bus_id == "master").unwrap();
        assert_eq!(sfx.sound_count, 3);
        assert_eq!(master.sound_count, 0);

        // Selecting Container/Layered populates the real M6.1b editors and saves cleanly, while locking kind.
        ctrl.select_sound("footsteps");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
        assert_eq!(ctrl.sound_form.container_sources.len(), 1);
        ctrl.set_sound_kind_index(SOUND_KIND_LEAF_INDEX);
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
        ctrl.sound_form.bus_id = "master".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);
        assert_eq!(
            ctrl.core.project().unwrap().sounds["footsteps"].bus_id,
            "master"
        );

        ctrl.select_sound("impact_layer");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
        assert_eq!(ctrl.sound_form.layered_layers.len(), 1);
        ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
        ctrl.sound_form.bus_id = "master".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);
        assert_eq!(
            ctrl.core.project().unwrap().sounds["impact_layer"].bus_id,
            "master"
        );

        // Save project, inject Switch / Scatterer / deferred SmartLoop sounds into `.studio.json`, reopen,
        // and verify Switch/Scatterer open editable while SmartLoop remains guarded read-only without mutating.
        assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));
        let raw_json = fs::read_to_string(&proj_path).unwrap();
        let injected = raw_json.replacen(
            "\"sounds\": {",
            "\"sounds\": {\n    \"surface_sw\": { \"kind\": \"switch\", \"bus_id\": \"sfx\" },\n    \"birds_sct\": { \"kind\": \"scatterer\" },\n    \"music_loop\": { \"kind\": \"smart_loop\", \"bus_id\": \"master\" },",
            1,
        );
        assert_ne!(raw_json, injected);
        fs::write(&proj_path, injected).unwrap();

        assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!ctrl.status_is_error);

        assert_eq!(format_sound_kind_badge(SoundKind::Switch), "SW");
        assert_eq!(format_sound_kind_badge(SoundKind::Scatterer), "SCT");
        assert_eq!(format_sound_kind_badge(SoundKind::SmartLoop), "LOOP");

        ctrl.select_sound("surface_sw");
        assert!(ctrl.selected_deferred_sound_notice().is_empty());
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
        assert_eq!(format_sound_locked_kind_label(SoundKind::Switch), "Switch");

        ctrl.select_sound("birds_sct");
        assert!(ctrl.selected_deferred_sound_notice().is_empty());
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
        assert_eq!(
            format_sound_locked_kind_label(SoundKind::Scatterer),
            "Scatterer"
        );

        ctrl.select_sound("music_loop");
        assert!(ctrl.selected_deferred_sound_notice().is_empty());
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SMART_LOOP_INDEX);
        assert_eq!(
            format_sound_locked_kind_label(SoundKind::SmartLoop),
            "SmartLoop"
        );
        assert_eq!(format_sound_locked_kind_badge(SoundKind::SmartLoop), "LOOP");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_container_and_layered_authoring_round_trips_and_exports_three_modes() {
        let root = temp_dir("composite-roundtrip");
        let step_a_wav = root.join("wav/step_a.wav");
        let step_b_wav = root.join("wav/step_b.wav");
        let step_c_wav = root.join("wav/step_c.wav");
        let tail_wav = root.join("wav/tail_whoosh.wav");
        fs::create_dir_all(step_a_wav.parent().unwrap()).unwrap();
        for wav in [&step_a_wav, &step_b_wav, &step_c_wav, &tail_wav] {
            fs::write(wav, make_test_wav(1, 48_000, 16, 4800)).unwrap();
        }
        let proj_path = root.join("composite_roundtrip.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.project_name_input = "Composite Roundtrip".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

        // Buses (master + sfx + ducked music sidechain)
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);

        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.95".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);

        ctrl.bus_form = BusFormState {
            id: "music".to_string(),
            gain: "0.8".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            sidechain_enabled: true,
            ..BusFormState::default()
        };
        ctrl.save_bus();
        assert!(!ctrl.status_is_error);

        ctrl.bank_form = BankFormState {
            id: "core".to_string(),
            sounds: String::new(),
        };
        ctrl.save_bank();
        assert!(!ctrl.status_is_error);

        // Create Leaf sounds
        for (id, wav) in [
            ("step_a", &step_a_wav),
            ("step_b", &step_b_wav),
            ("step_c", &step_c_wav),
            ("tail_whoosh", &tail_wav),
        ] {
            ctrl.start_new_sound();
            ctrl.sound_form.id = id.to_string();
            ctrl.sound_form.bus_id = "sfx".to_string();
            ctrl.sound_form.bank_id = "core".to_string();
            ctrl.sound_form.source_path = ctrl.preferred_wav_input_for(&wav.to_string_lossy());
            ctrl.save_sound();
            assert!(!ctrl.status_is_error, "leaf {id}: {}", ctrl.status_banner);
        }

        // Create Container via UI draft workflow (mode, weighted + bare sources, reorder, edit, ranges, tail, ducking)
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
        assert!(ctrl.sound_form.bus_id.is_empty());
        assert!(
            ctrl.sound_bus_id_picker()
                .options
                .contains(&PICKER_NONE_LABEL.to_string())
        );

        ctrl.sound_form.id = "footsteps_rnd".to_string();
        ctrl.sound_form.container_mode_index = CONTAINER_MODE_RANDOM_INDEX;

        ctrl.pick_container_source_id("step_a");
        ctrl.commit_container_source();
        assert!(!ctrl.status_is_error);

        ctrl.pick_container_source_id("step_b");
        ctrl.sound_form.container_source_weight_draft = "2.5".to_string();
        ctrl.commit_container_source();
        assert!(!ctrl.status_is_error);

        ctrl.pick_container_source_id("step_c");
        ctrl.commit_container_source();
        assert!(!ctrl.status_is_error);

        // Reorder & edit source #1 -> weighted 1.5, move down then back up, add and remove a temp source
        ctrl.select_container_source(0);
        assert_eq!(ctrl.sound_form.container_selected_source_index, Some(0));
        ctrl.sound_form.container_source_weight_draft = "1.5".to_string();
        ctrl.commit_container_source();
        assert!(!ctrl.status_is_error);

        ctrl.move_container_source_down(0);
        assert_eq!(ctrl.sound_form.container_sources[1].sound_id(), "step_a");
        ctrl.move_container_source_up(1);
        assert_eq!(ctrl.sound_form.container_sources[0].sound_id(), "step_a");

        ctrl.pick_container_source_id("tail_whoosh");
        ctrl.commit_container_source();
        assert_eq!(ctrl.sound_form.container_sources.len(), 4);
        ctrl.remove_container_source(3);
        assert_eq!(ctrl.sound_form.container_sources.len(), 3);

        ctrl.sound_form.container_volume_min = "0.75".to_string();
        ctrl.sound_form.container_volume_max = "1.0".to_string();
        ctrl.sound_form.container_pitch_min = "0.9".to_string();
        ctrl.sound_form.container_pitch_max = "1.1".to_string();
        ctrl.sound_form.pitch_var = "0.05".to_string();
        ctrl.sound_form.volume_var = "0.1".to_string();
        ctrl.sound_form.random_offset = "0.02".to_string();
        ctrl.pick_sound_tail("tail_whoosh");
        ctrl.sound_form.ducking_enabled = true;
        ctrl.append_sound_ducking_bus("music [SC]");
        ctrl.sound_form.ducking_intensity = "0.5".to_string();
        ctrl.save_sound();
        assert!(
            !ctrl.status_is_error,
            "container save: {}",
            ctrl.status_banner
        );

        // Edit saved Container to set optional bus and mode = random_no_repeat
        ctrl.select_sound("footsteps_rnd");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
        assert_eq!(ctrl.sound_form.container_sources.len(), 3);
        ctrl.pick_sound_bus_id("sfx");
        ctrl.sound_form.container_mode_index = CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX;
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);

        // Create Layered sound via UI draft workflow (required bus + bank, multi-layer, reorder, edit, ducking)
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
        assert!(
            !ctrl
                .sound_bank_id_picker()
                .options
                .contains(&PICKER_NONE_LABEL.to_string())
        );

        // Layered layer src picker must only list Leaf sounds (exclude footsteps_rnd container).
        let layer_opts = ctrl.layered_layer_src_picker().options;
        assert!(layer_opts.contains(&"step_a".to_string()));
        assert!(!layer_opts.contains(&"footsteps_rnd".to_string()));

        // Container source picker lists all sounds (including footsteps_rnd for nested composites).
        let container_opts = ctrl.container_source_id_picker().options;
        assert!(container_opts.contains(&"footsteps_rnd".to_string()));

        ctrl.sound_form.id = "impact_layered".to_string();
        ctrl.pick_sound_bus_id("sfx");
        ctrl.pick_sound_bank_id("core");

        ctrl.pick_layered_layer_src("step_a");
        ctrl.sound_form.layered_delay_draft = "0".to_string();
        ctrl.sound_form.layered_volume_draft = "1.0".to_string();
        ctrl.sound_form.layered_rate_draft = "1.0".to_string();
        ctrl.commit_layered_layer();
        assert!(!ctrl.status_is_error);

        ctrl.pick_layered_layer_src("step_b");
        ctrl.sound_form.layered_delay_draft = "35".to_string();
        ctrl.sound_form.layered_volume_draft = "0.85".to_string();
        ctrl.sound_form.layered_rate_draft = "0.95".to_string();
        ctrl.commit_layered_layer();
        assert!(!ctrl.status_is_error);

        ctrl.select_layered_layer(1);
        ctrl.sound_form.layered_volume_draft = "1.0".to_string();
        ctrl.commit_layered_layer();
        assert!(!ctrl.status_is_error);

        ctrl.move_layered_layer_up(1);
        assert_eq!(ctrl.sound_form.layered_layers[0].src, "step_b");
        ctrl.move_layered_layer_down(0);
        assert_eq!(ctrl.sound_form.layered_layers[0].src, "step_a");

        ctrl.sound_form.ducking_enabled = true;
        ctrl.append_sound_ducking_bus("music [SC]");
        ctrl.sound_form.ducking_intensity = "0.6".to_string();
        ctrl.save_sound();
        assert!(
            !ctrl.status_is_error,
            "layered save: {}",
            ctrl.status_banner
        );

        // Both Container and Layered appear immediately in Event Target Sound picker.
        ctrl.start_new_event();
        let evt_targets = ctrl.event_target_picker().options;
        assert!(evt_targets.contains(&"footsteps_rnd".to_string()));
        assert!(evt_targets.contains(&"impact_layered".to_string()));

        ctrl.event_form.id = "play_footsteps".to_string();
        ctrl.pick_event_target("footsteps_rnd");
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error);

        ctrl.start_new_event();
        ctrl.event_form.id = "play_impact".to_string();
        ctrl.pick_event_target("impact_layered");
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error);

        // Save .studio.json, reopen from disk, and verify all Container + Layered fields survived round-trip.
        ctrl.save_project();
        assert!(!ctrl.status_is_error);
        ctrl.new_project();
        assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert!(!ctrl.status_is_error);

        ctrl.select_sound("footsteps_rnd");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
        assert_eq!(ctrl.sound_form.bus_id, "sfx");
        assert_eq!(
            ctrl.sound_form.container_mode_index,
            CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX
        );
        assert_eq!(ctrl.sound_form.container_sources.len(), 3);
        assert_eq!(ctrl.sound_form.container_volume_min, "0.75");
        assert_eq!(ctrl.sound_form.container_volume_max, "1");
        assert_eq!(ctrl.sound_form.container_pitch_min, "0.9");
        assert_eq!(ctrl.sound_form.container_pitch_max, "1.1");
        assert_eq!(ctrl.sound_form.tail, "tail_whoosh");
        assert!(ctrl.sound_form.ducking_enabled);
        assert_eq!(ctrl.sound_form.ducking_targets, "music");

        ctrl.select_sound("impact_layered");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
        assert_eq!(ctrl.sound_form.bus_id, "sfx");
        assert_eq!(ctrl.sound_form.bank_id, "core");
        assert_eq!(ctrl.sound_form.layered_layers.len(), 2);
        assert_eq!(ctrl.sound_form.layered_layers[1].delay, 35.0);
        assert_eq!(ctrl.sound_form.layered_layers[1].rate, 0.95);
        assert!(ctrl.sound_form.ducking_enabled);

        // Export across all 3 packaging modes cleanly.
        for (idx, mode_tag, expected_file) in [
            (0, "combined", "scenegrid.config.json"),
            (1, "split", "sound-map.json"),
            (2, "ts", "index.ts"),
        ] {
            let out_dir = root.join(format!("export_{mode_tag}"));
            ctrl.packaging_mode_index = idx;
            ctrl.export_output_dir_input = out_dir.to_string_lossy().into_owned();
            ctrl.export_package();
            assert!(
                !ctrl.status_is_error,
                "export {mode_tag} failed: {} (diagnostics: {:?})",
                ctrl.status_banner, ctrl.diagnostics
            );
            assert!(out_dir.join(expected_file).is_file());
        }

        // Split/Combined JSON must not place Container or Layered into manifest.
        let split_manifest =
            fs::read_to_string(root.join("export_split/sound-manifest.json")).unwrap();
        assert!(!split_manifest.contains("\"footsteps_rnd\""));
        assert!(!split_manifest.contains("\"impact_layered\""));
        assert!(split_manifest.contains("\"step_a\""));

        let split_sound_map = fs::read_to_string(root.join("export_split/sound-map.json")).unwrap();
        assert!(split_sound_map.contains("\"footsteps_rnd\""));
        assert!(split_sound_map.contains("\"isContainer\": true"));
        assert!(split_sound_map.contains("\"impact_layered\""));
        assert!(split_sound_map.contains("\"isLayered\": true"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_composite_safe_rename_updates_all_refs_and_undoes_atomically() {
        use studio_core::operations::{
            ContainerMode, ContainerSoundUpsertInput, ContainerSourceItem, LayerConfig,
            LayeredSoundUpsertInput,
        };

        let mut ctrl = DesktopController::new();
        for id in ["step_a", "step_b"] {
            ctrl.core
                .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                    id: id.to_string(),
                    bus_id: "master".to_string(),
                    asset_stem: None,
                    source_path: None,
                    bank_id: Some("core".to_string()),
                    manifest_priority_high: false,
                    is_loop: false,
                    pitch_var: None,
                    volume_var: None,
                    random_offset: None,
                    voice_priority: None,
                    voice_virtualization: None,
                    chunk_is_looping: false,
                    ducking: None,
                    tail: None,
                    spatial: None,
                    has_panner: None,
                })
                .unwrap();
        }
        ctrl.core
            .upsert_container_sound_from_input(ContainerSoundUpsertInput {
                id: "footsteps".to_string(),
                bus_id: None,
                mode: ContainerMode::Random,
                sources: vec![
                    ContainerSourceItem::SoundId("step_a".to_string()),
                    ContainerSourceItem::Weighted {
                        id: "step_b".to_string(),
                        weight: 2.0,
                    },
                ],
                volume_range: None,
                pitch_range: None,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.core
            .upsert_layered_sound_from_input(LayeredSoundUpsertInput {
                id: "impact".to_string(),
                bus_id: "master".to_string(),
                bank_id: Some("core".to_string()),
                layers: vec![LayerConfig::new("step_a", 0.0, 1.0, 1.0)],
                ducking: None,
            })
            .unwrap();
        ctrl.core
            .upsert_event_action(EventActionInput {
                event_id: "evt_step".to_string(),
                action_type: "play".to_string(),
                target: "footsteps".to_string(),
                ..EventActionInput::default()
            })
            .unwrap();
        ctrl.core
            .upsert_event_action(EventActionInput {
                event_id: "evt_impact".to_string(),
                action_type: "play".to_string(),
                target: "impact".to_string(),
                ..EventActionInput::default()
            })
            .unwrap();
        ctrl.refresh_snapshot("Seeded composite refs.", false);

        // 1. Rename referenced Leaf sound -> updates Container sources, Layered layers, and Bank.
        ctrl.select_sound("step_a");
        ctrl.rename_selected_sound("step_alpha");
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.sound_form.id, "step_alpha");
        assert!(
            ctrl.layered_layer_src_picker()
                .options
                .contains(&"step_alpha".to_string())
        );

        ctrl.select_sound("footsteps");
        assert_eq!(
            ctrl.sound_form.container_sources[0].sound_id(),
            "step_alpha"
        );
        ctrl.select_sound("impact");
        assert_eq!(ctrl.sound_form.layered_layers[0].src, "step_alpha");

        // Single undo restores all references back to step_a.
        ctrl.undo();
        assert!(!ctrl.status_is_error);
        ctrl.select_sound("footsteps");
        assert_eq!(ctrl.sound_form.container_sources[0].sound_id(), "step_a");
        ctrl.select_sound("impact");
        assert_eq!(ctrl.sound_form.layered_layers[0].src, "step_a");

        // 2. Rename Container sound -> updates event target and follows selection, rolls back in 1 undo.
        ctrl.select_sound("footsteps");
        ctrl.rename_selected_sound("footsteps_v2");
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.sound_form.id, "footsteps_v2");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
        assert!(
            ctrl.container_source_id_picker()
                .options
                .contains(&"footsteps_v2".to_string())
        );
        assert_eq!(
            ctrl.snapshot
                .events
                .iter()
                .find(|e| e.id == "evt_step")
                .unwrap()
                .actions[0]
                .target,
            "footsteps_v2"
        );
        ctrl.undo();
        assert_eq!(ctrl.sound_form.id, "footsteps");
        assert_eq!(
            ctrl.snapshot
                .events
                .iter()
                .find(|e| e.id == "evt_step")
                .unwrap()
                .actions[0]
                .target,
            "footsteps"
        );

        // 3. Rename Layered sound -> updates bank membership and event target, rolls back in 1 undo.
        ctrl.select_sound("impact");
        ctrl.rename_selected_sound("impact_v2");
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.sound_form.id, "impact_v2");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
        assert!(
            ctrl.snapshot
                .banks
                .iter()
                .find(|b| b.id == "core")
                .unwrap()
                .sounds
                .contains(&"impact_v2".to_string())
        );
        assert_eq!(
            ctrl.snapshot
                .events
                .iter()
                .find(|e| e.id == "evt_impact")
                .unwrap()
                .actions[0]
                .target,
            "impact_v2"
        );
        ctrl.undo();
        assert_eq!(ctrl.sound_form.id, "impact");
        assert!(
            ctrl.snapshot
                .banks
                .iter()
                .find(|b| b.id == "core")
                .unwrap()
                .sounds
                .contains(&"impact".to_string())
        );
    }

    #[test]
    fn desktop_controller_rejects_malformed_composite_numeric_inputs_without_mutating() {
        let mut ctrl = DesktopController::new();
        ctrl.core
            .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                id: "leaf_one".to_string(),
                bus_id: "master".to_string(),
                asset_stem: None,
                source_path: None,
                bank_id: Some("core".to_string()),
                manifest_priority_high: false,
                is_loop: false,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                voice_priority: None,
                voice_virtualization: None,
                chunk_is_looping: false,
                ducking: None,
                tail: None,
                spatial: None,
                has_panner: None,
            })
            .unwrap();
        ctrl.refresh_snapshot("Seeded leaf.", false);
        let rev_before = ctrl.history_state().current_revision;
        let sounds_before = ctrl.snapshot.sounds.clone();

        // Malformed source weight strings & non-positive weights
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
        ctrl.sound_form.id = "bad_container".to_string();
        for bad_weight in ["abc", "NaN", "0", "-1.5"] {
            ctrl.pick_container_source_id("leaf_one");
            ctrl.sound_form.container_source_weight_draft = bad_weight.to_string();
            ctrl.commit_container_source();
            assert!(ctrl.status_is_error, "expected weight '{bad_weight}' error");
            assert!(ctrl.sound_form.container_sources.is_empty());
        }

        // Valid source added, now test malformed volume/pitch ranges and ducking intensity on save_sound
        ctrl.sound_form.container_source_weight_draft.clear();
        ctrl.commit_container_source();
        assert_eq!(ctrl.sound_form.container_sources.len(), 1);

        // Half-filled volume range
        ctrl.sound_form.container_volume_min = "0.5".to_string();
        ctrl.sound_form.container_volume_max.clear();
        ctrl.save_sound();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.history_state().current_revision, rev_before);

        // Malformed pitch range
        ctrl.sound_form.container_volume_min.clear();
        ctrl.sound_form.container_pitch_min = "bad".to_string();
        ctrl.sound_form.container_pitch_max = "1.2".to_string();
        ctrl.save_sound();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.history_state().current_revision, rev_before);

        // Malformed ducking intensity
        ctrl.sound_form.container_pitch_min.clear();
        ctrl.sound_form.container_pitch_max.clear();
        ctrl.sound_form.ducking_enabled = true;
        ctrl.sound_form.ducking_intensity = "not_a_float".to_string();
        ctrl.save_sound();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.history_state().current_revision, rev_before);

        // Malformed Layered delay / volume / rate inputs
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
        ctrl.sound_form.id = "bad_layered".to_string();
        ctrl.pick_layered_layer_src("leaf_one");

        ctrl.sound_form.layered_delay_draft = "nope".to_string();
        ctrl.commit_layered_layer();
        assert!(ctrl.status_is_error);
        assert!(ctrl.sound_form.layered_layers.is_empty());

        ctrl.sound_form.layered_delay_draft = "0".to_string();
        ctrl.sound_form.layered_volume_draft = "inf".to_string();
        ctrl.commit_layered_layer();
        assert!(ctrl.status_is_error);
        assert!(ctrl.sound_form.layered_layers.is_empty());

        ctrl.sound_form.layered_volume_draft = "1.0".to_string();
        ctrl.sound_form.layered_rate_draft = "fast".to_string();
        ctrl.commit_layered_layer();
        assert!(ctrl.status_is_error);
        assert!(ctrl.sound_form.layered_layers.is_empty());

        ctrl.sound_form.layered_rate_draft = "1.0".to_string();
        ctrl.sound_form.ducking_enabled = true;
        ctrl.sound_form.ducking_intensity = "bad_duck".to_string();
        ctrl.save_sound();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.history_state().current_revision, rev_before);
        assert_eq!(ctrl.snapshot.sounds, sounds_before);
    }

    #[test]
    fn desktop_controller_composite_diagnostics_and_navigate_to_diagnostic_open_exact_editors() {
        let mut ctrl = DesktopController::new();
        ctrl.core
            .upsert_bus_from_input(BusUpsertInput {
                id: "master".to_string(),
                gain: 1.0,
                send_target: None,
                send_gain: None,
                filter: None,
                sidechain: None,
            })
            .unwrap();
        ctrl.core
            .upsert_bus_from_input(BusUpsertInput {
                id: "music".to_string(),
                gain: 1.0,
                send_target: Some("master".to_string()),
                send_gain: Some(1.0),
                filter: None,
                sidechain: Some(BusSidechainConfig { enabled: true }),
            })
            .unwrap();
        ctrl.core
            .upsert_bus_from_input(BusUpsertInput {
                id: "silent_sfx".to_string(),
                gain: 1.0,
                send_target: Some("master".to_string()),
                send_gain: Some(1.0),
                filter: None,
                sidechain: None,
            })
            .unwrap();
        ctrl.core
            .upsert_snapshot_bus_override(SnapshotBusOverrideInput {
                snapshot_id: "muted_snap".to_string(),
                bus_id: "silent_sfx".to_string(),
                gain: 0.0,
                filter: SnapshotFilterOverride::Inherit,
                sends: BTreeMap::new(),
            })
            .unwrap();
        ctrl.core
            .upsert_bank_from_input(BankUpsertInput {
                id: "bank_b".to_string(),
                sounds: vec![],
            })
            .unwrap();
        for (id, bank) in [("leaf_a", "core"), ("leaf_b", "bank_b")] {
            ctrl.core
                .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                    id: id.to_string(),
                    bus_id: "master".to_string(),
                    asset_stem: None,
                    source_path: None,
                    bank_id: Some(bank.to_string()),
                    manifest_priority_high: false,
                    is_loop: false,
                    pitch_var: None,
                    volume_var: None,
                    random_offset: None,
                    voice_priority: None,
                    voice_virtualization: None,
                    chunk_is_looping: false,
                    ducking: None,
                    tail: None,
                    spatial: None,
                    has_panner: None,
                })
                .unwrap();
        }
        ctrl.refresh_snapshot("Seeded.", false);

        // 1. Empty Container + Empty Layered -> live error diagnostics
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
        ctrl.sound_form.id = "empty_cnt".to_string();
        ctrl.save_sound();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "empty_cnt" && d.code == "empty_container_sources")
        );

        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
        ctrl.sound_form.id = "empty_lyr".to_string();
        ctrl.sound_form.bus_id = "master".to_string();
        ctrl.sound_form.bank_id.clear();
        ctrl.save_sound();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "empty_lyr" && d.code == "empty_layered_layers")
        );
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "empty_lyr" && d.code == "sound_missing_from_banks")
        );

        // 2. Container cycle error + Quirks (random_no_repeat with 2 sources, cross-bank children, ghost ducking)
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
        ctrl.sound_form.id = "cycle_cnt".to_string();
        ctrl.pick_container_source_id("cycle_cnt");
        ctrl.commit_container_source();
        ctrl.save_sound();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "cycle_cnt" && d.code == "cyclic_sound_reference")
        );

        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
        ctrl.sound_form.id = "quirky_cnt".to_string();
        ctrl.pick_sound_bus_id("silent_sfx");
        ctrl.sound_form.container_mode_index = CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX;
        ctrl.pick_container_source_id("leaf_a");
        ctrl.commit_container_source();
        ctrl.pick_container_source_id("leaf_b");
        ctrl.commit_container_source();
        ctrl.sound_form.ducking_enabled = true;
        ctrl.append_sound_ducking_bus("music [SC]");
        ctrl.save_sound();
        assert!(ctrl.diagnostics.iter().any(|d| d.entity_id == "quirky_cnt"
            && d.code == "container_random_no_repeat_two_sources_quirk"));
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "quirky_cnt" && d.code == "container_cross_bank_children")
        );
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "quirky_cnt" && d.code == "ghost_ducking_risk")
        );

        // 3. Layered unused volume quirk + missing/non-leaf layer ref preservation
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
        ctrl.sound_form.id = "quirky_lyr".to_string();
        ctrl.pick_sound_bus_id("master");
        ctrl.pick_sound_bank_id("core");
        ctrl.pick_layered_layer_src("leaf_a");
        ctrl.sound_form.layered_volume_draft = "0.6".to_string();
        ctrl.commit_layered_layer();
        ctrl.save_sound();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "quirky_lyr" && d.code == "layered_unused_volume_quirk")
        );

        // Loading a Layered sound whose layer.src is a non-leaf sound preserves "(missing) <id>" in picker.
        ctrl.core
            .upsert_layered_sound_from_input(LayeredSoundUpsertInput {
                id: "broken_lyr".to_string(),
                bus_id: "master".to_string(),
                bank_id: Some("core".to_string()),
                layers: vec![LayerConfig::new("quirky_cnt", 0.0, 1.0, 1.0)],
                ducking: None,
            })
            .unwrap();
        ctrl.refresh_snapshot("Added broken layered.", false);
        ctrl.select_sound("broken_lyr");
        ctrl.select_layered_layer(0);
        let picker = ctrl.layered_layer_src_picker();
        assert!(picker.is_missing);
        assert_eq!(picker.options[0], "(missing) quirky_cnt");

        // 4. navigate_to_diagnostic opens exact Container & Layered editors and clears hiding filters.
        let cnt_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_id == "quirky_cnt")
            .unwrap();
        ctrl.select_tab(TAB_BUSES);
        ctrl.set_sound_filter("definitely_no_match");
        ctrl.set_explorer_filter("definitely_no_match");
        ctrl.navigate_to_diagnostic(cnt_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.sound_form.id, "quirky_cnt");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
        assert!(ctrl.sound_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());

        let lyr_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_id == "quirky_lyr")
            .unwrap();
        ctrl.select_tab(TAB_EVENTS);
        ctrl.set_sound_filter("definitely_no_match");
        ctrl.set_explorer_filter("definitely_no_match");
        ctrl.navigate_to_diagnostic(lyr_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.sound_form.id, "quirky_lyr");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
        assert!(ctrl.sound_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());
    }

    #[test]
    fn desktop_controller_formats_switch_scatterer_and_guards_save_before_m6_2b() {
        use studio_core::operations::{ScattererSoundUpsertInput, SwitchSoundUpsertInput};

        let mut ctrl = DesktopController::new();
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.9".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        ctrl.sound_form = SoundFormState {
            id: "kick".to_string(),
            bus_id: "sfx".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.core
            .upsert_switch_sound_from_input(SwitchSoundUpsertInput {
                id: "footstep_sw".to_string(),
                bus_id: Some("sfx".to_string()),
                switch_group: "surface".to_string(),
                switches: BTreeMap::from([("0".to_string(), "kick".to_string())]),
                default_switch: None,
                hysteresis: Some(0.1),
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.core
            .upsert_switch_sound_from_input(SwitchSoundUpsertInput {
                id: "inherit_sw".to_string(),
                bus_id: None,
                switch_group: "weather".to_string(),
                switches: BTreeMap::from([("0".to_string(), "kick".to_string())]),
                default_switch: None,
                hysteresis: None,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.core
            .upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
                id: "birds_sct".to_string(),
                sources: vec![ContainerSourceItem::SoundId("kick".to_string())],
                spawn_rate: [200.0, 600.0],
                scatter_distance: Some([2.0, 8.0]),
                max_polyphony: Some(4),
                sync: None,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.refresh_snapshot("Loaded Switch and Scatterer.", false);

        let sw_view = ctrl
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == "footstep_sw")
            .unwrap();
        assert_eq!(format_sound_bus_display(sw_view), "sfx");
        assert_eq!(format_sound_stem_display(sw_view), "[Switch: surface]");
        assert_eq!(format_sound_explorer_subtitle(sw_view), "switch · sfx");
        assert_eq!(format_sound_m3_summary(sw_view), "Switch (surface, 1 case)");

        let inherit_sw_view = ctrl
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == "inherit_sw")
            .unwrap();
        assert_eq!(format_sound_bus_display(inherit_sw_view), "(inherit child)");
        assert_eq!(format_sound_explorer_subtitle(inherit_sw_view), "switch");

        let sct_view = ctrl
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == "birds_sct")
            .unwrap();
        assert_eq!(format_sound_bus_display(sct_view), "(inherit child)");
        assert_eq!(format_sound_stem_display(sct_view), "[Scatterer: 1]");
        assert_eq!(format_sound_explorer_subtitle(sct_view), "scatterer");
        assert_eq!(
            format_sound_m3_summary(sct_view),
            "Scatterer (1 source, 200-600ms)"
        );

        let channels = ctrl.mixer_channels();
        let sfx_channel = channels.iter().find(|c| c.bus_id == "sfx").unwrap();
        // kick (leaf) + footstep_sw (routed switch) = 2; inherit_sw and birds_sct not counted.
        assert_eq!(sfx_channel.sound_count, 2);
        let master_channel = channels.iter().find(|c| c.bus_id == "master").unwrap();
        assert_eq!(master_channel.sound_count, 0);

        // Switch and Scatterer open editable with kind locking in M6.2b.
        ctrl.select_sound("footstep_sw");
        assert!(ctrl.selected_deferred_sound_notice().is_empty());
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
        ctrl.set_sound_kind_index(SOUND_KIND_LEAF_INDEX);
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
        ctrl.sound_form.switch_hysteresis = "0.25".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);
        assert_eq!(
            ctrl.core.project().unwrap().sounds["footstep_sw"]
                .switch
                .as_ref()
                .unwrap()
                .hysteresis,
            Some(0.25)
        );

        ctrl.select_sound("birds_sct");
        assert!(ctrl.selected_deferred_sound_notice().is_empty());
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
        ctrl.set_sound_kind_index(SOUND_KIND_LEAF_INDEX);
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
        ctrl.sound_form.scatterer_max_polyphony = "6".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);
        assert_eq!(
            ctrl.core.project().unwrap().sounds["birds_sct"]
                .scatterer
                .as_ref()
                .unwrap()
                .max_polyphony,
            Some(6)
        );
    }

    #[test]
    fn desktop_controller_switch_and_scatterer_authoring_round_trips_and_exports_three_modes() {
        let root = temp_dir("switch-scatterer-roundtrip");
        let grass_wav = root.join("wav/foot_grass.wav");
        let stone_wav = root.join("wav/foot_stone.wav");
        let bird_a_wav = root.join("wav/bird_a.wav");
        let bird_b_wav = root.join("wav/bird_b.wav");
        let tail_wav = root.join("wav/tail_whoosh.wav");
        fs::create_dir_all(grass_wav.parent().unwrap()).unwrap();
        for wav in [&grass_wav, &stone_wav, &bird_a_wav, &bird_b_wav, &tail_wav] {
            fs::write(wav, make_test_wav(1, 48_000, 16, 4800)).unwrap();
        }
        let proj_path = root.join("switch_scatterer_roundtrip.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.project_name_input = "Switch Scatterer Roundtrip".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

        // Buses (master + sfx + music [SC])
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.9".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "music".to_string(),
            gain: "0.8".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            sidechain_enabled: true,
            ..BusFormState::default()
        };
        ctrl.save_bus();

        for (id, wav) in [
            ("foot_grass", &grass_wav),
            ("foot_stone", &stone_wav),
            ("bird_a", &bird_a_wav),
            ("bird_b", &bird_b_wav),
            ("tail_whoosh", &tail_wav),
        ] {
            ctrl.start_new_sound();
            ctrl.sound_form.id = id.to_string();
            ctrl.sound_form.bus_id = "sfx".to_string();
            ctrl.sound_form.bank_id = "core".to_string();
            ctrl.sound_form.source_path = wav.to_string_lossy().into_owned();
            ctrl.save_sound();
            assert!(
                !ctrl.status_is_error,
                "failed creating {id}: {}",
                ctrl.status_banner
            );
        }

        // Create Switch sound: add entries, edit & rename key, remove extra entry, optional bus + default + hysteresis.
        ctrl.start_new_sound();
        let dirty_before_sw = ctrl.has_unsaved_changes;
        ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
        assert!(ctrl.sound_form.bus_id.is_empty());
        assert_eq!(ctrl.has_unsaved_changes, dirty_before_sw);

        ctrl.sound_form.id = "surface_sw".to_string();
        ctrl.pick_sound_bus_id("sfx");
        ctrl.sound_form.switch_group = "surface".to_string();
        ctrl.sound_form.switch_hysteresis = "0.2".to_string();
        ctrl.pick_switch_default("foot_grass");

        ctrl.sound_form.switch_entry_key_draft = "0".to_string();
        ctrl.pick_switch_entry_target("foot_grass");
        ctrl.commit_switch_entry();
        assert!(!ctrl.status_is_error);

        ctrl.sound_form.switch_entry_key_draft = "temp".to_string();
        ctrl.pick_switch_entry_target("foot_stone");
        ctrl.commit_switch_entry();
        assert!(!ctrl.status_is_error);

        ctrl.sound_form.switch_entry_key_draft = "extra".to_string();
        ctrl.pick_switch_entry_target("tail_whoosh");
        ctrl.commit_switch_entry();
        ctrl.remove_switch_entry("extra");

        // Edit and rename key 'temp' -> '1'
        ctrl.select_switch_entry("temp");
        assert_eq!(
            ctrl.sound_form.switch_selected_entry_key.as_deref(),
            Some("temp")
        );
        ctrl.sound_form.switch_entry_key_draft = "1".to_string();
        ctrl.commit_switch_entry();
        assert!(!ctrl.status_is_error);
        assert!(ctrl.sound_form.switch_selected_entry_key.is_none());

        ctrl.sound_form.pitch_var = "0.05".to_string();
        ctrl.sound_form.ducking_enabled = true;
        ctrl.append_sound_ducking_bus("music [SC]");
        ctrl.sound_form.ducking_intensity = "0.4".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.active_sound_id(), Some("surface_sw"));

        // Create Scatterer sound: default spawn rate "500"/"2000" without dirtying when starting new.
        ctrl.start_new_sound();
        let dirty_before = ctrl.has_unsaved_changes;
        ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
        assert_eq!(ctrl.sound_form.scatterer_spawn_min, "500");
        assert_eq!(ctrl.sound_form.scatterer_spawn_max, "2000");
        assert!(ctrl.sound_form.bus_id.is_empty());
        assert_eq!(ctrl.has_unsaved_changes, dirty_before);

        ctrl.sound_form.id = "forest_sct".to_string();
        ctrl.sound_form.scatterer_spawn_min = "300".to_string();
        ctrl.sound_form.scatterer_spawn_max = "900".to_string();
        ctrl.sound_form.scatterer_dist_min = "2.5".to_string();
        ctrl.sound_form.scatterer_dist_max = "12".to_string();
        ctrl.sound_form.scatterer_max_polyphony = "5".to_string();
        ctrl.pick_sound_tail("tail_whoosh");

        ctrl.pick_scatterer_source_id("bird_a");
        ctrl.commit_scatterer_source();
        ctrl.pick_scatterer_source_id("bird_b");
        ctrl.sound_form.scatterer_source_weight_draft = "1.5".to_string();
        ctrl.commit_scatterer_source();
        ctrl.pick_scatterer_source_id("tail_whoosh");
        ctrl.commit_scatterer_source();
        ctrl.remove_scatterer_source(2);

        // Edit source #2 weight -> 2.5 and move up to #1, then back down to #2
        ctrl.select_scatterer_source(1);
        ctrl.sound_form.scatterer_source_weight_draft = "2.5".to_string();
        ctrl.commit_scatterer_source();
        ctrl.move_scatterer_source_up(1);
        assert_eq!(ctrl.sound_form.scatterer_sources[0].sound_id(), "bird_b");
        ctrl.move_scatterer_source_down(0);
        assert_eq!(ctrl.sound_form.scatterer_sources[0].sound_id(), "bird_a");
        assert_eq!(ctrl.sound_form.scatterer_sources[1].sound_id(), "bird_b");

        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.active_sound_id(), Some("forest_sct"));

        // Verify Visual Mixer counts routed Switch (5 leaves + 1 routed Switch = 6; Scatterer not counted).
        let sfx_ch = ctrl
            .mixer_channels()
            .into_iter()
            .find(|c| c.bus_id == "sfx")
            .unwrap();
        assert_eq!(sfx_ch.sound_count, 6);

        // Both Switch & Scatterer appear in Events Target Sound ID picker.
        ctrl.start_new_event();
        let target_opts = ctrl.event_target_picker().options;
        assert!(target_opts.contains(&"surface_sw".to_string()));
        assert!(target_opts.contains(&"forest_sct".to_string()));

        // Wire play events for export verification.
        ctrl.event_form.id = "play_surface".to_string();
        ctrl.pick_event_target("surface_sw");
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error);

        ctrl.start_new_event();
        ctrl.event_form.id = "play_forest".to_string();
        ctrl.pick_event_target("forest_sct");
        ctrl.event_form.allow_tail = true;
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error);

        ctrl.save_project();
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);

        // Reopen `.studio.json` and confirm Switch & Scatterer fields survived round-trip.
        assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        ctrl.select_sound("surface_sw");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
        assert_eq!(ctrl.sound_form.bus_id, "sfx");
        assert_eq!(ctrl.sound_form.switch_group, "surface");
        assert_eq!(ctrl.sound_form.switch_hysteresis, "0.2");
        assert_eq!(ctrl.sound_form.switch_default, "foot_grass");
        assert_eq!(
            ctrl.sound_form.switch_entries,
            BTreeMap::from([
                ("0".to_string(), "foot_grass".to_string()),
                ("1".to_string(), "foot_stone".to_string()),
            ])
        );
        assert_eq!(ctrl.sound_form.pitch_var, "0.05");
        assert!(ctrl.sound_form.ducking_enabled);

        ctrl.select_sound("forest_sct");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
        assert!(ctrl.sound_form.bus_id.is_empty());
        assert_eq!(ctrl.sound_form.scatterer_spawn_min, "300");
        assert_eq!(ctrl.sound_form.scatterer_spawn_max, "900");
        assert_eq!(ctrl.sound_form.scatterer_dist_min, "2.5");
        assert_eq!(ctrl.sound_form.scatterer_dist_max, "12");
        assert_eq!(ctrl.sound_form.scatterer_max_polyphony, "5");
        assert_eq!(ctrl.sound_form.tail, "tail_whoosh");
        assert_eq!(
            ctrl.sound_form.scatterer_sources,
            vec![
                ContainerSourceItem::SoundId("bird_a".to_string()),
                ContainerSourceItem::Weighted {
                    id: "bird_b".to_string(),
                    weight: 2.5,
                },
            ]
        );

        // Export in all 3 modes.
        for (mode_idx, sub_dir, sentinel) in [
            (0, "out_combined", "scenegrid.config.json"),
            (1, "out_split", "sound-map.json"),
            (2, "out_ts", "index.ts"),
        ] {
            let out_dir = root.join(sub_dir);
            ctrl.packaging_mode_index = mode_idx;
            ctrl.export_output_dir_input = out_dir.to_string_lossy().into_owned();
            ctrl.apply_export_settings();
            ctrl.export_package();
            assert!(
                !ctrl.status_is_error,
                "export {sub_dir} failed: {}",
                ctrl.status_banner
            );
            assert!(out_dir.join(sentinel).is_file(), "missing {sentinel}");
        }

        let split_manifest =
            fs::read_to_string(root.join("out_split/sound-manifest.json")).unwrap();
        assert!(!split_manifest.contains("\"surface_sw\""));
        assert!(!split_manifest.contains("\"forest_sct\""));
        assert!(split_manifest.contains("\"bird_a\""));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_switch_and_scatterer_safe_rename_and_undo_redo() {
        let mut ctrl = DesktopController::new();
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bus_form = BusFormState {
            id: "sfx".to_string(),
            gain: "0.9".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();

        for id in ["step_a", "bird_a", "tail_leaf"] {
            ctrl.start_new_sound();
            ctrl.sound_form.id = id.to_string();
            ctrl.sound_form.bus_id = "sfx".to_string();
            ctrl.sound_form.bank_id = "core".to_string();
            ctrl.save_sound();
        }

        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
        ctrl.sound_form.id = "surface_sw".to_string();
        ctrl.pick_sound_bus_id("sfx");
        ctrl.sound_form.switch_group = "surface".to_string();
        ctrl.pick_switch_default("step_a");
        ctrl.sound_form.switch_entry_key_draft = "0".to_string();
        ctrl.pick_switch_entry_target("step_a");
        ctrl.commit_switch_entry();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);

        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
        ctrl.sound_form.id = "birds_sct".to_string();
        ctrl.pick_scatterer_source_id("bird_a");
        ctrl.commit_scatterer_source();
        ctrl.pick_sound_tail("tail_leaf");
        ctrl.save_sound();
        assert!(!ctrl.status_is_error);

        // 1. Rename referenced leaf 'step_a' -> 'step_grass': Switch entry + defaultSwitch update + undo/redo.
        ctrl.select_sound("step_a");
        ctrl.rename_selected_sound("step_grass");
        assert!(!ctrl.status_is_error);
        ctrl.select_sound("surface_sw");
        assert_eq!(ctrl.sound_form.switch_default, "step_grass");
        assert_eq!(
            ctrl.sound_form.switch_entries.get("0").map(String::as_str),
            Some("step_grass")
        );

        ctrl.undo();
        ctrl.select_sound("surface_sw");
        assert_eq!(ctrl.sound_form.switch_default, "step_a");
        assert_eq!(
            ctrl.sound_form.switch_entries.get("0").map(String::as_str),
            Some("step_a")
        );
        ctrl.redo();
        ctrl.select_sound("surface_sw");
        assert_eq!(ctrl.sound_form.switch_default, "step_grass");

        // 2. Rename Switch bus 'sfx' -> 'foley': Switch.bus_id updates + undo/redo.
        ctrl.select_bus("sfx");
        ctrl.rename_selected_bus("foley");
        assert!(!ctrl.status_is_error);
        ctrl.select_sound("surface_sw");
        assert_eq!(ctrl.sound_form.bus_id, "foley");
        ctrl.undo();
        ctrl.select_sound("surface_sw");
        assert_eq!(ctrl.sound_form.bus_id, "sfx");
        ctrl.redo();
        ctrl.select_sound("surface_sw");
        assert_eq!(ctrl.sound_form.bus_id, "foley");

        // 3. Rename Switch and Scatterer themselves and verify undo/redo restores IDs.
        ctrl.select_sound("surface_sw");
        ctrl.rename_selected_sound("ground_sw");
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.active_sound_id(), Some("ground_sw"));

        ctrl.select_sound("birds_sct");
        ctrl.rename_selected_sound("ambient_birds_sct");
        assert!(!ctrl.status_is_error);
        assert_eq!(ctrl.active_sound_id(), Some("ambient_birds_sct"));

        ctrl.undo();
        assert!(ctrl.snapshot.sounds.iter().any(|s| s.id == "birds_sct"));
        ctrl.undo();
        assert!(ctrl.snapshot.sounds.iter().any(|s| s.id == "surface_sw"));
        ctrl.redo();
        assert!(ctrl.snapshot.sounds.iter().any(|s| s.id == "ground_sw"));
        ctrl.redo();
        assert!(
            ctrl.snapshot
                .sounds
                .iter()
                .any(|s| s.id == "ambient_birds_sct")
        );
    }

    #[test]
    fn desktop_controller_switch_and_scatterer_malformed_inputs_reject_with_zero_mutation() {
        let mut ctrl = DesktopController::new();
        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.start_new_sound();
        ctrl.sound_form.id = "leaf_a".to_string();
        ctrl.sound_form.bus_id = "master".to_string();
        ctrl.sound_form.bank_id = "core".to_string();
        ctrl.save_sound();

        let rev_before = ctrl.history_state().current_revision;
        let sounds_before = ctrl.snapshot.sounds.clone();

        // Switch malformed entry & hysteresis checks.
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
        ctrl.sound_form.id = "bad_sw".to_string();
        ctrl.sound_form.switch_group = "surface".to_string();

        ctrl.sound_form.switch_entry_key_draft.clear();
        ctrl.pick_switch_entry_target("leaf_a");
        ctrl.commit_switch_entry();
        assert!(ctrl.status_is_error);
        assert!(ctrl.sound_form.switch_entries.is_empty());

        ctrl.sound_form.switch_entry_key_draft = "0".to_string();
        ctrl.sound_form.switch_entry_target_draft.clear();
        ctrl.commit_switch_entry();
        assert!(ctrl.status_is_error);
        assert!(ctrl.sound_form.switch_entries.is_empty());

        // Colliding key rename during edit is rejected.
        ctrl.sound_form.switch_entry_key_draft = "0".to_string();
        ctrl.pick_switch_entry_target("leaf_a");
        ctrl.commit_switch_entry();
        ctrl.sound_form.switch_entry_key_draft = "1".to_string();
        ctrl.pick_switch_entry_target("leaf_a");
        ctrl.commit_switch_entry();
        ctrl.select_switch_entry("0");
        ctrl.sound_form.switch_entry_key_draft = "1".to_string();
        ctrl.commit_switch_entry();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.sound_form.switch_entries.len(), 2);

        ctrl.sound_form.switch_hysteresis = "not_a_number".to_string();
        ctrl.save_sound();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.history_state().current_revision, rev_before);
        assert_eq!(ctrl.snapshot.sounds, sounds_before);

        // Scatterer malformed source weight, spawnRate, partial scatterDistance, and non-integer maxPolyphony.
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
        ctrl.sound_form.id = "bad_sct".to_string();

        ctrl.pick_scatterer_source_id("leaf_a");
        ctrl.sound_form.scatterer_source_weight_draft = "bad".to_string();
        ctrl.commit_scatterer_source();
        assert!(ctrl.status_is_error);
        assert!(ctrl.sound_form.scatterer_sources.is_empty());

        ctrl.sound_form.scatterer_source_weight_draft = "0".to_string();
        ctrl.commit_scatterer_source();
        assert!(ctrl.status_is_error);
        assert!(ctrl.sound_form.scatterer_sources.is_empty());

        ctrl.sound_form.scatterer_source_weight_draft.clear();
        ctrl.commit_scatterer_source();
        assert!(!ctrl.status_is_error);

        ctrl.sound_form.scatterer_spawn_min = "abc".to_string();
        ctrl.save_sound();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.history_state().current_revision, rev_before);

        ctrl.sound_form.scatterer_spawn_min = "500".to_string();
        ctrl.sound_form.scatterer_dist_min = "2.0".to_string();
        ctrl.sound_form.scatterer_dist_max.clear();
        ctrl.save_sound();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.history_state().current_revision, rev_before);

        ctrl.sound_form.scatterer_dist_min.clear();
        ctrl.sound_form.scatterer_max_polyphony = "2.5".to_string();
        ctrl.save_sound();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.history_state().current_revision, rev_before);
        assert_eq!(ctrl.snapshot.sounds, sounds_before);
    }

    #[test]
    fn desktop_controller_switch_and_scatterer_diagnostics_and_navigate_to_diagnostic() {
        let mut ctrl = DesktopController::new();
        ctrl.core
            .upsert_bus_from_input(BusUpsertInput {
                id: "master".to_string(),
                gain: 1.0,
                send_target: None,
                send_gain: None,
                filter: None,
                sidechain: None,
            })
            .unwrap();
        ctrl.core
            .upsert_bank_from_input(BankUpsertInput {
                id: "bank_b".to_string(),
                sounds: vec![],
            })
            .unwrap();
        for (id, bank) in [("leaf_a", "core"), ("leaf_b", "bank_b")] {
            ctrl.core
                .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                    id: id.to_string(),
                    bus_id: "master".to_string(),
                    asset_stem: None,
                    source_path: None,
                    bank_id: Some(bank.to_string()),
                    manifest_priority_high: false,
                    is_loop: false,
                    pitch_var: None,
                    volume_var: None,
                    random_offset: None,
                    voice_priority: None,
                    voice_virtualization: None,
                    chunk_is_looping: false,
                    ducking: None,
                    tail: None,
                    spatial: None,
                    has_panner: None,
                })
                .unwrap();
        }
        ctrl.refresh_snapshot("Seeded.", false);

        // 1. Switch errors + SwitchUnusedTailQuirk warning.
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
        ctrl.sound_form.id = "bad_sw".to_string();
        ctrl.sound_form.switch_group = "surface".to_string();
        ctrl.sound_form.switch_hysteresis = "-0.5".to_string();
        ctrl.pick_sound_tail("leaf_a");
        ctrl.save_sound();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "bad_sw" && d.code == "empty_switch_targets")
        );
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "bad_sw" && d.code == "invalid_switch_hysteresis")
        );
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "bad_sw" && d.code == "switch_unused_tail_quirk")
        );

        // 2. Cyclic Switch reference.
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
        ctrl.sound_form.id = "cycle_sw".to_string();
        ctrl.sound_form.switch_group = "surface".to_string();
        ctrl.sound_form.switch_entry_key_draft = "0".to_string();
        ctrl.pick_switch_entry_target("cycle_sw");
        ctrl.commit_switch_entry();
        ctrl.save_sound();
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "cycle_sw" && d.code == "cyclic_sound_reference")
        );

        // 3. Scatterer errors + warnings.
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
        ctrl.sound_form.id = "bad_sct".to_string();
        ctrl.pick_scatterer_source_id("leaf_a");
        ctrl.commit_scatterer_source();
        ctrl.pick_scatterer_source_id("leaf_b");
        ctrl.commit_scatterer_source();
        ctrl.sound_form.scatterer_spawn_min = "800".to_string();
        ctrl.sound_form.scatterer_spawn_max = "200".to_string();
        ctrl.sound_form.scatterer_max_polyphony = "0".to_string();
        ctrl.sound_form.pitch_var = "0.1".to_string();
        ctrl.sound_form.ducking_enabled = true;
        ctrl.append_sound_ducking_bus("master");
        ctrl.save_sound();

        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "bad_sct" && d.code == "invalid_scatterer_spawn_rate")
        );
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "bad_sct" && d.code == "invalid_scatterer_max_polyphony")
        );
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "bad_sct" && d.code == "scatterer_cross_bank_children")
        );
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "bad_sct" && d.code == "scatterer_unused_variation_quirk")
        );
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.entity_id == "bad_sct" && d.code == "scatterer_unused_ducking_quirk")
        );

        // 4. navigate_to_diagnostic opens populated Switch and Scatterer editors and clears hiding filters.
        let sw_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_id == "bad_sw")
            .unwrap();
        ctrl.select_tab(TAB_BUSES);
        ctrl.set_sound_filter("definitely_no_match");
        ctrl.set_explorer_filter("definitely_no_match");
        ctrl.navigate_to_diagnostic(sw_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.sound_form.id, "bad_sw");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
        assert_eq!(ctrl.sound_form.switch_group, "surface");
        assert!(ctrl.sound_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());

        let sct_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_id == "bad_sct")
            .unwrap();
        ctrl.select_tab(TAB_EVENTS);
        ctrl.set_sound_filter("definitely_no_match");
        ctrl.set_explorer_filter("definitely_no_match");
        ctrl.navigate_to_diagnostic(sct_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.sound_form.id, "bad_sct");
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
        assert_eq!(ctrl.sound_form.scatterer_sources.len(), 2);
        assert!(ctrl.sound_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());
    }

    #[test]
    fn desktop_controller_m7_1b_rtpc_editing_condition_loading_and_navigation() {
        use studio_core::operations::{
            ConditionOperator, EventActionCondition, EventActionInput, RtpcParamUpsertInput,
        };

        let mut ctrl = DesktopController::new();
        ctrl.core
            .add_bus("master", studio_core::scenegrid::model::BusConfig::new(1.0))
            .unwrap();
        ctrl.core
            .add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
                "hit", 0.5, 1, 48_000,
            ))
            .unwrap();
        ctrl.core
            .add_sound(
                "hit",
                studio_core::scenegrid::model::SoundConfig::leaf("master", "hit"),
            )
            .unwrap();
        ctrl.core
            .add_bank(
                "core",
                studio_core::scenegrid::model::BankConfig::new(vec!["hit".to_string()]),
            )
            .unwrap();
        ctrl.core
            .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
                id: "intensity".to_string(),
                default_value: Some(0.5),
                attack: Some(10.0),
                release: Some(25.0),
            })
            .unwrap();
        // Also insert an invalid RTPC param to exercise EntityType::RtpcParam diagnostic navigation.
        ctrl.core
            .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
                id: "bad_param".to_string(),
                default_value: Some(0.0),
                attack: Some(-5.0),
                release: None,
            })
            .unwrap();

        ctrl.core
            .append_event_action(EventActionInput {
                event_id: "cond_single".to_string(),
                action_type: "play".to_string(),
                target: "hit".to_string(),
                condition: Some(EventActionCondition::new(
                    "intensity",
                    ConditionOperator::Gte,
                    0.75,
                    Some(0.05),
                )),
                ..EventActionInput::default()
            })
            .unwrap();

        ctrl.core
            .append_event_action(EventActionInput {
                event_id: "cond_multi".to_string(),
                action_type: "play".to_string(),
                target: "hit".to_string(),
                condition: Some(EventActionCondition::new(
                    "intensity",
                    ConditionOperator::Gt,
                    0.2,
                    None,
                )),
                ..EventActionInput::default()
            })
            .unwrap();
        ctrl.core
            .append_event_action(EventActionInput {
                event_id: "cond_multi".to_string(),
                action_type: "set_rtpc".to_string(),
                param: Some("intensity".to_string()),
                value: Some(0.9),
                condition: Some(EventActionCondition::new(
                    "intensity",
                    ConditionOperator::Lt,
                    0.5,
                    None,
                )),
                ..EventActionInput::default()
            })
            .unwrap();

        ctrl.refresh_snapshot("Ready.", false);

        // 1. Summary formatting for set_rtpc and condition (with & without hysteresis).
        let single_evt = ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "cond_single")
            .unwrap();
        assert_eq!(
            format_event_action_summary(&single_evt.actions[0]),
            "play(hit) [if intensity >= 0.75 (hyst=0.05)]"
        );
        let multi_evt = ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "cond_multi")
            .unwrap();
        assert_eq!(
            format_event_action_summary(&multi_evt.actions[0]),
            "play(hit) [if intensity > 0.2]"
        );
        assert_eq!(
            format_event_action_summary(&multi_evt.actions[1]),
            "set_rtpc(intensity = 0.9) [if intensity < 0.5]"
        );

        // 2. Indexed edit loads condition into form and preserves it when left enabled.
        ctrl.select_event("cond_multi");
        ctrl.select_event_action(0);
        assert!(ctrl.event_form.condition_enabled);
        assert_eq!(ctrl.event_form.condition_param, "intensity");
        assert_eq!(
            ctrl.event_form.condition_operator_index,
            CONDITION_OP_GT_INDEX
        );
        assert_eq!(ctrl.event_form.condition_value, "0.2");
        assert_eq!(ctrl.event_form.condition_hysteresis, "");
        ctrl.event_form.action_index = EVENT_ACTION_STOP_INDEX;
        ctrl.event_form.allow_tail = true;
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        let multi_after = ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "cond_multi")
            .unwrap();
        assert_eq!(multi_after.actions[0].action_type, "stop");
        assert_eq!(
            multi_after.actions[0].condition,
            Some(EventActionCondition::new(
                "intensity",
                ConditionOperator::Gt,
                0.2,
                None
            ))
        );

        // 3. set_rtpc is now editable at index 11 with no deferred read-only notice.
        ctrl.select_event("cond_multi");
        ctrl.select_event_action(1);
        assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_SET_RTPC_INDEX);
        assert_eq!(ctrl.event_form.rtpc_param, "intensity");
        assert_eq!(ctrl.event_form.rtpc_value, "0.9");
        assert!(ctrl.selected_deferred_event_action_notice().is_empty());
        ctrl.event_form.rtpc_value = "0.65".to_string();
        ctrl.event_form.condition_enabled = false;
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        let multi_updated = ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "cond_multi")
            .unwrap();
        assert_eq!(multi_updated.actions[1].action_type, "set_rtpc");
        assert_eq!(multi_updated.actions[1].value, Some(0.65));
        assert_eq!(multi_updated.actions[1].condition, None);

        // 4. navigate_to_diagnostic jumps to TAB_RTPC, clears hiding filters, expands Explorer, and selects bad_param.
        ctrl.set_rtpc_filter("no-match");
        ctrl.set_explorer_filter("no-match");
        ctrl.set_explorer_section_expanded(TAB_RTPC, false);
        let rtpc_diag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.entity_type == "rtpc_param" && d.entity_id == "bad_param")
            .unwrap();
        ctrl.select_tab(TAB_BUSES);
        ctrl.navigate_to_diagnostic(rtpc_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_RTPC);
        assert!(ctrl.explorer_rtpc_expanded);
        assert_eq!(ctrl.active_rtpc_id(), Some("bad_param"));
        assert_eq!(ctrl.rtpc_form.attack, "-5");
        assert!(ctrl.rtpc_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());
    }

    #[test]
    fn desktop_controller_rtpc_param_lifecycle_rename_undo_redo_filter_and_navigation() {
        let mut ctrl = DesktopController::new();
        ctrl.core
            .add_bus("master", studio_core::scenegrid::model::BusConfig::new(1.0))
            .unwrap();
        ctrl.core
            .add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
                "step_wood",
                0.25,
                1,
                48_000,
            ))
            .unwrap();
        ctrl.core
            .add_sound(
                "step_wood",
                studio_core::scenegrid::model::SoundConfig::leaf("master", "step_wood"),
            )
            .unwrap();
        ctrl.core
            .add_bank(
                "core",
                studio_core::scenegrid::model::BankConfig::new(vec!["step_wood".to_string()]),
            )
            .unwrap();
        ctrl.refresh_snapshot("Seeded.", false);

        // 1. Start new RTPC param -> tab 7, unlocked (active_rtpc_id == None).
        ctrl.select_tab(TAB_BUSES);
        ctrl.start_new_entity(TAB_RTPC);
        assert_eq!(ctrl.active_tab, TAB_RTPC);
        assert_eq!(ctrl.active_rtpc_id(), None);
        assert!(ctrl.explorer_rtpc_expanded);

        // 2. Save new param -> locked, appears in available IDs, edit values.
        ctrl.rtpc_form = RtpcParamFormState {
            id: "surface_type".to_string(),
            default_value: "0.2".to_string(),
            attack: "15".to_string(),
            release: "40".to_string(),
        };
        ctrl.save_rtpc_param();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.active_rtpc_id(), Some("surface_type"));
        assert_eq!(
            ctrl.available_rtpc_param_ids(),
            vec!["surface_type".to_string()]
        );
        assert!(ctrl.has_unsaved_changes);

        ctrl.rtpc_form.attack = "25".to_string();
        ctrl.save_rtpc_param();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.snapshot.rtpc_params[0].attack, Some(25.0));

        // 3. Create references across Switch.switchGroup, set_rtpc, and action.condition.
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
        ctrl.sound_form.id = "footstep_sw".to_string();
        ctrl.sound_form.switch_group = "surface_type".to_string();
        ctrl.sound_form
            .switch_entries
            .insert("wood".to_string(), "step_wood".to_string());
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.active_sound_id(), Some("footstep_sw"));

        ctrl.start_new_event();
        ctrl.event_form.id = "evt_rtpc".to_string();
        ctrl.set_event_action_type_index(EVENT_ACTION_SET_RTPC_INDEX);
        ctrl.event_form.rtpc_param = "surface_type".to_string();
        ctrl.event_form.rtpc_value = "1.0".to_string();
        ctrl.event_form.condition_enabled = true;
        ctrl.event_form.condition_param = "surface_type".to_string();
        ctrl.event_form.condition_operator_index = CONDITION_OP_NE_INDEX;
        ctrl.event_form.condition_value = "1.0".to_string();
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // 4. Filter hides surface_type, rename clears hiding filter & refactors all 3 refs.
        ctrl.select_tab(TAB_RTPC);
        ctrl.select_rtpc_param("surface_type");
        ctrl.set_rtpc_filter("zzz_hidden");
        ctrl.set_explorer_filter("zzz_hidden");
        assert!(ctrl.filtered_rtpc_params().is_empty());
        assert!(ctrl.explorer_rtpc_params().is_empty());

        ctrl.rename_selected_rtpc("ground_surface");
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(ctrl.status_banner.contains("updated 3 references"));
        assert_eq!(ctrl.active_rtpc_id(), Some("ground_surface"));
        assert!(ctrl.rtpc_filter.is_empty());
        assert!(ctrl.explorer_filter.is_empty());
        assert_eq!(
            ctrl.available_rtpc_param_ids(),
            vec!["ground_surface".to_string()]
        );
        assert_eq!(ctrl.sound_form.switch_group, "ground_surface");
        assert_eq!(ctrl.event_form.rtpc_param, "ground_surface");
        assert_eq!(ctrl.event_form.condition_param, "ground_surface");

        // 5. 1-step Undo / Redo follows renamed ID in RTPC, Switch, and Event forms.
        ctrl.undo();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.active_rtpc_id(), Some("surface_type"));
        assert_eq!(ctrl.sound_form.switch_group, "surface_type");
        assert_eq!(ctrl.event_form.rtpc_param, "surface_type");
        assert_eq!(ctrl.event_form.condition_param, "surface_type");

        ctrl.redo();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.active_rtpc_id(), Some("ground_surface"));
        assert_eq!(ctrl.sound_form.switch_group, "ground_surface");
        assert_eq!(ctrl.event_form.rtpc_param, "ground_surface");
        assert_eq!(ctrl.event_form.condition_param, "ground_surface");

        // 6. Filtering matches by ID and summary; remove clears active selection cleanly.
        ctrl.set_rtpc_filter("ground");
        assert_eq!(ctrl.filtered_rtpc_params().len(), 1);
        ctrl.set_rtpc_filter("25ms");
        assert_eq!(ctrl.filtered_rtpc_params().len(), 1);
        ctrl.clear_rtpc_filter();

        ctrl.remove_rtpc_param("ground_surface");
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.active_rtpc_id(), None);
        assert!(ctrl.available_rtpc_param_ids().is_empty());
        assert!(ctrl.rtpc_form.id.is_empty());

        // Adding another RTPC param activates unknown_rtpc_parameter checks for dangling refs.
        ctrl.rtpc_form = RtpcParamFormState {
            id: "other_param".to_string(),
            ..RtpcParamFormState::default()
        };
        ctrl.save_rtpc_param();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "unknown_rtpc_parameter")
        );
    }

    #[test]
    fn desktop_controller_switch_group_picker_empty_populated_and_missing() {
        let mut ctrl = DesktopController::new();
        assert!(ctrl.available_rtpc_param_ids().is_empty());
        let empty_picker = ctrl.switch_group_picker();
        assert_eq!(empty_picker.options, vec![PICKER_NONE_LABEL.to_string()]);
        assert!(!empty_picker.is_missing);

        // Populate RTPC params.
        ctrl.rtpc_form = RtpcParamFormState {
            id: "weather".to_string(),
            ..RtpcParamFormState::default()
        };
        ctrl.save_rtpc_param();
        ctrl.rtpc_form = RtpcParamFormState {
            id: "surface".to_string(),
            ..RtpcParamFormState::default()
        };
        ctrl.save_rtpc_param();

        // Unregistered switch group is preserved as "(missing) <id>".
        ctrl.sound_form.kind_index = SOUND_KIND_SWITCH_INDEX;
        ctrl.sound_form.switch_group = "legacy_mat".to_string();
        let missing_picker = ctrl.switch_group_picker();
        assert!(missing_picker.is_missing);
        assert_eq!(
            missing_picker.options,
            vec![
                format!("{PICKER_MISSING_PREFIX}legacy_mat"),
                "surface".to_string(),
                "weather".to_string(),
            ]
        );
        assert_eq!(missing_picker.selected_index, 0);

        // 1-click fix picks registered parameter.
        ctrl.pick_switch_group("surface");
        let fixed_picker = ctrl.switch_group_picker();
        assert!(!fixed_picker.is_missing);
        assert_eq!(ctrl.sound_form.switch_group, "surface");
        assert_eq!(fixed_picker.selected_index, 0);
    }

    #[test]
    fn desktop_controller_events_set_rtpc_conditions_round_trip_and_three_mode_export() {
        use studio_core::operations::ConditionOperator;

        let root = temp_dir("m7-1b-rtpc-export");
        let wav_path = root.join("raw/ping.wav");
        fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
        fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

        let proj_path = root.join("rtpc_demo.studio.json");
        let out_combined = root.join("out_combined");
        let out_split = root.join("out_split");
        let out_ts = root.join("out_ts");

        let mut ctrl = DesktopController::new();
        ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
        ctrl.save_project_as();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.sound_form = SoundFormState {
            id: "ping".to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/ping.wav".to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();

        ctrl.rtpc_form = RtpcParamFormState {
            id: "intensity".to_string(),
            default_value: "0.25".to_string(),
            attack: "10".to_string(),
            release: "50".to_string(),
        };
        ctrl.save_rtpc_param();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Exercise all 6 condition operators + optional hysteresis + set_rtpc (index 11).
        let ops = [
            (CONDITION_OP_EQ_INDEX, ConditionOperator::Eq, Some(0.05)),
            (CONDITION_OP_NE_INDEX, ConditionOperator::Ne, None),
            (CONDITION_OP_GT_INDEX, ConditionOperator::Gt, Some(0.01)),
            (CONDITION_OP_GTE_INDEX, ConditionOperator::Gte, None),
            (CONDITION_OP_LT_INDEX, ConditionOperator::Lt, Some(0.0)),
            (CONDITION_OP_LTE_INDEX, ConditionOperator::Lte, None),
        ];

        ctrl.start_new_event();
        ctrl.event_form.id = "all_ops".to_string();
        for (op_idx, _expected_op, hyst) in ops {
            ctrl.set_event_action_type_index(EVENT_ACTION_SET_RTPC_INDEX);
            ctrl.event_form.rtpc_param = "intensity".to_string();
            ctrl.event_form.rtpc_value = "0.75".to_string();
            ctrl.event_form.condition_enabled = true;
            ctrl.event_form.condition_param = "intensity".to_string();
            ctrl.event_form.condition_operator_index = op_idx;
            ctrl.event_form.condition_value = "0.5".to_string();
            ctrl.event_form.condition_hysteresis = hyst.map_or_default(|v| v.to_string());
            ctrl.add_event_action();
            assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        }

        // Toggle condition off on action #0 -> persists condition: None.
        ctrl.select_event_action(0);
        assert!(ctrl.event_form.condition_enabled);
        ctrl.event_form.condition_enabled = false;
        ctrl.save_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        let evt = ctrl
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "all_ops")
            .unwrap();
        assert_eq!(evt.actions.len(), 6);
        assert_eq!(evt.actions[0].condition, None);
        for (idx, (_op_idx, expected_op, hyst)) in ops.iter().enumerate().skip(1) {
            let cond = evt.actions[idx].condition.as_ref().unwrap();
            assert_eq!(cond.operator, *expected_op);
            assert_eq!(cond.hysteresis, *hyst);
        }

        // Save & reopen round-trip.
        ctrl.save_project();
        assert!(!ctrl.has_unsaved_changes);

        let mut reopened = DesktopController::new();
        reopened.project_path_input = proj_path.to_string_lossy().into_owned();
        reopened.open_project();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        assert_eq!(reopened.snapshot.rtpc_params.len(), 1);
        assert_eq!(reopened.snapshot.rtpc_params[0].id, "intensity");
        let reopened_evt = reopened
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "all_ops")
            .unwrap();
        assert_eq!(reopened_evt.actions.len(), 6);
        assert_eq!(reopened_evt.actions[0].condition, None);
        assert_eq!(reopened_evt.actions[1].action_type, "set_rtpc");
        assert_eq!(
            reopened_evt.actions[1].condition.as_ref().unwrap().operator,
            ConditionOperator::Ne
        );

        // 3-mode export (including TS Barrel with SceneGridRegistry augmentation).
        reopened.packaging_mode_index = 0;
        reopened.export_output_dir_input = out_combined.to_string_lossy().into_owned();
        reopened.export_package();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        let combined_json = fs::read_to_string(out_combined.join("scenegrid.config.json")).unwrap();
        assert!(combined_json.contains("\"rtpcManifest\""));
        assert!(combined_json.contains("\"set_rtpc\""));

        reopened.packaging_mode_index = 1;
        reopened.export_output_dir_input = out_split.to_string_lossy().into_owned();
        reopened.export_package();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        assert!(out_split.join("rtpc-manifest.json").is_file());

        reopened.packaging_mode_index = 2;
        reopened.emit_registry_augmentation = true;
        reopened.export_output_dir_input = out_ts.to_string_lossy().into_owned();
        reopened.export_package();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        assert!(out_ts.join("RTPCManifest.ts").is_file());
        let ts_index = fs::read_to_string(out_ts.join("index.ts")).unwrap();
        assert!(ts_index.contains("GameParamIds"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_rtpc_and_condition_malformed_inputs_and_m8_guards() {
        let mut ctrl = DesktopController::new();
        ctrl.core
            .add_bus("master", studio_core::scenegrid::model::BusConfig::new(1.0))
            .unwrap();
        ctrl.core
            .add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
                "ping", 0.25, 1, 48_000,
            ))
            .unwrap();
        ctrl.core
            .add_sound(
                "ping",
                studio_core::scenegrid::model::SoundConfig::leaf("master", "ping"),
            )
            .unwrap();
        ctrl.core
            .add_bank(
                "core",
                studio_core::scenegrid::model::BankConfig::new(vec!["ping".to_string()]),
            )
            .unwrap();
        ctrl.refresh_snapshot("Ready.", false);

        // 1. Malformed/non-finite RTPC param numeric inputs rejected with zero mutation.
        for (def, atk, rel) in [
            ("abc", "", ""),
            ("NaN", "", ""),
            ("", "inf", ""),
            ("", "", "not_num"),
        ] {
            ctrl.rtpc_form = RtpcParamFormState {
                id: "bad_num".to_string(),
                default_value: def.to_string(),
                attack: atk.to_string(),
                release: rel.to_string(),
            };
            ctrl.save_rtpc_param();
            assert!(ctrl.status_is_error);
            assert!(ctrl.snapshot.rtpc_params.is_empty());
        }

        // 2. Valid negative attack/release surfaces live invalid_rtpc_param_config diagnostic.
        ctrl.rtpc_form = RtpcParamFormState {
            id: "neg_slew".to_string(),
            default_value: "0".to_string(),
            attack: "-1".to_string(),
            release: "0".to_string(),
        };
        ctrl.save_rtpc_param();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "invalid_rtpc_param_config" && d.entity_id == "neg_slew")
        );

        // 3. Malformed/non-finite set_rtpc.value, condition.value, condition.hysteresis rejected with zero mutation.
        let before_events = ctrl.snapshot.events.clone();
        ctrl.start_new_event();
        ctrl.event_form.id = "bad_evt".to_string();
        ctrl.set_event_action_type_index(EVENT_ACTION_SET_RTPC_INDEX);
        ctrl.event_form.rtpc_param = "neg_slew".to_string();
        for bad_val in ["", "xyz", "NaN", "inf"] {
            ctrl.event_form.rtpc_value = bad_val.to_string();
            ctrl.save_event_action();
            assert!(ctrl.status_is_error);
            assert_eq!(ctrl.snapshot.events, before_events);
        }

        ctrl.event_form.rtpc_value = "0.5".to_string();
        ctrl.event_form.condition_enabled = true;
        ctrl.event_form.condition_param = "neg_slew".to_string();
        for (bad_val, bad_hyst) in [("abc", ""), ("inf", ""), ("0.5", "nan"), ("0.5", "oops")] {
            ctrl.event_form.condition_value = bad_val.to_string();
            ctrl.event_form.condition_hysteresis = bad_hyst.to_string();
            ctrl.save_event_action();
            assert!(ctrl.status_is_error);
            assert_eq!(ctrl.snapshot.events, before_events);
        }

        // 4. All 4 deferred M8 music actions stay guarded read-only without mutating.
        let root = temp_dir("m8-music-guards");
        let p = root.join("m8.studio.json");
        let raw_events = [
            "start_loop",
            "stop_loop",
            "music_transition",
            "play_stinger",
        ]
        .iter()
        .map(|music_action| {
            format!(
                "\"m8_{music_action}\": {{ \"actions\": [{{ \"type\": \"{music_action}\", \"target\": \"theme_a\" }}] }}"
            )
        })
        .collect::<Vec<_>>()
        .join(",\n    ");
        let doc = format!(
            r#"{{
  "metadata": {{
    "studio_format_version": "1.0.0",
    "target_console_version": "0.3.0",
    "project_name": "m8-music-guards"
  }},
  "buses": {{ "master": {{ "gain": 1.0 }} }},
  "sounds": {{}},
  "banks": {{}},
  "snapshots": {{}},
  "events": {{
    {raw_events}
  }},
  "assets": {{}},
  "export_settings": {{
    "packaging_mode": "combined_json",
    "asset_base_url": "assets",
    "emit_bank_id": false,
    "emit_cli_handoff": false
  }}
}}"#
        );
        fs::write(&p, doc).unwrap();

        let mut m8_ctrl = DesktopController::new();
        m8_ctrl.project_path_input = p.to_string_lossy().into_owned();
        m8_ctrl.open_project();
        assert!(!m8_ctrl.status_is_error, "{}", m8_ctrl.status_banner);
        let snap_before = m8_ctrl.snapshot.events.clone();
        for music_action in [
            "start_loop",
            "stop_loop",
            "music_transition",
            "play_stinger",
        ] {
            let evt_id = format!("m8_{music_action}");
            m8_ctrl.select_event(&evt_id);
            m8_ctrl.select_event_action(0);
            let notice = m8_ctrl.selected_deferred_event_action_notice();
            assert!(
                notice.contains("M8 (Music)") && notice.contains(music_action),
                "unexpected notice for {music_action}: {notice}"
            );
            m8_ctrl.save_event_action();
            assert!(m8_ctrl.status_is_error);
            assert!(m8_ctrl.status_banner.contains("read-only"));
            assert_eq!(m8_ctrl.snapshot.events, snap_before);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn desktop_controller_preserves_inline_rtpc_bindings_on_bus_snapshot_and_sound_edits() {
        use studio_core::operations::{
            RtpcBinding, RtpcCurve, RtpcCurvePresetType, RtpcPoint2D, RtpcTargetProperty,
        };

        let mut ctrl = DesktopController::new();
        ctrl.core
            .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
                id: "energy".to_string(),
                default_value: Some(0.5),
                attack: Some(10.0),
                release: Some(20.0),
            })
            .unwrap();
        ctrl.core
            .upsert_bus_from_input(BusUpsertInput {
                id: "sfx".to_string(),
                gain: 1.0,
                send_target: None,
                send_gain: None,
                filter: None,
                sidechain: None,
            })
            .unwrap();
        ctrl.core
            .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                id: "kick".to_string(),
                bus_id: "sfx".to_string(),
                asset_stem: Some("kick".to_string()),
                source_path: None,
                bank_id: Some("core".to_string()),
                manifest_priority_high: false,
                is_loop: false,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                voice_priority: None,
                voice_virtualization: None,
                chunk_is_looping: false,
                ducking: None,
                tail: None,
                spatial: None,
                has_panner: Some(true),
            })
            .unwrap();
        ctrl.core
            .upsert_container_sound_from_input(ContainerSoundUpsertInput {
                id: "kick_cnt".to_string(),
                bus_id: Some("sfx".to_string()),
                mode: ContainerMode::Random,
                sources: vec![ContainerSourceItem::SoundId("kick".to_string())],
                volume_range: None,
                pitch_range: None,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.core
            .upsert_switch_sound_from_input(SwitchSoundUpsertInput {
                id: "kick_sw".to_string(),
                bus_id: Some("sfx".to_string()),
                switch_group: "energy".to_string(),
                switches: BTreeMap::from([("0".to_string(), "kick".to_string())]),
                default_switch: None,
                hysteresis: None,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.core
            .upsert_snapshot_bus_gain(SnapshotBusGainInput {
                snapshot_id: "combat".to_string(),
                bus_id: "sfx".to_string(),
                gain: 1.0,
            })
            .unwrap();

        let bus_binding = RtpcBinding::new(
            "energy",
            RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.25, 1.0),
        );
        let snap_binding = RtpcBinding::new(
            "energy",
            RtpcCurve::points(vec![
                RtpcPoint2D::new(0.0, 400.0),
                RtpcPoint2D::new(1.0, 2400.0),
            ]),
        );
        let sound_binding = RtpcBinding::new(
            "energy",
            RtpcCurve::preset(RtpcCurvePresetType::SCurve, 0.0, 1.0, -0.5, 0.5),
        );

        ctrl.core
            .upsert_bus_rtpc_binding("sfx", RtpcTargetProperty::Gain, bus_binding.clone())
            .unwrap();
        ctrl.core
            .upsert_snapshot_bus_rtpc_binding(
                "combat",
                "sfx",
                RtpcTargetProperty::FilterFrequency,
                snap_binding.clone(),
            )
            .unwrap();
        for sid in ["kick", "kick_cnt", "kick_sw"] {
            ctrl.core
                .upsert_sound_rtpc_binding(sid, RtpcTargetProperty::Pan, sound_binding.clone())
                .unwrap();
        }
        ctrl.refresh_snapshot("seeded", false);

        // Edit bus via DesktopController.
        ctrl.select_bus("sfx");
        ctrl.bus_form.gain = "0.9".to_string();
        ctrl.save_bus();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Edit snapshot gain and full override via DesktopController.
        ctrl.select_snapshot_bus_override("combat", "sfx");
        ctrl.snapshot_form.gain = "0.8".to_string();
        ctrl.save_snapshot_gain();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        ctrl.snapshot_form.gain = "1.0".to_string();
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Edit Leaf, Container, and Switch sounds via DesktopController.
        ctrl.select_sound("kick");
        ctrl.sound_form.pitch_var = "0.05".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.select_sound("kick_cnt");
        ctrl.sound_form.volume_var = "0.1".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.select_sound("kick_sw");
        ctrl.sound_form.switch_hysteresis = "0.05".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let proj = ctrl.core.project().unwrap();
        assert_eq!(
            proj.buses["sfx"].rtpc.get(&RtpcTargetProperty::Gain),
            Some(&bus_binding)
        );
        assert_eq!(
            proj.snapshots["combat"].buses["sfx"]
                .rtpc
                .get(&RtpcTargetProperty::FilterFrequency),
            Some(&snap_binding)
        );
        for sid in ["kick", "kick_cnt", "kick_sw"] {
            assert_eq!(
                proj.sounds[sid].rtpc.get(&RtpcTargetProperty::Pan),
                Some(&sound_binding),
                "sound '{sid}' lost inline rtpc binding"
            );
        }
    }

    #[test]
    fn bus_rtpc_authoring_curve_preview_and_undo_redo() {
        let mut ctrl = DesktopController::new();
        // Unsaved new bus guard.
        ctrl.start_new_bus();
        let new_meta = ctrl.rtpc_section_meta(RtpcEditorContext::Bus);
        assert!(!new_meta.enabled);
        assert_eq!(
            new_meta.guard_message,
            "Save this bus first to attach RTPC bindings."
        );

        // Create master + reverb buses and declare RTPC param.
        ctrl.bus_form.id = "master".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.start_new_bus();
        ctrl.bus_form.id = "reverb".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.rtpc_form = RtpcParamFormState {
            id: "intensity".to_string(),
            default_value: "0.0".to_string(),
            attack: "10".to_string(),
            release: "20".to_string(),
        };
        ctrl.save_rtpc_param();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Select master and author Preset s-curve with smoothing.
        ctrl.select_bus("master");
        let meta = ctrl.rtpc_section_meta(RtpcEditorContext::Bus);
        assert!(meta.enabled);
        assert!(!meta.editing_existing);
        assert_eq!(meta.binding_count, 0);

        ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Gain);
        ctrl.pick_rtpc_game_param(RtpcEditorContext::Bus, "intensity");
        ctrl.set_rtpc_preset_type(RtpcEditorContext::Bus, RTPC_PRESET_SCURVE_INDEX);
        ctrl.bus_rtpc_draft.preset_min_x = "0".to_string();
        ctrl.bus_rtpc_draft.preset_max_x = "100".to_string();
        ctrl.bus_rtpc_draft.preset_min_y = "0.2".to_string();
        ctrl.bus_rtpc_draft.preset_max_y = "1".to_string();
        ctrl.bus_rtpc_draft.smoothing = "25".to_string();

        // Normal preview + hover probe must NOT dirty project or push undo.
        let rev_before_probe = ctrl.history_state().current_revision;
        let depth_before_probe = ctrl.history_state().undo_depth;
        ctrl.update_rtpc_probe(RtpcEditorContext::Bus, 0.5);
        let probe_preview = ctrl.rtpc_curve_preview(RtpcEditorContext::Bus);
        assert!(probe_preview.valid);
        assert!(probe_preview.svg_commands.starts_with("M "));
        assert!(!probe_preview.svg_commands.contains("NaN"));
        assert!(probe_preview.probe_active);
        let expected_mid = evaluate_rtpc_curve(
            &RtpcCurve::preset(RtpcCurvePresetType::SCurve, 0.0, 100.0, 0.2, 1.0),
            50.0,
        )
        .unwrap();
        assert_eq!(
            probe_preview.probe_label,
            format!("x=50 -> y={}", format_rtpc_number(expected_mid))
        );
        assert_eq!(ctrl.history_state().current_revision, rev_before_probe);
        assert_eq!(ctrl.history_state().undo_depth, depth_before_probe);
        ctrl.clear_rtpc_probe(RtpcEditorContext::Bus);
        assert!(!ctrl.rtpc_curve_preview(RtpcEditorContext::Bus).probe_active);

        // Save Preset binding (1 atomic undo step).
        ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.history_state().undo_depth, depth_before_probe + 1);
        let rows = ctrl.rtpc_binding_rows(RtpcEditorContext::Bus);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].target_key, "gain");
        assert_eq!(rows[0].curve_summary, "s-curve [0..100] -> [0.2..1]");
        assert_eq!(rows[0].smoothing_label, "25 ms");
        assert!(
            ctrl.rtpc_section_meta(RtpcEditorContext::Bus)
                .editing_existing
        );

        // Inverted curve (minY > maxY) and flat curve (minY == maxY -> centered at y=50.00).
        let mut inverted = ctrl.bus_rtpc_draft.clone();
        inverted.preset_min_y = "1".to_string();
        inverted.preset_max_y = "0".to_string();
        let inv_preview = compute_rtpc_curve_preview(&inverted);
        assert!(inv_preview.valid);
        assert!(inv_preview.svg_commands.starts_with("M 4.00 4.00"));
        assert!(!inv_preview.svg_commands.contains("NaN"));

        let mut flat = ctrl.bus_rtpc_draft.clone();
        flat.preset_min_y = "0.5".to_string();
        flat.preset_max_y = "0.5".to_string();
        let flat_preview = compute_rtpc_curve_preview(&flat);
        assert!(flat_preview.valid);
        assert!(flat_preview.svg_commands.starts_with("M 4.00 50.00"));
        assert!(flat_preview.svg_commands.contains("L 96.00 50.00"));

        // Invalid curve (minX >= maxX).
        let mut bad_preset = ctrl.bus_rtpc_draft.clone();
        bad_preset.preset_min_x = "10".to_string();
        bad_preset.preset_max_x = "5".to_string();
        let bad_preview = compute_rtpc_curve_preview(&bad_preset);
        assert!(!bad_preview.valid);
        assert!(bad_preview.svg_commands.is_empty());
        assert!(!bad_preview.error_message.is_empty());

        // Switch Preset -> Points: seeds 5 points via evaluate_rtpc_curve.
        ctrl.set_rtpc_curve_mode(RtpcEditorContext::Bus, RTPC_CURVE_MODE_POINTS);
        assert_eq!(ctrl.bus_rtpc_draft.points.len(), 5);
        assert_eq!(ctrl.bus_rtpc_draft.points[0].x, "0");
        assert_eq!(ctrl.bus_rtpc_draft.points[2].x, "50");
        assert_eq!(
            ctrl.bus_rtpc_draft.points[2].y,
            format_rtpc_number(expected_mid)
        );
        assert_eq!(ctrl.bus_rtpc_draft.points[4].x, "100");

        // Non-increasing points -> invalid preview.
        ctrl.edit_rtpc_point_x(RtpcEditorContext::Bus, 2, "20".to_string());
        let bad_pts_preview = ctrl.rtpc_curve_preview(RtpcEditorContext::Bus);
        assert!(!bad_pts_preview.valid);
        assert!(bad_pts_preview.svg_commands.is_empty());

        // Restore valid strictly increasing X, add & remove point, enforce min 2 points.
        ctrl.edit_rtpc_point_x(RtpcEditorContext::Bus, 2, "50".to_string());
        ctrl.add_rtpc_point(RtpcEditorContext::Bus);
        assert_eq!(ctrl.bus_rtpc_draft.points.len(), 6);
        assert_eq!(ctrl.bus_rtpc_draft.points[5].x, "125");
        ctrl.remove_rtpc_point(RtpcEditorContext::Bus, 5);
        assert_eq!(ctrl.bus_rtpc_draft.points.len(), 5);
        ctrl.remove_rtpc_point(RtpcEditorContext::Bus, 4);
        ctrl.remove_rtpc_point(RtpcEditorContext::Bus, 3);
        ctrl.remove_rtpc_point(RtpcEditorContext::Bus, 2);
        assert_eq!(ctrl.bus_rtpc_draft.points.len(), 2);
        ctrl.remove_rtpc_point(RtpcEditorContext::Bus, 0);
        assert_eq!(ctrl.bus_rtpc_draft.points.len(), 2);
        assert!(ctrl.status_is_error);

        // Save Points binding onto sendLevel with sendTargetBus.
        ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::SendLevel);
        assert!(
            ctrl.rtpc_section_meta(RtpcEditorContext::Bus)
                .target_quirk_hint
                .contains("sendTargetBus")
        );
        ctrl.pick_rtpc_game_param(RtpcEditorContext::Bus, "intensity");
        ctrl.pick_rtpc_send_target(RtpcEditorContext::Bus, "reverb");
        ctrl.set_rtpc_curve_mode(RtpcEditorContext::Bus, RTPC_CURVE_MODE_POINTS);
        ctrl.edit_rtpc_point_y(RtpcEditorContext::Bus, 0, "0.1".to_string());
        ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let rows = ctrl.rtpc_binding_rows(RtpcEditorContext::Bus);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].target_key, "gain");
        assert_eq!(rows[1].target_key, "sendLevel");
        assert_eq!(rows[1].send_target_bus, "reverb");

        // Remove sendLevel binding -> Undo -> Redo.
        ctrl.remove_rtpc_binding(RtpcEditorContext::Bus, RtpcTargetProperty::SendLevel);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.rtpc_binding_rows(RtpcEditorContext::Bus).len(), 1);

        ctrl.undo();
        assert_eq!(ctrl.rtpc_binding_rows(RtpcEditorContext::Bus).len(), 2);
        ctrl.redo();
        assert_eq!(ctrl.rtpc_binding_rows(RtpcEditorContext::Bus).len(), 1);

        // Undo the gain upsert as well -> back to 0 bindings.
        ctrl.undo(); // undo remove sendLevel -> 2
        ctrl.undo(); // undo save sendLevel -> 1
        ctrl.undo(); // undo save gain -> 0
        assert_eq!(ctrl.rtpc_binding_rows(RtpcEditorContext::Bus).len(), 0);
        ctrl.redo();
        assert_eq!(ctrl.rtpc_binding_rows(RtpcEditorContext::Bus).len(), 1);
    }

    #[test]
    fn snapshot_bus_override_rtpc_mixer_badges_and_multiplicative_veto_jump() {
        let mut ctrl = DesktopController::new();
        ctrl.bus_form.id = "sfx".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();
        ctrl.rtpc_form = RtpcParamFormState {
            id: "tension".to_string(),
            default_value: "0".to_string(),
            attack: String::new(),
            release: String::new(),
        };
        ctrl.save_rtpc_param();

        // Guard: unsaved snapshot.
        ctrl.start_new_snapshot();
        assert!(
            !ctrl
                .rtpc_section_meta(RtpcEditorContext::SnapshotBus)
                .enabled
        );
        assert_eq!(
            ctrl.rtpc_section_meta(RtpcEditorContext::SnapshotBus)
                .guard_message,
            "Save this snapshot first to attach RTPC bindings."
        );

        // Add base bus RTPC gain binding.
        ctrl.select_bus("sfx");
        ctrl.pick_rtpc_game_param(RtpcEditorContext::Bus, "tension");
        ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let base_channels = ctrl.mixer_channels();
        let sfx_base = base_channels.iter().find(|c| c.bus_id == "sfx").unwrap();
        assert_eq!(sfx_base.rtpc_badge, "RTPC");

        // Save snapshot bus override with gain 0.5 (triggers MultiplicativeVetoesRule warning).
        ctrl.start_new_snapshot();
        ctrl.snapshot_form.id = "combat".to_string();
        ctrl.snapshot_form.bus_id = "sfx".to_string();
        ctrl.snapshot_form.gain = "0.5".to_string();
        ctrl.save_snapshot_bus_override();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let snap_meta = ctrl.rtpc_section_meta(RtpcEditorContext::SnapshotBus);
        assert!(snap_meta.enabled);
        assert!(snap_meta.context_note.contains("duration <= 0"));
        assert!(!snap_meta.context_note_is_warning);

        // Author Snapshot Bus Override RTPC binding.
        ctrl.pick_rtpc_game_param(RtpcEditorContext::SnapshotBus, "tension");
        ctrl.snapshot_rtpc_draft.preset_min_y = "0.3".to_string();
        ctrl.save_rtpc_binding(RtpcEditorContext::SnapshotBus);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Visual Mixer preview badge flips to RTPC OVR.
        ctrl.set_mixer_preview_snapshot("combat");
        let ovr_channels = ctrl.mixer_channels();
        let sfx_ovr = ovr_channels.iter().find(|c| c.bus_id == "sfx").unwrap();
        assert_eq!(sfx_ovr.rtpc_badge, "RTPC OVR");

        // Guard when picking a bus with no override yet inside existing snapshot.
        ctrl.bus_form.id = "music".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();
        ctrl.pick_snapshot_bus_id("music");
        let missing_ov_meta = ctrl.rtpc_section_meta(RtpcEditorContext::SnapshotBus);
        assert!(!missing_ov_meta.enabled);
        assert_eq!(
            missing_ov_meta.guard_message,
            "Save this bus override first to attach RTPC bindings."
        );

        // Diagnostic jump on MultiplicativeVetoesRule warning returns to combat/sfx.
        let veto_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.code == "rtpc_multiplicative_veto")
            .expect("expected rtpc_multiplicative_veto warning");
        ctrl.active_tab = TAB_BUSES;
        ctrl.navigate_to_diagnostic(veto_idx);
        assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
        assert_eq!(ctrl.active_snapshot_id(), Some("combat"));
        assert_eq!(ctrl.snapshot_form.bus_id, "sfx");
        assert!(
            ctrl.rtpc_section_meta(RtpcEditorContext::SnapshotBus)
                .enabled
        );
    }

    #[test]
    fn sound_rtpc_authoring_across_all_kinds_and_guards() {
        let mut ctrl = DesktopController::new();
        ctrl.bus_form.id = "master".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();
        ctrl.bank_form.id = "core".to_string();
        ctrl.save_bank();

        // Unsaved + New Sound guard.
        ctrl.start_new_sound();
        assert!(!ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
        assert_eq!(
            ctrl.rtpc_section_meta(RtpcEditorContext::Sound)
                .guard_message,
            "Save this sound first to attach RTPC bindings."
        );

        // Unsaved Layered sound shows unsupported message.
        ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
        assert!(!ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
        assert_eq!(
            ctrl.rtpc_section_meta(RtpcEditorContext::Sound)
                .guard_message,
            "Layered sounds do not support inline RTPC bindings."
        );

        // Leaf sound works with free-text fallback when rtpcManifest is empty.
        ctrl.set_sound_kind_index(SOUND_KIND_LEAF_INDEX);
        ctrl.sound_form.id = "hit".to_string();
        ctrl.sound_form.bus_id = "master".to_string();
        ctrl.sound_form.bank_id = "core".to_string();
        ctrl.sound_form.source_path = "hit.wav".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
        assert!(ctrl.available_rtpc_param_ids().is_empty());
        ctrl.sound_rtpc_draft.game_param = "adhoc_speed".to_string();
        ctrl.save_rtpc_binding(RtpcEditorContext::Sound);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(
            ctrl.rtpc_binding_rows(RtpcEditorContext::Sound)[0].game_param,
            "adhoc_speed"
        );

        // Populating rtpcManifest switches picker to list declared params + marks undeclared missing.
        ctrl.rtpc_form = RtpcParamFormState {
            id: "surface".to_string(),
            default_value: "0".to_string(),
            attack: String::new(),
            release: String::new(),
        };
        ctrl.save_rtpc_param();
        let picker = ctrl.rtpc_game_param_picker(RtpcEditorContext::Sound);
        assert!(picker.is_missing);
        assert_eq!(picker.options[0], "(missing) adhoc_speed");

        // Container & Switch enabled; Layered blocked; Scatterer enabled with warning note.
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
        ctrl.sound_form.id = "hit_cnt".to_string();
        ctrl.sound_form.container_sources = vec![ContainerSourceItem::SoundId("hit".to_string())];
        ctrl.save_sound();
        assert!(ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
        ctrl.pick_rtpc_game_param(RtpcEditorContext::Sound, "surface");
        ctrl.save_rtpc_binding(RtpcEditorContext::Sound);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
        ctrl.sound_form.id = "hit_sw".to_string();
        ctrl.sound_form.switch_group = "surface".to_string();
        ctrl.sound_form
            .switch_entries
            .insert("stone".to_string(), "hit".to_string());
        ctrl.save_sound();
        assert!(ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
        ctrl.pick_rtpc_game_param(RtpcEditorContext::Sound, "surface");
        ctrl.save_rtpc_binding(RtpcEditorContext::Sound);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
        ctrl.sound_form.id = "hit_sct".to_string();
        ctrl.sound_form.scatterer_sources = vec![ContainerSourceItem::SoundId("hit".to_string())];
        ctrl.save_sound();
        let sct_meta = ctrl.rtpc_section_meta(RtpcEditorContext::Sound);
        assert!(sct_meta.enabled);
        assert!(sct_meta.context_note_is_warning);
        assert!(sct_meta.context_note.contains("ignored at runtime"));
        ctrl.pick_rtpc_game_param(RtpcEditorContext::Sound, "surface");
        ctrl.save_rtpc_binding(RtpcEditorContext::Sound);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
        ctrl.sound_form.id = "hit_lyr".to_string();
        ctrl.sound_form.bus_id = "master".to_string();
        ctrl.sound_form.bank_id = "core".to_string();
        ctrl.sound_form.layered_layers = vec![LayerConfig {
            src: "hit".to_string(),
            delay: 0.0,
            volume: 1.0,
            rate: 1.0,
        }];
        ctrl.save_sound();
        let lyr_meta = ctrl.rtpc_section_meta(RtpcEditorContext::Sound);
        assert!(!lyr_meta.enabled);
        assert_eq!(
            lyr_meta.guard_message,
            "Layered sounds do not support inline RTPC bindings."
        );

        // SmartLoop inline RTPC guard active both for unsaved new draft and saved SmartLoop.
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SMART_LOOP_INDEX);
        let new_sl_meta = ctrl.rtpc_section_meta(RtpcEditorContext::Sound);
        assert!(!new_sl_meta.enabled);
        assert_eq!(
            new_sl_meta.guard_message,
            "SmartLoop sounds do not support inline RTPC bindings — use SmartLoop Magnets instead."
        );

        let mut smart_loop = studio_core::scenegrid::model::SoundConfig::leaf("master", "loop_sl");
        smart_loop.kind = SoundKind::SmartLoop;
        ctrl.core.add_sound("loop_sl", smart_loop).unwrap();
        ctrl.refresh_snapshot("loaded", false);
        ctrl.select_sound("loop_sl");
        let sl_meta = ctrl.rtpc_section_meta(RtpcEditorContext::Sound);
        assert!(!sl_meta.enabled);
        assert_eq!(
            sl_meta.guard_message,
            "SmartLoop sounds do not support inline RTPC bindings — use SmartLoop Magnets instead."
        );
    }

    #[test]
    fn rtpc_safe_rename_and_diagnostic_jump_synchronization() {
        let mut ctrl = DesktopController::new();
        ctrl.bus_form.id = "sfx".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();
        ctrl.start_new_bus();
        ctrl.bus_form.id = "reverb".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();
        ctrl.bank_form.id = "core".to_string();
        ctrl.save_bank();
        ctrl.rtpc_form = RtpcParamFormState {
            id: "speed".to_string(),
            default_value: "0".to_string(),
            attack: String::new(),
            release: String::new(),
        };
        ctrl.save_rtpc_param();

        // Bind bus rtpc.sendLevel -> reverb (quirk warning since no static send) + bus rtpc.pan (no-op warning).
        ctrl.select_bus("sfx");
        ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::SendLevel);
        ctrl.pick_rtpc_game_param(RtpcEditorContext::Bus, "speed");
        ctrl.pick_rtpc_send_target(RtpcEditorContext::Bus, "reverb");
        ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
        ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Pan);
        ctrl.pick_rtpc_game_param(RtpcEditorContext::Bus, "speed");
        ctrl.save_rtpc_binding(RtpcEditorContext::Bus);

        // Bind snapshot bus override rtpc.pitch (no-op warning).
        ctrl.start_new_snapshot();
        ctrl.snapshot_form.id = "menu".to_string();
        ctrl.snapshot_form.bus_id = "sfx".to_string();
        ctrl.snapshot_form.gain = "1.0".to_string();
        ctrl.save_snapshot_bus_override();
        ctrl.select_rtpc_target(RtpcEditorContext::SnapshotBus, RtpcTargetProperty::Pitch);
        ctrl.pick_rtpc_game_param(RtpcEditorContext::SnapshotBus, "speed");
        ctrl.save_rtpc_binding(RtpcEditorContext::SnapshotBus);

        // Bind leaf sound rtpc.filterFrequency (unsupported quirk warning).
        ctrl.start_new_sound();
        ctrl.sound_form.id = "engine".to_string();
        ctrl.sound_form.bus_id = "sfx".to_string();
        ctrl.sound_form.bank_id = "core".to_string();
        ctrl.sound_form.source_path = "engine.wav".to_string();
        ctrl.save_sound();
        ctrl.select_rtpc_target(
            RtpcEditorContext::Sound,
            RtpcTargetProperty::FilterFrequency,
        );
        ctrl.pick_rtpc_game_param(RtpcEditorContext::Sound, "speed");
        ctrl.save_rtpc_binding(RtpcEditorContext::Sound);

        // Rename RTPC param 'speed' -> 'velocity': all 3 editors stay in sync.
        ctrl.select_rtpc_param("speed");
        ctrl.rename_selected_rtpc("velocity");
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.bus_rtpc_draft.game_param, "velocity");
        assert_eq!(ctrl.snapshot_rtpc_draft.game_param, "velocity");
        assert_eq!(ctrl.sound_rtpc_draft.game_param, "velocity");

        // Rename bus 'reverb' -> 'hall': bus sendLevel draft updates seamlessly.
        ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::SendLevel);
        ctrl.select_bus("reverb");
        ctrl.rename_selected_bus("hall");
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        ctrl.select_bus("sfx");
        ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::SendLevel);
        assert_eq!(ctrl.bus_rtpc_draft.send_target_bus, "hall");

        // Jump to bus .rtpc.pan diagnostic.
        let bus_pan_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| {
                d.entity_type == "bus"
                    && d.entity_id == "sfx"
                    && d.field_path.ends_with(".rtpc.pan")
            })
            .expect("expected bus pan quirk diagnostic");
        ctrl.mixer_subview_mode = MIXER_SUBVIEW_CONSOLE;
        ctrl.active_tab = TAB_EXPORT;
        ctrl.navigate_to_diagnostic(bus_pan_idx);
        assert_eq!(ctrl.active_tab, TAB_BUSES);
        assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);
        assert_eq!(ctrl.active_bus_id(), Some("sfx"));
        assert_eq!(
            rtpc_target_from_index(ctrl.bus_rtpc_draft.target_index),
            Some(RtpcTargetProperty::Pan)
        );

        // Jump to snapshot .rtpc.pitch diagnostic.
        let snap_pitch_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| {
                d.entity_type == "snapshot"
                    && d.entity_id == "menu"
                    && d.field_path.ends_with(".rtpc.pitch")
            })
            .expect("expected snapshot pitch quirk diagnostic");
        ctrl.navigate_to_diagnostic(snap_pitch_idx);
        assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
        assert_eq!(ctrl.active_snapshot_id(), Some("menu"));
        assert_eq!(ctrl.snapshot_form.bus_id, "sfx");
        assert_eq!(
            rtpc_target_from_index(ctrl.snapshot_rtpc_draft.target_index),
            Some(RtpcTargetProperty::Pitch)
        );

        // Jump to sound .rtpc.filterFrequency diagnostic.
        let sound_ff_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| {
                d.entity_type == "sound"
                    && d.entity_id == "engine"
                    && d.field_path.ends_with(".rtpc.filterFrequency")
            })
            .expect("expected sound filterFrequency quirk diagnostic");
        ctrl.navigate_to_diagnostic(sound_ff_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.active_sound_id(), Some("engine"));
        assert_eq!(
            rtpc_target_from_index(ctrl.sound_rtpc_draft.target_index),
            Some(RtpcTargetProperty::FilterFrequency)
        );
    }

    #[test]
    fn rtpc_curve_rgba_rendering_antialiasing_and_exact_marker_alignment() {
        let pixel_at = |buf: &RtpcCurveImageBuffer, x: usize, y: usize| -> [u8; 4] {
            let idx = (y * buf.width as usize + x) * 4;
            [
                buf.rgba[idx],
                buf.rgba[idx + 1],
                buf.rgba[idx + 2],
                buf.rgba[idx + 3],
            ]
        };

        // 1. Preset S-curve (normal 0..100 -> 0.2..1.0): non-empty, smooth AA pixels, exact endpoints
        let mut draft = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
        draft.preset_type_index = RTPC_PRESET_SCURVE_INDEX;
        draft.preset_min_x = "0".to_string();
        draft.preset_max_x = "100".to_string();
        draft.preset_min_y = "0.2".to_string();
        draft.preset_max_y = "1.0".to_string();
        let preview = compute_rtpc_curve_preview(&draft);
        assert!(preview.valid);
        let buf = preview.image.as_ref().expect("expected RGBA curve buffer");
        assert_eq!(buf.rgba.len(), buf.width as usize * buf.height as usize * 4);
        assert_eq!(preview.markers.len(), 2);

        let has_aa_accent_pixel = buf.rgba.as_chunks::<4>().0.iter().any(|px| {
            px[0] > RTPC_COLOR_BG_INPUT[0] + 20
                && px[0] < RTPC_COLOR_ACCENT[0] - 20
                && px[1] > RTPC_COLOR_BG_INPUT[1] + 5
                && px[1] < RTPC_COLOR_ACCENT[1]
        });
        assert!(
            has_aa_accent_pixel,
            "expected anti-aliased intermediate pixels between bg-input and accent"
        );

        for mk in &preview.markers {
            assert!(!mk.is_control_point);
            assert!((f64::from(mk.x_pct) - mk.px / f64::from(buf.width)).abs() < 1e-5);
            assert!((f64::from(mk.y_pct) - mk.py / f64::from(buf.height)).abs() < 1e-5);
        }
        assert!(preview.markers[0].py > preview.markers[1].py);

        // 2. Inverted preset (minY > maxY): left endpoint at top, right endpoint at bottom
        draft.preset_min_y = "1".to_string();
        draft.preset_max_y = "0".to_string();
        let inv = compute_rtpc_curve_preview(&draft);
        assert!(inv.valid);
        assert!(inv.image.is_some());
        assert!(inv.markers[0].y_pct < 0.2);
        assert!(inv.markers[1].y_pct > 0.8);

        // 3. Flat preset (minY == maxY): centered vertically at height / 2
        draft.preset_min_y = "0.5".to_string();
        draft.preset_max_y = "0.5".to_string();
        let flat = compute_rtpc_curve_preview(&draft);
        assert!(flat.valid);
        let flat_buf = flat.image.as_ref().expect("expected flat curve buffer");
        let mid_y = f64::from(flat_buf.height) * 0.5;
        for mk in &flat.markers {
            assert!((mk.py - mid_y).abs() < 1e-6);
        }
        let mid_x = (flat_buf.width / 2) as usize;
        let mid_row_hi = (flat_buf.height / 2) as usize;
        let mid_row_lo = mid_row_hi - 1;
        let mid_px = pixel_at(flat_buf, mid_x, mid_row_hi);
        let mid_px_above = pixel_at(flat_buf, mid_x, mid_row_lo);
        // Line sits symmetrically at y = height * 0.5 (distance 0.5px from both adjacent pixel centers).
        for ch in 0..3 {
            assert!(
                mid_px[ch].abs_diff(RTPC_COLOR_ACCENT[ch]) <= 4,
                "expected smoothstep-AA accent at flat center: got {:?}, expected ~{:?}",
                [mid_px[0], mid_px[1], mid_px[2]],
                RTPC_COLOR_ACCENT
            );
            assert!(
                mid_px[ch].abs_diff(mid_px_above[ch]) <= 1,
                "flat center stroke should be vertically symmetric: below={:?} above={:?}",
                [mid_px[0], mid_px[1], mid_px[2]],
                [mid_px_above[0], mid_px_above[1], mid_px_above[2]],
            );
        }

        // 4. Points mode (4 points) + active hover probe at u = 0.5
        let mut pts_draft = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
        pts_draft.curve_mode_index = RTPC_CURVE_MODE_POINTS;
        pts_draft.points = vec![
            RtpcPointDraft {
                x: "0".to_string(),
                y: "0".to_string(),
            },
            RtpcPointDraft {
                x: "25".to_string(),
                y: "0.8".to_string(),
            },
            RtpcPointDraft {
                x: "60".to_string(),
                y: "0.2".to_string(),
            },
            RtpcPointDraft {
                x: "100".to_string(),
                y: "1".to_string(),
            },
        ];
        pts_draft.points_are_unedited_default = false;
        pts_draft.probe_u = Some(0.5);
        let pts_preview = compute_rtpc_curve_preview(&pts_draft);
        assert!(pts_preview.valid);
        assert!(pts_preview.probe_active);
        let pts_buf = pts_preview
            .image
            .as_ref()
            .expect("expected points curve buffer");
        assert_eq!(pts_preview.markers.len(), 4);

        // Each marker's core pixel matches dark BG_INPUT while its surrounding ring is ACCENT.
        let scale = pts_draft
            .canvas_dpr
            .clamp(RTPC_CANVAS_MIN_DPR, RTPC_CANVAS_MAX_DPR);
        for mk in &pts_preview.markers {
            assert!(mk.is_control_point);
            let cx = mk.px.floor() as usize;
            let cy = mk.py.floor() as usize;
            let core = pixel_at(pts_buf, cx, cy);
            assert_eq!([core[0], core[1], core[2]], RTPC_COLOR_BG_INPUT);
            let ring_x = (mk.px + 2.9 * scale).floor() as usize;
            let ring = pixel_at(pts_buf, ring_x, cy);
            assert_eq!([ring[0], ring[1], ring[2]], RTPC_COLOR_ACCENT);
        }

        // Probe white core dot sits at the exact probe pixel coordinate.
        let probe_x =
            (f64::from(pts_preview.probe_x_pct) * f64::from(pts_buf.width)).floor() as usize;
        let probe_y =
            (f64::from(pts_preview.probe_y_pct) * f64::from(pts_buf.height)).floor() as usize;
        let probe_px = pixel_at(pts_buf, probe_x, probe_y);
        assert_eq!(
            [probe_px[0], probe_px[1], probe_px[2]],
            RTPC_COLOR_INK_WHITE
        );

        // 5. Invalid curves clear the image safely without panicking.
        let mut bad_preset = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
        bad_preset.preset_min_x = "10".to_string();
        bad_preset.preset_max_x = "10".to_string();
        let bad_preset_prev = compute_rtpc_curve_preview(&bad_preset);
        assert!(!bad_preset_prev.valid);
        assert!(bad_preset_prev.image.is_none());
        assert!(bad_preset_prev.svg_commands.is_empty());
        assert!(!bad_preset_prev.error_message.is_empty());

        let mut bad_pts = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
        bad_pts.curve_mode_index = RTPC_CURVE_MODE_POINTS;
        bad_pts.points = vec![
            RtpcPointDraft {
                x: "5".to_string(),
                y: "0".to_string(),
            },
            RtpcPointDraft {
                x: "5".to_string(),
                y: "1".to_string(),
            },
        ];
        let bad_pts_prev = compute_rtpc_curve_preview(&bad_pts);
        assert!(!bad_pts_prev.valid);
        assert!(bad_pts_prev.image.is_none());
        assert!(!bad_pts_prev.error_message.is_empty());

        // 6. Canvas resize clamping, 1px threshold, DPR tracking, and preservation across target switches.
        let mut ctrl = DesktopController::new();
        assert!(!ctrl.set_rtpc_canvas_size(RtpcEditorContext::Bus, 720, 138, 1.0));
        assert!(ctrl.set_rtpc_canvas_size(RtpcEditorContext::Bus, 721, 138, 1.0));
        assert!(ctrl.set_rtpc_canvas_size(RtpcEditorContext::Bus, 600, 140, 1.5));
        ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Pan);
        assert_eq!(ctrl.bus_rtpc_draft.canvas_width, 600);
        assert_eq!(ctrl.bus_rtpc_draft.canvas_height, 140);
        assert!((ctrl.bus_rtpc_draft.canvas_dpr - 1.5).abs() < 1e-6);
        assert!(ctrl.set_rtpc_canvas_size(RtpcEditorContext::Bus, 9999, 10, 5.0));
        assert_eq!(
            ctrl.bus_rtpc_draft.canvas_width,
            RTPC_CANVAS_MAX_LOGICAL_WIDTH
        );
        assert_eq!(
            ctrl.bus_rtpc_draft.canvas_height,
            RTPC_CANVAS_MIN_LOGICAL_HEIGHT
        );
        assert!((ctrl.bus_rtpc_draft.canvas_dpr - RTPC_CANVAS_MAX_DPR).abs() < 1e-6);
    }

    #[test]
    fn rtpc_curve_circular_markers_and_exact_aspect_across_sizes_and_dpr() {
        let pixel_at = |buf: &RtpcCurveImageBuffer, x: usize, y: usize| -> [u8; 3] {
            let idx = (y * buf.width as usize + x) * 4;
            [buf.rgba[idx], buf.rgba[idx + 1], buf.rgba[idx + 2]]
        };
        let is_orange_ring =
            |rgb: [u8; 3]| -> bool { rgb[0] > 140 && rgb[0] > rgb[2].saturating_mul(2) };

        let cases: &[(u32, u32, f64)] = &[
            (760, 140, 1.0),
            (760, 140, 1.25),
            (760, 140, 1.5),
            (760, 140, 2.0),
            (420, 120, 1.0),
            (420, 120, 1.5),
            (420, 120, 2.0),
            (2500, 140, 2.0), // exercises uniform safety cap
        ];

        for &(lw, lh, dpr) in cases {
            // Compute local X delta giving an exact 45° diagonal through (50, 0.5) so all
            // four cardinal axes (N/S/E/W) around the middle control point stay unobstructed.
            let plot_w = (f64::from(lw) - 2.0 * RTPC_CANVAS_PAD_X_LOGICAL).max(1.0);
            let plot_h = (f64::from(lh) - 2.0 * RTPC_CANVAS_PAD_Y_LOGICAL).max(1.0);
            let dx = ((0.5 * plot_h) / plot_w * 100.0).clamp(2.0, 45.0);

            let mut draft = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
            draft.canvas_width = lw;
            draft.canvas_height = lh;
            draft.canvas_dpr = dpr;
            draft.curve_mode_index = RTPC_CURVE_MODE_POINTS;
            draft.points_are_unedited_default = false;
            draft.points = vec![
                RtpcPointDraft {
                    x: "0".to_string(),
                    y: "0".to_string(),
                },
                RtpcPointDraft {
                    x: format!("{:.4}", 50.0 - dx),
                    y: "0".to_string(),
                },
                RtpcPointDraft {
                    x: "50".to_string(),
                    y: "0.5".to_string(),
                },
                RtpcPointDraft {
                    x: format!("{:.4}", 50.0 + dx),
                    y: "1".to_string(),
                },
                RtpcPointDraft {
                    x: "100".to_string(),
                    y: "1".to_string(),
                },
            ];

            let preview = compute_rtpc_curve_preview(&draft);
            assert!(preview.valid, "invalid preview for {lw}x{lh}@{dpr}");
            let buf = preview.image.as_ref().expect("expected RGBA image buffer");

            // 1. Exact aspect ratio preserved within 1 pixel.
            let expected_h_from_w = f64::from(buf.width) * (f64::from(lh) / f64::from(lw));
            assert!(
                (f64::from(buf.height) - expected_h_from_w).abs() <= 1.0,
                "aspect mismatch for {lw}x{lh}@{dpr}: buf={}x{}, expected_h={expected_h_from_w:.2}",
                buf.width,
                buf.height
            );

            // 2. Interior marker at (50, 0.5) has equal horizontal and vertical diameter (true circle).
            let mid = &preview.markers[2];
            let scale = f64::from(buf.width) / f64::from(lw);
            let scan_r = (6.0 * scale).ceil() as isize;
            let cx = mid.px.round() as isize;
            let cy = mid.py.round() as isize;

            let mut min_x = isize::MAX;
            let mut max_x = isize::MIN;
            for offset in -scan_r..=scan_r {
                let x = cx + offset;
                if x >= 0
                    && x < buf.width as isize
                    && is_orange_ring(pixel_at(buf, x as usize, cy.max(0) as usize))
                {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }

            let mut min_y = isize::MAX;
            let mut max_y = isize::MIN;
            for offset in -scan_r..=scan_r {
                let y = cy + offset;
                if y >= 0
                    && y < buf.height as isize
                    && is_orange_ring(pixel_at(buf, cx.max(0) as usize, y as usize))
                {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }

            assert!(
                min_x <= max_x && min_y <= max_y,
                "missing orange ring pixels at {lw}x{lh}@{dpr}"
            );
            let diam_x = max_x - min_x + 1;
            let diam_y = max_y - min_y + 1;
            assert!(
                (diam_x - diam_y).abs() <= 1,
                "marker is oval at {lw}x{lh}@{dpr}: diam_x={diam_x}, diam_y={diam_y}"
            );

            // 3. Ring outer bounding box centroid matches exact (mx, my) within 0.5px.
            let centroid_x = (min_x as f64 + max_x as f64) * 0.5 + 0.5;
            let centroid_y = (min_y as f64 + max_y as f64) * 0.5 + 0.5;
            assert!(
                (centroid_x - mid.px).abs() <= 0.5 && (centroid_y - mid.py).abs() <= 0.5,
                "marker centroid drifted at {lw}x{lh}@{dpr}: ({centroid_x:.2},{centroid_y:.2}) vs ({:.2},{:.2})",
                mid.px,
                mid.py
            );
        }
    }

    #[test]
    fn rtpc_curve_linear_light_aa_and_joint_free_stroke() {
        let mut draft = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
        draft.canvas_width = 760;
        draft.canvas_height = 140;
        draft.canvas_dpr = 1.5;
        draft.preset_type_index = RTPC_PRESET_SCURVE_INDEX;
        draft.preset_min_x = "0".to_string();
        draft.preset_max_x = "100".to_string();
        draft.preset_min_y = "0".to_string();
        draft.preset_max_y = "1".to_string();

        let preview = compute_rtpc_curve_preview(&draft);
        assert!(preview.valid);
        let buf = preview.image.as_ref().expect("expected RGBA image buffer");
        assert_eq!(buf.width, 1140);
        assert_eq!(buf.height, 210);

        // Collect distinct red-channel steps along the stroke edge and assert no hot double-blends.
        let mut distinct_mid_reds = BTreeSet::new();
        for px in buf.rgba.as_chunks::<4>().0 {
            assert!(
                px[0] <= RTPC_COLOR_ACCENT[0],
                "pixel exceeded accent red channel (double-blend hot pixel): {:?}",
                px
            );
            if px[0] > RTPC_COLOR_BG_INPUT[0] + 45
                && px[0] < RTPC_COLOR_ACCENT[0] - 15
                && px[2] < 35
            {
                distinct_mid_reds.insert(px[0]);
            }
        }
        assert!(
            distinct_mid_reds.len() >= 4,
            "expected at least 4 smooth intermediate AA levels, got {}",
            distinct_mid_reds.len()
        );

        // Sanity-check linear-light 50% blend produces a perceptually brighter mid-tone than sRGB.
        let bg_lin = srgb_u8_to_linear(RTPC_COLOR_BG_INPUT[0]);
        let fg_lin = srgb_u8_to_linear(RTPC_COLOR_ACCENT[0]);
        let lin_mid = linear_to_srgb_u8(bg_lin * 0.5 + fg_lin * 0.5);
        let srgb_mid = ((f64::from(RTPC_COLOR_BG_INPUT[0]) + f64::from(RTPC_COLOR_ACCENT[0])) * 0.5)
            .round() as u8;
        assert!(
            lin_mid > srgb_mid,
            "linear-light mid-tone ({lin_mid}) should be brighter than gamma-encoded sRGB mid-tone ({srgb_mid})"
        );
    }

    #[test]
    fn mixer_console_rtpc_and_rtpc_ovr_badge_states() {
        let mut ctrl = DesktopController::new();

        // Create sfx bus, music bus, intensity RTPC param, and menu snapshot.
        ctrl.bus_form.id = "sfx".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();
        ctrl.bus_form.id = "music".to_string();
        ctrl.bus_form.gain = "1.0".to_string();
        ctrl.save_bus();

        ctrl.rtpc_form.id = "intensity".to_string();
        ctrl.rtpc_form.default_value = "0".to_string();
        ctrl.save_rtpc_param();

        ctrl.snapshot_form.id = "menu".to_string();
        ctrl.snapshot_form.bus_id = "sfx".to_string();
        ctrl.snapshot_form.gain = "0.5".to_string();
        ctrl.save_snapshot_bus_override();

        // State 1: Bus without RTPC, no snapshot preview -> no badge
        ctrl.set_mixer_subview_mode(MIXER_SUBVIEW_CONSOLE);
        let sfx = ctrl
            .mixer_channels()
            .into_iter()
            .find(|c| c.bus_id == "sfx")
            .expect("sfx channel");
        assert!(!sfx.has_rtpc);
        assert!(!sfx.rtpc_is_override);
        assert_eq!(sfx.rtpc_badge, "");

        // State 2: Bus with base RTPC, no snapshot preview -> "RTPC" immediately after save
        ctrl.select_bus("sfx");
        ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Gain);
        ctrl.bus_rtpc_draft.game_param = "intensity".to_string();
        ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.select_bus("music");
        ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Gain);
        ctrl.bus_rtpc_draft.game_param = "intensity".to_string();
        ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.set_mixer_subview_mode(MIXER_SUBVIEW_CONSOLE);
        let channels = ctrl.mixer_channels();
        let sfx = channels.iter().find(|c| c.bus_id == "sfx").expect("sfx");
        assert!(sfx.has_rtpc);
        assert!(!sfx.rtpc_is_override);
        assert_eq!(sfx.rtpc_badge, "RTPC");
        let music = channels
            .iter()
            .find(|c| c.bus_id == "music")
            .expect("music");
        assert!(music.has_rtpc);
        assert!(!music.rtpc_is_override);
        assert_eq!(music.rtpc_badge, "RTPC");

        // State 4 (checked before adding override RTPC): snapshot preview where snapshot has
        // gain-only override on sfx and no override on music -> both still show base "RTPC".
        ctrl.set_mixer_preview_snapshot("menu");
        let channels = ctrl.mixer_channels();
        let sfx = channels.iter().find(|c| c.bus_id == "sfx").expect("sfx");
        assert!(sfx.is_overridden);
        assert!(sfx.has_rtpc);
        assert!(!sfx.rtpc_is_override);
        assert_eq!(sfx.rtpc_badge, "RTPC");
        let music = channels
            .iter()
            .find(|c| c.bus_id == "music")
            .expect("music");
        assert!(!music.is_overridden);
        assert!(music.has_rtpc);
        assert!(!music.rtpc_is_override);
        assert_eq!(music.rtpc_badge, "RTPC");

        // State 3: Active snapshot preview WITH snapshot bus RTPC override -> "RTPC OVR"
        ctrl.select_snapshot_bus_override("menu", "sfx");
        ctrl.select_rtpc_target(RtpcEditorContext::SnapshotBus, RtpcTargetProperty::Gain);
        ctrl.snapshot_rtpc_draft.game_param = "intensity".to_string();
        ctrl.save_rtpc_binding(RtpcEditorContext::SnapshotBus);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let channels = ctrl.mixer_channels();
        let sfx = channels.iter().find(|c| c.bus_id == "sfx").expect("sfx");
        assert!(sfx.has_rtpc);
        assert!(sfx.rtpc_is_override);
        assert_eq!(sfx.rtpc_badge, "RTPC OVR");
        let music = channels
            .iter()
            .find(|c| c.bus_id == "music")
            .expect("music");
        assert!(music.has_rtpc);
        assert!(!music.rtpc_is_override);
        assert_eq!(music.rtpc_badge, "RTPC");

        // Turn off preview and remove base RTPC on sfx -> badge clears cleanly.
        ctrl.set_mixer_preview_snapshot("");
        ctrl.select_bus("sfx");
        ctrl.remove_rtpc_binding(RtpcEditorContext::Bus, RtpcTargetProperty::Gain);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        let sfx = ctrl
            .mixer_channels()
            .into_iter()
            .find(|c| c.bus_id == "sfx")
            .expect("sfx");
        assert!(!sfx.has_rtpc);
        assert!(!sfx.rtpc_is_override);
        assert_eq!(sfx.rtpc_badge, "");
    }

    #[test]
    fn desktop_controller_losslessly_preserves_smart_loop_scatterer_sync_and_sequencer() {
        use studio_core::operations::{
            ConditionOperator, EventActionCondition, QuantizeType, ScattererSoundUpsertInput,
            ScattererSyncConfig, SequencerConfig, SequencerPpqn, SmartLoopMagnetInput,
            SmartLoopRegionInput, SmartLoopSoundInput,
        };

        let root = temp_dir("m8-1a-preserve");
        let wav_dir = root.join("wav");
        fs::create_dir_all(&wav_dir).unwrap();
        fs::write(
            wav_dir.join("loop_bed.wav"),
            make_test_wav(2, 44_100, 16, 44_100),
        )
        .unwrap();
        fs::write(
            wav_dir.join("chirp.wav"),
            make_test_wav(1, 44_100, 16, 4_410),
        )
        .unwrap();
        let proj_path = root.join("preserve.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.project_name_input = "M8.1a Preserve".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

        ctrl.core
            .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
                id: "intensity".to_string(),
                default_value: Some(0.0),
                attack: None,
                release: None,
            })
            .unwrap();
        ctrl.core
            .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
                id: "loop_bed".to_string(),
                bus_id: "master".to_string(),
                asset_stem: Some("loop_bed".to_string()),
                source_path: Some("wav/loop_bed.wav".to_string()),
                bank_id: Some("core".to_string()),
                manifest_priority_high: true,
                chunk_is_looping: true,
                regions: BTreeMap::from([
                    (
                        "a".to_string(),
                        SmartLoopRegionInput::new(0.0, 22_050.0, 0.0, 0.0),
                    ),
                    (
                        "b".to_string(),
                        SmartLoopRegionInput::new(22_050.0, 44_100.0, 10.0, 20.0),
                    ),
                ]),
                bpm: Some(120.0),
                beats_per_bar: Some(4.0),
                crossfade: Some(100.0),
                magnets: vec![SmartLoopMagnetInput {
                    region: "a".to_string(),
                    target_region: "b".to_string(),
                    condition: EventActionCondition::new(
                        "intensity",
                        ConditionOperator::Gte,
                        0.5,
                        None,
                    ),
                    quantize: QuantizeType::NextBar,
                    transition_region_name: None,
                    crossfade_duration: None,
                    tail_duration: None,
                    offset_mode: None,
                }],
            })
            .unwrap();
        ctrl.core
            .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                id: "chirp".to_string(),
                bus_id: "master".to_string(),
                asset_stem: None,
                source_path: Some("wav/chirp.wav".to_string()),
                bank_id: Some("core".to_string()),
                manifest_priority_high: false,
                is_loop: false,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                voice_priority: None,
                voice_virtualization: None,
                chunk_is_looping: false,
                ducking: None,
                tail: None,
                spatial: None,
                has_panner: None,
            })
            .unwrap();
        ctrl.core
            .upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
                id: "birds_sct".to_string(),
                sources: vec![ContainerSourceItem::SoundId("chirp".to_string())],
                spawn_rate: [100.0, 400.0],
                scatter_distance: None,
                max_polyphony: Some(2),
                sync: Some(ScattererSyncConfig {
                    quantize: QuantizeType::NextBeat,
                    reference_track_id: "loop_bed".to_string(),
                }),
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.core
            .set_sequencer_config(SequencerConfig::new(SequencerPpqn::Ppqn480))
            .unwrap();
        ctrl.refresh_snapshot("Seeded M8.1a state.", false);

        let initial_smart_loop = ctrl.core.project().unwrap().sounds["loop_bed"].clone();
        let initial_sync = ctrl.core.project().unwrap().sounds["birds_sct"]
            .scatterer
            .as_ref()
            .unwrap()
            .sync
            .clone();
        let initial_seq = ctrl.core.project().unwrap().sequencer;

        // 1. Selecting & re-saving SmartLoop via DesktopController preserves all fields losslessly.
        ctrl.select_sound("loop_bed");
        assert!(ctrl.selected_deferred_sound_notice().is_empty());
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SMART_LOOP_INDEX);
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(
            ctrl.core.project().unwrap().sounds["loop_bed"],
            initial_smart_loop
        );

        // 2. Edit Scatterer via DesktopController -> Scatterer.sync preserved.
        ctrl.select_sound("birds_sct");
        ctrl.sound_form.scatterer_max_polyphony = "5".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(
            ctrl.core.project().unwrap().sounds["birds_sct"]
                .scatterer
                .as_ref()
                .unwrap()
                .max_polyphony,
            Some(5)
        );
        assert_eq!(
            ctrl.core.project().unwrap().sounds["birds_sct"]
                .scatterer
                .as_ref()
                .unwrap()
                .sync,
            initial_sync
        );

        // 3. Edit export settings & metadata -> project.sequencer preserved.
        ctrl.asset_base_url_input = "audio".to_string();
        ctrl.apply_export_settings();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.core.project().unwrap().sequencer, initial_seq);

        // 4. Undo/Redo preserves Scatterer.sync and sequencer.
        ctrl.undo();
        ctrl.undo();
        assert_eq!(
            ctrl.core.project().unwrap().sounds["birds_sct"]
                .scatterer
                .as_ref()
                .unwrap()
                .max_polyphony,
            Some(2)
        );
        assert_eq!(
            ctrl.core.project().unwrap().sounds["birds_sct"]
                .scatterer
                .as_ref()
                .unwrap()
                .sync,
            initial_sync
        );
        ctrl.redo();
        ctrl.redo();
        assert_eq!(ctrl.core.project().unwrap().sequencer, initial_seq);

        // 5. Save and reopen -> all M8.1a fields remain lossless.
        assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));
        let mut reopened = DesktopController::new();
        assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
        assert_eq!(
            reopened.core.project().unwrap().sounds["loop_bed"],
            initial_smart_loop
        );
        assert_eq!(
            reopened.core.project().unwrap().sounds["birds_sct"]
                .scatterer
                .as_ref()
                .unwrap()
                .sync,
            initial_sync
        );
        assert_eq!(reopened.core.project().unwrap().sequencer, initial_seq);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn m8_1b_smart_loop_authoring_timeline_rename_region_rtpc_guard_and_undo_redo() {
        let root = temp_dir("m8-1b-smart-loop");
        let wav_dir = root.join("wav");
        fs::create_dir_all(&wav_dir).unwrap();
        // 48 kHz WAV with 96,000 frames (2 seconds) to verify both timeline scaling and rate note.
        fs::write(
            wav_dir.join("music_bed.wav"),
            make_test_wav(2, 48_000, 16, 96_000),
        )
        .unwrap();
        let proj_path = root.join("m8_1b_sl.studio.json");

        let mut ctrl = DesktopController::new();
        ctrl.project_name_input = "M8.1b SmartLoop".to_string();
        ctrl.apply_metadata();
        assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

        ctrl.bus_form = BusFormState {
            id: "music".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bank_form.id = "music_bank".to_string();
        ctrl.save_bank();
        ctrl.rtpc_form = RtpcParamFormState {
            id: "combat".to_string(),
            default_value: "0".to_string(),
            attack: String::new(),
            release: String::new(),
        };
        ctrl.save_rtpc_param();

        // Start a new SmartLoop sound.
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SMART_LOOP_INDEX);
        assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SMART_LOOP_INDEX);
        assert_eq!(format_sound_kind_badge(SoundKind::SmartLoop), "LOOP");
        assert!(!ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
        assert_eq!(
            ctrl.rtpc_section_meta(RtpcEditorContext::Sound)
                .guard_message,
            "SmartLoop sounds do not support inline RTPC bindings — use SmartLoop Magnets instead."
        );

        ctrl.sound_form.id = "music_bed".to_string();
        ctrl.pick_sound_bus_id("music");
        ctrl.pick_sound_bank_id("music_bank");
        ctrl.sound_form.source_path = "wav/music_bed.wav".to_string();
        ctrl.sound_form.priority_index = 1;
        ctrl.sound_form.chunk_loop = true;
        ctrl.sound_form.smart_loop_bpm = "128".to_string();
        ctrl.sound_form.smart_loop_beats_per_bar = "4".to_string();
        ctrl.sound_form.smart_loop_crossfade = "50".to_string();

        // Add two regions (second with preEntry=100ms & tail=250ms).
        ctrl.sound_form.smart_loop_region_id_draft = "intro".to_string();
        ctrl.sound_form.smart_loop_region_start_draft = "0".to_string();
        ctrl.sound_form.smart_loop_region_end_draft = "48000".to_string();
        ctrl.sound_form.smart_loop_region_pre_entry_draft = "0".to_string();
        ctrl.sound_form.smart_loop_region_tail_draft = "0".to_string();
        ctrl.commit_smart_loop_region();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        ctrl.sound_form.smart_loop_region_id_draft = "chorus".to_string();
        ctrl.sound_form.smart_loop_region_start_draft = "48000".to_string();
        ctrl.sound_form.smart_loop_region_end_draft = "84000".to_string();
        ctrl.sound_form.smart_loop_region_pre_entry_draft = "100".to_string();
        ctrl.sound_form.smart_loop_region_tail_draft = "250".to_string();
        ctrl.commit_smart_loop_region();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        // Unsaved regions cannot be renamed via rename_smart_loop_region yet.
        ctrl.select_smart_loop_region("chorus");
        assert!(!ctrl.smart_loop_can_rename_selected_region());

        // Add a magnet with NextGridDivision::Eighth, RTPC condition, and Relative offset mode.
        ctrl.pick_smart_loop_magnet_region("intro");
        ctrl.pick_smart_loop_magnet_target_region("chorus");
        ctrl.sound_form.smart_loop_magnet_quantize_index = QUANTIZE_NEXT_GRID_INDEX;
        ctrl.sound_form.smart_loop_magnet_grid_division_index = GRID_DIVISION_EIGHTH_INDEX;
        ctrl.pick_smart_loop_magnet_cond_param("combat");
        ctrl.sound_form.smart_loop_magnet_cond_operator_index = CONDITION_OP_GTE_INDEX;
        ctrl.sound_form.smart_loop_magnet_cond_value_draft = "0.75".to_string();
        ctrl.sound_form.smart_loop_magnet_cond_hysteresis_draft = "0.05".to_string();
        ctrl.sound_form.smart_loop_magnet_crossfade_draft = "120".to_string();
        ctrl.sound_form.smart_loop_magnet_tail_draft = "80".to_string();
        ctrl.sound_form.smart_loop_magnet_offset_mode_index = SMART_LOOP_OFFSET_RELATIVE_INDEX;
        ctrl.commit_smart_loop_magnet();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let depth_before_save = ctrl.history_state().undo_depth;
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.history_state().undo_depth, depth_before_save + 1);
        assert!(ctrl.selected_deferred_sound_notice().is_empty());

        // Verify saved sound data and inline RTPC guard.
        let saved_sl = ctrl.core.project().unwrap().sounds["music_bed"]
            .smart_loop
            .as_ref()
            .expect("smart_loop config");
        assert_eq!(saved_sl.bpm, Some(128.0));
        assert_eq!(saved_sl.beats_per_bar, Some(4.0));
        assert_eq!(saved_sl.crossfade, Some(50.0));
        assert_eq!(saved_sl.regions.len(), 2);
        assert_eq!(saved_sl.magnets.len(), 1);
        assert_eq!(
            saved_sl.magnets[0].quantize,
            QuantizeType::NextGridDivision {
                division: GridDivision::Eighth
            }
        );
        assert_eq!(
            saved_sl.magnets[0].offset_mode,
            Some(SmartLoopOffsetMode::Relative)
        );
        assert!(!ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);

        // Verify timeline projection (96,000 frames @ 48,000 Hz + non-44.1kHz sample rate note).
        let timeline = ctrl.smart_loop_timeline_view();
        assert_eq!(timeline.wav_frames, Some(96_000));
        assert_eq!(timeline.wav_sample_rate, Some(48_000));
        assert!(timeline.sample_rate_note.contains("48000 Hz"));
        assert_eq!(timeline.lane_count, 1);
        assert_eq!(timeline.segments.len(), 2);
        assert!((timeline.segments[0].start_pct - 0.0).abs() < 1e-5);
        assert!((timeline.segments[0].width_pct - 0.5).abs() < 1e-5);
        assert!((timeline.segments[1].start_pct - 0.5).abs() < 1e-5);
        assert!((timeline.segments[1].width_pct - 0.375).abs() < 1e-5);
        assert!(timeline.segments[1].has_pre_entry);
        assert!(timeline.segments[1].has_tail);
        assert!((timeline.segments[1].pre_width_pct - 0.05).abs() < 1e-4);
        assert!((timeline.segments[1].tail_width_pct - 0.125).abs() < 1e-4);

        // Clicking a timeline region selects it and enables safe Rename Region.
        ctrl.select_smart_loop_region("chorus");
        assert!(ctrl.smart_loop_can_rename_selected_region());
        let timeline_sel = ctrl.smart_loop_timeline_view();
        assert!(timeline_sel.segments[1].selected);
        assert!(!timeline_sel.segments[0].selected);

        // Safe rename region atomically updates magnet references and timeline in 1 Undo step.
        let depth_before_rename = ctrl.history_state().undo_depth;
        ctrl.rename_selected_smart_loop_region("chorus_renamed");
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.history_state().undo_depth, depth_before_rename + 1);
        assert_eq!(
            ctrl.sound_form.smart_loop_selected_region_id.as_deref(),
            Some("chorus_renamed")
        );
        assert_eq!(
            ctrl.smart_loop_region_ids(),
            vec!["chorus_renamed".to_string(), "intro".to_string()]
        );
        let renamed_mag = &ctrl.core.project().unwrap().sounds["music_bed"]
            .smart_loop
            .as_ref()
            .unwrap()
            .magnets[0];
        assert_eq!(renamed_mag.target_region, "chorus_renamed");
        let after_rename_tl = ctrl.smart_loop_timeline_view();
        assert_eq!(after_rename_tl.segments[1].region_id, "chorus_renamed");
        assert!(after_rename_tl.segments[1].selected);

        // Undo/Redo restores region ID, selection, and magnet reference atomically.
        ctrl.undo();
        assert_eq!(
            ctrl.sound_form.smart_loop_selected_region_id.as_deref(),
            Some("chorus")
        );
        assert_eq!(
            ctrl.core.project().unwrap().sounds["music_bed"]
                .smart_loop
                .as_ref()
                .unwrap()
                .magnets[0]
                .target_region,
            "chorus"
        );
        ctrl.redo();
        assert_eq!(
            ctrl.sound_form.smart_loop_selected_region_id.as_deref(),
            Some("chorus_renamed")
        );
        assert_eq!(
            ctrl.core.project().unwrap().sounds["music_bed"]
                .smart_loop
                .as_ref()
                .unwrap()
                .magnets[0]
                .target_region,
            "chorus_renamed"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn m8_1b_scatterer_sync_editing_missing_picker_and_undo_redo() {
        let root = temp_dir("m8-1b-scatterer-sync");
        let wav_dir = root.join("wav");
        fs::create_dir_all(&wav_dir).unwrap();
        fs::write(
            wav_dir.join("bed.wav"),
            make_test_wav(2, 44_100, 16, 44_100),
        )
        .unwrap();
        fs::write(wav_dir.join("hit.wav"), make_test_wav(1, 44_100, 16, 4_410)).unwrap();
        let proj_path = root.join("scatterer_sync.studio.json");

        let mut ctrl = DesktopController::new();
        assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bank_form.id = "core".to_string();
        ctrl.save_bank();

        // Add a Leaf sound and a SmartLoop track.
        ctrl.core
            .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                id: "hit".to_string(),
                bus_id: "master".to_string(),
                asset_stem: None,
                source_path: Some("wav/hit.wav".to_string()),
                bank_id: Some("core".to_string()),
                manifest_priority_high: false,
                is_loop: false,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                voice_priority: None,
                voice_virtualization: None,
                chunk_is_looping: false,
                ducking: None,
                tail: None,
                spatial: None,
                has_panner: None,
            })
            .unwrap();
        ctrl.core
            .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
                id: "bed".to_string(),
                bus_id: "master".to_string(),
                asset_stem: None,
                source_path: Some("wav/bed.wav".to_string()),
                bank_id: Some("core".to_string()),
                manifest_priority_high: true,
                chunk_is_looping: true,
                regions: BTreeMap::from([(
                    "main".to_string(),
                    SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
                )]),
                bpm: Some(120.0),
                beats_per_bar: Some(4.0),
                crossfade: None,
                magnets: Vec::new(),
            })
            .unwrap();
        ctrl.refresh_snapshot("Seeded.", false);

        // Reference track picker includes ONLY SmartLoop sounds (not Leaf "hit").
        assert_eq!(ctrl.available_smart_loop_sound_ids(), vec!["bed"]);

        // Create Scatterer with sync enabled referencing "bed" at NextGridDivision::Sixteenth.
        ctrl.start_new_sound();
        ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
        ctrl.sound_form.id = "rain_sct".to_string();
        ctrl.sound_form.scatterer_sources = vec![ContainerSourceItem::SoundId("hit".to_string())];
        ctrl.sound_form.scatterer_sync_enabled = true;
        ctrl.pick_scatterer_sync_reference_track("bed");
        ctrl.sound_form.scatterer_sync_quantize_index = QUANTIZE_NEXT_GRID_INDEX;
        ctrl.sound_form.scatterer_sync_grid_division_index = GRID_DIVISION_SIXTEENTH_INDEX;
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let sync_1 = ctrl.core.project().unwrap().sounds["rain_sct"]
            .scatterer
            .as_ref()
            .unwrap()
            .sync
            .clone();
        assert_eq!(
            sync_1,
            Some(ScattererSyncConfig {
                quantize: QuantizeType::NextGridDivision {
                    division: GridDivision::Sixteenth
                },
                reference_track_id: "bed".to_string(),
            })
        );

        // Switch to ExactPulse { 240 }.
        ctrl.sound_form.scatterer_sync_quantize_index = QUANTIZE_EXACT_PULSE_INDEX;
        ctrl.sound_form.scatterer_sync_pulse_offset = "240".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(
            ctrl.core.project().unwrap().sounds["rain_sct"]
                .scatterer
                .as_ref()
                .unwrap()
                .sync,
            Some(ScattererSyncConfig {
                quantize: QuantizeType::ExactPulse {
                    pulse_offset: 240.0
                },
                reference_track_id: "bed".to_string(),
            })
        );

        // Verify "(missing)" preservation for a deleted or non-SmartLoop reference.
        ctrl.sound_form.scatterer_sync_reference_track_id = "hit".to_string();
        let picker = ctrl.scatterer_sync_reference_track_picker();
        assert!(picker.is_missing);
        assert_eq!(picker.options[0], "(missing) hit");

        // Disable sync -> saves as None; Undo/Redo toggles cleanly.
        ctrl.sound_form.scatterer_sync_enabled = false;
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert!(
            ctrl.core.project().unwrap().sounds["rain_sct"]
                .scatterer
                .as_ref()
                .unwrap()
                .sync
                .is_none()
        );

        ctrl.undo();
        assert!(ctrl.sound_form.scatterer_sync_enabled);
        assert_eq!(
            ctrl.sound_form.scatterer_sync_reference_track_id,
            "bed".to_string()
        );
        assert_eq!(
            ctrl.sound_form.scatterer_sync_quantize_index,
            QUANTIZE_EXACT_PULSE_INDEX
        );
        assert_eq!(ctrl.sound_form.scatterer_sync_pulse_offset, "240");

        ctrl.redo();
        assert!(!ctrl.sound_form.scatterer_sync_enabled);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn m8_1b_sequencer_ppqn_authoring_clear_and_undo_redo() {
        let mut ctrl = DesktopController::new();
        assert_eq!(ctrl.sequencer_ppqn_index, SEQUENCER_PPQN_UNSET_INDEX);
        assert!(ctrl.core.project().unwrap().sequencer.is_none());

        // No-op apply when already unset does not add history.
        let initial_depth = ctrl.history_state().undo_depth;
        ctrl.apply_sequencer_config();
        assert_eq!(ctrl.history_state().undo_depth, initial_depth);

        for (idx, expected) in [
            (SEQUENCER_PPQN_96_INDEX, SequencerPpqn::Ppqn96),
            (SEQUENCER_PPQN_192_INDEX, SequencerPpqn::Ppqn192),
            (SEQUENCER_PPQN_480_INDEX, SequencerPpqn::Ppqn480),
            (SEQUENCER_PPQN_960_INDEX, SequencerPpqn::Ppqn960),
        ] {
            let depth_before = ctrl.history_state().undo_depth;
            ctrl.sequencer_ppqn_index = idx;
            ctrl.apply_sequencer_config();
            assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
            assert_eq!(ctrl.history_state().undo_depth, depth_before + 1);
            assert_eq!(
                ctrl.core.project().unwrap().sequencer,
                Some(SequencerConfig::new(expected))
            );
            assert_eq!(ctrl.snapshot.sequencer.map(|s| s.ppqn), Some(expected));
        }

        // No-op apply at 960 does not push history.
        let depth_at_960 = ctrl.history_state().undo_depth;
        ctrl.apply_sequencer_config();
        assert_eq!(ctrl.history_state().undo_depth, depth_at_960);

        // Clear back to None in 1 atomic Undo step.
        ctrl.clear_sequencer_config();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.history_state().undo_depth, depth_at_960 + 1);
        assert_eq!(ctrl.sequencer_ppqn_index, SEQUENCER_PPQN_UNSET_INDEX);
        assert!(ctrl.core.project().unwrap().sequencer.is_none());

        // Undo/Redo restores Some(960) and None.
        ctrl.undo();
        assert_eq!(ctrl.sequencer_ppqn_index, SEQUENCER_PPQN_960_INDEX);
        assert_eq!(
            ctrl.core.project().unwrap().sequencer,
            Some(SequencerConfig::new(SequencerPpqn::Ppqn960))
        );
        ctrl.redo();
        assert_eq!(ctrl.sequencer_ppqn_index, SEQUENCER_PPQN_UNSET_INDEX);
        assert!(ctrl.core.project().unwrap().sequencer.is_none());
    }

    #[test]
    fn m8_1b_safe_rename_and_diagnostic_navigation_synchronization() {
        let root = temp_dir("m8-1b-rename-nav");
        let wav_dir = root.join("wav");
        fs::create_dir_all(&wav_dir).unwrap();
        // 48 kHz WAV with 22,050 frames so region endSample=44,100 triggers InvalidSmartLoopRegion
        // and 48 kHz triggers SmartLoopSampleRateQuirk.
        fs::write(
            wav_dir.join("loop_a.wav"),
            make_test_wav(2, 48_000, 16, 22_050),
        )
        .unwrap();
        fs::write(
            wav_dir.join("leaf_a.wav"),
            make_test_wav(1, 44_100, 16, 4_410),
        )
        .unwrap();
        let proj_path = root.join("rename_nav.studio.json");

        let mut ctrl = DesktopController::new();
        assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

        ctrl.bus_form = BusFormState {
            id: "master".to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
        ctrl.bank_form.id = "core".to_string();
        ctrl.save_bank();
        ctrl.rtpc_form = RtpcParamFormState {
            id: "tension".to_string(),
            default_value: "0".to_string(),
            attack: String::new(),
            release: String::new(),
        };
        ctrl.save_rtpc_param();

        ctrl.core
            .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                id: "leaf_a".to_string(),
                bus_id: "master".to_string(),
                asset_stem: None,
                source_path: Some("wav/leaf_a.wav".to_string()),
                bank_id: Some("core".to_string()),
                manifest_priority_high: false,
                is_loop: false,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                voice_priority: None,
                voice_virtualization: None,
                chunk_is_looping: false,
                ducking: None,
                tail: None,
                spatial: None,
                has_panner: None,
            })
            .unwrap();
        ctrl.core
            .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
                id: "loop_a".to_string(),
                bus_id: "master".to_string(),
                asset_stem: None,
                source_path: Some("wav/loop_a.wav".to_string()),
                bank_id: Some("core".to_string()),
                manifest_priority_high: true,
                chunk_is_looping: false,
                regions: BTreeMap::from([
                    (
                        "verse".to_string(),
                        SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
                    ),
                    (
                        "drop".to_string(),
                        SmartLoopRegionInput::new(10_000.0, 20_000.0, 0.0, 0.0),
                    ),
                ]),
                bpm: None,
                beats_per_bar: Some(4.0),
                crossfade: None,
                magnets: vec![SmartLoopMagnetInput {
                    region: "verse".to_string(),
                    target_region: "missing_reg".to_string(),
                    condition: EventActionCondition::new(
                        "tension",
                        ConditionOperator::Gt,
                        0.5,
                        None,
                    ),
                    quantize: QuantizeType::NextBar,
                    transition_region_name: None,
                    crossfade_duration: None,
                    tail_duration: None,
                    offset_mode: None,
                }],
            })
            .unwrap();
        ctrl.core
            .upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
                id: "sct_bad".to_string(),
                sources: vec![ContainerSourceItem::SoundId("leaf_a".to_string())],
                spawn_rate: [100.0, 200.0],
                scatter_distance: None,
                max_polyphony: None,
                sync: Some(ScattererSyncConfig {
                    quantize: QuantizeType::NextBeat,
                    reference_track_id: "leaf_a".to_string(),
                }),
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.core
            .upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
                id: "sct_good".to_string(),
                sources: vec![ContainerSourceItem::SoundId("leaf_a".to_string())],
                spawn_rate: [100.0, 200.0],
                scatter_distance: None,
                max_polyphony: None,
                sync: Some(ScattererSyncConfig {
                    quantize: QuantizeType::NextBeat,
                    reference_track_id: "loop_a".to_string(),
                }),
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                ducking: None,
                tail: None,
            })
            .unwrap();
        ctrl.refresh_snapshot("Seeded M8.1a diagnostics.", false);

        // Diagnostic navigation: InvalidSmartLoopRegion -> selects loop_a & region 'verse'.
        let reg_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.code == "invalid_smart_loop_region" && d.entity_id == "loop_a")
            .expect("invalid_smart_loop_region diagnostic");
        ctrl.active_tab = TAB_BUSES;
        ctrl.navigate_to_diagnostic(reg_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.sound_form.id, "loop_a");
        assert_eq!(
            ctrl.sound_form.smart_loop_selected_region_id.as_deref(),
            Some("verse")
        );

        // Diagnostic navigation: UnknownSmartLoopRegion -> selects loop_a & magnet #0.
        let mag_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.code == "unknown_smart_loop_region" && d.entity_id == "loop_a")
            .expect("unknown_smart_loop_region diagnostic");
        ctrl.navigate_to_diagnostic(mag_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.sound_form.id, "loop_a");
        assert_eq!(ctrl.sound_form.smart_loop_selected_magnet_index, Some(0));

        // Diagnostic navigation: BPM & sample-rate quirks jump to loop_a.
        let bpm_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.code == "smart_loop_missing_bpm_quirk")
            .expect("bpm quirk");
        ctrl.active_tab = TAB_BUSES;
        ctrl.navigate_to_diagnostic(bpm_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.sound_form.id, "loop_a");

        let sr_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.code == "smart_loop_sample_rate_quirk")
            .expect("sample rate quirk");
        ctrl.active_tab = TAB_BUSES;
        ctrl.navigate_to_diagnostic(sr_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.sound_form.id, "loop_a");

        // Diagnostic navigation: ScattererSyncNonSmartLoop -> jumps to sct_bad.
        let sync_idx = ctrl
            .diagnostics
            .iter()
            .position(|d| d.code == "scatterer_sync_non_smart_loop" && d.entity_id == "sct_bad")
            .expect("scatterer_sync_non_smart_loop");
        ctrl.navigate_to_diagnostic(sync_idx);
        assert_eq!(ctrl.active_tab, TAB_SOUNDS);
        assert_eq!(ctrl.sound_form.id, "sct_bad");
        assert!(ctrl.status_banner.contains("musical sync"));

        // Diagnostic navigation: sequencer.ppqn project diagnostic -> jumps to TAB_EXPORT.
        ctrl.diagnostics.push(DiagnosticView {
            severity: "error".to_string(),
            code: "invalid_export_setting".to_string(),
            entity_type: "project".to_string(),
            entity_id: "project".to_string(),
            field_path: "sequencer.ppqn".to_string(),
            message: "Simulated sequencer.ppqn diagnostic".to_string(),
        });
        let seq_diag_idx = ctrl.diagnostics.len() - 1;
        ctrl.active_tab = TAB_SOUNDS;
        ctrl.navigate_to_diagnostic(seq_diag_idx);
        assert_eq!(ctrl.active_tab, TAB_EXPORT);
        assert!(ctrl.status_banner.contains("sequencer"));

        // Safe rename: rename_selected_sound on SmartLoop updates Scatterer.sync reference.
        ctrl.select_sound("loop_a");
        ctrl.rename_selected_sound("loop_main");
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(
            ctrl.core.project().unwrap().sounds["sct_good"]
                .scatterer
                .as_ref()
                .unwrap()
                .sync
                .as_ref()
                .unwrap()
                .reference_track_id,
            "loop_main"
        );

        // Safe rename: rename_selected_rtpc updates SmartLoop magnet condition.param.
        ctrl.select_rtpc_param("tension");
        ctrl.rename_selected_rtpc("heat");
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(
            ctrl.core.project().unwrap().sounds["loop_main"]
                .smart_loop
                .as_ref()
                .unwrap()
                .magnets[0]
                .condition
                .param,
            "heat"
        );

        // Safe rename: rename_selected_smart_loop_region updates SmartLoop magnet region ref.
        ctrl.select_sound("loop_main");
        ctrl.select_smart_loop_region("verse");
        ctrl.rename_selected_smart_loop_region("intro_v2");
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(
            ctrl.core.project().unwrap().sounds["loop_main"]
                .smart_loop
                .as_ref()
                .unwrap()
                .magnets[0]
                .region,
            "intro_v2"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn m8_2a_preserves_transition_regions_music_fsm_and_music_event_actions_non_destructively() {
        use studio_core::operations::{
            MusicFsmInput, MusicStateNode, MusicTransitionEdge, MusicTransitionOptions,
            SmartLoopRegionInput, SmartLoopSoundInput,
        };

        let root = temp_dir("m8-2a-preserve");
        let wav_path = root.join("score.wav");
        fs::write(&wav_path, make_test_wav(2, 44_100, 16, 88_200)).unwrap();
        let stinger_path = root.join("sting.wav");
        fs::write(&stinger_path, make_test_wav(1, 44_100, 16, 22_050)).unwrap();

        let mut ctrl = DesktopController::new();
        ctrl.core.create_project("m8-2a-preserve");
        ctrl.core.set_project_dir(&root);
        ctrl.core
            .upsert_bus_from_input(BusUpsertInput {
                id: "master".to_string(),
                gain: 1.0,
                send_target: None,
                send_gain: None,
                filter: None,
                sidechain: None,
            })
            .unwrap();
        ctrl.core
            .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
                id: "tension".to_string(),
                default_value: Some(0.0),
                attack: Some(50.0),
                release: Some(150.0),
            })
            .unwrap();
        ctrl.core
            .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                id: "sting".to_string(),
                bus_id: "master".to_string(),
                asset_stem: None,
                source_path: Some("sting.wav".to_string()),
                bank_id: Some("music_bank".to_string()),
                manifest_priority_high: false,
                is_loop: false,
                pitch_var: None,
                volume_var: None,
                random_offset: None,
                voice_priority: None,
                voice_virtualization: None,
                chunk_is_looping: false,
                ducking: None,
                tail: None,
                spatial: None,
                has_panner: None,
            })
            .unwrap();
        ctrl.core
            .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
                id: "score".to_string(),
                bus_id: "master".to_string(),
                asset_stem: Some("score".to_string()),
                source_path: Some("score.wav".to_string()),
                bank_id: Some("music_bank".to_string()),
                manifest_priority_high: true,
                chunk_is_looping: true,
                regions: BTreeMap::from([
                    (
                        "explore".to_string(),
                        SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
                    ),
                    (
                        "bridge".to_string(),
                        SmartLoopRegionInput::new(22_050.0, 44_100.0, 0.0, 0.0)
                            .with_is_transition(true),
                    ),
                    (
                        "combat".to_string(),
                        SmartLoopRegionInput::new(44_100.0, 88_200.0, 0.0, 0.0),
                    ),
                ]),
                bpm: Some(120.0),
                beats_per_bar: Some(4.0),
                crossfade: Some(100.0),
                magnets: Vec::new(),
            })
            .unwrap();
        ctrl.core
            .set_music_fsm(MusicFsmInput {
                initial_state: "explore".to_string(),
                global_edges: Vec::new(),
                states: BTreeMap::from([
                    (
                        "explore".to_string(),
                        MusicStateNode {
                            id: "explore".to_string(),
                            sound_id: "score".to_string(),
                            sequencer_region: "explore".to_string(),
                            active_snapshot: None,
                            edges: vec![MusicTransitionEdge {
                                target_state: "combat".to_string(),
                                conditions: vec![EventActionCondition::new(
                                    "tension",
                                    ConditionOperator::Gte,
                                    0.7,
                                    None,
                                )],
                                sync_rule: QuantizeType::NextBar,
                                interruptable: true,
                                crossfade_duration: Some(250.0),
                                transition_region_name: Some("bridge".to_string()),
                                stinger_id: Some("sting".to_string()),
                            }],
                        },
                    ),
                    (
                        "combat".to_string(),
                        MusicStateNode {
                            id: "combat".to_string(),
                            sound_id: "score".to_string(),
                            sequencer_region: "combat".to_string(),
                            active_snapshot: None,
                            edges: Vec::new(),
                        },
                    ),
                ]),
            })
            .unwrap();
        ctrl.core
            .append_event_action(EventActionInput {
                event_id: "ev_start".to_string(),
                action_type: "start_loop".to_string(),
                target: "score".to_string(),
                start_region: Some("explore".to_string()),
                ..Default::default()
            })
            .unwrap();
        ctrl.core
            .append_event_action(EventActionInput {
                event_id: "ev_stop".to_string(),
                action_type: "stop_loop".to_string(),
                target: "score".to_string(),
                ..Default::default()
            })
            .unwrap();
        ctrl.core
            .append_event_action(EventActionInput {
                event_id: "ev_trans".to_string(),
                action_type: "music_transition".to_string(),
                target: "score".to_string(),
                target_region: Some("combat".to_string()),
                transition_region_name: Some("bridge".to_string()),
                transition_options: Some(MusicTransitionOptions {
                    quantize: Some(QuantizeType::NextBar),
                    interruptable: Some(true),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .unwrap();
        ctrl.core
            .append_event_action(EventActionInput {
                event_id: "ev_sting".to_string(),
                action_type: "play_stinger".to_string(),
                target: "sting".to_string(),
                quantize: Some(QuantizeType::Immediate),
                ..Default::default()
            })
            .unwrap();

        ctrl.refresh_snapshot("loaded m8.2a fixture", false);
        let original_fsm = ctrl.core.project().unwrap().music_fsm.clone();
        let original_events = ctrl.core.project().unwrap().events.clone();

        // Editing and re-saving the SmartLoop from the M8.1b form preserves transition_regions.
        ctrl.select_sound("score");
        assert!(
            ctrl.sound_form
                .smart_loop_transition_regions
                .contains("bridge")
        );
        assert!(
            !ctrl
                .sound_form
                .smart_loop_transition_regions
                .contains("explore")
        );
        ctrl.sound_form.smart_loop_bpm = "128".to_string();
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

        let sl = ctrl.core.project().unwrap().sounds["score"]
            .smart_loop
            .as_ref()
            .unwrap();
        assert_eq!(sl.bpm, Some(128.0));
        assert!(sl.transition_regions.contains("bridge"));
        assert!(!sl.transition_regions.contains("explore"));

        // Renaming a region in the form draft carries over its is_transition flag.
        ctrl.select_smart_loop_region("bridge");
        ctrl.sound_form.smart_loop_region_id_draft = "fill".to_string();
        ctrl.commit_smart_loop_region();
        assert!(
            ctrl.sound_form
                .smart_loop_transition_regions
                .contains("fill")
        );
        assert!(
            !ctrl
                .sound_form
                .smart_loop_transition_regions
                .contains("bridge")
        );

        // Undo reverts SmartLoop save without disturbing music_fsm or music event actions.
        ctrl.undo();
        assert_eq!(ctrl.core.project().unwrap().music_fsm, original_fsm);
        assert_eq!(ctrl.core.project().unwrap().events, original_events);

        // Saving and reloading preserves all M8.2a data losslessly.
        let proj_path = root.join("m8_2a.studio.json");
        ctrl.core.save_project_file(&proj_path).unwrap();
        let mut reloaded = DesktopController::new();
        reloaded.project_path_input = proj_path.to_string_lossy().into_owned();
        reloaded.open_project();
        assert!(!reloaded.status_is_error, "{}", reloaded.status_banner);
        assert_eq!(reloaded.core.project().unwrap().music_fsm, original_fsm);
        assert_eq!(reloaded.core.project().unwrap().events, original_events);
        assert!(
            reloaded.core.project().unwrap().sounds["score"]
                .smart_loop
                .as_ref()
                .unwrap()
                .transition_regions
                .contains("bridge")
        );

        // All 4 music event actions remain guarded read-only in the M8.1b event editor.
        for evt_id in ["ev_start", "ev_stop", "ev_trans", "ev_sting"] {
            reloaded.select_event(evt_id);
            reloaded.select_event_action(0);
            assert!(!reloaded.selected_deferred_event_action_notice().is_empty());
            reloaded.save_event_action();
            assert!(reloaded.status_is_error);
            assert!(reloaded.status_banner.contains("read-only"));
        }
        assert_eq!(reloaded.core.project().unwrap().events, original_events);

        let _ = fs::remove_dir_all(&root);
    }
}
