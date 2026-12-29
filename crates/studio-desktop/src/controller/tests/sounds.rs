use super::helpers::*;
use super::*;
use std::fs;

#[test]
fn desktop_controller_save_snapshot_gain_preserves_existing_filter_and_sends_overrides() {
    use studio_core::operations::{
        SnapshotBusOverrideView, SnapshotFilterOverride, SnapshotSendOverride,
    };

    let root = temp_dir("snapshot-preserve");
    let proj_path = root.join("snapshot_overrides.studio.json");

    let studio_json = r#"{
  "metadata": {
"studio_format_version": "1.0.0",
"target_console_version": "0.4.0",
"target_console_commit": "5792402dde290faf7961af23237f1aff69117c25",
"project_name": "Snapshot Preserve",
"project_paths": {}
  },
  "export_settings": {
"packaging_mode": "combined_json",
"asset_base_url": "assets",
"emit_bank_id": false,
"emit_cli_handoff": false
  },
  "buses": {
"master": {
  "gain": 1.0,
  "filter": {
    "type": "lowpass",
    "frequency": 12000.0
  }
},
"reverb_aux": {
  "gain": 0.9,
  "sends": {
    "master": 1.0
  }
},
"sfx": {
  "gain": 0.85,
  "sends": {
    "master": 0.5,
    "reverb_aux": 0.3
  }
}
  },
  "sounds": {
"click": {
  "kind": "leaf",
  "bus_id": "sfx",
  "asset_stem": "click",
  "manifest_priority": "low"
}
  },
  "banks": {
"core": {
  "sounds": ["click"]
}
  },
  "snapshots": {
"underwater": {
  "buses": {
    "master": {
      "gain": 0.8,
      "filter": null
    },
    "sfx": {
      "gain": 0.5,
      "filter": {
        "type": "lowpass",
        "frequency": 450.0,
        "Q": 1.5
      },
      "sends": {
        "master": null,
        "reverb_aux": 1.25
      }
    }
  }
}
  },
  "events": {},
  "assets": {
"click": {
  "stem": "click",
  "duration_sec": 0.5,
  "channels": 1,
  "sample_rate": 48000
}
  }
}
"#;
    fs::write(&proj_path, studio_json).unwrap();

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.open_project();
    assert!(!ctrl.status_is_error, "open failed: {}", ctrl.status_banner);

    let expected_master = SnapshotBusOverrideView {
        bus_id: "master".to_string(),
        gain: Some(0.8),
        filter: SnapshotFilterOverride::Clear,
        sends: Vec::new(),
        rtpc: BTreeMap::new(),
    };
    let expected_sfx_before = SnapshotBusOverrideView {
        bus_id: "sfx".to_string(),
        gain: Some(0.5),
        filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
            BiquadFilterType::Lowpass,
            450.0,
            Some(1.5),
        )),
        sends: vec![
            ("master".to_string(), SnapshotSendOverride::Remove),
            ("reverb_aux".to_string(), SnapshotSendOverride::Set(1.25)),
        ],
        rtpc: BTreeMap::new(),
    };
    assert_eq!(
        ctrl.snapshot.snapshots[0].bus_overrides,
        vec![expected_master.clone(), expected_sfx_before]
    );

    // Edit only gain on both buses via the existing M1/M2 Snapshots UI action.
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "sfx".to_string(),
        gain: "0.35".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_gain();
    assert!(
        !ctrl.status_is_error,
        "save_snapshot_gain failed: {}",
        ctrl.status_banner
    );

    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "master".to_string(),
        gain: "0.65".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_gain();
    assert!(
        !ctrl.status_is_error,
        "save_snapshot_gain failed: {}",
        ctrl.status_banner
    );

    let expected_master_after = SnapshotBusOverrideView {
        gain: Some(0.65),
        ..expected_master
    };
    let expected_sfx_after = SnapshotBusOverrideView {
        bus_id: "sfx".to_string(),
        gain: Some(0.35),
        filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
            BiquadFilterType::Lowpass,
            450.0,
            Some(1.5),
        )),
        sends: vec![
            ("master".to_string(), SnapshotSendOverride::Remove),
            ("reverb_aux".to_string(), SnapshotSendOverride::Set(1.25)),
        ],
        rtpc: BTreeMap::new(),
    };
    assert_eq!(
        ctrl.snapshot.snapshots[0].bus_overrides,
        vec![expected_master_after.clone(), expected_sfx_after.clone()]
    );

    ctrl.save_project();
    assert!(!ctrl.status_is_error);

    let saved_raw = fs::read_to_string(&proj_path).unwrap();
    assert!(saved_raw.contains("\"filter\": null"));
    assert!(saved_raw.contains("\"master\": null"));
    assert!(saved_raw.contains("\"reverb_aux\": 1.25"));

    let mut reopened = DesktopController::new();
    reopened.project_path_input = proj_path.to_string_lossy().into_owned();
    reopened.open_project();
    assert!(!reopened.status_is_error);
    assert_eq!(
        reopened.snapshot.snapshots[0].bus_overrides,
        vec![expected_master_after, expected_sfx_after]
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_snapshot_override_selection_autofill_summaries_and_resets() {
    let root = temp_dir("snap-select-summaries");
    let proj_path = root.join("snap_select.studio.json");

    let studio_json = r#"{
  "metadata": {
"studio_format_version": "1.0.0",
"target_console_version": "0.4.0",
"target_console_commit": "5792402dde290faf7961af23237f1aff69117c25",
"project_name": "Snapshot Selection",
"project_paths": {}
  },
  "export_settings": {
"packaging_mode": "combined_json",
"asset_base_url": "assets",
"emit_bank_id": false,
"emit_cli_handoff": false
  },
  "buses": {
"master": { "gain": 1.0 },
"delay_aux": { "gain": 0.8, "sends": { "master": 1.0 } },
"reverb_aux": { "gain": 0.9, "sends": { "master": 1.0 } },
"sfx": { "gain": 0.85, "sends": { "master": 0.5, "reverb_aux": 0.4, "delay_aux": 0.2 } },
"voice": { "gain": 1.0 }
  },
  "sounds": {},
  "banks": {},
  "snapshots": {
"complex": {
  "buses": {
    "master": { "gain": 0.9, "filter": null },
    "reverb_aux": { "gain": 0.75, "filter": { "type": "reverb", "reverbTime": 2.5, "reverbDecay": 1.8 } },
    "sfx": {
      "gain": 0.6,
      "filter": { "type": "bandpass", "frequency": 800.0, "Q": 1.25 },
      "sends": { "delay_aux": null, "reverb_aux": 0.5 }
    },
    "voice": { "gain": 1.1 }
  }
}
  },
  "events": {},
  "assets": {}
}
"#;
    fs::write(&proj_path, studio_json).unwrap();

    let mut ctrl = DesktopController::new();
    assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(!ctrl.has_unsaved_changes);

    let snap = &ctrl.snapshot.snapshots[0];
    assert_eq!(ctrl.active_snapshot_id(), Some("complex"));
    assert_eq!(
        format_snapshot_row_summary(snap),
        "master=0.9 [filter: clear (null)], reverb_aux=0.75 [filter: reverb (time=2.5s, decay=1.8)], sfx=0.6 [filter: bandpass (800 Hz, Q=1.25); sends: delay_aux=remove, reverb_aux=x0.5], voice=1.1"
    );
    assert_eq!(
        format_snapshot_bus_override_summary(&snap.bus_overrides[0]),
        "gain=0.9  |  filter: clear (null)"
    );
    assert_eq!(
        format_snapshot_bus_override_summary(&snap.bus_overrides[2]),
        "gain=0.6  |  filter: bandpass (800 Hz, Q=1.25)  |  sends: delay_aux=remove, reverb_aux=x0.5"
    );
    assert_eq!(
        format_snapshot_bus_override_summary(&snap.bus_overrides[3]),
        "gain=1.1"
    );

    // Opening auto-selected snapshot 'complex' and first bus 'master' (Clear).
    assert_eq!(ctrl.snapshot_form.id, "complex");
    assert_eq!(ctrl.snapshot_form.bus_id, "master");
    assert_eq!(ctrl.snapshot_form.gain, "0.9");
    assert_eq!(ctrl.snapshot_form.filter_type_index, 1);
    assert!(ctrl.snapshot_form.filter_frequency.is_empty());

    // Select 'sfx' (biquad + 2 sends: delay_aux=null, reverb_aux=0.5).
    ctrl.select_snapshot_bus_override("complex", "sfx");
    assert_eq!(ctrl.snapshot_form.bus_id, "sfx");
    assert_eq!(ctrl.snapshot_form.gain, "0.6");
    assert_eq!(ctrl.snapshot_form.filter_type_index, 4); // bandpass (2 + 2)
    assert_eq!(ctrl.snapshot_form.filter_frequency, "800");
    assert_eq!(ctrl.snapshot_form.filter_q, "1.25");
    assert_eq!(ctrl.snapshot_form.send_target, "delay_aux");
    assert_eq!(ctrl.snapshot_form.send_mode_index, 1); // remove base send (null)
    assert!(ctrl.snapshot_form.send_multiplier.is_empty());

    // Select second send override ('reverb_aux' = x0.5).
    ctrl.select_snapshot_bus_send("reverb_aux");
    assert_eq!(ctrl.snapshot_form.send_target, "reverb_aux");
    assert_eq!(ctrl.snapshot_form.send_mode_index, 0);
    assert_eq!(ctrl.snapshot_form.send_multiplier, "0.5");

    // Select 'reverb_aux' bus override (reverb).
    ctrl.select_snapshot_bus_override("complex", "reverb_aux");
    assert_eq!(ctrl.snapshot_form.filter_type_index, 10);
    assert_eq!(ctrl.snapshot_form.filter_reverb_time, "2.5");
    assert_eq!(ctrl.snapshot_form.filter_reverb_decay, "1.8");
    assert!(ctrl.snapshot_form.filter_frequency.is_empty());
    assert!(ctrl.snapshot_form.send_target.is_empty());

    // Switching to a biquad type when Frequency is empty fills "1000" without dirtying.
    ctrl.set_snapshot_filter_type_index(2); // lowpass
    assert_eq!(ctrl.snapshot_form.filter_type_index, 2);
    assert_eq!(ctrl.snapshot_form.filter_frequency, "1000");
    assert!(!ctrl.has_unsaved_changes);

    // User-entered frequency is preserved when switching between biquad types.
    ctrl.snapshot_form.filter_frequency = "650".to_string();
    ctrl.set_snapshot_filter_type_index(7); // peaking
    assert_eq!(ctrl.snapshot_form.filter_frequency, "650");
    assert!(!ctrl.has_unsaved_changes);

    // Select 'voice' (Inherit) resets filter/sends fields.
    ctrl.select_snapshot_bus_override("complex", "voice");
    assert_eq!(ctrl.snapshot_form.filter_type_index, 0);
    assert!(ctrl.snapshot_form.filter_frequency.is_empty());
    assert!(ctrl.snapshot_form.filter_q.is_empty());
    assert!(ctrl.snapshot_form.filter_reverb_time.is_empty());
    assert!(ctrl.snapshot_form.filter_reverb_decay.is_empty());

    // Deleting snapshot resets snapshot form cleanly.
    ctrl.remove_snapshot("complex");
    assert!(ctrl.snapshot.snapshots.is_empty());
    assert!(ctrl.snapshot_form.id.is_empty());
    assert_eq!(ctrl.snapshot_form.bus_id, "master");
    assert_eq!(ctrl.snapshot_form.filter_type_index, 0);

    // new_project resets snapshot form cleanly.
    ctrl.snapshot_form.id = "temp".to_string();
    ctrl.snapshot_form.filter_type_index = 3;
    ctrl.snapshot_form.filter_frequency = "250".to_string();
    ctrl.has_unsaved_changes = false;
    ctrl.new_project();
    assert!(ctrl.snapshot_form.id.is_empty());
    assert_eq!(ctrl.snapshot_form.filter_type_index, 0);
    assert!(ctrl.snapshot_form.filter_frequency.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_snapshot_filter_and_sends_authoring_round_trips_and_exports() {
    let root = temp_dir("snap-authoring-export");
    let wav_path = root.join("raw/tone.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

    let proj_path = root.join("snap_authoring.studio.json");
    let out_combined = root.join("out_combined");
    let out_split = root.join("out_split");
    let out_ts = root.join("out_ts");

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);

    // Setup buses: master (lowpass), reverb_aux -> master, sfx -> master + reverb_aux.
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        filter_type_index: 1,
        filter_frequency: "12000".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "reverb_aux".to_string(),
        gain: "0.9".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.85".to_string(),
        send_target: "master".to_string(),
        send_gain: "0.5".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bus_form.send_target = "reverb_aux".to_string();
    ctrl.bus_form.send_gain = "0.4".to_string();
    ctrl.save_bus();

    ctrl.sound_form = SoundFormState {
        id: "tone".to_string(),
        bus_id: "sfx".to_string(),
        source_path: "raw/tone.wav".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    // 1. Add snapshot 'underwater' -> 'sfx' with Biquad (Q omitted) and two send overrides.
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "sfx".to_string(),
        gain: "0.5".to_string(),
        filter_type_index: 2, // lowpass
        filter_frequency: "700".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.snapshot_form.send_target = "reverb_aux".to_string();
    ctrl.snapshot_form.send_mode_index = 0;
    ctrl.snapshot_form.send_multiplier = "1.5".to_string();
    ctrl.save_snapshot_bus_send();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.snapshot_form.send_target = "master".to_string();
    ctrl.snapshot_form.send_mode_index = 1; // remove base send (null)
    ctrl.save_snapshot_bus_send();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Update filter to Clear (null), then Reverb, then Biquad with Q, verifying sends are preserved.
    ctrl.snapshot_form.filter_type_index = 1; // clear (null)
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error);
    let sfx_clear = ctrl
        .snapshot
        .snapshots
        .iter()
        .find(|s| s.id == "underwater")
        .unwrap()
        .bus_overrides
        .iter()
        .find(|bo| bo.bus_id == "sfx")
        .unwrap()
        .clone();
    assert_eq!(sfx_clear.filter, SnapshotFilterOverride::Clear);
    assert_eq!(sfx_clear.sends.len(), 2);

    ctrl.snapshot_form.filter_type_index = 10; // reverb
    ctrl.snapshot_form.filter_reverb_time = "2.0".to_string();
    ctrl.snapshot_form.filter_reverb_decay = "2.5".to_string();
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error);

    ctrl.snapshot_form.filter_type_index = 2; // lowpass
    ctrl.snapshot_form.filter_frequency = "550".to_string();
    ctrl.snapshot_form.filter_q = "1.2".to_string();
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error);

    // Switch 'master' override to Clear (null), then Inherit, then back to Clear (null).
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "master".to_string(),
        gain: "0.8".to_string(),
        filter_type_index: 1, // clear (null)
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    assert!(!ctrl.status_is_error);

    ctrl.snapshot_form.filter_type_index = 0; // inherit
    ctrl.save_snapshot_bus_override();
    assert_eq!(
        ctrl.snapshot
            .snapshots
            .iter()
            .find(|s| s.id == "underwater")
            .unwrap()
            .bus_overrides
            .iter()
            .find(|bo| bo.bus_id == "master")
            .unwrap()
            .filter,
        SnapshotFilterOverride::Inherit
    );

    ctrl.snapshot_form.filter_type_index = 1; // clear (null)
    ctrl.save_snapshot_bus_override();

    // Add send override directly to 'reverb_aux' (not yet in snapshot) -> requires valid Gain.
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater".to_string(),
        bus_id: "reverb_aux".to_string(),
        gain: "0.95".to_string(),
        send_target: "master".to_string(),
        send_mode_index: 0,
        send_multiplier: "0.75".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_send();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Update multiplier, switch to remove (null), then delete send override back to inherit.
    ctrl.snapshot_form.send_multiplier = "0.6".to_string();
    ctrl.save_snapshot_bus_send();
    ctrl.snapshot_form.send_mode_index = 1; // remove (null)
    ctrl.save_snapshot_bus_send();
    assert_eq!(
        ctrl.snapshot
            .snapshots
            .iter()
            .find(|s| s.id == "underwater")
            .unwrap()
            .bus_overrides
            .iter()
            .find(|bo| bo.bus_id == "reverb_aux")
            .unwrap()
            .sends,
        vec![("master".to_string(), SnapshotSendOverride::Remove)]
    );
    ctrl.delete_snapshot_bus_send("master");
    assert!(!ctrl.status_is_error);
    let rev_after_delete = ctrl
        .snapshot
        .snapshots
        .iter()
        .find(|s| s.id == "underwater")
        .unwrap()
        .bus_overrides
        .iter()
        .find(|bo| bo.bus_id == "reverb_aux")
        .unwrap()
        .clone();
    assert_eq!(rev_after_delete.gain, Some(0.95));
    assert!(rev_after_delete.sends.is_empty());

    // Remove Bus Override still deletes entire bus override entry cleanly.
    ctrl.remove_snapshot_bus_gain("underwater", "reverb_aux");
    assert!(!ctrl.status_is_error);
    assert!(
        !ctrl
            .snapshot
            .snapshots
            .iter()
            .find(|s| s.id == "underwater")
            .unwrap()
            .bus_overrides
            .iter()
            .any(|bo| bo.bus_id == "reverb_aux")
    );

    // Save .studio.json, reopen, and verify round-trip + all 3 export modes.
    ctrl.save_project();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    let mut reopened = DesktopController::new();
    assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!reopened.status_is_error);
    let sfx_reopened = reopened
        .snapshot
        .snapshots
        .iter()
        .find(|s| s.id == "underwater")
        .unwrap()
        .bus_overrides
        .iter()
        .find(|bo| bo.bus_id == "sfx")
        .unwrap();
    assert_eq!(
        sfx_reopened.filter,
        SnapshotFilterOverride::Set(BusFilterConfig::biquad(
            BiquadFilterType::Lowpass,
            550.0,
            Some(1.2),
        ))
    );
    assert_eq!(
        sfx_reopened.sends,
        vec![
            ("master".to_string(), SnapshotSendOverride::Remove),
            ("reverb_aux".to_string(), SnapshotSendOverride::Set(1.5)),
        ]
    );

    for (mode_idx, out_dir, target_file) in [
        (0, &out_combined, "scenegrid.config.json"),
        (1, &out_split, "snapshots.json"),
        (2, &out_ts, "Snapshots.ts"),
    ] {
        reopened.packaging_mode_index = mode_idx;
        reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        reopened.export_package();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        let exported = fs::read_to_string(out_dir.join(target_file)).unwrap();
        assert!(exported.contains("\"filter\": null"));
        assert!(exported.contains("\"master\": null"));
        assert!(exported.contains("\"reverb_aux\": 1.5"));
        assert!(exported.contains("\"Q\": 1.2"));
        assert!(exported.contains("550"));
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_save_sound_preserves_m3_leaf_sound_fields() {
    let mut ctrl = DesktopController::new();
    let mut core = StudioCore::new();
    core.create_project("preserve-m3-sound");

    let mut music = studio_core::scenegrid::model::BusConfig::new(0.8);
    music.sidechain = Some(BusSidechainConfig { enabled: true });
    core.add_bus("music", music).unwrap();
    core.add_bus("sfx", studio_core::scenegrid::model::BusConfig::new(1.0))
        .unwrap();
    core.add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
        "impact", 1.0, 1, 48_000,
    ))
    .unwrap();
    core.add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::new(
        "impact_tail",
        1.0,
        1,
        48_000,
    ))
    .unwrap();
    core.add_sound(
        "impact_tail",
        studio_core::scenegrid::model::SoundConfig::leaf("sfx", "impact_tail"),
    )
    .unwrap();

    let expected_ducking = studio_core::operations::SoundDuckingConfig {
        target: Some(studio_core::operations::DuckingTarget::Single(
            "music".to_string(),
        )),
        intensity: Some(0.55),
    };
    let expected_spatial =
        studio_core::operations::SpatialSetting::Config(studio_core::operations::SpatialConfig {
            distance_model: Some(studio_core::operations::SpatialDistanceModel::Exponential),
            panning_model: Some(studio_core::operations::SpatialPanningModel::Hrtf),
            ref_distance: Some(1.5),
            max_distance: Some(75.0),
            rolloff_factor: Some(1.25),
        });

    let mut impact = studio_core::scenegrid::model::SoundConfig::leaf("sfx", "impact");
    impact.ducking = Some(expected_ducking.clone());
    impact.tail = Some("impact_tail".to_string());
    impact.spatial = Some(expected_spatial.clone());
    impact.has_panner = Some(true);
    core.add_sound("impact", impact).unwrap();
    core.add_bank(
        "core",
        studio_core::scenegrid::model::BankConfig::new(vec![
            "impact".to_string(),
            "impact_tail".to_string(),
        ]),
    )
    .unwrap();

    let tmp_dir = temp_dir("preserve-m3-sound");
    let proj_path = tmp_dir.join("project.studio.json");
    core.save_project_file(&proj_path).unwrap();

    ctrl.open_project_path(&proj_path.to_string_lossy());
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Edit basic M1/M2 sound fields through DesktopController::save_sound.
    ctrl.select_sound("impact");
    ctrl.sound_form.is_loop = true;
    ctrl.sound_form.pitch_var = "0.08".to_string();
    ctrl.sound_form.priority_index = 1;
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let edited = ctrl
        .snapshot
        .sounds
        .iter()
        .find(|s| s.id == "impact")
        .unwrap();
    assert!(edited.is_loop);
    assert_eq!(edited.pitch_var, Some(0.08));
    assert_eq!(edited.manifest_priority, "high");
    assert_eq!(edited.ducking, Some(expected_ducking.clone()));
    assert_eq!(edited.tail.as_deref(), Some("impact_tail"));
    assert_eq!(edited.spatial, Some(expected_spatial.clone()));
    assert_eq!(edited.has_panner, Some(true));

    // Verify persistence after re-saving and re-opening.
    ctrl.save_project();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let mut reopened = StudioCore::new();
    reopened.open_project_file(&proj_path).unwrap();
    let persisted = &reopened.project().unwrap().sounds["impact"];
    assert_eq!(persisted.ducking, Some(expected_ducking));
    assert_eq!(persisted.tail.as_deref(), Some("impact_tail"));
    assert_eq!(persisted.spatial, Some(expected_spatial));
    assert_eq!(persisted.has_panner, Some(true));

    // Brand-new sound created via DesktopController starts with None for M3 fields.
    ctrl.sound_form = SoundFormState {
        id: "fresh_sfx".to_string(),
        bus_id: "sfx".to_string(),
        stem: "impact".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let fresh = ctrl
        .snapshot
        .sounds
        .iter()
        .find(|s| s.id == "fresh_sfx")
        .unwrap();
    assert_eq!(fresh.ducking, None);
    assert_eq!(fresh.tail, None);
    assert_eq!(fresh.spatial, None);
    assert_eq!(fresh.has_panner, None);

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn desktop_controller_sound_m3_selection_summaries_and_reset() {
    let root = temp_dir("sound-m3-select");
    let wav_path = root.join("raw/tone.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

    let mut core = StudioCore::new();
    core.create_project("sound-m3-select");
    let mut music = studio_core::scenegrid::model::BusConfig::new(0.8);
    music.sidechain = Some(BusSidechainConfig { enabled: true });
    core.add_bus("music", music).unwrap();
    let mut ambience = studio_core::scenegrid::model::BusConfig::new(0.7);
    ambience.sidechain = Some(BusSidechainConfig { enabled: true });
    core.add_bus("ambience", ambience).unwrap();
    core.add_bus("sfx", studio_core::scenegrid::model::BusConfig::new(1.0))
        .unwrap();
    core.add_wav_asset(studio_core::scenegrid::model::WavAssetSpec::with_source(
        "tone",
        "raw/tone.wav",
        0.1,
        1,
        48_000,
    ))
    .unwrap();

    // 1. Plain M1/M2 sound -> empty M3 summary.
    core.add_sound(
        "plain",
        studio_core::scenegrid::model::SoundConfig::leaf("sfx", "tone"),
    )
    .unwrap();

    // 2. Ducking enabled with omitted target & intensity + spatial: false.
    let mut duck_empty = studio_core::scenegrid::model::SoundConfig::leaf("sfx", "tone");
    duck_empty.ducking = Some(SoundDuckingConfig {
        target: None,
        intensity: None,
    });
    duck_empty.spatial = Some(SpatialSetting::Bool(false));
    core.add_sound("duck_empty", duck_empty).unwrap();

    // 3. Single ducking target + intensity + tail + spatial: true + hasPanner: true.
    let mut single_duck = studio_core::scenegrid::model::SoundConfig::leaf("sfx", "tone");
    single_duck.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("music".to_string())),
        intensity: Some(0.5),
    });
    single_duck.tail = Some("plain".to_string());
    single_duck.spatial = Some(SpatialSetting::Bool(true));
    single_duck.has_panner = Some(true);
    core.add_sound("single_duck", single_duck).unwrap();

    // 4. Multi ducking target + intensity + custom spatial (all 5 fields).
    let mut custom_spatial = studio_core::scenegrid::model::SoundConfig::leaf("sfx", "tone");
    custom_spatial.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Multiple(vec![
            "music".to_string(),
            "ambience".to_string(),
        ])),
        intensity: Some(0.4),
    });
    custom_spatial.spatial = Some(SpatialSetting::Config(SpatialConfig {
        distance_model: Some(SpatialDistanceModel::Exponential),
        panning_model: Some(SpatialPanningModel::Hrtf),
        ref_distance: Some(2.0),
        max_distance: Some(150.0),
        rolloff_factor: Some(1.5),
    }));
    core.add_sound("custom_spatial", custom_spatial).unwrap();

    // 5. Custom spatial with empty defaults.
    let mut custom_defaults = studio_core::scenegrid::model::SoundConfig::leaf("sfx", "tone");
    custom_defaults.spatial = Some(SpatialSetting::Config(SpatialConfig::default()));
    core.add_sound("custom_defaults", custom_defaults).unwrap();

    core.add_bank(
        "core",
        studio_core::scenegrid::model::BankConfig::new(vec![
            "plain".to_string(),
            "duck_empty".to_string(),
            "single_duck".to_string(),
            "custom_spatial".to_string(),
            "custom_defaults".to_string(),
        ]),
    )
    .unwrap();

    let proj_path = root.join("project.studio.json");
    core.save_project_file(&proj_path).unwrap();

    let mut ctrl = DesktopController::new();
    assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let summary_of = |ctrl: &DesktopController, id: &str| {
        let view = ctrl.snapshot.sounds.iter().find(|s| s.id == id).unwrap();
        format_sound_m3_summary(view)
    };
    assert_eq!(summary_of(&ctrl, "plain"), "");
    assert_eq!(
        summary_of(&ctrl, "duck_empty"),
        "ducking: (no target)  |  spatial: false"
    );
    assert_eq!(
        summary_of(&ctrl, "single_duck"),
        "ducking: music (0.5)  |  tail: plain  |  spatial: true  |  panner: stereo"
    );
    assert_eq!(
        summary_of(&ctrl, "custom_spatial"),
        "ducking: music, ambience (0.4)  |  spatial: 3D (HRTF, exponential, ref=2, max=150, rolloff=1.5)"
    );
    assert_eq!(
        summary_of(&ctrl, "custom_defaults"),
        "spatial: 3D (defaults)"
    );

    // Selecting plain resets all M3 form fields.
    ctrl.select_sound("plain");
    assert!(ctrl.sound_form.tail.is_empty());
    assert!(!ctrl.sound_form.has_panner);
    assert!(!ctrl.sound_form.ducking_enabled);
    assert!(ctrl.sound_form.ducking_targets.is_empty());
    assert!(ctrl.sound_form.ducking_intensity.is_empty());
    assert_eq!(ctrl.sound_form.spatial_mode_index, 0);
    assert_eq!(ctrl.sound_form.spatial_distance_model_index, 0);
    assert_eq!(ctrl.sound_form.spatial_panning_model_index, 0);
    assert!(ctrl.sound_form.spatial_ref_distance.is_empty());
    assert!(ctrl.sound_form.spatial_max_distance.is_empty());
    assert!(ctrl.sound_form.spatial_rolloff_factor.is_empty());

    // Selecting duck_empty distinguishes enabled ducking with empty inputs & spatial: false.
    ctrl.select_sound("duck_empty");
    assert!(ctrl.sound_form.ducking_enabled);
    assert!(ctrl.sound_form.ducking_targets.is_empty());
    assert!(ctrl.sound_form.ducking_intensity.is_empty());
    assert_eq!(ctrl.sound_form.spatial_mode_index, 1);

    // Selecting single_duck populates single target, intensity, tail, spatial: true, hasPanner.
    ctrl.select_sound("single_duck");
    assert_eq!(ctrl.sound_form.tail, "plain");
    assert!(ctrl.sound_form.has_panner);
    assert!(ctrl.sound_form.ducking_enabled);
    assert_eq!(ctrl.sound_form.ducking_targets, "music");
    assert_eq!(ctrl.sound_form.ducking_intensity, "0.5");
    assert_eq!(ctrl.sound_form.spatial_mode_index, 2);

    // Selecting custom_spatial populates multi targets + all 5 custom spatial fields.
    ctrl.select_sound("custom_spatial");
    assert!(!ctrl.sound_form.has_panner);
    assert!(ctrl.sound_form.ducking_enabled);
    assert_eq!(ctrl.sound_form.ducking_targets, "music, ambience");
    assert_eq!(ctrl.sound_form.ducking_intensity, "0.4");
    assert_eq!(ctrl.sound_form.spatial_mode_index, 3);
    assert_eq!(ctrl.sound_form.spatial_distance_model_index, 3);
    assert_eq!(ctrl.sound_form.spatial_panning_model_index, 1);
    assert_eq!(ctrl.sound_form.spatial_ref_distance, "2");
    assert_eq!(ctrl.sound_form.spatial_max_distance, "150");
    assert_eq!(ctrl.sound_form.spatial_rolloff_factor, "1.5");

    // Changing spatial mode clamps invalid values without marking dirty.
    ctrl.has_unsaved_changes = false;
    ctrl.set_sound_spatial_mode_index(99);
    assert_eq!(ctrl.sound_form.spatial_mode_index, 0);
    assert!(!ctrl.has_unsaved_changes);

    // Reset form clears all M3 draft fields back to defaults.
    ctrl.select_sound("custom_spatial");
    ctrl.reset_sound_form();
    assert!(ctrl.sound_form.id.is_empty());
    assert_eq!(ctrl.sound_form.bus_id, "master");
    assert_eq!(ctrl.sound_form.bank_id, "core");
    assert!(ctrl.sound_form.tail.is_empty());
    assert!(!ctrl.sound_form.has_panner);
    assert!(!ctrl.sound_form.ducking_enabled);
    assert!(ctrl.sound_form.ducking_targets.is_empty());
    assert!(ctrl.sound_form.ducking_intensity.is_empty());
    assert_eq!(ctrl.sound_form.spatial_mode_index, 0);
    assert!(ctrl.sound_form.spatial_ref_distance.is_empty());

    // Removing currently selected sound selects remaining or resets cleanly.
    for id in [
        "custom_spatial",
        "custom_defaults",
        "duck_empty",
        "single_duck",
        "plain",
    ] {
        ctrl.select_sound(id);
        ctrl.remove_sound(id);
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    }
    assert!(ctrl.snapshot.sounds.is_empty());
    assert!(ctrl.sound_form.id.is_empty());
    assert!(!ctrl.sound_form.ducking_enabled);
    assert_eq!(ctrl.sound_form.spatial_mode_index, 0);

    // new_project resets sound form cleanly.
    ctrl.sound_form.tail = "ghost".to_string();
    ctrl.sound_form.ducking_enabled = true;
    ctrl.sound_form.spatial_mode_index = 3;
    ctrl.has_unsaved_changes = false;
    ctrl.new_project();
    assert!(ctrl.sound_form.tail.is_empty());
    assert!(!ctrl.sound_form.ducking_enabled);
    assert_eq!(ctrl.sound_form.spatial_mode_index, 0);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_sound_m3_authoring_round_trips_and_exports() {
    let root = temp_dir("sound-m3-authoring");
    let wav_hit = root.join("raw/hit.wav");
    let wav_tail = root.join("raw/hit_tail.wav");
    fs::create_dir_all(wav_hit.parent().unwrap()).unwrap();
    fs::write(&wav_hit, make_test_wav(1, 48_000, 16, 4_800)).unwrap();
    fs::write(&wav_tail, make_test_wav(1, 48_000, 16, 4_800)).unwrap();

    let proj_path = root.join("sound_m3.studio.json");
    let out_combined = root.join("out_combined");
    let out_split = root.join("out_split");
    let out_ts = root.join("out_ts");

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);

    // Setup buses: master, music (sidechain enabled), ambience (sidechain enabled), sfx.
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    for bus_id in ["music", "ambience"] {
        ctrl.bus_form = BusFormState {
            id: bus_id.to_string(),
            gain: "0.8".to_string(),
            send_target: "master".to_string(),
            send_gain: "1.0".to_string(),
            sidechain_enabled: true,
            ..BusFormState::default()
        };
        ctrl.save_bus();
    }
    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.9".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    // Save tail sound with hasPanner = true and spatial = false.
    ctrl.sound_form = SoundFormState {
        id: "hit_tail".to_string(),
        bus_id: "sfx".to_string(),
        source_path: "raw/hit_tail.wav".to_string(),
        bank_id: "core".to_string(),
        has_panner: true,
        spatial_mode_index: 1, // disabled (false)
        ..SoundFormState::default()
    };
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Save main sound with single ducking target, tail, custom spatial (all 5 fields).
    ctrl.sound_form = SoundFormState {
        id: "hit".to_string(),
        bus_id: "sfx".to_string(),
        source_path: "raw/hit.wav".to_string(),
        bank_id: "core".to_string(),
        tail: "hit_tail".to_string(),
        has_panner: false,
        ducking_enabled: true,
        ducking_targets: "music".to_string(),
        ducking_intensity: "0.35".to_string(),
        spatial_mode_index: 3,           // custom config
        spatial_distance_model_index: 2, // inverse
        spatial_panning_model_index: 2,  // equalpower
        spatial_ref_distance: "1.5".to_string(),
        spatial_max_distance: "90".to_string(),
        spatial_rolloff_factor: "1.2".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(ctrl.has_unsaved_changes);

    let hit_view = ctrl
        .snapshot
        .sounds
        .iter()
        .find(|s| s.id == "hit")
        .unwrap()
        .clone();
    assert_eq!(hit_view.tail.as_deref(), Some("hit_tail"));
    assert_eq!(hit_view.has_panner, None);
    assert_eq!(
        hit_view.ducking,
        Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Single("music".to_string())),
            intensity: Some(0.35),
        })
    );
    assert_eq!(
        hit_view.spatial,
        Some(SpatialSetting::Config(SpatialConfig {
            distance_model: Some(SpatialDistanceModel::Inverse),
            panning_model: Some(SpatialPanningModel::Equalpower),
            ref_distance: Some(1.5),
            max_distance: Some(90.0),
            rolloff_factor: Some(1.2),
        }))
    );

    // Disable M3 fields back to None and verify clean clearing.
    ctrl.select_sound("hit");
    ctrl.sound_form.tail.clear();
    ctrl.sound_form.ducking_enabled = false;
    ctrl.sound_form.spatial_mode_index = 0; // none
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let cleared = ctrl.snapshot.sounds.iter().find(|s| s.id == "hit").unwrap();
    assert_eq!(cleared.ducking, None);
    assert_eq!(cleared.tail, None);
    assert_eq!(cleared.spatial, None);
    assert_eq!(cleared.has_panner, None);

    // Re-apply multi-target ducking + custom spatial + tail for round-trip & export.
    ctrl.select_sound("hit");
    ctrl.sound_form.tail = "hit_tail".to_string();
    ctrl.sound_form.ducking_enabled = true;
    ctrl.sound_form.ducking_targets = "music, ambience".to_string();
    ctrl.sound_form.ducking_intensity = "1".to_string();
    ctrl.sound_form.spatial_mode_index = 3;
    ctrl.sound_form.spatial_distance_model_index = 1; // linear
    ctrl.sound_form.spatial_panning_model_index = 1; // HRTF
    ctrl.sound_form.spatial_ref_distance = "2.5".to_string();
    ctrl.sound_form.spatial_max_distance = "120".to_string();
    ctrl.sound_form.spatial_rolloff_factor = "0.8".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.save_project();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let mut reopened = DesktopController::new();
    assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    reopened.select_sound("hit");
    assert_eq!(reopened.sound_form.tail, "hit_tail");
    assert!(reopened.sound_form.ducking_enabled);
    assert_eq!(reopened.sound_form.ducking_targets, "music, ambience");
    assert_eq!(reopened.sound_form.ducking_intensity, "1");
    assert_eq!(reopened.sound_form.spatial_mode_index, 3);
    assert_eq!(reopened.sound_form.spatial_distance_model_index, 1);
    assert_eq!(reopened.sound_form.spatial_panning_model_index, 1);
    assert_eq!(reopened.sound_form.spatial_ref_distance, "2.5");
    assert_eq!(reopened.sound_form.spatial_max_distance, "120");
    assert_eq!(reopened.sound_form.spatial_rolloff_factor, "0.8");

    reopened.select_sound("hit_tail");
    assert!(reopened.sound_form.has_panner);
    assert_eq!(reopened.sound_form.spatial_mode_index, 1);

    // Export across all 3 packaging modes and verify M3 fields in payloads.
    for (mode_idx, out_dir, target_file) in [
        (0, &out_combined, "scenegrid.config.json"),
        (1, &out_split, "sound-map.json"),
        (2, &out_ts, "SoundMap.ts"),
    ] {
        reopened.packaging_mode_index = mode_idx;
        reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        reopened.export_package();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        let exported = fs::read_to_string(out_dir.join(target_file)).unwrap();
        assert!(exported.contains("\"ducking\""));
        assert!(exported.contains("\"music\""));
        assert!(exported.contains("\"ambience\""));
        assert!(exported.contains("\"tail\": \"hit_tail\""));
        assert!(exported.contains("\"distanceModel\": \"linear\""));
        assert!(exported.contains("\"panningModel\": \"HRTF\""));
        assert!(exported.contains("\"refDistance\": 2.5"));
        assert!(exported.contains("\"maxDistance\": 120"));
        assert!(exported.contains("\"rolloffFactor\": 0.8"));
        assert!(exported.contains("\"spatial\": false"));
        assert!(exported.contains("\"hasPanner\": true"));
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn batch_wav_import_registers_assets_and_optionally_creates_sounds_and_handles_cancel_error() {
    let root = temp_dir("batch-wav-import");
    let raw_dir = root.join("raw");
    fs::create_dir_all(&raw_dir).unwrap();
    let kick = raw_dir.join("Kick 01.wav");
    let snare = raw_dir.join("Snare-Dry.wav");
    let hihat = raw_dir.join("hihat.wav");
    let bad_ext = raw_dir.join("readme.txt");
    let wav_bytes = make_test_wav(1, 48_000, 16, 4_800);
    fs::write(&kick, &wav_bytes).unwrap();
    fs::write(&snare, &wav_bytes).unwrap();
    fs::write(&hihat, &wav_bytes).unwrap();
    fs::write(&bad_ext, b"not wav").unwrap();

    let proj_path = root.join("batch.studio.json");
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
        id: "sfx".to_string(),
        gain: "0.85".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bank_form = BankFormState {
        id: "combat".to_string(),
        sounds: String::new(),
    };
    ctrl.save_bank();
    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    // Cancelled & Error dialogs do not mutate state or dirty flag.
    let dialogs = MockDialogs::new();
    *dialogs.open_wavs_result.borrow_mut() = MultiFileDialogResult::Cancelled;
    ctrl.batch_import_wavs_with_dialogs(&dialogs);
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert!(ctrl.snapshot.assets.is_empty());

    *dialogs.open_wavs_result.borrow_mut() =
        MultiFileDialogResult::Error("simulated dialog error".to_string());
    ctrl.batch_import_wavs_with_dialogs(&dialogs);
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert!(ctrl.snapshot.assets.is_empty());

    // Assets-only mode: imports WAVs without creating leaf sounds.
    ctrl.batch_import.auto_create_sounds = false;
    *dialogs.open_wavs_result.borrow_mut() = MultiFileDialogResult::Selected(vec![
        kick.to_string_lossy().into_owned(),
        snare.to_string_lossy().into_owned(),
    ]);
    ctrl.batch_import_wavs_with_dialogs(&dialogs);
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert!(ctrl.status_banner.contains("Imported 2 WAV asset(s)."));
    assert_eq!(ctrl.snapshot.assets.len(), 2);
    assert!(ctrl.snapshot.sounds.is_empty());
    assert!(
        ctrl.snapshot
            .assets
            .iter()
            .any(|a| a.stem == "kick_01" && a.source_path == "raw/Kick 01.wav")
    );
    assert!(
        ctrl.snapshot
            .assets
            .iter()
            .any(|a| a.stem == "snare-dry" && a.source_path == "raw/Snare-Dry.wav")
    );

    // Refuses cleanly without mutation if auto_create_sounds is enabled with invalid bus.
    ctrl.batch_import.auto_create_sounds = true;
    ctrl.batch_import.bus_id = "missing_bus".to_string();
    ctrl.complete_batch_wav_import(MultiFileDialogResult::Selected(vec![
        hihat.to_string_lossy().into_owned(),
    ]));
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.snapshot.assets.len(), 2);
    assert!(ctrl.snapshot.sounds.is_empty());

    // Auto-create Leaf Sounds routed to 'sfx' bus and 'combat' bank, skipping bad_ext.
    ctrl.pick_batch_import_bus_id("sfx");
    ctrl.pick_batch_import_bank_id("combat");
    ctrl.complete_batch_wav_import(MultiFileDialogResult::Selected(vec![
        hihat.to_string_lossy().into_owned(),
        bad_ext.to_string_lossy().into_owned(),
    ]));
    assert!(ctrl.status_is_error); // partial failure reported cleanly
    assert!(
        ctrl.status_banner
            .contains("Imported 1 WAV asset(s) (1 leaf sound(s) created).")
    );
    assert!(ctrl.status_banner.contains("1 skipped/failed"));
    assert_eq!(ctrl.snapshot.assets.len(), 3);
    let hihat_sound = ctrl
        .snapshot
        .sounds
        .iter()
        .find(|s| s.id == "hihat")
        .expect("hihat leaf sound should be created");
    assert_eq!(hihat_sound.bus_id.as_deref(), Some("sfx"));
    assert_eq!(hihat_sound.asset_stem.as_deref(), Some("hihat"));
    assert_eq!(hihat_sound.bank_id, "combat");

    let sfx_channel = ctrl
        .mixer_channels()
        .into_iter()
        .find(|c| c.bus_id == "sfx")
        .unwrap();
    assert_eq!(sfx_channel.sound_count, 1);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn loaded_container_layered_and_deferred_sounds_format_count_and_guard_safely() {
    use studio_core::operations::{
        ContainerMode, ContainerSoundUpsertInput, ContainerSourceItem, LayerConfig,
        LayeredSoundUpsertInput,
    };

    let root = temp_dir("composite-and-deferred-guard");
    let proj_path = root.join("composite_guard.studio.json");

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
            id: "sfx".to_string(),
            gain: 0.9,
            send_target: Some("master".to_string()),
            send_gain: Some(0.5),
            filter: None,
            sidechain: None,
        })
        .unwrap();
    ctrl.core
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "step_a".to_string(),
            bus_id: "sfx".to_string(),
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
    ctrl.core
        .upsert_container_sound_from_input(ContainerSoundUpsertInput {
            id: "footsteps".to_string(),
            bus_id: None,
            mode: ContainerMode::RandomNoRepeat,
            sources: vec![ContainerSourceItem::SoundId("step_a".to_string())],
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
        .upsert_container_sound_from_input(ContainerSoundUpsertInput {
            id: "routed_container".to_string(),
            bus_id: Some("sfx".to_string()),
            mode: ContainerMode::Sequence,
            sources: vec![ContainerSourceItem::Weighted {
                id: "step_a".to_string(),
                weight: 2.0,
            }],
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
            id: "impact_layer".to_string(),
            bus_id: "sfx".to_string(),
            bank_id: Some("core".to_string()),
            layers: vec![LayerConfig::new("step_a", 0.0, 1.0, 1.0)],
            ducking: None,
        })
        .unwrap();
    ctrl.refresh_snapshot("Loaded composite sounds.", false);

    let leaf_view = ctrl
        .snapshot
        .sounds
        .iter()
        .find(|s| s.id == "step_a")
        .unwrap();
    assert_eq!(format_sound_kind_badge(leaf_view.kind), "");

    let container_view = ctrl
        .snapshot
        .sounds
        .iter()
        .find(|s| s.id == "footsteps")
        .unwrap();
    assert_eq!(container_view.kind, SoundKind::Container);
    assert_eq!(format_sound_kind_badge(container_view.kind), "CNT");
    assert_eq!(container_view.bus_id, None);
    assert_eq!(format_sound_bus_display(container_view), "(inherit child)");
    assert_eq!(
        format_sound_stem_display(container_view),
        "[Container: random_no_repeat]"
    );
    assert_eq!(format_sound_explorer_subtitle(container_view), "container");
    assert!(
        format_sound_m3_summary(container_view).contains("Container (random_no_repeat, 1 source)")
    );

    let layered_view = ctrl
        .snapshot
        .sounds
        .iter()
        .find(|s| s.id == "impact_layer")
        .unwrap();
    assert_eq!(layered_view.kind, SoundKind::Layered);
    assert_eq!(format_sound_kind_badge(layered_view.kind), "LYR");
    assert_eq!(format_sound_bus_display(layered_view), "sfx");
    assert_eq!(format_sound_stem_display(layered_view), "[Layered: 1]");
    assert_eq!(
        format_sound_explorer_subtitle(layered_view),
        "layered · sfx"
    );
    assert!(format_sound_m3_summary(layered_view).contains("Layered (1 layer)"));

    // Explorer & Sounds filters match by kind, badge, source/layer target ID, and bus.
    ctrl.set_sound_filter("cnt");
    assert_eq!(
        ctrl.filtered_sounds()
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        vec!["footsteps", "routed_container"]
    );
    ctrl.set_sound_filter("layered");
    assert_eq!(
        ctrl.filtered_sounds()
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        vec!["impact_layer"]
    );
    ctrl.set_explorer_filter("step_a");
    assert_eq!(ctrl.explorer_sounds().len(), 4);
    ctrl.clear_sound_filter();
    ctrl.clear_explorer_filter();

    // Mixer channel count includes leaf (step_a) + routed_container + impact_layer = 3 on sfx,
    // and excludes bus-less footsteps container.
    let channels = ctrl.mixer_channels();
    let sfx = channels.iter().find(|c| c.bus_id == "sfx").unwrap();
    let master = channels.iter().find(|c| c.bus_id == "master").unwrap();
    assert_eq!(sfx.sound_count, 3);
    assert_eq!(master.sound_count, 0);

    // Selecting Container/Layered populates the real M6.1b editors and saves cleanly, while locking kind.
    ctrl.select_sound("footsteps");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
    assert_eq!(ctrl.sound_form.container_sources.len(), 1);
    ctrl.set_sound_kind_index(SOUND_KIND_LEAF_INDEX);
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
    ctrl.sound_form.bus_id = "master".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);
    assert_eq!(
        ctrl.core.project().unwrap().sounds["footsteps"].bus_id,
        "master"
    );

    ctrl.select_sound("impact_layer");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
    assert_eq!(ctrl.sound_form.layered_layers.len(), 1);
    ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
    ctrl.sound_form.bus_id = "master".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);
    assert_eq!(
        ctrl.core.project().unwrap().sounds["impact_layer"].bus_id,
        "master"
    );

    // Save project, inject Switch / Scatterer / deferred SmartLoop sounds into `.studio.json`, reopen,
    // and verify Switch/Scatterer open editable while SmartLoop remains guarded read-only without mutating.
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));
    let raw_json = fs::read_to_string(&proj_path).unwrap();
    let injected = raw_json.replacen(
        "\"sounds\": {",
        "\"sounds\": {\n    \"surface_sw\": { \"kind\": \"switch\", \"bus_id\": \"sfx\" },\n    \"birds_sct\": { \"kind\": \"scatterer\" },\n    \"music_loop\": { \"kind\": \"smart_loop\", \"bus_id\": \"master\" },",
        1,
    );
    assert_ne!(raw_json, injected);
    fs::write(&proj_path, injected).unwrap();

    assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!ctrl.status_is_error);

    assert_eq!(format_sound_kind_badge(SoundKind::Switch), "SW");
    assert_eq!(format_sound_kind_badge(SoundKind::Scatterer), "SCT");
    assert_eq!(format_sound_kind_badge(SoundKind::SmartLoop), "LOOP");

    ctrl.select_sound("surface_sw");
    assert!(ctrl.selected_deferred_sound_notice().is_empty());
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
    assert_eq!(format_sound_locked_kind_label(SoundKind::Switch), "Switch");

    ctrl.select_sound("birds_sct");
    assert!(ctrl.selected_deferred_sound_notice().is_empty());
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
    assert_eq!(
        format_sound_locked_kind_label(SoundKind::Scatterer),
        "Scatterer"
    );

    ctrl.select_sound("music_loop");
    assert!(ctrl.selected_deferred_sound_notice().is_empty());
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SMART_LOOP_INDEX);
    assert_eq!(
        format_sound_locked_kind_label(SoundKind::SmartLoop),
        "SmartLoop"
    );
    assert_eq!(format_sound_locked_kind_badge(SoundKind::SmartLoop), "LOOP");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_container_and_layered_authoring_round_trips_and_exports_three_modes() {
    let root = temp_dir("composite-roundtrip");
    let step_a_wav = root.join("wav/step_a.wav");
    let step_b_wav = root.join("wav/step_b.wav");
    let step_c_wav = root.join("wav/step_c.wav");
    let tail_wav = root.join("wav/tail_whoosh.wav");
    fs::create_dir_all(step_a_wav.parent().unwrap()).unwrap();
    for wav in [&step_a_wav, &step_b_wav, &step_c_wav, &tail_wav] {
        fs::write(wav, make_test_wav(1, 48_000, 16, 4800)).unwrap();
    }
    let proj_path = root.join("composite_roundtrip.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.project_name_input = "Composite Roundtrip".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

    // Buses (master + sfx + ducked music sidechain)
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);

    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.95".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);

    ctrl.bus_form = BusFormState {
        id: "music".to_string(),
        gain: "0.8".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        sidechain_enabled: true,
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert!(!ctrl.status_is_error);

    ctrl.bank_form = BankFormState {
        id: "core".to_string(),
        sounds: String::new(),
    };
    ctrl.save_bank();
    assert!(!ctrl.status_is_error);

    // Create Leaf sounds
    for (id, wav) in [
        ("step_a", &step_a_wav),
        ("step_b", &step_b_wav),
        ("step_c", &step_c_wav),
        ("tail_whoosh", &tail_wav),
    ] {
        ctrl.start_new_sound();
        ctrl.sound_form.id = id.to_string();
        ctrl.sound_form.bus_id = "sfx".to_string();
        ctrl.sound_form.bank_id = "core".to_string();
        ctrl.sound_form.source_path = ctrl.preferred_wav_input_for(&wav.to_string_lossy());
        ctrl.save_sound();
        assert!(!ctrl.status_is_error, "leaf {id}: {}", ctrl.status_banner);
    }

    // Create Container via UI draft workflow (mode, weighted + bare sources, reorder, edit, ranges, tail, ducking)
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
    assert!(ctrl.sound_form.bus_id.is_empty());
    assert!(
        ctrl.sound_bus_id_picker()
            .options
            .contains(&PICKER_NONE_LABEL.to_string())
    );

    ctrl.sound_form.id = "footsteps_rnd".to_string();
    ctrl.sound_form.container_mode_index = CONTAINER_MODE_RANDOM_INDEX;

    ctrl.pick_container_source_id("step_a");
    ctrl.commit_container_source();
    assert!(!ctrl.status_is_error);

    ctrl.pick_container_source_id("step_b");
    ctrl.sound_form.container_source_weight_draft = "2.5".to_string();
    ctrl.commit_container_source();
    assert!(!ctrl.status_is_error);

    ctrl.pick_container_source_id("step_c");
    ctrl.commit_container_source();
    assert!(!ctrl.status_is_error);

    // Reorder & edit source #1 -> weighted 1.5, move down then back up, add and remove a temp source
    ctrl.select_container_source(0);
    assert_eq!(ctrl.sound_form.container_selected_source_index, Some(0));
    ctrl.sound_form.container_source_weight_draft = "1.5".to_string();
    ctrl.commit_container_source();
    assert!(!ctrl.status_is_error);

    ctrl.move_container_source_down(0);
    assert_eq!(ctrl.sound_form.container_sources[1].sound_id(), "step_a");
    ctrl.move_container_source_up(1);
    assert_eq!(ctrl.sound_form.container_sources[0].sound_id(), "step_a");

    ctrl.pick_container_source_id("tail_whoosh");
    ctrl.commit_container_source();
    assert_eq!(ctrl.sound_form.container_sources.len(), 4);
    ctrl.remove_container_source(3);
    assert_eq!(ctrl.sound_form.container_sources.len(), 3);

    ctrl.sound_form.container_volume_min = "0.75".to_string();
    ctrl.sound_form.container_volume_max = "1.0".to_string();
    ctrl.sound_form.container_pitch_min = "0.9".to_string();
    ctrl.sound_form.container_pitch_max = "1.1".to_string();
    ctrl.sound_form.pitch_var = "0.05".to_string();
    ctrl.sound_form.volume_var = "0.1".to_string();
    ctrl.sound_form.random_offset = "0.02".to_string();
    ctrl.pick_sound_tail("tail_whoosh");
    ctrl.sound_form.ducking_enabled = true;
    ctrl.append_sound_ducking_bus("music [SC]");
    ctrl.sound_form.ducking_intensity = "0.5".to_string();
    ctrl.save_sound();
    assert!(
        !ctrl.status_is_error,
        "container save: {}",
        ctrl.status_banner
    );

    // Edit saved Container to set optional bus and mode = random_no_repeat
    ctrl.select_sound("footsteps_rnd");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
    assert_eq!(ctrl.sound_form.container_sources.len(), 3);
    ctrl.pick_sound_bus_id("sfx");
    ctrl.sound_form.container_mode_index = CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX;
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);

    // Create Layered sound via UI draft workflow (required bus + bank, multi-layer, reorder, edit, ducking)
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
    assert!(
        !ctrl
            .sound_bank_id_picker()
            .options
            .contains(&PICKER_NONE_LABEL.to_string())
    );

    // Layered layer src picker must only list Leaf sounds (exclude footsteps_rnd container).
    let layer_opts = ctrl.layered_layer_src_picker().options;
    assert!(layer_opts.contains(&"step_a".to_string()));
    assert!(!layer_opts.contains(&"footsteps_rnd".to_string()));

    // Container source picker lists all sounds (including footsteps_rnd for nested composites).
    let container_opts = ctrl.container_source_id_picker().options;
    assert!(container_opts.contains(&"footsteps_rnd".to_string()));

    ctrl.sound_form.id = "impact_layered".to_string();
    ctrl.pick_sound_bus_id("sfx");
    ctrl.pick_sound_bank_id("core");

    ctrl.pick_layered_layer_src("step_a");
    ctrl.sound_form.layered_delay_draft = "0".to_string();
    ctrl.sound_form.layered_volume_draft = "1.0".to_string();
    ctrl.sound_form.layered_rate_draft = "1.0".to_string();
    ctrl.commit_layered_layer();
    assert!(!ctrl.status_is_error);

    ctrl.pick_layered_layer_src("step_b");
    ctrl.sound_form.layered_delay_draft = "35".to_string();
    ctrl.sound_form.layered_volume_draft = "0.85".to_string();
    ctrl.sound_form.layered_rate_draft = "0.95".to_string();
    ctrl.commit_layered_layer();
    assert!(!ctrl.status_is_error);

    ctrl.select_layered_layer(1);
    ctrl.sound_form.layered_volume_draft = "1.0".to_string();
    ctrl.commit_layered_layer();
    assert!(!ctrl.status_is_error);

    ctrl.move_layered_layer_up(1);
    assert_eq!(ctrl.sound_form.layered_layers[0].src, "step_b");
    ctrl.move_layered_layer_down(0);
    assert_eq!(ctrl.sound_form.layered_layers[0].src, "step_a");

    ctrl.sound_form.ducking_enabled = true;
    ctrl.append_sound_ducking_bus("music [SC]");
    ctrl.sound_form.ducking_intensity = "0.6".to_string();
    ctrl.save_sound();
    assert!(
        !ctrl.status_is_error,
        "layered save: {}",
        ctrl.status_banner
    );

    // Both Container and Layered appear immediately in Event Target Sound picker.
    ctrl.start_new_event();
    let evt_targets = ctrl.event_target_picker().options;
    assert!(evt_targets.contains(&"footsteps_rnd".to_string()));
    assert!(evt_targets.contains(&"impact_layered".to_string()));

    ctrl.event_form.id = "play_footsteps".to_string();
    ctrl.pick_event_target("footsteps_rnd");
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error);

    ctrl.start_new_event();
    ctrl.event_form.id = "play_impact".to_string();
    ctrl.pick_event_target("impact_layered");
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error);

    // Save .studio.json, reopen from disk, and verify all Container + Layered fields survived round-trip.
    ctrl.save_project();
    assert!(!ctrl.status_is_error);
    ctrl.new_project();
    assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!ctrl.status_is_error);

    ctrl.select_sound("footsteps_rnd");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_CONTAINER_INDEX);
    assert_eq!(ctrl.sound_form.bus_id, "sfx");
    assert_eq!(
        ctrl.sound_form.container_mode_index,
        CONTAINER_MODE_RANDOM_NO_REPEAT_INDEX
    );
    assert_eq!(ctrl.sound_form.container_sources.len(), 3);
    assert_eq!(ctrl.sound_form.container_volume_min, "0.75");
    assert_eq!(ctrl.sound_form.container_volume_max, "1");
    assert_eq!(ctrl.sound_form.container_pitch_min, "0.9");
    assert_eq!(ctrl.sound_form.container_pitch_max, "1.1");
    assert_eq!(ctrl.sound_form.tail, "tail_whoosh");
    assert!(ctrl.sound_form.ducking_enabled);
    assert_eq!(ctrl.sound_form.ducking_targets, "music");

    ctrl.select_sound("impact_layered");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_LAYERED_INDEX);
    assert_eq!(ctrl.sound_form.bus_id, "sfx");
    assert_eq!(ctrl.sound_form.bank_id, "core");
    assert_eq!(ctrl.sound_form.layered_layers.len(), 2);
    assert_eq!(ctrl.sound_form.layered_layers[1].delay, 35.0);
    assert_eq!(ctrl.sound_form.layered_layers[1].rate, 0.95);
    assert!(ctrl.sound_form.ducking_enabled);

    // Export across all 3 packaging modes cleanly.
    for (idx, mode_tag, expected_file) in [
        (0, "combined", "scenegrid.config.json"),
        (1, "split", "sound-map.json"),
        (2, "ts", "index.ts"),
    ] {
        let out_dir = root.join(format!("export_{mode_tag}"));
        ctrl.packaging_mode_index = idx;
        ctrl.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        ctrl.export_package();
        assert!(
            !ctrl.status_is_error,
            "export {mode_tag} failed: {} (diagnostics: {:?})",
            ctrl.status_banner, ctrl.diagnostics
        );
        assert!(out_dir.join(expected_file).is_file());
    }

    // Split/Combined JSON must not place Container or Layered into manifest.
    let split_manifest = fs::read_to_string(root.join("export_split/sound-manifest.json")).unwrap();
    assert!(!split_manifest.contains("\"footsteps_rnd\""));
    assert!(!split_manifest.contains("\"impact_layered\""));
    assert!(split_manifest.contains("\"step_a\""));

    let split_sound_map = fs::read_to_string(root.join("export_split/sound-map.json")).unwrap();
    assert!(split_sound_map.contains("\"footsteps_rnd\""));
    assert!(split_sound_map.contains("\"isContainer\": true"));
    assert!(split_sound_map.contains("\"impact_layered\""));
    assert!(split_sound_map.contains("\"isLayered\": true"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_formats_switch_scatterer_and_guards_save_before_m6_2b() {
    use studio_core::operations::{ScattererSoundUpsertInput, SwitchSoundUpsertInput};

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

    ctrl.sound_form = SoundFormState {
        id: "kick".to_string(),
        bus_id: "sfx".to_string(),
        bank_id: "core".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    ctrl.core
        .upsert_switch_sound_from_input(SwitchSoundUpsertInput {
            id: "footstep_sw".to_string(),
            bus_id: Some("sfx".to_string()),
            switch_group: "surface".to_string(),
            switches: BTreeMap::from([("0".to_string(), "kick".to_string())]),
            default_switch: None,
            hysteresis: Some(0.1),
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            ducking: None,
            tail: None,
        })
        .unwrap();
    ctrl.core
        .upsert_switch_sound_from_input(SwitchSoundUpsertInput {
            id: "inherit_sw".to_string(),
            bus_id: None,
            switch_group: "weather".to_string(),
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
        .upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
            id: "birds_sct".to_string(),
            sources: vec![ContainerSourceItem::SoundId("kick".to_string())],
            spawn_rate: [200.0, 600.0],
            scatter_distance: Some([2.0, 8.0]),
            max_polyphony: Some(4),
            sync: None,
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            ducking: None,
            tail: None,
        })
        .unwrap();
    ctrl.refresh_snapshot("Loaded Switch and Scatterer.", false);

    let sw_view = ctrl
        .snapshot
        .sounds
        .iter()
        .find(|s| s.id == "footstep_sw")
        .unwrap();
    assert_eq!(format_sound_bus_display(sw_view), "sfx");
    assert_eq!(format_sound_stem_display(sw_view), "[Switch: surface]");
    assert_eq!(format_sound_explorer_subtitle(sw_view), "switch · sfx");
    assert_eq!(format_sound_m3_summary(sw_view), "Switch (surface, 1 case)");

    let inherit_sw_view = ctrl
        .snapshot
        .sounds
        .iter()
        .find(|s| s.id == "inherit_sw")
        .unwrap();
    assert_eq!(format_sound_bus_display(inherit_sw_view), "(inherit child)");
    assert_eq!(format_sound_explorer_subtitle(inherit_sw_view), "switch");

    let sct_view = ctrl
        .snapshot
        .sounds
        .iter()
        .find(|s| s.id == "birds_sct")
        .unwrap();
    assert_eq!(format_sound_bus_display(sct_view), "(inherit child)");
    assert_eq!(format_sound_stem_display(sct_view), "[Scatterer: 1]");
    assert_eq!(format_sound_explorer_subtitle(sct_view), "scatterer");
    assert_eq!(
        format_sound_m3_summary(sct_view),
        "Scatterer (1 source, 200-600ms)"
    );

    let channels = ctrl.mixer_channels();
    let sfx_channel = channels.iter().find(|c| c.bus_id == "sfx").unwrap();
    // kick (leaf) + footstep_sw (routed switch) = 2; inherit_sw and birds_sct not counted.
    assert_eq!(sfx_channel.sound_count, 2);
    let master_channel = channels.iter().find(|c| c.bus_id == "master").unwrap();
    assert_eq!(master_channel.sound_count, 0);

    // Switch and Scatterer open editable with kind locking in M6.2b.
    ctrl.select_sound("footstep_sw");
    assert!(ctrl.selected_deferred_sound_notice().is_empty());
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
    ctrl.set_sound_kind_index(SOUND_KIND_LEAF_INDEX);
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
    ctrl.sound_form.switch_hysteresis = "0.25".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);
    assert_eq!(
        ctrl.core.project().unwrap().sounds["footstep_sw"]
            .switch
            .as_ref()
            .unwrap()
            .hysteresis,
        Some(0.25)
    );

    ctrl.select_sound("birds_sct");
    assert!(ctrl.selected_deferred_sound_notice().is_empty());
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
    ctrl.set_sound_kind_index(SOUND_KIND_LEAF_INDEX);
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
    ctrl.sound_form.scatterer_max_polyphony = "6".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error);
    assert_eq!(
        ctrl.core.project().unwrap().sounds["birds_sct"]
            .scatterer
            .as_ref()
            .unwrap()
            .max_polyphony,
        Some(6)
    );
}

#[test]
fn desktop_controller_switch_and_scatterer_authoring_round_trips_and_exports_three_modes() {
    let root = temp_dir("switch-scatterer-roundtrip");
    let grass_wav = root.join("wav/foot_grass.wav");
    let stone_wav = root.join("wav/foot_stone.wav");
    let bird_a_wav = root.join("wav/bird_a.wav");
    let bird_b_wav = root.join("wav/bird_b.wav");
    let tail_wav = root.join("wav/tail_whoosh.wav");
    fs::create_dir_all(grass_wav.parent().unwrap()).unwrap();
    for wav in [&grass_wav, &stone_wav, &bird_a_wav, &bird_b_wav, &tail_wav] {
        fs::write(wav, make_test_wav(1, 48_000, 16, 4800)).unwrap();
    }
    let proj_path = root.join("switch_scatterer_roundtrip.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.project_name_input = "Switch Scatterer Roundtrip".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

    // Buses (master + sfx + music [SC])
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
    ctrl.bus_form = BusFormState {
        id: "music".to_string(),
        gain: "0.8".to_string(),
        send_target: "master".to_string(),
        send_gain: "1.0".to_string(),
        sidechain_enabled: true,
        ..BusFormState::default()
    };
    ctrl.save_bus();

    for (id, wav) in [
        ("foot_grass", &grass_wav),
        ("foot_stone", &stone_wav),
        ("bird_a", &bird_a_wav),
        ("bird_b", &bird_b_wav),
        ("tail_whoosh", &tail_wav),
    ] {
        ctrl.start_new_sound();
        ctrl.sound_form.id = id.to_string();
        ctrl.sound_form.bus_id = "sfx".to_string();
        ctrl.sound_form.bank_id = "core".to_string();
        ctrl.sound_form.source_path = wav.to_string_lossy().into_owned();
        ctrl.save_sound();
        assert!(
            !ctrl.status_is_error,
            "failed creating {id}: {}",
            ctrl.status_banner
        );
    }

    // Create Switch sound: add entries, edit & rename key, remove extra entry, optional bus + default + hysteresis.
    ctrl.start_new_sound();
    let dirty_before_sw = ctrl.has_unsaved_changes;
    ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
    assert!(ctrl.sound_form.bus_id.is_empty());
    assert_eq!(ctrl.has_unsaved_changes, dirty_before_sw);

    ctrl.sound_form.id = "surface_sw".to_string();
    ctrl.pick_sound_bus_id("sfx");
    ctrl.sound_form.switch_group = "surface".to_string();
    ctrl.sound_form.switch_hysteresis = "0.2".to_string();
    ctrl.pick_switch_default("foot_grass");

    ctrl.sound_form.switch_entry_key_draft = "0".to_string();
    ctrl.pick_switch_entry_target("foot_grass");
    ctrl.commit_switch_entry();
    assert!(!ctrl.status_is_error);

    ctrl.sound_form.switch_entry_key_draft = "temp".to_string();
    ctrl.pick_switch_entry_target("foot_stone");
    ctrl.commit_switch_entry();
    assert!(!ctrl.status_is_error);

    ctrl.sound_form.switch_entry_key_draft = "extra".to_string();
    ctrl.pick_switch_entry_target("tail_whoosh");
    ctrl.commit_switch_entry();
    ctrl.remove_switch_entry("extra");

    // Edit and rename key 'temp' -> '1'
    ctrl.select_switch_entry("temp");
    assert_eq!(
        ctrl.sound_form.switch_selected_entry_key.as_deref(),
        Some("temp")
    );
    ctrl.sound_form.switch_entry_key_draft = "1".to_string();
    ctrl.commit_switch_entry();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.sound_form.switch_selected_entry_key.is_none());

    ctrl.sound_form.pitch_var = "0.05".to_string();
    ctrl.sound_form.ducking_enabled = true;
    ctrl.append_sound_ducking_bus("music [SC]");
    ctrl.sound_form.ducking_intensity = "0.4".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.active_sound_id(), Some("surface_sw"));

    // Create Scatterer sound: default spawn rate "500"/"2000" without dirtying when starting new.
    ctrl.start_new_sound();
    let dirty_before = ctrl.has_unsaved_changes;
    ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
    assert_eq!(ctrl.sound_form.scatterer_spawn_min, "500");
    assert_eq!(ctrl.sound_form.scatterer_spawn_max, "2000");
    assert!(ctrl.sound_form.bus_id.is_empty());
    assert_eq!(ctrl.has_unsaved_changes, dirty_before);

    ctrl.sound_form.id = "forest_sct".to_string();
    ctrl.sound_form.scatterer_spawn_min = "300".to_string();
    ctrl.sound_form.scatterer_spawn_max = "900".to_string();
    ctrl.sound_form.scatterer_dist_min = "2.5".to_string();
    ctrl.sound_form.scatterer_dist_max = "12".to_string();
    ctrl.sound_form.scatterer_max_polyphony = "5".to_string();
    ctrl.pick_sound_tail("tail_whoosh");

    ctrl.pick_scatterer_source_id("bird_a");
    ctrl.commit_scatterer_source();
    ctrl.pick_scatterer_source_id("bird_b");
    ctrl.sound_form.scatterer_source_weight_draft = "1.5".to_string();
    ctrl.commit_scatterer_source();
    ctrl.pick_scatterer_source_id("tail_whoosh");
    ctrl.commit_scatterer_source();
    ctrl.remove_scatterer_source(2);

    // Edit source #2 weight -> 2.5 and move up to #1, then back down to #2
    ctrl.select_scatterer_source(1);
    ctrl.sound_form.scatterer_source_weight_draft = "2.5".to_string();
    ctrl.commit_scatterer_source();
    ctrl.move_scatterer_source_up(1);
    assert_eq!(ctrl.sound_form.scatterer_sources[0].sound_id(), "bird_b");
    ctrl.move_scatterer_source_down(0);
    assert_eq!(ctrl.sound_form.scatterer_sources[0].sound_id(), "bird_a");
    assert_eq!(ctrl.sound_form.scatterer_sources[1].sound_id(), "bird_b");

    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.active_sound_id(), Some("forest_sct"));

    // Verify Visual Mixer counts routed Switch (5 leaves + 1 routed Switch = 6; Scatterer not counted).
    let sfx_ch = ctrl
        .mixer_channels()
        .into_iter()
        .find(|c| c.bus_id == "sfx")
        .unwrap();
    assert_eq!(sfx_ch.sound_count, 6);

    // Both Switch & Scatterer appear in Events Target Sound ID picker.
    ctrl.start_new_event();
    let target_opts = ctrl.event_target_picker().options;
    assert!(target_opts.contains(&"surface_sw".to_string()));
    assert!(target_opts.contains(&"forest_sct".to_string()));

    // Wire play events for export verification.
    ctrl.event_form.id = "play_surface".to_string();
    ctrl.pick_event_target("surface_sw");
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error);

    ctrl.start_new_event();
    ctrl.event_form.id = "play_forest".to_string();
    ctrl.pick_event_target("forest_sct");
    ctrl.event_form.allow_tail = true;
    ctrl.save_event_action();
    assert!(!ctrl.status_is_error);

    ctrl.save_project();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    // Reopen `.studio.json` and confirm Switch & Scatterer fields survived round-trip.
    assert!(ctrl.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    ctrl.select_sound("surface_sw");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SWITCH_INDEX);
    assert_eq!(ctrl.sound_form.bus_id, "sfx");
    assert_eq!(ctrl.sound_form.switch_group, "surface");
    assert_eq!(ctrl.sound_form.switch_hysteresis, "0.2");
    assert_eq!(ctrl.sound_form.switch_default, "foot_grass");
    assert_eq!(
        ctrl.sound_form.switch_entries,
        BTreeMap::from([
            ("0".to_string(), "foot_grass".to_string()),
            ("1".to_string(), "foot_stone".to_string()),
        ])
    );
    assert_eq!(ctrl.sound_form.pitch_var, "0.05");
    assert!(ctrl.sound_form.ducking_enabled);

    ctrl.select_sound("forest_sct");
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SCATTERER_INDEX);
    assert!(ctrl.sound_form.bus_id.is_empty());
    assert_eq!(ctrl.sound_form.scatterer_spawn_min, "300");
    assert_eq!(ctrl.sound_form.scatterer_spawn_max, "900");
    assert_eq!(ctrl.sound_form.scatterer_dist_min, "2.5");
    assert_eq!(ctrl.sound_form.scatterer_dist_max, "12");
    assert_eq!(ctrl.sound_form.scatterer_max_polyphony, "5");
    assert_eq!(ctrl.sound_form.tail, "tail_whoosh");
    assert_eq!(
        ctrl.sound_form.scatterer_sources,
        vec![
            ContainerSourceItem::SoundId("bird_a".to_string()),
            ContainerSourceItem::Weighted {
                id: "bird_b".to_string(),
                weight: 2.5,
            },
        ]
    );

    // Export in all 3 modes.
    for (mode_idx, sub_dir, sentinel) in [
        (0, "out_combined", "scenegrid.config.json"),
        (1, "out_split", "sound-map.json"),
        (2, "out_ts", "index.ts"),
    ] {
        let out_dir = root.join(sub_dir);
        ctrl.packaging_mode_index = mode_idx;
        ctrl.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        ctrl.apply_export_settings();
        ctrl.export_package();
        assert!(
            !ctrl.status_is_error,
            "export {sub_dir} failed: {}",
            ctrl.status_banner
        );
        assert!(out_dir.join(sentinel).is_file(), "missing {sentinel}");
    }

    let split_manifest = fs::read_to_string(root.join("out_split/sound-manifest.json")).unwrap();
    assert!(!split_manifest.contains("\"surface_sw\""));
    assert!(!split_manifest.contains("\"forest_sct\""));
    assert!(split_manifest.contains("\"bird_a\""));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_switch_and_scatterer_malformed_inputs_reject_with_zero_mutation() {
    let mut ctrl = DesktopController::new();
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.start_new_sound();
    ctrl.sound_form.id = "leaf_a".to_string();
    ctrl.sound_form.bus_id = "master".to_string();
    ctrl.sound_form.bank_id = "core".to_string();
    ctrl.save_sound();

    let rev_before = ctrl.history_state().current_revision;
    let sounds_before = ctrl.snapshot.sounds.clone();

    // Switch malformed entry & hysteresis checks.
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SWITCH_INDEX);
    ctrl.sound_form.id = "bad_sw".to_string();
    ctrl.sound_form.switch_group = "surface".to_string();

    ctrl.sound_form.switch_entry_key_draft.clear();
    ctrl.pick_switch_entry_target("leaf_a");
    ctrl.commit_switch_entry();
    assert!(ctrl.status_is_error);
    assert!(ctrl.sound_form.switch_entries.is_empty());

    ctrl.sound_form.switch_entry_key_draft = "0".to_string();
    ctrl.sound_form.switch_entry_target_draft.clear();
    ctrl.commit_switch_entry();
    assert!(ctrl.status_is_error);
    assert!(ctrl.sound_form.switch_entries.is_empty());

    // Colliding key rename during edit is rejected.
    ctrl.sound_form.switch_entry_key_draft = "0".to_string();
    ctrl.pick_switch_entry_target("leaf_a");
    ctrl.commit_switch_entry();
    ctrl.sound_form.switch_entry_key_draft = "1".to_string();
    ctrl.pick_switch_entry_target("leaf_a");
    ctrl.commit_switch_entry();
    ctrl.select_switch_entry("0");
    ctrl.sound_form.switch_entry_key_draft = "1".to_string();
    ctrl.commit_switch_entry();
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.sound_form.switch_entries.len(), 2);

    ctrl.sound_form.switch_hysteresis = "not_a_number".to_string();
    ctrl.save_sound();
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.history_state().current_revision, rev_before);
    assert_eq!(ctrl.snapshot.sounds, sounds_before);

    // Scatterer malformed source weight, spawnRate, partial scatterDistance, and non-integer maxPolyphony.
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
    ctrl.sound_form.id = "bad_sct".to_string();

    ctrl.pick_scatterer_source_id("leaf_a");
    ctrl.sound_form.scatterer_source_weight_draft = "bad".to_string();
    ctrl.commit_scatterer_source();
    assert!(ctrl.status_is_error);
    assert!(ctrl.sound_form.scatterer_sources.is_empty());

    ctrl.sound_form.scatterer_source_weight_draft = "0".to_string();
    ctrl.commit_scatterer_source();
    assert!(ctrl.status_is_error);
    assert!(ctrl.sound_form.scatterer_sources.is_empty());

    ctrl.sound_form.scatterer_source_weight_draft.clear();
    ctrl.commit_scatterer_source();
    assert!(!ctrl.status_is_error);

    ctrl.sound_form.scatterer_spawn_min = "abc".to_string();
    ctrl.save_sound();
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.history_state().current_revision, rev_before);

    ctrl.sound_form.scatterer_spawn_min = "500".to_string();
    ctrl.sound_form.scatterer_dist_min = "2.0".to_string();
    ctrl.sound_form.scatterer_dist_max.clear();
    ctrl.save_sound();
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.history_state().current_revision, rev_before);

    ctrl.sound_form.scatterer_dist_min.clear();
    ctrl.sound_form.scatterer_max_polyphony = "2.5".to_string();
    ctrl.save_sound();
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.history_state().current_revision, rev_before);
    assert_eq!(ctrl.snapshot.sounds, sounds_before);
}

