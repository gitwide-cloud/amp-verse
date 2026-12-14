//! Phrase mashup policy and envelopes; operates on loaded snapshots, never saved stem defaults.
use amp_core::Preparation;
/// Conservative pairing: same/relative key, close effective tuning, and phase-capable tempo grids.
#[cfg(test)]
pub fn compatible(out: &Preparation, incoming: &Preparation, out_rate: f64, in_rate: f64) -> bool {
    compatible_with_keylock(out, incoming, out_rate, in_rate, [false, false])
}
/// Compare effective pitch after the real loaded Key Lock processors, not varispeed alone.
#[cfg(test)]
pub fn compatible_with_keylock(
    out: &Preparation,
    incoming: &Preparation,
    out_rate: f64,
    in_rate: f64,
    key_lock: [bool; 2],
) -> bool {
    compatible_keys(
        out,
        incoming,
        out_rate,
        in_rate,
        key_lock,
        [
            amp_core::transition_plan::key_code(out.harmonic_key.as_deref().unwrap_or("")),
            amp_core::transition_plan::key_code(incoming.harmonic_key.as_deref().unwrap_or("")),
        ],
    )
}
pub fn compatible_with_keylock_at(
    out: &Preparation,
    incoming: &Preparation,
    out_rate: f64,
    in_rate: f64,
    key_lock: [bool; 2],
    points: [f64; 2],
) -> Result<bool, String> {
    let a = amp_core::key_timeline::harmonic_at(out, points[0])?;
    let b = amp_core::key_timeline::harmonic_at(incoming, points[1])?;
    Ok(compatible_keys(
        out,
        incoming,
        out_rate,
        in_rate,
        key_lock,
        [a.0, b.0],
    ))
}
fn compatible_keys(
    out: &Preparation,
    incoming: &Preparation,
    out_rate: f64,
    in_rate: f64,
    key_lock: [bool; 2],
    keys: [i32; 2],
) -> bool {
    let (Some(a), Some(b)) = (out.bpm, incoming.bpm) else {
        return false;
    };
    if !a.is_finite() || !b.is_finite() || a <= 0. || b <= 0. {
        return false;
    }
    if !out_rate.is_finite() || !in_rate.is_finite() || out_rate <= 0. || in_rate <= 0. {
        return false;
    }
    let pitch_out = if key_lock[0] { 1. } else { out_rate };
    let pitch_in = if key_lock[1] { 1. } else { in_rate };
    if (a * out_rate / (b * in_rate) - 1.).abs() > 0.0005
        || (12. * (pitch_out / pitch_in).log2()).abs() > 0.2
    {
        return false;
    }
    keys.iter().all(|k| (1..=24).contains(k)) && (keys[0] - 1) % 12 == (keys[1] - 1) % 12
}
/// Incoming vocal over outgoing backing; reveal incoming backing at the landing.
/// Session masks multiply user stem gains; no saved stem setting is changed.
pub fn envelope(elapsed: u64, fade: u64, hold: u64, incoming: usize) -> ([f32; 2], [[f32; 3]; 2]) {
    let outgoing = 1 - incoming;
    let mut weights = [1.; 2];
    let mut masks = [[1.; 3]; 2];
    if elapsed < fade {
        let p = elapsed as f32 / fade.max(1) as f32;
        masks[outgoing] = [(1. - p / 0.60).max(0.), 1., 1.];
        masks[incoming] = [((p - 0.65) / 0.35).clamp(0., 1.), 0., 0.];
    } else if elapsed < fade + hold {
        masks[outgoing] = [0., 1., 1.];
        masks[incoming] = [1., 0., 0.];
    } else {
        let p = ((elapsed - fade - hold) as f32 / fade.max(1) as f32).min(1.);
        weights[outgoing] = 1. - p;
        masks[outgoing] = [0., 1., 1.];
        masks[incoming] = [1., p, p];
    }
    (weights, masks)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_key_lock_allows_tempo_matched_mashups_without_varispeed_detuning() {
        let a = Preparation {
            bpm: Some(120.),
            harmonic_key: Some("8A".into()),
            ..Default::default()
        };
        let b = Preparation {
            bpm: Some(110.),
            harmonic_key: Some("8b".into()),
            ..Default::default()
        };
        assert!(!compatible(&a, &b, 1., 120. / 110.));
        assert!(compatible_with_keylock(
            &a,
            &b,
            1.,
            120. / 110.,
            [true, true]
        ));
        assert!(!compatible_with_keylock(
            &a,
            &b,
            1.,
            120. / 110.,
            [true, false]
        ));
        assert!(!compatible_with_keylock(&a, &b, 1., 1., [true, true]));
    }
    #[test]
    fn hold_has_one_vocal_and_restores_the_incoming_mix() {
        let (w, m) = envelope(150, 100, 200, 1);
        assert_eq!(w, [1., 1.]);
        assert_eq!(m, [[0., 1., 1.], [1., 0., 0.]]);
        let (w, m) = envelope(400, 100, 200, 1);
        assert_eq!(w, [0., 1.]);
        assert_eq!(m[1], [1.; 3]);
        for t in 0..400 {
            let (_, m) = envelope(t, 100, 200, 0);
            assert_eq!(m[0][0] * m[1][0], 0.);
            assert!(m.iter().flatten().all(|v| (0. ..=1.).contains(v)));
        }
    }
    #[test]
    fn unknown_keys_or_varispeed_detuning_do_not_qualify() {
        let a = Preparation {
            bpm: Some(120.),
            harmonic_key: Some("8A".into()),
            ..Default::default()
        };
        let mut b = a.clone();
        b.harmonic_key = Some("8B".into());
        assert!(compatible(&a, &b, 1., 1.));
        b.bpm = Some(118.);
        assert!(!compatible(&a, &b, 1., 120. / 118.));
        b.bpm = Some(120.);
        b.harmonic_key = None;
        assert!(!compatible(&a, &b, 1., 1.));
    }
}
