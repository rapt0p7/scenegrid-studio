//! UI view DTOs projected by `DesktopController` for Slint bindings.

use crate::audio::{AuditionQuantizeMode, MusicalPosition};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RtpcBindingRowView {
    pub(crate) target_key: String,
    pub(crate) target_index: i32,
    pub(crate) game_param: String,
    pub(crate) curve_summary: String,
    pub(crate) send_target_bus: String,
    pub(crate) smoothing_label: String,
    pub(crate) selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RtpcCurveImageBuffer {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RtpcCurveMarkerView {
    pub(crate) x_pct: f32,
    pub(crate) y_pct: f32,
    pub(crate) px: f64,
    pub(crate) py: f64,
    pub(crate) is_control_point: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RtpcCurvePreviewView {
    pub(crate) valid: bool,
    pub(crate) error_message: String,
    pub(crate) svg_commands: String,
    pub(crate) x_range_label: String,
    pub(crate) y_range_label: String,
    pub(crate) y_max_label: String,
    pub(crate) y_min_label: String,
    pub(crate) markers: Vec<RtpcCurveMarkerView>,
    pub(crate) image: Option<RtpcCurveImageBuffer>,
    pub(crate) probe_active: bool,
    pub(crate) probe_x_pct: f32,
    pub(crate) probe_y_pct: f32,
    pub(crate) probe_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RtpcSectionMetaView {
    pub(crate) enabled: bool,
    pub(crate) guard_message: String,
    pub(crate) context_note: String,
    pub(crate) context_note_is_warning: bool,
    pub(crate) binding_count: i32,
    pub(crate) editing_existing: bool,
    pub(crate) target_quirk_hint: String,
    pub(crate) curve_mode_index: i32,
}

/// Precomputed combo-box model and selection state for a single-entity reference picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReferencePickerOptions {
    pub(crate) options: Vec<String>,
    pub(crate) selected_index: i32,
    pub(crate) is_missing: bool,
}

/// Visual Mixer channel-strip view model resolved under Base Mix or active Snapshot Preview.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MixerChannelView {
    pub(crate) bus_id: String,
    pub(crate) is_selected: bool,
    pub(crate) effective_gain: f64,
    pub(crate) base_gain: f64,
    pub(crate) gain_label: String,
    pub(crate) has_filter: bool,
    pub(crate) filter_badge: String,
    pub(crate) filter_detail: String,
    pub(crate) sidechain_enabled: bool,
    pub(crate) is_overridden: bool,
    pub(crate) has_rtpc: bool,
    pub(crate) rtpc_is_override: bool,
    pub(crate) rtpc_badge: String,
    pub(crate) sends_summary: String,
    pub(crate) sound_count: i32,
}

/// One proportional block rendered inside the `SmartLoop` Region Timeline Strip.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SmartLoopTimelineSegmentView {
    pub(crate) region_id: String,
    pub(crate) label: String,
    pub(crate) start_pct: f32,
    pub(crate) width_pct: f32,
    pub(crate) pre_start_pct: f32,
    pub(crate) pre_width_pct: f32,
    pub(crate) has_pre_entry: bool,
    pub(crate) tail_width_pct: f32,
    pub(crate) has_tail: bool,
    pub(crate) lane_index: i32,
    pub(crate) color_index: i32,
    pub(crate) is_transition: bool,
    pub(crate) selected: bool,
}

/// Visual state card projection for the Music FSM overview panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MusicFsmStateCardView {
    pub(crate) id: String,
    pub(crate) is_initial: bool,
    pub(crate) sound_id: String,
    pub(crate) sequencer_region: String,
    pub(crate) active_snapshot: String,
    pub(crate) edge_count: i32,
    pub(crate) edges_summary: String,
    pub(crate) selected: bool,
}

/// Row projection for one edge inside the active Music FSM edge scope (state or global).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MusicFsmEdgeRowView {
    pub(crate) index: i32,
    pub(crate) label: String,
    pub(crate) summary: String,
    pub(crate) selected: bool,
    pub(crate) can_move_up: bool,
    pub(crate) can_move_down: bool,
}

/// Row projection for one condition inside the Music FSM edge draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MusicFsmConditionRowView {
    pub(crate) index: i32,
    pub(crate) label: String,
    pub(crate) summary: String,
    pub(crate) selected: bool,
}

/// Projected timeline view model for the currently edited `SmartLoop` sound.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SmartLoopTimelineView {
    pub(crate) total_samples: f64,
    pub(crate) wav_frames: Option<u64>,
    pub(crate) wav_sample_rate: Option<u32>,
    pub(crate) sample_rate_note: String,
    pub(crate) summary_label: String,
    pub(crate) end_label: String,
    pub(crate) lane_count: i32,
    pub(crate) segments: Vec<SmartLoopTimelineSegmentView>,
}

/// Snapshot of local audio audition playback and queued transition state for the UI.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AuditionStatusView {
    pub(crate) is_playing: bool,
    pub(crate) is_smart_loop: bool,
    pub(crate) sound_id: Option<String>,
    pub(crate) active_region_id: Option<String>,
    pub(crate) queued_region_id: Option<String>,
    pub(crate) pending_transition_frame: Option<u64>,
    pub(crate) pending_transition_progress: Option<f32>,
    pub(crate) looped: bool,
    pub(crate) quantize_mode: AuditionQuantizeMode,
    pub(crate) current_frame: u64,
    pub(crate) total_frames: u64,
    pub(crate) progress: f32,
    pub(crate) musical_position: Option<MusicalPosition>,
    pub(crate) musical_position_label: Option<String>,
    pub(crate) volume: f32,
    pub(crate) last_error: Option<String>,
}
