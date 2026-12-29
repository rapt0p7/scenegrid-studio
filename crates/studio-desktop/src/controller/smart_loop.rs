//! SmartLoop sound authoring, regions, transition roles, timeline projection, and magnets.

use std::collections::{BTreeMap, BTreeSet};

use studio_core::operations::{
    ConditionConfig, SmartLoopMagnetConfig, SmartLoopMagnetInput, SmartLoopRegion,
    SmartLoopRegionInput, SmartLoopSoundInput, SmartLoopView, SoundKind,
};

use super::DesktopController;
use super::forms::{
    CONDITION_OP_GTE_INDEX, CONSOLE_DEFAULT_SAMPLE_RATE, GRID_DIVISION_QUARTER_INDEX,
    QUANTIZE_NEXT_BAR_INDEX, RegionPickerRole, SMART_LOOP_OFFSET_UNSET_INDEX,
};
use super::helpers::{
    build_reference_picker_options, build_role_filtered_region_picker_options,
    condition_operator_from_index, decode_reference_picker_selection,
    decode_role_filtered_region_selection, decompose_quantize, format_delay_ms_display,
    format_no_transition_regions_hint, format_opt_f64, format_rename_banner, format_sample_display,
    index_from_condition_operator, index_from_offset_mode, offset_mode_from_index,
    optional_trimmed, parse_optional_f64, parse_quantize_from_fields, parse_required_f64,
    sanitize_path_input,
};
use super::views::{ReferencePickerOptions, SmartLoopTimelineSegmentView, SmartLoopTimelineView};

impl DesktopController {
    pub(super) fn clear_smart_loop_region_draft(&mut self) {
        self.sound_form.smart_loop_selected_region_id = None;
        self.sound_form.smart_loop_region_id_draft.clear();
        self.sound_form.smart_loop_region_start_draft.clear();
        self.sound_form.smart_loop_region_end_draft.clear();
        self.sound_form.smart_loop_region_pre_entry_draft = "0".to_string();
        self.sound_form.smart_loop_region_tail_draft = "0".to_string();
        self.sound_form.smart_loop_region_is_transition_draft = false;
        self.sound_form.smart_loop_region_rename_input.clear();
    }

