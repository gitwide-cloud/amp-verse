//! Device-local performance choices, independent of protected playlist/cue metadata.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Style {
    #[default]
    Variety,
    Fade,
    Scratch,
    Stutter,
    Brake,
    Filter,
    BassSwap,
    Beatmatch,
    LoopBuild,
    StemSwap,
    Mashup,
}
impl Style {
    pub fn label(self) -> &'static str {
        match self {
            Self::Variety => "Variety",
            Self::Fade => "Clean fade",
            Self::Scratch => "Scratch",
            Self::Stutter => "Stutter",
            Self::Brake => "Tape brake",
            Self::Filter => "Filter sweep",
            Self::BassSwap => "Bass swap",
            Self::Beatmatch => "Beatmatch",
            Self::LoopBuild => "Loop buildup",
            Self::StemSwap => "Stem handoff",
            Self::Mashup => "Vocal / instrumental mashup",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attempt {
    pub style: Style,
    pub reason: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Decision {
    pub chosen: Option<Style>,
    pub skipped: Vec<Attempt>,
    pub reason: String,
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub tempo_recovery: bool,
    pub pace: amp_core::dj_phrasing::Pace,
    pub timing: crate::mix_schedule::Timing,
    pub style: Style,
    pub every: u32,
    pub techniques: [bool; 6],
    pub loop_build: bool,
    pub stem_swap: bool,
    pub mashup: bool,
    pub mashup_beats: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            tempo_recovery: false,
            pace: Default::default(),
            timing: Default::default(),
            style: Style::Variety,
            every: 4,
            techniques: [true; 6],
            loop_build: false,
            stem_swap: false,
            mashup: false,
            mashup_beats: 16,
        }
    }
}
impl Settings {
    /// Keep saved custom effects intact when switching mixing styles.
    pub fn for_mix(mut self, mode: amp_core::show::Style) -> Self {
        use amp_core::show::Style as Mix;
        self.style = match mode {
            Mix::Basic => Style::Fade,
            Mix::Mashup => Style::Mashup,
            Mix::Festival => Style::BassSwap,
            _ => return self,
        };
        self.enabled = true;
        self.every = 1;
        self.techniques = [false; 6];
        self.techniques[4] = mode == Mix::Festival;
        self.loop_build = false;
        self.stem_swap = false;
        self.mashup = mode == Mix::Mashup;
        self
    }

