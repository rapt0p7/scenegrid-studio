//! Sound CRUD (Leaf, Container, Layered, Switch, Scatterer) and reference pickers.

use studio_core::operations::{
    ContainerSoundUpsertInput, ContainerSourceItem, LayerConfig, LayeredSoundUpsertInput,
    LeafSoundUpsertInput, ScattererSoundUpsertInput, ScattererSyncConfig, SoundDuckingConfig,
    SoundKind, SoundView, SpatialConfig, SpatialSetting, SwitchSoundUpsertInput,
};

use super::DesktopController;
use super::forms::{
    CONTAINER_MODE_RANDOM_INDEX, DEFAULT_SCATTERER_SPAWN_MAX, DEFAULT_SCATTERER_SPAWN_MIN,
    DUCKING_SIDECHAIN_SUFFIX, GRID_DIVISION_QUARTER_INDEX, ParsedVariation,
    QUANTIZE_NEXT_BEAT_INDEX, RtpcBindingEditorState, RtpcEditorContext,
    SOUND_KIND_CONTAINER_INDEX, SOUND_KIND_LAYERED_INDEX, SOUND_KIND_LEAF_INDEX,
    SOUND_KIND_SCATTERER_INDEX, SOUND_KIND_SMART_LOOP_INDEX, SOUND_KIND_SWITCH_INDEX,
    SOUND_SPATIAL_MODE_CUSTOM, SOUND_SPATIAL_MODE_FALSE, SOUND_SPATIAL_MODE_NONE,
    SOUND_SPATIAL_MODE_TRUE, SPATIAL_DIST_DEFAULT_INDEX, SPATIAL_PAN_DEFAULT_INDEX,
    default_sound_form,
};
use super::helpers::{
    build_reference_picker_options, container_mode_from_index, decode_reference_picker_selection,
    decompose_quantize, format_decimal_display, format_delay_ms_display, format_opt_display,
    format_opt_f64, index_from_container_mode, index_from_sound_kind,
    index_from_spatial_distance_model, index_from_spatial_panning_model,
    index_from_spatial_setting, is_editable_sound_kind, optional_trimmed, parse_ducking_targets,
    parse_optional_f64, parse_optional_range, parse_optional_u32, parse_quantize_from_fields,
    parse_required_f64, sanitize_path_input, spatial_distance_model_from_index,
    spatial_panning_model_from_index,
};
use super::views::ReferencePickerOptions;

impl DesktopController {
    pub(crate) fn reset_sound_form(&mut self) {
        self.sound_form = default_sound_form();
        self.sound_rename_input.clear();
        self.sound_rtpc_draft = RtpcBindingEditorState::default();
        self.audition_bridge_region_id = None;
    }

