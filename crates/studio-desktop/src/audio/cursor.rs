//! Lock-free real-time multi-voice `PlaybackCursor`, region token indexing,
//! and quantized `SmartLoop` transition engine (zero heap allocations or drops on RT thread).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use studio_core::operations::SmartLoopOffsetMode;

use super::AuditionError;
use super::decoder::DecodedPcmAudio;
use super::grid::{AuditionQuantizeMode, MusicalGridConfig, compute_next_quantized_frame};

/// Sentinel stored in `pending_transition_frame` when no transition is queued.
const NO_PENDING_TRANSITION: u64 = u64::MAX;
/// Sentinel value stored in atomic region telemetry when no region is active or queued.
pub(crate) const REGION_NONE: u32 = u32::MAX;
/// De-click ramp duration applied at playback start and one-shot end.
const EDGE_RAMP_MS: f64 = 2.0;
/// Seamless de-click crossfade duration at `SmartLoop` region wrap boundaries.
const LOOP_CROSSFADE_MS: f64 = 4.0;
/// Short anti-click crossfade used only when a `SmartLoop` transition specifies 0 ms crossfade.
const DECLICK_CROSSFADE_MS: f64 = 4.0;
/// Exponential one-pole smoothing time constant (~18 ms) for zipper-free live volume control.
const VOLUME_SMOOTHING_TIME_CONST_SEC: f64 = 0.018;
/// Fixed-capacity polyphony for overlapping `SmartLoop` voices (no heap allocation in audio callback).
const MAX_ACTIVE_VOICES: usize = 16;

/// Compact, `Copy` index into a UI-side `RegionIdTable` (`Arc<[String]>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct RegionToken(u32);

impl RegionToken {
    /// Wraps a non-sentinel region table index.
    pub(crate) const fn new(index: u32) -> Option<Self> {
        if index == REGION_NONE {
            None
        } else {
            Some(Self(index))
        }
    }

    /// Returns the raw table index.
    pub(crate) const fn index(self) -> usize {
        self.0 as usize
    }

    /// Encodes an optional token for atomic storage (`REGION_NONE` represents `None`).
    pub(crate) const fn to_raw(token: Option<Self>) -> u32 {
        match token {
            Some(t) => t.0,
            None => REGION_NONE,
        }
    }

    /// Decodes a raw atomic token value back into `Option<RegionToken>`.
    pub(crate) const fn from_raw(raw: u32) -> Option<Self> {
        Self::new(raw)
    }
}

/// UI-side region-ID lookup table backed by an immutable `Arc<[String]>`.
///
/// Owned exclusively on the UI/controller side and never accessed from the real-time audio thread.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RegionIdTable {
    ids: Arc<[String]>,
}

impl RegionIdTable {
    /// Creates an empty lookup table with no region entries.
    pub(crate) fn empty() -> Self {
        Self { ids: Arc::from([]) }
    }

    /// Builds a deduplicated immutable lookup table preserving first-seen insertion order.
    pub(crate) fn from_ids(ids: impl IntoIterator<Item = String>) -> Self {
        let mut unique: Vec<String> = Vec::new();
        for id in ids {
            if !unique.iter().any(|existing| existing == &id) {
                unique.push(id);
            }
        }
        Self {
            ids: Arc::from(unique),
        }
    }

    /// Returns the token for an already-registered region ID without allocating.
    pub(crate) fn token_for(&self, id: &str) -> Option<RegionToken> {
        let idx = self.ids.iter().position(|existing| existing == id)?;
        u32::try_from(idx).ok().and_then(RegionToken::new)
    }

    /// Returns the existing token for `id`, or rebuilds the UI-side table with `id` appended.
    pub(crate) fn intern(&mut self, id: &str) -> Option<RegionToken> {
        if let Some(existing) = self.token_for(id) {
            return Some(existing);
        }
        let next_idx = u32::try_from(self.ids.len()).ok()?;
        let token = RegionToken::new(next_idx)?;
        let mut next = Vec::with_capacity(self.ids.len().saturating_add(1));
        next.extend(self.ids.iter().cloned());
        next.push(id.to_string());
        self.ids = Arc::from(next);
        Some(token)
    }

