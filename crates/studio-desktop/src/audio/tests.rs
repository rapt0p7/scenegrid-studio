//! Unit tests for WAV decoding, musical beat grids, real-time `PlaybackCursor`,
//! bounded chunked callback rendering, and lock-free region token telemetry.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use cpal::Sample;
use studio_core::operations::{GridDivision, SmartLoopOffsetMode};

use super::AuditionError;
use super::backend::{
    AudioOutputBackend, CpalAudioBackend, NoopAudioBackend, render_typed_chunked,
};
use super::cursor::{
    ActiveVoice, BackendPlaybackState, BridgeFollowup, PendingRegionTransition, PlaybackCursor,
    PlaybackRegion, PlaybackRequest, QueuedTransitionCommand, REGION_NONE, RegionIdTable,
    RegionToken, SmartLoopPlaybackSpec, assert_rt_types_drop_free,
};
use super::decoder::{
    DecodedPcmAudio, KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, KSDATAFORMAT_SUBTYPE_PCM,
    WAVE_FORMAT_EXTENSIBLE, WAVE_FORMAT_IEEE_FLOAT, WAVE_FORMAT_PCM, decode_wav_to_pcm,
};
use super::grid::{
    AuditionQuantizeMode, MusicalGridConfig, MusicalPosition, compute_beat_grid_markers,
    compute_next_quantized_frame, frame_to_musical_position,
};

