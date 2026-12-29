//! Thin UI state controller mediating between Slint bindings and `studio-core`.
//!
//! Uses only `StudioCore` and `studio_core::operations::*` — never parses WAVs,
//! never computes PCM MiB, never builds SceneGrid JSON, and never calls filesystem APIs directly.

mod audition;
mod banks_snapshots;
mod buses;
mod diagnostics;
mod events;
mod forms;
mod helpers;
mod history_rename;
mod mixer;
mod music_fsm;
mod project;
mod rtpc;
mod smart_loop;
mod sounds;
mod views;

#[cfg(test)]
mod tests;

use studio_core::StudioCore;
use studio_core::operations::{
    ApplicationStatus, DiagnosticView, HistoryStateView, OperationError, PackagingModeOption,
    ProjectSnapshotView, ProjectSummaryView, diagnostics_to_views,
};

use crate::audio::{
    AudioOutputBackend, AuditionQuantizeMode, MusicalGridConfig, NoopAudioBackend, RegionIdTable,
};
use studio_core::operations::GridDivision;

#[cfg(test)]
pub(crate) use diagnostics::{
    ALL_DIAGNOSTIC_CODES, SPOTLIGHT_TOTAL_MS, compute_spotlight_intensity,
    compute_spotlight_pill_opacity, diagnostic_code_as_str, parse_diagnostic_code,
    parse_entity_type, resolve_diagnostic_spotlight_section,
};
pub(crate) use diagnostics::{DiagnosticSpotlightSection, DiagnosticSpotlightSeverity};
#[cfg(test)]
pub(crate) use forms::*;
use forms::{
    AUDITION_QUANTIZE_GRID_1_4_INDEX, AUDITION_QUANTIZE_GRID_1_8_INDEX,
    AUDITION_QUANTIZE_GRID_1_16_INDEX, AUDITION_QUANTIZE_GRID_1_32_INDEX,
    AUDITION_QUANTIZE_IMMEDIATE_INDEX, AUDITION_QUANTIZE_NEXT_BAR_INDEX,
    AUDITION_QUANTIZE_NEXT_BEAT_INDEX, AUDITION_QUANTIZE_REGION_END_INDEX, AssetFormState,
    BankFormState, BatchWavImportState, BusFormState, EventFormState, MIXER_SUBVIEW_CONSOLE,
    MUSIC_FSM_VIEW_GRAPH, MusicFsmFormState, PendingProjectAction, RtpcBindingEditorState,
    RtpcParamFormState, SEQUENCER_PPQN_UNSET_INDEX, SnapshotFormState, SoundFormState,
    default_bus_form, default_snapshot_form, default_sound_form,
};
pub(crate) use forms::{
    OpenProjectDialogAction, RtpcEditorContext, SaveProjectDialogAction, TAB_ASSETS, TAB_BANKS,
    TAB_BUSES, TAB_EVENTS, TAB_MUSIC_FSM, TAB_RTPC, TAB_SNAPSHOTS, TAB_SOUNDS,
};
#[cfg(test)]
pub(crate) use helpers::*;
pub(crate) use helpers::{
    format_bus_filter_summary, format_container_source_summary, format_event_action_summary,
    format_layered_layer_summary, format_rtpc_explorer_subtitle, format_rtpc_param_summary,
    format_smart_loop_magnet_summary, format_smart_loop_region_summary,
    format_snapshot_bus_override_summary, format_snapshot_filter_summary,
    format_snapshot_row_summary, format_snapshot_send_value, format_snapshot_sends_summary,
    format_sound_bus_display, format_sound_explorer_subtitle, format_sound_kind_badge,
    format_sound_locked_kind_badge, format_sound_locked_kind_label, format_sound_m3_summary,
    format_sound_stem_display,
};
#[cfg(test)]
pub(crate) use rtpc::compute_rtpc_curve_preview;
#[cfg(test)]
pub(crate) use rtpc::{
    RTPC_CANVAS_MAX_DPR, RTPC_CANVAS_MAX_LOGICAL_WIDTH, RTPC_CANVAS_MIN_DPR,
    RTPC_CANVAS_MIN_LOGICAL_HEIGHT, RTPC_CANVAS_PAD_X_LOGICAL, RTPC_CANVAS_PAD_Y_LOGICAL,
    RTPC_COLOR_ACCENT, RTPC_COLOR_BG_INPUT, RTPC_COLOR_INK_WHITE,
};
pub(crate) use views::AuditionStatusView;
#[cfg(test)]
pub(crate) use views::*;

