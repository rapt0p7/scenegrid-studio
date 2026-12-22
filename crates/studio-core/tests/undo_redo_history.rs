//! Integration tests for deterministic, bounded undo/redo history in `studio-core`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use studio_core::operations::{
    BankUpsertInput, BiquadFilterType, BusFilterConfig, BusSidechainConfig, BusUpsertInput,
    ConditionOperator, ContainerSourceItem, DuckingTarget, EventActionCondition, EventActionInput,
    ExportConfigUpdate, HistoryActionOutcome, HistoryStateView, LeafSoundUpsertInput,
    MusicFsmInput, MusicStateNode, MusicTransitionEdge, OperationError, PackagingModeOption,
    ProjectMetadataUpdate, QuantizeType, ScattererSoundUpsertInput, ScattererSyncConfig,
    SequencerConfig, SequencerPpqn, SmartLoopMagnetInput, SmartLoopRegionInput,
    SmartLoopSoundInput, SnapshotBusGainInput, SnapshotBusOverrideInput, SnapshotFilterOverride,
    SnapshotSendOverride, SoundDuckingConfig, SpatialConfig, SpatialDistanceModel,
    SpatialPanningModel, SpatialSetting, WavAssetUpsertInput,
};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, EventAction, EventConfig, ExportPackagingMode, ExportSettings,
    SnapshotConfig, SoundConfig, WavAssetSpec,
};
use studio_core::{DEFAULT_MAX_HISTORY_DEPTH, StudioCore};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "scenegrid-studio-undo-redo-{tag}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn make_pcm_wav(channels: u16, sample_rate: u32, bits: u16, frames: usize) -> Vec<u8> {
    let block_align = channels * (bits / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_size = frames * usize::from(block_align);
    let riff_size = 4 + 24 + 8 + data_size;
    let mut out = Vec::with_capacity(8 + riff_size);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.resize(out.len() + data_size, 0x2Au8);
    out
}

fn base_event_input(event_id: &str, action_type: &str, target: &str) -> EventActionInput {
    EventActionInput {
        event_id: event_id.to_string(),
        action_type: action_type.to_string(),
        target: target.to_string(),
        ..Default::default()
    }
}