fn build_wav(
    audio_format: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    data: &[u8],
    extra_junk: Option<&[u8]>,
) -> Vec<u8> {
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);

    let mut body = Vec::new();
    body.extend_from_slice(b"WAVE");

    if let Some(junk) = extra_junk {
        body.extend_from_slice(b"JUNK");
        body.extend_from_slice(&(junk.len() as u32).to_le_bytes());
        body.extend_from_slice(junk);
        if junk.len() % 2 == 1 {
            body.push(0);
        }
    }

    body.extend_from_slice(b"fmt ");
    body.extend_from_slice(&16u32.to_le_bytes());
    body.extend_from_slice(&audio_format.to_le_bytes());
    body.extend_from_slice(&channels.to_le_bytes());
    body.extend_from_slice(&sample_rate.to_le_bytes());
    body.extend_from_slice(&byte_rate.to_le_bytes());
    body.extend_from_slice(&block_align.to_le_bytes());
    body.extend_from_slice(&bits_per_sample.to_le_bytes());

    body.extend_from_slice(b"data");
    body.extend_from_slice(&(data.len() as u32).to_le_bytes());
    body.extend_from_slice(data);
    if data.len() % 2 == 1 {
        body.push(0);
    }

    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn build_extensible_wav(
    subformat: [u8; 16],
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    data: &[u8],
) -> Vec<u8> {
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);

    let mut fmt = vec![0u8; 40];
    fmt[0..2].copy_from_slice(&WAVE_FORMAT_EXTENSIBLE.to_le_bytes());
    fmt[2..4].copy_from_slice(&channels.to_le_bytes());
    fmt[4..8].copy_from_slice(&sample_rate.to_le_bytes());
    fmt[8..12].copy_from_slice(&byte_rate.to_le_bytes());
    fmt[12..14].copy_from_slice(&block_align.to_le_bytes());
    fmt[14..16].copy_from_slice(&bits_per_sample.to_le_bytes());
    fmt[16..18].copy_from_slice(&22u16.to_le_bytes());
    fmt[18..20].copy_from_slice(&bits_per_sample.to_le_bytes());
    fmt[24..40].copy_from_slice(&subformat);

    let mut body = Vec::new();
    body.extend_from_slice(b"WAVE");
    body.extend_from_slice(b"fmt ");
    body.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
    body.extend_from_slice(&fmt);
    body.extend_from_slice(b"data");
    body.extend_from_slice(&(data.len() as u32).to_le_bytes());
    body.extend_from_slice(data);

    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn constant_audio(
    value: f32,
    channels: u16,
    sample_rate: u32,
    frames: u64,
) -> Arc<DecodedPcmAudio> {
    Arc::new(DecodedPcmAudio {
        samples: vec![value; frames as usize * usize::from(channels)],
        channels,
        sample_rate,
        frame_count: frames,
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "test fixture helper forwarding flat SmartLoop bounds to SmartLoopPlaybackSpec"
)]
fn smart_loop_region(
    table: &mut RegionIdTable,
    region_id: &str,
    start_sample: f64,
    end_sample: f64,
    pre_entry_ms: f64,
    tail_ms: f64,
    sample_rate: u32,
    frame_count: u64,
) -> PlaybackRegion {
    let token = table
        .intern(region_id)
        .expect("region table should intern test region ID");
    PlaybackRegion::from_smart_loop(
        token,
        region_id,
        SmartLoopPlaybackSpec {
            start_sample,
            end_sample,
            pre_entry_ms,
            tail_ms,
            sample_rate,
            frame_count,
        },
    )
    .expect("valid test SmartLoop region")
}

#[test]
fn decodes_8_16_24_32_pcm_and_32_float_with_odd_junk_chunk() {
    // 8-bit unsigned: 0 -> -1.0, 128 -> 0.0, 255 -> ~0.992
    let wav8 = build_wav(WAVE_FORMAT_PCM, 1, 48_000, 8, &[0, 128, 255], Some(b"abc"));
    let p8 = decode_wav_to_pcm(&wav8).expect("8-bit PCM should decode");
    assert_eq!(p8.frame_count, 3);
    assert!((p8.samples[0] + 1.0).abs() < 1e-4);
    assert!(p8.samples[1].abs() < 1e-4);
    assert!((p8.samples[2] - 127.0 / 128.0).abs() < 1e-4);

    // 16-bit signed: -32768, 0, 16384
    let mut d16 = Vec::new();
    for s in [i16::MIN, 0, 16_384] {
        d16.extend_from_slice(&s.to_le_bytes());
    }
    let wav16 = build_wav(WAVE_FORMAT_PCM, 1, 44_100, 16, &d16, Some(b"odd!"));
    let p16 = decode_wav_to_pcm(&wav16).expect("16-bit PCM should decode");
    assert!((p16.samples[0] + 1.0).abs() < 1e-4);
    assert!(p16.samples[1].abs() < 1e-6);
    assert!((p16.samples[2] - 0.5).abs() < 1e-4);

    // 24-bit signed: -8388608, 0, 4194304
    let d24 = [0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40];
    let wav24 = build_wav(WAVE_FORMAT_PCM, 1, 48_000, 24, &d24, None);
    let p24 = decode_wav_to_pcm(&wav24).expect("24-bit PCM should decode");
    assert!((p24.samples[0] + 1.0).abs() < 1e-5);
    assert!(p24.samples[1].abs() < 1e-6);
    assert!((p24.samples[2] - 0.5).abs() < 1e-5);

    // 32-bit signed: i32::MIN, 0, 1073741824
    let mut d32 = Vec::new();
    for s in [i32::MIN, 0, i32::MAX / 2 + 1] {
        d32.extend_from_slice(&s.to_le_bytes());
    }
    let wav32 = build_wav(WAVE_FORMAT_PCM, 1, 48_000, 32, &d32, None);
    let p32 = decode_wav_to_pcm(&wav32).expect("32-bit PCM should decode");
    assert!((p32.samples[0] + 1.0).abs() < 1e-6);
    assert!(p32.samples[1].abs() < 1e-6);
    assert!((p32.samples[2] - 0.5).abs() < 1e-5);

    // 32-bit IEEE float including NaN/Inf sanitization and clamping
    let mut df = Vec::new();
    for s in [-2.0_f32, 0.25, f32::NAN, f32::INFINITY, 2.0] {
        df.extend_from_slice(&s.to_le_bytes());
    }
    let wavf = build_wav(WAVE_FORMAT_IEEE_FLOAT, 1, 48_000, 32, &df, None);
    let pf = decode_wav_to_pcm(&wavf).expect("32-bit IEEE float should decode");
    assert_eq!(pf.samples, vec![-1.0, 0.25, 0.0, 0.0, 1.0]);
}

#[test]
fn decodes_extensible_pcm_and_ieee_float() {
    let mut pcm_data = Vec::new();
    for s in [16_384_i16, -16_384] {
        pcm_data.extend_from_slice(&s.to_le_bytes());
    }
    let ext_pcm = build_extensible_wav(KSDATAFORMAT_SUBTYPE_PCM, 2, 48_000, 16, &pcm_data);
    let p = decode_wav_to_pcm(&ext_pcm).expect("extensible PCM should decode");
    assert_eq!(p.channels, 2);
    assert_eq!(p.frame_count, 1);
    assert!((p.samples[0] - 0.5).abs() < 1e-4);
    assert!((p.samples[1] + 0.5).abs() < 1e-4);

    let mut flt_data = Vec::new();
    for s in [0.75_f32, -0.25] {
        flt_data.extend_from_slice(&s.to_le_bytes());
    }
    let ext_flt = build_extensible_wav(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, 2, 44_100, 32, &flt_data);
    let pf = decode_wav_to_pcm(&ext_flt).expect("extensible float should decode");
    assert_eq!(pf.samples, vec![0.75, -0.25]);
}

#[test]
fn rejects_corrupt_truncated_and_unsupported_wavs_without_panicking() {
    std::assert_matches!(
        decode_wav_to_pcm(b""),
        Err(AuditionError::InvalidWavHeader(_))
    );
    std::assert_matches!(
        decode_wav_to_pcm(b"NOT_A_WAV_FILE_1234"),
        Err(AuditionError::InvalidWavHeader(_))
    );

    let adpcm = build_wav(0x0011, 1, 44_100, 4, &[0u8; 16], None);
    std::assert_matches!(
        decode_wav_to_pcm(&adpcm),
        Err(AuditionError::UnsupportedWavFormat(_))
    );

    let mut truncated = build_wav(WAVE_FORMAT_PCM, 1, 48_000, 16, &[0u8; 32], None);
    truncated.truncate(truncated.len() - 6);
    std::assert_matches!(
        decode_wav_to_pcm(&truncated),
        Err(AuditionError::TruncatedOrMalformedWav(_))
    );

    let unaligned = build_wav(WAVE_FORMAT_PCM, 2, 48_000, 16, &[0u8; 6], None);
    std::assert_matches!(
        decode_wav_to_pcm(&unaligned),
        Err(AuditionError::TruncatedOrMalformedWav(_))
    );

    let unknown_guid = [0xAA; 16];
    let bad_ext = build_extensible_wav(unknown_guid, 2, 48_000, 16, &[0u8; 8]);
    std::assert_matches!(
        decode_wav_to_pcm(&bad_ext),
        Err(AuditionError::UnsupportedWavFormat(_))
    );
}

#[test]
fn computes_musical_positions_and_quantization_across_sample_rates_and_ppqns() {
    // 120 BPM @ 48 kHz => 24,000 frames/beat, 96,000 frames/bar (4/4)
    let g48 = MusicalGridConfig::new(120.0, 4, 960, 48_000).unwrap();
    assert_eq!(
        frame_to_musical_position(0, &g48),
        MusicalPosition {
            bar: 1,
            beat: 1,
            tick: 0
        }
    );
    assert_eq!(
        frame_to_musical_position(24_000, &g48),
        MusicalPosition {
            bar: 1,
            beat: 2,
            tick: 0
        }
    );
    assert_eq!(
        frame_to_musical_position(36_000, &g48),
        MusicalPosition {
            bar: 1,
            beat: 2,
            tick: 480
        }
    );
    assert_eq!(
        frame_to_musical_position(96_000, &g48),
        MusicalPosition {
            bar: 2,
            beat: 1,
            tick: 0
        }
    );
    assert_eq!(
        frame_to_musical_position(36_000, &g48).format_bar_beat_tick(),
        "Bar 1.2.480"
    );

    // 44.1 kHz @ 120 BPM => 22,050 frames/beat, PPQN 480
    let g44 = MusicalGridConfig::new(120.0, 4, 480, 44_100).unwrap();
    assert_eq!(
        frame_to_musical_position(22_050, &g44),
        MusicalPosition {
            bar: 1,
            beat: 2,
            tick: 0
        }
    );
    assert_eq!(
        frame_to_musical_position(22_050 + 11_025, &g44),
        MusicalPosition {
            bar: 1,
            beat: 2,
            tick: 240
        }
    );

    // Quantization modes from mid-beat frame 10_000 in region ending at 200_000
    assert_eq!(
        compute_next_quantized_frame(10_000, 200_000, AuditionQuantizeMode::Immediate, Some(&g48)),
        10_000
    );
    assert_eq!(
        compute_next_quantized_frame(10_000, 200_000, AuditionQuantizeMode::NextBeat, Some(&g48)),
        24_000
    );
    assert_eq!(
        compute_next_quantized_frame(10_000, 200_000, AuditionQuantizeMode::NextBar, Some(&g48)),
        96_000
    );
    assert_eq!(
        compute_next_quantized_frame(
            10_000,
            200_000,
            AuditionQuantizeMode::NextGridDivision(GridDivision::Quarter),
            Some(&g48)
        ),
        24_000
    );
    assert_eq!(
        compute_next_quantized_frame(
            10_000,
            200_000,
            AuditionQuantizeMode::NextGridDivision(GridDivision::Eighth),
            Some(&g48)
        ),
        12_000
    );
    assert_eq!(
        compute_next_quantized_frame(
            10_000,
            200_000,
            AuditionQuantizeMode::NextGridDivision(GridDivision::Sixteenth),
            Some(&g48)
        ),
        12_000
    );
    assert_eq!(
        compute_next_quantized_frame(
            10_000,
            200_000,
            AuditionQuantizeMode::NextGridDivision(GridDivision::ThirtySecond),
            Some(&g48)
        ),
        12_000
    );
    assert_eq!(
        compute_next_quantized_frame(
            1_000,
            200_000,
            AuditionQuantizeMode::NextGridDivision(GridDivision::ThirtySecond),
            Some(&g48)
        ),
        3_000
    );
    assert_eq!(
        compute_next_quantized_frame(10_000, 200_000, AuditionQuantizeMode::RegionEnd, Some(&g48)),
        200_000
    );
    // None grid falls back to current_frame
    assert_eq!(
        compute_next_quantized_frame(10_000, 200_000, AuditionQuantizeMode::NextBar, None),
        10_000
    );
    // Clamps to region_end_frame if next bar lies beyond the region
    assert_eq!(
        compute_next_quantized_frame(10_000, 50_000, AuditionQuantizeMode::NextBar, Some(&g48)),
        50_000
    );
}

#[test]
fn beat_grid_markers_fall_back_to_bars_and_decimate_long_files() {
    let g = MusicalGridConfig::new(120.0, 4, 960, 48_000).unwrap();
    // 2 bars = 192,000 frames => 9 beat markers
    let beats = compute_beat_grid_markers(192_000, &g, 64);
    assert_eq!(beats.len(), 9);
    assert!(beats[0].is_bar && beats[0].bar_number == 1 && beats[0].position == 0.0);
    assert_eq!(beats[0].frame, 0);
    assert!(!beats[1].is_bar && beats[1].beat_number == 2);
    assert!(beats[4].is_bar && beats[4].bar_number == 2);
    assert!(beats[8].is_bar && beats[8].bar_number == 3 && (beats[8].position - 1.0).abs() < 1e-6);

    // 20 bars = 1,920,000 frames with max_markers = 32 => bars only (21 markers <= 32)
    let bars_only = compute_beat_grid_markers(1_920_000, &g, 32);
    assert_eq!(bars_only.len(), 21);
    assert!(bars_only.iter().all(|m| m.is_bar));

    // 200 bars with max_markers = 16 => decimated bars, strictly <= max_markers
    let decimated = compute_beat_grid_markers(19_200_000, &g, 16);
    assert!(!decimated.is_empty() && decimated.len() <= 16);
    assert!(decimated.iter().all(|m| m.is_bar));
    assert!(decimated[1].bar_number - decimated[0].bar_number >= 16);
}

#[test]
fn playback_cursor_smart_loop_pre_entry_loop_and_one_shot_tail() {
    // 1000-frame mono asset where region [200..600) has pre_entry (100 frames) and tail (150 frames).
    // Marker amplitudes uniquely identify segments.
    let mut samples = vec![0.0_f32; 1000];
    samples[100..200].fill(0.25); // pre-entry
    samples[200..600].fill(0.5); // core loop body
    samples[600..750].fill(0.75); // tail
    let audio = Arc::new(DecodedPcmAudio {
        samples,
        channels: 1,
        sample_rate: 1_000,
        frame_count: 1_000,
    });

    let mut table = RegionIdTable::empty();
    let region = smart_loop_region(
        &mut table, "verse", 200.0, 600.0, 100.0, 150.0, 1_000, 1_000,
    );
    assert_eq!(region.entry_frame(), 100);
    assert_eq!(region.one_shot_end_frame(), 750);

    // Looped: plays pre-entry once (100..200), then loops [200..600) without entering tail.
    let vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut loop_cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio: audio.clone(),
            region,
            looped: true,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        },
        1_000,
        1,
        vol,
    )
    .unwrap();
    let mut out = vec![0.0_f32; 900];
    loop_cursor.render_f32(&mut out);
    assert!(loop_cursor.shared_state().snapshot().is_playing);
    assert!((out[50] - 0.25).abs() < 1e-4, "should play pre-entry first");
    assert!((out[250] - 0.5).abs() < 1e-4, "should play loop body");
    assert!(
        (out[700] - 0.5).abs() < 1e-4,
        "looped wrap should stay in core body and skip tail"
    );

    // One-shot: plays [100..750) including tail, then stops cleanly.
    let vol2 = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut shot_cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio,
            region,
            looped: false,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        },
        1_000,
        1,
        vol2,
    )
    .unwrap();
    let mut shot_out = vec![0.0_f32; 750];
    shot_cursor.render_f32(&mut shot_out);
    assert!((shot_out[50] - 0.25).abs() < 1e-4);
    assert!((shot_out[300] - 0.5).abs() < 1e-4);
    assert!(
        (shot_out[550] - 0.75).abs() < 1e-4,
        "one-shot should play tail"
    );
    assert!(!shot_cursor.shared_state().snapshot().is_playing);
    assert_eq!(shot_out[749], 0.0);
}

