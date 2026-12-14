use crate::{Player, mix_schedule::Timing};
use eframe::egui;
use std::sync::atomic::Ordering::Relaxed;
fn section_target(preparation: &amp_core::Preparation, at: f64) -> f64 {
    let (start, _) = crate::manual_load::bounds(preparation);
    amp_core::energy_profile::read(preparation)
        .and_then(|profile| {
            profile
                .sections
                .into_iter()
                .find(|section| at >= section.start && at < section.end)
        })
        .map_or(at.max(0.), |section| section.start.max(start))
}
impl Player {
    /// Live waveforms select musical sections, rather than abruptly seeking audio.
    pub(super) fn mix_to_waveform_section(&mut self, ctx: &egui::Context, deck: usize, at: f64) {
        if !at.is_finite() {
            return;
        }
        let Some(track) = self.loaded_track(deck) else {
            return;
        };
        let target = section_target(&track.preparation, at);
        if self.select_deck_section_plan(deck, target, None) {
            ctx.data_mut(|data| {
                data.insert_temp(egui::Id::unique(("section-target", deck)), target);
                data.remove::<f64>(egui::Id::unique(("section-boundary", deck)));
            });
        }
    }
    pub(super) fn deck_sections(&mut self, ui: &mut egui::Ui, deck: usize) {
        let Some(track) = self.loaded_track(deck).cloned() else {
            return;
        };
        let Some(profile) = amp_core::energy_profile::read(&track.preparation) else {
            return;
        };
        let (start, out) = crate::manual_load::bounds(&track.preparation);
        let position = self.audio.as_ref().map_or(0., |a| a.source_position(deck));
        let mut choice = None;
        let queued = self
            .audio
            .as_ref()
            .is_some_and(|audio| audio.controls.section_state[deck].load(Relaxed) == 1);
        let queued_target = ui
            .ctx()
            .data(|data| data.get_temp::<f64>(egui::Id::unique(("section-target", deck))));
        let blink = ui.input(|input| input.time).rem_euclid(0.8) < 0.4;
        if queued {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
        ui.horizontal_wrapped(|ui| {
            let old = self.run.transitions.timing;
            egui::ComboBox::from_id_salt(("section-timing", deck))
                .selected_text(self.run.transitions.timing.label())
                .show_ui(ui, |ui| {
                    for timing in [
                        Timing::Immediate,
                        Timing::Beat,
                        Timing::Bar,
                        Timing::Phrase8,
                        Timing::Phrase16,
                        Timing::Phrase32,
                    ] {
                        ui.selectable_value(
                            &mut self.run.transitions.timing,
                            timing,
                            timing.label(),
                        );
                    }
                });
            if old != self.run.transitions.timing
                && let Err(e) = crate::transition_styles::save(self.run.transitions)
            {
                self.status = e;
            }
            if self.run.transitions.timing.phrase_beats().is_some()
                && !track
                    .preparation
                    .extensions
                    .contains_key("mix_phrase_anchor")
            {
                ui.weak("Estimated phrase grid — review in Library");
            }
            if self.run.transitions.timing != Timing::Immediate
                && (track.preparation.bpm.is_none()
                    || (track.preparation.beat_offset.is_none()
                        && !track.preparation.extensions.contains_key("mix_bar_anchor")))
            {
                ui.weak("No usable grid: mix when prepared");
            }
            if self.run.transitions.timing == Timing::Bar
                && !track.preparation.extensions.contains_key("mix_bar_anchor")
            {
                ui.weak("No reviewed bar anchor: using beats");
            }
            if let Some(audio) = &mut self.audio {
                match audio.controls.section_state[deck].load(Relaxed) {
                    1 => {
                        let target = ui.ctx().data(|data| {
                            data.get_temp::<f64>(egui::Id::unique(("section-target", deck)))
                        });
                        let name = profile
                            .sections
                            .iter()
                            .find(|s| Some(s.start) == target)
                            .map(|s| {
                                format!(
                                    "{} at {:.1}s · energy {:.0}",
                                    s.name,
                                    s.start,
                                    1. + s.energy * 9.
                                )
                            })
                            .unwrap_or_default();
                        if let Some(boundary) = ui.ctx().data(|data| {
                            data.get_temp::<f64>(egui::Id::unique(("section-boundary", deck)))
                        }) {
                            ui.label(format!("Queued: {name} · jump at {boundary:.1}s"));
                        } else {
                            ui.label(format!("Queued: {name} · preparing / waiting for grid"));
                        }
                        if ui.button("Cancel queued section").clicked() {
                            audio.cancel_section(deck);
                        }
                    }
                    2 => {
                        ui.label("Mixing section");
                    }
                    3 => {
                        ui.colored_label(
                            egui::Color32::YELLOW,
                            "Section could not be prepared; current audio retained",
                        );
                    }
                    _ => {}
                }
            }
        });
        egui::ScrollArea::horizontal()
            .id_salt(("deck-sections", deck))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for section in &profile.sections {
                        let current = position >= section.start && position < section.end;
                        let allowed =
                            section.end > start && out.is_none_or(|out| section.start < out);
                        if ui
                            .add_enabled_ui(allowed, |ui| {
                                ui.selectable_label(
                                    if queued && queued_target == Some(section.start) {blink} else {current},
                                    format!("{} · {:.0}", section.name, 1. + section.energy * 9.),
                                )
                            })
                            .inner
                            .on_hover_text(format!(
                                "{:.1}–{:.1} seconds · click to select; Shift-click to jump when the playing section ends; click a queued section again to cancel",
                                section.start, section.end
                            ))
                            .clicked()
                        {
                            choice = Some((section.start,ui.input(|input| input.modifiers.shift)));
                        }
                    }
                });
            });
        if let Some((at, pretrigger)) = choice {
            if queued && queued_target == Some(at) {
                if let Some(audio) = &mut self.audio {
                    audio.cancel_section(deck);
                }
                self.status = "Queued section cancelled".into();
                return;
            }
            let boundary = if pretrigger {
                let Some(end) = profile
                    .sections
                    .iter()
                    .find(|section| position >= section.start && position < section.end)
                    .map(|section| section.end)
                else {
                    self.status = "The current position has no section boundary".into();
                    return;
                };
                if out.is_some_and(|out| end > out) {
                    self.status = "The section ends beyond the protected cue-out".into();
                    return;
                }
                Some(end)
            } else {
                None
            };
            if self.select_deck_section_plan(deck, at, boundary) {
                ui.ctx().data_mut(|data| {
                    data.insert_temp(egui::Id::unique(("section-target", deck)), at);
                    let id = egui::Id::unique(("section-boundary", deck));
                    if let Some(boundary) = boundary {
                        data.insert_temp(id, boundary);
                    } else {
                        data.remove::<f64>(id);
                    }
                });
            }
        }
    }
    pub(super) fn select_deck_section(&mut self, deck: usize, at: f64) {
        self.select_deck_section_plan(deck, at, None);
    }
    fn select_deck_section_plan(&mut self, deck: usize, at: f64, boundary: Option<f64>) -> bool {
        if deck >= 6 || !at.is_finite() {
            self.status = "Choose a valid deck section".into();
            return false;
        }
        if boundary.is_some() {
            let Some(audio) = self.audio.as_ref().filter(|audio| audio.playing(deck)) else {
                self.status = "Play this deck before queuing a section".into();
                return false;
            };
            if audio.controls.looping[deck].load(Relaxed)
                || audio.controls.scratching[deck].load(Relaxed)
            {
                self.status = "Stop the loop or scratch before queuing a section".into();
                return false;
            }
            if audio.controls.section_state[deck].load(Relaxed) == 2 {
                self.status = "Let the current section jump finish before queuing another".into();
                return false;
            }
        }
        let Some(mut track) = self.loaded_track(deck).cloned() else {
            return false;
        };
        crate::manual_load::full_track(&mut track.preparation);
        if at < track.preparation.cue_in || track.preparation.cue_out.is_some_and(|out| at >= out) {
            self.status = "Section is outside this track's protected cue bounds".into();
            return false;
        }
        let original = track.preparation.clone();
        track.preparation.cue_in = at;
        let root = self.loaded_origin[deck]
            .clone()
            .unwrap_or_else(|| self.root.clone());
        let in_pair = self.pair().contains(&deck);
        let Some(audio) = &mut self.audio else {
            return false;
        };
        if in_pair && audio.fading() {
            self.status = "Finish or cancel the current crossfade before choosing a section".into();
            return false;
        }
        let playing = audio.playing(deck);
        let was_auto = self.run.auto;
        // A section is the landing, rather than the beginning of the fade.
        // Work only on this session clone; approved source bounds stay intact.
        let rate = f64::from(audio.controls.effective_rate(deck));
        let pre_roll = at - f64::from(self.fade_seconds) * rate;
        if boundary.is_none() && playing && pre_roll >= original.cue_in {
            track.preparation.cue_in = pre_roll;
        }
        let grid = crate::mix_schedule::grid(
            &original,
            &original,
            track.preparation.cue_in,
            audio.source_position(deck) - audio.position(deck),
            self.run.transitions.timing,
        );
        if in_pair {
            self.run.cancel_effects(audio);
            audio.set_fader(audio.fader());
            self.run.cancel_automation();
        }
        if deck == 0 {
            self.auto = false;
        }
        let result = if let Some(boundary) = boundary {
            audio.schedule_section_at(deck, &root, &track, boundary)
        } else if playing {
            audio.schedule_section(deck, &root, &track, grid, self.fade_seconds)
        } else {
            audio.load(deck, &root, &track, false)
        };
        if playing && result.is_ok() {
            self.run.auto = was_auto;
        }
        if !playing
            && in_pair
            && result.is_ok()
            && let Some(index) = self.loaded[deck]
        {
            self.run.preloaded = Some((deck, index));
        }
        let accepted = result.is_ok();
        self.status = match result {
            Ok(()) => {
                if let Some(boundary) = boundary {
                    format!("Section queued for {boundary:.1}s")
                } else if playing {
                    if grid.is_some() {
                        "Section queued on the audio grid".to_owned()
                    } else {
                        "Section queued; no usable grid, mixing when ready".to_owned()
                    }
                } else {
                    "Section selected — press Play to start".to_string()
                }
            }
            Err(e) => e,
        };
        accepted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejected_section_actions_keep_the_previous_pending_preview() {
        let mut player = Player::default();
        let preparation = amp_core::Preparation {
            cue_in: 3.,
            cue_out: Some(6.),
            manual_override: true,
            ..Default::default()
        };
        player.loaded_snapshot[0] = Some(amp_core::Track {
            path: "missing.mp3".into(),
            title: "Protected fixture".into(),
            preparation: preparation.clone(),
        });
        let ctx = egui::Context::default();
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::unique(("section-target", 0usize)), 3f64);
            data.insert_temp(egui::Id::unique(("section-boundary", 0usize)), 6f64);
        });
        for at in [2., 4., 100.] {
            player.mix_to_waveform_section(&ctx, 0, at);
            assert_eq!(
                ctx.data(|data| data.get_temp::<f64>(egui::Id::unique(("section-target", 0usize)))),
                Some(3.)
            );
            assert_eq!(
                ctx.data(
                    |data| data.get_temp::<f64>(egui::Id::unique(("section-boundary", 0usize)))
                ),
                Some(6.)
            );
        }
        assert_eq!(
            player.loaded_snapshot[0].as_ref().unwrap().preparation,
            preparation
        );
    }
    #[test]
    fn explicit_sections_ignore_generated_tail_bounds_but_preserve_manual_protection() {
        let mut player = Player::default();
        let mut track = amp_core::Track {
            path: "missing.mp3".into(),
            title: "Full song".into(),
            preparation: Default::default(),
        };
        track.preparation.cue_in = 195.;
        track.preparation.cue_out = Some(212.);
        track.preparation.cues.push(amp_core::preparation::Cue {
            id: "auto-in".into(),
            kind: "boundary".into(),
            seconds: 2.,
            ..Default::default()
        });
        let saved = track.preparation.clone();
        assert_eq!(crate::manual_load::bounds(&saved), (0., None));
        let mut runtime = saved.clone();
        crate::manual_load::full_track(&mut runtime);
        assert_eq!(runtime.cues, saved.cues);
        player.loaded_snapshot[0] = Some(track.clone());
        for at in [0., 1., 213.] {
            player.status = "unchanged".into();
            player.select_deck_section(0, at);
            assert_eq!(
                player.status, "unchanged",
                "explicit section {at} must pass generated bounds even without an audio engine"
            );
        }
        assert_eq!(
            player.loaded_snapshot[0].as_ref().unwrap().preparation,
            saved
        );
        track.preparation.manual_override = true;
        player.loaded_snapshot[0] = Some(track);
        for at in [1., 213.] {
            player.status = "unchanged".into();
            player.select_deck_section(0, at);
            assert!(player.status.contains("protected cue bounds"));
        }
        player.status = "unchanged".into();
        player.select_deck_section(0, 200.);
        assert_eq!(player.status, "unchanged");
    }
    #[test]
    fn live_waveform_targets_protected_sections_without_a_phantom_pending_action() {
        let ctx = egui::Context::default();
        let mut player = Player::default();
        let mut track = amp_core::Track {
            path: "missing.mp3".into(),
            title: "Sections".into(),
            preparation: Default::default(),
        };
        track.preparation.extensions.insert("energy_profile".into(), serde_json::json!({"version":1,"duration":20.,"step":1.,"curve":[],"sections":[{"id":"intro","name":"Intro","start":0.,"end":10.,"energy":0.3},{"id":"drop","name":"Drop","start":10.,"end":20.,"energy":0.9}]}));
        track.preparation.cue_in = 5.;
        track.preparation.manual_override = true;
        assert_eq!(section_target(&track.preparation, 16.), 10.);
        assert_eq!(section_target(&track.preparation, 7.), 5.);
        player.loaded_snapshot[0] = Some(track);
        player.mix_to_waveform_section(&ctx, 0, 16.);
        assert_eq!(
            ctx.data(|d| d.get_temp::<f64>(egui::Id::unique(("section-target", 0usize)))),
            None,
            "no audio engine accepted the action"
        );
        assert_eq!(
            player.loaded_snapshot[0]
                .as_ref()
                .unwrap()
                .preparation
                .cue_in,
            5.
        );
        player.mix_to_waveform_section(&ctx, 0, 7.);
        assert_eq!(
            ctx.data(|d| d.get_temp::<f64>(egui::Id::unique(("section-target", 0usize)))),
            None,
            "a rejected action must not advertise a queued jump"
        );
    }
}
