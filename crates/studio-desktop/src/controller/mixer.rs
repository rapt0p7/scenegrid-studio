//! Visual Mixer Console channel projection, faders, and live snapshot preview.

use std::collections::BTreeMap;

use studio_core::operations::{
    BusUpsertInput, BusView, SnapshotBusOverrideInput, SnapshotFilterOverride,
    SnapshotSendOverride, SoundKind,
};

use super::DesktopController;
use super::forms::{
    MAX_MIXER_FADER_GAIN, MIN_MIXER_FADER_GAIN, MIXER_PREVIEW_BASE_LABEL, MIXER_SUBVIEW_CONSOLE,
    MIXER_SUBVIEW_INSPECTOR, TAB_BUSES, TAB_MUSIC_FSM, TAB_SNAPSHOTS,
};
use super::helpers::{
    format_compact_mixer_filter_detail, format_mixer_gain_label, matches_bus_filter,
    matches_snapshot_filter, resolve_mixer_sends_summary,
};
use super::views::MixerChannelView;

impl DesktopController {
    pub(crate) fn set_mixer_subview_mode(&mut self, mode: i32) {
        self.mixer_subview_mode = if mode == MIXER_SUBVIEW_INSPECTOR {
            MIXER_SUBVIEW_INSPECTOR
        } else {
            self.clear_diagnostic_spotlight();
            MIXER_SUBVIEW_CONSOLE
        };
    }

    pub(crate) fn select_tab(&mut self, tab: i32) {
        if (TAB_BUSES..=TAB_MUSIC_FSM).contains(&tab) {
            if tab != self.active_tab {
                self.clear_diagnostic_spotlight();
            }
            self.active_tab = tab;
        }
    }

    pub(crate) fn toggle_mixer_subview(&mut self) {
        self.clear_diagnostic_spotlight();
        if self.active_tab == TAB_BUSES {
            if self.mixer_subview_mode == MIXER_SUBVIEW_CONSOLE {
                self.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
                self.set_status_info("Switched to Bus Inspector.");
            } else {
                self.mixer_subview_mode = MIXER_SUBVIEW_CONSOLE;
                self.set_status_info("Switched to Mixer Console.");
            }
        } else {
            self.active_tab = TAB_BUSES;
            self.mixer_subview_mode = MIXER_SUBVIEW_CONSOLE;
            self.set_status_info("Switched to Mixer Console.");
        }
    }

    pub(crate) fn set_mixer_preview_snapshot(&mut self, selection: &str) {
        let trimmed = selection.trim();
        if trimmed.is_empty() || trimmed == MIXER_PREVIEW_BASE_LABEL {
            self.mixer_preview_snapshot_id.clear();
            self.set_status_info("Mixer Console showing Base Mix.");
            return;
        }
        if self.snapshot.snapshots.iter().any(|s| s.id == trimmed) {
            self.mixer_preview_snapshot_id = trimmed.to_string();
            self.set_status_info(format!("Mixer Console previewing snapshot '{trimmed}'."));
        } else {
            self.mixer_preview_snapshot_id.clear();
            self.set_error_banner(format!(
                "Snapshot '{trimmed}' was not found; reverted to Base Mix."
            ));
        }
    }

    pub(crate) fn mixer_snapshot_options(&self) -> Vec<String> {
        let mut options = vec![MIXER_PREVIEW_BASE_LABEL.to_string()];
        options.extend(self.available_snapshot_ids());
        options
    }

    pub(crate) fn mixer_snapshot_selected_index(&self) -> i32 {
        let trimmed = self.mixer_preview_snapshot_id.trim();
        if trimmed.is_empty() {
            return 0;
        }
        self.available_snapshot_ids()
            .iter()
            .position(|id| id == trimmed)
            .map_or(0, |pos| (1 + pos) as i32)
    }

