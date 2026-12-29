use super::helpers::*;
use super::*;
use std::fs;

#[test]
fn m8_2a_preserves_transition_regions_music_fsm_and_music_event_actions_non_destructively() {
    use studio_core::operations::{
        MusicFsmInput, MusicStateNode, MusicTransitionEdge, MusicTransitionOptions,
        SmartLoopRegionInput, SmartLoopSoundInput,
    };

    let root = temp_dir("m8-2a-preserve");
    let wav_path = root.join("score.wav");
    fs::write(&wav_path, make_test_wav(2, 44_100, 16, 88_200)).unwrap();
    let stinger_path = root.join("sting.wav");
    fs::write(&stinger_path, make_test_wav(1, 44_100, 16, 22_050)).unwrap();

    let mut ctrl = DesktopController::new();
    ctrl.core.create_project("m8-2a-preserve");
    ctrl.core.set_project_dir(&root);
    ctrl.core
        .upsert_bus_from_input(BusUpsertInput {
            id: "master".to_string(),
            gain: 1.0,
            send_target: None,
            send_gain: None,
            filter: None,
            sidechain: None,
        })
        .unwrap();
    ctrl.core
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "tension".to_string(),
            default_value: Some(0.0),
            attack: Some(50.0),
            release: Some(150.0),
        })
        .unwrap();
    ctrl.core
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "sting".to_string(),
            bus_id: "master".to_string(),
            asset_stem: None,
            source_path: Some("sting.wav".to_string()),
            bank_id: Some("music_bank".to_string()),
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
    ctrl.core
        .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "score".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("score".to_string()),
            source_path: Some("score.wav".to_string()),
            bank_id: Some("music_bank".to_string()),
            manifest_priority_high: true,
            chunk_is_looping: true,
            regions: BTreeMap::from([
                (
                    "explore".to_string(),
                    SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
                ),
                (
                    "bridge".to_string(),
                    SmartLoopRegionInput::new(22_050.0, 44_100.0, 0.0, 0.0)
                        .with_is_transition(true),
                ),
                (
                    "combat".to_string(),
                    SmartLoopRegionInput::new(44_100.0, 88_200.0, 0.0, 0.0),
                ),
            ]),
            bpm: Some(120.0),
            beats_per_bar: Some(4.0),
            crossfade: Some(100.0),
            magnets: Vec::new(),
        })
        .unwrap();
    ctrl.core
        .set_music_fsm(MusicFsmInput {
            initial_state: "explore".to_string(),
            global_edges: Vec::new(),
            states: BTreeMap::from([
                (
                    "explore".to_string(),
                    MusicStateNode {
                        id: "explore".to_string(),
                        sound_id: "score".to_string(),
                        sequencer_region: "explore".to_string(),
                        active_snapshot: None,
                        edges: vec![MusicTransitionEdge {
                            target_state: "combat".to_string(),
                            conditions: vec![EventActionCondition::new(
                                "tension",
                                ConditionOperator::Gte,
                                0.7,
                                None,
                            )],
                            sync_rule: QuantizeType::NextBar,
                            interruptable: true,
                            crossfade_duration: Some(250.0),
                            transition_region_name: Some("bridge".to_string()),
                            stinger_id: Some("sting".to_string()),
                        }],
                    },
                ),
                (
                    "combat".to_string(),
                    MusicStateNode {
                        id: "combat".to_string(),
                        sound_id: "score".to_string(),
                        sequencer_region: "combat".to_string(),
                        active_snapshot: None,
                        edges: Vec::new(),
                    },
                ),
            ]),
        })
        .unwrap();
    ctrl.core
        .append_event_action(EventActionInput {
            event_id: "ev_start".to_string(),
            action_type: "start_loop".to_string(),
            target: "score".to_string(),
            start_region: Some("explore".to_string()),
            ..Default::default()
        })
        .unwrap();
    ctrl.core
        .append_event_action(EventActionInput {
            event_id: "ev_stop".to_string(),
            action_type: "stop_loop".to_string(),
            target: "score".to_string(),
            ..Default::default()
        })
        .unwrap();
    ctrl.core
        .append_event_action(EventActionInput {
            event_id: "ev_trans".to_string(),
            action_type: "music_transition".to_string(),
            target: "score".to_string(),
            target_region: Some("combat".to_string()),
            transition_region_name: Some("bridge".to_string()),
            transition_options: Some(MusicTransitionOptions {
                quantize: Some(QuantizeType::NextBar),
                interruptable: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        })
        .unwrap();
    ctrl.core
        .append_event_action(EventActionInput {
            event_id: "ev_sting".to_string(),
            action_type: "play_stinger".to_string(),
            target: "sting".to_string(),
            quantize: Some(QuantizeType::Immediate),
            ..Default::default()
        })
        .unwrap();

    ctrl.refresh_snapshot("loaded m8.2a fixture", false);
    let original_fsm = ctrl.core.project().unwrap().music_fsm.clone();
    let original_events = ctrl.core.project().unwrap().events.clone();

    // Editing and re-saving the SmartLoop from the M8.1b form preserves transition_regions.
    ctrl.select_sound("score");
    assert!(
        ctrl.sound_form
            .smart_loop_transition_regions
            .contains("bridge")
    );
    assert!(
        !ctrl
            .sound_form
            .smart_loop_transition_regions
            .contains("explore")
    );
    ctrl.sound_form.smart_loop_bpm = "128".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let sl = ctrl.core.project().unwrap().sounds["score"]
        .smart_loop
        .as_ref()
        .unwrap();
    assert_eq!(sl.bpm, Some(128.0));
    assert!(sl.transition_regions.contains("bridge"));
    assert!(!sl.transition_regions.contains("explore"));

    // Renaming a region in the form draft carries over its is_transition flag.
    ctrl.select_smart_loop_region("bridge");
    ctrl.sound_form.smart_loop_region_id_draft = "fill".to_string();
    ctrl.commit_smart_loop_region();
    assert!(
        ctrl.sound_form
            .smart_loop_transition_regions
            .contains("fill")
    );
    assert!(
        !ctrl
            .sound_form
            .smart_loop_transition_regions
            .contains("bridge")
    );

    // Undo reverts SmartLoop save without disturbing music_fsm or music event actions.
    ctrl.undo();
    assert_eq!(ctrl.core.project().unwrap().music_fsm, original_fsm);
    assert_eq!(ctrl.core.project().unwrap().events, original_events);

    // Saving and reloading preserves all M8.2a data losslessly.
    let proj_path = root.join("m8_2a.studio.json");
    ctrl.core.save_project_file(&proj_path).unwrap();
    let mut reloaded = DesktopController::new();
    reloaded.project_path_input = proj_path.to_string_lossy().into_owned();
    reloaded.open_project();
    assert!(!reloaded.status_is_error, "{}", reloaded.status_banner);
    assert_eq!(reloaded.core.project().unwrap().music_fsm, original_fsm);
    assert_eq!(reloaded.core.project().unwrap().events, original_events);
    assert!(
        reloaded.core.project().unwrap().sounds["score"]
            .smart_loop
            .as_ref()
            .unwrap()
            .transition_regions
            .contains("bridge")
    );

    // All 4 music event actions are now editable first-class variants (no read-only notice).
    for (evt_id, expected_idx) in [
        ("ev_start", EVENT_ACTION_START_LOOP_INDEX),
        ("ev_stop", EVENT_ACTION_STOP_LOOP_INDEX),
        ("ev_trans", EVENT_ACTION_MUSIC_TRANSITION_INDEX),
        ("ev_sting", EVENT_ACTION_PLAY_STINGER_INDEX),
    ] {
        reloaded.select_event(evt_id);
        reloaded.select_event_action(0);
        assert!(reloaded.selected_deferred_event_action_notice().is_empty());
        assert_eq!(reloaded.event_form.action_index, expected_idx);
        reloaded.save_event_action();
        assert!(!reloaded.status_is_error, "{}", reloaded.status_banner);
    }
    assert_eq!(reloaded.core.project().unwrap().events, original_events);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_m8_2b_music_fsm_lifecycle_edges_rename_and_undo_redo() {
    let mut ctrl = DesktopController::new();
    ctrl.core
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "tension".to_string(),
            default_value: Some(0.0),
            attack: None,
            release: None,
        })
        .unwrap();
    ctrl.core
        .upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: "combat_mix".to_string(),
            bus_id: "master".to_string(),
            gain: 0.9,
        })
        .unwrap();
    ctrl.core
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "sting".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("sting".to_string()),
            source_path: None,
            bank_id: Some("music_bank".to_string()),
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
    ctrl.core
        .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "score".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("score".to_string()),
            source_path: None,
            bank_id: Some("music_bank".to_string()),
            manifest_priority_high: true,
            chunk_is_looping: true,
            regions: BTreeMap::from([
                (
                    "explore".to_string(),
                    SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
                ),
                (
                    "combat".to_string(),
                    SmartLoopRegionInput::new(44_100.0, 88_200.0, 0.0, 0.0),
                ),
                (
                    "bridge".to_string(),
                    SmartLoopRegionInput::new(22_050.0, 44_100.0, 0.0, 0.0)
                        .with_is_transition(true),
                ),
            ]),
            bpm: Some(120.0),
            beats_per_bar: Some(4.0),
            crossfade: None,
            magnets: Vec::new(),
        })
        .unwrap();
    ctrl.refresh_snapshot("loaded", false);
    assert!(!ctrl.music_fsm_enabled());

    // Enable Music FSM + single-step Undo/Redo.
    ctrl.enable_music_fsm();
    assert!(ctrl.music_fsm_enabled());
    assert_eq!(ctrl.active_tab, TAB_MUSIC_FSM);
    ctrl.undo();
    assert!(!ctrl.music_fsm_enabled());
    ctrl.redo();
    assert!(ctrl.music_fsm_enabled());

    // Add 'explore' state (becomes initialState automatically).
    ctrl.music_fsm_form.state_id = "explore".to_string();
    ctrl.pick_music_fsm_state_sound("score");
    let reg_picker = ctrl.music_fsm_state_region_picker();
    assert!(!reg_picker.options.contains(&"bridge".to_string()));
    ctrl.pick_music_fsm_state_region("explore");
    ctrl.save_music_state();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Add 'combat' state with activeSnapshot.
    ctrl.start_new_music_state();
    ctrl.music_fsm_form.state_id = "combat".to_string();
    ctrl.pick_music_fsm_state_sound("score");
    ctrl.pick_music_fsm_state_region("combat");
    ctrl.pick_music_fsm_state_snapshot("combat_mix");
    ctrl.save_music_state();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.available_music_state_ids(), vec!["combat", "explore"]);
    assert_eq!(
        ctrl.snapshot.music_fsm.as_ref().unwrap().initial_state,
        "explore"
    );

    // Switch initial state cleanly.
    ctrl.pick_music_fsm_initial_state("combat");
    assert_eq!(
        ctrl.snapshot.music_fsm.as_ref().unwrap().initial_state,
        "combat"
    );
    ctrl.undo();
    assert_eq!(
        ctrl.snapshot.music_fsm.as_ref().unwrap().initial_state,
        "explore"
    );

    // Add outgoing edge explore -> combat via bridge with stinger + RTPC condition.
    ctrl.select_music_state("explore");
    ctrl.pick_music_fsm_edge_target_state("combat");
    let edge_tr_picker = ctrl.music_fsm_edge_transition_region_picker();
    assert_eq!(edge_tr_picker.options, vec!["(none)", "bridge"]);
    ctrl.pick_music_fsm_edge_transition_region("bridge");
    ctrl.pick_music_fsm_edge_stinger("sting");
    ctrl.music_fsm_form.edge_sync_rule_index = QUANTIZE_NEXT_GRID_INDEX;
    ctrl.music_fsm_form.edge_sync_grid_division_index = GRID_DIVISION_EIGHTH_INDEX;
    ctrl.music_fsm_form.edge_crossfade_duration = "250".to_string();
    ctrl.music_fsm_form.edge_interruptable = true;
    ctrl.pick_music_fsm_cond_param("tension");
    ctrl.music_fsm_form.cond_operator_index = CONDITION_OP_GTE_INDEX;
    ctrl.music_fsm_form.cond_value_draft = "0.7".to_string();
    ctrl.commit_music_fsm_condition();
    ctrl.commit_music_fsm_edge();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Add a global edge -> explore.
    ctrl.select_music_fsm_edge_scope(MUSIC_FSM_EDGE_SCOPE_GLOBAL);
    ctrl.pick_music_fsm_edge_target_state("explore");
    ctrl.music_fsm_form.edge_sync_rule_index = QUANTIZE_NEXT_BAR_INDEX;
    ctrl.pick_music_fsm_cond_param("tension");
    ctrl.music_fsm_form.cond_operator_index = CONDITION_OP_LT_INDEX;
    ctrl.music_fsm_form.cond_value_draft = "0.2".to_string();
    ctrl.commit_music_fsm_condition();
    ctrl.commit_music_fsm_edge();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.music_fsm_global_edge_chips().len(), 1);

    // Rename 'explore' -> 'calm' atomically updates initialState & globalEdge target.
    ctrl.select_music_state("explore");
    ctrl.rename_selected_music_state("calm");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let fsm = ctrl.snapshot.music_fsm.as_ref().unwrap();
    assert_eq!(fsm.initial_state, "calm");
    assert!(fsm.states.contains_key("calm"));
    assert!(!fsm.states.contains_key("explore"));
    assert_eq!(fsm.states["calm"].id, "calm");
    assert_eq!(fsm.global_edges[0].target_state, "calm");
    assert_eq!(ctrl.active_music_state_id(), Some("calm"));

    // Single-step Undo/Redo follows rename cleanly.
    ctrl.undo();
    assert_eq!(ctrl.active_music_state_id(), Some("explore"));
    assert_eq!(
        ctrl.snapshot.music_fsm.as_ref().unwrap().initial_state,
        "explore"
    );
    ctrl.redo();
    assert_eq!(ctrl.active_music_state_id(), Some("calm"));

    // Clear Music FSM & single-step Undo/Redo.
    ctrl.clear_music_fsm();
    assert!(!ctrl.music_fsm_enabled());
    ctrl.undo();
    assert!(ctrl.music_fsm_enabled());
    assert_eq!(ctrl.available_music_state_ids(), vec!["calm", "combat"]);
    ctrl.redo();
    assert!(!ctrl.music_fsm_enabled());
    ctrl.undo();
    assert!(ctrl.music_fsm_enabled());
}

