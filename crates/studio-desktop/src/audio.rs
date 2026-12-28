//! Isolated desktop audio audition engine, WAV PCM decoder, musical beat grid,
//! and sample-accurate `PlaybackCursor` with live quantized `SmartLoop` region switching.
//!
//! Lives strictly inside `crates/studio-desktop` so `studio-core` and `studio-mcp`
//! retain zero audio hardware dependencies.

use std::fmt;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use studio_core::operations::{GridDivision, SmartLoopOffsetMode};

/// Standard `WAVE_FORMAT_PCM` tag (8/16/24/32-bit LE integer PCM).
const WAVE_FORMAT_PCM: u16 = 0x0001;
/// Standard `WAVE_FORMAT_IEEE_FLOAT` tag (32-bit LE IEEE float).
const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
/// `WAVE_FORMAT_EXTENSIBLE` tag (permitted when SubFormat is PCM or IEEE float).
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

/// `KSDATAFORMAT_SUBTYPE_PCM` GUID (`00000001-0000-0010-8000-00aa00389b71` LE).
const KSDATAFORMAT_SUBTYPE_PCM: [u8; 16] = [
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];
/// `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT` GUID (`00000003-0000-0010-8000-00aa00389b71` LE).
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: [u8; 16] = [
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

/// Sentinel stored in `pending_transition_frame` when no transition is queued.
const NO_PENDING_TRANSITION: u64 = u64::MAX;
/// De-click ramp duration applied at playback start and one-shot end.
const EDGE_RAMP_MS: f64 = 2.0;
/// Seamless de-click crossfade duration at `SmartLoop` region wrap boundaries.
const LOOP_CROSSFADE_MS: f64 = 4.0;
/// Short anti-click crossfade used only when a `SmartLoop` transition specifies 0 ms crossfade.
const DECLICK_CROSSFADE_MS: f64 = 4.0;
/// Exponential one-pole smoothing time constant (~18 ms) for zipper-free live volume control.
const VOLUME_SMOOTHING_TIME_CONST_SEC: f64 = 0.018;
/// Fixed-capacity polyphony for overlapping SmartLoop voices (no heap allocation in audio callback).
const MAX_ACTIVE_VOICES: usize = 16;

/// Typed errors emitted by WAV decoding, musical grid math, and local audio output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditionError {
    FileRead { path: String, message: String },
    InvalidWavHeader(String),
    UnsupportedWavFormat(String),
    TruncatedOrMalformedWav(String),
    InvalidGridConfig(String),
    InvalidPlaybackRange(String),
    NoOutputDevice(String),
    StreamError(String),
}

impl fmt::Display for AuditionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FileRead { path, message } => {
                write!(f, "Failed to read WAV file '{path}': {message}")
            }
            Self::InvalidWavHeader(msg)
            | Self::UnsupportedWavFormat(msg)
            | Self::TruncatedOrMalformedWav(msg)
            | Self::InvalidGridConfig(msg)
            | Self::InvalidPlaybackRange(msg)
            | Self::NoOutputDevice(msg)
            | Self::StreamError(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for AuditionError {}

/// Decoded interleaved floating-point PCM normalized to `[-1.0, 1.0]`.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedPcmAudio {
    pub samples: Vec<f32>,
    pub channels: u16,
    pub sample_rate: u32,
    pub frame_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WavSampleEncoding {
    PcmInt,
    IeeeFloat,
}

#[derive(Debug, Clone, Copy)]
struct ParsedFmt {
    encoding: WavSampleEncoding,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    block_align: u16,
}

/// Reads and decodes a local `.wav` file into normalized interleaved `f32` PCM.
pub fn decode_wav_file_to_pcm(path: &Path) -> Result<DecodedPcmAudio, AuditionError> {
    let bytes = fs::read(path).map_err(|err| AuditionError::FileRead {
        path: path.display().to_string(),
        message: err.to_string(),
    })?;
    decode_wav_to_pcm(&bytes)
}

/// Decodes in-memory RIFF/WAVE bytes into normalized interleaved `f32` PCM.
///
/// Supports `WAVE_FORMAT_PCM` (8/16/24/32-bit LE integer), `WAVE_FORMAT_IEEE_FLOAT` (32-bit LE),
/// and `WAVE_FORMAT_EXTENSIBLE` with either PCM or IEEE float subformats. Skips `JUNK`, `LIST`,
/// and other metadata chunks with odd-byte word alignment. Never panics on arbitrary bytes.
pub fn decode_wav_to_pcm(bytes: &[u8]) -> Result<DecodedPcmAudio, AuditionError> {
    if bytes.len() < 12 {
        return Err(AuditionError::InvalidWavHeader(
            "File is smaller than the 12-byte RIFF/WAVE header.".to_string(),
        ));
    }
    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(AuditionError::InvalidWavHeader(
            "Invalid RIFF/WAVE signature (expected 'RIFF' ... 'WAVE').".to_string(),
        ));
    }

    let riff_size = read_u32_le(bytes, 4)?;
    if riff_size < 4 {
        return Err(AuditionError::InvalidWavHeader(format!(
            "Invalid RIFF payload size {riff_size} (expected >= 4)."
        )));
    }
    let expected_end = 8usize
        .checked_add(riff_size as usize)
        .ok_or_else(|| AuditionError::InvalidWavHeader("RIFF size overflows.".to_string()))?;
    if bytes.len() < expected_end {
        return Err(AuditionError::TruncatedOrMalformedWav(format!(
            "RIFF/WAVE file is truncated: header declares {expected_end} bytes, buffer has {} bytes.",
            bytes.len()
        )));
    }

    let mut offset = 12usize;
    let mut fmt: Option<ParsedFmt> = None;
    let mut data_slice: Option<&[u8]> = None;

    while offset < expected_end {
        if expected_end - offset < 8 {
            return Err(AuditionError::InvalidWavHeader(format!(
                "Truncated RIFF chunk header at offset {offset}."
            )));
        }
        let chunk_id = &bytes[offset..offset + 4];
        let chunk_size = read_u32_le(bytes, offset + 4)? as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.checked_add(chunk_size).ok_or_else(|| {
            AuditionError::TruncatedOrMalformedWav("RIFF chunk size overflows.".to_string())
        })?;
        if payload_end > bytes.len() {
            return Err(AuditionError::TruncatedOrMalformedWav(format!(
                "Chunk '{}' declares {chunk_size} bytes starting at {payload_start}, exceeding file length {}.",
                format_chunk_id(chunk_id),
                bytes.len()
            )));
        }

        let payload = &bytes[payload_start..payload_end];
        if chunk_id == b"fmt " {
            fmt = Some(parse_fmt_chunk(payload)?);
        } else if chunk_id == b"data" {
            data_slice = Some(payload);
        }

        let padded_end = payload_end
            .checked_add(chunk_size % 2)
            .ok_or_else(|| AuditionError::TruncatedOrMalformedWav("Chunk pad overflow.".into()))?;
        offset = if padded_end <= bytes.len() {
            padded_end
        } else {
            payload_end
        };
    }

    let fmt = fmt.ok_or_else(|| {
        AuditionError::InvalidWavHeader("Missing required 'fmt ' chunk in WAV file.".to_string())
    })?;
    let data = data_slice.ok_or_else(|| {
        AuditionError::TruncatedOrMalformedWav(
            "Missing required 'data' chunk in WAV file.".to_string(),
        )
    })?;

    if data.is_empty() {
        return Err(AuditionError::TruncatedOrMalformedWav(
            "WAV 'data' chunk contains 0 bytes of audio.".to_string(),
        ));
    }

    let block_align = usize::from(fmt.block_align);
    if !data.len().is_multiple_of(block_align) {
        return Err(AuditionError::TruncatedOrMalformedWav(format!(
            "WAV 'data' chunk byte length ({}) is not a multiple of block_align ({block_align}).",
            data.len()
        )));
    }

    let frame_count = (data.len() / block_align) as u64;
    let samples = decode_pcm_samples(data, fmt.encoding, fmt.bits_per_sample)?;

    Ok(DecodedPcmAudio {
        samples,
        channels: fmt.channels,
        sample_rate: fmt.sample_rate,
        frame_count,
    })
}

