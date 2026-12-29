use super::helpers::*;
use super::*;
use std::fs;

#[test]
fn desktop_controller_wav_diagnostic_lifecycle_missing_unsupported_then_fixed() {
    let root = temp_dir("wav-diag-lifecycle");
    let wav_path = root.join("raw/tone.wav");

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = root.join("diag.studio.json").to_string_lossy().into_owned();
    ctrl.save_project_as();

    ctrl.bus_form.id = "master".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();

    ctrl.sound_form = SoundFormState {
        id: "tone".to_string(),
        bus_id: "master".to_string(),
        source_path: "raw/tone.wav".to_string(),
        stem: "tone".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    // 1. Missing WAV reports actionable asset_source_missing, never placeholder invalid_wav_metadata.
    assert!(ctrl.diagnostics.iter().any(|d| {
        d.code == "asset_source_missing"
            && d.entity_id == "tone"
            && d.field_path == "assets.tone.source_path"
    }));
    assert!(
        !ctrl
            .diagnostics
            .iter()
            .any(|d| d.code == "invalid_wav_metadata")
    );

    // 2. Write IEEE float (non-PCM tag 3) WAV -> preflight surfaces unsupported_wav_format.
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_raw_wav(3, 1, 48_000, 32, 1024)).unwrap();
    ctrl.run_preflight();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "unsupported_wav_format" && d.entity_id == "tone")
    );

    // 3. Replace with valid 16-bit PCM WAV -> save_asset + run_preflight clears all diagnostics cleanly.
    fs::write(&wav_path, make_raw_wav(1, 1, 48_000, 16, 4_800)).unwrap();
    ctrl.asset_form = AssetFormState {
        stem: "tone".to_string(),
        source_path: "raw/tone.wav".to_string(),
    };
    ctrl.save_asset();
    ctrl.run_preflight();
    assert!(!ctrl.status_is_error);
    assert!(
        ctrl.diagnostics.is_empty(),
        "expected clean diagnostics after fixing WAV, got {:?}",
        ctrl.diagnostics
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_rejects_malformed_snapshot_inputs_and_surfaces_live_diagnostics() {
    let mut ctrl = DesktopController::new();
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.8".to_string(),
        send_target: "master".to_string(),
        send_gain: "0.5".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "sfx".to_string(),
        gain: "0.5".to_string(),
        filter_type_index: 2, // lowpass
        filter_frequency: "800".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error);
    ctrl.has_unsaved_changes = false;

    let before_errors = ctrl.snapshot.snapshots.clone();

    // Malformed bus override inputs (blank/non-numeric/non-finite) must error with zero mutation.
    let bad_filter_cases = [
        ("", 0, "", "", "", ""),
        ("bad_gain", 0, "", "", "", ""),
        ("NaN", 0, "", "", "", ""),
        ("0.5", 2, "", "", "", ""),
        ("0.5", 2, "bad_freq", "", "", ""),
        ("0.5", 2, "800", "bad_q", "", ""),
        ("0.5", 2, "800", "inf", "", ""),
        ("0.5", 10, "", "", "bad_time", ""),
        ("0.5", 10, "", "", "2.0", "bad_decay"),
    ];
    for (gain, mode, freq, q, rev_time, rev_decay) in bad_filter_cases {
        ctrl.select_snapshot_bus_override("underwater", "sfx");
        ctrl.snapshot_form.gain = gain.to_string();
        ctrl.snapshot_form.filter_type_index = mode;
        ctrl.snapshot_form.filter_frequency = freq.to_string();
        ctrl.snapshot_form.filter_q = q.to_string();
        ctrl.snapshot_form.filter_reverb_time = rev_time.to_string();
        ctrl.snapshot_form.filter_reverb_decay = rev_decay.to_string();
        ctrl.save_snapshot_bus_override();
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.snapshots, before_errors);
    }

    // Malformed send override inputs must error with zero mutation.
    for (target, mode, mult, gain) in [
        ("", 0, "0.5", "0.5"),
        ("master", 0, "", "0.5"),
        ("master", 0, "bad_mult", "0.5"),
        ("master", 0, "inf", "0.5"),
    ] {
        ctrl.select_snapshot_bus_override("underwater", "sfx");
        ctrl.snapshot_form.send_target = target.to_string();
        ctrl.snapshot_form.send_mode_index = mode;
        ctrl.snapshot_form.send_multiplier = mult.to_string();
        ctrl.snapshot_form.gain = gain.to_string();
        ctrl.save_snapshot_bus_send();
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.snapshots, before_errors);
    }

    // Adding a send override to a new bus in snapshot requires valid Gain.
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "master".to_string(),
        gain: String::new(),
        send_target: "sfx".to_string(),
        send_mode_index: 0,
        send_multiplier: "0.5".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_send();
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.snapshot.snapshots, before_errors);

    // Out-of-bounds filter frequency = 0 surfaces `invalid_snapshot_bus_filter`.
    ctrl.select_snapshot_bus_override("underwater", "sfx");
    ctrl.snapshot_form.filter_type_index = 2;
    ctrl.snapshot_form.filter_frequency = "0".to_string();
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.diagnostics.iter().any(|d| {
        d.code == "invalid_snapshot_bus_filter"
            && d.entity_type == "snapshot"
            && d.entity_id == "underwater"
    }));

    // Restore valid filter, then test invalid_snapshot_send_gain (multiplier = 5.0).
    ctrl.snapshot_form.filter_frequency = "800".to_string();
    ctrl.save_snapshot_bus_override();
    ctrl.snapshot_form.send_target = "master".to_string();
    ctrl.snapshot_form.send_mode_index = 0;
    ctrl.snapshot_form.send_multiplier = "5.0".to_string();
    ctrl.save_snapshot_bus_send();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.diagnostics.iter().any(|d| {
        d.code == "invalid_snapshot_send_gain"
            && d.entity_type == "snapshot"
            && d.entity_id == "underwater"
    }));

    // Self-send surfaces `self_bus_send`.
    ctrl.snapshot_form.send_target = "sfx".to_string();
    ctrl.snapshot_form.send_multiplier = "0.5".to_string();
    ctrl.save_snapshot_bus_send();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "self_bus_send" && d.entity_id == "underwater")
    );

    // Unknown target bus surfaces `unknown_bus_reference`.
    ctrl.snapshot_form.send_target = "missing_bus".to_string();
    ctrl.save_snapshot_bus_send();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "unknown_bus_reference" && d.entity_id == "underwater")
    );

    // Snapshot-introduced cycle (master -> sfx while sfx -> master) surfaces `cyclic_bus_send`.
    ctrl.delete_snapshot_bus_send("sfx");
    ctrl.delete_snapshot_bus_send("missing_bus");
    ctrl.snapshot_form.send_target = "master".to_string();
    ctrl.snapshot_form.send_multiplier = "1.0".to_string();
    ctrl.save_snapshot_bus_send();
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "master".to_string(),
        gain: "1.0".to_string(),
        send_target: "sfx".to_string(),
        send_mode_index: 0,
        send_multiplier: "0.5".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_send();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "cyclic_bus_send" && d.entity_id == "underwater")
    );
}