#[test]
fn multi_entity_undo_redo_restores_exact_state_and_byte_identical_exports() {
    let tmp = TempDir::new("multi-entity");
    let raw_dir = tmp.path().join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(
        raw_dir.join("ping.wav"),
        make_pcm_wav(1, 48_000, 16, 24_000),
    )
    .unwrap();
    fs::write(
        raw_dir.join("impact.wav"),
        make_pcm_wav(1, 48_000, 16, 12_000),
    )
    .unwrap();

    let mut core = StudioCore::new();
    core.create_project("History Baseline");
    core.set_project_dir(tmp.path());
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_wav_asset(WavAssetSpec::with_source(
        "ping",
        "raw/ping.wav",
        0.5,
        1,
        48_000,
    ))
    .unwrap();
    core.add_sound("ping", SoundConfig::leaf("master", "ping"))
        .unwrap();
    core.add_bank("core", BankConfig::new(vec!["ping".to_string()]))
        .unwrap();

    let baseline_project = core.project().unwrap().clone();
    let baseline_bundle = core.export_project().unwrap();
    let baseline_depth = core.history_state().undo_depth;
    assert_eq!(baseline_depth, 4);

    // 1. Bus with filter, sidechain, and send edge
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.85,
        send_target: Some("master".to_string()),
        send_gain: Some(0.5),
        filter: Some(BusFilterConfig::biquad(
            BiquadFilterType::Lowpass,
            2400.0,
            Some(0.707),
        )),
        sidechain: Some(BusSidechainConfig { enabled: true }),
    })
    .unwrap();

    // 2. Snapshot with full overrides (gain, filter, sends) + send removal
    let mut sends = BTreeMap::new();
    sends.insert("master".to_string(), SnapshotSendOverride::Set(0.25));
    core.upsert_snapshot_bus_override(SnapshotBusOverrideInput {
        snapshot_id: "combat".to_string(),
        bus_id: "sfx".to_string(),
        gain: 0.65,
        filter: SnapshotFilterOverride::Set(BusFilterConfig::reverb(Some(1.5), Some(0.4))),
        sends,
    })
    .unwrap();
    core.remove_snapshot_bus_send("combat", "sfx", "master")
        .unwrap();

    // 3. Compound leaf sound (ducking, spatial, tail, WAV spec, bank reassignment in 1 atomic step)
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "impact".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: Some("impact".to_string()),
        source_path: Some("raw/impact.wav".to_string()),
        bank_id: Some("combat_bank".to_string()),
        manifest_priority_high: true,
        is_loop: false,
        pitch_var: Some(0.08),
        volume_var: Some(0.1),
        random_offset: None,
        voice_priority: Some(9.0),
        voice_virtualization: Some("virtualize".to_string()),
        chunk_is_looping: false,
        ducking: Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Single("sfx".to_string())),
            intensity: Some(0.4),
        }),
        tail: Some("ping".to_string()),
        spatial: Some(SpatialSetting::Config(SpatialConfig {
            distance_model: Some(SpatialDistanceModel::Inverse),
            panning_model: Some(SpatialPanningModel::Hrtf),
            ref_distance: Some(1.0),
            max_distance: Some(40.0),
            rolloff_factor: Some(1.2),
        })),
        has_panner: None,
    })
    .unwrap();

    // 4. Multi-action event append, update, move, and remove
    core.append_event_action(base_event_input("play_combat", "play", "impact"))
        .unwrap();
    core.append_event_action(base_event_input("play_combat", "stop", "ping"))
        .unwrap();
    core.update_event_action_at(
        1,
        EventActionInput {
            allow_tail: true,
            fade_out: Some(120.0),
            delay: Some(50.0),
            probability: Some(0.9),
            tags: vec!["combat".to_string()],
            ..base_event_input("play_combat", "stop", "ping")
        },
    )
    .unwrap();
    assert_eq!(
        core.move_event_action("play_combat", 1, true).unwrap(),
        Some(0)
    );
    core.append_event_action(base_event_input("play_combat", "pause", "ping"))
        .unwrap();
    core.remove_event_action_at("play_combat", 2).unwrap();

    // 5. Bank update, WAV spec update, metadata, and export config
    core.update_bank(
        "combat_bank",
        BankConfig {
            id: Some("combat_bank".to_string()),
            sounds: vec!["impact".to_string()],
        },
    )
    .unwrap();
    core.update_wav_asset(
        "impact",
        WavAssetSpec::with_source("impact", "raw/impact.wav", 0.30, 1, 48_000),
    )
    .unwrap();
    core.update_project_metadata(ProjectMetadataUpdate {
        project_name: "History Final".to_string(),
        target_console_version: "0.3.0".to_string(),
        target_console_commit: Some("7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5".to_string()),
        source_wav_dir: Some("raw".to_string()),
        export_output_dir: None,
    })
    .unwrap();
    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::SplitJson,
        asset_base_url: "audio".to_string(),
        emit_bank_id: true,
        emit_cli_handoff: true,
        emit_registry_augmentation: false,
        export_output_dir: None,
        ram_quota_mb: Some(24.0),
        global_voice_limit: Some(16),
        seed: Some(7),
    })
    .unwrap();

    let final_project = core.project().unwrap().clone();
    let final_bundle = core.export_project().unwrap();
    assert_ne!(final_project, baseline_project);

    let steps_added = core.history_state().undo_depth - baseline_depth;
    assert_eq!(steps_added, 14);

    // Undo back to the exact baseline state (step by step).
    let mut popped_labels = Vec::new();
    for _ in 0..steps_added {
        let outcome = core.undo().unwrap();
        popped_labels.push(outcome.action_label);
    }
    assert_eq!(popped_labels.len(), steps_added);
    assert_eq!(core.project().unwrap(), &baseline_project);
    assert_eq!(core.export_project().unwrap(), baseline_bundle);
    assert_eq!(core.history_state().undo_depth, baseline_depth);
    assert_eq!(core.history_state().redo_depth, steps_added);

    // Verify the compound leaf sound undo restored WAV asset + sound + bank atomically in 1 step:
    // after redoing bus + snapshot + snapshot_send_remove (3 steps), before leaf sound (step 4).
    for _ in 0..3 {
        core.redo().unwrap();
    }
    assert!(!core.project().unwrap().sounds.contains_key("impact"));
    assert!(!core.project().unwrap().assets.contains_key("impact"));
    assert!(!core.project().unwrap().banks.contains_key("combat_bank"));

    let leaf_redo = core.redo().unwrap();
    assert_eq!(leaf_redo.action_label, "Upsert sound 'impact'");
    assert!(core.project().unwrap().sounds.contains_key("impact"));
    assert!(core.project().unwrap().assets.contains_key("impact"));
    assert!(core.project().unwrap().banks.contains_key("combat_bank"));

    // Redo remaining steps and verify byte-identical final export.
    while core.history_state().can_redo {
        core.redo().unwrap();
    }
    assert_eq!(core.project().unwrap(), &final_project);
    assert_eq!(core.export_project().unwrap(), final_bundle);
}

