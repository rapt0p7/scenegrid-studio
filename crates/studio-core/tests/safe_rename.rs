//! Integration tests for atomic Safe Rename / Reference Refactoring (`M5.1`) in `studio-core`.

use std::assert_matches;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use studio_core::StudioCore;
use studio_core::operations::{
    BiquadFilterType, BusFilterConfig, BusSidechainConfig, DuckingTarget, EventAction,
    EventActionKind, ExportPackagingMode, OperationError, RenameEntityOutcome,
    SnapshotFilterOverride, SnapshotSendOverride, SoundDuckingConfig, SpatialConfig,
    SpatialDistanceModel, SpatialPanningModel, SpatialSetting, StopOptions,
};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, CliAliasMetadata, EventConfig, ManifestPriority, SnapshotBusConfig,
    SnapshotConfig, SoundConfig, VariationConfig, VoiceConfig, VoiceVirtualization, WavAssetSpec,
};
use studio_core::scenegrid::validation::EntityType;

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
            "scenegrid-studio-safe-rename-{tag}-{}-{nanos}-{seq}",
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
    out.resize(out.len() + data_size, 0x1Au8);
    out
}

fn assert_preflight_clean(core: &StudioCore) {
    let report = core.preflight_validate().unwrap();
    assert!(
        report.is_valid(),
        "expected valid project, got errors: {:?}",
        report.errors().collect::<Vec<_>>()
    );
    assert_eq!(
        report.warnings().count(),
        0,
        "expected zero warnings, got: {:?}",
        report.warnings().collect::<Vec<_>>()
    );
}