fn parse_fmt_chunk(payload: &[u8]) -> Result<ParsedFmt, AuditionError> {
    if payload.len() < 16 {
        return Err(AuditionError::InvalidWavHeader(format!(
            "WAV 'fmt ' chunk is truncated: expected >= 16 bytes, got {}.",
            payload.len()
        )));
    }

    let audio_format = read_u16_le(payload, 0)?;
    let channels = read_u16_le(payload, 2)?;
    let sample_rate = read_u32_le(payload, 4)?;
    let byte_rate = read_u32_le(payload, 8)?;
    let block_align = read_u16_le(payload, 12)?;
    let bits_per_sample = read_u16_le(payload, 14)?;

    let encoding = match audio_format {
        WAVE_FORMAT_PCM => WavSampleEncoding::PcmInt,
        WAVE_FORMAT_IEEE_FLOAT => WavSampleEncoding::IeeeFloat,
        WAVE_FORMAT_EXTENSIBLE => {
            if payload.len() < 40 {
                return Err(AuditionError::InvalidWavHeader(
                    "WAVE_FORMAT_EXTENSIBLE 'fmt ' chunk is shorter than 40 bytes.".to_string(),
                ));
            }
            let subformat = &payload[24..40];
            if subformat == KSDATAFORMAT_SUBTYPE_PCM {
                WavSampleEncoding::PcmInt
            } else if subformat == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {
                WavSampleEncoding::IeeeFloat
            } else {
                return Err(AuditionError::UnsupportedWavFormat(
                    "Unsupported WAVE_FORMAT_EXTENSIBLE subformat (only PCM and IEEE float are supported)."
                        .to_string(),
                ));
            }
        }
        other => {
            return Err(AuditionError::UnsupportedWavFormat(format!(
                "Unsupported WAVE format tag 0x{other:04X} (only PCM and 32-bit IEEE float are supported)."
            )));
        }
    };

    match encoding {
        WavSampleEncoding::PcmInt if !matches!(bits_per_sample, 8 | 16 | 24 | 32) => {
            return Err(AuditionError::UnsupportedWavFormat(format!(
                "Unsupported PCM bit depth {bits_per_sample} (expected 8, 16, 24, or 32)."
            )));
        }
        WavSampleEncoding::IeeeFloat if bits_per_sample != 32 => {
            return Err(AuditionError::UnsupportedWavFormat(format!(
                "Unsupported IEEE float bit depth {bits_per_sample} (expected 32)."
            )));
        }
        _ => {}
    }

    if channels == 0 {
        return Err(AuditionError::InvalidWavHeader(
            "WAV 'fmt ' chunk specifies 0 channels.".to_string(),
        ));
    }
    if sample_rate == 0 {
        return Err(AuditionError::InvalidWavHeader(
            "WAV 'fmt ' chunk specifies 0 Hz sample rate.".to_string(),
        ));
    }

    let expected_block_align = channels
        .checked_mul(bits_per_sample / 8)
        .ok_or_else(|| AuditionError::InvalidWavHeader("WAV block_align overflows.".to_string()))?;
    if block_align != expected_block_align {
        return Err(AuditionError::InvalidWavHeader(format!(
            "Invalid WAV block_align {block_align} (expected {expected_block_align} for {channels}ch {bits_per_sample}-bit audio)."
        )));
    }

    let expected_byte_rate = sample_rate
        .checked_mul(u32::from(block_align))
        .ok_or_else(|| AuditionError::InvalidWavHeader("WAV byte_rate overflows.".to_string()))?;
    if byte_rate != expected_byte_rate {
        return Err(AuditionError::InvalidWavHeader(format!(
            "Invalid WAV byte_rate {byte_rate} (expected {expected_byte_rate})."
        )));
    }

    Ok(ParsedFmt {
        encoding,
        channels,
        sample_rate,
        bits_per_sample,
        block_align,
    })
}

fn decode_pcm_samples(
    data: &[u8],
    encoding: WavSampleEncoding,
    bits_per_sample: u16,
) -> Result<Vec<f32>, AuditionError> {
    match (encoding, bits_per_sample) {
        (WavSampleEncoding::PcmInt, 8) => Ok(data
            .iter()
            .map(|&b| ((f32::from(b) - 128.0) / 128.0).clamp(-1.0, 1.0))
            .collect()),
        (WavSampleEncoding::PcmInt, 16) => {
            let (chunks, _) = data.as_chunks::<2>();
            Ok(chunks
                .iter()
                .map(|&c| (f32::from(i16::from_le_bytes(c)) / 32_768.0).clamp(-1.0, 1.0))
                .collect())
        }
        (WavSampleEncoding::PcmInt, 24) => {
            let (chunks, _) = data.as_chunks::<3>();
            Ok(chunks
                .iter()
                .map(|&c| {
                    let sign = if c[2] & 0x80 != 0 { 0xFF } else { 0x00 };
                    let raw = i32::from_le_bytes([c[0], c[1], c[2], sign]);
                    (raw as f32 / 8_388_608.0).clamp(-1.0, 1.0)
                })
                .collect())
        }
        (WavSampleEncoding::PcmInt, 32) => {
            let (chunks, _) = data.as_chunks::<4>();
            Ok(chunks
                .iter()
                .map(|&c| {
                    (f64::from(i32::from_le_bytes(c)) / 2_147_483_648.0).clamp(-1.0, 1.0) as f32
                })
                .collect())
        }
        (WavSampleEncoding::IeeeFloat, 32) => {
            let (chunks, _) = data.as_chunks::<4>();
            Ok(chunks
                .iter()
                .map(|&c| {
                    let value = f32::from_le_bytes(c);
                    if value.is_finite() {
                        value.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                })
                .collect())
        }
        _ => Err(AuditionError::UnsupportedWavFormat(format!(
            "Unsupported WAV sample encoding {encoding:?} / {bits_per_sample}-bit."
        ))),
    }
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Result<u16, AuditionError> {
    let slice: [u8; 2] = bytes
        .get(offset..offset + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            AuditionError::InvalidWavHeader(format!(
                "Unexpected EOF reading u16 at offset {offset}."
            ))
        })?;
    Ok(u16::from_le_bytes(slice))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, AuditionError> {
    let slice: [u8; 4] = bytes
        .get(offset..offset + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            AuditionError::InvalidWavHeader(format!(
                "Unexpected EOF reading u32 at offset {offset}."
            ))
        })?;
    Ok(u32::from_le_bytes(slice))
}

fn format_chunk_id(chunk_id: &[u8]) -> String {
    chunk_id
        .iter()
        .map(|&b| {
            if b.is_ascii_graphic() || b == b' ' {
                char::from(b)
            } else {
                '?'
            }
        })
        .collect()
}

/// Musical tempo and meter grid parameters used for beat markers and quantized switching.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MusicalGridConfig {
    pub bpm: f64,
    pub beats_per_bar: u32,
    pub ppqn: u32,
    pub sample_rate: u32,
}

impl MusicalGridConfig {
    /// Validates and constructs a `MusicalGridConfig`.
    pub fn new(
        bpm: f64,
        beats_per_bar: u32,
        ppqn: u32,
        sample_rate: u32,
    ) -> Result<Self, AuditionError> {
        let cfg = Self {
            bpm,
            beats_per_bar,
            ppqn,
            sample_rate,
        };
        if !cfg.is_valid() {
            return Err(AuditionError::InvalidGridConfig(format!(
                "Invalid musical grid config (bpm={bpm}, beats_per_bar={beats_per_bar}, ppqn={ppqn}, sample_rate={sample_rate})."
            )));
        }
        Ok(cfg)
    }

    /// Returns `true` when all parameters are finite and strictly positive.
    pub fn is_valid(&self) -> bool {
        self.bpm.is_finite()
            && self.bpm > 0.0
            && self.beats_per_bar >= 1
            && self.ppqn >= 1
            && self.sample_rate >= 1
    }

    /// Duration of one musical beat (quarter-note pulse) in source audio frames.
    pub fn frames_per_beat(&self) -> f64 {
        f64::from(self.sample_rate) * 60.0 / self.bpm
    }

    /// Duration of one bar (measure) in source audio frames.
    pub fn frames_per_bar(&self) -> f64 {
        self.frames_per_beat() * f64::from(self.beats_per_bar)
    }
}

/// Musical transport position (`bar` and `beat` are 1-based; `tick` is `0..ppqn`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MusicalPosition {
    pub bar: u32,
    pub beat: u32,
    pub tick: u32,
}

impl MusicalPosition {
    /// Formats this position as `"Bar B.b.t"`.
    pub fn format_bar_beat_tick(self) -> String {
        format!("Bar {}.{}.{}", self.bar, self.beat, self.tick)
    }
}

impl fmt::Display for MusicalPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Bar {}.{}.{}", self.bar, self.beat, self.tick)
    }
}

/// Quantization policy for live audition region switching.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AuditionQuantizeMode {
    Immediate,
    NextBeat,
    #[default]
    NextBar,
    NextGridDivision(GridDivision),
    RegionEnd,
}

/// Normalized beat/bar grid line marker suitable for timeline rendering in Milestone 10.2.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeatGridMarker {
    /// Normalized position along the asset duration in `0.0..=1.0`.
    pub position: f32,
    /// `true` on bar downbeats, `false` on subdivisions/beats inside a bar.
    pub is_bar: bool,
    /// 1-based bar number at this marker.
    pub bar_number: u32,
    /// 1-based beat number within the bar (`1` for bar markers).
    pub beat_number: u32,
    /// Absolute source frame offset corresponding to this marker.
    pub frame: u64,
}

/// Converts a source audio frame index to a 1-based musical `Bar.beat.tick` position.
pub fn frame_to_musical_position(frame: u64, grid: &MusicalGridConfig) -> MusicalPosition {
    if !grid.is_valid() {
        return MusicalPosition {
            bar: 1,
            beat: 1,
            tick: 0,
        };
    }

    let ppqn = u64::from(grid.ppqn);
    let beats_per_bar = u64::from(grid.beats_per_bar);
    let total_ticks = ((frame as f64) * f64::from(grid.ppqn) / grid.frames_per_beat() + 1e-9)
        .floor()
        .max(0.0) as u64;

    let total_beats = total_ticks / ppqn;
    let tick = (total_ticks % ppqn) as u32;
    let bar = (total_beats / beats_per_bar)
        .saturating_add(1)
        .min(u64::from(u32::MAX)) as u32;
    let beat = ((total_beats % beats_per_bar) + 1) as u32;

    MusicalPosition { bar, beat, tick }
}

/// Computes the next quantized source frame `>= current_frame` for a live region switch.
///
/// Falls back to `current_frame` for `Immediate` or when `grid` is `None`/invalid.
/// For `RegionEnd`, returns `region_end_frame`. For musical boundaries, clamps to
/// `region_end_frame` when `region_end_frame > current_frame` so short looping regions
/// never stall waiting past their loop end.
pub fn compute_next_quantized_frame(
    current_frame: u64,
    region_end_frame: u64,
    mode: AuditionQuantizeMode,
    grid: Option<&MusicalGridConfig>,
) -> u64 {
    let step_frames = match mode {
        AuditionQuantizeMode::Immediate => return current_frame,
        AuditionQuantizeMode::RegionEnd => return region_end_frame,
        AuditionQuantizeMode::NextBar => {
            let Some(g) = grid.filter(|g| g.is_valid()) else {
                return current_frame;
            };
            g.frames_per_bar()
        }
        AuditionQuantizeMode::NextBeat => {
            let Some(g) = grid.filter(|g| g.is_valid()) else {
                return current_frame;
            };
            g.frames_per_beat()
        }
        AuditionQuantizeMode::NextGridDivision(division) => {
            let Some(g) = grid.filter(|g| g.is_valid()) else {
                return current_frame;
            };
            let divisor = match division {
                GridDivision::Quarter => 1.0,
                GridDivision::Eighth => 2.0,
                GridDivision::Sixteenth => 4.0,
                GridDivision::ThirtySecond => 8.0,
            };
            g.frames_per_beat() / divisor
        }
    };

    if !step_frames.is_finite() || step_frames <= 0.0 {
        return current_frame;
    }

    let step_index = ((current_frame as f64) / step_frames - 1e-9)
        .ceil()
        .max(0.0);
    let candidate = ((step_index * step_frames).round() as u64).max(current_frame);
    if region_end_frame > current_frame {
        candidate.min(region_end_frame)
    } else {
        candidate
    }
}