#[test]
fn desktop_controller_rejects_malformed_sound_m3_inputs_and_surfaces_live_diagnostics() {
    let root = temp_dir("sound-m3-diags");
    let wav_path = root.join("raw/tone.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

    let proj_path = root.join("sound_m3_diags.studio.json");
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

    ctrl.bus_form = BusFormState {
        id: "music".to_string(),
        gain: "0.8".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        sidechain_enabled: true,
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "ambience".to_string(),
        gain: "0.8".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        sidechain_enabled: true,
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "1.0".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.sound_form = SoundFormState {
        id: "tone".to_string(),
        bus_id: "sfx".to_string(),
        source_path: "raw/tone.wav".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);
    ctrl.has_unsaved_changes = false;

    let before_sounds = ctrl.snapshot.sounds.clone();

    // Malformed numeric inputs and malformed comma-separated targets must error with zero mutation.
    let malformed_cases = [
        ("music", "bad_int", 0, 0, 0, "", "", ""),
        ("music", "NaN", 0, 0, 0, "", "", ""),
        ("music", "inf", 0, 0, 0, "", "", ""),
        (",", "", 0, 0, 0, "", "", ""),
        ("music,", "", 0, 0, 0, "", "", ""),
        (",music", "", 0, 0, 0, "", "", ""),
        ("music, , ambience", "", 0, 0, 0, "", "", ""),
        ("", "", 3, 0, 0, "bad_ref", "", ""),
        ("", "", 3, 0, 0, "1.0", "bad_max", ""),
        ("", "", 3, 0, 0, "1.0", "100", "inf"),
        ("", "", 3, 99, 0, "", "", ""),
        ("", "", 3, 0, 99, "", "", ""),
        ("", "", 99, 0, 0, "", "", ""),
    ];

    for (targets, intensity, mode, dist, pan, ref_d, max_d, rolloff) in malformed_cases {
        ctrl.select_sound("tone");
        ctrl.sound_form.ducking_enabled = true;
        ctrl.sound_form.ducking_targets = targets.to_string();
        ctrl.sound_form.ducking_intensity = intensity.to_string();
        ctrl.sound_form.spatial_mode_index = mode;
        ctrl.sound_form.spatial_distance_model_index = dist;
        ctrl.sound_form.spatial_panning_model_index = pan;
        ctrl.sound_form.spatial_ref_distance = ref_d.to_string();
        ctrl.sound_form.spatial_max_distance = max_d.to_string();
        ctrl.sound_form.spatial_rolloff_factor = rolloff.to_string();
        ctrl.save_sound();
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.sounds, before_sounds);
    }

    // Hidden invalid inputs must be ignored when ducking is unchecked and spatial is not custom.
    ctrl.select_sound("tone");
    ctrl.sound_form.ducking_enabled = false;
    ctrl.sound_form.ducking_targets = "music,".to_string();
    ctrl.sound_form.ducking_intensity = "bad".to_string();
    ctrl.sound_form.spatial_mode_index = 2; // enabled (true)
    ctrl.sound_form.spatial_ref_distance = "bad".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Live diagnostic errors: ducking_target_sidechain_disabled + invalid_ducking_config + self_sound_tail + invalid_spatial_config
    ctrl.select_sound("tone");
    ctrl.sound_form.tail = "tone".to_string();
    ctrl.sound_form.ducking_enabled = true;
    ctrl.sound_form.ducking_targets = "master".to_string(); // master has sidechain disabled
    ctrl.sound_form.ducking_intensity = "-0.2".to_string();
    ctrl.sound_form.spatial_mode_index = 3;
    ctrl.sound_form.spatial_ref_distance = "50".to_string();
    ctrl.sound_form.spatial_max_distance = "10".to_string(); // < ref_distance
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);
    for expected_code in [
        "ducking_target_sidechain_disabled",
        "invalid_ducking_config",
        "self_sound_tail",
        "invalid_spatial_config",
    ] {
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == expected_code && d.entity_id == "tone"),
            "missing diagnostic {expected_code}: {:?}",
            ctrl.diagnostics
        );
    }

    // Unknown tail sound surfaces unknown_sound_reference.
    ctrl.sound_form.tail = "missing_tail".to_string();
    ctrl.save_sound();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "unknown_sound_reference" && d.entity_id == "tone")
    );

    // Live diagnostic warnings: ghost_ducking_risk, ducking_multi_target_intensity_quirk, shadowed_has_panner.
    ctrl.snapshot_form = SnapshotFormState {
        id: "mute_sfx".to_string(),
        bus_id: "sfx".to_string(),
        gain: "0".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error);

    ctrl.select_sound("tone");
    ctrl.sound_form.tail.clear();
    ctrl.sound_form.has_panner = true;
    ctrl.sound_form.ducking_enabled = true;
    ctrl.sound_form.ducking_targets = "music, ambience".to_string();
    ctrl.sound_form.ducking_intensity = "0.5".to_string();
    ctrl.sound_form.spatial_mode_index = 2; // enabled (true) -> shadows hasPanner
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);

    for expected_warning in [
        "ghost_ducking_risk",
        "ducking_multi_target_intensity_quirk",
        "shadowed_has_panner",
    ] {
        assert!(
            ctrl.diagnostics.iter().any(|d| {
                d.severity == "warning" && d.code == expected_warning && d.entity_id == "tone"
            }),
            "missing warning {expected_warning}: {:?}",
            ctrl.diagnostics
        );
    }

    // Spatial disabled (false) + hasPanner = true must NOT emit shadowed_has_panner.
    ctrl.sound_form.spatial_mode_index = 1; // disabled (false)
    ctrl.save_sound();
    assert!(
        !ctrl
            .diagnostics
            .iter()
            .any(|d| d.code == "shadowed_has_panner")
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_undo_redo_syncs_dirty_state_forms_and_diagnostics() {
    let root = temp_dir("undo-redo-sync");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();
    let proj_path = root.join("history.studio.json");

    let mut ctrl = DesktopController::new();
    assert!(!ctrl.has_unsaved_changes);
    assert!(!ctrl.history_state().can_undo);
    assert!(!ctrl.history_state().can_redo);

    // Empty stack calls return clean info banners without panicking or dirtying.
    ctrl.undo();
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.status_banner, "Nothing to undo.");
    assert!(!ctrl.has_unsaved_changes);

    ctrl.redo();
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.status_banner, "Nothing to redo.");
    assert!(!ctrl.has_unsaved_changes);

    // Author initial baseline and save -> clean saved baseline.
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.sound_form = SoundFormState {
        id: "ping".to_string(),
        bus_id: "master".to_string(),
        source_path: wav_path.to_string_lossy().into_owned(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(!ctrl.has_unsaved_changes);

    // Edit 1: metadata update -> dirty, can_undo.
    ctrl.project_name_input = "Edited Name".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);
    assert!(ctrl.history_state().can_undo);
    assert_eq!(
        ctrl.history_state().undo_label.as_deref(),
        Some("Update project metadata")
    );

    // Edit 2: update bus gain to an invalid negative value to also verify diagnostics restore.
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "-0.5".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert!(ctrl.has_unsaved_changes);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "invalid_bus_gain" && d.entity_id == "master")
    );

    // Edit 3: add an extra bus 'sfx' while selecting it.
    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.75".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert_eq!(ctrl.snapshot.buses.len(), 2);

    // Undo Edit 3 -> 'sfx' disappears, form reconciles back to 'master', still dirty.
    ctrl.undo();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.status_banner.starts_with("Undid:"));
    assert_eq!(ctrl.snapshot.buses.len(), 1);
    assert_eq!(ctrl.bus_form.id, "master");
    assert_eq!(ctrl.bus_form.gain, "-0.5");
    assert!(ctrl.has_unsaved_changes);
    assert!(ctrl.history_state().can_redo);

    // Undo Edit 2 -> bus gain restored to 1, invalid_bus_gain diagnostic cleared, still dirty.
    ctrl.undo();
    assert_eq!(ctrl.bus_form.gain, "1");
    assert!(
        !ctrl
            .diagnostics
            .iter()
            .any(|d| d.code == "invalid_bus_gain")
    );
    assert!(ctrl.has_unsaved_changes);

    // Undo Edit 1 -> back at saved revision -> has_unsaved_changes clears cleanly!
    ctrl.undo();
    assert_eq!(ctrl.project_name_input, "Untitled Project");
    assert!(!ctrl.has_unsaved_changes);
    assert!(!ctrl.history_state().is_dirty_from_saved);
    assert!(ctrl.history_state().can_redo);

    // Redo Edit 1 -> re-dirties and restores project name.
    ctrl.redo();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.status_banner.starts_with("Redid:"));
    assert_eq!(ctrl.project_name_input, "Edited Name");
    assert!(ctrl.has_unsaved_changes);

    // Pending unsaved-changes prompt blocks undo/redo until resolved.
    ctrl.request_new_project();
    assert!(ctrl.pending_unsaved_action.is_some());
    let rev_before = ctrl.history_state().current_revision;
    ctrl.undo();
    assert_eq!(ctrl.history_state().current_revision, rev_before);
    assert!(ctrl.status_banner.contains("pending unsaved-changes"));
    ctrl.redo();
    assert_eq!(ctrl.history_state().current_revision, rev_before);
    ctrl.confirm_unsaved_cancel();

    // Redo remaining edits -> 'sfx' and invalid bus gain return cleanly.
    ctrl.redo();
    assert_eq!(ctrl.bus_form.gain, "-0.5");
    ctrl.redo();
    assert_eq!(ctrl.snapshot.buses.len(), 2);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_navigate_to_diagnostic_routes_selects_and_clears_active_filter() {
    let root = temp_dir("diag-nav");
    let missing_wav = root.join("raw/missing.wav");

    let mut ctrl = DesktopController::new();
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bus_form = BusFormState {
        id: "bad_bus".to_string(),
        gain: "-1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    // Sound with missing WAV + invalid tail reference.
    ctrl.sound_form = SoundFormState {
        id: "bad_sound".to_string(),
        bus_id: "master".to_string(),
        source_path: missing_wav.to_string_lossy().into_owned(),
        bank_id: "core".to_string(),
        tail: "bad_sound".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    // Empty bank triggers `empty_bank` warning.
    ctrl.bank_form = BankFormState {
        id: "empty_b".to_string(),
        sounds: String::new(),
    };
    ctrl.save_bank();

    // Snapshot with two bus overrides and a send override error on 'master' -> 'ghost_target'.
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "bad_bus".to_string(),
        gain: "0.8".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "master".to_string(),
        gain: "-0.2".to_string(),
        send_target: "ghost_target".to_string(),
        send_mode_index: SNAP_SEND_MODE_MULTIPLY,
        send_multiplier: "9.0".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.save_snapshot_bus_send();

    // Multi-action event where action #1 (index 1) has `cancel_pending_stop_active_voices_quirk`.
    ctrl.event_form = EventFormState {
        id: "combo_evt".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "bad_sound".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();
    ctrl.event_form = EventFormState {
        id: "combo_evt".to_string(),
        action_index: EVENT_ACTION_CANCEL_PENDING_INDEX,
        target_tags: "ui".to_string(),
        stop_active_voices_index: CANCEL_STOP_ACTIVE_FALSE_INDEX,
        ..EventFormState::default()
    };
    ctrl.add_event_action();

    ctrl.run_preflight();
    ctrl.has_unsaved_changes = false;

    // Pre-seed filters that hide targets; navigation must clear only the target tab's filter.
    ctrl.set_bus_filter("only_unrelated");
    ctrl.set_sound_filter("only_unrelated");
    ctrl.set_bank_filter("only_unrelated");
    ctrl.set_snapshot_filter("only_unrelated");
    ctrl.set_event_filter("only_unrelated");
    ctrl.set_asset_filter("only_unrelated");

    // 1. Bus diagnostic
    let bus_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_type == "bus" && d.entity_id == "bad_bus")
        .expect("expected bus diagnostic");
    ctrl.navigate_to_diagnostic(bus_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert_eq!(ctrl.bus_form.id, "bad_bus");
    assert!(ctrl.bus_filter.is_empty());
    assert_eq!(ctrl.sound_filter, "only_unrelated");

    // 2. Sound diagnostic
    let sound_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_type == "sound" && d.entity_id == "bad_sound")
        .expect("expected sound diagnostic");
    ctrl.navigate_to_diagnostic(sound_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.sound_form.id, "bad_sound");
    assert!(ctrl.sound_filter.is_empty());

    // 3. Bank diagnostic
    let bank_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_type == "bank" && d.entity_id == "empty_b")
        .expect("expected bank diagnostic");
    ctrl.navigate_to_diagnostic(bank_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_BANKS);
    assert_eq!(ctrl.bank_form.id, "empty_b");
    assert!(ctrl.bank_filter.is_empty());

    // 4. Snapshot send diagnostic -> selects snapshot, bus override 'master', and send target 'ghost_target'
    let snap_send_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| {
            d.entity_type == "snapshot"
                && d.entity_id == "underwater"
                && d.field_path == "snapshots.underwater.buses.master.sends.ghost_target"
        })
        .expect("expected snapshot send diagnostic");
    ctrl.navigate_to_diagnostic(snap_send_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
    assert_eq!(ctrl.snapshot_form.id, "underwater");
    assert_eq!(ctrl.snapshot_form.bus_id, "master");
    assert_eq!(ctrl.snapshot_form.send_target, "ghost_target");
    assert!(ctrl.snapshot_filter.is_empty());

    // 5. Event action[1] diagnostic -> selects event and action index 1
    let evt_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| {
            d.entity_type == "event"
                && d.entity_id == "combo_evt"
                && d.code == "cancel_pending_stop_active_voices_quirk"
        })
        .expect("expected cancel_pending quirk diagnostic");
    ctrl.navigate_to_diagnostic(evt_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_EVENTS);
    assert_eq!(ctrl.event_form.id, "combo_evt");
    assert_eq!(ctrl.event_form.selected_action_index, Some(1));
    assert_eq!(
        ctrl.event_form.action_index,
        EVENT_ACTION_CANCEL_PENDING_INDEX
    );
    assert!(ctrl.event_filter.is_empty());

    // 6. Asset diagnostic
    let asset_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_type == "asset" && d.entity_id == "bad_sound")
        .expect("expected asset diagnostic");
    ctrl.navigate_to_diagnostic(asset_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_ASSETS);
    assert_eq!(ctrl.asset_form.stem, "bad_sound");
    assert!(ctrl.asset_filter.is_empty());

    // 7. Synthetic Project / WavAsset / stale / out-of-bounds diagnostics behave gracefully
    ctrl.diagnostics.push(DiagnosticView {
        severity: "error".to_string(),
        code: "ram_quota_breach".to_string(),
        entity_type: "project".to_string(),
        entity_id: "project".to_string(),
        field_path: "export_settings.ram_quota_mb".to_string(),
        message: "RAM quota exceeded.".to_string(),
    });
    let proj_idx = ctrl.diagnostics.len() - 1;
    ctrl.navigate_to_diagnostic(proj_idx);
    assert_eq!(ctrl.active_tab, TAB_EXPORT);
    assert!(ctrl.status_banner.contains("ram_quota_breach"));

    ctrl.diagnostics.push(DiagnosticView {
        severity: "warning".to_string(),
        code: "stale_bus_diag".to_string(),
        entity_type: "bus".to_string(),
        entity_id: "nonexistent_bus".to_string(),
        field_path: "buses.nonexistent_bus.gain".to_string(),
        message: "Stale diagnostic.".to_string(),
    });
    let stale_idx = ctrl.diagnostics.len() - 1;
    ctrl.navigate_to_diagnostic(stale_idx);
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert!(!ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("nonexistent_bus"));

    ctrl.navigate_to_diagnostic(9999);
    assert!(!ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("no longer active"));
    assert!(!ctrl.has_unsaved_changes);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn explorer_select_switches_domain_and_populates_forms() {
    let root = temp_dir("explorer-select");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

    let proj_path = root.join("explorer_select.studio.json");
    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "sfx_bus".to_string(),
        gain: "0.8".to_string(),
        sidechain_enabled: true,
        filter_type_index: 1,
        filter_frequency: "1400".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.sound_form = SoundFormState {
        id: "ping_sfx".to_string(),
        bus_id: "sfx_bus".to_string(),
        source_path: "raw/ping.wav".to_string(),
        stem: "ping_asset".to_string(),
        bank_id: "combat_bank".to_string(),
        priority_index: 1,
        is_loop: true,
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    ctrl.snapshot_form = SnapshotFormState {
        id: "battle_mix".to_string(),
        bus_id: "sfx_bus".to_string(),
        gain: "0.65".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();

    ctrl.event_form = EventFormState {
        id: "evt_ping".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "ping_sfx".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    for tab in [
        TAB_BUSES,
        TAB_SOUNDS,
        TAB_BANKS,
        TAB_SNAPSHOTS,
        TAB_EVENTS,
        TAB_ASSETS,
    ] {
        ctrl.set_explorer_section_expanded(tab, false);
    }

    ctrl.explorer_select_bus("sfx_bus");
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert!(ctrl.explorer_buses_expanded);
    assert_eq!(ctrl.bus_form.id, "sfx_bus");
    assert_eq!(ctrl.bus_form.gain, "0.8");
    assert!(ctrl.bus_form.sidechain_enabled);
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("sfx_bus")
    );

    ctrl.explorer_select_sound("ping_sfx");
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert!(ctrl.explorer_sounds_expanded);
    assert_eq!(ctrl.sound_form.id, "ping_sfx");
    assert_eq!(ctrl.sound_form.stem, "ping_asset");
    assert!(ctrl.sound_form.is_loop);
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("ping_sfx")
    );

    ctrl.explorer_select_bank("combat_bank");
    assert_eq!(ctrl.active_tab, TAB_BANKS);
    assert!(ctrl.explorer_banks_expanded);
    assert_eq!(ctrl.bank_form.id, "combat_bank");
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("combat_bank")
    );

    ctrl.explorer_select_snapshot("battle_mix");
    assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
    assert!(ctrl.explorer_snapshots_expanded);
    assert_eq!(ctrl.snapshot_form.id, "battle_mix");
    assert_eq!(ctrl.snapshot_form.bus_id, "sfx_bus");
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("battle_mix")
    );

    ctrl.explorer_select_event("evt_ping");
    assert_eq!(ctrl.active_tab, TAB_EVENTS);
    assert!(ctrl.explorer_events_expanded);
    assert_eq!(ctrl.event_form.id, "evt_ping");
    assert_eq!(ctrl.event_form.target, "ping_sfx");
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("evt_ping")
    );

    ctrl.explorer_select_asset("ping_asset");
    assert_eq!(ctrl.active_tab, TAB_ASSETS);
    assert!(ctrl.explorer_assets_expanded);
    assert_eq!(ctrl.asset_form.stem, "ping_asset");
    assert_eq!(ctrl.asset_form.source_path, "raw/ping.wav");
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("ping_asset")
    );

    ctrl.start_new_entity(TAB_EXPORT);
    assert_eq!(ctrl.active_tab, TAB_EXPORT);
    assert_eq!(ctrl.selected_explorer_entity_id(), None);
    assert!(!ctrl.has_unsaved_changes);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn explorer_quick_new_switches_domain_and_resets_forms_without_marking_dirty() {
    let root = temp_dir("explorer-quick-new");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

    let proj_path = root.join("quick_new.studio.json");
    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();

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

    ctrl.snapshot_form = SnapshotFormState {
        id: "quiet".to_string(),
        bus_id: "master".to_string(),
        gain: "0.4".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();

    ctrl.event_form = EventFormState {
        id: "play_ping".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "ping".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);
    let saved_rev = ctrl.history_state().current_revision;

    for tab in [
        TAB_BUSES,
        TAB_SOUNDS,
        TAB_BANKS,
        TAB_SNAPSHOTS,
        TAB_EVENTS,
        TAB_ASSETS,
    ] {
        ctrl.set_explorer_section_expanded(tab, false);
    }

    ctrl.start_new_entity(TAB_BUSES);
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert!(ctrl.explorer_buses_expanded);
    assert!(ctrl.bus_form.id.is_empty());
    assert_eq!(ctrl.bus_form.gain, "1.0");
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().current_revision, saved_rev);

    ctrl.start_new_entity(TAB_SOUNDS);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert!(ctrl.explorer_sounds_expanded);
    assert!(ctrl.sound_form.id.is_empty());
    assert_eq!(ctrl.sound_form.bus_id, "master");
    assert!(!ctrl.has_unsaved_changes);

    ctrl.start_new_entity(TAB_BANKS);
    assert_eq!(ctrl.active_tab, TAB_BANKS);
    assert!(ctrl.explorer_banks_expanded);
    assert!(ctrl.bank_form.id.is_empty());
    assert!(ctrl.bank_form.sounds.is_empty());
    assert!(!ctrl.has_unsaved_changes);

    ctrl.start_new_entity(TAB_SNAPSHOTS);
    assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
    assert!(ctrl.explorer_snapshots_expanded);
    assert!(ctrl.snapshot_form.id.is_empty());
    assert_eq!(ctrl.snapshot_form.bus_id, "master");
    assert!(!ctrl.has_unsaved_changes);

    ctrl.start_new_entity(TAB_EVENTS);
    assert_eq!(ctrl.active_tab, TAB_EVENTS);
    assert!(ctrl.explorer_events_expanded);
    assert!(ctrl.event_form.id.is_empty());
    assert_eq!(ctrl.event_form.selected_action_index, None);
    assert!(!ctrl.has_unsaved_changes);

    ctrl.start_new_entity(TAB_ASSETS);
    assert_eq!(ctrl.active_tab, TAB_ASSETS);
    assert!(ctrl.explorer_assets_expanded);
    assert!(ctrl.asset_form.stem.is_empty());
    assert!(ctrl.asset_form.source_path.is_empty());
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().current_revision, saved_rev);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn explorer_section_collapse_filter_and_diagnostics_dock_toggle() {
    let mut ctrl = DesktopController::new();
    assert!(ctrl.explorer_buses_expanded);
    assert!(ctrl.explorer_sounds_expanded);
    assert!(ctrl.explorer_banks_expanded);
    assert!(ctrl.explorer_snapshots_expanded);
    assert!(ctrl.explorer_events_expanded);
    assert!(ctrl.explorer_assets_expanded);
    assert_eq!(ctrl.diagnostics_dock_expanded, !ctrl.diagnostics.is_empty());

    for tab in [
        TAB_BUSES,
        TAB_SOUNDS,
        TAB_BANKS,
        TAB_SNAPSHOTS,
        TAB_EVENTS,
        TAB_ASSETS,
    ] {
        ctrl.toggle_explorer_section(tab);
    }
    assert!(!ctrl.explorer_buses_expanded);
    assert!(!ctrl.explorer_sounds_expanded);
    assert!(!ctrl.explorer_banks_expanded);
    assert!(!ctrl.explorer_snapshots_expanded);
    assert!(!ctrl.explorer_events_expanded);
    assert!(!ctrl.explorer_assets_expanded);

    ctrl.set_diagnostics_dock_expanded(false);
    assert!(!ctrl.diagnostics_dock_expanded);
    ctrl.toggle_diagnostics_dock();
    assert!(ctrl.diagnostics_dock_expanded);
    ctrl.set_diagnostics_dock_expanded(false);
    assert!(!ctrl.diagnostics_dock_expanded);

    // Preflight diagnostics auto-expand the Diagnostics Dock.
    ctrl.run_preflight();
    assert!(!ctrl.diagnostics.is_empty());
    assert!(ctrl.diagnostics_dock_expanded);

    // Explorer quick filter filters across domains without marking dirty.
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bus_form = BusFormState {
        id: "ambience_bus".to_string(),
        gain: "0.7".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.set_explorer_filter("AMBIENCE");
    assert_eq!(ctrl.explorer_buses().len(), 1);
    assert_eq!(ctrl.explorer_buses()[0].id, "ambience_bus");

    ctrl.clear_explorer_filter();
    assert_eq!(ctrl.explorer_buses().len(), 2);

    ctrl.set_explorer_filter("foo");
    ctrl.new_project();
    assert!(ctrl.explorer_filter.is_empty());
    assert_eq!(ctrl.diagnostics_dock_expanded, !ctrl.diagnostics.is_empty());
}

#[test]
fn diagnostic_navigation_expands_explorer_clears_hiding_filters_and_syncs_selection() {
    let root = temp_dir("diag-explorer-sync");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

    let proj_path = root.join("diag_sync.studio.json");
    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    // Sound with self-referential tail triggers a preflight diagnostic on the sound entity.
    ctrl.sound_form = SoundFormState {
        id: "bad_tail_snd".to_string(),
        bus_id: "master".to_string(),
        source_path: "raw/ping.wav".to_string(),
        bank_id: "core".to_string(),
        tail: "bad_tail_snd".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    ctrl.run_preflight();
    assert!(ctrl.diagnostics_dock_expanded);
    let sound_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_type == "sound" && d.entity_id == "bad_tail_snd")
        .expect("self-referential tail should emit a sound diagnostic");

    // Collapse Sounds section and set hiding per-tab & explorer filters.
    ctrl.set_explorer_section_expanded(TAB_SOUNDS, false);
    ctrl.set_sound_filter("unrelated_query");
    ctrl.set_explorer_filter("unrelated_query");
    ctrl.active_tab = TAB_EXPORT;

    ctrl.navigate_to_diagnostic(sound_diag_idx);

    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert!(ctrl.explorer_sounds_expanded);
    assert!(ctrl.sound_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());
    assert_eq!(ctrl.sound_form.id, "bad_tail_snd");
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("bad_tail_snd")
    );
    assert!(!ctrl.has_unsaved_changes);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_safe_rename_all_five_domains_updates_references_follows_selection_and_undoes()
{
    let root = temp_dir("m53-safe-rename-all");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

    let proj_path = root.join("rename_all.studio.json");
    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();

    // Buses: master, reverb_aux, sfx (send -> reverb_aux, sidechain enabled)
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "reverb_aux".to_string(),
        gain: "0.8".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.9".to_string(),
        send_target: "reverb_aux".to_string(),
        send_gain: "0.4".to_string(),
        sidechain_enabled: true,
        ..BusFormState::default()
    };
    ctrl.save_bus();

    // Sounds: ping_tail and ping (bus=sfx, bank=core, tail=ping_tail, ducking=sfx)
    ctrl.sound_form = SoundFormState {
        id: "ping_tail".to_string(),
        bus_id: "sfx".to_string(),
        source_path: "raw/ping.wav".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    ctrl.sound_form = SoundFormState {
        id: "ping".to_string(),
        bus_id: "sfx".to_string(),
        source_path: "raw/ping.wav".to_string(),
        bank_id: "core".to_string(),
        tail: "ping_tail".to_string(),
        ducking_enabled: true,
        ducking_targets: "sfx".to_string(),
        ducking_intensity: "0.6".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    // Snapshot: underwater overriding sfx gain + send reverb_aux
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "sfx".to_string(),
        gain: "0.35".to_string(),
        send_target: "reverb_aux".to_string(),
        send_mode_index: SNAP_SEND_MODE_MULTIPLY,
        send_multiplier: "1.5".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.save_snapshot_bus_send();

    // Events: play_ping (play/stop ping, set_mixer_state/add_mixer_modifier underwater, load/unload core)
    ctrl.event_form = EventFormState {
        id: "play_ping".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "ping".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();

    ctrl.event_form.action_index = EVENT_ACTION_STOP_INDEX;
    ctrl.event_form.target = "ping".to_string();
    ctrl.add_event_action();

    ctrl.event_form.action_index = EVENT_ACTION_SET_MIXER_STATE_INDEX;
    ctrl.event_form.snapshot_name = "underwater".to_string();
    ctrl.add_event_action();

    ctrl.event_form.action_index = EVENT_ACTION_ADD_MIXER_MODIFIER_INDEX;
    ctrl.event_form.snapshot_name = "underwater".to_string();
    ctrl.event_form.modifier_id = "water_mod".to_string();
    ctrl.add_event_action();

    ctrl.event_form.action_index = EVENT_ACTION_LOAD_BANK_INDEX;
    ctrl.event_form.target = "core".to_string();
    ctrl.add_event_action();

    ctrl.event_form.action_index = EVENT_ACTION_UNLOAD_BANK_INDEX;
    ctrl.event_form.target = "core".to_string();
    ctrl.add_event_action();

    ctrl.reset_event_form();
    ctrl.event_form = EventFormState {
        id: "trigger_combo".to_string(),
        action_index: EVENT_ACTION_TRIGGER_EVENT_INDEX,
        target: "play_ping".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    // 1. Bus rename: sfx -> combat_sfx (4 refs: 2 sounds.bus_id + 1 ducking.target + 1 snapshot.buses)
    ctrl.active_tab = TAB_BUSES;
    ctrl.select_bus("sfx");
    assert_eq!(ctrl.active_bus_id(), Some("sfx"));
    assert_eq!(ctrl.selected_explorer_entity_id().as_deref(), Some("sfx"));
    ctrl.set_bus_filter("only_other");
    ctrl.set_explorer_filter("only_other");
    ctrl.bus_rename_input = "combat_sfx".to_string();
    ctrl.rename_selected_bus("combat_sfx");

    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert!(ctrl.bus_rename_input.is_empty());
    assert!(ctrl.bus_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());
    assert_eq!(ctrl.bus_form.id, "combat_sfx");
    assert_eq!(ctrl.active_bus_id(), Some("combat_sfx"));
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("combat_sfx")
    );
    assert_eq!(
        ctrl.status_banner,
        "Renamed bus 'sfx' -> 'combat_sfx' (updated 4 references)."
    );
    assert_eq!(ctrl.sound_form.bus_id, "combat_sfx");
    assert_eq!(ctrl.snapshot_form.bus_id, "combat_sfx");
    assert!(
        ctrl.snapshot
            .sounds
            .iter()
            .all(|s| s.bus_id.as_deref() == Some("combat_sfx"))
    );
    assert!(
        ctrl.snapshot
            .snapshots
            .iter()
            .find(|s| s.id == "underwater")
            .is_some_and(|s| s.bus_overrides.iter().any(|bo| bo.bus_id == "combat_sfx"))
    );

    ctrl.undo();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.bus_form.id, "sfx");
    assert_eq!(ctrl.selected_explorer_entity_id().as_deref(), Some("sfx"));
    assert!(
        ctrl.snapshot
            .sounds
            .iter()
            .all(|s| s.bus_id.as_deref() == Some("sfx"))
    );

    ctrl.redo();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.bus_form.id, "combat_sfx");
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("combat_sfx")
    );
    assert!(
        ctrl.snapshot
            .sounds
            .iter()
            .all(|s| s.bus_id.as_deref() == Some("combat_sfx"))
    );

    // 2. Sound rename: ping -> laser_ping (3 refs: bank.sounds[0], event play, event stop)
    ctrl.active_tab = TAB_SOUNDS;
    ctrl.select_sound("ping");
    assert_eq!(ctrl.active_sound_id(), Some("ping"));
    ctrl.set_sound_filter("only_other");
    ctrl.set_explorer_filter("only_other");
    ctrl.sound_rename_input = "laser_ping".to_string();
    ctrl.rename_selected_sound("laser_ping");

    assert!(!ctrl.status_is_error);
    assert!(ctrl.sound_rename_input.is_empty());
    assert!(ctrl.sound_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());
    assert_eq!(ctrl.sound_form.id, "laser_ping");
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("laser_ping")
    );
    assert_eq!(
        ctrl.status_banner,
        "Renamed sound 'ping' -> 'laser_ping' (updated 3 references)."
    );
    assert!(
        ctrl.snapshot
            .banks
            .iter()
            .find(|b| b.id == "core")
            .is_some_and(|b| b.sounds.iter().any(|s| s == "laser_ping"))
    );

    ctrl.undo();
    assert_eq!(ctrl.sound_form.id, "ping");
    assert_eq!(ctrl.selected_explorer_entity_id().as_deref(), Some("ping"));
    ctrl.redo();
    assert_eq!(ctrl.sound_form.id, "laser_ping");

    // 3. Bank rename: core -> sfx_bank (2 refs: load_bank, unload_bank)
    ctrl.active_tab = TAB_BANKS;
    ctrl.select_bank("core");
    assert_eq!(ctrl.active_bank_id(), Some("core"));
    ctrl.set_bank_filter("only_other");
    ctrl.set_explorer_filter("only_other");
    ctrl.bank_rename_input = "sfx_bank".to_string();
    ctrl.rename_selected_bank("sfx_bank");

    assert!(!ctrl.status_is_error);
    assert!(ctrl.bank_rename_input.is_empty());
    assert!(ctrl.bank_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());
    assert_eq!(ctrl.bank_form.id, "sfx_bank");
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("sfx_bank")
    );
    assert_eq!(
        ctrl.status_banner,
        "Renamed bank 'core' -> 'sfx_bank' (updated 2 references)."
    );
    assert_eq!(ctrl.sound_form.bank_id, "sfx_bank");

    ctrl.undo();
    assert_eq!(ctrl.bank_form.id, "core");
    ctrl.redo();
    assert_eq!(ctrl.bank_form.id, "sfx_bank");

    // 4. Snapshot rename: underwater -> submerged (2 refs: set_mixer_state, add_mixer_modifier)
    ctrl.active_tab = TAB_SNAPSHOTS;
    ctrl.select_snapshot("underwater");
    assert_eq!(ctrl.active_snapshot_id(), Some("underwater"));
    ctrl.set_snapshot_filter("only_other");
    ctrl.set_explorer_filter("only_other");
    ctrl.snapshot_rename_input = "submerged".to_string();
    ctrl.rename_selected_snapshot("submerged");

    assert!(!ctrl.status_is_error);
    assert!(ctrl.snapshot_rename_input.is_empty());
    assert!(ctrl.snapshot_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());
    assert_eq!(ctrl.snapshot_form.id, "submerged");
    assert_eq!(ctrl.active_snapshot_id(), Some("submerged"));
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("submerged")
    );
    assert_eq!(
        ctrl.status_banner,
        "Renamed snapshot 'underwater' -> 'submerged' (updated 2 references)."
    );

    ctrl.undo();
    assert_eq!(ctrl.snapshot_form.id, "underwater");
    ctrl.redo();
    assert_eq!(ctrl.snapshot_form.id, "submerged");

    // 5. Event rename: play_ping -> fire_laser (1 ref: trigger_combo -> trigger_event)
    ctrl.active_tab = TAB_EVENTS;
    ctrl.select_event("play_ping");
    assert_eq!(ctrl.active_event_id(), Some("play_ping"));
    ctrl.set_event_filter("only_other");
    ctrl.set_explorer_filter("only_other");
    ctrl.event_rename_input = "fire_laser".to_string();
    ctrl.rename_selected_event("fire_laser");

    assert!(!ctrl.status_is_error);
    assert!(ctrl.event_rename_input.is_empty());
    assert!(ctrl.event_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());
    assert_eq!(ctrl.event_form.id, "fire_laser");
    assert_eq!(ctrl.active_event_id(), Some("fire_laser"));
    assert_eq!(
        ctrl.selected_explorer_entity_id().as_deref(),
        Some("fire_laser")
    );
    assert_eq!(
        ctrl.status_banner,
        "Renamed event 'play_ping' -> 'fire_laser' (updated 1 reference)."
    );
    assert!(
        ctrl.snapshot
            .events
            .iter()
            .find(|e| e.id == "trigger_combo")
            .is_some_and(|e| e.actions[0].target == "fire_laser")
    );

    ctrl.undo();
    assert_eq!(ctrl.event_form.id, "play_ping");
    assert!(
        ctrl.snapshot
            .events
            .iter()
            .find(|e| e.id == "trigger_combo")
            .is_some_and(|e| e.actions[0].target == "play_ping")
    );
    ctrl.redo();
    assert_eq!(ctrl.event_form.id, "fire_laser");
    assert!(
        ctrl.snapshot
            .events
            .iter()
            .find(|e| e.id == "trigger_combo")
            .is_some_and(|e| e.actions[0].target == "fire_laser")
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_safe_rename_handles_noop_invalid_collision_and_unsaved_draft() {
    let root = temp_dir("m53-safe-rename-errors");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

    let proj_path = root.join("rename_errors.studio.json");
    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();

    for bus_id in ["master", "sfx"] {
        ctrl.bus_form = BusFormState {
            id: bus_id.to_string(),
            gain: "1.0".to_string(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
    }
    ctrl.sound_form = SoundFormState {
        id: "ping".to_string(),
        bus_id: "master".to_string(),
        source_path: "raw/ping.wav".to_string(),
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
        id: "play_ping".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "ping".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();
    ctrl.save_project();

    let clean_depth = ctrl.history_state().undo_depth;
    assert!(!ctrl.has_unsaved_changes);

    // Same-ID no-op must not mark dirty or push history.
    ctrl.select_bus("master");
    ctrl.rename_selected_bus("master");
    assert!(!ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("already 'master'"));
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().undo_depth, clean_depth);

    // Empty / whitespace target ID must fail cleanly with zero mutation.
    ctrl.rename_selected_bus("   ");
    assert!(ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("invalid"));
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().undo_depth, clean_depth);
    assert_eq!(ctrl.available_bus_ids(), vec!["master", "sfx"]);

    // Collision with existing entity ID must fail cleanly with zero mutation.
    ctrl.rename_selected_bus("sfx");
    assert!(ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("already exists"));
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().undo_depth, clean_depth);
    assert_eq!(ctrl.bus_form.id, "master");

    // Authoring a new unsaved entity hides active ID and rejects rename without mutating state.
    ctrl.start_new_bus();
    assert_eq!(ctrl.active_bus_id(), None);
    ctrl.rename_selected_bus("draft_bus");
    assert!(ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("Select an existing bus"));
    assert!(!ctrl.has_unsaved_changes);

    ctrl.bus_form.id = "unsaved_typed_id".to_string();
    assert_eq!(ctrl.active_bus_id(), None);
    ctrl.rename_selected_bus("other_id");
    assert!(ctrl.status_is_error);

    ctrl.start_new_sound();
    assert_eq!(ctrl.active_sound_id(), None);
    ctrl.rename_selected_sound("new_snd");
    assert!(ctrl.status_is_error);

    ctrl.start_new_bank();
    assert_eq!(ctrl.active_bank_id(), None);
    ctrl.rename_selected_bank("new_bank");
    assert!(ctrl.status_is_error);

    ctrl.start_new_snapshot();
    assert_eq!(ctrl.active_snapshot_id(), None);
    ctrl.rename_selected_snapshot("new_snap");
    assert!(ctrl.status_is_error);

    ctrl.start_new_event();
    assert_eq!(ctrl.active_event_id(), None);
    ctrl.rename_selected_event("new_evt");
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.history_state().undo_depth, clean_depth);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_reference_pickers_stay_sorted_handle_none_dangling_and_multi_append() {
    let root = temp_dir("m53-ref-pickers");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

    let proj_path = root.join("pickers.studio.json");
    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();

    // Add buses out of alphabetical order; verify sorted available_bus_ids + ducking ordering.
    for (id, sc) in [("zeta_bus", false), ("alpha_sc", true), ("master", false)] {
        ctrl.bus_form = BusFormState {
            id: id.to_string(),
            gain: "1.0".to_string(),
            sidechain_enabled: sc,
            ..BusFormState::default()
        };
        ctrl.save_bus();
    }
    assert_eq!(
        ctrl.available_bus_ids(),
        vec!["alpha_sc", "master", "zeta_bus"]
    );
    assert_eq!(
        ctrl.ducking_bus_picker_options(),
        vec!["alpha_sc [SC]", "master", "zeta_bus"]
    );

    // Add sounds & banks out of alphabetical order.
    for id in ["z_boom", "a_ping"] {
        ctrl.sound_form = SoundFormState {
            id: id.to_string(),
            bus_id: "master".to_string(),
            source_path: "raw/ping.wav".to_string(),
            bank_id: "z_bank".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
    }
    ctrl.bank_form = BankFormState {
        id: "a_bank".to_string(),
        sounds: String::new(),
    };
    ctrl.save_bank();
    assert_eq!(ctrl.available_sound_ids(), vec!["a_ping", "z_boom"]);
    assert_eq!(ctrl.available_bank_ids(), vec!["a_bank", "z_bank"]);

    // Snapshot + Event creation & sorting.
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "master".to_string(),
        gain: "0.4".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.snapshot_form = SnapshotFormState {
        id: "combat".to_string(),
        bus_id: "zeta_bus".to_string(),
        gain: "0.7".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    assert_eq!(ctrl.available_snapshot_ids(), vec!["combat", "underwater"]);

    ctrl.event_form = EventFormState {
        id: "play_z".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "z_boom".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();
    ctrl.event_form = EventFormState {
        id: "play_a".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "a_ping".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();
    assert_eq!(ctrl.available_event_ids(), vec!["play_a", "play_z"]);

    // Renaming and undoing updates sorted available IDs dynamically.
    ctrl.select_bus("zeta_bus");
    ctrl.rename_selected_bus("beta_bus");
    assert_eq!(
        ctrl.available_bus_ids(),
        vec!["alpha_sc", "beta_bus", "master"]
    );
    ctrl.undo();
    assert_eq!(
        ctrl.available_bus_ids(),
        vec!["alpha_sc", "master", "zeta_bus"]
    );

    // Picking valid references & "(none)" optional clearing.
    ctrl.pick_bus_send_target("zeta_bus");
    assert_eq!(ctrl.bus_form.send_target, "zeta_bus");
    assert_eq!(ctrl.bus_send_target_picker().selected_index, 3);
    ctrl.pick_bus_send_target(PICKER_NONE_LABEL);
    assert!(ctrl.bus_form.send_target.is_empty());
    assert_eq!(ctrl.bus_send_target_picker().selected_index, 0);

    ctrl.pick_sound_bus_id("alpha_sc");
    assert_eq!(ctrl.sound_form.bus_id, "alpha_sc");
    ctrl.pick_sound_bank_id("a_bank");
    assert_eq!(ctrl.sound_form.bank_id, "a_bank");
    ctrl.pick_sound_bank_id(PICKER_NONE_LABEL);
    assert!(ctrl.sound_form.bank_id.is_empty());
    ctrl.pick_sound_tail("z_boom");
    assert_eq!(ctrl.sound_form.tail, "z_boom");
    ctrl.pick_sound_tail(PICKER_NONE_LABEL);
    assert!(ctrl.sound_form.tail.is_empty());

    // Snapshot Bus ID picker loads configured override when present.
    ctrl.select_snapshot("underwater");
    assert_eq!(ctrl.snapshot_form.gain, "0.4");
    ctrl.select_snapshot("combat");
    assert_eq!(ctrl.snapshot_form.bus_id, "zeta_bus");
    assert_eq!(ctrl.snapshot_form.gain, "0.7");
    ctrl.pick_snapshot_bus_id("master");
    assert_eq!(ctrl.snapshot_form.bus_id, "master");
    assert!(ctrl.status_banner.contains("no override"));
    ctrl.select_snapshot("underwater");
    ctrl.snapshot_form.gain = "9.9".to_string();
    ctrl.pick_snapshot_bus_id("master");
    assert_eq!(ctrl.snapshot_form.gain, "0.4");

    // Event target picker switches between Sound, Snapshot, Event, and Bank lists.
    ctrl.set_event_action_type_index(EVENT_ACTION_PLAY_INDEX);
    assert_eq!(ctrl.event_target_picker().options, vec!["a_ping", "z_boom"]);
    ctrl.set_event_action_type_index(EVENT_ACTION_TRIGGER_EVENT_INDEX);
    assert_eq!(
        ctrl.event_target_picker().options,
        vec!["(missing) a_ping", "play_a", "play_z"]
    );
    ctrl.pick_event_target("play_z");
    assert_eq!(ctrl.event_form.target, "play_z");
    assert!(!ctrl.event_target_picker().is_missing);

    ctrl.set_event_action_type_index(EVENT_ACTION_LOAD_BANK_INDEX);
    ctrl.pick_event_target("a_bank");
    assert_eq!(ctrl.event_form.target, "a_bank");
    assert_eq!(ctrl.event_target_picker().options, vec!["a_bank", "z_bank"]);

    ctrl.set_event_action_type_index(EVENT_ACTION_SET_MIXER_STATE_INDEX);
    ctrl.pick_event_snapshot_name("underwater");
    assert_eq!(ctrl.event_form.snapshot_name, "underwater");
    assert_eq!(
        ctrl.event_snapshot_name_picker().options,
        vec!["combat", "underwater"]
    );

    // Multi-ref append helpers: sidechain suffix stripping & no duplicates.
    ctrl.sound_form.ducking_targets.clear();
    ctrl.append_sound_ducking_bus("alpha_sc [SC]");
    assert_eq!(ctrl.sound_form.ducking_targets, "alpha_sc");
    ctrl.append_sound_ducking_bus("alpha_sc [SC]");
    assert_eq!(ctrl.sound_form.ducking_targets, "alpha_sc");
    ctrl.append_sound_ducking_bus("master");
    assert_eq!(ctrl.sound_form.ducking_targets, "alpha_sc, master");

    ctrl.select_bank("a_bank");
    ctrl.append_bank_sound("a_ping");
    assert_eq!(ctrl.bank_form.sounds, "a_ping");
    ctrl.append_bank_sound("a_ping");
    assert_eq!(ctrl.bank_form.sounds, "a_ping");
    ctrl.append_bank_sound("z_boom");
    assert_eq!(ctrl.bank_form.sounds, "a_ping, z_boom");

    // Dangling / missing references loaded from external .studio.json must stay visible & repairable.
    let broken_path = root.join("broken_refs.studio.json");
    let mut author_broken = DesktopController::new();
    author_broken.project_path_input = broken_path.to_string_lossy().into_owned();
    author_broken.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        send_target: "ghost_send".to_string(),
        send_gain: "0.25".to_string(),
        ..BusFormState::default()
    };
    author_broken.save_bus();
    author_broken.sound_form = SoundFormState {
        id: "broken_snd".to_string(),
        bus_id: "ghost_bus".to_string(),
        source_path: "raw/ping.wav".to_string(),
        stem: "ping".to_string(),
        bank_id: "core".to_string(),
        tail: "ghost_tail".to_string(),
        ..SoundFormState::default()
    };
    author_broken.save_sound();
    author_broken.snapshot_form = SnapshotFormState {
        id: "broken_snap".to_string(),
        bus_id: "ghost_snap_bus".to_string(),
        gain: "0.5".to_string(),
        ..SnapshotFormState::default()
    };
    author_broken.save_snapshot_bus_override();
    author_broken.event_form = EventFormState {
        id: "broken_evt".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "ghost_evt_snd".to_string(),
        ..EventFormState::default()
    };
    author_broken.save_event_action();
    author_broken.event_form.action_index = EVENT_ACTION_SET_MIXER_STATE_INDEX;
    author_broken.event_form.snapshot_name = "ghost_snap".to_string();
    author_broken.add_event_action();
    author_broken.save_project_as();
    assert!(!author_broken.status_is_error);

    let mut broken_ctrl = DesktopController::new();
    broken_ctrl.project_path_input = broken_path.to_string_lossy().into_owned();
    broken_ctrl.open_project();
    assert!(!broken_ctrl.status_is_error);

    let bus_send = broken_ctrl.bus_send_target_picker();
    assert!(bus_send.is_missing);
    assert_eq!(bus_send.selected_index, 1);
    assert_eq!(
        bus_send.options,
        vec!["(none)", "(missing) ghost_send", "master"]
    );
    broken_ctrl.pick_bus_send_target("(missing) ghost_send");
    assert_eq!(broken_ctrl.bus_form.send_target, "ghost_send");

    let snd_bus = broken_ctrl.sound_bus_id_picker();
    assert!(snd_bus.is_missing);
    assert_eq!(snd_bus.selected_index, 0);
    assert_eq!(snd_bus.options, vec!["(missing) ghost_bus", "master"]);
    broken_ctrl.pick_sound_bus_id("master");
    assert_eq!(broken_ctrl.sound_form.bus_id, "master");
    assert!(!broken_ctrl.sound_bus_id_picker().is_missing);

    let snd_tail = broken_ctrl.sound_tail_picker();
    assert!(snd_tail.is_missing);
    assert_eq!(snd_tail.selected_index, 1);
    assert_eq!(
        snd_tail.options,
        vec!["(none)", "(missing) ghost_tail", "broken_snd"]
    );

    let snap_bus = broken_ctrl.snapshot_bus_id_picker();
    assert!(snap_bus.is_missing);
    assert_eq!(snap_bus.options, vec!["(missing) ghost_snap_bus", "master"]);

    let evt_tgt = broken_ctrl.event_target_picker();
    assert!(evt_tgt.is_missing);
    assert_eq!(
        evt_tgt.options,
        vec!["(missing) ghost_evt_snd", "broken_snd"]
    );

    broken_ctrl.select_event_action(1);
    let evt_snap = broken_ctrl.event_snapshot_name_picker();
    assert!(evt_snap.is_missing);
    assert_eq!(
        evt_snap.options,
        vec!["(missing) ghost_snap", "broken_snap"]
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_locked_id_and_new_entity_lifecycle_across_all_five_editors() {
    let root = temp_dir("m53b-locked-id-new-mode");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 24_000)).unwrap();

    let proj_path = root.join("project.studio.json");
    let mut ctrl = DesktopController::new();
    // New project starts with unsaved form defaults ("master" bus, "core" bank) in creation mode.
    assert_eq!(ctrl.active_bus_id(), None);
    assert_eq!(ctrl.active_bank_id(), None);
    ctrl.save_bus();
    ctrl.save_bank();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.has_unsaved_changes);
    let saved_rev = ctrl.history_state().current_revision;

    // 1. Bus: Edit Existing (locked) -> + New Bus (unlocked, clean) -> Save -> Delete transition
    assert_eq!(ctrl.active_bus_id(), Some("master"));
    ctrl.start_new_entity(TAB_BUSES);
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert_eq!(ctrl.active_bus_id(), None);
    assert!(ctrl.bus_form.id.is_empty());
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().current_revision, saved_rev);

    ctrl.bus_form.id = "  sfx  ".to_string();
    ctrl.bus_form.gain = "0.8".to_string();
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.bus_form.id, "sfx");
    assert_eq!(ctrl.active_bus_id(), Some("sfx"));

    ctrl.remove_bus("sfx");
    assert_eq!(ctrl.active_bus_id(), Some("master"));
    ctrl.remove_bus("master");
    assert_eq!(ctrl.active_bus_id(), None);
    assert!(ctrl.bus_form.id.is_empty());

    // Restore master bus for subsequent domains.
    ctrl.bus_form.id = "master".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();
    assert_eq!(ctrl.active_bus_id(), Some("master"));

    // 2. Sound: + New Sound -> Save -> Clear Form -> Select Existing -> Delete transition
    ctrl.save_project();
    let saved_rev = ctrl.history_state().current_revision;
    assert!(!ctrl.has_unsaved_changes);

    ctrl.start_new_entity(TAB_SOUNDS);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.active_sound_id(), None);
    assert!(ctrl.sound_form.id.is_empty());
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().current_revision, saved_rev);

    ctrl.sound_form.id = "  ping  ".to_string();
    ctrl.sound_form.bus_id = "master".to_string();
    ctrl.sound_form.source_path = "raw/ping.wav".to_string();
    ctrl.sound_form.bank_id = "core".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.sound_form.id, "ping");
    assert_eq!(ctrl.active_sound_id(), Some("ping"));

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);
    ctrl.reset_sound_form();
    assert_eq!(ctrl.active_sound_id(), None);
    assert!(ctrl.sound_form.id.is_empty());
    assert!(!ctrl.has_unsaved_changes);

    ctrl.select_sound("ping");
    assert_eq!(ctrl.active_sound_id(), Some("ping"));
    ctrl.remove_sound("ping");
    assert_eq!(ctrl.active_sound_id(), None);
    assert!(ctrl.sound_form.id.is_empty());

    // 3. Bank: Edit Existing (locked) -> + New Bank -> Save -> Delete transition
    assert_eq!(ctrl.active_bank_id(), Some("core"));
    ctrl.save_project();
    let saved_rev = ctrl.history_state().current_revision;
    assert!(!ctrl.has_unsaved_changes);

    ctrl.start_new_entity(TAB_BANKS);
    assert_eq!(ctrl.active_tab, TAB_BANKS);
    assert_eq!(ctrl.active_bank_id(), None);
    assert!(ctrl.bank_form.id.is_empty());
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().current_revision, saved_rev);

    ctrl.bank_form.id = "  sfx_bank  ".to_string();
    ctrl.save_bank();
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.bank_form.id, "sfx_bank");
    assert_eq!(ctrl.active_bank_id(), Some("sfx_bank"));

    ctrl.remove_bank("sfx_bank");
    assert_eq!(ctrl.active_bank_id(), Some("core"));
    ctrl.remove_bank("core");
    assert_eq!(ctrl.active_bank_id(), None);
    assert!(ctrl.bank_form.id.is_empty());

    // 4. Snapshot: + New Snapshot -> Save -> Select -> Delete transition
    ctrl.save_project();
    let saved_rev = ctrl.history_state().current_revision;
    assert!(!ctrl.has_unsaved_changes);

    ctrl.start_new_entity(TAB_SNAPSHOTS);
    assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
    assert_eq!(ctrl.active_snapshot_id(), None);
    assert!(ctrl.snapshot_form.id.is_empty());
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().current_revision, saved_rev);

    ctrl.snapshot_form.id = "  underwater  ".to_string();
    ctrl.snapshot_form.bus_id = "master".to_string();
    ctrl.snapshot_form.gain = "0.4".to_string();
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.snapshot_form.id, "underwater");
    assert_eq!(ctrl.active_snapshot_id(), Some("underwater"));

    ctrl.start_new_entity(TAB_SNAPSHOTS);
    ctrl.snapshot_form.id = "pause".to_string();
    ctrl.snapshot_form.bus_id = "master".to_string();
    ctrl.snapshot_form.gain = "0.2".to_string();
    ctrl.save_snapshot_bus_override();
    assert_eq!(ctrl.active_snapshot_id(), Some("pause"));

    ctrl.remove_snapshot("pause");
    assert_eq!(ctrl.active_snapshot_id(), Some("underwater"));
    ctrl.remove_snapshot("underwater");
    assert_eq!(ctrl.active_snapshot_id(), None);
    assert!(ctrl.snapshot_form.id.is_empty());

    // 5. Event: + New Event -> Save -> Clear Form -> Select -> Delete transition
    ctrl.save_project();
    let saved_rev = ctrl.history_state().current_revision;
    assert!(!ctrl.has_unsaved_changes);

    ctrl.start_new_entity(TAB_EVENTS);
    assert_eq!(ctrl.active_tab, TAB_EVENTS);
    assert_eq!(ctrl.active_event_id(), None);
    assert!(ctrl.event_form.id.is_empty());
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().current_revision, saved_rev);

    ctrl.event_form.id = "  play_ping  ".to_string();
    ctrl.event_form.action_index = EVENT_ACTION_PLAY_INDEX;
    ctrl.event_form.target = "ping".to_string();
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.event_form.id, "play_ping");
    assert_eq!(ctrl.active_event_id(), Some("play_ping"));

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);
    ctrl.reset_event_form();
    assert_eq!(ctrl.active_event_id(), None);
    assert!(ctrl.event_form.id.is_empty());
    assert!(!ctrl.has_unsaved_changes);

    ctrl.select_event("play_ping");
    assert_eq!(ctrl.active_event_id(), Some("play_ping"));
    ctrl.remove_event("play_ping");
    assert_eq!(ctrl.active_event_id(), None);
    assert!(ctrl.event_form.id.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_composite_safe_rename_updates_all_refs_and_undoes_atomically() {
    use studio_core::operations::{
        ContainerMode, ContainerSoundUpsertInput, ContainerSourceItem, LayerConfig,
        LayeredSoundUpsertInput,
    };

    let mut ctrl = DesktopController::new();
    for id in ["step_a", "step_b"] {
        ctrl.core
            .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                id: id.to_string(),
                bus_id: "master".to_string(),
                asset_stem: None,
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
                has_panner: None,
            })
            .unwrap();
    }
    ctrl.core
        .upsert_container_sound_from_input(ContainerSoundUpsertInput {
            id: "footsteps".to_string(),
            bus_id: None,
            mode: ContainerMode::Random,
            sources: vec![
                ContainerSourceItem::SoundId("step_a".to_string()),
                ContainerSourceItem::Weighted {
                    id: "step_b".to_string(),
                    weight: 2.0,
                },
            ],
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
        .upsert_layered_sound_from_input(LayeredSoundUpsertInput {
            id: "impact".to_string(),
            bus_id: "master".to_string(),
            bank_id: Some("core".to_string()),
            layers: vec![LayerConfig::new("step_a", 0.0, 1.0, 1.0)],
            ducking: None,
        })
        .unwrap();
    ctrl.core
        .upsert_event_action(EventActionInput {
            event_id: "evt_step".to_string(),
            action_type: "play".to_string(),
            target: "footsteps".to_string(),
            ..EventActionInput::default()
        })
        .unwrap();
    ctrl.core
        .upsert_event_action(EventActionInput {
            event_id: "evt_impact".to_string(),
            action_type: "play".to_string(),
            target: "impact".to_string(),
            ..EventActionInput::default()
        })
        .unwrap();
    ctrl.refresh_snapshot("Seeded composite refs.", false);

    // 1. Rename referenced Leaf sound -> updates Container sources, Layered layers, and Bank.
    ctrl.select_sound("step_a");
    ctrl.rename_selected_sound("step_alpha");
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.sound_form.id, "step_alpha");
    assert!(
        ctrl.layered_layer_src_picker()
            .options
            .contains(&"step_alpha".to_string())
    );

    ctrl.select_sound("footsteps");
    assert_eq!(
        ctrl.sound_form.container_sources[0].sound_id(),
        "step_alpha"
    );
    ctrl.select_sound("impact");
    assert_eq!(ctrl.sound_form.layered_layers[0].src, "step_alpha");

    // Single undo restores all references back to step_a.
    ctrl.undo();
    assert!(!ctrl.status_is_error);
    ctrl.select_sound("footsteps");
    assert_eq!(ctrl.sound_form.container_sources[0].sound_id(), "step_a");
    ctrl.select_sound("impact");
    assert_eq!(ctrl.sound_form.layered_layers[0].src, "step_a");

    // 2. Rename Container sound -> updates event target and follows selection, rolls back in 1 undo.
    ctrl.select_sound("footsteps");
    ctrl.rename_selected_sound("footsteps_v2");
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.sound_form.id, "footsteps_v2");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
    assert!(
        ctrl.container_source_id_picker()
            .options
            .contains(&"footsteps_v2".to_string())
    );
    assert_eq!(
        ctrl.snapshot
            .events
            .iter()
            .find(|e| e.id == "evt_step")
            .unwrap()
            .actions[0]
            .target,
        "footsteps_v2"
    );
    ctrl.undo();
    assert_eq!(ctrl.sound_form.id, "footsteps");
    assert_eq!(
        ctrl.snapshot
            .events
            .iter()
            .find(|e| e.id == "evt_step")
            .unwrap()
            .actions[0]
            .target,
        "footsteps"
    );

    // 3. Rename Layered sound -> updates bank membership and event target, rolls back in 1 undo.
    ctrl.select_sound("impact");
    ctrl.rename_selected_sound("impact_v2");
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.sound_form.id, "impact_v2");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
    assert!(
        ctrl.snapshot
            .banks
            .iter()
            .find(|b| b.id == "core")
            .unwrap()
            .sounds
            .contains(&"impact_v2".to_string())
    );
    assert_eq!(
        ctrl.snapshot
            .events
            .iter()
            .find(|e| e.id == "evt_impact")
            .unwrap()
            .actions[0]
            .target,
        "impact_v2"
    );
    ctrl.undo();
    assert_eq!(ctrl.sound_form.id, "impact");
    assert!(
        ctrl.snapshot
            .banks
            .iter()
            .find(|b| b.id == "core")
            .unwrap()
            .sounds
            .contains(&"impact".to_string())
    );
}

