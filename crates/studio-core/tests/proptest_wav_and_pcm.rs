//! Property-based tests for pure-Rust RIFF/WAVE parsing, PCM MiB math, and single-dot stems.

use proptest::prelude::*;
use studio_core::scenegrid::pcm::{
    calculate_pcm_mib, calculate_pcm_mib_from_frames, is_valid_single_dot_stem,
    is_valid_wav_filename,
};
use studio_core::scenegrid::wav::{WavParseError, parse_wav_bytes};

const WAVE_FORMAT_PCM: u16 = 0x0001;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const KSDATAFORMAT_SUBTYPE_PCM: [u8; 16] = [
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

fn build_pcm_wav(
    extensible: bool,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    sample_frames: usize,
    junk_len: Option<usize>,
) -> Vec<u8> {
    let bytes_per_sample = usize::from(bits_per_sample / 8);
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let fmt_payload_len = if extensible { 40usize } else { 16usize };
    let data_size = sample_frames * usize::from(channels) * bytes_per_sample;
    let junk_total = junk_len.map_or(0usize, |len| 8 + len + (len % 2));
    let riff_size = 4 + (8 + fmt_payload_len) + junk_total + (8 + data_size);

    let mut out = Vec::with_capacity(8 + riff_size);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");

    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&(fmt_payload_len as u32).to_le_bytes());
    let format_tag = if extensible {
        WAVE_FORMAT_EXTENSIBLE
    } else {
        WAVE_FORMAT_PCM
    };
    out.extend_from_slice(&format_tag.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());

    if extensible {
        out.extend_from_slice(&22u16.to_le_bytes()); // cbSize
        out.extend_from_slice(&bits_per_sample.to_le_bytes()); // wValidBitsPerSample
        out.extend_from_slice(&0u32.to_le_bytes()); // dwChannelMask
        out.extend_from_slice(&KSDATAFORMAT_SUBTYPE_PCM);
    }

    if let Some(len) = junk_len {
        out.extend_from_slice(b"JUNK");
        out.extend_from_slice(&(len as u32).to_le_bytes());
        out.resize(out.len() + len, 0x55u8);
        if len % 2 == 1 {
            out.push(0u8);
        }
    }

    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.resize(out.len() + data_size, 0u8);
    out
}

fn build_header_with_tag_and_bits(format_tag: u16, bits_per_sample: u16) -> Vec<u8> {
    let channels = 1u16;
    let sample_rate = 48_000u32;
    let block_align = channels * (bits_per_sample / 8).max(1);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_size = 64u32 * u32::from(block_align);
    let riff_size = 4 + (8 + 16) + (8 + data_size);

    let mut out = Vec::with_capacity(8 + riff_size as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&format_tag.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_size.to_le_bytes());
    out.resize(out.len() + data_size as usize, 0u8);
    out
}