#[test]
fn every_project_mutating_method_records_undoable_history() {
    let tmp = TempDir::new("all-mutators");
    let raw_dir = tmp.path().join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::write(
        raw_dir.join("ping.wav"),
        make_pcm_wav(1, 48_000, 16, 24_000),
    )
    .unwrap();

    let mut core = StudioCore::new();
    core.create_project("All Mutators");
    core.set_project_dir(tmp.path());

    let mut expected_steps = 0usize;
    let mut check_step = |core: &mut StudioCore, expected_label_substr: &str| {
        expected_steps += 1;
        let state = core.history_state();
        assert_eq!(state.undo_depth, expected_steps);
        assert!(state.can_undo);
        assert!(!state.can_redo);
        let label = state
            .undo_label
            .as_deref()
            .expect("undo label must be present");
        assert!(
            label.contains(expected_label_substr),
            "expected label '{label}' to contain '{expected_label_substr}'"
        );
    };

    // 1-3: add_bus, update_bus, remove_bus
    core.add_bus("temp_bus", BusConfig::new(1.0)).unwrap();
    check_step(&mut core, "Add bus 'temp_bus'");
    core.update_bus("temp_bus", BusConfig::new(0.5)).unwrap();
    check_step(&mut core, "Update bus 'temp_bus'");
    core.remove_bus("temp_bus").unwrap();
    check_step(&mut core, "Remove bus 'temp_bus'");

    // 4-5: upsert_bus_from_input, remove_bus_send
    core.upsert_bus_from_input(BusUpsertInput {
        id: "master".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    check_step(&mut core, "Upsert bus 'master'");
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.9,
        send_target: Some("master".to_string()),
        send_gain: Some(0.5),
        filter: None,
        sidechain: None,
    })
    .unwrap();
    check_step(&mut core, "Upsert bus 'sfx'");
    core.remove_bus_send("sfx", "master").unwrap();
    check_step(&mut core, "Remove send 'master' from bus 'sfx'");

    // 6-9: add_wav_asset, update_wav_asset, upsert_wav_asset_from_input, remove_wav_asset
    core.add_wav_asset(WavAssetSpec::new("tone", 0.5, 1, 48_000))
        .unwrap();
    check_step(&mut core, "Add WAV asset 'tone'");
    core.update_wav_asset("tone", WavAssetSpec::new("tone", 1.0, 1, 48_000))
        .unwrap();
    check_step(&mut core, "Update WAV asset 'tone'");
    core.upsert_wav_asset_from_input(WavAssetUpsertInput {
        stem: "ping".to_string(),
        source_path: "raw/ping.wav".to_string(),
    })
    .unwrap();
    check_step(&mut core, "Upsert WAV asset 'ping'");
    core.remove_wav_asset("tone").unwrap();
    check_step(&mut core, "Remove WAV asset 'tone'");

    // 10-13: add_sound, update_sound, upsert_leaf_sound_from_input, remove_sound
    core.add_sound("s1", SoundConfig::leaf("master", "ping"))
        .unwrap();
    check_step(&mut core, "Add sound 's1'");
    core.update_sound("s1", SoundConfig::leaf("sfx", "ping"))
        .unwrap();
    check_step(&mut core, "Update sound 's1'");
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "s2".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: Some("ping".to_string()),
        source_path: None,
        bank_id: None,
        manifest_priority_high: false,
        is_loop: false,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        voice_priority: None,
        voice_virtualization: None,
        chunk_is_looping: false,
        ducking: None,
        tail: None,
        spatial: None,
        has_panner: None,
    })
    .unwrap();
    check_step(&mut core, "Upsert sound 's2'");
    core.remove_sound("s2").unwrap();
    check_step(&mut core, "Remove sound 's2'");

    // 14-18: add_bank, update_bank, assign_sound_to_bank, upsert_bank_from_input, remove_bank
    core.add_bank("b1", BankConfig::default()).unwrap();
    check_step(&mut core, "Add bank 'b1'");
    core.update_bank("b1", BankConfig::new(vec!["s1".to_string()]))
        .unwrap();
    check_step(&mut core, "Update bank 'b1'");
    core.upsert_bank_from_input(BankUpsertInput {
        id: "b2".to_string(),
        sounds: vec![],
    })
    .unwrap();
    check_step(&mut core, "Upsert bank 'b2'");
    core.assign_sound_to_bank("b2", "s1").unwrap();
    check_step(&mut core, "Assign sound 's1' to bank 'b2'");
    core.remove_bank("b2").unwrap();
    check_step(&mut core, "Remove bank 'b2'");

    // 19-25: add_snapshot, update_snapshot, upsert_snapshot_bus_gain, upsert_snapshot_bus_override,
    //        remove_snapshot_bus_send, remove_snapshot_bus_gain, remove_snapshot
    core.add_snapshot("snap1", SnapshotConfig::default())
        .unwrap();
    check_step(&mut core, "Add snapshot 'snap1'");
    let mut snap_updated = SnapshotConfig::default();
    snap_updated.buses.insert(
        "master".to_string(),
        studio_core::scenegrid::model::SnapshotBusConfig::new(0.8),
    );
    core.update_snapshot("snap1", snap_updated).unwrap();
    check_step(&mut core, "Update snapshot 'snap1'");
    core.upsert_snapshot_bus_gain(SnapshotBusGainInput {
        snapshot_id: "snap1".to_string(),
        bus_id: "sfx".to_string(),
        gain: 0.7,
    })
    .unwrap();
    check_step(&mut core, "Upsert snapshot 'snap1' bus 'sfx' gain");
    let mut sends = BTreeMap::new();
    sends.insert("master".to_string(), SnapshotSendOverride::Set(0.3));
    core.upsert_snapshot_bus_override(SnapshotBusOverrideInput {
        snapshot_id: "snap1".to_string(),
        bus_id: "sfx".to_string(),
        gain: 0.5,
        filter: SnapshotFilterOverride::Clear,
        sends,
    })
    .unwrap();
    check_step(&mut core, "Upsert snapshot 'snap1' bus 'sfx' override");
    core.remove_snapshot_bus_send("snap1", "sfx", "master")
        .unwrap();
    check_step(&mut core, "Remove snapshot 'snap1' bus 'sfx' send 'master'");
    core.remove_snapshot_bus_gain("snap1", "sfx").unwrap();
    check_step(&mut core, "Remove snapshot 'snap1' bus 'sfx' override");
    core.remove_snapshot("snap1").unwrap();
    check_step(&mut core, "Remove snapshot 'snap1'");

    // 26-33: add_event, update_event, upsert_event_action, append_event_action,
    //        update_event_action_at, move_event_action, remove_event_action_at, remove_event
    core.add_event("evt1", EventConfig::default()).unwrap();
    check_step(&mut core, "Add event 'evt1'");
    core.update_event(
        "evt1",
        EventConfig {
            actions: vec![EventAction::play("s1")],
        },
    )
    .unwrap();
    check_step(&mut core, "Update event 'evt1'");
    core.upsert_event_action(base_event_input("evt1", "stop", "s1"))
        .unwrap();
    check_step(&mut core, "Upsert event 'evt1' action");
    core.append_event_action(base_event_input("evt1", "play", "s1"))
        .unwrap();
    check_step(&mut core, "Append event 'evt1' action");
    core.update_event_action_at(0, base_event_input("evt1", "pause", "s1"))
        .unwrap();
    check_step(&mut core, "Update event 'evt1' action #0");
    core.move_event_action("evt1", 0, false).unwrap();
    check_step(&mut core, "Move event 'evt1' action");
    core.remove_event_action_at("evt1", 1).unwrap();
    check_step(&mut core, "Remove event 'evt1' action #1");
    core.remove_event("evt1").unwrap();
    check_step(&mut core, "Remove event 'evt1'");

    // 34-37: set_export_packaging_mode, set_export_settings, update_export_config, update_project_metadata
    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    check_step(&mut core, "Set export packaging mode");
    core.set_export_settings(ExportSettings {
        emit_bank_id: true,
        ..ExportSettings::default()
    })
    .unwrap();
    check_step(&mut core, "Update export settings");
    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::EsTypeScriptBarrel,
        asset_base_url: "audio".to_string(),
        emit_bank_id: false,
        emit_cli_handoff: true,
        emit_registry_augmentation: true,
        export_output_dir: None,
        ram_quota_mb: Some(32.0),
        global_voice_limit: Some(24),
        seed: Some(99),
    })
    .unwrap();
    check_step(&mut core, "Update export config");
    core.update_project_metadata(ProjectMetadataUpdate {
        project_name: "All Mutators Edited".to_string(),
        target_console_version: "0.3.0".to_string(),
        target_console_commit: None,
        source_wav_dir: None,
        export_output_dir: None,
    })
    .unwrap();
    check_step(&mut core, "Update project metadata");

    // 38-42: M8.1a SmartLoop, rename_smart_loop_region, Scatterer.sync, set/clear_sequencer_config
    core.upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
        id: "loop1".to_string(),
        bus_id: "master".to_string(),
        asset_stem: Some("ping".to_string()),
        source_path: None,
        bank_id: Some("b1".to_string()),
        manifest_priority_high: false,
        chunk_is_looping: false,
        regions: BTreeMap::from([
            (
                "intro".to_string(),
                SmartLoopRegionInput::new(0.0, 100.0, 0.0, 0.0),
            ),
            (
                "loop".to_string(),
                SmartLoopRegionInput::new(100.0, 200.0, 10.0, 20.0),
            ),
        ]),
        bpm: Some(120.0),
        beats_per_bar: Some(4.0),
        crossfade: Some(50.0),
        magnets: vec![SmartLoopMagnetInput {
            region: "intro".to_string(),
            target_region: "loop".to_string(),
            condition: EventActionCondition::new("intensity", ConditionOperator::Gte, 0.5, None),
            quantize: QuantizeType::NextBar,
            transition_region_name: None,
            crossfade_duration: None,
            tail_duration: None,
            offset_mode: None,
        }],
    })
    .unwrap();
    check_step(&mut core, "Upsert smart_loop sound 'loop1'");
    core.rename_smart_loop_region("loop1", "loop", "main_loop")
        .unwrap();
    check_step(
        &mut core,
        "Rename smart_loop 'loop1' region 'loop' -> 'main_loop'",
    );
    core.upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
        id: "sct_sync".to_string(),
        sources: vec![ContainerSourceItem::SoundId("s1".to_string())],
        spawn_rate: [100.0, 200.0],
        scatter_distance: None,
        max_polyphony: None,
        sync: Some(ScattererSyncConfig {
            quantize: QuantizeType::NextBeat,
            reference_track_id: "loop1".to_string(),
        }),
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();
    check_step(&mut core, "Upsert scatterer sound 'sct_sync'");
    core.set_sequencer_config(SequencerConfig::new(SequencerPpqn::Ppqn480))
        .unwrap();
    check_step(&mut core, "Set sequencer ppqn to 480");
    core.clear_sequencer_config().unwrap();
    check_step(&mut core, "Clear sequencer config");

    // 43-45: M8.2a set_music_fsm, rename_music_state, clear_music_fsm
    core.set_music_fsm(MusicFsmInput {
        initial_state: "explore".to_string(),
        global_edges: Vec::new(),
        states: BTreeMap::from([(
            "explore".to_string(),
            MusicStateNode {
                id: "explore".to_string(),
                sound_id: "loop1".to_string(),
                sequencer_region: "intro".to_string(),
                active_snapshot: None,
                edges: vec![MusicTransitionEdge {
                    target_state: "explore".to_string(),
                    conditions: Vec::new(),
                    sync_rule: QuantizeType::NextBar,
                    interruptable: true,
                    crossfade_duration: None,
                    transition_region_name: None,
                    stinger_id: None,
                }],
            },
        )]),
    })
    .unwrap();
    check_step(&mut core, "Set musicFSM config");
    core.rename_music_state("explore", "calm").unwrap();
    check_step(&mut core, "Rename musicFSM state 'explore' -> 'calm'");
    core.clear_music_fsm().unwrap();
    check_step(&mut core, "Clear musicFSM config");

    let final_project = core.project().unwrap().clone();
    while core.history_state().can_undo {
        core.undo().unwrap();
    }
    assert_eq!(core.history_state().undo_depth, 0);
    assert_eq!(core.history_state().redo_depth, expected_steps);
    assert_eq!(
        core.project().unwrap().metadata.project_name,
        "All Mutators"
    );

    while core.history_state().can_redo {
        core.redo().unwrap();
    }
    assert_eq!(core.project().unwrap(), &final_project);
}

