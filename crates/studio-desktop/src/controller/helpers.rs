//! Pure parsing, formatting, reference-picker, filter-matching, and path helpers.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use studio_core::operations::{
    AssetPreviewView, BankView, BiquadFilterType, BusFilterConfig, BusView, ConditionConfig,
    ConditionOperator, ContainerMode, ContainerSourceItem, DiagnosticView, DuckingTarget,
    EventActionView, EventView, GridDivision, LayerConfig, MusicStateNode, MusicTransitionEdge,
    QuantizeType, RenameEntityOutcome, RtpcBindings, RtpcCurve, RtpcCurvePresetType, RtpcParamView,
    RtpcPoint2D, RtpcTargetProperty, SequencerConfigView, SequencerPpqn, SmartLoopMagnetConfig,
    SmartLoopOffsetMode, SmartLoopRegion, SnapshotBusOverrideView, SnapshotFilterOverride,
    SnapshotSendOverride, SnapshotView, SoundKind, SoundView, SpatialDistanceModel,
    SpatialPanningModel, SpatialSetting, TransitionBlendMode,
};

use super::forms::{
    BLEND_MODE_CROSSFADE_INDEX, BLEND_MODE_OVERLAP_INDEX, BLEND_MODE_UNSET_INDEX,
    BUS_FILTER_NONE_INDEX, BUS_FILTER_REVERB_INDEX, CANCEL_STOP_ACTIVE_FALSE_INDEX,
    CANCEL_STOP_ACTIVE_TRUE_INDEX, CANCEL_STOP_ACTIVE_UNSET_INDEX, CONDITION_OP_EQ_INDEX,
    CONDITION_OP_GT_INDEX, CONDITION_OP_GTE_INDEX, CONDITION_OP_LT_INDEX, CONDITION_OP_LTE_INDEX,
    CONDITION_OP_NE_INDEX, CONTAINER_MODE_RANDOM_INDEX, CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX,
    CONTAINER_MODE_SEQUENCE_INDEX, EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX,
    EVENT_ACTION_CANCEL_PENDING_INDEX, EVENT_ACTION_LOAD_BANK_INDEX,
    EVENT_ACTION_MUSIC_TRANSITION_INDEX, EVENT_ACTION_PAUSE_INDEX, EVENT_ACTION_PLAY_INDEX,
    EVENT_ACTION_PLAY_STINGER_INDEX, EVENT_ACTION_REMOVE_MIXER_MODIFIER_INDEX,
    EVENT_ACTION_RESUME_INDEX, EVENT_ACTION_SET_MIXER_STATE_INDEX, EVENT_ACTION_SET_RTPC_INDEX,
    EVENT_ACTION_START_LOOP_INDEX, EVENT_ACTION_STOP_INDEX, EVENT_ACTION_STOP_LOOP_INDEX,
    EVENT_ACTION_TRIGGER_EVENT_INDEX, EVENT_ACTION_UNLOAD_BANK_INDEX, GRID_DIVISION_EIGHTH_INDEX,
    GRID_DIVISION_QUARTER_INDEX, GRID_DIVISION_SIXTEENTH_INDEX, GRID_DIVISION_THIRTY_SECOND_INDEX,
    OPT_QUANTIZE_UNSET_INDEX, PICKER_MISSING_PREFIX, PICKER_NON_TRANSITION_PREFIX,
    PICKER_NONE_LABEL, PICKER_TRANSITION_PREFIX, QUANTIZE_EXACT_PULSE_INDEX,
    QUANTIZE_IMMEDIATE_INDEX, QUANTIZE_NEXT_BAR_INDEX, QUANTIZE_NEXT_BEAT_INDEX,
    QUANTIZE_NEXT_GRID_INDEX, RTPC_CURVE_MODE_POINTS, RTPC_PRESET_EXP_INDEX,
    RTPC_PRESET_LINEAR_INDEX, RTPC_PRESET_LOG_INDEX, RTPC_PRESET_SCURVE_INDEX,
    RTPC_TARGET_FILTER_FREQ_INDEX, RTPC_TARGET_GAIN_INDEX, RTPC_TARGET_PAN_INDEX,
    RTPC_TARGET_PITCH_INDEX, RTPC_TARGET_SEND_LEVEL_INDEX, RegionPickerRole,
    RtpcBindingEditorState, RtpcEditorContext, RtpcPointDraft, SEQUENCER_PPQN_96_INDEX,
    SEQUENCER_PPQN_192_INDEX, SEQUENCER_PPQN_480_INDEX, SEQUENCER_PPQN_960_INDEX,
    SEQUENCER_PPQN_UNSET_INDEX, SMART_LOOP_OFFSET_INVERTED_INDEX, SMART_LOOP_OFFSET_NONE_INDEX,
    SMART_LOOP_OFFSET_RELATIVE_INDEX, SMART_LOOP_OFFSET_UNSET_INDEX, SNAP_FILTER_CLEAR_INDEX,
    SNAP_FILTER_INHERIT_INDEX, SNAP_FILTER_REVERB_INDEX, SOUND_KIND_CONTAINER_INDEX,
    SOUND_KIND_LAYERED_INDEX, SOUND_KIND_LEAF_INDEX, SOUND_KIND_SCATTERER_INDEX,
    SOUND_KIND_SMART_LOOP_INDEX, SOUND_KIND_SWITCH_INDEX, SOUND_SPATIAL_MODE_CUSTOM,
    SOUND_SPATIAL_MODE_FALSE, SOUND_SPATIAL_MODE_NONE, SOUND_SPATIAL_MODE_TRUE,
    SPATIAL_DIST_DEFAULT_INDEX, SPATIAL_DIST_EXPONENTIAL_INDEX, SPATIAL_DIST_INVERSE_INDEX,
    SPATIAL_DIST_LINEAR_INDEX, SPATIAL_PAN_DEFAULT_INDEX, SPATIAL_PAN_EQUALPOWER_INDEX,
    SPATIAL_PAN_HRTF_INDEX, TRI_BOOL_FALSE_INDEX, TRI_BOOL_TRUE_INDEX, TRI_BOOL_UNSET_INDEX,
};
use super::views::ReferencePickerOptions;

