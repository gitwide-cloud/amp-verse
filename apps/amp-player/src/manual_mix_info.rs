//! Read-only performance information from loaded preparation and source clocks.
use amp_core::Preparation;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyFit {
    Unknown,
    Compatible,
    Lift,
    Clash,
}
pub fn key_fit(out: i32, incoming: i32) -> KeyFit {
    if !(1..=24).contains(&out) || !(1..=24).contains(&incoming) {
        return KeyFit::Unknown;
    }
    let delta = ((incoming - 1) % 12 - (out - 1) % 12).rem_euclid(12);
    let same_mode = (out - 1) / 12 == (incoming - 1) / 12;
    if delta == 0 || same_mode && (delta == 1 || delta == 11) {
        KeyFit::Compatible
    } else if same_mode && (delta == 2 || delta == 7) {
        KeyFit::Lift
    } else {
        KeyFit::Clash
    }
}
pub fn tempo_delta(own: f64, other: f64) -> Option<(f64, f64)> {
    [own, other]
        .iter()
        .all(|v| v.is_finite() && *v > 0.)
        .then(|| (own - other, (own / other - 1.) * 100.))
}
pub fn remaining(duration: f64, position: f64) -> Option<String> {
    if !duration.is_finite() || !position.is_finite() || duration < 0. || position < 0. {
        return None;
    }
    let seconds = (duration - position).max(0.).ceil() as u64;
    Some(format!("−{}:{:02}", seconds / 60, seconds % 60))
}
#[derive(Debug, PartialEq)]
pub struct BeatInfo {
    pub phase: f64,
    pub beat_in_bar: Option<u8>,
    pub phrase_beats: Option<u64>,
}
pub fn beat_info(p: &Preparation, position: f64) -> Option<BeatInfo> {
    // An explicit event record is never permission to reconstruct a periodic grid.
    if amp_core::beat_timeline::present(p)
        || p.extensions
            .get("sync_source_changed")
            .and_then(|v| v.as_bool())
            == Some(true)
    {
        return None;
    }
    let bpm = p
        .bpm
        .filter(|v| v.is_finite() && (40. ..=300.).contains(v))?;
    let anchor = p.beat_offset.filter(|v| v.is_finite() && *v >= 0.)?;
    if !position.is_finite() || position < anchor {
        return None;
    }
    let beat = 60. / bpm;
    let counted = |key: &str| {
        p.extensions
            .get(key)
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v >= 0. && position >= *v)
            .map(|v| ((position - v) / beat).floor() as u64)
    };
    Some(BeatInfo {
        phase: ((position - anchor) / beat).rem_euclid(1.),
        beat_in_bar: counted("mix_bar_anchor").map(|beats| (beats % 4) as u8 + 1),
        phrase_beats: counted("mix_phrase_anchor"),
    })
}
pub fn phase_error_ms(own: f64, other: f64, effective_bpm: f64) -> Option<f64> {
    if ![own, other, effective_bpm].iter().all(|v| v.is_finite())
        || !(0. ..1.).contains(&own)
        || !(0. ..1.).contains(&other)
        || effective_bpm <= 0.
    {
        return None;
    }
    Some(((own - other + 0.5).rem_euclid(1.) - 0.5) * 60_000. / effective_bpm)
}
/// Inspect only section metadata; never parse the full waveform/energy curve per frame.
pub fn section_energy(p: &Preparation, position: f64) -> Option<(f64, Option<f64>)> {
    if !position.is_finite() || position < 0. {
        return None;
    }
    let profile = p.extensions.get("energy_profile")?;
    if profile.get("version")?.as_u64()? != 2 {
        return None;
    }
    let sections = profile.get("sections")?.as_array()?;
    if sections.len() > 4096 {
        return None;
    }
    let valid = |section: &serde_json::Value| -> Option<(f64, f64, f64)> {
        let (start, end, energy) = (
            section.get("start")?.as_f64()?,
            section.get("end")?.as_f64()?,
            section.get("energy")?.as_f64()?,
        );
        (start.is_finite()
            && end.is_finite()
            && energy.is_finite()
            && start >= 0.
            && end > start
            && (0. ..=1.).contains(&energy))
        .then_some((start, end, energy))
    };
    for (index, section) in sections.iter().enumerate() {
        let (start, end, energy) = valid(section)?;
        if position >= start && position < end {
            let next = sections
                .get(index + 1)
                .and_then(valid)
                .map(|(_, _, energy)| 1. + energy * 9.);
            return Some((1. + energy * 9., next));
        }
    }
    None
}

impl crate::Player {
    fn steady_mix_clock(&self, deck: usize) -> bool {
        !self.audio.as_ref().is_some_and(|audio| {
            audio.controls.scratching[deck].load(std::sync::atomic::Ordering::Acquire)
                || audio.fading()
                    && self.pair().contains(&deck)
                    && self.run.trick_decision.chosen
                        == Some(crate::transition_styles::Style::Scratch)
        })
    }