#[test]
fn desktop_controller_switch_group_picker_empty_populated_and_missing() {
    let mut ctrl = DesktopController::new();
    assert!(ctrl.available_rtpc_param_ids().is_empty());
    let empty_picker = ctrl.switch_group_picker();
    assert_eq!(empty_picker.options, vec![PICKER_NONE_LABEL.to_string()]);
    assert!(!empty_picker.is_missing);

    // Populate RTPC params.
    ctrl.rtpc_form = RtpcParamFormState {
        id: "weather".to_string(),
        ..RtpcParamFormState::default()
    };
    ctrl.save_rtpc_param();
    ctrl.rtpc_form = RtpcParamFormState {
        id: "surface".to_string(),
        ..RtpcParamFormState::default()
    };
    ctrl.save_rtpc_param();

    // Unregistered switch group is preserved as "(missing) <id>".
    ctrl.sound_form.kind_index = SOUND_KIND_SWITCH_INDEX;
    ctrl.sound_form.switch_group = "legacy_mat".to_string();
    let missing_picker = ctrl.switch_group_picker();
    assert!(missing_picker.is_missing);
    assert_eq!(
        missing_picker.options,
        vec![
            format!("{PICKER_MISSING_PREFIX}legacy_mat"),
            "surface".to_string(),
            "weather".to_string(),
        ]
    );
    assert_eq!(missing_picker.selected_index, 0);

    // 1-click fix picks registered parameter.
    ctrl.pick_switch_group("surface");
    let fixed_picker = ctrl.switch_group_picker();
    assert!(!fixed_picker.is_missing);
    assert_eq!(ctrl.sound_form.switch_group, "surface");
    assert_eq!(fixed_picker.selected_index, 0);
}
