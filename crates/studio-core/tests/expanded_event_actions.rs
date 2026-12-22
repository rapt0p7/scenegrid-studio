//! Integration tests for M3.5a expanded non-RTPC / non-Music event actions
//! (`pause`, `resume`, `set_mixer_state`, `add_mixer_modifier`, `remove_mixer_modifier`,
//! `trigger_event`, `load_bank`, `unload_bank`, `cancel_pending`), action-level metadata
//! (`delay`, `probability`, `tags`), Section 10.4 preflight validation, and 3-mode export.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::{EventActionInput, OperationError};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, EventAction, EventConfig, ExportPackagingMode, SnapshotBusConfig,
    SnapshotConfig, SoundConfig, StopOptions, WavAssetSpec,
};
use studio_core::scenegrid::validation::{DiagnosticCode, DiagnosticSeverity, EntityType};

fn fixture_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(relative)
}

fn make_pcm_wav(channels: u16, sample_rate: u32, bits_per_sample: u16, frames: u32) -> Vec<u8> {
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_bytes = frames * u32::from(block_align);
    let riff_size = 4 + 24 + 8 + data_bytes;

    let mut out = Vec::with_capacity((8 + riff_size) as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    out.resize(out.len() + data_bytes as usize, 0u8);
    out
}

fn base_event_project() -> StudioCore {
    let mut core = StudioCore::new();
    core.create_project("m3-expanded-event-actions");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();

    for stem in ["click", "ambient"] {
        core.add_wav_asset(WavAssetSpec::new(stem, 1.0, 1, 48_000))
            .unwrap();
        core.add_sound(stem, SoundConfig::leaf("master", stem))
            .unwrap();
    }

    core.add_bank("core", BankConfig::new(vec!["click".to_string()]))
        .unwrap();
    core.add_bank("ambience", BankConfig::new(vec!["ambient".to_string()]))
        .unwrap();

    let mut quiet = SnapshotConfig::default();
    quiet
        .buses
        .insert("master".to_string(), SnapshotBusConfig::new(0.4));
    core.add_snapshot("quiet", quiet).unwrap();

    let mut duck_ui = SnapshotConfig::default();
    duck_ui
        .buses
        .insert("master".to_string(), SnapshotBusConfig::new(0.6));
    core.add_snapshot("duck_ui", duck_ui).unwrap();

    core
}

fn populate_all_m3_events(core: &mut StudioCore) {
    let mut follow_up = EventConfig::default();
    follow_up
        .actions
        .push(EventAction::play("click").with_delay(10.0));
    core.add_event("follow_up", follow_up).unwrap();

    let showcase = EventConfig {
        actions: vec![
            EventAction::play("click")
                .with_delay(0.0)
                .with_probability(1.0)
                .with_tags(vec!["ui".to_string(), "intro".to_string()]),
            EventAction::stop(
                "ambient",
                Some(StopOptions {
                    allow_tail: Some(true),
                    fade_out: Some(200.0),
                }),
            )
            .with_delay(25.0)
            .with_probability(0.85),
            EventAction::pause("ambient").with_tags(vec!["pause_group".to_string()]),
            EventAction::resume("ambient").with_delay(150.0),
            EventAction::set_mixer_state("quiet"),
            EventAction::add_mixer_modifier("duck_ui", "ui_duck_layer", Some(150.0))
                .with_probability(0.5),
            EventAction::remove_mixer_modifier("ui_duck_layer").with_delay(300.0),
            EventAction::trigger_event("follow_up")
                .with_delay(50.0)
                .with_probability(0.9),
            EventAction::load_bank("ambience"),
            EventAction::unload_bank("ambience").with_delay(500.0),
            EventAction::cancel_pending(vec!["ui".to_string(), "intro".to_string()], Some(true)),
        ],
    };
    core.add_event("showcase", showcase).unwrap();
}

#[test]
fn studio_json_round_trip_preserves_m1_m2_compat_and_all_m3_actions() {
    for fixture in [
        "minimal-valid/project.studio.json",
        "multi-bus-basic/project.studio.json",
    ] {
        let mut core = StudioCore::new();
        core.open_project_file(fixture_path(fixture)).unwrap();
        let project = core.project().unwrap();
        for event in project.events.values() {
            for action in &event.actions {
                assert_eq!(action.delay, None);
                assert_eq!(action.probability, None);
                assert!(action.tags.is_empty());
            }
        }

        let saved_json: Value =
            serde_json::from_str(&core.save_project_to_string().unwrap()).unwrap();
        let events_obj = saved_json["events"].as_object().unwrap();
        for evt_val in events_obj.values() {
            for act_val in evt_val["actions"].as_array().unwrap() {
                let obj = act_val.as_object().unwrap();
                assert!(!obj.contains_key("delay"));
                assert!(!obj.contains_key("probability"));
                assert!(!obj.contains_key("tags"));
            }
        }
    }

    let mut core = base_event_project();
    populate_all_m3_events(&mut core);

    // M8.2a promotes music actions out of deferred state; legacy JSON still deserializes cleanly.
    let music_json = r#"{
        "type": "start_loop",
        "target": "bgm_main",
        "startRegion": "intro",
        "delay": 15,
        "tags": ["music"]
    }"#;
    let music_action: EventAction = serde_json::from_str(music_json).unwrap();
    assert!(!music_action.kind.is_deferred());
    assert_eq!(music_action.delay, Some(15.0));
    assert_eq!(music_action.tags, vec!["music".to_string()]);
    core.add_event(
        "music_roundtrip",
        EventConfig {
            actions: vec![music_action],
        },
    )
    .unwrap();

    let saved = core.save_project_to_string().unwrap();
    let saved_json: Value = serde_json::from_str(&saved).unwrap();
    let showcase_actions = saved_json["events"]["showcase"]["actions"]
        .as_array()
        .unwrap();
    assert_eq!(showcase_actions.len(), 11);
    assert_eq!(showcase_actions[4]["type"], "set_mixer_state");
    assert_eq!(showcase_actions[4]["snapshot_name"], "quiet");
    assert_eq!(showcase_actions[5]["type"], "add_mixer_modifier");
    assert_eq!(showcase_actions[5]["modifier_id"], "ui_duck_layer");
    assert_eq!(showcase_actions[5]["priority"], 150.0);
    assert_eq!(showcase_actions[10]["type"], "cancel_pending");
    assert_eq!(
        showcase_actions[10]["target_tags"],
        serde_json::json!(["ui", "intro"])
    );
    assert_eq!(showcase_actions[10]["stop_active_voices"], true);

    let mut reopened = StudioCore::new();
    reopened.open_project_from_str(&saved).unwrap();
    assert_eq!(reopened.project(), core.project());
}