    fn displayed_key(&self, deck: usize) -> i32 {
        if !self.steady_mix_clock(deck) {
            return 0;
        }
        let key = self
            .deck_harmonic_key(deck)
            .ok()
            .flatten()
            .as_deref()
            .map_or(0, amp_core::transition_plan::key_code);
        let locked = self.audio.as_ref().is_some_and(|audio| {
            audio.controls.key_lock[deck].load(std::sync::atomic::Ordering::Relaxed)
                && audio.controls.key_lock_available[deck]
                    .load(std::sync::atomic::Ordering::Relaxed)
        });
        amp_core::transition_plan::sounding_key(key, self.deck_rate(deck), locked)
    }
    pub(super) fn manual_mix_phase_strip(&self, ui: &mut eframe::egui::Ui) {
        use eframe::egui;
        let [a, b] = self.pair();
        let measurement = self.audio.as_ref().and_then(|audio| {
            if !self.steady_mix_clock(a) || !self.steady_mix_clock(b) {
                return None;
            }
            let (a_track, b_track) = self.loaded_track(a).zip(self.loaded_track(b))?;
            if !amp_core::mix_schedule::timing_reliable(&a_track.preparation)
                || !amp_core::mix_schedule::timing_reliable(&b_track.preparation)
            {
                return None;
            }
            let ap = beat_info(&a_track.preparation, audio.source_position(a))?;
            let bp = beat_info(&b_track.preparation, audio.source_position(b))?;
            let bpm = a_track.preparation.bpm? * self.deck_rate(a);
            Some((phase_error_ms(bp.phase, ap.phase, bpm)?, 60_000. / bpm))
        });
        let text = measurement.map_or_else(
            || "Beat alignment · reliable grids needed".into(),
            |(ms, _)| {
                format!(
                    "Beat alignment · {} {ms:+.0} ms to {}",
                    crate::deck_rack::NAMES[b],
                    crate::deck_rack::NAMES[a]
                )
            },
        );
        let height = if ui.clip_rect().height() < 560. {
            20.
        } else {
            26.
        };
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::hover(),
        );
        let painter = ui.painter_at(rect);
        painter.text(
            rect.center_top(),
            egui::Align2::CENTER_TOP,
            &text,
            egui::FontId::proportional(11.),
            ui.visuals().text_color(),
        );
        let y = rect.bottom() - 4.;
        let half = (rect.width() * 0.5 - 8.).max(1.);
        painter.line_segment(
            [
                egui::pos2(rect.center().x - half, y),
                egui::pos2(rect.center().x + half, y),
            ],
            egui::Stroke::new(1., ui.visuals().weak_text_color()),
        );
        painter.line_segment(
            [
                egui::pos2(rect.center().x, y - 3.),
                egui::pos2(rect.center().x, y + 3.),
            ],
            egui::Stroke::new(2., crate::skin::ORANGE),
        );
        if let Some((ms, beat_ms)) = measurement {
            let x = rect.center().x + half * (ms / (beat_ms * 0.5)).clamp(-1., 1.) as f32;
            painter.circle_filled(egui::pos2(x, y), 3., crate::skin::CYAN);
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
        response.on_hover_text("Center = beats aligned. Positive means the B-side beat is ahead; negative means behind. This compares beats, not musical phrases. Unknown during scratching or without reliable grids.");
    }
    pub(super) fn manual_mix_key_tempo(&self, ui: &mut eframe::egui::Ui, deck: usize) {
        use eframe::egui;
        let own = self.displayed_key(deck);
        let other = self.other_deck(deck);
        let fit = key_fit(self.displayed_key(other), own);
        let color = match fit {
            KeyFit::Compatible => egui::Color32::LIGHT_GREEN,
            KeyFit::Lift => crate::skin::ORANGE,
            KeyFit::Clash => ui.visuals().error_fg_color,
            KeyFit::Unknown => ui.visuals().weak_text_color(),
        };
        let key = if own == 0 {
            "—".into()
        } else {
            format!("{}{}", (own - 1) % 12 + 1, if own > 12 { "B" } else { "A" })
        };
        let bpm = |d: usize| {
            self.steady_mix_clock(d)
                .then(|| self.loaded_track(d))
                .flatten()
                .and_then(|track| track.preparation.bpm)
                .map(|bpm| bpm * self.deck_rate(d))
                .filter(|bpm| bpm.is_finite() && *bpm > 0.)
        };
        ui.label(egui::RichText::new(format!("{} BPM   {key}", bpm(deck).map_or("—".into(),|bpm|format!("{bpm:.1}")))).color(color))
            .on_hover_text("Sounding Camelot key at the current pitch/key-lock setting. Green: same/relative/adjacent. Amber: directional energy lift. Red: clash. An analysis estimate, not proof of a good musical blend.");
        if let Some((difference, percent)) = bpm(deck)
            .zip(bpm(other))
            .and_then(|(a, b)| tempo_delta(a, b))
        {
            ui.small(format!("{difference:+.1} BPM / {percent:+.1}% vs {}",crate::deck_rack::NAMES[other]))
                .on_hover_text("Current playback tempo difference. Use SYNC below to match through the existing deck controls.");
        }
    }
    pub(super) fn manual_mix_clock(
        &self,
        ui: &mut eframe::egui::Ui,
        deck: usize,
        position: f64,
        source_duration: Option<f64>,
    ) {
        use eframe::egui;
        let left = self
            .steady_mix_clock(deck)
            .then(|| {
                self.audio
                    .as_ref()
                    .and_then(|audio| audio.remaining(deck))
                    .map(f64::from)
                    .or_else(|| {
                        source_duration
                            .map(|duration| (duration - position).max(0.) / self.deck_rate(deck))
                    })
            })
            .flatten();
        let text = left
            .and_then(|left| remaining(left, 0.))
            .unwrap_or_else(|| "−—:—".into());
        let urgent = left.is_some_and(|left| left <= 30.)
            && self.audio.as_ref().is_some_and(|audio| audio.playing(deck));
        let color = if urgent && ui.input(|input| input.time).rem_euclid(1.) < 0.5 {
            ui.visuals().error_fg_color
        } else {
            ui.visuals().text_color()
        };
        ui.label(
            egui::RichText::new(text)
                .size(if ui.available_width() < 160. {
                    22.
                } else {
                    28.
                })
                .strong()
                .color(color),
        )
        .on_hover_text("Remaining playback time at the current tempo");
        let Some(preparation) = self.loaded_track(deck).map(|track| &track.preparation) else {
            return;
        };
        if let Some(info) = beat_info(preparation, position) {
            let beat = info
                .beat_in_bar
                .map_or("Beat · bar not set".into(), |beat| {
                    format!("Beat {beat}/4")
                });
            ui.small(info.phrase_beats.map_or(beat.clone(), |beats| {
                format!("{beat} · phrase +{beats} beats")
            }));
            let other = self.other_deck(deck);
            let other_info =
                self.loaded_track(other)
                    .zip(self.audio.as_ref())
                    .and_then(|(track, audio)| {
                        beat_info(&track.preparation, audio.source_position(other))
                    });
            if self.steady_mix_clock(deck)
                && self.steady_mix_clock(other)
                && amp_core::mix_schedule::timing_reliable(preparation)
                && self.loaded_track(other).is_some_and(|track| {
                    amp_core::mix_schedule::timing_reliable(&track.preparation)
                })
                && let Some(ms) = other_info.and_then(|other| {
                    phase_error_ms(
                        info.phase,
                        other.phase,
                        preparation.bpm.unwrap_or(0.) * self.deck_rate(deck),
                    )
                })
            {
                ui.small(format!("Beat phase {ms:+.0} ms"));
            }
        } else {
            ui.weak("Beat grid unavailable");
        }
        if let Some((current, next)) = section_energy(preparation, position) {
            ui.small(next.map_or_else(
                || format!("Energy {current:.1}/10"),
                |next| format!("Energy {current:.1} → {next:.1}/10"),
            ));
        } else if let Some(energy) = amp_core::show::energy(preparation) {
            ui.small(format!("Track energy {energy:.1}/10"));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_key_readout_follows_the_source_timeline_and_manual_authority() {
        let mut player = crate::Player::default();
        let preparation: amp_core::Preparation = serde_json::from_str(include_str!(
            "../../../crates/amp-core/tests/fixtures/key-timeline-v1.json"
        ))
        .unwrap();
        player.loaded_snapshot[0] = Some(amp_core::Track {
            path: "fixture.wav".into(),
            title: "Timeline fixture".into(),
            preparation,
        });
        assert_eq!(player.displayed_key(0), 20);
        player.loaded_snapshot[0]
            .as_mut()
            .unwrap()
            .preparation
            .cue_in = 24.;
        assert_eq!(player.displayed_key(0), 15);
        player.loaded_snapshot[0]
            .as_mut()
            .unwrap()
            .preparation
            .extensions
            .insert("key_source".into(), serde_json::json!("manual"));
        assert_eq!(player.displayed_key(0), 20);
    }
    #[test]
    fn key_hints_are_directional_and_wrap_at_twelve() {
        assert_eq!(key_fit(12, 1), KeyFit::Compatible);
        assert_eq!(key_fit(8, 20), KeyFit::Compatible);
        assert_eq!(key_fit(8, 10), KeyFit::Lift);
        assert_eq!(key_fit(8, 3), KeyFit::Lift);
        assert_eq!(key_fit(10, 8), KeyFit::Clash);
        assert_eq!(key_fit(0, 8), KeyFit::Unknown);
    }
    #[test]
    fn tempo_and_phase_use_the_playing_rate_and_shortest_signed_distance() {
        let (bpm, percent) = tempo_delta(129.5, 128.).unwrap();
        assert_eq!(bpm, 1.5);
        assert!((percent - 1.171875).abs() < 1e-9);
        assert!((phase_error_ms(0.98, 0.02, 120.).unwrap() + 20.).abs() < 1e-9);
        assert!(tempo_delta(f64::NAN, 128.).is_none());
        assert!(phase_error_ms(1., 0., 120.).is_none());
    }
    #[test]
    fn beat_phase_is_not_invented_bar_one_and_countdown_never_wraps() {
        let mut p = Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.25),
            ..Default::default()
        };
        let info = beat_info(&p, 1.5).unwrap();
        assert_eq!(info.beat_in_bar, None);
        assert_eq!(info.phrase_beats, None);
        assert!(beat_info(&p, 0.).is_none());
        p.extensions
            .insert("mix_bar_anchor".into(), serde_json::json!(0.5));
        p.extensions
            .insert("mix_phrase_anchor".into(), serde_json::json!(0.5));
        assert_eq!(beat_info(&p, 2.).unwrap().beat_in_bar, Some(4));
        assert_eq!(beat_info(&p, 2.).unwrap().phrase_beats, Some(3));
        assert_eq!(remaining(60., 60.1).as_deref(), Some("−0:00"));
        assert!(remaining(f64::NAN, 0.).is_none());
    }
    #[test]
    fn periodic_readout_never_reinterprets_an_explicit_event_record() {
        let source = "a".repeat(64);
        let mut p = Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.25),
            source_sha256: Some(source.clone()),
            manual_override: true,
            ..Default::default()
        };
        p.extensions
            .insert("mix_bar_anchor".into(), serde_json::json!(1.25));
        p.extensions
            .insert("grid_reviewed".into(), serde_json::json!(true));
        let valid = serde_json::json!({"version":1,"reviewed":true,"source_sha256":source,
            "grid":{"duration":8.,"beats":[0.5,1.03,1.6,2.3,3.1,4.2],"downbeats":[0.5,3.1]}});
        p.extensions
            .insert(amp_core::beat_timeline::FIELD.into(), valid.clone());
        assert!(
            amp_core::beat_timeline::Timeline::read(&p)
                .unwrap()
                .is_some()
        );
        for record in [
            valid,
            serde_json::json!({"version":99,"reviewed":true}),
            serde_json::json!({"version":1,"reviewed":false}),
            serde_json::Value::Null,
        ] {
            p.extensions
                .insert(amp_core::beat_timeline::FIELD.into(), record);
            let saved = serde_json::to_value(&p).unwrap();
            assert!(
                beat_info(&p, 2.).is_none(),
                "Never substitute median BPM for explicit events"
            );
            assert_eq!(serde_json::to_value(&p).unwrap(), saved);
        }
    }
    #[test]
    fn periodic_readout_refuses_changed_audio_without_editing_metadata() {
        let mut p = Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.25),
            ..Default::default()
        };
        p.extensions
            .insert("sync_source_changed".into(), serde_json::json!(true));
        let saved = serde_json::to_value(&p).unwrap();
        assert!(beat_info(&p, 2.).is_none());
        assert_eq!(serde_json::to_value(&p).unwrap(), saved);
    }
    #[test]
    fn bar_count_starts_at_supplied_bar_one_not_the_first_beat() {
        let mut p = Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.25),
            ..Default::default()
        };
        p.extensions
            .insert("mix_bar_anchor".into(), serde_json::json!(1.25));
        assert_eq!(beat_info(&p, 0.8).unwrap().beat_in_bar, None);
        assert_eq!(beat_info(&p, 1.6).unwrap().beat_in_bar, Some(1));
        assert_eq!(beat_info(&p, 2.1).unwrap().beat_in_bar, Some(2));
    }
    #[test]
    fn current_section_energy_is_distinct_from_whole_track_and_legacy_unknown() {
        let mut p = Preparation::default();
        p.extensions.insert("energy_profile".into(),serde_json::json!({"version":2,"sections":[{"start":0.,"end":10.,"energy":0.2},{"start":10.,"end":20.,"energy":0.8}]}));
        assert_eq!(section_energy(&p, 5.), Some((2.8, Some(8.2))));
        assert_eq!(section_energy(&p, 10.), Some((8.2, None)));
        p.extensions.get_mut("energy_profile").unwrap()["version"] = serde_json::json!(1);
        assert_eq!(section_energy(&p, 5.), None);
    }
}
