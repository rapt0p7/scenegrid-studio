//! Form draft state structs, dialog action enums, and UI index constants.

use std::collections::{BTreeMap, BTreeSet};

use studio_core::operations::{
    ConditionConfig, ContainerSourceItem, LayerConfig, RtpcBinding, RtpcCurve, RtpcTargetProperty,
    SmartLoopMagnetConfig, SmartLoopRegion,
};

use super::helpers::{
    default_rtpc_points, format_opt_f64, format_rtpc_number, index_from_rtpc_preset,
    index_from_rtpc_target,
};

pub(crate) const TAB_BUSES: i32 = 0;
pub(crate) const TAB_SOUNDS: i32 = 1;
pub(crate) const TAB_BANKS: i32 = 2;
pub(crate) const TAB_SNAPSHOTS: i32 = 3;
pub(crate) const TAB_EVENTS: i32 = 4;
pub(crate) const TAB_ASSETS: i32 = 5;
pub(crate) const TAB_EXPORT: i32 = 6;
pub(crate) const TAB_RTPC: i32 = 7;
pub(crate) const TAB_MUSIC_FSM: i32 = 8;

pub(crate) const MUSIC_FSM_EDGE_SCOPE_STATE: i32 = 0;
pub(crate) const MUSIC_FSM_EDGE_SCOPE_GLOBAL: i32 = 1;

pub(crate) const MUSIC_FSM_VIEW_GRAPH: i32 = 0;
pub(crate) const MUSIC_FSM_VIEW_CARDS: i32 = 1;