    /// Resolves an optional token back to its region ID string on the UI thread.
    pub(crate) fn resolve(&self, token: Option<RegionToken>) -> Option<&str> {
        let idx = token?.index();
        self.ids.get(idx).map(String::as_str)
    }

    /// Resolves a raw atomic token value (`REGION_NONE` maps to `None`).
    #[cfg(test)]
    pub(crate) fn resolve_raw(&self, raw: u32) -> Option<&str> {
        self.resolve(RegionToken::from_raw(raw))
    }
}

/// Numeric `SmartLoop` bounds passed to `PlaybackRegion::from_smart_loop`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SmartLoopPlaybackSpec {
    pub(crate) start_sample: f64,
    pub(crate) end_sample: f64,
    pub(crate) pre_entry_ms: f64,
    pub(crate) tail_ms: f64,
    pub(crate) sample_rate: u32,
    pub(crate) frame_count: u64,
}

/// Playback window within a decoded WAV asset (`Copy`, zero heap allocations/drops).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlaybackRegion {
    pub(crate) region_token: Option<RegionToken>,
    pub(crate) start_frame: u64,
    pub(crate) end_frame: u64,
    pub(crate) pre_entry_frames: u64,
    pub(crate) tail_frames: u64,
}

impl PlaybackRegion {
    /// Covers the entire decoded asset `[0..frame_count)`.
    pub(crate) fn full_track(frame_count: u64) -> Result<Self, AuditionError> {
        if frame_count == 0 {
            return Err(AuditionError::InvalidPlaybackRange(
                "Cannot play an empty 0-frame audio asset.".to_string(),
            ));
        }
        Ok(Self {
            region_token: None,
            start_frame: 0,
            end_frame: frame_count,
            pre_entry_frames: 0,
            tail_frames: 0,
        })
    }