#[test]
fn divergent_edit_after_undo_clears_redo_stack() {
    let mut core = StudioCore::new();
    core.create_project("Branching");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_bus("sfx", BusConfig::new(0.8)).unwrap();

    let undone = core.undo().unwrap();
    assert_eq!(undone.action_label, "Add bus 'sfx'");
    assert!(core.history_state().can_redo);
    assert_eq!(core.history_state().redo_depth, 1);

    core.add_bus("music", BusConfig::new(0.7)).unwrap();
    let state = core.history_state();
    assert!(!state.can_redo);
    assert_eq!(state.redo_depth, 0);
    assert_eq!(state.redo_label, None);
    assert_eq!(state.undo_depth, 2);
    assert_eq!(state.undo_label.as_deref(), Some("Add bus 'music'"));
    assert!(core.project().unwrap().buses.contains_key("music"));
    assert!(!core.project().unwrap().buses.contains_key("sfx"));
    std::assert_matches!(core.redo(), Err(OperationError::NothingToRedo));
}

#[test]
fn failed_and_noop_mutations_preserve_undo_and_redo_stacks() {
    let mut core = StudioCore::new();
    core.create_project("Noop & Error Safety");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_sound("ping", SoundConfig::leaf("master", "ping"))
        .unwrap();
    core.add_bank("core", BankConfig::new(vec!["ping".to_string()]))
        .unwrap();
    core.append_event_action(base_event_input("evt", "play", "ping"))
        .unwrap();
    core.append_event_action(base_event_input("evt", "stop", "ping"))
        .unwrap();
    core.add_bus("temp", BusConfig::new(0.5)).unwrap();
    core.undo().unwrap();

    let expected_state = core.history_state();
    let expected_project = core.project().unwrap().clone();
    assert_eq!(expected_state.undo_depth, 5);
    assert_eq!(expected_state.redo_depth, 1);

    // Failing operations must not push to undo or clear redo.
    std::assert_matches!(
        core.add_bus("master", BusConfig::new(0.9)),
        Err(OperationError::EntityAlreadyExists { .. })
    );
    std::assert_matches!(
        core.add_bus("   ", BusConfig::new(1.0)),
        Err(OperationError::InvalidIdentifier { .. })
    );
    std::assert_matches!(
        core.remove_bus("missing"),
        Err(OperationError::EntityNotFound { .. })
    );
    std::assert_matches!(
        core.update_export_config(ExportConfigUpdate {
            packaging_mode: PackagingModeOption::CombinedJson,
            asset_base_url: "assets".to_string(),
            emit_bank_id: false,
            emit_cli_handoff: false,
            emit_registry_augmentation: false,
            export_output_dir: None,
            ram_quota_mb: Some(-1.0),
            global_voice_limit: None,
            seed: None,
        }),
        Err(OperationError::ValidationFailed(_))
    );
    std::assert_matches!(
        core.upsert_event_action(base_event_input("evt", "play", "ping")),
        Err(OperationError::ValidationFailed(_))
    );
    std::assert_matches!(
        core.remove_event_action_at("evt", 99),
        Err(OperationError::ValidationFailed(_))
    );
    std::assert_matches!(
        core.open_project_from_str("{invalid json"),
        Err(OperationError::Serialization(_))
    );

    assert_eq!(core.history_state(), expected_state);
    assert_eq!(core.project().unwrap(), &expected_project);

    // True no-op mutations must succeed without pushing undo entries or clearing redo.
    core.update_bus("master", BusConfig::new(1.0)).unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "master".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.assign_sound_to_bank("core", "ping").unwrap();
    assert_eq!(core.move_event_action("evt", 0, true).unwrap(), None);
    assert_eq!(core.move_event_action("evt", 1, false).unwrap(), None);
    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    core.update_project_metadata(ProjectMetadataUpdate {
        project_name: "Noop & Error Safety".to_string(),
        target_console_version: expected_project.metadata.target_console_version.clone(),
        target_console_commit: expected_project.metadata.target_console_commit.clone(),
        source_wav_dir: None,
        export_output_dir: None,
    })
    .unwrap();

    assert_eq!(core.history_state(), expected_state);
    assert_eq!(core.project().unwrap(), &expected_project);
}