fn build_rich_valid_core(wav_root: Option<&Path>) -> StudioCore {
    let mut core = StudioCore::new();
    core.create_project("Safe Rename Suite");
    if let Some(root) = wav_root {
        core.set_project_dir(root);
    }

    // Buses: master (sidechain), reverb_aux (reverb filter -> master), sfx (lowpass + sidechain -> reverb_aux + master), ui (sidechain -> sfx)
    let mut master = BusConfig::new(1.0);
    master.sidechain = Some(BusSidechainConfig { enabled: true });
    core.add_bus("master", master).unwrap();

    let mut reverb_aux = BusConfig::new(0.75);
    reverb_aux.filter = Some(BusFilterConfig::reverb(Some(1.8), Some(0.45)));
    reverb_aux.sends.insert("master".to_string(), 1.0);
    core.add_bus("reverb_aux", reverb_aux).unwrap();

    let mut sfx = BusConfig::new(0.9);
    sfx.filter = Some(BusFilterConfig::biquad(
        BiquadFilterType::Lowpass,
        3600.0,
        Some(0.707),
    ));
    sfx.sidechain = Some(BusSidechainConfig { enabled: true });
    sfx.sends.insert("master".to_string(), 1.0);
    sfx.sends.insert("reverb_aux".to_string(), 0.25);
    core.add_bus("sfx", sfx).unwrap();

    let mut ui = BusConfig::new(0.8);
    ui.sidechain = Some(BusSidechainConfig { enabled: true });
    ui.sends.insert("sfx".to_string(), 0.35);
    core.add_bus("ui", ui).unwrap();

    // Assets
    if let Some(root) = wav_root {
        let audio = root.join("audio");
        fs::create_dir_all(&audio).unwrap();
        for stem in ["footstep", "footstep_tail", "bgm_loop", "ui_click"] {
            fs::write(
                audio.join(format!("{stem}.wav")),
                make_pcm_wav(1, 48_000, 16, 12_000),
            )
            .unwrap();
            core.add_wav_asset(WavAssetSpec::with_source(
                stem,
                format!("audio/{stem}.wav"),
                0.25,
                1,
                48_000,
            ))
            .unwrap();
        }
    } else {
        for stem in ["footstep", "footstep_tail", "bgm_loop", "ui_click"] {
            core.add_wav_asset(WavAssetSpec::new(stem, 0.25, 1, 48_000))
                .unwrap();
        }
    }

    // Sounds
    let mut footstep_tail = SoundConfig::leaf("sfx", "footstep_tail");
    footstep_tail.has_panner = Some(true);
    core.add_sound("footstep_tail", footstep_tail).unwrap();

    let mut footstep = SoundConfig::leaf("sfx", "footstep");
    footstep.manifest_priority = ManifestPriority::High;
    footstep.variation = Some(VariationConfig {
        pitch_var: Some(0.05),
        volume_var: Some(0.1),
        random_offset: Some(0.02),
    });
    footstep.voice = Some(VoiceConfig {
        priority: Some(8.0),
        virtualization: Some(VoiceVirtualization::Virtualize),
    });
    footstep.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("sfx".to_string())),
        intensity: Some(0.4),
    });
    footstep.tail = Some("footstep_tail".to_string());
    footstep.spatial = Some(SpatialSetting::Config(SpatialConfig {
        distance_model: Some(SpatialDistanceModel::Inverse),
        panning_model: Some(SpatialPanningModel::Hrtf),
        ref_distance: Some(1.5),
        max_distance: Some(45.0),
        rolloff_factor: Some(1.2),
    }));
    core.add_sound("footstep", footstep).unwrap();

    let mut ui_click = SoundConfig::leaf("ui", "ui_click");
    ui_click.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Multiple(vec![
            "sfx".to_string(),
            "master".to_string(),
        ])),
        intensity: Some(1.0),
    });
    core.add_sound("ui_click", ui_click).unwrap();

    let mut bgm_loop = SoundConfig::leaf("master", "bgm_loop");
    bgm_loop.is_loop = Some(true);
    bgm_loop.cli_alias = Some(CliAliasMetadata {
        chunk_is_looping: Some(true),
        force_structured: false,
    });
    core.add_sound("bgm_loop", bgm_loop).unwrap();

    // Banks
    let mut core_bank = BankConfig::new(vec![
        "footstep".to_string(),
        "footstep_tail".to_string(),
        "ui_click".to_string(),
    ]);
    core_bank.id = Some("core_bank".to_string());
    core.add_bank("core_bank", core_bank).unwrap();
    core.add_bank("music_bank", BankConfig::new(vec!["bgm_loop".to_string()]))
        .unwrap();

    // Snapshots
    let mut combat_snap = SnapshotConfig::default();
    let mut combat_sfx = SnapshotBusConfig::new(0.65);
    combat_sfx.filter = SnapshotFilterOverride::Set(BusFilterConfig::biquad(
        BiquadFilterType::Highpass,
        180.0,
        Some(0.9),
    ));
    combat_sfx
        .sends
        .insert("reverb_aux".to_string(), SnapshotSendOverride::Remove);
    combat_sfx
        .sends
        .insert("master".to_string(), SnapshotSendOverride::Set(0.8));
    combat_snap.buses.insert("sfx".to_string(), combat_sfx);

    let mut combat_ui = SnapshotBusConfig::new(0.5);
    combat_ui.filter = SnapshotFilterOverride::Clear;
    combat_ui
        .sends
        .insert("sfx".to_string(), SnapshotSendOverride::Set(0.2));
    combat_snap.buses.insert("ui".to_string(), combat_ui);
    core.add_snapshot("combat_mix", combat_snap).unwrap();

    let mut duck_snap = SnapshotConfig::default();
    duck_snap
        .buses
        .insert("sfx".to_string(), SnapshotBusConfig::new(0.4));
    core.add_snapshot("duck_mix", duck_snap).unwrap();

    // Events
    let mut start_encounter = EventConfig::default();
    start_encounter
        .actions
        .push(EventAction::load_bank("core_bank"));
    start_encounter.actions.push(
        EventAction::play("footstep")
            .with_delay(15.0)
            .with_probability(0.9)
            .with_tags(vec!["combat".to_string(), "foley".to_string()]),
    );
    start_encounter.actions.push(EventAction::pause("footstep"));
    start_encounter
        .actions
        .push(EventAction::resume("footstep"));
    start_encounter
        .actions
        .push(EventAction::set_mixer_state("combat_mix"));
    start_encounter
        .actions
        .push(EventAction::add_mixer_modifier(
            "combat_mix",
            "mod_combat",
            Some(5.0),
        ));
    start_encounter
        .actions
        .push(EventAction::trigger_event("followup_event"));
    core.add_event("start_encounter", start_encounter).unwrap();

    let mut followup = EventConfig::default();
    followup.actions.push(EventAction::play("ui_click"));
    followup
        .actions
        .push(EventAction::set_mixer_state("duck_mix"));
    core.add_event("followup_event", followup).unwrap();

    let mut stop_encounter = EventConfig::default();
    stop_encounter.actions.push(EventAction::stop(
        "footstep",
        Some(StopOptions {
            allow_tail: Some(true),
            fade_out: Some(0.2),
        }),
    ));
    stop_encounter
        .actions
        .push(EventAction::unload_bank("core_bank"));
    stop_encounter
        .actions
        .push(EventAction::trigger_event("followup_event"));
    core.add_event("stop_encounter", stop_encounter).unwrap();

    assert_preflight_clean(&core);
    core
}