/// Generates normalized bar/beat grid markers capped at `max_markers` for UI timelines.
///
/// Emits every beat when total beats fit inside `max_markers`; otherwise falls back to
/// every bar, and for very long files decimates bars by a power-of-two stride.
pub fn compute_beat_grid_markers(
    total_frames: u64,
    grid: &MusicalGridConfig,
    max_markers: usize,
) -> Vec<BeatGridMarker> {
    if total_frames == 0 || max_markers == 0 || !grid.is_valid() {
        return Vec::new();
    }

    let total_f = total_frames as f64;
    let frames_per_beat = grid.frames_per_beat();
    let frames_per_bar = grid.frames_per_bar();
    let beats_per_bar = u64::from(grid.beats_per_bar);

    let total_beats = ((total_f / frames_per_beat) + 1e-9).floor().max(0.0) as u64;
    let beat_marker_count = total_beats.saturating_add(1);
    if beat_marker_count <= max_markers as u64 {
        let mut markers = Vec::with_capacity(beat_marker_count as usize);
        for beat_idx in 0..beat_marker_count {
            let frame = (beat_idx as f64 * frames_per_beat).round() as u64;
            if frame > total_frames {
                break;
            }
            let bar_number = (beat_idx / beats_per_bar).saturating_add(1) as u32;
            let beat_number = ((beat_idx % beats_per_bar) + 1) as u32;
            markers.push(BeatGridMarker {
                position: (frame as f64 / total_f).clamp(0.0, 1.0) as f32,
                is_bar: beat_number == 1,
                bar_number,
                beat_number,
                frame,
            });
        }
        return markers;
    }

    let total_bars = ((total_f / frames_per_bar) + 1e-9).floor().max(0.0) as u64;
    let bar_marker_count = total_bars.saturating_add(1);
    let raw_stride = bar_marker_count.div_ceil(max_markers as u64).max(1);
    let bar_stride = raw_stride.checked_next_power_of_two().unwrap_or(raw_stride);

    let mut markers = Vec::new();
    let mut bar_idx = 0u64;
    while bar_idx < bar_marker_count && markers.len() < max_markers {
        let frame = (bar_idx as f64 * frames_per_bar).round() as u64;
        if frame > total_frames {
            break;
        }
        markers.push(BeatGridMarker {
            position: (frame as f64 / total_f).clamp(0.0, 1.0) as f32,
            is_bar: true,
            bar_number: bar_idx.saturating_add(1) as u32,
            beat_number: 1,
            frame,
        });
        bar_idx = bar_idx.saturating_add(bar_stride);
    }

    markers
}

/// Playback window within a decoded WAV asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackRegion {
    pub region_id: Option<String>,
    pub start_frame: u64,
    pub end_frame: u64,
    pub pre_entry_frames: u64,
    pub tail_frames: u64,
}

impl PlaybackRegion {
    /// Covers the entire decoded asset `[0..frame_count)`.
    pub fn full_track(frame_count: u64) -> Result<Self, AuditionError> {
        if frame_count == 0 {
            return Err(AuditionError::InvalidPlaybackRange(
                "Cannot play an empty 0-frame audio asset.".to_string(),
            ));
        }
        Ok(Self {
            region_id: None,
            start_frame: 0,
            end_frame: frame_count,
            pre_entry_frames: 0,
            tail_frames: 0,
        })
    }

    /// Converts a `SmartLoop` region definition (`sample` bounds + `ms` preEntry/tail)
    /// into clamped source frame bounds.
    pub fn from_smart_loop(
        region_id: impl Into<String>,
        start_sample: f64,
        end_sample: f64,
        pre_entry_ms: f64,
        tail_ms: f64,
        sample_rate: u32,
        frame_count: u64,
    ) -> Result<Self, AuditionError> {
        let id = region_id.into();
        if frame_count == 0 || sample_rate == 0 {
            return Err(AuditionError::InvalidPlaybackRange(format!(
                "Cannot play SmartLoop region '{id}' on an empty audio buffer."
            )));
        }
        if !start_sample.is_finite() || !end_sample.is_finite() {
            return Err(AuditionError::InvalidPlaybackRange(format!(
                "SmartLoop region '{id}' has non-finite sample bounds."
            )));
        }

        let start_frame = start_sample.max(0.0).round() as u64;
        let end_frame = (end_sample.max(0.0).round() as u64).min(frame_count);
        if start_frame >= end_frame {
            return Err(AuditionError::InvalidPlaybackRange(format!(
                "SmartLoop region '{id}' has invalid frame range [{start_frame}..{end_frame}) (asset has {frame_count} frames)."
            )));
        }

        let sr = f64::from(sample_rate);
        let raw_pre = if pre_entry_ms.is_finite() && pre_entry_ms > 0.0 {
            (pre_entry_ms * sr / 1000.0).round() as u64
        } else {
            0
        };
        let pre_entry_frames = raw_pre.min(start_frame);

        let raw_tail = if tail_ms.is_finite() && tail_ms > 0.0 {
            (tail_ms * sr / 1000.0).round() as u64
        } else {
            0
        };
        let tail_frames = raw_tail.min(frame_count.saturating_sub(end_frame));

        Ok(Self {
            region_id: Some(id),
            start_frame,
            end_frame,
            pre_entry_frames,
            tail_frames,
        })
    }

    fn entry_frame(&self) -> u64 {
        self.start_frame.saturating_sub(self.pre_entry_frames)
    }

    fn one_shot_end_frame(&self) -> u64 {
        self.end_frame.saturating_add(self.tail_frames)
    }
}

/// Request to switch an actively playing `SmartLoop` stream to a target region.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingRegionTransition {
    pub target_region: PlaybackRegion,
    pub bridge_region: Option<PlaybackRegion>,
    pub quantize: AuditionQuantizeMode,
    pub looped: bool,
    /// Dual-voice equal-power crossfade duration in milliseconds (`0.0` uses a 4 ms anti-click ramp).
    pub crossfade_ms: f64,
    /// Optional phase-matched destination offset mode (matching Console `0.4.0` (`5792402d`) `offsetMode`).
    pub offset_mode: Option<SmartLoopOffsetMode>,
}

#[derive(Debug, Clone)]
struct QueuedTransitionCommand {
    trigger_frame: u64,
    transition: PendingRegionTransition,
}

/// Live telemetry snapshot pulled from an audio backend on the UI thread.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackendPlaybackState {
    pub is_playing: bool,
    pub current_frame: u64,
    pub active_region_id: Option<String>,
    pub queued_region_id: Option<String>,
    pub pending_transition_frame: Option<u64>,
}

/// Lock-free / `try_lock` telemetry and transition inbox shared between UI and audio callback.
pub struct PlaybackSharedState {
    current_frame: AtomicU64,
    is_playing: AtomicBool,
    master_volume_bits: Arc<AtomicU32>,
    pending_transition_frame: AtomicU64,
    active_region_end: AtomicU64,
    active_region_id: Mutex<Option<String>>,
    queued_region_id: Mutex<Option<String>>,
    transition_inbox: Mutex<Option<QueuedTransitionCommand>>,
}

impl PlaybackSharedState {
    fn new(master_volume_bits: Arc<AtomicU32>, initial_region: &PlaybackRegion) -> Self {
        Self {
            current_frame: AtomicU64::new(initial_region.entry_frame()),
            is_playing: AtomicBool::new(true),
            master_volume_bits,
            pending_transition_frame: AtomicU64::new(NO_PENDING_TRANSITION),
            active_region_end: AtomicU64::new(initial_region.end_frame),
            active_region_id: Mutex::new(initial_region.region_id.clone()),
            queued_region_id: Mutex::new(None),
            transition_inbox: Mutex::new(None),
        }
    }

    fn clear_pending_lock_free(&self) {
        self.pending_transition_frame
            .store(NO_PENDING_TRANSITION, Ordering::Release);
        if let Ok(mut guard) = self.queued_region_id.try_lock() {
            *guard = None;
        }
    }

    fn set_active_region_telemetry(&self, region: &PlaybackRegion) {
        self.active_region_end
            .store(region.end_frame, Ordering::Release);
        if let Ok(mut guard) = self.active_region_id.try_lock() {
            *guard = region.region_id.clone();
        }
    }

    /// Computes the exact quantized trigger frame and queues a transition for the audio callback.
    pub fn queue_transition(
        &self,
        transition: PendingRegionTransition,
        grid: Option<&MusicalGridConfig>,
    ) -> Result<u64, AuditionError> {
        if !self.is_playing.load(Ordering::Acquire) {
            return Err(AuditionError::StreamError(
                "Cannot queue a region transition when playback is stopped.".to_string(),
            ));
        }

        let current_frame = self.current_frame.load(Ordering::Acquire);
        let region_end = self.active_region_end.load(Ordering::Acquire);
        let trigger_frame =
            compute_next_quantized_frame(current_frame, region_end, transition.quantize, grid);

        self.pending_transition_frame
            .store(trigger_frame, Ordering::Release);
        if let Ok(mut queued_guard) = self.queued_region_id.lock() {
            *queued_guard = transition.target_region.region_id.clone();
        }
        if let Ok(mut inbox_guard) = self.transition_inbox.lock() {
            *inbox_guard = Some(QueuedTransitionCommand {
                trigger_frame,
                transition,
            });
        }
        Ok(trigger_frame)
    }

