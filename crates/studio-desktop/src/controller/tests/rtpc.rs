use super::helpers::*;
use super::*;
use std::fs;

#[test]
fn desktop_controller_m7_1b_rtpc_editing_condition_loading_and_navigation() {
    use studio_core::operations::{
        ConditionOperator, EventActionCondition, EventActionInput, RtpcParamUpsertInput,
    };

    let mut ctrl = DesktopController::new();
    ctrl.core
        .add_bus("master", studio_core::scenegrid::model::BusConfig::new(1.0))
        .unwrap();
    ctrl.core
        .add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
            "hit", 0.5, 1, 48_000,
        ))
        .unwrap();
    ctrl.core
        .add_sound(
            "hit",
            studio_core::scenegrid::model::SoundConfig::leaf("master", "hit"),
        )
        .unwrap();
    ctrl.core
        .add_bank(
            "core",
            studio_core::scenegrid::model::BankConfig::new(vec!["hit".to_string()]),
        )
        .unwrap();
    ctrl.core
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "intensity".to_string(),
            default_value: Some(0.5),
            attack: Some(10.0),
            release: Some(25.0),
        })
        .unwrap();
    // Also insert an invalid RTPC param to exercise EntityType::RtpcParam diagnostic navigation.
    ctrl.core
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "bad_param".to_string(),
            default_value: Some(0.0),
            attack: Some(-5.0),
            release: None,
        })
        .unwrap();

    ctrl.core
        .append_event_action(EventActionInput {
            event_id: "cond_single".to_string(),
            action_type: "play".to_string(),
            target: "hit".to_string(),
            condition: Some(EventActionCondition::new(
                "intensity",
                ConditionOperator::Gte,
                0.75,
                Some(0.05),
            )),
            ..EventActionInput::default()
        })
        .unwrap();

    ctrl.core
        .append_event_action(EventActionInput {
            event_id: "cond_multi".to_string(),
            action_type: "play".to_string(),
            target: "hit".to_string(),
            condition: Some(EventActionCondition::new(
                "intensity",
                ConditionOperator::Gt,
                0.2,
                None,
            )),
            ..EventActionInput::default()
        })
        .unwrap();
    ctrl.core
        .append_event_action(EventActionInput {
            event_id: "cond_multi".to_string(),
            action_type: "set_rtpc".to_string(),
            param: Some("intensity".to_string()),
            value: Some(0.9),
            condition: Some(EventActionCondition::new(
                "intensity",
                ConditionOperator::Lt,
                0.5,
                None,
            )),
            ..EventActionInput::default()
        })
        .unwrap();

    ctrl.refresh_snapshot("Ready.", false);

    // 1. Summary formatting for set_rtpc and condition (with & without hysteresis).
    let single_evt = ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "cond_single")
        .unwrap();
    assert_eq!(
        format_event_action_summary(&single_evt.actions[0]),
        "play(hit) [if intensity >= 0.75 (hyst=0.05)]"
    );
    let multi_evt = ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "cond_multi")
        .unwrap();
    assert_eq!(
        format_event_action_summary(&multi_evt.actions[0]),
        "play(hit) [if intensity > 0.2]"
    );
    assert_eq!(
        format_event_action_summary(&multi_evt.actions[1]),
        "set_rtpc(intensity = 0.9) [if intensity < 0.5]"
    );

    // 2. Indexed edit loads condition into form and preserves it when left enabled.
    ctrl.select_event("cond_multi");
    ctrl.select_event_action(0);
    assert!(ctrl.event_form.condition_enabled);
    assert_eq!(ctrl.event_form.condition_param, "intensity");
    assert_eq!(
        ctrl.event_form.condition_operator_index,
        CONDITION_OP_GT_INDEX
    );
    assert_eq!(ctrl.event_form.condition_value, "0.2");
    assert_eq!(ctrl.event_form.condition_hysteresis, "");
    ctrl.event_form.action_index = EVENT_ACTION_STOP_INDEX;
    ctrl.event_form.allow_tail = true;
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let multi_after = ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "cond_multi")
        .unwrap();
    assert_eq!(multi_after.actions[0].action_type, "stop");
    assert_eq!(
        multi_after.actions[0].condition,
        Some(EventActionCondition::new(
            "intensity",
            ConditionOperator::Gt,
            0.2,
            None
        ))
    );

    // 3. set_rtpc is now editable at index 11 with no deferred read-only notice.
    ctrl.select_event("cond_multi");
    ctrl.select_event_action(1);
    assert_eq!(ctrl.event_form.action_index, EVENT_ACTION_SET_RTPC_INDEX);
    assert_eq!(ctrl.event_form.rtpc_param, "intensity");
    assert_eq!(ctrl.event_form.rtpc_value, "0.9");
    assert!(ctrl.selected_deferred_event_action_notice().is_empty());
    ctrl.event_form.rtpc_value = "0.65".to_string();
    ctrl.event_form.condition_enabled = false;
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let multi_updated = ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "cond_multi")
        .unwrap();
    assert_eq!(multi_updated.actions[1].action_type, "set_rtpc");
    assert_eq!(multi_updated.actions[1].value, Some(0.65));
    assert_eq!(multi_updated.actions[1].condition, None);

    // 4. navigate_to_diagnostic jumps to TAB_RTPC, clears hiding filters, expands Explorer, and selects bad_param.
    ctrl.set_rtpc_filter("no-match");
    ctrl.set_explorer_filter("no-match");
    ctrl.set_explorer_section_expanded(TAB_RTPC, false);
    let rtpc_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_type == "rtpc_param" && d.entity_id == "bad_param")
        .unwrap();
    ctrl.select_tab(TAB_BUSES);
    ctrl.navigate_to_diagnostic(rtpc_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_RTPC);
    assert!(ctrl.explorer_rtpc_expanded);
    assert_eq!(ctrl.active_rtpc_id(), Some("bad_param"));
    assert_eq!(ctrl.rtpc_form.attack, "-5");
    assert!(ctrl.rtpc_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());
}

#[test]
fn desktop_controller_rtpc_param_lifecycle_rename_undo_redo_filter_and_navigation() {
    let mut ctrl = DesktopController::new();
    ctrl.core
        .add_bus("master", studio_core::scenegrid::model::BusConfig::new(1.0))
        .unwrap();
    ctrl.core
        .add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
            "step_wood",
            0.25,
            1,
            48_000,
        ))
        .unwrap();
    ctrl.core
        .add_sound(
            "step_wood",
            studio_core::scenegrid::model::SoundConfig::leaf("master", "step_wood"),
        )
        .unwrap();
    ctrl.core
        .add_bank(
            "core",
            studio_core::scenegrid::model::BankConfig::new(vec!["step_wood".to_string()]),
        )
        .unwrap();
    ctrl.refresh_snapshot("Seeded.", false);

    // 1. Start new RTPC param -> tab 7, unlocked (active_rtpc_id == None).
    ctrl.select_tab(TAB_BUSES);
    ctrl.start_new_entity(TAB_RTPC);
    assert_eq!(ctrl.active_tab, TAB_RTPC);
    assert_eq!(ctrl.active_rtpc_id(), None);
    assert!(ctrl.explorer_rtpc_expanded);

    // 2. Save new param -> locked, appears in available IDs, edit values.
    ctrl.rtpc_form = RtpcParamFormState {
        id: "surface_type".to_string(),
        default_value: "0.2".to_string(),
        attack: "15".to_string(),
        release: "40".to_string(),
    };
    ctrl.save_rtpc_param();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.active_rtpc_id(), Some("surface_type"));
    assert_eq!(
        ctrl.available_rtpc_param_ids(),
        vec!["surface_type".to_string()]
    );
    assert!(ctrl.has_unsaved_changes);

    ctrl.rtpc_form.attack = "25".to_string();
    ctrl.save_rtpc_param();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.snapshot.rtpc_params[0].attack, Some(25.0));

    // 3. Create references across Switch.switchGroup, set_rtpc, and action.condition.
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
    ctrl.sound_form.id = "footstep_sw".to_string();
    ctrl.sound_form.switch_group = "surface_type".to_string();
    ctrl.sound_form
        .switch_entries
        .insert("wood".to_string(), "step_wood".to_string());
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.active_sound_id(), Some("footstep_sw"));

    ctrl.start_new_event();
    ctrl.event_form.id = "evt_rtpc".to_string();
    ctrl.set_event_action_type_index(EVENT_ACTION_SET_RTPC_INDEX);
    ctrl.event_form.rtpc_param = "surface_type".to_string();
    ctrl.event_form.rtpc_value = "1.0".to_string();
    ctrl.event_form.condition_enabled = true;
    ctrl.event_form.condition_param = "surface_type".to_string();
    ctrl.event_form.condition_operator_index = CONDITION_OP_NE_INDEX;
    ctrl.event_form.condition_value = "1.0".to_string();
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // 4. Filter hides surface_type, rename clears hiding filter & refactors all 3 refs.
    ctrl.select_tab(TAB_RTPC);
    ctrl.select_rtpc_param("surface_type");
    ctrl.set_rtpc_filter("zzz_hidden");
    ctrl.set_explorer_filter("zzz_hidden");
    assert!(ctrl.filtered_rtpc_params().is_empty());
    assert!(ctrl.explorer_rtpc_params().is_empty());

    ctrl.rename_selected_rtpc("ground_surface");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(ctrl.status_banner.contains("updated 3 references"));
    assert_eq!(ctrl.active_rtpc_id(), Some("ground_surface"));
    assert!(ctrl.rtpc_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());
    assert_eq!(
        ctrl.available_rtpc_param_ids(),
        vec!["ground_surface".to_string()]
    );
    assert_eq!(ctrl.sound_form.switch_group, "ground_surface");
    assert_eq!(ctrl.event_form.rtpc_param, "ground_surface");
    assert_eq!(ctrl.event_form.condition_param, "ground_surface");

    // 5. 1-step Undo / Redo follows renamed ID in RTPC, Switch, and Event forms.
    ctrl.undo();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.active_rtpc_id(), Some("surface_type"));
    assert_eq!(ctrl.sound_form.switch_group, "surface_type");
    assert_eq!(ctrl.event_form.rtpc_param, "surface_type");
    assert_eq!(ctrl.event_form.condition_param, "surface_type");

    ctrl.redo();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.active_rtpc_id(), Some("ground_surface"));
    assert_eq!(ctrl.sound_form.switch_group, "ground_surface");
    assert_eq!(ctrl.event_form.rtpc_param, "ground_surface");
    assert_eq!(ctrl.event_form.condition_param, "ground_surface");

    // 6. Filtering matches by ID and summary; remove clears active selection cleanly.
    ctrl.set_rtpc_filter("ground");
    assert_eq!(ctrl.filtered_rtpc_params().len(), 1);
    ctrl.set_rtpc_filter("25ms");
    assert_eq!(ctrl.filtered_rtpc_params().len(), 1);
    ctrl.clear_rtpc_filter();

    ctrl.remove_rtpc_param("ground_surface");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.active_rtpc_id(), None);
    assert!(ctrl.available_rtpc_param_ids().is_empty());
    assert!(ctrl.rtpc_form.id.is_empty());

    // Adding another RTPC param activates unknown_rtpc_parameter checks for dangling refs.
    ctrl.rtpc_form = RtpcParamFormState {
        id: "other_param".to_string(),
        ..RtpcParamFormState::default()
    };
    ctrl.save_rtpc_param();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "unknown_rtpc_parameter")
    );
}

