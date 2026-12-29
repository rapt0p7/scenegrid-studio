use super::helpers::*;
use super::*;
use std::fs;

#[test]
fn desktop_controller_full_entity_list_crud_including_bus_sends() {
    let root = temp_dir("crud");
    let wav_bytes = make_raw_wav(1, 1, 48_000, 16, 4_800);
    fs::create_dir_all(root.join("raw")).unwrap();
    fs::write(root.join("raw/hit.wav"), &wav_bytes).unwrap();

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = root.join("crud.studio.json").to_string_lossy().into_owned();
    ctrl.save_project_as();

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        send_target: String::new(),
        send_gain: String::new(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bus_form = BusFormState {
        id: "fx".to_string(),
        gain: "0.9".to_string(),
        send_target: "master".to_string(),
        send_gain: "0.5".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert_eq!(ctrl.snapshot.buses.len(), 2);

    // Removing send with empty target gives helpful banner
    ctrl.remove_bus_send("fx", "");
    assert!(ctrl.status_is_error);

    ctrl.select_bus("fx");
    assert_eq!(ctrl.bus_form.send_target, "master");
    ctrl.remove_bus_send("fx", "master");
    assert!(!ctrl.status_is_error);
    assert!(ctrl.bus_form.send_target.is_empty());
    assert!(
        ctrl.snapshot
            .buses
            .iter()
            .find(|b| b.id == "fx")
            .unwrap()
            .sends
            .is_empty()
    );

    // Add then remove asset, sound, bank, snapshot, event, bus
    ctrl.asset_form = AssetFormState {
        stem: "hit".to_string(),
        source_path: "raw/hit.wav".to_string(),
    };
    ctrl.save_asset();
    assert_eq!(ctrl.snapshot.assets.len(), 1);
    ctrl.validate_asset("hit");
    assert!(!ctrl.status_is_error);

    ctrl.sound_form = SoundFormState {
        id: "hit".to_string(),
        bus_id: "fx".to_string(),
        source_path: "raw/hit.wav".to_string(),
        stem: "hit".to_string(),
        bank_id: "main".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();
    assert_eq!(ctrl.snapshot.sounds.len(), 1);
    assert_eq!(ctrl.snapshot.banks.len(), 1);

    ctrl.snapshot_form = SnapshotFormState {
        id: "pause".to_string(),
        bus_id: "fx".to_string(),
        gain: "0.2".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_gain();
    assert_eq!(ctrl.snapshot.snapshots.len(), 1);

    ctrl.event_form = EventFormState {
        id: "on_hit".to_string(),
        action_index: 0,
        target: "hit".to_string(),
        allow_tail: false,
        fade_out: String::new(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();
    assert_eq!(ctrl.snapshot.events.len(), 1);

    ctrl.remove_event("on_hit");
    assert!(ctrl.snapshot.events.is_empty());
    ctrl.remove_snapshot("pause");
    assert!(ctrl.snapshot.snapshots.is_empty());
    ctrl.remove_bank("main");
    assert!(ctrl.snapshot.banks.is_empty());
    ctrl.remove_sound("hit");
    assert!(ctrl.snapshot.sounds.is_empty());
    ctrl.remove_asset("hit");
    assert!(ctrl.snapshot.assets.is_empty());
    ctrl.remove_bus("fx");
    assert_eq!(ctrl.snapshot.buses.len(), 1);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_removes_snapshot_bus_override_refreshes_diagnostics_and_guards_errors() {
    let root = temp_dir("snap-override-remove");
    let wav_path = root.join("raw-assets/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_raw_wav(1, 1, 48_000, 16, 4_800)).unwrap();

    let proj_path = root.join("snap_override.studio.json");
    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();

    for bus_id in ["master", "sfx"] {
        ctrl.bus_form = BusFormState {
            id: bus_id.to_string(),
            gain: "1.0".to_string(),
            send_target: String::new(),
            send_gain: String::new(),
            ..BusFormState::default()
        };
        ctrl.save_bus();
    }
    ctrl.sound_form = SoundFormState {
        id: "ping".to_string(),
        bus_id: "master".to_string(),
        source_path: "raw-assets/ping.wav".to_string(),
        stem: String::new(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    // Snapshot with master, sfx, and an unknown bus override (triggers unknown_bus_reference).
    ctrl.snapshot_form = SnapshotFormState {
        id: "quiet".to_string(),
        bus_id: "master".to_string(),
        gain: "0.5".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_gain();
    ctrl.snapshot_form = SnapshotFormState {
        id: "quiet".to_string(),
        bus_id: "sfx".to_string(),
        gain: "0.25".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_gain();
    ctrl.snapshot_form = SnapshotFormState {
        id: "quiet".to_string(),
        bus_id: "ghost_bus".to_string(),
        gain: "0.1".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_gain();
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "unknown_bus_reference" && d.entity_id == "quiet")
    );

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    let before_err_snapshots = ctrl.snapshot.snapshots.clone();

    // Validation guards: empty inputs, missing snapshot, and missing override fail cleanly without mutating or dirtying.
    ctrl.remove_snapshot_bus_gain("quiet", "");
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.snapshot.snapshots, before_err_snapshots);

    ctrl.remove_snapshot_bus_gain("missing_snap", "master");
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.snapshot.snapshots, before_err_snapshots);

    ctrl.remove_snapshot_bus_gain("quiet", "unconfigured_bus");
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.snapshot.snapshots, before_err_snapshots);

    // Removing the bad override clears the unknown_bus_reference diagnostic and marks dirty.
    ctrl.select_snapshot("quiet");
    assert_eq!(ctrl.snapshot_form.bus_id, "ghost_bus");
    ctrl.remove_snapshot_bus_gain("quiet", "ghost_bus");
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert!(
        !ctrl
            .diagnostics
            .iter()
            .any(|d| d.code == "unknown_bus_reference")
    );
    assert_eq!(ctrl.snapshot_form.bus_id, "master");
    assert_eq!(
        ctrl.snapshot.snapshots[0].bus_gains,
        vec![
            ("master".to_string(), Some(0.5)),
            ("sfx".to_string(), Some(0.25)),
        ]
    );
    assert_eq!(ctrl.snapshot.buses.len(), 2);

    // Removing remaining overrides leaves the snapshot present with an empty override list.
    ctrl.remove_snapshot_bus_gain("quiet", "master");
    assert_eq!(
        ctrl.snapshot.snapshots[0].bus_gains,
        vec![("sfx".to_string(), Some(0.25))]
    );
    ctrl.remove_snapshot_bus_gain("quiet", "sfx");
    assert_eq!(ctrl.snapshot.snapshots.len(), 1);
    assert!(ctrl.snapshot.snapshots[0].bus_gains.is_empty());
    assert!(ctrl.snapshot_form.bus_id.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_editing_bus_gain_and_sends_preserves_filter_and_sidechain() {
    let root = temp_dir("bus-filter-sidechain-preserve");
    let proj_path = root.join("buses.studio.json");

    let project_json = r#"{
  "metadata": {
"studio_format_version": "1.0.0",
"target_console_version": "0.4.0",
"target_console_commit": "5792402dde290faf7961af23237f1aff69117c25",
"project_name": "Bus Preservation"
  },
  "buses": {
"master": {
  "gain": 1.0
},
"reverb_bus": {
  "gain": 0.6,
  "filter": {
    "type": "reverb",
    "reverbTime": 2.4,
    "reverbDecay": 3.0
  },
  "sends": {
    "master": 1.0
  }
},
"sfx": {
  "gain": 0.8,
  "filter": {
    "type": "lowpass",
    "frequency": 2200.0,
    "Q": 1.5
  },
  "sends": {
    "master": 0.9
  },
  "sidechain": {
    "enabled": true
  }
}
  }
}
"#;
    fs::write(&proj_path, project_json).unwrap();

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.open_project();
    assert!(!ctrl.status_is_error);

    // Edit `sfx` gain and send via the M1/M2 bus form.
    ctrl.select_bus("sfx");
    ctrl.bus_form.gain = "0.65".to_string();
    ctrl.bus_form.send_target = "reverb_bus".to_string();
    ctrl.bus_form.send_gain = "0.4".to_string();
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);

    // Edit `reverb_bus` gain and remove its send edge.
    ctrl.select_bus("reverb_bus");
    ctrl.bus_form.gain = "0.55".to_string();
    ctrl.bus_form.send_target.clear();
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);
    ctrl.remove_bus_send("reverb_bus", "master");
    assert!(!ctrl.status_is_error);

    // Verify snapshot views still hold untouched filter and sidechain values.
    let sfx_view = ctrl.snapshot.buses.iter().find(|b| b.id == "sfx").unwrap();
    assert_eq!(sfx_view.gain, Some(0.65));
    assert_eq!(
        sfx_view.sends,
        vec![("master".to_string(), 0.9), ("reverb_bus".to_string(), 0.4),]
    );
    assert!(sfx_view.filter.is_some());
    assert_eq!(sfx_view.sidechain.map(|s| s.enabled), Some(true));

    // Save to disk, reopen into a fresh controller, and verify exact fields survived round-trip.
    ctrl.save_project();
    assert!(!ctrl.status_is_error);

    let saved_raw = fs::read_to_string(&proj_path).unwrap();
    assert!(saved_raw.contains("\"type\": \"lowpass\""));
    assert!(saved_raw.contains("\"Q\": 1.5"));
    assert!(saved_raw.contains("\"enabled\": true"));
    assert!(saved_raw.contains("\"type\": \"reverb\""));
    assert!(saved_raw.contains("\"reverbTime\": 2.4"));
    assert!(saved_raw.contains("\"reverbDecay\": 3.0"));

    let mut reopened = DesktopController::new();
    reopened.project_path_input = proj_path.to_string_lossy().into_owned();
    reopened.open_project();
    assert!(!reopened.status_is_error);

    let reopened_sfx = reopened
        .snapshot
        .buses
        .iter()
        .find(|b| b.id == "sfx")
        .unwrap();
    assert_eq!(reopened_sfx.gain, Some(0.65));
    assert_eq!(
        reopened_sfx.filter,
        Some(studio_core::operations::BusFilterConfig::biquad(
            studio_core::operations::BiquadFilterType::Lowpass,
            2200.0,
            Some(1.5),
        ))
    );
    assert_eq!(
        reopened_sfx.sidechain,
        Some(studio_core::operations::BusSidechainConfig { enabled: true })
    );

    let reopened_reverb = reopened
        .snapshot
        .buses
        .iter()
        .find(|b| b.id == "reverb_bus")
        .unwrap();
    assert_eq!(reopened_reverb.gain, Some(0.55));
    assert!(reopened_reverb.sends.is_empty());
    assert_eq!(
        reopened_reverb.filter,
        Some(studio_core::operations::BusFilterConfig::reverb(
            Some(2.4),
            Some(3.0),
        ))
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_select_bus_and_reset_populate_filter_and_sidechain_draft_fields() {
    let root = temp_dir("bus-select-filter-drafts");
    let proj_path = root.join("select_bus.studio.json");

    let project_json = r#"{
  "metadata": {
"studio_format_version": "1.0.0",
"target_console_version": "0.4.0",
"target_console_commit": "5792402dde290faf7961af23237f1aff69117c25",
"project_name": "Select Bus Drafts"
  },
  "buses": {
"b_none": {
  "gain": 1.0
},
"b_bq_q": {
  "gain": 0.9,
  "filter": {
    "type": "peaking",
    "frequency": 1800.0,
    "Q": 2.5
  },
  "sidechain": {
    "enabled": true
  }
},
"b_bq_no_q": {
  "gain": 0.85,
  "filter": {
    "type": "allpass",
    "frequency": 640.0
  }
},
"b_rev_full": {
  "gain": 0.6,
  "filter": {
    "type": "reverb",
    "reverbTime": 2.5,
    "reverbDecay": 3.5
  }
},
"b_rev_defaults": {
  "gain": 0.5,
  "filter": {
    "type": "reverb"
  }
}
  }
}
"#;
    fs::write(&proj_path, project_json).unwrap();

    let mut ctrl = DesktopController::new();
    assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!ctrl.status_is_error);

    // Select biquad with Q + sidechain enabled.
    ctrl.select_bus("b_bq_q");
    assert!(ctrl.bus_form.sidechain_enabled);
    assert_eq!(ctrl.bus_form.filter_type_index, 6);
    assert_eq!(ctrl.bus_form.filter_frequency, "1800");
    assert_eq!(ctrl.bus_form.filter_q, "2.5");
    assert!(ctrl.bus_form.filter_reverb_time.is_empty());
    assert!(ctrl.bus_form.filter_reverb_decay.is_empty());

    // Select biquad without Q.
    ctrl.select_bus("b_bq_no_q");
    assert!(!ctrl.bus_form.sidechain_enabled);
    assert_eq!(ctrl.bus_form.filter_type_index, 8);
    assert_eq!(ctrl.bus_form.filter_frequency, "640");
    assert!(ctrl.bus_form.filter_q.is_empty());
    assert!(ctrl.bus_form.filter_reverb_time.is_empty());
    assert!(ctrl.bus_form.filter_reverb_decay.is_empty());

    // Select reverb with parameters.
    ctrl.select_bus("b_rev_full");
    assert!(!ctrl.bus_form.sidechain_enabled);
    assert_eq!(ctrl.bus_form.filter_type_index, 9);
    assert!(ctrl.bus_form.filter_frequency.is_empty());
    assert!(ctrl.bus_form.filter_q.is_empty());
    assert_eq!(ctrl.bus_form.filter_reverb_time, "2.5");
    assert_eq!(ctrl.bus_form.filter_reverb_decay, "3.5");

    // Select reverb with defaults.
    ctrl.select_bus("b_rev_defaults");
    assert_eq!(ctrl.bus_form.filter_type_index, 9);
    assert!(ctrl.bus_form.filter_reverb_time.is_empty());
    assert!(ctrl.bus_form.filter_reverb_decay.is_empty());

    // Select bus with no filter clears all filter/sidechain fields.
    ctrl.select_bus("b_bq_q");
    ctrl.select_bus("b_none");
    assert!(!ctrl.bus_form.sidechain_enabled);
    assert_eq!(ctrl.bus_form.filter_type_index, 0);
    assert!(ctrl.bus_form.filter_frequency.is_empty());
    assert!(ctrl.bus_form.filter_q.is_empty());
    assert!(ctrl.bus_form.filter_reverb_time.is_empty());
    assert!(ctrl.bus_form.filter_reverb_decay.is_empty());

    // Switching to biquad from none/reverb populates default 1000 Hz only when empty, without marking dirty.
    ctrl.set_bus_filter_type_index(1);
    assert_eq!(ctrl.bus_form.filter_frequency, "1000");
    assert!(!ctrl.has_unsaved_changes);

    ctrl.bus_form.filter_frequency = "2400".to_string();
    ctrl.set_bus_filter_type_index(2);
    assert_eq!(ctrl.bus_form.filter_frequency, "2400");

    // Creating a new project resets the bus form cleanly.
    ctrl.select_bus("b_bq_q");
    ctrl.new_project();
    assert_eq!(ctrl.bus_form.id, "master");
    assert_eq!(ctrl.bus_form.gain, "1.0");
    assert!(!ctrl.bus_form.sidechain_enabled);
    assert_eq!(ctrl.bus_form.filter_type_index, 0);
    assert!(ctrl.bus_form.filter_frequency.is_empty());
    assert!(ctrl.bus_form.filter_q.is_empty());
    assert!(ctrl.bus_form.filter_reverb_time.is_empty());
    assert!(ctrl.bus_form.filter_reverb_decay.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_bus_filter_and_sidechain_authoring_round_trips_and_exports() {
    let root = temp_dir("bus-filter-authoring-export");
    let wav_path = root.join("raw/tone.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

    let proj_path = root.join("authoring.studio.json");
    let out_combined = root.join("out_combined");
    let out_split = root.join("out_split");
    let out_ts = root.join("out_ts");

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.has_unsaved_changes);

    // Save master bus with default none/off.
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert!(ctrl.has_unsaved_changes);

    // Save sfx bus with biquad + sidechain enabled.
    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.85".to_string(),
        send_target: "master".to_string(),
        send_gain: "0.9".to_string(),
        sidechain_enabled: true,
        filter_type_index: 3, // bandpass
        filter_frequency: "1400".to_string(),
        filter_q: "1.2".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);

    // Switch sfx to reverb and toggle sidechain off, then back on.
    ctrl.select_bus("sfx");
    ctrl.bus_form.filter_type_index = 9; // reverb
    ctrl.bus_form.filter_reverb_time = "2.25".to_string();
    ctrl.bus_form.filter_reverb_decay = "3.0".to_string();
    ctrl.bus_form.sidechain_enabled = false;
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);
    let after_reverb = ctrl
        .snapshot
        .buses
        .iter()
        .find(|b| b.id == "sfx")
        .unwrap()
        .clone();
    assert_eq!(
        after_reverb.filter,
        Some(BusFilterConfig::reverb(Some(2.25), Some(3.0)))
    );
    assert_eq!(after_reverb.sidechain, None);

    // Toggle sidechain back on and clear filter back to none.
    ctrl.select_bus("sfx");
    ctrl.bus_form.filter_type_index = 0;
    ctrl.bus_form.sidechain_enabled = true;
    ctrl.save_bus();
    let after_clear = ctrl
        .snapshot
        .buses
        .iter()
        .find(|b| b.id == "sfx")
        .unwrap()
        .clone();
    assert_eq!(after_clear.filter, None);
    assert_eq!(
        after_clear.sidechain,
        Some(BusSidechainConfig { enabled: true })
    );

    // Add an aux bus with highshelf (no Q) and a reverb bus with defaults for export verification.
    ctrl.bus_form = BusFormState {
        id: "fx_bq".to_string(),
        gain: "0.75".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        sidechain_enabled: false,
        filter_type_index: 5, // highshelf
        filter_frequency: "4200".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "fx_rev".to_string(),
        gain: "0.6".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        sidechain_enabled: true,
        filter_type_index: 9, // reverb
        filter_reverb_time: "1.75".to_string(),
        filter_reverb_decay: String::new(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    // Add leaf sound so export succeeds cleanly.
    ctrl.sound_form = SoundFormState {
        id: "tone".to_string(),
        bus_id: "sfx".to_string(),
        source_path: "raw/tone.wav".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    // Reopen into fresh controller and verify all buses round-tripped.
    let mut reopened = DesktopController::new();
    assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!reopened.status_is_error);
    let bq = reopened
        .snapshot
        .buses
        .iter()
        .find(|b| b.id == "fx_bq")
        .unwrap();
    assert_eq!(
        bq.filter,
        Some(BusFilterConfig::biquad(
            BiquadFilterType::Highshelf,
            4200.0,
            None
        ))
    );
    let rev = reopened
        .snapshot
        .buses
        .iter()
        .find(|b| b.id == "fx_rev")
        .unwrap();
    assert_eq!(rev.filter, Some(BusFilterConfig::reverb(Some(1.75), None)));
    assert_eq!(rev.sidechain, Some(BusSidechainConfig { enabled: true }));

    // Export across all 3 packaging modes.
    for (mode_idx, out_dir, target_file) in [
        (0, &out_combined, "scenegrid.config.json"),
        (1, &out_split, "buses.json"),
        (2, &out_ts, "Buses.ts"),
    ] {
        reopened.packaging_mode_index = mode_idx;
        reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        reopened.export_package();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        let exported = fs::read_to_string(out_dir.join(target_file)).unwrap();
        assert!(exported.contains("\"highshelf\""));
        assert!(exported.contains("4200"));
        assert!(exported.contains("\"reverb\""));
        assert!(exported.contains("\"reverbTime\": 1.75"));
        assert!(exported.contains("\"enabled\": true"));
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_rejects_malformed_filter_inputs_and_surfaces_bound_diagnostics() {
    let mut ctrl = DesktopController::new();
    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.8".to_string(),
        sidechain_enabled: true,
        filter_type_index: 1, // lowpass
        filter_frequency: "1200".to_string(),
        filter_q: "0.707".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);
    ctrl.has_unsaved_changes = false;

    let saved_before_errors = ctrl.snapshot.buses.clone();

    // Non-numeric / blank required / non-finite strings must fail cleanly without mutating or dirtying.
    let malformed_cases = [
        (1, "", "", "", ""),
        (1, "abc", "", "", ""),
        (1, "NaN", "", "", ""),
        (1, "1200", "bad_q", "", ""),
        (1, "1200", "inf", "", ""),
        (9, "", "", "bad_time", ""),
        (9, "", "", "2.0", "bad_decay"),
    ];

    for (mode, freq, q, rev_time, rev_decay) in malformed_cases {
        ctrl.select_bus("sfx");
        ctrl.bus_form.filter_type_index = mode;
        ctrl.bus_form.filter_frequency = freq.to_string();
        ctrl.bus_form.filter_q = q.to_string();
        ctrl.bus_form.filter_reverb_time = rev_time.to_string();
        ctrl.bus_form.filter_reverb_decay = rev_decay.to_string();
        ctrl.save_bus();
        assert!(
            ctrl.status_is_error,
            "expected error for mode={mode} freq={freq} q={q}"
        );
        assert!(!ctrl.has_unsaved_changes);
        assert_eq!(ctrl.snapshot.buses, saved_before_errors);
    }

    // Invalid numeric bounds (e.g., frequency=0, reverbTime=-1) route to studio-core and surface `invalid_bus_filter`.
    ctrl.select_bus("sfx");
    ctrl.bus_form.filter_type_index = 1;
    ctrl.bus_form.filter_frequency = "0".to_string();
    ctrl.bus_form.filter_q.clear();
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.diagnostics.iter().any(|d| {
        d.code == "invalid_bus_filter"
            && d.entity_type == "bus"
            && d.entity_id == "sfx"
            && d.field_path == "buses.sfx.filter.frequency"
    }));

    ctrl.select_bus("sfx");
    ctrl.bus_form.filter_type_index = 9;
    ctrl.bus_form.filter_reverb_time = "-1".to_string();
    ctrl.bus_form.filter_reverb_decay = "0".to_string();
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.diagnostics.iter().any(|d| {
        d.code == "invalid_bus_filter"
            && d.entity_type == "bus"
            && d.entity_id == "sfx"
            && d.field_path == "buses.sfx.filter.reverbTime"
    }));
    assert!(ctrl.diagnostics.iter().any(|d| {
        d.code == "invalid_bus_filter"
            && d.entity_type == "bus"
            && d.entity_id == "sfx"
            && d.field_path == "buses.sfx.filter.reverbDecay"
    }));
}

#[test]
fn mixer_channels_ordering_sound_counts_badges_sends_and_gain_formatting() {
    let mut ctrl = DesktopController::new();

    // Create reverb, music (sidechain + send -> reverb), and master (filter) in non-sorted order.
    ctrl.bus_form = BusFormState {
        id: "reverb".to_string(),
        gain: "0.5".to_string(),
        filter_type_index: BUS_FILTER_REVERB_INDEX,
        filter_reverb_time: "2.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "music".to_string(),
        gain: "0.0".to_string(),
        send_target: "reverb".to_string(),
        send_gain: "0.4".to_string(),
        sidechain_enabled: true,
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        filter_type_index: 1, // lowpass
        filter_frequency: "1000".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "ambience".to_string(),
        gain: "2.0".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    // Route two leaf sounds to music and one to ambience (no WAV needed for model view).
    for (sid, bus) in [("bgm_a", "music"), ("bgm_b", "music"), ("wind", "ambience")] {
        ctrl.sound_form = SoundFormState {
            id: sid.to_string(),
            bus_id: bus.to_string(),
            bank_id: "core".to_string(),
            ..SoundFormState::default()
        };
        ctrl.save_sound();
    }

    ctrl.select_bus("music");
    let base_channels = ctrl.mixer_channels();
    let ids: Vec<&str> = base_channels.iter().map(|c| c.bus_id.as_str()).collect();
    assert_eq!(ids, vec!["master", "ambience", "music", "reverb"]);

    let master = &base_channels[0];
    assert!(!master.is_selected);
    assert_eq!(master.gain_label, "1.00  0.0 dB");
    assert!(master.has_filter);
    assert_eq!(master.filter_badge, "FX");
    assert_eq!(master.filter_detail, "lowpass 1000Hz");
    assert!(!master.sidechain_enabled);
    assert!(!master.is_overridden);
    assert_eq!(master.sends_summary, "Direct");
    assert_eq!(master.sound_count, 0);

    let ambience = &base_channels[1];
    assert_eq!(ambience.gain_label, "2.00  +6.0 dB");
    assert_eq!(ambience.sends_summary, "master:1");
    assert_eq!(ambience.sound_count, 1);

    let music = &base_channels[2];
    assert!(music.is_selected);
    assert_eq!(music.gain_label, "0.00  -inf dB");
    assert!(music.sidechain_enabled);
    assert_eq!(music.sends_summary, "reverb:0.4");
    assert_eq!(music.sound_count, 2);

    let reverb = &base_channels[3];
    assert_eq!(reverb.gain_label, "0.50  -6.0 dB");
    assert_eq!(reverb.filter_badge, "FX");
    assert_eq!(reverb.filter_detail, "reverb 2.0s");

    // Author snapshot overrides: master clears filter, music multiplies send, ambience removes send.
    ctrl.snapshot_form = SnapshotFormState {
        id: "pause".to_string(),
        bus_id: "master".to_string(),
        gain: "0.5".to_string(),
        filter_type_index: SNAP_FILTER_CLEAR_INDEX,
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();

    ctrl.snapshot_form = SnapshotFormState {
        id: "pause".to_string(),
        bus_id: "music".to_string(),
        gain: "0.25".to_string(),
        filter_type_index: 2, // highpass in snapshot combo (index 1 is Clear, 2 is Lowpass, 3 is Highpass)
        filter_frequency: "500".to_string(),
        send_target: "reverb".to_string(),
        send_mode_index: SNAP_SEND_MODE_MULTIPLY,
        send_multiplier: "0.5".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.save_snapshot_bus_send();

    ctrl.snapshot_form = SnapshotFormState {
        id: "pause".to_string(),
        bus_id: "ambience".to_string(),
        gain: "0.8".to_string(),
        send_target: "master".to_string(),
        send_mode_index: SNAP_SEND_MODE_REMOVE,
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.save_snapshot_bus_send();

    assert_eq!(
        ctrl.mixer_snapshot_options(),
        vec![MIXER_PREVIEW_BASE_LABEL, "pause"]
    );
    ctrl.set_mixer_preview_snapshot("pause");
    assert_eq!(ctrl.mixer_snapshot_selected_index(), 1);

    let snap_channels = ctrl.mixer_channels();
    let s_master = &snap_channels[0];
    assert!(s_master.is_overridden);
    assert_eq!(s_master.effective_gain, 0.5);
    assert_eq!(s_master.base_gain, 1.0);
    assert_eq!(s_master.gain_label, "0.50  -6.0 dB");
    assert!(!s_master.has_filter);
    assert_eq!(s_master.filter_badge, "FX CLR");
    assert_eq!(s_master.filter_detail, "cleared");

    let s_ambience = &snap_channels[1];
    assert!(s_ambience.is_overridden);
    assert_eq!(s_ambience.sends_summary, "master (off)");

    let s_music = &snap_channels[2];
    assert!(s_music.is_overridden);
    assert_eq!(s_music.filter_badge, "FX OVR");
    assert_eq!(s_music.sends_summary, "reverb:0.2 (x0.5)");

    let s_reverb = &snap_channels[3];
    assert!(!s_reverb.is_overridden);
    assert_eq!(s_reverb.effective_gain, 0.5);
    assert_eq!(s_reverb.filter_badge, "FX");
}

#[test]
fn commit_mixer_bus_gain_base_mix_preserves_fields_noop_guard_and_single_undo() {
    let root = temp_dir("m54-base-mix-fader");
    fs::create_dir_all(&root).unwrap();
    let proj_path = root.join("mixer.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "1.0".to_string(),
        send_target: "master".to_string(),
        send_gain: "0.35".to_string(),
        sidechain_enabled: true,
        filter_type_index: 1, // lowpass
        filter_frequency: "1200".to_string(),
        filter_q: "0.7".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));
    assert!(!ctrl.has_unsaved_changes);

    let rev_before = ctrl.history_state().current_revision;
    let undo_before = ctrl.history_state().undo_depth;

    // No-op commit at exact same gain produces zero undo entry and stays clean.
    ctrl.commit_mixer_bus_gain("sfx", 1.0);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.history_state().current_revision, rev_before);
    assert_eq!(ctrl.history_state().undo_depth, undo_before);
    assert!(!ctrl.has_unsaved_changes);

    // Commit clamped & rounded gain (> MAX_MIXER_FADER_GAIN clamps to 2.0; 0.746 -> 0.75).
    ctrl.commit_mixer_bus_gain("sfx", 0.746);
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().undo_depth, undo_before + 1);
    assert_eq!(ctrl.bus_form.id, "sfx");
    assert_eq!(ctrl.bus_form.gain, "0.75");

    let sfx = ctrl.snapshot.buses.iter().find(|b| b.id == "sfx").unwrap();
    assert_eq!(sfx.gain, Some(0.75));
    assert_eq!(sfx.sends, vec![("master".to_string(), 0.35)]);
    assert!(sfx.sidechain.is_some_and(|sc| sc.enabled));
    std::assert_matches!(
        sfx.filter,
        Some(BusFilterConfig::Biquad {
            filter_type: BiquadFilterType::Lowpass,
            frequency,
            q: Some(q_val),
        }) if (frequency - 1200.0).abs() < 1e-9 && (q_val - 0.7).abs() < 1e-9
    );

    // Clamp upper bound to 2.0 in a second commit, then undo once back to 0.75 and once back to 1.0.
    ctrl.commit_mixer_bus_gain("sfx", 3.5);
    assert_eq!(ctrl.bus_form.gain, "2");
    ctrl.undo();
    assert_eq!(ctrl.bus_form.gain, "0.75");
    ctrl.undo();
    assert_eq!(ctrl.bus_form.gain, "1");
    assert!(!ctrl.has_unsaved_changes);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn commit_mixer_bus_gain_snapshot_preview_preserves_override_triggers_ghost_ducking_and_single_undo()
 {
    let mut ctrl = DesktopController::new();

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "music".to_string(),
        gain: "1.0".to_string(),
        sidechain_enabled: true,
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "vo".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    // Sound on `vo` bus ducks `music` bus.
    ctrl.sound_form = SoundFormState {
        id: "line_01".to_string(),
        bus_id: "vo".to_string(),
        bank_id: "core".to_string(),
        ducking_enabled: true,
        ducking_targets: "music".to_string(),
        ducking_intensity: "0.5".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    // Snapshot `cutscene` already overrides `music` with filter + send.
    ctrl.snapshot_form = SnapshotFormState {
        id: "cutscene".to_string(),
        bus_id: "music".to_string(),
        gain: "0.6".to_string(),
        filter_type_index: 2, // lowpass
        filter_frequency: "800".to_string(),
        send_target: "master".to_string(),
        send_mode_index: SNAP_SEND_MODE_MULTIPLY,
        send_multiplier: "0.75".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.save_snapshot_bus_send();

    ctrl.set_mixer_preview_snapshot("cutscene");
    let undo_before = ctrl.history_state().undo_depth;

    // 1. Dragging `music` in Snapshot Preview updates gain while preserving filter & sends.
    ctrl.commit_mixer_bus_gain("music", 0.3);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.history_state().undo_depth, undo_before + 1);
    assert_eq!(ctrl.snapshot_form.gain, "0.3");

    let music_ov = ctrl
        .snapshot
        .snapshots
        .iter()
        .find(|s| s.id == "cutscene")
        .unwrap()
        .bus_overrides
        .iter()
        .find(|bo| bo.bus_id == "music")
        .unwrap();
    assert_eq!(music_ov.gain, Some(0.3));
    std::assert_matches!(
        music_ov.filter,
        SnapshotFilterOverride::Set(BusFilterConfig::Biquad {
            filter_type: BiquadFilterType::Lowpass,
            frequency,
            ..
        }) if (frequency - 800.0).abs() < 1e-9
    );
    assert_eq!(
        music_ov.sends,
        vec![("master".to_string(), SnapshotSendOverride::Set(0.75))]
    );

    // 2. Dragging `vo` (which had no override yet) to 0.0 creates an override and triggers live GhostDuckingRisk.
    assert!(
        !ctrl
            .diagnostics
            .iter()
            .any(|d| d.code == "ghost_ducking_risk")
    );
    ctrl.commit_mixer_bus_gain("vo", 0.0);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.history_state().undo_depth, undo_before + 2);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "ghost_ducking_risk" && d.entity_id == "line_01")
    );

    let vo_channel = ctrl
        .mixer_channels()
        .into_iter()
        .find(|c| c.bus_id == "vo")
        .unwrap();
    assert!(vo_channel.is_overridden);
    assert_eq!(vo_channel.effective_gain, 0.0);
    assert_eq!(vo_channel.base_gain, 1.0);
    assert_eq!(vo_channel.gain_label, "0.00  -inf dB");

    // 3. Single undo removes `vo` override and clears GhostDuckingRisk; second undo restores `music` to 0.6.
    ctrl.undo();
    assert!(
        !ctrl
            .diagnostics
            .iter()
            .any(|d| d.code == "ghost_ducking_risk")
    );
    let vo_channel_after = ctrl
        .mixer_channels()
        .into_iter()
        .find(|c| c.bus_id == "vo")
        .unwrap();
    assert!(!vo_channel_after.is_overridden);
    assert_eq!(vo_channel_after.effective_gain, 1.0);

    ctrl.undo();
    let music_channel_after = ctrl
        .mixer_channels()
        .into_iter()
        .find(|c| c.bus_id == "music")
        .unwrap();
    assert_eq!(music_channel_after.effective_gain, 0.6);
}

#[test]
fn mixer_preview_snapshot_follows_rename_resets_on_delete_and_project_reset() {
    let mut ctrl = DesktopController::new();
    ctrl.save_bus();

    ctrl.snapshot_form = SnapshotFormState {
        id: "combat".to_string(),
        bus_id: "master".to_string(),
        gain: "0.7".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();

    ctrl.set_mixer_preview_snapshot("combat");
    assert_eq!(ctrl.mixer_preview_snapshot_id, "combat");

    ctrl.rename_selected_snapshot("boss_fight");
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.mixer_preview_snapshot_id, "boss_fight");

    ctrl.undo();
    assert_eq!(ctrl.mixer_preview_snapshot_id, "combat");

    ctrl.redo();
    assert_eq!(ctrl.mixer_preview_snapshot_id, "boss_fight");

    ctrl.remove_snapshot("boss_fight");
    assert_eq!(ctrl.mixer_preview_snapshot_id, "");
    assert_eq!(ctrl.mixer_snapshot_selected_index(), 0);

    ctrl.snapshot_form = SnapshotFormState {
        id: "stealth".to_string(),
        bus_id: "master".to_string(),
        gain: "0.4".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.set_mixer_preview_snapshot("stealth");
    assert_eq!(ctrl.mixer_preview_snapshot_id, "stealth");

    ctrl.new_project();
    assert_eq!(ctrl.mixer_preview_snapshot_id, "");
}

#[test]
fn mixer_navigation_modes_edit_bus_open_snapshot_and_bus_diagnostic() {
    let mut ctrl = DesktopController::new();
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.9".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    // Selecting a bus on the Console keeps Console active.
    ctrl.mixer_select_bus("master");
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);
    assert_eq!(ctrl.bus_form.id, "master");

    // Clicking Edit on a channel strip selects the bus and switches to Inspector.
    ctrl.mixer_edit_bus("sfx");
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);
    assert_eq!(ctrl.bus_form.id, "sfx");

    // Switching back to Console, then starting a new bus switches to Inspector.
    ctrl.set_mixer_subview_mode(MIXER_SUBVIEW_CONSOLE);
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);
    ctrl.start_new_entity(TAB_BUSES);
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);

    // Open Snapshot jumps to Snapshots tab with previewed snapshot selected.
    ctrl.snapshot_form = SnapshotFormState {
        id: "menu".to_string(),
        bus_id: "master".to_string(),
        gain: "0.5".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.set_mixer_preview_snapshot("menu");
    ctrl.open_mixer_preview_snapshot();
    assert_eq!(ctrl.active_tab, TAB_SNAPSHOTS);
    assert_eq!(ctrl.active_snapshot_id(), Some("menu"));

    // Navigating to a Bus diagnostic switches to Buses tab in Bus Inspector mode.
    ctrl.set_mixer_subview_mode(MIXER_SUBVIEW_CONSOLE);
    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "1.0".to_string(),
        send_target: "missing_bus".to_string(),
        send_gain: "0.5".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.run_preflight();
    let bus_diag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.entity_type == "bus" && d.entity_id == "sfx")
        .expect("expected diagnostic on sfx bus");
    ctrl.navigate_to_diagnostic(bus_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);
    assert_eq!(ctrl.bus_form.id, "sfx");
}
