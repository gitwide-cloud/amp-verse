//! Explicit generated-fixture PCM16/float32 WAV subset, not a production decoder.
//! Preserve the upstream float32 decode -> float64 mean -> float32 mel input.
pub(super) const MAX_BYTES: usize = super::frontend::MAX_WHOLE_SAMPLES * 8 + 65536;

pub(super) struct Decoded {
    pub channels: usize,
    pub interleaved: Vec<f32>,
    pub mean: Vec<f64>,
}

pub(super) fn decode(bytes: &[u8]) -> Result<Decoded, &'static str> {
    if bytes.len() > MAX_BYTES
        || bytes.len() < 12
        || &bytes[..4] != b"RIFF"
        || &bytes[8..12] != b"WAVE"
    {
        return Err("Expected a bounded RIFF/WAVE fixture");
    }
    let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
    let dword = |at: usize| {
        u32::from_le_bytes(bytes[at..at + 4].try_into().expect("validated field")) as usize
    };
    if dword(4).checked_add(8) != Some(bytes.len()) {
        return Err("WAV container length differs");
    }
    let mut at = 12usize;
    let mut format = None;
    let mut data = None;
    while at < bytes.len() {
        if bytes.len() - at < 8 {
            return Err("Truncated WAV chunk header");
        }
        let size = dword(at + 4);
        let start = at + 8;
        let end = start
            .checked_add(size)
            .filter(|&n| n <= bytes.len())
            .ok_or("Truncated WAV chunk")?;
        match &bytes[at..at + 4] {
            b"fmt " => {
                if format.is_some() || size < 16 {
                    return Err("Expected one complete WAV format chunk");
                }
                let count = word(start + 2);
                let encoding = word(start);
                let width = match encoding {
                    1 if size == 16 && word(start + 14) == 16 => 2,
                    3 if (size == 16 || (size == 18 && word(start + 16) == 0))
                        && word(start + 14) == 32 =>
                    {
                        4
                    }
                    65534
                        if size == 40
                            && word(start + 16) == 22
                            && word(start + 14) == 32
                            && word(start + 18) == 32
                            && (dword(start + 20) == 0
                                || (count == 1 && dword(start + 20) == 4)
                                || (count == 2 && dword(start + 20) == 3))
                            && bytes[start + 24..end]
                                == [3, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113] =>
                    {
                        4
                    }
                    _ => return Err("Only PCM16 or IEEE float32 WAV is qualified"),
                };
                if !(1..=2).contains(&count)
                    || dword(start + 4) != 22050
                    || dword(start + 8) != 22050 * count * width
                    || word(start + 12) != count * width
                {
                    return Err("Only mono/stereo WAV at 22050 Hz is qualified");
                }
                format = Some((count, width));
            }
            b"data" => {
                if data.is_some() {
                    return Err("Duplicate WAV data chunk");
                }
                data = Some(&bytes[start..end]);
            }
            _ => {}
        }
        at = end
            .checked_add(size % 2)
            .filter(|&n| n <= bytes.len())
            .ok_or("Missing odd chunk padding")?;
    }
    let (channels, width) = format.ok_or("WAV format missing")?;
    let data = data.ok_or("WAV audio missing")?;
    if data.len() % (channels * width) != 0
        || data.len() < channels * width * 2
        || data.len() / (channels * width) > super::frontend::MAX_WHOLE_SAMPLES
    {
        return Err("WAV frame count or alignment exceeds proof bounds");
    }
    let interleaved: Vec<f32> = if width == 2 {
        data.as_chunks::<2>()
            .0
            .iter()
            .map(|pair| i16::from_le_bytes(*pair) as f32 / 32768.)
            .collect()
    } else {
        data.as_chunks::<4>()
            .0
            .iter()
            .map(|value| f32::from_le_bytes(*value))
            .collect()
    };
    if interleaved.iter().any(|v| !v.is_finite()) {
        return Err("Nonfinite float32 WAV sample");
    }
    let mean = interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().map(|&v| f64::from(v)).sum::<f64>() / channels as f64)
        .collect();
    Ok(Decoded {
        channels,
        interleaved,
        mean,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mono(bytes: &[u8]) -> Result<Vec<f32>, &'static str> {
        decode(bytes).map(|value| value.mean.into_iter().map(|v| v as f32).collect())
    }
    fn wav(channels: u16, samples: &[i16], odd_chunk: bool) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVE".to_vec();
        if odd_chunk {
            bytes.extend_from_slice(b"JUNK\x01\0\0\0x\0");
        }
        bytes.extend_from_slice(b"fmt \x10\0\0\0\x01\0");
        bytes.extend_from_slice(&channels.to_le_bytes());
        bytes.extend_from_slice(&22050u32.to_le_bytes());
        bytes.extend_from_slice(&(22050u32 * u32::from(channels) * 2).to_le_bytes());
        bytes.extend_from_slice(&(channels * 2).to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(samples.len() as u32 * 2).to_le_bytes());
        for sample in samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        let size = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&size.to_le_bytes());
        bytes
    }
    fn float_wav(channels: u16, samples: &[f32]) -> Vec<u8> {
        let mut bytes = wav(channels, &[0, 0], false);
        bytes.truncate(44);
        bytes[20..22].copy_from_slice(&3u16.to_le_bytes());
        bytes[28..32].copy_from_slice(&(22050u32 * u32::from(channels) * 4).to_le_bytes());
        bytes[32..34].copy_from_slice(&(channels * 4).to_le_bytes());
        bytes[34..36].copy_from_slice(&32u16.to_le_bytes());
        bytes[40..44].copy_from_slice(&(samples.len() as u32 * 4).to_le_bytes());
        for sample in samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        let size = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&size.to_le_bytes());
        bytes
    }
    #[test]
    fn float_input_preserves_precision_headroom_and_double_precision_mean() {
        let samples = [1.2345678, -0.000012345, -1.456789, 0.12345678];
        let decoded = decode(&float_wav(2, &samples)).expect("finite float32 stereo");
        assert_eq!(decoded.interleaved, samples);
        assert_eq!(
            decoded.mean,
            samples
                .as_chunks::<2>()
                .0
                .iter()
                .map(|v| (f64::from(v[0]) + f64::from(v[1])) / 2.)
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn extensible_float_requires_exact_guid_valid_bits_and_channel_layout() {
        let plain = float_wav(2, &[0.12345678, 1.25, -1.5, -0.3210987]);
        let mut extended = plain[..36].to_vec();
        extended[16..20].copy_from_slice(&40u32.to_le_bytes());
        extended[20..22].copy_from_slice(&65534u16.to_le_bytes());
        extended.extend_from_slice(&[22, 0, 32, 0, 3, 0, 0, 0]);
        extended.extend_from_slice(&[3, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
        extended.extend_from_slice(&plain[36..]);
        let length = (extended.len() - 8) as u32;
        extended[4..8].copy_from_slice(&length.to_le_bytes());
        assert_eq!(
            decode(&extended).expect("extensible float").interleaved,
            decode(&plain).expect("plain float").interleaved
        );
        for index in [34, 36, 38, 40, 44, 59] {
            let mut invalid = extended.clone();
            invalid[index] ^= 1;
            assert!(decode(&invalid).is_err(), "invalid format byte {index}");
        }
    }
    #[test]
    fn float_input_rejects_nonfinite_and_partial_frames() {
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(decode(&float_wav(1, &[0., invalid])).is_err());
        }
        assert!(decode(&float_wav(2, &[0., 1., 2.])).is_err());
    }
    #[test]
    fn signed_endpoints_and_odd_metadata_are_decoded_exactly() {
        let source = [-32768, -1, 0, 1, 32767];
        let actual = mono(&wav(1, &source, true)).expect("PCM16 fixture");
        assert_eq!(actual, source.map(|s| s as f32 / 32768.));
    }
    #[test]
    fn stereo_is_equal_weight_mean_without_clipping() {
        let actual =
            mono(&wav(2, &[-32768, 32767, 32767, 32767, -123, 123], false)).expect("stereo");
        assert_eq!(actual, vec![-1. / 65536., 32767. / 32768., 0.]);
    }
    #[test]
    fn channel_order_and_float64_mean_are_exposed_for_independent_checks() {
        let decoded = decode(&wav(2, &[1, 2, -32768, 32767], false)).expect("stereo trace");
        assert_eq!(decoded.channels, 2);
        assert_eq!(
            decoded.interleaved,
            vec![1. / 32768., 2. / 32768., -1., 32767. / 32768.]
        );
        assert_eq!(decoded.mean, vec![1.5 / 32768., -1. / 65536.]);
    }
    #[test]
    fn boundary_lengths_and_silence_preserve_every_frame() {
        for count in [513, 514, 4410] {
            let samples = vec![0; count * 2];
            let decoded = mono(&wav(2, &samples, true)).expect("silence");
            assert_eq!(decoded, vec![0.; count]);
        }
    }
    #[test]
    fn truncation_and_inconsistent_container_never_decode() {
        let bytes = wav(2, &[0, 1, 2, 3, 4, 5], true);
        for end in 0..bytes.len() {
            assert!(mono(&bytes[..end]).is_err());
        }
        let mut bytes = bytes;
        bytes.push(0);
        assert!(mono(&bytes).is_err());
    }
    #[test]
    fn unsupported_encoding_rate_and_partial_frames_are_rejected() {
        assert!(mono(&wav(2, &[1, 2, 3], false)).is_err());
        let mut bytes = wav(1, &[1, 2, 3], false);
        bytes[24..28].copy_from_slice(&44100u32.to_le_bytes());
        assert!(mono(&bytes).is_err());
        let mut bytes = wav(1, &[1, 2, 3], false);
        bytes[20] = 3;
        assert!(mono(&bytes).is_err());
    }
}
