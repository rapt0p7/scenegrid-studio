use super::helpers::*;
use super::*;
use std::fs;

#[test]
fn desktop_controller_losslessly_preserves_smart_loop_scatterer_sync_and_sequencer() {
    use studio_core::operations::{
        ConditionOperator, EventActionCondition, QuantizeType, ScattererSoundUpsertInput,
        ScattererSyncConfig, SequencerConfig, SequencerPpqn, SmartLoopMagnetInput,
        SmartLoopRegionInput, SmartLoopSoundInput,
    };

    let root = temp_dir("m8-1a-preserve");
    let wav_dir = root.join("wav");
    fs::create_dir_all(&wav_dir).unwrap();
    fs::write(
        wav_dir.join("loop_bed.wav"),
        make_test_wav(2, 44_100, 16, 44_100),
    )
    .unwrap();
    fs::write(
        wav_dir.join("chirp.wav"),
        make_test_wav(1, 44_100, 16, 4_410),
    )
    .unwrap();
    let proj_path = root.join("preserve.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.project_name_input = "M8.1a Preserve".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

    ctrl.core
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "intensity".to_string(),
            default_value: Some(0.0),
            attack: None,
            release: None,
        })
        .unwrap();
    ctrl.core
        .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "loop_bed".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("loop_bed".to_string()),
            source_path: Some("wav/loop_bed.wav".to_string()),
            bank_id: Some("core".to_string()),
            manifest_priority_high: true,
            chunk_is_looping: true,
            regions: BTreeMap::from([
                (
                    "a".to_string(),
                    SmartLoopRegionInput::new(0.0, 22_050.0, 0.0, 0.0),
                ),
                (
                    "b".to_string(),
                    SmartLoopRegionInput::new(22_050.0, 44_100.0, 10.0, 20.0),
                ),
            ]),
            bpm: Some(120.0),
            beats_per_bar: Some(4.0),
            crossfade: Some(100.0),
            magnets: vec![SmartLoopMagnetInput {
                region: "a".to_string(),
                target_region: "b".to_string(),
                condition: EventActionCondition::new(
                    "intensity",
                    ConditionOperator::Gte,
                    0.5,
                    None,
                ),
                quantize: QuantizeType::NextBar,
                transition_region_name: None,
                crossfade_duration: None,
                tail_duration: None,
                offset_mode: None,
            }],
        })
        .unwrap();
    ctrl.core
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "chirp".to_string(),
            bus_id: "master".to_string(),
            asset_stem: None,
            source_path: Some("wav/chirp.wav".to_string()),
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
        .upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
            id: "birds_sct".to_string(),
            sources: vec![ContainerSourceItem::SoundId("chirp".to_string())],
            spawn_rate: [100.0, 400.0],
            scatter_distance: None,
            max_polyphony: Some(2),
            sync: Some(ScattererSyncConfig {
                quantize: QuantizeType::NextBeat,
                reference_track_id: "loop_bed".to_string(),
            }),
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            ducking: None,
            tail: None,
        })
        .unwrap();
    ctrl.core
        .set_sequencer_config(SequencerConfig::new(SequencerPpqn::Ppqn480))
        .unwrap();
    ctrl.refresh_snapshot("Seeded M8.1a state.", false);

    let initial_smart_loop = ctrl.core.project().unwrap().sounds["loop_bed"].clone();
    let initial_sync = ctrl.core.project().unwrap().sounds["birds_sct"]
        .scatterer
        .as_ref()
        .unwrap()
        .sync
        .clone();
    let initial_seq = ctrl.core.project().unwrap().sequencer;

    // 1. Selecting & re-saving SmartLoop via DesktopController preserves all fields losslessly.
    ctrl.select_sound("loop_bed");
    assert!(ctrl.selected_deferred_sound_notice().is_empty());
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SMART_LOOP_INDEX);
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(
        ctrl.core.project().unwrap().sounds["loop_bed"],
        initial_smart_loop
    );

    // 2. Edit Scatterer via DesktopController -> Scatterer.sync preserved.
    ctrl.select_sound("birds_sct");
    ctrl.sound_form.scatterer_max_polyphony = "5".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(
        ctrl.core.project().unwrap().sounds["birds_sct"]
            .scatterer
            .as_ref()
            .unwrap()
            .max_polyphony,
        Some(5)
    );
    assert_eq!(
        ctrl.core.project().unwrap().sounds["birds_sct"]
            .scatterer
            .as_ref()
            .unwrap()
            .sync,
        initial_sync
    );

    // 3. Edit export settings & metadata -> project.sequencer preserved.
    ctrl.asset_base_url_input = "audio".to_string();
    ctrl.apply_export_settings();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.core.project().unwrap().sequencer, initial_seq);

    // 4. Undo/Redo preserves Scatterer.sync and sequencer.
    ctrl.undo();
    ctrl.undo();
    assert_eq!(
        ctrl.core.project().unwrap().sounds["birds_sct"]
            .scatterer
            .as_ref()
            .unwrap()
            .max_polyphony,
        Some(2)
    );
    assert_eq!(
        ctrl.core.project().unwrap().sounds["birds_sct"]
            .scatterer
            .as_ref()
            .unwrap()
            .sync,
        initial_sync
    );
    ctrl.redo();
    ctrl.redo();
    assert_eq!(ctrl.core.project().unwrap().sequencer, initial_seq);

    // 5. Save and reopen -> all M8.1a fields remain lossless.
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));
    let mut reopened = DesktopController::new();
    assert!(reopened.request_open_project(Some(proj_path.to_string_lossy().into_owned())));
    assert_eq!(
        reopened.core.project().unwrap().sounds["loop_bed"],
        initial_smart_loop
    );
    assert_eq!(
        reopened.core.project().unwrap().sounds["birds_sct"]
            .scatterer
            .as_ref()
            .unwrap()
            .sync,
        initial_sync
    );
    assert_eq!(reopened.core.project().unwrap().sequencer, initial_seq);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn m8_1b_smart_loop_authoring_timeline_rename_region_rtpc_guard_and_undo_redo() {
    let root = temp_dir("m8-1b-smart-loop");
    let wav_dir = root.join("wav");
    fs::create_dir_all(&wav_dir).unwrap();
    // 48 kHz WAV with 96,000 frames (2 seconds) to verify both timeline scaling and rate note.
    fs::write(
        wav_dir.join("music_bed.wav"),
        make_test_wav(2, 48_000, 16, 96_000),
    )
    .unwrap();
    let proj_path = root.join("m8_1b_sl.studio.json");

    let mut ctrl = DesktopController::new();
    ctrl.project_name_input = "M8.1b SmartLoop".to_string();
    ctrl.apply_metadata();
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

    ctrl.bus_form = BusFormState {
        id: "music".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bank_form.id = "music_bank".to_string();
    ctrl.save_bank();
    ctrl.rtpc_form = RtpcParamFormState {
        id: "combat".to_string(),
        default_value: "0".to_string(),
        attack: String::new(),
        release: String::new(),
    };
    ctrl.save_rtpc_param();

    // Start a new SmartLoop sound.
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SMART_LOOP_INDEX);
    assert_eq!(ctrl.sound_form.kind_index, SOUND_KIND_SMART_LOOP_INDEX);
    assert_eq!(format_sound_kind_badge(SoundKind::SmartLoop), "LOOP");
    assert!(!ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);
    assert_eq!(
        ctrl.rtpc_section_meta(RtpcEditorContext::Sound)
            .guard_message,
        "SmartLoop sounds do not support inline RTPC bindings — use SmartLoop Magnets instead."
    );

    ctrl.sound_form.id = "music_bed".to_string();
    ctrl.pick_sound_bus_id("music");
    ctrl.pick_sound_bank_id("music_bank");
    ctrl.sound_form.source_path = "wav/music_bed.wav".to_string();
    ctrl.sound_form.priority_index = 1;
    ctrl.sound_form.chunk_loop = true;
    ctrl.sound_form.smart_loop_bpm = "128".to_string();
    ctrl.sound_form.smart_loop_beats_per_bar = "4".to_string();
    ctrl.sound_form.smart_loop_crossfade = "50".to_string();

    // Add two regions (second with preEntry=100ms & tail=250ms).
    ctrl.sound_form.smart_loop_region_id_draft = "intro".to_string();
    ctrl.sound_form.smart_loop_region_start_draft = "0".to_string();
    ctrl.sound_form.smart_loop_region_end_draft = "48000".to_string();
    ctrl.sound_form.smart_loop_region_pre_entry_draft = "0".to_string();
    ctrl.sound_form.smart_loop_region_tail_draft = "0".to_string();
    ctrl.commit_smart_loop_region();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    ctrl.sound_form.smart_loop_region_id_draft = "chorus".to_string();
    ctrl.sound_form.smart_loop_region_start_draft = "48000".to_string();
    ctrl.sound_form.smart_loop_region_end_draft = "84000".to_string();
    ctrl.sound_form.smart_loop_region_pre_entry_draft = "100".to_string();
    ctrl.sound_form.smart_loop_region_tail_draft = "250".to_string();
    ctrl.commit_smart_loop_region();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    // Unsaved regions cannot be renamed via rename_smart_loop_region yet.
    ctrl.select_smart_loop_region("chorus");
    assert!(!ctrl.smart_loop_can_rename_selected_region());

    // Add a magnet with NextGridDivision::Eighth, RTPC condition, and Relative offset mode.
    ctrl.pick_smart_loop_magnet_region("intro");
    ctrl.pick_smart_loop_magnet_target_region("chorus");
    ctrl.sound_form.smart_loop_magnet_quantize_index = QUANTIZE_NEXT_GRID_INDEX;
    ctrl.sound_form.smart_loop_magnet_grid_division_index = GRID_DIVISION_EIGHTH_INDEX;
    ctrl.pick_smart_loop_magnet_cond_param("combat");
    ctrl.sound_form.smart_loop_magnet_cond_operator_index = CONDITION_OP_GTE_INDEX;
    ctrl.sound_form.smart_loop_magnet_cond_value_draft = "0.75".to_string();
    ctrl.sound_form.smart_loop_magnet_cond_hysteresis_draft = "0.05".to_string();
    ctrl.sound_form.smart_loop_magnet_crossfade_draft = "120".to_string();
    ctrl.sound_form.smart_loop_magnet_tail_draft = "80".to_string();
    ctrl.sound_form.smart_loop_magnet_offset_mode_index = SMART_LOOP_OFFSET_RELATIVE_INDEX;
    ctrl.commit_smart_loop_magnet();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let depth_before_save = ctrl.history_state().undo_depth;
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.history_state().undo_depth, depth_before_save + 1);
    assert!(ctrl.selected_deferred_sound_notice().is_empty());

    // Verify saved sound data and inline RTPC guard.
    let saved_sl = ctrl.core.project().unwrap().sounds["music_bed"]
        .smart_loop
        .as_ref()
        .expect("smart_loop config");
    assert_eq!(saved_sl.bpm, Some(128.0));
    assert_eq!(saved_sl.beats_per_bar, Some(4.0));
    assert_eq!(saved_sl.crossfade, Some(50.0));
    assert_eq!(saved_sl.regions.len(), 2);
    assert_eq!(saved_sl.magnets.len(), 1);
    assert_eq!(
        saved_sl.magnets[0].quantize,
        QuantizeType::NextGridDivision {
            division: GridDivision::Eighth
        }
    );
    assert_eq!(
        saved_sl.magnets[0].offset_mode,
        Some(SmartLoopOffsetMode::Relative)
    );
    assert!(!ctrl.rtpc_section_meta(RtpcEditorContext::Sound).enabled);

    // Verify timeline projection (96,000 frames @ 48,000 Hz + non-44.1kHz sample rate note).
    let timeline = ctrl.smart_loop_timeline_view();
    assert_eq!(timeline.wav_frames, Some(96_000));
    assert_eq!(timeline.wav_sample_rate, Some(48_000));
    assert!(timeline.sample_rate_note.contains("48000 Hz"));
    assert_eq!(timeline.lane_count, 1);
    assert_eq!(timeline.segments.len(), 2);
    assert!((timeline.segments[0].start_pct - 0.0).abs() < 1e-5);
    assert!((timeline.segments[0].width_pct - 0.5).abs() < 1e-5);
    assert!((timeline.segments[1].start_pct - 0.5).abs() < 1e-5);
    assert!((timeline.segments[1].width_pct - 0.375).abs() < 1e-5);
    assert!(timeline.segments[1].has_pre_entry);
    assert!(timeline.segments[1].has_tail);
    assert!((timeline.segments[1].pre_width_pct - 0.05).abs() < 1e-4);
    assert!((timeline.segments[1].tail_width_pct - 0.125).abs() < 1e-4);

    // Clicking a timeline region selects it and enables safe Rename Region.
    ctrl.select_smart_loop_region("chorus");
    assert!(ctrl.smart_loop_can_rename_selected_region());
    let timeline_sel = ctrl.smart_loop_timeline_view();
    assert!(timeline_sel.segments[1].selected);
    assert!(!timeline_sel.segments[0].selected);

    // Safe rename region atomically updates magnet references and timeline in 1 Undo step.
    let depth_before_rename = ctrl.history_state().undo_depth;
    ctrl.rename_selected_smart_loop_region("chorus_renamed");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.history_state().undo_depth, depth_before_rename + 1);
    assert_eq!(
        ctrl.sound_form.smart_loop_selected_region_id.as_deref(),
        Some("chorus_renamed")
    );
    assert_eq!(
        ctrl.smart_loop_region_ids(),
        vec!["chorus_renamed".to_string(), "intro".to_string()]
    );
    let renamed_mag = &ctrl.core.project().unwrap().sounds["music_bed"]
        .smart_loop
        .as_ref()
        .unwrap()
        .magnets[0];
    assert_eq!(renamed_mag.target_region, "chorus_renamed");
    let after_rename_tl = ctrl.smart_loop_timeline_view();
    assert_eq!(after_rename_tl.segments[1].region_id, "chorus_renamed");
    assert!(after_rename_tl.segments[1].selected);

    // Undo/Redo restores region ID, selection, and magnet reference atomically.
    ctrl.undo();
    assert_eq!(
        ctrl.sound_form.smart_loop_selected_region_id.as_deref(),
        Some("chorus")
    );
    assert_eq!(
        ctrl.core.project().unwrap().sounds["music_bed"]
            .smart_loop
            .as_ref()
            .unwrap()
            .magnets[0]
            .target_region,
        "chorus"
    );
    ctrl.redo();
    assert_eq!(
        ctrl.sound_form.smart_loop_selected_region_id.as_deref(),
        Some("chorus_renamed")
    );
    assert_eq!(
        ctrl.core.project().unwrap().sounds["music_bed"]
            .smart_loop
            .as_ref()
            .unwrap()
            .magnets[0]
            .target_region,
        "chorus_renamed"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn m8_1b_scatterer_sync_editing_missing_picker_and_undo_redo() {
    let root = temp_dir("m8-1b-scatterer-sync");
    let wav_dir = root.join("wav");
    fs::create_dir_all(&wav_dir).unwrap();
    fs::write(
        wav_dir.join("bed.wav"),
        make_test_wav(2, 44_100, 16, 44_100),
    )
    .unwrap();
    fs::write(wav_dir.join("hit.wav"), make_test_wav(1, 44_100, 16, 4_410)).unwrap();
    let proj_path = root.join("scatterer_sync.studio.json");

    let mut ctrl = DesktopController::new();
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bank_form.id = "core".to_string();
    ctrl.save_bank();

    // Add a Leaf sound and a SmartLoop track.
    ctrl.core
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "hit".to_string(),
            bus_id: "master".to_string(),
            asset_stem: None,
            source_path: Some("wav/hit.wav".to_string()),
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
        .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "bed".to_string(),
            bus_id: "master".to_string(),
            asset_stem: None,
            source_path: Some("wav/bed.wav".to_string()),
            bank_id: Some("core".to_string()),
            manifest_priority_high: true,
            chunk_is_looping: true,
            regions: BTreeMap::from([(
                "main".to_string(),
                SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
            )]),
            bpm: Some(120.0),
            beats_per_bar: Some(4.0),
            crossfade: None,
            magnets: Vec::new(),
        })
        .unwrap();
    ctrl.refresh_snapshot("Seeded.", false);

    // Reference track picker includes ONLY SmartLoop sounds (not Leaf "hit").
    assert_eq!(ctrl.available_smart_loop_sound_ids(), vec!["bed"]);

    // Create Scatterer with sync enabled referencing "bed" at NextGridDivision::Sixteenth.
    ctrl.start_new_sound();
    ctrl.set_sound_kind_index(SOUND_KIND_SCATTERER_INDEX);
    ctrl.sound_form.id = "rain_sct".to_string();
    ctrl.sound_form.scatterer_sources = vec![ContainerSourceItem::SoundId("hit".to_string())];
    ctrl.sound_form.scatterer_sync_enabled = true;
    ctrl.pick_scatterer_sync_reference_track("bed");
    ctrl.sound_form.scatterer_sync_quantize_index = QUANTIZE_NEXT_GRID_INDEX;
    ctrl.sound_form.scatterer_sync_grid_division_index = GRID_DIVISION_SIXTEENTH_INDEX;
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let sync_1 = ctrl.core.project().unwrap().sounds["rain_sct"]
        .scatterer
        .as_ref()
        .unwrap()
        .sync
        .clone();
    assert_eq!(
        sync_1,
        Some(ScattererSyncConfig {
            quantize: QuantizeType::NextGridDivision {
                division: GridDivision::Sixteenth
            },
            reference_track_id: "bed".to_string(),
        })
    );

    // Switch to ExactPulse { 240 }.
    ctrl.sound_form.scatterer_sync_quantize_index = QUANTIZE_EXACT_PULSE_INDEX;
    ctrl.sound_form.scatterer_sync_pulse_offset = "240".to_string();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(
        ctrl.core.project().unwrap().sounds["rain_sct"]
            .scatterer
            .as_ref()
            .unwrap()
            .sync,
        Some(ScattererSyncConfig {
            quantize: QuantizeType::ExactPulse {
                pulse_offset: 240.0
            },
            reference_track_id: "bed".to_string(),
        })
    );

    // Verify "(missing)" preservation for a deleted or non-SmartLoop reference.
    ctrl.sound_form.scatterer_sync_reference_track_id = "hit".to_string();
    let picker = ctrl.scatterer_sync_reference_track_picker();
    assert!(picker.is_missing);
    assert_eq!(picker.options[0], "(missing) hit");

    // Disable sync -> saves as None; Undo/Redo toggles cleanly.
    ctrl.sound_form.scatterer_sync_enabled = false;
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(
        ctrl.core.project().unwrap().sounds["rain_sct"]
            .scatterer
            .as_ref()
            .unwrap()
            .sync
            .is_none()
    );

    ctrl.undo();
    assert!(ctrl.sound_form.scatterer_sync_enabled);
    assert_eq!(
        ctrl.sound_form.scatterer_sync_reference_track_id,
        "bed".to_string()
    );
    assert_eq!(
        ctrl.sound_form.scatterer_sync_quantize_index,
        QUANTIZE_EXACT_PULSE_INDEX
    );
    assert_eq!(ctrl.sound_form.scatterer_sync_pulse_offset, "240");

    ctrl.redo();
    assert!(!ctrl.sound_form.scatterer_sync_enabled);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn m8_1b_sequencer_ppqn_authoring_clear_and_undo_redo() {
    let mut ctrl = DesktopController::new();
    assert_eq!(ctrl.sequencer_ppqn_index, SEQUENCER_PPQN_UNSET_INDEX);
    assert!(ctrl.core.project().unwrap().sequencer.is_none());

    // No-op apply when already unset does not add history.
    let initial_depth = ctrl.history_state().undo_depth;
    ctrl.apply_sequencer_config();
    assert_eq!(ctrl.history_state().undo_depth, initial_depth);

    for (idx, expected) in [
        (SEQUENCER_PPQN_96_INDEX, SequencerPpqn::Ppqn96),
        (SEQUENCER_PPQN_192_INDEX, SequencerPpqn::Ppqn192),
        (SEQUENCER_PPQN_480_INDEX, SequencerPpqn::Ppqn480),
        (SEQUENCER_PPQN_960_INDEX, SequencerPpqn::Ppqn960),
    ] {
        let depth_before = ctrl.history_state().undo_depth;
        ctrl.sequencer_ppqn_index = idx;
        ctrl.apply_sequencer_config();
        assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
        assert_eq!(ctrl.history_state().undo_depth, depth_before + 1);
        assert_eq!(
            ctrl.core.project().unwrap().sequencer,
            Some(SequencerConfig::new(expected))
        );
        assert_eq!(ctrl.snapshot.sequencer.map(|s| s.ppqn), Some(expected));
    }

    // No-op apply at 960 does not push history.
    let depth_at_960 = ctrl.history_state().undo_depth;
    ctrl.apply_sequencer_config();
    assert_eq!(ctrl.history_state().undo_depth, depth_at_960);

    // Clear back to None in 1 atomic Undo step.
    ctrl.clear_sequencer_config();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(ctrl.history_state().undo_depth, depth_at_960 + 1);
    assert_eq!(ctrl.sequencer_ppqn_index, SEQUENCER_PPQN_UNSET_INDEX);
    assert!(ctrl.core.project().unwrap().sequencer.is_none());

    // Undo/Redo restores Some(960) and None.
    ctrl.undo();
    assert_eq!(ctrl.sequencer_ppqn_index, SEQUENCER_PPQN_960_INDEX);
    assert_eq!(
        ctrl.core.project().unwrap().sequencer,
        Some(SequencerConfig::new(SequencerPpqn::Ppqn960))
    );
    ctrl.redo();
    assert_eq!(ctrl.sequencer_ppqn_index, SEQUENCER_PPQN_UNSET_INDEX);
    assert!(ctrl.core.project().unwrap().sequencer.is_none());
}

