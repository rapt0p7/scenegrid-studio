//! Global RTPC parameters, inline RTPC bindings, and linear-light AA curve preview.

use std::fmt::Write as _;

use studio_core::operations::{
    RtpcBinding, RtpcBindings, RtpcCurve, RtpcParamUpsertInput, RtpcTargetProperty, SoundKind,
    evaluate_rtpc_curve,
};

use crate::canvas::{LinearCanvas, srgb_rgb_to_linear};

use super::DesktopController;
use super::forms::{
    RTPC_CURVE_MODE_POINTS, RTPC_CURVE_MODE_PRESET, RtpcBindingEditorState, RtpcEditorContext,
    RtpcParamFormState, RtpcPointDraft, SOUND_KIND_LAYERED_INDEX, SOUND_KIND_SMART_LOOP_INDEX,
};
use super::helpers::{
    build_reference_picker_options, decode_reference_picker_selection, format_opt_f64,
    format_rtpc_curve_summary, format_rtpc_number, index_from_rtpc_target, parse_optional_f64,
    parse_rtpc_draft_curve, rtpc_preset_from_index, rtpc_target_from_index, rtpc_target_quirk_hint,
};
use super::views::{
    ReferencePickerOptions, RtpcBindingRowView, RtpcCurveImageBuffer, RtpcCurveMarkerView,
    RtpcCurvePreviewView, RtpcSectionMetaView,
};

const RTPC_CURVE_SAMPLE_SEGMENTS: usize = 48;
const RTPC_PRESET_SEED_POINT_COUNT: usize = 5;
const RTPC_VIEWBOX_MIN: f64 = 4.0;
const RTPC_VIEWBOX_SPAN: f64 = 92.0;

pub(crate) const RTPC_CANVAS_MIN_LOGICAL_WIDTH: u32 = 160;
pub(crate) const RTPC_CANVAS_MAX_LOGICAL_WIDTH: u32 = 4096;
pub(crate) const RTPC_CANVAS_MIN_LOGICAL_HEIGHT: u32 = 80;
pub(crate) const RTPC_CANVAS_MAX_LOGICAL_HEIGHT: u32 = 600;
pub(crate) const RTPC_CANVAS_MIN_DPR: f64 = 1.0;
pub(crate) const RTPC_CANVAS_MAX_DPR: f64 = 3.0;
const RTPC_CANVAS_MAX_BUFFER_DIM: f64 = 3840.0;
pub(crate) const RTPC_CANVAS_PAD_X_LOGICAL: f64 = 12.0;
pub(crate) const RTPC_CANVAS_PAD_Y_LOGICAL: f64 = 10.0;

// RGB palette matching centralized tokens in crates/studio-desktop/ui/theme.slint.
pub(crate) const RTPC_COLOR_BG_INPUT: [u8; 3] = [14, 14, 13];
const RTPC_COLOR_BG_BOARD: [u8; 3] = [11, 11, 10];
const RTPC_COLOR_BORDER_SUBTLE: [u8; 3] = [34, 34, 32];
const RTPC_COLOR_BORDER_DEFAULT: [u8; 3] = [42, 42, 39];
const RTPC_COLOR_BORDER_WIRE: [u8; 3] = [82, 82, 77];
pub(crate) const RTPC_COLOR_ACCENT: [u8; 3] = [255, 106, 26];
const RTPC_COLOR_ACCENT_BORDER: [u8; 3] = [154, 62, 13];
const RTPC_COLOR_INFO: [u8; 3] = [63, 169, 245];
pub(crate) const RTPC_COLOR_INK_WHITE: [u8; 3] = [255, 255, 255];

impl DesktopController {
    pub(crate) fn reset_rtpc_form(&mut self) {
        self.rtpc_form = RtpcParamFormState::default();
        self.rtpc_rename_input.clear();
    }