    pub(super) fn clear_smart_loop_magnet_draft(&mut self) {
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

    pub(super) fn load_smart_loop_fields(&mut self, smart_loop: Option<SmartLoopView>) {
        if let Some(sl) = smart_loop {
            self.sound_form.smart_loop_bpm = format_opt_f64(sl.bpm);
            self.sound_form.smart_loop_beats_per_bar = format_opt_f64(sl.beats_per_bar);
            self.sound_form.smart_loop_crossfade = format_opt_f64(sl.crossfade);
            let mut regions = BTreeMap::new();
            let mut transition_regions = BTreeSet::new();
            for (region_id, region_view) in sl.regions {
                if region_view.is_transition {
                    transition_regions.insert(region_id.clone());
                }
                regions.insert(region_id, region_view.into());
            }
            self.sound_form.smart_loop_regions = regions;
            self.sound_form.smart_loop_transition_regions = transition_regions;
            self.sound_form.smart_loop_magnets = sl.magnets;
            self.clear_smart_loop_region_draft();
            self.clear_smart_loop_magnet_draft();
        } else {
            self.sound_form.smart_loop_bpm.clear();
            self.sound_form.smart_loop_beats_per_bar.clear();
            self.sound_form.smart_loop_crossfade.clear();
            self.sound_form.smart_loop_regions.clear();
            self.sound_form.smart_loop_transition_regions.clear();
            self.sound_form.smart_loop_magnets.clear();
            self.clear_smart_loop_region_draft();
            self.clear_smart_loop_magnet_draft();
        }
    }

    pub(super) fn save_smart_loop_sound(&mut self, trimmed_id: &str) {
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

    pub(crate) fn smart_loop_can_rename_selected_region(&self) -> bool {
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

    pub(super) fn load_smart_loop_region_draft(&mut self, region_id: &str) -> bool {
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
        self.sound_form.smart_loop_region_is_transition_draft = self
            .sound_form
            .smart_loop_transition_regions
            .contains(trimmed);
        self.sound_form.smart_loop_region_rename_input.clear();
        true
    }

    pub(crate) fn select_smart_loop_region(&mut self, region_id: &str) {
        let trimmed = region_id.trim();
        if self.load_smart_loop_region_draft(trimmed) {
            self.set_status_info(format!("Editing SmartLoop region '{trimmed}'."));
        } else {
            self.set_error_banner(format!("SmartLoop region '{trimmed}' was not found."));
        }
    }

    pub(crate) fn cancel_smart_loop_region_edit(&mut self) {
        self.clear_smart_loop_region_draft();
        self.set_status_info("Cancelled SmartLoop region edit.");
    }

    fn parse_smart_loop_region_draft(&self) -> Result<(String, SmartLoopRegion), String> {
        let new_id = self
            .sound_form
            .smart_loop_region_id_draft
            .trim()
            .to_string();
        if new_id.is_empty() {
            return Err("Enter a Region ID before adding or updating a region.".to_string());
        }
        let start_sample = parse_required_f64(
            &self.sound_form.smart_loop_region_start_draft,
            "Region start sample",
        )?;
        if !start_sample.is_finite() || start_sample < 0.0 || start_sample.fract() != 0.0 {
            return Err(format!(
                "Region start sample must be a finite non-negative integer, got {start_sample}."
            ));
        }
        let end_sample = parse_required_f64(
            &self.sound_form.smart_loop_region_end_draft,
            "Region end sample",
        )?;
        if !end_sample.is_finite() || end_sample < 0.0 || end_sample.fract() != 0.0 {
            return Err(format!(
                "Region end sample must be a finite non-negative integer, got {end_sample}."
            ));
        }
        if start_sample >= end_sample {
            return Err(format!(
                "Region start sample ({start_sample}) must be less than end sample ({end_sample})."
            ));
        }
        let pre_entry = match parse_optional_f64(
            &self.sound_form.smart_loop_region_pre_entry_draft,
            "Region pre-entry (ms)",
        )? {
            Some(v) if v < 0.0 => {
                return Err(format!("Region pre-entry (ms) must be >= 0.0, got {v}."));
            }
            Some(v) => v,
            None => 0.0,
        };
        let tail = match parse_optional_f64(
            &self.sound_form.smart_loop_region_tail_draft,
            "Region tail (ms)",
        )? {
            Some(v) if v < 0.0 => {
                return Err(format!("Region tail (ms) must be >= 0.0, got {v}."));
            }
            Some(v) => v,
            None => 0.0,
        };
        Ok((
            new_id,
            SmartLoopRegion::new(start_sample, end_sample, pre_entry, tail),
        ))
    }

    pub(crate) fn commit_smart_loop_region(&mut self) {
        let (new_id, region) = match self.parse_smart_loop_region_draft() {
            Ok(parsed) => parsed,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
        };

        let is_transition = self.sound_form.smart_loop_region_is_transition_draft;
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
            self.sound_form
                .smart_loop_transition_regions
                .remove(&old_id);
            if is_transition {
                self.sound_form
                    .smart_loop_transition_regions
                    .insert(new_id.clone());
            } else {
                self.sound_form
                    .smart_loop_transition_regions
                    .remove(&new_id);
            }
            format!("Updated SmartLoop region '{new_id}'.")
        } else {
            let replaced = self
                .sound_form
                .smart_loop_regions
                .insert(new_id.clone(), region)
                .is_some();
            if is_transition {
                self.sound_form
                    .smart_loop_transition_regions
                    .insert(new_id.clone());
            } else {
                self.sound_form
                    .smart_loop_transition_regions
                    .remove(&new_id);
            }
            if replaced {
                format!("Updated SmartLoop region '{new_id}'.")
            } else {
                format!("Added SmartLoop region '{new_id}'.")
            }
        };

        self.clear_smart_loop_region_draft();
        self.set_status_info(status);
    }

    pub(crate) fn remove_smart_loop_region(&mut self, region_id: &str) {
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
        if self.audition_bridge_region_id.as_deref() == Some(trimmed) {
            self.audition_bridge_region_id = None;
        }
        if self.audition_sound_id.as_deref() == Some(self.sound_form.id.trim()) {
            let state = self.audio_backend.playback_state();
            if self.audition_references_region(state, trimmed) {
                self.stop_audition();
            }
        }
        self.set_status_info(format!("Removed SmartLoop region '{trimmed}'."));
    }

    pub(crate) fn rename_selected_smart_loop_region(&mut self, new_region_id: &str) {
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
                self.reload_music_fsm_after_cross_rename();
                self.reload_selected_event_after_cross_rename();
                if self.audition_sound_id.as_deref() == Some(sound_id.as_str()) {
                    let state = self.audio_backend.playback_state();
                    if self.audition_references_region(state, &old_region_id) {
                        self.stop_audition();
                    }
                }
                if self.audition_bridge_region_id.as_deref() == Some(old_region_id.as_str()) {
                    self.audition_bridge_region_id = Some(outcome.new_id.clone());
                }
            }
            Err(err) => self.handle_operation_error(err),
        }
    }