    /// Converts a `SmartLoop` region definition (`sample` bounds + `ms` preEntry/tail)
    /// into clamped source frame bounds carrying only a `Copy` `RegionToken`.
    pub(crate) fn from_smart_loop(
        region_token: RegionToken,
        region_label: &str,
        spec: SmartLoopPlaybackSpec,
    ) -> Result<Self, AuditionError> {
        let SmartLoopPlaybackSpec {
            start_sample,
            end_sample,
            pre_entry_ms,
            tail_ms,
            sample_rate,
            frame_count,
        } = spec;

        if frame_count == 0 || sample_rate == 0 {
            return Err(AuditionError::InvalidPlaybackRange(format!(
                "Cannot play SmartLoop region '{region_label}' on an empty audio buffer."
            )));
        }
        if !start_sample.is_finite() || !end_sample.is_finite() {
            return Err(AuditionError::InvalidPlaybackRange(format!(
                "SmartLoop region '{region_label}' has non-finite sample bounds."
            )));
        }

        let start_frame = start_sample.max(0.0).round() as u64;
        let end_frame = (end_sample.max(0.0).round() as u64).min(frame_count);
        if start_frame >= end_frame {
            return Err(AuditionError::InvalidPlaybackRange(format!(
                "SmartLoop region '{region_label}' has invalid frame range [{start_frame}..{end_frame}) (asset has {frame_count} frames)."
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
            region_token: Some(region_token),
            start_frame,
            end_frame,
            pre_entry_frames,
            tail_frames,
        })
    }

    pub(super) const fn entry_frame(&self) -> u64 {
        self.start_frame.saturating_sub(self.pre_entry_frames)
    }

    pub(super) const fn one_shot_end_frame(&self) -> u64 {
        self.end_frame.saturating_add(self.tail_frames)
    }
}

/// Request to switch an actively playing `SmartLoop` stream to a target region (`Copy`, drop-free).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PendingRegionTransition {
    pub(crate) target_region: PlaybackRegion,
    pub(crate) bridge_region: Option<PlaybackRegion>,
    pub(crate) quantize: AuditionQuantizeMode,
    pub(crate) looped: bool,
    /// Dual-voice equal-power crossfade duration in milliseconds (`0.0` uses a 4 ms anti-click ramp).
    pub(crate) crossfade_ms: f64,
    /// Optional phase-matched destination offset mode (matching Console `0.4.0` (`5792402d`) `offsetMode`).
    pub(crate) offset_mode: Option<SmartLoopOffsetMode>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct QueuedTransitionCommand {
    trigger_frame: u64,
    transition: PendingRegionTransition,
}

/// Live lock-free telemetry snapshot pulled from an audio backend on the UI thread.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct BackendPlaybackState {
    pub(crate) is_playing: bool,
    pub(crate) current_frame: u64,
    pub(crate) active_region_token: Option<RegionToken>,
    pub(crate) queued_region_token: Option<RegionToken>,
    pub(crate) pending_transition_frame: Option<u64>,
}

/// Lock-free atomic telemetry and `try_lock` transition inbox shared between UI and audio callback.
pub(crate) struct PlaybackSharedState {
    current_frame: AtomicU64,
    is_playing: AtomicBool,
    master_volume_bits: Arc<AtomicU32>,
    pending_transition_frame: AtomicU64,
    active_region_end: AtomicU64,
    active_region_token: AtomicU32,
    queued_region_token: AtomicU32,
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
            active_region_token: AtomicU32::new(RegionToken::to_raw(initial_region.region_token)),
            queued_region_token: AtomicU32::new(REGION_NONE),
            transition_inbox: Mutex::new(None),
        }
    }

    pub(super) fn mark_stopped(&self) {
        self.is_playing.store(false, Ordering::Release);
        self.clear_pending_lock_free();
    }

    pub(super) fn mark_error_stopped(&self) {
        self.is_playing.store(false, Ordering::Release);
    }

    fn clear_pending_lock_free(&self) {
        self.pending_transition_frame
            .store(NO_PENDING_TRANSITION, Ordering::Release);
        self.queued_region_token
            .store(REGION_NONE, Ordering::Release);
    }

    fn set_active_region_telemetry(&self, region: &PlaybackRegion) {
        self.active_region_end
            .store(region.end_frame, Ordering::Release);
        self.active_region_token
            .store(RegionToken::to_raw(region.region_token), Ordering::Release);
    }

    /// Computes the exact quantized trigger frame and queues a transition for the audio callback.
    pub(crate) fn queue_transition(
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

        self.queued_region_token.store(
            RegionToken::to_raw(transition.target_region.region_token),
            Ordering::Release,
        );
        self.pending_transition_frame
            .store(trigger_frame, Ordering::Release);
        if let Ok(mut inbox_guard) = self.transition_inbox.lock() {
            *inbox_guard = Some(QueuedTransitionCommand {
                trigger_frame,
                transition,
            });
        }
        Ok(trigger_frame)
    }

    /// Reads the latest telemetry strictly via lock-free atomic loads.
    pub(crate) fn snapshot(&self) -> BackendPlaybackState {
        let pending_raw = self.pending_transition_frame.load(Ordering::Acquire);
        let active_raw = self.active_region_token.load(Ordering::Acquire);
        let queued_raw = self.queued_region_token.load(Ordering::Acquire);
        BackendPlaybackState {
            is_playing: self.is_playing.load(Ordering::Acquire),
            current_frame: self.current_frame.load(Ordering::Acquire),
            active_region_token: RegionToken::from_raw(active_raw),
            queued_region_token: RegionToken::from_raw(queued_raw),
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
    #[inline]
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
    #[inline]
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

#[derive(Debug, Clone, Copy)]
pub(super) struct ActiveVoice {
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

#[derive(Debug, Clone, Copy)]
pub(super) struct BridgeFollowup {
    target_region: PlaybackRegion,
    looped: bool,
    start_offset_frames: u64,
    pre_entry_voice_slot: Option<usize>,
}

/// Complete playback request passed to an `AudioOutputBackend`.
#[derive(Debug, Clone)]
pub(crate) struct PlaybackRequest {
    pub(crate) audio: Arc<DecodedPcmAudio>,
    pub(crate) region: PlaybackRegion,
    pub(crate) looped: bool,
    pub(crate) gain: f32,
    pub(crate) grid: Option<MusicalGridConfig>,
    pub(crate) initial_transition: Option<PendingRegionTransition>,
}

const fn assert_copy<T: Copy>() {}

/// Compiles only when all real-time transition and voice types are `Copy` and require zero drop code.
pub(super) const fn assert_rt_types_drop_free() {
    const {
        assert_copy::<RegionToken>();
        assert_copy::<PlaybackRegion>();
        assert_copy::<PendingRegionTransition>();
        assert_copy::<QueuedTransitionCommand>();
        assert_copy::<BridgeFollowup>();
        assert_copy::<ActiveVoice>();
        assert_copy::<BackendPlaybackState>();

        assert!(!core::mem::needs_drop::<RegionToken>());
        assert!(!core::mem::needs_drop::<PlaybackRegion>());
        assert!(!core::mem::needs_drop::<PendingRegionTransition>());
        assert!(!core::mem::needs_drop::<QueuedTransitionCommand>());
        assert!(!core::mem::needs_drop::<BridgeFollowup>());
        assert!(!core::mem::needs_drop::<ActiveVoice>());
        assert!(!core::mem::needs_drop::<BackendPlaybackState>());
    }
}

/// Sample-accurate multi-voice PCM playback engine with linear resampling, channel mapping,
/// zipper-free smoothed volume, and faithful Console `0.4.0` (`5792402d`) `SmartLoop` transitions.
pub(crate) struct PlaybackCursor {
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
    pub(crate) fn new(
        request: PlaybackRequest,
        device_sample_rate: u32,
        device_channels: u16,
        master_volume_bits: Arc<AtomicU32>,
    ) -> Result<Self, AuditionError> {
        assert_rt_types_drop_free();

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
        if let Some(first_slot) = voices.first_mut() {
            *first_slot = Some(ActiveVoice {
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
        }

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
    pub(crate) fn shared_state(&self) -> Arc<PlaybackSharedState> {
        Arc::clone(&self.shared)
    }

    #[cfg(test)]
    pub(super) const fn device_channels(&self) -> usize {
        self.device_channels
    }

    /// Convenience helper for queuing a live quantized region transition directly on this cursor.
    #[cfg(test)]
    pub(crate) fn queue_region_transition(
        &mut self,
        transition: PendingRegionTransition,
    ) -> Result<u64, AuditionError> {
        self.shared.queue_transition(transition, self.grid.as_ref())
    }

    #[cfg(test)]
    pub(crate) const fn active_region_token(&self) -> Option<RegionToken> {
        self.active_region.region_token
    }

    /// Renders interleaved `f32` audio into `output` without blocking, allocating, or panicking.
    pub(crate) fn render_f32(&mut self, output: &mut [f32]) {
        if self.finished {
            output.fill(0.0);
            return;
        }

        self.poll_transition_inbox();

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

        let mut frames = output.chunks_exact_mut(dev_ch);
        while let Some(frame_slice) = frames.next() {
            let gain = self.smooth_master_gain(target_volume);

            let prim_pos = self.primary_source_pos();
            self.maybe_spawn_scheduled_pre_entry(prim_pos);
            self.maybe_trigger_scheduled_transition(prim_pos);

            let active_end_f = self.active_region.end_frame as f64;
            let prim_pos = self.primary_source_pos();
            self.maybe_spawn_bridge_followup_pre_entry(active_end_f, prim_pos);
            self.maybe_spawn_loop_wrap_pre_entry(active_end_f, prim_pos);

            let prim_pos = self.primary_source_pos();
            if self.handle_region_boundary(active_end_f, prim_pos) {
                frame_slice.fill(0.0);
                for rem_frame in frames.by_ref() {
                    rem_frame.fill(0.0);
                }
                frames.into_remainder().fill(0.0);
                return;
            }

            self.mix_voices_into_frame(
                frame_slice,
                gain,
                max_frame_pos,
                audio_frame_count_f,
                end_ramp_source_span,
            );
        }

        frames.into_remainder().fill(0.0);

        let clamped_frame =
            (self.primary_source_pos().max(0.0).floor() as u64).min(self.audio.frame_count);
        self.shared
            .current_frame
            .store(clamped_frame, Ordering::Release);
    }

    #[inline]
    fn poll_transition_inbox(&mut self) {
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
    }

    #[inline]
    fn smooth_master_gain(&mut self, target_volume: f32) -> f32 {
        // Smooth master volume once per output frame across all channels to prevent zipper noise.
        self.smoothed_volume += (target_volume - self.smoothed_volume) * self.volume_smooth_alpha;
        if (target_volume - self.smoothed_volume).abs() < 1e-6 {
            self.smoothed_volume = target_volume;
        }
        self.base_gain * self.smoothed_volume
    }

    #[inline]
    fn spawn_pre_entry_voice(
        &mut self,
        region: &PlaybackRegion,
        remaining_to_boundary: f64,
    ) -> usize {
        let early_pos = (region.start_frame as f64 - remaining_to_boundary).max(0.0);
        let phys_end = region.one_shot_end_frame().min(self.audio.frame_count) as f64;
        self.spawn_voice(ActiveVoice {
            source_pos: early_pos,
            region_start: region.start_frame as f64,
            region_end: region.end_frame as f64,
            physical_end: phys_end,
            loop_while_fading: false,
            gain_env: VoiceGainEnv::Unity,
            start_ramp_elapsed: 0,
            start_ramp_total: 0,
            is_primary: false,
        })
    }

    #[inline]
    fn maybe_spawn_scheduled_pre_entry(&mut self, prim_pos: f64) {
        let Some(cmd) = self.scheduled_transition else {
            return;
        };
        if self.pre_entry_scheduled_slot.is_some() || cmd.transition.crossfade_ms > 0.0 {
            return;
        }
        let incoming = cmd
            .transition
            .bridge_region
            .as_ref()
            .unwrap_or(&cmd.transition.target_region);
        let offset_frames = if cmd.transition.bridge_region.is_none() {
            self.compute_offset_frames(incoming, cmd.transition.offset_mode, cmd.trigger_frame)
        } else {
            0
        };
        if offset_frames != 0 || incoming.pre_entry_frames == 0 {
            return;
        }
        let trigger_f = cmd.trigger_frame as f64;
        let pre_start_f = trigger_f - incoming.pre_entry_frames as f64;
        if prim_pos >= pre_start_f && prim_pos < trigger_f {
            let slot = self.spawn_pre_entry_voice(incoming, (trigger_f - prim_pos).max(0.0));
            self.pre_entry_scheduled_slot = Some(slot);
        }
    }

    #[inline]
    fn maybe_trigger_scheduled_transition(&mut self, prim_pos: f64) {
        if let Some(cmd) = self
            .scheduled_transition
            .take_if(|cmd| prim_pos >= cmd.trigger_frame as f64)
        {
            self.activate_transition(cmd.transition, cmd.trigger_frame);
        }
    }

    #[inline]
    fn maybe_spawn_bridge_followup_pre_entry(&mut self, active_end_f: f64, prim_pos: f64) {
        let Some(followup) = self.queued_after_bridge else {
            return;
        };
        if followup.pre_entry_voice_slot.is_some()
            || followup.start_offset_frames != 0
            || followup.target_region.pre_entry_frames == 0
        {
            return;
        }
        let pre_start_f = active_end_f - followup.target_region.pre_entry_frames as f64;
        if prim_pos >= pre_start_f && prim_pos < active_end_f {
            let slot = self
                .spawn_pre_entry_voice(&followup.target_region, (active_end_f - prim_pos).max(0.0));
            if let Some(stored) = self.queued_after_bridge.as_mut() {
                stored.pre_entry_voice_slot = Some(slot);
            }
        }
    }

    #[inline]
    fn maybe_spawn_loop_wrap_pre_entry(&mut self, active_end_f: f64, prim_pos: f64) {
        if self.scheduled_transition.is_some()
            || self.queued_after_bridge.is_some()
            || !self.looped
            || self.active_region.pre_entry_frames == 0
            || self.loop_wrap_pre_entry_slot.is_some()
        {
            return;
        }
        let pre_start_f = active_end_f - self.active_region.pre_entry_frames as f64;
        if prim_pos >= pre_start_f && prim_pos < active_end_f {
            let active_region = self.active_region;
            let slot =
                self.spawn_pre_entry_voice(&active_region, (active_end_f - prim_pos).max(0.0));
            self.loop_wrap_pre_entry_slot = Some(slot);
        }
    }

    /// Handles crossing `active_end_f`. Returns `true` when one-shot playback finishes completely.
    #[inline]
    fn handle_region_boundary(&mut self, active_end_f: f64, prim_pos: f64) -> bool {
        if prim_pos < active_end_f {
            return false;
        }
        if let Some(followup) = self.queued_after_bridge.take() {
            self.complete_bridge_handoff(followup);
            false
        } else if self.looped {
            self.wrap_loop_primary_voice(active_end_f, prim_pos);
            false
        } else {
            self.finish_one_shot_if_ready(prim_pos)
        }
    }

    #[inline]
    fn complete_bridge_handoff(&mut self, followup: BridgeFollowup) {
        // Demote A_TO_B: keep alive to ring out any tail, otherwise retire cleanly.
        if let Some(old_slot) = self.voices.get_mut(self.primary_slot)
            && let Some(old_v) = old_slot.as_mut()
        {
            old_v.is_primary = false;
            if old_v.source_pos >= old_v.physical_end {
                *old_slot = None;
            }
        }

        // Promote B at FULL UNITY GAIN (matches Console 0.4.0 (5792402d) Sequencer.ts L374 / L479–480).
        // Never disturb still-fading secondary voices (e.g. A when crossfade > bridge duration).
        let target = followup.target_region;
        let new_primary_slot = if let Some(early_slot) = followup.pre_entry_voice_slot {
            self.promote_voice_to_primary(early_slot);
            early_slot
        } else {
            let start_frame = target
                .start_frame
                .saturating_add(followup.start_offset_frames)
                .min(target.end_frame.saturating_sub(1));
            let phys_end = target.one_shot_end_frame().min(self.audio.frame_count) as f64;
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
    }

    #[inline]
    fn wrap_loop_primary_voice(&mut self, active_end_f: f64, prim_pos: f64) {
        let old_slot_idx = self.primary_slot;
        let start_f = self.active_region.start_frame as f64;
        let len = (active_end_f - start_f).max(1.0);
        let overshoot = (prim_pos - active_end_f).rem_euclid(len);
        let phys_end = self
            .active_region
            .one_shot_end_frame()
            .min(self.audio.frame_count) as f64;

        let new_primary_slot = if let Some(early_slot) = self.loop_wrap_pre_entry_slot.take() {
            if let Some(old_slot) = self.voices.get_mut(old_slot_idx)
                && let Some(old_v) = old_slot.as_mut()
            {
                old_v.is_primary = false;
                if old_v.source_pos >= old_v.physical_end {
                    *old_slot = None;
                }
            }
            self.promote_voice_to_primary(early_slot);
            early_slot
        } else if self.active_region.tail_frames > 0 {
            if let Some(old_v) = self.voices.get_mut(old_slot_idx).and_then(Option::as_mut) {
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
            let cur_gain = self
                .voices
                .get(old_slot_idx)
                .and_then(Option::as_ref)
                .map_or(1.0, |v| v.gain_env.current_gain());
            if let Some(old_v) = self.voices.get_mut(old_slot_idx).and_then(Option::as_mut) {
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
    }

    #[inline]
    fn finish_one_shot_if_ready(&mut self, prim_pos: f64) -> bool {
        let stop_f = self.active_region.one_shot_end_frame() as f64;
        let any_secondary = self
            .voices
            .iter()
            .enumerate()
            .any(|(i, v)| i != self.primary_slot && v.is_some());
        if prim_pos < stop_f || any_secondary {
            return false;
        }
        self.retire_voice_slot(self.primary_slot);
        self.finished = true;
        self.shared
            .current_frame
            .store(self.active_region.one_shot_end_frame(), Ordering::Release);
        self.shared.mark_stopped();
        true
    }

    #[inline]
    fn promote_voice_to_primary(&mut self, slot: usize) {
        if let Some(voice) = self.voices.get_mut(slot).and_then(Option::as_mut) {
            voice.is_primary = true;
            voice.gain_env = VoiceGainEnv::Unity;
        }
    }

    #[inline]
    fn mix_voices_into_frame(
        &mut self,
        frame_slice: &mut [f32],
        gain: f32,
        max_frame_pos: f64,
        audio_frame_count_f: f64,
        end_ramp_source_span: f64,
    ) {
        frame_slice.fill(0.0);
        let is_primary_looped = self.looped;
        let has_bridge_followup = self.queued_after_bridge.is_some();
        let has_scheduled_handoff = self.scheduled_transition.as_ref().is_some_and(|cmd| {
            self.voices
                .get(self.primary_slot)
                .and_then(Option::as_ref)
                .is_some_and(|v| (cmd.trigger_frame as f64) <= v.physical_end)
        });
        let step_per_device_frame = self.step_per_device_frame;
        let device_channels = self.device_channels;
        let audio = &self.audio;

        for voice_slot in &mut self.voices {
            let Some(voice) = voice_slot.as_mut() else {
                continue;
            };
            let (sample_job, retire) = step_voice(
                voice,
                is_primary_looped,
                has_bridge_followup,
                has_scheduled_handoff,
                step_per_device_frame,
                max_frame_pos,
                audio_frame_count_f,
                end_ramp_source_span,
            );
            if let Some((cur_pos, voice_gain)) = sample_job {
                for (ch, out_slot) in frame_slice.iter_mut().enumerate() {
                    *out_slot += sample_mapped(audio, device_channels, cur_pos, ch) * voice_gain;
                }
            }
            if retire {
                *voice_slot = None;
            }
        }

        for out_slot in frame_slice.iter_mut() {
            *out_slot = (*out_slot * gain).clamp(-1.0, 1.0);
        }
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
        let (old_gain, old_remaining_src) = self
            .voices
            .get(self.primary_slot)
            .and_then(Option::as_ref)
            .map_or((0.0, 0.0), |v| {
                (
                    v.gain_env.current_gain(),
                    (v.physical_end - v.source_pos).max(0.0),
                )
            });
        let xfade_frames =
            self.compute_transition_xfade_frames(transition.crossfade_ms, old_remaining_src);

        // Demote outgoing primary voice; leave all other secondary voices untouched.
        if let Some(old_slot) = self.voices.get_mut(self.primary_slot)
            && let Some(old_v) = old_slot.as_mut()
        {
            old_v.is_primary = false;
            if xfade_frames > 0 {
                old_v.loop_while_fading = self.looped;
                old_v.gain_env = VoiceGainEnv::FadeOut {
                    start_gain: old_gain,
                    elapsed_frames: 0,
                    total_frames: xfade_frames,
                };
            } else {
                *old_slot = None;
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

        let new_primary_slot = self.promote_or_spawn_incoming_voice(
            early_pre,
            &incoming_region,
            incoming_offset_frames,
            xfade_frames,
        );
        self.primary_slot = new_primary_slot;
        self.active_region = incoming_region;
        self.looped = incoming_looped;
        self.shared.set_active_region_telemetry(&self.active_region);
    }

    fn compute_transition_xfade_frames(&self, crossfade_ms: f64, old_remaining_src: f64) -> usize {
        let requested_xfade = if crossfade_ms.is_finite() && crossfade_ms > 0.0 {
            ms_to_frames(crossfade_ms, self.device_sample_rate)
        } else {
            0
        };
        let base_xfade = if requested_xfade > 0 {
            requested_xfade
        } else {
            ms_to_frames(DECLICK_CROSSFADE_MS, self.device_sample_rate)
        };
        if self.looped {
            base_xfade
        } else {
            let rem_dev = (old_remaining_src / self.step_per_device_frame)
                .floor()
                .max(0.0) as usize;
            if rem_dev == 0 {
                0
            } else {
                base_xfade.min(rem_dev)
            }
        }
    }

    fn promote_or_spawn_incoming_voice(
        &mut self,
        early_pre: Option<usize>,
        incoming_region: &PlaybackRegion,
        incoming_offset_frames: u64,
        xfade_frames: usize,
    ) -> usize {
        if let Some(pre_slot) = early_pre
            && xfade_frames == 0
        {
            self.promote_voice_to_primary(pre_slot);
            return pre_slot;
        }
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
        // Seamless handoff with no overlap enters at immediate unity (matching Console
        // 0.4.0 (5792402d) Sequencer.ts L479–480 setVolume(playbackId, 1)), avoiding a 0.0 dip.
        let gain_env = if xfade_frames > 0 {
            VoiceGainEnv::FadeIn {
                elapsed_frames: 0,
                total_frames: xfade_frames,
            }
        } else {
            VoiceGainEnv::Unity
        };
        self.spawn_voice(ActiveVoice {
            source_pos: start_frame as f64,
            region_start: incoming_region.start_frame as f64,
            region_end: incoming_region.end_frame as f64,
            physical_end: phys_end,
            loop_while_fading: false,
            gain_env,
            start_ramp_elapsed: 0,
            start_ramp_total: 0,
            is_primary: true,
        })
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
        if let Some(slot) = self.voices.get_mut(evict_idx) {
            *slot = Some(voice);
            return evict_idx;
        }
        if let Some(slot) = self.voices.first_mut() {
            *slot = Some(voice);
        }
        0
    }

    #[inline]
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

    #[inline]
    fn primary_source_pos(&self) -> f64 {
        self.voices
            .get(self.primary_slot)
            .and_then(Option::as_ref)
            .map_or(0.0, |v| v.source_pos)
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "real-time inner voice-step helper avoids constructing temporary parameter structs per sample"
)]
#[inline]
fn step_voice(
    voice: &mut ActiveVoice,
    is_primary_looped: bool,
    has_bridge_followup: bool,
    has_scheduled_handoff: bool,
    step_per_device_frame: f64,
    max_frame_pos: f64,
    audio_frame_count_f: f64,
    end_ramp_source_span: f64,
) -> (Option<(f64, f32)>, bool) {
    let start_env = if voice.start_ramp_elapsed < voice.start_ramp_total {
        let env = (voice.start_ramp_elapsed as f32) / (voice.start_ramp_total as f32);
        voice.start_ramp_elapsed = voice.start_ramp_elapsed.saturating_add(1);
        env
    } else {
        1.0
    };

    let is_natural_end_voice = !voice.loop_while_fading
        && !matches!(voice.gain_env, VoiceGainEnv::FadeOut { .. })
        && (!voice.is_primary
            || (!is_primary_looped && !has_bridge_followup && !has_scheduled_handoff));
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
        || (voice.source_pos < voice.physical_end && voice.source_pos < audio_frame_count_f);
    let job = (readable && voice_gain > 0.0)
        .then(|| (voice.source_pos.clamp(0.0, max_frame_pos), voice_gain));

    let env_alive = voice.gain_env.advance();
    voice.source_pos += step_per_device_frame;
    if voice.loop_while_fading && voice.source_pos >= voice.region_end {
        let len = (voice.region_end - voice.region_start).max(1.0);
        voice.source_pos =
            voice.region_start + (voice.source_pos - voice.region_end).rem_euclid(len);
    }

    let retire = !voice.is_primary
        && (!env_alive || (!voice.loop_while_fading && voice.source_pos >= voice.physical_end));
    (job, retire)
}

#[inline]
fn sample_mapped(audio: &DecodedPcmAudio, device_channels: usize, pos: f64, out_ch: usize) -> f32 {
    let src_ch = usize::from(audio.channels);
    if src_ch == 1 {
        // Mono source duplicated across all output channels.
        sample_source_linear(audio, pos, 0)
    } else if device_channels == 1 {
        // Multi-channel source averaged to mono.
        let mut sum = 0.0_f32;
        for c in 0..src_ch {
            sum += sample_source_linear(audio, pos, c);
        }
        sum / (src_ch as f32)
    } else if out_ch < src_ch {
        sample_source_linear(audio, pos, out_ch)
    } else {
        0.0
    }
}

#[inline]
fn sample_source_linear(audio: &DecodedPcmAudio, pos: f64, ch: usize) -> f32 {
    let src_ch = usize::from(audio.channels);
    let max_idx = audio.frame_count.saturating_sub(1) as usize;
    let idx0 = (pos.max(0.0).floor() as usize).min(max_idx);
    let idx1 = idx0.saturating_add(1).min(max_idx);
    let frac = (pos - idx0 as f64).clamp(0.0, 1.0) as f32;

    let s0 = idx0
        .checked_mul(src_ch)
        .and_then(|base| base.checked_add(ch))
        .and_then(|idx| audio.samples.get(idx))
        .copied()
        .unwrap_or(0.0);
    let s1 = idx1
        .checked_mul(src_ch)
        .and_then(|base| base.checked_add(ch))
        .and_then(|idx| audio.samples.get(idx))
        .copied()
        .unwrap_or(s0);
    s0 + (s1 - s0) * frac
}

fn ms_to_frames(ms: f64, sample_rate: u32) -> usize {
    if !ms.is_finite() || ms <= 0.0 || sample_rate == 0 {
        return 0;
    }
    ((ms * f64::from(sample_rate)) / 1000.0).round().max(1.0) as usize
}
