//! Shared PCM MiB calculation and canonical single-dot stem checks.
//!
//! Used identically by preflight validation, WAV asset validation, `RamQuota`,
//! and asset export (`audio-sizes.json`).

/// Uncompressed 32-bit float PCM byte width per sample per channel in SceneGrid Console.
pub const BYTES_PER_FLOAT32_SAMPLE: f64 = 4.0;
/// Number of bytes per MiB (`1024 * 1024`).
pub const BYTES_PER_MIB: f64 = 1_048_576.0;

/// Calculates uncompressed 32-bit float PCM size in MiB matching `@scene-grid/cli`
/// (`packages/cli/src/pcm.ts` at commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`):
///
/// ```text
/// size_mib = (duration_sec * channels * sample_rate * 4.0) / (1024.0 * 1024.0)
/// ```
pub fn calculate_pcm_mib(duration_sec: f64, channels: u16, sample_rate: u32) -> f64 {
    let bytes_per_sec = f64::from(sample_rate) * f64::from(channels) * BYTES_PER_FLOAT32_SAMPLE;
    (bytes_per_sec * duration_sec) / BYTES_PER_MIB
}

/// Calculates uncompressed 32-bit float PCM size in MiB directly from decoded sample frames:
///
/// ```text
/// size_mib = (sample_frames * channels * 4) / 1048576
/// ```
///
/// Returns `None` when `sample_frames == 0`, `channels == 0`, or the result is non-finite.
pub fn calculate_pcm_mib_from_frames(sample_frames: u64, channels: u16) -> Option<f64> {
    if sample_frames == 0 || channels == 0 {
        return None;
    }
    let size_mib =
        ((sample_frames as f64) * f64::from(channels) * BYTES_PER_FLOAT32_SAMPLE) / BYTES_PER_MIB;
    if size_mib.is_finite() && size_mib > 0.0 {
        Some(size_mib)
    } else {
        None
    }
}

/// Validates that a WAV stem is safe for `<stem>.wav` export and `precalculatedSizes` lookup.
///
/// `RamQuotaRule` and `BankManagerAdapter` extract the lookup key via
/// `primaryUrl.split('/').pop().split('.')[0]` (substring before the first dot), so stems
/// must be non-empty ASCII identifiers without spaces, dots, or path separators (`[A-Za-z0-9_-]`).
pub fn is_valid_single_dot_stem(stem: &str) -> bool {
    !stem.is_empty()
        && stem
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Validates that a WAV filename ends with `.wav` and uses a valid single-dot stem.
pub fn is_valid_wav_filename(name: &str) -> bool {
    name.strip_suffix(".wav")
        .is_some_and(is_valid_single_dot_stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_mib_matches_scenegrid_cli_formula() {
        // 1 second, 1 channel, 48000 Hz => 48000 * 1 * 4 / 1048576 = 0.18310546875 MiB
        let size = calculate_pcm_mib(1.0, 1, 48_000);
        assert!((size - 0.183_105_468_75).abs() < 1e-12);

        // 10 seconds, 2 channels, 44100 Hz => 3528000 / 1048576 = 3.36456298828125 MiB
        let stereo = calculate_pcm_mib(10.0, 2, 44_100);
        assert!((stereo - 3.364_562_988_281_25).abs() < 1e-12);
    }

    #[test]
    fn pcm_mib_from_frames_matches_duration_formula() {
        let from_frames = calculate_pcm_mib_from_frames(48_000, 1).unwrap();
        let from_duration = calculate_pcm_mib(1.0, 1, 48_000);
        assert!((from_frames - from_duration).abs() < 1e-12);

        let stereo_from_frames = calculate_pcm_mib_from_frames(441_000, 2).unwrap();
        let stereo_from_duration = calculate_pcm_mib(10.0, 2, 44_100);
        assert!((stereo_from_frames - stereo_from_duration).abs() < 1e-12);

        assert_eq!(calculate_pcm_mib_from_frames(0, 2), None);
        assert_eq!(calculate_pcm_mib_from_frames(100, 0), None);
    }

    #[test]
    fn single_dot_stem_and_filename_reject_dots_spaces_and_slashes() {
        assert!(is_valid_single_dot_stem("kick_01-dry"));
        assert!(!is_valid_single_dot_stem(""));
        assert!(!is_valid_single_dot_stem("kick.v1"));
        assert!(!is_valid_single_dot_stem("kick.wav"));
        assert!(!is_valid_single_dot_stem("kick 01"));
        assert!(!is_valid_single_dot_stem("sfx/kick"));
        assert!(!is_valid_single_dot_stem("sfx\\kick"));

        assert!(is_valid_wav_filename("kick_01-dry.wav"));
        assert!(!is_valid_wav_filename("kick.v1.wav"));
        assert!(!is_valid_wav_filename("kick.WAV"));
        assert!(!is_valid_wav_filename("kick.mp3"));
        assert!(!is_valid_wav_filename(".wav"));
    }
}
