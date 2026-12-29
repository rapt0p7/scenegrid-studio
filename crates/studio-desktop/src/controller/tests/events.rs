use super::helpers::*;
use super::*;
use std::fs;

#[test]
fn desktop_controller_rejects_multi_action_event_edit_and_preserves_actions() {
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../studio-core/tests/fixtures/multi-bus-basic/project.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = fixture_path.to_string_lossy().into_owned();
    ctrl.open_project();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    let original_events = ctrl.snapshot.events.clone();
    let ui_click = original_events
        .iter()
        .find(|evt| evt.id == "ui_click")
        .expect("multi-bus-basic fixture defines ui_click event");
    assert_eq!(ui_click.actions.len(), 2);

    ctrl.event_form = EventFormState {
        id: "ui_click".to_string(),
        action_index: 0,
        target: "ambient_loop".to_string(),
        allow_tail: false,
        fade_out: String::new(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();

    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert!(ctrl.diagnostics.iter().any(|d| {
        d.code == "unsupported_multi_action_event_edit"
            && d.entity_type == "event"
            && d.entity_id == "ui_click"
            && d.field_path == "events.ui_click.actions"
            && d.message.contains("single-action")
    }));
    assert_eq!(ctrl.snapshot.events, original_events);

    // Creating and editing a single-action event still succeeds without affecting ui_click.
    ctrl.event_form = EventFormState {
        id: "play_click_only".to_string(),
        action_index: 0,
        target: "click_sfx".to_string(),
        allow_tail: false,
        fade_out: String::new(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(
        ctrl.snapshot
            .events
            .iter()
            .find(|evt| evt.id == "ui_click")
            .unwrap(),
        ui_click
    );
    assert_eq!(
        ctrl.snapshot
            .events
            .iter()
            .find(|evt| evt.id == "play_click_only")
            .unwrap()
            .actions
            .len(),
        1
    );
}

#[test]
fn desktop_controller_multi_action_event_editor_add_edit_remove_reorder_and_export() {
    let root = temp_dir("multi-action-ui");
    fs::create_dir_all(root.join("raw-assets")).unwrap();
    fs::write(
        root.join("raw-assets/ambient_loop.wav"),
        make_test_wav(2, 48_000, 16, 48_000),
    )
    .unwrap();
    fs::write(
        root.join("raw-assets/click_sfx.wav"),
        make_test_wav(1, 48_000, 16, 12_000),
    )
    .unwrap();
    let proj_path = root.join("project.studio.json");
    fs::write(
        &proj_path,
        include_str!("../../../../studio-core/tests/fixtures/multi-bus-basic/project.studio.json"),
    )
    .unwrap();
    let out_dir = root.join("export_out");

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.open_project();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    // 1. Opening a multi-action event loads action #0 cleanly without mutating or dirtying.
    assert_eq!(ctrl.active_event_id(), Some("ui_click"));
    assert_eq!(ctrl.event_form.selected_action_index, Some(0));
    assert_eq!(ctrl.event_form.action_index, 0);
    assert_eq!(ctrl.event_form.target, "click_sfx");
    assert!(!ctrl.has_unsaved_changes);

    ctrl.select_event_action(1);
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.event_form.selected_action_index, Some(1));
    assert_eq!(ctrl.event_form.action_index, 1);
    assert_eq!(ctrl.event_form.target, "ambient_loop");
    assert!(ctrl.event_form.allow_tail);
    assert_eq!(ctrl.event_form.fade_out, "250");

    // 2. Appending a supported action preserves existing actions and order.
    ctrl.event_form.action_index = 0;
    ctrl.event_form.target = "ambient_loop".to_string();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.event_form.selected_action_index, Some(2));
    let actions_after_add = &ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "ui_click")
        .unwrap()
        .actions;
    assert_eq!(actions_after_add.len(), 3);
    assert_eq!(actions_after_add[0].target, "click_sfx");
    assert_eq!(actions_after_add[1].target, "ambient_loop");
    assert_eq!(actions_after_add[2].target, "ambient_loop");

    // 3. Editing selected action [1] changes only [1].
    ctrl.select_event_action(1);
    ctrl.event_form.fade_out = "150".to_string();
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error);
    let actions_after_edit = &ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "ui_click")
        .unwrap()
        .actions;
    assert_eq!(actions_after_edit[0].target, "click_sfx");
    assert_eq!(actions_after_edit[1].fade_out, Some(150.0));
    assert_eq!(actions_after_edit[2].action_type, "play");

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    // 5 & 6. Boundary moves are safe no-ops (not dirty); valid moves reorder and mark dirty.
    let before_moves = ctrl.snapshot.events.clone();
    ctrl.move_event_action_up(0);
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.snapshot.events, before_moves);

    ctrl.move_event_action_down(2);
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.snapshot.events, before_moves);

    ctrl.move_event_action_up(2);
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.event_form.selected_action_index, Some(1));
    let actions_after_up = &ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "ui_click")
        .unwrap()
        .actions;
    assert_eq!(actions_after_up[0].action_type, "play");
    assert_eq!(actions_after_up[0].target, "click_sfx");
    assert_eq!(actions_after_up[1].action_type, "play");
    assert_eq!(actions_after_up[1].target, "ambient_loop");
    assert_eq!(actions_after_up[2].action_type, "stop");

    ctrl.move_event_action_down(1);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.event_form.selected_action_index, Some(2));
    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    // 7 & 8. Invalid IDs, indices, or action data fail cleanly without mutating or dirtying.
    let stable_events = ctrl.snapshot.events.clone();
    ctrl.select_event_action(-1);
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    ctrl.select_event_action(99);
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    ctrl.remove_event_action(99);
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    ctrl.move_event_action_up(99);
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    ctrl.select_event_action(1);
    ctrl.event_form.fade_out = "not-a-number".to_string();
    ctrl.save_event_action();
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    ctrl.event_form.fade_out = "-25".to_string();
    ctrl.save_event_action();
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    ctrl.event_form.action_index = 0;
    ctrl.event_form.target = "  ".to_string();
    ctrl.add_event_action();
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.snapshot.events, stable_events);

    // 4. Removing a selected action preserves remaining actions and order.
    ctrl.remove_event_action(0);
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    let actions_after_remove = &ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "ui_click")
        .unwrap()
        .actions;
    assert_eq!(actions_after_remove.len(), 2);
    assert_eq!(actions_after_remove[0].action_type, "stop");
    assert_eq!(actions_after_remove[0].fade_out, Some(150.0));
    assert_eq!(actions_after_remove[1].action_type, "play");
    assert_eq!(actions_after_remove[1].target, "ambient_loop");

    // 9 & 10. Save/open round-trip and export preserve ordered multi-action list and shape.
    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    let mut reopened = DesktopController::new();
    reopened.project_path_input = proj_path.to_string_lossy().into_owned();
    reopened.open_project();
    assert!(!reopened.status_is_error);
    let reopened_actions = &reopened
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "ui_click")
        .unwrap()
        .actions;
    assert_eq!(reopened_actions.len(), 2);
    assert_eq!(reopened_actions[0].action_type, "stop");
    assert_eq!(reopened_actions[0].fade_out, Some(150.0));
    assert_eq!(reopened_actions[1].action_type, "play");
    assert_eq!(reopened_actions[1].target, "ambient_loop");

    reopened.packaging_mode_index = 0;
    reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
    reopened.export_package();
    assert!(!reopened.status_is_error);
    let cfg_text = fs::read_to_string(out_dir.join("scenegrid.config.json")).unwrap();
    let stop_pos = cfg_text.find("\"fadeOut\": 150.0").unwrap();
    let play_pos = cfg_text[stop_pos..].find("\"target\": \"ambient_loop\"");
    assert!(play_pos.is_some());

    // Removing all actions leaves the event intact with 0 actions and clears action selection.
    reopened.remove_event_action(0);
    reopened.remove_event_action(0);
    assert!(!reopened.status_is_error);
    assert_eq!(reopened.event_form.selected_action_index, None);
    assert!(
        reopened
            .snapshot
            .events
            .iter()
            .find(|e| e.id == "ui_click")
            .unwrap()
            .actions
            .is_empty()
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_preserves_metadata_and_guards_deferred_m5_m6_event_actions() {
    let root = temp_dir("deferred-event-guard");
    let proj_path = root.join("deferred_events.studio.json");
    let project_json = r#"{
  "metadata": {
"studio_format_version": "1.0.0",
"target_console_version": "0.4.0",
"project_name": "deferred-event-guard"
  },
  "export_settings": {
"packaging_mode": "combined_json",
"asset_base_url": "assets",
"emit_bank_id": false,
"emit_cli_handoff": false
  },
  "buses": {
"master": { "gain": 1.0 }
  },
  "sounds": {
"click": {
  "kind": "leaf",
  "bus_id": "master",
  "asset_stem": "click",
  "manifest_priority": "low"
}
  },
  "banks": {
"core": { "sounds": ["click"] }
  },
  "snapshots": {
"quiet": { "buses": { "master": { "gain": 0.5 } } }
  },
  "events": {
"mixed_evt": {
  "actions": [
    {
      "type": "play",
      "target": "click",
      "delay": 50.0,
      "probability": 0.75,
      "tags": ["ui", "sfx"]
    },
    {
      "type": "set_rtpc",
      "param": "health",
      "value": 80,
      "delay": 15.0
    },
    {
      "type": "start_loop",
      "target": "bgm_loop",
      "startRegion": "intro"
    },
    {
      "type": "stop_loop",
      "target": "bgm_loop"
    },
    {
      "type": "music_transition",
      "target": "bgm_loop",
      "targetRegion": "combat"
    },
    {
      "type": "play_stinger",
      "target": "sting"
    }
  ]
},
"single_deferred": {
  "actions": [
    {
      "type": "start_loop",
      "target": "bgm_loop",
      "startRegion": "intro"
    }
  ]
}
  },
  "assets": {
"click": {
  "stem": "click",
  "duration_sec": 0.5,
  "channels": 1,
  "sample_rate": 48000
}
  }
}"#;
    fs::write(&proj_path, project_json).unwrap();

    let mut ctrl = DesktopController::new();
    assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(!ctrl.has_unsaved_changes);

    // Summary formatting for metadata + deferred actions succeeds cleanly.
    let mixed_view = ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "mixed_evt")
        .unwrap()
        .clone();
    assert_eq!(
        format_event_action_summary(&mixed_view.actions[0]),
        "play(click) [delay=50ms, p=0.75, tags=[ui, sfx]]"
    );
    assert_eq!(
        format_event_action_summary(&mixed_view.actions[1]),
        "set_rtpc(health = 80) [delay=15ms]"
    );
    assert_eq!(
        format_event_action_summary(&mixed_view.actions[2]),
        "start_loop(bgm_loop, region=intro)"
    );

    // Selecting set_rtpc and all 4 music actions now loads directly into their typed editors.
    ctrl.select_event("mixed_evt");
    ctrl.select_event_action(1);
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_SET_RTPC_INDEX);
    assert_eq!(ctrl.event_form.rtpc_param, "health");
    assert_eq!(ctrl.event_form.rtpc_value, "80");
    assert!(ctrl.selected_deferred_event_action_notice().is_empty());

    for (idx, expected_target, expected_idx) in [
        (2, "bgm_loop", EVENT_ACTION_START_LOOP_INDEX),
        (3, "bgm_loop", EVENT_ACTION_STOP_LOOP_INDEX),
        (4, "bgm_loop", EVENT_ACTION_MUSIC_TRANSITION_INDEX),
        (5, "sting", EVENT_ACTION_PLAY_STINGER_INDEX),
    ] {
        ctrl.select_event_action(idx);
        assert!(!ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.event_form.action_index, expected_idx);
        assert_eq!(ctrl.event_form.target, expected_target);
        assert!(ctrl.selected_deferred_event_action_notice().is_empty());
    }

    // Unindexed save over single_deferred updates it cleanly (all 16 event actions are first-class).
    ctrl.event_form.id = "single_deferred".to_string();
    ctrl.event_form.selected_action_index = None;
    ctrl.event_form.action_index = EVENT_ACTION_PLAY_INDEX;
    ctrl.event_form.target = "click".to_string();
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    ctrl.undo();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Editing play/stop action #0 in mixed_evt preserves or updates delay, probability, and tags.
    ctrl.select_event("mixed_evt");
    ctrl.select_event_action(0);
    assert!(ctrl.selected_deferred_event_action_notice().is_empty());
    ctrl.event_form.action_index = EVENT_ACTION_STOP_INDEX;
    ctrl.event_form.allow_tail = true;
    ctrl.event_form.fade_out = "120".to_string();
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(ctrl.has_unsaved_changes);

    let updated_evt = ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "mixed_evt")
        .unwrap();
    assert_eq!(updated_evt.actions.len(), 6);
    assert_eq!(updated_evt.actions[0].action_type, "stop");
    assert_eq!(updated_evt.actions[0].allow_tail, Some(true));
    assert_eq!(updated_evt.actions[0].fade_out, Some(120.0));
    assert_eq!(updated_evt.actions[0].delay, Some(50.0));
    assert_eq!(updated_evt.actions[0].probability, Some(0.75));
    assert_eq!(
        updated_evt.actions[0].tags,
        vec!["ui".to_string(), "sfx".to_string()]
    );
    assert_eq!(updated_evt.actions[1].action_type, "set_rtpc");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_event_m3_select_populate_and_reset_all_11_actions() {
    let mut ctrl = DesktopController::new();
    ctrl.core
        .add_bus("master", studio_core::scenegrid::model::BusConfig::new(1.0))
        .unwrap();
    ctrl.core
        .add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
            "click", 0.5, 1, 48_000,
        ))
        .unwrap();
    ctrl.core
        .add_sound(
            "click",
            studio_core::scenegrid::model::SoundConfig::leaf("master", "click"),
        )
        .unwrap();
    ctrl.core
        .add_bank(
            "core",
            studio_core::scenegrid::model::BankConfig::new(vec!["click".to_string()]),
        )
        .unwrap();
    ctrl.core
        .add_snapshot(
            "underwater",
            studio_core::scenegrid::model::SnapshotConfig::default(),
        )
        .unwrap();
    ctrl.core
        .add_event(
            "follow_up",
            studio_core::scenegrid::model::EventConfig::default(),
        )
        .unwrap();

    let mut evt = studio_core::scenegrid::model::EventConfig::default();
    evt.actions.push(
        studio_core::operations::EventAction::play("click")
            .with_delay(10.0)
            .with_probability(0.9)
            .with_tags(vec!["ui".to_string()]),
    );
    evt.actions.push(studio_core::operations::EventAction::stop(
        "click",
        Some(studio_core::operations::StopOptions {
            allow_tail: Some(true),
            fade_out: Some(250.0),
        }),
    ));
    evt.actions
        .push(studio_core::operations::EventAction::pause("click"));
    evt.actions
        .push(studio_core::operations::EventAction::resume("click"));
    evt.actions
        .push(studio_core::operations::EventAction::set_mixer_state(
            "underwater",
        ));
    evt.actions
        .push(studio_core::operations::EventAction::add_mixer_modifier(
            "underwater",
            "water_mod",
            Some(200.0),
        ));
    evt.actions
        .push(studio_core::operations::EventAction::add_mixer_modifier(
            "underwater",
            "water_default",
            None,
        ));
    evt.actions
        .push(studio_core::operations::EventAction::remove_mixer_modifier(
            "water_mod",
        ));
    evt.actions
        .push(studio_core::operations::EventAction::trigger_event(
            "follow_up",
        ));
    evt.actions
        .push(studio_core::operations::EventAction::load_bank("core"));
    evt.actions
        .push(studio_core::operations::EventAction::unload_bank("core"));
    evt.actions
        .push(studio_core::operations::EventAction::cancel_pending(
            vec!["intro".to_string(), "vo".to_string()],
            None,
        ));
    evt.actions
        .push(studio_core::operations::EventAction::cancel_pending(
            vec!["intro".to_string()],
            Some(true),
        ));
    evt.actions.push(
        studio_core::operations::EventAction::cancel_pending(
            vec!["intro".to_string()],
            Some(false),
        )
        .with_delay(25.0)
        .with_probability(0.5)
        .with_tags(vec!["cancel".to_string(), "cleanup".to_string()]),
    );
    ctrl.core.add_event("all_actions", evt).unwrap();

    ctrl.refresh_snapshot("Loaded all 11 event action types.", false);
    ctrl.has_unsaved_changes = false;

    ctrl.select_event("all_actions");
    assert!(!ctrl.has_unsaved_changes);

    // #0: play + metadata
    assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_PLAY_INDEX);
    assert_eq!(ctrl.event_form.target, "click");
    assert_eq!(ctrl.event_form.delay, "10");
    assert_eq!(ctrl.event_form.probability, "0.9");
    assert_eq!(ctrl.event_form.tags, "ui");

    // #1: stop clears metadata from #0 and populates allowTail/fadeOut
    ctrl.select_event_action(1);
    assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_STOP_INDEX);
    assert_eq!(ctrl.event_form.target, "click");
    assert!(ctrl.event_form.allow_tail);
    assert_eq!(ctrl.event_form.fade_out, "250");
    assert!(ctrl.event_form.delay.is_empty());
    assert!(ctrl.event_form.probability.is_empty());
    assert!(ctrl.event_form.tags.is_empty());

    // #2: pause clears stop options
    ctrl.select_event_action(2);
    assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_PAUSE_INDEX);
    assert_eq!(ctrl.event_form.target, "click");
    assert!(!ctrl.event_form.allow_tail);
    assert!(ctrl.event_form.fade_out.is_empty());

    // #3: resume
    ctrl.select_event_action(3);
    assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_RESUME_INDEX);
    assert_eq!(ctrl.event_form.target, "click");

    // #4: set_mixer_state populates snapshot_name and clears target
    ctrl.select_event_action(4);
    assert_eq!(
        ctrl.event_form.action_index,
        EVENT_ACTION_SET_MIXER_STATE_INDEX
    );
    assert_eq!(ctrl.event_form.snapshot_name, "underwater");
    assert!(ctrl.event_form.target.is_empty());

    // #5: add_mixer_modifier with priority
    ctrl.select_event_action(5);
    assert_eq!(
        ctrl.event_form.action_index,
        EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX
    );
    assert_eq!(ctrl.event_form.snapshot_name, "underwater");
    assert_eq!(ctrl.event_form.modifier_id, "water_mod");
    assert_eq!(ctrl.event_form.priority, "200");

    // #6: add_mixer_modifier without priority clears priority
    ctrl.select_event_action(6);
    assert_eq!(
        ctrl.event_form.action_index,
        EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX
    );
    assert_eq!(ctrl.event_form.modifier_id, "water_default");
    assert!(ctrl.event_form.priority.is_empty());

    // #7: remove_mixer_modifier clears snapshot_name
    ctrl.select_event_action(7);
    assert_eq!(
        ctrl.event_form.action_index,
        EVENT_ACTION_REMOVE_MIXER_MODIFIER_INDEX
    );
    assert_eq!(ctrl.event_form.modifier_id, "water_mod");
    assert!(ctrl.event_form.snapshot_name.is_empty());

    // #8: trigger_event clears modifier_id
    ctrl.select_event_action(8);
    assert_eq!(
        ctrl.event_form.action_index,
        EVENT_ACTION_TRIGGER_EVENT_INDEX
    );
    assert_eq!(ctrl.event_form.target, "follow_up");
    assert!(ctrl.event_form.modifier_id.is_empty());

    // #9: load_bank
    ctrl.select_event_action(9);
    assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_LOAD_BANK_INDEX);
    assert_eq!(ctrl.event_form.target, "core");

    // #10: unload_bank
    ctrl.select_event_action(10);
    assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_UNLOAD_BANK_INDEX);
    assert_eq!(ctrl.event_form.target, "core");

    // #11: cancel_pending (stopActiveVoices = None)
    ctrl.select_event_action(11);
    assert_eq!(
        ctrl.event_form.action_index,
        EVENT_ACTION_CANCEL_PENDING_INDEX
    );
    assert_eq!(ctrl.event_form.target_tags, "intro, vo");
    assert_eq!(
        ctrl.event_form.stop_active_voices_index,
        CANCEL_STOP_ACTIVE_UNSET_INDEX
    );
    assert!(ctrl.event_form.target.is_empty());

    // #12: cancel_pending (stopActiveVoices = Some(true))
    ctrl.select_event_action(12);
    assert_eq!(
        ctrl.event_form.stop_active_voices_index,
        CANCEL_STOP_ACTIVE_TRUE_INDEX
    );

    // #13: cancel_pending (stopActiveVoices = Some(false) + metadata)
    ctrl.select_event_action(13);
    assert_eq!(
        ctrl.event_form.stop_active_voices_index,
        CANCEL_STOP_ACTIVE_FALSE_INDEX
    );
    assert_eq!(ctrl.event_form.delay, "25");
    assert_eq!(ctrl.event_form.probability, "0.5");
    assert_eq!(ctrl.event_form.tags, "cancel, cleanup");

    // Clamping action type index does not mark dirty.
    ctrl.set_event_action_type_index(99);
    assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_PLAY_INDEX);
    assert!(!ctrl.has_unsaved_changes);

    // reset_event_form clears all draft fields cleanly.
    ctrl.select_event_action(13);
    ctrl.reset_event_form();
    assert!(ctrl.event_form.id.is_empty());
    assert!(ctrl.event_form.selected_event_id.is_empty());
    assert_eq!(ctrl.event_form.selected_action_index, None);
    assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_PLAY_INDEX);
    assert!(ctrl.event_form.target_tags.is_empty());
    assert_eq!(
        ctrl.event_form.stop_active_voices_index,
        CANCEL_STOP_ACTIVE_UNSET_INDEX
    );
    assert!(ctrl.event_form.delay.is_empty());
    assert!(ctrl.event_form.probability.is_empty());
    assert!(ctrl.event_form.tags.is_empty());

    // Removing the last action from an event clears action draft fields cleanly.
    ctrl.select_event("all_actions");
    while ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "all_actions")
        .is_some_and(|e| !e.actions.is_empty())
    {
        ctrl.remove_event_action(0);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    }
    assert_eq!(ctrl.event_form.selected_action_index, None);
    assert!(ctrl.event_form.target_tags.is_empty());
    assert!(ctrl.event_form.delay.is_empty());

    // Removing remaining events resets event_form cleanly.
    ctrl.remove_event("all_actions");
    ctrl.remove_event("follow_up");
    assert!(ctrl.snapshot.events.is_empty());
    assert!(ctrl.event_form.id.is_empty());
    assert!(ctrl.event_form.selected_event_id.is_empty());

    // new_project clears draft fields cleanly.
    ctrl.event_form.snapshot_name = "stale".to_string();
    ctrl.event_form.modifier_id = "stale_mod".to_string();
    ctrl.event_form.delay = "99".to_string();
    ctrl.event_form.tags = "a, b".to_string();
    ctrl.has_unsaved_changes = false;
    ctrl.new_project();
    assert!(ctrl.event_form.snapshot_name.is_empty());
    assert!(ctrl.event_form.modifier_id.is_empty());
    assert!(ctrl.event_form.delay.is_empty());
    assert!(ctrl.event_form.tags.is_empty());
}

