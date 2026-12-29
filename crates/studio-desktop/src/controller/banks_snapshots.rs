//! Banks, Snapshots, and Snapshot Bus/Send Overrides CRUD and pickers.

use std::collections::BTreeMap;

#[cfg(test)]
use studio_core::operations::SnapshotBusGainInput;
use studio_core::operations::{
    BankUpsertInput, BusFilterConfig, SnapshotBusOverrideInput, SnapshotBusOverrideView,
    SnapshotFilterOverride, SnapshotSendOverride,
};

use super::DesktopController;
use super::forms::{
    BankFormState, DEFAULT_BIQUAD_FREQUENCY, RtpcBindingEditorState, RtpcEditorContext,
    SNAP_FILTER_CLEAR_INDEX, SNAP_FILTER_INHERIT_INDEX, SNAP_FILTER_REVERB_INDEX,
    SNAP_SEND_MODE_MULTIPLY, SNAP_SEND_MODE_REMOVE, default_snapshot_form,
};
use super::helpers::{
    build_reference_picker_options, decode_reference_picker_selection, format_opt_f64,
    index_from_snapshot_filter, parse_biquad_filter, parse_required_f64, parse_reverb_filter,
    snapshot_biquad_type_from_index,
};
use super::views::ReferencePickerOptions;

impl DesktopController {
    pub(crate) fn reset_bank_form(&mut self) {
        self.bank_form = BankFormState::default();
        self.bank_rename_input.clear();
    }

    pub(crate) fn save_bank(&mut self) {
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

    pub(crate) fn select_bank(&mut self, id: &str) {
        if let Some(bank) = self.snapshot.banks.iter().find(|b| b.id == id) {
            self.bank_rename_input.clear();
            self.bank_form.id = bank.id.clone();
            self.bank_form.sounds = bank.sounds.join(", ");
        }
    }

    pub(crate) fn remove_bank(&mut self, id: &str) {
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

    pub(crate) fn append_bank_sound(&mut self, selection: &str) {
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

    pub(crate) fn reset_snapshot_form(&mut self) {
        self.snapshot_form = default_snapshot_form();
        self.snapshot_rename_input.clear();
        self.snapshot_rtpc_draft = RtpcBindingEditorState::default();
    }

    pub(crate) fn active_snapshot_id(&self) -> Option<&str> {
        let trimmed = self.snapshot_form.id.trim();
        if !trimmed.is_empty() && self.snapshot.snapshots.iter().any(|s| s.id == trimmed) {
            Some(trimmed)
        } else {
            None
        }
    }

    pub(crate) fn set_snapshot_filter_type_index(&mut self, index: i32) {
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

    pub(super) fn clear_snapshot_filter_draft(&mut self) {
        self.snapshot_form.filter_type_index = SNAP_FILTER_INHERIT_INDEX;
        self.snapshot_form.filter_frequency.clear();
        self.snapshot_form.filter_q.clear();
        self.snapshot_form.filter_reverb_time.clear();
        self.snapshot_form.filter_reverb_decay.clear();
    }

    pub(super) fn clear_snapshot_send_draft(&mut self) {
        self.snapshot_form.send_target.clear();
        self.snapshot_form.send_mode_index = SNAP_SEND_MODE_MULTIPLY;
        self.snapshot_form.send_multiplier = "1.0".to_string();
    }

    pub(super) fn populate_snapshot_send_draft(
        &mut self,
        target: &str,
        send_override: SnapshotSendOverride,
    ) {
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

    pub(super) fn load_snapshot_bus_override_into_form(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
    ) -> bool {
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

    pub(super) fn existing_snapshot_bus_override(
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

    pub(crate) fn save_snapshot_bus_override(&mut self) {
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
    pub(crate) fn save_snapshot_gain(&mut self) {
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

    pub(crate) fn select_snapshot(&mut self, id: &str) {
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

    pub(crate) fn select_snapshot_bus_override(&mut self, snapshot_id: &str, bus_id: &str) {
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

    pub(crate) fn select_snapshot_bus_send(&mut self, target_bus: &str) {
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

    pub(crate) fn save_snapshot_bus_send(&mut self) {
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

    pub(crate) fn delete_snapshot_bus_send(&mut self, target_bus: &str) {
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

    pub(crate) fn remove_snapshot_bus_gain(&mut self, snapshot_id: &str, bus_id: &str) {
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

    pub(crate) fn remove_snapshot(&mut self, id: &str) {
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

    pub(crate) fn snapshot_bus_id_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(&self.available_bus_ids(), &self.snapshot_form.bus_id, false)
    }

    pub(crate) fn pick_snapshot_bus_id(&mut self, selection: &str) {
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

    pub(crate) fn snapshot_send_target_picker(&self) -> ReferencePickerOptions {
        build_reference_picker_options(
            &self.available_bus_ids(),
            &self.snapshot_form.send_target,
            true,
        )
    }

    pub(crate) fn pick_snapshot_send_target(&mut self, selection: &str) {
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
}
