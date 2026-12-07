//! Independent bounded frontend matching the pinned upstream LogMelSpect.
//! Parameter reference: docs/BEAT_THIS_EXPORT_EXPERIMENT.md (MIT/BSD sources).
use realfft::RealFftPlanner;

const RATE: usize = 22050;
const FFT: usize = 1024;
const HOP: usize = 441;
pub const BINS: usize = 128;
pub const MAX_SAMPLES: usize = RATE * 30;
// Match the whole-piece planner bound, including the centered final frame.
pub const MAX_WHOLE_SAMPLES: usize = super::chunking::MAX_PROOF_FRAMES * HOP - 1;

fn hz_to_mel(hz: f64) -> f64 {
    if hz < 1000. {
        hz / (200. / 3.)
    } else {
        15. + (hz / 1000.).ln() / (6.4f64.ln() / 27.)
    }
}

fn mel_to_hz(mel: f64) -> f64 {
    if mel < 15. {
        mel * (200. / 3.)
    } else {
        1000. * ((mel - 15.) * (6.4f64.ln() / 27.)).exp()
    }
}

fn reflected(index: isize, len: usize) -> usize {
    if index < 0 {
        (-index) as usize
    } else if index as usize >= len {
        (2 * len as isize - 2 - index) as usize
    } else {
        index as usize
    }
}

pub fn log_mel(signal: &[f32]) -> Result<Vec<f32>, String> {
    log_mel_bounded(signal, MAX_SAMPLES)
}

/// Center/pad the entire waveform once, before splitting model input frames.
pub fn log_mel_whole(signal: &[f32]) -> Result<Vec<f32>, String> {
    log_mel_bounded(signal, MAX_WHOLE_SAMPLES)
}

fn log_mel_bounded(signal: &[f32], max_samples: usize) -> Result<Vec<f32>, String> {
    if signal.len() <= FFT / 2 || signal.len() > max_samples {
        return Err("Frontend waveform length exceeds its explicit proof bounds".into());
    }
    if signal.iter().any(|value| !value.is_finite()) {
        return Err("Frontend input must contain finite mono PCM".into());
    }
    let frames = signal.len() / HOP + 1;
    let low = hz_to_mel(30.);
    let high = hz_to_mel(11000.);
    let points: Vec<_> = (0..BINS + 2)
        .map(|i| mel_to_hz(low + (high - low) * i as f64 / (BINS + 1) as f64))
        .collect();
    let filters: [Vec<f64>; BINS] = std::array::from_fn(|mel| {
        (0..=FFT / 2)
            .map(|bin| {
                let hz = bin as f64 * RATE as f64 / FFT as f64;
                let rising = (hz - points[mel]) / (points[mel + 1] - points[mel]);
                let falling = (points[mel + 2] - hz) / (points[mel + 2] - points[mel + 1]);
                rising.min(falling).max(0.)
            })
            .collect()
    });
    let window: Vec<_> = (0..FFT)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / FFT as f64).cos())
        .collect();
    let fft = RealFftPlanner::<f64>::new().plan_fft_forward(FFT);
    let mut input = fft.make_input_vec();
    let mut spectrum = fft.make_output_vec();
    let mut scratch = fft.make_scratch_vec();
    let mut magnitudes = vec![0.; FFT / 2 + 1];
    let mut output = Vec::with_capacity(frames * BINS);
    for frame in 0..frames {
        for (bin, sample) in input.iter_mut().enumerate() {
            let at = frame as isize * HOP as isize + bin as isize - (FFT / 2) as isize;
            *sample = signal[reflected(at, signal.len())] as f64 * window[bin];
        }
        fft.process_with_scratch(&mut input, &mut spectrum, &mut scratch)
            .map_err(|error| format!("Frontend FFT failed: {error}"))?;
        for (magnitude, value) in magnitudes.iter_mut().zip(&spectrum) {
            *magnitude = value.norm() / (FFT as f64).sqrt();
        }
        for filter in &filters {
            let energy: f64 = magnitudes.iter().zip(filter).map(|(a, b)| a * b).sum();
            output.push((1000. * energy).ln_1p() as f32);
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_and_frame_layout_are_exact() {
        let output = log_mel(&vec![0.; 1024]).expect("finite silence");
        assert_eq!(output.len(), 3 * BINS);
        assert!(output.iter().all(|v| *v == 0.));
    }

    #[test]
    fn centered_reflection_excludes_the_endpoint_sample() {
        assert_eq!(reflected(-1, 1024), 1);
        assert_eq!(reflected(-512, 1024), 512);
        assert_eq!(reflected(1024, 1024), 1022);
        assert_eq!(reflected(1535, 1024), 511);
    }

    #[test]
    fn invalid_or_unbounded_audio_is_rejected() {
        assert!(log_mel(&vec![0.; 512]).is_err());
        assert!(log_mel(&vec![0.; MAX_SAMPLES + 1]).is_err());
        let mut input = vec![0.; 1024];
        input[20] = f32::NAN;
        assert!(log_mel(&input).is_err());
        input[20] = f32::INFINITY;
        assert!(log_mel(&input).is_err());
    }

    #[test]
    fn whole_waveform_exceeds_single_call_without_changing_legacy_bound() {
        let signal = vec![0.; RATE * 31 + 17];
        assert!(log_mel(&signal).is_err());
        let actual = log_mel_whole(&signal).expect("bounded whole waveform");
        assert_eq!(actual.len(), (signal.len() / HOP + 1) * BINS);
        assert!(actual.iter().all(|v| *v == 0.));
        assert!(log_mel_whole(&vec![0.; MAX_WHOLE_SAMPLES + 1]).is_err());
    }

    #[test]
    fn bass_and_high_frequency_land_in_different_mel_bands() {
        let dominant = |hz: f64| {
            let samples: Vec<_> = (0..4410)
                .map(|i| (std::f64::consts::TAU * hz * i as f64 / RATE as f64).sin() as f32)
                .collect();
            let mel = log_mel(&samples).expect("generated tone");
            mel[BINS..2 * BINS]
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map(|(i, _)| i)
                .expect("128 bands")
        };
        assert!(dominant(80.) < 10);
        assert!(dominant(8000.) > 90);
    }
}