pub(crate) const fn rtpc_target_from_index(index: i32) -> Option<RtpcTargetProperty> {
    match index {
        RTPC_TARGET_GAIN_INDEX => Some(RtpcTargetProperty::Gain),
        RTPC_TARGET_FILTER_FREQ_INDEX => Some(RtpcTargetProperty::FilterFrequency),
        RTPC_TARGET_PAN_INDEX => Some(RtpcTargetProperty::Pan),
        RTPC_TARGET_PITCH_INDEX => Some(RtpcTargetProperty::Pitch),
        RTPC_TARGET_SEND_LEVEL_INDEX => Some(RtpcTargetProperty::SendLevel),
        _ => None,
    }
}

pub(crate) const fn index_from_rtpc_target(target: RtpcTargetProperty) -> i32 {
    match target {
        RtpcTargetProperty::Gain => RTPC_TARGET_GAIN_INDEX,
        RtpcTargetProperty::FilterFrequency => RTPC_TARGET_FILTER_FREQ_INDEX,
        RtpcTargetProperty::Pan => RTPC_TARGET_PAN_INDEX,
        RtpcTargetProperty::Pitch => RTPC_TARGET_PITCH_INDEX,
        RtpcTargetProperty::SendLevel => RTPC_TARGET_SEND_LEVEL_INDEX,
    }
}

pub(crate) const fn rtpc_preset_from_index(index: i32) -> Option<RtpcCurvePresetType> {
    match index {
        RTPC_PRESET_LINEAR_INDEX => Some(RtpcCurvePresetType::Linear),
        RTPC_PRESET_LOG_INDEX => Some(RtpcCurvePresetType::Logarithmic),
        RTPC_PRESET_EXP_INDEX => Some(RtpcCurvePresetType::Exponential),
        RTPC_PRESET_SCURVE_INDEX => Some(RtpcCurvePresetType::SCurve),
        _ => None,
    }
}

pub(crate) const fn index_from_rtpc_preset(preset: RtpcCurvePresetType) -> i32 {
    match preset {
        RtpcCurvePresetType::Linear => RTPC_PRESET_LINEAR_INDEX,
        RtpcCurvePresetType::Logarithmic => RTPC_PRESET_LOG_INDEX,
        RtpcCurvePresetType::Exponential => RTPC_PRESET_EXP_INDEX,
        RtpcCurvePresetType::SCurve => RTPC_PRESET_SCURVE_INDEX,
    }
}

