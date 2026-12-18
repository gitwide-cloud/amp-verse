//! Full deck card from the approved mockup, used beside the centre mixer:
//! title LCD, readouts (remaining · BPM · key · energy), section bar,
//! stems + pitch + platter, transport, and wide cue pads with a side column.
//! Deck B is a mirror image of deck A.
use super::*;

const LCD_GREEN: egui::Color32 = egui::Color32::from_rgb(60, 255, 60);
const LCD_LABEL: egui::Color32 = egui::Color32::from_rgb(168, 168, 192);
/// Below this card height the compact tabbed layout is used instead.
pub(super) const FULL_DECK_MIN_HEIGHT: f32 = 350.;
/// Below this card height the readouts, title and section bar shrink.
const ROOMY_DECK_HEIGHT: f32 = 480.;

fn lcd_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(skin::BLACK)
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(8, 4))
}
fn row_layout(mirror: bool) -> egui::Layout {
    if mirror {
        egui::Layout::right_to_left(egui::Align::Center)
    } else {
        egui::Layout::left_to_right(egui::Align::Center)
    }
}
fn clock(seconds: f64) -> String {
    let s = seconds.max(0.);
    format!("{}:{:02}", (s / 60.) as u64, s as u64 % 60)
}
/// Camelot keys: same key, ±1 on the wheel, or the relative major/minor mix.
fn keys_compatible(a: &str, b: &str) -> Option<bool> {
    let parse = |k: &str| {
        let k = k.trim();
        let (number, mode) = if let Some(number) = k.strip_suffix(['A', 'a']) {
            (number, b'A')
        } else {
            (k.strip_suffix(['B', 'b'])?, b'B')
        };
        let number = number.parse::<i32>().ok()?;
        (1..=12).contains(&number).then_some((number, mode))
    };
    let (na, la) = parse(a)?;
    let (nb, lb) = parse(b)?;
    let distance = (na - nb).rem_euclid(12).min((nb - na).rem_euclid(12));
    Some((la == lb && distance <= 1) || (la != lb && distance == 0))
}
/// The engine's whole-song energy (manual, perceptual or profile), 1–10.
/// Same value Auto Mix and smart playlists use.
pub(super) fn song_energy(track: &amp_core::Track) -> Option<f64> {
    amp_core::show::energy(&track.preparation)
}
/// Section name/start/end around `position`, read from the stored section
/// list only — never parsing the full energy curve every frame.
fn section_at(
    p: &amp_core::Preparation,
    position: f64,
) -> Option<((String, f64, f64), Option<String>)> {
    let sections = p
        .extensions
        .get("energy_profile")?
        .get("sections")?
        .as_array()?;
    let read = |s: &serde_json::Value| {
        Some((
            s.get("name")?.as_str()?.to_owned(),
            s.get("start")?.as_f64()?,
            s.get("end")?.as_f64()?,
        ))
    };
    let index = sections
        .iter()
        .position(|s| read(s).is_some_and(|(_, a, b)| a <= position && position < b))?;
    let next = sections.get(index + 1).and_then(read).map(|(n, _, _)| n);
    Some((read(&sections[index])?, next))
}
impl Player {
    /// Same source-clock countdown on the section strip, platter and waveforms.
    /// Observed timing that is invalid or does not cover the section stays unknown.
    pub(super) fn section_countdown_readout(
        &self,
        d: usize,
        position: f64,
    ) -> Option<(String, String)> {
        let track = self.loaded_track(d)?;
        let (current, _) = section_at(&track.preparation, position)?;
        let (name, start, end) = current;
        let section = amp_core::section_navigation::Passage::new(start, end)?;
        let p = &track.preparation;
        let measured = self.rack.timing_cache[d]
            .borrow_mut()
            .read(p)
            .ok()
            .flatten()
            .and_then(|timeline| {
                amp_core::section_navigation::countdown(timeline.as_ref(), section, position)
            });
        let text = if let Some(bars) = measured {
            format!("{:.1} bars · {:.1} left", bars.total, bars.remaining)
        } else if !amp_core::beat_timeline::present(p)
            && let Some(bpm) = p.bpm.filter(|bpm| bpm.is_finite() && *bpm > 0.)
        {
            format!(
                "≈{:.0} bars · ≈{:.0} left",
                (end - start) * bpm / 240.,
                ((end - position) * bpm / 240.).ceil()
            )
        } else {
            format!("{} left", clock(end - position))
        };
        Some((name, text))
    }
    pub(super) fn waveform_section_countdowns(&self, ui: &mut egui::Ui, maximum: f32) -> f32 {
        let readouts = self.rack.live.map(|d| {
            let position = self.audio.as_ref().map_or(0., |a| a.source_position(d));
            self.section_countdown_readout(d, position)
                .map(|readout| (d, readout))
        });
        if readouts.iter().all(Option::is_none) {
            return 0.;
        }
        let top = ui.cursor().top();
        egui::ScrollArea::horizontal()
            .id_salt("waveform-section-countdowns")
            .min_scrolled_height(0.)
            .max_height(maximum.max(1.))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (d, (name, text)) in readouts.into_iter().flatten() {
                        ui.add(egui::Label::new(egui::RichText::new(format!("{} · {name} · {text}", NAMES[d])).color(accent(d)))
                            .wrap_mode(egui::TextWrapMode::Extend))
                            .on_hover_text(format!("{name} · {text}. Scroll sideways for both decks. ≈ means a BPM estimate; seconds mean the saved bar grid is unavailable."));
                    }
                });
            });
        (ui.cursor().top() - top).max(0.)
    }
    fn deck_readout(
        ui: &mut egui::Ui,
        width: f32,
        label: &str,
        value: &str,
        sub: Option<(&str, egui::Color32)>,
        compact: bool,
    ) {
        let outer = if compact { 42. } else { 56. };
        ui.allocate_ui_with_layout(
            egui::vec2(width, outer),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                lcd_frame().show(ui, |ui| {
                    ui.set_width(width - 16.);
                    ui.set_height(outer - 8.);
                    ui.spacing_mut().item_spacing.y = 0.;
                    ui.label(egui::RichText::new(label).size(10.).color(LCD_LABEL));
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(value)
                                .monospace()
                                .size(match (compact, sub.is_some()) {
                                    (true, true) => 15.,
                                    (true, false) => 20.,
                                    (false, true) => 20.,
                                    (false, false) => 26.,
                                })
                                .color(LCD_GREEN),
                        )
                        .truncate(),
                    );
                    if let Some((text, color)) = sub {
                        ui.add(
                            egui::Label::new(egui::RichText::new(text).size(10.).color(color))
                                .truncate(),
                        );
                    }
                });
            },
        );
    }
    fn deck_card_readouts(&mut self, ui: &mut egui::Ui, d: usize, mirror: bool, compact: bool) {
        let track = self.loaded_track(d).cloned();
        let remaining = self
            .audio
            .as_ref()
            .and_then(|a| a.remaining(d))
            .filter(|_| track.is_some())
            .map_or("--:--".into(), |r| format!("-{}", clock(r as f64)));
        let bpm = track
            .as_ref()
            .and_then(|t| t.preparation.bpm)
            .map_or("--".into(), |b| format!("{:.1}", b * self.deck_rate(d)));
        let pitch = format!("{:+.1}%", self.pitch[d]);
        let key_result = self.deck_harmonic_key(d);
        let key = key_result
            .as_ref()
            .ok()
            .and_then(|s| s.as_deref())
            .unwrap_or("--")
            .to_owned();
        let other = self.pair()[usize::from(d.is_multiple_of(2))];
        let other_key = self.deck_harmonic_key(other).ok().flatten();
        let (key_text, key_color) =
            match other_key.as_deref().and_then(|o| keys_compatible(&key, o)) {
                Some(true) => ("Key match", egui::Color32::from_rgb(124, 224, 166)),
                Some(false) => ("Key clash", egui::Color32::from_rgb(242, 162, 162)),
                None if key_result.is_err() => {
                    ("Key unavailable", egui::Color32::from_rgb(242, 190, 92))
                }
                None => ("", LCD_LABEL),
            };
        // Engine values: the current section's energy (what the room hears
        // now) with the whole-song score and the next section underneath.
        let position = self
            .audio
            .as_ref()
            .filter(|_| track.is_some())
            .map_or(0., |a| a.source_position(d));
        let section = track
            .as_ref()
            .and_then(|t| crate::manual_mix_info::section_energy(&t.preparation, position));
        let song = track.as_ref().and_then(song_energy);
        let energy = section
            .map(|(now, _)| now)
            .or(song)
            .map_or("-".into(), |e| format!("{e:.1}"));
        // Short enough for the readout; the mixer shows both songs' scores.
        let energy_sub = match (section, song) {
            (Some((_, Some(next))), _) => format!("Next {next:.1}"),
            (Some(_), Some(song)) => format!("Song {song:.1}"),
            (None, Some(_)) => "Whole song".into(),
            _ => String::new(),
        };
        let width = ui.available_width();
        let gap = 6.;
        let unit = (width - 3. * gap) / 4.1;
        let row = if compact { 42. } else { 56. };
        ui.allocate_ui_with_layout(egui::vec2(width, row), row_layout(mirror), |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            Self::deck_readout(ui, unit * 1.3, "Remaining", &remaining, None, compact);
            Self::deck_readout(
                ui,
                unit,
                "BPM · pitch",
                &bpm,
                Some((&pitch, LCD_LABEL)),
                compact,
            );
            Self::deck_readout(ui, unit, "Key", &key, Some((key_text, key_color)), compact);
            Self::deck_readout(
                ui,
                unit * 0.8,
                "Energy",
                &energy,
                Some((&energy_sub, LCD_LABEL)),
                compact,
            );
        });
    }
    fn deck_card_section_bar(&mut self, ui: &mut egui::Ui, d: usize, mirror: bool, compact: bool) {
        let track = self.loaded_track(d).cloned();
        if track.is_none() {
            self.rack.timing_cache[d].replace(Default::default());
        }
        let position = self
            .audio
            .as_ref()
            .filter(|_| track.is_some())
            .map_or(0., |a| a.source_position(d));
        let (current, next) = track
            .as_ref()
            .and_then(|t| section_at(&t.preparation, position))
            .map_or((None, None), |(c, n)| (Some(c), n));
        let countdown = self.section_countdown_readout(d, position);
        let width = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(width, if compact { 24. } else { 28. }),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                lcd_frame()
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.set_width(width - 16.);
                        ui.visuals_mut().override_text_color =
                            Some(egui::Color32::from_rgb(232, 234, 237));
                        ui.allocate_ui_with_layout(
                            egui::vec2(width - 16., 22.),
                            row_layout(mirror),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.;
                                match &current {
                                    Some((name, _, _)) => {
                                        let color = skin::section_color(name);
                                        let section_menu = ui.add(egui::Label::new(
                                            egui::RichText::new(format!(" {} ", name))
                                                .size(11.)
                                                .strong()
                                                .color(egui::Color32::from_rgb(11, 13, 16))
                                                .background_color(color),
                                        ).sense(egui::Sense::click()))
                                            .on_hover_text("Choose a section. Shift-click a section in the list to queue it for the current section's end; click it again to cancel.");
                                        egui::Popup::menu(&section_menu).show(|ui| self.deck_sections(ui, d));
                                        if let Some((_, text)) = &countdown {
                                            ui.label(egui::RichText::new(text).size(12.));
                                        }
                                        if let Some(next) = &next {
                                            ui.label(
                                                egui::RichText::new(format!("Next: {next}"))
                                                    .size(11.)
                                                    .color(LCD_LABEL),
                                            );
                                        }
                                    }
                                    None => {
                                        ui.label(
                                egui::RichText::new(if track.is_some() {
                                    "No sections yet · prepare this song for energy sections"
                                } else {
                                    "No track loaded"
                                })
                                .size(11.)
                                .color(LCD_LABEL),
                            );
                                    }
                                }
                                // Beat counter on the far side.
                                let beat = track
                                    .as_ref()
                                    .and_then(|t| crate::manual_mix_info::beat_info(&t.preparation, position))
                                    .and_then(|info| info.beat_in_bar)
                                    .map(|beat| usize::from(beat - 1));
                                let far = if mirror {
                                    egui::Layout::left_to_right(egui::Align::Center)
                                } else {
                                    egui::Layout::right_to_left(egui::Align::Center)
                                };
                                ui.with_layout(far, |ui| {
                                    ui.spacing_mut().item_spacing.x = 3.;
                                    let order: Vec<usize> = if mirror {
                                        (0..4).collect()
                                    } else {
                                        (0..4).rev().collect()
                                    };
                                    for i in order {
                                        let on = beat == Some(i);
                                        let (rect, response) = ui.allocate_exact_size(
                                            egui::vec2(18., 18.),
                                            egui::Sense::hover(),
                                        );
                                        response.on_hover_text(match beat {
                                            Some(beat) => format!("Beat {}/4 from the saved bar-one marker", beat + 1),
                                            None => "Beat count unavailable: a saved bar-one marker and a supported grid are required".into(),
                                        });
                                        ui.painter().rect_filled(
                                            rect,
                                            3,
                                            if on {
                                                accent(d)
                                            } else {
                                                egui::Color32::from_rgb(31, 36, 44)
                                            },
                                        );
                                        ui.painter().text(
                                            rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            (i + 1).to_string(),
                                            egui::FontId::monospace(11.),
                                            if on {
                                                egui::Color32::from_rgb(17, 17, 17)
                                            } else {
                                                LCD_LABEL
                                            },
                                        );
                                    }
                                });
                            },
                        );
                    });
            },
        );
    }
    /// The three decks on this side (A1 A2 A3 or B1 B2 B3) as one row, in
    /// place of the side deck columns. Picking one makes it the live deck;
    /// decks that are playing keep playing.
    fn deck_card_stack(&mut self, ui: &mut egui::Ui, d: usize, mirror: bool) {
        let side = d % 2;
        let width = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(width, 24.), row_layout(mirror), |ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.label(egui::RichText::new("STACK").small().weak());
            let slot = ((width - 60.) / 3.).clamp(60., 220.);
            for deck in (side..6).step_by(2) {
                let live = self.rack.live[side] == deck;
                let state = if self.loaded_track(deck).is_none() {
                    "empty".to_string()
                } else if self.playing[deck] {
                    "playing".to_string()
                } else {
                    self.title(deck).to_string()
                };
                let text = egui::RichText::new(format!("{} · {state}", NAMES[deck]))
                    .small()
                    .color(if live {
                        egui::Color32::BLACK
                    } else {
                        ui.visuals().text_color()
                    });
                let button = egui::Button::new(text)
                    .truncate()
                    .min_size(egui::vec2(slot, 22.))
                    .fill(if live {
                        accent(deck)
                    } else {
                        ui.visuals().faint_bg_color
                    });
                let response = ui.add_sized([slot, 22.], button).on_hover_text(if live {
                    format!("{} is the live deck on this side", NAMES[deck])
                } else {
                    format!(
                        "Make {} the live deck. Playing decks keep running.",
                        NAMES[deck]
                    )
                });
                if response.clicked() && !live {
                    self.make_deck_live(deck);
                }
            }
        });
    }
    fn deck_card_title(&mut self, ui: &mut egui::Ui, d: usize, mirror: bool, compact: bool) {
        let width = ui.available_width();
        let title_height = if compact { 28. } else { 32. };
        ui.allocate_ui_with_layout(egui::vec2(width, title_height), row_layout(mirror), |ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.label(
                egui::RichText::new(format!(" {} ", NAMES[d]))
                    .monospace()
                    .size(15.)
                    .strong()
                    .color(egui::Color32::from_rgb(17, 17, 17))
                    .background_color(accent(d)),
            );
            self.card_clear_button(ui, d);
            let title_width = (ui.available_width() - 34.).max(60.);
            ui.allocate_ui_with_layout(
                egui::vec2(title_width, title_height - 2.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    lcd_frame()
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.set_width(title_width - 12.);
                            crate::scrolling_text::show(
                                ui,
                                ("main-title", d),
                                self.title(d),
                                title_width - 12.,
                                egui::FontId::monospace(19.),
                                LCD_GREEN,
                            );
                        });
                },
            );
            if ui
                .small_button("···")
                .on_hover_text("Open this deck's effects, stems and advanced tools")
                .clicked()
            {
                self.card_open_tools(ui.ctx(), d, 0);
            }
        });
        let track = self.loaded_track(d);
        let artist = track
            .map(|t| crate::track_columns::cell(t, "artist"))
            .filter(|a| !a.trim().is_empty())
            .unwrap_or_else(|| "Unknown artist".into());
        let position = self
            .audio
            .as_ref()
            .filter(|_| track.is_some())
            .map_or(0., |a| a.source_position(d));
        let duration = self
            .audio
            .as_ref()
            .and_then(|a| a.remaining(d))
            .filter(|_| track.is_some())
            .map(|r| position + r as f64 * self.deck_rate(d));
        let line = format!(
            "{artist} · {} / {}",
            clock(position),
            duration.map_or("--:--".into(), clock)
        );
        let width = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(width, 16.), row_layout(mirror), |ui| {
            crate::scrolling_text::show(
                ui,
                ("main-artist", d),
                &line,
                width,
                egui::FontId::proportional(12.),
                LCD_LABEL,
            );
        });
    }
    fn deck_card_side_column(&mut self, ui: &mut egui::Ui, d: usize, width: f32, height: f32) {
        // One column of four when the pads are tall; a 2×2 block when short,
        // so Dislike never falls below the card.
        let stacked = (height - 12.) / 4. >= 22.;
        let button = if stacked {
            egui::vec2(width, (height - 12.) / 4.)
        } else {
            egui::vec2((width - 4.) / 2., (height - 4.) / 2.)
        };
        ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4., 4.);
                ui.spacing_mut().button_padding = egui::vec2(2., 1.);
                let rows: &[&[usize]] = if stacked {
                    &[&[0], &[1], &[2], &[3]]
                } else {
                    &[&[0, 1], &[2, 3]]
                };
                for row in rows {
                    ui.horizontal(|ui| {
                        for &item in *row {
                            self.deck_card_side_button(ui, d, item, button, !stacked);
                        }
                    });
                }
            },
        );
    }
    fn deck_card_side_button(
        &mut self,
        ui: &mut egui::Ui,
        d: usize,
        item: usize,
        button: egui::Vec2,
        short: bool,
    ) {
        match item {
            0 => {
                let key = egui::Id::unique(("card-pad-bank-sampler", d));
                let samples = ui
                    .ctx()
                    .data(|data| data.get_temp::<bool>(key))
                    .unwrap_or(false);
                let toggle = ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(if samples { "Hot cues" } else { "Sampler" })
                                .size(11.),
                        )
                        .min_size(button)
                        .selected(samples),
                    )
                    .on_hover_text(
                        "Switch this deck's eight pads between hot cues and sampler sounds",
                    );
                #[cfg(test)]
                ui.ctx().data_mut(|data| {
                    data.insert_temp(egui::Id::unique(("card-pad-toggle", d)), toggle.rect);
                    data.insert_temp(
                        egui::Id::unique(("card-pad-toggle", d)).with("clip"),
                        ui.clip_rect(),
                    );
                });
                if toggle.clicked() {
                    ui.ctx().data_mut(|data| data.insert_temp(key, !samples));
                }
            }
            1 => self.deck_save_to_playlist(ui, d, button, short),
            2 => self.deck_advisory_menu(ui, d, Some(button)),
            _ => {
                let dislike = ui
                    .add_enabled(
                        self.can_dislike_deck(d),
                        egui::Button::new(
                            egui::RichText::new("Dislike")
                                .size(11.)
                                .color(egui::Color32::from_rgb(242, 162, 162)),
                        )
                        .fill(egui::Color32::from_rgb(42, 23, 23))
                        .stroke(egui::Stroke::new(1., egui::Color32::from_rgb(74, 42, 42)))
                        .min_size(button),
                    )
                    .on_hover_text("Remove this deck's song from the playback playlist, keep the music file, and mix next immediately.")
                    .on_disabled_hover_text("Load a playback playlist first.");
                if dislike.clicked() {
                    self.dislike_deck(d);
                }
            }
        }
    }
    fn deck_save_to_playlist(
        &mut self,
        ui: &mut egui::Ui,
        d: usize,
        size: egui::Vec2,
        short: bool,
    ) {
        let label = if short {
            "Save to…"
        } else {
            "Save to playlist"
        };
        let Some(track) = self.loaded_track(d).cloned() else {
            ui.add_enabled(
                false,
                egui::Button::new(egui::RichText::new(label).size(11.)).min_size(size),
            );
            return;
        };
        let local = self.loaded_origin[d]
            .as_ref()
            .is_none_or(|o| o == &self.root);
        let mut chosen = None;
        egui::containers::menu::MenuButton::from_button(
            egui::Button::new(egui::RichText::new(label).size(11.)).min_size(size),
        )
        .ui(ui, |ui| {
            if !local {
                ui.weak("This song is outside your music folder; add it in Library first.");
                return;
            }
            if self.dj_browser.playlists.is_empty() {
                ui.weak("No saved playlists yet. Create one in Library.");
            }
            for (i, (_, list)) in self.dj_browser.playlists.iter().enumerate() {
                let has = list.tracks.contains(&track.path);
                if ui
                    .add_enabled(
                        !has,
                        egui::Button::new(if has {
                            format!("{} ✓", list.name)
                        } else {
                            list.name.clone()
                        }),
                    )
                    .clicked()
                {
                    chosen = Some(i);
                    ui.close();
                }
            }
        })
        .0
        .on_hover_text("Add this song to one of your saved playlists");
        if let Some(i) = chosen {
            let (path, mut list) = self.dj_browser.playlists[i].clone();
            list.tracks.push(track.path.clone());
            match list
                .save_in_library(&path, &self.root)
                .and_then(|()| Playlist::load(&path, &self.root))
            {
                Ok(saved) => {
                    let name = saved.name.clone();
                    self.dj_browser.upsert_playlist(path, saved);
                    self.status = format!("Saved to playlist {name}");
                }
                Err(error) => self.status = error.to_string(),
            }
        }
    }
    pub(super) fn card_main_deck_full(
        &mut self,
        ui: &mut egui::Ui,
        d: usize,
        width: f32,
        height: f32,
    ) {
        let mirror = !d.is_multiple_of(2);
        let area = ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .stroke(egui::Stroke::new(2., accent(d)))
                    .corner_radius(4)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        let inner = width - 20.;
                        ui.set_width(inner);
                        ui.set_min_height(height - 20.);
                        ui.spacing_mut().item_spacing.y = 6.;
                        self.card_restore_samples(d);
                        let compact = height < ROOMY_DECK_HEIGHT;
                        if compact {
                            ui.spacing_mut().item_spacing.y = 4.;
                        }
                        self.deck_card_title(ui, d, mirror, compact);
                        if !self.rack.six {
                            self.deck_card_stack(ui, d, mirror);
                        }
                        self.deck_card_readouts(ui, d, mirror, compact);
                        self.deck_card_section_bar(ui, d, mirror, compact);
                        let transport = 44.;
                        let used = ui.cursor().top() - ui.min_rect().top();
                        let gaps = 3. * ui.spacing().item_spacing.y;
                        // Pads shrink before the stems/platter row does.
                        let middle_minimum = 96.;
                        let room = height - 20. - used - transport - gaps;
                        let pad_height = ((room - middle_minimum - 6.) / 2.).clamp(30., 52.);
                        let pads_block = 2. * pad_height + 6.;
                        let middle = (room - pads_block).max(middle_minimum);
                        let wheel = middle.min(inner * 0.32);
                        let pitch_width = 34.;
                        let stems_width = (inner - wheel - pitch_width - 2. * 10.).max(120.);
                        ui.allocate_ui_with_layout(
                            egui::vec2(inner, middle),
                            row_layout(mirror).with_cross_align(egui::Align::Max),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 10.;
                                ui.allocate_ui_with_layout(
                                    egui::vec2(stems_width, middle),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(stems_width);
                                        ui.ctx().data_mut(|data| {
                                            data.insert_temp(dj_mixer::slim_faders_key(), true)
                                        });
                                        self.card_stem_filter_strip(
                                            ui,
                                            d,
                                            middle - 30. + 78. - 22.,
                                        );
                                        ui.ctx().data_mut(|data| {
                                            data.insert_temp(dj_mixer::slim_faders_key(), false)
                                        });
                                    },
                                );
                                self.rack_pitch(ui, d, middle);
                                self.rack_platter(ui, d, wheel);
                            },
                        );
                        self.card_transport(ui, d, inner, true);
                        ui.allocate_ui_with_layout(
                            egui::vec2(inner, pads_block),
                            row_layout(mirror).with_cross_align(egui::Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 10.;
                                let column = 132f32.min(inner * 0.28);
                                let pads_width = inner - column - 10.;
                                let samples = ui
                                    .ctx()
                                    .data(|data| {
                                        data.get_temp::<bool>(egui::Id::unique((
                                            "card-pad-bank-sampler",
                                            d,
                                        )))
                                    })
                                    .unwrap_or(false);
                                let bank = ui.allocate_ui_with_layout(
                                    egui::vec2(pads_width, pads_block),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(pads_width);
                                        ui.spacing_mut().item_spacing = egui::vec2(6., 6.);
                                        if samples {
                                            let actions = if d.is_multiple_of(2) {
                                                self.sampler.deck_pads(ui, self.audio.as_ref())
                                            } else {
                                                self.right_sampler
                                                    .deck_pads(ui, self.right_sample_audio.as_ref())
                                            };
                                            for action in actions {
                                                self.side_sample_action(d % 2, action);
                                            }
                                        } else {
                                            self.main_hot_cues_styled(
                                                ui,
                                                d,
                                                accent(d),
                                                8,
                                                false,
                                                Some((pad_height, mirror)),
                                            );
                                        }
                                    },
                                );
                                #[cfg(test)]
                                ui.ctx().data_mut(|data| {
                                    data.insert_temp(
                                        egui::Id::unique(("dj-cue-pads", d)).with("screen"),
                                        (bank.response.rect, ui.layer_id()),
                                    );
                                    data.insert_temp(
                                        egui::Id::unique(("card-pad-bank-visible", d)),
                                        (bank.response.rect, ui.clip_rect()),
                                    );
                                });
                                #[cfg(not(test))]
                                let _ = bank;
                                self.deck_card_side_column(ui, d, column, pads_block);
                            },
                        );
                    });
            },
        );
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(("rack-jog-drop", d)),
                (area.response.interact_rect, area.response.layer_id),
            );
            data.insert_temp(
                egui::Id::unique(("rack-main-extent", d)),
                (area.response.rect, area.response.layer_id),
            );
        });
        if let Some(path) = dragdrop::target(&area.response, accent(d))
            && let Err(error) = self.safe_load_path(d, path, None)
        {
            self.status = error;
        }
    }
}

