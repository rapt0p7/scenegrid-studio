//! Filtered table row and Project Explorer list synchronization.

use slint::ComponentHandle;

use crate::controller::{self, DesktopController, format_event_action_summary};
use crate::ui_bridge::{format_bus_sidechain_summary, to_model};
use crate::{
    AppState, AssetPreviewRow, BankRow, BusRow, EventRow, ExplorerEntityRow, MainWindow,
    RtpcParamRow, SnapshotRow, SoundRow,
};

fn sync_filter_inputs(state: &AppState<'_>, ctrl: &DesktopController) {
    if state.get_bus_filter().as_str() != ctrl.bus_filter {
        state.set_bus_filter(ctrl.bus_filter.clone().into());
    }
    if state.get_sound_filter().as_str() != ctrl.sound_filter {
        state.set_sound_filter(ctrl.sound_filter.clone().into());
    }
    if state.get_bank_filter().as_str() != ctrl.bank_filter {
        state.set_bank_filter(ctrl.bank_filter.clone().into());
    }
    if state.get_snapshot_filter().as_str() != ctrl.snapshot_filter {
        state.set_snapshot_filter(ctrl.snapshot_filter.clone().into());
    }
    if state.get_event_filter().as_str() != ctrl.event_filter {
        state.set_event_filter(ctrl.event_filter.clone().into());
    }
    if state.get_rtpc_filter().as_str() != ctrl.rtpc_filter {
        state.set_rtpc_filter(ctrl.rtpc_filter.clone().into());
    }
    if state.get_asset_filter().as_str() != ctrl.asset_filter {
        state.set_asset_filter(ctrl.asset_filter.clone().into());
    }
    if state.get_explorer_filter().as_str() != ctrl.explorer_filter {
        state.set_explorer_filter(ctrl.explorer_filter.clone().into());
    }
}