#[test]
fn desktop_controller_events_set_rtpc_conditions_round_trip_and_three_mode_export() {
    use studio_core::operations::ConditionOperator;

    let root = temp_dir("m7-1b-rtpc-export");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

    let proj_path = root.join("rtpc_demo.studio.json");
    let out_combined = root.join("out_combined");
    let out_split = root.join("out_split");
    let out_ts = root.join("out_ts");

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.sound_form = SoundFormState {
        id: "ping".to_string(),
        bus_id: "master".to_string(),
        source_path: "raw/ping.wav".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    ctrl.rtpc_form = RtpcParamFormState {
        id: "intensity".to_string(),
        default_value: "0.25".to_string(),
        attack: "10".to_string(),
        release: "50".to_string(),
    };
    ctrl.save_rtpc_param();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Exercise all 6 condition operators + optional hysteresis + set_rtpc (index 11).
    let ops = [
        (CONDITION_OP_EQ_INDEX, ConditionOperator::Eq, Some(0.05)),
        (CONDITION_OP_NE_INDEX, ConditionOperator::Ne, None),
        (CONDITION_OP_GT_INDEX, ConditionOperator::Gt, Some(0.01)),
        (CONDITION_OP_GTE_INDEX, ConditionOperator::Gte, None),
        (CONDITION_OP_LT_INDEX, ConditionOperator::Lt, Some(0.0)),
        (CONDITION_OP_LTE_INDEX, ConditionOperator::Lte, None),
    ];

    ctrl.start_new_event();
    ctrl.event_form.id = "all_ops".to_string();
    for (op_idx, _expected_op, hyst) in ops {
        ctrl.set_event_action_type_index(EVENT_ACTION_SET_RTPC_INDEX);
        ctrl.event_form.rtpc_param = "intensity".to_string();
        ctrl.event_form.rtpc_value = "0.75".to_string();
        ctrl.event_form.condition_enabled = true;
        ctrl.event_form.condition_param = "intensity".to_string();
        ctrl.event_form.condition_operator_index = op_idx;
        ctrl.event_form.condition_value = "0.5".to_string();
        ctrl.event_form.condition_hysteresis = hyst.map_or_default(|v| v.to_string());
        ctrl.add_event_action();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    }

    // Toggle condition off on action #0 -> persists condition: None.
    ctrl.select_event_action(0);
    assert!(ctrl.event_form.condition_enabled);
    ctrl.event_form.condition_enabled = false;
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let evt = ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "all_ops")
        .unwrap();
    assert_eq!(evt.actions.len(), 6);
    assert_eq!(evt.actions[0].condition, None);
    for (idx, (_op_idx, expected_op, hyst)) in ops.iter().enumerate().skip(1) {
        let cond = evt.actions[idx].condition.as_ref().unwrap();
        assert_eq!(cond.operator, *expected_op);
        assert_eq!(cond.hysteresis, *hyst);
    }

    // Save & reopen round-trip.
    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    let mut reopened = DesktopController::new();
    reopened.project_path_input = proj_path.to_string_lossy().into_owned();
    reopened.open_project();
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    assert_eq!(reopened.snapshot.rtpc_params.len(), 1);
    assert_eq!(reopened.snapshot.rtpc_params[0].id, "intensity");
    let reopened_evt = reopened
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "all_ops")
        .unwrap();
    assert_eq!(reopened_evt.actions.len(), 6);
    assert_eq!(reopened_evt.actions[0].condition, None);
    assert_eq!(reopened_evt.actions[1].action_type, "set_rtpc");
    assert_eq!(
        reopened_evt.actions[1].condition.as_ref().unwrap().operator,
        ConditionOperator::Ne
    );

    // 3-mode export (including TS Barrel with SceneGridRegistry augmentation).
    reopened.packaging_mode_index = 0;
    reopened.export_output_dir_input = out_combined.to_string_lossy().into_owned();
    reopened.export_package();
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    let combined_json = fs::read_to_string(out_combined.join("scenegrid.config.json")).unwrap();
    assert!(combined_json.contains("\"rtpcManifest\""));
    assert!(combined_json.contains("\"set_rtpc\""));

    reopened.packaging_mode_index = 1;
    reopened.export_output_dir_input = out_split.to_string_lossy().into_owned();
    reopened.export_package();
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    assert!(out_split.join("rtpc-manifest.json").is_file());

    reopened.packaging_mode_index = 2;
    reopened.emit_registry_augmentation = true;
    reopened.export_output_dir_input = out_ts.to_string_lossy().into_owned();
    reopened.export_package();
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    assert!(out_ts.join("RTPCManifest.ts").is_file());
    let ts_index = fs::read_to_string(out_ts.join("index.ts")).unwrap();
    assert!(ts_index.contains("GameParamIds"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_rtpc_and_condition_malformed_inputs_and_m8_guards() {
    let mut ctrl = DesktopController::new();
    ctrl.core
        .add_bus("master", studio_core::scenegrid::model::BusConfig::new(1.0))
        .unwrap();
    ctrl.core
        .add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
            "ping", 0.25, 1, 48_000,
        ))
        .unwrap();
    ctrl.core
        .add_sound(
            "ping",
            studio_core::scenegrid::model::SoundConfig::leaf("master", "ping"),
        )
        .unwrap();
    ctrl.core
        .add_bank(
            "core",
            studio_core::scenegrid::model::BankConfig::new(vec!["ping".to_string()]),
        )
        .unwrap();
    ctrl.refresh_snapshot("Ready.", false);

    // 1. Malformed/non-finite RTPC param numeric inputs rejected with zero mutation.
    for (def, atk, rel) in [
        ("abc", "", ""),
        ("NaN", "", ""),
        ("", "inf", ""),
        ("", "", "not_num"),
    ] {
        ctrl.rtpc_form = RtpcParamFormState {
            id: "bad_num".to_string(),
            default_value: def.to_string(),
            attack: atk.to_string(),
            release: rel.to_string(),
        };
        ctrl.save_rtpc_param();
        assert!(ctrl.status_is_error);
        assert!(ctrl.snapshot.rtpc_params.is_empty());
    }

    // 2. Valid negative attack/release surfaces live invalid_rtpc_param_config diagnostic.
    ctrl.rtpc_form = RtpcParamFormState {
        id: "neg_slew".to_string(),
        default_value: "0".to_string(),
        attack: "-1".to_string(),
        release: "0".to_string(),
    };
    ctrl.save_rtpc_param();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "invalid_rtpc_param_config" && d.entity_id == "neg_slew")
    );

    // 3. Malformed/non-finite set_rtpc.value, condition.value, condition.hysteresis rejected with zero mutation.
    let before_events = ctrl.snapshot.events.clone();
    ctrl.start_new_event();
    ctrl.event_form.id = "bad_evt".to_string();
    ctrl.set_event_action_type_index(EVENT_ACTION_SET_RTPC_INDEX);
    ctrl.event_form.rtpc_param = "neg_slew".to_string();
    for bad_val in ["", "xyz", "NaN", "inf"] {
        ctrl.event_form.rtpc_value = bad_val.to_string();
        ctrl.save_event_action();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.snapshot.events, before_events);
    }

    ctrl.event_form.rtpc_value = "0.5".to_string();
    ctrl.event_form.condition_enabled = true;
    ctrl.event_form.condition_param = "neg_slew".to_string();
    for (bad_val, bad_hyst) in [("abc", ""), ("inf", ""), ("0.5", "nan"), ("0.5", "oops")] {
        ctrl.event_form.condition_value = bad_val.to_string();
        ctrl.event_form.condition_hysteresis = bad_hyst.to_string();
        ctrl.save_event_action();
        assert!(ctrl.status_is_error);
        assert_eq!(ctrl.snapshot.events, before_events);
    }

    // 4. All 4 deferred M8 music actions stay guarded read-only without mutating.
    let root = temp_dir("m8-music-guards");
    let p = root.join("m8.studio.json");
    let raw_events = [
        "start_loop",
        "stop_loop",
        "music_transition",
        "play_stinger",
    ]
    .iter()
    .map(|music_action| {
        format!(
            "\"m8_{music_action}\": {{ \"actions\": [{{ \"type\": \"{music_action}\", \"target\": \"theme_a\" }}] }}"
        )
    })
    .collect::<Vec<_>>()
    .join(",\n    ");
    let doc = format!(
        r#"{{
  "metadata": {{
"studio_format_version": "1.0.0",
"target_console_version": "0.4.0",
"project_name": "m8-music-guards"
  }},
  "buses": {{ "master": {{ "gain": 1.0 }} }},
  "sounds": {{}},
  "banks": {{}},
  "snapshots": {{}},
  "events": {{
{raw_events}
  }},
  "assets": {{}},
  "export_settings": {{
"packaging_mode": "combined_json",
"asset_base_url": "assets",
"emit_bank_id": false,
"emit_cli_handoff": false
  }}
}}"#
    );
    fs::write(&p, doc).unwrap();

    let mut m8_ctrl = DesktopController::new();
    m8_ctrl.project_path_input = p.to_string_lossy().into_owned();
    m8_ctrl.open_project();
    assert!(!m8_ctrl.status_is_error, "{}", m8_ctrl.status_banner);
    let snap_before = m8_ctrl.snapshot.events.clone();
    for (music_action, expected_idx) in [
        ("start_loop", EVENT_ACTION_START_LOOP_INDEX),
        ("stop_loop", EVENT_ACTION_STOP_LOOP_INDEX),
        ("music_transition", EVENT_ACTION_MUSIC_TRANSITION_INDEX),
        ("play_stinger", EVENT_ACTION_PLAY_STINGER_INDEX),
    ] {
        let evt_id = format!("m8_{music_action}");
        m8_ctrl.select_event(&evt_id);
        m8_ctrl.select_event_action(0);
        assert!(
            m8_ctrl.selected_deferred_event_action_notice().is_empty(),
            "expected no deferred notice for {music_action}"
        );
        assert_eq!(m8_ctrl.event_form.action_index, expected_idx);
        assert_eq!(m8_ctrl.snapshot.events, snap_before);
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_preserves_inline_rtpc_bindings_on_bus_snapshot_and_sound_edits() {
    use studio_core::operations::{
        RtpcBinding, RtpcCurve, RtpcCurvePresetType, RtpcPoint2D, RtpcTargetProperty,
    };

    let mut ctrl = DesktopController::new();
    ctrl.core
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "energy".to_string(),
            default_value: Some(0.5),
            attack: Some(10.0),
            release: Some(20.0),
        })
        .unwrap();
    ctrl.core
        .upsert_bus_from_input(BusUpsertInput {
            id: "sfx".to_string(),
            gain: 1.0,
            send_target: None,
            send_gain: None,
            filter: None,
            sidechain: None,
        })
        .unwrap();
    ctrl.core
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "kick".to_string(),
            bus_id: "sfx".to_string(),
            asset_stem: Some("kick".to_string()),
            source_path: None,
            bank_id: Some("core".to_string()),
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
            has_panner: Some(true),
        })
        .unwrap();
    ctrl.core
        .upsert_container_sound_from_input(ContainerSoundUpsertInput {
            id: "kick_cnt".to_string(),
            bus_id: Some("sfx".to_string()),
            mode: ContainerMode::Random,
            sources: vec![ContainerSourceItem::SoundId("kick".to_string())],
            volume_range: None,
            pitch_range: None,
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            ducking: None,
            tail: None,
        })
        .unwrap();
    ctrl.core
        .upsert_switch_sound_from_input(SwitchSoundUpsertInput {
            id: "kick_sw".to_string(),
            bus_id: Some("sfx".to_string()),
            switch_group: "energy".to_string(),
            switches: BTreeMap::from([("0".to_string(), "kick".to_string())]),
            default_switch: None,
            hysteresis: None,
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            ducking: None,
            tail: None,
        })
        .unwrap();
    ctrl.core
        .upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: "combat".to_string(),
            bus_id: "sfx".to_string(),
            gain: 1.0,
        })
        .unwrap();

    let bus_binding = RtpcBinding::new(
        "energy",
        RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.25, 1.0),
    );
    let snap_binding = RtpcBinding::new(
        "energy",
        RtpcCurve::points(vec![
            RtpcPoint2D::new(0.0, 400.0),
            RtpcPoint2D::new(1.0, 2400.0),
        ]),
    );
    let sound_binding = RtpcBinding::new(
        "energy",
        RtpcCurve::preset(RtpcCurvePresetType::SCurve, 0.0, 1.0, -0.5, 0.5),
    );

    ctrl.core
        .upsert_bus_rtpc_binding("sfx", RtpcTargetProperty::Gain, bus_binding.clone())
        .unwrap();
    ctrl.core
        .upsert_snapshot_bus_rtpc_binding(
            "combat",
            "sfx",
            RtpcTargetProperty::FilterFrequency,
            snap_binding.clone(),
        )
        .unwrap();
    for sid in ["kick", "kick_cnt", "kick_sw"] {
        ctrl.core
            .upsert_sound_rtpc_binding(sid, RtpcTargetProperty::Pan, sound_binding.clone())
            .unwrap();
    }
    ctrl.refresh_snapshot("seeded", false);

    // Edit bus via DesktopController.
    ctrl.select_bus("sfx");
    ctrl.bus_form.gain = "0.9".to_string();
    ctrl.save_bus();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Edit snapshot gain and full override via DesktopController.
    ctrl.select_snapshot_bus_override("combat", "sfx");
    ctrl.snapshot_form.gain = "0.8".to_string();
    ctrl.save_snapshot_gain();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    ctrl.snapshot_form.gain = "1.0".to_string();
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Edit Leaf, Container, and Switch sounds via DesktopController.
    ctrl.select_sound("kick");
    ctrl.sound_form.pitch_var = "0.05".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.select_sound("kick_cnt");
    ctrl.sound_form.volume_var = "0.1".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.select_sound("kick_sw");
    ctrl.sound_form.switch_hysteresis = "0.05".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let proj = ctrl.core.project().unwrap();
    assert_eq!(
        proj.buses["sfx"].rtpc.get(&RtpcTargetProperty::Gain),
        Some(&bus_binding)
    );
    assert_eq!(
        proj.snapshots["combat"].buses["sfx"]
            .rtpc
            .get(&RtpcTargetProperty::FilterFrequency),
        Some(&snap_binding)
    );
    for sid in ["kick", "kick_cnt", "kick_sw"] {
        assert_eq!(
            proj.sounds[sid].rtpc.get(&RtpcTargetProperty::Pan),
            Some(&sound_binding),
            "sound '{sid}' lost inline rtpc binding"
        );
    }
}

