//! Shared PCM MiB calculation and canonical single-dot stem checks.
//!
//! Used identically by both preflight validation (`RamQuota`) and asset export (`audio-sizes.json`).

/// Calculates uncompressed 32-bit float PCM size in MiB matching `@scene-grid/cli`
/// (`packages/cli/src/pcm.ts` at commit `7dfbcb3547ca299cbb4ec0fd3f229fb4d6e190a5`):
///
/// ```text
/// size_mib = (duration_sec * channels * sample_rate * 4.0) / (1024.0 * 1024.0)
/// ```
pub fn calculate_pcm_mib(duration_sec: f64, channels: u16, sample_rate: u32) -> f64 {
    let bytes_per_sample = 4.0_f64;
    let bytes_per_sec = f64::from(sample_rate) * f64::from(channels) * bytes_per_sample;
    (bytes_per_sec * duration_sec) / (1024.0 * 1024.0)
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
    fn single_dot_stem_rejects_dots_spaces_and_slashes() {
        assert!(is_valid_single_dot_stem("kick_01-dry"));
        assert!(!is_valid_single_dot_stem(""));
        assert!(!is_valid_single_dot_stem("kick.v1"));
        assert!(!is_valid_single_dot_stem("kick.wav"));
        assert!(!is_valid_single_dot_stem("kick 01"));
        assert!(!is_valid_single_dot_stem("sfx/kick"));
        assert!(!is_valid_single_dot_stem("sfx\\kick"));
    }
}