fn sync_entity_rows(state: &AppState<'_>, ctrl: &DesktopController) {
    let bus_rows: Vec<BusRow> = ctrl
        .filtered_buses()
        .into_iter()
        .map(|b| BusRow {
            id: b.id.clone().into(),
            gain: b
                .gain
                .map(|g| g.to_string())
                .unwrap_or_else(|| "<missing>".to_string())
                .into(),
            sends_summary: if b.sends.is_empty() {
                "none".into()
            } else {
                b.sends
                    .iter()
                    .map(|(t, g)| format!("{t}:{g}"))
                    .collect::<Vec<_>>()
                    .join(", ")
                    .into()
            },
            filter_summary: controller::format_bus_filter_summary(b.filter.as_ref()).into(),
            sidechain_summary: format_bus_sidechain_summary(b.sidechain).into(),
            has_filter: b.filter.is_some(),
            has_sidechain: b.sidechain.is_some_and(|sc| sc.enabled),
            has_rtpc: !b.rtpc.is_empty(),
        })
        .collect();
    state.set_bus_count(ctrl.snapshot.buses.len() as i32);
    state.set_buses(to_model(bus_rows));

    let sound_rows: Vec<SoundRow> = ctrl
        .filtered_sounds()
        .into_iter()
        .map(|s| SoundRow {
            id: s.id.clone().into(),
            kind_badge: controller::format_sound_kind_badge(s.kind).into(),
            bus_id: controller::format_sound_bus_display(s).into(),
            stem: controller::format_sound_stem_display(s).into(),
            bank_id: s.bank_id.clone().into(),
            priority: s.manifest_priority.clone().into(),
            is_loop: s.is_loop,
            source_path: s.source_path.clone().into(),
            m3_summary: controller::format_sound_m3_summary(s).into(),
            has_rtpc: !s.rtpc.is_empty(),
            owns_wav: s.kind.owns_wav_asset(),
        })
        .collect();
    state.set_sound_count(ctrl.snapshot.sounds.len() as i32);
    state.set_sounds(to_model(sound_rows));

    let bank_rows: Vec<BankRow> = ctrl
        .filtered_banks()
        .into_iter()
        .map(|b| BankRow {
            id: b.id.clone().into(),
            declared_id: b
                .declared_id
                .as_deref()
                .unwrap_or("omitted (key authoritative)")
                .into(),
            sounds_summary: b.sounds.join(", ").into(),
        })
        .collect();
    state.set_bank_count(ctrl.snapshot.banks.len() as i32);
    state.set_banks(to_model(bank_rows));

    let snap_rows: Vec<SnapshotRow> = ctrl
        .filtered_snapshots()
        .into_iter()
        .map(|s| SnapshotRow {
            id: s.id.clone().into(),
            buses_summary: controller::format_snapshot_row_summary(s).into(),
        })
        .collect();
    state.set_snapshot_count(ctrl.snapshot.snapshots.len() as i32);
    state.set_snapshots(to_model(snap_rows));

    let event_rows: Vec<EventRow> = ctrl
        .filtered_events()
        .into_iter()
        .map(|e| EventRow {
            id: e.id.clone().into(),
            actions_summary: if e.actions.is_empty() {
                "none (0 actions)".into()
            } else {
                e.actions
                    .iter()
                    .map(format_event_action_summary)
                    .collect::<Vec<_>>()
                    .join("; ")
                    .into()
            },
        })
        .collect();
    state.set_event_count(ctrl.snapshot.events.len() as i32);
    state.set_events(to_model(event_rows));

    let rtpc_rows: Vec<RtpcParamRow> = ctrl
        .filtered_rtpc_params()
        .into_iter()
        .map(|p| RtpcParamRow {
            id: p.id.clone().into(),
            default_value: p
                .default_value
                .map_or_else(|| "0 (def)".to_string(), |v| v.to_string())
                .into(),
            attack: p
                .attack
                .map_or_else(|| "0ms (def)".to_string(), |v| format!("{v}ms"))
                .into(),
            release: p
                .release
                .map_or_else(|| "0ms (def)".to_string(), |v| format!("{v}ms"))
                .into(),
            summary: controller::format_rtpc_param_summary(p).into(),
        })
        .collect();
    state.set_rtpc_count(ctrl.snapshot.rtpc_params.len() as i32);
    state.set_rtpc_rows(to_model(rtpc_rows));

    let asset_rows: Vec<AssetPreviewRow> = ctrl
        .filtered_assets()
        .into_iter()
        .map(|a| AssetPreviewRow {
            sound_id: a.sound_id.clone().into(),
            stem: a.stem.clone().into(),
            source_path: a.source_path.clone().into(),
            resolved_path: a.resolved_path.clone().into(),
            export_asset_path: a.export_asset_path.clone().into(),
            pcm_mib_display: a.pcm_mib_display.clone().into(),
            manifest_entry: a.manifest_entry.clone().into(),
            alias_entry: a.alias_entry.clone().into(),
            loop_metadata: a.loop_metadata.clone().into(),
        })
        .collect();
    state.set_asset_count(ctrl.snapshot.assets.len() as i32);
    state.set_assets(to_model(asset_rows));
}

