//! M10 audio auditioning, beat grid, quantized transitions, and transport controls.

use studio_core::operations::{SmartLoopOffsetMode, SmartLoopRegion, SoundKind, SoundView};

use crate::audio::{
    self, AuditionQuantizeMode, BackendPlaybackState, BeatGridMarker, DecodedPcmAudio,
    MusicalGridConfig, MusicalPosition, PendingRegionTransition, PlaybackRegion, PlaybackRequest,
    RegionIdTable, SmartLoopPlaybackSpec,
};

use super::DesktopController;
use super::forms::{RegionPickerRole, SOUND_KIND_SMART_LOOP_INDEX, TAB_SOUNDS};
use super::helpers::{
    build_role_filtered_region_picker_options, decode_role_filtered_region_selection,
    parse_optional_f64,
};
use super::views::{AuditionStatusView, ReferencePickerOptions};

const MAX_BEAT_GRID_MARKERS: usize = 128;

impl DesktopController {
    /// Stops any active local audio audition and resets transient playhead metadata.
    pub(crate) fn stop_audition(&mut self) {
        self.audio_backend.stop();
        self.audition_sound_id = None;
        self.audition_active_region_id = None;
        self.audition_region_table = RegionIdTable::empty();
        self.audition_is_smart_loop = false;
        self.audition_is_looping_active = false;
        self.audition_total_frames = 0;
        self.audition_sample_rate = 0;
        self.audition_grid = None;
        self.audition_last_error = None;
    }

    #[cfg(test)]
    pub(crate) fn has_active_audio_stream(&self) -> bool {
        self.audio_backend.has_active_stream()
    }

    /// Sets master audition output volume (`[0.0, 1.0]`; non-finite values clamp to `0.0`).
    pub(crate) fn set_audition_volume(&mut self, volume: f32) {
        self.audio_backend.set_volume(volume);
    }

    /// Sets the quantization mode used for live `SmartLoop` region switching.
    pub(crate) fn set_audition_quantize_mode(&mut self, mode: AuditionQuantizeMode) {
        self.audition_quantize_mode = mode;
    }

    /// Returns the active audition quantization mode dropdown index (`0..=7`).
    pub(crate) fn audition_quantize_mode_index(&self) -> i32 {
        super::index_from_audition_quantize_mode(self.audition_quantize_mode)
    }

    /// Sets the active audition quantization mode from dropdown index (`0..=7`).
    pub(crate) fn set_audition_quantize_mode_index(&mut self, index: i32) {
        self.set_audition_quantize_mode(super::audition_quantize_mode_from_index(index));
    }

    /// Sets the loop toggle scoped exclusively to `SmartLoop` auditioning.
    pub(crate) fn set_audition_loop_enabled(&mut self, looped: bool) {
        self.smart_loop_audition_loop_enabled = looped;
    }

    /// Returns the loop toggle scoped exclusively to `SmartLoop` auditioning.
    pub(crate) fn audition_loop_enabled(&self) -> bool {
        self.smart_loop_audition_loop_enabled
    }

    /// Clears the inline audition error banner message without touching project state.
    pub(crate) fn clear_audition_error(&mut self) {
        self.audition_last_error = None;
    }

    /// Sets an optional `SmartLoop` bridge region used during quantized switches.
    pub(crate) fn set_audition_bridge_region(&mut self, region_id: Option<&str>) {
        self.audition_bridge_region_id = region_id
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(ToString::to_string);
    }

    /// Role-filtered options for the `SmartLoop` audition `Bridge (opt)` picker.
    pub(crate) fn smart_loop_audition_bridge_picker(&self) -> ReferencePickerOptions {
        build_role_filtered_region_picker_options(
            &self.smart_loop_loop_region_ids(),
            &self.smart_loop_transition_region_ids(),
            self.audition_bridge_region_id.as_deref().unwrap_or(""),
            RegionPickerRole::Transition,
            true,
        )
    }

