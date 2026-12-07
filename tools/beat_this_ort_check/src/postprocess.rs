//! Bounded adaptation of the pinned Beat This minimal decoder (MIT).
//! Upstream: CPJKU/beat_this b95c8ab, model/postprocessor.py.
//! Copyright2024 Institute of Computational Perception, JKU Linz, Austria.
//! Full copyright/permission notice: licenses/beat-this/LICENSE in the repo.
#[derive(Debug, PartialEq)]
pub(super) struct Events {
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
}
const MAX_FRAMES: usize = 1500;
const FPS: f64 = 50.;

/// Full-valid, unbatched logits only; the caller performs any chunk stitching.
pub(super) fn events(beats: &[f32], downbeats: &[f32]) -> Result<Events, &'static str> {
    bounded_events(beats, downbeats, MAX_FRAMES)
}
/// Caller first joins all chunk logits. This is still a bounded developer proof.
pub(super) fn whole_piece_events(beats: &[f32], downbeats: &[f32]) -> Result<Events, &'static str> {
    bounded_events(beats, downbeats, super::chunking::MAX_PROOF_FRAMES)
}
fn bounded_events(
    beats: &[f32],
    downbeats: &[f32],
    maximum: usize,
) -> Result<Events, &'static str> {
    if beats.is_empty()
        || beats.len() > maximum
        || beats.len() != downbeats.len()
        || beats
            .iter()
            .chain(downbeats)
            .any(|value| !value.is_finite())
    {
        return Err("Event heads must be equal, finite and within the proof frame bound");
    }
    let beats = peaks(beats);
    let mut downbeats = peaks(downbeats);
    if !beats.is_empty() {
        for time in &mut downbeats {
            let mut nearest = beats[0];
            let mut distance = (nearest - *time).abs();
            for &beat in &beats[1..] {
                let candidate = (beat - *time).abs();
                // Strict improvement preserves NumPy argmin's first computed tie.
                if candidate < distance {
                    nearest = beat;
                    distance = candidate;
                }
            }
            *time = nearest;
        }
    }
    downbeats.sort_by(f64::total_cmp);
    downbeats.dedup();
    Ok(Events { beats, downbeats })
}

fn peaks(logits: &[f32]) -> Vec<f64> {
    let mut events: Vec<f64> = Vec::new();
    let mut merged = 0usize;
    for (index, &value) in logits.iter().enumerate() {
        let start = index.saturating_sub(3);
        let end = (index + 4).min(logits.len());
        if value <= 0. || logits[start..end].iter().any(|&other| other > value) {
            continue;
        }
        let frame = index as f64;
        if let Some(previous) = events.last_mut()
            && frame - *previous <= 1.
        {
            merged += 1;
            *previous += (frame - *previous) / merged as f64;
        } else {
            events.push(frame);
            merged = 1;
        }
    }
    for event in &mut events {
        *event /= FPS;
    }
    events
}
#[cfg(test)]
mod tests {
    use super::*;
    fn logits(n: usize, peaks: &[(usize, f32)]) -> Vec<f32> {
        let mut values = vec![-1.; n];
        for &(index, value) in peaks {
            values[index] = value;
        }
        values
    }
    #[test]
    fn zero_threshold_is_strict() {
        assert_eq!(
            events(&[0.; 8], &[-0.; 8]).unwrap(),
            Events {
                beats: vec![],
                downbeats: vec![]
            }
        );
    }
    #[test]
    fn max_pool_uses_three_neighbors_at_both_edges() {
        let beats = logits(20, &[(0, 1.), (3, 2.), (19, 3.)]);
        assert_eq!(
            events(&beats, &[-1.; 20]).unwrap().beats,
            vec![3. / 50., 19. / 50.]
        );
    }
    #[test]
    fn plateau_deduplicates_against_running_mean() {
        let beat = logits(10, &[(0, 1.), (1, 1.), (2, 1.), (3, 1.)]);
        assert_eq!(
            events(&beat, &[-1.; 10]).unwrap().beats,
            vec![0.5 / 50., 2.5 / 50.]
        );
    }
    #[test]
    fn nearest_beat_uses_first_computed_minimum() {
        let beat = logits(8, &[(0, 1.), (2, 1.)]);
        let downbeat = logits(8, &[(1, 1.)]);
        assert_eq!(events(&beat, &downbeat).unwrap().downbeats, vec![0.]);
    }
    #[test]
    fn duplicate_matched_downbeats_are_removed() {
        let beat = logits(20, &[(10, 1.)]);
        let downbeat = logits(20, &[(4, 1.), (15, 1.)]);
        assert_eq!(events(&beat, &downbeat).unwrap().downbeats, vec![10. / 50.]);
    }
    #[test]
    fn missing_beats_leave_downbeat_times_unchanged() {
        let downbeat = logits(20, &[(4, 1.), (15, 1.)]);
        assert_eq!(
            events(&[-1.; 20], &downbeat).unwrap().downbeats,
            vec![4. / 50., 15. / 50.]
        );
    }
    #[test]
    fn distant_downbeat_is_still_snapped_like_reference() {
        let beat = logits(1500, &[(0, 1.)]);
        let downbeat = logits(1500, &[(1499, 1.)]);
        assert_eq!(events(&beat, &downbeat).unwrap().downbeats, vec![0.]);
    }
    #[test]
    fn rejects_unbounded_mismatched_or_nonfinite_heads() {
        assert!(events(&[], &[]).is_err());
        assert!(events(&[0.; 1501], &[0.; 1501]).is_err());
        assert!(events(&[1.], &[1., 2.]).is_err());
        assert!(events(&[f32::NAN], &[0.]).is_err());
        assert!(events(&[0.], &[f32::INFINITY]).is_err());
    }
}

#[cfg(test)]
mod whole_piece_tests {
    use super::*;
    #[test]
    fn pooling_and_downbeat_snap_cross_chunk_seam_once() {
        let mut beats = vec![-1.; 2977];
        let mut downbeats = beats.clone();
        beats[1487] = 2.;
        beats[1488] = 3.;
        downbeats[1487] = 4.;
        assert!(events(&beats, &downbeats).is_err());
        let result = whole_piece_events(&beats, &downbeats).unwrap();
        assert_eq!(result.beats, vec![1488. / 50.]);
        assert_eq!(result.downbeats, result.beats);
    }
    #[test]
    fn whole_piece_has_an_explicit_resource_bound() {
        let valid = vec![0.; super::super::chunking::MAX_PROOF_FRAMES];
        assert!(whole_piece_events(&valid, &valid).unwrap().beats.is_empty());
        let invalid = vec![0.; valid.len() + 1];
        assert!(whole_piece_events(&invalid, &invalid).is_err());
    }
}