    pub(crate) fn mixer_channels(&self) -> Vec<MixerChannelView> {
        let mut ordered_buses: Vec<&BusView> = self.snapshot.buses.iter().collect();
        ordered_buses.sort_by(|a, b| match (a.id == "master", b.id == "master") {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.id.cmp(&b.id),
        });

        let mut sound_counts = BTreeMap::<&str, i32>::new();
        for sound in &self.snapshot.sounds {
            if sound.kind != SoundKind::Scatterer
                && let Some(bus_id) = sound.bus_id.as_deref()
                && !bus_id.is_empty()
            {
                *sound_counts.entry(bus_id).or_insert(0) += 1;
            }
        }

        let preview_snap = if self.mixer_preview_snapshot_id.is_empty() {
            None
        } else {
            self.snapshot
                .snapshots
                .iter()
                .find(|s| s.id == self.mixer_preview_snapshot_id)
        };
        let selected_bus_id = self.bus_form.id.trim();

        ordered_buses
            .into_iter()
            .map(|bus| {
                let base_gain = bus.gain.unwrap_or(1.0);
                let bus_override = preview_snap
                    .and_then(|snap| snap.bus_overrides.iter().find(|bo| bo.bus_id == bus.id));
                let is_overridden = bus_override.is_some();
                let effective_gain = bus_override.and_then(|bo| bo.gain).unwrap_or(base_gain);
                let gain_label = format_mixer_gain_label(effective_gain);

                let (has_filter, filter_badge, filter_detail) =
                    match bus_override.map(|bo| &bo.filter) {
                        Some(SnapshotFilterOverride::Clear) => {
                            (false, "FX CLR".to_string(), "cleared".to_string())
                        }
                        Some(SnapshotFilterOverride::Set(cfg)) => (
                            true,
                            "FX OVR".to_string(),
                            format_compact_mixer_filter_detail(cfg),
                        ),
                        Some(SnapshotFilterOverride::Inherit) | None => match &bus.filter {
                            Some(cfg) => (
                                true,
                                "FX".to_string(),
                                format_compact_mixer_filter_detail(cfg),
                            ),
                            None => (false, String::new(), String::new()),
                        },
                    };

                let rtpc_is_override = bus_override.is_some_and(|bo| !bo.rtpc.is_empty());
                let has_rtpc = rtpc_is_override || !bus.rtpc.is_empty();
                let rtpc_badge = if rtpc_is_override {
                    "RTPC OVR".to_string()
                } else if has_rtpc {
                    "RTPC".to_string()
                } else {
                    String::new()
                };

                MixerChannelView {
                    bus_id: bus.id.clone(),
                    is_selected: bus.id == selected_bus_id,
                    effective_gain,
                    base_gain,
                    gain_label,
                    has_filter,
                    filter_badge,
                    filter_detail,
                    sidechain_enabled: bus.sidechain.is_some_and(|sc| sc.enabled),
                    is_overridden,
                    has_rtpc,
                    rtpc_is_override,
                    rtpc_badge,
                    sends_summary: resolve_mixer_sends_summary(bus, bus_override),
                    sound_count: sound_counts.get(bus.id.as_str()).copied().unwrap_or(0),
                }
            })
            .collect()
    }

    pub(crate) fn mixer_select_bus(&mut self, id: &str) {
        self.active_tab = TAB_BUSES;
        if self.snapshot.buses.iter().any(|b| b.id == id) {
            self.select_bus(id);
            self.set_status_info(format!("Selected bus '{id}'."));
        }
    }

    pub(crate) fn mixer_edit_bus(&mut self, id: &str) {
        self.active_tab = TAB_BUSES;
        self.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
        self.explorer_buses_expanded = true;
        if let Some(bus) = self.snapshot.buses.iter().find(|b| b.id == id) {
            let needle = self.bus_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_bus_filter(bus, &needle) {
                self.bus_filter.clear();
            }
            self.select_bus(id);
            self.set_status_info(format!("Editing bus '{id}' in Bus Inspector."));
        }
    }

