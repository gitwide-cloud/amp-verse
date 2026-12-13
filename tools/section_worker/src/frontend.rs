//! Bounded optional worker frontend, promoted from the qualified developer proof.
//! Copyright (c) 2026 The ClubCraft contributors; see ../LICENSE-CLUBCRAFT-MIT.
//! No separation, resampling, inferred labels or preparation publication.
use realfft::RealFftPlanner;

pub const RATE: usize = 44_100;
pub const HOP: usize = 441;
pub const FRAME: usize = 2048;
pub const BANDS: usize = 81;
pub const MAX_FRAMES: usize = 32768;
pub const MAX_SAMPLES: usize = HOP * MAX_FRAMES;

/// Sparse unit-sum triangular logarithmic bands. Nyquist is excluded, matching
/// the reference's first1024 magnitude bins rather than all1025 real FFT bins.
fn filterbank() -> Result<Vec<(usize, Vec<f32>)>, String> {
    let bins: Vec<f64> = (0..FRAME / 2)
        .map(|i| i as f64 * RATE as f64 / FRAME as f64)
        .collect();
    let first = ((30_f64 / 440.).log2() * 12.).floor() as i32;
    let last = ((17_000_f64 / 440.).log2() * 12.).ceil() as i32;
    let mut centers: Vec<usize> = (first..last)
        .map(|n| 440. * 2_f64.powf(n as f64 / 12.))
        .filter(|hz| (30. ..=17_000.).contains(hz))
        .map(|hz| {
            let right = bins.partition_point(|f| *f < hz).clamp(1, bins.len() - 1);
            if hz - bins[right - 1] < bins[right] - hz {
                right - 1
            } else {
                right
            }
        })
        .collect();
    centers.dedup();
    let mut bands = Vec::new();
    for triple in centers.windows(3) {
        let [start, center, stop] = [triple[0], triple[1], triple[2]];
        if !(start < center && center < stop && stop <= FRAME / 2) {
            return Err("Invalid fixed filterbank geometry".into());
        }
        let mut weights: Vec<f64> = (start..stop)
            .map(|bin| {
                if bin < center {
                    (bin - start) as f64 / (center - start) as f64
                } else {
                    1. - (bin - center) as f64 / (stop - center) as f64
                }
            })
            .collect();
        let sum: f64 = weights.iter().sum();
        for value in &mut weights {
            *value /= sum;
        }
        bands.push((start, weights.into_iter().map(|v| v as f32).collect()));
    }
    if bands.len() != BANDS {
        return Err("Fixed All-In-One filterbank does not have81 bands".into());
    }
    Ok(bands)
}

/// Mono44100Hz input, row-major [ceil(samples/441),81]. Centered symmetric Hann,
/// magnitude FFT, normalized logarithmic bands, log10(1+x). Reject wrong input;
/// never resample, truncate stems, zero failed FFTs or substitute another model.
pub fn spectrogram(samples: &[f32]) -> Result<Vec<f32>, String> {
    if samples.is_empty()
        || samples.len() > MAX_SAMPLES
        || samples.iter().any(|value| !value.is_finite())
    {
        return Err(
            "Expected finite mono44100Hz samples, more than0 and at most32768frames".into(),
        );
    }
    let bands = filterbank()?;
    let window: Vec<f32> = (0..FRAME)
        .map(|n| (0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / (FRAME - 1) as f64).cos()) as f32)
        .collect();
    let plan = RealFftPlanner::<f32>::new().plan_fft_forward(FRAME);
    let mut input = plan.make_input_vec();
    let mut output = plan.make_output_vec();
    let mut scratch = plan.make_scratch_vec();
    let mut magnitude = vec![0_f32; FRAME / 2];
    let frames = samples.len().div_ceil(HOP);
    let mut result = Vec::with_capacity(frames * BANDS);
    for frame in 0..frames {
        let start = (frame * HOP) as isize - (FRAME / 2) as isize;
        for (offset, value) in input.iter_mut().enumerate() {
            let index = start + offset as isize;
            *value = if index >= 0 {
                samples.get(index as usize).copied().unwrap_or(0.) * window[offset]
            } else {
                0.
            };
        }
        plan.process_with_scratch(&mut input, &mut output, &mut scratch)
            .map_err(|error| format!("All-In-One FFT failed: {error}"))?;
        for (value, complex) in magnitude.iter_mut().zip(&output) {
            *value = complex.norm();
        }
        for (start, weights) in &bands {
            let value: f32 = weights
                .iter()
                .zip(&magnitude[*start..])
                .map(|(weight, bin)| weight * bin)
                .sum();
            let value = (1. + value).log10();
            if !value.is_finite() {
                return Err("All-In-One features overflowed".into());
            }
            result.push(value);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silent_short_and_partial_hops_keep_exact_frame_geometry() {
        for count in [1, HOP - 1, HOP, HOP + 1, FRAME + 3] {
            let features = spectrogram(&vec![0.; count]).unwrap();
            assert_eq!(features.len(), count.div_ceil(HOP) * BANDS);
            assert!(features.iter().all(|value| *value == 0.));
        }
    }
    #[test]
    fn invalid_signals_fail_explicitly() {
        assert!(spectrogram(&[]).is_err());
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
            assert!(spectrogram(&[invalid; FRAME]).is_err());
        }
        assert!(spectrogram(&vec![0.; MAX_SAMPLES + 1]).is_err());
    }
}
