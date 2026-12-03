//! Rhythm activity measured on a -14 LUFS normalized envelope.
//! This is a perceptual proxy, not semantic genre or listener arousal prediction.
pub fn from_rms(rms: &[f64], frames_per_second: f64, integrated_lufs: f64) -> Option<f64> {
    if rms.len() < 2
        || !frames_per_second.is_finite()
        || frames_per_second <= 0.
        || !integrated_lufs.is_finite()
        || rms.iter().any(|v| !v.is_finite() || *v < 0.)
    {
        return None;
    }
    let gain = 10f64.powf((-14. - integrated_lufs) / 20.);
    if !gain.is_finite() {
        return None;
    }
    let fluxes = rms
        .windows(2)
        .map(|w| ((w[1] - w[0]) * gain).max(0.))
        .collect::<Vec<_>>();
    if fluxes.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let peak = fluxes.iter().copied().fold(0., f64::max);
    let threshold = 0.04f64.max(peak * 0.25);
    let refractory = (0.12 * frames_per_second).ceil() as usize;
    let mut last: Option<(usize, f64, f64)> = None;
    let mut hits = 0.;
    let sum = fluxes.iter().sum::<f64>();
    for (i, &flux) in fluxes.iter().enumerate() {
        let left = if i > 0 { fluxes[i - 1] } else { 0. };
        let right = fluxes.get(i + 1).copied().unwrap_or(0.);
        if flux < left || flux <= right {
            continue;
        }
        // A hard hit/no-hit threshold turns tiny rounded-LUFS errors into a
        // full extra onset. Use a continuous peak weight around that threshold.
        let strength = (flux / threshold - 0.5).clamp(0., 1.);
        if strength <= 0. {
            continue;
        }
        match last {
            Some((at, previous, previous_flux)) if i - at < refractory => {
                if flux > previous_flux {
                    hits += strength - previous;
                    last = Some((i, strength, flux));
                }
            }
            _ => {
                hits += strength;
                last = Some((i, strength, flux));
            }
        }
    }
    let density = hits / (rms.len() as f64 / frames_per_second);
    Some(
        (0.55 * (density / 3.5).min(1.) + 0.45 * (sum / (rms.len() - 1) as f64 / 0.06).min(1.))
            .clamp(0., 1.),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rounded_lufs_near_an_onset_threshold_does_not_flip_whole_hits() {
        let reference = (0..1600)
            .map(|i| if i % 50 < 4 { 0.04499 } else { 0.005 })
            .collect::<Vec<_>>();
        let louder = reference.iter().map(|v| v * 2.).collect::<Vec<_>>();
        let a = from_rms(&reference, 100., -14.).unwrap();
        let b = from_rms(&louder, 100., -8.).unwrap(); // Rounded +6.02 dB measurement.
        assert!((a - b).abs() < 0.01, "{a} versus {b}");
    }
    #[test]
    fn f07_mastering_gain_does_not_change_rhythmic_energy() {
        let dance: Vec<_> = (0..1600)
            .map(|i| if i % 50 < 4 { 0.25 } else { 0.02 })
            .collect();
        let pad = vec![0.7; 1600];
        let e = from_rms(&dance, 100., -15.8).unwrap();
        assert!(e > from_rms(&pad, 100., -3.6).unwrap());
        let louder: Vec<_> = dance.iter().map(|x| x * 2.).collect();
        assert!((e - from_rms(&louder, 100., -15.8 + 20. * 2f64.log10()).unwrap()).abs() < 1e-12);
    }
}
