//! WAV PCM & IEEE float decoder for local desktop auditioning.

use std::fs;
use std::path::Path;

use super::AuditionError;

/// Standard `WAVE_FORMAT_PCM` tag (8/16/24/32-bit LE integer PCM).
pub(super) const WAVE_FORMAT_PCM: u16 = 0x0001;
/// Standard `WAVE_FORMAT_IEEE_FLOAT` tag (32-bit LE IEEE float).
pub(super) const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
/// `WAVE_FORMAT_EXTENSIBLE` tag (permitted when SubFormat is PCM or IEEE float).
pub(super) const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

/// `KSDATAFORMAT_SUBTYPE_PCM` GUID (`00000001-0000-0010-8000-00aa00389b71` LE).
pub(super) const KSDATAFORMAT_SUBTYPE_PCM: [u8; 16] = [
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];
/// `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT` GUID (`00000003-0000-0010-8000-00aa00389b71` LE).
pub(super) const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: [u8; 16] = [
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

/// Decoded interleaved floating-point PCM normalized to `[-1.0, 1.0]`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DecodedPcmAudio {
    pub(crate) samples: Vec<f32>,
    pub(crate) channels: u16,
    pub(crate) sample_rate: u32,
    pub(crate) frame_count: u64,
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
pub(crate) fn decode_wav_file_to_pcm(path: &Path) -> Result<DecodedPcmAudio, AuditionError> {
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
pub(crate) fn decode_wav_to_pcm(bytes: &[u8]) -> Result<DecodedPcmAudio, AuditionError> {
    if bytes.len() < 12 {
        return Err(AuditionError::InvalidWavHeader(
            "File is smaller than the 12-byte RIFF/WAVE header.".to_string(),
        ));
    }
    if bytes.get(0..4) != Some(b"RIFF".as_slice()) || bytes.get(8..12) != Some(b"WAVE".as_slice()) {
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
        let chunk_id = bytes.get(offset..offset + 4).ok_or_else(|| {
            AuditionError::InvalidWavHeader(format!(
                "Truncated RIFF chunk header at offset {offset}."
            ))
        })?;
        let chunk_size = read_u32_le(bytes, offset + 4)? as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.checked_add(chunk_size).ok_or_else(|| {
            AuditionError::TruncatedOrMalformedWav("RIFF chunk size overflows.".to_string())
        })?;
        let payload = bytes.get(payload_start..payload_end).ok_or_else(|| {
            AuditionError::TruncatedOrMalformedWav(format!(
                "Chunk '{}' declares {chunk_size} bytes starting at {payload_start}, exceeding file length {}.",
                format_chunk_id(chunk_id),
                bytes.len()
            ))
        })?;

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
            let subformat = payload.get(24..40).ok_or_else(|| {
                AuditionError::InvalidWavHeader(
                    "WAVE_FORMAT_EXTENSIBLE 'fmt ' chunk is shorter than 40 bytes.".to_string(),
                )
            })?;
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
