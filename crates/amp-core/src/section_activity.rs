//! Original bounded descriptors for offline arrangement estimates. These are
//! activity/novelty proxies, not semantic vocals, choruses or a proprietary score.
use crate::energy_profile::Profile;
use serde::Serialize;

pub const METHOD: &str = "amp-section-activity-1";
#[derive(Clone)]
pub(super) struct Spectrum {
    pub seconds: f64,
    pub brightness: f64,
    pub low_weight: f64,
    pub mid_weight: f64,
    pub high_weight: f64,
    pub flux: f64,
    pub chroma: [f64; 12],
}
#[derive(Serialize)]
pub(super) struct Features {
    pub method: &'static str,
    pub energy_weights: [f64; 5],
    pub high_band_hz: [f64; 2],
    pub step: f64,
    pub onset_activity: Vec<f64>,
    pub high_onset_activity: Vec<f64>,
    pub bass_weight: Vec<f64>,
    pub low_weight: Vec<f64>,
    pub bass_drive: Vec<f64>,
    pub brightness: Vec<f64>,
    pub mid_weight: Vec<f64>,
    pub high_weight: Vec<f64>,
    pub spectral_flux: Vec<f64>,
    pub normalized_loudness: Vec<f64>,
    pub harmonic_change: Vec<f64>,
    pub novelty: Vec<f64>,
    pub boundary_method: &'static str,
}
// Original provisional weights, not a calibrated proprietary energy scale.
// Bass/brightness are gated by activity so a loud sustained pad cannot become
// a drop merely by being bass-heavy. High band is 2.5 kHz–Nyquist (5.5125 kHz).
const ENERGY_WEIGHTS: [f64; 5] = [0.30, 0.25, 0.20, 0.10, 0.15];
/// Local checkerboard contrast: cross-window dissimilarity minus within-window
/// dissimilarity. Bounded memory; never allocates a whole-song similarity matrix.
fn checkerboard(vectors: &[[f64; 19]], at: usize, window: usize) -> f64 {
    let distance = |a: &[f64; 19], b: &[f64; 19]| {
        let activity = a[..7]
            .iter()
            .zip(&b[..7])
            .zip([0.30, 0.25, 0.10, 0.05, 0.05, 0.10, 0.15])
            .map(|((a, b), w)| (a - b).abs() * w)
            .sum::<f64>();
        let harmony = a[7..]
            .iter()
            .zip(&b[7..])
            .map(|(a, b)| (a - b).abs())
            .sum::<f64>()
            / 2.;
        0.9 * activity + 0.1 * harmony
    };
    let (left, right) = (&vectors[at - window..at], &vectors[at..at + window]);
    let mut score = 0.;
    for i in 0..window {
        for j in 0..window {
            score += distance(&left[i], &right[j])
                - 0.5 * distance(&left[i], &left[j])
                - 0.5 * distance(&right[i], &right[j]);
        }
    }
    (score / (window * window) as f64).clamp(0., 1.)
}
fn rms(values: &[f64]) -> f64 {
    (values.iter().map(|v| v * v).sum::<f64>() / values.len().max(1) as f64).sqrt()
}
fn chroma_change(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let norm = |v: &[f64; 12]| v.iter().map(|v| v * v).sum::<f64>().sqrt();
    let denominator = norm(a) * norm(b);
    if denominator <= 1e-15 {
        return 0.;
    }
    (1. - a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>() / denominator).clamp(0., 1.)
}
/// Linear in envelope and spectrum frames; retains two-second descriptors only.
/// A matched LUFS measurement makes the activity curve invariant to mastering gain.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_with_high(
    envelope: &[f64],
    bass: &[f64],
    high: &[f64],
    spectra: &[Spectrum],
    hz: f64,
    duration: f64,
    lufs: f64,
    bpm: Option<f64>,
    offset: Option<f64>,
) -> Option<(Profile, Features)> {
    if envelope.len() != bass.len()
        || envelope.len() != high.len()
        || envelope.len() < 2
        || !hz.is_finite()
        || hz <= 0.
        || !duration.is_finite()
        || duration <= 0.
        || !lufs.is_finite()
        || envelope
            .iter()
            .chain(bass)
            .chain(high)
            .any(|v| !v.is_finite() || *v < 0.)
        || spectra.iter().any(|s| {
            !s.seconds.is_finite()
                || !(0. ..=1.).contains(&s.brightness)
                || [s.low_weight, s.mid_weight, s.high_weight, s.flux]
                    .iter()
                    .any(|v| !(0. ..=1.).contains(v))
                || s.chroma.iter().any(|v| !v.is_finite() || *v < 0.)
        })
    {
        return None;
    }
    let mut profile =
        crate::energy_profile::build(envelope, hz, lufs, duration, bpm, offset).ok()?;
    let bin = (hz * 2.).round().max(1.) as usize;
    let mut features = Features {
        method: METHOD,
        energy_weights: ENERGY_WEIGHTS,
        high_band_hz: [2500., super::RATE / 2.],
        step: profile.step,
        onset_activity: vec![],
        high_onset_activity: vec![],
        bass_weight: vec![],
        low_weight: vec![],
        bass_drive: vec![],
        brightness: vec![],
        mid_weight: vec![],
        high_weight: vec![],
        spectral_flux: vec![],
        normalized_loudness: vec![],
        harmonic_change: vec![],
        novelty: vec![],
        boundary_method: "fixed_grid_unverified",
    };
    let gain = 10f64.powf((-14. - lufs) / 20.);
    if !gain.is_finite() {
        return None;
    }
    let mut spectral_index = 0;
    let mut vectors = Vec::new();
    let mut previous_chroma = [0.; 12];
    for (i, values) in envelope.chunks(bin).enumerate() {
        let first = i * bin;
        let bass = &bass[first..(first + values.len())];
        let high = &high[first..(first + values.len())];
        let level = rms(values);
        // A final single-envelope-frame tail contains no measurable onset.
        let density = if values.len() > 1 {
            crate::perceptual_energy::from_rms(values, hz, lufs)?
        } else {
            0.
        };
        let kick = if bass.len() > 1 {
            crate::perceptual_energy::from_rms(bass, hz, lufs)?
        } else {
            0.
        };
        let hats = if high.len() > 1 {
            crate::perceptual_energy::from_rms(high, hz, lufs)?
        } else {
            0.
        };
        let activity = (0.50 * density + 0.35 * kick + 0.15 * hats).clamp(0., 1.);
        let weight = if level > 1e-8 {
            (rms(bass) / level).clamp(0., 1.)
        } else {
            0.
        };
        let mut chroma = [0.; 12];
        let mut bright = 0.;
        let mut bands = [0.; 3];
        let mut flux = 0.;
        let mut count = 0;
        while let Some(s) = spectra.get(spectral_index) {
            if s.seconds >= (i + 1) as f64 * profile.step {
                break;
            }
            spectral_index += 1;
            bright += s.brightness;
            bands[0] += s.low_weight;
            bands[1] += s.mid_weight;
            bands[2] += s.high_weight;
            flux += s.flux;
            count += 1;
            for (sum, value) in chroma.iter_mut().zip(s.chroma) {
                *sum += value;
            }
        }
        let bright = bright / count.max(1) as f64;
        for band in &mut bands {
            *band /= count.max(1) as f64;
        }
        let flux = flux / count.max(1) as f64;
        let harmony = chroma_change(&previous_chroma, &chroma);
        previous_chroma = chroma;
        let normalized = ((20. * (level * gain).max(1e-6).log10() + 48.) / 42.).clamp(0., 1.);
        // Sustained loud/bassy/bright audio alone cannot look like a drum drop.
        let bass_drive = (0.65 * kick + 0.35 * bands[0] * activity).clamp(0., 1.);
        profile.curve[i] = [bass_drive, activity, flux, bright * activity, normalized]
            .iter()
            .zip(ENERGY_WEIGHTS)
            .map(|(v, w)| v * w)
            .sum::<f64>()
            .clamp(0., 1.);
        features.onset_activity.push(activity);
        features.high_onset_activity.push(hats);
        features.bass_weight.push(weight);
        features.low_weight.push(bands[0]);
        features.bass_drive.push(bass_drive);
        features.brightness.push(bright);
        features.mid_weight.push(bands[1]);
        features.high_weight.push(bands[2]);
        features.spectral_flux.push(flux);
        features.normalized_loudness.push(normalized);
        features.harmonic_change.push(harmony);
        let mut vector = [0.; 19];
        vector[..7].copy_from_slice(&[
            profile.curve[i],
            activity,
            bands[0],
            bands[1],
            bands[2],
            bright,
            flux,
        ]);
        let chroma_total = chroma.iter().sum::<f64>();
        if chroma_total > 1e-15 {
            for (value, pc) in vector[7..].iter_mut().zip(chroma) {
                *value = pc / chroma_total;
            }
        }
        vectors.push(vector);
    }
    let bins = profile.curve.len();
    features.novelty = vec![0.; bins];
    let window = (8. / profile.step).ceil().max(2.) as usize;
    let mut boundaries = vec![0.];
    for i in window..bins.saturating_sub(window) {
        let novelty = 0.9 * checkerboard(&vectors, i, window) + 0.10 * features.harmonic_change[i];
        features.novelty[i] = novelty.clamp(0., 1.);
    }
    for i in window..bins.saturating_sub(window) {
        let novelty = features.novelty[i];
        let at = i as f64 * profile.step;
        if novelty >= 0.10
            && novelty >= features.novelty[i - 1]
            && novelty > features.novelty[i + 1]
            && at - boundaries.last().copied().unwrap_or(0.) >= 8.
            && duration - at >= 8.
        {
            // A beat estimate is not a verified bar/downbeat or phrase anchor.
            let at = match bpm.zip(offset) {
                Some((b, a)) if b.is_finite() && b > 0. && a.is_finite() => {
                    a + ((at - a) * b / 60.).round() * 60. / b
                }
                _ => at,
            };
            if at > 0. && at < duration {
                boundaries.push(at);
            }
        }
    }
    if boundaries.len() == 1 {
        // No detected change: retain only explicitly labelled heuristic blocks.
        for (i, section) in profile.sections.iter_mut().enumerate() {
            section.name = format!("Estimated block {} (unverified)", i + 1);
            section.energy = crate::energy_profile::mean_between(
                &profile.curve,
                profile.step,
                section.start,
                section.end,
            );
        }
        profile.validate().ok()?;
        return Some((profile, features));
    }
    features.boundary_method = "local_checkerboard_novelty";
    boundaries.push(duration);
    profile.sections = boundaries
        .windows(2)
        .enumerate()
        .map(|(i, w)| crate::energy_profile::Section {
            id: format!("activity-{}", i + 1),
            name: format!("Activity section {}", i + 1),
            start: w[0],
            end: w[1],
            energy: crate::energy_profile::mean_between(&profile.curve, profile.step, w[0], w[1]),
        })
        .collect();
    profile.validate().ok()?;
    Some((profile, features))
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn build(
    envelope: &[f64],
    bass: &[f64],
    spectra: &[Spectrum],
    hz: f64,
    duration: f64,
    lufs: f64,
    bpm: Option<f64>,
    offset: Option<f64>,
) -> Option<(Profile, Features)> {
    build_with_high(
        envelope,
        bass,
        &vec![0.; envelope.len()],
        spectra,
        hz,
        duration,
        lufs,
        bpm,
        offset,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn high_band_percussion_adds_activity_without_a_mastering_gain_bias() {
        let full = vec![0.10; 2400];
        let low = pulse(24, 50);
        let high = pulse(24, 25);
        let score = |gain: f64, hats: bool| {
            let high = if hats {
                high.iter().map(|v| v * gain).collect::<Vec<_>>()
            } else {
                vec![0.; high.len()]
            };
            build_with_high(
                &full.iter().map(|v| v * gain).collect::<Vec<_>>(),
                &low.iter().map(|v| v * gain).collect::<Vec<_>>(),
                &high,
                &[],
                100.,
                24.,
                -14. + 20. * gain.log10(),
                None,
                None,
            )
            .unwrap()
        };
        let (plain, _) = score(1., false);
        let (percussive, features) = score(1., true);
        let (louder, _) = score(2., true);
        assert!(percussive.mean_energy().unwrap() > plain.mean_energy().unwrap());
        assert!(features.high_onset_activity.iter().all(|v| *v > 0.));
        assert!((percussive.mean_energy().unwrap() - louder.mean_energy().unwrap()).abs() < 1e-10);
    }
    #[test]
    fn checkerboard_detects_a_sustained_change_without_inventing_one_on_flat_audio() {
        let mut a = [0.; 19];
        a[..7].fill(0.1);
        a[7] = 1.;
        let mut b = [0.; 19];
        b[..7].fill(0.8);
        b[8] = 1.;
        let vectors = [vec![a; 16], vec![b; 16]].concat();
        assert!(checkerboard(&vectors, 16, 4) > 0.65);
        assert!(checkerboard(&vectors, 8, 4) < 1e-12);
        assert!(checkerboard(&vectors, 16, 4) > checkerboard(&vectors, 14, 4));
        b[..7].copy_from_slice(&a[..7]);
        let harmonic_only = [vec![a; 16], vec![b; 16]].concat();
        assert!(checkerboard(&harmonic_only, 16, 4) > 0.09);
    }
    #[test]
    fn known_32_bar_sections_survive_a_one_beat_grid_offset() {
        // 120 BPM, 4/4: 32 quiet bars, 32 rhythmic bars, 16 quiet bars.
        let envelope = [vec![0.10; 6400], pulse(64, 25), vec![0.10; 3200]].concat();
        for offset in [0., 0.5] {
            let (profile, features) = build(
                &envelope,
                &envelope,
                &[],
                100.,
                160.,
                -14.,
                Some(120.),
                Some(offset),
            )
            .unwrap();
            assert_eq!(features.boundary_method, "local_checkerboard_novelty");
            for boundary in [64., 128.] {
                assert!(
                    profile
                        .sections
                        .iter()
                        .any(|s| (s.start - boundary).abs() <= 0.5),
                    "missing {boundary}: {:?}",
                    profile.sections
                );
            }
        }
    }
    #[test]
    fn kick_drive_raises_activity_and_breakdown_removes_it() {
        let pad = vec![0.10; 2400];
        let kicks = pulse(24, 50);
        let make = |envelope: &[f64], bass: &[f64]| {
            build(envelope, bass, &[], 100., 24., -14., None, None)
                .unwrap()
                .0
                .mean_energy()
                .unwrap()
        };
        let pad_energy = make(&pad, &vec![0.03; 2400]);
        let kick_energy = make(&pad, &kicks);
        assert!(kick_energy > pad_energy + 0.05);
        let envelope = [pad.clone(), pulse(24, 25), pad.clone()].concat();
        let bass = [vec![0.03; 2400], kicks, vec![0.03; 2400]].concat();
        let (profile, _) = build(&envelope, &bass, &[], 100., 72., -14., None, None).unwrap();
        assert!(profile.curve[18] > profile.curve[6] + 0.10);
        assert!(profile.curve[18] > profile.curve[30] + 0.10);
        assert!((ENERGY_WEIGHTS.iter().sum::<f64>() - 1.).abs() < 1e-12);
    }
    #[test]
    fn a_partial_tail_and_flat_harmony_remain_finite() {
        let envelope = vec![0.1; 10001];
        let spectral = (0..50)
            .map(|i| Spectrum {
                seconds: i as f64 * 2.,
                brightness: 0.2,
                low_weight: 0.3,
                mid_weight: 0.4,
                high_weight: 0.3,
                flux: 0.,
                chroma: [1.; 12],
            })
            .collect::<Vec<_>>();
        let (profile, features) = build(
            &envelope, &envelope, &spectral, 100., 100.01, -14., None, None,
        )
        .unwrap();
        profile.validate().unwrap();
        assert!(features.harmonic_change.iter().all(|v| v.abs() < 1e-12));
        assert!(features.novelty.iter().all(|v| v.is_finite()));
    }
    fn pulse(seconds: usize, period: usize) -> Vec<f64> {
        (0..seconds * 100)
            .map(|i| if i % period < 4 { 0.4 } else { 0.005 })
            .collect()
    }
    #[test]
    fn rhythm_changes_at_similar_level_are_visible_and_gain_invariant() {
        let envelope = [vec![0.10; 2000], pulse(32, 25), vec![0.10; 2000]].concat();
        let make = |gain: f64| {
            build(
                &envelope.iter().map(|v| v * gain).collect::<Vec<_>>(),
                &envelope.iter().map(|v| v * 0.7 * gain).collect::<Vec<_>>(),
                &[],
                100.,
                72.,
                -14. + 20. * gain.log10(),
                None,
                None,
            )
            .unwrap()
        };
        let (p, f) = make(1.);
        let (louder, _) = make(2.);
        assert!(p.curve[15] > p.curve[3] + 0.15);
        assert!(f.novelty.iter().any(|v| *v >= 0.10));
        assert!(p.sections.len() >= 3);
        for (a, b) in p.curve.iter().zip(louder.curve) {
            assert!((a - b).abs() < 1e-10);
        }
    }
    #[test]
    fn sustained_tone_single_transient_and_silence_are_not_high_activity() {
        for mut envelope in [vec![0.8; 4000], vec![0.; 4000]] {
            envelope[2000] = 1.;
            let (profile, _) =
                build(&envelope, &envelope, &[], 100., 40., -14., None, None).unwrap();
            assert!(profile.curve.iter().all(|v| *v < 0.3));
        }
        assert!(build(&[f64::NAN; 4], &[0.; 4], &[], 100., 1., -14., None, None).is_none());
    }
}