    /// Updates the audition bridge region from a role-filtered picker label.
    pub(crate) fn pick_audition_bridge_region(&mut self, selection: &str) {
        let transition_ids = self.smart_loop_transition_region_ids();
        let decoded = decode_role_filtered_region_selection(selection, &transition_ids);
        self.set_audition_bridge_region(Some(&decoded));
    }

    /// Toggles visibility of beat/bar grid markers in the `SmartLoop` timeline view.
    pub(crate) fn set_smart_loop_grid_visible(&mut self, visible: bool) {
        self.smart_loop_grid_visible = visible;
    }

    /// Returns whether beat/bar grid markers are enabled for the `SmartLoop` timeline view.
    pub(crate) fn smart_loop_grid_visible(&self) -> bool {
        self.smart_loop_grid_visible
    }

    /// Returns `true` when the currently selected sound is a saved `Leaf` or `SmartLoop`.
    pub(crate) fn audition_can_play_current(&self) -> bool {
        self.active_sound_id().is_some_and(|id| {
            self.snapshot
                .sounds
                .iter()
                .any(|s| s.id == id && s.kind.owns_wav_asset())
        })
    }

    /// Toggles audition playback for the specified WAV-owning sound ID.
    pub(crate) fn toggle_audition_sound(&mut self, sound_id: &str) {
        let trimmed = sound_id.trim();
        if self.audio_backend.playback_state().is_playing
            && self.audition_sound_id.as_deref() == Some(trimmed)
        {
            self.stop_audition();
        } else {
            let _ = self.audition_sound(trimmed, None);
        }
    }

    /// Auditions (or queues a quantized transition to) a region of the active `SmartLoop`.
    pub(crate) fn audition_active_smart_loop_region(&mut self, region_id: &str) {
        let Some(sound_id) = self.active_sound_id().map(ToString::to_string) else {
            let _ = self
                .fail_audition("Save the SmartLoop sound before auditioning regions.".to_string());
            return;
        };
        let _ = self.audition_smart_loop_region(
            &sound_id,
            region_id,
            self.smart_loop_audition_loop_enabled,
        );
    }

    /// Toggles audition playback from the top transport bar Play/Stop button.
    pub(crate) fn toggle_audition_transport(&mut self) {
        if self.audio_backend.playback_state().is_playing {
            self.stop_audition();
            return;
        }
        self.play_active_sound_or_selected_region();
    }

    /// Handles the DAW `Space` shortcut safely (never errors on composite sounds or other tabs).
    pub(crate) fn toggle_audition_shortcut(&mut self) {
        if self.audio_backend.playback_state().is_playing {
            self.stop_audition();
            return;
        }
        if self.active_tab != TAB_SOUNDS {
            return;
        }
        self.play_active_sound_or_selected_region();
    }