fn sync_explorer_rows(state: &AppState<'_>, ctrl: &DesktopController) {
    let selected_explorer_id = ctrl.selected_explorer_entity_id();

    let explorer_buses: Vec<ExplorerEntityRow> = ctrl
        .explorer_buses()
        .into_iter()
        .map(|b| ExplorerEntityRow {
            id: b.id.clone().into(),
            subtitle: b.gain.map_or_default(|g| g.to_string()).into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_BUSES
                && selected_explorer_id.as_deref() == Some(b.id.as_str()),
            has_filter: b.filter.is_some(),
            has_sidechain: b.sidechain.is_some_and(|sc| sc.enabled),
            has_spatial: false,
            has_override: false,
            has_rtpc: !b.rtpc.is_empty(),
            owns_wav: false,
        })
        .collect();
    state.set_explorer_buses(to_model(explorer_buses));

    let explorer_sounds: Vec<ExplorerEntityRow> = ctrl
        .explorer_sounds()
        .into_iter()
        .map(|s| ExplorerEntityRow {
            id: s.id.clone().into(),
            subtitle: controller::format_sound_explorer_subtitle(s).into(),
            kind_badge: controller::format_sound_kind_badge(s.kind).into(),
            selected: ctrl.active_tab == controller::TAB_SOUNDS
                && selected_explorer_id.as_deref() == Some(s.id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: s.spatial.is_some(),
            has_override: false,
            has_rtpc: !s.rtpc.is_empty(),
            owns_wav: s.kind.owns_wav_asset(),
        })
        .collect();
    state.set_explorer_sounds(to_model(explorer_sounds));

    let explorer_banks: Vec<ExplorerEntityRow> = ctrl
        .explorer_banks()
        .into_iter()
        .map(|b| ExplorerEntityRow {
            id: b.id.clone().into(),
            subtitle: format!("{} snd", b.sounds.len()).into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_BANKS
                && selected_explorer_id.as_deref() == Some(b.id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: false,
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_banks(to_model(explorer_banks));

    let explorer_snapshots: Vec<ExplorerEntityRow> = ctrl
        .explorer_snapshots()
        .into_iter()
        .map(|s| ExplorerEntityRow {
            id: s.id.clone().into(),
            subtitle: format!("{} ovr", s.bus_overrides.len()).into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_SNAPSHOTS
                && selected_explorer_id.as_deref() == Some(s.id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: !s.bus_overrides.is_empty(),
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_snapshots(to_model(explorer_snapshots));

    let explorer_events: Vec<ExplorerEntityRow> = ctrl
        .explorer_events()
        .into_iter()
        .map(|e| ExplorerEntityRow {
            id: e.id.clone().into(),
            subtitle: format!("{} act", e.actions.len()).into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_EVENTS
                && selected_explorer_id.as_deref() == Some(e.id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: false,
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_events(to_model(explorer_events));

    let explorer_rtpc_params: Vec<ExplorerEntityRow> = ctrl
        .explorer_rtpc_params()
        .into_iter()
        .map(|p| ExplorerEntityRow {
            id: p.id.clone().into(),
            subtitle: controller::format_rtpc_explorer_subtitle(p).into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_RTPC
                && selected_explorer_id.as_deref() == Some(p.id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: false,
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_rtpc_params(to_model(explorer_rtpc_params));

    let initial_state = ctrl
        .snapshot
        .music_fsm
        .as_ref()
        .map_or_default(|fsm| fsm.initial_state.as_str());
    let explorer_music_states: Vec<ExplorerEntityRow> = ctrl
        .explorer_music_states()
        .into_iter()
        .map(|(state_id, node)| ExplorerEntityRow {
            id: state_id.clone().into(),
            subtitle: node.sequencer_region.clone().into(),
            kind_badge: if initial_state == state_id.as_str() {
                "INIT".into()
            } else {
                "".into()
            },
            selected: ctrl.active_tab == controller::TAB_MUSIC_FSM
                && selected_explorer_id.as_deref() == Some(state_id.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: node.active_snapshot.is_some(),
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_music_states(to_model(explorer_music_states));

    let explorer_assets: Vec<ExplorerEntityRow> = ctrl
        .explorer_assets()
        .into_iter()
        .map(|a| ExplorerEntityRow {
            id: a.stem.clone().into(),
            subtitle: a.pcm_mib_display.clone().into(),
            kind_badge: "".into(),
            selected: ctrl.active_tab == controller::TAB_ASSETS
                && selected_explorer_id.as_deref() == Some(a.stem.as_str()),
            has_filter: false,
            has_sidechain: false,
            has_spatial: false,
            has_override: false,
            has_rtpc: false,
            owns_wav: false,
        })
        .collect();
    state.set_explorer_assets(to_model(explorer_assets));
}

pub(in crate::ui_bridge) fn sync_filtered_lists_to_ui(ui: &MainWindow, ctrl: &DesktopController) {
    let state = ui.global::<AppState>();
    sync_filter_inputs(&state, ctrl);
    sync_entity_rows(&state, ctrl);
    sync_explorer_rows(&state, ctrl);
}