#[test]
fn bus_rtpc_authoring_curve_preview_and_undo_redo() {
    let mut ctrl = DesktopController::new();
    // Unsaved new bus guard.
    ctrl.start_new_bus();
    let new_meta = ctrl.rtpc_section_meta(RtpcEditorContext::Bus);
    assert!(!new_meta.enabled);
    assert_eq!(
        new_meta.guard_message,
        "Save this bus first to attach RTPC bindings."
    );

    // Create master + reverb buses and declare RTPC param.
    ctrl.bus_form.id = "master".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.start_new_bus();
    ctrl.bus_form.id = "reverb".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.rtpc_form = RtpcParamFormState {
        id: "intensity".to_string(),
        default_value: "0.0".to_string(),
        attack: "10".to_string(),
        release: "20".to_string(),
    };
    ctrl.save_rtpc_param();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Select master and author Preset s-curve with smoothing.
    ctrl.select_bus("master");
    let meta = ctrl.rtpc_section_meta(RtpcEditorContext::Bus);
    assert!(meta.enabled);
    assert!(!meta.editing_existing);
    assert_eq!(meta.binding_count, 0);

    ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Gain);
    ctrl.pick_rtpc_game_param(RtpcEditorContext::Bus, "intensity");
    ctrl.set_rtpc_preset_type(RtpcEditorContext::Bus, RTPC_PRESET_SCURVE_INDEX);
    ctrl.bus_rtpc_draft.preset_min_x = "0".to_string();
    ctrl.bus_rtpc_draft.preset_max_x = "100".to_string();
    ctrl.bus_rtpc_draft.preset_min_y = "0.2".to_string();
    ctrl.bus_rtpc_draft.preset_max_y = "1".to_string();
    ctrl.bus_rtpc_draft.smoothing = "25".to_string();

    // Normal preview + hover probe must NOT dirty project or push undo.
    let rev_before_probe = ctrl.history_state().current_revision;
    let depth_before_probe = ctrl.history_state().undo_depth;
    ctrl.update_rtpc_probe(RtpcEditorContext::Bus, 0.5);
    let probe_preview = ctrl.rtpc_curve_preview(RtpcEditorContext::Bus);
    assert!(probe_preview.valid);
    assert!(probe_preview.svg_commands.starts_with("M "));
    assert!(!probe_preview.svg_commands.contains("NaN"));
    assert!(probe_preview.probe_active);
    let expected_mid = evaluate_rtpc_curve(
        &RtpcCurve::preset(RtpcCurvePresetType::SCurve, 0.0, 100.0, 0.2, 1.0),
        50.0,
    )
    .unwrap();
    assert_eq!(
        probe_preview.probe_label,
        format!("x=50 -> y={}", format_rtpc_number(expected_mid))
    );
    assert_eq!(ctrl.history_state().current_revision, rev_before_probe);
    assert_eq!(ctrl.history_state().undo_depth, depth_before_probe);
    ctrl.clear_rtpc_probe(RtpcEditorContext::Bus);
    assert!(!ctrl.rtpc_curve_preview(RtpcEditorContext::Bus).probe_active);

    // Save Preset binding (1 atomic undo step).
    ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.history_state().undo_depth, depth_before_probe + 1);
    let rows = ctrl.rtpc_binding_rows(RtpcEditorContext::Bus);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].target_key, "gain");
    assert_eq!(rows[0].curve_summary, "s-curve [0..100] -> [0.2..1]");
    assert_eq!(rows[0].smoothing_label, "25 ms");
    assert!(
        ctrl.rtpc_section_meta(RtpcEditorContext::Bus)
            .editing_existing
    );

    // Inverted curve (minY > maxY) and flat curve (minY == maxY -> centered at y=50.00).
    let mut inverted = ctrl.bus_rtpc_draft.clone();
    inverted.preset_min_y = "1".to_string();
    inverted.preset_max_y = "0".to_string();
    let inv_preview = compute_rtpc_curve_preview(&inverted);
    assert!(inv_preview.valid);
    assert!(inv_preview.svg_commands.starts_with("M 4.00 4.00"));
    assert!(!inv_preview.svg_commands.contains("NaN"));

    let mut flat = ctrl.bus_rtpc_draft.clone();
    flat.preset_min_y = "0.5".to_string();
    flat.preset_max_y = "0.5".to_string();
    let flat_preview = compute_rtpc_curve_preview(&flat);
    assert!(flat_preview.valid);
    assert!(flat_preview.svg_commands.starts_with("M 4.00 50.00"));
    assert!(flat_preview.svg_commands.contains("L 96.00 50.00"));

    // Invalid curve (minX >= maxX).
    let mut bad_preset = ctrl.bus_rtpc_draft.clone();
    bad_preset.preset_min_x = "10".to_string();
    bad_preset.preset_max_x = "5".to_string();
    let bad_preview = compute_rtpc_curve_preview(&bad_preset);
    assert!(!bad_preview.valid);
    assert!(bad_preview.svg_commands.is_empty());
    assert!(!bad_preview.error_message.is_empty());

    // Switch Preset -> Points: seeds 5 points via evaluate_rtpc_curve.
    ctrl.set_rtpc_curve_mode(RtpcEditorContext::Bus, RTPC_CURVE_MODE_POINTS);
    assert_eq!(ctrl.bus_rtpc_draft.points.len(), 5);
    assert_eq!(ctrl.bus_rtpc_draft.points[0].x, "0");
    assert_eq!(ctrl.bus_rtpc_draft.points[2].x, "50");
    assert_eq!(
        ctrl.bus_rtpc_draft.points[2].y,
        format_rtpc_number(expected_mid)
    );
    assert_eq!(ctrl.bus_rtpc_draft.points[4].x, "100");

    // Non-increasing points -> invalid preview.
    ctrl.edit_rtpc_point_x(RtpcEditorContext::Bus, 2, "20".to_string());
    let bad_pts_preview = ctrl.rtpc_curve_preview(RtpcEditorContext::Bus);
    assert!(!bad_pts_preview.valid);
    assert!(bad_pts_preview.svg_commands.is_empty());

    // Restore valid strictly increasing X, add & remove point, enforce min 2 points.
    ctrl.edit_rtpc_point_x(RtpcEditorContext::Bus, 2, "50".to_string());
    ctrl.add_rtpc_point(RtpcEditorContext::Bus);
    assert_eq!(ctrl.bus_rtpc_draft.points.len(), 6);
    assert_eq!(ctrl.bus_rtpc_draft.points[5].x, "125");
    ctrl.remove_rtpc_point(RtpcEditorContext::Bus, 5);
    assert_eq!(ctrl.bus_rtpc_draft.points.len(), 5);
    ctrl.remove_rtpc_point(RtpcEditorContext::Bus, 4);
    ctrl.remove_rtpc_point(RtpcEditorContext::Bus, 3);
    ctrl.remove_rtpc_point(RtpcEditorContext::Bus, 2);
    assert_eq!(ctrl.bus_rtpc_draft.points.len(), 2);
    ctrl.remove_rtpc_point(RtpcEditorContext::Bus, 0);
    assert_eq!(ctrl.bus_rtpc_draft.points.len(), 2);
    assert!(ctrl.status_is_error);

    // Save Points binding onto sendLevel with sendTargetBus.
    ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::SendLevel);
    assert!(
        ctrl.rtpc_section_meta(RtpcEditorContext::Bus)
            .target_quirk_hint
            .contains("sendTargetBus")
    );
    ctrl.pick_rtpc_game_param(RtpcEditorContext::Bus, "intensity");
    ctrl.pick_rtpc_send_target(RtpcEditorContext::Bus, "reverb");
    ctrl.set_rtpc_curve_mode(RtpcEditorContext::Bus, RTPC_CURVE_MODE_POINTS);
    ctrl.edit_rtpc_point_y(RtpcEditorContext::Bus, 0, "0.1".to_string());
    ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let rows = ctrl.rtpc_binding_rows(RtpcEditorContext::Bus);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].target_key, "gain");
    assert_eq!(rows[1].target_key, "sendLevel");
    assert_eq!(rows[1].send_target_bus, "reverb");

    // Remove sendLevel binding -> Undo -> Redo.
    ctrl.remove_rtpc_binding(RtpcEditorContext::Bus, RtpcTargetProperty::SendLevel);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.rtpc_binding_rows(RtpcEditorContext::Bus).len(), 1);

    ctrl.undo();
    assert_eq!(ctrl.rtpc_binding_rows(RtpcEditorContext::Bus).len(), 2);
    ctrl.redo();
    assert_eq!(ctrl.rtpc_binding_rows(RtpcEditorContext::Bus).len(), 1);

    // Undo the gain upsert as well -> back to 0 bindings.
    ctrl.undo(); // undo remove sendLevel -> 2
    ctrl.undo(); // undo save sendLevel -> 1
    ctrl.undo(); // undo save gain -> 0
    assert_eq!(ctrl.rtpc_binding_rows(RtpcEditorContext::Bus).len(), 0);
    ctrl.redo();
    assert_eq!(ctrl.rtpc_binding_rows(RtpcEditorContext::Bus).len(), 1);
}