#[test]
fn desktop_controller_m8_2b_all_four_music_event_actions_and_role_pickers() {
    let mut ctrl = DesktopController::new();
    ctrl.core
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "phase".to_string(),
            default_value: Some(0.0),
            attack: None,
            release: None,
        })
        .unwrap();
    ctrl.core
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "sting".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("sting".to_string()),
            source_path: None,
            bank_id: Some("music_bank".to_string()),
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
    ctrl.core
        .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "score".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("score".to_string()),
            source_path: None,
            bank_id: Some("music_bank".to_string()),
            manifest_priority_high: true,
            chunk_is_looping: true,
            regions: BTreeMap::from([
                (
                    "intro".to_string(),
                    SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
                ),
                (
                    "boss".to_string(),
                    SmartLoopRegionInput::new(44_100.0, 88_200.0, 0.0, 0.0),
                ),
                (
                    "fill".to_string(),
                    SmartLoopRegionInput::new(22_050.0, 44_100.0, 0.0, 0.0)
                        .with_is_transition(true),
                ),
            ]),
            bpm: Some(120.0),
            beats_per_bar: Some(4.0),
            crossfade: None,
            magnets: Vec::new(),
        })
        .unwrap();
    ctrl.refresh_snapshot("loaded", false);

    // 1. start_loop (SmartLoop-only target + loop-only region picker + shared metadata).
    ctrl.event_form.id = "ev_music".to_string();
    ctrl.set_event_action_type_index(EVENT_ACTION_START_LOOP_INDEX);
    let sl_targets = ctrl.event_target_picker();
    assert_eq!(sl_targets.options, vec!["(none)", "score"]);
    ctrl.pick_event_target("score");
    let start_regs = ctrl.event_start_region_picker();
    assert!(start_regs.options.contains(&"intro".to_string()));
    assert!(!start_regs.options.contains(&"fill".to_string()));
    ctrl.pick_event_start_region("intro");
    ctrl.event_form.delay = "25".to_string();
    ctrl.event_form.probability = "0.9".to_string();
    ctrl.event_form.tags = "music".to_string();
    ctrl.event_form.condition_enabled = true;
    ctrl.pick_event_condition_param("phase");
    ctrl.event_form.condition_operator_index = CONDITION_OP_GTE_INDEX;
    ctrl.event_form.condition_value = "1".to_string();
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // 2. stop_loop.
    ctrl.reset_event_form();
    ctrl.event_form.id = "ev_music".to_string();
    ctrl.set_event_action_type_index(EVENT_ACTION_STOP_LOOP_INDEX);
    ctrl.pick_event_target("score");
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // 3. music_transition (role-filtered targetRegion & transitionRegionName + options quirk flag).
    ctrl.reset_event_form();
    ctrl.event_form.id = "ev_music".to_string();
    ctrl.set_event_action_type_index(EVENT_ACTION_MUSIC_TRANSITION_INDEX);
    ctrl.pick_event_target("score");
    let target_regs = ctrl.event_target_region_picker();
    assert!(!target_regs.options.contains(&"fill".to_string()));
    let trans_regs = ctrl.event_transition_region_picker();
    assert_eq!(trans_regs.options, vec!["(none)", "fill"]);
    ctrl.pick_event_target_region("boss");
    ctrl.pick_event_transition_region("fill");
    ctrl.event_form.mt_quantize_index = OPT_QUANTIZE_NEXT_BAR_INDEX;
    assert!(ctrl.event_music_transition_interruptable_quirk_active());
    ctrl.event_form.mt_interruptable_index = TRI_BOOL_TRUE_INDEX;
    assert!(!ctrl.event_music_transition_interruptable_quirk_active());
    ctrl.event_form.mt_crossfade_duration = "200".to_string();
    ctrl.event_form.mt_offset_mode_index = SMART_LOOP_OFFSET_RELATIVE_INDEX;
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // 4. play_stinger (any sound target + optional quantize + SmartLoop referenceTrackId).
    ctrl.reset_event_form();
    ctrl.event_form.id = "ev_music".to_string();
    ctrl.set_event_action_type_index(EVENT_ACTION_PLAY_STINGER_INDEX);
    assert!(
        ctrl.event_target_picker()
            .options
            .contains(&"sting".to_string())
    );
    ctrl.pick_event_target("sting");
    ctrl.event_form.stinger_quantize_index = OPT_QUANTIZE_IMMEDIATE_INDEX;
    ctrl.pick_event_stinger_ref_track("score");
    ctrl.add_event_action();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Verify all 4 actions round-trip through snapshot and Undo/Redo cleanly.
    let evt = ctrl
        .snapshot
        .events
        .iter()
        .find(|e| e.id == "ev_music")
        .unwrap();
    assert_eq!(evt.actions.len(), 4);
    assert_eq!(evt.actions[0].action_type, "start_loop");
    assert_eq!(evt.actions[0].start_region.as_deref(), Some("intro"));
    assert_eq!(evt.actions[0].delay, Some(25.0));
    assert_eq!(evt.actions[0].tags, vec!["music"]);
    assert_eq!(evt.actions[1].action_type, "stop_loop");
    assert_eq!(evt.actions[2].action_type, "music_transition");
    assert_eq!(evt.actions[2].target_region.as_deref(), Some("boss"));
    assert_eq!(
        evt.actions[2].transition_region_name.as_deref(),
        Some("fill")
    );
    assert_eq!(
        evt.actions[2]
            .transition_options
            .as_ref()
            .unwrap()
            .interruptable,
        Some(true)
    );
    assert_eq!(evt.actions[3].action_type, "play_stinger");
    assert_eq!(evt.actions[3].quantize, Some(QuantizeType::Immediate));
    assert_eq!(evt.actions[3].reference_track_id.as_deref(), Some("score"));

    ctrl.undo();
    assert_eq!(
        ctrl.snapshot
            .events
            .iter()
            .find(|e| e.id == "ev_music")
            .unwrap()
            .actions
            .len(),
        3
    );
    ctrl.redo();
    assert_eq!(
        ctrl.snapshot
            .events
            .iter()
            .find(|e| e.id == "ev_music")
            .unwrap()
            .actions
            .len(),
        4
    );
}

