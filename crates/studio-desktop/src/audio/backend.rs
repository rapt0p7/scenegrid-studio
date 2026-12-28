//! Audio output backends (`CpalAudioBackend` for hardware playback,
//! `NoopAudioBackend` for headless tests) with bounded, zero-allocation RT callback chunking.

use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};

use super::AuditionError;
use super::cursor::{
    BackendPlaybackState, PendingRegionTransition, PlaybackCursor, PlaybackRequest,
    PlaybackSharedState,
};
use super::grid::MusicalGridConfig;

/// Maximum frames processed per bounded sub-slice inside the `cpal` audio callback.
const MAX_CALLBACK_FRAMES: usize = 4096;

fn clamp_volume(volume: f32) -> f32 {
    if volume.is_finite() {
        volume.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Pluggable local audio output backend (not `: Send` because `cpal::Stream` is `!Send` on some OSes).
pub(crate) trait AudioOutputBackend {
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
pub(crate) struct CpalAudioBackend {
    volume_bits: Arc<AtomicU32>,
    active: Option<ActiveCpalStream>,
}

impl Default for CpalAudioBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CpalAudioBackend {
    pub(crate) fn new() -> Self {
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
            active.shared.mark_stopped();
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

/// Renders an arbitrarily sized host buffer in bounded, frame-aligned sub-slices without allocating.
pub(super) fn render_typed_chunked<T>(
    cursor: &mut PlaybackCursor,
    scratch: &mut [f32],
    data: &mut [T],
) where
    T: SizedSample + FromSample<f32>,
{
    let chunk_len = scratch.len();
    if chunk_len == 0 {
        return;
    }
    for out_chunk in data.chunks_mut(chunk_len) {
        let Some(buf) = scratch.get_mut(..out_chunk.len()) else {
            break;
        };
        cursor.render_f32(buf);
        for (dst, &src) in out_chunk.iter_mut().zip(buf.iter()) {
            *dst = T::from_sample(src);
        }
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
    let channels = usize::from(config.channels).max(1);
    let mut scratch: Box<[f32]> =
        vec![0.0_f32; MAX_CALLBACK_FRAMES.saturating_mul(channels)].into_boxed_slice();
    let err_shared = cursor.shared_state();
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                render_typed_chunked(&mut cursor, &mut scratch, data);
            },
            move |_err| {
                err_shared.mark_error_stopped();
            },
            None,
        )
        .map_err(|err| AuditionError::StreamError(format!("Failed to build audio stream: {err}")))
}

/// Deterministic headless backend backed by a real `PlaybackCursor` (zero audio hardware access).
pub(crate) struct NoopAudioBackend {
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
    pub(crate) fn new() -> Self {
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
    pub(crate) fn new_test_controlled() -> (Self, TestAudioControl) {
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
pub(crate) struct TestAudioControl {
    cursor: Arc<Mutex<Option<PlaybackCursor>>>,
    volume_bits: Arc<AtomicU32>,
}

#[cfg(test)]
impl TestAudioControl {
    /// Renders `frames` frames from the currently active headless cursor and returns the buffer.
    pub(crate) fn advance_frames(&self, frames: usize) -> Vec<f32> {
        let Ok(mut guard) = self.cursor.lock() else {
            return Vec::new();
        };
        let Some(cursor) = guard.as_mut() else {
            return Vec::new();
        };
        let channels = cursor.device_channels();
        let mut out = vec![0.0_f32; frames * channels];
        cursor.render_f32(&mut out);
        out
    }

    pub(crate) fn volume(&self) -> f32 {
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
            if let Ok(mut guard) = handle.lock() {
                *guard = Some(cursor);
            }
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
            let guard = handle.lock().map_err(|_| {
                AuditionError::StreamError("Test cursor lock poisoned.".to_string())
            })?;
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
            && let Ok(mut guard) = handle.lock()
            && let Some(cursor) = guard.take()
        {
            cursor.shared_state().mark_stopped();
        }
        if let Some(cursor) = self.active_cursor.take() {
            cursor.shared_state().mark_stopped();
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
                .ok()
                .and_then(|g| g.as_ref().map(|c| c.shared_state().snapshot()))
                .unwrap_or_default();
        }
        self.active_cursor
            .as_ref()
            .map_or_default(|c| c.shared_state().snapshot())
    }

    #[cfg(test)]
    fn has_active_stream(&self) -> bool {
        if let Some(ref handle) = self.shared_handle {
            return handle.lock().is_ok_and(|g| g.is_some());
        }
        self.active_cursor.is_some()
    }
}