fn verify_undo_redo_byte_parity(
    core: &mut StudioCore,
    expected_label: &str,
    rename_fn: impl FnOnce(&mut StudioCore) -> RenameEntityOutcome,
) -> RenameEntityOutcome {
    let pre_studio_json = core.save_project_to_string().unwrap();
    let pre_bundles: Vec<_> = [
        ExportPackagingMode::CombinedJson,
        ExportPackagingMode::SplitJson,
        ExportPackagingMode::EsTypeScriptBarrel,
    ]
    .into_iter()
    .map(|mode| {
        let mut proj = core.project().unwrap().clone();
        proj.export_settings.packaging_mode = mode;
        studio_core::scenegrid::export::export_project(&proj).unwrap()
    })
    .collect();
    let pre_depth = core.history_state().undo_depth;

    let outcome = rename_fn(core);
    assert!(outcome.changed);
    assert_eq!(core.history_state().undo_depth, pre_depth + 1);
    assert_eq!(
        core.history_state().undo_label.as_deref(),
        Some(expected_label)
    );
    assert!(!core.history_state().can_redo);

    let post_studio_json = core.save_project_to_string().unwrap();
    assert_ne!(pre_studio_json, post_studio_json);

    // Undo restores exact pre-rename .studio.json and exported bundles byte-for-byte.
    let undone = core.undo().unwrap();
    assert_eq!(undone.action_label, expected_label);
    assert_eq!(core.history_state().undo_depth, pre_depth);
    assert_eq!(core.save_project_to_string().unwrap(), pre_studio_json);
    for (idx, mode) in [
        ExportPackagingMode::CombinedJson,
        ExportPackagingMode::SplitJson,
        ExportPackagingMode::EsTypeScriptBarrel,
    ]
    .into_iter()
    .enumerate()
    {
        let mut proj = core.project().unwrap().clone();
        proj.export_settings.packaging_mode = mode;
        let bundle = studio_core::scenegrid::export::export_project(&proj).unwrap();
        assert_eq!(bundle.files, pre_bundles[idx].files);
    }

    // Redo reapplies exact post-rename .studio.json byte-for-byte.
    let redone = core.redo().unwrap();
    assert_eq!(redone.action_label, expected_label);
    assert_eq!(core.save_project_to_string().unwrap(), post_studio_json);

    outcome
}