    /// Reads the latest telemetry without blocking audio rendering.
    pub fn snapshot(&self) -> BackendPlaybackState {
        let pending_raw = self.pending_transition_frame.load(Ordering::Acquire);
        let active_region_id = self.active_region_id.lock().ok().and_then(|g| g.clone());
        let queued_region_id = self.queued_region_id.lock().ok().and_then(|g| g.clone());
        BackendPlaybackState {
            is_playing: self.is_playing.load(Ordering::Acquire),
            current_frame: self.current_frame.load(Ordering::Acquire),
            active_region_id,
            queued_region_id,
            pending_transition_frame: (pending_raw != NO_PENDING_TRANSITION).then_some(pending_raw),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum VoiceGainEnv {
    Unity,
    FadeIn {
        elapsed_frames: usize,
        total_frames: usize,
    },
    FadeOut {
        start_gain: f32,
        elapsed_frames: usize,
        total_frames: usize,
    },
}

impl VoiceGainEnv {
    fn current_gain(self) -> f32 {
        match self {
            Self::Unity => 1.0,
            Self::FadeIn {
                elapsed_frames,
                total_frames,
            } => {
                if total_frames == 0 || elapsed_frames >= total_frames {
                    1.0
                } else {
                    let t = (elapsed_frames as f32) / (total_frames as f32);
                    (t * std::f32::consts::FRAC_PI_2).sin()
                }
            }
            Self::FadeOut {
                start_gain,
                elapsed_frames,
                total_frames,
            } => {
                if total_frames == 0 || elapsed_frames >= total_frames {
                    0.0
                } else {
                    let t = (elapsed_frames as f32) / (total_frames as f32);
                    start_gain * (t * std::f32::consts::FRAC_PI_2).cos()
                }
            }
        }
    }

    /// Advances the envelope by 1 output frame; returns `false` when a `FadeOut` completes.
    fn advance(&mut self) -> bool {
        match *self {
            Self::Unity => true,
            Self::FadeIn {
                ref mut elapsed_frames,
                total_frames,
            } => {
                *elapsed_frames = elapsed_frames.saturating_add(1);
                if *elapsed_frames >= total_frames {
                    *self = Self::Unity;
                }
                true
            }
            Self::FadeOut {
                ref mut elapsed_frames,
                total_frames,
                ..
            } => {
                *elapsed_frames = elapsed_frames.saturating_add(1);
                *elapsed_frames < total_frames
            }
        }
    }
}

#[derive(Debug, Clone)]
struct ActiveVoice {
    source_pos: f64,
    region_start: f64,
    region_end: f64,
    physical_end: f64,
    loop_while_fading: bool,
    gain_env: VoiceGainEnv,
    start_ramp_elapsed: usize,
    start_ramp_total: usize,
    is_primary: bool,
}

#[derive(Debug, Clone)]
struct BridgeFollowup {
    target_region: PlaybackRegion,
    looped: bool,
    start_offset_frames: u64,
    pre_entry_voice_slot: Option<usize>,
}

/// Complete playback request passed to an `AudioOutputBackend`.
#[derive(Debug, Clone)]
pub struct PlaybackRequest {
    pub audio: Arc<DecodedPcmAudio>,
    pub region: PlaybackRegion,
    pub looped: bool,
    pub gain: f32,
    pub grid: Option<MusicalGridConfig>,
    pub initial_transition: Option<PendingRegionTransition>,
}

/// Sample-accurate multi-voice PCM playback engine with linear resampling, channel mapping,
/// zipper-free smoothed volume, and faithful Console `0.4.0` (`5792402d`) `SmartLoop` transitions.
pub struct PlaybackCursor {
    audio: Arc<DecodedPcmAudio>,
    shared: Arc<PlaybackSharedState>,
    device_sample_rate: u32,
    device_channels: usize,
    step_per_device_frame: f64,
    base_gain: f32,
    smoothed_volume: f32,
    volume_smooth_alpha: f32,
    voices: [Option<ActiveVoice>; MAX_ACTIVE_VOICES],
    primary_slot: usize,
    active_region: PlaybackRegion,
    looped: bool,
    #[cfg(test)]
    grid: Option<MusicalGridConfig>,
    scheduled_transition: Option<QueuedTransitionCommand>,
    queued_after_bridge: Option<BridgeFollowup>,
    pre_entry_scheduled_slot: Option<usize>,
    loop_wrap_pre_entry_slot: Option<usize>,
    end_ramp_total: usize,
    loop_xfade_frames: usize,
    finished: bool,
}

impl PlaybackCursor {
    /// Creates a new `PlaybackCursor` ready to render interleaved `f32` audio frames.
    pub fn new(
        request: PlaybackRequest,
        device_sample_rate: u32,
        device_channels: u16,
        master_volume_bits: Arc<AtomicU32>,
    ) -> Result<Self, AuditionError> {
        let PlaybackRequest {
            audio,
            region,
            looped,
            gain: base_gain,
            grid,
            initial_transition,
        } = request;

        if audio.frame_count == 0 || audio.channels == 0 || audio.sample_rate == 0 {
            return Err(AuditionError::InvalidPlaybackRange(
                "Decoded PCM audio must have non-zero frames, channels, and sample rate."
                    .to_string(),
            ));
        }
        if device_sample_rate == 0 || device_channels == 0 {
            return Err(AuditionError::StreamError(
                "Output device must have non-zero sample rate and channel count.".to_string(),
            ));
        }
        if region.start_frame >= region.end_frame || region.end_frame > audio.frame_count {
            return Err(AuditionError::InvalidPlaybackRange(format!(
                "Playback region [{}, {}) is outside [0, {}).",
                region.start_frame, region.end_frame, audio.frame_count
            )));
        }

        let initial_volume =
            f32::from_bits(master_volume_bits.load(Ordering::Acquire)).clamp(0.0, 1.0);
        let shared = Arc::new(PlaybackSharedState::new(master_volume_bits, &region));
        if let Some(transition) = initial_transition {
            shared.queue_transition(transition, grid.as_ref())?;
        }
        let dev_sr = f64::from(device_sample_rate);
        let src_sr = f64::from(audio.sample_rate);
        let entry = region.entry_frame() as f64;
        let sanitized_gain = if base_gain.is_finite() && base_gain >= 0.0 {
            base_gain
        } else {
            1.0
        };
        let volume_smooth_alpha = (1.0 - (-1.0 / (VOLUME_SMOOTHING_TIME_CONST_SEC * dev_sr)).exp())
            .clamp(0.0, 1.0) as f32;
        let start_ramp_total = ms_to_frames(EDGE_RAMP_MS, device_sample_rate);
        let end_ramp_total = ms_to_frames(EDGE_RAMP_MS, device_sample_rate);
        let physical_end = region.one_shot_end_frame().min(audio.frame_count) as f64;

        let mut voices: [Option<ActiveVoice>; MAX_ACTIVE_VOICES] =
            [const { None }; MAX_ACTIVE_VOICES];
        voices[0] = Some(ActiveVoice {
            source_pos: entry,
            region_start: region.start_frame as f64,
            region_end: region.end_frame as f64,
            physical_end,
            loop_while_fading: false,
            gain_env: VoiceGainEnv::Unity,
            start_ramp_elapsed: 0,
            start_ramp_total,
            is_primary: true,
        });

        Ok(Self {
            audio,
            shared,
            device_sample_rate,
            device_channels: usize::from(device_channels),
            step_per_device_frame: src_sr / dev_sr,
            base_gain: sanitized_gain,
            smoothed_volume: initial_volume,
            volume_smooth_alpha,
            voices,
            primary_slot: 0,
            active_region: region,
            looped,
            #[cfg(test)]
            grid,
            scheduled_transition: None,
            queued_after_bridge: None,
            pre_entry_scheduled_slot: None,
            loop_wrap_pre_entry_slot: None,
            end_ramp_total,
            loop_xfade_frames: ms_to_frames(LOOP_CROSSFADE_MS, device_sample_rate),
            finished: false,
        })
    }

    /// Returns a handle to the shared lock-free telemetry and transition inbox.
    pub fn shared_state(&self) -> Arc<PlaybackSharedState> {
        Arc::clone(&self.shared)
    }

    /// Convenience helper for queuing a live quantized region transition directly on this cursor.
    #[cfg(test)]
    pub fn queue_region_transition(
        &mut self,
        transition: PendingRegionTransition,
    ) -> Result<u64, AuditionError> {
        self.shared.queue_transition(transition, self.grid.as_ref())
    }

    fn spawn_voice(&mut self, voice: ActiveVoice) -> usize {
        if let Some((idx, slot)) = self
            .voices
            .iter_mut()
            .enumerate()
            .find(|(_, v)| v.is_none())
        {
            *slot = Some(voice);
            return idx;
        }
        // Pool saturated: evict the quietest non-primary voice without allocating or panicking.
        let evict_idx = self
            .voices
            .iter()
            .enumerate()
            .filter(|(idx, v)| {
                *idx != self.primary_slot
                    && *idx != self.pre_entry_scheduled_slot.unwrap_or(usize::MAX)
                    && *idx != self.loop_wrap_pre_entry_slot.unwrap_or(usize::MAX)
                    && v.as_ref().is_some_and(|vc| !vc.is_primary)
            })
            .min_by(|(_, a), (_, b)| {
                let ga = a.as_ref().map_or(0.0, |v| v.gain_env.current_gain());
                let gb = b.as_ref().map_or(0.0, |v| v.gain_env.current_gain());
                ga.partial_cmp(&gb).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map_or_else(|| usize::from(self.primary_slot == 0), |(idx, _)| idx);
        self.voices[evict_idx] = Some(voice);
        evict_idx
    }

    fn retire_voice_slot(&mut self, slot: usize) {
        if let Some(entry) = self.voices.get_mut(slot) {
            *entry = None;
        }
    }

    fn compute_offset_frames(
        &self,
        target_region: &PlaybackRegion,
        offset_mode: Option<SmartLoopOffsetMode>,
        trigger_frame: u64,
    ) -> u64 {
        let mode = match offset_mode {
            Some(SmartLoopOffsetMode::Relative) => SmartLoopOffsetMode::Relative,
            Some(SmartLoopOffsetMode::Inverted) => SmartLoopOffsetMode::Inverted,
            _ => return 0,
        };
        let src_len = self
            .active_region
            .end_frame
            .saturating_sub(self.active_region.start_frame);
        let dst_len = target_region
            .end_frame
            .saturating_sub(target_region.start_frame);
        if src_len == 0 || dst_len == 0 {
            return 0;
        }
        let elapsed = trigger_frame.saturating_sub(self.active_region.start_frame);
        let raw_phase = (elapsed as f64 % src_len as f64) / (src_len as f64);
        let phase = if mode == SmartLoopOffsetMode::Inverted {
            1.0 - raw_phase
        } else {
            raw_phase
        };
        ((phase * dst_len as f64).round() as u64).min(dst_len.saturating_sub(1))
    }

    fn primary_source_pos(&self) -> f64 {
        self.voices[self.primary_slot]
            .as_ref()
            .map_or(0.0, |v| v.source_pos)
    }

    /// Renders interleaved `f32` audio into `output` without blocking or allocating.
    pub fn render_f32(&mut self, output: &mut [f32]) {
        if self.finished {
            output.fill(0.0);
            return;
        }

        // Poll any newly submitted transition from the UI thread without blocking.
        let new_cmd = self
            .shared
            .transition_inbox
            .try_lock()
            .ok()
            .and_then(|mut inbox| inbox.take());
        if let Some(cmd) = new_cmd {
            if let Some(old_pre) = self.pre_entry_scheduled_slot.take() {
                self.retire_voice_slot(old_pre);
            }
            self.scheduled_transition = Some(cmd);
        }

        let dev_ch = self.device_channels;
        if dev_ch == 0 {
            output.fill(0.0);
            return;
        }

        let target_volume =
            f32::from_bits(self.shared.master_volume_bits.load(Ordering::Acquire)).clamp(0.0, 1.0);
        let max_frame_pos = self.audio.frame_count.saturating_sub(1) as f64;
        let audio_frame_count_f = self.audio.frame_count as f64;
        let end_ramp_source_span = (self.end_ramp_total as f64) * self.step_per_device_frame;

        let mut offset = 0usize;
        while offset + dev_ch <= output.len() {
            // Smooth master volume once per output frame across all channels to prevent zipper noise.
            self.smoothed_volume +=
                (target_volume - self.smoothed_volume) * self.volume_smooth_alpha;
            if (target_volume - self.smoothed_volume).abs() < 1e-6 {
                self.smoothed_volume = target_volume;
            }
            let gain = self.base_gain * self.smoothed_volume;

            let prim_pos = self.primary_source_pos();

            // Early preEntry spawn for a pending quantized transition when fade-in is 0 ms.
            if let Some(ref cmd) = self.scheduled_transition
                && self.pre_entry_scheduled_slot.is_none()
                && cmd.transition.crossfade_ms <= 0.0
            {
                let incoming = cmd
                    .transition
                    .bridge_region
                    .as_ref()
                    .unwrap_or(&cmd.transition.target_region);
                let offset_frames = if cmd.transition.bridge_region.is_none() {
                    self.compute_offset_frames(
                        incoming,
                        cmd.transition.offset_mode,
                        cmd.trigger_frame,
                    )
                } else {
                    0
                };
                if offset_frames == 0 && incoming.pre_entry_frames > 0 {
                    let trigger_f = cmd.trigger_frame as f64;
                    let pre_start_f = trigger_f - incoming.pre_entry_frames as f64;
                    if prim_pos >= pre_start_f && prim_pos < trigger_f {
                        let remaining_to_trigger = (trigger_f - prim_pos).max(0.0);
                        let early_pos =
                            (incoming.start_frame as f64 - remaining_to_trigger).max(0.0);
                        let phys_end =
                            incoming.one_shot_end_frame().min(self.audio.frame_count) as f64;
                        let slot = self.spawn_voice(ActiveVoice {
                            source_pos: early_pos,
                            region_start: incoming.start_frame as f64,
                            region_end: incoming.end_frame as f64,
                            physical_end: phys_end,
                            loop_while_fading: false,
                            gain_env: VoiceGainEnv::Unity,
                            start_ramp_elapsed: 0,
                            start_ramp_total: 0,
                            is_primary: false,
                        });
                        self.pre_entry_scheduled_slot = Some(slot);
                    }
                }
            }

            // Check quantized transition trigger before emitting this frame.
            if let Some(ref cmd) = self.scheduled_transition
                && prim_pos >= cmd.trigger_frame as f64
            {
                let cmd = self
                    .scheduled_transition
                    .take()
                    .expect("checked Some above");
                self.activate_transition(cmd.transition, cmd.trigger_frame);
            }

            // Early preEntry spawn for bridge -> target handoff (matches Sequencer.ts L374 / L554–572).
            let active_end_f = self.active_region.end_frame as f64;
            let prim_pos = self.primary_source_pos();
            let bridge_pre_spawn = self.queued_after_bridge.as_ref().and_then(|followup| {
                if followup.pre_entry_voice_slot.is_none()
                    && followup.start_offset_frames == 0
                    && followup.target_region.pre_entry_frames > 0
                {
                    let pre_start_f = active_end_f - followup.target_region.pre_entry_frames as f64;
                    if prim_pos >= pre_start_f && prim_pos < active_end_f {
                        let rem_to_end = (active_end_f - prim_pos).max(0.0);
                        let early_pos =
                            (followup.target_region.start_frame as f64 - rem_to_end).max(0.0);
                        let phys_end = followup
                            .target_region
                            .one_shot_end_frame()
                            .min(self.audio.frame_count)
                            as f64;
                        return Some((
                            early_pos,
                            followup.target_region.start_frame as f64,
                            followup.target_region.end_frame as f64,
                            phys_end,
                        ));
                    }
                }
                None
            });
            if let Some((early_pos, r_start, r_end, phys_end)) = bridge_pre_spawn {
                let slot = self.spawn_voice(ActiveVoice {
                    source_pos: early_pos,
                    region_start: r_start,
                    region_end: r_end,
                    physical_end: phys_end,
                    loop_while_fading: false,
                    gain_env: VoiceGainEnv::Unity,
                    start_ramp_elapsed: 0,
                    start_ramp_total: 0,
                    is_primary: false,
                });
                if let Some(ref mut followup) = self.queued_after_bridge {
                    followup.pre_entry_voice_slot = Some(slot);
                }
            }

            // Early preEntry spawn for seamless loop wrap when no transition is queued.
            if self.scheduled_transition.is_none()
                && self.queued_after_bridge.is_none()
                && self.looped
                && self.active_region.pre_entry_frames > 0
                && self.loop_wrap_pre_entry_slot.is_none()
            {
                let pre_start_f = active_end_f - self.active_region.pre_entry_frames as f64;
                if prim_pos >= pre_start_f && prim_pos < active_end_f {
                    let rem_to_end = (active_end_f - prim_pos).max(0.0);
                    let early_pos = (self.active_region.start_frame as f64 - rem_to_end).max(0.0);
                    let phys_end = self
                        .active_region
                        .one_shot_end_frame()
                        .min(self.audio.frame_count) as f64;
                    let slot = self.spawn_voice(ActiveVoice {
                        source_pos: early_pos,
                        region_start: self.active_region.start_frame as f64,
                        region_end: active_end_f,
                        physical_end: phys_end,
                        loop_while_fading: false,
                        gain_env: VoiceGainEnv::Unity,
                        start_ramp_elapsed: 0,
                        start_ramp_total: 0,
                        is_primary: false,
                    });
                    self.loop_wrap_pre_entry_slot = Some(slot);
                }
            }

            // Check active region boundary (bridge -> target, seamless loop wrap, or one-shot end).
            let prim_pos = self.primary_source_pos();
            if prim_pos >= active_end_f {
                if let Some(followup) = self.queued_after_bridge.take() {
                    // Demote A_TO_B: keep alive to ring out any tail, otherwise retire cleanly.
                    let old_slot = self.primary_slot;
                    if let Some(ref mut old_v) = self.voices[old_slot] {
                        old_v.is_primary = false;
                        if old_v.source_pos >= old_v.physical_end {
                            self.voices[old_slot] = None;
                        }
                    }

                    // Promote B at FULL UNITY GAIN (matches Console 0.4.0 (5792402d) Sequencer.ts L374 / L479–480).
                    // Never disturb still-fading secondary voices (e.g. A when crossfade > bridge duration).
                    let target = followup.target_region;
                    let new_primary_slot = if let Some(early_slot) = followup.pre_entry_voice_slot {
                        if let Some(ref mut v) = self.voices[early_slot] {
                            v.is_primary = true;
                            v.gain_env = VoiceGainEnv::Unity;
                        }
                        early_slot
                    } else {
                        let start_frame = target
                            .start_frame
                            .saturating_add(followup.start_offset_frames)
                            .min(target.end_frame.saturating_sub(1));
                        let phys_end =
                            target.one_shot_end_frame().min(self.audio.frame_count) as f64;
                        self.spawn_voice(ActiveVoice {
                            source_pos: start_frame as f64,
                            region_start: target.start_frame as f64,
                            region_end: target.end_frame as f64,
                            physical_end: phys_end,
                            loop_while_fading: false,
                            gain_env: VoiceGainEnv::Unity,
                            start_ramp_elapsed: 0,
                            start_ramp_total: 0,
                            is_primary: true,
                        })
                    };
                    self.primary_slot = new_primary_slot;
                    self.active_region = target;
                    self.looped = followup.looped;
                    self.shared.set_active_region_telemetry(&self.active_region);
                } else if self.looped {
                    let old_slot = self.primary_slot;
                    let start_f = self.active_region.start_frame as f64;
                    let len = (active_end_f - start_f).max(1.0);
                    let overshoot = (prim_pos - active_end_f).rem_euclid(len);
                    let phys_end = self
                        .active_region
                        .one_shot_end_frame()
                        .min(self.audio.frame_count) as f64;

                    let new_primary_slot =
                        if let Some(early_slot) = self.loop_wrap_pre_entry_slot.take() {
                            if let Some(ref mut old_v) = self.voices[old_slot] {
                                old_v.is_primary = false;
                                if old_v.source_pos >= old_v.physical_end {
                                    self.voices[old_slot] = None;
                                }
                            }
                            if let Some(ref mut v) = self.voices[early_slot] {
                                v.is_primary = true;
                                v.gain_env = VoiceGainEnv::Unity;
                            }
                            early_slot
                        } else if self.active_region.tail_frames > 0 {
                            if let Some(ref mut old_v) = self.voices[old_slot] {
                                old_v.is_primary = false;
                            }
                            self.spawn_voice(ActiveVoice {
                                source_pos: start_f + overshoot,
                                region_start: start_f,
                                region_end: active_end_f,
                                physical_end: phys_end,
                                loop_while_fading: false,
                                gain_env: VoiceGainEnv::Unity,
                                start_ramp_elapsed: 0,
                                start_ramp_total: 0,
                                is_primary: true,
                            })
                        } else {
                            let cur_gain = self.voices[old_slot]
                                .as_ref()
                                .map_or(1.0, |v| v.gain_env.current_gain());
                            if let Some(ref mut old_v) = self.voices[old_slot] {
                                old_v.is_primary = false;
                                old_v.loop_while_fading = true;
                                old_v.gain_env = VoiceGainEnv::FadeOut {
                                    start_gain: cur_gain,
                                    elapsed_frames: 0,
                                    total_frames: self.loop_xfade_frames,
                                };
                            }
                            self.spawn_voice(ActiveVoice {
                                source_pos: start_f + overshoot,
                                region_start: start_f,
                                region_end: active_end_f,
                                physical_end: phys_end,
                                loop_while_fading: false,
                                gain_env: VoiceGainEnv::FadeIn {
                                    elapsed_frames: 0,
                                    total_frames: self.loop_xfade_frames,
                                },
                                start_ramp_elapsed: 0,
                                start_ramp_total: 0,
                                is_primary: true,
                            })
                        };
                    self.primary_slot = new_primary_slot;
                } else {
                    let stop_f = self.active_region.one_shot_end_frame() as f64;
                    let any_secondary = self
                        .voices
                        .iter()
                        .enumerate()
                        .any(|(i, v)| i != self.primary_slot && v.is_some());
                    if prim_pos >= stop_f && !any_secondary {
                        output[offset..].fill(0.0);
                        self.voices[self.primary_slot] = None;
                        self.finished = true;
                        self.shared
                            .current_frame
                            .store(self.active_region.one_shot_end_frame(), Ordering::Release);
                        self.shared.is_playing.store(false, Ordering::Release);
                        self.shared.clear_pending_lock_free();
                        return;
                    }
                }
            }

            // Sum all active voices for this frame.
            let frame_slice = &mut output[offset..offset + dev_ch];
            frame_slice.fill(0.0);
            let is_primary_looped = self.looped;
            let has_bridge_followup = self.queued_after_bridge.is_some();
            let has_scheduled_handoff = self.scheduled_transition.as_ref().is_some_and(|cmd| {
                self.voices[self.primary_slot]
                    .as_ref()
                    .is_some_and(|v| (cmd.trigger_frame as f64) <= v.physical_end)
            });

            for slot in 0..MAX_ACTIVE_VOICES {
                let sample_job = if let Some(ref mut voice) = self.voices[slot] {
                    let start_env = if voice.start_ramp_elapsed < voice.start_ramp_total {
                        let env =
                            (voice.start_ramp_elapsed as f32) / (voice.start_ramp_total as f32);
                        voice.start_ramp_elapsed += 1;
                        env
                    } else {
                        1.0
                    };

                    let is_natural_end_voice = !voice.loop_while_fading
                        && !matches!(voice.gain_env, VoiceGainEnv::FadeOut { .. })
                        && (!voice.is_primary
                            || (!is_primary_looped
                                && !has_bridge_followup
                                && !has_scheduled_handoff));
                    let end_env = if is_natural_end_voice && end_ramp_source_span > 0.0 {
                        let remaining = (voice.physical_end - voice.source_pos).max(0.0);
                        if remaining < end_ramp_source_span {
                            (remaining / end_ramp_source_span) as f32
                        } else {
                            1.0
                        }
                    } else {
                        1.0
                    };

                    let voice_gain = voice.gain_env.current_gain() * start_env * end_env;
                    let readable = voice.loop_while_fading
                        || (voice.source_pos < voice.physical_end
                            && voice.source_pos < audio_frame_count_f);
                    let job = (readable && voice_gain > 0.0)
                        .then(|| (voice.source_pos.clamp(0.0, max_frame_pos), voice_gain));

                    let env_alive = voice.gain_env.advance();
                    voice.source_pos += self.step_per_device_frame;
                    if voice.loop_while_fading && voice.source_pos >= voice.region_end {
                        let len = (voice.region_end - voice.region_start).max(1.0);
                        voice.source_pos = voice.region_start
                            + (voice.source_pos - voice.region_end).rem_euclid(len);
                    }

                    let retire = !voice.is_primary
                        && (!env_alive
                            || (!voice.loop_while_fading
                                && voice.source_pos >= voice.physical_end));
                    (job, retire)
                } else {
                    (None, false)
                };

                if let Some((cur_pos, voice_gain)) = sample_job.0 {
                    for (ch, out_slot) in frame_slice.iter_mut().enumerate() {
                        *out_slot += self.sample_mapped(cur_pos, ch) * voice_gain;
                    }
                }
                if sample_job.1 {
                    self.voices[slot] = None;
                }
            }

            for out_slot in frame_slice.iter_mut() {
                *out_slot = (*out_slot * gain).clamp(-1.0, 1.0);
            }

            offset += dev_ch;
        }

        // Zero any trailing partial frame if buffer length wasn't a multiple of device_channels.
        if offset < output.len() {
            output[offset..].fill(0.0);
        }

        let clamped_frame =
            (self.primary_source_pos().max(0.0).floor() as u64).min(self.audio.frame_count);
        self.shared
            .current_frame
            .store(clamped_frame, Ordering::Release);
    }

    fn activate_transition(&mut self, transition: PendingRegionTransition, trigger_frame: u64) {
        if let Some(wrap_pre) = self.loop_wrap_pre_entry_slot.take() {
            self.retire_voice_slot(wrap_pre);
        }

        let target_offset_frames = self.compute_offset_frames(
            &transition.target_region,
            transition.offset_mode,
            trigger_frame,
        );

        let old_slot = self.primary_slot;
        let (old_gain, old_remaining_src) =
            self.voices[old_slot].as_ref().map_or((0.0, 0.0), |v| {
                (
                    v.gain_env.current_gain(),
                    (v.physical_end - v.source_pos).max(0.0),
                )
            });
        let requested_xfade =
            if transition.crossfade_ms.is_finite() && transition.crossfade_ms > 0.0 {
                ms_to_frames(transition.crossfade_ms, self.device_sample_rate)
            } else {
                0
            };
        let xfade_frames = if self.looped {
            if requested_xfade > 0 {
                requested_xfade
            } else {
                ms_to_frames(DECLICK_CROSSFADE_MS, self.device_sample_rate)
            }
        } else {
            let rem_dev = (old_remaining_src / self.step_per_device_frame)
                .floor()
                .max(0.0) as usize;
            if rem_dev == 0 {
                0
            } else if requested_xfade > 0 {
                requested_xfade.min(rem_dev)
            } else {
                ms_to_frames(DECLICK_CROSSFADE_MS, self.device_sample_rate).min(rem_dev)
            }
        };

        // Demote outgoing primary voice; leave all other secondary voices untouched.
        if let Some(ref mut old_v) = self.voices[old_slot] {
            old_v.is_primary = false;
            if xfade_frames > 0 {
                old_v.loop_while_fading = self.looped;
                old_v.gain_env = VoiceGainEnv::FadeOut {
                    start_gain: old_gain,
                    elapsed_frames: 0,
                    total_frames: xfade_frames,
                };
            } else {
                self.voices[old_slot] = None;
            }
        }

        self.shared.clear_pending_lock_free();
        let early_pre = self.pre_entry_scheduled_slot.take();

        let (incoming_region, incoming_looped, incoming_offset_frames) =
            if let Some(bridge) = transition.bridge_region {
                self.queued_after_bridge = Some(BridgeFollowup {
                    target_region: transition.target_region,
                    looped: transition.looped,
                    start_offset_frames: target_offset_frames,
                    pre_entry_voice_slot: None,
                });
                (bridge, false, 0)
            } else {
                self.queued_after_bridge = None;
                (
                    transition.target_region,
                    transition.looped,
                    target_offset_frames,
                )
            };

        let new_primary_slot = if let Some(pre_slot) = early_pre
            && xfade_frames == 0
        {
            if let Some(ref mut v) = self.voices[pre_slot] {
                v.is_primary = true;
                v.gain_env = VoiceGainEnv::Unity;
            }
            pre_slot
        } else {
            if let Some(unused_pre) = early_pre {
                self.retire_voice_slot(unused_pre);
            }
            let start_frame = incoming_region
                .start_frame
                .saturating_add(incoming_offset_frames)
                .min(incoming_region.end_frame.saturating_sub(1));
            let phys_end = incoming_region
                .one_shot_end_frame()
                .min(self.audio.frame_count) as f64;
            let (gain_env, start_ramp_total) = if xfade_frames > 0 {
                (
                    VoiceGainEnv::FadeIn {
                        elapsed_frames: 0,
                        total_frames: xfade_frames,
                    },
                    0,
                )
            } else {
                // Seamless handoff with no overlap enters at immediate unity (matching Console
                // 0.4.0 (5792402d) Sequencer.ts L479–480 setVolume(playbackId, 1)), avoiding a 0.0 dip.
                (VoiceGainEnv::Unity, 0)
            };
            self.spawn_voice(ActiveVoice {
                source_pos: start_frame as f64,
                region_start: incoming_region.start_frame as f64,
                region_end: incoming_region.end_frame as f64,
                physical_end: phys_end,
                loop_while_fading: false,
                gain_env,
                start_ramp_elapsed: 0,
                start_ramp_total,
                is_primary: true,
            })
        };

        self.primary_slot = new_primary_slot;
        self.active_region = incoming_region;
        self.looped = incoming_looped;
        self.shared.set_active_region_telemetry(&self.active_region);
    }

    fn sample_mapped(&self, pos: f64, out_ch: usize) -> f32 {
        let src_ch = usize::from(self.audio.channels);
        if src_ch == 1 {
            // Mono source duplicated across all output channels.
            self.sample_source_linear(pos, 0)
        } else if self.device_channels == 1 {
            // Multi-channel source averaged to mono.
            let mut sum = 0.0_f32;
            for c in 0..src_ch {
                sum += self.sample_source_linear(pos, c);
            }
            sum / (src_ch as f32)
        } else if out_ch < src_ch {
            self.sample_source_linear(pos, out_ch)
        } else {
            0.0
        }
    }

    fn sample_source_linear(&self, pos: f64, ch: usize) -> f32 {
        let src_ch = usize::from(self.audio.channels);
        let max_idx = self.audio.frame_count.saturating_sub(1) as usize;
        let idx0 = (pos.max(0.0).floor() as usize).min(max_idx);
        let idx1 = idx0.saturating_add(1).min(max_idx);
        let frac = (pos - idx0 as f64).clamp(0.0, 1.0) as f32;

        let s0 = self
            .audio
            .samples
            .get(idx0 * src_ch + ch)
            .copied()
            .unwrap_or(0.0);
        let s1 = self
            .audio
            .samples
            .get(idx1 * src_ch + ch)
            .copied()
            .unwrap_or(s0);
        s0 + (s1 - s0) * frac
    }

    #[cfg(test)]
    pub fn active_region_id(&self) -> Option<&str> {
        self.active_region.region_id.as_deref()
    }
}

fn ms_to_frames(ms: f64, sample_rate: u32) -> usize {
    if !ms.is_finite() || ms <= 0.0 || sample_rate == 0 {
        return 0;
    }
    ((ms * f64::from(sample_rate)) / 1000.0).round().max(1.0) as usize
}

fn clamp_volume(volume: f32) -> f32 {
    if volume.is_finite() {
        volume.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Pluggable local audio output backend (not `: Send` because `cpal::Stream` is `!Send` on some OSes).
pub trait AudioOutputBackend {
    fn play(&mut self, request: PlaybackRequest) -> Result<(), AuditionError>;
    fn queue_region_transition(
        &mut self,
        transition: PendingRegionTransition,
    ) -> Result<u64, AuditionError>;
    fn stop(&mut self);
    fn set_volume(&mut self, volume: f32);
    fn volume(&self) -> f32;
    fn playback_state(&self) -> BackendPlaybackState;
    #[cfg(test)]
    fn has_active_stream(&self) -> bool;
}

struct ActiveCpalStream {
    stream: Stream,
    shared: Arc<PlaybackSharedState>,
    grid: Option<MusicalGridConfig>,
}

/// Production hardware backend powered by `cpal`.
///
/// Opens the host default output device lazily on first `play()` call so startup
/// never fails on headless machines without sound hardware.
pub struct CpalAudioBackend {
    volume_bits: Arc<AtomicU32>,
    active: Option<ActiveCpalStream>,
}

impl Default for CpalAudioBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CpalAudioBackend {
    pub fn new() -> Self {
        Self {
            volume_bits: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            active: None,
        }
    }
}

impl Drop for CpalAudioBackend {
    fn drop(&mut self) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.stop();
        }));
    }
}

impl AudioOutputBackend for CpalAudioBackend {
    fn play(&mut self, request: PlaybackRequest) -> Result<(), AuditionError> {
        self.stop();

        let host = cpal::default_host();
        let device = host.default_output_device().ok_or_else(|| {
            AuditionError::NoOutputDevice("No default audio output device found.".to_string())
        })?;
        let supported = device.default_output_config().map_err(|err| {
            AuditionError::StreamError(format!("Failed to query output config: {err}"))
        })?;

        let sample_format = supported.sample_format();
        let stream_config: StreamConfig = supported.into();
        let grid = request.grid;

        let cursor = PlaybackCursor::new(
            request,
            stream_config.sample_rate.0,
            stream_config.channels,
            Arc::clone(&self.volume_bits),
        )?;
        let shared = cursor.shared_state();

        let stream = match sample_format {
            SampleFormat::F32 => build_typed_stream::<f32>(&device, &stream_config, cursor)?,
            SampleFormat::I16 => build_typed_stream::<i16>(&device, &stream_config, cursor)?,
            SampleFormat::U16 => build_typed_stream::<u16>(&device, &stream_config, cursor)?,
            SampleFormat::I32 => build_typed_stream::<i32>(&device, &stream_config, cursor)?,
            SampleFormat::F64 => build_typed_stream::<f64>(&device, &stream_config, cursor)?,
            other => {
                return Err(AuditionError::StreamError(format!(
                    "Unsupported output device sample format: {other:?}"
                )));
            }
        };

        stream.play().map_err(|err| {
            AuditionError::StreamError(format!("Failed to start audio stream: {err}"))
        })?;

        self.active = Some(ActiveCpalStream {
            stream,
            shared,
            grid,
        });
        Ok(())
    }

    fn queue_region_transition(
        &mut self,
        transition: PendingRegionTransition,
    ) -> Result<u64, AuditionError> {
        let Some(ref active) = self.active else {
            return Err(AuditionError::StreamError(
                "No active audio stream to queue a region transition on.".to_string(),
            ));
        };
        active
            .shared
            .queue_transition(transition, active.grid.as_ref())
    }

    fn stop(&mut self) {
        if let Some(active) = self.active.take() {
            active.shared.is_playing.store(false, Ordering::Release);
            active.shared.clear_pending_lock_free();
            // Pause and drop explicitly so the OS audio thread is joined before TLS teardown.
            let _ = active.stream.pause();
            drop(active.stream);
        }
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume_bits
            .store(clamp_volume(volume).to_bits(), Ordering::Release);
    }

    fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Acquire))
    }