#[test]
fn desktop_controller_composite_diagnostics_and_navigate_to_diagnostic_open_exact_editors() {
    let mut ctrl = DesktopController::new();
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
        .upsert_bus_from_input(BusUpsertInput {
            id: "music".to_string(),
            gain: 1.0,
            send_target: Some("master".to_string()),
            send_gain: Some(1.0),
            filter: None,
            sidechain: Some(BusSidechainConfig { enabled: true }),
        })
        .unwrap();
    ctrl.core
        .upsert_bus_from_input(BusUpsertInput {
            id: "silent_sfx".to_string(),
            gain: 1.0,
            send_target: Some("master".to_string()),
            send_gain: Some(1.0),
            filter: None,
            sidechain: None,
        })
        .unwrap();
    ctrl.core
        .upsert_snapshot_bus_override(SnapshotBusOverrideInput {
            snapshot_id: "muted_snap".to_string(),
            bus_id: "silent_sfx".to_string(),
            gain: 0.0,
            filter: SnapshotFilterOverride::Inherit,
            sends: BTreeMap::new(),
        })
        .unwrap();
    ctrl.core
        .upsert_bank_from_input(BankUpsertInput {
            id: "bank_b".to_string(),
            sounds: vec![],
        })
        .unwrap();
    for (id, bank) in [("leaf_a", "core"), ("leaf_b", "bank_b")] {
        ctrl.core
            .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                id: id.to_string(),
                bus_id: "master".to_string(),
                asset_stem: None,
                source_path: None,
                bank_id: Some(bank.to_string()),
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
    }
    ctrl.refresh_snapshot("Seeded.", false);

    // 1. Empty Container + Empty Layered -> live error diagnostics
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
    ctrl.sound_form.id = "empty_cnt".to_string();
    ctrl.save_sound();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "empty_cnt" && d.code == "empty_container_sources")
    );

    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
    ctrl.sound_form.id = "empty_lyr".to_string();
    ctrl.sound_form.bus_id = "master".to_string();
    ctrl.sound_form.bank_id.clear();
    ctrl.save_sound();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "empty_lyr" && d.code == "empty_layered_layers")
    );
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "empty_lyr" && d.code == "sound_missing_from_banks")
    );

    // 2. Container cycle error + Quirks (random_no_repeat with 2 sources, cross-bank children, ghost ducking)
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
    ctrl.sound_form.id = "cycle_cnt".to_string();
    ctrl.pick_container_source_id("cycle_cnt");
    ctrl.commit_container_source();
    ctrl.save_sound();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "cycle_cnt" && d.code == "cyclic_sound_reference")
    );

    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
    ctrl.sound_form.id = "quirky_cnt".to_string();
    ctrl.pick_sound_bus_id("silent_sfx");
    ctrl.sound_form.container_mode_index = CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX;
    ctrl.pick_container_source_id("leaf_a");
    ctrl.commit_container_source();
    ctrl.pick_container_source_id("leaf_b");
    ctrl.commit_container_source();
    ctrl.sound_form.ducking_enabled = true;
    ctrl.append_sound_ducking_bus("music [SC]");
    ctrl.save_sound();
    assert!(
        ctrl.diagnostics.iter().any(|d| d.entity_id == "quirky_cnt"
            && d.code == "container_random_no_repeat_two_sources_quirk")
    );
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "quirky_cnt" && d.code == "container_cross_bank_children")
    );
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "quirky_cnt" && d.code == "ghost_ducking_risk")
    );

    // 3. Layered unused volume quirk + missing/non-leaf layer ref preservation
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
    ctrl.sound_form.id = "quirky_lyr".to_string();
    ctrl.pick_sound_bus_id("master");
    ctrl.pick_sound_bank_id("core");
    ctrl.pick_layered_layer_src("leaf_a");
    ctrl.sound_form.layered_volume_draft = "0.6".to_string();
    ctrl.commit_layered_layer();
    ctrl.save_sound();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "quirky_lyr" && d.code == "layered_unused_volume_quirk")
    );

    // Loading a Layered sound whose layer.src is a non-leaf sound preserves "(missing) <id>" in picker.
    ctrl.core
        .upsert_layered_sound_from_input(LayeredSoundUpsertInput {
            id: "broken_lyr".to_string(),
            bus_id: "master".to_string(),
            bank_id: Some("core".to_string()),
            layers: vec![LayerConfig::new("quirky_cnt", 0.0, 1.0, 1.0)],
            ducking: None,
        })
        .unwrap();
    ctrl.refresh_snapshot("Added broken layered.", false);
    ctrl.select_sound("broken_lyr");
    ctrl.select_layered_layer(0);
    let picker = ctrl.layered_layer_src_picker();
    assert!(picker.is_missing);
    assert_eq!(picker.options[0], "(missing) quirky_cnt");

    // 4. navigate_to_diagnostic opens exact Container & Layered editors and clears hiding filters.
    let cnt_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_id == "quirky_cnt")
        .unwrap();
    ctrl.select_tab(TAB_BUSES);
    ctrl.set_sound_filter("definitely_no_match");
    ctrl.set_explorer_filter("definitely_no_match");
    ctrl.navigate_to_diagnostic(cnt_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.sound_form.id, "quirky_cnt");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
    assert!(ctrl.sound_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());

    let lyr_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_id == "quirky_lyr")
        .unwrap();
    ctrl.select_tab(TAB_EVENTS);
    ctrl.set_sound_filter("definitely_no_match");
    ctrl.set_explorer_filter("definitely_no_match");
    ctrl.navigate_to_diagnostic(lyr_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.sound_form.id, "quirky_lyr");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
    assert!(ctrl.sound_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());
}