#[test]
fn desktop_controller_m8_2b_diagnostics_navigation_and_cross_rename_sync() {
    let mut ctrl = DesktopController::new();
    ctrl.core
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "tension".to_string(),
            default_value: Some(0.0),
            attack: None,
            release: None,
        })
        .unwrap();
    ctrl.core
        .upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: "combat_mix".to_string(),
            bus_id: "master".to_string(),
            gain: 0.9,
        })
        .unwrap();
    ctrl.core
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "sting".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("sting".to_string()),
            source_path: None,
            bank_id: Some("music_bank".to_string()),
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
    ctrl.core
        .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "score".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("score".to_string()),
            source_path: None,
            bank_id: Some("music_bank".to_string()),
            manifest_priority_high: true,
            chunk_is_looping: true,
            regions: BTreeMap::from([
                (
                    "explore".to_string(),
                    SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
                ),
                (
                    "bridge".to_string(),
                    SmartLoopRegionInput::new(22_050.0, 44_100.0, 0.0, 0.0)
                        .with_is_transition(true),
                ),
            ]),
            bpm: Some(120.0),
            beats_per_bar: Some(4.0),
            crossfade: None,
            magnets: Vec::new(),
        })
        .unwrap();
    ctrl.core
        .set_music_fsm(MusicFsmInput {
            initial_state: "explore".to_string(),
            global_edges: vec![MusicTransitionEdge {
                target_state: "explore".to_string(),
                conditions: vec![EventActionCondition::new(
                    "tension",
                    ConditionOperator::Gt,
                    0.5,
                    Some(0.1),
                )],
                sync_rule: QuantizeType::NextBar,
                interruptable: true,
                crossfade_duration: None,
                transition_region_name: Some("bridge".to_string()),
                stinger_id: Some("sting".to_string()),
            }],
            states: BTreeMap::from([(
                "explore".to_string(),
                MusicStateNode {
                    id: "explore".to_string(),
                    sound_id: "score".to_string(),
                    // Intentionally uses transition region to trigger SmartLoopRegionRoleMismatch
                    sequencer_region: "bridge".to_string(),
                    active_snapshot: Some("combat_mix".to_string()),
                    edges: vec![MusicTransitionEdge {
                        target_state: "explore".to_string(),
                        conditions: Vec::new(),
                        sync_rule: QuantizeType::Immediate,
                        interruptable: true,
                        crossfade_duration: None,
                        transition_region_name: None,
                        stinger_id: Some("sting".to_string()),
                    }],
                },
            )]),
        })
        .unwrap();
    ctrl.refresh_snapshot("loaded", false);

    // Diagnostic navigation for state role mismatch -> jumps to TAB_MUSIC_FSM & selects state.
    let role_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.code == "smart_loop_region_role_mismatch")
        .expect("expected SmartLoopRegionRoleMismatch diagnostic");
    ctrl.active_tab = TAB_BUSES;
    ctrl.navigate_to_diagnostic(role_idx);
    assert_eq!(ctrl.active_tab, TAB_MUSIC_FSM);
    assert_eq!(ctrl.active_music_state_id(), Some("explore"));

    // Diagnostic navigation for global edge hysteresis warning -> selects global scope + edge 0.
    let hyst_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| {
            d.code == "music_fsm_hysteresis_ignored_quirk"
                && d.field_path.starts_with("music_fsm.globalEdges[0]")
        })
        .expect("expected globalEdges hysteresis quirk diagnostic");
    ctrl.active_tab = TAB_BUSES;
    ctrl.navigate_to_diagnostic(hyst_idx);
    assert_eq!(ctrl.active_tab, TAB_MUSIC_FSM);
    assert_eq!(ctrl.music_fsm_form.edge_scope, MUSIC_FSM_EDGE_SCOPE_GLOBAL);
    assert_eq!(ctrl.music_fsm_form.selected_edge_index, Some(0));

    // Cross-rename synchronization: RTPC, Sound, Snapshot, SmartLoop region.
    ctrl.select_music_state("explore");
    ctrl.select_rtpc_param("tension");
    ctrl.rename_selected_rtpc("heat");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(
        ctrl.snapshot.music_fsm.as_ref().unwrap().global_edges[0].conditions[0].param,
        "heat"
    );

    ctrl.select_sound("score");
    ctrl.rename_selected_sound("main_score");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.music_fsm_form.state_sound_id, "main_score");

    ctrl.select_snapshot("combat_mix");
    ctrl.rename_selected_snapshot("battle_mix");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.music_fsm_form.state_active_snapshot, "battle_mix");

    ctrl.select_sound("main_score");
    ctrl.select_smart_loop_region("bridge");
    ctrl.rename_selected_smart_loop_region("bridge_v2");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.music_fsm_form.state_sequencer_region, "bridge_v2");
    assert_eq!(
        ctrl.snapshot.music_fsm.as_ref().unwrap().global_edges[0]
            .transition_region_name
            .as_deref(),
        Some("bridge_v2")
    );

    // Project-level music_fsm diagnostic jumps to TAB_MUSIC_FSM rather than TAB_EXPORT.
    ctrl.diagnostics.push(DiagnosticView {
        severity: "warning".to_string(),
        code: "music_fsm_multi_smart_loop_quirk".to_string(),
        entity_type: "project".to_string(),
        entity_id: "musicFSM".to_string(),
        field_path: "music_fsm.states".to_string(),
        message: "test".to_string(),
    });
    let proj_idx = ctrl.diagnostics.len() - 1;
    ctrl.active_tab = TAB_BUSES;
    ctrl.navigate_to_diagnostic(proj_idx);
    assert_eq!(ctrl.active_tab, TAB_MUSIC_FSM);
}