#[test]
fn snapshot_bus_override_rtpc_mixer_badges_and_multiplicative_veto_jump() {
    let mut ctrl = DesktopController::new();
    ctrl.bus_form.id = "sfx".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();
    ctrl.rtpc_form = RtpcParamFormState {
        id: "tension".to_string(),
        default_value: "0".to_string(),
        attack: String::new(),
        release: String::new(),
    };
    ctrl.save_rtpc_param();

    // Guard: unsaved snapshot.
    ctrl.start_new_snapshot();
    assert!(
        !ctrl
            .rtpc_section_meta(RtpcEditorContext::SnapshotBus)
            .enabled
    );
    assert_eq!(
        ctrl.rtpc_section_meta(RtpcEditorContext::SnapshotBus)
            .guard_message,
        "Save this snapshot first to attach RTPC bindings."
    );

    // Add base bus RTPC gain binding.
    ctrl.select_bus("sfx");
    ctrl.pick_rtpc_game_param(RtpcEditorContext::Bus, "tension");
    ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let base_channels = ctrl.mixer_channels();
    let sfx_base = base_channels.iter().find(|c| c.bus_id == "sfx").unwrap();
    assert_eq!(sfx_base.rtpc_badge, "RTPC");

    // Save snapshot bus override with gain 0.5 (triggers MultiplicativeVetoesRule warning).
    ctrl.start_new_snapshot();
    ctrl.snapshot_form.id = "combat".to_string();
    ctrl.snapshot_form.bus_id = "sfx".to_string();
    ctrl.snapshot_form.gain = "0.5".to_string();
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let snap_meta = ctrl.rtpc_section_meta(RtpcEditorContext::SnapshotBus);
    assert!(snap_meta.enabled);
    assert!(snap_meta.context_note.contains("duration <= 0"));
    assert!(!snap_meta.context_note_is_warning);

    // Author Snapshot Bus Override RTPC binding.
    ctrl.pick_rtpc_game_param(RtpcEditorContext::SnapshotBus, "tension");
    ctrl.snapshot_rtpc_draft.preset_min_y = "0.3".to_string();
    ctrl.save_rtpc_binding(RtpcEditorContext::SnapshotBus);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Visual Mixer preview badge flips to RTPC OVR.
    ctrl.set_mixer_preview_snapshot("combat");
    let ovr_channels = ctrl.mixer_channels();
    let sfx_ovr = ovr_channels.iter().find(|c| c.bus_id == "sfx").unwrap();
    assert_eq!(sfx_ovr.rtpc_badge, "RTPC OVR");

    // Guard when picking a bus with no override yet inside existing snapshot.
    ctrl.bus_form.id = "music".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();
    ctrl.pick_snapshot_bus_id("music");
    let missing_ov_meta = ctrl.rtpc_section_meta(RtpcEditorContext::SnapshotBus);
    assert!(!missing_ov_meta.enabled);
    assert_eq!(
        missing_ov_meta.guard_message,
        "Save this bus override first to attach RTPC bindings."
    );

    // Diagnostic jump on MultiplicativeVetoesRule warning returns to combat/sfx.
    let veto_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.code == "rtpc_multiplicative_veto")
        .expect("expected rtpc_multiplicative_veto warning");
    ctrl.active_tab = TAB_BUSES;
    ctrl.navigate_to_diagnostic(veto_idx);
    assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
    assert_eq!(ctrl.active_snapshot_id(), Some("combat"));
    assert_eq!(ctrl.snapshot_form.bus_id, "sfx");
    assert!(
        ctrl.rtpc_section_meta(RtpcEditorContext::SnapshotBus)
            .enabled
    );
}

