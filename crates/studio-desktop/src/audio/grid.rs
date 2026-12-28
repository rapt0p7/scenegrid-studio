//! Musical tempo/meter grid math, quantization targets, and timeline markers.

use std::fmt;

use studio_core::operations::GridDivision;

use super::AuditionError;

/// Musical tempo and meter grid parameters used for beat markers and quantized switching.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MusicalGridConfig {
    pub(crate) bpm: f64,
    pub(crate) beats_per_bar: u32,
    pub(crate) ppqn: u32,
    pub(crate) sample_rate: u32,
}

impl MusicalGridConfig {
    /// Validates and constructs a `MusicalGridConfig`.
    pub(crate) fn new(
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
    pub(crate) fn is_valid(&self) -> bool {
        self.bpm.is_finite()
            && self.bpm > 0.0
            && self.beats_per_bar >= 1
            && self.ppqn >= 1
            && self.sample_rate >= 1
    }

    /// Duration of one musical beat (quarter-note pulse) in source audio frames.
    pub(crate) fn frames_per_beat(&self) -> f64 {
        f64::from(self.sample_rate) * 60.0 / self.bpm
    }

    /// Duration of one bar (measure) in source audio frames.
    pub(crate) fn frames_per_bar(&self) -> f64 {
        self.frames_per_beat() * f64::from(self.beats_per_bar)
    }
}

/// Musical transport position (`bar` and `beat` are 1-based; `tick` is `0..ppqn`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MusicalPosition {
    pub(crate) bar: u32,
    pub(crate) beat: u32,
    pub(crate) tick: u32,
}

impl MusicalPosition {
    /// Formats this position as `"Bar B.b.t"`.
    pub(crate) fn format_bar_beat_tick(self) -> String {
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
pub(crate) enum AuditionQuantizeMode {
    Immediate,
    NextBeat,
    #[default]
    NextBar,
    NextGridDivision(GridDivision),
    RegionEnd,
}

/// Normalized beat/bar grid line marker suitable for timeline rendering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BeatGridMarker {
    /// Normalized position along the asset duration in `0.0..=1.0`.
    pub(crate) position: f32,
    /// `true` on bar downbeats, `false` on subdivisions/beats inside a bar.
    pub(crate) is_bar: bool,
    /// 1-based bar number at this marker.
    pub(crate) bar_number: u32,
    /// 1-based beat number within the bar (`1` for bar markers).
    pub(crate) beat_number: u32,
    /// Absolute source frame offset corresponding to this marker.
    #[cfg(test)]
    pub(crate) frame: u64,
}

/// Converts a source audio frame index to a 1-based musical `Bar.beat.tick` position.
pub(crate) fn frame_to_musical_position(frame: u64, grid: &MusicalGridConfig) -> MusicalPosition {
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
pub(crate) fn compute_next_quantized_frame(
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
pub(crate) fn compute_beat_grid_markers(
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
        return build_beat_markers(
            beat_marker_count,
            total_frames,
            total_f,
            frames_per_beat,
            beats_per_bar,
        );
    }

    let total_bars = ((total_f / frames_per_bar) + 1e-9).floor().max(0.0) as u64;
    let bar_marker_count = total_bars.saturating_add(1);
    let raw_stride = bar_marker_count.div_ceil(max_markers as u64).max(1);
    let bar_stride = raw_stride.checked_next_power_of_two().unwrap_or(raw_stride);

    build_bar_markers(
        bar_marker_count,
        bar_stride,
        max_markers,
        total_frames,
        total_f,
        frames_per_bar,
    )
}

fn build_beat_markers(
    beat_marker_count: u64,
    total_frames: u64,
    total_f: f64,
    frames_per_beat: f64,
    beats_per_bar: u64,
) -> Vec<BeatGridMarker> {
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
            #[cfg(test)]
            frame,
        });
    }
    markers
}

fn build_bar_markers(
    bar_marker_count: u64,
    bar_stride: u64,
    max_markers: usize,
    total_frames: u64,
    total_f: f64,
    frames_per_bar: f64,
) -> Vec<BeatGridMarker> {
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
            #[cfg(test)]
            frame,
        });
        bar_idx = bar_idx.saturating_add(bar_stride);
    }
    markers
}