#[test]
fn bounded_history_capacity_evicts_oldest_entries() {
    assert_eq!(
        StudioCore::new().max_history_depth(),
        DEFAULT_MAX_HISTORY_DEPTH
    );

    let mut core = StudioCore::with_max_history_depth(3);
    assert_eq!(core.max_history_depth(), 3);
    core.create_project("Bounded");

    for step in 1..=5 {
        core.add_bus(format!("b{step}"), BusConfig::new(1.0))
            .unwrap();
    }

    let state = core.history_state();
    assert_eq!(state.undo_depth, 3);
    assert_eq!(state.max_depth, 3);
    assert_eq!(state.undo_label.as_deref(), Some("Add bus 'b5'"));

    let u1 = core.undo().unwrap();
    assert_eq!(u1.action_label, "Add bus 'b5'");
    let u2 = core.undo().unwrap();
    assert_eq!(u2.action_label, "Add bus 'b4'");
    let u3 = core.undo().unwrap();
    assert_eq!(u3.action_label, "Add bus 'b3'");
    std::assert_matches!(core.undo(), Err(OperationError::NothingToUndo));

    // b1 and b2 remain because their undo entries were evicted.
    assert!(core.project().unwrap().buses.contains_key("b1"));
    assert!(core.project().unwrap().buses.contains_key("b2"));
    assert!(!core.project().unwrap().buses.contains_key("b3"));

    while core.history_state().can_redo {
        core.redo().unwrap();
    }
    assert_eq!(core.project().unwrap().buses.len(), 5);

    // Zero-depth configuration still mutates and tracks dirty state without storing undo entries.
    let mut zero_cap = StudioCore::with_max_history_depth(0);
    zero_cap.create_project("Zero Cap");
    assert!(!zero_cap.history_state().is_dirty_from_saved);
    zero_cap.add_bus("master", BusConfig::new(1.0)).unwrap();
    let zero_state = zero_cap.history_state();
    assert_eq!(zero_state.undo_depth, 0);
    assert!(!zero_state.can_undo);
    assert!(zero_state.is_dirty_from_saved);
    std::assert_matches!(zero_cap.undo(), Err(OperationError::NothingToUndo));
}

