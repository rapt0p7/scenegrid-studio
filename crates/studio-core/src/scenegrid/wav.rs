//! Pure-Rust RIFF/WAVE PCM header and chunk inspector.
//!
//! Validates that an authored source asset is a readable, well-formed PCM RIFF/WAVE file
//! (8-, 16-, 24-, or 32-bit little-endian PCM) and computes exact sample frame counts and
//! SceneGrid 32-bit float PCM MiB sizes without transcoding, resampling, or decoding audio.

use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use super::pcm;

/// Standard `WAVE_FORMAT_PCM` tag.
const WAVE_FORMAT_PCM: u16 = 0x0001;
/// `WAVE_FORMAT_EXTENSIBLE` tag (permitted only when SubFormat is PCM).
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
/// `KSDATAFORMAT_SUBTYPE_PCM` GUID (`00000001-0000-0010-8000-00aa00389b71` in LE byte order).
const KSDATAFORMAT_SUBTYPE_PCM: [u8; 16] = [
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

/// Parsed metadata extracted from a valid uncompressed PCM RIFF/WAVE file.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedWavInfo {
    pub channels: u16,
    pub sample_rate: u32,
    pub block_align: u16,
    pub bits_per_sample: u16,
    pub sample_frames: u64,
    pub data_bytes: u64,
    pub file_bytes: u64,
    pub duration_sec: f64,
    pub pcm_size_mib: f64,
}

/// Typed errors produced while inspecting an authored WAV source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WavParseError {
    SourceMissing(String),
    SourceNotReadable(String),
    InvalidHeader(String),
    UnsupportedFormat(String),
    MalformedOrTruncatedData(String),
    PcmSizeCalculationFailed(String),
}