#[test]
fn desktop_controller_event_m3_mixed_authoring_round_trip_and_three_mode_export() {
    let root = temp_dir("event-m3-authoring");
    let wav_path = root.join("raw/click.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

    let proj_path = root.join("event_m3.studio.json");
    let out_combined = root.join("out_combined");
    let out_split = root.join("out_split");
    let out_ts = root.join("out_ts");

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.sound_form = SoundFormState {
        id: "click".to_string(),
        bus_id: "master".to_string(),
        source_path: "raw/click.wav".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();
    ctrl.snapshot_form = SnapshotFormState {
        id: "ducked".to_string(),
        bus_id: "master".to_string(),
        gain: "0.4".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error);

    // Target event for trigger_event.
    ctrl.event_form = EventFormState {
        id: "follow_up".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "click".to_string(),
        ..EventFormState::default()
    };
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Mixed multi-action event exercising append across M3 actions + metadata.
    ctrl.reset_event_form();
    ctrl.event_form.id = "scene_cue".to_string();
    ctrl.event_form.action_index = EVENT_ACTION_LOAD_BANK_INDEX;
    ctrl.event_form.target = "core".to_string();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.event_form.action_index = EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX;
    ctrl.event_form.snapshot_name = "ducked".to_string();
    ctrl.event_form.modifier_id = "cue_layer".to_string();
    ctrl.event_form.priority = "150".to_string();
    ctrl.event_form.delay = "20".to_string();
    ctrl.event_form.probability = "0.85".to_string();
    ctrl.event_form.tags = "cue, mixer".to_string();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.event_form.action_index = EVENT_ACTION_PAUSE_INDEX;
    ctrl.event_form.target = "click".to_string();
    ctrl.event_form.delay.clear();
    ctrl.event_form.probability.clear();
    ctrl.event_form.tags.clear();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.event_form.action_index = EVENT_ACTION_CANCEL_PENDING_INDEX;
    ctrl.event_form.target_tags = "cue, temp".to_string();
    ctrl.event_form.stop_active_voices_index = CANCEL_STOP_ACTIVE_UNSET_INDEX;
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.event_form.action_index = EVENT_ACTION_TRIGGER_EVENT_INDEX;
    ctrl.event_form.target = "follow_up".to_string();
    ctrl.event_form.target_tags.clear();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Update #2 (pause -> resume) in place.
    ctrl.select_event_action(2);
    ctrl.event_form.action_index = EVENT_ACTION_RESUME_INDEX;
    ctrl.event_form.target = "click".to_string();
    ctrl.event_form.tags = "resumed".to_string();
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Reorder: move #2 up to #1, move #3 down to #4, remove #4 (was cancel_pending? Wait: track order).
    // Order before move: [0: load_bank, 1: add_mixer_modifier, 2: resume, 3: cancel_pending, 4: trigger_event]
    ctrl.move_event_action_up(2);
    assert!(!ctrl.status_is_error);
    // Now: [0: load_bank, 1: resume, 2: add_mixer_modifier, 3: cancel_pending, 4: trigger_event]
    ctrl.move_event_action_down(2);
    assert!(!ctrl.status_is_error);
    // Now: [0: load_bank, 1: resume, 2: cancel_pending, 3: add_mixer_modifier, 4: trigger_event]
    ctrl.remove_event_action(4); // remove trigger_event, then re-add remove_mixer_modifier cleanly
    assert!(!ctrl.status_is_error);

    ctrl.reset_event_form();
    ctrl.event_form.id = "scene_cue".to_string();
    ctrl.event_form.action_index = EVENT_ACTION_REMOVE_MIXER_MODIFIER_INDEX;
    ctrl.event_form.modifier_id = "cue_layer".to_string();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.event_form.action_index = EVENT_ACTION_TRIGGER_EVENT_INDEX;
    ctrl.event_form.target = "follow_up".to_string();
    ctrl.event_form.modifier_id.clear();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.save_project();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Reopen in a fresh DesktopController and verify exact round-trip.
    let mut reopened = DesktopController::new();
    assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    reopened.select_event("scene_cue");
    let actions = &reopened
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "scene_cue")
        .unwrap()
        .actions;
    assert_eq!(actions.len(), 6);
    assert_eq!(actions[0].action_type, "load_bank");
    assert_eq!(actions[1].action_type, "resume");
    assert_eq!(actions[1].tags, vec!["resumed".to_string()]);
    assert_eq!(actions[2].action_type, "cancel_pending");
    assert_eq!(
        actions[2].target_tags,
        vec!["cue".to_string(), "temp".to_string()]
    );
    assert_eq!(actions[2].stop_active_voices, None);
    assert_eq!(actions[3].action_type, "add_mixer_modifier");
    assert_eq!(actions[3].snapshot_name.as_deref(), Some("ducked"));
    assert_eq!(actions[3].modifier_id.as_deref(), Some("cue_layer"));
    assert_eq!(actions[3].priority, Some(150.0));
    assert_eq!(actions[3].delay, Some(20.0));
    assert_eq!(actions[3].probability, Some(0.85));
    assert_eq!(
        actions[3].tags,
        vec!["cue".to_string(), "mixer".to_string()]
    );
    assert_eq!(actions[4].action_type, "remove_mixer_modifier");
    assert_eq!(actions[5].action_type, "trigger_event");

    // Export across all 3 packaging modes; verify M3 action types, metadata, and omitted stopActiveVoices.
    for (mode_idx, out_dir, target_file) in [
        (0, &out_combined, "scenegrid.config.json"),
        (1, &out_split, "events.json"),
        (2, &out_ts, "Events.ts"),
    ] {
        reopened.packaging_mode_index = mode_idx;
        reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        reopened.export_package();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        let exported = fs::read_to_string(out_dir.join(target_file)).unwrap();
        assert!(exported.contains("\"load_bank\""));
        assert!(exported.contains("\"resume\""));
        assert!(exported.contains("\"cancel_pending\""));
        assert!(exported.contains("\"add_mixer_modifier\""));
        assert!(exported.contains("\"remove_mixer_modifier\""));
        assert!(exported.contains("\"trigger_event\""));
        assert!(exported.contains("\"snapshotName\": \"ducked\""));
        assert!(exported.contains("\"modifierId\": \"cue_layer\""));
        assert!(exported.contains("\"targetTags\""));
        assert!(exported.contains("\"delay\": 20.0"));
        assert!(exported.contains("\"probability\": 0.85"));
        assert!(!exported.contains("stopActiveVoices"));
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_rejects_malformed_event_m3_inputs_and_surfaces_live_diagnostics() {
    let root = temp_dir("event-m3-diags");
    let wav_path = root.join("raw/tone.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

    let proj_path = root.join("event_m3_diags.studio.json");
    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.sound_form = SoundFormState {
        id: "tone".to_string(),
        bus_id: "master".to_string(),
        source_path: "raw/tone.wav".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();
    ctrl.snapshot_form = SnapshotFormState {
        id: "quiet".to_string(),
        bus_id: "master".to_string(),
        gain: "0.5".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();

    ctrl.event_form = EventFormState {
        id: "evt_a".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "tone".to_string(),
        ..EventFormState::default()
    };
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error);
    ctrl.has_unsaved_changes = false;

    let before_events = ctrl.snapshot.events.clone();

    // Malformed numeric inputs, invalid indices, and malformed comma lists fail with zero mutation.
    let malformed_cases = [
        (
            EVENT_ACTION_PLAY_INDEX,
            "tone",
            "",
            "",
            "bad_delay",
            "",
            "",
            "",
            0,
        ),
        (
            EVENT_ACTION_PLAY_INDEX,
            "tone",
            "",
            "",
            "NaN",
            "",
            "",
            "",
            0,
        ),
        (
            EVENT_ACTION_PLAY_INDEX,
            "tone",
            "",
            "",
            "",
            "inf",
            "",
            "",
            0,
        ),
        (
            EVENT_ACTION_STOP_INDEX,
            "tone",
            "bad_fade",
            "",
            "",
            "",
            "",
            "",
            0,
        ),
        (
            EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX,
            "",
            "",
            "bad_prio",
            "",
            "",
            "",
            "",
            0,
        ),
        (EVENT_ACTION_PLAY_INDEX, "tone", "", "", "", "", ",", "", 0),
        (
            EVENT_ACTION_PLAY_INDEX,
            "tone",
            "",
            "",
            "",
            "",
            "ui,",
            "",
            0,
        ),
        (
            EVENT_ACTION_PLAY_INDEX,
            "tone",
            "",
            "",
            "",
            "",
            ",ui",
            "",
            0,
        ),
        (
            EVENT_ACTION_PLAY_INDEX,
            "tone",
            "",
            "",
            "",
            "",
            "ui, , sfx",
            "",
            0,
        ),
        (
            EVENT_ACTION_CANCEL_PENDING_INDEX,
            "",
            "",
            "",
            "",
            "",
            "",
            ",",
            0,
        ),
        (
            EVENT_ACTION_CANCEL_PENDING_INDEX,
            "",
            "",
            "",
            "",
            "",
            "",
            "a,",
            0,
        ),
        (
            EVENT_ACTION_CANCEL_PENDING_INDEX,
            "",
            "",
            "",
            "",
            "",
            "",
            ",a",
            0,
        ),
        (
            EVENT_ACTION_CANCEL_PENDING_INDEX,
            "",
            "",
            "",
            "",
            "",
            "",
            "a, , b",
            0,
        ),
        (
            EVENT_ACTION_CANCEL_PENDING_INDEX,
            "",
            "",
            "",
            "",
            "",
            "",
            "a",
            99,
        ),
        (99, "tone", "", "", "", "", "", "", 0),
    ];

    for (action_idx, target, fade_out, prio, delay, prob, tags, target_tags, stop_active_idx) in
        malformed_cases
    {
        ctrl.select_event("evt_a");
        ctrl.select_event_action(0);
        ctrl.event_form.action_index = action_idx;
        ctrl.event_form.target = target.to_string();
        ctrl.event_form.fade_out = fade_out.to_string();
        ctrl.event_form.snapshot_name = "quiet".to_string();
        ctrl.event_form.modifier_id = "mod_a".to_string();
        ctrl.event_form.priority = prio.to_string();
        ctrl.event_form.delay = delay.to_string();
        ctrl.event_form.probability = prob.to_string();
        ctrl.event_form.tags = tags.to_string();
        ctrl.event_form.target_tags = target_tags.to_string();
        ctrl.event_form.stop_active_voices_index = stop_active_idx;
        ctrl.save_event_action();
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.events, before_events);
    }

    // Hidden invalid inputs from inactive action types do not block saving an active action.
    ctrl.select_event("evt_a");
    ctrl.select_event_action(0);
    ctrl.event_form.action_index = EVENT_ACTION_SET_MIXER_STATE_INDEX;
    ctrl.event_form.snapshot_name = "quiet".to_string();
    ctrl.event_form.fade_out = "bad_fade".to_string();
    ctrl.event_form.priority = "bad_prio".to_string();
    ctrl.event_form.target_tags = "bad,".to_string();
    ctrl.event_form.stop_active_voices_index = 99;
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Live preflight diagnostics: unknown_snapshot_reference, unknown_bank_reference,
    // self_event_trigger, cyclic_event_trigger, invalid_event_action_option, and quirk warning.
    ctrl.reset_event_form();
    ctrl.event_form.id = "diag_evt".to_string();
    ctrl.event_form.action_index = EVENT_ACTION_SET_MIXER_STATE_INDEX;
    ctrl.event_form.snapshot_name = "missing_snap".to_string();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "unknown_snapshot_reference" && d.entity_id == "diag_evt")
    );

    ctrl.event_form.action_index = EVENT_ACTION_LOAD_BANK_INDEX;
    ctrl.event_form.target = "missing_bank".to_string();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "unknown_bank_reference" && d.entity_id == "diag_evt")
    );

    ctrl.event_form.action_index = EVENT_ACTION_TRIGGER_EVENT_INDEX;
    ctrl.event_form.target = "diag_evt".to_string();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "self_event_trigger" && d.entity_id == "diag_evt")
    );

    // Multi-hop cycle: evt_a -> evt_b -> evt_a surfaces cyclic_event_trigger.
    ctrl.reset_event_form();
    ctrl.event_form.id = "evt_a".to_string();
    ctrl.event_form.action_index = EVENT_ACTION_TRIGGER_EVENT_INDEX;
    ctrl.event_form.target = "evt_b".to_string();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error);

    ctrl.reset_event_form();
    ctrl.event_form.id = "evt_b".to_string();
    ctrl.event_form.action_index = EVENT_ACTION_TRIGGER_EVENT_INDEX;
    ctrl.event_form.target = "evt_a".to_string();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "cyclic_event_trigger")
    );

    // Invalid action options rejected cleanly by studio-core with InvalidEventActionOption.
    ctrl.reset_event_form();
    ctrl.event_form.id = "opt_err".to_string();
    ctrl.event_form.action_index = EVENT_ACTION_PLAY_INDEX;
    ctrl.event_form.target = "tone".to_string();
    ctrl.event_form.delay = "-5".to_string();
    ctrl.add_event_action();
    assert!(ctrl.status_is_error);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "invalid_event_action_option")
    );

    ctrl.event_form.delay.clear();
    ctrl.event_form.probability = "1.5".to_string();
    ctrl.add_event_action();
    assert!(ctrl.status_is_error);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "invalid_event_action_option")
    );

    // cancel_pending with stopActiveVoices = false emits cancel_pending_stop_active_voices_quirk warning;
    // stopActiveVoices = true does not emit it.
    ctrl.reset_event_form();
    ctrl.event_form.id = "cancel_evt".to_string();
    ctrl.event_form.action_index = EVENT_ACTION_CANCEL_PENDING_INDEX;
    ctrl.event_form.target_tags = "ui".to_string();
    ctrl.event_form.stop_active_voices_index = CANCEL_STOP_ACTIVE_FALSE_INDEX;
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.diagnostics.iter().any(|d| {
        d.severity == "warning"
            && d.code == "cancel_pending_stop_active_voices_quirk"
            && d.entity_id == "cancel_evt"
    }));

    ctrl.event_form.stop_active_voices_index = CANCEL_STOP_ACTIVE_TRUE_INDEX;
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error);
    assert!(
        !ctrl
            .diagnostics
            .iter()
            .any(|d| d.code == "cancel_pending_stop_active_voices_quirk")
    );

    let _ = fs::remove_dir_all(&root);
}