#[test]
fn save_preserves_stacks_tracks_dirty_baseline_and_keeps_studio_json_clean() {
    let tmp = TempDir::new("save-dirty");
    let proj_file = tmp.path().join("game.studio.json");

    let mut core = StudioCore::new();
    core.create_project("Save Semantics");
    assert!(!core.history_state().is_dirty_from_saved);

    core.save_project_file(&proj_file).unwrap();
    assert!(!core.history_state().is_dirty_from_saved);

    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    assert!(core.history_state().is_dirty_from_saved);

    core.save_active_project().unwrap();
    let after_save = core.history_state();
    assert!(!after_save.is_dirty_from_saved);
    assert!(after_save.can_undo);
    assert_eq!(after_save.undo_depth, 1);

    // Undo away from saved state -> dirty becomes true.
    core.undo().unwrap();
    assert!(core.history_state().is_dirty_from_saved);

    // Redo back to exact saved revision -> dirty returns to false.
    core.redo().unwrap();
    assert!(!core.history_state().is_dirty_from_saved);

    // Diverge from saved state at the same stack depth -> dirty must stay true.
    core.undo().unwrap();
    core.add_bus("sfx", BusConfig::new(0.8)).unwrap();
    let diverged = core.history_state();
    assert!(diverged.is_dirty_from_saved);
    assert!(!diverged.can_redo);
    assert_eq!(diverged.undo_depth, 1);

    // Failed save (passing a directory) must not alter dirty flag or history stacks.
    std::assert_matches!(
        core.save_project_file(tmp.path()),
        Err(OperationError::Io(_))
    );
    assert_eq!(core.history_state(), diverged);

    core.save_active_project().unwrap();
    assert!(!core.history_state().is_dirty_from_saved);

    // Verify `.studio.json` contains zero history/session state.
    let saved_json = fs::read_to_string(&proj_file).unwrap();
    let parsed: Value = serde_json::from_str(&saved_json).unwrap();
    let obj = parsed
        .as_object()
        .expect("project JSON root must be object");
    for forbidden in [
        "undo_stack",
        "redo_stack",
        "history",
        "current_revision",
        "saved_revision",
    ] {
        assert!(!obj.contains_key(forbidden));
    }
}