impl fmt::Display for WavParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SourceMissing(msg)
            | Self::SourceNotReadable(msg)
            | Self::InvalidHeader(msg)
            | Self::UnsupportedFormat(msg)
            | Self::MalformedOrTruncatedData(msg)
            | Self::PcmSizeCalculationFailed(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for WavParseError {}

/// Reads and validates a RIFF/WAVE PCM file from disk.
pub fn parse_wav_file(path: &Path) -> Result<ParsedWavInfo, WavParseError> {
    let metadata = fs::metadata(path).map_err(|err| match err.kind() {
        ErrorKind::NotFound => WavParseError::SourceMissing(format!(
            "WAV source file '{}' does not exist.",
            path.display()
        )),
        _ => WavParseError::SourceNotReadable(format!(
            "WAV source file '{}' cannot be accessed ({}).",
            path.display(),
            err.kind()
        )),
    })?;

    if !metadata.is_file() {
        return Err(WavParseError::SourceNotReadable(format!(
            "WAV source path '{}' is not a regular file.",
            path.display()
        )));
    }

    let bytes = fs::read(path).map_err(|err| {
        WavParseError::SourceNotReadable(format!(
            "WAV source file '{}' is not readable ({}).",
            path.display(),
            err.kind()
        ))
    })?;

    parse_wav_bytes(&bytes)
}

#[derive(Debug, Clone, Copy)]
struct FmtChunk {
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    block_align: u16,
}

/// Validates and parses an in-memory RIFF/WAVE PCM byte buffer.
pub fn parse_wav_bytes(bytes: &[u8]) -> Result<ParsedWavInfo, WavParseError> {
    if bytes.len() < 12 {
        return Err(WavParseError::InvalidHeader(
            "File is smaller than the 12-byte RIFF/WAVE header.".to_string(),
        ));
    }

    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(WavParseError::InvalidHeader(
            "Invalid RIFF/WAVE container signature (expected 'RIFF' ... 'WAVE').".to_string(),
        ));
    }

    let riff_size = read_u32_le(bytes, 4)?;
    if riff_size < 4 {
        return Err(WavParseError::InvalidHeader(format!(
            "Invalid RIFF container payload size {riff_size} (expected >= 4)."
        )));
    }
    let expected_riff_end = 8usize.checked_add(riff_size as usize).ok_or_else(|| {
        WavParseError::InvalidHeader("RIFF container size overflows.".to_string())
    })?;
    if bytes.len() < expected_riff_end {
        return Err(WavParseError::MalformedOrTruncatedData(format!(
            "RIFF/WAVE file is truncated: header declares {expected_riff_end} bytes, file has {} bytes.",
            bytes.len()
        )));
    }

    let mut offset = 12usize;
    let mut fmt_chunk: Option<FmtChunk> = None;
    let mut data_bytes: Option<u64> = None;

    while offset < bytes.len() {
        // Ignore a single trailing pad byte at the end of chunks only if already at EOF.
        if bytes.len() - offset < 8 {
            return Err(WavParseError::InvalidHeader(format!(
                "Truncated RIFF chunk header at byte offset {offset}."
            )));
        }

        let chunk_id = &bytes[offset..offset + 4];
        let chunk_size = read_u32_le(bytes, offset + 4)? as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.checked_add(chunk_size).ok_or_else(|| {
            WavParseError::MalformedOrTruncatedData("RIFF chunk size overflows.".to_string())
        })?;

        if payload_end > bytes.len() {
            return Err(WavParseError::MalformedOrTruncatedData(format!(
                "Chunk '{}' declares {chunk_size} bytes starting at {payload_start}, exceeding file length {}.",
                format_chunk_id(chunk_id),
                bytes.len()
            )));
        }

        let payload = &bytes[payload_start..payload_end];
        if chunk_id == b"fmt " {
            fmt_chunk = Some(parse_fmt_chunk(payload)?);
        } else if chunk_id == b"data" {
            data_bytes = Some(chunk_size as u64);
        }

        let padded_end = payload_end + (chunk_size % 2);
        offset = if padded_end <= bytes.len() {
            padded_end
        } else {
            payload_end
        };
    }

    let fmt = fmt_chunk.ok_or_else(|| {
        WavParseError::InvalidHeader("Missing required 'fmt ' chunk in RIFF/WAVE file.".to_string())
    })?;
    let data_bytes = data_bytes.ok_or_else(|| {
        WavParseError::MalformedOrTruncatedData(
            "Missing required 'data' chunk in RIFF/WAVE file.".to_string(),
        )
    })?;

    if data_bytes == 0 {
        return Err(WavParseError::MalformedOrTruncatedData(
            "WAVE 'data' chunk contains 0 bytes of PCM audio.".to_string(),
        ));
    }

    let block_align = u64::from(fmt.block_align);
    if data_bytes % block_align != 0 {
        return Err(WavParseError::MalformedOrTruncatedData(format!(
            "WAVE 'data' chunk byte length ({data_bytes}) is not a whole multiple of block_align ({block_align})."
        )));
    }

    let sample_frames = data_bytes / block_align;
    let duration_sec = (sample_frames as f64) / f64::from(fmt.sample_rate);
    let pcm_size_mib = pcm::calculate_pcm_mib_from_frames(sample_frames, fmt.channels)
        .ok_or_else(|| {
            WavParseError::PcmSizeCalculationFailed(format!(
                "Failed to compute valid positive PCM MiB for sample_frames={sample_frames}, channels={}.",
                fmt.channels
            ))
        })?;

    Ok(ParsedWavInfo {
        channels: fmt.channels,
        sample_rate: fmt.sample_rate,
        block_align: fmt.block_align,
        bits_per_sample: fmt.bits_per_sample,
        sample_frames,
        data_bytes,
        file_bytes: bytes.len() as u64,
        duration_sec,
        pcm_size_mib,
    })
}