#[test]
fn playback_cursor_executes_quantized_transition_direct_and_with_bridge() {
    // 1000 Hz test audio: A=[0..400)=0.2, BRIDGE=[400..500)=0.5, B=[500..900)=0.9
    let mut samples = vec![0.0_f32; 1000];
    samples[0..400].fill(0.2);
    samples[400..500].fill(0.5);
    samples[500..900].fill(0.9);
    let audio = Arc::new(DecodedPcmAudio {
        samples,
        channels: 1,
        sample_rate: 1_000,
        frame_count: 1_000,
    });

    // 120 BPM @ 1000 Hz => 500 frames/beat; 240 BPM => 250 frames/beat
    let grid = MusicalGridConfig::new(240.0, 4, 960, 1_000).unwrap();
    let mut table = RegionIdTable::empty();
    let region_a = smart_loop_region(&mut table, "a", 0.0, 400.0, 0.0, 0.0, 1_000, 1_000);
    let bridge = smart_loop_region(&mut table, "bridge", 400.0, 500.0, 0.0, 0.0, 1_000, 1_000);
    let region_b = smart_loop_region(&mut table, "b", 500.0, 900.0, 0.0, 0.0, 1_000, 1_000);

    let vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio: audio.clone(),
            region: region_a,
            looped: true,
            gain: 1.0,
            grid: Some(grid),
            initial_transition: None,
        },
        1_000,
        1,
        vol,
    )
    .unwrap();

    // Advance 100 frames into region A
    let mut buf = vec![0.0_f32; 100];
    cursor.render_f32(&mut buf);

    // Queue direct NextBeat transition -> trigger at frame 250
    let trigger = cursor
        .queue_region_transition(PendingRegionTransition {
            target_region: region_b,
            bridge_region: None,
            quantize: AuditionQuantizeMode::NextBeat,
            looped: true,
            crossfade_ms: 0.0,
            offset_mode: None,
        })
        .unwrap();
    assert_eq!(trigger, 250);
    assert_eq!(
        table.resolve(cursor.shared_state().snapshot().queued_region_token),
        Some("b")
    );

    // Render 140 frames (up to frame 240) -> still in A
    let mut pre = vec![0.0_f32; 140];
    cursor.render_f32(&mut pre);
    assert_eq!(table.resolve(cursor.active_region_token()), Some("a"));
    assert!((pre[139] - 0.2).abs() < 1e-4);

    // Render 60 frames (crosses 250) -> switched into B and telemetry cleared
    let mut post = vec![0.0_f32; 60];
    cursor.render_f32(&mut post);
    assert_eq!(table.resolve(cursor.active_region_token()), Some("b"));
    assert!((post[50] - 0.9).abs() < 1e-4);
    assert_eq!(
        cursor.shared_state().snapshot().pending_transition_frame,
        None
    );
    assert_eq!(cursor.shared_state().snapshot().queued_region_token, None);

    // Bridge transition: A -> bridge (played once) -> B
    let vol2 = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut bridged = PlaybackCursor::new(
        PlaybackRequest {
            audio,
            region: region_a,
            looped: true,
            gain: 1.0,
            grid: Some(grid),
            initial_transition: None,
        },
        1_000,
        1,
        vol2,
    )
    .unwrap();
    let mut b_buf = vec![0.0_f32; 100];
    bridged.render_f32(&mut b_buf);
    let t2 = bridged
        .queue_region_transition(PendingRegionTransition {
            target_region: region_b,
            bridge_region: Some(bridge),
            quantize: AuditionQuantizeMode::RegionEnd,
            looped: true,
            crossfade_ms: 0.0,
            offset_mode: None,
        })
        .unwrap();
    assert_eq!(t2, 400);

    let mut until_bridge = vec![0.0_f32; 350];
    bridged.render_f32(&mut until_bridge);
    assert_eq!(table.resolve(bridged.active_region_token()), Some("bridge"));
    assert!((until_bridge[349] - 0.5).abs() < 1e-4);

    let mut into_target = vec![0.0_f32; 100];
    bridged.render_f32(&mut into_target);
    assert_eq!(table.resolve(bridged.active_region_token()), Some("b"));
    assert!((into_target[99] - 0.9).abs() < 1e-4);
}