#[test]
fn desktop_controller_switch_and_scatterer_safe_rename_and_undo_redo() {
    let mut ctrl = DesktopController::new();
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.9".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    for id in ["step_a", "bird_a", "tail_leaf"] {
        ctrl.start_new_sound();
        ctrl.sound_form.id = id.to_string();
        ctrl.sound_form.bus_id = "sfx".to_string();
        ctrl.sound_form.bank_id = "core".to_string();
        ctrl.save_sound();
    }

    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
    ctrl.sound_form.id = "surface_sw".to_string();
    ctrl.pick_sound_bus_id("sfx");
    ctrl.sound_form.switch_group = "surface".to_string();
    ctrl.pick_switch_default("step_a");
    ctrl.sound_form.switch_entry_key_draft = "0".to_string();
    ctrl.pick_switch_entry_target("step_a");
    ctrl.commit_switch_entry();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);

    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
    ctrl.sound_form.id = "birds_sct".to_string();
    ctrl.pick_scatterer_source_id("bird_a");
    ctrl.commit_scatterer_source();
    ctrl.pick_sound_tail("tail_leaf");
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);

    // 1. Rename referenced leaf 'step_a' -> 'step_grass': Switch entry + defaultSwitch update + undo/redo.
    ctrl.select_sound("step_a");
    ctrl.rename_selected_sound("step_grass");
    assert!(!ctrl.status_is_error);
    ctrl.select_sound("surface_sw");
    assert_eq!(ctrl.sound_form.switch_default, "step_grass");
    assert_eq!(
        ctrl.sound_form.switch_entries.get("0").map(String::as_str),
        Some("step_grass")
    );

    ctrl.undo();
    ctrl.select_sound("surface_sw");
    assert_eq!(ctrl.sound_form.switch_default, "step_a");
    assert_eq!(
        ctrl.sound_form.switch_entries.get("0").map(String::as_str),
        Some("step_a")
    );
    ctrl.redo();
    ctrl.select_sound("surface_sw");
    assert_eq!(ctrl.sound_form.switch_default, "step_grass");

    // 2. Rename Switch bus 'sfx' -> 'foley': Switch.bus_id updates + undo/redo.
    ctrl.select_bus("sfx");
    ctrl.rename_selected_bus("foley");
    assert!(!ctrl.status_is_error);
    ctrl.select_sound("surface_sw");
    assert_eq!(ctrl.sound_form.bus_id, "foley");
    ctrl.undo();
    ctrl.select_sound("surface_sw");
    assert_eq!(ctrl.sound_form.bus_id, "sfx");
    ctrl.redo();
    ctrl.select_sound("surface_sw");
    assert_eq!(ctrl.sound_form.bus_id, "foley");

    // 3. Rename Switch and Scatterer themselves and verify undo/redo restores IDs.
    ctrl.select_sound("surface_sw");
    ctrl.rename_selected_sound("ground_sw");
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.active_sound_id(), Some("ground_sw"));

    ctrl.select_sound("birds_sct");
    ctrl.rename_selected_sound("ambient_birds_sct");
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.active_sound_id(), Some("ambient_birds_sct"));

    ctrl.undo();
    assert!(ctrl.snapshot.sounds.iter().any(|s| s.id == "birds_sct"));
    ctrl.undo();
    assert!(ctrl.snapshot.sounds.iter().any(|s| s.id == "surface_sw"));
    ctrl.redo();
    assert!(ctrl.snapshot.sounds.iter().any(|s| s.id == "ground_sw"));
    ctrl.redo();
    assert!(
        ctrl.snapshot
            .sounds
            .iter()
            .any(|s| s.id == "ambient_birds_sct")
    );
}