#[test]
fn service_operations_manage_ordered_m1_and_m3_actions_and_reject_invalid_inputs() {
    let mut core = base_event_project();

    let idx0 = core
        .append_event_action(EventActionInput {
            event_id: "combat".to_string(),
            action_type: "set_mixer_state".to_string(),
            snapshot_name: Some("quiet".to_string()),
            delay: Some(0.0),
            probability: Some(1.0),
            tags: vec!["combat".to_string()],
            ..EventActionInput::default()
        })
        .unwrap();
    assert_eq!(idx0, 0);

    let idx1 = core
        .append_event_action(EventActionInput {
            event_id: "combat".to_string(),
            action_type: "add_mixer_modifier".to_string(),
            snapshot_name: Some("duck_ui".to_string()),
            modifier_id: Some("combat_layer".to_string()),
            priority: Some(200.0),
            delay: Some(25.0),
            ..EventActionInput::default()
        })
        .unwrap();
    assert_eq!(idx1, 1);

    let idx2 = core
        .append_event_action(EventActionInput {
            event_id: "combat".to_string(),
            action_type: "cancel_pending".to_string(),
            target_tags: vec![" combat ".to_string(), "fx".to_string()],
            stop_active_voices: Some(true),
            ..EventActionInput::default()
        })
        .unwrap();
    assert_eq!(idx2, 2);

    core.update_event_action_at(
        0,
        EventActionInput {
            event_id: "combat".to_string(),
            action_type: "pause".to_string(),
            target: "ambient".to_string(),
            delay: Some(5.0),
            probability: Some(0.5),
            tags: vec!["trimmed".to_string()],
            ..EventActionInput::default()
        },
    )
    .unwrap();

    assert_eq!(core.move_event_action("combat", 2, true).unwrap(), Some(1));
    let removed = core.remove_event_action_at("combat", 2).unwrap();
    assert_eq!(removed.kind.action_type(), "add_mixer_modifier");

    let snap = core.project_snapshot_view().unwrap();
    let combat_view = snap.events.iter().find(|e| e.id == "combat").unwrap();
    assert_eq!(combat_view.actions.len(), 2);
    assert_eq!(combat_view.actions[0].action_type, "pause");
    assert_eq!(combat_view.actions[0].target, "ambient");
    assert_eq!(combat_view.actions[0].delay, Some(5.0));
    assert_eq!(combat_view.actions[0].probability, Some(0.5));
    assert_eq!(combat_view.actions[0].tags, vec!["trimmed".to_string()]);
    assert_eq!(combat_view.actions[1].action_type, "cancel_pending");
    assert_eq!(
        combat_view.actions[1].target_tags,
        vec!["combat".to_string(), "fx".to_string()]
    );
    assert_eq!(combat_view.actions[1].stop_active_voices, Some(true));

    // Negative service inputs leave state untouched.
    let before = core.project().unwrap().events["combat"].clone();
    for bad_input in [
        EventActionInput {
            event_id: "combat".to_string(),
            action_type: "play".to_string(),
            target: "click".to_string(),
            delay: Some(-1.0),
            ..EventActionInput::default()
        },
        EventActionInput {
            event_id: "combat".to_string(),
            action_type: "play".to_string(),
            target: "click".to_string(),
            probability: Some(1.5),
            ..EventActionInput::default()
        },
        EventActionInput {
            event_id: "combat".to_string(),
            action_type: "play".to_string(),
            target: "click".to_string(),
            tags: vec!["  ".to_string()],
            ..EventActionInput::default()
        },
        EventActionInput {
            event_id: "combat".to_string(),
            action_type: "cancel_pending".to_string(),
            target_tags: vec![],
            ..EventActionInput::default()
        },
    ] {
        std::assert_matches!(
            core.append_event_action(bad_input),
            Err(OperationError::ValidationFailed(_))
        );
    }

    std::assert_matches!(
        core.append_event_action(EventActionInput {
            event_id: "combat".to_string(),
            action_type: "start_loop".to_string(),
            ..EventActionInput::default()
        }),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Sound,
            ..
        })
    );

    std::assert_matches!(
        core.append_event_action(EventActionInput {
            event_id: "combat".to_string(),
            action_type: "set_mixer_state".to_string(),
            snapshot_name: Some("  ".to_string()),
            ..EventActionInput::default()
        }),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Snapshot,
            ..
        })
    );
    std::assert_matches!(
        core.append_event_action(EventActionInput {
            event_id: "combat".to_string(),
            action_type: "bogus".to_string(),
            ..EventActionInput::default()
        }),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::Event,
            ..
        })
    );
    assert_eq!(core.project().unwrap().events["combat"], before);
}