#[test]
fn rename_bus_refactors_all_references_losslessly_and_supports_atomic_undo_redo() {
    let mut core = build_rich_valid_core(None);

    let outcome =
        verify_undo_redo_byte_parity(&mut core, "Rename bus 'sfx' -> 'combat_sfx'", |c| {
            c.rename_bus("sfx", "combat_sfx").unwrap()
        });

    assert_eq!(outcome.entity_type, EntityType::Bus);
    assert_eq!(outcome.old_id, "sfx");
    assert_eq!(outcome.new_id, "combat_sfx");
    assert_eq!(
        outcome.updated_locations,
        vec![
            "buses.ui.sends.combat_sfx",
            "sounds.footstep.bus_id",
            "sounds.footstep.ducking.target",
            "sounds.footstep_tail.bus_id",
            "sounds.ui_click.ducking.target[0]",
            "snapshots.combat_mix.buses.combat_sfx",
            "snapshots.combat_mix.buses.ui.sends.combat_sfx",
            "snapshots.duck_mix.buses.combat_sfx",
        ]
    );
    assert_eq!(outcome.updated_references, 8);

    let proj = core.project().unwrap();
    assert!(!proj.buses.contains_key("sfx"));
    let renamed_bus = proj.buses.get("combat_sfx").unwrap();
    assert_eq!(renamed_bus.gain, Some(0.9));
    assert_eq!(
        renamed_bus.filter,
        Some(BusFilterConfig::biquad(
            BiquadFilterType::Lowpass,
            3600.0,
            Some(0.707),
        ))
    );
    assert_eq!(
        renamed_bus.sidechain,
        Some(BusSidechainConfig { enabled: true })
    );
    assert_eq!(renamed_bus.sends.get("master"), Some(&1.0));
    assert_eq!(renamed_bus.sends.get("reverb_aux"), Some(&0.25));

    // Snapshot bus filter & sends preserved losslessly under new bus key.
    let snap_bus = &proj.snapshots["combat_mix"].buses["combat_sfx"];
    assert_eq!(snap_bus.gain, Some(0.65));
    assert_matches!(snap_bus.filter, SnapshotFilterOverride::Set(_));
    assert_eq!(
        snap_bus.sends.get("reverb_aux"),
        Some(&SnapshotSendOverride::Remove)
    );
    assert_eq!(
        snap_bus.sends.get("master"),
        Some(&SnapshotSendOverride::Set(0.8))
    );

    assert_preflight_clean(&core);

    // Self-send edge case: if a bus has a self-send, renaming that bus updates the self-send key too.
    let mut self_send_core = StudioCore::new();
    self_send_core.create_project("SelfSend");
    let mut b = BusConfig::new(1.0);
    b.sends.insert("self_bus".to_string(), 0.5);
    self_send_core.add_bus("self_bus", b).unwrap();
    let self_outcome = self_send_core
        .rename_bus("self_bus", "renamed_self")
        .unwrap();
    assert_eq!(
        self_outcome.updated_locations,
        vec!["buses.renamed_self.sends.renamed_self"]
    );
    assert!(
        self_send_core.project().unwrap().buses["renamed_self"]
            .sends
            .contains_key("renamed_self")
    );
}