#[test]
fn sound_rtpc_authoring_across_all_kinds_and_guards() {
    let mut ctrl = DesktopController::new();
    ctrl.bus_form.id = "master".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();
    ctrl.bank_form.id = "core".to_string();
    ctrl.save_bank();

    // Unsaved + New Sound guard.
    ctrl.start_new_sound();
    assert!(!ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
    assert_eq!(
        ctrl.rtpc_section_meta(RtpcEditorContext::Sound)
            .guard_message,
        "Save this sound first to attach RTPC bindings."
    );

    // Unsaved Layered sound shows unsupported message.
    ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
    assert!(!ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
    assert_eq!(
        ctrl.rtpc_section_meta(RtpcEditorContext::Sound)
            .guard_message,
        "Layered sounds do not support inline RTPC bindings."
    );

    // Leaf sound works with free-text fallback when rtpcManifest is empty.
    ctrl.set_sound_kind_index(SOUND_KIND_LEAF_INDEX);
    ctrl.sound_form.id = "hit".to_string();
    ctrl.sound_form.bus_id = "master".to_string();
    ctrl.sound_form.bank_id = "core".to_string();
    ctrl.sound_form.source_path = "hit.wav".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
    assert!(ctrl.available_rtpc_param_ids().is_empty());
    ctrl.sound_rtpc_draft.game_param = "adhoc_speed".to_string();
    ctrl.save_rtpc_binding(RtpcEditorContext::Sound);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(
        ctrl.rtpc_binding_rows(RtpcEditorContext::Sound)[0].game_param,
        "adhoc_speed"
    );

    // Populating rtpcManifest switches picker to list declared params + marks undeclared missing.
    ctrl.rtpc_form = RtpcParamFormState {
        id: "surface".to_string(),
        default_value: "0".to_string(),
        attack: String::new(),
        release: String::new(),
    };
    ctrl.save_rtpc_param();
    let picker = ctrl.rtpc_game_param_picker(RtpcEditorContext::Sound);
    assert!(picker.is_missing);
    assert_eq!(picker.options[0], "(missing) adhoc_speed");

    // Container & Switch enabled; Layered blocked; Scatterer enabled with warning note.
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
    ctrl.sound_form.id = "hit_cnt".to_string();
    ctrl.sound_form.container_sources = vec![ContainerSourceItem::SoundId("hit".to_string())];
    ctrl.save_sound();
    assert!(ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
    ctrl.pick_rtpc_game_param(RtpcEditorContext::Sound, "surface");
    ctrl.save_rtpc_binding(RtpcEditorContext::Sound);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
    ctrl.sound_form.id = "hit_sw".to_string();
    ctrl.sound_form.switch_group = "surface".to_string();
    ctrl.sound_form
        .switch_entries
        .insert("stone".to_string(), "hit".to_string());
    ctrl.save_sound();
    assert!(ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
    ctrl.pick_rtpc_game_param(RtpcEditorContext::Sound, "surface");
    ctrl.save_rtpc_binding(RtpcEditorContext::Sound);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
    ctrl.sound_form.id = "hit_sct".to_string();
    ctrl.sound_form.scatterer_sources = vec![ContainerSourceItem::SoundId("hit".to_string())];
    ctrl.save_sound();
    let sct_meta = ctrl.rtpc_section_meta(RtpcEditorContext::Sound);
    assert!(sct_meta.enabled);
    assert!(sct_meta.context_note_is_warning);
    assert!(sct_meta.context_note.contains("ignored at runtime"));
    ctrl.pick_rtpc_game_param(RtpcEditorContext::Sound, "surface");
    ctrl.save_rtpc_binding(RtpcEditorContext::Sound);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
    ctrl.sound_form.id = "hit_lyr".to_string();
    ctrl.sound_form.bus_id = "master".to_string();
    ctrl.sound_form.bank_id = "core".to_string();
    ctrl.sound_form.layered_layers = vec![LayerConfig {
        src: "hit".to_string(),
        delay: 0.0,
        volume: 1.0,
        rate: 1.0,
    }];
    ctrl.save_sound();
    let lyr_meta = ctrl.rtpc_section_meta(RtpcEditorContext::Sound);
    assert!(!lyr_meta.enabled);
    assert_eq!(
        lyr_meta.guard_message,
        "Layered sounds do not support inline RTPC bindings."
    );

    // SmartLoop inline RTPC guard active both for unsaved new draft and saved SmartLoop.
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SMART_LOOP_INDEX);
    let new_sl_meta = ctrl.rtpc_section_meta(RtpcEditorContext::Sound);
    assert!(!new_sl_meta.enabled);
    assert_eq!(
        new_sl_meta.guard_message,
        "SmartLoop sounds do not support inline RTPC bindings — use SmartLoop Magnets instead."
    );

    let mut smart_loop = studio_core::scenegrid::model::SoundConfig::leaf("master", "loop_sl");
    smart_loop.kind = SoundKind::SmartLoop;
    ctrl.core.add_sound("loop_sl", smart_loop).unwrap();
    ctrl.refresh_snapshot("loaded", false);
    ctrl.select_sound("loop_sl");
    let sl_meta = ctrl.rtpc_section_meta(RtpcEditorContext::Sound);
    assert!(!sl_meta.enabled);
    assert_eq!(
        sl_meta.guard_message,
        "SmartLoop sounds do not support inline RTPC bindings — use SmartLoop Magnets instead."
    );
}

#[test]
fn rtpc_safe_rename_and_diagnostic_jump_synchronization() {
    let mut ctrl = DesktopController::new();
    ctrl.bus_form.id = "sfx".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();
    ctrl.start_new_bus();
    ctrl.bus_form.id = "reverb".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();
    ctrl.bank_form.id = "core".to_string();
    ctrl.save_bank();
    ctrl.rtpc_form = RtpcParamFormState {
        id: "speed".to_string(),
        default_value: "0".to_string(),
        attack: String::new(),
        release: String::new(),
    };
    ctrl.save_rtpc_param();

    // Bind bus rtpc.sendLevel -> reverb (quirk warning since no static send) + bus rtpc.pan (no-op warning).
    ctrl.select_bus("sfx");
    ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::SendLevel);
    ctrl.pick_rtpc_game_param(RtpcEditorContext::Bus, "speed");
    ctrl.pick_rtpc_send_target(RtpcEditorContext::Bus, "reverb");
    ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
    ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Pan);
    ctrl.pick_rtpc_game_param(RtpcEditorContext::Bus, "speed");
    ctrl.save_rtpc_binding(RtpcEditorContext::Bus);

    // Bind snapshot bus override rtpc.pitch (no-op warning).
    ctrl.start_new_snapshot();
    ctrl.snapshot_form.id = "menu".to_string();
    ctrl.snapshot_form.bus_id = "sfx".to_string();
    ctrl.snapshot_form.gain = "1.0".to_string();
    ctrl.save_snapshot_bus_override();
    ctrl.select_rtpc_target(RtpcEditorContext::SnapshotBus, RtpcTargetProperty::Pitch);
    ctrl.pick_rtpc_game_param(RtpcEditorContext::SnapshotBus, "speed");
    ctrl.save_rtpc_binding(RtpcEditorContext::SnapshotBus);

    // Bind leaf sound rtpc.filterFrequency (unsupported quirk warning).
    ctrl.start_new_sound();
    ctrl.sound_form.id = "engine".to_string();
    ctrl.sound_form.bus_id = "sfx".to_string();
    ctrl.sound_form.bank_id = "core".to_string();
    ctrl.sound_form.source_path = "engine.wav".to_string();
    ctrl.save_sound();
    ctrl.select_rtpc_target(
        RtpcEditorContext::Sound,
        RtpcTargetProperty::FilterFrequency,
    );
    ctrl.pick_rtpc_game_param(RtpcEditorContext::Sound, "speed");
    ctrl.save_rtpc_binding(RtpcEditorContext::Sound);

    // Rename RTPC param 'speed' -> 'velocity': all 3 editors stay in sync.
    ctrl.select_rtpc_param("speed");
    ctrl.rename_selected_rtpc("velocity");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.bus_rtpc_draft.game_param, "velocity");
    assert_eq!(ctrl.snapshot_rtpc_draft.game_param, "velocity");
    assert_eq!(ctrl.sound_rtpc_draft.game_param, "velocity");

    // Rename bus 'reverb' -> 'hall': bus sendLevel draft updates seamlessly.
    ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::SendLevel);
    ctrl.select_bus("reverb");
    ctrl.rename_selected_bus("hall");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    ctrl.select_bus("sfx");
    ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::SendLevel);
    assert_eq!(ctrl.bus_rtpc_draft.send_target_bus, "hall");

    // Jump to bus .rtpc.pan diagnostic.
    let bus_pan_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| {
            d.entity_type == "bus" && d.entity_id == "sfx" && d.field_path.ends_with(".rtpc.pan")
        })
        .expect("expected bus pan quirk diagnostic");
    ctrl.mixer_subview_mode = MIXER_SUBVIEW_CONSOLE;
    ctrl.active_tab = TAB_EXPORT;
    ctrl.navigate_to_diagnostic(bus_pan_idx);
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);
    assert_eq!(ctrl.active_bus_id(), Some("sfx"));
    assert_eq!(
        rtpc_target_from_index(ctrl.bus_rtpc_draft.target_index),
        Some(RtpcTargetProperty::Pan)
    );

    // Jump to snapshot .rtpc.pitch diagnostic.
    let snap_pitch_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| {
            d.entity_type == "snapshot"
                && d.entity_id == "menu"
                && d.field_path.ends_with(".rtpc.pitch")
        })
        .expect("expected snapshot pitch quirk diagnostic");
    ctrl.navigate_to_diagnostic(snap_pitch_idx);
    assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
    assert_eq!(ctrl.active_snapshot_id(), Some("menu"));
    assert_eq!(ctrl.snapshot_form.bus_id, "sfx");
    assert_eq!(
        rtpc_target_from_index(ctrl.snapshot_rtpc_draft.target_index),
        Some(RtpcTargetProperty::Pitch)
    );

    // Jump to sound .rtpc.filterFrequency diagnostic.
    let sound_ff_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| {
            d.entity_type == "sound"
                && d.entity_id == "engine"
                && d.field_path.ends_with(".rtpc.filterFrequency")
        })
        .expect("expected sound filterFrequency quirk diagnostic");
    ctrl.navigate_to_diagnostic(sound_ff_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.active_sound_id(), Some("engine"));
    assert_eq!(
        rtpc_target_from_index(ctrl.sound_rtpc_draft.target_index),
        Some(RtpcTargetProperty::FilterFrequency)
    );
}

