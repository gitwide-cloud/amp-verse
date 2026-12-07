//! Explicit generated-fixture PCM16 WAV subset, not a production decoder.
//! Preserve the upstream float32 decode -> float64 mean -> float32 mel input.
const MAX_BYTES: usize = super::frontend::MAX_WHOLE_SAMPLES * 4 + 65536;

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
    let mut channels = None;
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
                if channels.is_some() || size != 16 || word(start) != 1 {
                    return Err("Expected one PCM16 format chunk");
                }
                let count = word(start + 2);
                if !(1..=2).contains(&count)
                    || dword(start + 4) != 22050
                    || dword(start + 8) != 22050 * count * 2
                    || word(start + 12) != count * 2
                    || word(start + 14) != 16
                {
                    return Err("Only mono/stereo PCM16 at 22050 Hz is qualified");
                }
                channels = Some(count);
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
    let channels = channels.ok_or("WAV format missing")?;
    let data = data.ok_or("WAV audio missing")?;
    if data.len() % (channels * 2) != 0
        || data.len() < channels * 4
        || data.len() / (channels * 2) > super::frontend::MAX_WHOLE_SAMPLES
    {
        return Err("WAV frame count or alignment exceeds proof bounds");
    }
    let interleaved: Vec<f32> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair) as f32 / 32768.)
        .collect();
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