#[cfg(test)]
mod key_readout_tests {
    use super::keys_compatible;

    #[test]
    fn key_readout_keeps_camelot_relationships() {
        assert_eq!(keys_compatible(" 8a ", "8B"), Some(true));
        assert_eq!(keys_compatible("12A", "1A"), Some(true));
        assert_eq!(keys_compatible("8A", "9A"), Some(true));
        assert_eq!(keys_compatible("8A", "11A"), Some(false));
        assert_eq!(keys_compatible("8A", "9B"), Some(false));
    }

    #[test]
    fn non_camelot_key_text_is_unknown() {
        for key in ["", "C♯", "F♭", "Unknown", "0A", "13B", "8C", "2147483647A"] {
            assert_eq!(keys_compatible(key, "8A"), None);
            assert_eq!(keys_compatible("8A", key), None);
        }
    }
}

#[cfg(test)]
mod section_strip_tests {
    use super::*;
    #[test]
    fn actual_strip_never_falls_back_to_bpm_for_invalid_or_uncovered_events() {
        let mut preparation = amp_core::Preparation {
            bpm: Some(120.),
            source_sha256: Some("a".repeat(64)),
            ..Default::default()
        };
        preparation.extensions.insert(
            "energy_profile".into(),
            serde_json::json!({
                "sections":[{"name":"Verse","start":0.,"end":20.}]
            }),
        );
        let mut player = Player::default();
        player.loaded_snapshot[0] = Some(amp_core::Track {
            path: "generated.wav".into(),
            title: "Generated".into(),
            preparation,
        });
        let ctx = egui::Context::default();
        let draw = |player: &mut Player| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280., 800.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    player.deck_card_section_bar(ui, 0, false, false);
                    player.waveform_section_countdowns(ui, 30.);
                    ui.horizontal(|ui| {
                        for size in [110., 170., 240.] {
                            player.rack_platter(ui, 0, size);
                        }
                    });
                },
            );
            let text = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" | ");
            output.textures_delta.clear();
            text
        };
        let text = draw(&mut player);
        assert!(text.contains("≈10 bars"), "{text}");
        assert_eq!(text.matches("≈10 left").count(), 5, "{text}");
        let p = &mut player.loaded_snapshot[0].as_mut().unwrap().preparation;
        p.extensions.insert(
            amp_core::beat_timeline::FIELD.into(),
            serde_json::json!({
                "version":99,"reviewed":true,"source_sha256":"a".repeat(64),
                "grid":{"duration":20.,"beats":[0.,1.,2.,3.,4.],"downbeats":[0.,2.,4.]}
            }),
        );
        for version in [99, 1] {
            player.loaded_snapshot[0]
                .as_mut()
                .unwrap()
                .preparation
                .extensions
                .get_mut(amp_core::beat_timeline::FIELD)
                .unwrap()["version"] = version.into();
            let text = draw(&mut player);
            assert!(text.contains("0:20 left"), "{text}");
            assert!(!text.contains("≈"), "{text}");
            assert_eq!(text.matches("0:20 left").count(), 5, "{text}");
        }
        let p = &mut player.loaded_snapshot[0].as_mut().unwrap().preparation;
        p.extensions
            .get_mut(amp_core::beat_timeline::FIELD)
            .unwrap()["grid"] = serde_json::json!({
            "duration":20.,"beats":(0..=40).map(|i|i as f64 * 0.5).collect::<Vec<_>>(),
            "downbeats":(0..=10).map(|i|i as f64 * 2.).collect::<Vec<_>>()
        });
        let text = draw(&mut player);
        assert!(text.contains("10.0 bars · 10.0 left"), "{text}");
        assert_eq!(text.matches("10.0 left").count(), 5, "{text}");
        player.loaded_snapshot[0]
            .as_mut()
            .unwrap()
            .preparation
            .extensions
            .get_mut("energy_profile")
            .unwrap()["sections"][0]["end"] = 19.0.into();
        let fractional = draw(&mut player);
        assert_eq!(fractional.matches("9.5 left").count(), 5, "{fractional}");
        player.loaded_snapshot[0]
            .as_mut()
            .unwrap()
            .preparation
            .extensions
            .get_mut("energy_profile")
            .unwrap()["sections"][0]["end"] = 18.0.into();
        assert_eq!(
            player.section_countdown_readout(0, 17.),
            Some(("Verse".into(), "9.0 bars · 0.5 left".into()))
        );
        assert!(player.section_countdown_readout(0, 18.).is_none());
        assert!(player.section_countdown_readout(0, f64::NAN).is_none());
        assert!(
            serde_json::to_value(&player.rack)
                .unwrap()
                .get("timing_cache")
                .is_none()
        );
    }
}