    fn playback_state(&self) -> BackendPlaybackState {
        self.active
            .as_ref()
            .map_or_default(|active| active.shared.snapshot())
    }

    #[cfg(test)]
    fn has_active_stream(&self) -> bool {
        self.active.is_some()
    }
}

fn build_typed_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut cursor: PlaybackCursor,
) -> Result<Stream, AuditionError>
where
    T: SizedSample + FromSample<f32>,
{
    let mut scratch = vec![0.0_f32; 4096];
    let err_shared = cursor.shared_state();
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                if scratch.len() < data.len() {
                    scratch.resize(data.len(), 0.0);
                }
                let buf = &mut scratch[..data.len()];
                cursor.render_f32(buf);
                for (dst, &src) in data.iter_mut().zip(buf.iter()) {
                    *dst = T::from_sample(src);
                }
            },
            move |_err| {
                err_shared.is_playing.store(false, Ordering::Release);
            },
            None,
        )
        .map_err(|err| AuditionError::StreamError(format!("Failed to build audio stream: {err}")))
}

/// Deterministic headless backend backed by a real `PlaybackCursor` (zero audio hardware access).
pub struct NoopAudioBackend {
    volume_bits: Arc<AtomicU32>,
    active_cursor: Option<PlaybackCursor>,
    active_grid: Option<MusicalGridConfig>,
    #[cfg(test)]
    shared_handle: Option<Arc<Mutex<Option<PlaybackCursor>>>>,
}