    pub(crate) fn open_mixer_preview_snapshot(&mut self) {
        let snap_id = self.mixer_preview_snapshot_id.trim().to_string();
        if snap_id.is_empty() {
            self.set_status_info("Select a snapshot in Snapshot Preview first.");
            return;
        }
        if let Some(snap) = self
            .snapshot
            .snapshots
            .iter()
            .find(|s| s.id == snap_id)
            .cloned()
        {
            self.active_tab = TAB_SNAPSHOTS;
            self.explorer_snapshots_expanded = true;
            let tab_needle = self.snapshot_filter.trim().to_lowercase();
            if !tab_needle.is_empty() && !matches_snapshot_filter(&snap, &tab_needle) {
                self.snapshot_filter.clear();
            }
            let explorer_needle = self.explorer_filter.trim().to_lowercase();
            if !explorer_needle.is_empty() && !matches_snapshot_filter(&snap, &explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_snapshot(&snap_id);
            self.set_status_info(format!("Opened previewed snapshot '{snap_id}'."));
        } else {
            self.mixer_preview_snapshot_id.clear();
            self.set_error_banner(format!(
                "Snapshot '{snap_id}' no longer exists; reset preview to Base Mix."
            ));
        }
    }

    pub(crate) fn commit_mixer_bus_gain(&mut self, bus_id: &str, new_gain: f64) {
        let bus_id = bus_id.trim();
        let Some(existing_bus) = self.snapshot.buses.iter().find(|b| b.id == bus_id).cloned()
        else {
            self.set_error_banner(format!("Bus '{bus_id}' was not found."));
            return;
        };

        if !new_gain.is_finite() {
            self.set_error_banner(format!("Bus '{bus_id}' gain must be finite."));
            return;
        }

        let clamped = new_gain.clamp(MIN_MIXER_FADER_GAIN, MAX_MIXER_FADER_GAIN);
        let rounded = (clamped * 100.0).round() / 100.0;
        let prev_rev = self.core.history_state().current_revision;

        if self.mixer_preview_snapshot_id.is_empty() {
            let input = BusUpsertInput {
                id: bus_id.to_string(),
                gain: rounded,
                send_target: None,
                send_gain: None,
                filter: existing_bus.filter,
                sidechain: existing_bus.sidechain,
            };
            match self.core.upsert_bus_from_input(input) {
                Ok(()) => {
                    let changed = self.core.history_state().current_revision != prev_rev;
                    let banner = if changed {
                        format!(
                            "Set bus '{bus_id}' gain to {}.",
                            format_mixer_gain_label(rounded)
                        )
                    } else {
                        format!(
                            "Bus '{bus_id}' gain unchanged ({}).",
                            format_mixer_gain_label(rounded)
                        )
                    };
                    self.finish_mutation(banner);
                    self.select_bus(bus_id);
                }
                Err(err) => self.handle_operation_error(err),
            }
        } else {
            let snapshot_id = self.mixer_preview_snapshot_id.clone();
            if !self.snapshot.snapshots.iter().any(|s| s.id == snapshot_id) {
                self.mixer_preview_snapshot_id.clear();
                self.set_error_banner(format!(
                    "Previewed snapshot '{snapshot_id}' no longer exists; reset to Base Mix."
                ));
                return;
            }

            let (filter, sends) = if let Some(existing_ov) =
                self.existing_snapshot_bus_override(&snapshot_id, bus_id)
            {
                let sends: BTreeMap<String, SnapshotSendOverride> = existing_ov
                    .sends
                    .iter()
                    .map(|(t, s)| (t.clone(), *s))
                    .collect();
                (existing_ov.filter.clone(), sends)
            } else {
                (SnapshotFilterOverride::Inherit, BTreeMap::new())
            };

            let input = SnapshotBusOverrideInput {
                snapshot_id: snapshot_id.clone(),
                bus_id: bus_id.to_string(),
                gain: rounded,
                filter,
                sends,
            };
            match self.core.upsert_snapshot_bus_override(input) {
                Ok(()) => {
                    let changed = self.core.history_state().current_revision != prev_rev;
                    let banner = if changed {
                        format!(
                            "Set snapshot '{snapshot_id}' bus '{bus_id}' gain to {}.",
                            format_mixer_gain_label(rounded)
                        )
                    } else {
                        format!(
                            "Snapshot '{snapshot_id}' bus '{bus_id}' gain unchanged ({}).",
                            format_mixer_gain_label(rounded)
                        )
                    };
                    self.finish_mutation(banner);
                    if self.snapshot_form.id.trim() == snapshot_id
                        && self.snapshot_form.bus_id.trim() == bus_id
                    {
                        let _ = self.load_snapshot_bus_override_into_form(&snapshot_id, bus_id);
                    }
                    self.select_bus(bus_id);
                }
                Err(err) => self.handle_operation_error(err),
            }
        }
    }
}