    #[cfg(test)]
    pub(crate) fn smart_loop_region_ids(&self) -> Vec<String> {
        self.sound_form.smart_loop_regions.keys().cloned().collect()
    }

    pub(crate) fn smart_loop_loop_region_ids(&self) -> Vec<String> {
        self.sound_form
            .smart_loop_regions
            .keys()
            .filter(|id| !self.sound_form.smart_loop_transition_regions.contains(*id))
            .cloned()
            .collect()
    }

    pub(crate) fn smart_loop_transition_region_ids(&self) -> Vec<String> {
        self.sound_form
            .smart_loop_regions
            .keys()
            .filter(|id| self.sound_form.smart_loop_transition_regions.contains(*id))
            .cloned()
            .collect()
    }

    pub(super) fn saved_smart_loop_partitioned_regions(
        &self,
        sound_id: &str,
    ) -> (Vec<String>, Vec<String>, bool) {
        let trimmed = sound_id.trim();
        let Some(sound) = self
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == trimmed && s.kind == SoundKind::SmartLoop)
        else {
            return (Vec::new(), Vec::new(), false);
        };
        let Some(ref sl) = sound.smart_loop else {
            return (Vec::new(), Vec::new(), true);
        };
        let mut loop_ids = Vec::new();
        let mut transition_ids = Vec::new();
        for (region_id, region) in &sl.regions {
            if region.is_transition {
                transition_ids.push(region_id.clone());
            } else {
                loop_ids.push(region_id.clone());
            }
        }
        (loop_ids, transition_ids, true)
    }

    pub(crate) fn smart_loop_timeline_view(&self) -> SmartLoopTimelineView {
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
                "WAV sample rate is {sr} Hz (Console 0.4.0 (5792402d) AudioContext defaults to {CONSOLE_DEFAULT_SAMPLE_RATE} Hz; sample indices divide by AudioContext.sampleRate)."
            ),
            _ => String::new(),
        };

        let rate_f64 = f64::from(wav_sample_rate.unwrap_or(CONSOLE_DEFAULT_SAMPLE_RATE));
        let max_region_span = self.compute_max_region_span(rate_f64);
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
            segments.push(self.build_timeline_segment(
                idx,
                region_id,
                region,
                total_samples,
                rate_f64,
                &mut lane_ends,
                selected_id,
            ));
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

    fn compute_max_region_span(&self, rate_f64: f64) -> f64 {
        let mut max_span = 0.0_f64;
        for region in self.sound_form.smart_loop_regions.values() {
            if region.start_sample.is_finite() && region.start_sample > max_span {
                max_span = region.start_sample;
            }
            if region.end_sample.is_finite() && region.end_sample > 0.0 {
                let tail_samples = if region.tail.is_finite() && region.tail > 0.0 {
                    region.tail * rate_f64 / 1000.0
                } else {
                    0.0
                };
                let span = region.end_sample + tail_samples;
                if span > max_span {
                    max_span = span;
                }
            }
        }
        max_span
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "timeline segment projection bundles geometry and lane state without extra structs"
    )]
    fn build_timeline_segment(
        &self,
        idx: usize,
        region_id: &str,
        region: &SmartLoopRegion,
        total_samples: f64,
        rate_f64: f64,
        lane_ends: &mut Vec<f64>,
        selected_id: Option<&str>,
    ) -> SmartLoopTimelineSegmentView {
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

        let lane_index = if let Some(pos) = lane_ends.iter().position(|&lane_end| lane_end <= start)
        {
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

        let is_transition = self
            .sound_form
            .smart_loop_transition_regions
            .contains(region_id);
        let label = if is_transition {
            format!(
                "[TRN] {region_id} ({}..{})",
                format_sample_display(start),
                format_sample_display(end)
            )
        } else {
            format!(
                "{region_id} ({}..{})",
                format_sample_display(start),
                format_sample_display(end)
            )
        };
        SmartLoopTimelineSegmentView {
            region_id: region_id.to_string(),
            label,
            start_pct,
            width_pct,
            pre_start_pct,
            pre_width_pct,
            has_pre_entry,
            tail_width_pct,
            has_tail,
            lane_index,
            color_index: (idx % 4) as i32,
            is_transition,
            selected: selected_id == Some(region_id),
        }
    }

    pub(super) fn load_smart_loop_magnet_draft(&mut self, idx: usize) -> bool {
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

    fn parse_smart_loop_magnet_draft(&self) -> Result<SmartLoopMagnetConfig, String> {
        let region = self
            .sound_form
            .smart_loop_magnet_region_draft
            .trim()
            .to_string();
        if region.is_empty() {
            return Err("Select a Source Region before adding a magnet.".to_string());
        }
        let target_region = self
            .sound_form
            .smart_loop_magnet_target_region_draft
            .trim()
            .to_string();
        if target_region.is_empty() {
            return Err("Select a Target Region before adding a magnet.".to_string());
        }
        let transition_region_name =
            optional_trimmed(&self.sound_form.smart_loop_magnet_transition_region_draft);
        let quantize = parse_quantize_from_fields(
            self.sound_form.smart_loop_magnet_quantize_index,
            self.sound_form.smart_loop_magnet_grid_division_index,
            &self.sound_form.smart_loop_magnet_pulse_offset_draft,
            "SmartLoop magnet",
        )?;
        let param = self
            .sound_form
            .smart_loop_magnet_cond_param_draft
            .trim()
            .to_string();
        if param.is_empty() {
            return Err("Enter or select an RTPC Param for the magnet condition.".to_string());
        }
        let operator =
            condition_operator_from_index(self.sound_form.smart_loop_magnet_cond_operator_index)?;
        let value = parse_required_f64(
            &self.sound_form.smart_loop_magnet_cond_value_draft,
            "Magnet condition value",
        )?;
        let hysteresis = match parse_optional_f64(
            &self.sound_form.smart_loop_magnet_cond_hysteresis_draft,
            "Magnet condition hysteresis",
        )? {
            Some(v) if v < 0.0 => {
                return Err(format!(
                    "Magnet condition hysteresis must be >= 0.0, got {v}."
                ));
            }
            v => v,
        };
        let crossfade_duration = match parse_optional_f64(
            &self.sound_form.smart_loop_magnet_crossfade_draft,
            "Magnet crossfade duration (ms)",
        )? {
            Some(v) if v < 0.0 => {
                return Err(format!(
                    "Magnet crossfade duration (ms) must be >= 0.0, got {v}."
                ));
            }
            v => v,
        };
        let tail_duration = match parse_optional_f64(
            &self.sound_form.smart_loop_magnet_tail_draft,
            "Magnet tail duration (ms)",
        )? {
            Some(v) if v < 0.0 => {
                return Err(format!(
                    "Magnet tail duration (ms) must be >= 0.0, got {v}."
                ));
            }
            v => v,
        };
        let offset_mode =
            offset_mode_from_index(self.sound_form.smart_loop_magnet_offset_mode_index)?;

        Ok(SmartLoopMagnetConfig {
            region,
            target_region,
            condition: ConditionConfig::new(param, operator, value, hysteresis),
            quantize,
            transition_region_name,
            crossfade_duration,
            tail_duration,
            offset_mode,
        })
    }

    pub(crate) fn commit_smart_loop_magnet(&mut self) {
        let magnet = match self.parse_smart_loop_magnet_draft() {
            Ok(m) => m,
            Err(msg) => {
                self.set_error_banner(msg);
                return;
            }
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

    pub(crate) fn select_smart_loop_magnet(&mut self, index: i32) {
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

    pub(crate) fn cancel_smart_loop_magnet_edit(&mut self) {
        self.clear_smart_loop_magnet_draft();
        self.set_status_info("Cancelled SmartLoop magnet edit.");
    }

    pub(crate) fn remove_smart_loop_magnet(&mut self, index: i32) {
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

    pub(crate) fn move_smart_loop_magnet_up(&mut self, index: i32) {
        self.move_smart_loop_magnet(index, true);
    }

    pub(crate) fn move_smart_loop_magnet_down(&mut self, index: i32) {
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

    pub(crate) fn smart_loop_magnet_region_picker(&self) -> ReferencePickerOptions {
        build_role_filtered_region_picker_options(
            &self.smart_loop_loop_region_ids(),
            &self.smart_loop_transition_region_ids(),
            &self.sound_form.smart_loop_magnet_region_draft,
            RegionPickerRole::Loop,
            false,
        )
    }

    pub(crate) fn pick_smart_loop_magnet_region(&mut self, selection: &str) {
        let loop_ids = self.smart_loop_loop_region_ids();
        self.sound_form.smart_loop_magnet_region_draft =
            decode_role_filtered_region_selection(selection, &loop_ids);
    }

    pub(crate) fn smart_loop_magnet_target_region_picker(&self) -> ReferencePickerOptions {
        build_role_filtered_region_picker_options(
            &self.smart_loop_loop_region_ids(),
            &self.smart_loop_transition_region_ids(),
            &self.sound_form.smart_loop_magnet_target_region_draft,
            RegionPickerRole::Loop,
            false,
        )
    }

    pub(crate) fn pick_smart_loop_magnet_target_region(&mut self, selection: &str) {
        let loop_ids = self.smart_loop_loop_region_ids();
        self.sound_form.smart_loop_magnet_target_region_draft =
            decode_role_filtered_region_selection(selection, &loop_ids);
    }

    pub(crate) fn smart_loop_magnet_transition_region_picker(&self) -> ReferencePickerOptions {
        build_role_filtered_region_picker_options(
            &self.smart_loop_loop_region_ids(),
            &self.smart_loop_transition_region_ids(),
            &self.sound_form.smart_loop_magnet_transition_region_draft,
            RegionPickerRole::Transition,
            true,
        )
    }

    pub(crate) fn pick_smart_loop_magnet_transition_region(&mut self, selection: &str) {
        let transition_ids = self.smart_loop_transition_region_ids();
        self.sound_form.smart_loop_magnet_transition_region_draft =
            decode_role_filtered_region_selection(selection, &transition_ids);
    }

    pub(crate) fn smart_loop_magnet_no_transition_hint(&self) -> String {
        let has_any = !self.sound_form.smart_loop_regions.is_empty();
        let tr_count = self.smart_loop_transition_region_ids().len();
        format_no_transition_regions_hint(self.sound_form.id.trim(), has_any, tr_count)
    }

    pub(crate) fn smart_loop_magnet_cond_param_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.sound_form.smart_loop_magnet_cond_param_draft,
            false,
        )
    }

    pub(crate) fn pick_smart_loop_magnet_cond_param(&mut self, selection: &str) {
        let rtpc_ids = self.available_rtpc_param_ids();
        self.sound_form.smart_loop_magnet_cond_param_draft =
            decode_reference_picker_selection(selection, &rtpc_ids);
    }
}