#[test]
fn rename_sound_refactors_tail_banks_events_preserves_fields_and_exports_wav_package() {
    let tmp = TempDir::new("sound-rename");
    let mut core = build_rich_valid_core(Some(tmp.path()));

    let outcome = verify_undo_redo_byte_parity(
        &mut core,
        "Rename sound 'footstep' -> 'heavy_footstep'",
        |c| c.rename_sound("footstep", "heavy_footstep").unwrap(),
    );

    assert_eq!(outcome.entity_type, EntityType::Sound);
    assert_eq!(outcome.old_id, "footstep");
    assert_eq!(outcome.new_id, "heavy_footstep");
    assert_eq!(
        outcome.updated_locations,
        vec![
            "banks.core_bank.sounds[0]",
            "events.start_encounter.actions[1].target",
            "events.start_encounter.actions[2].target",
            "events.start_encounter.actions[3].target",
            "events.stop_encounter.actions[0].target",
        ]
    );
    assert_eq!(outcome.updated_references, 5);

    // Also rename tail sound and check sound.tail update.
    let tail_outcome = core
        .rename_sound("footstep_tail", "heavy_footstep_tail")
        .unwrap();
    assert_eq!(
        tail_outcome.updated_locations,
        vec!["sounds.heavy_footstep.tail", "banks.core_bank.sounds[1]",]
    );

    let proj = core.project().unwrap();
    assert!(!proj.sounds.contains_key("footstep"));
    let renamed = proj.sounds.get("heavy_footstep").unwrap();
    assert_eq!(renamed.asset_stem, "footstep");
    assert!(renamed.explicit_stem_mapping);
    assert_eq!(renamed.tail.as_deref(), Some("heavy_footstep_tail"));
    assert_eq!(renamed.manifest_priority, ManifestPriority::High);
    assert_matches!(renamed.spatial, Some(SpatialSetting::Config(_)));
    assert_eq!(
        proj.banks["core_bank"].sounds,
        vec![
            "heavy_footstep".to_string(),
            "heavy_footstep_tail".to_string(),
            "ui_click".to_string()
        ]
    );

    // Event action order + metadata (delay, probability, tags, stop options) preserved losslessly.
    let start_actions = &proj.events["start_encounter"].actions;
    assert_eq!(start_actions.len(), 7);
    assert_eq!(start_actions[1].delay, Some(15.0));
    assert_eq!(start_actions[1].probability, Some(0.9));
    assert_eq!(
        start_actions[1].tags,
        vec!["combat".to_string(), "foley".to_string()]
    );
    assert_matches!(
        &proj.events["stop_encounter"].actions[0].kind,
        EventActionKind::Stop { target, options: Some(StopOptions { allow_tail: Some(true), fade_out: Some(_) }) }
            if target == "heavy_footstep"
    );

    assert_preflight_clean(&core);

    // Export real WAV package after sound rename (explicit_stem_mapping ensures stem != sound_id passes).
    let out_dir = tmp.path().join("export_pkg");
    let export_res = core.export_wav_package(&out_dir).unwrap();
    assert!(export_res.plan.warnings.is_empty());
    assert!(out_dir.join("assets/footstep.wav").is_file());
    assert!(out_dir.join("scenegrid.config.json").is_file());

    // Self-tail + deferred M5/M6 action preservation + bank duplicate deduplication.
    let mut edge_core = StudioCore::new();
    edge_core.create_project("SoundEdge");
    edge_core.add_bus("master", BusConfig::new(1.0)).unwrap();
    edge_core
        .add_wav_asset(WavAssetSpec::new("s1", 0.5, 1, 48_000))
        .unwrap();
    let mut s1 = SoundConfig::leaf("master", "s1");
    s1.tail = Some("s1".to_string());
    edge_core.add_sound("s1", s1).unwrap();
    edge_core
        .add_bank(
            "b",
            BankConfig::new(vec!["s1".to_string(), "s2".to_string()]),
        )
        .unwrap();
    let mut deferred_extra = BTreeMap::new();
    deferred_extra.insert("param".to_string(), json!("intensity"));
    deferred_extra.insert("value".to_string(), json!(0.75));
    let mut ev = EventConfig::default();
    ev.actions.push(EventAction::play("s1"));
    ev.actions.push(EventAction::new(EventActionKind::SetRtpc {
        extra: deferred_extra.clone(),
    }));
    edge_core.add_event("ev", ev).unwrap();

    let edge_outcome = edge_core.rename_sound("s1", "s2").unwrap();
    assert_eq!(
        edge_outcome.updated_locations,
        vec![
            "sounds.s2.tail",
            "banks.b.sounds[0]",
            "events.ev.actions[0].target",
        ]
    );
    let edge_proj = edge_core.project().unwrap();
    assert_eq!(edge_proj.sounds["s2"].tail.as_deref(), Some("s2"));
    assert_eq!(edge_proj.banks["b"].sounds, vec!["s2".to_string()]);
    assert_eq!(
        edge_proj.events["ev"].actions[1].kind,
        EventActionKind::SetRtpc {
            extra: deferred_extra
        }
    );
}

