//! Source-time handoff alignment; parse on control paths, never in a render callback.
use super::{Timing, safe_grid_at_rates, timing_reliable};
use crate::{Preparation, beat_timeline::Timeline};

struct Clock<'a> {
    preparation: &'a Preparation,
    timeline: Option<Timeline>,
}
impl Clock<'_> {
    fn bar_anchor(&self) -> Option<f64> {
        self.preparation
            .extensions
            .get("mix_bar_anchor")?
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
    }
    fn beat(&self, seconds: f64) -> Option<f64> {
        match &self.timeline {
            Some(timeline) => timeline.beat_position(seconds),
            None => Some((seconds - self.preparation.beat_offset?) * self.preparation.bpm? / 60.),
        }
    }
    fn seconds(&self, beat: f64) -> Option<f64> {
        match &self.timeline {
            Some(timeline) => timeline.time_at_beat(beat),
            None => Some(self.preparation.beat_offset? + beat * 60. / self.preparation.bpm?),
        }
    }
    fn coordinate(&self, seconds: f64, timing: Timing) -> Option<f64> {
        if let Some(beats) = timing.phrase_beats() {
            return Some(
                (self.beat(seconds)? - self.beat(super::phrase_anchor(self.preparation)?)?) / beats,
            );
        }
        if timing == Timing::Bar {
            return match &self.timeline {
                Some(timeline) => timeline.bar_position(seconds),
                None => Some((seconds - self.bar_anchor()?) * self.preparation.bpm? / 240.),
            };
        }
        self.beat(seconds)
    }
    fn at(&self, coordinate: f64, timing: Timing) -> Option<f64> {
        if let Some(beats) = timing.phrase_beats() {
            return self
                .seconds(self.beat(super::phrase_anchor(self.preparation)?)? + coordinate * beats);
        }
        if timing == Timing::Bar {
            return match &self.timeline {
                Some(timeline) => timeline.time_at_bar(coordinate),
                None => Some(self.bar_anchor()? + coordinate * 240. / self.preparation.bpm?),
            };
        }
        self.seconds(coordinate)
    }
    fn beat_seconds(&self, seconds: f64) -> Option<f64> {
        let beat = self.beat(seconds)?.floor();
        Some(self.seconds(beat + 1.)? - self.seconds(beat)?)
    }
}