#[test]
fn playback_cursor_resamples_maps_channels_and_applies_live_volume() {
    // Mono 44.1 kHz constant 1.0 -> Stereo 48 kHz
    let mono_audio = constant_audio(1.0, 1, 44_100, 16_000);
    let vol = Arc::new(AtomicU32::new(0.5_f32.to_bits()));
    let region = PlaybackRegion::full_track(16_000).unwrap();
    let mut cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio: mono_audio,
            region,
            looped: false,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        },
        48_000,
        2,
        Arc::clone(&vol),
    )
    .unwrap();

    let mut stereo = vec![0.0_f32; 1_000 * 2];
    cursor.render_f32(&mut stereo);
    // Past 2ms start ramp (96 frames), stereo L/R match 0.5
    assert!((stereo[400 * 2] - 0.5).abs() < 1e-4);
    assert!((stereo[400 * 2 + 1] - 0.5).abs() < 1e-4);
    // Start ramp begins near 0.0
    assert!(stereo[0].abs() < 1e-4);

    // Live atomic volume change ramps smoothly via ~18 ms one-pole filter and converges to 0.25
    vol.store(0.25_f32.to_bits(), Ordering::Release);
    let mut stereo2 = vec![0.0_f32; 6_000 * 2];
    cursor.render_f32(&mut stereo2);
    assert!(stereo2[0] > 0.49 && stereo2[0] < 0.5);
    assert!((stereo2[5_999 * 2] - 0.25).abs() < 2e-3);

    // Stereo 48 kHz [1.0, -0.5] -> Mono 44.1 kHz averages to 0.25
    let mut st_samples = Vec::with_capacity(4_800 * 2);
    for _ in 0..4_800 {
        st_samples.push(1.0);
        st_samples.push(-0.5);
    }
    let stereo_audio = Arc::new(DecodedPcmAudio {
        samples: st_samples,
        channels: 2,
        sample_rate: 48_000,
        frame_count: 4_800,
    });
    let vol_mono = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut mono_cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio: stereo_audio,
            region: PlaybackRegion::full_track(4_800).unwrap(),
            looped: false,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        },
        44_100,
        1,
        vol_mono,
    )
    .unwrap();
    let mut mono_out = vec![0.0_f32; 500];
    mono_cursor.render_f32(&mut mono_out);
    assert!((mono_out[250] - 0.25).abs() < 1e-4);
}