#[test]
fn rename_bank_refactors_declared_id_and_event_actions_with_atomic_undo_redo() {
    let mut core = build_rich_valid_core(None);

    let outcome = verify_undo_redo_byte_parity(
        &mut core,
        "Rename bank 'core_bank' -> 'gameplay_bank'",
        |c| c.rename_bank("core_bank", "gameplay_bank").unwrap(),
    );

    assert_eq!(outcome.entity_type, EntityType::Bank);
    assert_eq!(outcome.old_id, "core_bank");
    assert_eq!(outcome.new_id, "gameplay_bank");
    assert_eq!(
        outcome.updated_locations,
        vec![
            "banks.gameplay_bank.id",
            "events.start_encounter.actions[0].target",
            "events.stop_encounter.actions[1].target",
        ]
    );
    assert_eq!(outcome.updated_references, 3);

    let proj = core.project().unwrap();
    assert!(!proj.banks.contains_key("core_bank"));
    assert_eq!(
        proj.banks["gameplay_bank"].id.as_deref(),
        Some("gameplay_bank")
    );
    assert_preflight_clean(&core);
}

#[test]
fn rename_snapshot_refactors_mixer_event_actions_with_atomic_undo_redo() {
    let mut core = build_rich_valid_core(None);

    let outcome = verify_undo_redo_byte_parity(
        &mut core,
        "Rename snapshot 'combat_mix' -> 'boss_mix'",
        |c| c.rename_snapshot("combat_mix", "boss_mix").unwrap(),
    );

    assert_eq!(outcome.entity_type, EntityType::Snapshot);
    assert_eq!(outcome.old_id, "combat_mix");
    assert_eq!(outcome.new_id, "boss_mix");
    assert_eq!(
        outcome.updated_locations,
        vec![
            "events.start_encounter.actions[4].snapshotName",
            "events.start_encounter.actions[5].snapshotName",
        ]
    );
    assert_eq!(outcome.updated_references, 2);

    let proj = core.project().unwrap();
    assert!(!proj.snapshots.contains_key("combat_mix"));
    assert!(proj.snapshots.contains_key("boss_mix"));
    assert_preflight_clean(&core);
}

#[test]
fn rename_event_refactors_trigger_event_actions_with_atomic_undo_redo() {
    let mut core = build_rich_valid_core(None);

    let outcome = verify_undo_redo_byte_parity(
        &mut core,
        "Rename event 'followup_event' -> 'post_combat_event'",
        |c| {
            c.rename_event("followup_event", "post_combat_event")
                .unwrap()
        },
    );

    assert_eq!(outcome.entity_type, EntityType::Event);
    assert_eq!(outcome.old_id, "followup_event");
    assert_eq!(outcome.new_id, "post_combat_event");
    assert_eq!(
        outcome.updated_locations,
        vec![
            "events.start_encounter.actions[6].target",
            "events.stop_encounter.actions[2].target",
        ]
    );
    assert_eq!(outcome.updated_references, 2);

    let proj = core.project().unwrap();
    assert!(!proj.events.contains_key("followup_event"));
    assert!(proj.events.contains_key("post_combat_event"));
    assert_preflight_clean(&core);

    // Self-trigger edge case: if an event triggers itself, renaming updates that target too.
    let mut self_core = StudioCore::new();
    self_core.create_project("SelfTrigger");
    let mut ev = EventConfig::default();
    ev.actions.push(EventAction::trigger_event("loop_evt"));
    self_core.add_event("loop_evt", ev).unwrap();
    let self_outcome = self_core.rename_event("loop_evt", "loop_evt_v2").unwrap();
    assert_eq!(
        self_outcome.updated_locations,
        vec!["events.loop_evt_v2.actions[0].target"]
    );
    assert_matches!(
        &self_core.project().unwrap().events["loop_evt_v2"].actions[0].kind,
        EventActionKind::TriggerEvent { target } if target == "loop_evt_v2"
    );
}