    fn play_active_sound_or_selected_region(&mut self) {
        let Some(active_id) = self.active_sound_id().map(ToString::to_string) else {
            return;
        };
        let Some(sound) = self
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == active_id)
            .cloned()
        else {
            return;
        };
        match sound.kind {
            SoundKind::Leaf => {
                let _ = self.audition_sound(&active_id, None);
            }
            SoundKind::SmartLoop => {
                let selected_saved_region = self
                    .sound_form
                    .smart_loop_selected_region_id
                    .as_deref()
                    .filter(|rid| {
                        sound
                            .smart_loop
                            .as_ref()
                            .is_some_and(|sl| sl.regions.contains_key(*rid))
                    })
                    .map(ToString::to_string);
                if let Some(region_id) = selected_saved_region {
                    let _ = self.audition_smart_loop_region(
                        &active_id,
                        &region_id,
                        self.smart_loop_audition_loop_enabled,
                    );
                } else {
                    let _ = self.audition_sound(&active_id, None);
                }
            }
            _ => {}
        }
    }

    /// Auditions a `Leaf` or full `SmartLoop` WAV sound without mutating project state or history.
    pub(crate) fn audition_sound(
        &mut self,
        sound_id: &str,
        looped_override: Option<bool>,
    ) -> Result<(), String> {
        let trimmed = sound_id.trim();
        let Some(sound) = self
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == trimmed)
            .cloned()
        else {
            return self.fail_audition(format!("Sound '{trimmed}' was not found."));
        };

        if !sound.kind.owns_wav_asset() {
            return self.fail_audition(format!(
                "Cannot audition composite {:?} sound '{trimmed}' directly (only Leaf and SmartLoop sounds own WAV audio).",
                sound.kind
            ));
        }

        let decoded = match self.load_audition_wav(&sound) {
            Ok(audio) => audio,
            Err(msg) => return self.fail_audition(msg),
        };
        let frame_count = decoded.frame_count;
        let sample_rate = decoded.sample_rate;
        let region = match PlaybackRegion::full_track(frame_count) {
            Ok(r) => r,
            Err(err) => return self.fail_audition(err.to_string()),
        };
        let grid = self.build_grid_for_sound(&sound, sample_rate);
        let gain = self.audition_bus_gain(&sound);
        let is_smart_loop = sound.kind == SoundKind::SmartLoop;
        let looped = looped_override.unwrap_or(match sound.kind {
            SoundKind::SmartLoop => self.smart_loop_audition_loop_enabled,
            _ => sound.is_loop,
        });

        let request = PlaybackRequest {
            audio: std::sync::Arc::new(decoded),
            region,
            looped,
            gain,
            grid,
            initial_transition: None,
        };
        if let Err(err) = self.audio_backend.play(request) {
            return self.fail_audition(err.to_string());
        }

        self.audition_sound_id = Some(sound.id);
        self.audition_active_region_id = None;
        self.audition_region_table = RegionIdTable::empty();
        self.audition_is_smart_loop = is_smart_loop;
        self.audition_is_looping_active = looped;
        self.audition_total_frames = frame_count;
        self.audition_sample_rate = sample_rate;
        self.audition_grid = grid;
        self.audition_last_error = None;
        Ok(())
    }

    /// Auditions a `SmartLoop` region, queuing a live quantized switch when the same
    /// `SmartLoop` is already playing and quantization is active.
    pub(crate) fn audition_smart_loop_region(
        &mut self,
        sound_id: &str,
        region_id: &str,
        looped: bool,
    ) -> Result<(), String> {
        let trimmed_sound = sound_id.trim();
        let trimmed_region = region_id.trim();
        let state = self.audio_backend.playback_state();
        let same_sound_playing =
            state.is_playing && self.audition_sound_id.as_deref() == Some(trimmed_sound);

        if same_sound_playing {
            let bridge = self
                .audition_bridge_region_id
                .clone()
                .filter(|b| b != trimmed_region);
            return self.audition_smart_loop_transition(
                trimmed_sound,
                trimmed_region,
                bridge.as_deref(),
                looped,
            );
        }

        let Some(sound) = self
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == trimmed_sound && s.kind == SoundKind::SmartLoop)
            .cloned()
        else {
            return self.fail_audition(format!("SmartLoop sound '{trimmed_sound}' was not found."));
        };
        let Some(region_spec) = self.resolve_smart_loop_region_spec(&sound, trimmed_region) else {
            return self.fail_audition(format!(
                "SmartLoop region '{trimmed_region}' was not found on '{trimmed_sound}'."
            ));
        };

        let decoded = match self.load_audition_wav(&sound) {
            Ok(audio) => audio,
            Err(msg) => return self.fail_audition(msg),
        };
        let frame_count = decoded.frame_count;
        let sample_rate = decoded.sample_rate;
        let mut region_table = self.build_smart_loop_region_table(&sound);
        let region = match Self::build_smart_loop_playback_region(
            &mut region_table,
            trimmed_region,
            region_spec,
            sample_rate,
            frame_count,
        ) {
            Ok(r) => r,
            Err(err) => return self.fail_audition(err),
        };

        let grid = self.build_grid_for_sound(&sound, sample_rate);
        let gain = self.audition_bus_gain(&sound);
        let request = PlaybackRequest {
            audio: std::sync::Arc::new(decoded),
            region,
            looped,
            gain,
            grid,
            initial_transition: None,
        };
        if let Err(err) = self.audio_backend.play(request) {
            return self.fail_audition(err.to_string());
        }

        self.audition_sound_id = Some(sound.id);
        self.audition_active_region_id = Some(trimmed_region.to_string());
        self.audition_region_table = region_table;
        self.audition_is_smart_loop = true;
        self.audition_is_looping_active = looped;
        self.audition_total_frames = frame_count;
        self.audition_sample_rate = sample_rate;
        self.audition_grid = grid;
        self.audition_last_error = None;
        Ok(())
    }

    /// Queues a live quantized transition (with optional `bridge_region_id`) on an active
    /// `SmartLoop`, or starts playback via the bridge/target directly when stopped.
    pub(crate) fn audition_smart_loop_transition(
        &mut self,
        sound_id: &str,
        target_region_id: &str,
        bridge_region_id: Option<&str>,
        looped: bool,
    ) -> Result<(), String> {
        let trimmed_sound = sound_id.trim();
        let trimmed_target = target_region_id.trim();
        let trimmed_bridge = bridge_region_id.map(str::trim).filter(|id| !id.is_empty());

        let Some(sound) = self
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == trimmed_sound && s.kind == SoundKind::SmartLoop)
            .cloned()
        else {
            return self.fail_audition(format!("SmartLoop sound '{trimmed_sound}' was not found."));
        };
        let Some(target_spec) = self.resolve_smart_loop_region_spec(&sound, trimmed_target) else {
            return self.fail_audition(format!(
                "SmartLoop target region '{trimmed_target}' was not found on '{trimmed_sound}'."
            ));
        };
        let bridge_spec = match trimmed_bridge {
            Some(bid) => {
                let Some(spec) = self.resolve_smart_loop_region_spec(&sound, bid) else {
                    return self.fail_audition(format!(
                        "SmartLoop bridge region '{bid}' was not found on '{trimmed_sound}'."
                    ));
                };
                Some((bid, spec))
            }
            None => None,
        };

        let state = self.audio_backend.playback_state();
        if state.is_playing
            && self.audition_sound_id.as_deref() == Some(trimmed_sound)
            && self.audition_total_frames > 0
            && self.audition_sample_rate > 0
        {
            return self.queue_live_smart_loop_transition(
                &sound,
                state,
                trimmed_target,
                target_spec,
                bridge_spec,
                looped,
            );
        }

        let decoded = match self.load_audition_wav(&sound) {
            Ok(audio) => audio,
            Err(msg) => return self.fail_audition(msg),
        };
        let frame_count = decoded.frame_count;
        let sample_rate = decoded.sample_rate;
        let mut region_table = self.build_smart_loop_region_table(&sound);
        let target_region = match Self::build_smart_loop_playback_region(
            &mut region_table,
            trimmed_target,
            target_spec,
            sample_rate,
            frame_count,
        ) {
            Ok(r) => r,
            Err(err) => return self.fail_audition(err),
        };

        let (initial_region, initial_looped, initial_transition, initial_active_id) =
            if let Some((bid, spec)) = bridge_spec {
                let bridge_region = match Self::build_smart_loop_playback_region(
                    &mut region_table,
                    bid,
                    spec,
                    sample_rate,
                    frame_count,
                ) {
                    Ok(r) => r,
                    Err(err) => return self.fail_audition(err),
                };
                let offset_mode =
                    self.resolve_smart_loop_offset_mode(&sound, Some(bid), trimmed_target);
                let pending = PendingRegionTransition {
                    target_region,
                    bridge_region: None,
                    quantize: AuditionQuantizeMode::RegionEnd,
                    looped,
                    crossfade_ms: 0.0,
                    offset_mode,
                };
                (bridge_region, false, Some(pending), bid.to_string())
            } else {
                (target_region, looped, None, trimmed_target.to_string())
            };

        let grid = self.build_grid_for_sound(&sound, sample_rate);
        let gain = self.audition_bus_gain(&sound);
        let request = PlaybackRequest {
            audio: std::sync::Arc::new(decoded),
            region: initial_region,
            looped: initial_looped,
            gain,
            grid,
            initial_transition,
        };
        if let Err(err) = self.audio_backend.play(request) {
            return self.fail_audition(err.to_string());
        }

        self.audition_sound_id = Some(sound.id);
        self.audition_active_region_id = Some(initial_active_id);
        self.audition_region_table = region_table;
        self.audition_is_smart_loop = true;
        self.audition_is_looping_active = looped;
        self.audition_total_frames = frame_count;
        self.audition_sample_rate = sample_rate;
        self.audition_grid = grid;
        self.audition_last_error = None;
        Ok(())
    }

    fn queue_live_smart_loop_transition(
        &mut self,
        sound: &SoundView,
        state: BackendPlaybackState,
        trimmed_target: &str,
        target_spec: SmartLoopRegion,
        bridge_spec: Option<(&str, SmartLoopRegion)>,
        looped: bool,
    ) -> Result<(), String> {
        let active_region_id = self
            .audition_region_table
            .resolve(state.active_region_token);
        let crossfade_ms =
            self.resolve_smart_loop_crossfade_ms(sound, active_region_id, trimmed_target);
        let offset_mode =
            self.resolve_smart_loop_offset_mode(sound, active_region_id, trimmed_target);
        let target_region = match Self::build_smart_loop_playback_region(
            &mut self.audition_region_table,
            trimmed_target,
            target_spec,
            self.audition_sample_rate,
            self.audition_total_frames,
        ) {
            Ok(r) => r,
            Err(err) => return self.fail_audition(err),
        };
        let bridge_region = match bridge_spec {
            Some((bid, spec)) => match Self::build_smart_loop_playback_region(
                &mut self.audition_region_table,
                bid,
                spec,
                self.audition_sample_rate,
                self.audition_total_frames,
            ) {
                Ok(r) => Some(r),
                Err(err) => return self.fail_audition(err),
            },
            None => None,
        };

        let transition = PendingRegionTransition {
            target_region,
            bridge_region,
            quantize: self.audition_quantize_mode,
            looped,
            crossfade_ms,
            offset_mode,
        };
        if let Err(err) = self.audio_backend.queue_region_transition(transition) {
            return self.fail_audition(err.to_string());
        }
        self.audition_is_smart_loop = true;
        self.audition_is_looping_active = looped;
        self.audition_last_error = None;
        Ok(())
    }

    /// Returns a live telemetry snapshot of audition playback, quantized triggers, and meter position.
    pub(crate) fn audition_status(&mut self) -> AuditionStatusView {
        let state = self.audio_backend.playback_state();
        let active_region_id = self
            .audition_region_table
            .resolve(state.active_region_token)
            .map(ToString::to_string);
        let queued_region_id = self
            .audition_region_table
            .resolve(state.queued_region_token)
            .map(ToString::to_string);
        if !state.is_playing && self.audition_sound_id.is_some() {
            self.audition_sound_id = None;
            self.audition_active_region_id = None;
            self.audition_region_table = RegionIdTable::empty();
            self.audition_is_smart_loop = false;
            self.audition_is_looping_active = false;
        } else if let Some(active_id) = active_region_id.as_deref()
            && self.audition_active_region_id.as_deref() != Some(active_id)
        {
            self.audition_active_region_id = Some(active_id.to_string());
        }

        let total_frames = self.audition_total_frames;
        let progress = if total_frames > 0 && state.is_playing {
            (state.current_frame as f64 / total_frames as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let pending_transition_progress = state.pending_transition_frame.and_then(|tf| {
            (total_frames > 0).then(|| (tf as f64 / total_frames as f64).clamp(0.0, 1.0) as f32)
        });
        let musical_position = if state.is_playing {
            self.audition_grid
                .as_ref()
                .map(|grid| audio::frame_to_musical_position(state.current_frame, grid))
        } else {
            None
        };
        let musical_position_label = musical_position.map(MusicalPosition::format_bar_beat_tick);

        AuditionStatusView {
            is_playing: state.is_playing,
            is_smart_loop: state.is_playing && self.audition_is_smart_loop,
            sound_id: self.audition_sound_id.clone(),
            active_region_id: active_region_id.or_else(|| self.audition_active_region_id.clone()),
            queued_region_id,
            pending_transition_frame: state.pending_transition_frame,
            pending_transition_progress,
            looped: self.audition_is_looping_active,
            quantize_mode: self.audition_quantize_mode,
            current_frame: state.current_frame,
            total_frames,
            progress,
            musical_position,
            musical_position_label,
            volume: self.audio_backend.volume(),
            last_error: self.audition_last_error.clone(),
        }
    }

    /// Refreshes the active audition `MusicalGridConfig` from live `SmartLoop` draft inputs.
    pub(crate) fn refresh_active_audition_grid_from_form(&mut self) {
        if !self.audition_is_smart_loop || self.audition_sample_rate == 0 {
            return;
        }
        let form_id = self.sound_form.id.trim().to_string();
        if self.audition_sound_id.as_deref() != Some(form_id.as_str()) {
            return;
        }
        let Some(sound) = self
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == form_id && s.kind == SoundKind::SmartLoop)
            .cloned()
        else {
            return;
        };
        self.audition_grid = self.build_grid_for_sound(&sound, self.audition_sample_rate);
    }

    fn parse_smart_loop_form_grid_params(&self) -> Option<(f64, u32)> {
        let bpm = match parse_optional_f64(&self.sound_form.smart_loop_bpm, "BPM") {
            Ok(Some(v)) if v.is_finite() && v > 0.0 => v,
            _ => return None,
        };
        let beats_per_bar =
            match parse_optional_f64(&self.sound_form.smart_loop_beats_per_bar, "Beats per bar") {
                Ok(Some(v)) if v.is_finite() && v >= 1.0 => v.round() as u32,
                _ => 4,
            };
        Some((bpm, beats_per_bar))
    }

    fn resolve_smart_loop_grid_params(&self, sound: &SoundView) -> Option<(f64, u32)> {
        if self.sound_form.kind_index == SOUND_KIND_SMART_LOOP_INDEX
            && self.sound_form.id.trim() == sound.id
        {
            return self.parse_smart_loop_form_grid_params();
        }
        let sl = sound.smart_loop.as_ref()?;
        let bpm = sl.bpm.filter(|v| v.is_finite() && *v > 0.0)?;
        let beats_per_bar = sl
            .beats_per_bar
            .filter(|v| v.is_finite() && *v >= 1.0)
            .map_or(4, |v| v.round() as u32);
        Some((bpm, beats_per_bar))
    }

    fn resolve_smart_loop_crossfade_ms(
        &self,
        sound: &SoundView,
        from_region: Option<&str>,
        target_region: &str,
    ) -> f64 {
        let is_active_form = self.sound_form.kind_index == SOUND_KIND_SMART_LOOP_INDEX
            && self.sound_form.id.trim() == sound.id;
        let magnets = if is_active_form {
            self.sound_form.smart_loop_magnets.as_slice()
        } else {
            sound
                .smart_loop
                .as_ref()
                .map_or_default(|sl| sl.magnets.as_slice())
        };
        if let Some(src) = from_region
            && let Some(ms) = magnets
                .iter()
                .find(|m| m.region == src && m.target_region == target_region)
                .and_then(|m| m.crossfade_duration)
                .filter(|ms| ms.is_finite() && *ms >= 0.0)
        {
            return ms;
        }
        if is_active_form {
            match parse_optional_f64(&self.sound_form.smart_loop_crossfade, "Crossfade") {
                Ok(Some(ms)) if ms.is_finite() && ms >= 0.0 => ms,
                _ => 0.0,
            }
        } else {
            sound
                .smart_loop
                .as_ref()
                .and_then(|sl| sl.crossfade)
                .filter(|ms| ms.is_finite() && *ms >= 0.0)
                .unwrap_or(0.0)
        }
    }

    fn resolve_smart_loop_offset_mode(
        &self,
        sound: &SoundView,
        from_region: Option<&str>,
        target_region: &str,
    ) -> Option<SmartLoopOffsetMode> {
        let src = from_region?;
        let is_active_form = self.sound_form.kind_index == SOUND_KIND_SMART_LOOP_INDEX
            && self.sound_form.id.trim() == sound.id;
        let magnets = if is_active_form {
            self.sound_form.smart_loop_magnets.as_slice()
        } else {
            sound
                .smart_loop
                .as_ref()
                .map_or_default(|sl| sl.magnets.as_slice())
        };
        magnets
            .iter()
            .find(|m| m.region == src && m.target_region == target_region)
            .and_then(|m| m.offset_mode)
    }

    /// Computes normalized beat/bar grid markers for the currently selected `SmartLoop` sound.
    pub(crate) fn smart_loop_beat_grid(&self) -> Vec<BeatGridMarker> {
        if !self.smart_loop_grid_visible
            || self.sound_form.kind_index != SOUND_KIND_SMART_LOOP_INDEX
        {
            return Vec::new();
        }
        let Some((bpm, beats_per_bar)) = self.parse_smart_loop_form_grid_params() else {
            return Vec::new();
        };
        let timeline = self.smart_loop_timeline_view();
        let Some(sample_rate) = timeline.wav_sample_rate.filter(|&sr| sr > 0) else {
            return Vec::new();
        };
        let total_frames = timeline
            .wav_frames
            .unwrap_or_else(|| timeline.total_samples.max(0.0).round() as u64);
        if total_frames == 0 {
            return Vec::new();
        }
        let ppqn = self
            .snapshot
            .sequencer
            .map_or(960u32, |seq| u32::from(seq.ppqn.as_u16()));
        let Ok(grid) = MusicalGridConfig::new(bpm, beats_per_bar, ppqn, sample_rate) else {
            return Vec::new();
        };
        audio::compute_beat_grid_markers(total_frames, &grid, MAX_BEAT_GRID_MARKERS)
    }

    fn fail_audition(&mut self, message: String) -> Result<(), String> {
        self.audition_last_error = Some(message.clone());
        Err(message)
    }

    fn load_audition_wav(&self, sound: &SoundView) -> Result<DecodedPcmAudio, String> {
        let raw_source = if !sound.source_path.trim().is_empty() {
            sound.source_path.trim()
        } else {
            let effective_stem = sound.asset_stem.as_deref().unwrap_or(sound.id.as_str());
            self.core
                .project()
                .and_then(|p| p.assets.get(effective_stem))
                .and_then(|a| a.source_path.as_deref())
                .filter(|p| !p.trim().is_empty())
                .ok_or_else(|| format!("Sound '{}' has no local WAV source path.", sound.id))?
        };
        let resolved = studio_core::scenegrid::export::resolve_asset_source_path(
            raw_source,
            self.project_dir(),
        );
        audio::decode_wav_file_to_pcm(&resolved).map_err(|err| err.to_string())
    }

    fn audition_bus_gain(&self, sound: &SoundView) -> f32 {
        let Some(bus_id) = sound.bus_id.as_deref() else {
            return 1.0;
        };
        self.snapshot
            .buses
            .iter()
            .find(|b| b.id == bus_id)
            .and_then(|b| b.gain)
            .map_or(1.0, |g| (g as f32).clamp(0.0, 2.0))
    }

    fn build_grid_for_sound(
        &self,
        sound: &SoundView,
        sample_rate: u32,
    ) -> Option<MusicalGridConfig> {
        let (bpm, beats_per_bar) = self.resolve_smart_loop_grid_params(sound)?;
        let ppqn = self
            .snapshot
            .sequencer
            .map_or(960u32, |seq| u32::from(seq.ppqn.as_u16()));
        MusicalGridConfig::new(bpm, beats_per_bar, ppqn, sample_rate).ok()
    }

    fn resolve_smart_loop_region_spec(
        &self,
        sound: &SoundView,
        region_id: &str,
    ) -> Option<SmartLoopRegion> {
        if self.sound_form.kind_index == SOUND_KIND_SMART_LOOP_INDEX
            && self.sound_form.id.trim() == sound.id
            && let Some(region) = self.sound_form.smart_loop_regions.get(region_id)
        {
            return Some(*region);
        }
        sound
            .smart_loop
            .as_ref()
            .and_then(|sl| sl.regions.get(region_id))
            .copied()
            .map(Into::into)
    }

    fn build_smart_loop_region_table(&self, sound: &SoundView) -> RegionIdTable {
        if self.sound_form.kind_index == SOUND_KIND_SMART_LOOP_INDEX
            && self.sound_form.id.trim() == sound.id
        {
            return RegionIdTable::from_ids(self.sound_form.smart_loop_regions.keys().cloned());
        }
        sound
            .smart_loop
            .as_ref()
            .map_or_else(RegionIdTable::empty, |sl| {
                RegionIdTable::from_ids(sl.regions.keys().cloned())
            })
    }

    pub(super) fn audition_references_region(
        &self,
        state: BackendPlaybackState,
        region_id: &str,
    ) -> bool {
        self.audition_region_table
            .resolve(state.active_region_token)
            == Some(region_id)
            || self
                .audition_region_table
                .resolve(state.queued_region_token)
                == Some(region_id)
            || self.audition_active_region_id.as_deref() == Some(region_id)
    }

    fn build_smart_loop_playback_region(
        table: &mut RegionIdTable,
        region_id: &str,
        spec: SmartLoopRegion,
        sample_rate: u32,
        frame_count: u64,
    ) -> Result<PlaybackRegion, String> {
        let token = table.intern(region_id).ok_or_else(|| {
            format!("Exceeded SmartLoop region token capacity while registering '{region_id}'.")
        })?;
        PlaybackRegion::from_smart_loop(
            token,
            region_id,
            SmartLoopPlaybackSpec {
                start_sample: spec.start_sample,
                end_sample: spec.end_sample,
                pre_entry_ms: spec.pre_entry,
                tail_ms: spec.tail,
                sample_rate,
                frame_count,
            },
        )
        .map_err(|err| err.to_string())
    }

    pub(super) fn reconcile_audition_after_snapshot_change(&mut self) {
        let Some(ref active_sound_id) = self.audition_sound_id else {
            return;
        };
        let Some(sound) = self
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == *active_sound_id)
        else {
            self.stop_audition();
            return;
        };
        if sound.kind == SoundKind::SmartLoop {
            let state = self.audio_backend.playback_state();
            let regions = sound.smart_loop.as_ref().map(|sl| &sl.regions);
            let active_missing = self
                .audition_region_table
                .resolve(state.active_region_token)
                .is_some_and(|rid| regions.is_none_or(|map| !map.contains_key(rid)));
            let queued_missing = self
                .audition_region_table
                .resolve(state.queued_region_token)
                .is_some_and(|rid| regions.is_none_or(|map| !map.contains_key(rid)));
            if active_missing || queued_missing {
                self.stop_audition();
            }
        }
    }
}
