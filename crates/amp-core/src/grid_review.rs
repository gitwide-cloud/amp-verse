//! Manual constant-grid corrections. Only grid fields are copied on approval.
use crate::Preparation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    None,
    Estimated,
    Reliable,
    Reviewed,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Estimated => "Estimated",
            Self::Reliable => "Reliable",
            Self::Reviewed => "Reviewed",
        }
    }
    pub fn needs_review(self) -> bool {
        matches!(self, Self::None | Self::Estimated)
    }
}
pub fn status(p: &Preparation) -> Status {
    if !valid(p) {
        return Status::None;
    }
    if p.extensions.get("grid_reviewed").and_then(|v| v.as_bool()) == Some(true)
        || (!p.extensions.contains_key("grid_reviewed")
            && (p.manual_override || p.analysis.as_ref().is_some_and(|a| a.reviewed)))
    {
        Status::Reviewed
    } else if crate::mix_schedule::timing_reliable(p) {
        Status::Reliable
    } else {
        Status::Estimated
    }
}
pub fn valid(p: &Preparation) -> bool {
    p.bpm
        .is_some_and(|v| v.is_finite() && (40. ..=300.).contains(&v))
        && p.beat_offset.is_some_and(|v| v.is_finite() && v >= 0.)
}
/// Establish bar numbering independently of the normalized beat phase.
pub fn set_bar_one(p: &mut Preparation, seconds: f64) -> Result<(), String> {
    let bpm = p
        .bpm
        .filter(|v| v.is_finite() && (40. ..=300.).contains(v))
        .ok_or("Set a tempo between 40 and 300 BPM first")?;
    if !seconds.is_finite() || seconds < 0. {
        return Err("Choose a position in the song".into());
    }
    p.beat_offset = Some(seconds.rem_euclid(60. / bpm));
    p.extensions
        .insert("mix_bar_anchor".into(), serde_json::json!(seconds));
    changed(p);
    Ok(())
}
pub fn changed(p: &mut Preparation) {
    p.extensions
        .insert("grid_reviewed".into(), serde_json::json!(false));
}
pub fn nudge(p: &mut Preparation, delta: f64) -> Result<(), String> {
    if !valid(p) || !delta.is_finite() {
        return Err("Set a tempo and beat position first".into());
    }
    let period = 60. / p.bpm.unwrap_or(120.);
    p.beat_offset = p.beat_offset.map(|v| (v + delta).rem_euclid(period));
    for key in ["mix_bar_anchor", "mix_phrase_anchor"] {
        if let Some(v) = p.extensions.get(key).and_then(|v| v.as_f64()) {
            let shifted = v + delta;
            // Keep a nonnegative anchor on the same 4/4 bar phase. Clamping it
            // to zero would disagree with the wrapped beat phase after a nudge.
            let anchor = if shifted < 0. {
                shifted.rem_euclid(4. * period)
            } else {
                shifted
            };
            p.extensions.insert(key.into(), serde_json::json!(anchor));
        }
    }
    changed(p);
    Ok(())
}
pub fn tempo(p: &mut Preparation, bpm: f64) -> Result<(), String> {
    if !bpm.is_finite() || !(40. ..=300.).contains(&bpm) {
        return Err("Tempo must be between 40 and 300 BPM".into());
    }
    let anchor = p
        .extensions
        .get("mix_bar_anchor")
        .and_then(|v| v.as_f64())
        .or(p.beat_offset)
        .unwrap_or(0.);
    p.bpm = Some(bpm);
    p.beat_offset = Some(anchor.rem_euclid(60. / bpm));
    changed(p);
    Ok(())
}
/// Approval does not copy analysis proposals, cues, regions, tags, or energy.
pub fn approve(original: &Preparation, grid: &Preparation) -> Result<Preparation, String> {
    if !valid(grid) {
        return Err("Set a valid tempo and beat position before marking the grid reviewed".into());
    }
    let mut p = original.clone();
    p.bpm = grid.bpm;
    p.beat_offset = grid.beat_offset;
    for key in ["mix_bar_anchor", "mix_phrase_anchor"] {
        if let Some(v) = grid.extensions.get(key) {
            p.extensions.insert(key.into(), v.clone());
        } else {
            p.extensions.remove(key);
        }
    }
    p.extensions
        .insert("grid_reviewed".into(), serde_json::json!(true));
    p.manual_override = true;
    p.schema_version = Some(1);
    if let Some(a) = &mut p.analysis {
        a.reviewed = true;
    }
    crate::preparation::validate(&p)?;
    Ok(p)
}
/// Sample-clock click: no UI timer, allocation, or separate playback clock.
pub fn click(seconds: f64, bpm: f64, anchor: f64) -> f32 {
    if ![seconds, bpm, anchor].iter().all(|v| v.is_finite()) || !(40. ..=300.).contains(&bpm) {
        return 0.;
    }
    let period = 60. / bpm;
    let elapsed = (seconds - anchor).rem_euclid(period);
    if elapsed >= 0.02 {
        return 0.;
    }
    let beat = ((seconds - anchor) / period).floor() as i64;
    click_tone(elapsed, beat.rem_euclid(4) == 0)
}
/// Shared sample-clock pulse for constant grids and optional suggestion audition.
pub(crate) fn click_tone(elapsed: f64, downbeat: bool) -> f32 {
    if !elapsed.is_finite() || !(0. ..0.02).contains(&elapsed) {
        return 0.;
    }
    let frequency = if downbeat { 1800. } else { 1200. };
    ((elapsed * frequency * std::f64::consts::TAU).sin() * (1. - elapsed / 0.02) * 0.18) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn correction_and_approval_preserve_other_preparation() {
        let mut original = Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.1),
            cue_in: 12.,
            cue_out: Some(180.),
            ..Default::default()
        };
        original.extensions.insert(
            "regions".into(),
            serde_json::json!([{"start": 20, "end":30}]),
        );
        original
            .extensions
            .insert("energy".into(), serde_json::json!(0.7));
        let mut grid = original.clone();
        set_bar_one(&mut grid, 8.25).unwrap();
        nudge(&mut grid, -0.01).unwrap();
        tempo(&mut grid, 240.).unwrap();
        grid.cue_in = 99.; // an unrelated draft must never be approved accidentally
        let p = approve(&original, &grid).unwrap();
        assert_eq!(p.cue_in, 12.);
        assert_eq!(p.cue_out, original.cue_out);
        assert_eq!(p.extensions["regions"], original.extensions["regions"]);
        assert_eq!(p.extensions["energy"], original.extensions["energy"]);
        assert!((p.extensions["mix_bar_anchor"].as_f64().unwrap() - 8.24).abs() < 1e-9);
        assert_eq!(status(&p), Status::Reviewed);
        nudge(&mut grid, 0.001).unwrap();
        assert_eq!(status(&grid), Status::Estimated);
    }
    #[test]
    fn invalid_grid_cannot_be_approved() {
        for bpm in [f64::NAN, 0., 301.] {
            let p = Preparation {
                bpm: Some(bpm),
                beat_offset: Some(0.),
                ..Default::default()
            };
            assert!(approve(&Preparation::default(), &p).is_err());
        }
    }
    #[test]
    fn negative_nudge_at_start_keeps_bar_and_beat_phase_aligned() {
        let mut p = Preparation {
            bpm: Some(120.),
            ..Default::default()
        };
        set_bar_one(&mut p, 0.).unwrap();
        nudge(&mut p, -0.001).unwrap();
        let anchor = p.extensions["mix_bar_anchor"].as_f64().unwrap();
        assert!((anchor - 1.999).abs() < 1e-9);
        assert!((anchor.rem_euclid(0.5) - p.beat_offset.unwrap()).abs() < 1e-9);
        assert!(click(anchor + 0.0001, 120., anchor).abs() > 0.1);
    }
    #[test]
    fn click_uses_source_grid_and_bar_accent() {
        assert_eq!(click(0.1, 120., 0.), 0.);
        assert!(click(0.0001, 120., 0.).abs() > 0.1);
        assert_eq!(click(0.5001, 120., 0.), click(2.5001, 120., 0.));
        assert_eq!(click(0., f64::NAN, 0.), 0.);
    }
}