#[test]
fn desktop_controller_switch_and_scatterer_diagnostics_and_navigate_to_diagnostic() {
    let mut ctrl = DesktopController::new();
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
        .upsert_bank_from_input(BankUpsertInput {
            id: "bank_b".to_string(),
            sounds: vec![],
        })
        .unwrap();
    for (id, bank) in [("leaf_a", "core"), ("leaf_b", "bank_b")] {
        ctrl.core
            .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
                id: id.to_string(),
                bus_id: "master".to_string(),
                asset_stem: None,
                source_path: None,
                bank_id: Some(bank.to_string()),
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
    }
    ctrl.refresh_snapshot("Seeded.", false);

    // 1. Switch errors + SwitchUnusedTailQuirk warning.
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
    ctrl.sound_form.id = "bad_sw".to_string();
    ctrl.sound_form.switch_group = "surface".to_string();
    ctrl.sound_form.switch_hysteresis = "-0.5".to_string();
    ctrl.pick_sound_tail("leaf_a");
    ctrl.save_sound();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "bad_sw" && d.code == "empty_switch_targets")
    );
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "bad_sw" && d.code == "invalid_switch_hysteresis")
    );
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "bad_sw" && d.code == "switch_unused_tail_quirk")
    );

    // 2. Cyclic Switch reference.
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
    ctrl.sound_form.id = "cycle_sw".to_string();
    ctrl.sound_form.switch_group = "surface".to_string();
    ctrl.sound_form.switch_entry_key_draft = "0".to_string();
    ctrl.pick_switch_entry_target("cycle_sw");
    ctrl.commit_switch_entry();
    ctrl.save_sound();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "cycle_sw" && d.code == "cyclic_sound_reference")
    );

    // 3. Scatterer errors + warnings.
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
    ctrl.sound_form.id = "bad_sct".to_string();
    ctrl.pick_scatterer_source_id("leaf_a");
    ctrl.commit_scatterer_source();
    ctrl.pick_scatterer_source_id("leaf_b");
    ctrl.commit_scatterer_source();
    ctrl.sound_form.scatterer_spawn_min = "800".to_string();
    ctrl.sound_form.scatterer_spawn_max = "200".to_string();
    ctrl.sound_form.scatterer_max_polyphony = "0".to_string();
    ctrl.sound_form.pitch_var = "0.1".to_string();
    ctrl.sound_form.ducking_enabled = true;
    ctrl.append_sound_ducking_bus("master");
    ctrl.save_sound();

    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "bad_sct" && d.code == "invalid_scatterer_spawn_rate")
    );
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "bad_sct" && d.code == "invalid_scatterer_max_polyphony")
    );
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "bad_sct" && d.code == "scatterer_cross_bank_children")
    );
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "bad_sct" && d.code == "scatterer_unused_variation_quirk")
    );
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.entity_id == "bad_sct" && d.code == "scatterer_unused_ducking_quirk")
    );

    // 4. navigate_to_diagnostic opens populated Switch and Scatterer editors and clears hiding filters.
    let sw_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_id == "bad_sw")
        .unwrap();
    ctrl.select_tab(TAB_BUSES);
    ctrl.set_sound_filter("definitely_no_match");
    ctrl.set_explorer_filter("definitely_no_match");
    ctrl.navigate_to_diagnostic(sw_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.sound_form.id, "bad_sw");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
    assert_eq!(ctrl.sound_form.switch_group, "surface");
    assert!(ctrl.sound_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());

    let sct_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_id == "bad_sct")
        .unwrap();
    ctrl.select_tab(TAB_EVENTS);
    ctrl.set_sound_filter("definitely_no_match");
    ctrl.set_explorer_filter("definitely_no_match");
    ctrl.navigate_to_diagnostic(sct_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.sound_form.id, "bad_sct");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
    assert_eq!(ctrl.sound_form.scatterer_sources.len(), 2);
    assert!(ctrl.sound_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());
}

