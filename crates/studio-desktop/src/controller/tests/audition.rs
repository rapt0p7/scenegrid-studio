use super::helpers::*;
use super::*;
use std::fs;

#[test]
fn audition_leaf_smart_loop_quantized_transition_grid_and_no_history_side_effects() {
    let temp_dir = temp_dir("m10_1_audition");
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    let wav_path = temp_dir.join("music_loop.wav");
    // 4 seconds @ 48 kHz, 120 BPM => 24,000 frames/beat, 96,000 frames/bar (2 bars total)
    write_test_pcm16_wav(&wav_path, 48_000, 1, 192_000, 16_384);

    let (backend, control) = NoopAudioBackend::new_test_controlled();
    let mut ctrl = DesktopController::with_audio_backend(Box::new(backend));

    // Seed bus, leaf sound, composite container, and SmartLoop sound
    ctrl.bus_form.id = "music".to_string();
    ctrl.bus_form.gain = "0.8".to_string();
    ctrl.save_bus();

    ctrl.sound_form.kind_index = SOUND_KIND_LEAF_INDEX;
    ctrl.sound_form.id = "click".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.stem = "click".to_string();
    ctrl.sound_form.source_path = wav_path.to_string_lossy().into_owned();
    ctrl.save_sound();

    ctrl.sound_form.kind_index = SOUND_KIND_CONTAINER_INDEX;
    ctrl.sound_form.id = "comp_sfx".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.container_sources = vec![ContainerSourceItem::SoundId("click".to_string())];
    ctrl.save_sound();

    ctrl.reset_sound_form();
    ctrl.sound_form.kind_index = SOUND_KIND_SMART_LOOP_INDEX;
    ctrl.sound_form.id = "score".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.stem = "score".to_string();
    ctrl.sound_form.source_path = wav_path.to_string_lossy().into_owned();
    ctrl.sound_form.smart_loop_bpm = "120".to_string();
    ctrl.sound_form.smart_loop_beats_per_bar = "4".to_string();
    ctrl.sound_form.smart_loop_regions.insert(
        "intro".to_string(),
        SmartLoopRegion::from_samples(0, 96_000),
    );
    ctrl.sound_form.smart_loop_regions.insert(
        "bridge".to_string(),
        SmartLoopRegion::from_samples(96_000, 120_000),
    );
    ctrl.sound_form
        .smart_loop_transition_regions
        .insert("bridge".to_string());
    ctrl.sound_form.smart_loop_regions.insert(
        "main".to_string(),
        SmartLoopRegion::from_samples(120_000, 192_000),
    );
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let proj_path = temp_dir.join("project.studio.json");
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));
    let saved_undo_label = ctrl.history_state().undo_label;
    assert!(!ctrl.has_unsaved_changes);

    // Beat grid markers respect visibility toggle
    assert!(ctrl.smart_loop_grid_visible());
    assert!(!ctrl.smart_loop_beat_grid().is_empty());
    assert_eq!(ctrl.smart_loop_beat_grid().len(), 9);
    ctrl.set_smart_loop_grid_visible(false);
    assert!(!ctrl.smart_loop_grid_visible());
    assert!(ctrl.smart_loop_beat_grid().is_empty());
    ctrl.set_smart_loop_grid_visible(true);

    // Composite sounds are cleanly rejected
    assert!(ctrl.audition_sound("comp_sfx", None).is_err());
    assert!(ctrl.audition_status().last_error.is_some());

    // Volume clamping
    ctrl.set_audition_volume(-0.5);
    assert_eq!(control.volume(), 0.0);
    ctrl.set_audition_volume(1.8);
    assert_eq!(control.volume(), 1.0);
    ctrl.set_audition_volume(f32::NAN);
    assert_eq!(control.volume(), 0.0);
    ctrl.set_audition_volume(0.75);
    assert!((control.volume() - 0.75).abs() < 1e-6);

    // SmartLoop audition Loop toggle MUST NOT force-loop non-looping Leaf sounds.
    ctrl.set_audition_loop_enabled(true);
    ctrl.audition_sound("click", None).unwrap();
    assert!(!ctrl.audition_status().looped);
    ctrl.set_audition_loop_enabled(false);
    ctrl.audition_sound("click", Some(false)).unwrap();
    let st = ctrl.audition_status();
    assert!(st.is_playing);
    assert_eq!(st.sound_id.as_deref(), Some("click"));
    assert!(!st.looped);
    assert!((st.volume - 0.75).abs() < 1e-6);

    // Audition full SmartLoop
    ctrl.audition_sound("score", Some(true)).unwrap();
    let st_full = ctrl.audition_status();
    assert!(st_full.is_playing);
    assert_eq!(st_full.sound_id.as_deref(), Some("score"));
    assert_eq!(st_full.musical_position_label.as_deref(), Some("Bar 1.1.0"));

    // Audition SmartLoop region directly (immediate since previous wasn't same region)
    ctrl.stop_audition();
    ctrl.set_audition_quantize_mode(AuditionQuantizeMode::NextBeat);
    ctrl.set_audition_bridge_region(Some("bridge"));
    ctrl.audition_smart_loop_region("score", "intro", true)
        .unwrap();
    assert_eq!(
        ctrl.audition_status().active_region_id.as_deref(),
        Some("intro")
    );

    // Advance 12,000 frames (half a beat into bar 1)
    let _ = control.advance_frames(12_000);
    let mid = ctrl.audition_status();
    assert_eq!(mid.musical_position_label.as_deref(), Some("Bar 1.1.480"));

    // Request another region while playing -> queues live quantized transition via bridge
    ctrl.audition_smart_loop_region("score", "main", true)
        .unwrap();
    let queued = ctrl.audition_status();
    assert_eq!(queued.queued_region_id.as_deref(), Some("main"));
    assert_eq!(queued.pending_transition_frame, Some(24_000));
    assert!(queued.pending_transition_progress.is_some());

    // Advance across beat 2 -> enters bridge first, clears queued trigger
    let _ = control.advance_frames(15_000);
    let on_bridge = ctrl.audition_status();
    assert_eq!(on_bridge.active_region_id.as_deref(), Some("bridge"));
    assert_eq!(on_bridge.queued_region_id, None);
    assert_eq!(on_bridge.pending_transition_frame, None);

    // Advance past bridge -> enters main
    let _ = control.advance_frames(25_000);
    assert_eq!(
        ctrl.audition_status().active_region_id.as_deref(),
        Some("main")
    );

    // Audition operations NEVER dirty project or add undo history entries
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().undo_label, saved_undo_label);

    // Lifecycle auto-stop on remove_smart_loop_region (queued region)
    ctrl.audition_smart_loop_transition("score", "intro", None, true)
        .unwrap();
    assert_eq!(
        ctrl.audition_status().queued_region_id.as_deref(),
        Some("intro")
    );
    ctrl.remove_smart_loop_region("intro");
    assert!(!ctrl.audition_status().is_playing);

    // Lifecycle auto-stop on remove_smart_loop_region (active region)
    ctrl.audition_smart_loop_region("score", "main", true)
        .unwrap();
    assert!(ctrl.audition_status().is_playing);
    ctrl.remove_smart_loop_region("main");
    assert!(!ctrl.audition_status().is_playing);

    // Lifecycle auto-stop on remove_sound
    ctrl.audition_sound("click", Some(true)).unwrap();
    assert!(ctrl.audition_status().is_playing);
    ctrl.remove_sound("click");
    assert!(!ctrl.audition_status().is_playing);

    // Lifecycle auto-stop on open_project
    ctrl.audition_sound("score", Some(true)).unwrap();
    assert!(ctrl.audition_status().is_playing);
    ctrl.project_path_input = proj_path.to_string_lossy().into_owned();
    ctrl.open_project();
    assert!(!ctrl.audition_status().is_playing);

    // Lifecycle auto-stop on reload_from_disk
    ctrl.audition_sound("score", Some(true)).unwrap();
    assert!(ctrl.audition_status().is_playing);
    ctrl.has_unsaved_changes = false;
    assert!(ctrl.request_reload_project());
    assert!(!ctrl.audition_status().is_playing);

    // Lifecycle auto-stop on new_project
    ctrl.audition_sound("score", Some(true)).unwrap();
    assert!(ctrl.audition_status().is_playing);
    ctrl.new_project();
    assert!(!ctrl.audition_status().is_playing);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn m10_2_beat_grid_quantize_bridge_picker_and_space_shortcut() {
    let temp_dir = temp_dir("m10_2_audition_ui");
    let wav_path = temp_dir.join("score.wav");
    // 4 seconds at 48 kHz mono 16-bit PCM = 192,000 frames (8 beats / 2 bars at 120 BPM 4/4).
    fs::write(&wav_path, make_test_wav(1, 48_000, 16, 192_000)).unwrap();

    let (backend, control) = NoopAudioBackend::new_test_controlled();
    let mut ctrl = DesktopController::with_audio_backend(Box::new(backend));

    // 1. All 8 AuditionQuantizeMode dropdown mappings round-trip cleanly.
    let expected_modes = [
        (
            AUDITION_QUANTIZE_IMMEDIATE_INDEX,
            AuditionQuantizeMode::Immediate,
        ),
        (
            AUDITION_QUANTIZE_NEXT_BEAT_INDEX,
            AuditionQuantizeMode::NextBeat,
        ),
        (
            AUDITION_QUANTIZE_NEXT_BAR_INDEX,
            AuditionQuantizeMode::NextBar,
        ),
        (
            AUDITION_QUANTIZE_GRID_1_4_INDEX,
            AuditionQuantizeMode::NextGridDivision(GridDivision::Quarter),
        ),
        (
            AUDITION_QUANTIZE_GRID_1_8_INDEX,
            AuditionQuantizeMode::NextGridDivision(GridDivision::Eighth),
        ),
        (
            AUDITION_QUANTIZE_GRID_1_16_INDEX,
            AuditionQuantizeMode::NextGridDivision(GridDivision::Sixteenth),
        ),
        (
            AUDITION_QUANTIZE_GRID_1_32_INDEX,
            AuditionQuantizeMode::NextGridDivision(GridDivision::ThirtySecond),
        ),
        (
            AUDITION_QUANTIZE_REGION_END_INDEX,
            AuditionQuantizeMode::RegionEnd,
        ),
    ];
    for (idx, mode) in expected_modes {
        assert_eq!(audition_quantize_mode_from_index(idx), mode);
        assert_eq!(index_from_audition_quantize_mode(mode), idx);
        ctrl.set_audition_quantize_mode_index(idx);
        assert_eq!(ctrl.audition_quantize_mode_index(), idx);
    }
    // Out-of-range index falls back to NextBar.
    assert_eq!(
        audition_quantize_mode_from_index(99),
        AuditionQuantizeMode::NextBar
    );

    // Seed bus, leaf, composite container, and SmartLoop (initially without BPM).
    ctrl.bus_form.id = "music".to_string();
    ctrl.bus_form.gain = "0.9".to_string();
    ctrl.save_bus();

    ctrl.sound_form.kind_index = SOUND_KIND_LEAF_INDEX;
    ctrl.sound_form.id = "click".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.stem = "click".to_string();
    ctrl.sound_form.source_path = wav_path.to_string_lossy().into_owned();
    ctrl.save_sound();

    ctrl.reset_sound_form();
    ctrl.sound_form.kind_index = SOUND_KIND_CONTAINER_INDEX;
    ctrl.sound_form.id = "comp_sfx".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.container_sources = vec![ContainerSourceItem::SoundId("click".to_string())];
    ctrl.save_sound();

    ctrl.reset_sound_form();
    ctrl.sound_form.kind_index = SOUND_KIND_SMART_LOOP_INDEX;
    ctrl.sound_form.id = "score".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.stem = "score".to_string();
    ctrl.sound_form.source_path = wav_path.to_string_lossy().into_owned();
    ctrl.sound_form.smart_loop_bpm.clear();
    ctrl.sound_form.smart_loop_beats_per_bar = "4".to_string();
    ctrl.sound_form.smart_loop_regions.insert(
        "intro".to_string(),
        SmartLoopRegion::from_samples(0, 96_000),
    );
    ctrl.sound_form.smart_loop_regions.insert(
        "bridge".to_string(),
        SmartLoopRegion::from_samples(96_000, 120_000),
    );
    ctrl.sound_form
        .smart_loop_transition_regions
        .insert("bridge".to_string());
    ctrl.sound_form.smart_loop_regions.insert(
        "main".to_string(),
        SmartLoopRegion::from_samples(120_000, 192_000),
    );
    ctrl.save_sound();
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);

    let proj_path = temp_dir.join("project.studio.json");
    assert!(ctrl.save_project_as_to_path(&proj_path.to_string_lossy()));
    assert!(!ctrl.has_unsaved_changes);

    // 2. Beat grid projection without BPM vs with BPM & grid toggle.
    assert!(ctrl.smart_loop_beat_grid().is_empty());
    ctrl.sound_form.smart_loop_bpm = "120".to_string();
    let markers = ctrl.smart_loop_beat_grid();
    assert_eq!(markers.len(), 9);
    assert!(markers[0].is_bar && markers[0].bar_number == 1);
    assert!(markers[4].is_bar && markers[4].bar_number == 2);
    assert!(markers[8].is_bar && markers[8].bar_number == 3);
    assert!((markers[4].position - 0.5).abs() < 1e-4);
    ctrl.set_smart_loop_grid_visible(false);
    assert!(!ctrl.smart_loop_grid_visible());
    assert!(ctrl.smart_loop_beat_grid().is_empty());
    ctrl.set_smart_loop_grid_visible(true);
    assert_eq!(ctrl.smart_loop_beat_grid().len(), 9);

    // 3. Bridge (opt) picker lists only "(none)" + transition regions.
    let bridge_picker = ctrl.smart_loop_audition_bridge_picker();
    assert_eq!(bridge_picker.options, vec!["(none)", "bridge"]);
    assert_eq!(bridge_picker.selected_index, 0);
    assert!(!bridge_picker.is_missing);
    ctrl.pick_audition_bridge_region("bridge");
    let bridge_picker_after = ctrl.smart_loop_audition_bridge_picker();
    assert_eq!(bridge_picker_after.selected_index, 1);

    // Save BPM on score so live playback has a musical grid.
    ctrl.save_sound();
    ctrl.save_project_directly(&proj_path.to_string_lossy());
    assert!(!ctrl.status_is_error, "{}", ctrl.status_banner);
    let saved_undo_label = ctrl.history_state().undo_label;
    let saved_redo_label = ctrl.history_state().redo_label;
    assert!(!ctrl.has_unsaved_changes);

    // 4. Queue live quantized transition through bridge via UI helper.
    ctrl.set_audition_quantize_mode_index(AUDITION_QUANTIZE_NEXT_BEAT_INDEX);
    ctrl.set_audition_loop_enabled(true);
    ctrl.audition_active_smart_loop_region("intro");
    assert_eq!(
        ctrl.audition_status().active_region_id.as_deref(),
        Some("intro")
    );
    let _ = control.advance_frames(12_000);
    assert_eq!(
        format_audition_position_text(&ctrl.audition_status()),
        "Bar 01.1.480"
    );
    ctrl.audition_active_smart_loop_region("main");
    let queued = ctrl.audition_status();
    assert_eq!(queued.active_region_id.as_deref(), Some("intro"));
    assert_eq!(queued.queued_region_id.as_deref(), Some("main"));
    assert!(queued.pending_transition_progress.is_some());
    let _ = control.advance_frames(15_000);
    assert_eq!(
        ctrl.audition_status().active_region_id.as_deref(),
        Some("bridge")
    );
    let _ = control.advance_frames(25_000);
    assert_eq!(
        ctrl.audition_status().active_region_id.as_deref(),
        Some("main")
    );
    ctrl.stop_audition();
    assert_eq!(format_audition_position_text(&ctrl.audition_status()), "--");

    // 5. Space shortcut (toggle_audition_shortcut):
    // Safe no-op on non-Sounds tab.
    ctrl.active_tab = TAB_BUSES;
    ctrl.select_sound("click");
    ctrl.toggle_audition_shortcut();
    assert!(!ctrl.audition_status().is_playing);
    assert!(ctrl.audition_status().last_error.is_none());

    // Safe no-op on composite sound without setting last_error.
    ctrl.active_tab = TAB_SOUNDS;
    ctrl.select_sound("comp_sfx");
    assert!(!ctrl.audition_can_play_current());
    ctrl.toggle_audition_shortcut();
    assert!(!ctrl.audition_status().is_playing);
    assert!(ctrl.audition_status().last_error.is_none());

    // Play Leaf -> percentage readout -> Stop.
    ctrl.select_sound("click");
    assert!(ctrl.audition_can_play_current());
    ctrl.toggle_audition_shortcut();
    let leaf_st = ctrl.audition_status();
    assert!(leaf_st.is_playing);
    assert_eq!(leaf_st.sound_id.as_deref(), Some("click"));
    assert_eq!(format_audition_position_text(&leaf_st), "  0%");
    let _ = control.advance_frames(96_000);
    assert_eq!(
        format_audition_position_text(&ctrl.audition_status()),
        " 50%"
    );
    ctrl.toggle_audition_shortcut();
    assert!(!ctrl.audition_status().is_playing);

    // SmartLoop with no region selected -> full track; second press stops.
    ctrl.select_sound("score");
    assert!(ctrl.audition_can_play_current());
    ctrl.toggle_audition_shortcut();
    let sl_full = ctrl.audition_status();
    assert!(sl_full.is_playing);
    assert_eq!(sl_full.sound_id.as_deref(), Some("score"));
    assert_eq!(sl_full.active_region_id, None);
    ctrl.toggle_audition_shortcut();
    assert!(!ctrl.audition_status().is_playing);

    // SmartLoop with unsaved draft region -> falls back cleanly to full track.
    ctrl.sound_form.smart_loop_selected_region_id = Some("unsaved_draft".to_string());
    ctrl.toggle_audition_shortcut();
    assert!(ctrl.audition_status().is_playing);
    assert_eq!(ctrl.audition_status().active_region_id, None);
    ctrl.stop_audition();

    // SmartLoop with saved region selected -> plays that region; second press stops.
    ctrl.select_smart_loop_region("intro");
    ctrl.toggle_audition_shortcut();
    let sl_reg = ctrl.audition_status();
    assert!(sl_reg.is_playing);
    assert_eq!(sl_reg.active_region_id.as_deref(), Some("intro"));
    ctrl.toggle_audition_shortcut();
    assert!(!ctrl.audition_status().is_playing);

    // Switching to another sound clears audition bridge region cleanly.
    ctrl.pick_audition_bridge_region("bridge");
    assert_eq!(ctrl.audition_bridge_region_id.as_deref(), Some("bridge"));
    ctrl.select_sound("click");
    assert_eq!(ctrl.audition_bridge_region_id, None);

    // Clear audition error without mutating history.
    let _ = ctrl.audition_sound("comp_sfx", None);
    assert!(ctrl.audition_status().last_error.is_some());
    ctrl.clear_audition_error();
    assert!(ctrl.audition_status().last_error.is_none());

    // 6. Zero Undo/Redo entries and zero dirty-state mutation across all audition ops.
    assert!(!ctrl.has_unsaved_changes);
    assert_eq!(ctrl.history_state().undo_label, saved_undo_label);
    assert_eq!(ctrl.history_state().redo_label, saved_redo_label);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn m10_2b_loop_scope_live_bpm_grid_and_crossfade_wiring() {
    let temp_dir = temp_dir("m10_2b_fixes");
    let wav_path = temp_dir.join("two_regions.wav");
    // 4 seconds at 48 kHz mono 16-bit PCM: first 2 s = 0.4, last 2 s = 0.8.
    let mut pcm = Vec::with_capacity(192_000 * 2);
    let s_a = (0.4_f32 * 32_768.0).round() as i16;
    let s_b = (0.8_f32 * 32_768.0).round() as i16;
    for _ in 0..96_000 {
        pcm.extend_from_slice(&s_a.to_le_bytes());
    }
    for _ in 0..96_000 {
        pcm.extend_from_slice(&s_b.to_le_bytes());
    }
    let data_size = pcm.len();
    let riff_size = 4 + 24 + 8 + data_size;
    let mut wav = Vec::with_capacity(8 + riff_size);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(riff_size as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&48_000u32.to_le_bytes());
    wav.extend_from_slice(&(48_000u32 * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data_size as u32).to_le_bytes());
    wav.extend_from_slice(&pcm);
    fs::write(&wav_path, wav).unwrap();

    let (backend, control) = NoopAudioBackend::new_test_controlled();
    let mut ctrl = DesktopController::with_audio_backend(Box::new(backend));

    ctrl.bus_form.id = "music".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();

    // Non-looping Leaf + Looping Leaf
    ctrl.sound_form.kind_index = SOUND_KIND_LEAF_INDEX;
    ctrl.sound_form.id = "oneshot".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.stem = "oneshot".to_string();
    ctrl.sound_form.is_loop = false;
    ctrl.sound_form.source_path = wav_path.to_string_lossy().into_owned();
    ctrl.save_sound();

    ctrl.reset_sound_form();
    ctrl.sound_form.kind_index = SOUND_KIND_LEAF_INDEX;
    ctrl.sound_form.id = "amb_loop".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.stem = "amb_loop".to_string();
    ctrl.sound_form.is_loop = true;
    ctrl.sound_form.source_path = wav_path.to_string_lossy().into_owned();
    ctrl.save_sound();

    // SmartLoop saved WITHOUT BPM
    ctrl.reset_sound_form();
    ctrl.sound_form.kind_index = SOUND_KIND_SMART_LOOP_INDEX;
    ctrl.sound_form.id = "score".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.stem = "score".to_string();
    ctrl.sound_form.source_path = wav_path.to_string_lossy().into_owned();
    ctrl.sound_form.smart_loop_bpm.clear();
    ctrl.sound_form.smart_loop_beats_per_bar = "4".to_string();
    ctrl.sound_form
        .smart_loop_regions
        .insert("a".to_string(), SmartLoopRegion::from_samples(0, 96_000));
    ctrl.sound_form.smart_loop_regions.insert(
        "b".to_string(),
        SmartLoopRegion::from_samples(96_000, 192_000),
    );
    ctrl.save_sound();

    // 1. Bug #4: SmartLoop Loop checkbox does NOT affect Leaf sounds.
    ctrl.set_audition_loop_enabled(true);
    ctrl.audition_sound("oneshot", None).unwrap();
    assert!(!ctrl.audition_status().looped);
    assert_eq!(
        format_audition_position_text(&ctrl.audition_status()),
        "  0%"
    );
    let _ = control.advance_frames(96_000);
    assert_eq!(
        format_audition_position_text(&ctrl.audition_status()),
        " 50%"
    );

    ctrl.set_audition_loop_enabled(false);
    ctrl.audition_sound("amb_loop", None).unwrap();
    assert!(ctrl.audition_status().looped);

    // 2. Bug #3 & #6: Unset BPM on SmartLoop -> "No BPM · ...%".
    ctrl.select_sound("score");
    ctrl.audition_sound("score", None).unwrap();
    assert_eq!(
        format_audition_position_text(&ctrl.audition_status()),
        "No BPM ·   0%"
    );
    let _ = control.advance_frames(96_000);
    assert_eq!(
        format_audition_position_text(&ctrl.audition_status()),
        "No BPM ·  50%"
    );
    ctrl.stop_audition();

    // Edit BPM live WITHOUT clicking Save -> both Play Track & Play Region show zero-padded Bar.Beat.Tick!
    ctrl.sound_form.smart_loop_bpm = "120".to_string();
    ctrl.audition_sound("score", None).unwrap();
    assert_eq!(
        format_audition_position_text(&ctrl.audition_status()),
        "Bar 01.1.000"
    );
    let _ = control.advance_frames(12_000);
    assert_eq!(
        format_audition_position_text(&ctrl.audition_status()),
        "Bar 01.1.480"
    );
    ctrl.stop_audition();

    ctrl.audition_active_smart_loop_region("a");
    assert_eq!(
        format_audition_position_text(&ctrl.audition_status()),
        "Bar 01.1.000"
    );

    // 3. Bug #5: Live Crossfade (ms) executes full 250 ms equal-power overlap on Queue Region (even Immediate).
    ctrl.sound_form.smart_loop_crossfade = "250".to_string();
    ctrl.set_audition_quantize_mode_index(AUDITION_QUANTIZE_IMMEDIATE_INDEX);
    let _ = control.advance_frames(512);
    ctrl.audition_active_smart_loop_region("b");
    let rendered = control.advance_frames(13_000);

    let expected_mid = (0.4_f32 + 0.8_f32) * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (rendered[6_000] - expected_mid).abs() < 1e-2,
        "expected equal-power midpoint ~{expected_mid} at 125 ms, got {}",
        rendered[6_000]
    );
    assert!((rendered[12_500] - 0.8).abs() < 1e-2);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn m10_2c_bridged_transition_unit_parity_and_zero_silence() {
    let temp_dir = temp_dir("m10_2c_bridge_parity");
    let wav_path = temp_dir.join("bridge_score.wav");
    // 3 s @ 48 kHz mono 16-bit PCM: A [0..48_000)=0.3, A_TO_B [48_000..72_000)=0.5, B [72_000..144_000)=0.8
    let mut pcm = Vec::with_capacity(144_000 * 2);
    let s_a = (0.3_f32 * 32_768.0).round() as i16;
    let s_tr = (0.5_f32 * 32_768.0).round() as i16;
    let s_b = (0.8_f32 * 32_768.0).round() as i16;
    for _ in 0..48_000 {
        pcm.extend_from_slice(&s_a.to_le_bytes());
    }
    for _ in 0..24_000 {
        pcm.extend_from_slice(&s_tr.to_le_bytes());
    }
    for _ in 0..72_000 {
        pcm.extend_from_slice(&s_b.to_le_bytes());
    }
    let data_size = pcm.len();
    let riff_size = 4 + 24 + 8 + data_size;
    let mut wav = Vec::with_capacity(8 + riff_size);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(riff_size as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&48_000u32.to_le_bytes());
    wav.extend_from_slice(&(48_000u32 * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data_size as u32).to_le_bytes());
    wav.extend_from_slice(&pcm);
    fs::write(&wav_path, wav).unwrap();

    let (backend, control) = NoopAudioBackend::new_test_controlled();
    let mut ctrl = DesktopController::with_audio_backend(Box::new(backend));

    // Verify SmartLoop audition Loop defaults to true (matching Sequencer.playLoop()).
    assert!(ctrl.audition_loop_enabled());

    ctrl.bus_form.id = "music".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();

    ctrl.sound_form.kind_index = SOUND_KIND_SMART_LOOP_INDEX;
    ctrl.sound_form.id = "score".to_string();
    ctrl.sound_form.bus_id = "music".to_string();
    ctrl.sound_form.stem = "score".to_string();
    ctrl.sound_form.source_path = wav_path.to_string_lossy().into_owned();
    ctrl.sound_form.smart_loop_bpm = "120".to_string();
    ctrl.sound_form.smart_loop_beats_per_bar = "4".to_string();
    // 500 ms crossfade matches bridge duration (24,000 frames @ 48 kHz).
    ctrl.sound_form.smart_loop_crossfade = "500".to_string();
    ctrl.sound_form
        .smart_loop_regions
        .insert("A".to_string(), SmartLoopRegion::from_samples(0, 48_000));
    ctrl.sound_form.smart_loop_regions.insert(
        "A_TO_B".to_string(),
        SmartLoopRegion::from_samples(48_000, 72_000),
    );
    ctrl.sound_form
        .smart_loop_transition_regions
        .insert("A_TO_B".to_string());
    ctrl.sound_form.smart_loop_regions.insert(
        "B".to_string(),
        SmartLoopRegion::from_samples(72_000, 144_000),
    );
    ctrl.save_sound();

    // 1. Live A -> A_TO_B -> B with 500 ms crossfade: zero silence drop at A_TO_B -> B!
    ctrl.pick_audition_bridge_region("A_TO_B");
    ctrl.set_audition_quantize_mode_index(AUDITION_QUANTIZE_IMMEDIATE_INDEX);
    ctrl.audition_active_smart_loop_region("A");
    let _ = control.advance_frames(512);
    ctrl.audition_active_smart_loop_region("B");
    let rendered = control.advance_frames(26_000);
    assert_eq!(
        ctrl.audition_status().active_region_id.as_deref(),
        Some("B")
    );
    assert!(
        rendered.iter().all(|&s| s > 0.25),
        "silence dip in live A -> A_TO_B -> B; min={}",
        rendered.iter().copied().fold(f32::INFINITY, f32::min)
    );
    assert!(
        (rendered[24_000] - 0.8).abs() < 0.02,
        "expected B to enter at full unity 0.8, got {}",
        rendered[24_000]
    );

    // 2. Starting stopped via bridge A_TO_B -> B with crossfade configured: ZERO silence drop at B!
    ctrl.stop_audition();
    ctrl.audition_smart_loop_transition("score", "B", Some("A_TO_B"), true)
        .unwrap();
    let _ = control.advance_frames(512);
    let from_stopped = control.advance_frames(26_000);
    assert_eq!(
        ctrl.audition_status().active_region_id.as_deref(),
        Some("B")
    );
    assert!(
        from_stopped.iter().all(|&s| s > 0.4),
        "silence dip in stopped A_TO_B -> B; min={}",
        from_stopped.iter().copied().fold(f32::INFINITY, f32::min)
    );
    assert!(
        (from_stopped[24_000] - 0.8).abs() < 0.02,
        "expected B after bridge from stopped to enter at unity 0.8, got {}",
        from_stopped[24_000]
    );

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn m10_2d_shutdown_stop_audition_releases_active_and_finished_stream_handles() {
    let temp_dir = temp_dir("m10_2d_shutdown_teardown");
    let wav_path = temp_dir.join("ping.wav");
    let frames = 2_400usize; // 50 ms @ 48 kHz mono 16-bit PCM
    let mut pcm = Vec::with_capacity(frames * 2);
    let sample = (0.4_f32 * 32_768.0).round() as i16;
    for _ in 0..frames {
        pcm.extend_from_slice(&sample.to_le_bytes());
    }
    let data_size = pcm.len();
    let riff_size = 4 + 24 + 8 + data_size;
    let mut wav = Vec::with_capacity(8 + riff_size);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(riff_size as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&48_000u32.to_le_bytes());
    wav.extend_from_slice(&(48_000u32 * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data_size as u32).to_le_bytes());
    wav.extend_from_slice(&pcm);
    fs::write(&wav_path, wav).unwrap();

    let (backend, control) = NoopAudioBackend::new_test_controlled();
    let mut ctrl = DesktopController::with_audio_backend(Box::new(backend));

    ctrl.bus_form.id = "sfx".to_string();
    ctrl.bus_form.gain = "1.0".to_string();
    ctrl.save_bus();

    ctrl.sound_form.kind_index = 0; // Leaf
    ctrl.sound_form.id = "ping".to_string();
    ctrl.sound_form.bus_id = "sfx".to_string();
    ctrl.sound_form.stem = "ping".to_string();
    ctrl.sound_form.source_path = wav_path.to_string_lossy().into_owned();
    ctrl.sound_form.is_loop = false;
    ctrl.save_sound();
    ctrl.has_unsaved_changes = false;

    // Case 1: close while audio is actively playing.
    ctrl.audition_sound("ping", None).unwrap();
    let _ = control.advance_frames(256);
    assert!(ctrl.has_active_audio_stream());
    assert!(ctrl.audition_status().is_playing);
    assert!(ctrl.request_close_window());
    ctrl.stop_audition();
    assert!(!ctrl.has_active_audio_stream());
    assert!(!ctrl.audition_status().is_playing);

    // Case 2: close after natural EOF without pressing Stop (stream handle still retained).
    ctrl.audition_sound("ping", None).unwrap();
    let _ = control.advance_frames(frames + 512);
    assert!(!ctrl.audition_status().is_playing);
    assert!(ctrl.has_active_audio_stream());
    ctrl.stop_audition();
    assert!(!ctrl.has_active_audio_stream());

    let _ = fs::remove_dir_all(&temp_dir);
}