impl Default for NoopAudioBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl NoopAudioBackend {
    pub fn new() -> Self {
        Self {
            volume_bits: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            active_cursor: None,
            active_grid: None,
            #[cfg(test)]
            shared_handle: None,
        }
    }

    /// Creates a headless backend sharing its active `PlaybackCursor` with a test harness
    /// so tests can deterministically advance frames while `DesktopController` owns the backend.
    #[cfg(test)]
    pub fn new_test_controlled() -> (Self, TestAudioControl) {
        let handle = Arc::new(Mutex::new(None));
        let volume_bits = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
        let control = TestAudioControl {
            cursor: Arc::clone(&handle),
            volume_bits: Arc::clone(&volume_bits),
        };
        let backend = Self {
            volume_bits,
            active_cursor: None,
            active_grid: None,
            shared_handle: Some(handle),
        };
        (backend, control)
    }
}

#[cfg(test)]
pub struct TestAudioControl {
    cursor: Arc<Mutex<Option<PlaybackCursor>>>,
    volume_bits: Arc<AtomicU32>,
}

#[cfg(test)]
impl TestAudioControl {
    /// Renders `frames` frames from the currently active headless cursor and returns the buffer.
    pub fn advance_frames(&self, frames: usize) -> Vec<f32> {
        let mut guard = self.cursor.lock().expect("test cursor lock poisoned");
        let Some(cursor) = guard.as_mut() else {
            return Vec::new();
        };
        let channels = cursor.device_channels;
        let mut out = vec![0.0_f32; frames * channels];
        cursor.render_f32(&mut out);
        out
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Acquire))
    }
}