#[test]
fn m8_1b_safe_rename_and_diagnostic_navigation_synchronization() {
    let root = temp_dir("m8-1b-rename-nav");
    let wav_dir = root.join("wav");
    fs::create_dir_all(&wav_dir).unwrap();
    // 48 kHz WAV with 22,050 frames so region endSample=44,100 triggers InvalidSmartLoopRegion
    // and 48 kHz triggers SmartLoopSampleRateQuirk.
    fs::write(
        wav_dir.join("loop_a.wav"),
        make_test_wav(2, 48_000, 16, 22_050),
    )
    .unwrap();
    fs::write(
        wav_dir.join("leaf_a.wav"),
        make_test_wav(1, 44_100, 16, 4_410),
    )
    .unwrap();
    let proj_path = root.join("rename_nav.studio.json");

    let mut ctrl = DesktopController::new();
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));

    ctrl.bus_form = BusFormState {
        id: "master".to_string(),
        gain: "1.0".to_string(),
        ..BusFormState::default()
    };
    ctrl.save_bus();
    ctrl.bank_form.id = "core".to_string();
    ctrl.save_bank();
    ctrl.rtpc_form = RtpcParamFormState {
        id: "tension".to_string(),
        default_value: "0".to_string(),
        attack: String::new(),
        release: String::new(),
    };
    ctrl.save_rtpc_param();

    ctrl.core
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "leaf_a".to_string(),
            bus_id: "master".to_string(),
            asset_stem: None,
            source_path: Some("wav/leaf_a.wav".to_string()),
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
        .upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "loop_a".to_string(),
            bus_id: "master".to_string(),
            asset_stem: None,
            source_path: Some("wav/loop_a.wav".to_string()),
            bank_id: Some("core".to_string()),
            manifest_priority_high: true,
            chunk_is_looping: false,
            regions: BTreeMap::from([
                (
                    "verse".to_string(),
                    SmartLoopRegionInput::new(0.0, 44_100.0, 0.0, 0.0),
                ),
                (
                    "drop".to_string(),
                    SmartLoopRegionInput::new(10_000.0, 20_000.0, 0.0, 0.0),
                ),
            ]),
            bpm: None,
            beats_per_bar: Some(4.0),
            crossfade: None,
            magnets: vec![SmartLoopMagnetInput {
                region: "verse".to_string(),
                target_region: "missing_reg".to_string(),
                condition: EventActionCondition::new("tension", ConditionOperator::Gt, 0.5, None),
                quantize: QuantizeType::NextBar,
                transition_region_name: None,
                crossfade_duration: None,
                tail_duration: None,
                offset_mode: None,
            }],
        })
        .unwrap();
    ctrl.core
        .upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
            id: "sct_bad".to_string(),
            sources: vec![ContainerSourceItem::SoundId("leaf_a".to_string())],
            spawn_rate: [100.0, 200.0],
            scatter_distance: None,
            max_polyphony: None,
            sync: Some(ScattererSyncConfig {
                quantize: QuantizeType::NextBeat,
                reference_track_id: "leaf_a".to_string(),
            }),
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            ducking: None,
            tail: None,
        })
        .unwrap();
    ctrl.core
        .upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
            id: "sct_good".to_string(),
            sources: vec![ContainerSourceItem::SoundId("leaf_a".to_string())],
            spawn_rate: [100.0, 200.0],
            scatter_distance: None,
            max_polyphony: None,
            sync: Some(ScattererSyncConfig {
                quantize: QuantizeType::NextBeat,
                reference_track_id: "loop_a".to_string(),
            }),
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            ducking: None,
            tail: None,
        })
        .unwrap();
    ctrl.refresh_snapshot("Seeded M8.1a diagnostics.", false);

    // Diagnostic navigation: InvalidSmartLoopRegion -> selects loop_a & region 'verse'.
    let reg_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.code == "invalid_smart_loop_region" && d.entity_id == "loop_a")
        .expect("invalid_smart_loop_region diagnostic");
    ctrl.active_tab = TAB_BUSES;
    ctrl.navigate_to_diagnostic(reg_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.sound_form.id, "loop_a");
    assert_eq!(
        ctrl.sound_form.smart_loop_selected_region_id.as_deref(),
        Some("verse")
    );

    // Diagnostic navigation: UnknownSmartLoopRegion -> selects loop_a & magnet #0.
    let mag_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.code == "unknown_smart_loop_region" && d.entity_id == "loop_a")
        .expect("unknown_smart_loop_region diagnostic");
    ctrl.navigate_to_diagnostic(mag_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.sound_form.id, "loop_a");
    assert_eq!(ctrl.sound_form.smart_loop_selected_magnet_index, Some(0));

    // Diagnostic navigation: BPM & sample-rate quirks jump to loop_a.
    let bpm_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.code == "smart_loop_missing_bpm_quirk")
        .expect("bpm quirk");
    ctrl.active_tab = TAB_BUSES;
    ctrl.navigate_to_diagnostic(bpm_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.sound_form.id, "loop_a");

    let sr_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.code == "smart_loop_sample_rate_quirk")
        .expect("sample rate quirk");
    ctrl.active_tab = TAB_BUSES;
    ctrl.navigate_to_diagnostic(sr_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.sound_form.id, "loop_a");

    // Diagnostic navigation: ScattererSyncNonSmartLoop -> jumps to sct_bad.
    let sync_idx = ctrl
        .diagnostics
        .iter()
        .position(|d| d.code == "scatterer_sync_non_smart_loop" && d.entity_id == "sct_bad")
        .expect("scatterer_sync_non_smart_loop");
    ctrl.navigate_to_diagnostic(sync_idx);
    assert_eq!(ctrl.active_tab, TAB_SOUNDS);
    assert_eq!(ctrl.sound_form.id, "sct_bad");
    assert!(ctrl.status_banner.contains("musical sync"));

    // Diagnostic navigation: sequencer.ppqn project diagnostic -> jumps to TAB_EXPORT.
    ctrl.diagnostics.push(DiagnosticView {
        severity: "error".to_string(),
        code: "invalid_export_setting".to_string(),
        entity_type: "project".to_string(),
        entity_id: "project".to_string(),
        field_path: "sequencer.ppqn".to_string(),
        message: "Simulated sequencer.ppqn diagnostic".to_string(),
    });
    let seq_diag_idx = ctrl.diagnostics.len() - 1;
    ctrl.active_tab = TAB_SOUNDS;
    ctrl.navigate_to_diagnostic(seq_diag_idx);
    assert_eq!(ctrl.active_tab, TAB_EXPORT);
    assert!(ctrl.status_banner.contains("sequencer"));

    // Safe rename: rename_selected_sound on SmartLoop updates Scatterer.sync reference.
    ctrl.select_sound("loop_a");
    ctrl.rename_selected_sound("loop_main");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(
        ctrl.core.project().unwrap().sounds["sct_good"]
            .scatterer
            .as_ref()
            .unwrap()
            .sync
            .as_ref()
            .unwrap()
            .reference_track_id,
        "loop_main"
    );

    // Safe rename: rename_selected_rtpc updates SmartLoop magnet condition.param.
    ctrl.select_rtpc_param("tension");
    ctrl.rename_selected_rtpc("heat");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(
        ctrl.core.project().unwrap().sounds["loop_main"]
            .smart_loop
            .as_ref()
            .unwrap()
            .magnets[0]
            .condition
            .param,
        "heat"
    );

    // Safe rename: rename_selected_smart_loop_region updates SmartLoop magnet region ref.
    ctrl.select_sound("loop_main");
    ctrl.select_smart_loop_region("verse");
    ctrl.rename_selected_smart_loop_region("intro_v2");
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert_eq!(
        ctrl.core.project().unwrap().sounds["loop_main"]
            .smart_loop
            .as_ref()
            .unwrap()
            .magnets[0]
            .region,
        "intro_v2"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn desktop_controller_m8_2b_smart_loop_transition_checkbox_and_role_filtered_pickers() {
    let mut ctrl = DesktopController::new();
    ctrl.core
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "intensity".to_string(),
            default_value: Some(0.0),
            attack: None,
            release: None,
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
    ctrl.refresh_snapshot("loaded", false);
    ctrl.select_sound("score");

    // Hint appears when no regions are marked as transition regions.
    assert!(!ctrl.smart_loop_magnet_no_transition_hint().is_empty());

    // Add a transition region via the checkbox draft.
    ctrl.sound_form.smart_loop_region_id_draft = "bridge".to_string();
    ctrl.sound_form.smart_loop_region_start_draft = "22050".to_string();
    ctrl.sound_form.smart_loop_region_end_draft = "44100".to_string();
    ctrl.sound_form.smart_loop_region_is_transition_draft = true;
    ctrl.commit_smart_loop_region();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(
        ctrl.sound_form
            .smart_loop_transition_regions
            .contains("bridge")
    );
    assert!(ctrl.smart_loop_magnet_no_transition_hint().is_empty());

    // Timeline segment reflects is_transition flag and [TRN] label.
    let timeline = ctrl.smart_loop_timeline_view();
    let bridge_seg = timeline
        .segments
        .iter()
        .find(|s| s.region_id == "bridge")
        .unwrap();
    assert!(bridge_seg.is_transition);
    assert!(bridge_seg.label.starts_with("[TRN] bridge"));
    let explore_seg = timeline
        .segments
        .iter()
        .find(|s| s.region_id == "explore")
        .unwrap();
    assert!(!explore_seg.is_transition);

    // Role-filtered magnet pickers exclude mismatched roles.
    let src_picker = ctrl.smart_loop_magnet_region_picker();
    assert!(src_picker.options.contains(&"explore".to_string()));
    assert!(src_picker.options.contains(&"combat".to_string()));
    assert!(!src_picker.options.contains(&"bridge".to_string()));

    let tr_picker = ctrl.smart_loop_magnet_transition_region_picker();
    assert_eq!(tr_picker.options, vec!["(none)", "bridge"]);
    assert!(!tr_picker.is_missing);

    // Mismatched existing values are visibly preserved with explicit prefixes.
    ctrl.sound_form.smart_loop_magnet_region_draft = "bridge".to_string();
    let mismatched_src = ctrl.smart_loop_magnet_region_picker();
    assert!(mismatched_src.is_missing);
    assert_eq!(mismatched_src.options[0], "(transition) bridge");
    ctrl.pick_smart_loop_magnet_region("(transition) bridge");
    assert_eq!(ctrl.sound_form.smart_loop_magnet_region_draft, "bridge");

    ctrl.sound_form.smart_loop_magnet_transition_region_draft = "explore".to_string();
    let mismatched_tr = ctrl.smart_loop_magnet_transition_region_picker();
    assert!(mismatched_tr.is_missing);
    assert_eq!(mismatched_tr.options[1], "(non-transition) explore");
    ctrl.pick_smart_loop_magnet_transition_region("(non-transition) explore");
    assert_eq!(
        ctrl.sound_form.smart_loop_magnet_transition_region_draft,
        "explore"
    );

    ctrl.sound_form.smart_loop_magnet_target_region_draft = "ghost".to_string();
    let missing_target = ctrl.smart_loop_magnet_target_region_picker();
    assert!(missing_target.is_missing);
    assert_eq!(missing_target.options[0], "(missing) ghost");

    // Toggling transition checkbox off persists cleanly on save.
    ctrl.select_smart_loop_region("bridge");
    assert!(ctrl.sound_form.smart_loop_region_is_transition_draft);
    ctrl.sound_form.smart_loop_region_is_transition_draft = false;
    ctrl.commit_smart_loop_region();
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    assert!(
        !ctrl.core.project().unwrap().sounds["score"]
            .smart_loop
            .as_ref()
            .unwrap()
            .transition_regions
            .contains("bridge")
    );
}