/// Last phase-compatible boundary at/before `desired`, in outgoing source seconds.
///
/// Legacy pairs retain their existing rate/half-time policy. Explicit reviewed
/// timelines use actual observed events, never median-BPM extrapolation. Unknown
/// intervals, missing anchors and incompatible local tempo/phase are errors the
/// runtime must report rather than silently treating a variable grid as scalar.
/// This aligns one launch; it does not continuously warp drifting tracks.
pub fn aligned_before(
    outgoing: &Preparation,
    incoming: &Preparation,
    entry: f64,
    desired: f64,
    timing: Timing,
    rates: [f64; 2],
) -> Result<Option<f64>, String> {
    let [out_rate, in_rate] = rates;
    if ![entry, desired, out_rate, in_rate]
        .iter()
        .all(|v| v.is_finite())
        || entry < 0.
        || desired < 0.
        || out_rate <= 0.
        || in_rate <= 0.
    {
        return Err("Invalid source-time alignment position or playback rate".into());
    }
    if timing == Timing::Immediate {
        return Ok(None);
    }
    let out = Clock {
        preparation: outgoing,
        timeline: Timeline::read(outgoing)?,
    };
    let next = Clock {
        preparation: incoming,
        timeline: Timeline::read(incoming)?,
    };
    if out.timeline.is_none() && next.timeline.is_none() {
        return Ok(
            safe_grid_at_rates(outgoing, incoming, entry, 0., timing, out_rate, in_rate).map(
                |grid| {
                    let mut aligned = grid.next(desired);
                    if aligned > desired + 0.001 {
                        aligned -= grid.period;
                    }
                    aligned
                },
            ),
        );
    }
    for clock in [&out, &next] {
        if clock.timeline.is_none() && !timing_reliable(clock.preparation) {
            return Err("Scalar partner has no reliable approved timing".into());
        }
    }
    let phase = next
        .coordinate(entry, timing)
        .ok_or("Incoming entry is outside observed timing or lacks the requested anchor")?
        .rem_euclid(1.);
    let desired_coordinate = out
        .coordinate(desired, timing)
        .ok_or("Outgoing exit is outside observed timing or lacks the requested anchor")?;
    let coordinate = (desired_coordinate - phase).floor() + phase;
    let at = out
        .at(coordinate, timing)
        .filter(|at| at.is_finite() && *at >= 0. && *at <= desired + 1e-9)
        .ok_or("No observed outgoing boundary precedes the requested exit")?;
    let out_period = out
        .beat_seconds(at)
        .filter(|v| *v > 0.)
        .ok_or("Outgoing boundary has no complete observed beat interval")?;
    let in_period = next
        .beat_seconds(entry)
        .filter(|v| *v > 0.)
        .ok_or("Incoming entry has no complete observed beat interval")?;
    if ((out_period / out_rate) / (in_period / in_rate) - 1.).abs() > 0.0005 {
        return Err("Local beat intervals do not match at the selected playback rates".into());
    }
    let difference = (out.beat(at).ok_or("Outgoing beat phase is unknown")?
        - next.beat(entry).ok_or("Incoming beat phase is unknown")?)
    .rem_euclid(1.);
    if difference.min(1. - difference) * out_period / out_rate > 0.01 {
        return Err(
            "Requested bar or phrase boundary does not align the observed beat phases".into(),
        );
    }
    Ok(Some(at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scalar(bpm: f64) -> Preparation {
        Preparation {
            bpm: Some(bpm),
            beat_offset: Some(0.),
            manual_override: true,
            ..Default::default()
        }
    }
    fn variable(beats: &[f64], downbeats: &[f64]) -> Preparation {
        let mut p = scalar(120.);
        p.source_sha256 = Some("a".repeat(64));
        p.extensions.insert(
            crate::beat_timeline::FIELD.into(),
            json!({
                "version":1,"reviewed":true,"source_sha256":"a".repeat(64),
                "grid":{"duration":20.,"beats":beats,"downbeats":downbeats}
            }),
        );
        p
    }
    fn close(actual: Option<f64>, expected: f64) {
        assert!((actual.unwrap() - expected).abs() < 1e-9);
    }
    #[test]
    fn drift_uses_the_selected_event_interval_instead_of_nominal_bpm() {
        let out = variable(&[0., 0.5, 1.1, 1.8, 2.6, 3.5], &[]);
        let incoming = variable(&[0., 0.6, 1.2, 1.8, 2.4], &[]);
        let before = serde_json::to_value((&out, &incoming)).unwrap();
        close(
            aligned_before(&out, &incoming, 0.3, 1.3, Timing::Beat, [1., 1.]).unwrap(),
            0.8,
        );
        assert_eq!(serde_json::to_value((&out, &incoming)).unwrap(), before);
    }
    #[test]
    fn either_side_can_be_a_reliable_scalar_partner() {
        let variable = variable(&[0., 0.5, 1.1, 1.8, 2.6, 3.5], &[]);
        let constant = scalar(100.);
        close(
            aligned_before(&variable, &constant, 0.3, 1.3, Timing::Beat, [1., 1.]).unwrap(),
            0.8,
        );
        close(
            aligned_before(&constant, &variable, 0.8, 1.5, Timing::Beat, [1., 1.]).unwrap(),
            1.5,
        );
        let mut unknown = constant;
        unknown.manual_override = false;
        assert!(
            aligned_before(&variable, &unknown, 0.3, 1.3, Timing::Beat, [1., 1.])
                .unwrap_err()
                .contains("Scalar partner")
        );
    }
    #[test]
    fn local_playback_rates_must_match_without_inventing_a_half_time_grid() {
        let out = variable(&[0., 0.5, 1., 1.5, 2., 2.5], &[]);
        let incoming = variable(&[0., 0.6, 1.2, 1.8, 2.4], &[]);
        close(
            aligned_before(&out, &incoming, 0.3, 1.9, Timing::Beat, [1., 1.2]).unwrap(),
            1.75,
        );
        assert!(
            aligned_before(&out, &incoming, 0.3, 1.9, Timing::Beat, [1., 1.])
                .unwrap_err()
                .contains("Local beat intervals")
        );
    }
    #[test]
    fn unobserved_intro_tail_and_incomplete_last_interval_are_errors() {
        let p = variable(&[0.2, 0.7, 1.2, 1.7, 2.2], &[]);
        for (entry, desired) in [(0., 1.4), (0.2, 3.), (0.2, 2.2)] {
            assert!(aligned_before(&p, &p, entry, desired, Timing::Beat, [1., 1.]).is_err());
        }
    }
    #[test]
    fn invalid_reviewed_identity_or_version_never_becomes_scalar_timing() {
        let p = variable(&[0., 0.5, 1., 1.5, 2.], &[]);
        for field in ["identity", "version"] {
            let mut bad = p.clone();
            if field == "identity" {
                bad.source_sha256 = Some("b".repeat(64));
            } else {
                bad.extensions.get_mut(crate::beat_timeline::FIELD).unwrap()["version"] = json!(2);
            }
            assert!(aligned_before(&bad, &p, 0., 1.5, Timing::Beat, [1., 1.]).is_err());
        }
    }
    #[test]
    fn bar_landings_keep_supplied_three_and_five_beat_intervals() {
        let p = variable(
            &[0., 0.5, 1., 1.5, 2., 2.5, 3., 3.5, 4., 4.5, 5.],
            &[0., 1.5, 4., 5.],
        );
        close(
            aligned_before(&p, &p, 1.5, 4.2, Timing::Bar, [1., 1.]).unwrap(),
            4.,
        );
        assert!(
            aligned_before(&p, &p, 0.5, 3., Timing::Bar, [1., 1.])
                .unwrap_err()
                .contains("beat phases")
        );
    }
    #[test]
    fn counted_phrases_require_the_explicit_anchors_on_actual_events() {
        let beats = [0., 0.5, 1.05, 1.65, 2.2, 2.8, 3.4, 4., 4.6, 5.2, 5.8];
        let mut out = variable(&beats, &[]);
        let mut incoming = scalar(100.);
        assert!(aligned_before(&out, &incoming, 4.8, 5., Timing::Phrase8, [1., 1.]).is_err());
        for p in [&mut out, &mut incoming] {
            p.extensions.insert("mix_phrase_anchor".into(), json!(0.));
        }
        close(
            aligned_before(&out, &incoming, 4.8, 5., Timing::Phrase8, [1., 1.]).unwrap(),
            4.6,
        );
    }
    #[test]
    fn legacy_boundary_choices_and_one_millisecond_tolerance_are_preserved() {
        let mut p = scalar(120.);
        p.beat_offset = Some(0.2);
        p.extensions.insert("mix_bar_anchor".into(), json!(0.2));
        p.extensions.insert("mix_phrase_anchor".into(), json!(0.2));
        for (timing, expected) in [
            (Timing::Beat, 3.45),
            (Timing::Bar, 2.45),
            (Timing::Phrase8, 0.45),
        ] {
            close(
                aligned_before(&p, &p, 0.45, 3.5, timing, [1., 1.]).unwrap(),
                expected,
            );
        }
        close(
            aligned_before(&p, &p, 0.45, 3.4497, Timing::Beat, [1., 1.]).unwrap(),
            3.45,
        );
        assert_eq!(
            aligned_before(&p, &p, 0.45, 3.5, Timing::Immediate, [1., 1.]).unwrap(),
            None
        );
        assert!(aligned_before(&p, &p, 0., f64::NAN, Timing::Beat, [1., 1.]).is_err());
    }
}