#[test]
fn desktop_controller_m13_2_fsm_graph_navigation_toggle_rename_undo_and_zero_dirty_impact() {
    let mut ctrl = DesktopController::new();
    ctrl.core
        .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "score".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("score".to_string()),
            source_path: None,
            bank_id: Some("music_bank".to_string()),
            manifest_priority_high: true,
            chunk_is_looping: true,
            regions: BTreeMap::from([
                (
                    "explore".to_string(),
                    SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
                ),
                (
                    "combat".to_string(),
                    SmartLoopRegionInput::new(44_100.0, 88_200.0, 0.0, 0.0),
                ),
                (
                    "bridge".to_string(),
                    SmartLoopRegionInput::new(22_050.0, 44_100.0, 0.0, 0.0)
                        .with_is_transition(true),
                ),
            ]),
            bpm: Some(120.0),
            beats_per_bar: Some(4.0),
            crossfade: None,
            magnets: Vec::new(),
        })
        .unwrap();
    ctrl.core
        .set_music_fsm(MusicFsmInput {
            initial_state: "explore".to_string(),
            global_edges: vec![MusicTransitionEdge {
                target_state: "combat".to_string(),
                conditions: Vec::new(),
                sync_rule: QuantizeType::Immediate,
                interruptable: true,
                crossfade_duration: None,
                transition_region_name: Some("bridge".to_string()),
                stinger_id: None,
            }],
            states: BTreeMap::from([
                (
                    "explore".to_string(),
                    MusicStateNode {
                        id: "explore".to_string(),
                        sound_id: "score".to_string(),
                        sequencer_region: "explore".to_string(),
                        active_snapshot: None,
                        edges: vec![MusicTransitionEdge {
                            target_state: "combat".to_string(),
                            conditions: Vec::new(),
                            sync_rule: QuantizeType::NextBar,
                            interruptable: true,
                            crossfade_duration: None,
                            transition_region_name: Some("bridge".to_string()),
                            stinger_id: None,
                        }],
                    },
                ),
                (
                    "combat".to_string(),
                    MusicStateNode {
                        id: "combat".to_string(),
                        sound_id: "score".to_string(),
                        sequencer_region: "combat".to_string(),
                        active_snapshot: None,
                        edges: vec![MusicTransitionEdge {
                            target_state: "explore".to_string(),
                            conditions: Vec::new(),
                            sync_rule: QuantizeType::NextBeat,
                            interruptable: true,
                            crossfade_duration: None,
                            transition_region_name: None,
                            stinger_id: None,
                        }],
                    },
                ),
            ]),
        })
        .unwrap();
    ctrl.refresh_snapshot("loaded", false);
    ctrl.sync_dirty_from_core();

    // Mark baseline history revision and simulate a clean saved state.
    let baseline_rev = ctrl.history_state().current_revision;
    ctrl.has_unsaved_changes = false;

    // Default mode is Graph.
    assert_eq!(ctrl.music_fsm_view_mode, MUSIC_FSM_VIEW_GRAPH);

    // Toggle Graph <-> Cards with zero dirty or history impact.
    ctrl.set_music_fsm_view_mode(MUSIC_FSM_VIEW_CARDS);
    assert_eq!(ctrl.music_fsm_view_mode, MUSIC_FSM_VIEW_CARDS);
    ctrl.set_music_fsm_view_mode(MUSIC_FSM_VIEW_GRAPH);
    assert_eq!(ctrl.music_fsm_view_mode, MUSIC_FSM_VIEW_GRAPH);

    // Click node on graph -> selects state.
    ctrl.select_music_fsm_graph_node("combat");
    assert_eq!(ctrl.active_music_state_id(), Some("combat"));

    // Click edge chip on graph -> selects source state, switches to State Edges scope & exact index.
    ctrl.select_music_fsm_edge_scope(MUSIC_FSM_EDGE_SCOPE_GLOBAL);
    ctrl.select_music_fsm_graph_edge("explore", 0);
    assert_eq!(ctrl.active_music_state_id(), Some("explore"));
    assert_eq!(ctrl.music_fsm_form.edge_scope, MUSIC_FSM_EDGE_SCOPE_STATE);
    assert_eq!(ctrl.music_fsm_form.selected_edge_index, Some(0));

    let proj = ctrl.music_fsm_graph_projection(1.5);
    assert_eq!(proj.layout.state_count, 2);
    assert_eq!(proj.layout.state_edge_count, 2);
    assert_eq!(proj.layout.global_edge_count, 1);
    assert!(
        proj.layout
            .edges
            .iter()
            .any(|e| e.source_state_id == "explore" && e.edge_index == 0 && e.is_selected)
    );
    assert_eq!(
        proj.image.width,
        ((proj.camera.viewport_w + 2.0 * crate::fsm_graph::EDGE_CANVAS_OVERSCAN_PX) * 1.5).round()
            as u32
    );
    assert_eq!(
        proj.image.height,
        ((proj.camera.viewport_h + 2.0 * crate::fsm_graph::EDGE_CANVAS_OVERSCAN_PX) * 1.5).round()
            as u32
    );

    // Click global edge chip -> switches to Global Edges scope & highlights target node.
    ctrl.select_music_fsm_graph_global_edge(0);
    assert_eq!(ctrl.music_fsm_form.edge_scope, MUSIC_FSM_EDGE_SCOPE_GLOBAL);
    assert_eq!(ctrl.music_fsm_form.selected_edge_index, Some(0));
    let gproj = ctrl.music_fsm_graph_projection(1.0);
    assert!(
        gproj
            .layout
            .nodes
            .iter()
            .any(|n| n.state_id == "combat" && n.is_global_target)
    );
    assert!(gproj.layout.global_edges[0].selected);

    // Clear edge focus -> leaves node selected, clears edge index.
    ctrl.clear_music_fsm_edge_focus();
    assert_eq!(ctrl.music_fsm_form.selected_edge_index, None);

    // All graph view navigation must have ZERO dirty or Undo/Redo impact.
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().current_revision, baseline_rev);

    // Live sync after rename_music_state + Undo/Redo.
    ctrl.select_music_fsm_graph_node("combat");
    ctrl.rename_selected_music_state("battle");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let renamed_proj = ctrl.music_fsm_graph_projection(1.0);
    assert!(
        renamed_proj
            .layout
            .nodes
            .iter()
            .any(|n| n.state_id == "battle")
    );
    assert!(
        !renamed_proj
            .layout
            .nodes
            .iter()
            .any(|n| n.state_id == "combat")
    );
    assert!(
        renamed_proj
            .layout
            .edges
            .iter()
            .any(|e| e.source_state_id == "explore" && e.target_state_id == "battle")
    );
    assert_eq!(renamed_proj.layout.global_edges[0].target_state, "battle");

    ctrl.undo();
    let undone_proj = ctrl.music_fsm_graph_projection(1.0);
    assert!(
        undone_proj
            .layout
            .nodes
            .iter()
            .any(|n| n.state_id == "combat")
    );
    assert!(
        !undone_proj
            .layout
            .nodes
            .iter()
            .any(|n| n.state_id == "battle")
    );

    ctrl.redo();
    let redone_proj = ctrl.music_fsm_graph_projection(1.0);
    assert!(
        redone_proj
            .layout
            .nodes
            .iter()
            .any(|n| n.state_id == "battle")
    );
}

