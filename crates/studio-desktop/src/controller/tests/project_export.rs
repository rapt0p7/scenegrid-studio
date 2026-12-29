use super::helpers::*;
use super::*;
use std::fs;
use std::path::Path;

#[test]
fn desktop_controller_smoke_workflow_exercises_save_open_preflight_plan_and_export() {
    let root = temp_dir("smoke");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 48_000)).unwrap();

    let proj_path = root.join("smoke.studio.json");
    let out_dir = root.join("dist");

    let mut ctrl = DesktopController::new();
    ctrl.project_name_input = "UI Smoke Project".to_string();
    ctrl.target_console_version_input = "0.4.0".to_string();
    ctrl.apply_metadata();

    // Save As first so relative WAV path resolves against smoke.studio.json.
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        send_target: String::new(),
        send_gain: String::new(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.sound_form = SoundFormState {
        id: "ping".to_string(),
        bus_id: "master".to_string(),
        source_path: "raw/ping.wav".to_string(),
        stem: String::new(),
        bank_id: "core".to_string(),
        priority_index: 0,
        is_loop: false,
        chunk_loop: false,
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    ctrl.snapshot_form = SnapshotFormState {
        id: "quiet".to_string(),
        bus_id: "master".to_string(),
        gain: "0.5".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_gain();

    ctrl.event_form = EventFormState {
        id: "play_ping".to_string(),
        action_index: 0,
        target: "ping".to_string(),
        allow_tail: false,
        fade_out: String::new(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();

    ctrl.packaging_mode_index = 1; // Split JSON
    ctrl.emit_cli_handoff = true;
    ctrl.export_output_dir_input = out_dir.to_string_lossy().into_owned();
    ctrl.apply_export_settings();
    ctrl.save_project();
    assert!(!ctrl.status_is_error);

    // Reopen into a fresh controller and run preflight + dry-run plan + export.
    let mut reopened = DesktopController::new();
    reopened.project_path_input = proj_path.to_string_lossy().into_owned();
    reopened.open_project();
    assert!(!reopened.status_is_error);

    reopened.run_preflight();
    assert!(!reopened.status_is_error);
    assert_eq!(reopened.diagnostics.len(), 0);

    reopened.plan_export();
    assert!(!reopened.status_is_error);
    assert!(!out_dir.exists());

    reopened.export_package();
    assert!(!reopened.status_is_error);
    assert!(out_dir.join("buses.json").is_file());
    assert!(out_dir.join("aliases.json").is_file());
    assert!(out_dir.join("assets/ping.wav").is_file());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_surfaces_validation_failures_without_writing() {
    let root = temp_dir("neg");
    let out_dir = root.join("blocked_out");

    let mut ctrl = DesktopController::new();
    ctrl.export_output_dir_input = out_dir.to_string_lossy().into_owned();
    ctrl.export_package();

    assert!(ctrl.status_is_error);
    assert!(
        ctrl.diagnostics
            .iter()
            .any(|d| d.code == "no_buses_defined")
    );
    assert!(!out_dir.exists());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_sanitizes_quoted_paths_and_rejects_directories_cleanly() {
    let root = temp_dir("quotes");
    let proj_path = root.join("quoted.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = format!("  \"{}\"  ", proj_path.display());
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);
    assert!(proj_path.is_file());

    let mut opener = DesktopController::new();
    opener.project_path_input = root.to_string_lossy().into_owned();
    opener.open_project();
    assert!(opener.status_is_error);
    assert!(opener.status_banner.contains("is a directory"));

    opener.project_path_input = format!("\"{}\"", proj_path.display());
    opener.open_project();
    assert!(!opener.status_is_error);
    assert_eq!(opener.project_path_input, proj_path.to_string_lossy());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_full_mvp_combined_json_workflow_and_relative_paths() {
    let root = temp_dir("mvp-combined");
    let wav_bytes = make_raw_wav(1, 2, 48_000, 16, 48_000);
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, &wav_bytes).unwrap();

    let proj_path = root.join("dungeon.studio.json");
    let out_dir = root.join("export_combined");

    let mut ctrl = DesktopController::new();
    assert!(!ctrl.has_unsaved_changes);

    ctrl.project_name_input = "MVP Combined".to_string();
    ctrl.target_console_version_input = "0.4.0".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);

    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    // Master bus + SFX bus with send -> master
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        send_target: String::new(),
        send_gain: String::new(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bus_form = BusFormState {
        id: "sfx".to_string(),
        gain: "0.85".to_string(),
        send_target: "master".to_string(),
        send_gain: "0.6".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    // Leaf sound + relative WAV + bank + snapshot + event
    ctrl.sound_form = SoundFormState {
        id: "ping".to_string(),
        bus_id: "sfx".to_string(),
        source_path: "raw/ping.wav".to_string(),
        stem: String::new(),
        bank_id: "core".to_string(),
        priority_index: 1,
        is_loop: false,
        chunk_loop: false,
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    ctrl.snapshot_form = SnapshotFormState {
        id: "duck".to_string(),
        bus_id: "sfx".to_string(),
        gain: "0.35".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_gain();

    ctrl.event_form = EventFormState {
        id: "play_ping".to_string(),
        action_index: 0,
        target: "ping".to_string(),
        allow_tail: false,
        fade_out: String::new(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();

    ctrl.packaging_mode_index = 0; // Combined JSON
    ctrl.asset_base_url_input = "assets".to_string();
    ctrl.emit_cli_handoff = false;
    ctrl.export_output_dir_input = out_dir.to_string_lossy().into_owned();
    ctrl.apply_export_settings();
    assert!(ctrl.has_unsaved_changes);
    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    // Reopen into fresh controller -> relative WAV resolves cleanly -> Plan -> Export
    let mut reopened = DesktopController::new();
    assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert!(!reopened.has_unsaved_changes);
    assert!(reopened.diagnostics.is_empty());
    assert!(reopened.snapshot.assets[0].pcm_mib_display.contains("MiB"));

    reopened.plan_export();
    assert!(!reopened.status_is_error);
    assert!(!out_dir.exists());
    assert!(!reopened.has_unsaved_changes);

    reopened.export_package();
    assert!(!reopened.status_is_error);
    assert!(out_dir.join("scenegrid.config.json").is_file());
    assert!(out_dir.join("sound-manifest.json").is_file());
    assert!(out_dir.join("audio-sizes.json").is_file());
    assert_eq!(
        fs::read(out_dir.join("assets/ping.wav")).unwrap(),
        wav_bytes
    );

    let cfg_text = fs::read_to_string(out_dir.join("scenegrid.config.json")).unwrap();
    assert!(!cfg_text.contains("studio_format_version"));
    assert!(!cfg_text.contains("MVP Combined"));
    assert!(!cfg_text.contains("raw/ping.wav"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_unsaved_changes_guard_handles_save_discard_and_cancel() {
    let root = temp_dir("unsaved-guard");
    let saved_a = root.join("a.studio.json");
    let saved_b = root.join("b.studio.json");

    // Prepare saved project B on disk first.
    let mut prep = DesktopController::new();
    prep.project_name_input = "Project B".to_string();
    prep.apply_metadata();
    prep.project_path_input = saved_b.to_string_lossy().into_owned();
    prep.save_project_as();
    assert!(!prep.status_is_error);

    // Work on Project A
    let mut ctrl = DesktopController::new();
    assert!(!ctrl.has_unsaved_changes);
    assert!(ctrl.request_close_window());

    // Edit marks dirty; unchanged export apply/plan does not falsely re-dirty after save.
    ctrl.project_name_input = "Project A".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);

    // Failed Save inside Close guard keeps pending action intact.
    assert!(!ctrl.request_close_window());
    assert_eq!(
        ctrl.pending_unsaved_action,
        Some(PendingProjectAction::CloseWindow)
    );
    assert!(!ctrl.confirm_unsaved_save());
    assert!(ctrl.status_is_error);
    assert_eq!(
        ctrl.pending_unsaved_action,
        Some(PendingProjectAction::CloseWindow)
    );

    // Cancel clears prompt while keeping edits.
    ctrl.confirm_unsaved_cancel();
    assert!(ctrl.pending_unsaved_action.is_none());
    assert!(ctrl.has_unsaved_changes);

    // Request Open -> Save completes after setting valid path.
    assert!(!ctrl.request_open_project(Some(saved_b.to_string_lossy().into_owned())));
    std::assert_matches!(
        ctrl.pending_unsaved_action,
        Some(PendingProjectAction::OpenProject(_))
    );
    ctrl.project_path_input = saved_a.to_string_lossy().into_owned();
    assert!(!ctrl.confirm_unsaved_save()); // opens B instead of closing
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_name_input, "Project B");
    assert!(saved_a.is_file());

    // Unchanged apply_metadata / apply_export_settings leave project clean.
    ctrl.apply_metadata();
    ctrl.apply_export_settings();
    assert!(!ctrl.has_unsaved_changes);

    // Dirty -> Request New -> Discard resets cleanly.
    ctrl.bus_form.id = "sfx".to_string();
    ctrl.save_bus();
    assert!(ctrl.has_unsaved_changes);
    ctrl.request_new_project();
    assert_eq!(
        ctrl.pending_unsaved_action,
        Some(PendingProjectAction::NewProject)
    );
    assert!(!ctrl.confirm_unsaved_discard());
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_name_input, "Untitled Project");

    // Dirty -> Close -> Discard allows close once.
    ctrl.bus_form.id = "sfx".to_string();
    ctrl.save_bus();
    assert!(!ctrl.request_close_window());
    assert!(ctrl.confirm_unsaved_discard());
    assert!(ctrl.request_close_window());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_runtime_export_settings_validation_dirty_state_and_export_modes() {
    let root = temp_dir("runtime-export-settings");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    // 1 sec stereo 48 kHz = ~0.366 MiB decoded float32 PCM
    fs::write(&wav_path, make_test_wav(2, 48_000, 16, 48_000)).unwrap();

    let proj_path = root.join("runtime_ui.studio.json");
    let out_combined = root.join("out_combined");
    let out_split = root.join("out_split");
    let out_ts = root.join("out_ts");

    let mut ctrl = DesktopController::new();
    assert!(ctrl.ram_quota_mb_input.is_empty());
    assert!(ctrl.global_voice_limit_input.is_empty());
    assert!(ctrl.seed_input.is_empty());

    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        send_target: String::new(),
        send_gain: String::new(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.sound_form = SoundFormState {
        id: "ping".to_string(),
        bus_id: "master".to_string(),
        source_path: "raw/ping.wav".to_string(),
        stem: String::new(),
        bank_id: "core".to_string(),
        priority_index: 1, // high priority for RAM quota test
        ..SoundFormState::default()
    };
    ctrl.save_sound();
    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    // Updating each setting via controller sets summary and marks project dirty.
    ctrl.ram_quota_mb_input = " 16.5 ".to_string();
    ctrl.global_voice_limit_input = " 24 ".to_string();
    ctrl.seed_input = " 0 ".to_string();
    ctrl.export_output_dir_input = out_combined.to_string_lossy().into_owned();
    ctrl.apply_export_settings();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.ram_quota_mb_input, "16.5");
    assert_eq!(ctrl.global_voice_limit_input, "24");
    assert_eq!(ctrl.seed_input, "0");
    assert_eq!(ctrl.snapshot.summary.ram_quota_mb, Some(16.5));
    assert_eq!(ctrl.snapshot.summary.global_voice_limit, Some(24));
    assert_eq!(ctrl.snapshot.summary.seed, Some(0));

    // Save cleanly resets dirty flag.
    ctrl.save_project();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    // Re-applying unchanged export settings (even with whitespace) keeps dirty flag false.
    ctrl.ram_quota_mb_input = " 16.5 ".to_string();
    ctrl.global_voice_limit_input = " 24 ".to_string();
    ctrl.seed_input = " 0 ".to_string();
    ctrl.apply_export_settings();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    // Invalid inputs for each setting fail cleanly without mutating summary or marking dirty.
    let invalid_cases = [
        ("abc", "24", "0", "export_settings.ram_quota_mb"),
        ("0", "24", "0", "export_settings.ram_quota_mb"),
        ("-4.2", "24", "0", "export_settings.ram_quota_mb"),
        ("NaN", "24", "0", "export_settings.ram_quota_mb"),
        (
            "16.5",
            "not-an-int",
            "0",
            "export_settings.global_voice_limit",
        ),
        ("16.5", "0", "0", "export_settings.global_voice_limit"),
        ("16.5", "-3", "0", "export_settings.global_voice_limit"),
        ("16.5", "12.5", "0", "export_settings.global_voice_limit"),
        ("16.5", "24", "bad-seed", "export_settings.seed"),
        ("16.5", "24", "-1", "export_settings.seed"),
        ("16.5", "24", "1.5", "export_settings.seed"),
        (
            "16.5",
            "24",
            "999999999999999999999999",
            "export_settings.seed",
        ),
    ];

    for (bad_ram, bad_voices, bad_seed, expected_field) in invalid_cases {
        ctrl.ram_quota_mb_input = bad_ram.to_string();
        ctrl.global_voice_limit_input = bad_voices.to_string();
        ctrl.seed_input = bad_seed.to_string();
        ctrl.export_output_dir_input = out_combined.to_string_lossy().into_owned();
        ctrl.plan_export();

        assert!(
            ctrl.status_is_error,
            "expected error for ({bad_ram}, {bad_voices}, {bad_seed})"
        );
        assert!(!ctrl.has_unsaved_changes);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.code == "invalid_export_setting" && d.field_path == expected_field),
            "expected invalid_export_setting on {expected_field}, got {:?}",
            ctrl.diagnostics
        );
        assert_eq!(ctrl.snapshot.summary.ram_quota_mb, Some(16.5));
        assert_eq!(ctrl.snapshot.summary.global_voice_limit, Some(24));
        assert_eq!(ctrl.snapshot.summary.seed, Some(0));
        assert!(!out_combined.exists());
    }

    // Open saved project in fresh controller and verify UI form inputs initialize from stored values.
    let mut reopened = DesktopController::new();
    reopened.project_path_input = proj_path.to_string_lossy().into_owned();
    reopened.open_project();
    assert!(!reopened.status_is_error);
    assert_eq!(reopened.ram_quota_mb_input, "16.5");
    assert_eq!(reopened.global_voice_limit_input, "24");
    assert_eq!(reopened.seed_input, "0");
    assert_eq!(reopened.snapshot.summary.ram_quota_mb, Some(16.5));
    assert_eq!(reopened.snapshot.summary.global_voice_limit, Some(24));
    assert_eq!(reopened.snapshot.summary.seed, Some(0));

    // Combined JSON dry-run & export omit the non-Combined [NOTE] and write scalars to scenegrid.config.json.
    reopened.packaging_mode_index = 0;
    reopened.export_output_dir_input = out_combined.to_string_lossy().into_owned();
    reopened.plan_export();
    assert!(!reopened.status_is_error);
    assert!(
        !reopened
            .export_preview_lines
            .iter()
            .any(|line| line.starts_with("[NOTE]"))
    );
    reopened.export_package();
    assert!(!reopened.status_is_error);
    let combined_text = fs::read_to_string(out_combined.join("scenegrid.config.json")).unwrap();
    assert!(combined_text.contains("\"ramQuotaMb\": 16.5"));
    assert!(combined_text.contains("\"globalVoiceLimit\": 24"));
    assert!(combined_text.contains("\"seed\": 0"));

    // Split JSON & TS Barrel communicate scalar omission in preview/export output while keeping contract files intact.
    for (mode_idx, out_dir, label) in [
        (1, &out_split, "Split JSON"),
        (2, &out_ts, "ES / TypeScript Barrel"),
    ] {
        reopened.packaging_mode_index = mode_idx;
        reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        reopened.plan_export();
        assert!(!reopened.status_is_error);
        assert!(
            reopened
                .export_preview_lines
                .iter()
                .any(|line| line.starts_with("[NOTE]") && line.contains(label)),
            "expected omission note for {label}, got {:?}",
            reopened.export_preview_lines
        );
        reopened.export_package();
        assert!(!reopened.status_is_error);
        assert!(
            reopened
                .export_preview_lines
                .iter()
                .any(|line| line.starts_with("[NOTE]") && line.contains(label))
        );
        assert!(!out_dir.join("scenegrid.config.json").exists());
    }

    // Lowering ram_quota_mb below high-priority PCM MiB triggers ram_quota_breach and blocks export even in Split mode.
    reopened.packaging_mode_index = 1;
    reopened.ram_quota_mb_input = "0.1".to_string();
    reopened.export_output_dir_input = root.join("blocked_quota").to_string_lossy().into_owned();
    reopened.export_package();
    assert!(reopened.status_is_error);
    assert!(
        reopened
            .diagnostics
            .iter()
            .any(|d| d.code == "ram_quota_breach")
    );
    assert!(!root.join("blocked_quota").exists());

    // Clearing runtime scalars resets them to None and new_project() clears UI inputs cleanly.
    reopened.ram_quota_mb_input.clear();
    reopened.global_voice_limit_input.clear();
    reopened.seed_input.clear();
    reopened.apply_export_settings();
    assert!(!reopened.status_is_error);
    assert_eq!(reopened.snapshot.summary.ram_quota_mb, None);
    assert_eq!(reopened.snapshot.summary.global_voice_limit, None);
    assert_eq!(reopened.snapshot.summary.seed, None);

    reopened.new_project();
    assert!(reopened.ram_quota_mb_input.is_empty());
    assert!(reopened.global_voice_limit_input.is_empty());
    assert!(reopened.seed_input.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_source_wav_dir_init_update_validation_dirty_state_and_round_trip() {
    let root = temp_dir("source-wav-dir");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 48_000)).unwrap();

    let proj_path = root.join("source_dir.studio.json");

    // Fresh project initializes source_wav_dir_input to empty.
    let mut ctrl = DesktopController::new();
    assert!(ctrl.source_wav_dir_input.is_empty());
    assert!(ctrl.snapshot.summary.source_wav_dir.is_empty());

    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    // Valid relative path update normalizes quotes/whitespace, stays relative, and marks dirty.
    ctrl.source_wav_dir_input = "  \"raw/sub\"  ".to_string();
    ctrl.apply_metadata();
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.source_wav_dir_input, "raw/sub");
    assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw/sub");

    // Saving clears dirty state; re-applying identical value keeps dirty false.
    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);
    ctrl.source_wav_dir_input = " raw/sub ".to_string();
    ctrl.apply_metadata();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.source_wav_dir_input, "raw/sub");

    // Invalid updates (existing file path, control char, empty project name) fail cleanly without mutating or dirtying.
    ctrl.source_wav_dir_input = "raw/ping.wav".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("points to a file"));
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw/sub");

    ctrl.source_wav_dir_input = "raw\nwavs".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("control characters"));
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw/sub");

    ctrl.project_name_input = "   ".to_string();
    ctrl.source_wav_dir_input = "other_raw".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw/sub");

    // Save/open round-trip initializes controller UI state from persisted project value.
    let mut reopened = DesktopController::new();
    reopened.project_path_input = proj_path.to_string_lossy().into_owned();
    reopened.open_project();
    assert!(!reopened.status_is_error);
    assert_eq!(reopened.source_wav_dir_input, "raw/sub");
    assert_eq!(reopened.snapshot.summary.source_wav_dir, "raw/sub");

    // Existing fixture with source_wav_dir also populates controller UI state on open.
    let fixture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../studio-core/tests/fixtures/multi-bus-basic/project.studio.json");
    let mut fixture_ctrl = DesktopController::new();
    fixture_ctrl.project_path_input = fixture_path.to_string_lossy().into_owned();
    fixture_ctrl.open_project();
    assert!(!fixture_ctrl.status_is_error);
    assert_eq!(fixture_ctrl.source_wav_dir_input, "raw-assets");
    assert_eq!(fixture_ctrl.snapshot.summary.source_wav_dir, "raw-assets");

    // Clearing back to empty marks dirty and clears persisted value; new_project resets UI state.
    reopened.source_wav_dir_input = "   ".to_string();
    reopened.apply_metadata();
    assert!(!reopened.status_is_error);
    assert!(reopened.has_unsaved_changes);
    assert!(reopened.source_wav_dir_input.is_empty());
    assert!(reopened.snapshot.summary.source_wav_dir.is_empty());

    reopened.request_new_project();
    let _ = reopened.confirm_unsaved_discard();
    assert!(reopened.source_wav_dir_input.is_empty());

    let _ = fs::remove_dir_all(&root);
}

use std::cell::RefCell;

#[test]
fn desktop_controller_browse_export_output_dir_applies_selected_dir_and_initial_fallback() {
    let root = temp_dir("browse-export-select");
    let out_a = root.join("dist_a");
    let out_b = root.join("dist_b");
    fs::create_dir_all(&out_a).unwrap();
    fs::create_dir_all(&out_b).unwrap();

    let proj_path = root.join("project.studio.json");
    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    let dialogs = MockDialogs::new();
    *dialogs.folder_result.borrow_mut() =
        FolderDialogResult::Selected(out_a.to_string_lossy().into_owned());
    ctrl.browse_export_output_dir(&dialogs);

    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(dialogs.folder_calls.get(), 1);
    // Default "export_out" is absent, so chooser initializes from project_dir.
    assert_eq!(
        *dialogs.last_folder_initial_dir.borrow(),
        Some(root.clone())
    );
    assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());
    assert_eq!(
        ctrl.snapshot.summary.export_output_dir,
        out_a.to_string_lossy()
    );

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    // Next browse uses the currently configured usable out_a as initial_dir.
    *dialogs.folder_result.borrow_mut() =
        FolderDialogResult::Selected(out_b.to_string_lossy().into_owned());
    ctrl.browse_export_output_dir(&dialogs);

    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(*dialogs.last_folder_initial_dir.borrow(), Some(out_a));
    assert_eq!(ctrl.export_output_dir_input, out_b.to_string_lossy());
    assert_eq!(
        ctrl.snapshot.summary.export_output_dir,
        out_b.to_string_lossy()
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_browse_export_output_dir_cancel_preserves_state_and_dirty_flag() {
    let root = temp_dir("browse-export-cancel");
    let out_a = root.join("dist_a");
    fs::create_dir_all(&out_a).unwrap();
    let proj_path = root.join("project.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.export_output_dir_input = out_a.to_string_lossy().into_owned();
    ctrl.apply_export_settings();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.has_unsaved_changes);

    let dialogs = MockDialogs::new();
    *dialogs.folder_result.borrow_mut() = FolderDialogResult::Cancelled;
    ctrl.browse_export_output_dir(&dialogs);

    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());
    assert_eq!(
        ctrl.snapshot.summary.export_output_dir,
        out_a.to_string_lossy()
    );

    // Also preserve pre-existing dirty state on cancellation.
    ctrl.project_name_input = "Dirty Project".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);
    ctrl.browse_export_output_dir(&dialogs);
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_browse_export_output_dir_errors_leave_prior_setting_unchanged() {
    let root = temp_dir("browse-export-error");
    let out_a = root.join("dist_a");
    fs::create_dir_all(&out_a).unwrap();
    let not_a_dir = root.join("existing_file.txt");
    fs::write(&not_a_dir, b"not a directory").unwrap();
    let proj_path = root.join("project.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.export_output_dir_input = out_a.to_string_lossy().into_owned();
    ctrl.apply_export_settings();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.has_unsaved_changes);

    let dialogs = MockDialogs::new();
    let bad_cases = vec![
        FolderDialogResult::Error("Native Linux folder dialog failed: no display".to_string()),
        FolderDialogResult::Selected(String::new()),
        FolderDialogResult::Selected("bad\nfolder".to_string()),
        FolderDialogResult::Selected(not_a_dir.to_string_lossy().into_owned()),
        FolderDialogResult::Selected(root.join("missing_dir").to_string_lossy().into_owned()),
    ];

    for bad in bad_cases {
        *dialogs.folder_result.borrow_mut() = bad;
        ctrl.browse_export_output_dir(&dialogs);
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.field_path == "export_output_dir")
        );
        assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());
        assert_eq!(
            ctrl.snapshot.summary.export_output_dir,
            out_a.to_string_lossy()
        );
    }

    // Downstream apply_export_settings validation errors also roll back export_output_dir_input cleanly.
    let out_b = root.join("dist_b");
    fs::create_dir_all(&out_b).unwrap();
    ctrl.ram_quota_mb_input = "not-a-number".to_string();
    *dialogs.folder_result.borrow_mut() =
        FolderDialogResult::Selected(out_b.to_string_lossy().into_owned());
    ctrl.browse_export_output_dir(&dialogs);
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());
    assert_eq!(
        ctrl.snapshot.summary.export_output_dir,
        out_a.to_string_lossy()
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_browse_export_output_dir_same_dir_does_not_mark_dirty() {
    let root = temp_dir("browse-export-same");
    let out_a = root.join("dist_a");
    fs::create_dir_all(&out_a).unwrap();
    let proj_path = root.join("project.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.export_output_dir_input = out_a.to_string_lossy().into_owned();
    ctrl.apply_export_settings();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.has_unsaved_changes);

    let dialogs = MockDialogs::new();
    *dialogs.folder_result.borrow_mut() =
        FolderDialogResult::Selected(out_a.to_string_lossy().into_owned());
    ctrl.browse_export_output_dir(&dialogs);
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());

    // Trailing separator variant of the same directory also stays clean.
    *dialogs.folder_result.borrow_mut() =
        FolderDialogResult::Selected(format!("{}/", out_a.display()));
    ctrl.browse_export_output_dir(&dialogs);
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.export_output_dir_input, out_a.to_string_lossy());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_existing_open_and_save_dialog_routing_remains_intact() {
    let root = temp_dir("open-save-routing");
    let proj_a = root.join("alpha.studio.json");
    let proj_b = root.join("beta.studio.json");

    let dialogs = MockDialogs::new();

    // Save when project has no active path opens the Save file picker.
    let mut saver = DesktopController::new();
    saver.project_name_input = "Alpha Project".to_string();
    saver.apply_metadata();
    saver.save_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.save_calls.get(), 1);
    assert!(!saver.status_is_error);
    assert!(saver.status_banner.contains("Save cancelled"));
    assert!(saver.has_unsaved_changes);

    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    saver.save_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.save_calls.get(), 2);
    assert!(!saver.status_is_error);
    assert!(!saver.has_unsaved_changes);
    assert!(proj_a.is_file());

    // Save As with same path prompts Save file picker and writes proj_b.
    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    saver.save_project_as_with_dialogs(&dialogs);
    assert_eq!(dialogs.save_calls.get(), 3);
    assert!(!saver.status_is_error);
    assert!(proj_b.is_file());

    // Browse Open Project prompts Open file picker and opens the chosen project.
    let mut opener = DesktopController::new();
    opener.browse_open_project(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 1);
    assert!(!opener.status_is_error);
    assert!(opener.status_banner.contains("Open project cancelled"));

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    opener.browse_open_project(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 2);
    assert!(!opener.status_is_error);
    assert_eq!(opener.snapshot.summary.project_name, "Alpha Project");
    assert_eq!(opener.project_path_input, proj_a.to_string_lossy());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_browse_source_wav_dir_updates_metadata_preserves_fields_and_round_trips() {
    let root = temp_dir("browse-source-select");
    let proj_dir = root.join("proj");
    let wav_dir_a = proj_dir.join("raw");
    let wav_dir_b = root.join("shared_wavs");
    fs::create_dir_all(&wav_dir_a).unwrap();
    fs::create_dir_all(&wav_dir_b).unwrap();
    let proj_path = proj_dir.join("game.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.project_name_input = "Combat Audio".to_string();
    ctrl.target_console_version_input = "0.4.0".to_string();
    ctrl.target_console_commit_input = "5792402dde290faf7961af23237f1aff69117c25".to_string();
    ctrl.export_output_dir_input.clear();
    ctrl.source_wav_dir_input = "raw".to_string();
    ctrl.apply_metadata();
    ctrl.export_output_dir_input = "export_out".to_string();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert!(ctrl.snapshot.summary.export_output_dir.is_empty());

    let dialogs = MockDialogs::new();
    // Relative usable "raw" initializes chooser to resolved proj_dir/raw; picking wav_dir_b updates and marks dirty.
    *dialogs.source_wav_folder_result.borrow_mut() =
        FolderDialogResult::Selected(wav_dir_b.to_string_lossy().into_owned());
    ctrl.browse_source_wav_dir(&dialogs);

    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(dialogs.source_wav_folder_calls.get(), 1);
    assert_eq!(
        *dialogs.last_source_wav_initial_dir.borrow(),
        Some(wav_dir_a)
    );
    assert_eq!(ctrl.source_wav_dir_input, wav_dir_b.to_string_lossy());
    assert_eq!(
        ctrl.snapshot.summary.source_wav_dir,
        wav_dir_b.to_string_lossy()
    );
    // Unrelated metadata and unset export_output_dir are preserved intact.
    assert_eq!(ctrl.snapshot.summary.project_name, "Combat Audio");
    assert_eq!(ctrl.snapshot.summary.target_console_version, "0.4.0");
    assert_eq!(
        ctrl.snapshot.summary.target_console_commit,
        "5792402dde290faf7961af23237f1aff69117c25"
    );
    assert!(ctrl.snapshot.summary.export_output_dir.is_empty());

    // Save and reopen preserves the selected source_wav_dir.
    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);
    let mut reopened = DesktopController::new();
    reopened.project_path_input = proj_path.to_string_lossy().into_owned();
    reopened.open_project();
    assert!(!reopened.status_is_error);
    assert_eq!(reopened.source_wav_dir_input, wav_dir_b.to_string_lossy());
    assert_eq!(
        reopened.snapshot.summary.source_wav_dir,
        wav_dir_b.to_string_lossy()
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_browse_source_wav_dir_fallback_and_cancel_preserve_relative_value() {
    let root = temp_dir("browse-source-cancel");
    let proj_dir = root.join("proj");
    fs::create_dir_all(&proj_dir).unwrap();
    let proj_path = proj_dir.join("game.studio.json");

    let mut ctrl = DesktopController::new();
    // Configure relative path whose directory does not exist on disk yet.
    ctrl.source_wav_dir_input = "missing_raw".to_string();
    ctrl.apply_metadata();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.has_unsaved_changes);

    let dialogs = MockDialogs::new();
    *dialogs.source_wav_folder_result.borrow_mut() = FolderDialogResult::Cancelled;
    ctrl.browse_source_wav_dir(&dialogs);

    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    // Unusable configured dir falls back to project_dir without rewriting stored relative value.
    assert_eq!(
        *dialogs.last_source_wav_initial_dir.borrow(),
        Some(proj_dir.clone())
    );
    assert_eq!(ctrl.source_wav_dir_input, "missing_raw");
    assert_eq!(ctrl.snapshot.summary.source_wav_dir, "missing_raw");

    // Pre-existing dirty state is also preserved on cancellation.
    ctrl.project_name_input = "Dirty Name".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);
    ctrl.browse_source_wav_dir(&dialogs);
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.source_wav_dir_input, "missing_raw");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_browse_source_wav_dir_errors_leave_prior_setting_unchanged() {
    let root = temp_dir("browse-source-error");
    let proj_dir = root.join("proj");
    let wav_dir = proj_dir.join("raw");
    fs::create_dir_all(&wav_dir).unwrap();
    let not_a_dir = proj_dir.join("sample.wav");
    fs::write(&not_a_dir, b"wav").unwrap();
    let proj_path = proj_dir.join("game.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.source_wav_dir_input = "raw".to_string();
    ctrl.apply_metadata();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.has_unsaved_changes);

    let dialogs = MockDialogs::new();
    let bad_cases = vec![
        FolderDialogResult::Error("Linux folder dialog failed: no display".to_string()),
        FolderDialogResult::Selected(String::new()),
        FolderDialogResult::Selected("bad\npath".to_string()),
        FolderDialogResult::Selected(not_a_dir.to_string_lossy().into_owned()),
        FolderDialogResult::Selected(root.join("missing_folder").to_string_lossy().into_owned()),
    ];

    for bad in bad_cases {
        *dialogs.source_wav_folder_result.borrow_mut() = bad;
        ctrl.browse_source_wav_dir(&dialogs);
        assert!(ctrl.status_is_error);
        assert!(!ctrl.has_unsaved_changes);
        assert!(
            ctrl.diagnostics
                .iter()
                .any(|d| d.field_path == "source_wav_dir")
        );
        assert_eq!(ctrl.source_wav_dir_input, "raw");
        assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw");
    }

    // Downstream apply_metadata failure (e.g. blank project name) rolls back input cleanly.
    let valid_alt = root.join("alt_raw");
    fs::create_dir_all(&valid_alt).unwrap();
    ctrl.project_name_input = "   ".to_string();
    *dialogs.source_wav_folder_result.borrow_mut() =
        FolderDialogResult::Selected(valid_alt.to_string_lossy().into_owned());
    ctrl.browse_source_wav_dir(&dialogs);
    assert!(ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.source_wav_dir_input, "raw");
    assert_eq!(ctrl.snapshot.summary.source_wav_dir, "raw");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_browse_source_wav_dir_same_dir_does_not_mark_dirty() {
    let root = temp_dir("browse-source-same");
    let proj_dir = root.join("proj");
    let rel_wav_dir = proj_dir.join("raw");
    let abs_wav_dir = root.join("abs_raw");
    fs::create_dir_all(&rel_wav_dir).unwrap();
    fs::create_dir_all(&abs_wav_dir).unwrap();
    let proj_path = proj_dir.join("game.studio.json");

    // Relative configured directory matching resolved absolute selection stays clean and relative.
    let mut rel_ctrl = DesktopController::new();
    rel_ctrl.source_wav_dir_input = "raw".to_string();
    rel_ctrl.apply_metadata();
    rel_ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    rel_ctrl.save_project_as();
    assert!(!rel_ctrl.has_unsaved_changes);

    let dialogs = MockDialogs::new();
    *dialogs.source_wav_folder_result.borrow_mut() =
        FolderDialogResult::Selected(format!("{}/", rel_wav_dir.display()));
    rel_ctrl.browse_source_wav_dir(&dialogs);
    assert!(!rel_ctrl.status_is_error);
    assert!(!rel_ctrl.has_unsaved_changes);
    assert_eq!(rel_ctrl.source_wav_dir_input, "raw");
    assert_eq!(rel_ctrl.snapshot.summary.source_wav_dir, "raw");

    // Absolute configured directory matching exact or trailing-slash selection stays clean.
    rel_ctrl.source_wav_dir_input = abs_wav_dir.to_string_lossy().into_owned();
    rel_ctrl.apply_metadata();
    rel_ctrl.save_project();
    assert!(!rel_ctrl.has_unsaved_changes);

    *dialogs.source_wav_folder_result.borrow_mut() =
        FolderDialogResult::Selected(format!("{}/", abs_wav_dir.display()));
    rel_ctrl.browse_source_wav_dir(&dialogs);
    assert!(!rel_ctrl.status_is_error);
    assert!(!rel_ctrl.has_unsaved_changes);
    assert_eq!(rel_ctrl.source_wav_dir_input, abs_wav_dir.to_string_lossy());
    assert_eq!(
        rel_ctrl.snapshot.summary.source_wav_dir,
        abs_wav_dir.to_string_lossy()
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_two_phase_folder_dialog_releases_refcell_borrow_while_open() {
    let root = temp_dir("two-phase-borrow");
    let wav_dir = root.join("raw_wavs");
    let export_dir = root.join("dist_out");
    fs::create_dir_all(&wav_dir).unwrap();
    fs::create_dir_all(&export_dir).unwrap();

    let ctrl = std::rc::Rc::new(RefCell::new(DesktopController::new()));

    // Phase 1 computes initial_dir without keeping RefCell borrowed across the modal dialog.
    let src_initial = ctrl.borrow().source_wav_folder_initial_dir();
    assert!(src_initial.is_some());
    {
        // Simulated re-entrant callback while dialog is active succeeds without BorrowMutError.
        let mut reentrant = ctrl.borrow_mut();
        reentrant.run_preflight();
    }
    // Prior state remains untouched until Phase 2 applies the dialog outcome.
    assert!(ctrl.borrow().source_wav_dir_input.is_empty());

    ctrl.borrow_mut()
        .apply_selected_source_wav_folder(FolderDialogResult::Selected(
            wav_dir.to_string_lossy().into_owned(),
        ));
    assert_eq!(
        ctrl.borrow().source_wav_dir_input,
        wav_dir.to_string_lossy()
    );
    assert!(ctrl.borrow().has_unsaved_changes);

    let exp_initial = ctrl.borrow().export_output_folder_initial_dir();
    assert!(exp_initial.is_some());
    assert!(ctrl.try_borrow_mut().is_ok());

    ctrl.borrow_mut()
        .apply_selected_export_output_folder(FolderDialogResult::Selected(
            export_dir.to_string_lossy().into_owned(),
        ));
    assert_eq!(
        ctrl.borrow().export_output_dir_input,
        export_dir.to_string_lossy()
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_save_as_same_and_different_paths_succeed_and_preserve_unselected() {
    let root = temp_dir("save-as-same-and-diff");
    let proj_a = root.join("alpha.studio.json");
    let proj_b = root.join("beta_new.studio.json");
    let proj_c = root.join("gamma_existing.studio.json");
    copy_minimal_fixture_project(&proj_a);
    copy_minimal_fixture_project(&proj_c);

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_a.to_string_lossy().into_owned();
    ctrl.open_project();
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert!(!ctrl.has_unsaved_changes);

    // 1. Save As to the same currently open project path.
    ctrl.project_name_input = "Updated Alpha".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);

    let dialogs = MockDialogs::new();
    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    ctrl.save_project_as_with_dialogs(&dialogs);

    assert_eq!(dialogs.save_calls.get(), 1);
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());
    assert!(
        fs::read_to_string(&proj_a)
            .unwrap()
            .contains("Updated Alpha")
    );

    // 2a. Save As to a different new path leaves proj_a intact and switches active path.
    ctrl.project_name_input = "Beta Copy".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);

    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    ctrl.save_project_as_with_dialogs(&dialogs);

    assert_eq!(dialogs.save_calls.get(), 2);
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));
    assert_eq!(ctrl.project_path_input, proj_b.to_string_lossy());
    assert!(fs::read_to_string(&proj_b).unwrap().contains("Beta Copy"));
    assert!(
        fs::read_to_string(&proj_a)
            .unwrap()
            .contains("Updated Alpha")
    );

    // 2b. Save As to a different existing file updates active path cleanly.
    ctrl.project_name_input = "Gamma Overwrite".to_string();
    ctrl.apply_metadata();
    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(proj_c.to_string_lossy().into_owned());
    ctrl.save_project_as_with_dialogs(&dialogs);

    assert_eq!(dialogs.save_calls.get(), 3);
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_c.as_path()));
    assert_eq!(ctrl.project_path_input, proj_c.to_string_lossy());
    assert!(
        fs::read_to_string(&proj_c)
            .unwrap()
            .contains("Gamma Overwrite")
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_save_as_cancel_and_failure_preserve_active_path_and_dirty_state() {
    let root = temp_dir("save-as-cancel-fail");
    let proj_a = root.join("alpha.studio.json");
    let existing_dir = root.join("not_a_file_dir");
    fs::create_dir_all(&existing_dir).unwrap();
    copy_minimal_fixture_project(&proj_a);
    let original_bytes = fs::read(&proj_a).unwrap();

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_a.to_string_lossy().into_owned();
    ctrl.open_project();
    ctrl.project_name_input = "Edited Name".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);

    let dialogs = MockDialogs::new();

    // 3. Cancellation keeps active path, project_path_input, file contents, and dirty state.
    *dialogs.save_project_result.borrow_mut() = SaveFileDialogResult::Cancelled;
    ctrl.save_project_as_with_dialogs(&dialogs);
    assert_eq!(dialogs.save_calls.get(), 1);
    assert!(!ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("Save As cancelled"));
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());
    assert_eq!(fs::read(&proj_a).unwrap(), original_bytes);

    // 4a. Native Save As dialog error reports error and preserves active path + dirty state.
    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Error("Windows Save As dialog failed: COM error".to_string());
    ctrl.save_project_as_with_dialogs(&dialogs);
    assert_eq!(dialogs.save_calls.get(), 2);
    assert!(ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("COM error"));
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());

    // 4b. Persistence failure from dialog-selected invalid destination preserves prior path & dirty state.
    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(existing_dir.to_string_lossy().into_owned());
    ctrl.save_project_as_with_dialogs(&dialogs);
    assert_eq!(dialogs.save_calls.get(), 3);
    assert!(ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());
    assert_eq!(fs::read(&proj_a).unwrap(), original_bytes);

    // 4c. Direct Save As failure after editing project_path_input restores active path & dirty state.
    ctrl.project_path_input = existing_dir.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_two_phase_save_as_releases_refcell_and_updates_only_after_persistence() {
    let root = temp_dir("two-phase-save-as");
    let proj_a = root.join("alpha.studio.json");
    let proj_b = root.join("beta.studio.json");
    copy_minimal_fixture_project(&proj_a);

    let ctrl = std::rc::Rc::new(RefCell::new(DesktopController::new()));
    {
        let mut c = ctrl.borrow_mut();
        c.project_path_input = proj_a.to_string_lossy().into_owned();
        c.open_project();
        c.project_name_input = "Two-Phase Renamed".to_string();
        c.apply_metadata();
        assert!(c.has_unsaved_changes);
    }

    // Phase 1: prepare Save As without holding RefCell across the modal dialog.
    let action = ctrl.borrow().prepare_save_project_as();
    assert_eq!(
        action,
        SaveProjectDialogAction::PromptDialog {
            initial_path: proj_a.to_string_lossy().into_owned(),
            default_project_name: "Two-Phase Renamed".to_string(),
        }
    );

    // While dialog is open: controller borrow is released and active path/dirty flag remain unchanged.
    assert!(ctrl.try_borrow_mut().is_ok());
    assert_eq!(ctrl.borrow().project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.borrow().project_path_input, proj_a.to_string_lossy());
    assert!(ctrl.borrow().has_unsaved_changes);
    {
        let mut reentrant = ctrl.borrow_mut();
        reentrant.run_preflight();
    }

    // Phase 2: apply selected destination; state updates only after persistence succeeds.
    ctrl.borrow_mut()
        .apply_save_project_as_dialog_result(SaveFileDialogResult::Selected(
            proj_b.to_string_lossy().into_owned(),
        ));
    {
        let c = ctrl.borrow();
        assert!(!c.status_is_error);
        assert!(!c.has_unsaved_changes);
        assert_eq!(c.project_file_path(), Some(proj_b.as_path()));
        assert_eq!(c.project_path_input, proj_b.to_string_lossy());
        assert!(
            fs::read_to_string(&proj_b)
                .unwrap()
                .contains("Two-Phase Renamed")
        );
    }

    // Unsaved-changes confirmation on an unsaved project also handles cancel/save cleanly.
    let proj_c = root.join("unsaved_saved.studio.json");
    let mut unsaved = DesktopController::new();
    unsaved.project_name_input = "Unsaved Guard Test".to_string();
    unsaved.apply_metadata();
    assert!(unsaved.has_unsaved_changes);
    unsaved.request_new_project();
    let dialogs = MockDialogs::new();
    assert!(!unsaved.confirm_unsaved_save_with_dialogs(&dialogs));
    assert!(!unsaved.status_is_error);
    assert!(unsaved.has_unsaved_changes);

    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(proj_c.to_string_lossy().into_owned());
    assert!(!unsaved.confirm_unsaved_save_with_dialogs(&dialogs));
    assert!(!unsaved.status_is_error);
    assert!(!unsaved.has_unsaved_changes);
    assert!(
        fs::read_to_string(&proj_c)
            .unwrap()
            .contains("Unsaved Guard Test")
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_open_project_dialogs_handle_selected_cancel_error_and_unsaved_guard() {
    let root = temp_dir("open-proj-dialogs");
    let proj_a = root.join("alpha.studio.json");
    let proj_b = root.join("beta.studio.json");
    copy_minimal_fixture_project(&proj_a);
    copy_minimal_fixture_project(&proj_b);

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_a.to_string_lossy().into_owned();
    ctrl.open_project();
    assert!(!ctrl.status_is_error);
    ctrl.project_name_input = "Unsaved Alpha".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);

    let dialogs = MockDialogs::new();

    // 1. Cancellation preserves active project, input, and dirty flag.
    *dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Cancelled;
    ctrl.browse_open_project(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 1);
    assert_eq!(
        dialogs.last_open_project_initial_path.borrow().as_deref(),
        Some(proj_a.to_string_lossy().as_ref())
    );
    assert!(!ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("Open project cancelled"));
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());

    // 2. Native dialog error reports error and preserves active project, input, and dirty flag.
    *dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Error(
        "No supported Linux native open project dialog binary was found".to_string(),
    );
    ctrl.browse_open_project(&dialogs);
    assert!(ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("open project dialog"));
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());

    // 3. Empty Selected path surfaces explicit error without clearing active path/dirty flag.
    *dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Selected("   ".to_string());
    ctrl.browse_open_project(&dialogs);
    assert!(ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("empty file path"));
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());

    // 4. Selecting another project while dirty triggers the unsaved-changes guard.
    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    ctrl.browse_open_project(&dialogs);
    assert!(!ctrl.status_is_error);
    assert!(ctrl.has_unsaved_changes);
    std::assert_matches!(
        ctrl.pending_unsaved_action,
        Some(PendingProjectAction::OpenProject(ref path)) if path == &proj_b.to_string_lossy()
    );

    // Discarding pending edits completes opening proj_b cleanly.
    assert!(!ctrl.confirm_unsaved_discard());
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));

    // 5. open_project_with_dialogs prompts when input is a directory and opens directly on file path.
    ctrl.project_path_input = root.to_string_lossy().into_owned();
    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    let calls_before = dialogs.open_calls.get();
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), calls_before + 1);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));

    ctrl.project_path_input = proj_b.to_string_lossy().into_owned();
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), calls_before + 1);
    assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_open_wav_dialogs_cover_hints_relative_paths_cancel_and_errors() {
    let root = temp_dir("open-wav-dialogs");
    let proj_dir = root.join("proj");
    let raw_dir = proj_dir.join("raw");
    let outside_dir = root.join("outside");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::create_dir_all(&outside_dir).unwrap();

    let proj_path = proj_dir.join("audio.studio.json");
    let inside_wav = raw_dir.join("ping.wav");
    let outside_wav = outside_dir.join("boom.wav");
    fs::write(&inside_wav, make_test_wav(1, 48_000, 16, 128)).unwrap();
    fs::write(&outside_wav, make_test_wav(1, 48_000, 16, 128)).unwrap();

    let dialogs = MockDialogs::new();

    // Unsaved project without source_wav_dir falls back to cwd.
    let mut unsaved = DesktopController::new();
    *dialogs.open_wav_result.borrow_mut() = OpenFileDialogResult::Cancelled;
    unsaved.browse_wav_for_sound(&dialogs);
    assert_eq!(
        *dialogs.last_open_wav_initial_dir.borrow(),
        std::env::current_dir().ok().filter(|p| p.is_dir())
    );
    assert!(!unsaved.status_is_error);
    assert!(unsaved.status_banner.contains("cancelled"));

    // Saved project with valid relative source_wav_dir initializes chooser to proj_dir/raw.
    let mut ctrl = DesktopController::new();
    ctrl.source_wav_dir_input = "raw".to_string();
    ctrl.apply_metadata();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.has_unsaved_changes);

    *dialogs.open_wav_result.borrow_mut() =
        OpenFileDialogResult::Selected(inside_wav.to_string_lossy().into_owned());
    ctrl.browse_wav_for_sound(&dialogs);
    assert_eq!(
        *dialogs.last_open_wav_initial_dir.borrow(),
        Some(raw_dir.clone())
    );
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.sound_form.source_path, "raw/ping.wav");
    assert!(!ctrl.has_unsaved_changes);

    // Outside WAV stays absolute for Assets form.
    *dialogs.open_wav_result.borrow_mut() =
        OpenFileDialogResult::Selected(outside_wav.to_string_lossy().into_owned());
    ctrl.browse_wav_for_asset(&dialogs);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.asset_form.source_path, outside_wav.to_string_lossy());
    assert!(!ctrl.has_unsaved_changes);

    // Missing source_wav_dir falls back to project_dir.
    ctrl.source_wav_dir_input = "missing_raw".to_string();
    *dialogs.open_wav_result.borrow_mut() = OpenFileDialogResult::Cancelled;
    ctrl.browse_wav_for_asset(&dialogs);
    assert_eq!(*dialogs.last_open_wav_initial_dir.borrow(), Some(proj_dir));
    assert_eq!(ctrl.asset_form.source_path, outside_wav.to_string_lossy());

    // Error preserves prior form paths and dirty flag.
    *dialogs.open_wav_result.borrow_mut() =
        OpenFileDialogResult::Error("macOS open WAV dialog failed: display error".to_string());
    ctrl.browse_wav_for_sound(&dialogs);
    assert!(ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("display error"));
    assert_eq!(ctrl.sound_form.source_path, "raw/ping.wav");
    assert!(!ctrl.has_unsaved_changes);

    *dialogs.open_wav_result.borrow_mut() = OpenFileDialogResult::Selected("   ".to_string());
    ctrl.browse_wav_for_asset(&dialogs);
    assert!(ctrl.status_is_error);
    assert!(ctrl.status_banner.contains("empty"));
    assert_eq!(ctrl.asset_form.source_path, outside_wav.to_string_lossy());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_save_as_initializes_from_active_project_when_input_cleared_and_keeps_guard_on_error()
 {
    let root = temp_dir("save-as-init-and-guard-err");
    let proj_a = root.join("alpha.studio.json");
    copy_minimal_fixture_project(&proj_a);

    let mut ctrl = DesktopController::new();
    ctrl.project_path_input = proj_a.to_string_lossy().into_owned();
    ctrl.open_project();
    ctrl.project_name_input = "Cleared Input Test".to_string();
    ctrl.apply_metadata();

    ctrl.project_path_input.clear();
    let dialogs = MockDialogs::new();
    *dialogs.save_project_result.borrow_mut() = SaveFileDialogResult::Cancelled;
    ctrl.save_project_as_with_dialogs(&dialogs);
    assert_eq!(
        dialogs.last_save_initial_path.borrow().as_deref(),
        Some(proj_a.to_string_lossy().as_ref())
    );
    assert_eq!(
        dialogs.last_save_default_name.borrow().as_deref(),
        Some("Cleared Input Test")
    );

    let mut unsaved = DesktopController::new();
    unsaved.project_name_input = "Guard Error".to_string();
    unsaved.apply_metadata();
    unsaved.request_new_project();
    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Error("Linux Save As dialog failed: missing zenity".to_string());
    assert!(!unsaved.confirm_unsaved_save_with_dialogs(&dialogs));
    assert!(unsaved.status_is_error);
    assert!(unsaved.status_banner.contains("missing zenity"));
    assert!(unsaved.has_unsaved_changes);
    assert_eq!(
        unsaved.pending_unsaved_action,
        Some(PendingProjectAction::NewProject)
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_open_project_button_reopens_dialog_repeatedly_across_all_exit_paths() {
    let root = temp_dir("open-btn-repeat");
    let sub_dir = root.join("sub");
    fs::create_dir_all(&sub_dir).unwrap();
    let proj_a = root.join("alpha.studio.json");
    let proj_b = root.join("beta.studio.json");
    let corrupt = root.join("corrupt.studio.json");
    write_named_fixture_project(&proj_a, "Alpha Project");
    write_named_fixture_project(&proj_b, "Beta Project");
    fs::write(&corrupt, "{ not valid json").unwrap();

    // 1. Selected -> Selected -> Selected re-opens the dialog every time via Open .studio.json.
    let mut ctrl = DesktopController::new();
    let dialogs = MockDialogs::new();

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 1);
    assert_eq!(
        dialogs.last_open_project_initial_path.borrow().as_deref(),
        Some("")
    );
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.project_path_input, proj_a.to_string_lossy());
    assert_eq!(ctrl.snapshot.summary.project_name, "Alpha Project");

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 2);
    assert_eq!(
        dialogs.last_open_project_initial_path.borrow().as_deref(),
        Some(proj_a.to_string_lossy().as_ref())
    );
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));
    assert_eq!(ctrl.project_path_input, proj_b.to_string_lossy());
    assert_eq!(ctrl.snapshot.summary.project_name, "Beta Project");

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 3);
    assert_eq!(
        dialogs.last_open_project_initial_path.borrow().as_deref(),
        Some(proj_b.to_string_lossy().as_ref())
    );
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.snapshot.summary.project_name, "Alpha Project");

    // Canonical/relative equivalent input matching the active file still prompts the dialog.
    ctrl.project_path_input = sub_dir
        .join("../alpha.studio.json")
        .to_string_lossy()
        .into_owned();
    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 4);
    assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));

    // 2. Cancelled -> Selected -> Cancelled -> Selected prompts cleanly every time.
    let mut cancel_ctrl = DesktopController::new();
    let cancel_dialogs = MockDialogs::new();

    *cancel_dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Cancelled;
    cancel_ctrl.open_project_with_dialogs(&cancel_dialogs);
    assert_eq!(cancel_dialogs.open_calls.get(), 1);
    assert!(!cancel_ctrl.status_is_error);
    assert!(cancel_ctrl.project_file_path().is_none());

    *cancel_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    cancel_ctrl.open_project_with_dialogs(&cancel_dialogs);
    assert_eq!(cancel_dialogs.open_calls.get(), 2);
    assert_eq!(cancel_ctrl.project_file_path(), Some(proj_a.as_path()));

    *cancel_dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Cancelled;
    cancel_ctrl.open_project_with_dialogs(&cancel_dialogs);
    assert_eq!(cancel_dialogs.open_calls.get(), 3);
    assert!(!cancel_ctrl.status_is_error);
    assert_eq!(cancel_ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(cancel_ctrl.project_path_input, proj_a.to_string_lossy());

    *cancel_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    cancel_ctrl.open_project_with_dialogs(&cancel_dialogs);
    assert_eq!(cancel_dialogs.open_calls.get(), 4);
    assert_eq!(cancel_ctrl.project_file_path(), Some(proj_b.as_path()));

    // 3. Dialog Error -> Selected -> Dialog Error -> Selected preserves state and keeps prompting.
    let mut err_ctrl = DesktopController::new();
    let err_dialogs = MockDialogs::new();

    *err_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Error("simulated dialog error 1".to_string());
    err_ctrl.open_project_with_dialogs(&err_dialogs);
    assert_eq!(err_dialogs.open_calls.get(), 1);
    assert!(err_ctrl.status_is_error);
    assert!(err_ctrl.project_file_path().is_none());
    assert!(err_ctrl.project_path_input.is_empty());

    *err_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    err_ctrl.open_project_with_dialogs(&err_dialogs);
    assert_eq!(err_dialogs.open_calls.get(), 2);
    assert!(!err_ctrl.status_is_error);
    assert_eq!(err_ctrl.project_file_path(), Some(proj_a.as_path()));

    *err_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Error("simulated dialog error 2".to_string());
    err_ctrl.open_project_with_dialogs(&err_dialogs);
    assert_eq!(err_dialogs.open_calls.get(), 3);
    assert!(err_ctrl.status_is_error);
    assert_eq!(err_ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(err_ctrl.project_path_input, proj_a.to_string_lossy());

    *err_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    err_ctrl.open_project_with_dialogs(&err_dialogs);
    assert_eq!(err_dialogs.open_calls.get(), 4);
    assert!(!err_ctrl.status_is_error);
    assert_eq!(err_ctrl.project_file_path(), Some(proj_b.as_path()));

    // 4. Selecting a corrupt file (both from fresh state and with an active project) does not
    // poison `project_path_input`, so the next Open click still prompts the dialog.
    let mut corrupt_ctrl = DesktopController::new();
    let corrupt_dialogs = MockDialogs::new();

    *corrupt_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(corrupt.to_string_lossy().into_owned());
    corrupt_ctrl.open_project_with_dialogs(&corrupt_dialogs);
    assert_eq!(corrupt_dialogs.open_calls.get(), 1);
    assert!(corrupt_ctrl.status_is_error);
    assert!(corrupt_ctrl.project_file_path().is_none());
    assert!(corrupt_ctrl.project_path_input.is_empty());

    *corrupt_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    corrupt_ctrl.open_project_with_dialogs(&corrupt_dialogs);
    assert_eq!(corrupt_dialogs.open_calls.get(), 2);
    assert!(!corrupt_ctrl.status_is_error);
    assert_eq!(corrupt_ctrl.project_file_path(), Some(proj_a.as_path()));

    *corrupt_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(corrupt.to_string_lossy().into_owned());
    corrupt_ctrl.open_project_with_dialogs(&corrupt_dialogs);
    assert_eq!(corrupt_dialogs.open_calls.get(), 3);
    assert!(corrupt_ctrl.status_is_error);
    assert_eq!(corrupt_ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(corrupt_ctrl.project_path_input, proj_a.to_string_lossy());

    *corrupt_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    corrupt_ctrl.open_project_with_dialogs(&corrupt_dialogs);
    assert_eq!(corrupt_dialogs.open_calls.get(), 4);
    assert!(!corrupt_ctrl.status_is_error);
    assert_eq!(corrupt_ctrl.project_file_path(), Some(proj_b.as_path()));

    // 5. After Save As on a new project, Open .studio.json immediately prompts the dialog.
    let saved_new = root.join("saved_new.studio.json");
    let mut saver = DesktopController::new();
    let save_open_dialogs = MockDialogs::new();
    *save_open_dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(saved_new.to_string_lossy().into_owned());
    saver.save_project_as_with_dialogs(&save_open_dialogs);
    assert!(!saver.status_is_error);
    assert_eq!(saver.project_file_path(), Some(saved_new.as_path()));
    assert_eq!(saver.project_path_input, saved_new.to_string_lossy());

    *save_open_dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    saver.open_project_with_dialogs(&save_open_dialogs);
    assert_eq!(save_open_dialogs.open_calls.get(), 1);
    assert_eq!(saver.project_file_path(), Some(proj_a.as_path()));

    // 6. Clearing project_path_input while proj_a is active initializes dialog from proj_a.
    saver.project_path_input.clear();
    *save_open_dialogs.open_project_result.borrow_mut() = OpenFileDialogResult::Cancelled;
    saver.open_project_with_dialogs(&save_open_dialogs);
    assert_eq!(save_open_dialogs.open_calls.get(), 2);
    assert_eq!(
        save_open_dialogs
            .last_open_project_initial_path
            .borrow()
            .as_deref(),
        Some(proj_a.to_string_lossy().as_ref())
    );

    saver.browse_open_project(&save_open_dialogs);
    assert_eq!(save_open_dialogs.open_calls.get(), 3);
    assert_eq!(
        save_open_dialogs
            .last_open_project_initial_path
            .borrow()
            .as_deref(),
        Some(proj_a.to_string_lossy().as_ref())
    );

    // 7. Typing a different explicit file path opens directly without prompting the dialog.
    saver.project_path_input = proj_b.to_string_lossy().into_owned();
    let calls_before_direct = save_open_dialogs.open_calls.get();
    saver.open_project_with_dialogs(&save_open_dialogs);
    assert_eq!(save_open_dialogs.open_calls.get(), calls_before_direct);
    assert!(!saver.status_is_error);
    assert_eq!(saver.project_file_path(), Some(proj_b.as_path()));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_open_project_button_repeated_dirty_unsaved_prompt_flows() {
    let root = temp_dir("open-btn-dirty");
    let proj_a = root.join("alpha.studio.json");
    let proj_b = root.join("beta.studio.json");
    let saved_new = root.join("fresh_saved.studio.json");
    let corrupt = root.join("corrupt.studio.json");
    write_named_fixture_project(&proj_a, "Alpha Project");
    write_named_fixture_project(&proj_b, "Beta Project");
    fs::write(&corrupt, "{ invalid").unwrap();

    let dialogs = MockDialogs::new();

    // 1. Dirty saved project -> Open #1 (Cancel prompt) -> Open #2 (Discard) -> Open #3 succeeds.
    let mut ctrl = DesktopController::new();
    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 1);

    ctrl.project_name_input = "Alpha Dirty Edits".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 2);
    std::assert_matches!(
        ctrl.pending_unsaved_action,
        Some(PendingProjectAction::OpenProject(ref p)) if p == &proj_b.to_string_lossy()
    );

    ctrl.confirm_unsaved_cancel();
    assert!(ctrl.pending_unsaved_action.is_none());
    assert!(ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));

    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 3);
    assert!(!ctrl.confirm_unsaved_discard());
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 4);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));

    // 2. Dirty saved project -> Open #1 (Save prompt) -> Open #2 succeeds and edits persisted.
    ctrl.project_name_input = "Alpha Persisted Edits".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.has_unsaved_changes);

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 5);
    assert!(!ctrl.confirm_unsaved_save());
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));
    assert!(
        fs::read_to_string(&proj_a)
            .unwrap()
            .contains("Alpha Persisted Edits")
    );

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    ctrl.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 6);
    assert_eq!(ctrl.project_file_path(), Some(proj_a.as_path()));
    assert_eq!(ctrl.snapshot.summary.project_name, "Alpha Persisted Edits");

    // 3. Dirty unsaved fresh project -> Open #1 -> Save via Save dialog -> Open #2 succeeds.
    let mut unsaved = DesktopController::new();
    unsaved.project_name_input = "Fresh Unsaved".to_string();
    unsaved.apply_metadata();
    assert!(unsaved.has_unsaved_changes);

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    unsaved.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 7);
    std::assert_matches!(
        unsaved.pending_unsaved_action,
        Some(PendingProjectAction::OpenProject(_))
    );

    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(saved_new.to_string_lossy().into_owned());
    assert!(!unsaved.confirm_unsaved_save_with_dialogs(&dialogs));
    assert!(!unsaved.status_is_error);
    assert!(!unsaved.has_unsaved_changes);
    assert!(saved_new.is_file());
    assert_eq!(unsaved.project_file_path(), Some(proj_a.as_path()));

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    unsaved.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 8);
    assert_eq!(unsaved.project_file_path(), Some(proj_b.as_path()));

    // 4. Dirty project -> Open #1 (corrupt file) -> Discard -> open fails cleanly, input stays
    // on proj_b, and Open #2 prompts dialog and opens proj_a cleanly.
    unsaved.project_name_input = "Will Discard To Corrupt".to_string();
    unsaved.apply_metadata();
    assert!(unsaved.has_unsaved_changes);

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(corrupt.to_string_lossy().into_owned());
    unsaved.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 9);
    assert!(!unsaved.confirm_unsaved_discard());
    assert!(unsaved.status_is_error);
    assert!(unsaved.pending_unsaved_action.is_none());
    assert_eq!(unsaved.project_file_path(), Some(proj_b.as_path()));
    assert_eq!(unsaved.project_path_input, proj_b.to_string_lossy());

    *dialogs.open_project_result.borrow_mut() =
        OpenFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    unsaved.open_project_with_dialogs(&dialogs);
    assert_eq!(dialogs.open_calls.get(), 10);
    assert!(!unsaved.status_is_error);
    assert_eq!(unsaved.project_file_path(), Some(proj_a.as_path()));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_sibling_dialogs_support_repeated_invocations() {
    let root = temp_dir("sibling-repeat");
    let proj_dir = root.join("proj");
    let raw_dir = proj_dir.join("raw");
    let alt_raw_dir = root.join("alt_raw");
    let out_dir_a = root.join("out_a");
    let out_dir_b = root.join("out_b");
    fs::create_dir_all(&raw_dir).unwrap();
    fs::create_dir_all(&alt_raw_dir).unwrap();
    fs::create_dir_all(&out_dir_a).unwrap();
    fs::create_dir_all(&out_dir_b).unwrap();

    let wav_a = raw_dir.join("ping.wav");
    let wav_b = raw_dir.join("pong.wav");
    fs::write(&wav_a, make_test_wav(1, 48_000, 16, 128)).unwrap();
    fs::write(&wav_b, make_test_wav(1, 48_000, 16, 128)).unwrap();

    let proj_a = proj_dir.join("a.studio.json");
    let proj_b = proj_dir.join("b.studio.json");

    let mut ctrl = DesktopController::new();
    let dialogs = MockDialogs::new();

    // Save As repeated across Selected -> Cancelled -> Error -> Selected.
    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(proj_a.to_string_lossy().into_owned());
    ctrl.save_project_as_with_dialogs(&dialogs);
    assert_eq!(dialogs.save_calls.get(), 1);
    assert!(!ctrl.status_is_error);

    *dialogs.save_project_result.borrow_mut() = SaveFileDialogResult::Cancelled;
    ctrl.save_project_as_with_dialogs(&dialogs);
    assert_eq!(dialogs.save_calls.get(), 2);
    assert!(!ctrl.status_is_error);

    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Error("save dialog error".to_string());
    ctrl.save_project_as_with_dialogs(&dialogs);
    assert_eq!(dialogs.save_calls.get(), 3);
    assert!(ctrl.status_is_error);

    *dialogs.save_project_result.borrow_mut() =
        SaveFileDialogResult::Selected(proj_b.to_string_lossy().into_owned());
    ctrl.save_project_as_with_dialogs(&dialogs);
    assert_eq!(dialogs.save_calls.get(), 4);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.project_file_path(), Some(proj_b.as_path()));

    // Open WAV (Sound & Asset) repeated across Selected -> Cancelled -> Error -> Selected.
    *dialogs.open_wav_result.borrow_mut() =
        OpenFileDialogResult::Selected(wav_a.to_string_lossy().into_owned());
    ctrl.browse_wav_for_sound(&dialogs);
    assert_eq!(dialogs.open_wav_calls.get(), 1);
    assert_eq!(ctrl.sound_form.source_path, "raw/ping.wav");

    *dialogs.open_wav_result.borrow_mut() = OpenFileDialogResult::Cancelled;
    ctrl.browse_wav_for_sound(&dialogs);
    assert_eq!(dialogs.open_wav_calls.get(), 2);
    assert_eq!(ctrl.sound_form.source_path, "raw/ping.wav");

    *dialogs.open_wav_result.borrow_mut() =
        OpenFileDialogResult::Error("wav dialog error".to_string());
    ctrl.browse_wav_for_asset(&dialogs);
    assert_eq!(dialogs.open_wav_calls.get(), 3);
    assert!(ctrl.status_is_error);

    *dialogs.open_wav_result.borrow_mut() =
        OpenFileDialogResult::Selected(wav_b.to_string_lossy().into_owned());
    ctrl.browse_wav_for_asset(&dialogs);
    assert_eq!(dialogs.open_wav_calls.get(), 4);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.asset_form.source_path, "raw/pong.wav");

    // Folder pickers (source WAV dir & export output dir) repeated across Selected -> Cancelled -> Error -> Selected.
    *dialogs.source_wav_folder_result.borrow_mut() =
        FolderDialogResult::Selected(raw_dir.to_string_lossy().into_owned());
    ctrl.browse_source_wav_dir(&dialogs);
    assert_eq!(dialogs.source_wav_folder_calls.get(), 1);
    assert!(!ctrl.status_is_error);

    *dialogs.source_wav_folder_result.borrow_mut() = FolderDialogResult::Cancelled;
    ctrl.browse_source_wav_dir(&dialogs);
    assert_eq!(dialogs.source_wav_folder_calls.get(), 2);

    *dialogs.source_wav_folder_result.borrow_mut() =
        FolderDialogResult::Error("source folder dialog error".to_string());
    ctrl.browse_source_wav_dir(&dialogs);
    assert_eq!(dialogs.source_wav_folder_calls.get(), 3);
    assert!(ctrl.status_is_error);

    *dialogs.source_wav_folder_result.borrow_mut() =
        FolderDialogResult::Selected(alt_raw_dir.to_string_lossy().into_owned());
    ctrl.browse_source_wav_dir(&dialogs);
    assert_eq!(dialogs.source_wav_folder_calls.get(), 4);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.source_wav_dir_input, alt_raw_dir.to_string_lossy());

    *dialogs.folder_result.borrow_mut() =
        FolderDialogResult::Selected(out_dir_a.to_string_lossy().into_owned());
    ctrl.browse_export_output_dir(&dialogs);
    assert_eq!(dialogs.folder_calls.get(), 1);
    assert!(!ctrl.status_is_error);

    *dialogs.folder_result.borrow_mut() = FolderDialogResult::Cancelled;
    ctrl.browse_export_output_dir(&dialogs);
    assert_eq!(dialogs.folder_calls.get(), 2);

    *dialogs.folder_result.borrow_mut() =
        FolderDialogResult::Error("export folder dialog error".to_string());
    ctrl.browse_export_output_dir(&dialogs);
    assert_eq!(dialogs.folder_calls.get(), 3);
    assert!(ctrl.status_is_error);

    *dialogs.folder_result.borrow_mut() =
        FolderDialogResult::Selected(out_dir_b.to_string_lossy().into_owned());
    ctrl.browse_export_output_dir(&dialogs);
    assert_eq!(dialogs.folder_calls.get(), 4);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.export_output_dir_input, out_dir_b.to_string_lossy());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_registry_augmentation_toggle_round_trip_notes_and_export() {
    let root = temp_dir("registry-augmentation");
    let wav_path = root.join("raw/ping.wav");
    fs::create_dir_all(wav_path.parent().unwrap()).unwrap();
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 48_000)).unwrap();

    let proj_path = root.join("reg_aug.studio.json");
    let out_combined = root.join("out_combined");
    let out_split = root.join("out_split");
    let out_ts = root.join("out_ts");
    let out_ts_default = root.join("out_ts_default");

    let mut ctrl = DesktopController::new();
    assert!(!ctrl.emit_registry_augmentation);
    assert!(!ctrl.snapshot.summary.emit_registry_augmentation);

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

    ctrl.snapshot_form = SnapshotFormState {
        id: "quiet".to_string(),
        bus_id: "master".to_string(),
        gain: "0.5".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();

    ctrl.event_form = EventFormState {
        id: "play_ping".to_string(),
        target: "ping".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();

    ctrl.save_project();
    assert!(!ctrl.has_unsaved_changes);

    // Toggle opt-in augmentation on -> marks dirty, updates summary, persists in .studio.json.
    ctrl.emit_registry_augmentation = true;
    ctrl.packaging_mode_index = 2;
    ctrl.apply_export_settings();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(ctrl.has_unsaved_changes);
    assert!(ctrl.snapshot.summary.emit_registry_augmentation);

    ctrl.save_project();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(!ctrl.has_unsaved_changes);

    let saved_raw = fs::read_to_string(&proj_path).unwrap();
    assert!(saved_raw.contains("\"emit_registry_augmentation\": true"));

    // Reopen in fresh controller -> restores emit_registry_augmentation = true.
    let mut reopened = DesktopController::new();
    reopened.project_path_input = proj_path.to_string_lossy().into_owned();
    reopened.open_project();
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    assert!(reopened.emit_registry_augmentation);
    assert!(reopened.snapshot.summary.emit_registry_augmentation);

    // Plan & export Combined JSON and Split JSON -> outputs unchanged, preview notes warn TS Barrel only.
    for (mode_idx, out_dir, label) in [
        (0, &out_combined, "Combined JSON"),
        (1, &out_split, "Split JSON"),
    ] {
        reopened.packaging_mode_index = mode_idx;
        reopened.export_output_dir_input = out_dir.to_string_lossy().into_owned();
        reopened.plan_export();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        assert!(
            reopened.export_preview_lines.iter().any(|line| {
                line.starts_with("[NOTE]")
                    && line.contains(label)
                    && line.contains("ES / TypeScript Barrel")
                    && line.contains("@scene-grid/engine")
            }),
            "expected TS Barrel-only note for {label}, got {:?}",
            reopened.export_preview_lines
        );
        reopened.export_package();
        assert!(!reopened.status_is_error, "{}", reopened.status_banner);
        assert!(!out_dir.join("index.ts").exists());
    }

    // Plan & export TS Barrel -> preview note mentions SceneGridRegistry + @scene-grid/engine and index.ts matches Section 10.5.
    reopened.packaging_mode_index = 2;
    reopened.export_output_dir_input = out_ts.to_string_lossy().into_owned();
    reopened.plan_export();
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    assert!(
        reopened.export_preview_lines.iter().any(|line| {
            line.starts_with("[NOTE]")
                && line.contains("SceneGridRegistry")
                && line.contains("@scene-grid/engine")
        }),
        "expected SceneGridRegistry note for TS Barrel, got {:?}",
        reopened.export_preview_lines
    );

    reopened.export_package();
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    let index_ts = fs::read_to_string(out_ts.join("index.ts")).unwrap();
    assert!(index_ts.contains("import type {} from '@scene-grid/engine';"));
    assert!(index_ts.contains("declare module '@scene-grid/engine'"));
    assert!(index_ts.contains("SoundIds: keyof typeof SoundMap;"));
    assert!(index_ts.contains("EventIds: keyof typeof Events;"));
    assert!(index_ts.contains("BankIds: keyof typeof BankManifest;"));
    assert!(index_ts.contains("SnapshotIds: keyof typeof Snapshots;"));
    assert!(!index_ts.contains("BusIds"));
    assert!(!index_ts.contains("GameParamIds"));

    // Toggle back off -> save omits field, TS Barrel reverts to standalone index.ts without notes.
    reopened.emit_registry_augmentation = false;
    reopened.export_output_dir_input = out_ts_default.to_string_lossy().into_owned();
    reopened.plan_export();
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    assert!(
        !reopened
            .export_preview_lines
            .iter()
            .any(|line| line.contains("SceneGridRegistry"))
    );
    reopened.export_package();
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    let default_index_ts = fs::read_to_string(out_ts_default.join("index.ts")).unwrap();
    assert!(!default_index_ts.contains("@scene-grid/engine"));
    assert!(!default_index_ts.contains("declare module"));

    reopened.save_project();
    assert!(!reopened.status_is_error, "{}", reopened.status_banner);
    let reverted_raw = fs::read_to_string(&proj_path).unwrap();
    assert!(!reverted_raw.contains("emit_registry_augmentation"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_entity_list_filtering_is_case_insensitive_view_only_and_id_safe() {
    let root = temp_dir("entity-filtering");
    let wav_ping = root.join("raw/ping_sfx.wav");
    let wav_boom = root.join("raw/boom_amb.wav");
    fs::create_dir_all(wav_ping.parent().unwrap()).unwrap();
    fs::write(&wav_ping, make_test_wav(1, 48_000, 16, 4_800)).unwrap();
    fs::write(&wav_boom, make_test_wav(1, 48_000, 16, 4_800)).unwrap();
    let proj_path = root.join("filter.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        sidechain_enabled: true,
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bus_form = BusFormState {
        id: "reverb_bus".to_string(),
        gain: "0.7".to_string(),
        send_target: "master".to_string(),
        send_gain: "0.4".to_string(),
        filter_type_index: 1, // lowpass
        filter_frequency: "900".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();

    ctrl.sound_form = SoundFormState {
        id: "alpha_ping".to_string(),
        bus_id: "master".to_string(),
        source_path: wav_ping.to_string_lossy().into_owned(),
        bank_id: "ui_bank".to_string(),
        ducking_enabled: true,
        ducking_targets: "reverb_bus".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();
    ctrl.sound_form = SoundFormState {
        id: "zeta_boom".to_string(),
        bus_id: "reverb_bus".to_string(),
        source_path: wav_boom.to_string_lossy().into_owned(),
        bank_id: "combat_bank".to_string(),
        tail: "alpha_ping".to_string(),
        ..SoundFormState::default()
    };
    ctrl.save_sound();

    ctrl.snapshot_form = SnapshotFormState {
        id: "calm_mix".to_string(),
        bus_id: "master".to_string(),
        gain: "0.9".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();
    ctrl.snapshot_form = SnapshotFormState {
        id: "underwater_mix".to_string(),
        bus_id: "reverb_bus".to_string(),
        gain: "0.5".to_string(),
        filter_type_index: 2, // lowpass
        filter_frequency: "600".to_string(),
        ..SnapshotFormState::default()
    };
    ctrl.save_snapshot_bus_override();

    ctrl.event_form = EventFormState {
        id: "evt_one".to_string(),
        action_index: EVENT_ACTION_PLAY_INDEX,
        target: "alpha_ping".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();
    ctrl.event_form = EventFormState {
        id: "evt_two".to_string(),
        action_index: EVENT_ACTION_STOP_INDEX,
        target: "zeta_boom".to_string(),
        ..EventFormState::default()
    };
    ctrl.save_event_action();

    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.has_unsaved_changes);

    let rev_saved = ctrl.history_state().current_revision;

    // Case-insensitive filtering across all 6 tabs leaves history & dirty state untouched.
    ctrl.set_bus_filter("LOWPASS");
    assert_eq!(ctrl.filtered_buses().len(), 1);
    assert_eq!(ctrl.filtered_buses()[0].id, "reverb_bus");

    ctrl.set_sound_filter("DUCKING");
    assert_eq!(ctrl.filtered_sounds().len(), 1);
    assert_eq!(ctrl.filtered_sounds()[0].id, "alpha_ping");

    ctrl.set_bank_filter("ZETA_BOOM");
    assert_eq!(ctrl.filtered_banks().len(), 1);
    assert_eq!(ctrl.filtered_banks()[0].id, "combat_bank");

    ctrl.set_snapshot_filter("REVERB_BUS");
    assert_eq!(ctrl.filtered_snapshots().len(), 1);
    assert_eq!(ctrl.filtered_snapshots()[0].id, "underwater_mix");

    ctrl.set_event_filter("STOP(ZETA_BOOM)");
    assert_eq!(ctrl.filtered_events().len(), 1);
    assert_eq!(ctrl.filtered_events()[0].id, "evt_two");

    ctrl.set_asset_filter("BOOM_AMB");
    assert_eq!(ctrl.filtered_assets().len(), 1);
    assert_eq!(ctrl.filtered_assets()[0].stem, "zeta_boom");

    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().current_revision, rev_saved);

    // Selecting and removing by ID while filtered operates on the exact entity (never index 0).
    let filtered_sound_id = ctrl.filtered_sounds()[0].id.clone();
    ctrl.select_sound(&filtered_sound_id);
    assert_eq!(ctrl.sound_form.id, "alpha_ping");

    let filtered_event_id = ctrl.filtered_events()[0].id.clone();
    ctrl.remove_event(&filtered_event_id);
    assert!(!ctrl.status_is_error);
    assert_eq!(ctrl.snapshot.events.len(), 1);
    assert_eq!(ctrl.snapshot.events[0].id, "evt_one");
    assert!(ctrl.filtered_events().is_empty());

    ctrl.clear_event_filter();
    assert_eq!(ctrl.filtered_events().len(), 1);

    // open_project resets all 6 filters cleanly.
    ctrl.undo(); // revert remove_event back to clean saved state
    assert!(!ctrl.has_unsaved_changes);
    ctrl.open_project();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(ctrl.bus_filter.is_empty());
    assert!(ctrl.sound_filter.is_empty());
    assert!(ctrl.bank_filter.is_empty());
    assert!(ctrl.snapshot_filter.is_empty());
    assert!(ctrl.event_filter.is_empty());
    assert!(ctrl.asset_filter.is_empty());

    // new_project also resets all 6 filters cleanly.
    ctrl.set_bus_filter("x");
    ctrl.set_sound_filter("x");
    ctrl.set_bank_filter("x");
    ctrl.set_snapshot_filter("x");
    ctrl.set_event_filter("x");
    ctrl.set_asset_filter("x");
    ctrl.new_project();
    assert!(ctrl.bus_filter.is_empty());
    assert!(ctrl.sound_filter.is_empty());
    assert!(ctrl.bank_filter.is_empty());
    assert!(ctrl.snapshot_filter.is_empty());
    assert!(ctrl.event_filter.is_empty());
    assert!(ctrl.asset_filter.is_empty());
    assert!(ctrl.explorer_filter.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn batch_wav_stem_derivation_sanitizes_and_rejects_invalid_inputs() {
    assert_eq!(
        derive_wav_batch_stem("C:\\raw\\Kick Drum (v2).WAV").unwrap(),
        "kick_drum_v2"
    );
    assert_eq!(
        derive_wav_batch_stem("/tmp/audio/laser-01.my.take.wav").unwrap(),
        "laser-01_my_take"
    );
    assert!(derive_wav_batch_stem("").is_err());
    assert!(derive_wav_batch_stem("C:\\raw\\notes.ogg").is_err());
    assert!(derive_wav_batch_stem("/tmp/raw/...wav").is_err());
}

#[test]
fn reload_project_from_disk_handles_unsaved_guard_clean_reload_and_unopened_project() {
    let root = temp_dir("reload-disk");
    let proj_path = root.join("live_mcp.studio.json");

    // Refuses cleanly when no project file path is open.
    let mut unsaved_ctrl = DesktopController::new();
    assert!(!unsaved_ctrl.request_reload_project());
    assert!(unsaved_ctrl.status_is_error);
    assert!(unsaved_ctrl.status_banner.contains("no project file"));

    // Save an initial project to disk.
    let mut ctrl = DesktopController::new();
    ctrl.project_name_input = "Initial Name".to_string();
    ctrl.apply_metadata();
    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.save_project_as();
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);

    // Simulate external studio-mcp write on disk.
    let mut disk_core = StudioCore::new();
    disk_core.open_project_file(&proj_path).unwrap();
    disk_core
        .upsert_bus_from_input(BusUpsertInput {
            id: "ambience".to_string(),
            gain: 0.65,
            send_target: None,
            send_gain: None,
            filter: None,
            sidechain: None,
        })
        .unwrap();
    disk_core.save_active_project().unwrap();

    // Clean reload picks up disk edits immediately.
    assert!(ctrl.request_reload_project());
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert!(
        ctrl.status_banner
            .contains("Reloaded 'live_mcp.studio.json'")
    );
    assert!(ctrl.snapshot.buses.iter().any(|b| b.id == "ambience"));

    // Dirty reload triggers unsaved guard; Cancel preserves in-memory edits.
    ctrl.bus_form = BusFormState {
        id: "ui_temp".to_string(),
        gain: "0.9".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert!(ctrl.has_unsaved_changes);
    assert!(!ctrl.request_reload_project());
    assert_eq!(
        ctrl.pending_unsaved_action,
        Some(PendingProjectAction::ReloadProject)
    );
    assert!(
        ctrl.unsaved_prompt_message()
            .contains("reloading from disk")
    );

    ctrl.confirm_unsaved_cancel();
    assert_eq!(ctrl.pending_unsaved_action, None);
    assert!(ctrl.has_unsaved_changes);
    assert!(ctrl.snapshot.buses.iter().any(|b| b.id == "ui_temp"));

    // External disk edit while still dirty -> Discard loads disk state cleanly.
    disk_core
        .upsert_bus_from_input(BusUpsertInput {
            id: "dialogue".to_string(),
            gain: 1.0,
            send_target: None,
            send_gain: None,
            filter: None,
            sidechain: None,
        })
        .unwrap();
    disk_core.save_active_project().unwrap();

    assert!(!ctrl.request_reload_project());
    assert!(!ctrl.confirm_unsaved_discard());
    assert!(!ctrl.has_unsaved_changes);
    assert!(!ctrl.snapshot.buses.iter().any(|b| b.id == "ui_temp"));
    assert!(ctrl.snapshot.buses.iter().any(|b| b.id == "dialogue"));

    // Dirty -> Save writes local edits and reloads cleanly.
    ctrl.bus_form = BusFormState {
        id: "music".to_string(),
        gain: "0.75".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    assert!(ctrl.has_unsaved_changes);
    assert!(!ctrl.request_reload_project());
    assert!(!ctrl.confirm_unsaved_save());
    assert!(!ctrl.status_is_error);
    assert!(!ctrl.has_unsaved_changes);
    assert!(ctrl.snapshot.buses.iter().any(|b| b.id == "music"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn mcp_config_snippet_and_navigation_shortcuts_behave_cleanly() {
    assert_eq!(
        format_mcp_config_snippet("studio-mcp", None),
        concat!(
            "{\n",
            "  \"mcpServers\": {\n",
            "    \"scenegrid-studio\": {\n",
            "      \"command\": \"studio-mcp\",\n",
            "      \"args\": [\"--workspace\", \"<project-dir>\"]\n",
            "    }\n",
            "  }\n",
            "}"
        )
    );

    let unsaved = DesktopController::new();
    let (expected_cmd, expected_resolved) =
        resolve_mcp_command_from_exe(std::env::current_exe().ok().as_deref());
    let expected_snippet = format_mcp_config_snippet(&expected_cmd, None);
    assert_eq!(
        unsaved.mcp_config_state(),
        (expected_snippet.clone(), expected_resolved)
    );
    assert_eq!(unsaved.mcp_config_snippet(), expected_snippet);
    assert_eq!(unsaved.mcp_binary_resolved(), expected_resolved);

    let win_snippet = format_mcp_config_snippet(
        r#"C:\Audio Tools\My "Studio"\studio-mcp.exe"#,
        Some(Path::new(r#"C:\Audio\My "Game" Project"#)),
    );
    assert_eq!(
        win_snippet,
        concat!(
            "{\n",
            "  \"mcpServers\": {\n",
            "    \"scenegrid-studio\": {\n",
            "      \"command\": \"C:\\\\Audio Tools\\\\My \\\"Studio\\\"\\\\studio-mcp.exe\",\n",
            "      \"args\": [\"--workspace\", \"C:\\\\Audio\\\\My \\\"Game\\\" Project\"]\n",
            "    }\n",
            "  }\n",
            "}"
        )
    );
    assert_eq!(
        format_mcp_config_snippet(
            "studio-mcp",
            Some(Path::new(r#"C:\Audio\My "Game" Project"#))
        ),
        concat!(
            "{\n",
            "  \"mcpServers\": {\n",
            "    \"scenegrid-studio\": {\n",
            "      \"command\": \"studio-mcp\",\n",
            "      \"args\": [\"--workspace\", \"C:\\\\Audio\\\\My \\\"Game\\\" Project\"]\n",
            "    }\n",
            "  }\n",
            "}"
        )
    );
    assert_eq!(json_escape_string("a\tb\nc\u{0007}"), "a\\tb\\nc\\u0007");

    let mut ctrl = DesktopController::new();
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);

    // Toggle Console <-> Inspector while on TAB_BUSES.
    ctrl.toggle_mixer_subview();
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_INSPECTOR);

    ctrl.toggle_mixer_subview();
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);

    // From another tab, Ctrl+M switches to TAB_BUSES Console; Ctrl+1..7 switches valid tabs only.
    ctrl.select_tab(TAB_EVENTS);
    assert_eq!(ctrl.active_tab, TAB_EVENTS);
    ctrl.select_tab(99);
    assert_eq!(ctrl.active_tab, TAB_EVENTS);

    ctrl.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
    ctrl.toggle_mixer_subview();
    assert_eq!(ctrl.active_tab, TAB_BUSES);
    assert_eq!(ctrl.mixer_subview_mode, MIXER_SUBVIEW_CONSOLE);
}

#[test]
fn resolve_mcp_command_from_exe_handles_sibling_binary_fallback_and_verbatim_prefix() {
    let root = temp_dir("mcp-resolver");
    let fake_exe = root.join(if cfg!(windows) {
        "scenegrid-studio.exe"
    } else {
        "scenegrid-studio"
    });
    let sibling = root.join(MCP_BINARY_NAME);

    // Fallback when current_exe is missing, has no parent, or sibling binary does not exist.
    assert_eq!(
        resolve_mcp_command_from_exe(None),
        ("studio-mcp".to_string(), false)
    );
    assert_eq!(
        resolve_mcp_command_from_exe(Some(Path::new("scenegrid-studio"))),
        ("studio-mcp".to_string(), false)
    );
    assert_eq!(
        resolve_mcp_command_from_exe(Some(&fake_exe)),
        ("studio-mcp".to_string(), false)
    );

    // A directory matching the binary name must not be treated as a binary file.
    fs::create_dir_all(&sibling).unwrap();
    assert_eq!(
        resolve_mcp_command_from_exe(Some(&fake_exe)),
        ("studio-mcp".to_string(), false)
    );
    fs::remove_dir(&sibling).unwrap();

    // When the sibling binary file exists, resolve its full path without Windows verbatim prefix.
    fs::write(&sibling, b"").unwrap();
    let (resolved_cmd, resolved) = resolve_mcp_command_from_exe(Some(&fake_exe));
    assert!(resolved);
    assert!(!resolved_cmd.starts_with(r"\\?\"));
    let expected_path = strip_windows_verbatim_prefix(&sibling.to_string_lossy());
    assert_eq!(resolved_cmd, expected_path);

    let snippet = format_mcp_config_snippet(&resolved_cmd, Some(&root));
    let expected_escaped_cmd = json_escape_string(&resolved_cmd);
    let expected_escaped_ws = json_escape_string(&root.to_string_lossy());
    assert!(snippet.contains(&format!("\"command\": \"{expected_escaped_cmd}\"")));
    assert!(snippet.contains(&format!(
        "\"args\": [\"--workspace\", \"{expected_escaped_ws}\"]"
    )));

    assert_eq!(
        strip_windows_verbatim_prefix(r"\\?\C:\target\debug\studio-mcp.exe"),
        r"C:\target\debug\studio-mcp.exe"
    );
    assert_eq!(
        strip_windows_verbatim_prefix(r"\\?\UNC\server\share\studio-mcp.exe"),
        r"\\server\share\studio-mcp.exe"
    );
    assert_eq!(
        strip_windows_verbatim_prefix("/usr/local/bin/studio-mcp"),
        "/usr/local/bin/studio-mcp"
    );

    #[cfg(windows)]
    {
        let canonical_root = fs::canonicalize(&root).unwrap();
        let verbatim_exe = canonical_root.join("scenegrid-studio.exe");
        let (win_cmd, win_resolved) = resolve_mcp_command_from_exe(Some(&verbatim_exe));
        assert!(win_resolved);
        assert!(!win_cmd.starts_with(r"\\?\"));
        assert!(win_cmd.ends_with("studio-mcp.exe"));
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_rejects_malformed_composite_numeric_inputs_without_mutating() {
    let mut ctrl = DesktopController::new();
    ctrl.core
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "leaf_one".to_string(),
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
    ctrl.refresh_snapshot("Seeded leaf.", false);
    let rev_before = ctrl.history_state().current_revision;
    let sounds_before = ctrl.snapshot.sounds.clone();

    // Malformed source weight strings & non-positive weights
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_CONTAINER_INDEX);
    ctrl.sound_form.id = "bad_container".to_string();
    for bad_weight in ["abc", "NaN", "0", "-1.5"] {
        ctrl.pick_container_source_id("leaf_one");
        ctrl.sound_form.container_source_weight_draft = bad_weight.to_string();
        ctrl.commit_container_source();
        assert!(ctrl.status_is_error, "expected weight '{bad_weight}' error");
        assert!(ctrl.sound_form.container_sources.is_empty());
    }

    // Valid source added, now test malformed volume/pitch ranges and ducking intensity on save_sound
    ctrl.sound_form.container_source_weight_draft.clear();
    ctrl.commit_container_source();
    assert_eq!(ctrl.sound_form.container_sources.len(), 1);

    // Half-filled volume range
    ctrl.sound_form.container_volume_min = "0.5".to_string();
    ctrl.sound_form.container_volume_max.clear();
    ctrl.save_sound();
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.history_state().current_revision, rev_before);

    // Malformed pitch range
    ctrl.sound_form.container_volume_min.clear();
    ctrl.sound_form.container_pitch_min = "bad".to_string();
    ctrl.sound_form.container_pitch_max = "1.2".to_string();
    ctrl.save_sound();
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.history_state().current_revision, rev_before);

    // Malformed ducking intensity
    ctrl.sound_form.container_pitch_min.clear();
    ctrl.sound_form.container_pitch_max.clear();
    ctrl.sound_form.ducking_enabled = true;
    ctrl.sound_form.ducking_intensity = "not_a_float".to_string();
    ctrl.save_sound();
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.history_state().current_revision, rev_before);

    // Malformed Layered delay / volume / rate inputs
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_LAYERED_INDEX);
    ctrl.sound_form.id = "bad_layered".to_string();
    ctrl.pick_layered_layer_src("leaf_one");

    ctrl.sound_form.layered_delay_draft = "nope".to_string();
    ctrl.commit_layered_layer();
    assert!(ctrl.status_is_error);
    assert!(ctrl.sound_form.layered_layers.is_empty());

    ctrl.sound_form.layered_delay_draft = "0".to_string();
    ctrl.sound_form.layered_volume_draft = "inf".to_string();
    ctrl.commit_layered_layer();
    assert!(ctrl.status_is_error);
    assert!(ctrl.sound_form.layered_layers.is_empty());

    ctrl.sound_form.layered_volume_draft = "1.0".to_string();
    ctrl.sound_form.layered_rate_draft = "fast".to_string();
    ctrl.commit_layered_layer();
    assert!(ctrl.status_is_error);
    assert!(ctrl.sound_form.layered_layers.is_empty());

    ctrl.sound_form.layered_rate_draft = "1.0".to_string();
    ctrl.sound_form.ducking_enabled = true;
    ctrl.sound_form.ducking_intensity = "bad_duck".to_string();
    ctrl.save_sound();
    assert!(ctrl.status_is_error);
    assert_eq!(ctrl.history_state().current_revision, rev_before);
    assert_eq!(ctrl.snapshot.sounds, sounds_before);
}