#[test]
fn volume_smoothing_eliminates_zipper_noise_on_abrupt_jump() {
    let audio = constant_audio(1.0, 1, 48_000, 12_000);
    let vol = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
    let mut cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio,
            region: PlaybackRegion::full_track(12_000).unwrap(),
            looped: false,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        },
        48_000,
        1,
        Arc::clone(&vol),
    )
    .unwrap();

    // Advance past the 2 ms start ramp while muted.
    let mut warmup = vec![0.0_f32; 512];
    cursor.render_f32(&mut warmup);
    assert!(warmup.iter().all(|&s| s.abs() < 1e-6));

    // Jump volume abruptly from 0.0 -> 1.0 mid-stream.
    vol.store(1.0_f32.to_bits(), Ordering::Release);
    let mut out = vec![0.0_f32; 4_800];
    cursor.render_f32(&mut out);

    let max_delta = out
        .array_windows::<2>()
        .map(|&[a, b]| (b - a).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_delta <= 0.002,
        "expected bounded sample delta <= 0.002, got {max_delta}"
    );
    assert!(
        out[out.len() - 1] > 0.99,
        "expected volume to converge > 0.99 within 100 ms, got {}",
        out[out.len() - 1]
    );
}

#[test]
fn smart_loop_transition_performs_full_duration_equal_power_dual_voice_crossfade() {
    // Region A [0..48_000) = 0.4, Region B [48_000..96_000) = 0.8 at 48 kHz.
    let mut samples = Vec::with_capacity(96_000);
    samples.resize(48_000, 0.4_f32);
    samples.resize(96_000, 0.8_f32);
    let audio = Arc::new(DecodedPcmAudio {
        samples,
        channels: 1,
        sample_rate: 48_000,
        frame_count: 96_000,
    });
    let mut table = RegionIdTable::empty();
    let region_a = smart_loop_region(&mut table, "a", 0.0, 48_000.0, 0.0, 0.0, 48_000, 96_000);
    let region_b = smart_loop_region(
        &mut table, "b", 48_000.0, 96_000.0, 0.0, 0.0, 48_000, 96_000,
    );
    let vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio,
            region: region_a,
            looped: true,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        },
        48_000,
        1,
        vol,
    )
    .unwrap();

    // Warm up past start ramp.
    let mut warmup = vec![0.0_f32; 512];
    cursor.render_f32(&mut warmup);

    // Queue immediate 250 ms crossfade (12,000 frames at 48 kHz).
    cursor
        .queue_region_transition(PendingRegionTransition {
            target_region: region_b,
            bridge_region: None,
            quantize: AuditionQuantizeMode::Immediate,
            looped: true,
            crossfade_ms: 250.0,
            offset_mode: None,
        })
        .unwrap();

    let mut xfade_buf = vec![0.0_f32; 13_000];
    cursor.render_f32(&mut xfade_buf);

    // Quarter fade (t = 0.25, frame 3_000): 0.4 * cos(pi/8) + 0.8 * sin(pi/8)
    let q_angle = 0.25_f32 * std::f32::consts::FRAC_PI_2;
    let expected_q = 0.4_f32 * q_angle.cos() + 0.8_f32 * q_angle.sin();
    assert!(
        (xfade_buf[3_000] - expected_q).abs() < 1e-2,
        "expected quarter-fade {expected_q}, got {}",
        xfade_buf[3_000]
    );

    // Midpoint (t = 0.5, frame 6_000): (0.4 + 0.8) * FRAC_1_SQRT_2
    let expected_mid = (0.4_f32 + 0.8_f32) * std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (xfade_buf[6_000] - expected_mid).abs() < 1e-2,
        "expected equal-power midpoint {expected_mid}, got {}",
        xfade_buf[6_000]
    );

    // Near end (frame 11_500 / 240 ms) still blending smoothly between A and B.
    let late_angle = (11_500.0_f32 / 12_000.0_f32) * std::f32::consts::FRAC_PI_2;
    let expected_late = 0.4_f32 * late_angle.cos() + 0.8_f32 * late_angle.sin();
    assert!(
        (xfade_buf[11_500] - expected_late).abs() < 1e-2,
        "expected late-fade {expected_late}, got {}",
        xfade_buf[11_500]
    );

    // Past 250 ms (frame 12_500) settled at region B (0.8).
    assert!((xfade_buf[12_500] - 0.8).abs() < 1e-4);
}

