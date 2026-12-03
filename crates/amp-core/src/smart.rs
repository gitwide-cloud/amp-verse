//! Deterministic preparation-based ordering shared by desktop and server consumers.
use crate::Preparation;
pub fn energy(p: &Preparation) -> Option<f64> {
    p.extensions
        .get("perceptual_energy")
        .or_else(|| p.extensions.get("energy"))
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite() && (0. ..=1.).contains(v))
}
use amp_dj_policy::harmonic;
pub(crate) fn cost(a: &Preparation, b: &Preparation, target: Option<f64>) -> f64 {
    cost_with_entry(a, b, target, None)
}
/// The audible incoming section is an explicit session input, never a metadata edit.
pub(crate) fn cost_with_entry(
    a: &Preparation,
    b: &Preparation,
    target: Option<f64>,
    entry: Option<f64>,
) -> f64 {
    cost_with_sections(a, b, target, None, entry)
}
pub(crate) fn cost_with_sections(
    a: &Preparation,
    b: &Preparation,
    target: Option<f64>,
    exit: Option<f64>,
    entry: Option<f64>,
) -> f64 {
    let confidence = |p: &Preparation| {
        if p.manual_override || p.analysis.as_ref().is_some_and(|a| a.reviewed) {
            1.
        } else {
            p.analysis.as_ref().map_or(0., |a| a.key_confidence)
        }
    };
    let rate = a
        .extensions
        .get("runtime_rank_rate")
        .and_then(|v| v.as_f64())
        .filter(|r| r.is_finite() && (0.5..=2.).contains(r));
    let in_rate = rate
        .and_then(|r| amp_dj_policy::tempo_match(a.bpm?, r, b.bpm?, 0.16))
        .map_or(1., |m| m.rate);
    let out_locked = a
        .extensions
        .get("runtime_rank_key_lock")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let in_locked = a
        .extensions
        .get("runtime_rank_next_key_lock")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    amp_dj_policy::pair_cost_with_context(
        a.bpm.unwrap_or(f64::NAN),
        b.bpm.unwrap_or(f64::NAN),
        exit.filter(|e| e.is_finite() && (0. ..=1.).contains(e))
            .or_else(|| energy(a))
            .unwrap_or(f64::NAN),
        entry
            .filter(|e| e.is_finite() && (0. ..=1.).contains(e))
            .or_else(|| energy(b))
            .unwrap_or(f64::NAN),
        target.unwrap_or(f64::NAN),
        amp_dj_policy::key_code(a.harmonic_key.as_deref().unwrap_or("")),
        amp_dj_policy::key_code(b.harmonic_key.as_deref().unwrap_or("")),
        confidence(a),
        confidence(b),
        rate.unwrap_or(1.),
        in_rate,
        out_locked,
        in_locked,
    )
}
/// Keeps the first song as the anchor. Returns an exact permutation, including repeats.
/// Greedy ordering is a recommendation; it is not beat synchronization or a guarantee of a mix.
pub fn order(songs: &[&Preparation]) -> Vec<usize> {
    order_with_style(songs, amp_dj_policy::EnergyStyle::Steady, None)
}
/// Default style arc, unless the caller supplies an explicit normalized target.
pub fn order_with_style(
    songs: &[&Preparation],
    style: amp_dj_policy::EnergyStyle,
    target: Option<f64>,
) -> Vec<usize> {
    if songs.is_empty() {
        return vec![];
    }
    let mut remaining: Vec<_> = (1..songs.len()).collect();
    let mut result = vec![0];
    while !remaining.is_empty() {
        let previous = songs[*result.last().unwrap()];
        let progress = result.len() as f64 / songs.len().saturating_sub(1).max(1) as f64;
        let target = target.or_else(|| amp_dj_policy::style_energy_target(style, progress));
        let best = (0..remaining.len())
            .min_by(|&a, &b| {
                cost(previous, songs[remaining[a]], target).total_cmp(&cost(
                    previous,
                    songs[remaining[b]],
                    target,
                ))
            })
            .unwrap();
        result.push(remaining.remove(best));
    }
    result
}
/// Expands seed songs with prepared neighbors, preserving the first seed as anchor.
/// Unknown candidates are excluded rather than assigned fictional measurements.
pub fn curate(songs: &[&Preparation], seeds: &[usize], limit: usize) -> Result<Vec<usize>, String> {
    curate_with_soft_keys(songs, seeds, limit, true)
}
pub fn curate_with_soft_keys(
    songs: &[&Preparation],
    seeds: &[usize],
    limit: usize,
    allow_soft_key_fallback: bool,
) -> Result<Vec<usize>, String> {
    let &anchor = seeds
        .first()
        .ok_or("Add a seed song to the playlist first")?;
    if seeds.iter().any(|&i| i >= songs.len()) {
        return Err("Seed is outside the library".into());
    }
    let a = songs[anchor];
    let target =
        energy(a).ok_or("Analyze or set the first song's energy before finding similar songs")?;
    let bpm = a.bpm.ok_or("Analyze or set the first song's BPM")?;
    if !allow_soft_key_fallback && a.harmonic_key.as_deref().and_then(harmonic).is_none() {
        return Err("Set a valid harmonic code (1A–12B) for the first song".into());
    }
    let mut chosen = Vec::new();
    for &seed in seeds {
        if !chosen.contains(&seed) {
            chosen.push(seed);
        }
    }
    while chosen.len() < limit.min(1000) {
        let previous = songs[*chosen.last().unwrap()];
        let candidate = (0..songs.len())
            .filter(|i| !chosen.contains(i))
            .filter(|&i| {
                let p = songs[i];
                let compatible = match (
                    previous.harmonic_key.as_deref().and_then(harmonic),
                    p.harmonic_key.as_deref().and_then(harmonic),
                ) {
                    (Some((a, m)), Some((b, n))) => {
                        let d = (a - b).abs();
                        let d = d.min(12 - d);
                        d == 0 || (d == 1 && m == n)
                    }
                    _ => false,
                };
                (allow_soft_key_fallback || compatible)
                    && energy(p).is_some_and(|e| (e - target).abs() <= 0.2)
                    && p.bpm.is_some_and(|b| (b / bpm - 1.).abs() <= 0.06)
                    && (allow_soft_key_fallback
                        || p.harmonic_key.as_deref().and_then(harmonic).is_some())
            })
            .min_by(|&i, &j| {
                cost(previous, songs[i], Some(target)).total_cmp(&cost(
                    previous,
                    songs[j],
                    Some(target),
                ))
            });
        let Some(i) = candidate else {
            break;
        };
        // Reject large harmonic jumps even when the rest of the library is incompatible.
        if !allow_soft_key_fallback && cost(previous, songs[i], Some(target)) > 3. {
            break;
        }
        chosen.push(i);
    }
    let refs: Vec<_> = chosen.iter().map(|&i| songs[i]).collect();
    Ok(
        order_with_style(&refs, amp_dj_policy::EnergyStyle::Steady, Some(target))
            .iter()
            .map(|&i| chosen[i])
            .collect(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn style_order_preserves_repeats_and_explicit_targets() {
        let pool = (3..=9)
            .map(|level| song(128., "8A", (level as f64 - 1.) / 9.))
            .collect::<Vec<_>>();
        let refs = pool.iter().collect::<Vec<_>>();
        for style in [
            amp_dj_policy::EnergyStyle::Hype,
            amp_dj_policy::EnergyStyle::Chill,
            amp_dj_policy::EnergyStyle::Steady,
        ] {
            let order = order_with_style(&refs, style, None);
            assert_eq!(order[0], 0);
            let mut sorted = order;
            sorted.sort_unstable();
            assert_eq!(sorted, (0..pool.len()).collect::<Vec<_>>());
        }
        assert_eq!(
            order_with_style(&refs, amp_dj_policy::EnergyStyle::Hype, Some(0.5)),
            order_with_style(&refs, amp_dj_policy::EnergyStyle::Chill, Some(0.5))
        );
    }
    fn song(bpm: f64, key: &str, e: f64) -> Preparation {
        let mut p = Preparation {
            bpm: Some(bpm),
            harmonic_key: Some(key.into()),
            manual_override: true,
            ..Default::default()
        };
        p.extensions.insert("energy".into(), serde_json::json!(e));
        p
    }
    #[test]
    fn compatible_neighbors_win_and_anchor_energy_is_kept() {
        let a = song(124., "8A", 0.5);
        let bad = song(155., "3B", 0.9);
        let good = song(125., "9A", 0.52);
        let close = song(126., "9B", 0.54);
        assert_eq!(order(&[&a, &bad, &close, &good]), vec![0, 3, 2, 1]);
    }
    #[test]
    fn expansion_excludes_unknown_and_high_energy_candidates() {
        let a = song(124., "8A", 0.5);
        let b = song(125., "9A", 0.52);
        let high = song(124., "8A", 0.95);
        let unknown = Preparation::default();
        assert_eq!(
            curate(&[&a, &high, &unknown, &b], &[0], 20).unwrap(),
            vec![0, 3]
        );
        assert!(curate(&[&unknown], &[0], 20).is_err());
        assert!(curate(&[&a], &[9], 20).is_err());
    }
    #[test]
    fn unknowns_and_repeats_remain_stable_without_loss() {
        let p = Preparation::default();
        assert_eq!(order(&[]), Vec::<usize>::new());
        assert_eq!(order(&[&p, &p, &p]), vec![0, 1, 2]);
        assert_eq!(harmonic("12b"), Some((12, b'B')));
        assert_eq!(harmonic("13A"), None);
        assert_eq!(
            cost(&song(120., "12A", 0.5), &song(120., "1A", 0.5), Some(0.5)),
            0.35
        );
    }
}