#[test]
fn desktop_controller_m13_2b_camera_fit_zoom_wheel_cursor_pan_and_zero_dirty_impact() {
    let mut ctrl = DesktopController::new();
    ctrl.core
        .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "score".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("score".to_string()),
            source_path: None,
            bank_id: Some("music_bank".to_string()),
            manifest_priority_high: true,
            chunk_is_looping: true,
            regions: BTreeMap::from([
                (
                    "explore".to_string(),
                    SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
                ),
                (
                    "combat".to_string(),
                    SmartLoopRegionInput::new(44_100.0, 88_200.0, 0.0, 0.0),
                ),
            ]),
            bpm: Some(120.0),
            beats_per_bar: Some(4.0),
            crossfade: None,
            magnets: Vec::new(),
        })
        .unwrap();
    ctrl.core
        .set_music_fsm(MusicFsmInput {
            initial_state: "explore".to_string(),
            global_edges: Vec::new(),
            states: BTreeMap::from([
                (
                    "explore".to_string(),
                    MusicStateNode {
                        id: "explore".to_string(),
                        sound_id: "score".to_string(),
                        sequencer_region: "explore".to_string(),
                        active_snapshot: None,
                        edges: vec![MusicTransitionEdge {
                            target_state: "combat".to_string(),
                            conditions: Vec::new(),
                            sync_rule: QuantizeType::NextBar,
                            interruptable: true,
                            crossfade_duration: None,
                            transition_region_name: None,
                            stinger_id: None,
                        }],
                    },
                ),
                (
                    "combat".to_string(),
                    MusicStateNode {
                        id: "combat".to_string(),
                        sound_id: "score".to_string(),
                        sequencer_region: "combat".to_string(),
                        active_snapshot: None,
                        edges: Vec::new(),
                    },
                ),
            ]),
        })
        .unwrap();
    ctrl.refresh_snapshot("loaded", false);
    let baseline_rev = ctrl.history_state().current_revision;
    ctrl.has_unsaved_changes = false;

    // Viewport resize auto-fits while !has_user_camera.
    assert!(ctrl.set_music_fsm_graph_viewport(960.0, 420.0, 1.5));
    let proj_fit = ctrl.music_fsm_graph_projection(1.5);
    assert_eq!(
        proj_fit.image.width,
        ((960.0 + 2.0 * crate::fsm_graph::EDGE_CANVAS_OVERSCAN_PX) * 1.5_f64).round() as u32
    );
    assert_eq!(
        proj_fit.image.height,
        ((420.0 + 2.0 * crate::fsm_graph::EDGE_CANVAS_OVERSCAN_PX) * 1.5_f64).round() as u32
    );
    assert!((proj_fit.camera.viewport_w - 960.0).abs() < 1e-3);
    assert!((proj_fit.camera.viewport_h - 420.0).abs() < 1e-3);
    let rebuilds_after_fit = ctrl.music_fsm_graph_layout_cache_rebuilds();

    // Wheel zoom around cursor keeps the world point beneath the cursor stationary.
    let pivot_x = 320.0_f32;
    let pivot_y = 180.0_f32;
    let world_x_before = (f64::from(pivot_x) - proj_fit.camera.pan_x) / proj_fit.camera.zoom;
    let world_y_before = (f64::from(pivot_y) - proj_fit.camera.pan_y) / proj_fit.camera.zoom;
    assert!(ctrl.wheel_zoom_music_fsm_graph(120.0, pivot_x, pivot_y));
    let proj_zoom = ctrl.music_fsm_graph_projection(1.5);
    assert!(proj_zoom.camera.zoom > proj_fit.camera.zoom);
    let world_x_after = (f64::from(pivot_x) - proj_zoom.camera.pan_x) / proj_zoom.camera.zoom;
    let world_y_after = (f64::from(pivot_y) - proj_zoom.camera.pan_y) / proj_zoom.camera.zoom;
    assert_eq!(proj_zoom.camera.pan_x.fract(), 0.0);
    assert_eq!(proj_zoom.camera.pan_y.fract(), 0.0);
    assert!(
        ((world_x_before - world_x_after) * proj_zoom.camera.zoom).abs() <= 0.5 + 1e-3,
        "world X drifted more than integer pan rounding: {world_x_before} vs {world_x_after}"
    );
    assert!(
        ((world_y_before - world_y_after) * proj_zoom.camera.zoom).abs() <= 0.5 + 1e-3,
        "world Y drifted more than integer pan rounding: {world_y_before} vs {world_y_after}"
    );

    // Zoom in / out / reset 100% / pan / fit all work cleanly.
    let z0 = ctrl.music_fsm_graph_zoom;
    assert!(ctrl.zoom_in_music_fsm_graph());
    assert!(ctrl.music_fsm_graph_zoom > z0);
    assert!(ctrl.zoom_out_music_fsm_graph());
    assert!((ctrl.music_fsm_graph_zoom - z0).abs() < 1e-3);

    assert!(ctrl.reset_music_fsm_graph_zoom());
    assert!((ctrl.music_fsm_graph_zoom - 1.0).abs() < 1e-4);

    // Exact 0.00 px release continuity on integer pan deltas + untouched world layout cache.
    let px0 = ctrl.music_fsm_graph_pan_x;
    let py0 = ctrl.music_fsm_graph_pan_y;
    let proj_before_pan = ctrl.music_fsm_graph_projection(1.5);
    let dx = 42.0_f32;
    let dy = -18.0_f32;
    assert!(ctrl.pan_music_fsm_graph_by(dx, dy));
    assert_eq!(ctrl.music_fsm_graph_pan_x, px0 + dx);
    assert_eq!(ctrl.music_fsm_graph_pan_y, py0 + dy);
    assert_eq!(ctrl.music_fsm_graph_pan_x.fract(), 0.0);
    assert_eq!(ctrl.music_fsm_graph_pan_y.fract(), 0.0);
    let proj_after_pan = ctrl.music_fsm_graph_projection(1.5);
    assert_eq!(proj_before_pan.layout.nodes, proj_after_pan.layout.nodes);
    assert_eq!(proj_before_pan.layout.edges, proj_after_pan.layout.edges);
    for (nb, na) in proj_before_pan
        .layout
        .nodes
        .iter()
        .zip(&proj_after_pan.layout.nodes)
    {
        let sb = proj_before_pan.camera.slint_node_screen_rect(nb);
        let sa = proj_after_pan.camera.slint_node_screen_rect(na);
        assert_eq!(sa.0 - sb.0, f64::from(dx));
        assert_eq!(sa.1 - sb.1, f64::from(dy));
    }
    for (eb, ea) in proj_before_pan
        .layout
        .edges
        .iter()
        .zip(&proj_after_pan.layout.edges)
    {
        let sb = proj_before_pan.camera.slint_chip_screen_center(eb);
        let sa = proj_after_pan.camera.slint_chip_screen_center(ea);
        assert_eq!(sa.0 - sb.0, f64::from(dx));
        assert_eq!(sa.1 - sb.1, f64::from(dy));
    }

    // Fit restores auto-fit mode.
    ctrl.fit_music_fsm_graph_to_viewport();
    assert!(!ctrl.music_fsm_graph_has_user_camera);
    let _ = ctrl.set_music_fsm_graph_viewport(1100.0, 440.0, 1.5);
    let _ = ctrl.music_fsm_graph_projection(1.5);

    // Cached world-space layout MUST NOT rebuild across pan, zoom, fit, or viewport resize.
    assert_eq!(
        ctrl.music_fsm_graph_layout_cache_rebuilds(),
        rebuilds_after_fit
    );

    // Zero dirty-state or Undo/Redo impact from any camera action.
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().current_revision, baseline_rev);

    // Rename, Undo, and Redo MUST invalidate and rebuild the layout cache.
    ctrl.select_music_fsm_graph_node("combat");
    ctrl.rename_selected_music_state("battle");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let _ = ctrl.music_fsm_graph_projection(1.5);
    let rebuilds_after_rename = ctrl.music_fsm_graph_layout_cache_rebuilds();
    assert!(rebuilds_after_rename > rebuilds_after_fit);

    ctrl.undo();
    let _ = ctrl.music_fsm_graph_projection(1.5);
    let rebuilds_after_undo = ctrl.music_fsm_graph_layout_cache_rebuilds();
    assert!(rebuilds_after_undo > rebuilds_after_rename);

    ctrl.redo();
    let _ = ctrl.music_fsm_graph_projection(1.5);
    assert!(ctrl.music_fsm_graph_layout_cache_rebuilds() > rebuilds_after_undo);
}