pub(crate) fn default_rtpc_points() -> Vec<RtpcPointDraft> {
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

pub(crate) fn grid_division_from_index(index: i32) -> Result<GridDivision, String> {
    match index {
        GRID_DIVISION_QUARTER_INDEX => Ok(GridDivision::Quarter),
        GRID_DIVISION_EIGHTH_INDEX => Ok(GridDivision::Eighth),
        GRID_DIVISION_SIXTEENTH_INDEX => Ok(GridDivision::Sixteenth),
        GRID_DIVISION_THIRTY_SECOND_INDEX => Ok(GridDivision::ThirtySecond),
        other => Err(format!("Invalid grid division index {other}.")),
    }
}

pub(crate) const fn index_from_grid_division(division: GridDivision) -> i32 {
    match division {
        GridDivision::Quarter => GRID_DIVISION_QUARTER_INDEX,
        GridDivision::Eighth => GRID_DIVISION_EIGHTH_INDEX,
        GridDivision::Sixteenth => GRID_DIVISION_SIXTEENTH_INDEX,
        GridDivision::ThirtySecond => GRID_DIVISION_THIRTY_SECOND_INDEX,
    }
}

pub(crate) fn parse_quantize_from_fields(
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

pub(crate) fn decompose_quantize(q: QuantizeType) -> (i32, i32, String) {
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
pub(crate) fn format_quantize_summary(q: QuantizeType) -> String {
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

pub(crate) fn offset_mode_from_index(index: i32) -> Result<Option<SmartLoopOffsetMode>, String> {
    match index {
        SMART_LOOP_OFFSET_UNSET_INDEX => Ok(None),
        SMART_LOOP_OFFSET_NONE_INDEX => Ok(Some(SmartLoopOffsetMode::None)),
        SMART_LOOP_OFFSET_RELATIVE_INDEX => Ok(Some(SmartLoopOffsetMode::Relative)),
        SMART_LOOP_OFFSET_INVERTED_INDEX => Ok(Some(SmartLoopOffsetMode::Inverted)),
        other => Err(format!("Invalid SmartLoop offset mode index {other}.")),
    }
}

pub(crate) const fn index_from_offset_mode(mode: Option<SmartLoopOffsetMode>) -> i32 {
    match mode {
        None => SMART_LOOP_OFFSET_UNSET_INDEX,
        Some(SmartLoopOffsetMode::None) => SMART_LOOP_OFFSET_NONE_INDEX,
        Some(SmartLoopOffsetMode::Relative) => SMART_LOOP_OFFSET_RELATIVE_INDEX,
        Some(SmartLoopOffsetMode::Inverted) => SMART_LOOP_OFFSET_INVERTED_INDEX,
    }
}

pub(crate) fn parse_optional_quantize_from_fields(
    opt_quantize_index: i32,
    grid_div_index: i32,
    pulse_offset_raw: &str,
    label: &str,
) -> Result<Option<QuantizeType>, String> {
    if opt_quantize_index == OPT_QUANTIZE_UNSET_INDEX {
        return Ok(None);
    }
    let quantize_index = opt_quantize_index - 1;
    parse_quantize_from_fields(quantize_index, grid_div_index, pulse_offset_raw, label).map(Some)
}

pub(crate) fn decompose_optional_quantize(q: Option<QuantizeType>) -> (i32, i32, String) {
    match q {
        None => (
            OPT_QUANTIZE_UNSET_INDEX,
            GRID_DIVISION_QUARTER_INDEX,
            String::new(),
        ),
        Some(q) => {
            let (idx, div, pulse) = decompose_quantize(q);
            (idx + 1, div, pulse)
        }
    }
}

pub(crate) fn tri_bool_from_index(index: i32, label: &str) -> Result<Option<bool>, String> {
    match index {
        TRI_BOOL_UNSET_INDEX => Ok(None),
        TRI_BOOL_TRUE_INDEX => Ok(Some(true)),
        TRI_BOOL_FALSE_INDEX => Ok(Some(false)),
        other => Err(format!("Invalid {label} index {other}.")),
    }
}

pub(crate) const fn index_from_tri_bool(value: Option<bool>) -> i32 {
    match value {
        None => TRI_BOOL_UNSET_INDEX,
        Some(true) => TRI_BOOL_TRUE_INDEX,
        Some(false) => TRI_BOOL_FALSE_INDEX,
    }
}

pub(crate) fn blend_mode_from_index(index: i32) -> Result<Option<TransitionBlendMode>, String> {
    match index {
        BLEND_MODE_UNSET_INDEX => Ok(None),
        BLEND_MODE_OVERLAP_INDEX => Ok(Some(TransitionBlendMode::Overlap)),
        BLEND_MODE_CROSSFADE_INDEX => Ok(Some(TransitionBlendMode::Crossfade)),
        other => Err(format!("Invalid blend mode index {other}.")),
    }
}

pub(crate) const fn index_from_blend_mode(mode: Option<TransitionBlendMode>) -> i32 {
    match mode {
        None => BLEND_MODE_UNSET_INDEX,
        Some(TransitionBlendMode::Overlap) => BLEND_MODE_OVERLAP_INDEX,
        Some(TransitionBlendMode::Crossfade) => BLEND_MODE_CROSSFADE_INDEX,
    }
}

/// Formats a compact transition edge chip for Music FSM state cards and the global edge strip.
pub(crate) fn format_music_edge_chip(edge: &MusicTransitionEdge) -> String {
    let mut parts = vec![format!(
        "→ {} [{}]",
        edge.target_state,
        format_quantize_summary(edge.sync_rule)
    )];
    if let Some(ref tr) = edge.transition_region_name
        && !tr.is_empty()
    {
        parts.push(format!("via {tr}"));
    }
    if let Some(ref stinger) = edge.stinger_id
        && !stinger.is_empty()
    {
        parts.push(format!("stinger:{stinger}"));
    }
    parts.join(" ")
}

/// Formats one `MusicTransitionEdge` for the Music FSM Edges list.
pub(crate) fn format_music_edge_summary(edge: &MusicTransitionEdge) -> String {
    let mut details = vec![format_quantize_summary(edge.sync_rule)];
    if let Some(ref tr) = edge.transition_region_name
        && !tr.is_empty()
    {
        details.push(format!("via {tr}"));
    }
    if let Some(ref stinger) = edge.stinger_id
        && !stinger.is_empty()
    {
        details.push(format!("stinger={stinger}"));
    }
    if let Some(cf) = edge.crossfade_duration {
        details.push(format!("xfade={}ms", format_delay_ms_display(cf)));
    }
    details.push(if edge.interruptable {
        "interruptable".to_string()
    } else {
        "non-interruptable".to_string()
    });
    let cond_summary = if edge.conditions.is_empty() {
        "ALWAYS (empty conditions)".to_string()
    } else {
        edge.conditions
            .iter()
            .map(format_condition_summary)
            .collect::<Vec<_>>()
            .join(" && ")
    };
    format!(
        "→ {} [{}] if {}",
        edge.target_state,
        details.join(", "),
        cond_summary
    )
}

/// Formats one `ConditionConfig` predicate compactly.
pub(crate) fn format_condition_summary(cond: &ConditionConfig) -> String {
    match cond.hysteresis {
        Some(h) => format!(
            "{} {} {} (hyst={h})",
            cond.param,
            cond.operator.as_str(),
            cond.value
        ),
        None => format!("{} {} {}", cond.param, cond.operator.as_str(), cond.value),
    }
}

pub(crate) fn sequencer_ppqn_from_index(index: i32) -> Result<Option<SequencerPpqn>, String> {
    match index {
        SEQUENCER_PPQN_UNSET_INDEX => Ok(None),
        SEQUENCER_PPQN_96_INDEX => Ok(Some(SequencerPpqn::Ppqn96)),
        SEQUENCER_PPQN_192_INDEX => Ok(Some(SequencerPpqn::Ppqn192)),
        SEQUENCER_PPQN_480_INDEX => Ok(Some(SequencerPpqn::Ppqn480)),
        SEQUENCER_PPQN_960_INDEX => Ok(Some(SequencerPpqn::Ppqn960)),
        other => Err(format!("Invalid sequencer PPQN index {other}.")),
    }
}

pub(crate) const fn index_from_sequencer_config(seq: Option<SequencerConfigView>) -> i32 {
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

pub(crate) fn format_sample_display(value: f64) -> String {
    if value.is_finite() && value >= 0.0 && value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}

/// Formats one `SmartLoopRegion` entry for the Regions list.
pub(crate) fn format_smart_loop_region_summary(region: &SmartLoopRegion) -> String {
    format!(
        "[{} .. {}] | pre: {} ms | tail: {} ms",
        format_sample_display(region.start_sample),
        format_sample_display(region.end_sample),
        format_delay_ms_display(region.pre_entry),
        format_delay_ms_display(region.tail),
    )
}

/// Formats one `SmartLoopMagnetConfig` transition rule for the Magnets list.
pub(crate) fn format_smart_loop_magnet_summary(magnet: &SmartLoopMagnetConfig) -> String {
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

pub(crate) const fn biquad_type_from_index(index: i32) -> Option<BiquadFilterType> {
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

pub(crate) const fn index_from_bus_filter(filter: Option<&BusFilterConfig>) -> i32 {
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

pub(crate) const fn snapshot_biquad_type_from_index(index: i32) -> Option<BiquadFilterType> {
    if index >= 2 && index <= 9 {
        biquad_type_from_index(index - 1)
    } else {
        None
    }
}

pub(crate) const fn index_from_snapshot_filter(filter: &SnapshotFilterOverride) -> i32 {
    match filter {
        SnapshotFilterOverride::Inherit => SNAP_FILTER_INHERIT_INDEX,
        SnapshotFilterOverride::Clear => SNAP_FILTER_CLEAR_INDEX,
        SnapshotFilterOverride::Set(cfg) => match cfg {
            BusFilterConfig::Biquad { .. } => index_from_bus_filter(Some(cfg)) + 1,
            BusFilterConfig::Reverb { .. } => SNAP_FILTER_REVERB_INDEX,
        },
    }
}

pub(crate) const fn index_from_spatial_setting(spatial: Option<&SpatialSetting>) -> i32 {
    match spatial {
        None => SOUND_SPATIAL_MODE_NONE,
        Some(SpatialSetting::Bool(false)) => SOUND_SPATIAL_MODE_FALSE,
        Some(SpatialSetting::Bool(true)) => SOUND_SPATIAL_MODE_TRUE,
        Some(SpatialSetting::Config(_)) => SOUND_SPATIAL_MODE_CUSTOM,
    }
}

pub(crate) const fn index_from_spatial_distance_model(model: Option<SpatialDistanceModel>) -> i32 {
    match model {
        None => SPATIAL_DIST_DEFAULT_INDEX,
        Some(SpatialDistanceModel::Linear) => SPATIAL_DIST_LINEAR_INDEX,
        Some(SpatialDistanceModel::Inverse) => SPATIAL_DIST_INVERSE_INDEX,
        Some(SpatialDistanceModel::Exponential) => SPATIAL_DIST_EXPONENTIAL_INDEX,
    }
}

pub(crate) fn spatial_distance_model_from_index(
    index: i32,
) -> Result<Option<SpatialDistanceModel>, String> {
    match index {
        SPATIAL_DIST_DEFAULT_INDEX => Ok(None),
        SPATIAL_DIST_LINEAR_INDEX => Ok(Some(SpatialDistanceModel::Linear)),
        SPATIAL_DIST_INVERSE_INDEX => Ok(Some(SpatialDistanceModel::Inverse)),
        SPATIAL_DIST_EXPONENTIAL_INDEX => Ok(Some(SpatialDistanceModel::Exponential)),
        other => Err(format!("Invalid spatial distance model index {other}.")),
    }
}

pub(crate) const fn index_from_spatial_panning_model(model: Option<SpatialPanningModel>) -> i32 {
    match model {
        None => SPATIAL_PAN_DEFAULT_INDEX,
        Some(SpatialPanningModel::Hrtf) => SPATIAL_PAN_HRTF_INDEX,
        Some(SpatialPanningModel::Equalpower) => SPATIAL_PAN_EQUALPOWER_INDEX,
    }
}

pub(crate) fn spatial_panning_model_from_index(
    index: i32,
) -> Result<Option<SpatialPanningModel>, String> {
    match index {
        SPATIAL_PAN_DEFAULT_INDEX => Ok(None),
        SPATIAL_PAN_HRTF_INDEX => Ok(Some(SpatialPanningModel::Hrtf)),
        SPATIAL_PAN_EQUALPOWER_INDEX => Ok(Some(SpatialPanningModel::Equalpower)),
        other => Err(format!("Invalid spatial panning model index {other}.")),
    }
}

/// Formats any M1, M3, or deferred `EventActionView` (plus action-level metadata) for UI lists.
pub(crate) fn format_event_action_summary(action: &EventActionView) -> String {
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
        "start_loop" => {
            if let Some(ref reg) = action.start_region
                && !reg.is_empty()
            {
                format!("start_loop({}, region={reg})", action.target)
            } else {
                format!("start_loop({})", action.target)
            }
        }
        "stop_loop" => format!("stop_loop({})", action.target),
        "music_transition" => {
            let target_region = action.target_region.as_deref().unwrap_or("");
            if let Some(ref tr) = action.transition_region_name
                && !tr.is_empty()
            {
                details.push(format!("via={tr}"));
            }
            if let Some(ref opts) = action.transition_options {
                if let Some(q) = opts.quantize {
                    details.push(format!("q={}", format_quantize_summary(q)));
                }
                if let Some(interval) = opts.quantize_interval {
                    details.push(format!("interval={interval}"));
                }
                if let Some(cf) = opts.crossfade_duration {
                    details.push(format!("xfade={}ms", format_delay_ms_display(cf)));
                }
                if let Some(tail) = opts.tail_duration {
                    details.push(format!("tail={}ms", format_delay_ms_display(tail)));
                }
                if let Some(interruptable) = opts.interruptable {
                    details.push(format!("interruptable={interruptable}"));
                }
                if let Some(offset_mode) = opts.offset_mode {
                    details.push(format!("offset={}", offset_mode.as_str()));
                }
                if let Some(blend_mode) = opts.blend_mode {
                    details.push(format!("blend={}", blend_mode.as_str()));
                }
            }
            format!("music_transition({} → {target_region})", action.target)
        }
        "play_stinger" => {
            if let Some(q) = action.quantize {
                details.push(format!("q={}", format_quantize_summary(q)));
            }
            if let Some(ref ref_track) = action.reference_track_id
                && !ref_track.is_empty()
            {
                details.push(format!("ref={ref_track}"));
            }
            format!("play_stinger({})", action.target)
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

pub(crate) fn event_action_type_from_index(index: i32) -> Result<&'static str, String> {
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
        EVENT_ACTION_START_LOOP_INDEX => Ok("start_loop"),
        EVENT_ACTION_STOP_LOOP_INDEX => Ok("stop_loop"),
        EVENT_ACTION_MUSIC_TRANSITION_INDEX => Ok("music_transition"),
        EVENT_ACTION_PLAY_STINGER_INDEX => Ok("play_stinger"),
        other => Err(format!("Invalid event action type index {other}.")),
    }
}

pub(crate) fn index_from_event_action_type(action_type: &str) -> Option<i32> {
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
        "start_loop" => Some(EVENT_ACTION_START_LOOP_INDEX),
        "stop_loop" => Some(EVENT_ACTION_STOP_LOOP_INDEX),
        "music_transition" => Some(EVENT_ACTION_MUSIC_TRANSITION_INDEX),
        "play_stinger" => Some(EVENT_ACTION_PLAY_STINGER_INDEX),
        _ => None,
    }
}

pub(crate) fn condition_operator_from_index(index: i32) -> Result<ConditionOperator, String> {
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

pub(crate) const fn index_from_condition_operator(op: ConditionOperator) -> i32 {
    match op {
        ConditionOperator::Eq => CONDITION_OP_EQ_INDEX,
        ConditionOperator::Ne => CONDITION_OP_NE_INDEX,
        ConditionOperator::Gt => CONDITION_OP_GT_INDEX,
        ConditionOperator::Gte => CONDITION_OP_GTE_INDEX,
        ConditionOperator::Lt => CONDITION_OP_LT_INDEX,
        ConditionOperator::Lte => CONDITION_OP_LTE_INDEX,
    }
}

pub(crate) fn is_supported_event_action_type(action_type: &str) -> bool {
    index_from_event_action_type(action_type).is_some()
}

pub(crate) const fn index_from_stop_active_voices(value: Option<bool>) -> i32 {
    match value {
        None => CANCEL_STOP_ACTIVE_UNSET_INDEX,
        Some(true) => CANCEL_STOP_ACTIVE_TRUE_INDEX,
        Some(false) => CANCEL_STOP_ACTIVE_FALSE_INDEX,
    }
}

pub(crate) fn stop_active_voices_from_index(index: i32) -> Result<Option<bool>, String> {
    match index {
        CANCEL_STOP_ACTIVE_UNSET_INDEX => Ok(None),
        CANCEL_STOP_ACTIVE_TRUE_INDEX => Ok(Some(true)),
        CANCEL_STOP_ACTIVE_FALSE_INDEX => Ok(Some(false)),
        other => Err(format!(
            "Invalid cancel_pending stopActiveVoices index {other}."
        )),
    }
}

pub(crate) fn event_action_display_target(action: &EventActionView) -> String {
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
pub(crate) fn format_sound_m3_summary(sound: &SoundView) -> String {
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
pub(crate) fn format_sound_bus_display(sound: &SoundView) -> String {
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
pub(crate) fn format_sound_stem_display(sound: &SoundView) -> String {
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
pub(crate) fn format_sound_explorer_subtitle(sound: &SoundView) -> String {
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
pub(crate) const fn format_sound_kind_badge(kind: SoundKind) -> &'static str {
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
pub(crate) const fn format_sound_locked_kind_badge(kind: SoundKind) -> &'static str {
    match kind {
        SoundKind::Leaf => "LEAF",
        _ => format_sound_kind_badge(kind),
    }
}

/// Human-readable kind label shown next to the locked kind badge when editing an existing sound.
pub(crate) const fn format_sound_locked_kind_label(kind: SoundKind) -> &'static str {
    match kind {
        SoundKind::Leaf => "Leaf Sound",
        SoundKind::Container => "Container",
        SoundKind::Layered => "Layered",
        SoundKind::Switch => "Switch",
        SoundKind::Scatterer => "Scatterer",
        SoundKind::SmartLoop => "SmartLoop",
    }
}

pub(crate) const fn index_from_sound_kind(kind: SoundKind) -> i32 {
    match kind {
        SoundKind::Leaf => SOUND_KIND_LEAF_INDEX,
        SoundKind::Container => SOUND_KIND_CONTAINER_INDEX,
        SoundKind::Layered => SOUND_KIND_LAYERED_INDEX,
        SoundKind::Switch => SOUND_KIND_SWITCH_INDEX,
        SoundKind::Scatterer => SOUND_KIND_SCATTERER_INDEX,
        SoundKind::SmartLoop => SOUND_KIND_SMART_LOOP_INDEX,
    }
}

pub(crate) const fn is_editable_sound_kind(kind: SoundKind) -> bool {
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

pub(crate) const fn index_from_container_mode(mode: ContainerMode) -> i32 {
    match mode {
        ContainerMode::Random => CONTAINER_MODE_RANDOM_INDEX,
        ContainerMode::RandomNoRepeat => CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX,
        ContainerMode::Sequence => CONTAINER_MODE_SEQUENCE_INDEX,
    }
}

pub(crate) fn container_mode_from_index(index: i32) -> Result<ContainerMode, String> {
    match index {
        CONTAINER_MODE_RANDOM_INDEX => Ok(ContainerMode::Random),
        CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX => Ok(ContainerMode::RandomNoRepeat),
        CONTAINER_MODE_SEQUENCE_INDEX => Ok(ContainerMode::Sequence),
        other => Err(format!("Invalid container mode index {other}.")),
    }
}

pub(crate) fn format_decimal_display(value: f64) -> String {
    if value.is_finite() && (value - value.trunc()).abs() < 1e-9 {
        format!("{value:.1}")
    } else {
        value.to_string()
    }
}

pub(crate) fn format_delay_ms_display(delay: f64) -> String {
    if delay.is_finite() && (delay - delay.trunc()).abs() < 1e-9 {
        format!("{delay:.0}")
    } else {
        delay.to_string()
    }
}

/// Formats a single `ContainerSourceItem` for the Container Sources draft list.
pub(crate) fn format_container_source_summary(item: &ContainerSourceItem) -> String {
    match item {
        ContainerSourceItem::SoundId(id) => id.clone(),
        ContainerSourceItem::Weighted { id, weight } => {
            format!("{id} (w: {})", format_decimal_display(*weight))
        }
    }
}

/// Formats a single `LayerConfig` for the Layered Layers draft list.
pub(crate) fn format_layered_layer_summary(layer: &LayerConfig) -> String {
    format!(
        "src: {} | delay: {} ms | vol: {} | rate: {}",
        layer.src,
        format_delay_ms_display(layer.delay),
        format_decimal_display(layer.volume),
        format_decimal_display(layer.rate)
    )
}

/// Formats a concrete `BusFilterConfig` for bus and snapshot summaries.
pub(crate) fn format_filter_config_summary(filter: &BusFilterConfig) -> String {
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
pub(crate) fn format_bus_filter_summary(filter: Option<&BusFilterConfig>) -> String {
    filter.map_or_else(|| "none".to_string(), format_filter_config_summary)
}

/// Formats a tri-state snapshot bus filter override.
pub(crate) fn format_snapshot_filter_summary(filter: &SnapshotFilterOverride) -> String {
    match filter {
        SnapshotFilterOverride::Inherit => "inherit".to_string(),
        SnapshotFilterOverride::Clear => "clear (null)".to_string(),
        SnapshotFilterOverride::Set(cfg) => format_filter_config_summary(cfg),
    }
}

/// Formats a single snapshot send override value for the send override list.
pub(crate) fn format_snapshot_send_value(send: SnapshotSendOverride) -> String {
    match send {
        SnapshotSendOverride::Set(val) => format!("x{val}"),
        SnapshotSendOverride::Remove => "remove base send (null)".to_string(),
    }
}

/// Formats a bus override's snapshot send overrides as a compact comma-separated summary.
pub(crate) fn format_snapshot_sends_summary(sends: &[(String, SnapshotSendOverride)]) -> String {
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
pub(crate) fn format_snapshot_bus_override_summary(bo: &SnapshotBusOverrideView) -> String {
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
pub(crate) fn format_snapshot_row_summary(snap: &SnapshotView) -> String {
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

/// Formats a linear bus gain into a compact `linear  dB` readout (`0.00  -inf dB`, `1.00  0.0 dB`).
pub(crate) fn format_mixer_gain_label(gain: f64) -> String {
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

pub(crate) fn format_compact_number(val: f64) -> String {
    let rounded = (val * 100.0).round() / 100.0;
    let s = format!("{rounded:.2}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

pub(crate) fn format_compact_mixer_filter_detail(filter: &BusFilterConfig) -> String {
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

pub(crate) fn resolve_mixer_sends_summary(
    bus: &BusView,
    bus_override: Option<&SnapshotBusOverrideView>,
) -> String {
    let mut parts = Vec::new();
    let mut seen_targets = BTreeSet::<&str>::new();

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

pub(crate) fn format_rename_banner(entity_label: &str, outcome: &RenameEntityOutcome) -> String {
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

pub(crate) fn parse_rename_history_label(label: &str) -> Option<(&str, &str, &str)> {
    let rest = label.strip_prefix("Rename ")?;
    let (kind, ids_part) = rest.split_once(" '")?;
    let ids_inner = ids_part.strip_suffix('\'')?;
    let (old_id, new_id) = ids_inner.split_once("' -> '")?;
    Some((kind, old_id, new_id))
}

pub(crate) fn parse_smart_loop_region_rename_history_label(
    label: &str,
) -> Option<(&str, &str, &str)> {
    let rest = label.strip_prefix("Rename smart_loop '")?;
    let (sound_id, after_sound) = rest.split_once("' region '")?;
    let ids_inner = after_sound.strip_suffix('\'')?;
    let (old_id, new_id) = ids_inner.split_once("' -> '")?;
    Some((sound_id, old_id, new_id))
}

pub(crate) fn build_reference_picker_options(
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

pub(crate) fn decode_reference_picker_selection(
    selection: &str,
    available_ids: &[String],
) -> String {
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

/// Builds a role-filtered `SmartLoop` region picker that lists ONLY regions matching `role`
/// while preserving any existing mismatched or missing saved value visibly with an explicit prefix.
pub(crate) fn build_role_filtered_region_picker_options(
    loop_regions: &[String],
    transition_regions: &[String],
    current_value: &str,
    role: RegionPickerRole,
    optional: bool,
) -> ReferencePickerOptions {
    let (preferred, alternate, mismatch_prefix) = match role {
        RegionPickerRole::Loop => (loop_regions, transition_regions, PICKER_TRANSITION_PREFIX),
        RegionPickerRole::Transition => (
            transition_regions,
            loop_regions,
            PICKER_NON_TRANSITION_PREFIX,
        ),
    };
    let trimmed = current_value.trim();
    if trimmed.is_empty() || preferred.iter().any(|id| id == trimmed) {
        return build_reference_picker_options(preferred, trimmed, optional);
    }

    let prefix = if alternate.iter().any(|id| id == trimmed) {
        mismatch_prefix
    } else {
        PICKER_MISSING_PREFIX
    };
    let mut options = Vec::with_capacity(preferred.len() + 2);
    let selected_index = if optional {
        options.push(PICKER_NONE_LABEL.to_string());
        1
    } else {
        0
    };
    options.push(format!("{prefix}{trimmed}"));
    options.extend(preferred.iter().cloned());
    ReferencePickerOptions {
        options,
        selected_index,
        is_missing: true,
    }
}

pub(crate) fn decode_role_filtered_region_selection(
    selection: &str,
    preferred: &[String],
) -> String {
    if preferred.iter().any(|id| id == selection) {
        selection.to_string()
    } else if selection == PICKER_NONE_LABEL {
        String::new()
    } else if let Some(raw) = selection.strip_prefix(PICKER_TRANSITION_PREFIX) {
        raw.to_string()
    } else if let Some(raw) = selection.strip_prefix(PICKER_NON_TRANSITION_PREFIX) {
        raw.to_string()
    } else if let Some(raw) = selection.strip_prefix(PICKER_MISSING_PREFIX) {
        raw.to_string()
    } else {
        selection.trim().to_string()
    }
}

pub(crate) fn format_no_transition_regions_hint(
    sound_id: &str,
    has_any_regions: bool,
    transition_count: usize,
) -> String {
    if transition_count > 0 || (!has_any_regions && sound_id.is_empty()) {
        return String::new();
    }
    if sound_id.is_empty() {
        "No regions are marked as Transition Regions yet (check 'Transition Region (Studio-only)' on bridge regions).".to_string()
    } else {
        format!(
            "SmartLoop '{sound_id}' has no regions marked as Transition Regions (check 'Transition Region (Studio-only)' on bridge regions)."
        )
    }
}

pub(crate) fn matches_music_state_filter(
    state_id: &str,
    node: &MusicStateNode,
    needle_lower: &str,
) -> bool {
    contains_case_insensitive(state_id, needle_lower)
        || contains_case_insensitive(&node.sound_id, needle_lower)
        || contains_case_insensitive(&node.sequencer_region, needle_lower)
        || node
            .active_snapshot
            .as_deref()
            .is_some_and(|s| contains_case_insensitive(s, needle_lower))
        || node
            .edges
            .iter()
            .any(|e| contains_case_insensitive(&e.target_state, needle_lower))
}

pub(crate) fn parse_music_fsm_global_edge_index(field_path: &str) -> Option<usize> {
    let after_bracket = field_path.strip_prefix("music_fsm.globalEdges[")?;
    let (idx_str, _) = after_bracket.split_once(']')?;
    idx_str.parse::<usize>().ok()
}

pub(crate) fn parse_music_fsm_state_and_edge(field_path: &str) -> Option<(String, Option<usize>)> {
    let rest = field_path.strip_prefix("music_fsm.states.")?;
    if rest.is_empty() {
        return None;
    }
    if let Some((state_id, edge_tail)) = rest.split_once(".edges[") {
        let edge_idx = edge_tail
            .split_once(']')
            .and_then(|(idx_str, _)| idx_str.parse::<usize>().ok());
        return (!state_id.is_empty()).then(|| (state_id.to_string(), edge_idx));
    }
    let state_id = rest.split('.').next()?;
    (!state_id.is_empty()).then(|| (state_id.to_string(), None))
}

pub(crate) fn contains_case_insensitive(haystack: &str, needle_lower: &str) -> bool {
    haystack.to_lowercase().contains(needle_lower)
}

pub(crate) fn matches_bus_filter(bus: &BusView, needle_lower: &str) -> bool {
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

fn matches_sound_kind_fields(sound: &SoundView, needle_lower: &str) -> bool {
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
    matches_container
        || matches_layered
        || matches_switch
        || matches_scatterer
        || matches_smart_loop
}

pub(crate) fn matches_sound_filter(sound: &SoundView, needle_lower: &str) -> bool {
    let m3_summary = format_sound_m3_summary(sound);
    let kind_token = sound_kind_filter_token(sound.kind);
    let kind_badge = format_sound_kind_badge(sound.kind);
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
        || matches_sound_kind_fields(sound, needle_lower)
        || (!m3_summary.is_empty() && contains_case_insensitive(&m3_summary, needle_lower))
        || matches_rtpc_bindings_filter(&sound.rtpc, needle_lower)
}

pub(crate) fn matches_bank_filter(bank: &BankView, needle_lower: &str) -> bool {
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

pub(crate) fn matches_snapshot_filter(snap: &SnapshotView, needle_lower: &str) -> bool {
    let summary = format_snapshot_row_summary(snap);
    contains_case_insensitive(&snap.id, needle_lower)
        || contains_case_insensitive(&summary, needle_lower)
        || snap
            .bus_overrides
            .iter()
            .any(|bo| matches_rtpc_bindings_filter(&bo.rtpc, needle_lower))
}

pub(crate) fn matches_rtpc_bindings_filter(bindings: &RtpcBindings, needle_lower: &str) -> bool {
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

pub(crate) fn matches_event_filter(evt: &EventView, needle_lower: &str) -> bool {
    contains_case_insensitive(&evt.id, needle_lower)
        || evt.actions.iter().any(|act| {
            let summary = format_event_action_summary(act);
            contains_case_insensitive(&summary, needle_lower)
        })
}

/// Formats a compact summary of a global RTPC parameter for workspace rows.
pub(crate) fn format_rtpc_param_summary(param: &RtpcParamView) -> String {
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
pub(crate) fn format_rtpc_explorer_subtitle(param: &RtpcParamView) -> String {
    param
        .default_value
        .map_or_else(|| "def 0".to_string(), |v| format!("def {v}"))
}

pub(crate) fn matches_rtpc_filter(param: &RtpcParamView, needle_lower: &str) -> bool {
    let summary = format_rtpc_param_summary(param);
    contains_case_insensitive(&param.id, needle_lower)
        || contains_case_insensitive(&summary, needle_lower)
}

pub(crate) fn matches_asset_filter(asset: &AssetPreviewView, needle_lower: &str) -> bool {
    contains_case_insensitive(&asset.stem, needle_lower)
        || contains_case_insensitive(&asset.sound_id, needle_lower)
        || contains_case_insensitive(&asset.source_path, needle_lower)
        || contains_case_insensitive(&asset.resolved_path, needle_lower)
        || contains_case_insensitive(&asset.export_asset_path, needle_lower)
}

pub(crate) fn parse_snapshot_bus_and_send_from_field_path(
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

pub(crate) fn parse_event_action_index_from_field_path(
    field_path: &str,
    event_id: &str,
) -> Option<usize> {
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

pub(crate) fn parse_rtpc_target_from_field_path(field_path: &str) -> Option<RtpcTargetProperty> {
    let (_, tail) = field_path.rsplit_once(".rtpc.")?;
    let segment = tail.split('.').next()?;
    RtpcTargetProperty::parse(segment)
}

pub(crate) fn parse_smart_loop_region_from_field_path(
    field_path: &str,
    sound_id: &str,
) -> Option<String> {
    let regions_prefix = format!("sounds.{sound_id}.smart_loop.regions.");
    let transition_prefix = format!("sounds.{sound_id}.smart_loop.transition_regions.");
    let rest = if let Some(stripped) = field_path.strip_prefix(&regions_prefix) {
        stripped
    } else if let Some(stripped) = field_path.strip_prefix(&transition_prefix) {
        stripped
    } else if let Some((_, tail)) = field_path.split_once(".smart_loop.regions.") {
        tail
    } else {
        let (_, tail) = field_path.split_once(".smart_loop.transition_regions.")?;
        tail
    };
    let region_id = match rest.split_once('[') {
        Some((name, _)) => name,
        None => rest,
    };
    let trimmed = region_id.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub(crate) fn parse_indexed_segment_from_field_path(
    field_path: &str,
    marker: &str,
) -> Option<usize> {
    let (_, after_marker) = field_path.split_once(marker)?;
    let (idx_str, _) = after_marker.split_once(']')?;
    idx_str.parse::<usize>().ok()
}

pub(crate) fn parse_switch_entry_key_from_field_path(
    field_path: &str,
    sound_id: &str,
) -> Option<String> {
    let expected_prefix = format!("sounds.{sound_id}.switch.switches.");
    let rest = if let Some(stripped) = field_path.strip_prefix(&expected_prefix) {
        stripped
    } else {
        let (_, tail) = field_path.split_once(".switch.switches.")?;
        tail
    };
    let trimmed = rest.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub(crate) fn parse_bus_send_target_from_field_path(
    field_path: &str,
    bus_id: &str,
) -> Option<String> {
    let expected_prefix = format!("buses.{bus_id}.sends.");
    let rest = if let Some(stripped) = field_path.strip_prefix(&expected_prefix) {
        stripped
    } else {
        let (_, tail) = field_path.split_once(".sends.")?;
        tail
    };
    let trimmed = rest.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub(crate) fn parse_asset_stem_from_field_path(field_path: &str) -> Option<String> {
    let rest = field_path
        .strip_prefix("assets/")
        .or_else(|| field_path.strip_prefix("assets."))?;
    let stem = rest
        .strip_suffix(".wav")
        .or_else(|| rest.split('.').next())
        .unwrap_or(rest)
        .trim();
    (!stem.is_empty()).then(|| stem.to_string())
}

pub(crate) fn parse_smart_loop_magnet_index_from_field_path(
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

pub(crate) fn format_rtpc_number(value: f64) -> String {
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

pub(crate) fn format_rtpc_curve_summary(curve: &RtpcCurve) -> String {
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

pub(crate) fn parse_rtpc_draft_curve(draft: &RtpcBindingEditorState) -> Result<RtpcCurve, String> {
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

pub(crate) fn rtpc_target_quirk_hint(
    ctx: RtpcEditorContext,
    target: RtpcTargetProperty,
) -> &'static str {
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

pub(crate) fn sanitize_path_input(raw: &str) -> String {
    let mut trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
    }
    trimmed.to_string()
}

pub(crate) fn derive_wav_batch_stem(raw_path: &str) -> Result<String, String> {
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

pub(crate) fn json_escape_string(raw: &str) -> String {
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
#[cfg(test)]
pub(super) const MCP_BINARY_NAME: &str = if cfg!(windows) {
    "studio-mcp.exe"
} else {
    "studio-mcp"
};
#[cfg(not(test))]
const MCP_BINARY_NAME: &str = if cfg!(windows) {
    "studio-mcp.exe"
} else {
    "studio-mcp"
};

pub(crate) fn strip_windows_verbatim_prefix(path: &str) -> String {
    if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = path.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        path.to_string()
    }
}

pub(crate) fn resolve_mcp_command_from_exe(current_exe: Option<&Path>) -> (String, bool) {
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

pub(crate) fn format_mcp_config_snippet(command: &str, project_dir: Option<&Path>) -> String {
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

pub(crate) fn optional_trimmed(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub(crate) fn parse_comma_separated_list(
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

pub(crate) fn parse_ducking_targets(raw: &str) -> Result<Option<DuckingTarget>, String> {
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

pub(crate) fn parse_biquad_filter(
    filter_type: BiquadFilterType,
    freq_raw: &str,
    q_raw: &str,
) -> Result<BusFilterConfig, String> {
    let frequency = parse_required_f64(freq_raw, "Filter frequency (Hz)")?;
    let q = parse_optional_f64(q_raw, "Filter Q")?;
    Ok(BusFilterConfig::biquad(filter_type, frequency, q))
}

pub(crate) fn parse_reverb_filter(
    time_raw: &str,
    decay_raw: &str,
) -> Result<BusFilterConfig, String> {
    let reverb_time = parse_optional_f64(time_raw, "Reverb time (s)")?;
    let reverb_decay = parse_optional_f64(decay_raw, "Reverb decay")?;
    Ok(BusFilterConfig::reverb(reverb_time, reverb_decay))
}

pub(crate) fn parse_required_f64(raw: &str, label: &str) -> Result<f64, String> {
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

pub(crate) fn parse_optional_f64(raw: &str, label: &str) -> Result<Option<f64>, String> {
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

pub(crate) fn parse_optional_range(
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

pub(crate) fn parse_optional_u32(raw: &str, label: &str) -> Result<Option<u32>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<u32>()
        .map(Some)
        .map_err(|_| format!("{label} '{trimmed}' must be a positive whole number (e.g., 32)."))
}

pub(crate) fn parse_optional_u64(raw: &str, label: &str) -> Result<Option<u64>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed.parse::<u64>().map(Some).map_err(|_| {
        format!("{label} '{trimmed}' must be a non-negative whole number (0 or greater).")
    })
}

pub(crate) fn format_opt_f64(v: Option<f64>) -> String {
    v.map_or_default(|val| val.to_string())
}

pub(crate) fn format_opt_display<T: ToString>(v: Option<T>) -> String {
    v.map_or_default(|val| val.to_string())
}

pub(crate) fn invalid_export_diagnostic(field_path: &str, message: String) -> DiagnosticView {
    DiagnosticView {
        severity: "error".to_string(),
        code: "invalid_export_setting".to_string(),
        entity_type: "project".to_string(),
        entity_id: "project".to_string(),
        field_path: field_path.to_string(),
        message,
    }
}

pub(crate) fn invalid_metadata_diagnostic(field_path: &str, message: String) -> DiagnosticView {
    DiagnosticView {
        severity: "error".to_string(),
        code: "invalid_metadata_setting".to_string(),
        entity_type: "project".to_string(),
        entity_id: "project".to_string(),
        field_path: field_path.to_string(),
        message,
    }
}