    pub(crate) fn active_sound_kind(&self) -> Option<SoundKind> {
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

    pub(crate) fn selected_deferred_sound_notice(&self) -> String {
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

    pub(crate) fn set_sound_kind_index(&mut self, index: i32) {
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

    pub(crate) fn commit_container_source(&mut self) {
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

    pub(crate) fn select_container_source(&mut self, index: i32) {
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

    pub(crate) fn cancel_container_source_edit(&mut self) {
        self.clear_container_source_draft();
        self.set_status_info("Cancelled container source edit.");
    }

    pub(crate) fn remove_container_source(&mut self, index: i32) {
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

    pub(crate) fn move_container_source_up(&mut self, index: i32) {
        self.move_container_source(index, true);
    }

    pub(crate) fn move_container_source_down(&mut self, index: i32) {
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

    pub(crate) fn commit_scatterer_source(&mut self) {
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

    pub(crate) fn select_scatterer_source(&mut self, index: i32) {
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

    pub(crate) fn cancel_scatterer_source_edit(&mut self) {
        self.clear_scatterer_source_draft();
        self.set_status_info("Cancelled scatterer source edit.");
    }

    pub(crate) fn remove_scatterer_source(&mut self, index: i32) {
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

    pub(crate) fn move_scatterer_source_up(&mut self, index: i32) {
        self.move_scatterer_source(index, true);
    }

    pub(crate) fn move_scatterer_source_down(&mut self, index: i32) {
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

    pub(crate) fn commit_switch_entry(&mut self) {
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

    pub(crate) fn select_switch_entry(&mut self, key: &str) {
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

    pub(crate) fn cancel_switch_entry_edit(&mut self) {
        self.clear_switch_entry_draft();
        self.set_status_info("Cancelled switch entry edit.");
    }

    pub(crate) fn remove_switch_entry(&mut self, key: &str) {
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

    pub(crate) fn commit_layered_layer(&mut self) {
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

    pub(crate) fn select_layered_layer(&mut self, index: i32) {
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

    pub(crate) fn cancel_layered_layer_edit(&mut self) {
        self.clear_layered_layer_draft();
        self.set_status_info("Cancelled layer edit.");
    }

    pub(crate) fn remove_layered_layer(&mut self, index: i32) {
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

    pub(crate) fn move_layered_layer_up(&mut self, index: i32) {
        self.move_layered_layer(index, true);
    }

    pub(crate) fn move_layered_layer_down(&mut self, index: i32) {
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

    pub(crate) fn set_sound_spatial_mode_index(&mut self, index: i32) {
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

    pub(crate) fn save_sound(&mut self) {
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
        let variation = match self.parse_sound_variation_from_form() {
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
            pitch_var: variation.pitch_var,
            volume_var: variation.volume_var,
            random_offset: variation.random_offset,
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
        let tail = optional_trimmed(&self.sound_form.tail);

        let input = ContainerSoundUpsertInput {
            id: self.sound_form.id.clone(),
            bus_id: optional_trimmed(&self.sound_form.bus_id),
            mode,
            sources: self.sound_form.container_sources.clone(),
            volume_range,
            pitch_range,
            pitch_var: variation.pitch_var,
            volume_var: variation.volume_var,
            random_offset: variation.random_offset,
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

    pub(crate) fn select_sound(&mut self, id: &str) {
        let Some(s) = self.snapshot.sounds.iter().find(|s| s.id == id).cloned() else {
            return;
        };
        if self.sound_form.id.trim() != id.trim() {
            self.audition_bridge_region_id = None;
        }
        self.sound_rename_input.clear();
        self.sound_form.kind_index = index_from_sound_kind(s.kind);
        self.sound_form.id = s.id.clone();
        self.sound_form.bus_id = s.bus_id.clone().unwrap_or_default();
        self.sound_form.source_path = s.source_path.clone();
        self.sound_form.stem = s.asset_stem.clone().unwrap_or_default();
        self.sound_form.bank_id = s.bank_id.clone();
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
        self.sound_form.tail = s.tail.clone().unwrap_or_default();
        self.sound_form.has_panner = s.has_panner == Some(true);

        self.load_sound_ducking_and_spatial(&s);
        self.load_sound_composite_fields(s);
        self.sync_rtpc_draft_for_context(RtpcEditorContext::Sound, None);
    }

    fn load_sound_ducking_and_spatial(&mut self, s: &SoundView) {
        if let Some(ref duck) = s.ducking {
            self.sound_form.ducking_enabled = true;
            self.sound_form.ducking_targets = duck
                .target
                .as_ref()
                .map_or_default(|t| t.as_slice().join(", "));
            self.sound_form.ducking_intensity = format_opt_f64(duck.intensity);
        } else {
            self.sound_form.ducking_enabled = false;
            self.sound_form.ducking_targets.clear();
            self.sound_form.ducking_intensity.clear();
        }

        self.sound_form.spatial_mode_index = index_from_spatial_setting(s.spatial.as_ref());
        if let Some(SpatialSetting::Config(ref cfg)) = s.spatial {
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
    }

    fn load_sound_composite_fields(&mut self, s: SoundView) {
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
            self.sound_form.scatterer_spawn_min = format_delay_ms_display(scatterer.spawn_rate[0]);
            self.sound_form.scatterer_spawn_max = format_delay_ms_display(scatterer.spawn_rate[1]);
            if let Some([min, max]) = scatterer.scatter_distance {
                self.sound_form.scatterer_dist_min = min.to_string();
                self.sound_form.scatterer_dist_max = max.to_string();
            } else {
                self.sound_form.scatterer_dist_min.clear();
                self.sound_form.scatterer_dist_max.clear();
            }
            self.sound_form.scatterer_max_polyphony = format_opt_display(scatterer.max_polyphony);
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

        self.load_smart_loop_fields(s.smart_loop);
    }

    pub(crate) fn remove_sound(&mut self, id: &str) {
        let trimmed = id.trim().to_string();
        match self.core.remove_sound(id) {
            Ok(_) => {
                if self.audition_sound_id.as_deref() == Some(trimmed.as_str()) {
                    self.stop_audition();
                }
                self.finish_mutation(format!("Removed sound '{id}'."));
                if self.sound_form.id.trim() == trimmed {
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

    pub(crate) fn sound_bus_id_picker(&self) -> ReferencePickerOptions {
        let optional = matches!(
            self.sound_form.kind_index,
            SOUND_KIND_CONTAINER_INDEX | SOUND_KIND_SWITCH_INDEX
        );
        build_reference_picker_options(&self.available_bus_ids(), &self.sound_form.bus_id, optional)
    }

    pub(crate) fn pick_sound_bus_id(&mut self, selection: &str) {
        let bus_ids = self.available_bus_ids();
        self.sound_form.bus_id = decode_reference_picker_selection(selection, &bus_ids);
    }

    pub(crate) fn sound_bank_id_picker(&self) -> ReferencePickerOptions {
        let optional = self.sound_form.kind_index != SOUND_KIND_LAYERED_INDEX;
        build_reference_picker_options(
            &self.available_bank_ids(),
            &self.sound_form.bank_id,
            optional,
        )
    }

    pub(crate) fn pick_sound_bank_id(&mut self, selection: &str) {
        let bank_ids = self.available_bank_ids();
        self.sound_form.bank_id = decode_reference_picker_selection(selection, &bank_ids);
    }

    pub(crate) fn sound_tail_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(&self.available_sound_ids(), &self.sound_form.tail, true)
    }

    pub(crate) fn pick_sound_tail(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.sound_form.tail = decode_reference_picker_selection(selection, &sound_ids);
    }

    pub(crate) fn container_source_id_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_sound_ids(),
            &self.sound_form.container_source_id_draft,
            false,
        )
    }

    pub(crate) fn pick_container_source_id(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.sound_form.container_source_id_draft =
            decode_reference_picker_selection(selection, &sound_ids);
    }

    pub(crate) fn layered_layer_src_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_leaf_sound_ids(),
            &self.sound_form.layered_src_draft,
            false,
        )
    }

    pub(crate) fn pick_layered_layer_src(&mut self, selection: &str) {
        let leaf_ids = self.available_leaf_sound_ids();
        self.sound_form.layered_src_draft = decode_reference_picker_selection(selection, &leaf_ids);
    }

    pub(crate) fn switch_group_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_rtpc_param_ids(),
            &self.sound_form.switch_group,
            false,
        )
    }

    pub(crate) fn pick_switch_group(&mut self, selection: &str) {
        let rtpc_ids = self.available_rtpc_param_ids();
        self.sound_form.switch_group = decode_reference_picker_selection(selection, &rtpc_ids);
    }

    pub(crate) fn switch_default_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_sound_ids(),
            &self.sound_form.switch_default,
            true,
        )
    }

    pub(crate) fn pick_switch_default(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.sound_form.switch_default = decode_reference_picker_selection(selection, &sound_ids);
    }

    pub(crate) fn switch_entry_target_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_sound_ids(),
            &self.sound_form.switch_entry_target_draft,
            false,
        )
    }

    pub(crate) fn pick_switch_entry_target(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.sound_form.switch_entry_target_draft =
            decode_reference_picker_selection(selection, &sound_ids);
    }

    pub(crate) fn scatterer_source_id_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_sound_ids(),
            &self.sound_form.scatterer_source_id_draft,
            false,
        )
    }

    pub(crate) fn pick_scatterer_source_id(&mut self, selection: &str) {
        let sound_ids = self.available_sound_ids();
        self.sound_form.scatterer_source_id_draft =
            decode_reference_picker_selection(selection, &sound_ids);
    }

    pub(crate) fn scatterer_sync_reference_track_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_smart_loop_sound_ids(),
            &self.sound_form.scatterer_sync_reference_track_id,
            false,
        )
    }

    pub(crate) fn pick_scatterer_sync_reference_track(&mut self, selection: &str) {
        let loop_ids = self.available_smart_loop_sound_ids();
        self.sound_form.scatterer_sync_reference_track_id =
            decode_reference_picker_selection(selection, &loop_ids);
    }

    pub(crate) fn ducking_bus_picker_options(&self) -> Vec<String> {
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

    pub(crate) fn append_sound_ducking_bus(&mut self, selection: &str) {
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
}