#[test]
fn rtpc_curve_rgba_rendering_antialiasing_and_exact_marker_alignment() {
    let pixel_at = |buf: &RtpcCurveImageBuffer, x: usize, y: usize| -> [u8; 4] {
        let idx = (y * buf.width as usize + x) * 4;
        [
            buf.rgba[idx],
            buf.rgba[idx + 1],
            buf.rgba[idx + 2],
            buf.rgba[idx + 3],
        ]
    };

    // 1. Preset S-curve (normal 0..100 -> 0.2..1.0): non-empty, smooth AA pixels, exact endpoints
    let mut draft = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
    draft.preset_type_index = RTPC_PRESET_SCURVE_INDEX;
    draft.preset_min_x = "0".to_string();
    draft.preset_max_x = "100".to_string();
    draft.preset_min_y = "0.2".to_string();
    draft.preset_max_y = "1.0".to_string();
    let preview = compute_rtpc_curve_preview(&draft);
    assert!(preview.valid);
    let buf = preview.image.as_ref().expect("expected RGBA curve buffer");
    assert_eq!(buf.rgba.len(), buf.width as usize * buf.height as usize * 4);
    assert_eq!(preview.markers.len(), 2);

    let has_aa_accent_pixel = buf.rgba.as_chunks::<4>().0.iter().any(|px| {
        px[0] > RTPC_COLOR_BG_INPUT[0] + 20
            && px[0] < RTPC_COLOR_ACCENT[0] - 20
            && px[1] > RTPC_COLOR_BG_INPUT[1] + 5
            && px[1] < RTPC_COLOR_ACCENT[1]
    });
    assert!(
        has_aa_accent_pixel,
        "expected anti-aliased intermediate pixels between bg-input and accent"
    );

    for mk in &preview.markers {
        assert!(!mk.is_control_point);
        assert!((f64::from(mk.x_pct) - mk.px / f64::from(buf.width)).abs() < 1e-5);
        assert!((f64::from(mk.y_pct) - mk.py / f64::from(buf.height)).abs() < 1e-5);
    }
    assert!(preview.markers[0].py > preview.markers[1].py);

    // 2. Inverted preset (minY > maxY): left endpoint at top, right endpoint at bottom
    draft.preset_min_y = "1".to_string();
    draft.preset_max_y = "0".to_string();
    let inv = compute_rtpc_curve_preview(&draft);
    assert!(inv.valid);
    assert!(inv.image.is_some());
    assert!(inv.markers[0].y_pct < 0.2);
    assert!(inv.markers[1].y_pct > 0.8);

    // 3. Flat preset (minY == maxY): centered vertically at height / 2
    draft.preset_min_y = "0.5".to_string();
    draft.preset_max_y = "0.5".to_string();
    let flat = compute_rtpc_curve_preview(&draft);
    assert!(flat.valid);
    let flat_buf = flat.image.as_ref().expect("expected flat curve buffer");
    let mid_y = f64::from(flat_buf.height) * 0.5;
    for mk in &flat.markers {
        assert!((mk.py - mid_y).abs() < 1e-6);
    }
    let mid_x = (flat_buf.width / 2) as usize;
    let mid_row_hi = (flat_buf.height / 2) as usize;
    let mid_row_lo = mid_row_hi - 1;
    let mid_px = pixel_at(flat_buf, mid_x, mid_row_hi);
    let mid_px_above = pixel_at(flat_buf, mid_x, mid_row_lo);
    // Line sits symmetrically at y = height * 0.5 (distance 0.5px from both adjacent pixel centers).
    for ch in 0..3 {
        assert!(
            mid_px[ch].abs_diff(RTPC_COLOR_ACCENT[ch]) <= 4,
            "expected smoothstep-AA accent at flat center: got {:?}, expected ~{:?}",
            [mid_px[0], mid_px[1], mid_px[2]],
            RTPC_COLOR_ACCENT
        );
        assert!(
            mid_px[ch].abs_diff(mid_px_above[ch]) <= 1,
            "flat center stroke should be vertically symmetric: below={:?} above={:?}",
            [mid_px[0], mid_px[1], mid_px[2]],
            [mid_px_above[0], mid_px_above[1], mid_px_above[2]],
        );
    }

    // 4. Points mode (4 points) + active hover probe at u = 0.5
    let mut pts_draft = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
    pts_draft.curve_mode_index = RTPC_CURVE_MODE_POINTS;
    pts_draft.points = vec![
        RtpcPointDraft {
            x: "0".to_string(),
            y: "0".to_string(),
        },
        RtpcPointDraft {
            x: "25".to_string(),
            y: "0.8".to_string(),
        },
        RtpcPointDraft {
            x: "60".to_string(),
            y: "0.2".to_string(),
        },
        RtpcPointDraft {
            x: "100".to_string(),
            y: "1".to_string(),
        },
    ];
    pts_draft.points_are_unedited_default = false;
    pts_draft.probe_u = Some(0.5);
    let pts_preview = compute_rtpc_curve_preview(&pts_draft);
    assert!(pts_preview.valid);
    assert!(pts_preview.probe_active);
    let pts_buf = pts_preview
        .image
        .as_ref()
        .expect("expected points curve buffer");
    assert_eq!(pts_preview.markers.len(), 4);

    // Each marker's core pixel matches dark BG_INPUT while its surrounding ring is ACCENT.
    let scale = pts_draft
        .canvas_dpr
        .clamp(RTPC_CANVAS_MIN_DPR, RTPC_CANVAS_MAX_DPR);
    for mk in &pts_preview.markers {
        assert!(mk.is_control_point);
        let cx = mk.px.floor() as usize;
        let cy = mk.py.floor() as usize;
        let core = pixel_at(pts_buf, cx, cy);
        assert_eq!([core[0], core[1], core[2]], RTPC_COLOR_BG_INPUT);
        let ring_x = (mk.px + 2.9 * scale).floor() as usize;
        let ring = pixel_at(pts_buf, ring_x, cy);
        assert_eq!([ring[0], ring[1], ring[2]], RTPC_COLOR_ACCENT);
    }

    // Probe white core dot sits at the exact probe pixel coordinate.
    let probe_x = (f64::from(pts_preview.probe_x_pct) * f64::from(pts_buf.width)).floor() as usize;
    let probe_y = (f64::from(pts_preview.probe_y_pct) * f64::from(pts_buf.height)).floor() as usize;
    let probe_px = pixel_at(pts_buf, probe_x, probe_y);
    assert_eq!(
        [probe_px[0], probe_px[1], probe_px[2]],
        RTPC_COLOR_INK_WHITE
    );

    // 5. Invalid curves clear the image safely without panicking.
    let mut bad_preset = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
    bad_preset.preset_min_x = "10".to_string();
    bad_preset.preset_max_x = "10".to_string();
    let bad_preset_prev = compute_rtpc_curve_preview(&bad_preset);
    assert!(!bad_preset_prev.valid);
    assert!(bad_preset_prev.image.is_none());
    assert!(bad_preset_prev.svg_commands.is_empty());
    assert!(!bad_preset_prev.error_message.is_empty());

    let mut bad_pts = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
    bad_pts.curve_mode_index = RTPC_CURVE_MODE_POINTS;
    bad_pts.points = vec![
        RtpcPointDraft {
            x: "5".to_string(),
            y: "0".to_string(),
        },
        RtpcPointDraft {
            x: "5".to_string(),
            y: "1".to_string(),
        },
    ];
    let bad_pts_prev = compute_rtpc_curve_preview(&bad_pts);
    assert!(!bad_pts_prev.valid);
    assert!(bad_pts_prev.image.is_none());
    assert!(!bad_pts_prev.error_message.is_empty());

    // 6. Canvas resize clamping, 1px threshold, DPR tracking, and preservation across target switches.
    let mut ctrl = DesktopController::new();
    assert!(!ctrl.set_rtpc_canvas_size(RtpcEditorContext::Bus, 720, 138, 1.0));
    assert!(ctrl.set_rtpc_canvas_size(RtpcEditorContext::Bus, 721, 138, 1.0));
    assert!(ctrl.set_rtpc_canvas_size(RtpcEditorContext::Bus, 600, 140, 1.5));
    ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Pan);
    assert_eq!(ctrl.bus_rtpc_draft.canvas_width, 600);
    assert_eq!(ctrl.bus_rtpc_draft.canvas_height, 140);
    assert!((ctrl.bus_rtpc_draft.canvas_dpr - 1.5).abs() < 1e-6);
    assert!(ctrl.set_rtpc_canvas_size(RtpcEditorContext::Bus, 9999, 10, 5.0));
    assert_eq!(
        ctrl.bus_rtpc_draft.canvas_width,
        RTPC_CANVAS_MAX_LOGICAL_WIDTH
    );
    assert_eq!(
        ctrl.bus_rtpc_draft.canvas_height,
        RTPC_CANVAS_MIN_LOGICAL_HEIGHT
    );
    assert!((ctrl.bus_rtpc_draft.canvas_dpr - RTPC_CANVAS_MAX_DPR).abs() < 1e-6);
}