    pub(crate) fn save_rtpc_param(&mut self) {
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

    pub(crate) fn select_rtpc_param(&mut self, id: &str) {
        if let Some(param) = self.snapshot.rtpc_params.iter().find(|p| p.id == id) {
            self.rtpc_rename_input.clear();
            self.rtpc_form.id = param.id.clone();
            self.rtpc_form.default_value = format_opt_f64(param.default_value);
            self.rtpc_form.attack = format_opt_f64(param.attack);
            self.rtpc_form.release = format_opt_f64(param.release);
        }
    }

    pub(crate) fn remove_rtpc_param(&mut self, id: &str) {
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

    pub(crate) fn rtpc_draft(&self, ctx: RtpcEditorContext) -> &RtpcBindingEditorState {
        match ctx {
            RtpcEditorContext::Bus => &self.bus_rtpc_draft,
            RtpcEditorContext::SnapshotBus => &self.snapshot_rtpc_draft,
            RtpcEditorContext::Sound => &self.sound_rtpc_draft,
        }
    }

    pub(crate) fn rtpc_draft_mut(&mut self, ctx: RtpcEditorContext) -> &mut RtpcBindingEditorState {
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

    pub(crate) fn rtpc_section_meta(&self, ctx: RtpcEditorContext) -> RtpcSectionMetaView {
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

    pub(crate) fn rtpc_binding_rows(&self, ctx: RtpcEditorContext) -> Vec<RtpcBindingRowView> {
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

    pub(crate) fn rtpc_game_param_picker(&self, ctx: RtpcEditorContext) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.rtpc_draft(ctx).game_param,
            false,
        )
    }

    pub(crate) fn rtpc_send_target_picker(&self, ctx: RtpcEditorContext) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_bus_ids(),
            &self.rtpc_draft(ctx).send_target_bus,
            false,
        )
    }

    #[cfg(test)]
    pub(crate) fn rtpc_curve_preview(&self, ctx: RtpcEditorContext) -> RtpcCurvePreviewView {
        let draft = self.rtpc_draft(ctx);
        compute_rtpc_curve_preview_with_dpr(draft, draft.canvas_dpr)
    }

    pub(crate) fn rtpc_curve_preview_with_dpr(
        &self,
        ctx: RtpcEditorContext,
        dpr: f64,
    ) -> RtpcCurvePreviewView {
        compute_rtpc_curve_preview_with_dpr(self.rtpc_draft(ctx), dpr)
    }

    pub(super) fn sync_rtpc_draft_for_context(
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

    pub(crate) fn select_rtpc_target(
        &mut self,
        ctx: RtpcEditorContext,
        target: RtpcTargetProperty,
    ) {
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

    pub(crate) fn select_rtpc_target_index(&mut self, ctx: RtpcEditorContext, index: i32) {
        if let Some(target) = rtpc_target_from_index(index) {
            self.select_rtpc_target(ctx, target);
        }
    }

    pub(crate) fn pick_rtpc_game_param(&mut self, ctx: RtpcEditorContext, selection: &str) {
        let rtpc_ids = self.available_rtpc_param_ids();
        self.rtpc_draft_mut(ctx).game_param =
            decode_reference_picker_selection(selection, &rtpc_ids);
    }

    pub(crate) fn pick_rtpc_send_target(&mut self, ctx: RtpcEditorContext, selection: &str) {
        let bus_ids = self.available_bus_ids();
        self.rtpc_draft_mut(ctx).send_target_bus =
            decode_reference_picker_selection(selection, &bus_ids);
    }

    pub(crate) fn set_rtpc_curve_mode(&mut self, ctx: RtpcEditorContext, mode_index: i32) {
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

    pub(crate) fn set_rtpc_preset_type(&mut self, ctx: RtpcEditorContext, preset_index: i32) {
        if rtpc_preset_from_index(preset_index).is_some() {
            self.rtpc_draft_mut(ctx).preset_type_index = preset_index;
        }
    }

    pub(crate) fn edit_rtpc_point_x(
        &mut self,
        ctx: RtpcEditorContext,
        index: usize,
        value: String,
    ) {
        let draft = self.rtpc_draft_mut(ctx);
        if let Some(pt) = draft.points.get_mut(index) {
            pt.x = value;
            draft.points_are_unedited_default = false;
        }
    }

    pub(crate) fn edit_rtpc_point_y(
        &mut self,
        ctx: RtpcEditorContext,
        index: usize,
        value: String,
    ) {
        let draft = self.rtpc_draft_mut(ctx);
        if let Some(pt) = draft.points.get_mut(index) {
            pt.y = value;
            draft.points_are_unedited_default = false;
        }
    }

    pub(crate) fn add_rtpc_point(&mut self, ctx: RtpcEditorContext) {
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

    pub(crate) fn remove_rtpc_point(&mut self, ctx: RtpcEditorContext, index: usize) {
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

    pub(crate) fn update_rtpc_probe(&mut self, ctx: RtpcEditorContext, u: f64) {
        if u.is_finite() {
            self.rtpc_draft_mut(ctx).probe_u = Some(u.clamp(0.0, 1.0));
        }
    }

    pub(crate) fn clear_rtpc_probe(&mut self, ctx: RtpcEditorContext) {
        self.rtpc_draft_mut(ctx).probe_u = None;
    }

    pub(crate) fn set_rtpc_canvas_size(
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

    pub(crate) fn set_rtpc_canvas_dpr_all(&mut self, dpr: f64) -> bool {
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

    pub(crate) fn save_rtpc_binding(&mut self, ctx: RtpcEditorContext) {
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

    pub(crate) fn remove_rtpc_binding(
        &mut self,
        ctx: RtpcEditorContext,
        target: RtpcTargetProperty,
    ) {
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

    pub(crate) fn remove_rtpc_binding_index(&mut self, ctx: RtpcEditorContext, target_index: i32) {
        if let Some(target) = rtpc_target_from_index(target_index) {
            self.remove_rtpc_binding(ctx, target);
        }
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

#[derive(Clone, Copy)]
struct CanvasGeometry {
    buf_w: u32,
    buf_h: u32,
    scale: f64,
    plot_left: f64,
    plot_right: f64,
    plot_top: f64,
    plot_bottom: f64,
}

fn resolve_canvas_geometry(draft: &RtpcBindingEditorState, dpr_override: f64) -> CanvasGeometry {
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

    CanvasGeometry {
        buf_w,
        buf_h,
        scale,
        plot_left,
        plot_right,
        plot_top,
        plot_bottom,
    }
}

fn draw_curve_underfill(
    canvas: &mut LinearCanvas,
    geom: CanvasGeometry,
    polyline_px: &[(f64, f64)],
    accent_lin: [f32; 3],
) {
    if polyline_px.len() < 2 {
        return;
    }
    let plot_h = (geom.plot_bottom - geom.plot_top).max(1.0);
    let col_start = geom.plot_left.floor().max(0.0) as u32;
    let col_end = (geom.plot_right.ceil().max(0.0) as u32).min(geom.buf_w.saturating_sub(1));
    let row_start = geom.plot_top.floor().max(0.0) as u32;
    let row_end = (geom.plot_bottom.ceil().max(0.0) as u32).min(geom.buf_h.saturating_sub(1));
    let mut seg_idx = 0usize;
    let w = geom.buf_w as usize;

    for ix in col_start..=col_end {
        let x = ix as f64 + 0.5;
        if x < geom.plot_left - 0.5 || x > geom.plot_right + 0.5 {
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
        let fill_top = curve_y.clamp(geom.plot_top, geom.plot_bottom);
        for iy in row_start..=row_end {
            let y = iy as f64 + 0.5;
            if y < fill_top - 0.5 || y > geom.plot_bottom + 0.5 {
                continue;
            }
            let cov = (y - (fill_top - 0.5))
                .min((geom.plot_bottom + 0.5) - y)
                .clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let v_t = ((geom.plot_bottom - y) / plot_h).clamp(0.0, 1.0);
            let alpha = ((0.015 + 0.095 * v_t) * cov) as f32;
            canvas.blend_pixel(iy as usize * w + ix as usize, accent_lin, alpha);
        }
    }
}

fn render_rtpc_curve_rgba(
    geom: CanvasGeometry,
    polyline_px: &[(f64, f64)],
    markers_px: &[(f64, f64, bool)],
    probe_px: Option<(f64, f64)>,
) -> RtpcCurveImageBuffer {
    let mut canvas = LinearCanvas::new(geom.buf_w, geom.buf_h, RTPC_COLOR_BG_INPUT);

    let bg_board_lin = srgb_rgb_to_linear(RTPC_COLOR_BG_BOARD);
    let bg_input_lin = srgb_rgb_to_linear(RTPC_COLOR_BG_INPUT);
    let border_subtle_lin = srgb_rgb_to_linear(RTPC_COLOR_BORDER_SUBTLE);
    let border_default_lin = srgb_rgb_to_linear(RTPC_COLOR_BORDER_DEFAULT);
    let border_wire_lin = srgb_rgb_to_linear(RTPC_COLOR_BORDER_WIRE);
    let accent_lin = srgb_rgb_to_linear(RTPC_COLOR_ACCENT);
    let accent_border_lin = srgb_rgb_to_linear(RTPC_COLOR_ACCENT_BORDER);
    let info_lin = srgb_rgb_to_linear(RTPC_COLOR_INFO);
    let ink_white_lin = srgb_rgb_to_linear(RTPC_COLOR_INK_WHITE);

    let plot_w = (geom.plot_right - geom.plot_left).max(1.0);
    let plot_h = (geom.plot_bottom - geom.plot_top).max(1.0);
    let grid_half_w = 0.5;

    for (idx, frac) in [0.0_f64, 0.25, 0.5, 0.75, 1.0].into_iter().enumerate() {
        let color_lin = if idx == 2 {
            border_default_lin
        } else {
            border_subtle_lin
        };
        let gy = geom.plot_top + frac * plot_h;
        let gx = geom.plot_left + frac * plot_w;
        canvas.draw_aa_hline(
            geom.plot_left,
            geom.plot_right,
            gy,
            grid_half_w,
            color_lin,
            1.0,
        );
        canvas.draw_aa_vline(
            gx,
            geom.plot_top,
            geom.plot_bottom,
            grid_half_w,
            color_lin,
            1.0,
        );
    }

    draw_curve_underfill(&mut canvas, geom, polyline_px, accent_lin);

    let mut scratch = Vec::new();
    canvas.draw_aa_polyline_sdf(polyline_px, 1.0 * geom.scale, accent_lin, &mut scratch);

    for &(mx, my, is_control_point) in markers_px {
        if is_control_point {
            canvas.draw_aa_disc(mx, my, 5.0 * geom.scale, bg_board_lin, 1.0);
            canvas.draw_aa_disc(mx, my, 4.0 * geom.scale, accent_lin, 1.0);
            canvas.draw_aa_disc(mx, my, 1.8 * geom.scale, bg_input_lin, 1.0);
        } else {
            canvas.draw_aa_disc(mx, my, 4.5 * geom.scale, bg_board_lin, 1.0);
            canvas.draw_aa_disc(mx, my, 3.5 * geom.scale, info_lin, 1.0);
            canvas.draw_aa_disc(mx, my, 1.5 * geom.scale, bg_input_lin, 1.0);
        }
    }

    if let Some((px, py)) = probe_px {
        canvas.draw_aa_vline(
            px,
            geom.plot_top,
            geom.plot_bottom,
            0.55 * geom.scale,
            accent_border_lin,
            0.75,
        );
        canvas.draw_aa_hline(
            geom.plot_left,
            geom.plot_right,
            py,
            0.55 * geom.scale,
            border_wire_lin,
            0.45,
        );
        canvas.draw_aa_disc(px, py, 5.8 * geom.scale, bg_board_lin, 1.0);
        canvas.draw_aa_disc(px, py, 4.8 * geom.scale, accent_lin, 1.0);
        canvas.draw_aa_disc(px, py, 2.4 * geom.scale, ink_white_lin, 1.0);
    }

    RtpcCurveImageBuffer {
        width: geom.buf_w,
        height: geom.buf_h,
        rgba: canvas.into_rgba_bytes(),
    }
}

#[cfg(test)]
pub(crate) fn compute_rtpc_curve_preview(draft: &RtpcBindingEditorState) -> RtpcCurvePreviewView {
    compute_rtpc_curve_preview_with_dpr(draft, draft.canvas_dpr)
}

fn sample_curve_svg_and_y_bounds(
    curve: &RtpcCurve,
    x_min: f64,
    x_span: f64,
) -> Result<(f64, f64, bool, String), String> {
    let mut samples = Vec::with_capacity(RTPC_CURVE_SAMPLE_SEGMENTS + 1);
    for i in 0..=RTPC_CURVE_SAMPLE_SEGMENTS {
        let t = (i as f64) / (RTPC_CURVE_SAMPLE_SEGMENTS as f64);
        let x = x_min + t * x_span;
        let y = evaluate_rtpc_curve(curve, x)
            .ok_or_else(|| "Unable to evaluate RTPC curve across the X range.".to_string())?;
        if !y.is_finite() {
            return Err("RTPC curve produced a non-finite Y value.".to_string());
        }
        samples.push((x, y));
    }

    let mut y_lo = samples[0].1;
    let mut y_hi = samples[0].1;
    for &(_, y) in &samples[1..] {
        y_lo = y_lo.min(y);
        y_hi = y_hi.max(y);
    }
    match curve {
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
    let mut svg_commands = String::with_capacity(samples.len() * 16);
    for (idx, &(x, y)) in samples.iter().enumerate() {
        let sx = RTPC_VIEWBOX_MIN + ((x - x_min) / x_span) * RTPC_VIEWBOX_SPAN;
        let sy = if is_flat {
            50.0
        } else {
            (RTPC_VIEWBOX_MIN + RTPC_VIEWBOX_SPAN)
                - ((y - y_lo) / (y_hi - y_lo)) * RTPC_VIEWBOX_SPAN
        };
        if !sx.is_finite() || !sy.is_finite() {
            return Err("RTPC curve coordinates overflowed preview bounds.".to_string());
        }
        if idx == 0 {
            let _ = write!(svg_commands, "M {sx:.2} {sy:.2}");
        } else {
            let _ = write!(svg_commands, " L {sx:.2} {sy:.2}");
        }
    }

    Ok((y_lo, y_hi, is_flat, svg_commands))
}

fn project_polyline_px(
    curve: &RtpcCurve,
    geom: CanvasGeometry,
    x_min: f64,
    x_span: f64,
    y_lo: f64,
    y_hi: f64,
    is_flat: bool,
) -> Result<Vec<(f64, f64)>, String> {
    let plot_w = geom.plot_right - geom.plot_left;
    let plot_h = geom.plot_bottom - geom.plot_top;
    let map_px = |x: f64| -> f64 { geom.plot_left + ((x - x_min) / x_span) * plot_w };
    let map_py = |y: f64| -> f64 {
        if is_flat {
            geom.plot_top + 0.5 * plot_h
        } else {
            geom.plot_bottom - ((y - y_lo) / (y_hi - y_lo)) * plot_h
        }
    };

    let preset_segments = ((geom.buf_w / 2) as usize).clamp(160, 640);
    match curve {
        RtpcCurve::Preset { .. } => {
            let mut pts = Vec::with_capacity(preset_segments + 1);
            for i in 0..=preset_segments {
                let t = (i as f64) / (preset_segments as f64);
                let x = x_min + t * x_span;
                let y = evaluate_rtpc_curve(curve, x).ok_or_else(|| {
                    "Unable to evaluate RTPC curve across the X range.".to_string()
                })?;
                if !y.is_finite() {
                    return Err("RTPC curve produced a non-finite Y value.".to_string());
                }
                pts.push((map_px(x), map_py(y)));
            }
            Ok(pts)
        }
        RtpcCurve::Points(pts) => {
            let mut verts = Vec::with_capacity(pts.len());
            for pt in pts {
                let y = evaluate_rtpc_curve(curve, pt.x).ok_or_else(|| {
                    "Unable to evaluate RTPC curve at a control point.".to_string()
                })?;
                if !y.is_finite() {
                    return Err("RTPC curve produced a non-finite Y value.".to_string());
                }
                verts.push((map_px(pt.x), map_py(y)));
            }
            Ok(verts)
        }
    }
}

fn project_curve_markers(
    curve: &RtpcCurve,
    polyline_px: &[(f64, f64)],
    buf_w: u32,
    buf_h: u32,
) -> (Vec<RtpcCurveMarkerView>, Vec<(f64, f64, bool)>) {
    match curve {
        RtpcCurve::Points(pts) => {
            let mut views = Vec::with_capacity(pts.len());
            let mut raw = Vec::with_capacity(pts.len());
            for &(mx, my) in polyline_px {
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
    }
}

pub(crate) fn compute_rtpc_curve_preview_with_dpr(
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

    let (y_lo, y_hi, is_flat, svg_commands) =
        match sample_curve_svg_and_y_bounds(&curve, x_min, x_span) {
            Ok(v) => v,
            Err(msg) => return invalid_rtpc_curve_preview(msg),
        };

    let geom = resolve_canvas_geometry(draft, dpr_override);
    let polyline_px = match project_polyline_px(&curve, geom, x_min, x_span, y_lo, y_hi, is_flat) {
        Ok(pts) => pts,
        Err(msg) => return invalid_rtpc_curve_preview(msg),
    };
    let (markers, markers_px) = project_curve_markers(&curve, &polyline_px, geom.buf_w, geom.buf_h);

    let plot_w = geom.plot_right - geom.plot_left;
    let plot_h = geom.plot_bottom - geom.plot_top;
    let (probe_active, probe_x_pct, probe_y_pct, probe_label, probe_px) = if let Some(u) =
        draft.probe_u
        && u.is_finite()
    {
        let u_clamped = u.clamp(0.0, 1.0);
        let px = x_min + u_clamped * x_span;
        if let Some(py) = evaluate_rtpc_curve(&curve, px)
            && py.is_finite()
        {
            let pbx = geom.plot_left + ((px - x_min) / x_span) * plot_w;
            let pby = if is_flat {
                geom.plot_top + 0.5 * plot_h
            } else {
                geom.plot_bottom - ((py - y_lo) / (y_hi - y_lo)) * plot_h
            };
            (
                true,
                (pbx / f64::from(geom.buf_w)) as f32,
                (pby / f64::from(geom.buf_h)) as f32,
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
        geom,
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