#[test]
fn bridged_transition_a_to_b_no_silence_and_console_0_4_0_parity() {
    // 48 kHz mono: A [0..48_000)=0.3, bridge [48_000..72_000)=0.5, B [72_000..120_000)=0.8
    let sr = 48_000u32;
    let total = 120_000usize;
    let mut samples = Vec::with_capacity(total);
    samples.resize(48_000, 0.3_f32);
    samples.resize(72_000, 0.5_f32);
    samples.resize(120_000, 0.8_f32);
    let audio = Arc::new(DecodedPcmAudio {
        samples,
        channels: 1,
        sample_rate: sr,
        frame_count: total as u64,
    });

    let mut table = RegionIdTable::empty();
    let a = smart_loop_region(&mut table, "a", 0.0, 48_000.0, 0.0, 0.0, sr, total as u64);
    let bridge = smart_loop_region(
        &mut table,
        "bridge",
        48_000.0,
        72_000.0,
        0.0,
        0.0,
        sr,
        total as u64,
    );
    let b = smart_loop_region(
        &mut table,
        "b",
        72_000.0,
        120_000.0,
        0.0,
        0.0,
        sr,
        total as u64,
    );
    let grid = MusicalGridConfig::new(120.0, 4, 960, sr).unwrap();

    // Case 1: crossfade_ms = 500 ms == bridge duration (24,000 frames)
    let vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio: Arc::clone(&audio),
            region: a,
            looped: true,
            gain: 1.0,
            grid: Some(grid),
            initial_transition: None,
        },
        sr,
        1,
        vol,
    )
    .unwrap();
    let mut warmup = vec![0.0_f32; 512];
    cursor.render_f32(&mut warmup);

    cursor
        .queue_region_transition(PendingRegionTransition {
            target_region: b,
            bridge_region: Some(bridge),
            quantize: AuditionQuantizeMode::Immediate,
            looped: true,
            crossfade_ms: 500.0,
            offset_mode: None,
        })
        .unwrap();

    let mut out = vec![0.0_f32; 26_000];
    cursor.render_f32(&mut out);
    assert_eq!(table.resolve(cursor.active_region_token()), Some("b"));
    // Zero silence gap anywhere during A -> bridge -> B!
    assert!(
        out.iter().all(|&s| s > 0.25),
        "unexpected silence dip in bridged transition; min={}",
        out.iter().copied().fold(f32::INFINITY, f32::min)
    );
    // Midpoint of bridge (12,000 frames): equal-power A(0.3) + bridge(0.5)
    let expected_mid = (0.3_f32 + 0.5_f32) * std::f32::consts::FRAC_1_SQRT_2;
    assert!((out[12_000] - expected_mid).abs() < 1e-2);
    // Very first frame of B (frame 24,000) enters at FULL UNITY GAIN (0.8), NOT 0.0!
    assert!(
        (out[24_000] - 0.8).abs() < 1e-2,
        "expected B to enter at unity 0.8, got {}",
        out[24_000]
    );

    // Case 2: 3-voice overlap where crossfade (500 ms = 24,000) > bridge (200 ms = 9,600)
    let short_bridge = smart_loop_region(
        &mut table,
        "bridge_short",
        48_000.0,
        57_600.0,
        0.0,
        0.0,
        sr,
        total as u64,
    );
    let vol2 = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut cursor3 = PlaybackCursor::new(
        PlaybackRequest {
            audio: Arc::clone(&audio),
            region: a,
            looped: true,
            gain: 1.0,
            grid: Some(grid),
            initial_transition: None,
        },
        sr,
        1,
        vol2,
    )
    .unwrap();
    cursor3.render_f32(&mut warmup);
    cursor3
        .queue_region_transition(PendingRegionTransition {
            target_region: b,
            bridge_region: Some(short_bridge),
            quantize: AuditionQuantizeMode::Immediate,
            looped: true,
            crossfade_ms: 500.0,
            offset_mode: None,
        })
        .unwrap();
    let mut out3 = vec![0.0_f32; 26_000];
    cursor3.render_f32(&mut out3);
    assert!(
        out3.iter().all(|&s| s > 0.25),
        "unexpected silence dip in 3-voice overlap; min={}",
        out3.iter().copied().fold(f32::INFINITY, f32::min)
    );
    // At frame 12,000 (past bridge end 9,600, still inside A's 24,000-frame fade-out!):
    // A is still fading out (cos(pi/4) * 0.3) while B plays at unity (0.8)!
    let expected_3v = (0.3_f32 * std::f32::consts::FRAC_1_SQRT_2 + 0.8_f32).clamp(-1.0, 1.0);
    assert!(
        (out3[12_000] - expected_3v).abs() < 2e-2,
        "expected 3-voice overlap {expected_3v} at frame 12,000, got {}",
        out3[12_000]
    );
    assert!((out3[25_000] - 0.8).abs() < 1e-2);

    // Case 3: preEntry > 0 and tail > 0 on bridge and B (zero silence gaps)
    let mut pre_samples = Vec::with_capacity(total);
    pre_samples.resize(48_000, 0.3_f32);
    pre_samples.resize(72_000, 0.5_f32);
    pre_samples.resize(120_000, 0.8_f32);
    let pre_audio = Arc::new(DecodedPcmAudio {
        samples: pre_samples,
        channels: 1,
        sample_rate: sr,
        frame_count: total as u64,
    });
    let bridge_tail = smart_loop_region(
        &mut table,
        "bridge_tail",
        48_000.0,
        60_000.0,
        50.0,
        100.0,
        sr,
        total as u64,
    );
    let b_pre = smart_loop_region(
        &mut table,
        "b_pre",
        72_000.0,
        108_000.0,
        50.0,
        100.0,
        sr,
        total as u64,
    );
    let vol3 = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut cursor_pt = PlaybackCursor::new(
        PlaybackRequest {
            audio: pre_audio,
            region: a,
            looped: true,
            gain: 1.0,
            grid: Some(grid),
            initial_transition: None,
        },
        sr,
        1,
        vol3,
    )
    .unwrap();
    cursor_pt.render_f32(&mut warmup);
    cursor_pt
        .queue_region_transition(PendingRegionTransition {
            target_region: b_pre,
            bridge_region: Some(bridge_tail),
            quantize: AuditionQuantizeMode::NextBeat,
            looped: true,
            crossfade_ms: 0.0,
            offset_mode: None,
        })
        .unwrap();
    let mut out_pt = vec![0.0_f32; 42_000];
    cursor_pt.render_f32(&mut out_pt);
    assert_eq!(
        table.resolve(cursor_pt.active_region_token()),
        Some("b_pre")
    );
    assert!(
        out_pt.iter().all(|&s| s > 0.2),
        "unexpected silence dip with preEntry/tail; min={}",
        out_pt.iter().copied().fold(f32::INFINITY, f32::min)
    );

    // Case 4: Non-looped A transitioning at RegionEnd with crossfade_ms = 500 ms -> zero silence!
    let vol4 = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut cursor_end = PlaybackCursor::new(
        PlaybackRequest {
            audio,
            region: a,
            looped: false,
            gain: 1.0,
            grid: Some(grid),
            initial_transition: None,
        },
        sr,
        1,
        vol4,
    )
    .unwrap();
    cursor_end.render_f32(&mut warmup);
    cursor_end
        .queue_region_transition(PendingRegionTransition {
            target_region: b,
            bridge_region: Some(bridge),
            quantize: AuditionQuantizeMode::RegionEnd,
            looped: true,
            crossfade_ms: 500.0,
            offset_mode: None,
        })
        .unwrap();
    let mut out_end = vec![0.0_f32; 75_000];
    cursor_end.render_f32(&mut out_end);
    assert_eq!(table.resolve(cursor_end.active_region_token()), Some("b"));
    // Very first frame past RegionEnd (48_000 - 512 = 47_488) MUST be audible (no fade from 0)!
    assert!(
        out_end[47_488] > 0.4,
        "expected bridge to start audibly at non-looped RegionEnd, got {}",
        out_end[47_488]
    );
}