pub(crate) const MIXER_SUBVIEW_CONSOLE: i32 = 0;
pub(crate) const MIXER_SUBVIEW_INSPECTOR: i32 = 1;
pub(crate) const MIXER_PREVIEW_BASE_LABEL: &str = "Base Mix (none)";
pub(crate) const MIN_MIXER_FADER_GAIN: f64 = 0.0;
pub(crate) const MAX_MIXER_FADER_GAIN: f64 = 2.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PendingProjectAction {
    NewProject,
    OpenProject(String),
    ReloadProject,
    CloseWindow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OpenProjectDialogAction {
    PromptDialog { initial_path: String },
    OpenDirectly(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SaveProjectDialogAction {
    PromptDialog {
        initial_path: String,
        default_project_name: String,
    },
    SaveDirectly(String),
}

pub(crate) const BUS_FILTER_NONE_INDEX: i32 = 0;
pub(crate) const BUS_FILTER_REVERB_INDEX: i32 = 9;
pub(crate) const SNAP_FILTER_INHERIT_INDEX: i32 = 0;
pub(crate) const SNAP_FILTER_CLEAR_INDEX: i32 = 1;
pub(crate) const SNAP_FILTER_REVERB_INDEX: i32 = 10;
pub(crate) const SNAP_SEND_MODE_MULTIPLY: i32 = 0;
pub(crate) const SNAP_SEND_MODE_REMOVE: i32 = 1;
pub(crate) const DEFAULT_BIQUAD_FREQUENCY: &str = "1000";

pub(crate) const SOUND_SPATIAL_MODE_NONE: i32 = 0;
pub(crate) const SOUND_SPATIAL_MODE_FALSE: i32 = 1;
pub(crate) const SOUND_SPATIAL_MODE_TRUE: i32 = 2;
pub(crate) const SOUND_SPATIAL_MODE_CUSTOM: i32 = 3;

pub(crate) const SPATIAL_DIST_DEFAULT_INDEX: i32 = 0;
pub(crate) const SPATIAL_DIST_LINEAR_INDEX: i32 = 1;
pub(crate) const SPATIAL_DIST_INVERSE_INDEX: i32 = 2;
pub(crate) const SPATIAL_DIST_EXPONENTIAL_INDEX: i32 = 3;

pub(crate) const SPATIAL_PAN_DEFAULT_INDEX: i32 = 0;
pub(crate) const SPATIAL_PAN_HRTF_INDEX: i32 = 1;
pub(crate) const SPATIAL_PAN_EQUALPOWER_INDEX: i32 = 2;

pub(crate) const EVENT_ACTION_PLAY_INDEX: i32 = 0;
pub(crate) const EVENT_ACTION_STOP_INDEX: i32 = 1;
pub(crate) const EVENT_ACTION_PAUSE_INDEX: i32 = 2;
pub(crate) const EVENT_ACTION_RESUME_INDEX: i32 = 3;
pub(crate) const EVENT_ACTION_SET_MIXER_STATE_INDEX: i32 = 4;
pub(crate) const EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX: i32 = 5;
pub(crate) const EVENT_ACTION_REMOVE_MIXER_MODIFIER_INDEX: i32 = 6;
pub(crate) const EVENT_ACTION_TRIGGER_EVENT_INDEX: i32 = 7;
pub(crate) const EVENT_ACTION_LOAD_BANK_INDEX: i32 = 8;
pub(crate) const EVENT_ACTION_UNLOAD_BANK_INDEX: i32 = 9;
pub(crate) const EVENT_ACTION_CANCEL_PENDING_INDEX: i32 = 10;
pub(crate) const EVENT_ACTION_SET_RTPC_INDEX: i32 = 11;
pub(crate) const EVENT_ACTION_START_LOOP_INDEX: i32 = 12;
pub(crate) const EVENT_ACTION_STOP_LOOP_INDEX: i32 = 13;
pub(crate) const EVENT_ACTION_MUSIC_TRANSITION_INDEX: i32 = 14;
pub(crate) const EVENT_ACTION_PLAY_STINGER_INDEX: i32 = 15;

pub(crate) const OPT_QUANTIZE_UNSET_INDEX: i32 = 0;
#[cfg(test)]
pub(crate) const OPT_QUANTIZE_IMMEDIATE_INDEX: i32 = 1;
#[cfg(test)]
pub(crate) const OPT_QUANTIZE_NEXT_BAR_INDEX: i32 = 3;

pub(crate) const TRI_BOOL_UNSET_INDEX: i32 = 0;
pub(crate) const TRI_BOOL_TRUE_INDEX: i32 = 1;
pub(crate) const TRI_BOOL_FALSE_INDEX: i32 = 2;

pub(crate) const BLEND_MODE_UNSET_INDEX: i32 = 0;
pub(crate) const BLEND_MODE_OVERLAP_INDEX: i32 = 1;
pub(crate) const BLEND_MODE_CROSSFADE_INDEX: i32 = 2;

pub(crate) const CONDITION_OP_EQ_INDEX: i32 = 0;
pub(crate) const CONDITION_OP_NE_INDEX: i32 = 1;
pub(crate) const CONDITION_OP_GT_INDEX: i32 = 2;
pub(crate) const CONDITION_OP_GTE_INDEX: i32 = 3;
pub(crate) const CONDITION_OP_LT_INDEX: i32 = 4;
pub(crate) const CONDITION_OP_LTE_INDEX: i32 = 5;

pub(crate) const CANCEL_STOP_ACTIVE_UNSET_INDEX: i32 = 0;
pub(crate) const CANCEL_STOP_ACTIVE_TRUE_INDEX: i32 = 1;
pub(crate) const CANCEL_STOP_ACTIVE_FALSE_INDEX: i32 = 2;

pub(crate) const SOUND_KIND_LEAF_INDEX: i32 = 0;
pub(crate) const SOUND_KIND_CONTAINER_INDEX: i32 = 1;
pub(crate) const SOUND_KIND_LAYERED_INDEX: i32 = 2;
pub(crate) const SOUND_KIND_SWITCH_INDEX: i32 = 3;
pub(crate) const SOUND_KIND_SCATTERER_INDEX: i32 = 4;
pub(crate) const SOUND_KIND_SMART_LOOP_INDEX: i32 = 5;

pub(crate) const QUANTIZE_IMMEDIATE_INDEX: i32 = 0;
pub(crate) const QUANTIZE_NEXT_BEAT_INDEX: i32 = 1;
pub(crate) const QUANTIZE_NEXT_BAR_INDEX: i32 = 2;
pub(crate) const QUANTIZE_NEXT_GRID_INDEX: i32 = 3;
pub(crate) const QUANTIZE_EXACT_PULSE_INDEX: i32 = 4;

pub(crate) const AUDITION_QUANTIZE_IMMEDIATE_INDEX: i32 = 0;
pub(crate) const AUDITION_QUANTIZE_NEXT_BEAT_INDEX: i32 = 1;
pub(crate) const AUDITION_QUANTIZE_NEXT_BAR_INDEX: i32 = 2;
pub(crate) const AUDITION_QUANTIZE_GRID_1_4_INDEX: i32 = 3;
pub(crate) const AUDITION_QUANTIZE_GRID_1_8_INDEX: i32 = 4;
pub(crate) const AUDITION_QUANTIZE_GRID_1_16_INDEX: i32 = 5;
pub(crate) const AUDITION_QUANTIZE_GRID_1_32_INDEX: i32 = 6;
pub(crate) const AUDITION_QUANTIZE_REGION_END_INDEX: i32 = 7;

pub(crate) const GRID_DIVISION_QUARTER_INDEX: i32 = 0;
pub(crate) const GRID_DIVISION_EIGHTH_INDEX: i32 = 1;
pub(crate) const GRID_DIVISION_SIXTEENTH_INDEX: i32 = 2;
pub(crate) const GRID_DIVISION_THIRTY_SECOND_INDEX: i32 = 3;

pub(crate) const SMART_LOOP_OFFSET_UNSET_INDEX: i32 = 0;
pub(crate) const SMART_LOOP_OFFSET_NONE_INDEX: i32 = 1;
pub(crate) const SMART_LOOP_OFFSET_RELATIVE_INDEX: i32 = 2;
pub(crate) const SMART_LOOP_OFFSET_INVERTED_INDEX: i32 = 3;

pub(crate) const SEQUENCER_PPQN_UNSET_INDEX: i32 = 0;
pub(crate) const SEQUENCER_PPQN_96_INDEX: i32 = 1;
pub(crate) const SEQUENCER_PPQN_192_INDEX: i32 = 2;
pub(crate) const SEQUENCER_PPQN_480_INDEX: i32 = 3;
pub(crate) const SEQUENCER_PPQN_960_INDEX: i32 = 4;

pub(crate) const CONSOLE_DEFAULT_SAMPLE_RATE: u32 = 44_100;

pub(crate) const DEFAULT_SCATTERER_SPAWN_MIN: &str = "500";
pub(crate) const DEFAULT_SCATTERER_SPAWN_MAX: &str = "2000";

pub(crate) const CONTAINER_MODE_RANDOM_INDEX: i32 = 0;
pub(crate) const CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX: i32 = 1;
pub(crate) const CONTAINER_MODE_SEQUENCE_INDEX: i32 = 2;

pub(crate) const PICKER_NONE_LABEL: &str = "(none)";
pub(crate) const PICKER_MISSING_PREFIX: &str = "(missing) ";
pub(crate) const PICKER_TRANSITION_PREFIX: &str = "(transition) ";
pub(crate) const PICKER_NON_TRANSITION_PREFIX: &str = "(non-transition) ";

/// Authoring role expected by a `SmartLoop` region reference picker slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegionPickerRole {
    Loop,
    Transition,
}

pub(crate) const DUCKING_SIDECHAIN_SUFFIX: &str = " [SC]";

pub(crate) const RTPC_CONTEXT_BUS: i32 = 0;
pub(crate) const RTPC_CONTEXT_SNAPSHOT_BUS: i32 = 1;
pub(crate) const RTPC_CONTEXT_SOUND: i32 = 2;

pub(crate) const RTPC_TARGET_GAIN_INDEX: i32 = 0;
pub(crate) const RTPC_TARGET_FILTER_FREQ_INDEX: i32 = 1;
pub(crate) const RTPC_TARGET_PAN_INDEX: i32 = 2;
pub(crate) const RTPC_TARGET_PITCH_INDEX: i32 = 3;
pub(crate) const RTPC_TARGET_SEND_LEVEL_INDEX: i32 = 4;

pub(crate) const RTPC_CURVE_MODE_PRESET: i32 = 0;
pub(crate) const RTPC_CURVE_MODE_POINTS: i32 = 1;

pub(crate) const RTPC_PRESET_LINEAR_INDEX: i32 = 0;
pub(crate) const RTPC_PRESET_LOG_INDEX: i32 = 1;
pub(crate) const RTPC_PRESET_EXP_INDEX: i32 = 2;
pub(crate) const RTPC_PRESET_SCURVE_INDEX: i32 = 3;

pub(crate) const RTPC_CANVAS_DEFAULT_LOGICAL_WIDTH: u32 = 720;
pub(crate) const RTPC_CANVAS_DEFAULT_LOGICAL_HEIGHT: u32 = 138;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RtpcEditorContext {
    Bus,
    SnapshotBus,
    Sound,
}

impl RtpcEditorContext {
    pub(crate) const fn from_index(index: i32) -> Option<Self> {
        match index {
            RTPC_CONTEXT_BUS => Some(Self::Bus),
            RTPC_CONTEXT_SNAPSHOT_BUS => Some(Self::SnapshotBus),
            RTPC_CONTEXT_SOUND => Some(Self::Sound),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RtpcPointDraft {
    pub(crate) x: String,
    pub(crate) y: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RtpcBindingEditorState {
    pub(crate) target_index: i32,
    pub(crate) game_param: String,
    pub(crate) send_target_bus: String,
    pub(crate) smoothing: String,
    pub(crate) curve_mode_index: i32,
    pub(crate) preset_type_index: i32,
    pub(crate) preset_min_x: String,
    pub(crate) preset_max_x: String,
    pub(crate) preset_min_y: String,
    pub(crate) preset_max_y: String,
    pub(crate) points: Vec<RtpcPointDraft>,
    pub(crate) points_are_unedited_default: bool,
    pub(crate) probe_u: Option<f64>,
    pub(crate) canvas_width: u32,
    pub(crate) canvas_height: u32,
    pub(crate) canvas_dpr: f64,
}

impl Default for RtpcBindingEditorState {
    fn default() -> Self {
        Self::default_for_target(RtpcTargetProperty::Gain)
    }
}

impl RtpcBindingEditorState {
    pub(crate) fn default_for_target(target: RtpcTargetProperty) -> Self {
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

    pub(crate) fn from_binding(target: RtpcTargetProperty, binding: &RtpcBinding) -> Self {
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

#[derive(Debug, Clone, Default)]
pub(crate) struct BusFormState {
    pub(crate) id: String,
    pub(crate) gain: String,
    pub(crate) send_target: String,
    pub(crate) send_gain: String,
    pub(crate) sidechain_enabled: bool,
    pub(crate) filter_type_index: i32,
    pub(crate) filter_frequency: String,
    pub(crate) filter_q: String,
    pub(crate) filter_reverb_time: String,
    pub(crate) filter_reverb_decay: String,
}

pub(crate) fn default_bus_form() -> BusFormState {
    BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        send_target: String::new(),
        send_gain: "0.5".to_string(),
        ..BusFormState::default()
    }
}

pub(crate) struct ParsedVariation {
    pub(crate) pitch_var: Option<f64>,
    pub(crate) volume_var: Option<f64>,
    pub(crate) random_offset: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SoundFormState {
    pub(crate) kind_index: i32,
    pub(crate) id: String,
    pub(crate) bus_id: String,
    pub(crate) source_path: String,
    pub(crate) stem: String,
    pub(crate) bank_id: String,
    pub(crate) priority_index: i32,
    pub(crate) is_loop: bool,
    pub(crate) chunk_loop: bool,
    pub(crate) pitch_var: String,
    pub(crate) volume_var: String,
    pub(crate) random_offset: String,
    pub(crate) voice_priority: String,
    pub(crate) voice_virt_index: i32,
    pub(crate) tail: String,
    pub(crate) has_panner: bool,
    pub(crate) ducking_enabled: bool,
    pub(crate) ducking_targets: String,
    pub(crate) ducking_intensity: String,
    pub(crate) spatial_mode_index: i32,
    pub(crate) spatial_distance_model_index: i32,
    pub(crate) spatial_panning_model_index: i32,
    pub(crate) spatial_ref_distance: String,
    pub(crate) spatial_max_distance: String,
    pub(crate) spatial_rolloff_factor: String,
    pub(crate) container_mode_index: i32,
    pub(crate) container_sources: Vec<ContainerSourceItem>,
    pub(crate) container_selected_source_index: Option<usize>,
    pub(crate) container_source_id_draft: String,
    pub(crate) container_source_weight_draft: String,
    pub(crate) container_volume_min: String,
    pub(crate) container_volume_max: String,
    pub(crate) container_pitch_min: String,
    pub(crate) container_pitch_max: String,
    pub(crate) layered_layers: Vec<LayerConfig>,
    pub(crate) layered_selected_layer_index: Option<usize>,
    pub(crate) layered_src_draft: String,
    pub(crate) layered_delay_draft: String,
    pub(crate) layered_volume_draft: String,
    pub(crate) layered_rate_draft: String,
    pub(crate) switch_group: String,
    pub(crate) switch_entries: BTreeMap<String, String>,
    pub(crate) switch_selected_entry_key: Option<String>,
    pub(crate) switch_entry_key_draft: String,
    pub(crate) switch_entry_target_draft: String,
    pub(crate) switch_default: String,
    pub(crate) switch_hysteresis: String,
    pub(crate) scatterer_sources: Vec<ContainerSourceItem>,
    pub(crate) scatterer_selected_source_index: Option<usize>,
    pub(crate) scatterer_source_id_draft: String,
    pub(crate) scatterer_source_weight_draft: String,
    pub(crate) scatterer_spawn_min: String,
    pub(crate) scatterer_spawn_max: String,
    pub(crate) scatterer_dist_min: String,
    pub(crate) scatterer_dist_max: String,
    pub(crate) scatterer_max_polyphony: String,
    pub(crate) scatterer_sync_enabled: bool,
    pub(crate) scatterer_sync_reference_track_id: String,
    pub(crate) scatterer_sync_quantize_index: i32,
    pub(crate) scatterer_sync_grid_division_index: i32,
    pub(crate) scatterer_sync_pulse_offset: String,
    pub(crate) smart_loop_bpm: String,
    pub(crate) smart_loop_beats_per_bar: String,
    pub(crate) smart_loop_crossfade: String,
    pub(crate) smart_loop_regions: BTreeMap<String, SmartLoopRegion>,
    /// Studio-only transition region IDs edited via the `Transition Region` checkbox.
    pub(crate) smart_loop_transition_regions: BTreeSet<String>,
    pub(crate) smart_loop_selected_region_id: Option<String>,
    pub(crate) smart_loop_region_id_draft: String,
    pub(crate) smart_loop_region_start_draft: String,
    pub(crate) smart_loop_region_end_draft: String,
    pub(crate) smart_loop_region_pre_entry_draft: String,
    pub(crate) smart_loop_region_tail_draft: String,
    pub(crate) smart_loop_region_is_transition_draft: bool,
    pub(crate) smart_loop_region_rename_input: String,
    pub(crate) smart_loop_magnets: Vec<SmartLoopMagnetConfig>,
    pub(crate) smart_loop_selected_magnet_index: Option<usize>,
    pub(crate) smart_loop_magnet_region_draft: String,
    pub(crate) smart_loop_magnet_target_region_draft: String,
    pub(crate) smart_loop_magnet_transition_region_draft: String,
    pub(crate) smart_loop_magnet_quantize_index: i32,
    pub(crate) smart_loop_magnet_grid_division_index: i32,
    pub(crate) smart_loop_magnet_pulse_offset_draft: String,
    pub(crate) smart_loop_magnet_cond_param_draft: String,
    pub(crate) smart_loop_magnet_cond_operator_index: i32,
    pub(crate) smart_loop_magnet_cond_value_draft: String,
    pub(crate) smart_loop_magnet_cond_hysteresis_draft: String,
    pub(crate) smart_loop_magnet_crossfade_draft: String,
    pub(crate) smart_loop_magnet_tail_draft: String,
    pub(crate) smart_loop_magnet_offset_mode_index: i32,
}

pub(crate) fn default_sound_form() -> SoundFormState {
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
pub(crate) struct BankFormState {
    pub(crate) id: String,
    pub(crate) sounds: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SnapshotFormState {
    pub(crate) id: String,
    pub(crate) bus_id: String,
    pub(crate) gain: String,
    pub(crate) filter_type_index: i32,
    pub(crate) filter_frequency: String,
    pub(crate) filter_q: String,
    pub(crate) filter_reverb_time: String,
    pub(crate) filter_reverb_decay: String,
    pub(crate) send_target: String,
    pub(crate) send_mode_index: i32,
    pub(crate) send_multiplier: String,
}

pub(crate) fn default_snapshot_form() -> SnapshotFormState {
    SnapshotFormState {
        bus_id: "master".to_string(),
        gain: "0.5".to_string(),
        send_multiplier: "1.0".to_string(),
        ..SnapshotFormState::default()
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct EventFormState {
    pub(crate) id: String,
    pub(crate) selected_event_id: String,
    pub(crate) selected_action_index: Option<usize>,
    pub(crate) action_index: i32,
    pub(crate) target: String,
    pub(crate) allow_tail: bool,
    pub(crate) fade_out: String,
    pub(crate) snapshot_name: String,
    pub(crate) modifier_id: String,
    pub(crate) priority: String,
    pub(crate) target_tags: String,
    pub(crate) stop_active_voices_index: i32,
    pub(crate) delay: String,
    pub(crate) probability: String,
    pub(crate) tags: String,
    pub(crate) rtpc_param: String,
    pub(crate) rtpc_value: String,
    pub(crate) condition_enabled: bool,
    pub(crate) condition_param: String,
    pub(crate) condition_operator_index: i32,
    pub(crate) condition_value: String,
    pub(crate) condition_hysteresis: String,
    pub(crate) start_region: String,
    pub(crate) target_region: String,
    pub(crate) transition_region_name: String,
    pub(crate) mt_quantize_index: i32,
    pub(crate) mt_grid_division_index: i32,
    pub(crate) mt_pulse_offset: String,
    pub(crate) mt_quantize_interval: String,
    pub(crate) mt_crossfade_duration: String,
    pub(crate) mt_tail_duration: String,
    pub(crate) mt_interruptable_index: i32,
    pub(crate) mt_offset_mode_index: i32,
    pub(crate) mt_blend_mode_index: i32,
    pub(crate) stinger_quantize_index: i32,
    pub(crate) stinger_grid_division_index: i32,
    pub(crate) stinger_pulse_offset: String,
    pub(crate) stinger_reference_track_id: String,
}

#[derive(Debug, Clone)]
pub(crate) struct MusicFsmFormState {
    pub(crate) state_id: String,
    pub(crate) selected_state_id: Option<String>,
    pub(crate) state_sound_id: String,
    pub(crate) state_sequencer_region: String,
    pub(crate) state_active_snapshot: String,
    pub(crate) edge_scope: i32,
    pub(crate) selected_edge_index: Option<usize>,
    pub(crate) edge_target_state: String,
    pub(crate) edge_sync_rule_index: i32,
    pub(crate) edge_sync_grid_division_index: i32,
    pub(crate) edge_sync_pulse_offset: String,
    pub(crate) edge_transition_region: String,
    pub(crate) edge_stinger_id: String,
    pub(crate) edge_crossfade_duration: String,
    pub(crate) edge_interruptable: bool,
    pub(crate) edge_conditions: Vec<ConditionConfig>,
    pub(crate) selected_condition_index: Option<usize>,
    pub(crate) cond_param_draft: String,
    pub(crate) cond_operator_index: i32,
    pub(crate) cond_value_draft: String,
    pub(crate) cond_hysteresis_draft: String,
}

impl Default for MusicFsmFormState {
    fn default() -> Self {
        Self {
            state_id: String::new(),
            selected_state_id: None,
            state_sound_id: String::new(),
            state_sequencer_region: String::new(),
            state_active_snapshot: String::new(),
            edge_scope: MUSIC_FSM_EDGE_SCOPE_STATE,
            selected_edge_index: None,
            edge_target_state: String::new(),
            edge_sync_rule_index: QUANTIZE_NEXT_BAR_INDEX,
            edge_sync_grid_division_index: GRID_DIVISION_QUARTER_INDEX,
            edge_sync_pulse_offset: String::new(),
            edge_transition_region: String::new(),
            edge_stinger_id: String::new(),
            edge_crossfade_duration: String::new(),
            edge_interruptable: true,
            edge_conditions: Vec::new(),
            selected_condition_index: None,
            cond_param_draft: String::new(),
            cond_operator_index: CONDITION_OP_GTE_INDEX,
            cond_value_draft: "0.5".to_string(),
            cond_hysteresis_draft: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct RtpcParamFormState {
    pub(crate) id: String,
    pub(crate) default_value: String,
    pub(crate) attack: String,
    pub(crate) release: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct AssetFormState {
    pub(crate) stem: String,
    pub(crate) source_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BatchWavImportState {
    pub(crate) auto_create_sounds: bool,
    pub(crate) bus_id: String,
    pub(crate) bank_id: String,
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