#[test]
fn lifecycle_resets_and_empty_history_errors_behave_cleanly() {
    let tmp = TempDir::new("lifecycle");
    let proj_file = tmp.path().join("saved.studio.json");

    let mut core = StudioCore::new();
    assert!(!core.history_state().can_undo);
    assert!(!core.history_state().can_redo);
    assert!(!core.history_state().is_dirty_from_saved);
    std::assert_matches!(core.undo(), Err(OperationError::NoActiveProject));
    std::assert_matches!(core.redo(), Err(OperationError::NoActiveProject));

    core.create_project("First");
    std::assert_matches!(core.undo(), Err(OperationError::NothingToUndo));
    std::assert_matches!(core.redo(), Err(OperationError::NothingToRedo));

    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_bus("sfx", BusConfig::new(0.8)).unwrap();
    core.undo().unwrap();
    assert_eq!(core.history_state().undo_depth, 1);
    assert_eq!(core.history_state().redo_depth, 1);
    core.save_project_file(&proj_file).unwrap();

    // create_project clears stacks and resets clean baseline.
    core.create_project("Second");
    assert_eq!(core.history_state().undo_depth, 0);
    assert_eq!(core.history_state().redo_depth, 0);
    assert!(!core.history_state().is_dirty_from_saved);

    // open_project_file clears stacks and resets clean baseline.
    core.add_bus("extra", BusConfig::new(0.5)).unwrap();
    core.open_project_file(&proj_file).unwrap();
    assert_eq!(core.history_state().undo_depth, 0);
    assert_eq!(core.history_state().redo_depth, 0);
    assert!(!core.history_state().is_dirty_from_saved);

    // open_project_from_str clears stacks.
    core.add_bus("extra2", BusConfig::new(0.5)).unwrap();
    let json = core.save_project_to_string().unwrap();
    core.open_project_from_str(&json).unwrap();
    assert_eq!(core.history_state().undo_depth, 0);
    assert_eq!(core.history_state().redo_depth, 0);
    assert!(!core.history_state().is_dirty_from_saved);

    // close_project clears stacks and returns NoActiveProject on undo/redo.
    core.add_bus("extra3", BusConfig::new(0.5)).unwrap();
    core.close_project();
    assert_eq!(core.history_state().undo_depth, 0);
    assert_eq!(core.history_state().redo_depth, 0);
    assert!(!core.history_state().is_dirty_from_saved);
    std::assert_matches!(core.undo(), Err(OperationError::NoActiveProject));
    std::assert_matches!(core.redo(), Err(OperationError::NoActiveProject));

    // Verify DTO serialization round-trip.
    let outcome = HistoryActionOutcome {
        action_label: "Add bus 'master'".to_string(),
        history: HistoryStateView {
            can_undo: true,
            can_redo: false,
            undo_label: Some("Add bus 'master'".to_string()),
            redo_label: None,
            undo_depth: 1,
            redo_depth: 0,
            max_depth: DEFAULT_MAX_HISTORY_DEPTH,
            current_revision: 1,
            is_dirty_from_saved: true,
        },
    };
    let encoded = serde_json::to_string(&outcome).unwrap();
    let decoded: HistoryActionOutcome = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, outcome);
}