#[test]
fn diagnostic_spotlight_exhaustive_116_code_coverage() {
    use studio_core::operations::diagnostic_to_view;
    use studio_core::scenegrid::validation::{
        Diagnostic, DiagnosticCode, DiagnosticSeverity, EntityType,
    };

    assert_eq!(ALL_DIAGNOSTIC_CODES.len(), 116);

    let mut seen_codes = std::collections::BTreeSet::new();
    for code in ALL_DIAGNOSTIC_CODES {
        // Exhaustive match guard: adding a 117th DiagnosticCode in studio-core becomes a compile error.
        let (entity_type, field_path) = match code {
            DiagnosticCode::EmptyIdentifier => (EntityType::Bus, "buses"),
            DiagnosticCode::NoBusesDefined => (EntityType::Project, "buses"),
            DiagnosticCode::MissingBusGain | DiagnosticCode::InvalidBusGain => {
                (EntityType::Bus, "buses.master.gain")
            }
            DiagnosticCode::InvalidBusFilter => (EntityType::Bus, "buses.master.filter"),
            DiagnosticCode::SelfBusSend | DiagnosticCode::InvalidSendGain => {
                (EntityType::Bus, "buses.sfx.sends.master")
            }
            DiagnosticCode::UnknownBusReference => (EntityType::Bus, "buses.sfx.sends.missing"),
            DiagnosticCode::CyclicBusSend => (EntityType::Bus, "buses.a.sends.b"),
            DiagnosticCode::DeferredFeatureUnsupported => {
                (EntityType::Event, "events.e.actions[0].type")
            }
            DiagnosticCode::InvalidSoundOption => {
                (EntityType::Sound, "sounds.s.variation.pitch_var")
            }
            DiagnosticCode::MissingCompositeConfig => (EntityType::Sound, "sounds.s.container"),
            DiagnosticCode::EmptyContainerSources
            | DiagnosticCode::InvalidContainerRange
            | DiagnosticCode::ContainerCrossBankChildren
            | DiagnosticCode::ContainerRandomNoRepeatTwoSourcesQuirk
            | DiagnosticCode::ContainerUnusedRangeQuirk => {
                (EntityType::Sound, "sounds.s.container.sources")
            }
            DiagnosticCode::InvalidContainerSourceWeight => {
                (EntityType::Sound, "sounds.s.container.sources[0].weight")
            }
            DiagnosticCode::CyclicSoundReference => {
                (EntityType::Sound, "sounds.s.container.sources[0]")
            }
            DiagnosticCode::EmptyLayeredLayers
            | DiagnosticCode::InvalidLayerOption
            | DiagnosticCode::LayeredNonManifestSource
            | DiagnosticCode::LayeredUnusedVolumeQuirk => {
                (EntityType::Sound, "sounds.s.layered.layers[0].volume")
            }
            DiagnosticCode::ContainerUnusedTailQuirk
            | DiagnosticCode::SwitchUnusedTailQuirk
            | DiagnosticCode::SelfSoundTail => (EntityType::Sound, "sounds.s.tail"),
            DiagnosticCode::EmptySwitchTargets | DiagnosticCode::InvalidSwitchHysteresis => {
                (EntityType::Sound, "sounds.s.switch.hysteresis")
            }
            DiagnosticCode::ScattererForbiddenBusId => (EntityType::Sound, "sounds.s.bus_id"),
            DiagnosticCode::EmptyScattererSources
            | DiagnosticCode::InvalidScattererSpawnRate
            | DiagnosticCode::InvalidScattererDistance
            | DiagnosticCode::InvalidScattererMaxPolyphony
            | DiagnosticCode::ScattererCrossBankChildren
            | DiagnosticCode::ScattererUnusedVariationQuirk => {
                (EntityType::Sound, "sounds.s.scatterer.spawn_rate")
            }
            DiagnosticCode::ScattererUnusedDuckingQuirk
            | DiagnosticCode::DuckingTargetSidechainDisabled
            | DiagnosticCode::InvalidDuckingConfig
            | DiagnosticCode::DuckingMultiTargetIntensityQuirk
            | DiagnosticCode::GhostDuckingRisk => (EntityType::Sound, "sounds.s.ducking"),
            DiagnosticCode::ScattererSyncNonSmartLoop => (
                EntityType::Sound,
                "sounds.s.scatterer.sync.referenceTrackId",
            ),
            DiagnosticCode::InvalidQuantize => {
                (EntityType::Sound, "sounds.s.smart_loop.magnets[0].quantize")
            }
            DiagnosticCode::EmptySmartLoopRegions | DiagnosticCode::InvalidSmartLoopRegion => {
                (EntityType::Sound, "sounds.s.smart_loop.regions.intro[0]")
            }
            DiagnosticCode::InvalidSmartLoopOption | DiagnosticCode::SmartLoopMissingBpmQuirk => {
                (EntityType::Sound, "sounds.s.smart_loop.bpm")
            }
            DiagnosticCode::InvalidSmartLoopMagnet => (
                EntityType::Sound,
                "sounds.s.smart_loop.magnets[0].crossfadeDuration",
            ),
            DiagnosticCode::UnknownSmartLoopRegion
            | DiagnosticCode::SmartLoopRegionRoleMismatch => {
                (EntityType::Sound, "sounds.s.smart_loop.regions.missing")
            }
            DiagnosticCode::SmartLoopSampleRateQuirk => (EntityType::Sound, "sounds.s.asset_stem"),
            DiagnosticCode::EmptyMusicFsmStates | DiagnosticCode::MusicFsmMultiSmartLoopQuirk => {
                (EntityType::Project, "music_fsm.states")
            }
            DiagnosticCode::UnknownMusicStateReference => {
                (EntityType::MusicState, "music_fsm.initialState")
            }
            DiagnosticCode::MusicStateIdMismatch | DiagnosticCode::MusicFsmNonSmartLoop => {
                (EntityType::MusicState, "music_fsm.states.explore.soundId")
            }
            DiagnosticCode::InvalidMusicFsmEdge
            | DiagnosticCode::MusicFsmHysteresisIgnoredQuirk
            | DiagnosticCode::MusicFsmEmptyConditionsQuirk => (
                EntityType::MusicState,
                "music_fsm.states.explore.edges[0].conditions",
            ),
            DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk => (
                EntityType::MusicState,
                "music_fsm.globalEdges[0].targetState",
            ),
            DiagnosticCode::MusicActionNonSmartLoop => {
                (EntityType::Event, "events.e.actions[0].target")
            }
            DiagnosticCode::MusicTransitionDeadBlendModeQuirk
            | DiagnosticCode::MusicTransitionOptionsDefaultInterruptableQuirk => (
                EntityType::Event,
                "events.e.actions[0].options.interruptable",
            ),
            DiagnosticCode::StartLoopTaggedCancelPendingQuirk => {
                (EntityType::Event, "events.e.actions[0].tags")
            }
            DiagnosticCode::PlayStingerQuantizedTimingQuirk => {
                (EntityType::Event, "events.e.actions[0].quantize")
            }
            DiagnosticCode::InvalidSpatialConfig | DiagnosticCode::ShadowedHasPanner => {
                (EntityType::Sound, "sounds.s.spatial.refDistance")
            }
            DiagnosticCode::InvalidAssetStem
            | DiagnosticCode::MissingAssetSpec
            | DiagnosticCode::MismatchedAssetStem
            | DiagnosticCode::DuplicateDestinationStem
            | DiagnosticCode::LargeAssetWarning => (EntityType::Sound, "sounds.s.asset_stem"),
            DiagnosticCode::InvalidWavMetadata
            | DiagnosticCode::AssetSourceMissing
            | DiagnosticCode::AssetSourceNotReadable
            | DiagnosticCode::InvalidRiffWaveHeader
            | DiagnosticCode::UnsupportedWavFormat
            | DiagnosticCode::MalformedOrTruncatedPcmData => {
                (EntityType::Asset, "assets.tone.source_path")
            }
            DiagnosticCode::ConflictingAliasLooping => {
                (EntityType::Alias, "aliases.tone.isLooping")
            }
            DiagnosticCode::NoBanksDefined => (EntityType::Project, "banks"),
            DiagnosticCode::BankIdMismatch => (EntityType::Bank, "banks.core.id"),
            DiagnosticCode::EmptyBank | DiagnosticCode::DuplicateSoundInBank => {
                (EntityType::Bank, "banks.core.sounds")
            }
            DiagnosticCode::UnknownBankReference => {
                (EntityType::Event, "events.e.actions[0].target")
            }
            DiagnosticCode::UnknownSoundReference => (EntityType::Bank, "banks.core.sounds[0]"),
            DiagnosticCode::UnknownSnapshotReference => {
                (EntityType::Event, "events.e.actions[0].snapshotName")
            }
            DiagnosticCode::UnknownEventReference
            | DiagnosticCode::SelfEventTrigger
            | DiagnosticCode::CyclicEventTrigger
            | DiagnosticCode::CancelPendingStopActiveVoicesQuirk => {
                (EntityType::Event, "events.e.actions[0].target")
            }
            DiagnosticCode::SoundMissingFromBanks | DiagnosticCode::SoundInMultipleBanks => {
                (EntityType::Sound, "banks")
            }
            DiagnosticCode::MissingSnapshotBusGain
            | DiagnosticCode::InvalidSnapshotBusGain
            | DiagnosticCode::RtpcMultiplicativeVeto => {
                (EntityType::Snapshot, "snapshots.sn.buses.master.gain")
            }
            DiagnosticCode::InvalidSnapshotBusFilter => {
                (EntityType::Snapshot, "snapshots.sn.buses.master.filter")
            }
            DiagnosticCode::InvalidSnapshotSendGain => {
                (EntityType::Snapshot, "snapshots.sn.buses.sfx.sends.master")
            }
            DiagnosticCode::InvalidEventActionOption => {
                (EntityType::Event, "events.e.actions[0].delay")
            }
            DiagnosticCode::UnsupportedMultiActionEventEdit => {
                (EntityType::Event, "events.e.actions")
            }
            DiagnosticCode::InvalidRtpcParamConfig => {
                (EntityType::RtpcParam, "rtpc_manifest.intensity.attack")
            }
            DiagnosticCode::RtpcParamLimitExceeded => (EntityType::Project, "rtpc_manifest"),
            DiagnosticCode::UnknownRtpcParameter => {
                (EntityType::Event, "events.e.actions[0].condition.param")
            }
            DiagnosticCode::InvalidRtpcBinding | DiagnosticCode::UnsupportedRtpcTarget => {
                (EntityType::Sound, "sounds.s.rtpc.gain")
            }
            DiagnosticCode::RtpcBusBaseGainBelowUnity
            | DiagnosticCode::BusRtpcNoopTargetQuirk
            | DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk => {
                (EntityType::Bus, "buses.master.rtpc.gain")
            }
            DiagnosticCode::ScattererUnusedRtpcQuirk
            | DiagnosticCode::SoundRtpcUnsupportedTargetQuirk
            | DiagnosticCode::SoundRtpcPanWithoutPannerQuirk => {
                (EntityType::Sound, "sounds.s.rtpc.pan")
            }
            DiagnosticCode::InvalidExportSetting | DiagnosticCode::RamQuotaBreach => {
                (EntityType::Project, "export_settings.ram_quota_mb")
            }
            DiagnosticCode::SourceDestinationCollision
            | DiagnosticCode::ExportDirectoryCollision
            | DiagnosticCode::PcmSizeCalculationFailure
            | DiagnosticCode::StaleExportArtifact => (EntityType::Asset, "assets/tone.wav"),
            DiagnosticCode::WriteOrCopyFailure => (EntityType::Project, "export_output_dir"),
        };

        let wire = diagnostic_code_as_str(code);
        assert!(seen_codes.insert(wire), "duplicate code token {wire}");

        let view = diagnostic_to_view(&Diagnostic {
            severity: DiagnosticSeverity::Error,
            code,
            entity_type,
            entity_id: "id".to_string(),
            field_path: field_path.to_string(),
            message: "msg".to_string(),
        });
        assert_eq!(
            view.code, wire,
            "diagnostic_code_as_str mismatch for {code:?}"
        );
        assert_eq!(
            parse_diagnostic_code(&view.code),
            Some(code),
            "parse_diagnostic_code round-trip failed for {code:?}"
        );
        assert_eq!(parse_entity_type(&view.entity_type), Some(entity_type));

        let section = resolve_diagnostic_spotlight_section(code, entity_type, field_path);
        assert!(!section.as_str().is_empty());
        assert!((0..=8).contains(&section.tab_index()));
    }
    assert_eq!(seen_codes.len(), 116);

    // Multi-domain routing precision checks.
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::NoBusesDefined,
            EntityType::Project,
            "buses"
        ),
        DiagnosticSpotlightSection::BusIdentity
    );
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::NoBanksDefined,
            EntityType::Project,
            "banks"
        ),
        DiagnosticSpotlightSection::BankIdentity
    );
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::RtpcParamLimitExceeded,
            EntityType::Project,
            "rtpc_manifest"
        ),
        DiagnosticSpotlightSection::RtpcParamIdentity
    );
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::RamQuotaBreach,
            EntityType::Bank,
            "banks.core"
        ),
        DiagnosticSpotlightSection::BankRamQuota
    );
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "sequencer.ppqn"
        ),
        DiagnosticSpotlightSection::ProjectSequencer
    );
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::UnknownSmartLoopRegion,
            EntityType::Sound,
            "sounds.m.smart_loop.magnets[0].targetRegion"
        ),
        DiagnosticSpotlightSection::SoundSmartLoopMagnets
    );
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::UnknownSmartLoopRegion,
            EntityType::Event,
            "events.e.actions[0].targetRegion"
        ),
        DiagnosticSpotlightSection::EventActionMusicOptions
    );
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::UnknownRtpcParameter,
            EntityType::MusicState,
            "music_fsm.globalEdges[0].conditions[0].param"
        ),
        DiagnosticSpotlightSection::MusicFsmGlobalEdges
    );
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::UnknownRtpcParameter,
            EntityType::Sound,
            "sounds.sw.switch.switch_group"
        ),
        DiagnosticSpotlightSection::SoundSwitch
    );
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            "events.e.actions[0].condition.hysteresis"
        ),
        DiagnosticSpotlightSection::EventActionCondition
    );
    assert_eq!(
        resolve_diagnostic_spotlight_section(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            "events.e.actions[0].options.crossfadeDuration"
        ),
        DiagnosticSpotlightSection::EventActionMusicOptions
    );
}