#[test]
fn rename_noop_preserves_redo_stack_and_error_guards_never_mutate_project_or_history() {
    // 1. No active project guard for all 5 methods.
    let mut empty_core = StudioCore::new();
    assert_matches!(
        empty_core.rename_bus("a", "b"),
        Err(OperationError::NoActiveProject)
    );
    assert_matches!(
        empty_core.rename_sound("a", "b"),
        Err(OperationError::NoActiveProject)
    );
    assert_matches!(
        empty_core.rename_bank("a", "b"),
        Err(OperationError::NoActiveProject)
    );
    assert_matches!(
        empty_core.rename_snapshot("a", "b"),
        Err(OperationError::NoActiveProject)
    );
    assert_matches!(
        empty_core.rename_event("a", "b"),
        Err(OperationError::NoActiveProject)
    );

    let mut core = build_rich_valid_core(None);
    // Create a redo stack entry so we can assert no-op & errors preserve redo_stack.
    core.add_bus("temp_bus", BusConfig::new(0.5)).unwrap();
    core.undo().unwrap();
    assert!(core.history_state().can_redo);
    assert_eq!(core.history_state().redo_depth, 1);

    let baseline_json = core.save_project_to_string().unwrap();
    let baseline_history = core.history_state();

    // 2. Same-ID no-ops (including whitespace-trimmed) push no undo entry and keep redo_stack intact.
    for outcome in [
        core.rename_bus(" sfx ", "sfx").unwrap(),
        core.rename_sound("footstep", "footstep").unwrap(),
        core.rename_bank("core_bank", "core_bank").unwrap(),
        core.rename_snapshot("combat_mix", "combat_mix").unwrap(),
        core.rename_event("start_encounter", "start_encounter")
            .unwrap(),
    ] {
        assert!(!outcome.changed);
        assert_eq!(outcome.updated_references, 0);
        assert!(outcome.updated_locations.is_empty());
        assert_eq!(core.history_state(), baseline_history);
        assert_eq!(core.save_project_to_string().unwrap(), baseline_json);
    }

    // 3. Missing old_id (including missing old_id == new_id).
    assert_matches!(
        core.rename_bus("missing_bus", "new_bus"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Bus,
            ..
        })
    );
    assert_matches!(
        core.rename_bus("missing_bus", "missing_bus"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Bus,
            ..
        })
    );
    assert_matches!(
        core.rename_sound("missing_sound", "new_sound"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Sound,
            ..
        })
    );
    assert_matches!(
        core.rename_bank("missing_bank", "new_bank"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Bank,
            ..
        })
    );
    assert_matches!(
        core.rename_snapshot("missing_snap", "new_snap"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Snapshot,
            ..
        })
    );
    assert_matches!(
        core.rename_event("missing_event", "new_event"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Event,
            ..
        })
    );

    // 4. Empty / whitespace / control-char identifiers.
    assert_matches!(
        core.rename_bus("", "sfx2"),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Bus,
            ..
        })
    );
    assert_matches!(
        core.rename_bus("sfx", "   "),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Bus,
            ..
        })
    );
    assert_matches!(
        core.rename_sound("footstep", "bad\nid"),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Sound,
            ..
        })
    );
    assert_matches!(
        core.rename_bank("core_bank", "\t"),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Bank,
            ..
        })
    );
    assert_matches!(
        core.rename_snapshot("combat_mix", ""),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Snapshot,
            ..
        })
    );
    assert_matches!(
        core.rename_event("start_encounter", "bad\0evt"),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Event,
            ..
        })
    );

    // 5. Collision with existing target ID.
    assert_matches!(
        core.rename_bus("sfx", "master"),
        Err(OperationError::EntityAlreadyExists {
            entity_type: EntityType::Bus,
            ..
        })
    );
    assert_matches!(
        core.rename_sound("footstep", "ui_click"),
        Err(OperationError::EntityAlreadyExists {
            entity_type: EntityType::Sound,
            ..
        })
    );
    assert_matches!(
        core.rename_bank("core_bank", "music_bank"),
        Err(OperationError::EntityAlreadyExists {
            entity_type: EntityType::Bank,
            ..
        })
    );
    assert_matches!(
        core.rename_snapshot("combat_mix", "duck_mix"),
        Err(OperationError::EntityAlreadyExists {
            entity_type: EntityType::Snapshot,
            ..
        })
    );
    assert_matches!(
        core.rename_event("start_encounter", "stop_encounter"),
        Err(OperationError::EntityAlreadyExists {
            entity_type: EntityType::Event,
            ..
        })
    );

    // Verify project and history remained completely untouched after all error calls.
    assert_eq!(core.history_state(), baseline_history);
    assert_eq!(core.save_project_to_string().unwrap(), baseline_json);
}