    pub fn pick_for_pair(
        self,
        completed: u32,
        outgoing: &amp_core::Preparation,
        incoming: &amp_core::Preparation,
    ) -> Option<Style> {
        self.decide_for_pair(completed, outgoing, incoming, |_| Ok(()))
            .chosen
    }
    /// Try only enabled techniques on the requested Nth handoff. Every rejection
    /// is observable; timing uncertainty must never become a fabricated grid.
    pub fn decide_for_pair(
        self,
        completed: u32,
        outgoing: &amp_core::Preparation,
        incoming: &amp_core::Preparation,
        permit: impl Fn(Style) -> Result<(), String>,
    ) -> Decision {
        let Some(preferred) = self.pick(completed) else {
            let reason = if !self.enabled {
                "Effects disabled".into()
            } else if self.style == Style::Fade {
                "Clean fade selected".into()
            } else if !(1..=12).contains(&self.every) {
                "Effect spacing is invalid".into()
            } else if !completed.wrapping_add(1).is_multiple_of(self.every) {
                format!(
                    "Effect spacing: mix {} is not every {} mixes",
                    completed.wrapping_add(1),
                    self.every
                )
            } else {
                "No selected technique is enabled".into()
            };
            return Decision {
                reason,
                ..Default::default()
            };
        };
        let mut options = self.enabled_styles();
        if let Some(index) = options.iter().position(|s| *s == preferred) {
            options.rotate_left(index);
        }
        let mut decision = Decision::default();
        for chosen in options {
            let timed = |p: &amp_core::Preparation| {
                amp_core::mix_schedule::timing_reliable(p)
                    && p.bpm
                        .is_some_and(|b| b.is_finite() && (40. ..=240.).contains(&b))
                    && p.beat_offset.is_some_and(|b| b.is_finite() && b >= 0.)
                    && (p.manual_override
                        || p.analysis
                            .as_ref()
                            .is_none_or(|a| a.reviewed || a.tempo_confidence >= 0.5))
            };
            let beat_synced = matches!(
                chosen,
                Style::Scratch
                    | Style::Stutter
                    | Style::LoopBuild
                    | Style::Beatmatch
                    | Style::BassSwap
                    | Style::StemSwap
                    | Style::Mashup
            );
            let variable = [outgoing, incoming]
                .iter()
                .any(|p| amp_core::beat_timeline::present(p));
            let reason = if beat_synced && variable {
                Err(
                    "This beat-synced effect does not yet support reviewed variable event grids"
                        .into(),
                )
            } else if beat_synced && !timed(outgoing) {
                Err("Outgoing grid is not reliable".into())
            } else if beat_synced && !timed(incoming) {
                Err("Incoming grid is not reliable".into())
            } else {
                permit(chosen)
            };
            match reason {
                Ok(()) => {
                    decision.chosen = Some(chosen);
                    decision.reason = format!("{} selected", chosen.label());
                    return decision;
                }
                Err(reason) => decision.skipped.push(Attempt {
                    style: chosen,
                    reason,
                }),
            }
        }
        decision.reason = "No enabled technique can run safely; clean fade selected".into();
        decision
    }
    pub fn pick(self, completed: u32) -> Option<Style> {
        if !self.enabled
            || !(1..=12).contains(&self.every)
            || !completed.wrapping_add(1).is_multiple_of(self.every)
        {
            return None;
        }
        let enabled = self.enabled_styles();
        match self.style {
            Style::Fade => None,
            Style::Variety if !enabled.is_empty() => {
                Some(enabled[(completed / self.every) as usize % enabled.len()])
            }
            Style::Variety => None,
            style => enabled.contains(&style).then_some(style),
        }
    }
    fn enabled_styles(self) -> Vec<Style> {
        let all = [
            Style::Scratch,
            Style::Stutter,
            Style::Brake,
            Style::Filter,
            Style::BassSwap,
            Style::Beatmatch,
        ];
        let mut enabled: Vec<_> = all
            .into_iter()
            .zip(self.techniques)
            .filter_map(|(s, yes)| yes.then_some(s))
            .collect();
        if self.loop_build {
            enabled.push(Style::LoopBuild);
        }
        if self.stem_swap {
            enabled.push(Style::StemSwap);
        }
        if self.mashup {
            enabled.push(Style::Mashup);
        }
        enabled
    }
}
pub fn load() -> Settings {
    if cfg!(test) {
        return Settings::default();
    }
    crate::theme::settings_path()
        .and_then(|p| std::fs::read(p.with_file_name("auto-transitions.json")).ok())
        .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
        .filter(|s| (1..=12).contains(&s.every) && [8, 16, 32].contains(&s.mashup_beats))
        .unwrap_or_default()
}
pub fn save(settings: Settings) -> Result<(), String> {
    if ![8, 16, 32].contains(&settings.mashup_beats) {
        return Err("Mashup length must be 8, 16 or 32 beats".into());
    }
    if !(1..=12).contains(&settings.every) {
        return Err("Effect frequency must be 1–12 mixes".into());
    }
    let path = crate::theme::settings_path()
        .ok_or("Settings folder unavailable")?
        .with_file_name("auto-transitions.json");
    amp_core::coordination::directory(path.parent().ok_or("Settings folder unavailable")?)?;
    amp_core::coordination::atomic_write(&path, &settings)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn variable_events_reject_periodic_tricks_with_a_reason_but_keep_time_effects() {
        let mut p = amp_core::Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.),
            manual_override: true,
            ..Default::default()
        };
        p.extensions.insert(
            amp_core::beat_timeline::FIELD.into(),
            serde_json::json!({"reviewed":true}),
        );
        let settings = Settings {
            every: 1,
            style: Style::Scratch,
            techniques: [true, false, true, false, false, false],
            ..Default::default()
        };
        let decision = settings.decide_for_pair(0, &p, &p, |_| Ok(()));
        assert_eq!(decision.chosen, Some(Style::Brake));
        assert!(
            decision
                .skipped
                .iter()
                .any(|attempt| attempt.style == Style::Scratch
                    && attempt.reason.contains("variable event grids"))
        );
    }
    #[test]
    fn every_mix_uses_an_enabled_technique_and_unknown_grids_use_time_effects() {
        let settings = Settings {
            every: 1,
            ..Default::default()
        };
        let reviewed = amp_core::Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.),
            manual_override: true,
            ..Default::default()
        };
        let unknown = amp_core::Preparation::default();
        for completed in 0..10 {
            assert!(
                settings
                    .decide_for_pair(completed, &reviewed, &reviewed, |_| Ok(()))
                    .chosen
                    .is_some()
            );
            let decision = settings.decide_for_pair(completed, &unknown, &unknown, |_| Ok(()));
            assert!(matches!(
                decision.chosen,
                Some(Style::Brake | Style::Filter)
            ));
            assert!(
                decision
                    .skipped
                    .iter()
                    .all(|attempt| attempt.reason.contains("grid"))
            );
        }
    }
    #[test]
    fn unavailable_scratch_tries_only_enabled_alternatives_and_keeps_spacing() {
        let mut settings = Settings {
            every: 3,
            techniques: [true, false, false, true, false, false],
            ..Default::default()
        };
        let reviewed = amp_core::Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.),
            manual_override: true,
            ..Default::default()
        };
        let permit = |style| {
            if style == Style::Scratch {
                Err("Drum stems are not ready".into())
            } else {
                Ok(())
            }
        };
        for completed in 0..10 {
            let decision = settings.decide_for_pair(completed, &reviewed, &reviewed, permit);
            assert_eq!(decision.chosen.is_some(), (completed + 1) % 3 == 0);
            if decision.chosen.is_some() {
                assert_eq!(decision.chosen, Some(Style::Filter));
            }
        }
        settings.techniques[3] = false;
        let decision = settings.decide_for_pair(2, &reviewed, &reviewed, permit);
        assert!(decision.chosen.is_none());
        assert_eq!(decision.skipped.len(), 1);
        assert_eq!(decision.skipped[0].style, Style::Scratch);
        assert_eq!(decision.skipped[0].reason, "Drum stems are not ready");
    }
    #[test]
    fn both_handoff_grids_are_checked_before_trying_the_enabled_filter() {
        let reviewed = amp_core::Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.),
            manual_override: true,
            ..Default::default()
        };
        let unknown = amp_core::Preparation::default();
        for style in [Style::BassSwap, Style::StemSwap] {
            let settings = Settings {
                every: 1,
                style,
                techniques: [false, false, false, true, style == Style::BassSwap, false],
                stem_swap: style == Style::StemSwap,
                ..Default::default()
            };
            let decision = settings.decide_for_pair(0, &reviewed, &unknown, |_| Ok(()));
            assert_eq!(decision.chosen, Some(Style::Filter));
            assert_eq!(decision.skipped[0].style, style);
            assert_eq!(decision.skipped[0].reason, "Incoming grid is not reliable");
        }
    }
    #[test]
    fn rhythmic_effects_require_both_grids_without_changing_preferences() {
        let mut settings = Settings {
            style: Style::Stutter,
            every: 2,
            techniques: [false, true, false, false, false, false],
            ..Default::default()
        };
        let unknown = amp_core::Preparation::default();
        let mut prepared = amp_core::Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.),
            analysis: Some(amp_core::preparation::AnalysisInfo {
                engine: "test".into(),
                duration: 120.,
                tempo_confidence: 0.9,
                key_confidence: 0.8,
                reviewed: false,
            }),
            ..Default::default()
        };
        assert_eq!(settings.pick_for_pair(1, &unknown, &prepared), None);
        assert_eq!(settings.pick_for_pair(1, &prepared, &unknown), None);
        assert_eq!(
            settings.pick_for_pair(1, &prepared, &prepared),
            Some(Style::Stutter)
        );
        prepared.analysis = Some(amp_core::preparation::AnalysisInfo {
            engine: "test".into(),
            duration: 120.,
            tempo_confidence: 0.2,
            key_confidence: 0.8,
            reviewed: false,
        });
        assert_eq!(settings.pick_for_pair(1, &prepared, &prepared), None);
        prepared.analysis.as_mut().unwrap().reviewed = true;
        assert_eq!(
            settings.pick_for_pair(1, &prepared, &prepared),
            Some(Style::Stutter)
        );
        prepared.analysis.as_mut().unwrap().reviewed = false;
        prepared.manual_override = true;
        assert_eq!(
            settings.pick_for_pair(1, &prepared, &prepared),
            Some(Style::Stutter)
        );
        prepared.bpm = Some(f64::NAN);
        assert_eq!(settings.pick_for_pair(1, &prepared, &prepared), None);
        assert_eq!(settings.pick(1), Some(Style::Stutter));
        settings.style = Style::Filter;
        settings.techniques[3] = true;
        assert_eq!(
            settings.pick_for_pair(1, &unknown, &unknown),
            Some(Style::Filter)
        );
        settings.enabled = false;
        assert_eq!(settings.pick_for_pair(1, &unknown, &unknown), None);
    }
    #[test]
    fn pace_is_remembered_and_older_settings_default_to_balanced() {
        let settings = Settings {
            pace: amp_core::dj_phrasing::Pace::Quick,
            ..Default::default()
        };
        let bytes = serde_json::to_vec(&settings).unwrap();
        assert_eq!(
            serde_json::from_slice::<Settings>(&bytes).unwrap().pace,
            amp_core::dj_phrasing::Pace::Quick
        );
        let mut value = serde_json::to_value(settings).unwrap();
        value.as_object_mut().unwrap().remove("pace");
        assert_eq!(
            serde_json::from_value::<Settings>(value).unwrap().pace,
            amp_core::dj_phrasing::Pace::Balanced
        );
    }
    #[test]
    fn mashups_are_opt_in_and_use_saved_frequency_and_hold() {
        let s = Settings {
            style: Style::Mashup,
            mashup: true,
            every: 2,
            mashup_beats: 8,
            ..Default::default()
        };
        assert_eq!(s.pick(0), None);
        assert_eq!(s.pick(1), Some(Style::Mashup));
        let restored: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(restored.mashup_beats, 8);
        assert_eq!(restored.pick(1), Some(Style::Mashup));
        assert_eq!(Settings { mashup: false, ..s }.pick(1), None);
    }
    #[test]
    fn new_techniques_are_opt_in_and_old_settings_remain_readable() {
        let old: Settings = serde_json::from_str(r#"{"enabled":true,"every":2,"style":"Variety","techniques":[false,false,false,false,false,false]}"#).unwrap();
        assert!(!old.loop_build && !old.stem_swap);
        assert_eq!(old.pick(1), None);
        let updated = Settings {
            loop_build: true,
            stem_swap: true,
            ..old
        };
        assert_eq!(updated.pick(1), Some(Style::LoopBuild));
        assert_eq!(updated.pick(3), Some(Style::StemSwap));
        assert_eq!(
            serde_json::from_str::<Settings>(&serde_json::to_string(&updated).unwrap()).unwrap(),
            updated
        );
    }
    #[test]
    fn every_mix_rotates_enabled_effects_and_rejects_invalid_intervals() {
        let settings = Settings {
            every: 1,
            techniques: [false, false, true, true, false, false],
            ..Default::default()
        };
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        for completed in 0..8 {
            assert_eq!(
                restored.pick(completed),
                Some(if completed % 2 == 0 {
                    Style::Brake
                } else {
                    Style::Filter
                })
            );
        }
        assert_eq!(
            Settings {
                every: 0,
                ..settings
            }
            .pick(0),
            None
        );
        assert_eq!(
            Settings {
                every: 13,
                ..settings
            }
            .pick(0),
            None
        );
        assert_eq!(
            Settings {
                enabled: false,
                ..settings
            }
            .pick(0),
            None
        );
        assert_eq!(
            Settings {
                techniques: [false; 6],
                ..settings
            }
            .pick(0),
            None
        );
    }
    #[test]
    fn variety_is_occasional_and_rotates_without_changing_fade_duration() {
        let s = Settings::default();
        assert!((0..3).all(|i| s.pick(i).is_none()));
        assert_eq!(s.pick(3), Some(Style::Scratch));
        assert_eq!(s.pick(7), Some(Style::Stutter));
        assert_eq!(s.pick(11), Some(Style::Brake));
        assert_eq!(s.pick(15), Some(Style::Filter));
        assert_eq!(s.pick(19), Some(Style::BassSwap));
        assert_eq!(s.pick(23), Some(Style::Beatmatch));
        assert_eq!(
            Settings {
                techniques: [false; 6],
                ..s
            }
            .pick(3),
            None
        );
        assert!(
            Settings {
                enabled: false,
                ..s
            }
            .pick(3)
            .is_none()
        );
        assert!(
            Settings {
                style: Style::Fade,
                ..s
            }
            .pick(3)
            .is_none()
        );
        assert_eq!(
            Settings {
                style: Style::Stutter,
                every: 2,
                ..s
            }
            .pick(1),
            Some(Style::Stutter)
        );
    }
}

#[cfg(test)]
mod mix_choice_tests {
    use super::*;
    use amp_core::show::Style as Mix;
    #[test]
    fn dedicated_modes_do_not_rotate_in_unrelated_tricks() {
        let settings = Settings::default();
        for n in 0..16 {
            assert_eq!(settings.for_mix(Mix::Basic).pick(n), None);
            assert_eq!(settings.for_mix(Mix::Mashup).pick(n), Some(Style::Mashup));
            assert_eq!(
                settings.for_mix(Mix::Festival).pick(n),
                Some(Style::BassSwap)
            );
            assert_eq!(settings.for_mix(Mix::Chill).pick(n), settings.pick(n));
        }
    }
}