#[test]
fn direct_transition_a_to_b_parity_and_offset_modes() {
    // 48 kHz mono: A [0..48_000)=0.4, B [48_000..96_000)=ramp 0.2..1.0 so offset is measurable.
    let sr = 48_000u32;
    let total = 96_000usize;
    let mut samples = Vec::with_capacity(total);
    samples.resize(48_000, 0.4_f32);
    for i in 0..48_000 {
        samples.push(0.2_f32 + 0.8_f32 * (i as f32 / 48_000.0));
    }
    let audio = Arc::new(DecodedPcmAudio {
        samples,
        channels: 1,
        sample_rate: sr,
        frame_count: total as u64,
    });
    let mut table = RegionIdTable::empty();
    let a = smart_loop_region(&mut table, "a", 0.0, 48_000.0, 0.0, 0.0, sr, total as u64);
    let b = smart_loop_region(
        &mut table,
        "b",
        48_000.0,
        96_000.0,
        50.0,
        0.0,
        sr,
        total as u64,
    );
    let grid = MusicalGridConfig::new(120.0, 4, 960, sr).unwrap();

    // Relative offset at quarter way through A (12,000 / 48,000 = 0.25) -> B starts at 0.4.
    let vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut rel = PlaybackCursor::new(
        PlaybackRequest {
            audio: Arc::clone(&audio),
            region: a,
            looped: true,
            gain: 1.0,
            grid: Some(grid),
            initial_transition: None,
        },
        sr,
        1,
        vol,
    )
    .unwrap();
    let mut skip = vec![0.0_f32; 12_000];
    rel.render_f32(&mut skip);
    rel.queue_region_transition(PendingRegionTransition {
        target_region: b,
        bridge_region: None,
        quantize: AuditionQuantizeMode::Immediate,
        looped: true,
        crossfade_ms: 0.0,
        offset_mode: Some(SmartLoopOffsetMode::Relative),
    })
    .unwrap();
    let mut rel_out = vec![0.0_f32; 2_000];
    rel.render_f32(&mut rel_out);
    assert_eq!(table.resolve(rel.active_region_token()), Some("b"));
    // Expected B value at 0.25 phase: 0.2 + 0.8 * 0.25 = 0.4
    assert!(
        (rel_out[500] - 0.4).abs() < 0.05,
        "expected Relative offset sample ~0.4, got {}",
        rel_out[500]
    );

    // Inverted offset at quarter way through A (1 - 0.25 = 0.75) -> B starts at 0.8.
    let vol_inv = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut inv = PlaybackCursor::new(
        PlaybackRequest {
            audio,
            region: a,
            looped: true,
            gain: 1.0,
            grid: Some(grid),
            initial_transition: None,
        },
        sr,
        1,
        vol_inv,
    )
    .unwrap();
    inv.render_f32(&mut skip);
    inv.queue_region_transition(PendingRegionTransition {
        target_region: b,
        bridge_region: None,
        quantize: AuditionQuantizeMode::Immediate,
        looped: true,
        crossfade_ms: 0.0,
        offset_mode: Some(SmartLoopOffsetMode::Inverted),
    })
    .unwrap();
    let mut inv_out = vec![0.0_f32; 2_000];
    inv.render_f32(&mut inv_out);
    assert_eq!(table.resolve(inv.active_region_token()), Some("b"));
    // Expected B value at 0.75 phase: 0.2 + 0.8 * 0.75 = 0.8
    assert!(
        (inv_out[500] - 0.8).abs() < 0.05,
        "expected Inverted offset sample ~0.8, got {}",
        inv_out[500]
    );
}

#[test]
fn explicit_stop_and_drop_release_all_stream_handles() {
    let mut cpal_backend = CpalAudioBackend::new();
    assert!(!cpal_backend.has_active_stream());
    cpal_backend.stop();
    assert!(!cpal_backend.has_active_stream());
    drop(cpal_backend);

    let mut noop_backend = NoopAudioBackend::new();
    assert!(!noop_backend.has_active_stream());
    let audio = constant_audio(0.5, 1, 48_000, 4_800);
    let region = PlaybackRegion::full_track(4_800).unwrap();
    noop_backend
        .play(PlaybackRequest {
            audio,
            region,
            looped: false,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        })
        .unwrap();
    assert!(noop_backend.has_active_stream());
    assert!(noop_backend.playback_state().is_playing);
    noop_backend.stop();
    assert!(!noop_backend.has_active_stream());
    assert!(!noop_backend.playback_state().is_playing);
}