impl AudioOutputBackend for NoopAudioBackend {
    fn play(&mut self, request: PlaybackRequest) -> Result<(), AuditionError> {
        self.stop();

        let grid = request.grid;
        let dev_sr = request.audio.sample_rate;
        let dev_ch = request.audio.channels;
        let cursor = PlaybackCursor::new(request, dev_sr, dev_ch, Arc::clone(&self.volume_bits))?;

        self.active_grid = grid;
        #[cfg(test)]
        if let Some(ref handle) = self.shared_handle {
            *handle.lock().expect("test cursor lock poisoned") = Some(cursor);
            return Ok(());
        }
        self.active_cursor = Some(cursor);
        Ok(())
    }

    fn queue_region_transition(
        &mut self,
        transition: PendingRegionTransition,
    ) -> Result<u64, AuditionError> {
        #[cfg(test)]
        if let Some(ref handle) = self.shared_handle {
            let guard = handle.lock().expect("test cursor lock poisoned");
            let Some(ref cursor) = *guard else {
                return Err(AuditionError::StreamError(
                    "No active audio stream to queue a region transition on.".to_string(),
                ));
            };
            return cursor
                .shared_state()
                .queue_transition(transition, self.active_grid.as_ref());
        }
        let Some(ref cursor) = self.active_cursor else {
            return Err(AuditionError::StreamError(
                "No active audio stream to queue a region transition on.".to_string(),
            ));
        };
        cursor
            .shared_state()
            .queue_transition(transition, self.active_grid.as_ref())
    }