fn parse_fmt_chunk(payload: &[u8]) -> Result<FmtChunk, WavParseError> {
    if payload.len() < 16 {
        return Err(WavParseError::InvalidHeader(format!(
            "WAVE 'fmt ' chunk is truncated: expected at least 16 bytes, got {}.",
            payload.len()
        )));
    }

    let audio_format = read_u16_le(payload, 0)?;
    let channels = read_u16_le(payload, 2)?;
    let sample_rate = read_u32_le(payload, 4)?;
    let byte_rate = read_u32_le(payload, 8)?;
    let block_align = read_u16_le(payload, 12)?;
    let bits_per_sample = read_u16_le(payload, 14)?;

    match audio_format {
        WAVE_FORMAT_PCM => {}
        WAVE_FORMAT_EXTENSIBLE => {
            if payload.len() < 40 {
                return Err(WavParseError::InvalidHeader(
                    "WAVE_FORMAT_EXTENSIBLE 'fmt ' chunk is shorter than 40 bytes.".to_string(),
                ));
            }
            if payload[24..40] != KSDATAFORMAT_SUBTYPE_PCM {
                return Err(WavParseError::UnsupportedFormat(
                    "Unsupported WAVE_FORMAT_EXTENSIBLE subformat (only integer PCM is supported)."
                        .to_string(),
                ));
            }
        }
        other => {
            return Err(WavParseError::UnsupportedFormat(format!(
                "Unsupported WAVE audio format tag 0x{other:04X}: compressed/non-PCM formats are not supported in Milestone 1 (PCM only)."
            )));
        }
    }

    if !matches!(bits_per_sample, 8 | 16 | 24 | 32) {
        return Err(WavParseError::UnsupportedFormat(format!(
            "Unsupported PCM bit depth {bits_per_sample}: expected 8, 16, 24, or 32 bits per sample."
        )));
    }

    if channels == 0 {
        return Err(WavParseError::InvalidHeader(
            "WAVE 'fmt ' chunk specifies 0 channels.".to_string(),
        ));
    }

    if sample_rate == 0 {
        return Err(WavParseError::InvalidHeader(
            "WAVE 'fmt ' chunk specifies sample rate 0 Hz.".to_string(),
        ));
    }

    let expected_block_align = channels
        .checked_mul(bits_per_sample / 8)
        .ok_or_else(|| WavParseError::InvalidHeader("WAVE block_align overflows.".to_string()))?;
    if block_align != expected_block_align {
        return Err(WavParseError::InvalidHeader(format!(
            "Invalid WAVE block_align {block_align} (expected {expected_block_align} for {channels}ch {bits_per_sample}-bit PCM)."
        )));
    }

    let expected_byte_rate = sample_rate
        .checked_mul(u32::from(block_align))
        .ok_or_else(|| WavParseError::InvalidHeader("WAVE byte_rate overflows.".to_string()))?;
    if byte_rate != expected_byte_rate {
        return Err(WavParseError::InvalidHeader(format!(
            "Invalid WAVE byte_rate {byte_rate} (expected {expected_byte_rate})."
        )));
    }

    Ok(FmtChunk {
        channels,
        sample_rate,
        bits_per_sample,
        block_align,
    })
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Result<u16, WavParseError> {
    let slice: [u8; 2] = bytes
        .get(offset..offset + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            WavParseError::InvalidHeader(format!("Unexpected EOF reading u16 at offset {offset}."))
        })?;
    Ok(u16::from_le_bytes(slice))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, WavParseError> {
    let slice: [u8; 4] = bytes
        .get(offset..offset + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| {
            WavParseError::InvalidHeader(format!("Unexpected EOF reading u32 at offset {offset}."))
        })?;
    Ok(u32::from_le_bytes(slice))
}

fn format_chunk_id(chunk_id: &[u8]) -> String {
    chunk_id
        .iter()
        .map(|b| {
            if b.is_ascii_graphic() || *b == b' ' {
                char::from(*b)
            } else {
                '?'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_pcm_wav(
        audio_format: u16,
        channels: u16,
        sample_rate: u32,
        bits_per_sample: u16,
        sample_frames: usize,
    ) -> Vec<u8> {
        let block_align = channels * (bits_per_sample / 8);
        let byte_rate = sample_rate * u32::from(block_align);
        let data_size = sample_frames * usize::from(block_align);
        let riff_size = 4 + (8 + 16) + (8 + data_size);

        let mut out = Vec::with_capacity(8 + riff_size);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(riff_size as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");

        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&audio_format.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits_per_sample.to_le_bytes());

        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data_size as u32).to_le_bytes());
        out.resize(out.len() + data_size, 0u8);
        out
    }

    #[test]
    fn parses_8_16_24_32_bit_pcm_wavs() {
        for bits in [8u16, 16, 24, 32] {
            let wav = synthetic_pcm_wav(WAVE_FORMAT_PCM, 2, 48_000, bits, 48_000);
            let parsed = parse_wav_bytes(&wav).expect("valid PCM WAV should parse");
            assert_eq!(parsed.channels, 2);
            assert_eq!(parsed.sample_rate, 48_000);
            assert_eq!(parsed.bits_per_sample, bits);
            assert_eq!(parsed.sample_frames, 48_000);
            // SceneGrid MiB must reflect 32-bit float decoded PCM regardless of source bit depth.
            assert!((parsed.pcm_size_mib - (48_000.0 * 2.0 * 4.0 / 1_048_576.0)).abs() < 1e-12);
        }
    }

    #[test]
    fn rejects_bad_header_compressed_and_truncated_data() {
        std::assert_matches!(
            parse_wav_bytes(b"NOT_RIFF_1234"),
            Err(WavParseError::InvalidHeader(_))
        );

        let ieee_float = synthetic_pcm_wav(0x0003, 1, 48_000, 32, 100);
        std::assert_matches!(
            parse_wav_bytes(&ieee_float),
            Err(WavParseError::UnsupportedFormat(_))
        );

        let mut truncated = synthetic_pcm_wav(WAVE_FORMAT_PCM, 1, 48_000, 16, 1000);
        truncated.truncate(truncated.len() - 10);
        std::assert_matches!(
            parse_wav_bytes(&truncated),
            Err(WavParseError::MalformedOrTruncatedData(_))
        );
    }

    #[test]
    fn validates_riff_header_length_signature_and_size_boundaries() {
        // 11 bytes (< 12) => InvalidHeader
        std::assert_matches!(
            parse_wav_bytes(b"RIFF\x04\x00\x00\x00WAV"),
            Err(WavParseError::InvalidHeader(_))
        );

        // Exact 12-byte RIFF/WAVE header declaring a larger payload => MalformedOrTruncatedData
        std::assert_matches!(
            parse_wav_bytes(b"RIFF\x24\x00\x00\x00WAVE"),
            Err(WavParseError::MalformedOrTruncatedData(_))
        );

        // Bad 'RIFF' signature with valid 'WAVE'
        let mut bad_riff = synthetic_pcm_wav(WAVE_FORMAT_PCM, 1, 48_000, 16, 16);
        bad_riff[0..4].copy_from_slice(b"RIFX");
        std::assert_matches!(
            parse_wav_bytes(&bad_riff),
            Err(WavParseError::InvalidHeader(_))
        );

        // Bad 'WAVE' signature with valid 'RIFF'
        let mut bad_wave = synthetic_pcm_wav(WAVE_FORMAT_PCM, 1, 48_000, 16, 16);
        bad_wave[8..12].copy_from_slice(b"AVI ");
        std::assert_matches!(
            parse_wav_bytes(&bad_wave),
            Err(WavParseError::InvalidHeader(_))
        );

        // riff_size < 4 (0 and 3) => InvalidHeader
        for invalid_size in [0u32, 3u32] {
            let mut small_riff = synthetic_pcm_wav(WAVE_FORMAT_PCM, 1, 48_000, 16, 16);
            small_riff[4..8].copy_from_slice(&invalid_size.to_le_bytes());
            std::assert_matches!(
                parse_wav_bytes(&small_riff),
                Err(WavParseError::InvalidHeader(_))
            );
        }

        // riff_size == 4 passes header check and fails on missing 'data' chunk
        let mut min_riff = synthetic_pcm_wav(WAVE_FORMAT_PCM, 1, 48_000, 16, 16);
        min_riff.truncate(12 + 24);
        min_riff[4..8].copy_from_slice(&4u32.to_le_bytes());
        std::assert_matches!(
            parse_wav_bytes(&min_riff),
            Err(WavParseError::MalformedOrTruncatedData(_))
        );

        // riff_size larger than actual buffer by 1 byte => MalformedOrTruncatedData
        let mut short_by_one = synthetic_pcm_wav(WAVE_FORMAT_PCM, 1, 48_000, 16, 16);
        let declared = u32::from_le_bytes(short_by_one[4..8].try_into().unwrap());
        short_by_one[4..8].copy_from_slice(&(declared + 1).to_le_bytes());
        std::assert_matches!(
            parse_wav_bytes(&short_by_one),
            Err(WavParseError::MalformedOrTruncatedData(_))
        );

        // 3 trailing bytes (< 8-byte chunk header) => InvalidHeader without panicking
        let mut trailing = synthetic_pcm_wav(WAVE_FORMAT_PCM, 1, 48_000, 16, 16);
        trailing.extend_from_slice(b"JUN");
        let new_riff_size = (trailing.len() - 8) as u32;
        trailing[4..8].copy_from_slice(&new_riff_size.to_le_bytes());
        std::assert_matches!(
            parse_wav_bytes(&trailing),
            Err(WavParseError::InvalidHeader(_))
        );
    }

    fn synthetic_extensible_wav(fmt_payload_len: usize, sample_frames: usize) -> Vec<u8> {
        let channels = 2u16;
        let sample_rate = 48_000u32;
        let bits_per_sample = 24u16;
        let block_align = channels * (bits_per_sample / 8);
        let byte_rate = sample_rate * u32::from(block_align);
        let data_size = sample_frames * usize::from(block_align);
        let fmt_padded = fmt_payload_len + (fmt_payload_len % 2);
        let riff_size = 4 + (8 + fmt_padded) + (8 + data_size);

        let mut fmt_payload = vec![0u8; fmt_payload_len];
        fmt_payload[0..2].copy_from_slice(&WAVE_FORMAT_EXTENSIBLE.to_le_bytes());
        fmt_payload[2..4].copy_from_slice(&channels.to_le_bytes());
        fmt_payload[4..8].copy_from_slice(&sample_rate.to_le_bytes());
        fmt_payload[8..12].copy_from_slice(&byte_rate.to_le_bytes());
        fmt_payload[12..14].copy_from_slice(&block_align.to_le_bytes());
        fmt_payload[14..16].copy_from_slice(&bits_per_sample.to_le_bytes());
        if fmt_payload_len >= 40 {
            let cb_size = (fmt_payload_len - 18) as u16;
            fmt_payload[16..18].copy_from_slice(&cb_size.to_le_bytes());
            fmt_payload[18..20].copy_from_slice(&bits_per_sample.to_le_bytes());
            fmt_payload[24..40].copy_from_slice(&KSDATAFORMAT_SUBTYPE_PCM);
        }

        let mut out = Vec::with_capacity(8 + riff_size);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(riff_size as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&(fmt_payload_len as u32).to_le_bytes());
        out.extend_from_slice(&fmt_payload);
        if fmt_payload_len % 2 == 1 {
            out.push(0);
        }
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data_size as u32).to_le_bytes());
        out.resize(out.len() + data_size, 0u8);
        out
    }

    #[test]
    fn validates_extensible_fmt_chunk_length_boundaries() {
        for short_len in [16usize, 39usize] {
            let wav = synthetic_extensible_wav(short_len, 64);
            std::assert_matches!(parse_wav_bytes(&wav), Err(WavParseError::InvalidHeader(_)));
        }

        let wav = synthetic_extensible_wav(42, 64);
        let parsed = parse_wav_bytes(&wav).expect("valid 42-byte extensible PCM WAV should parse");
        assert_eq!(parsed.channels, 2);
        assert_eq!(parsed.sample_rate, 48_000);
        assert_eq!(parsed.bits_per_sample, 24);
        assert_eq!(parsed.sample_frames, 64);
    }

    #[test]
    fn formats_chunk_ids_safely_for_diagnostics() {
        assert_eq!(format_chunk_id(b"fmt "), "fmt ");
        assert_eq!(format_chunk_id(b"data"), "data");
        assert_eq!(format_chunk_id(&[0x00, b'A', 0x1B, 0xFF]), "?A??");
    }
}