proptest! {
    #[test]
    fn parse_wav_bytes_never_panics_on_arbitrary_bytes(
        bytes in prop::collection::vec(any::<u8>(), 0..512),
    ) {
        let _ = parse_wav_bytes(&bytes);
    }

    #[test]
    fn parse_wav_bytes_never_panics_on_semi_valid_riff_headers(
        riff_size in any::<u32>(),
        fmt_len in any::<u32>(),
        fmt_payload in prop::collection::vec(any::<u8>(), 0..64),
        include_data in any::<bool>(),
        data_len in any::<u32>(),
        data_payload in prop::collection::vec(any::<u8>(), 0..64),
    ) {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&riff_size.to_le_bytes());
        buf.extend_from_slice(b"WAVE");
        buf.extend_from_slice(b"fmt ");
        buf.extend_from_slice(&fmt_len.to_le_bytes());
        buf.extend_from_slice(&fmt_payload);
        if include_data {
            buf.extend_from_slice(b"data");
            buf.extend_from_slice(&data_len.to_le_bytes());
            buf.extend_from_slice(&data_payload);
        }
        let _ = parse_wav_bytes(&buf);
    }

    #[test]
    fn valid_pcm_and_extensible_wav_round_trip_and_pcm_math(
        extensible in any::<bool>(),
        channels in 1u16..=8,
        sample_rate in prop_oneof![
            Just(8_000u32),
            Just(22_050),
            Just(44_100),
            Just(48_000),
            Just(96_000),
            1_000u32..=192_000,
        ],
        bits in prop_oneof![Just(8u16), Just(16), Just(24), Just(32)],
        frames in 1usize..=256,
        junk_len in prop::option::of(0usize..=17),
    ) {
        let wav = build_pcm_wav(extensible, channels, sample_rate, bits, frames, junk_len);
        let info = parse_wav_bytes(&wav).expect("generated PCM WAV should parse cleanly");

        prop_assert_eq!(info.channels, channels);
        prop_assert_eq!(info.sample_rate, sample_rate);
        prop_assert_eq!(info.bits_per_sample, bits);
        prop_assert_eq!(info.block_align, channels * (bits / 8));
        prop_assert_eq!(info.sample_frames, frames as u64);
        prop_assert_eq!(info.file_bytes, wav.len() as u64);

        let from_frames = calculate_pcm_mib_from_frames(info.sample_frames, info.channels)
            .expect("positive frames and channels must produce PCM MiB");
        let from_duration = calculate_pcm_mib(info.duration_sec, info.channels, info.sample_rate);
        prop_assert!((info.pcm_size_mib - from_frames).abs() < 1e-12);
        prop_assert!((info.pcm_size_mib - from_duration).abs() < 1e-12);
    }

    #[test]
    fn truncated_valid_wav_is_always_rejected(
        extensible in any::<bool>(),
        channels in 1u16..=4,
        bits in prop_oneof![Just(8u16), Just(16), Just(24), Just(32)],
        frames in 1usize..=32,
        drop_ratio in 1usize..=100,
    ) {
        let mut wav = build_pcm_wav(extensible, channels, 48_000, bits, frames, None);
        let drop_bytes = ((wav.len() * drop_ratio) / 100).max(1).min(wav.len());
        wav.truncate(wav.len() - drop_bytes);
        prop_assert!(parse_wav_bytes(&wav).is_err());
    }

    #[test]
    fn unsupported_format_tag_is_rejected(
        tag in any::<u16>().prop_filter("non-pcm tag", |t| {
            *t != WAVE_FORMAT_PCM && *t != WAVE_FORMAT_EXTENSIBLE
        }),
    ) {
        let wav = build_header_with_tag_and_bits(tag, 16);
        prop_assert!(matches!(
            parse_wav_bytes(&wav),
            Err(WavParseError::UnsupportedFormat(_))
        ));
    }

    #[test]
    fn unsupported_bit_depth_is_rejected(
        bits in any::<u16>().prop_filter("invalid bit depth", |b| {
            !matches!(b, 8 | 16 | 24 | 32)
        }),
    ) {
        let wav = build_header_with_tag_and_bits(WAVE_FORMAT_PCM, bits);
        prop_assert!(matches!(
            parse_wav_bytes(&wav),
            Err(WavParseError::UnsupportedFormat(_))
        ));
    }

    #[test]
    fn single_dot_stem_and_wav_filename_accept_valid_ascii(
        stem in "[A-Za-z0-9_-]{1,32}",
    ) {
        let wav_name = format!("{stem}.wav");
        prop_assert!(is_valid_single_dot_stem(&stem));
        prop_assert!(is_valid_wav_filename(&wav_name));
    }

    #[test]
    fn single_dot_stem_and_wav_filename_invariants_hold_for_arbitrary_strings(
        s in ".*",
    ) {
        prop_assert_eq!(
            is_valid_wav_filename(&s),
            s.strip_suffix(".wav").is_some_and(is_valid_single_dot_stem)
        );
        if is_valid_single_dot_stem(&s) {
            prop_assert!(!s.is_empty());
            prop_assert!(!s.contains('.'));
            prop_assert!(!s.contains('/'));
            prop_assert!(!s.contains('\\'));
            prop_assert!(!s.contains(' '));
        }
    }
}