#[test]
fn rtpc_curve_circular_markers_and_exact_aspect_across_sizes_and_dpr() {
    let pixel_at = |buf: &RtpcCurveImageBuffer, x: usize, y: usize| -> [u8; 3] {
        let idx = (y * buf.width as usize + x) * 4;
        [buf.rgba[idx], buf.rgba[idx + 1], buf.rgba[idx + 2]]
    };
    let is_orange_ring =
        |rgb: [u8; 3]| -> bool { rgb[0] > 140 && rgb[0] > rgb[2].saturating_mul(2) };

    let cases: &[(u32, u32, f64)] = &[
        (760, 140, 1.0),
        (760, 140, 1.25),
        (760, 140, 1.5),
        (760, 140, 2.0),
        (420, 120, 1.0),
        (420, 120, 1.5),
        (420, 120, 2.0),
        (2500, 140, 2.0), // exercises uniform safety cap
    ];

    for &(lw, lh, dpr) in cases {
        // Compute local X delta giving an exact 45° diagonal through (50, 0.5) so all
        // four cardinal axes (N/S/E/W) around the middle control point stay unobstructed.
        let plot_w = (f64::from(lw) - 2.0 * RTPC_CANVAS_PAD_X_LOGICAL).max(1.0);
        let plot_h = (f64::from(lh) - 2.0 * RTPC_CANVAS_PAD_Y_LOGICAL).max(1.0);
        let dx = ((0.5 * plot_h) / plot_w * 100.0).clamp(2.0, 45.0);

        let mut draft = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
        draft.canvas_width = lw;
        draft.canvas_height = lh;
        draft.canvas_dpr = dpr;
        draft.curve_mode_index = RTPC_CURVE_MODE_POINTS;
        draft.points_are_unedited_default = false;
        draft.points = vec![
            RtpcPointDraft {
                x: "0".to_string(),
                y: "0".to_string(),
            },
            RtpcPointDraft {
                x: format!("{:.4}", 50.0 - dx),
                y: "0".to_string(),
            },
            RtpcPointDraft {
                x: "50".to_string(),
                y: "0.5".to_string(),
            },
            RtpcPointDraft {
                x: format!("{:.4}", 50.0 + dx),
                y: "1".to_string(),
            },
            RtpcPointDraft {
                x: "100".to_string(),
                y: "1".to_string(),
            },
        ];

        let preview = compute_rtpc_curve_preview(&draft);
        assert!(preview.valid, "invalid preview for {lw}x{lh}@{dpr}");
        let buf = preview.image.as_ref().expect("expected RGBA image buffer");

        // 1. Exact aspect ratio preserved within 1 pixel.
        let expected_h_from_w = f64::from(buf.width) * (f64::from(lh) / f64::from(lw));
        assert!(
            (f64::from(buf.height) - expected_h_from_w).abs() <= 1.0,
            "aspect mismatch for {lw}x{lh}@{dpr}: buf={}x{}, expected_h={expected_h_from_w:.2}",
            buf.width,
            buf.height
        );

        // 2. Interior marker at (50, 0.5) has equal horizontal and vertical diameter (true circle).
        let mid = &preview.markers[2];
        let scale = f64::from(buf.width) / f64::from(lw);
        let scan_r = (6.0 * scale).ceil() as isize;
        let cx = mid.px.round() as isize;
        let cy = mid.py.round() as isize;

        let mut min_x = isize::MAX;
        let mut max_x = isize::MIN;
        for offset in -scan_r..=scan_r {
            let x = cx + offset;
            if x >= 0
                && x < buf.width as isize
                && is_orange_ring(pixel_at(buf, x as usize, cy.max(0) as usize))
            {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
            }
        }

        let mut min_y = isize::MAX;
        let mut max_y = isize::MIN;
        for offset in -scan_r..=scan_r {
            let y = cy + offset;
            if y >= 0
                && y < buf.height as isize
                && is_orange_ring(pixel_at(buf, cx.max(0) as usize, y as usize))
            {
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }

        assert!(
            min_x <= max_x && min_y <= max_y,
            "missing orange ring pixels at {lw}x{lh}@{dpr}"
        );
        let diam_x = max_x - min_x + 1;
        let diam_y = max_y - min_y + 1;
        assert!(
            (diam_x - diam_y).abs() <= 1,
            "marker is oval at {lw}x{lh}@{dpr}: diam_x={diam_x}, diam_y={diam_y}"
        );

        // 3. Ring outer bounding box centroid matches exact (mx, my) within 0.5px.
        let centroid_x = (min_x as f64 + max_x as f64) * 0.5 + 0.5;
        let centroid_y = (min_y as f64 + max_y as f64) * 0.5 + 0.5;
        assert!(
            (centroid_x - mid.px).abs() <= 0.5 && (centroid_y - mid.py).abs() <= 0.5,
            "marker centroid drifted at {lw}x{lh}@{dpr}: ({centroid_x:.2},{centroid_y:.2}) vs ({:.2},{:.2})",
            mid.px,
            mid.py
        );
    }
}

#[test]
fn rtpc_curve_linear_light_aa_and_joint_free_stroke() {
    let mut draft = RtpcBindingEditorState::default_for_target(RtpcTargetProperty::Gain);
    draft.canvas_width = 760;
    draft.canvas_height = 140;
    draft.canvas_dpr = 1.5;
    draft.preset_type_index = RTPC_PRESET_SCURVE_INDEX;
    draft.preset_min_x = "0".to_string();
    draft.preset_max_x = "100".to_string();
    draft.preset_min_y = "0".to_string();
    draft.preset_max_y = "1".to_string();

    let preview = compute_rtpc_curve_preview(&draft);
    assert!(preview.valid);
    let buf = preview.image.as_ref().expect("expected RGBA image buffer");
    assert_eq!(buf.width, 1140);
    assert_eq!(buf.height, 210);

    // Collect distinct red-channel steps along the stroke edge and assert no hot double-blends.
    let mut distinct_mid_reds = BTreeSet::new();
    for px in buf.rgba.as_chunks::<4>().0 {
        assert!(
            px[0] <= RTPC_COLOR_ACCENT[0],
            "pixel exceeded accent red channel (double-blend hot pixel): {:?}",
            px
        );
        if px[0] > RTPC_COLOR_BG_INPUT[0] + 45 && px[0] < RTPC_COLOR_ACCENT[0] - 15 && px[2] < 35 {
            distinct_mid_reds.insert(px[0]);
        }
    }
    assert!(
        distinct_mid_reds.len() >= 4,
        "expected at least 4 smooth intermediate AA levels, got {}",
        distinct_mid_reds.len()
    );

    // Sanity-check linear-light 50% blend produces a perceptually brighter mid-tone than sRGB.
    let bg_lin = srgb_u8_to_linear(RTPC_COLOR_BG_INPUT[0]);
    let fg_lin = srgb_u8_to_linear(RTPC_COLOR_ACCENT[0]);
    let lin_mid = linear_to_srgb_u8(bg_lin * 0.5 + fg_lin * 0.5);
    let srgb_mid =
        ((f64::from(RTPC_COLOR_BG_INPUT[0]) + f64::from(RTPC_COLOR_ACCENT[0])) * 0.5).round() as u8;
    assert!(
        lin_mid > srgb_mid,
        "linear-light mid-tone ({lin_mid}) should be brighter than gamma-encoded sRGB mid-tone ({srgb_mid})"
    );
}

#[test]
fn mixer_console_rtpc_and_rtpc_ovr_badge_states() {
    let mut ctrl = DesktopController::new();

    // Create sfx bus, music bus, intensity RTPC param, and menu snapshot.
    ctrl.bus_form.id = "sfx".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();
    ctrl.bus_form.id = "music".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();

    ctrl.rtpc_form.id = "intensity".to_string();
    ctrl.rtpc_form.default_value = "0".to_string();
    ctrl.save_rtpc_param();

    ctrl.snapshot_form.id = "menu".to_string();
    ctrl.snapshot_form.bus_id = "sfx".to_string();
    ctrl.snapshot_form.gain = "0.5".to_string();
    ctrl.save_snapshot_bus_override();

    // State 1: Bus without RTPC, no snapshot preview -> no badge
    ctrl.set_mixer_subview_mode(MIXER_SUBVIEW_CONSOLE);
    let sfx = ctrl
        .mixer_channels()
        .into_iter()
        .find(|c| c.bus_id == "sfx")
        .expect("sfx channel");
    assert!(!sfx.has_rtpc);
    assert!(!sfx.rtpc_is_override);
    assert_eq!(sfx.rtpc_badge, "");

    // State 2: Bus with base RTPC, no snapshot preview -> "RTPC" immediately after save
    ctrl.select_bus("sfx");
    ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Gain);
    ctrl.bus_rtpc_draft.game_param = "intensity".to_string();
    ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.select_bus("music");
    ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Gain);
    ctrl.bus_rtpc_draft.game_param = "intensity".to_string();
    ctrl.save_rtpc_binding(RtpcEditorContext::Bus);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.set_mixer_subview_mode(MIXER_SUBVIEW_CONSOLE);
    let channels = ctrl.mixer_channels();
    let sfx = channels.iter().find(|c| c.bus_id == "sfx").expect("sfx");
    assert!(sfx.has_rtpc);
    assert!(!sfx.rtpc_is_override);
    assert_eq!(sfx.rtpc_badge, "RTPC");
    let music = channels
        .iter()
        .find(|c| c.bus_id == "music")
        .expect("music");
    assert!(music.has_rtpc);
    assert!(!music.rtpc_is_override);
    assert_eq!(music.rtpc_badge, "RTPC");

    // State 4 (checked before adding override RTPC): snapshot preview where snapshot has
    // gain-only override on sfx and no override on music -> both still show base "RTPC".
    ctrl.set_mixer_preview_snapshot("menu");
    let channels = ctrl.mixer_channels();
    let sfx = channels.iter().find(|c| c.bus_id == "sfx").expect("sfx");
    assert!(sfx.is_overridden);
    assert!(sfx.has_rtpc);
    assert!(!sfx.rtpc_is_override);
    assert_eq!(sfx.rtpc_badge, "RTPC");
    let music = channels
        .iter()
        .find(|c| c.bus_id == "music")
        .expect("music");
    assert!(!music.is_overridden);
    assert!(music.has_rtpc);
    assert!(!music.rtpc_is_override);
    assert_eq!(music.rtpc_badge, "RTPC");

    // State 3: Active snapshot preview WITH snapshot bus RTPC override -> "RTPC OVR"
    ctrl.select_snapshot_bus_override("menu", "sfx");
    ctrl.select_rtpc_target(RtpcEditorContext::SnapshotBus, RtpcTargetProperty::Gain);
    ctrl.snapshot_rtpc_draft.game_param = "intensity".to_string();
    ctrl.save_rtpc_binding(RtpcEditorContext::SnapshotBus);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let channels = ctrl.mixer_channels();
    let sfx = channels.iter().find(|c| c.bus_id == "sfx").expect("sfx");
    assert!(sfx.has_rtpc);
    assert!(sfx.rtpc_is_override);
    assert_eq!(sfx.rtpc_badge, "RTPC OVR");
    let music = channels
        .iter()
        .find(|c| c.bus_id == "music")
        .expect("music");
    assert!(music.has_rtpc);
    assert!(!music.rtpc_is_override);
    assert_eq!(music.rtpc_badge, "RTPC");

    // Turn off preview and remove base RTPC on sfx -> badge clears cleanly.
    ctrl.set_mixer_preview_snapshot("");
    ctrl.select_bus("sfx");
    ctrl.remove_rtpc_binding(RtpcEditorContext::Bus, RtpcTargetProperty::Gain);
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let sfx = ctrl
        .mixer_channels()
        .into_iter()
        .find(|c| c.bus_id == "sfx")
        .expect("sfx");
    assert!(!sfx.has_rtpc);
    assert!(!sfx.rtpc_is_override);
    assert_eq!(sfx.rtpc_badge, "");
}