/// Maps an audition quantize dropdown index (`0..=7`) to `AuditionQuantizeMode`.
pub(crate) const fn audition_quantize_mode_from_index(index: i32) -> AuditionQuantizeMode {
    match index {
        AUDITION_QUANTIZE_IMMEDIATE_INDEX => AuditionQuantizeMode::Immediate,
        AUDITION_QUANTIZE_NEXT_BEAT_INDEX => AuditionQuantizeMode::NextBeat,
        AUDITION_QUANTIZE_NEXT_BAR_INDEX => AuditionQuantizeMode::NextBar,
        AUDITION_QUANTIZE_GRID_1_4_INDEX => {
            AuditionQuantizeMode::NextGridDivision(GridDivision::Quarter)
        }
        AUDITION_QUANTIZE_GRID_1_8_INDEX => {
            AuditionQuantizeMode::NextGridDivision(GridDivision::Eighth)
        }
        AUDITION_QUANTIZE_GRID_1_16_INDEX => {
            AuditionQuantizeMode::NextGridDivision(GridDivision::Sixteenth)
        }
        AUDITION_QUANTIZE_GRID_1_32_INDEX => {
            AuditionQuantizeMode::NextGridDivision(GridDivision::ThirtySecond)
        }
        AUDITION_QUANTIZE_REGION_END_INDEX => AuditionQuantizeMode::RegionEnd,
        _ => AuditionQuantizeMode::NextBar,
    }
}

/// Maps an `AuditionQuantizeMode` to its audition quantize dropdown index (`0..=7`).
pub(crate) const fn index_from_audition_quantize_mode(mode: AuditionQuantizeMode) -> i32 {
    match mode {
        AuditionQuantizeMode::Immediate => AUDITION_QUANTIZE_IMMEDIATE_INDEX,
        AuditionQuantizeMode::NextBeat => AUDITION_QUANTIZE_NEXT_BEAT_INDEX,
        AuditionQuantizeMode::NextBar => AUDITION_QUANTIZE_NEXT_BAR_INDEX,
        AuditionQuantizeMode::NextGridDivision(GridDivision::Quarter) => {
            AUDITION_QUANTIZE_GRID_1_4_INDEX
        }
        AuditionQuantizeMode::NextGridDivision(GridDivision::Eighth) => {
            AUDITION_QUANTIZE_GRID_1_8_INDEX
        }
        AuditionQuantizeMode::NextGridDivision(GridDivision::Sixteenth) => {
            AUDITION_QUANTIZE_GRID_1_16_INDEX
        }
        AuditionQuantizeMode::NextGridDivision(GridDivision::ThirtySecond) => {
            AUDITION_QUANTIZE_GRID_1_32_INDEX
        }
        AuditionQuantizeMode::RegionEnd => AUDITION_QUANTIZE_REGION_END_INDEX,
    }
}

/// Formats the live audition position readout for the transport bar with fixed-width padding.
pub(crate) fn format_audition_position_text(status: &AuditionStatusView) -> String {
    if !status.is_playing {
        return "--".to_string();
    }
    if let Some(pos) = status.musical_position {
        format!("Bar {:02}.{:01}.{:03}", pos.bar, pos.beat, pos.tick)
    } else {
        let pct = (status.progress.clamp(0.0, 1.0) * 100.0).round() as u32;
        if status.is_smart_loop {
            format!("No BPM · {pct:3}%")
        } else {
            format!("{pct:3}%")
        }
    }
}

