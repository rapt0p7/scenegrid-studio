//! Bus CRUD, filter/sidechain configuration, and bus send pickers.

use studio_core::operations::{BusFilterConfig, BusSidechainConfig, BusUpsertInput};

use super::DesktopController;
use super::forms::{
    BUS_FILTER_NONE_INDEX, BUS_FILTER_REVERB_INDEX, BusFormState, DEFAULT_BIQUAD_FREQUENCY,
    RtpcBindingEditorState, RtpcEditorContext, default_bus_form,
};
use super::helpers::{
    biquad_type_from_index, build_reference_picker_options, decode_reference_picker_selection,
    format_opt_f64, index_from_bus_filter, optional_trimmed, parse_biquad_filter,
    parse_required_f64, parse_reverb_filter,
};
use super::views::ReferencePickerOptions;

impl DesktopController {
    pub(crate) fn reset_bus_form(&mut self) {
        self.bus_form = default_bus_form();
        self.bus_rename_input.clear();
        self.bus_rtpc_draft = RtpcBindingEditorState::default();
    }

    pub(crate) fn set_bus_filter_type_index(&mut self, index: i32) {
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

    pub(crate) fn save_bus(&mut self) {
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

    pub(crate) fn select_bus(&mut self, id: &str) {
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

    pub(crate) fn remove_bus(&mut self, id: &str) {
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

    pub(crate) fn remove_bus_send(&mut self, bus_id: &str, target: &str) {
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

    pub(crate) fn bus_send_target_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(&self.available_bus_ids(), &self.bus_form.send_target, true)
    }

    pub(crate) fn pick_bus_send_target(&mut self, selection: &str) {
        let bus_ids = self.available_bus_ids();
        self.bus_form.send_target = decode_reference_picker_selection(selection, &bus_ids);
    }
}