#[test]
fn preflight_validates_action_metadata_references_cycles_deferred_and_quirks() {
    // 1. Positive baseline with all 11 M1+M3 actions + diamond trigger_event DAG.
    let mut valid = base_event_project();
    populate_all_m3_events(&mut valid);
    valid
        .add_event(
            "dag_leaf",
            EventConfig {
                actions: vec![EventAction::play("click")],
            },
        )
        .unwrap();
    valid
        .add_event(
            "dag_b",
            EventConfig {
                actions: vec![EventAction::trigger_event("dag_leaf")],
            },
        )
        .unwrap();
    valid
        .add_event(
            "dag_c",
            EventConfig {
                actions: vec![EventAction::trigger_event("dag_leaf")],
            },
        )
        .unwrap();
    valid
        .add_event(
            "dag_root",
            EventConfig {
                actions: vec![
                    EventAction::trigger_event("dag_b"),
                    EventAction::trigger_event("dag_c"),
                ],
            },
        )
        .unwrap();
    // Negative / zero / positive finite priority is valid for add_mixer_modifier, and any non-empty modifierId is valid for remove_mixer_modifier.
    valid
        .add_event(
            "neg_prio",
            EventConfig {
                actions: vec![
                    EventAction::add_mixer_modifier("quiet", "dynamic_mod", Some(-10.0)),
                    EventAction::remove_mixer_modifier("dynamic_mod"),
                ],
            },
        )
        .unwrap();

    let report = valid.preflight_validate().unwrap();
    assert!(report.is_valid(), "unexpected errors: {report:?}");
    assert_eq!(report.warnings().count(), 0);

    // 2. Metadata & field errors.
    let mut bad = base_event_project();
    bad.add_event(
        "bad_meta",
        EventConfig {
            actions: vec![
                EventAction::play("click").with_delay(-0.1),
                EventAction::play("click").with_delay(f64::NAN),
                EventAction::play("click").with_probability(-0.01),
                EventAction::play("click").with_probability(1.01),
                EventAction::play("click").with_probability(f64::INFINITY),
                EventAction::play("click").with_tags(vec!["ok".to_string(), "  ".to_string()]),
            ],
        },
    )
    .unwrap();
    bad.add_event(
        "bad_refs",
        EventConfig {
            actions: vec![
                EventAction::pause("missing_sound"),
                EventAction::resume(""),
                EventAction::set_mixer_state("missing_snap"),
                EventAction::add_mixer_modifier("missing_snap", "", Some(f64::NAN)),
                EventAction::remove_mixer_modifier("   "),
                EventAction::trigger_event("missing_evt"),
                EventAction::load_bank("missing_bank"),
                EventAction::unload_bank(""),
                EventAction::cancel_pending(vec![], None),
                EventAction::cancel_pending(vec![" ".to_string()], None),
            ],
        },
    )
    .unwrap();

    let bad_report = bad.preflight_validate().unwrap();
    assert!(!bad_report.is_valid());
    for expected in [
        DiagnosticCode::InvalidEventActionOption,
        DiagnosticCode::UnknownSoundReference,
        DiagnosticCode::EmptyIdentifier,
        DiagnosticCode::UnknownSnapshotReference,
        DiagnosticCode::UnknownEventReference,
        DiagnosticCode::UnknownBankReference,
    ] {
        assert!(
            bad_report.has_code_for_entity(expected, EntityType::Event),
            "expected {expected:?} in {bad_report:?}"
        );
    }

    // 3. Direct self-loop and multi-hop trigger_event cycles.
    let mut cycles = base_event_project();
    cycles
        .add_event(
            "self_loop",
            EventConfig {
                actions: vec![EventAction::trigger_event("self_loop")],
            },
        )
        .unwrap();
    cycles
        .add_event(
            "hop_a",
            EventConfig {
                actions: vec![EventAction::trigger_event("hop_b")],
            },
        )
        .unwrap();
    cycles
        .add_event(
            "hop_b",
            EventConfig {
                actions: vec![EventAction::trigger_event("hop_c")],
            },
        )
        .unwrap();
    cycles
        .add_event(
            "hop_c",
            EventConfig {
                actions: vec![EventAction::trigger_event("hop_a")],
            },
        )
        .unwrap();
    let cycle_report = cycles.preflight_validate().unwrap();
    assert!(!cycle_report.is_valid());
    assert!(cycle_report.has_code_for_entity(DiagnosticCode::SelfEventTrigger, EntityType::Event));
    assert!(
        cycle_report.has_code_for_entity(DiagnosticCode::CyclicEventTrigger, EntityType::Event)
    );

    // 4. cancel_pending.stopActiveVoices == Some(false) emits non-blocking Warning.
    let mut quirk = base_event_project();
    quirk
        .add_event(
            "cancel_quirk",
            EventConfig {
                actions: vec![EventAction::cancel_pending(
                    vec!["ui".to_string()],
                    Some(false),
                )],
            },
        )
        .unwrap();
    let quirk_report = quirk.preflight_validate().unwrap();
    assert!(quirk_report.is_valid());
    assert_eq!(quirk_report.warnings().count(), 1);
    let warn = quirk_report.warnings().next().unwrap();
    assert_eq!(
        warn.code,
        DiagnosticCode::CancelPendingStopActiveVoicesQuirk
    );
    assert_eq!(warn.severity, DiagnosticSeverity::Warning);
    assert_eq!(
        warn.field_path,
        "events.cancel_quirk.actions[0].stopActiveVoices"
    );
    assert!(quirk.export_project().is_ok());

    // 5. Incomplete M8.2a music action stubs fail preflight with EmptyIdentifier (no longer deferred).
    for action_type in [
        "start_loop",
        "stop_loop",
        "music_transition",
        "play_stinger",
    ] {
        let mut music_proj = base_event_project();
        let action: EventAction =
            serde_json::from_str(&format!(r#"{{"type":"{action_type}"}}"#)).unwrap();
        assert!(!action.kind.is_deferred());
        music_proj
            .add_event(
                "incomplete_music_evt",
                EventConfig {
                    actions: vec![action],
                },
            )
            .unwrap();
        let rep = music_proj.preflight_validate().unwrap();
        assert!(!rep.is_valid());
        assert!(
            rep.has_code_for_entity(DiagnosticCode::EmptyIdentifier, EntityType::Event),
            "expected EmptyIdentifier for incomplete {action_type}: {rep:?}"
        );
    }
}

#[test]
fn export_emits_identical_section_10_4_wire_json_across_all_three_modes() {
    let mut core = base_event_project();
    populate_all_m3_events(&mut core);

    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let combined_bundle = core.export_project().unwrap();
    let combined: Value =
        serde_json::from_str(&combined_bundle.files["scenegrid.config.json"]).unwrap();

    let showcase = combined["events"]["showcase"]["actions"]
        .as_array()
        .unwrap();
    assert_eq!(showcase.len(), 11);

    assert_eq!(
        showcase[0],
        serde_json::json!({
            "type": "play",
            "target": "click",
            "delay": 0.0,
            "probability": 1.0,
            "tags": ["ui", "intro"]
        })
    );
    assert_eq!(
        showcase[1],
        serde_json::json!({
            "type": "stop",
            "target": "ambient",
            "options": {
                "allowTail": true,
                "fadeOut": 200.0
            },
            "delay": 25.0,
            "probability": 0.85
        })
    );
    assert_eq!(
        showcase[2],
        serde_json::json!({
            "type": "pause",
            "target": "ambient",
            "tags": ["pause_group"]
        })
    );
    assert_eq!(
        showcase[3],
        serde_json::json!({
            "type": "resume",
            "target": "ambient",
            "delay": 150.0
        })
    );
    assert_eq!(
        showcase[4],
        serde_json::json!({
            "type": "set_mixer_state",
            "snapshotName": "quiet"
        })
    );
    assert_eq!(
        showcase[5],
        serde_json::json!({
            "type": "add_mixer_modifier",
            "snapshotName": "duck_ui",
            "modifierId": "ui_duck_layer",
            "priority": 150.0,
            "probability": 0.5
        })
    );
    assert_eq!(
        showcase[6],
        serde_json::json!({
            "type": "remove_mixer_modifier",
            "modifierId": "ui_duck_layer",
            "delay": 300.0
        })
    );
    assert_eq!(
        showcase[7],
        serde_json::json!({
            "type": "trigger_event",
            "target": "follow_up",
            "delay": 50.0,
            "probability": 0.9
        })
    );
    assert_eq!(
        showcase[8],
        serde_json::json!({
            "type": "load_bank",
            "target": "ambience"
        })
    );
    assert_eq!(
        showcase[9],
        serde_json::json!({
            "type": "unload_bank",
            "target": "ambience",
            "delay": 500.0
        })
    );
    assert_eq!(
        showcase[10],
        serde_json::json!({
            "type": "cancel_pending",
            "targetTags": ["ui", "intro"],
            "stopActiveVoices": true
        })
    );

    // Split JSON events.json matches Combined JSON events.
    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_bundle = core.export_project().unwrap();
    let split_events: Value = serde_json::from_str(&split_bundle.files["events.json"]).unwrap();
    assert_eq!(split_events, combined["events"]);

    // ES / TypeScript Barrel Events.ts wraps exact events.json in `export default ... as const;\n`.
    core.set_export_packaging_mode(ExportPackagingMode::EsTypeScriptBarrel)
        .unwrap();
    let ts_bundle = core.export_project().unwrap();
    let expected_ts = format!(
        "export default {} as const;\n",
        split_bundle.files["events.json"].trim_end_matches('\n')
    );
    assert_eq!(ts_bundle.files["Events.ts"], expected_ts);

    // Determinism & zero Studio metadata leakage.
    for bundle in [&combined_bundle, &split_bundle, &ts_bundle] {
        for content in bundle.files.values() {
            assert!(!content.contains("studio_format_version"));
            assert!(!content.contains("target_console_version"));
            assert!(!content.contains("target_console_commit"));
        }
    }
    let ts_repeat = core.export_project().unwrap();
    assert_eq!(ts_repeat.files["Events.ts"], ts_bundle.files["Events.ts"]);
}

#[test]
fn export_real_wav_package_exercises_all_m3_event_actions_across_all_modes() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let scratch_root = std::env::temp_dir().join(format!(
        "scenegrid-m35a-verify-{}-{unique}",
        std::process::id()
    ));
    let cleanup_scratch = std::env::var_os("SCENEGRID_EXPORT_VERIFY_DIR").is_none();
    let out_root = std::env::var_os("SCENEGRID_EXPORT_VERIFY_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| scratch_root.clone());

    let proj_dir = out_root.join("project");
    fs::create_dir_all(proj_dir.join("raw-assets")).unwrap();
    fs::write(
        proj_dir.join("raw-assets/click.wav"),
        make_pcm_wav(1, 48_000, 16, 12_000),
    )
    .unwrap();
    fs::write(
        proj_dir.join("raw-assets/ambient.wav"),
        make_pcm_wav(2, 48_000, 16, 24_000),
    )
    .unwrap();

    let mut core = StudioCore::new();
    core.create_project("m35a-real-package");
    core.set_project_dir(&proj_dir);
    core.add_bus("master", BusConfig::new(1.0)).unwrap();

    core.add_wav_asset(WavAssetSpec::with_source(
        "click",
        "raw-assets/click.wav",
        0.25,
        1,
        48_000,
    ))
    .unwrap();
    core.add_wav_asset(WavAssetSpec::with_source(
        "ambient",
        "raw-assets/ambient.wav",
        0.5,
        2,
        48_000,
    ))
    .unwrap();

    core.add_sound("click", SoundConfig::leaf("master", "click"))
        .unwrap();
    core.add_sound("ambient", SoundConfig::leaf("master", "ambient"))
        .unwrap();
    core.add_bank("core", BankConfig::new(vec!["click".to_string()]))
        .unwrap();
    core.add_bank("ambience", BankConfig::new(vec!["ambient".to_string()]))
        .unwrap();

    let mut quiet = SnapshotConfig::default();
    quiet
        .buses
        .insert("master".to_string(), SnapshotBusConfig::new(0.4));
    core.add_snapshot("quiet", quiet).unwrap();

    let mut duck_ui = SnapshotConfig::default();
    duck_ui
        .buses
        .insert("master".to_string(), SnapshotBusConfig::new(0.6));
    core.add_snapshot("duck_ui", duck_ui).unwrap();

    populate_all_m3_events(&mut core);

    for (mode, subdir) in [
        (ExportPackagingMode::CombinedJson, "combined"),
        (ExportPackagingMode::SplitJson, "split"),
        (ExportPackagingMode::EsTypeScriptBarrel, "ts-barrel"),
    ] {
        core.set_export_packaging_mode(mode).unwrap();
        let pkg_dir = out_root.join(subdir);
        if pkg_dir.exists() {
            fs::remove_dir_all(&pkg_dir).unwrap();
        }
        let result = core.export_wav_package(&pkg_dir).unwrap();
        assert!(result.plan.warnings.is_empty());
        assert_eq!(result.copied_wavs.len(), 2);
        assert!(pkg_dir.join("assets/click.wav").is_file());
        assert!(pkg_dir.join("assets/ambient.wav").is_file());
    }

    if cleanup_scratch {
        let _ = fs::remove_dir_all(&scratch_root);
    }
}