fn empty_fallback_snapshot(error_message: &str) -> ProjectSnapshotView {
    ProjectSnapshotView {
        summary: ProjectSummaryView {
            project_name: "Untitled Project".to_string(),
            studio_format_version: String::new(),
            target_console_version: String::new(),
            target_console_commit: String::new(),
            project_file_path: String::new(),
            source_wav_dir: String::new(),
            export_output_dir: String::new(),
            packaging_mode: PackagingModeOption::CombinedJson,
            asset_base_url: String::new(),
            emit_bank_id: false,
            emit_cli_handoff: false,
            emit_registry_augmentation: false,
            ram_quota_mb: None,
            global_voice_limit: None,
            seed: None,
            sequencer: None,
            has_music_fsm: false,
            music_fsm_state_count: 0,
            music_fsm_global_edge_count: 0,
        },
        buses: Vec::new(),
        sounds: Vec::new(),
        banks: Vec::new(),
        snapshots: Vec::new(),
        events: Vec::new(),
        rtpc_params: Vec::new(),
        sequencer: None,
        music_fsm: None,
        assets: Vec::new(),
        diagnostics: vec![DiagnosticView {
            severity: "error".to_string(),
            code: "project_init_error".to_string(),
            entity_type: "project".to_string(),
            entity_id: "project".to_string(),
            field_path: String::new(),
            message: error_message.to_string(),
        }],
    }
}

/// Pure-Rust view-model backing `MainWindow` without owning any domain logic.
pub(crate) struct DesktopController {
    pub(super) core: StudioCore,
    pub(super) audio_backend: Box<dyn AudioOutputBackend>,
    pub(super) audition_sound_id: Option<String>,
    pub(super) audition_active_region_id: Option<String>,
    pub(super) audition_region_table: RegionIdTable,
    pub(super) audition_is_smart_loop: bool,
    pub(super) smart_loop_audition_loop_enabled: bool,
    pub(super) audition_is_looping_active: bool,
    pub(super) audition_quantize_mode: AuditionQuantizeMode,
    pub(super) audition_bridge_region_id: Option<String>,
    pub(super) smart_loop_grid_visible: bool,
    pub(super) audition_total_frames: u64,
    pub(super) audition_sample_rate: u32,
    pub(super) audition_grid: Option<MusicalGridConfig>,
    pub(super) audition_last_error: Option<String>,
    pub(crate) active_tab: i32,
    pub(crate) mixer_subview_mode: i32,
    pub(crate) mixer_preview_snapshot_id: String,
    pub(crate) project_path_input: String,
    pub(crate) project_name_input: String,
    pub(crate) target_console_version_input: String,
    pub(crate) target_console_commit_input: String,
    pub(crate) source_wav_dir_input: String,
    pub(crate) export_output_dir_input: String,
    pub(crate) packaging_mode_index: i32,
    pub(crate) asset_base_url_input: String,
    pub(crate) emit_cli_handoff: bool,
    pub(crate) emit_bank_id: bool,
    pub(crate) emit_registry_augmentation: bool,
    pub(crate) ram_quota_mb_input: String,
    pub(crate) global_voice_limit_input: String,
    pub(crate) seed_input: String,
    pub(crate) sequencer_ppqn_index: i32,
    pub(crate) bus_form: BusFormState,
    pub(crate) sound_form: SoundFormState,
    pub(crate) bank_form: BankFormState,
    pub(crate) snapshot_form: SnapshotFormState,
    pub(crate) event_form: EventFormState,
    pub(crate) music_fsm_form: MusicFsmFormState,
    pub(crate) music_fsm_view_mode: i32,
    pub(crate) music_fsm_graph_dpr: f64,
    pub(crate) music_fsm_graph_zoom: f32,
    pub(crate) music_fsm_graph_pan_x: f32,
    pub(crate) music_fsm_graph_pan_y: f32,
    pub(crate) music_fsm_graph_viewport_w: f32,
    pub(crate) music_fsm_graph_viewport_h: f32,
    pub(crate) music_fsm_graph_has_user_camera: bool,
    pub(super) music_fsm_graph_layout_cache:
        std::cell::RefCell<Option<music_fsm::CachedFsmGraphLayout>>,
    #[cfg(test)]
    pub(super) music_fsm_graph_layout_rebuilds: std::cell::Cell<usize>,
    pub(crate) rtpc_form: RtpcParamFormState,
    pub(crate) bus_rtpc_draft: RtpcBindingEditorState,
    pub(crate) snapshot_rtpc_draft: RtpcBindingEditorState,
    pub(crate) sound_rtpc_draft: RtpcBindingEditorState,
    pub(crate) asset_form: AssetFormState,
    pub(crate) batch_import: BatchWavImportState,
    pub(crate) bus_rename_input: String,
    pub(crate) sound_rename_input: String,
    pub(crate) bank_rename_input: String,
    pub(crate) snapshot_rename_input: String,
    pub(crate) event_rename_input: String,
    pub(crate) music_state_rename_input: String,
    pub(crate) rtpc_rename_input: String,
    pub(crate) bus_filter: String,
    pub(crate) sound_filter: String,
    pub(crate) bank_filter: String,
    pub(crate) snapshot_filter: String,
    pub(crate) event_filter: String,
    pub(crate) rtpc_filter: String,
    pub(crate) asset_filter: String,
    pub(crate) explorer_filter: String,
    pub(crate) explorer_buses_expanded: bool,
    pub(crate) explorer_sounds_expanded: bool,
    pub(crate) explorer_banks_expanded: bool,
    pub(crate) explorer_snapshots_expanded: bool,
    pub(crate) explorer_events_expanded: bool,
    pub(crate) explorer_rtpc_expanded: bool,
    pub(crate) explorer_music_fsm_expanded: bool,
    pub(crate) explorer_assets_expanded: bool,
    pub(crate) diagnostics_dock_expanded: bool,
    pub(crate) spotlight_section: Option<DiagnosticSpotlightSection>,
    pub(crate) spotlight_severity: DiagnosticSpotlightSeverity,
    pub(crate) spotlight_badge_text: String,
    pub(crate) spotlight_nonce: u64,
    pub(crate) spotlight_elapsed_ms: u32,
    pub(crate) spotlight_intensity: f32,
    pub(crate) spotlight_pill_opacity: f32,
    pub(super) spotlight_needs_settle_scroll: bool,
    pub(crate) status_banner: String,
    pub(crate) status_is_error: bool,
    pub(crate) has_unsaved_changes: bool,
    pub(crate) pending_unsaved_action: Option<PendingProjectAction>,
    pub(super) allow_close_once: bool,
    pub(crate) export_preview_title: String,
    pub(crate) export_preview_lines: Vec<String>,
    pub(crate) snapshot: ProjectSnapshotView,
    pub(crate) diagnostics: Vec<DiagnosticView>,
}