#[test]
fn diagnostic_jump_all_9_tabs_subitems_spotlight_and_fade_lifecycle() {
    let root = temp_dir("diag-spotlight-all-tabs");
    let wav_path = root.join("raw/music.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 48_000)).unwrap();
    let proj_path = root.join("spotlight.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();

    // RTPC param
    ctrl.rtpc_form = RtpcParamFormState {
        id: "intensity".to_string(),
        default_value: "0.0".to_string(),
        attack: "100".to_string(),
        release: "200".to_string(),
    };
    ctrl.save_rtpc_param();

    // Buses
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "0.8".to_string(),
        filter_type_index: 1,
        filter_frequency: "1000".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bus_form = BusFormState {
        id: "music".to_string(),
        gain: "1.0".to_string(),
        send_target: "master".to_string(),
        send_gain: "0.5".to_string(),
        sidechain_enabled: true,
        ..BusFormState::default()
    };
    ctrl.save_bus();

    // Add Bus RTPC binding on master.pan (bus no-op quirk)
    ctrl.select_bus("master");
    ctrl.select_rtpc_target(RtpcEditorContext::Bus, RtpcTargetProperty::Pan);
    ctrl.bus_rtpc_draft.game_param = "intensity".to_string();
    ctrl.save_rtpc_binding(RtpcEditorContext::Bus);

    // Leaf sound
    ctrl.sound_form = SoundFormState {
        id: "leaf_a".to_string(),
        bus_id: "music".to_string(),
        source_path: "raw/music.wav".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    // SmartLoop sound with 2 regions + 1 magnet
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SMART_LOOP_INDEX);
    ctrl.sound_form.id = "track_a".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.source_path = "raw/music.wav".to_string();
    ctrl.sound_form.bank_id = "core".to_string();
    ctrl.sound_form.smart_loop_bpm = "120".to_string();
    ctrl.sound_form.smart_loop_beats_per_bar = "4".to_string();
    ctrl.sound_form.smart_loop_region_id_draft = "intro".to_string();
    ctrl.sound_form.smart_loop_region_start_draft = "0".to_string();
    ctrl.sound_form.smart_loop_region_end_draft = "24000".to_string();
    ctrl.commit_smart_loop_region();
    ctrl.sound_form.smart_loop_region_id_draft = "main".to_string();
    ctrl.sound_form.smart_loop_region_start_draft = "24000".to_string();
    ctrl.sound_form.smart_loop_region_end_draft = "48000".to_string();
    ctrl.commit_smart_loop_region();
    ctrl.pick_smart_loop_magnet_region("intro");
    ctrl.pick_smart_loop_magnet_target_region("main");
    ctrl.pick_smart_loop_magnet_cond_param("intensity");
    ctrl.commit_smart_loop_magnet();
    ctrl.save_sound();

    // Container, Layered, Switch, Scatterer
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
    ctrl.sound_form.id = "cnt_a".to_string();
    ctrl.pick_container_source_id("leaf_a");
    ctrl.commit_container_source();
    ctrl.save_sound();

    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
    ctrl.sound_form.id = "lyr_a".to_string();
    ctrl.sound_form.bank_id = "core".to_string();
    ctrl.pick_layered_layer_src("leaf_a");
    ctrl.commit_layered_layer();
    ctrl.save_sound();

    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
    ctrl.sound_form.id = "sw_a".to_string();
    ctrl.sound_form.switch_group = "intensity".to_string();
    ctrl.sound_form.switch_entry_key_draft = "grass".to_string();
    ctrl.pick_switch_entry_target("leaf_a");
    ctrl.commit_switch_entry();
    ctrl.save_sound();

    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
    ctrl.sound_form.id = "sct_a".to_string();
    ctrl.pick_scatterer_source_id("leaf_a");
    ctrl.commit_scatterer_source();
    ctrl.sound_form.scatterer_sync_enabled = true;
    ctrl.pick_scatterer_sync_reference_track("track_a");
    ctrl.save_sound();

    // Snapshot with bus override & send override
    ctrl.snapshot_form = SnapshotFormState {
        id: "calm".to_string(),
        bus_id: "music".to_string(),
        gain: "0.5".to_string(),
        send_target: "master".to_string(),
        send_mode_index: SNAP_SEND_MODE_MULTIPLY,
        send_multiplier: "1.0".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.save_snapshot_bus_send();

    // Event with 2 actions
    ctrl.event_form = EventFormState {
        id: "evt_a".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "leaf_a".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();
    ctrl.event_form = EventFormState {
        id: "evt_a".to_string(),
        action_index: EVENT_ACTION_PLAY_STINGER_INDEX,
        target: "leaf_a".to_string(),
        stinger_quantize_index: 2,
        ..EventFormState::default()
    };
    ctrl.add_event_action();

    // Music FSM with 1 state + 1 state edge + 1 global edge with condition
    ctrl.enable_music_fsm();
    ctrl.music_fsm_form.state_id = "explore".to_string();
    ctrl.music_fsm_form.state_sound_id = "track_a".to_string();
    ctrl.music_fsm_form.state_sequencer_region = "intro".to_string();
    ctrl.save_music_state();
    ctrl.select_music_state("explore");
    ctrl.music_fsm_form.edge_target_state = "explore".to_string();
    ctrl.music_fsm_form.cond_param_draft = "intensity".to_string();
    ctrl.commit_music_fsm_condition();
    ctrl.commit_music_fsm_edge();
    ctrl.select_music_fsm_edge_scope(MUSIC_FSM_EDGE_SCOPE_GLOBAL);
    ctrl.music_fsm_form.edge_target_state = "explore".to_string();
    ctrl.music_fsm_form.cond_param_draft = "intensity".to_string();
    ctrl.commit_music_fsm_condition();
    ctrl.commit_music_fsm_edge();

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);
    let history_before = ctrl.history_state();

    // Helper pushing a diagnostic, jumping, and asserting spotlight invariants.
    let mut expected_nonce = ctrl.spotlight_nonce;
    let check_jump = |ctrl: &mut DesktopController,
                      expected_nonce: &mut u64,
                      diag: DiagnosticView,
                      expected_tab: i32,
                      expected_section: DiagnosticSpotlightSection,
                      expected_badge: &str| {
        ctrl.diagnostics.push(diag);
        let idx = ctrl.diagnostics.len() - 1;
        ctrl.navigate_to_diagnostic(idx);
        *expected_nonce += 1;
        assert_eq!(
            ctrl.active_tab, expected_tab,
            "tab for {expected_section:?}"
        );
        assert_eq!(ctrl.spotlight_section, Some(expected_section));
        assert_eq!(ctrl.spotlight_badge_text, expected_badge);
        assert_eq!(ctrl.spotlight_nonce, *expected_nonce);
        assert!((ctrl.spotlight_intensity - 1.0).abs() < f32::EPSILON);
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.history_state(), history_before);
    };

    // Tab 0: Bus RTPC exits Mixer Console and selects Pan target
    ctrl.set_mixer_subview_mode(MIXER_SUBVIEW_CONSOLE);
    ctrl.set_bus_filter("nomatch");
    ctrl.set_explorer_filter("nomatch");
    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "warning".to_string(),
            code: "bus_rtpc_noop_target_quirk".to_string(),
            entity_type: "bus".to_string(),
            entity_id: "master".to_string(),
            field_path: "buses.master.rtpc.pan".to_string(),
            message: "pan noop".to_string(),
        },
        TAB_BUSES,
        DiagnosticSpotlightSection::BusRtpc,
        "CHECK · BusRtpcNoopTargetQuirk",
    );
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);
    assert_eq!(ctrl.bus_rtpc_draft.target_index, RTPC_TARGET_PAN_INDEX);
    assert!(ctrl.bus_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());

    // Re-clicking the exact same diagnostic increments spotlight_nonce
    let same_idx = ctrl.diagnostics.len() - 1;
    ctrl.navigate_to_diagnostic(same_idx);
    expected_nonce += 1;
    assert_eq!(ctrl.spotlight_nonce, expected_nonce);

    // Tab 1: SmartLoop region, magnet, Container source, Layered layer, Switch entry, Scatterer sync, Ducking
    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "error".to_string(),
            code: "invalid_smart_loop_region".to_string(),
            entity_type: "sound".to_string(),
            entity_id: "track_a".to_string(),
            field_path: "sounds.track_a.smart_loop.regions.main[1]".to_string(),
            message: "bad region".to_string(),
        },
        TAB_SOUNDS,
        DiagnosticSpotlightSection::SoundSmartLoopRegions,
        "FIX · InvalidSmartLoopRegion",
    );
    assert_eq!(
        ctrl.sound_form.smart_loop_selected_region_id.as_deref(),
        Some("main")
    );

    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "error".to_string(),
            code: "invalid_smart_loop_magnet".to_string(),
            entity_type: "sound".to_string(),
            entity_id: "track_a".to_string(),
            field_path: "sounds.track_a.smart_loop.magnets[0].crossfadeDuration".to_string(),
            message: "bad magnet".to_string(),
        },
        TAB_SOUNDS,
        DiagnosticSpotlightSection::SoundSmartLoopMagnets,
        "FIX · InvalidSmartLoopMagnet",
    );
    assert_eq!(ctrl.sound_form.smart_loop_selected_magnet_index, Some(0));

    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "error".to_string(),
            code: "invalid_container_source_weight".to_string(),
            entity_type: "sound".to_string(),
            entity_id: "cnt_a".to_string(),
            field_path: "sounds.cnt_a.container.sources[0].weight".to_string(),
            message: "bad weight".to_string(),
        },
        TAB_SOUNDS,
        DiagnosticSpotlightSection::SoundContainer,
        "FIX · InvalidContainerSourceWeight",
    );
    assert_eq!(ctrl.sound_form.container_selected_source_index, Some(0));

    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "warning".to_string(),
            code: "layered_unused_volume_quirk".to_string(),
            entity_type: "sound".to_string(),
            entity_id: "lyr_a".to_string(),
            field_path: "sounds.lyr_a.layered.layers[0].volume".to_string(),
            message: "unused vol".to_string(),
        },
        TAB_SOUNDS,
        DiagnosticSpotlightSection::SoundLayered,
        "CHECK · LayeredUnusedVolumeQuirk",
    );
    assert_eq!(ctrl.sound_form.layered_selected_layer_index, Some(0));

    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "error".to_string(),
            code: "unknown_sound_reference".to_string(),
            entity_type: "sound".to_string(),
            entity_id: "sw_a".to_string(),
            field_path: "sounds.sw_a.switch.switches.grass".to_string(),
            message: "bad switch target".to_string(),
        },
        TAB_SOUNDS,
        DiagnosticSpotlightSection::SoundSwitch,
        "FIX · UnknownSoundReference",
    );
    assert_eq!(
        ctrl.sound_form.switch_selected_entry_key.as_deref(),
        Some("grass")
    );

    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "warning".to_string(),
            code: "ghost_ducking_risk".to_string(),
            entity_type: "sound".to_string(),
            entity_id: "leaf_a".to_string(),
            field_path: "sounds.leaf_a.ducking".to_string(),
            message: "ghost ducking".to_string(),
        },
        TAB_SOUNDS,
        DiagnosticSpotlightSection::SoundDucking,
        "CHECK · GhostDuckingRisk",
    );

    // Tab 2: Bank ram_quota
    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "error".to_string(),
            code: "ram_quota_breach".to_string(),
            entity_type: "bank".to_string(),
            entity_id: "core".to_string(),
            field_path: "banks.core".to_string(),
            message: "bank quota".to_string(),
        },
        TAB_BANKS,
        DiagnosticSpotlightSection::BankRamQuota,
        "FIX · RamQuotaBreach",
    );

    // Tab 3: Snapshot bus RTPC
    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "warning".to_string(),
            code: "bus_rtpc_noop_target_quirk".to_string(),
            entity_type: "snapshot".to_string(),
            entity_id: "calm".to_string(),
            field_path: "snapshots.calm.buses.music.rtpc.pitch".to_string(),
            message: "snap rtpc".to_string(),
        },
        TAB_SNAPSHOTS,
        DiagnosticSpotlightSection::SnapshotBusRtpc,
        "CHECK · BusRtpcNoopTargetQuirk",
    );
    assert_eq!(ctrl.snapshot_form.bus_id, "music");
    assert_eq!(
        ctrl.snapshot_rtpc_draft.target_index,
        RTPC_TARGET_PITCH_INDEX
    );

    // Tab 4: Event action[1] music options
    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "warning".to_string(),
            code: "play_stinger_quantized_timing_quirk".to_string(),
            entity_type: "event".to_string(),
            entity_id: "evt_a".to_string(),
            field_path: "events.evt_a.actions[1].quantize".to_string(),
            message: "stinger quirk".to_string(),
        },
        TAB_EVENTS,
        DiagnosticSpotlightSection::EventActionMusicOptions,
        "CHECK · PlayStingerQuantizedTimingQuirk",
    );
    assert_eq!(ctrl.event_form.selected_action_index, Some(1));

    // Tab 5: Asset source resolved via field path
    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "error".to_string(),
            code: "stale_export_artifact".to_string(),
            entity_type: "asset".to_string(),
            entity_id: "stale".to_string(),
            field_path: "assets/leaf_a.wav".to_string(),
            message: "stale wav".to_string(),
        },
        TAB_ASSETS,
        DiagnosticSpotlightSection::AssetSource,
        "FIX · StaleExportArtifact",
    );
    assert_eq!(ctrl.asset_form.stem, "leaf_a");

    // Tab 6: Project sequencer
    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "error".to_string(),
            code: "invalid_export_setting".to_string(),
            entity_type: "project".to_string(),
            entity_id: "project".to_string(),
            field_path: "sequencer.ppqn".to_string(),
            message: "bad ppqn".to_string(),
        },
        TAB_EXPORT,
        DiagnosticSpotlightSection::ProjectSequencer,
        "FIX · InvalidExportSetting",
    );

    // Tab 7: RTPC Param envelope
    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "error".to_string(),
            code: "invalid_rtpc_param_config".to_string(),
            entity_type: "rtpc_param".to_string(),
            entity_id: "intensity".to_string(),
            field_path: "rtpc_manifest.intensity.attack".to_string(),
            message: "bad attack".to_string(),
        },
        TAB_RTPC,
        DiagnosticSpotlightSection::RtpcParamEnvelope,
        "FIX · InvalidRtpcParamConfig",
    );
    assert_eq!(ctrl.rtpc_form.id, "intensity");

    // Tab 8: Music FSM state edge + condition, then global edge
    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "warning".to_string(),
            code: "music_fsm_hysteresis_ignored_quirk".to_string(),
            entity_type: "music_state".to_string(),
            entity_id: "explore".to_string(),
            field_path: "music_fsm.states.explore.edges[0].conditions[0].hysteresis".to_string(),
            message: "hyst ignored".to_string(),
        },
        TAB_MUSIC_FSM,
        DiagnosticSpotlightSection::MusicFsmStateEdges,
        "CHECK · MusicFsmHysteresisIgnoredQuirk",
    );
    assert_eq!(ctrl.music_fsm_form.edge_scope, MUSIC_FSM_EDGE_SCOPE_STATE);
    assert_eq!(ctrl.music_fsm_form.selected_edge_index, Some(0));
    assert_eq!(ctrl.music_fsm_form.selected_condition_index, Some(0));

    check_jump(
        &mut ctrl,
        &mut expected_nonce,
        DiagnosticView {
            severity: "warning".to_string(),
            code: "music_fsm_global_edge_self_retrigger_quirk".to_string(),
            entity_type: "music_state".to_string(),
            entity_id: "explore".to_string(),
            field_path: "music_fsm.globalEdges[0].conditions[0].param".to_string(),
            message: "global self retrigger".to_string(),
        },
        TAB_MUSIC_FSM,
        DiagnosticSpotlightSection::MusicFsmGlobalEdges,
        "CHECK · MusicFsmGlobalEdgeSelfRetriggerQuirk",
    );
    assert_eq!(ctrl.music_fsm_form.edge_scope, MUSIC_FSM_EDGE_SCOPE_GLOBAL);
    assert_eq!(ctrl.music_fsm_form.selected_edge_index, Some(0));
    assert_eq!(ctrl.music_fsm_form.selected_condition_index, Some(0));

    // Smooth pulse-and-fade curve checks (halo pulses at 350..700ms; pill stays steady at 1.0 until 1900ms)
    assert!((compute_spotlight_intensity(0) - 1.0).abs() < f32::EPSILON);
    assert!((compute_spotlight_intensity(525) - 0.68).abs() < 0.01);
    assert!((compute_spotlight_intensity(1000) - 1.0).abs() < f32::EPSILON);
    assert!(compute_spotlight_intensity(2350) > 0.0 && compute_spotlight_intensity(2350) < 0.2);
    assert_eq!(compute_spotlight_intensity(SPOTLIGHT_TOTAL_MS), 0.0);

    assert!((compute_spotlight_pill_opacity(0) - 1.0).abs() < f32::EPSILON);
    assert!((compute_spotlight_pill_opacity(525) - 1.0).abs() < f32::EPSILON);
    assert!((compute_spotlight_pill_opacity(1899) - 1.0).abs() < f32::EPSILON);
    assert!(
        compute_spotlight_pill_opacity(2350) > 0.0 && compute_spotlight_pill_opacity(2350) < 0.2
    );
    assert!(compute_spotlight_pill_opacity(2500) < compute_spotlight_pill_opacity(2350));
    assert_eq!(compute_spotlight_pill_opacity(SPOTLIGHT_TOTAL_MS), 0.0);

    // Advance timer smoothly through completion
    assert!((ctrl.spotlight_pill_opacity - 1.0).abs() < f32::EPSILON);
    assert!(ctrl.advance_diagnostic_spotlight(525));
    assert!(ctrl.spotlight_intensity < 0.72);
    assert!((ctrl.spotlight_pill_opacity - 1.0).abs() < f32::EPSILON);
    assert!(ctrl.advance_diagnostic_spotlight(1000));
    assert!((ctrl.spotlight_intensity - 1.0).abs() < f32::EPSILON);
    assert!((ctrl.spotlight_pill_opacity - 1.0).abs() < f32::EPSILON);
    assert!(ctrl.advance_diagnostic_spotlight(825)); // 2350ms
    assert!(ctrl.spotlight_pill_opacity > 0.0 && ctrl.spotlight_pill_opacity < 0.2);
    assert!(!ctrl.advance_diagnostic_spotlight(600)); // >= 2800ms
    assert!(ctrl.spotlight_section.is_none());
    assert_eq!(ctrl.spotlight_intensity, 0.0);
    assert_eq!(ctrl.spotlight_pill_opacity, 0.0);
    assert_eq!(ctrl.spotlight_nonce, expected_nonce);

    // Immediate dismiss & manual tab switch / reload clear spotlight cleanly
    ctrl.navigate_to_diagnostic(same_idx);
    assert!(ctrl.is_diagnostic_spotlight_active());
    assert!((ctrl.spotlight_pill_opacity - 1.0).abs() < f32::EPSILON);
    ctrl.clear_diagnostic_spotlight();
    assert!(!ctrl.is_diagnostic_spotlight_active());
    assert_eq!(ctrl.spotlight_pill_opacity, 0.0);

    ctrl.navigate_to_diagnostic(same_idx);
    assert!(ctrl.is_diagnostic_spotlight_active());
    ctrl.select_tab(TAB_BANKS);
    assert!(!ctrl.is_diagnostic_spotlight_active());

    ctrl.navigate_to_diagnostic(same_idx);
    assert!(ctrl.is_diagnostic_spotlight_active());
    assert!(ctrl.request_reload_project());
    assert!(!ctrl.is_diagnostic_spotlight_active());

    ctrl.diagnostics.push(DiagnosticView {
        severity: "warning".to_string(),
        code: "bus_rtpc_noop_target_quirk".to_string(),
        entity_type: "bus".to_string(),
        entity_id: "master".to_string(),
        field_path: "buses.master.rtpc.pan".to_string(),
        message: "pan noop".to_string(),
    });
    let new_proj_diag_idx = ctrl.diagnostics.len() - 1;
    ctrl.navigate_to_diagnostic(new_proj_diag_idx);
    assert!(ctrl.is_diagnostic_spotlight_active());
    ctrl.new_project();
    assert!(!ctrl.is_diagnostic_spotlight_active());

    let _ = fs::remove_dir_all(&root);
}