#[test]
fn rt_audio_types_are_copy_and_need_no_drop() {
    assert_rt_types_drop_free();
    assert!(!core::mem::needs_drop::<RegionToken>());
    assert!(!core::mem::needs_drop::<PlaybackRegion>());
    assert!(!core::mem::needs_drop::<PendingRegionTransition>());
    assert!(!core::mem::needs_drop::<QueuedTransitionCommand>());
    assert!(!core::mem::needs_drop::<BridgeFollowup>());
    assert!(!core::mem::needs_drop::<ActiveVoice>());
    assert!(!core::mem::needs_drop::<BackendPlaybackState>());
}

#[test]
fn render_typed_chunked_handles_oversized_host_buffers_without_resizing() {
    let frames = 200u64;
    let mut samples = Vec::with_capacity(frames as usize * 2);
    for i in 0..frames {
        let l = (i as f32 / frames as f32) * 0.8;
        let r = -(i as f32 / frames as f32) * 0.6;
        samples.push(l);
        samples.push(r);
    }
    let audio = Arc::new(DecodedPcmAudio {
        samples,
        channels: 2,
        sample_rate: 48_000,
        frame_count: frames,
    });
    let region = PlaybackRegion::full_track(frames).unwrap();

    // Reference single-pass render (300 interleaved samples = 150 stereo frames).
    let vol_ref = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut ref_cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio: Arc::clone(&audio),
            region,
            looped: false,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        },
        48_000,
        2,
        vol_ref,
    )
    .unwrap();
    let mut expected_f32 = vec![0.0_f32; 300];
    ref_cursor.render_f32(&mut expected_f32);
    let expected_i16: Vec<i16> = expected_f32.iter().map(|&s| i16::from_sample(s)).collect();

    // Chunked f32 render with scratch smaller than host buffer (32 stereo frames = 64 samples).
    let vol_f32 = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut chunked_f32_cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio: Arc::clone(&audio),
            region,
            looped: false,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        },
        48_000,
        2,
        vol_f32,
    )
    .unwrap();
    let mut scratch_f32 = vec![0.0_f32; 64].into_boxed_slice();
    let mut actual_f32 = vec![0.0_f32; 300];
    render_typed_chunked(&mut chunked_f32_cursor, &mut scratch_f32, &mut actual_f32);
    assert_eq!(actual_f32, expected_f32);

    // Chunked i16 render with the same oversized host buffer ratio.
    let vol_i16 = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut chunked_i16_cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio,
            region,
            looped: false,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        },
        48_000,
        2,
        vol_i16,
    )
    .unwrap();
    let mut scratch_i16 = vec![0.0_f32; 64].into_boxed_slice();
    let mut actual_i16 = vec![0_i16; 300];
    render_typed_chunked(&mut chunked_i16_cursor, &mut scratch_i16, &mut actual_i16);
    assert_eq!(actual_i16, expected_i16);
}

#[test]
fn atomic_region_telemetry_resolves_tokens_without_locks_and_clears_on_finish() {
    let mut table = RegionIdTable::from_ids(vec![
        "intro".to_string(),
        "intro".to_string(),
        "loop".to_string(),
    ]);
    assert_eq!(table.resolve_raw(REGION_NONE), None);
    let intro_tok = table.token_for("intro").expect("intro registered");
    let loop_tok = table.token_for("loop").expect("loop registered");
    assert_eq!(table.intern("intro"), Some(intro_tok));
    let outro_tok = table.intern("outro").expect("outro interned");
    assert_ne!(intro_tok, loop_tok);
    assert_ne!(loop_tok, outro_tok);
    assert_eq!(table.resolve(Some(outro_tok)), Some("outro"));

    let mut samples = vec![0.0_f32; 400];
    samples[0..200].fill(0.3);
    samples[200..400].fill(0.6);
    let audio = Arc::new(DecodedPcmAudio {
        samples,
        channels: 1,
        sample_rate: 1_000,
        frame_count: 400,
    });
    let intro = PlaybackRegion::from_smart_loop(
        intro_tok,
        "intro",
        SmartLoopPlaybackSpec {
            start_sample: 0.0,
            end_sample: 200.0,
            pre_entry_ms: 0.0,
            tail_ms: 0.0,
            sample_rate: 1_000,
            frame_count: 400,
        },
    )
    .unwrap();
    let outro = PlaybackRegion::from_smart_loop(
        outro_tok,
        "outro",
        SmartLoopPlaybackSpec {
            start_sample: 200.0,
            end_sample: 400.0,
            pre_entry_ms: 0.0,
            tail_ms: 0.0,
            sample_rate: 1_000,
            frame_count: 400,
        },
    )
    .unwrap();

    let vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let mut cursor = PlaybackCursor::new(
        PlaybackRequest {
            audio,
            region: intro,
            looped: true,
            gain: 1.0,
            grid: None,
            initial_transition: None,
        },
        1_000,
        1,
        vol,
    )
    .unwrap();
    assert_eq!(
        table.resolve(cursor.shared_state().snapshot().active_region_token),
        Some("intro")
    );
    assert_eq!(cursor.shared_state().snapshot().queued_region_token, None);

    cursor
        .queue_region_transition(PendingRegionTransition {
            target_region: outro,
            bridge_region: None,
            quantize: AuditionQuantizeMode::Immediate,
            looped: false,
            crossfade_ms: 0.0,
            offset_mode: None,
        })
        .unwrap();
    assert_eq!(
        table.resolve(cursor.shared_state().snapshot().queued_region_token),
        Some("outro")
    );

    // Cross immediate trigger -> active becomes "outro", queued clears to None.
    let mut step = vec![0.0_f32; 50];
    cursor.render_f32(&mut step);
    let mid = cursor.shared_state().snapshot();
    assert_eq!(table.resolve(mid.active_region_token), Some("outro"));
    assert_eq!(mid.queued_region_token, None);

    // Finish one-shot -> is_playing false and queued stays None.
    let mut tail = vec![0.0_f32; 300];
    cursor.render_f32(&mut tail);
    let done = cursor.shared_state().snapshot();
    assert!(!done.is_playing);
    assert_eq!(done.queued_region_token, None);
    assert_eq!(done.pending_transition_frame, None);
}