impl Default for DesktopController {
    fn default() -> Self {
        Self::new()
    }
}

impl DesktopController {
    /// Initializes `StudioCore` with a headless `NoopAudioBackend` for deterministic tests.
    pub(crate) fn new() -> Self {
        Self::with_audio_backend(Box::new(NoopAudioBackend::new()))
    }

    /// Initializes `StudioCore` with an explicit audio output backend (`CpalAudioBackend` in GUI).
    pub(crate) fn with_audio_backend(audio_backend: Box<dyn AudioOutputBackend>) -> Self {
        let mut core = StudioCore::new();
        core.create_project("Untitled Project");
        let is_dirty = core.history_state().is_dirty_from_saved;
        let (snapshot, init_error) = match core.project_snapshot_view() {
            Ok(snap) => (snap, None),
            Err(err) => {
                let msg = err.to_string();
                (empty_fallback_snapshot(&msg), Some(msg))
            }
        };

        let diagnostics = snapshot.diagnostics.clone();
        let diagnostics_dock_expanded = !diagnostics.is_empty();

        let mut controller = Self {
            core,
            audio_backend,
            audition_sound_id: None,
            audition_active_region_id: None,
            audition_region_table: RegionIdTable::empty(),
            audition_is_smart_loop: false,
            smart_loop_audition_loop_enabled: true,
            audition_is_looping_active: false,
            audition_quantize_mode: AuditionQuantizeMode::default(),
            audition_bridge_region_id: None,
            smart_loop_grid_visible: true,
            audition_total_frames: 0,
            audition_sample_rate: 0,
            audition_grid: None,
            audition_last_error: None,
            active_tab: TAB_BUSES,
            mixer_subview_mode: MIXER_SUBVIEW_CONSOLE,
            mixer_preview_snapshot_id: String::new(),
            project_path_input: String::new(),
            project_name_input: "Untitled Project".to_string(),
            target_console_version_input: "0.4.0".to_string(),
            target_console_commit_input: "5792402d".to_string(),
            source_wav_dir_input: String::new(),
            export_output_dir_input: "export_out".to_string(),
            packaging_mode_index: 0,
            asset_base_url_input: String::new(),
            emit_cli_handoff: false,
            emit_bank_id: false,
            emit_registry_augmentation: false,
            ram_quota_mb_input: String::new(),
            global_voice_limit_input: String::new(),
            seed_input: String::new(),
            sequencer_ppqn_index: SEQUENCER_PPQN_UNSET_INDEX,
            bus_form: default_bus_form(),
            sound_form: default_sound_form(),
            bank_form: BankFormState {
                id: "core".to_string(),
                sounds: String::new(),
            },
            snapshot_form: default_snapshot_form(),
            event_form: EventFormState::default(),
            music_fsm_form: MusicFsmFormState::default(),
            music_fsm_view_mode: MUSIC_FSM_VIEW_GRAPH,
            music_fsm_graph_dpr: 1.0,
            music_fsm_graph_zoom: 1.0,
            music_fsm_graph_pan_x: 0.0,
            music_fsm_graph_pan_y: 0.0,
            music_fsm_graph_viewport_w: crate::fsm_graph::DEFAULT_VIEWPORT_W as f32,
            music_fsm_graph_viewport_h: crate::fsm_graph::DEFAULT_VIEWPORT_H as f32,
            music_fsm_graph_has_user_camera: false,
            music_fsm_graph_layout_cache: std::cell::RefCell::new(None),
            #[cfg(test)]
            music_fsm_graph_layout_rebuilds: std::cell::Cell::new(0),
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
            music_state_rename_input: String::new(),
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
            explorer_music_fsm_expanded: true,
            explorer_assets_expanded: true,
            diagnostics_dock_expanded,
            spotlight_section: None,
            spotlight_severity: DiagnosticSpotlightSeverity::Info,
            spotlight_badge_text: String::new(),
            spotlight_nonce: 0,
            spotlight_elapsed_ms: 0,
            spotlight_intensity: 0.0,
            spotlight_pill_opacity: 0.0,
            spotlight_needs_settle_scroll: false,
            status_banner: init_error
                .as_ref()
                .map_or_else(|| "Milestone 1 project ready.".to_string(), Clone::clone),
            status_is_error: init_error.is_some(),
            has_unsaved_changes: is_dirty,
            pending_unsaved_action: None,
            allow_close_once: false,
            export_preview_title: "No dry-run export planned yet.".to_string(),
            export_preview_lines: Vec::new(),
            snapshot,
            diagnostics,
        };
        controller.sync_forms_from_snapshot();
        controller
    }

    pub(crate) fn application_status(&self) -> ApplicationStatus {
        self.core.application_status()
    }

    pub(crate) fn history_state(&self) -> HistoryStateView {
        self.core.history_state()
    }

    pub(super) fn sync_dirty_from_core(&mut self) {
        self.has_unsaved_changes = self.core.history_state().is_dirty_from_saved;
    }

    pub(crate) fn set_status_info(&mut self, msg: impl Into<String>) {
        self.status_banner = msg.into();
        self.status_is_error = false;
    }

    pub(super) fn finish_mutation(&mut self, banner: impl Into<String>) {
        self.sync_dirty_from_core();
        self.refresh_snapshot(banner, false);
    }

    pub(super) fn refresh_snapshot(&mut self, banner: impl Into<String>, is_error: bool) {
        if let Ok(snap) = self.core.project_snapshot_view() {
            self.diagnostics = snap.diagnostics.clone();
            self.snapshot = snap;
        }
        self.status_banner = banner.into();
        self.status_is_error = is_error;
    }

    pub(super) fn handle_operation_error(&mut self, err: OperationError) {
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

    pub(super) fn set_error_banner(&mut self, msg: impl Into<String>) {
        self.status_banner = msg.into();
        self.status_is_error = true;
    }
}
