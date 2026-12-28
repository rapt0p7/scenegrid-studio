//! Isolated desktop audio audition engine, WAV PCM decoder, musical beat grid,
//! and sample-accurate `PlaybackCursor` with live quantized `SmartLoop` region switching.
//!
//! Lives strictly inside `crates/studio-desktop` so `studio-core` and `studio-mcp`
//! retain zero audio hardware dependencies.

mod backend;
mod cursor;
mod decoder;
mod grid;
#[cfg(test)]
mod tests;

use std::fmt;

pub(crate) use backend::{AudioOutputBackend, CpalAudioBackend, NoopAudioBackend};
pub(crate) use cursor::{
    BackendPlaybackState, PendingRegionTransition, PlaybackRegion, PlaybackRequest, RegionIdTable,
    SmartLoopPlaybackSpec,
};
pub(crate) use decoder::{DecodedPcmAudio, decode_wav_file_to_pcm};
pub(crate) use grid::{
    AuditionQuantizeMode, BeatGridMarker, MusicalGridConfig, MusicalPosition,
    compute_beat_grid_markers, frame_to_musical_position,
};

/// Typed errors emitted by WAV decoding, musical grid math, and local audio output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AuditionError {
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