    fn stop(&mut self) {
        #[cfg(test)]
        if let Some(ref handle) = self.shared_handle
            && let Some(cursor) = handle.lock().expect("test cursor lock poisoned").take()
        {
            cursor
                .shared_state()
                .is_playing
                .store(false, Ordering::Release);
            cursor.shared_state().clear_pending_lock_free();
        }
        if let Some(cursor) = self.active_cursor.take() {
            cursor
                .shared_state()
                .is_playing
                .store(false, Ordering::Release);
            cursor.shared_state().clear_pending_lock_free();
        }
        self.active_grid = None;
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume_bits
            .store(clamp_volume(volume).to_bits(), Ordering::Release);
    }

    fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Acquire))
    }

    fn playback_state(&self) -> BackendPlaybackState {
        #[cfg(test)]
        if let Some(ref handle) = self.shared_handle {
            return handle
                .lock()
                .expect("test cursor lock poisoned")
                .as_ref()
                .map_or_default(|c| c.shared_state().snapshot());
        }
        self.active_cursor
            .as_ref()
            .map_or_default(|c| c.shared_state().snapshot())
    }

    #[cfg(test)]
    fn has_active_stream(&self) -> bool {
        if let Some(ref handle) = self.shared_handle {
            return handle.lock().expect("test cursor lock poisoned").is_some();
        }
        self.active_cursor.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let ext_flt =
            build_extensible_wav(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, 2, 44_100, 32, &flt_data);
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
            compute_next_quantized_frame(
                10_000,
                200_000,
                AuditionQuantizeMode::Immediate,
                Some(&g48)
            ),
            10_000
        );
        assert_eq!(
            compute_next_quantized_frame(
                10_000,
                200_000,
                AuditionQuantizeMode::NextBeat,
                Some(&g48)
            ),
            24_000
        );
        assert_eq!(
            compute_next_quantized_frame(
                10_000,
                200_000,
                AuditionQuantizeMode::NextBar,
                Some(&g48)
            ),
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
            compute_next_quantized_frame(
                10_000,
                200_000,
                AuditionQuantizeMode::RegionEnd,
                Some(&g48)
            ),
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
        assert!(!beats[1].is_bar && beats[1].beat_number == 2);
        assert!(beats[4].is_bar && beats[4].bar_number == 2);
        assert!(
            beats[8].is_bar && beats[8].bar_number == 3 && (beats[8].position - 1.0).abs() < 1e-6
        );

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

        let region =
            PlaybackRegion::from_smart_loop("verse", 200.0, 600.0, 100.0, 150.0, 1_000, 1_000)
                .unwrap();
        assert_eq!(region.entry_frame(), 100);
        assert_eq!(region.one_shot_end_frame(), 750);

        // Looped: plays pre-entry once (100..200), then loops [200..600) without entering tail.
        let vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
        let mut loop_cursor = PlaybackCursor::new(
            PlaybackRequest {
                audio: audio.clone(),
                region: region.clone(),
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
        let region_a =
            PlaybackRegion::from_smart_loop("a", 0.0, 400.0, 0.0, 0.0, 1_000, 1_000).unwrap();
        let bridge =
            PlaybackRegion::from_smart_loop("bridge", 400.0, 500.0, 0.0, 0.0, 1_000, 1_000)
                .unwrap();
        let region_b =
            PlaybackRegion::from_smart_loop("b", 500.0, 900.0, 0.0, 0.0, 1_000, 1_000).unwrap();

        let vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
        let mut cursor = PlaybackCursor::new(
            PlaybackRequest {
                audio: audio.clone(),
                region: region_a.clone(),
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
                target_region: region_b.clone(),
                bridge_region: None,
                quantize: AuditionQuantizeMode::NextBeat,
                looped: true,
                crossfade_ms: 0.0,
                offset_mode: None,
            })
            .unwrap();
        assert_eq!(trigger, 250);
        assert_eq!(
            cursor.shared_state().snapshot().queued_region_id.as_deref(),
            Some("b")
        );

        // Render 140 frames (up to frame 240) -> still in A
        let mut pre = vec![0.0_f32; 140];
        cursor.render_f32(&mut pre);
        assert_eq!(cursor.active_region_id(), Some("a"));
        assert!((pre[139] - 0.2).abs() < 1e-4);

        // Render 60 frames (crosses 250) -> switched into B and telemetry cleared
        let mut post = vec![0.0_f32; 60];
        cursor.render_f32(&mut post);
        assert_eq!(cursor.active_region_id(), Some("b"));
        assert!((post[50] - 0.9).abs() < 1e-4);
        assert_eq!(
            cursor.shared_state().snapshot().pending_transition_frame,
            None
        );
        assert_eq!(cursor.shared_state().snapshot().queued_region_id, None);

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
        assert_eq!(bridged.active_region_id(), Some("bridge"));
        assert!((until_bridge[349] - 0.5).abs() < 1e-4);

        let mut into_target = vec![0.0_f32; 100];
        bridged.render_f32(&mut into_target);
        assert_eq!(bridged.active_region_id(), Some("b"));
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
        let region_a =
            PlaybackRegion::from_smart_loop("a", 0.0, 48_000.0, 0.0, 0.0, 48_000, 96_000).unwrap();
        let region_b =
            PlaybackRegion::from_smart_loop("b", 48_000.0, 96_000.0, 0.0, 0.0, 48_000, 96_000)
                .unwrap();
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

        let a = PlaybackRegion::from_smart_loop("a", 0.0, 48_000.0, 0.0, 0.0, sr, total as u64)
            .unwrap();
        let bridge = PlaybackRegion::from_smart_loop(
            "bridge",
            48_000.0,
            72_000.0,
            0.0,
            0.0,
            sr,
            total as u64,
        )
        .unwrap();
        let b =
            PlaybackRegion::from_smart_loop("b", 72_000.0, 120_000.0, 0.0, 0.0, sr, total as u64)
                .unwrap();
        let grid = MusicalGridConfig::new(120.0, 4, 960, sr).unwrap();

        // Case 1: crossfade_ms = 500 ms == bridge duration (24,000 frames)
        let vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
        let mut cursor = PlaybackCursor::new(
            PlaybackRequest {
                audio: Arc::clone(&audio),
                region: a.clone(),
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
                target_region: b.clone(),
                bridge_region: Some(bridge.clone()),
                quantize: AuditionQuantizeMode::Immediate,
                looped: true,
                crossfade_ms: 500.0,
                offset_mode: None,
            })
            .unwrap();

        let mut out = vec![0.0_f32; 26_000];
        cursor.render_f32(&mut out);
        assert_eq!(cursor.active_region_id(), Some("b"));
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
        let short_bridge = PlaybackRegion::from_smart_loop(
            "bridge_short",
            48_000.0,
            57_600.0,
            0.0,
            0.0,
            sr,
            total as u64,
        )
        .unwrap();
        let vol2 = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
        let mut cursor3 = PlaybackCursor::new(
            PlaybackRequest {
                audio: Arc::clone(&audio),
                region: a.clone(),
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
                target_region: b.clone(),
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
        let bridge_tail = PlaybackRegion::from_smart_loop(
            "bridge_tail",
            48_000.0,
            60_000.0,
            50.0,
            100.0,
            sr,
            total as u64,
        )
        .unwrap();
        let b_pre = PlaybackRegion::from_smart_loop(
            "b_pre",
            72_000.0,
            108_000.0,
            50.0,
            100.0,
            sr,
            total as u64,
        )
        .unwrap();
        let vol3 = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
        let mut cursor_pt = PlaybackCursor::new(
            PlaybackRequest {
                audio: pre_audio,
                region: a.clone(),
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
        assert_eq!(cursor_pt.active_region_id(), Some("b_pre"));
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
        assert_eq!(cursor_end.active_region_id(), Some("b"));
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
        let a = PlaybackRegion::from_smart_loop("a", 0.0, 48_000.0, 0.0, 0.0, sr, total as u64)
            .unwrap();
        let b =
            PlaybackRegion::from_smart_loop("b", 48_000.0, 96_000.0, 50.0, 0.0, sr, total as u64)
                .unwrap();
        let grid = MusicalGridConfig::new(120.0, 4, 960, sr).unwrap();

        // Relative offset at quarter way through A (12,000 / 48,000 = 0.25) -> B starts at 0.4.
        let vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
        let mut rel = PlaybackCursor::new(
            PlaybackRequest {
                audio: Arc::clone(&audio),
                region: a.clone(),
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
            target_region: b.clone(),
            bridge_region: None,
            quantize: AuditionQuantizeMode::Immediate,
            looped: true,
            crossfade_ms: 0.0,
            offset_mode: Some(SmartLoopOffsetMode::Relative),
        })
        .unwrap();
        let mut rel_out = vec![0.0_f32; 2_000];
        rel.render_f32(&mut rel_out);
        assert_eq!(rel.active_region_id(), Some("b"));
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
        assert_eq!(inv.active_region_id(), Some("b"));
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
}
