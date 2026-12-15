//! Graphite DJ cards use the existing transport, scratch, cue and mixer actions.
use super::*;
use super::{center_mixer, deck_card};
fn panel(ui: &egui::Ui, color: Option<egui::Color32>) -> egui::Frame {
    egui::Frame::new()
        .fill(ui.visuals().panel_fill)
        .stroke(egui::Stroke::new(
            if color.is_some() { 1.5 } else { 1. },
            color.unwrap_or(ui.visuals().widgets.noninteractive.bg_stroke.color),
        ))
        .corner_radius(12)
        .inner_margin(10)
}
fn tool_key(deck: usize) -> egui::Id {
    egui::Id::unique(("card-deck-tools-open", deck))
}

fn remember_compact_mixer_minimum(ui: &egui::Ui, deck: usize, strip: egui::Rect, height: f32) {
    let rack_top = ui
        .ctx()
        .data(|data| data.get_temp::<f32>(egui::Id::unique("rack-content-top")))
        .unwrap_or(strip.top());
    // Keep actual label/reset rows plus usable thumb travel. The browser
    // divider must reserve this on EQ/Stems pages as well as the Deck page.
    let travel = (height - 48.).max(24.);
    let required = strip.bottom() - rack_top - travel + 24. + 12.;
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            egui::Id::unique(("compact-mixer-required-height", deck)),
            required,
        );
    });
}

struct ControlsBudget {
    key: egui::Id,
    deck: usize,
    samples: bool,
    width: f32,
    fader_height: f32,
    fader_viewport: f32,
}
impl ControlsBudget {
    fn for_deck(ui: &egui::Ui, deck: usize, height: f32, compact: bool) -> Self {
        let samples = ui
            .ctx()
            .data(|data| data.get_temp::<bool>(egui::Id::unique(("card-pad-bank-sampler", deck))))
            .unwrap_or(false);
        let key = egui::Id::unique(("deck-control-measurements", deck, samples, compact));
        let estimated_pads = if samples {
            3. * 30. + 2. * ui.spacing().interact_size.y
        } else {
            2. * 40. + ui.spacing().interact_size.y
        } + 4. * ui.spacing().item_spacing.y;
        let (pad_height, overhead) = ui
            .ctx()
            .data(|data| data.get_temp::<(f32, f32, f32)>(key))
            .filter(|(width, _, _)| *width == ui.available_width())
            .map(|(_, pads, overhead)| (pads, overhead))
            .unwrap_or((estimated_pads, 0.));
        let fader_viewport =
            (height - pad_height - ui.spacing().item_spacing.y).max(ui.spacing().interact_size.y);
        // Existing readable labels and minimum thumb travel remain intact.
        // Short cards scroll; larger cards give all remaining height to faders.
        let minimum = if compact { 48. } else { 78. } + 24.;
        Self {
            key,
            deck,
            samples,
            width: ui.available_width(),
            fader_height: (fader_viewport - overhead).max(minimum),
            fader_viewport,
        }
    }
    fn record(&self, ui: &egui::Ui, fader_height: f32, pad_height: f32) {
        let samples = ui
            .ctx()
            .data(|data| {
                data.get_temp::<bool>(egui::Id::unique(("card-pad-bank-sampler", self.deck)))
            })
            .unwrap_or(false);
        if samples == self.samples {
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    self.key,
                    (self.width, pad_height, fader_height - self.fader_height),
                )
            });
        }
    }
}

fn card_stem_control(
    ui: &mut egui::Ui,
    controls: Option<&mixer::Controls>,
    deck: usize,
    stem: usize,
    label: &str,
) -> (egui::Response, f32) {
    let enabled = controls.is_some_and(|c| c.stem_controls_available(deck));
    let mut value = controls.map_or(0., |c| {
        f32::from_bits(c.stem_knobs[deck][stem].load(Relaxed))
    });
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            dj_mixer::fader(ui, label, &mut value, -1. ..=1., 0., "%", accent(deck))
        })
        .inner
        .on_hover_text("Drag to reduce or boost this stem; right-click to reset. All stems at 0 stop separation.")
        .on_disabled_hover_text("Load a song with the stem module installed.");
    (response, value)
}
impl Player {
    pub(super) fn card_open_tools(&self, ctx: &egui::Context, deck: usize, tab: u8) {
        ctx.data_mut(|d| {
            d.insert_temp(tool_key(deck), true);
            d.insert_temp(tool_key(deck).with("tab"), tab);
        });
    }
    pub(super) fn card_tool_windows(&mut self, ctx: &egui::Context) {
        for (deck, name) in NAMES.iter().enumerate() {
            let mut open = ctx
                .data(|d| d.get_temp::<bool>(tool_key(deck)))
                .unwrap_or(false);
            if !open {
                continue;
            }
            let mut tab = ctx
                .data(|d| d.get_temp::<u8>(tool_key(deck).with("tab")))
                .unwrap_or(0);
            egui::Window::new(format!("{name} · Deck controls"))
                .id(tool_key(deck).with("window"))
                .open(&mut open)
                .default_width(380.)
                .max_height((ctx.content_rect().height() - 90.).max(240.))
                .vscroll(true)
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                self.selected.is_some(),
                                egui::Button::new("Load selected song"),
                            )
                            .clicked()
                            && let Some(index) = self.selected
                        {
                            self.load_deck(deck, index, false);
                        }
                        let response = ui.button("Loop");
                        self.held_loop_button(ui, deck, response);
                        if ui.button("Sync").clicked() {
                            self.sync_deck(deck);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (value, label) in [
                            (0, "Mixer"),
                            (1, "Stems"),
                            (2, "Sampler / Cue Deck"),
                            (3, "Advanced"),
                        ] {
                            let response = ui.selectable_value(&mut tab, value, label);
                            #[cfg(test)]
                            ui.ctx().data_mut(|data| {
                                data.insert_temp(
                                    egui::Id::unique(("card-tool-tab", deck, value)),
                                    (response.rect, ui.layer_id()),
                                )
                            });
                            #[cfg(not(test))]
                            let _ = response;
                        }
                    });
                    ui.separator();
                    match tab {
                        1 => self.rack_stem_preparation(ui, deck),
                        2 => self.side_panel(ui, deck % 2, ui.available_width(), 450., true),
                        3 => {
                            ui.strong("All eight hot cues");
                            self.main_hot_cues_count(ui, deck, accent(deck), 8);
                            ui.separator();
                            self.strip_options(ui, deck);
                            ui.separator();
                            self.rack_deck_controls(ui, deck, 320.);
                        }
                        _ => self.rack_deck_controls(ui, deck, 320.),
                    }
                });
            ctx.data_mut(|d| {
                d.insert_temp(tool_key(deck), open);
                d.insert_temp(tool_key(deck).with("tab"), tab);
            });
        }
    }
    // LIVE is an explicit manual takeover, never a transport toggle.
    pub(super) fn make_deck_live(&mut self, deck: usize) {
        if deck >= NAMES.len() {
            self.status = "Choose a valid deck".into();
            return;
        }
        let cleanup = self.run.live_takeover_cleanup();
        let result = self.ensure_audio().and_then(|_| {
            self.audio
                .as_ref()
                .unwrap()
                .select_live_with_cleanup(deck, cleanup)
        });
        match result {
            Ok(()) => {
                self.run.finish_live_takeover();
                self.auto = false;
                self.rack.live[deck % 2] = deck;
                self.status = format!(
                    "{} live · manual mixing · playing decks keep running",
                    NAMES[deck]
                );
            }
            Err(error) => self.status = error,
        }
    }
    fn card_dislike_button(&mut self, ui: &mut egui::Ui, deck: usize) {
        let dislike = ui.add_enabled(
            self.can_dislike_deck(deck),
            egui::Button::new("")
                .min_size(egui::vec2(32., 32.))
                .corner_radius(255),
        );
        icons::draw(
            ui,
            dislike.rect,
            icons::Icon::Dislike,
            if dislike.enabled() {
                ui.visuals().error_fg_color
            } else {
                ui.visuals().weak_text_color()
            },
        );
        dislike.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, dislike.enabled(), "Dislike")
        });
        if dislike
            .on_hover_text("Remove this deck’s song from the playback playlist, keep the music file, and mix next immediately. Load a playback playlist first.").clicked() {
            self.dislike_deck(deck);
        }
        self.deck_advisory_button(ui, deck);
    }
    pub(super) fn card_clear_button(&mut self, ui: &mut egui::Ui, deck: usize) {
        let loaded = self.loaded[deck].is_some()
            || self.loaded_snapshot[deck].is_some()
            || self.pending_load[deck].is_some();
        let glyph_size = ui
            .style()
            .text_styles
            .get(&egui::TextStyle::Button)
            .map_or(14., |font| font.size)
            * 4.;
        // Draw only the visible cross: a font's em box reserves large blank ascenders.
        let icon_size = (glyph_size * 0.42).max(16.);
        let response = ui
            .add_enabled_ui(loaded, |ui| {
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(icon_size + 6., icon_size + 6.),
                    egui::Sense::click(),
                );
                let visuals = ui.style().interact(&response);
                ui.painter().rect(
                    rect,
                    visuals.corner_radius,
                    visuals.weak_bg_fill,
                    if response.has_focus() {
                        ui.visuals().selection.stroke
                    } else {
                        visuals.bg_stroke
                    },
                    egui::StrokeKind::Inside,
                );
                let red = egui::Color32::from_rgb(255, 60, 70);
                let stroke =
                    egui::Stroke::new(3.5, if loaded { red } else { red.gamma_multiply(0.4) });
                let offset = egui::vec2(icon_size * 0.5, icon_size * 0.5);
                ui.painter()
                    .line_segment([rect.center() - offset, rect.center() + offset], stroke);
                let other = egui::vec2(offset.x, -offset.y);
                ui.painter()
                    .line_segment([rect.center() - other, rect.center() + other], stroke);
                response
            })
            .inner
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!(
                "Clear {} · stop and unload this track",
                NAMES[deck]
            ));
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, loaded, format!("Clear {}", NAMES[deck]))
        });
        if response.clicked() {
            self.clear_deck(deck);
        }
    }
    fn card_live_button(&mut self, ui: &mut egui::Ui, deck: usize) {
        let live = self.pair()[deck % 2] == deck;
        let response = ui.add_sized([68., 26.], egui::Button::new(
            egui::RichText::new(if live { "On Deck" } else { "To Deck" }).strong().color(if live { egui::Color32::BLACK } else { accent(deck) }))
            .fill(if live { accent(deck) } else { ui.visuals().widgets.inactive.bg_fill }))
            .on_hover_text("Show this quick track on its main jog wheel and mixer side. Keeps its position and transport; other tracks keep playing.");
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                format!(
                    "{} Load to main deck{}",
                    NAMES[deck],
                    if live { " · assigned" } else { "" }
                ),
            )
        });
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(("deck-live-button", deck)),
                (response.rect, ui.layer_id()),
            )
        });
        if response.clicked() && !live {
            self.make_deck_live(deck);
        }
    }
    pub(super) fn card_rack(&mut self, ui: &mut egui::Ui, height: f32) {
        let rack_top = ui.next_widget_position().y;
        ui.ctx()
            .data_mut(|data| data.insert_temp(egui::Id::unique("rack-content-top"), rack_top));
        if self.rack.six && ui.available_width() < 600. {
            egui::ScrollArea::horizontal()
                .id_salt("quick-slots-rack-overflow")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_min_width(600.);
                    self.card_narrow_rack(ui, height);
                });
            return;
        }
        if ui.available_width() < if self.rack.six { 1100. } else { 950. } {
            self.card_narrow_rack(ui, height);
            return;
        }
        let available = (ui.available_width() - 40.).max(1.);
        let total = available;
        let gap = 8.;
        // The centre mixer only appears with the full deck cards; otherwise EQ
        // and volume would show twice (in the compact cards and the mixer).
        // Judge by what is actually visible: with a tall library the rack
        // scrolls, and the full cards need their whole height on screen.
        let visible = height.min(ui.clip_rect().bottom() - ui.cursor().top());
        let full_mixer = total >= center_mixer::CENTER_MIXER_MIN_WIDTH
            && visible >= deck_card::FULL_DECK_MIN_HEIGHT;
        ui.ctx()
            .data_mut(|d| d.insert_temp(center_mixer::center_mixer_key(), full_mixer));
        let center = if full_mixer {
            (total * 0.16).clamp(220., 300.)
        } else if total < 1250. {
            94.
        } else {
            108.
        };
        let budget = (total - center - 2. * 300. - gap * 6. - 20.).max(296.);
        let maximum_bank = (budget - 148.).max(148.);
        let mut banks = if self.rack.six {
            self.rack
                .strip_ratios
                .map(|r| (total * r).clamp(148., maximum_bank))
        } else {
            [0.; 2]
        };
        if banks.iter().sum::<f32>() > budget {
            let excess_room = (banks.iter().sum::<f32>() - 296.).max(1.);
            let scale = ((budget - 296.) / excess_room).clamp(0., 1.);
            banks = banks.map(|bank| 148. + (bank - 148.) * scale);
        }
        let rendered_banks = banks;
        let main = ((total
            - banks.iter().sum::<f32>()
            - center
            - gap * if self.rack.six { 6. } else { 2. }
            - if self.rack.six { 20. } else { 0. })
            / 2.)
            .max(260.);
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("native-dj-card-layout"), true));
        ui.spacing_mut().item_spacing.x = gap;
        ui.horizontal_top(|ui| {
            if available > total {
                ui.add_space((available - total) / 2.);
            }
            if self.rack.six {
                self.card_auxiliary(ui, banks[0], height, 0);
                window_layout::splitter(
                    ui,
                    "dj-deck-left-divider",
                    &mut banks[0],
                    148. ..=(budget - rendered_banks[1]).max(148.),
                    true,
                    1.,
                    height,
                );
            }
            let a = self.rack.live[0];
            let b = self.rack.live[1];
            let full_cards = full_mixer;
            ui.push_id(("live-jog", a), |ui| {
                if full_cards {
                    self.card_main_deck_full(ui, a, main, height)
                } else {
                    self.card_main_deck(ui, a, main, height)
                }
            });
            if full_mixer {
                self.card_center_mixer(ui, center, height);
            } else {
                self.card_crossfader(ui, center, height);
            }
            ui.push_id(("live-jog", b), |ui| {
                if full_cards {
                    self.card_main_deck_full(ui, b, main, height)
                } else {
                    self.card_main_deck(ui, b, main, height)
                }
            });
            if self.rack.six {
                let right_maximum = (budget - banks[0]).max(148.);
                window_layout::splitter(
                    ui,
                    "dj-deck-right-divider",
                    &mut banks[1],
                    148. ..=right_maximum,
                    true,
                    -1.,
                    height,
                );
                self.card_auxiliary(ui, banks[1], height, 1);
            }
        });
        if self.rack.six {
            for side in 0..2 {
                if (banks[side] - rendered_banks[side]).abs() > 0.01 {
                    self.rack.strip_ratios[side] = banks[side] / total;
                }
            }
        }
    }
    // A/B remain side by side. Narrow windows move the mixer below them and
    // reflow the auxiliary controls under their own side, without changing IDs.
    fn card_narrow_rack(&mut self, ui: &mut egui::Ui, height: f32) {
        ui.ctx()
            .data_mut(|d| d.insert_temp(center_mixer::center_mixer_key(), false));
        let gap = 8.;
        let width = (ui.available_width() - 24.).max(1.);
        let main = (width - gap) / 2.;
        let short_native = (ui
            .ctx()
            .layer_transform_to_global(ui.layer_id())
            .unwrap_or_default()
            * ui.clip_rect())
        .height()
            < 760.;
        let auxiliary_height = if self.rack.six { 130. } else { 0. };
        let main_height = (height - 56. - auxiliary_height - if self.rack.six { 12. } else { 6. })
            .max(if short_native { 224. } else { 244. });
        ui.spacing_mut().item_spacing.x = gap;
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("native-dj-card-layout"), true));
        self.card_narrow_crossfader(ui, width);
        ui.horizontal_top(|ui| {
            for d in self.rack.live {
                ui.push_id(("live-jog", d), |ui| {
                    self.card_main_deck(ui, d, main, main_height)
                });
            }
        });
        if self.rack.six {
            ui.horizontal_top(|ui| {
                self.card_auxiliary_row(ui, main, 0);
                self.card_auxiliary_row(ui, main, 1);
            });
        }
    }
    fn card_auxiliary_row(&mut self, ui: &mut egui::Ui, width: f32, side: usize) {
        let slot_width = (width - 12.) / 3.;
        ui.allocate_ui_with_layout(
            egui::vec2(width, 130.),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                for deck in (side..6).step_by(2) {
                    ui.push_id(("quick-slot", deck), |ui| {
                        self.card_quick_track(ui, deck, slot_width, 130.)
                    });
                }
            },
        );
    }
    fn card_narrow_crossfader(&mut self, ui: &mut egui::Ui, width: f32) {
        let pair = self.pair();
        let short_native = (ui
            .ctx()
            .layer_transform_to_global(ui.layer_id())
            .unwrap_or_default()
            * ui.clip_rect())
        .height()
            < 760.;
        let frame = panel(ui, None)
            .inner_margin(egui::Margin::symmetric(
                10,
                if short_native { 1 } else { 10 },
            ))
            .show(ui, |ui| {
                ui.set_width(width - 24.);
                ui.horizontal(|ui| {
                    ui.colored_label(
                        spectrum_color(pair[0], self.rack.spectrum_palette),
                        NAMES[pair[0]],
                    );
                    ui.spacing_mut().slider_width = (width - 420.).max(140.);
                    if ui
                        .add(egui::Slider::new(&mut self.fader, 0. ..=1.).show_value(false))
                        .changed()
                        && let Some(audio) = &self.audio
                    {
                        self.run.cancel_automation();
                        audio.set_fader(self.fader);
                    }
                    ui.colored_label(
                        spectrum_color(pair[1], self.rack.spectrum_palette),
                        NAMES[pair[1]],
                    );
                    let fade = ui.add_sized(
                        [62., 32.],
                        egui::Button::new(
                            egui::RichText::new("Auto")
                                .strong()
                                .color(egui::Color32::BLACK),
                        )
                        .fill(ORANGE),
                    );
                    #[cfg(test)]
                    ui.ctx().data_mut(|data| {
                        data.insert_temp(
                            egui::Id::unique("dj-auto-fade-bounds").with("screen"),
                            (fade.rect, ui.layer_id()),
                        )
                    });
                    if fade.clicked() {
                        self.auto_crossfade();
                    }
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.fade_seconds)
                                .range(0.5..=30.)
                                .speed(0.5)
                                .suffix("s"),
                        )
                        .changed()
                    {
                        let _ = crossfade_settings::save(self.fade_seconds);
                    }
                    let headphones = ui.add_sized([32., 32.], egui::Button::new(""));
                    icons::draw(
                        ui,
                        egui::Rect::from_center_size(
                            headphones.rect.center(),
                            egui::vec2(22., 22.),
                        ),
                        icons::Icon::Headphones,
                        skin::foreground(ui),
                    );
                    headphones.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Headphones")
                    });
                    if headphones
                        .on_hover_text("Headphones · choose private cue output")
                        .clicked()
                    {
                        ui.ctx().data_mut(|data| {
                            data.insert_temp(egui::Id::unique("card-headphones-open"), true)
                        });
                    }
                });
            });
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique("narrow-crossfader-extent"),
                (frame.response.rect, frame.response.layer_id),
            )
        });
        #[cfg(not(test))]
        let _ = frame;
        self.card_headphones_window(ui.ctx());
    }
    pub(crate) fn card_view_tools(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.rack.six, false, "A / B main");
            ui.selectable_value(&mut self.rack.six, true, "6 quick tracks");
            ui.separator();
            for (label, tab) in [
                ("Effects", 0),
                ("Stems", 1),
                ("Controls", 0),
                ("Advanced", 3),
            ] {
                ui.menu_button(label, |ui| {
                    for side in 0..2 {
                        let deck = self.rack.live[side];
                        if ui.button(format!("{} · {label}", NAMES[deck])).clicked() {
                            self.card_open_tools(ui.ctx(), deck, tab);
                            ui.close();
                        }
                    }
                });
            }
        });
    }
    fn card_auxiliary(&mut self, ui: &mut egui::Ui, width: f32, height: f32, side: usize) {
        ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.y = 8.;
                let slot_height = ((height - 22.) / 3.).max(126.);
                for deck in (side..6).step_by(2) {
                    ui.push_id(("quick-slot", deck), |ui| {
                        self.card_quick_track(ui, deck, width, slot_height)
                    });
                }
            },
        );
    }
    fn card_quick_track(&mut self, ui: &mut egui::Ui, deck: usize, width: f32, height: f32) {
        let selected = self.rack.live[deck % 2] == deck;
        let frame = panel(ui, selected.then(|| accent(deck)))
            .inner_margin(6)
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width((width - 14.).max(112.));
                    ui.set_min_height(height - 14.);
                    ui.spacing_mut().item_spacing = egui::vec2(3., 3.);
                    ui.spacing_mut().button_padding = egui::vec2(3., 2.);
                    ui.spacing_mut().interact_size.y = 26.;
                    ui.horizontal(|ui| {
                        ui.strong(
                            egui::RichText::new(NAMES[deck])
                                .color(spectrum_color(deck, self.rack.spectrum_palette)),
                        );
                        self.card_live_button(ui, deck);
                        ui.menu_button("···", |ui| {
                            if ui
                                .add_enabled(
                                    self.selected.is_some(),
                                    egui::Button::new("Load selected song into slot"),
                                )
                                .clicked()
                                && let Some(index) = self.selected
                            {
                                self.load_deck(deck, index, false);
                                ui.close();
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        self.card_clear_button(ui, deck);
                        crate::scrolling_text::show(
                            ui,
                            ("quick-title", deck),
                            self.title(deck),
                            ui.available_width(),
                            egui::FontId::proportional(14.),
                            spectrum_color(deck, self.rack.spectrum_palette),
                        );
                    });
                    let position = self.audio.as_ref().map_or(0., |audio| {
                        if self.loaded_track(deck).is_some() {
                            audio.source_position(deck)
                        } else {
                            0.
                        }
                    });
                    ui.small(format!(
                        "{:02}:{:02}",
                        (position / 60.) as u64,
                        position as u64 % 60
                    ));
                    // Room for the headphone cue button, shared with the main deck.
                    let control_width = ((width - 20. - 36.) / 3.).max(30.);
                    ui.horizontal(|ui| {
                        let play = transport_button(
                            ui,
                            deck,
                            self.playing[deck],
                            egui::vec2(control_width, 32.),
                        );
                        if play.clicked() {
                            self.toggle_deck(deck);
                        }
                        let sync = ui
                            .add_sized([control_width, 32.], egui::Button::new("Sync"))
                            .on_hover_text(
                                "Match this deck’s tempo and beat position to the other live deck",
                            );
                        if sync.clicked() {
                            self.sync_deck(deck);
                        }
                        let loop_button =
                            ui.add_sized([control_width, 32.], egui::Button::new("Loop"));
                        self.held_loop_button(ui, deck, loop_button.clone());
                        // The main deck owns the test bounds for its phones button.
                        #[cfg(test)]
                        let main_phones = ui.ctx().data(|data| {
                            data.get_temp::<egui::Rect>(egui::Id::unique((
                                "deck-phones-bounds",
                                deck,
                            )))
                        });
                        self.deck_headphones_button(ui, deck);
                        #[cfg(test)]
                        ui.ctx().data_mut(|data| {
                            let key = egui::Id::unique(("deck-phones-bounds", deck));
                            match main_phones {
                                Some(rect) => {
                                    data.insert_temp(key, rect);
                                }
                                None => {
                                    data.remove::<egui::Rect>(key);
                                }
                            }
                        });
                        #[cfg(test)]
                        ui.ctx().data_mut(|data| {
                            for (name, rect) in [
                                ("rack-aux-play", play.rect),
                                ("rack-aux-sync", sync.rect),
                                ("rack-aux-loop", loop_button.rect),
                            ] {
                                data.insert_temp(
                                    egui::Id::unique((name, deck)),
                                    (rect, ui.layer_id()),
                                );
                            }
                        });
                    });
                    if height >= 146. {
                        ui.small("Drop a song here to load");
                    }
                });
            });
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(("rack-strip-drop", deck)),
                (frame.response.interact_rect, frame.response.layer_id),
            );
            data.insert_temp(
                egui::Id::unique(("rack-aux-extent", deck)),
                (frame.response.rect, frame.response.layer_id),
            );
        });
        if let Some(path) = dragdrop::target(&frame.response, accent(deck))
            && let Err(error) = self.safe_load_path(deck, path, None)
        {
            self.status = error;
        }
    }
    fn card_stem_dial(&mut self, ui: &mut egui::Ui, d: usize, stem: usize, label: &str) {
        let (response, value) = card_stem_control(
            ui,
            self.audio.as_ref().map(|a| a.controls.as_ref()),
            d,
            stem,
            label,
        );
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique(("card-stem-knob", d, stem)), response.rect)
        });
        if response.changed()
            && let Some(audio) = &self.audio
        {
            if self.pair().contains(&d) {
                self.run.cancel_effects(audio);
            }
            let mut knobs = std::array::from_fn(|i| {
                f32::from_bits(audio.controls.stem_knobs[d][i].load(Relaxed))
            });
            knobs[stem] = value;
            for (i, gain) in amp_core::stem_mix::gains(knobs).into_iter().enumerate() {
                audio.controls.stem_knobs[d][i].store(knobs[i].to_bits(), Relaxed);
                audio.controls.stem_level[d][i].store(gain.to_bits(), Relaxed);
            }
        }
    }
    pub(super) fn card_transport(&mut self, ui: &mut egui::Ui, d: usize, width: f32, phones: bool) {
        // Mirrored for deck B: CUE/PLAY on each deck's outer edge, headphones
        // next to the mixer.
        let row = if d.is_multiple_of(2) {
            egui::Layout::left_to_right(egui::Align::Center)
        } else {
            egui::Layout::right_to_left(egui::Align::Center)
        };
        // Same sizing as `horizontal`: one row tall, not the whole card.
        let size = egui::vec2(
            ui.available_size_before_wrap().x,
            ui.spacing().interact_size.y,
        );
        let transport = ui.allocate_ui_with_layout(size, row, |ui| {
            if phones {
                ui.spacing_mut().item_spacing.x = 3.;
                ui.spacing_mut().button_padding.x = 2.;
            }
            let button = ((width
                - ui.spacing().item_spacing.x * if phones { 4. } else { 3. }
                - if phones { 32. } else { 0. })
                / 4.)
                .max(25.);
            let cue = skin::deck_button(ui, "CUE", accent(d), button, false)
                .on_hover_text("Return to the prepared cue IN and pause");
            #[cfg(test)]
            {
                let transform = ui
                    .ctx()
                    .layer_transform_to_global(ui.layer_id())
                    .unwrap_or_default();
                ui.ctx().data_mut(|data| {
                    data.insert_temp(
                        egui::Id::unique(("deck-cue-bounds", d)),
                        transform * cue.rect,
                    );
                });
            }
            if cue.clicked() {
                self.recue_deck(d);
            }
            if transport_button(ui, d, self.playing[d], egui::vec2(button, 38.)).clicked() {
                self.toggle_deck(d);
            }
            if skin::deck_button(ui, "SYNC", accent(d), button, false)
                .on_hover_text("Match this deck’s tempo and beat position to the other live deck")
                .clicked()
            {
                self.sync_deck(d);
            }
            let response = skin::deck_button(ui, "LOOP", accent(d), button, false);
            self.held_loop_button(ui, d, response);
            if phones {
                self.deck_headphones_button(ui, d);
            }
        });
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(("dj-transport", d)).with("screen"),
                (transport.response.rect, ui.layer_id()),
            )
        });
        #[cfg(not(test))]
        let _ = transport;
    }
    fn card_tempo_value(&mut self, ui: &mut egui::Ui, d: usize) {
        let response = ui
            .add(
                egui::DragValue::new(&mut self.pitch[d])
                    .speed(0.1)
                    .range(-16. ..=16.)
                    .suffix("%"),
            )
            .on_hover_text("Pitch · tempo adjustment (%)");
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(("card-pitch-visible", d)),
                (response.rect, ui.clip_rect()),
            )
        });
        if response.changed()
            && let Some(audio) = &self.audio
        {
            let _ = audio.sync(d, false);
            audio.set_rate(d, 1. + self.pitch[d] / 100.);
        }
    }
    fn card_tempo(&mut self, ui: &mut egui::Ui, d: usize) {
        ui.horizontal(|ui| {
            ui.small("Pitch");
            self.card_tempo_value(ui, d);
        });
    }
    pub(super) fn card_restore_samples(&mut self, d: usize) {
        if d.is_multiple_of(2) {
            if !self.sampler.started {
                self.sampler.started = true;
                if self.sampler.has_saved() && self.ensure_audio().is_ok() {
                    self.sampler.restore();
                }
            }
        } else if !self.right_sampler.started {
            self.right_sampler.started = true;
            if self.right_sampler.has_saved() && self.ensure_right_samples().is_ok() {
                self.right_sampler.restore();
            }
        }
    }
    fn card_fader_strip(&mut self, ui: &mut egui::Ui, d: usize, compact: bool, height: f32) {
        let mode_key = egui::Id::unique(("card-knob-mode-stems", d));
        let mut stems = ui
            .ctx()
            .data(|data| data.get_temp::<bool>(mode_key))
            .unwrap_or(true);
        if !compact && center_mixer::center_mixer_active(ui.ctx()) {
            // EQ and volume live in the centre mixer: the deck keeps stems + filter.
            self.card_stem_filter_strip(ui, d, height);
            return;
        }
        if !compact {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut stems, false, "EQ")
                    .on_hover_text("Show low, mid and high equalizer faders");
                ui.selectable_value(&mut stems, true, "Stems")
                    .on_hover_text("Show vocal, drum/beat and instrument stem faders");
                if ui
                    .small_button("Stem settings")
                    .on_hover_text(
                        "Open separation quality and stem preparation settings for this deck",
                    )
                    .clicked()
                {
                    self.card_open_tools(ui.ctx(), d, 1);
                }
                if !compact {
                    self.card_dislike_button(ui, d);
                    self.deck_headphones_button(ui, d);
                }
                if stems && let Some(audio) = &self.audio {
                    let knobs = std::array::from_fn(|i| {
                        f32::from_bits(audio.controls.stem_knobs[d][i].load(Relaxed))
                    });
                    ui.small(if !amp_core::stem_mix::changed(knobs) {
                        "Idle"
                    } else if audio.controls.stems_loaded[d].load(Relaxed) {
                        "Active"
                    } else {
                        "Preparing…"
                    });
                }
            });
        }
        ui.ctx().data_mut(|data| data.insert_temp(mode_key, stems));
        #[cfg(test)]
        let fader_labels = if stems {
            ["VOC", "BEAT", "INST", "FILTER", "VOLUME", "PHONES"]
        } else {
            ["LOW", "MID", "HIGH", "FILTER", "VOLUME", "PHONES"]
        };
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            for label in fader_labels {
                data.remove::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                    "visible-mixer-fader",
                    label,
                )));
            }
        });
        let knobs = ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 1.;
            ui.spacing_mut().slider_width = (height - if compact { 48. } else { 78. }).max(24.);
            // Deck B mirrors deck A's fader order (stems on the outer edge).
            let mirror = !d.is_multiple_of(2);
            let col = |i: usize| if mirror { 5 - i } else { i };
            ui.columns(6, |columns| {
                for (band, label) in [(0, "LOW"), (1, "MID"), (2, "HIGH")] {
                    columns[col(band)].vertical_centered(|ui| {
                        ui.spacing_mut().interact_size.y = 34.;
                        if stems {
                            let (stem, label) = [(0, "VOC"), (2, "BEAT"), (1, "INST")][band];
                            self.card_stem_dial(ui, d, stem, label);
                            return;
                        }
                        if dj_mixer::fader(
                            ui,
                            label,
                            &mut self.eq[d][band],
                            -24. ..=12.,
                            0.,
                            "dB",
                            accent(d),
                        )
                        .changed()
                            && let Some(audio) = &self.audio
                        {
                            if self.pair().contains(&d) {
                                self.run.cancel_effects(audio);
                            }
                            audio.set_eq(d, band, self.eq[d][band]);
                        }
                    });
                }
                columns[col(3)].vertical_centered(|ui| {
                    ui.spacing_mut().interact_size.y = 34.;
                    if self.mixer_panel.filter_fader(ui, d, accent(d))
                        && let Some(audio) = &self.audio
                    {
                        if self.pair().contains(&d) {
                            self.run.cancel_effects(audio);
                        }
                        self.mixer_panel.apply(audio);
                    }
                });
                columns[col(4)].vertical_centered(|ui| {
                    if dj_mixer::fader(
                        ui,
                        "VOLUME",
                        &mut self.channel_gain[d],
                        0. ..=1.,
                        1.,
                        "%",
                        accent(d),
                    )
                    .changed()
                        && let Some(audio) = &self.audio
                    {
                        audio.set_gain(d, self.channel_gain[d]);
                    }
                });
                columns[col(5)].vertical_centered(|ui| {
                    if self.mixer_panel.phones_fader(ui, accent(d))
                        && let Some(audio) = &self.audio
                    {
                        self.mixer_panel.apply(audio);
                    }
                });
            });
        });
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            for label in fader_labels {
                if let Some((rect, clip)) = data.get_temp::<(egui::Rect, egui::Rect)>(
                    egui::Id::unique(("visible-mixer-fader", label)),
                ) {
                    data.insert_temp(
                        egui::Id::unique(("startup-deck-fader", d, label)),
                        (rect, clip, ui.layer_id()),
                    );
                }
            }
        });
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique(("rack-knobs", d)), knobs.response.rect);
            data.insert_temp(
                egui::Id::unique(("rack-knobs", d)).with("screen"),
                (knobs.response.rect, ui.layer_id()),
            );
        });
        #[cfg(not(test))]
        let _ = knobs;
        ui.separator();
    }
    pub(super) fn card_stem_filter_strip(&mut self, ui: &mut egui::Ui, d: usize, height: f32) {
        let row = if d.is_multiple_of(2) {
            egui::Layout::left_to_right(egui::Align::Center)
        } else {
            egui::Layout::right_to_left(egui::Align::Center)
        };
        let size = egui::vec2(
            ui.available_size_before_wrap().x,
            ui.spacing().interact_size.y,
        );
        ui.allocate_ui_with_layout(size, row, |ui| {
            ui.small("STEMS");
            if ui
                .small_button("Stem settings")
                .on_hover_text(
                    "Open separation quality and stem preparation settings for this deck",
                )
                .clicked()
            {
                self.card_open_tools(ui.ctx(), d, 1);
            }
            if let Some(audio) = &self.audio {
                let knobs = std::array::from_fn(|i| {
                    f32::from_bits(audio.controls.stem_knobs[d][i].load(Relaxed))
                });
                ui.small(if !amp_core::stem_mix::changed(knobs) {
                    "Idle"
                } else if audio.controls.stems_loaded[d].load(Relaxed) {
                    "Active"
                } else {
                    "Preparing…"
                });
            }
        });
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            for label in ["VOC", "BEAT", "INST", "FILTER"] {
                data.remove::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                    "visible-mixer-fader",
                    label,
                )));
            }
        });
        let knobs = ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 1.;
            ui.spacing_mut().slider_width = (height - 78.).max(24.);
            let mirror = !d.is_multiple_of(2);
            let col = |i: usize| if mirror { 3 - i } else { i };
            ui.columns(4, |columns| {
                for (slot, (stem, label)) in [(0, "VOC"), (2, "BEAT"), (1, "INST")]
                    .into_iter()
                    .enumerate()
                {
                    columns[col(slot)].vertical_centered(|ui| {
                        ui.spacing_mut().interact_size.y = 34.;
                        self.card_stem_dial(ui, d, stem, label);
                    });
                }
                columns[col(3)].vertical_centered(|ui| {
                    ui.spacing_mut().interact_size.y = 34.;
                    if self.mixer_panel.filter_fader(ui, d, accent(d))
                        && let Some(audio) = &self.audio
                    {
                        if self.pair().contains(&d) {
                            self.run.cancel_effects(audio);
                        }
                        self.mixer_panel.apply(audio);
                    }
                });
            });
        });
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            for label in ["VOC", "BEAT", "INST", "FILTER"] {
                if let Some((rect, clip)) = data.get_temp::<(egui::Rect, egui::Rect)>(
                    egui::Id::unique(("visible-mixer-fader", label)),
                ) {
                    data.insert_temp(
                        egui::Id::unique(("startup-deck-fader", d, label)),
                        (rect, clip, ui.layer_id()),
                    );
                }
            }
            data.insert_temp(egui::Id::unique(("rack-knobs", d)), knobs.response.rect);
            data.insert_temp(
                egui::Id::unique(("rack-knobs", d)).with("screen"),
                (knobs.response.rect, ui.layer_id()),
            );
        });
        #[cfg(not(test))]
        let _ = knobs;
        ui.separator();
    }
    fn card_pad_bank(&mut self, ui: &mut egui::Ui, d: usize, compact: bool) {
        let bank = ui.scope(|ui| {
            let key = egui::Id::unique(("card-pad-bank-sampler", d));
            let mut samples = ui
                .ctx()
                .data(|data| data.get_temp::<bool>(key))
                .unwrap_or(false);
            if !compact {
                ui.horizontal_wrapped(|ui| {
                    ui.small(if samples {
                        "SAMPLER"
                    } else {
                        "HOT CUES · 1–8"
                    });
                    let toggle = ui.selectable_label(samples, "Sampler / Cue").on_hover_text(
                        "Switch this deck’s eight pads between hot cues and sampler sounds",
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
                        samples = !samples;
                    }
                    if ui
                        .small_button("More / Cue Deck")
                        .on_hover_text(
                            "Open the full cue or sampler editor without replacing this deck",
                        )
                        .clicked()
                    {
                        self.card_open_tools(ui.ctx(), d, if samples { 2 } else { 3 });
                    }
                });
            }
            ui.ctx().data_mut(|data| data.insert_temp(key, samples));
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
                self.main_hot_cues_count_heading(ui, d, accent(d), 8, false);
            }
        });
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
    }
    fn card_identity_platter(
        &mut self,
        ui: &mut egui::Ui,
        d: usize,
        dimensions: (f32, f32, f32),
        modes: (bool, bool),
    ) {
        let (info, wheel, width) = dimensions;
        let (compact_card, short_controls) = modes;
        // Deck B (odd decks) mirrors deck A: platter and pitch sit next to the
        // mixer on both sides, track details on the outer edge.
        let row = if d.is_multiple_of(2) {
            egui::Layout::left_to_right(egui::Align::Min)
        } else {
            egui::Layout::right_to_left(egui::Align::Min)
        };
        // Same sizing as `horizontal_top`: only as tall as its contents.
        let size = egui::vec2(
            ui.available_size_before_wrap().x,
            ui.spacing().interact_size.y,
        );
        ui.allocate_ui_with_layout(size, row, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(info, 0.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(info);
                    // Track details own their natural height. A smaller platter
                    // must not crop pitch/seek controls in a separate viewport.
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(NAMES[d])
                                    .size(22.)
                                    .strong()
                                    .color(spectrum_color(d, self.rack.spectrum_palette)),
                            );
                            ui.colored_label(
                                spectrum_color(d, self.rack.spectrum_palette),
                                if d.is_multiple_of(2) {
                                    "DECK A"
                                } else {
                                    "DECK B"
                                },
                            );
                            if info >= 160.
                                && ui
                                    .small_button("···")
                                    .on_hover_text("Keep deck controls open")
                                    .clicked()
                            {
                                self.card_open_tools(ui.ctx(), d, 0);
                            }
                        });
                        ui.horizontal(|ui| self.card_dislike_button(ui, d));
                        ui.horizontal(|ui| {
                            self.card_clear_button(ui, d);
                            crate::scrolling_text::show(
                                ui,
                                ("main-title", d),
                                self.title(d),
                                ui.available_width(),
                                egui::FontId::proportional(18.),
                                spectrum_color(d, self.rack.spectrum_palette),
                            );
                        });
                        let track = self.loaded_track(d);
                        // Read the artist the same way the Library columns do (manual
                        // value, then embedded tags), so decks and Library agree.
                        let artist_text = track
                            .map(|t| crate::track_columns::cell(t, "artist"))
                            .filter(|a| !a.trim().is_empty());
                        let artist = artist_text.as_deref().unwrap_or("Unknown artist");
                        if width >= 400. {
                            crate::scrolling_text::show(
                                ui,
                                ("main-artist", d),
                                artist,
                                ui.available_width(),
                                egui::FontId::proportional(16.),
                                ui.visuals().text_color(),
                            );
                        }
                        self.manual_mix_key_tempo(ui, d);
                        let position = self.audio.as_ref().map_or(0., |a| {
                            if self.loaded_track(d).is_some() {
                                a.source_position(d)
                            } else {
                                0.
                            }
                        });
                        let duration = self
                            .audio
                            .as_ref()
                            .and_then(|a| a.remaining(d))
                            .map(|r| position + r as f64 * self.deck_rate(d))
                            .or_else(|| {
                                track.and_then(|t| {
                                    t.preparation.analysis.as_ref().map(|a| a.duration)
                                })
                            });
                        let time = |s: f64| {
                            format!(
                                "{:02}:{:02}",
                                (s.max(0.) / 60.) as u64,
                                (s.max(0.) as u64) % 60
                            )
                        };
                        let timing = format!(
                            "{} / {}",
                            time(position),
                            duration.map_or("—:—".into(), time)
                        );
                        self.manual_mix_clock(ui, d, position, duration);
                        if short_controls {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.;
                                ui.small(timing);
                                self.card_tempo_value(ui, d);
                            });
                        } else {
                            ui.small(timing);
                            if compact_card {
                                self.card_tempo(ui, d);
                            }
                        }
                        let mut seek = position as f32;
                        ui.spacing_mut().slider_width = info;
                        let response = ui.add_enabled(
                            duration.is_some(),
                            egui::Slider::new(
                                &mut seek,
                                0. ..=duration.unwrap_or(1.).max(0.01) as f32,
                            )
                            .show_value(false),
                        );
                        if response.drag_stopped() || response.changed() && !response.dragged() {
                            self.mix_to_waveform_section(ui.ctx(), d, seek as f64);
                        }
                        if !compact_card {
                            // Beside the centre mixer the deck's phones button
                            // moves from the fader header into the transport.
                            let phones = center_mixer::center_mixer_active(ui.ctx());
                            self.card_transport(ui, d, info, phones);
                        }
                    });
                },
            );
            self.rack_platter(ui, d, wheel);
            if !compact_card {
                self.rack_pitch(ui, d, wheel);
            }
        });
    }
    fn card_main_deck(&mut self, ui: &mut egui::Ui, d: usize, width: f32, height: f32) {
        let area = ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                panel(ui, Some(accent(d)))
                    .inner_margin(if height < 280. {
                        egui::Margin::symmetric(10, 6)
                    } else {
                        egui::Margin::same(10)
                    })
                    .show(ui, |ui| {
                        ui.set_width(width - 24.);
                        ui.set_min_height(height - 24.);
                        ui.spacing_mut().item_spacing.y = 3.;
                        let compact_card = width < 1000.;
                        let short_controls = height < 280.;
                        let inline_page = ui
                            .ctx()
                            .data(|data| {
                                data.get_temp::<u8>(egui::Id::unique(("card-inline-controls", d)))
                            })
                            .unwrap_or(4);
                        let visible_height =
                            height.min((ui.clip_rect().bottom() - ui.min_rect().top()).max(0.));
                        let mixer_first = visible_height < 480. && inline_page == 4;
                        let focused_controls = visible_height < 480. && inline_page != 4;
                        let minimum_wheel = if self.rack.six && height < 420. { 130. } else { 160. };
                        // Share a taller card with the mixer instead of giving
                        // every extra pixel to the platter before sizing faders.
                        let wheel = (height * 0.36)
                            .max(minimum_wheel)
                            .min((width * 0.43).max(minimum_wheel));
                        let info = (width
                            - 20.
                            - wheel
                            - if compact_card { 0. } else { 34. }
                            - ui.spacing().item_spacing.x * if compact_card { 1. } else { 2. })
                        .max(96.);
                        if !focused_controls && !mixer_first {
                            self.card_identity_platter(ui, d, (info, wheel, width), (compact_card, short_controls));
                        } else {
                            ui.horizontal(|ui| {
                                ui.colored_label(accent(d), NAMES[d]);
                                self.card_clear_button(ui, d);
                                self.card_dislike_button(ui, d);
                                self.deck_headphones_button(ui, d);
                                ui.add(egui::Label::new(self.title(d)).truncate());
                            });
                        }
                        if compact_card || focused_controls || mixer_first {
                            self.card_transport(ui, d, width - 24., true);
                        }
                        ui.separator();
                        // Sampling readiness is independent of the responsive presentation.
                        self.card_restore_samples(d);
                        let controls_budget_height = visible_height;
                        let available = (controls_budget_height
                            - (ui.cursor().top() - ui.min_rect().top())
                            - if focused_controls { 12. } else { 24. })
                        .max(80.);
                        if available < 280. || focused_controls || mixer_first {
                            let page_key = egui::Id::unique(("card-inline-controls", d));
                            let mut page = ui
                                .ctx()
                                .data(|data| data.get_temp::<u8>(page_key))
                                .unwrap_or(4);
                            let tools = ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.;
                                ui.spacing_mut().button_padding.x = 2.;
                                let tab_width = ((ui.available_width() - 12.) / 5.).max(20.);
                                for (label, tab) in [
                                    ("Deck", 4),
                                    ("EQ", 0),
                                    ("Stems", 1),
                                    ("Cues", 3),
                                    ("Sampler", 2),
                                ] {
                                    let action = ui
                                        .add_sized(
                                            [tab_width, 24.],
                                            egui::Button::new(egui::RichText::new(label).size(11.))
                                                .selected(page == tab)
                                                .truncate(),
                                        )
                                        .on_hover_text(match tab {
                                            4 => "Deck: show mixer faders and cue/sampler pads together",
                                            0 => "Adjust low, mid and high EQ, filter, deck volume and headphones",
                                            1 => "Adjust vocal, beat and instrument stems, filter, volume and headphones",
                                            3 => "Set and play the eight saved hot cues",
                                            _ => "Play this side’s sampler bank",
                                        });
                                    #[cfg(test)]
                                    ui.ctx().data_mut(|data| {
                                        data.insert_temp(
                                            egui::Id::unique(("card-visible-tool", d, tab)),
                                            (action.rect, ui.layer_id(), ui.clip_rect()),
                                        )
                                    });
                                    if action.clicked() {
                                        page = tab;
                                        ui.ctx().data_mut(|data| {
                                            data.insert_temp(
                                                egui::Id::unique(("card-knob-mode-stems", d)),
                                                tab == 1,
                                            );
                                            if tab == 2 || tab == 3 {
                                                data.insert_temp(
                                                    egui::Id::unique(("card-pad-bank-sampler", d)),
                                                    tab == 2,
                                                );
                                            }
                                        });
                                    }
                                }
                            });
                            let tools_height = tools.response.rect.height();
                            ui.ctx().data_mut(|data| data.insert_temp(page_key, page));
                            #[cfg(test)]
                            ui.ctx().data_mut(|data| {
                                data.insert_temp(
                                    egui::Id::unique(("rack-knobs", d)),
                                    tools.response.rect,
                                );
                                data.insert_temp(
                                    egui::Id::unique(("rack-knobs", d)).with("screen"),
                                    (tools.response.rect, ui.layer_id()),
                                );
                            });
                            #[cfg(not(test))]
                            let _ = tools;
                            // Use one layout snapshot for this frame; a tab click changes
                            // the next frame without briefly drawing new controls over the platter.
                            let rendered_page = if height < 480. { inline_page } else { page };
                            {
                                egui::ScrollArea::vertical()
                                    .id_salt(("deck-inline-controls", d))
                                    .max_height(
                                        (available - tools_height - ui.spacing().item_spacing.y)
                                            .max(40.),
                                    )
                                    .show(ui, |ui| {
                                        let controls_height = (available - tools_height - 8.).max(80.);
                                        if rendered_page == 4 {
                                            let budget = ControlsBudget::for_deck(ui, d, controls_height, true);
                                            let strip_height = budget.fader_height;
                                            let strip = ui.scope(|ui| {
                                                self.card_fader_strip(ui, d, true, strip_height);
                                            });
                                            if mixer_first {
                                                remember_compact_mixer_minimum(ui, d, strip.response.rect, strip_height);
                                            }
                                            let pads = ui.scope(|ui| self.card_pad_bank(ui, d, false));
                                            budget.record(ui, strip.response.rect.height(), pads.response.rect.height());
                                        } else if rendered_page == 0 || rendered_page == 1 {
                                            let strip = ui.scope(|ui| self.card_fader_strip(ui, d, true, controls_height));
                                            if focused_controls {
                                                remember_compact_mixer_minimum(ui, d, strip.response.rect, controls_height);
                                            }
                                        } else {
                                            self.card_pad_bank(ui, d, true);
                                        }
                                        // Leave a scrollable tail so the final pad can clear
                                        // the surrounding card's clipped bottom edge.
                                        ui.add_space(ui.spacing().interact_size.y);
                                    });
                            }
                        } else {
                            let budget = ControlsBudget::for_deck(ui, d, available, false);
                            let strip = egui::ScrollArea::vertical()
                                .id_salt(("deck-faders", d))
                                .max_height(budget.fader_viewport)
                                .show(ui, |ui| ui.scope(|ui| self.card_fader_strip(ui, d, false, budget.fader_height)));
                            let pads = ui.scope(|ui| self.card_pad_bank(ui, d, false));
                            budget.record(ui, strip.inner.response.rect.height(), pads.response.rect.height());
                        }
                        if mixer_first {
                            self.card_identity_platter(ui, d, (info, wheel, width), (compact_card, short_controls));
                        }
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
    fn card_crossfader(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let pair = self.pair();
        ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                panel(ui, None).show(ui, |ui| {
                    ui.set_width(width - 24.);
                    ui.set_min_height(height - 24.);
                    ui.columns(2, |columns| {
                        for (side, d) in pair.into_iter().enumerate() {
                            columns[side].vertical_centered(|ui| {
                                ui.colored_label(
                                    spectrum_color(d, self.rack.spectrum_palette),
                                    NAMES[d],
                                );
                                skin::meter(
                                    ui,
                                    self.audio.as_ref().map_or(0., |a| a.peak(d)),
                                    egui::vec2(20., (height - 190.).max(100.)),
                                );
                            });
                        }
                    });
                    ui.vertical_centered(|ui| {
                        ui.small("Crossfade");
                        let fade = ui.add_sized(
                            [width - 24., 32.],
                            egui::Button::new(
                                egui::RichText::new("Auto")
                                    .strong()
                                    .color(egui::Color32::BLACK),
                            )
                            .fill(ORANGE),
                        );
                        #[cfg(test)]
                        ui.ctx().data_mut(|data| {
                            data.insert_temp(
                                egui::Id::unique("dj-auto-fade-bounds").with("screen"),
                                (fade.rect, ui.layer_id()),
                            )
                        });
                        if fade
                            .on_hover_text(
                                "Crossfade to the other live deck using the duration below",
                            )
                            .clicked()
                        {
                            self.auto_crossfade();
                        }
                        ui.spacing_mut().slider_width = width - 26.;
                        if ui
                            .add(egui::Slider::new(&mut self.fader, 0. ..=1.).show_value(false))
                            .changed()
                            && let Some(audio) = &self.audio
                        {
                            self.run.cancel_automation();
                            audio.set_fader(self.fader);
                        }
                        let previous = self.fade_seconds;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.;
                            if ui
                                .small_button("−")
                                .on_hover_text("Shorten the automatic crossfade by half a second")
                                .clicked()
                            {
                                self.fade_seconds -= 0.5;
                            }
                            ui.small(format!("{:.1}s", self.fade_seconds));
                            if ui
                                .small_button("+")
                                .on_hover_text("Lengthen the automatic crossfade by half a second")
                                .clicked()
                            {
                                self.fade_seconds += 0.5;
                            }
                        });
                        self.fade_seconds = self.fade_seconds.clamp(0.5, 30.);
                        if previous != self.fade_seconds {
                            let _ = crossfade_settings::save(self.fade_seconds);
                        }
                        let headphones = ui.add_sized([width - 24., 34.], egui::Button::new(""));
                        icons::draw(
                            ui,
                            egui::Rect::from_center_size(
                                headphones.rect.center(),
                                egui::vec2(22., 22.),
                            ),
                            icons::Icon::Headphones,
                            skin::foreground(ui),
                        );
                        headphones.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                ui.is_enabled(),
                                "Headphones",
                            )
                        });
                        if headphones
                            .on_hover_text("Headphones · choose private cue output")
                            .clicked()
                        {
                            ui.ctx().data_mut(|data| {
                                data.insert_temp(egui::Id::unique("card-headphones-open"), true)
                            });
                        }
                    });
                });
            },
        );
        self.card_headphones_window(ui.ctx());
    }
    fn card_headphones_window(&mut self, ctx: &egui::Context) {
        let key = egui::Id::unique("card-headphones-open");
        let mut open = ctx.data(|data| data.get_temp::<bool>(key)).unwrap_or(false);
        if open {
            egui::Window::new("Headphone output")
                .id(key)
                .open(&mut open)
                .default_width(350.)
                .show(ctx, |ui| self.headphone_output(ui));
            ctx.data_mut(|data| data.insert_temp(key, open));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn screen_rect(ctx: &egui::Context, name: &str, deck: usize) -> egui::Rect {
        let (rect, layer) = ctx
            .data(|d| d.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique((name, deck))))
            .unwrap_or_else(|| panic!("Missing actual layout rectangle {name}/{deck}"));
        ctx.layer_transform_to_global(layer).unwrap_or_default() * rect
    }
    #[test]
    fn two_main_jogs_and_six_quick_tracks_keep_a_visible_selectable_browser() {
        for appearance in [theme::Theme::Classic, theme::Theme::ModernDark] {
            for workspace in [false, true] {
                let root = tempfile::tempdir().unwrap();
                let mut library = amp_core::scan(root.path()).unwrap();
                let path = std::path::PathBuf::from("missing-browser-fixture.wav");
                library.tracks.push(amp_core::Track {
                    path: path.clone(),
                    title: "QA Selectable Browser Song".into(),
                    preparation: Default::default(),
                });
                let ctx = egui::Context::default();
                crate::skin::configure(&ctx);
                theme::apply(&ctx, appearance);
                let mut player = Player {
                    root: root.path().into(),
                    library: Some(library),
                    rack: Rack {
                        six: true,
                        ..Default::default()
                    },
                    workspace: crate::workspace::Workspace {
                        enabled: workspace,
                        pane: 2,
                        rendering: false,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let settings = amp_core::show::Settings::default();
                player.show_editor.new_playlist(&player.root, &settings);
                let drafts = serde_json::to_value(player.show_editor.playlists(&settings)).unwrap();
                let loaded = player.loaded;
                let live = player.rack.live;
                let gains = player.channel_gain;
                let ratios = player.rack.strip_ratios;
                let mut point = egui::Pos2::ZERO;
                let mut row_bounds = egui::Rect::NOTHING;
                let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280., 1100.));
                for frame in 0..6 {
                    let events = match frame {
                        2 => vec![
                            egui::Event::PointerMoved(point),
                            egui::Event::PointerButton {
                                pos: point,
                                button: egui::PointerButton::Primary,
                                pressed: true,
                                modifiers: Default::default(),
                            },
                        ],
                        3 => vec![egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: Default::default(),
                        }],
                        _ => vec![],
                    };
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(window),
                            events,
                            time: Some(frame as f64 / 30.),
                            ..Default::default()
                        },
                        |ui| {
                            if workspace {
                                player.workspace_ui(ui);
                            } else {
                                player.group_ui(ui, 2);
                            }
                        },
                    );
                    output.textures_delta.clear();
                    let (row, layer) = ctx
                        .data(|d| {
                            d.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique(
                                "dj-browser-first-track",
                            ))
                        })
                        .expect("One fixture track must render in the actual browser");
                    let row = ctx.layer_transform_to_global(layer).unwrap_or_default() * row;
                    point = row.center();
                    row_bounds = row;
                    assert!(
                        row.height() >= 27. && window.expand(1.).contains_rect(row),
                        "First selectable browser row must be complete without scrolling workspace={workspace}: {row:?}, viewport{window:?}, bankA{:?}, bankB{:?}",
                        screen_rect(&ctx, "rack-aux-extent", 0),
                        screen_rect(&ctx, "rack-aux-extent", 1)
                    );
                }
                let left = screen_rect(&ctx, "rack-main-extent", 0);
                let right = screen_rect(&ctx, "rack-main-extent", 1);
                assert!(left.right() <= right.left());
                for deck in 0..6 {
                    let slot = screen_rect(&ctx, "rack-aux-extent", deck);
                    assert!(
                        window.expand(1.).contains_rect(slot),
                        "Quick slot{deck}: {slot:?} viewport{window:?} firstrow{row_bounds:?}"
                    );
                    assert!(if deck.is_multiple_of(2) {
                        slot.center().x < left.center().x
                    } else {
                        slot.center().x > right.center().x
                    });
                    for name in [
                        "deck-live-button",
                        "rack-aux-play",
                        "rack-aux-sync",
                        "rack-aux-loop",
                    ] {
                        assert!(
                            slot.expand(1.).contains_rect(screen_rect(&ctx, name, deck)),
                            "Complete {name}/{deck}"
                        );
                    }
                    if deck >= 2 {
                        assert!(
                            ctx.data(|d| d.get_temp::<(egui::Rect, egui::LayerId)>(
                                egui::Id::unique(("rack-jog-drop", deck))
                            ))
                            .is_none(),
                            "Only selected two tracks have jog surfaces"
                        );
                        assert!(
                            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique((
                                "card-stem-knob",
                                deck,
                                0usize
                            ))))
                            .is_none(),
                            "No mini stem knobs"
                        );
                    }
                }
                assert_eq!(player.library.as_ref().unwrap().tracks.len(), 1);
                assert_eq!(
                    player
                        .selected
                        .and_then(|index| player.library.as_ref()?.tracks.get(index))
                        .map(|track| &track.path),
                    Some(&path),
                    "Visible row click must select the actual song"
                );
                assert_eq!(player.selected, Some(0));
                assert_eq!(player.loaded, loaded);
                assert_eq!(player.rack.live, live);
                assert_eq!(player.channel_gain, gains);
                assert_eq!(player.rack.strip_ratios, ratios);
                assert!(player.audio.is_none());
                assert!(player.show_editor.has_unsaved());
                assert_eq!(
                    serde_json::to_value(player.show_editor.playlists(&settings)).unwrap(),
                    drafts
                );
            }
        }
    }
    fn assert_initial_mixer_visibility(
        render: fn(&mut Player, &mut egui::Ui),
        pages: [u8; 2],
        waveforms: Option<bool>,
    ) {
        for (physical, scale, maximum_library) in [
            (egui::vec2(1280., 720.), 1.5, false),
            (egui::vec2(1280., 720.), 1.5, true),
            (egui::vec2(1920., 1080.), 1., false),
            (egui::vec2(1920., 1080.), 1., true),
        ] {
            let ctx = egui::Context::default();
            crate::skin::configure(&ctx);
            crate::theme::apply(&ctx, crate::theme::Theme::ModernDark);
            ctx.set_zoom_factor(scale);
            if let Some(visible) = waveforms {
                ctx.data_mut(|data| {
                    data.insert_persisted(egui::Id::unique("dj-waveforms-visible"), visible)
                });
            }
            if maximum_library {
                ctx.data_mut(|data| {
                    data.insert_persisted(egui::Id::unique("dj-library-height"), 10000f32)
                });
            }

            let logical = physical / scale;
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, logical);
            let root = tempfile::tempdir().unwrap();
            let mut player = Player {
                root: root.path().into(),
                ..Default::default()
            };
            player.rack.six = true;
            player.loaded_snapshot = std::array::from_fn(|deck| {
                Some(amp_core::Track {
                    path: format!("missing-startup-{deck}.wav").into(),
                    title: "A long loaded song name for the initial mixer layout".into(),
                    preparation: amp_core::Preparation {
                        bpm: Some(128.),
                        harmonic_key: Some("8A".into()),
                        ..Default::default()
                    },
                })
            });
            // Real section captions must not steal the initial fader viewport.
            for track in player.loaded_snapshot.iter_mut().flatten() {
                track.preparation.extensions.insert(
                    "energy_profile".into(),
                    serde_json::json!({
                        "sections": [{"name":"Very long section name ".repeat(6), "start":0., "end":18.}]
                    }),
                );
            }
            ctx.data_mut(|data| {
                for deck in 0usize..6 {
                    data.insert_temp(
                        egui::Id::unique(("card-inline-controls", deck)),
                        pages[deck % 2],
                    );
                    data.insert_temp(
                        egui::Id::unique(("card-knob-mode-stems", deck)),
                        pages[deck % 2] == 1,
                    );
                }
            });
            for frame in 0..6 {
                ctx.data_mut(|data| {
                    for deck in [0usize, 1] {
                        for label in [
                            "LOW", "MID", "HIGH", "VOC", "BEAT", "INST", "FILTER", "VOLUME",
                            "PHONES",
                        ] {
                            data.remove::<(egui::Rect, egui::Rect, egui::LayerId)>(
                                egui::Id::unique(("startup-deck-fader", deck, label)),
                            );
                        }
                    }
                });
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        time: Some(frame as f64 / 30.),
                        ..Default::default()
                    },
                    |ui| render(&mut player, ui),
                );
                output.textures_delta.clear();
            }
            let center = center_mixer::center_mixer_active(&ctx);
            for deck in [0usize, 1] {
                // Beside the centre mixer, decks carry stems + filter and the
                // mixer carries EQ and volume.
                let deck_volume =
                    ctx.data(|data| {
                        data.get_temp::<(egui::Rect, egui::Rect, egui::LayerId)>(egui::Id::unique(
                            ("startup-deck-fader", deck, "VOLUME"),
                        ))
                    });
                let labels: Vec<(&str, &str)> = if center && deck_volume.is_none() {
                    ["VOC", "BEAT", "INST", "FILTER"]
                        .map(|l| ("startup-deck-fader", l))
                        .into_iter()
                        .chain(["LOW", "MID", "HIGH", "VOL"].map(|l| ("startup-mixer-fader", l)))
                        .collect()
                } else if pages[deck] == 1 {
                    ["VOC", "BEAT", "INST", "FILTER", "VOLUME", "PHONES"]
                        .map(|l| ("startup-deck-fader", l))
                        .to_vec()
                } else {
                    ["LOW", "MID", "HIGH", "FILTER", "VOLUME", "PHONES"]
                        .map(|l| ("startup-deck-fader", l))
                        .to_vec()
                };
                for (kind, label) in labels {
                    let (rect, clip, layer) = ctx
                        .data(|data| {
                            if kind == "startup-mixer-fader" {
                                data.get_temp::<(egui::Rect, egui::Rect, egui::LayerId)>(
                                    egui::Id::unique((kind, deck, label.to_owned())),
                                )
                            } else {
                                data.get_temp::<(egui::Rect, egui::Rect, egui::LayerId)>(
                                    egui::Id::unique((kind, deck, label)),
                                )
                            }
                        })
                        .unwrap_or_else(|| panic!("Every live deck must render fresh mixer bounds: {kind} {deck} {label}"));
                    let transform = ctx.layer_transform_to_global(layer).unwrap_or_default();
                    let rect = transform * rect;
                    let clip = transform * clip;
                    assert!(
                        clip.contains_rect(rect) && screen.contains_rect(rect),
                        "Initial deck{deck} {label} hidden at {physical:?}/{scale}, maximum_library={maximum_library}: {rect:?}, clip{clip:?}"
                    );
                    assert!(
                        rect.height() * scale >= 24.,
                        "Fader travel must remain usable"
                    );
                }
            }
            assert!(player.audio.is_none());
        }
    }
    #[test]
    fn default_workspace_initially_shows_each_live_mixer_at_large_display_scaling() {
        assert_initial_mixer_visibility(|player, ui| player.group_ui(ui, 2), [4, 4], None);
    }
    #[test]
    fn direct_dj_view_initially_shows_each_live_mixer_at_large_display_scaling() {
        // The ordinary workspace and native capture call dj_ui directly. The
        // magnetic group can scale a larger virtual scene and hide this defect.
        for pages in [[4, 4], [0, 1]] {
            for waveforms in [None, Some(true), Some(false)] {
                assert_initial_mixer_visibility(Player::dj_ui, pages, waveforms);
            }
        }
    }
    #[test]
    fn waveform_divider_keeps_the_requested_budget_with_section_captions() {
        let ctx = egui::Context::default();
        crate::skin::configure(&ctx);
        let root = tempfile::tempdir().unwrap();
        let mut player = Player {
            root: root.path().into(),
            ..Default::default()
        };
        player.rack.six = false;
        for snapshot in player.loaded_snapshot.iter_mut().take(2) {
            let mut preparation = amp_core::Preparation {
                bpm: Some(120.),
                ..Default::default()
            };
            preparation.extensions.insert(
                "energy_profile".into(),
                serde_json::json!({
                    "sections": [{"name":"Long section name ".repeat(8),"start":0.,"end":18.}]
                }),
            );
            *snapshot = Some(amp_core::Track {
                path: "missing-waveform-budget.wav".into(),
                title: "Fixture".into(),
                preparation,
            });
        }
        let id = egui::Id::unique("dj-wave-height");
        ctx.data_mut(|data| {
            data.insert_persisted(id, 56f32);
            data.insert_persisted(egui::Id::unique("dj-waveforms-visible"), true);
        });
        let mut point = egui::Pos2::ZERO;
        for frame in 0..8 {
            let events = match frame {
                2 => vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                ],
                3 | 4 => {
                    point.y += 20.;
                    vec![egui::Event::PointerMoved(point)]
                }
                5 => vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
                _ => vec![],
            };
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1440., 1100.),
                    )),
                    events,
                    time: Some(frame as f64 / 30.),
                    ..Default::default()
                },
                |ui| player.deck_workspace_ui(ui),
            );
            output.textures_delta.clear();
            if frame == 1 {
                let (rect, layer) = ctx
                    .data(|data| {
                        data.get_temp::<(egui::Rect, egui::LayerId)>(
                            egui::Id::unique("dj-wave-divider").with("bounds"),
                        )
                    })
                    .unwrap();
                point = (ctx.layer_transform_to_global(layer).unwrap_or_default() * rect).center();
            }
            let budget = ctx.data_mut(|data| data.get_persisted::<f32>(id)).unwrap();
            if frame <= 2 {
                assert_eq!(budget, 56.);
            }
            if frame >= 4 {
                assert!(
                    (budget - 76.).abs() < 1.,
                    "Repeated frames must preserve the requested height: {budget}"
                );
            }
        }
        assert!(player.audio.is_none());
    }

    #[test]
    fn library_divider_drag_gives_the_decks_more_height() {
        for (six, size) in [
            (true, egui::vec2(1440., 1300.)),
            (false, egui::vec2(1440., 740.)),
        ] {
            let ctx = egui::Context::default();
            crate::skin::configure(&ctx);
            let root = tempfile::tempdir().unwrap();
            let mut player = Player {
                root: root.path().into(),
                ..Default::default()
            };
            player.rack.six = six;
            let mut point = egui::Pos2::ZERO;
            let mut before = 0.;
            let mut visible_before = 0.;
            for frame in 0..7 {
                let events = match frame {
                    2 => vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: Default::default(),
                        },
                    ],
                    3 | 4 => {
                        point.y += 40.;
                        vec![egui::Event::PointerMoved(point)]
                    }
                    5 => vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Default::default(),
                    }],
                    _ => vec![],
                };
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        events,
                        ..Default::default()
                    },
                    |ui| player.deck_workspace_ui(ui),
                );
                output.textures_delta.clear();
                if frame == 1 {
                    let (rect, layer) = ctx
                        .data(|data| {
                            data.get_temp::<(egui::Rect, egui::LayerId)>(
                                egui::Id::unique("dj-library-divider").with("bounds"),
                            )
                        })
                        .unwrap();
                    point =
                        (ctx.layer_transform_to_global(layer).unwrap_or_default() * rect).center();
                    before = ctx
                        .data(|data| {
                            data.get_temp::<f32>(egui::Id::unique("dj-requested-rack-height"))
                        })
                        .unwrap();
                    visible_before = ctx
                        .data(|data| {
                            data.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique(
                                "quick-rack-viewport",
                            ))
                        })
                        .unwrap()
                        .0
                        .height();
                }
            }
            let after = ctx
                .data(|data| data.get_temp::<f32>(egui::Id::unique("dj-requested-rack-height")))
                .unwrap();
            assert!(
                after > before + 30.,
                "Dragging Library down must grow decks: {before} -> {after}"
            );
            let visible_after = ctx
                .data(|data| {
                    data.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique(
                        "quick-rack-viewport",
                    ))
                })
                .unwrap()
                .0
                .height();
            assert!(
                visible_after > visible_before + 30.,
                "Visible rack must grow with divider: {visible_before} -> {visible_after}"
            );
            assert!(player.audio.is_none());
        }
    }
    #[test]
    fn default_deck_view_shows_faders_without_opening_a_tool_tab() {
        for height in [369., 419., 420., 470., 540., 760.] {
            let ctx = egui::Context::default();
            crate::skin::configure(&ctx);
            let root = tempfile::tempdir().unwrap();
            let mut player = Player {
                root: root.path().into(),
                ..Default::default()
            };
            for _ in 0..3 {
                ctx.data_mut(|data| {
                    for label in ["VOC", "BEAT", "INST", "FILTER", "VOLUME", "PHONES"] {
                        data.remove::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                            "visible-mixer-fader",
                            label,
                        )));
                    }
                });
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(800., 900.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        ui.set_clip_rect(ui.clip_rect().intersect(egui::Rect::from_min_size(
                            ui.next_widget_position(),
                            egui::vec2(365., height),
                        )));
                        player.card_main_deck(ui, 0, 365., height);
                    },
                );
                output.textures_delta.clear();
            }
            for label in ["VOC", "BEAT", "INST", "FILTER", "VOLUME", "PHONES"] {
                let (rect, clip) = ctx
                    .data(|data| {
                        data.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                            "visible-mixer-fader",
                            label,
                        )))
                    })
                    .unwrap_or_else(|| {
                        panic!("Default Deck view hides {label} at height {height}")
                    });
                assert!(
                    clip.contains_rect(rect),
                    "{label} is clipped at card height {height}: {rect:?} outside {clip:?}"
                );
                assert!(
                    rect.height() >= 24. && rect.width() >= 8.,
                    "{label} has no usable hit target"
                );
            }
            assert!(
                player.audio.is_none(),
                "Showing controls must not open audio"
            );
        }
    }
    #[test]
    fn tiny_deck_overflow_keeps_faders_and_both_cue_rows_reachable() {
        let ctx = egui::Context::default();
        crate::skin::configure(&ctx);
        let root = tempfile::tempdir().unwrap();
        let mut player = Player {
            root: root.path().into(),
            ..Default::default()
        };
        let mut reached = [false; 6];
        let mut cues = [false; 2];
        let mut toggle = false;
        let mut initially_clipped = false;

        let mut last_cue = None;
        for frame in 0..120 {
            ctx.data_mut(|data| {
                for label in ["VOC", "BEAT", "INST", "FILTER", "VOLUME", "PHONES"] {
                    data.remove::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                        "visible-mixer-fader",
                        label,
                    )));
                }
                for number in [1u16, 8] {
                    let key = egui::Id::unique(("hot-cue-pad", number));
                    data.remove::<egui::Rect>(key);
                    data.remove::<egui::Rect>(key.with("clip"));
                }
                let key = egui::Id::unique(("card-pad-toggle", 0usize));
                data.remove::<egui::Rect>(key);
                data.remove::<egui::Rect>(key.with("clip"));
            });
            let mut events = Vec::new();
            if frame >= 4 {
                // Sweep in small increments: a large jump can skip the toggle
                // completely when responsive controls move above the platter.
                let point = egui::pos2(180., 100.);
                events.push(egui::Event::PointerMoved(point));
                events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    delta: egui::vec2(0., -14.),
                    modifiers: Default::default(),
                });
            }
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(380., 280.),
                    )),
                    time: Some(frame as f64 / 30.),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("tiny-deck-viewport")
                        .max_height(270.)
                        .auto_shrink([false, false])
                        .animated(false)
                        .show(ui, |ui| player.card_main_deck(ui, 0, 365., 369.));
                },
            );
            output.textures_delta.clear();
            for (index, label) in ["VOC", "BEAT", "INST", "FILTER", "VOLUME", "PHONES"]
                .into_iter()
                .enumerate()
            {
                if let Some((rect, clip)) = ctx.data(|data| {
                    data.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                        "visible-mixer-fader",
                        label,
                    )))
                }) {
                    reached[index] |= clip.contains_rect(rect) && rect.height() >= 24.;
                }
            }
            for (index, number) in [1u16, 8].into_iter().enumerate() {
                let rect = ctx.data(|data| {
                    data.get_temp::<egui::Rect>(egui::Id::unique(("hot-cue-pad", number)))
                });
                let clip = ctx.data(|data| {
                    data.get_temp::<egui::Rect>(
                        egui::Id::unique(("hot-cue-pad", number)).with("clip"),
                    )
                });
                if let (Some(rect), Some(clip)) = (rect, clip) {
                    cues[index] |= clip.contains_rect(rect);
                    if number == 8 {
                        last_cue = Some((rect, clip));
                    }
                    if frame == 0 && number == 8 {
                        initially_clipped = !clip.contains_rect(rect);
                    }
                }
                if let (Some(rect), Some(clip)) = (
                    ctx.data(|data| {
                        data.get_temp::<egui::Rect>(egui::Id::unique(("card-pad-toggle", 0usize)))
                    }),
                    ctx.data(|data| {
                        data.get_temp::<egui::Rect>(
                            egui::Id::unique(("card-pad-toggle", 0usize)).with("clip"),
                        )
                    }),
                ) {
                    toggle |= clip.contains_rect(rect);
                }
            }
        }
        assert!(
            initially_clipped,
            "This fixture must need scrolling to expose the lower cue row"
        );
        assert!(
            reached.into_iter().all(|visible| visible),
            "Every fader must be reachable by scrolling: {reached:?}"
        );
        assert!(
            cues.into_iter().all(|visible| visible) && toggle,
            "Both cue rows and sampler toggle must be reachable: {cues:?}, toggle{toggle}, last{last_cue:?}"
        );
        assert!(player.audio.is_none());
    }
    #[test]
    fn intermediate_cards_show_complete_actionable_tools_in_both_themes() {
        for appearance in [theme::Theme::Classic, theme::Theme::ModernDark] {
            for height in [296., 329., 369.] {
                let ctx = egui::Context::default();
                crate::skin::configure(&ctx);
                theme::apply(&ctx, appearance);
                let mut player = Player::default();
                player.rack.six = false;
                let root = tempfile::tempdir().unwrap();
                player.root = root.path().into();
                let loaded = player.loaded;
                let live = player.rack.live;
                let ratios = player.rack.strip_ratios;
                let mut stems = egui::Pos2::ZERO;
                for frame in 0..5 {
                    let events = match frame {
                        2 => vec![
                            egui::Event::PointerMoved(stems),
                            egui::Event::PointerButton {
                                pos: stems,
                                button: egui::PointerButton::Primary,
                                pressed: true,
                                modifiers: Default::default(),
                            },
                        ],
                        3 => vec![egui::Event::PointerButton {
                            pos: stems,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers: Default::default(),
                        }],
                        _ => vec![],
                    };
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(1000., 1024.),
                            )),
                            events,
                            ..Default::default()
                        },
                        |ui| player.card_main_deck(ui, 0, 480., height),
                    );
                    output.textures_delta.clear();
                    let main = screen_rect(&ctx, "rack-main-extent", 0);
                    for tab in [0u8, 1, 3, 2] {
                        let (rect, layer, clip) = ctx
                            .data(|d| {
                                d.get_temp::<(egui::Rect, egui::LayerId, egui::Rect)>(
                                    egui::Id::unique(("card-visible-tool", 0usize, tab)),
                                )
                            })
                            .expect("Actual named tool must be rendered");
                        let transform = ctx.layer_transform_to_global(layer).unwrap_or_default();
                        let control = transform * rect;
                        assert!(
                            main.expand(1.).contains_rect(control)
                                && (transform * clip).expand(1.).contains_rect(control)
                                && control.height() > 15.,
                            "Tool {tab} clipped: {control:?} card{main:?} clip{clip:?}"
                        );
                        if tab == 1 {
                            stems = control.center();
                        }
                    }
                    let phones = ctx
                        .data(|d| {
                            d.get_temp::<egui::Rect>(egui::Id::unique((
                                "deck-phones-bounds",
                                0usize,
                            )))
                        })
                        .unwrap();
                    assert!(
                        main.expand(1.).contains_rect(phones) && phones.height() >= 37.,
                        "Private cue must remain complete"
                    );
                }
                assert!(
                    !ctx.data(|d| d.get_temp::<bool>(tool_key(0)))
                        .unwrap_or(false),
                    "Inline Stems must not open another window"
                );
                assert_eq!(
                    ctx.data(
                        |d| d.get_temp::<u8>(egui::Id::unique(("card-inline-controls", 0usize)))
                    ),
                    Some(1)
                );
                assert_eq!(player.loaded, loaded);
                assert_eq!(player.rack.live, live);
                assert_eq!(player.rack.strip_ratios, ratios);
                assert!(player.audio.is_none());
            }
        }
    }
    #[test]
    fn responsive_rack_keeps_real_controls_inside_native_and_fitted_windows() {
        for theme in [theme::Theme::Classic, theme::Theme::ModernDark] {
            {
                let six = false;
                for (size, fitted) in [
                    (egui::vec2(640., 900.), false),
                    (egui::vec2(641., 700.), false),
                    (egui::vec2(740., 900.), false),
                    (egui::vec2(1000., 700.), false),
                    (egui::vec2(1000., 1100.), false),
                    (egui::vec2(1280., 900.), false),
                    (egui::vec2(740., 1100.), true),
                    (egui::vec2(1000., 700.), true),
                    (egui::vec2(1280., 900.), true),
                ] {
                    let ctx = egui::Context::default();
                    crate::skin::configure(&ctx);
                    theme::apply(&ctx, theme);
                    let mut player = Player::default();
                    player.rack.six = six;
                    let root = tempfile::tempdir().unwrap();
                    player.root = root.path().into();
                    // Real imported metadata is often much longer than a deck card.
                    // Missing local files prevent waveform workers/audio startup.
                    player.loaded_snapshot = std::array::from_fn(|d| {
                        Some(amp_core::Track {
                            path: format!("unavailable-{d}.mp3").into(),
                            title: format!(
                                "{d} · An intentionally long song title and remix description "
                            )
                            .repeat(3),
                            preparation: amp_core::Preparation {
                                bpm: Some(128.),
                                harmonic_key: Some("8A".into()),
                                manual_override: true,
                                extensions: std::collections::BTreeMap::from([(
                                    "artist".into(),
                                    serde_json::json!(
                                        "A long contributing artist name; second artist; featured guest"
                                    ),
                                )]),
                                ..Default::default()
                            },
                        })
                    });
                    player.playing[0] = true;

                    let ratios = [0.19, 0.23];
                    player.rack.strip_ratios = ratios;
                    let library_id = egui::Id::unique("dj-library-height");
                    ctx.data_mut(|d| d.insert_persisted(library_id, 260f32));
                    for _ in 0..3 {
                        let mut output = ctx.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    size,
                                )),
                                ..Default::default()
                            },
                            |ui| {
                                if fitted {
                                    player.group_ui(ui, 2);
                                } else {
                                    player.deck_workspace_ui(ui);
                                }
                            },
                        );
                        output.textures_delta.clear();
                    }
                    let a = screen_rect(&ctx, "rack-main-extent", 0);
                    let b = screen_rect(&ctx, "rack-main-extent", 1);
                    assert!(
                        a.right() <= b.left() + 1.,
                        "A stays left of B: {size:?} {a:?} {b:?}"
                    );
                    for (deck, rect) in [(0, a), (1, b)] {
                        assert!(
                            rect.left() >= -1. && rect.right() <= size.x + 1.,
                            "Unclipped card {deck} exceeds actual width {size:?},fitted={fitted},six={six}: {rect:?}"
                        );
                        for name in ["rack-main-play", "deck-cue-bounds"] {
                            let control = ctx
                                .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique((name, deck))))
                                .unwrap();
                            assert!(
                                control.left() >= -1.
                                    && control.right() <= size.x + 1.
                                    && control.bottom() <= size.y,
                                "{name}/{deck} clipped at {size:?}: {control:?}"
                            );
                        }
                    }
                    if six {
                        for d in [2, 3, 4, 5] {
                            let rect = screen_rect(&ctx, "rack-aux-extent", d);
                            assert!(
                                rect.left() >= -1. && rect.right() <= size.x + 1.,
                                "Auxiliary {d} clipped at{size:?}: {rect:?}"
                            );
                            let middle = (a.center().x + b.center().x) / 2.;
                            assert!(
                                if d.is_multiple_of(2) {
                                    rect.center().x < middle
                                } else {
                                    rect.center().x > middle
                                },
                                "Auxiliary deck crossed banks: {d} {rect:?}"
                            );
                        }
                    }
                    let library = ctx
                        .data(|d| d.get_temp::<f32>(egui::Id::unique("rack-library-top")))
                        .unwrap();
                    assert!(
                        library < size.y - 100.,
                        "Library lost at {size:?}, fitted={fitted}, six={six}: top{library}, mainA{a:?}, mainB{b:?}, requested{:?}, mixer{:?}",
                        ctx.data(
                            |d| d.get_temp::<f32>(egui::Id::unique("dj-requested-rack-height"))
                        ),
                        ctx.data(
                            |d| d.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique(
                                "narrow-crossfader-extent"
                            ))
                        )
                    );
                    if let Some((rect, layer)) = ctx.data(|d| {
                        d.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique(
                            "narrow-crossfader-extent",
                        ))
                    }) {
                        let cross = ctx.layer_transform_to_global(layer).unwrap_or_default() * rect;
                        assert!(
                            cross.left() >= -1.
                                && cross.right() <= size.x + 1.
                                && cross.bottom() < library,
                            "Mixer must remain visible above the browser at{size:?}: {cross:?},library{library}"
                        );
                        if six {
                            for d in [2, 3, 4, 5] {
                                let aux = screen_rect(&ctx, "rack-aux-extent", d);
                                assert!(
                                    aux.bottom() <= cross.top() + 1.,
                                    "Auxiliary must not overlap mixer"
                                );
                                for name in [
                                    "rack-aux-select",
                                    "rack-aux-play",
                                    "rack-aux-load",
                                    "rack-aux-tools",
                                ] {
                                    let control = screen_rect(&ctx, name, d);
                                    assert!(
                                        aux.expand(1.).contains_rect(control),
                                        "{name}/{d} exceeds its compact card at{size:?}: {control:?} card{aux:?}"
                                    );
                                }
                            }
                        }
                    }

                    assert_eq!(
                        player.rack.strip_ratios, ratios,
                        "Window resize must not replace saved side widths"
                    );
                    assert_eq!(
                        ctx.data_mut(|d| d.get_persisted::<f32>(library_id)),
                        Some(260.),
                        "Window resize must not replace the browser splitter preference"
                    );
                    assert!(player.audio.is_none());
                }
            }
        }
    }

    #[test]
    fn quick_track_promotion_targets_reach_admission_without_mutating_manual_state() {
        for size in [
            egui::vec2(1280., 1100.),
            egui::vec2(1570., 1000.),
            egui::vec2(2560., 1440.),
        ] {
            for deck in 2..6 {
                let ctx = egui::Context::default();
                crate::skin::configure(&ctx);
                let root = tempfile::tempdir().unwrap();
                let mut player = Player {
                    root: root.path().into(),
                    loaded: std::array::from_fn(Some),
                    playing: [true, false, true, false, true, false],
                    ..Default::default()
                };
                player.rack.six = true;
                let settings = amp_core::show::Settings::default();
                player.show_editor.new_playlist(&player.root, &settings);
                let drafts = serde_json::to_value(player.show_editor.playlists(&settings)).unwrap();
                let state = (
                    player.loaded,
                    player.playing,
                    player.rack.live,
                    player.channel_gain,
                    player.rack.strip_ratios,
                );
                let _lease = player
                    .output_admission
                    .acquire(&std::sync::atomic::AtomicBool::new(false))
                    .unwrap();
                let mut point = egui::Pos2::ZERO;
                for frame in 0..5 {
                    let events = if frame == 2 || frame == 3 {
                        vec![
                            egui::Event::PointerMoved(point),
                            egui::Event::PointerButton {
                                pos: point,
                                button: egui::PointerButton::Primary,
                                pressed: frame == 2,
                                modifiers: Default::default(),
                            },
                        ]
                    } else {
                        vec![]
                    };
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            events,
                            ..Default::default()
                        },
                        |ui| player.card_rack(ui, 470.),
                    );
                    output.textures_delta.clear();
                    let target = screen_rect(&ctx, "deck-live-button", deck);
                    let slot = screen_rect(&ctx, "rack-aux-extent", deck);
                    assert!(slot.expand(1.).contains_rect(target));
                    point = target.center();
                }
                assert!(
                    player.status.contains("Stop listening"),
                    "Actual To Deck hit: {}",
                    player.status
                );
                assert_eq!(
                    (
                        player.loaded,
                        player.playing,
                        player.rack.live,
                        player.channel_gain,
                        player.rack.strip_ratios
                    ),
                    state
                );
                assert_eq!(
                    serde_json::to_value(player.show_editor.playlists(&settings)).unwrap(),
                    drafts
                );
                assert!(player.audio.is_none());
            }
        }
    }
    #[test]
    fn deck_controls_remain_open_after_mouse_selects_stems_tab() {
        let ctx = egui::Context::default();
        let mut player = Player::default();
        player.card_open_tools(&ctx, 0, 0);
        let mut point = egui::Pos2::ZERO;
        for frame in 0..5 {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280., 900.),
                )),
                ..Default::default()
            };
            if frame >= 2 {
                raw.events.push(egui::Event::PointerMoved(point));
                if frame == 2 || frame == 3 {
                    raw.events.push(egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 2,
                        modifiers: Default::default(),
                    });
                }
            }
            let mut output = ctx.run_ui(raw, |ui| player.card_tool_windows(ui.ctx()));
            output.textures_delta.clear();
            if frame == 1 {
                let (rect, layer) = ctx
                    .data(|data| {
                        data.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique((
                            "card-tool-tab",
                            0usize,
                            1u8,
                        )))
                    })
                    .unwrap();
                point = ctx.layer_transform_to_global(layer).unwrap_or_default() * rect.center();
            }
        }
        assert_eq!(
            ctx.data(|data| data.get_temp::<bool>(tool_key(0))),
            Some(true)
        );
        assert_eq!(
            ctx.data(|data| data.get_temp::<u8>(tool_key(0).with("tab"))),
            Some(1)
        );
        assert!(
            player.playing.iter().all(|playing| !*playing),
            "Opening controls must not start audio"
        );
    }
    #[test]
    #[ignore = "requires ffmpeg and a real clocked silent audio output (CI PulseAudio null sink); no stem model"]
    fn actual_live_button_preserves_three_clocked_sources_and_manual_state() {
        use std::sync::atomic::Ordering::Relaxed;
        use std::time::{Duration, Instant};
        let root = tempfile::tempdir().unwrap();
        let mut paths = Vec::new();
        for deck in 0..3 {
            let path = root.path().join(format!("live-button-{deck}.wav"));
            // Small standard PCM RIFF fixture, without an additional crate.
            let frames = 44100u32 * 12;
            let data_bytes = frames * 4;
            let mut wav = Vec::with_capacity(data_bytes as usize + 44);
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt ");
            wav.extend_from_slice(&16u32.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&2u16.to_le_bytes());
            wav.extend_from_slice(&44100u32.to_le_bytes());
            wav.extend_from_slice(&176400u32.to_le_bytes());
            wav.extend_from_slice(&4u16.to_le_bytes());
            wav.extend_from_slice(&16u16.to_le_bytes());
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&data_bytes.to_le_bytes());
            for frame in 0..frames {
                let phase =
                    frame as f32 * std::f32::consts::TAU * (220. + deck as f32 * 110.) / 44100.;
                let sample = (phase.sin() * 1600.) as i16;
                wav.extend_from_slice(&sample.to_le_bytes());
                wav.extend_from_slice(&sample.to_le_bytes());
            }
            std::fs::write(&path, wav).unwrap();
            paths.push(path);
        }
        let mut player = Player {
            root: root.path().into(),
            rack: Rack {
                six: true,
                ..Default::default()
            },
            ..Default::default()
        };
        for (deck, path) in paths.into_iter().enumerate() {
            player.safe_load_path(deck, path, None).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        while !(0..3).all(|deck| player.audio.as_ref().unwrap().controls.ready[deck].load(Relaxed))
        {
            assert!(
                Instant::now() < deadline,
                "Three real decoded sources did not become ready within 8s: {}",
                player.status
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        for deck in 0..3 {
            player.toggle_deck(deck);
        }
        player.fader = 0.37;
        {
            let audio = player.audio.as_ref().unwrap();
            audio.set_fader(player.fader);
            for (deck, gain) in [0.63, 0.71, 0.82].into_iter().enumerate() {
                audio.set_gain(deck, gain);
            }
        }
        while !(0..3).all(|deck| {
            let audio = player.audio.as_ref().unwrap();
            audio.playing(deck) && audio.source_position(deck) > 0.05
        }) {
            assert!(
                Instant::now() < deadline,
                "Clocked silent output must actually advance all three decks within 8s"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        while (f32::from_bits(
            player
                .audio
                .as_ref()
                .unwrap()
                .controls
                .crossfader
                .load(Relaxed),
        ) - 0.37)
            .abs()
            > 0.0001
        {
            assert!(
                Instant::now() < deadline,
                "Clocked mixer did not apply initial fader"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let settings = amp_core::show::Settings::default();
        player.show_editor.new_playlist(&player.root, &settings);
        let drafts = serde_json::to_value(player.show_editor.playlists(&settings)).unwrap();
        let snapshots: Vec<_> = player
            .loaded_snapshot
            .iter()
            .map(|t| t.as_ref().map(|t| t.path.clone()))
            .collect();
        let loaded = player.loaded;
        let ratios = player.rack.strip_ratios;
        player.run.auto = true;
        player.auto = true;
        let before_time = Instant::now();
        let audio = player.audio.as_ref().unwrap();
        let before_positions: [f64; 3] = std::array::from_fn(|d| audio.source_position(d));
        let generations: [u64; 3] =
            std::array::from_fn(|d| audio.controls.deck_generation[d].load(Relaxed));
        let gains: [u32; 3] = std::array::from_fn(|d| audio.controls.gain[d].load(Relaxed));
        let fader = audio.controls.crossfader.load(Relaxed);
        assert_eq!(audio.controls.pair_indices(), [0, 1]);
        let ctx = egui::Context::default();
        crate::skin::configure(&ctx);
        let size = egui::vec2(1570., 1100.);
        let mut point = egui::Pos2::ZERO;
        for frame in 0..5 {
            let events = match frame {
                2 => vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                ],
                3 => vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
                _ => vec![],
            };
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                },
                |ui| player.card_rack(ui, 1070.),
            );
            output.textures_delta.clear();
            let target = screen_rect(&ctx, "deck-live-button", 2);
            let card = screen_rect(&ctx, "rack-aux-extent", 2);
            let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            assert!(
                viewport.contains_rect(card)
                    && viewport.contains_rect(target)
                    && card.contains_rect(target),
                "A2 To Deck and its complete mini card must be visible before clicking: {target:?} card{card:?} viewport{viewport:?}"
            );
            point = target.center();
        }
        while player.audio.as_ref().unwrap().controls.pair_indices() != [2, 1] {
            assert!(
                Instant::now() < deadline,
                "Actual A2 LIVE click did not reach clocked engine: {}",
                player.status
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let continuity_until = Instant::now() + Duration::from_millis(250);
        while Instant::now() < continuity_until {
            assert!(
                Instant::now() < deadline,
                "LIVE integration exceeded bounded 8s wait"
            );
            let audio = player.audio.as_ref().unwrap();
            for deck in 0..3 {
                assert!(audio.playing(deck), "LIVE must not pause deck{deck}");
                assert_eq!(
                    audio.controls.deck_generation[deck].load(Relaxed),
                    generations[deck],
                    "LIVE must not reload deck{deck}"
                );
                assert_eq!(
                    audio.controls.gain[deck].load(Relaxed),
                    gains[deck],
                    "LIVE must not reset gain{deck}"
                );
            }
            assert_eq!(
                audio.controls.crossfader.load(Relaxed),
                fader,
                "LIVE must not reset fader"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let elapsed = before_time.elapsed().as_secs_f64();
        let audio = player.audio.as_ref().unwrap();
        for (deck, before_position) in before_positions.into_iter().enumerate() {
            let position = audio.source_position(deck);
            assert!(
                position > before_position + 0.1 && position <= before_position + elapsed + 0.25,
                "Deck{deck} must advance continuously without seeks: before{} after{position} elapsed{elapsed}",
                before_position
            );
        }
        assert_eq!(player.rack.live, [2, 1]);
        assert!(
            !player.run.auto && !player.auto,
            "Direct LIVE is manual takeover"
        );
        assert_eq!(player.loaded, loaded);
        assert_eq!(player.rack.strip_ratios, ratios);
        assert_eq!(
            player
                .loaded_snapshot
                .iter()
                .map(|t| t.as_ref().map(|t| t.path.clone()))
                .collect::<Vec<_>>(),
            snapshots
        );
        assert!(player.show_editor.has_unsaved());
        assert_eq!(
            serde_json::to_value(player.show_editor.playlists(&settings)).unwrap(),
            drafts
        );
    }
}

#[cfg(test)]
mod clear_deck_tests {
    use super::*;
    #[test]
    fn clear_deck_removes_only_the_requested_track_and_pending_resume() {
        for deck in 0..6 {
            let mut player = Player {
                loaded: [Some(42); 6],
                playing: [true; 6],
                ..Default::default()
            };
            player.pending_load[deck] = Some((PathBuf::from("pending.mp3"), None));
            player.jog_resume[deck] = Some((true, egui::ViewportId::ROOT));
            let live = player.rack.live;
            player.clear_deck(deck);
            for other in 0..6 {
                assert_eq!(
                    player.loaded[other],
                    if other == deck { None } else { Some(42) }
                );
                assert_eq!(player.playing[other], other != deck);
            }
            assert!(player.pending_load[deck].is_none());
            assert!(player.jog_resume[deck].is_none());
            assert_eq!(player.rack.live, live);
        }
    }
}

#[cfg(test)]
mod armed_stem_card_tests {
    use super::*;
    #[test]
    fn main_card_knobs_accept_drag_before_any_separation_result_is_ready() {
        for armed in [false, true] {
            let controls = mixer::Controls::default();
            controls.loaded[0].store(true, Relaxed);
            controls.on_demand_stems[0].store(armed, Relaxed);
            let ctx = egui::Context::default();
            let mut point = egui::Pos2::ZERO;
            for frame in 0..5 {
                let moved = point + egui::vec2(0., -16.);
                let events = match frame {
                    1 => vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: Default::default(),
                        },
                    ],
                    2 => vec![egui::Event::PointerMoved(moved)],
                    3 => vec![egui::Event::PointerButton {
                        pos: moved,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Default::default(),
                    }],
                    _ => vec![],
                };
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(300., 180.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        let (response, value) = card_stem_control(ui, Some(&controls), 0, 0, "VOC");
                        point = response.rect.center();
                        assert_eq!(response.enabled(), armed);
                        if response.changed() {
                            controls.stem_knobs[0][0].store(value.to_bits(), Relaxed);
                        }
                    },
                );
                output.textures_delta.clear();
            }
            assert!(!controls.stems_loaded[0].load(Relaxed));
            assert_eq!(
                f32::from_bits(controls.stem_knobs[0][0].load(Relaxed)) > 0.1,
                armed
            );
            assert_eq!(controls.stem_knobs[1][0].load(Relaxed), 0f32.to_bits());
        }
    }
    #[test]
    fn armed_main_card_right_click_resets_without_requiring_ready_stems() {
        let controls = mixer::Controls::default();
        controls.loaded[0].store(true, Relaxed);
        controls.on_demand_stems[0].store(true, Relaxed);
        controls.stem_knobs[0][0].store((-0.7f32).to_bits(), Relaxed);
        let ctx = egui::Context::default();
        let mut point = egui::Pos2::ZERO;
        for frame in 0..4 {
            let events = if frame == 1 || frame == 2 {
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Secondary,
                        pressed: frame == 1,
                        modifiers: Default::default(),
                    },
                ]
            } else {
                vec![]
            };
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(300., 180.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let (response, value) = card_stem_control(ui, Some(&controls), 0, 0, "VOC");
                    point = response.rect.center();
                    if response.changed() {
                        controls.stem_knobs[0][0].store(value.to_bits(), Relaxed);
                    }
                },
            );
            output.textures_delta.clear();
        }
        assert_eq!(f32::from_bits(controls.stem_knobs[0][0].load(Relaxed)), 0.);
        assert!(!controls.stems_loaded[0].load(Relaxed));
    }
}

#[cfg(test)]
mod inline_pad_bank_tests {
    use super::*;
    #[test]
    fn compact_cue_page_keeps_eighth_pad_inside_the_card_and_visible_clip() {
        for width in [280., 480.] {
            for height in [220., 280., 360.] {
                for six in [false, true] {
                    let ctx = egui::Context::default();
                    let mut player = Player::default();
                    player.rack.six = six;
                    let root = tempfile::tempdir().unwrap();
                    player.root = root.path().into();
                    ctx.data_mut(|data| {
                        data.insert_temp(egui::Id::unique(("card-inline-controls", 0usize)), 3u8)
                    });
                    for _ in 0..3 {
                        let mut output = ctx.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    egui::vec2(1000., 900.),
                                )),
                                ..Default::default()
                            },
                            |ui| player.card_main_deck(ui, 0, width, height),
                        );
                        output.textures_delta.clear();
                    }
                    let pad = ctx
                        .data(|data| {
                            data.get_temp::<egui::Rect>(egui::Id::unique(("hot-cue-pad", 8u16)))
                        })
                        .unwrap();
                    let clip = ctx
                        .data(|data| {
                            data.get_temp::<egui::Rect>(
                                egui::Id::unique(("hot-cue-pad", 8u16)).with("clip"),
                            )
                        })
                        .unwrap();
                    let (card, _) = ctx
                        .data(|data| {
                            data.get_temp::<(egui::Rect, egui::LayerId)>(egui::Id::unique((
                                "rack-main-extent",
                                0usize,
                            )))
                        })
                        .unwrap();
                    assert!(
                        clip.expand(1.).contains_rect(pad),
                        "Eighth cue clipped: width{width},height{height},six{six}: pad{pad:?},clip{clip:?}"
                    );
                    assert!(card.expand(1.).contains_rect(pad));
                    assert!(
                        card.height() <= height + 25.,
                        "Compact cue page must not expand into Library: {card:?}, requested{height}"
                    );
                    assert!(player.audio.is_none());
                }
            }
        }
    }
    fn render_budget_deck(
        ctx: &egui::Context,
        player: &mut Player,
        width: f32,
        height: f32,
        events: Vec<egui::Event>,
    ) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width + 40., height + 40.),
                )),
                ..Default::default()
            },
            |ui| {
                ui.set_clip_rect(egui::Rect::from_min_size(
                    ui.next_widget_position(),
                    egui::vec2(width, height),
                ));
                player.card_main_deck(ui, 0, width, height);
            },
        );
        output.textures_delta.clear();
    }

    #[test]
    fn default_deck_reserves_both_cue_rows_before_growing_faders() {
        for (width, height) in [(365., 400.), (560., 440.), (560., 700.)] {
            let ctx = egui::Context::default();
            crate::skin::configure(&ctx);
            let root = tempfile::tempdir().unwrap();
            let mut player = Player {
                root: root.path().into(),
                ..Default::default()
            };
            player.loaded_snapshot[0] = Some(amp_core::Track {
                path: "missing-fixture.wav".into(),
                title: "Fixture".into(),
                preparation: Default::default(),
            });
            for samples in [false, true] {
                ctx.data_mut(|data| {
                    data.insert_temp(egui::Id::unique(("card-pad-bank-sampler", 0usize)), samples)
                });
                for _ in 0..6 {
                    render_budget_deck(&ctx, &mut player, width, height, Vec::new());
                }
                let (mut bank, mut clip) = ctx
                    .data(|data| {
                        data.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                            "card-pad-bank-visible",
                            0usize,
                        )))
                    })
                    .expect("pad bank rendered");
                // Nine sampler pads need more vertical space than two cue rows.
                // On the shortest card, use its real in-place scroll rather than
                // shrinking pads or pretending every control fits simultaneously.
                if samples && height == 400. && !clip.contains_rect(bank) {
                    let pointer = egui::pos2(bank.center().x, clip.bottom() - 8.);
                    for _ in 0..6 {
                        render_budget_deck(
                            &ctx,
                            &mut player,
                            width,
                            height,
                            vec![
                                egui::Event::PointerMoved(pointer),
                                egui::Event::MouseWheel {
                                    unit: egui::MouseWheelUnit::Point,
                                    phase: egui::TouchPhase::Move,
                                    source: egui::MouseWheelSource::Unknown,
                                    delta: egui::vec2(0., -80.),
                                    modifiers: Default::default(),
                                },
                            ],
                        );
                    }
                    (bank, clip) = ctx
                        .data(|data| {
                            data.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                                "card-pad-bank-visible",
                                0usize,
                            )))
                        })
                        .unwrap();
                }
                assert!(
                    clip.expand(1.).contains_rect(bank),
                    "Bank clipped samples{samples} at{width}x{height}: {bank:?} /{clip:?}"
                );
                if !samples {
                    for number in [1u16, 8] {
                        let (rect, clip) = ctx.data(|data| {
                            (
                                data.get_temp::<egui::Rect>(egui::Id::unique((
                                    "hot-cue-pad",
                                    number,
                                )))
                                .expect("cue rendered"),
                                data.get_temp::<egui::Rect>(
                                    egui::Id::unique(("hot-cue-pad", number)).with("clip"),
                                )
                                .expect("cue clip"),
                            )
                        });
                        assert!(
                            clip.expand(1.).contains_rect(rect),
                            "Cue{number} clipped with faders at{width}x{height}: {rect:?} /{clip:?}"
                        );
                    }
                }
            }
            assert!(player.audio.is_none());
        }
    }

    #[test]
    fn default_faders_follow_resizing_and_preserve_mixer_values() {
        let ctx = egui::Context::default();
        crate::skin::configure(&ctx);
        let root = tempfile::tempdir().unwrap();
        let mut player = Player {
            root: root.path().into(),
            ..Default::default()
        };
        player.fader = 0.37;
        player.channel_gain[0] = 0.62;
        let gains = player.channel_gain;
        let mut measured = Vec::new();
        for height in [400., 440., 400.] {
            for _ in 0..6 {
                render_budget_deck(&ctx, &mut player, 365., height, Vec::new());
            }
            let (fader, clip) = ctx
                .data(|data| {
                    data.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                        "visible-mixer-fader",
                        "VOLUME",
                    )))
                })
                .expect("volume fader rendered");
            assert!(clip.expand(1.).contains_rect(fader));
            measured.push(fader.height());
        }
        assert!(
            measured[1] > measured[0] + 20.,
            "More space must grow the fader: {measured:?}"
        );
        assert!(
            (measured[2] - measured[0]).abs() < 2.,
            "Shrinking must restore its usable size: {measured:?}"
        );
        assert_eq!(player.channel_gain, gains);
        assert_eq!(player.fader, 0.37);
        assert!(player.audio.is_none());
    }

    #[test]
    fn wide_tall_deck_preserves_useful_fader_travel_beside_the_platter() {
        let ctx = egui::Context::default();
        crate::skin::configure(&ctx);
        let root = tempfile::tempdir().unwrap();
        let mut player = Player {
            root: root.path().into(),
            ..Default::default()
        };
        for _ in 0..6 {
            render_budget_deck(&ctx, &mut player, 800., 700., Vec::new());
        }
        let (fader, clip) = ctx
            .data(|data| {
                data.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                    "visible-mixer-fader",
                    "VOLUME",
                )))
            })
            .unwrap();
        assert!(clip.expand(1.).contains_rect(fader));
        assert!(
            fader.height() >= 64.,
            "A large deck must not starve fader travel: {fader:?}"
        );
        let (bank, clip) = ctx
            .data(|data| {
                data.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                    "card-pad-bank-visible",
                    0usize,
                )))
            })
            .unwrap();
        assert!(clip.expand(1.).contains_rect(bank));
        assert!(player.audio.is_none());
    }

    #[test]
    fn loaded_deck_pitch_does_not_clip_to_the_platter_height() {
        let ctx = egui::Context::default();
        crate::skin::configure(&ctx);
        let root = tempfile::tempdir().unwrap();
        let mut player = Player {
            root: root.path().into(),
            ..Default::default()
        };
        let mut preparation = amp_core::Preparation::default();
        preparation.analysis = Some(amp_core::preparation::AnalysisInfo {
            engine: "fixture".into(),
            duration: 180.,
            tempo_confidence: 0.9,
            key_confidence: 0.9,
            reviewed: false,
        });
        preparation.extensions.insert(
            "artist".into(),
            serde_json::json!("Generated ensemble with a long artist credit"),
        );
        preparation.bpm = Some(128.);
        preparation
            .extensions
            .insert("energy".into(), serde_json::json!(0.7));
        player.loaded_snapshot[0] = Some(amp_core::Track {
            path: "missing-fixture.wav".into(),
            title: "Generated long title with an extended intro".into(),
            preparation,
        });
        for height in [600., 700.] {
            for _ in 0..6 {
                render_budget_deck(&ctx, &mut player, 800., height, Vec::new());
            }
            let (pitch, clip) = ctx
                .data(|data| {
                    data.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                        "card-pitch-visible",
                        0usize,
                    )))
                })
                .expect("pitch rendered");
            assert!(
                clip.contains_rect(pitch),
                "Pitch clipped to platter: {pitch:?} / {clip:?}"
            );
        }
        assert!(player.audio.is_none());
    }

    #[test]
    fn cue_sampler_toggle_keeps_both_banks_in_place_without_starting_audio() {
        let ctx = egui::Context::default();
        let mut player = Player::default();
        let root = tempfile::tempdir().unwrap();
        player.root = root.path().into();
        player.fader = 0.37;
        player.loaded_snapshot[0] = Some(amp_core::Track {
            path: "missing.mp3".into(),
            title: "Test".into(),
            preparation: Default::default(),
        });
        let before = player.sampler.snapshot(None);
        let cues = player.loaded_snapshot[0]
            .as_ref()
            .unwrap()
            .preparation
            .clone();
        let loaded = player.loaded;
        let mut point = egui::Pos2::ZERO;
        for frame in 0..7 {
            let events = match frame {
                1 | 2 | 4 | 5 => vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 1 || frame == 4,
                        modifiers: Default::default(),
                    },
                ],
                _ => vec![],
            };
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(380., 900.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(egui::Rect::from_min_size(
                        ui.next_widget_position(),
                        egui::vec2(365., 760.),
                    )));
                    player.card_main_deck(ui, 0, 365., 760.);
                },
            );
            output.textures_delta.clear();
            point = ctx
                .data(|data| {
                    data.get_temp::<egui::Rect>(egui::Id::unique(("card-pad-toggle", 0usize)))
                })
                .unwrap()
                .center();
            for label in ["VOC", "BEAT", "INST", "FILTER", "VOLUME", "PHONES"] {
                let (rect, clip) = ctx
                    .data(|data| {
                        data.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::unique((
                            "visible-mixer-fader",
                            label,
                        )))
                    })
                    .expect("Faders stay present beside either bank");
                assert!(
                    clip.contains_rect(rect),
                    "{label} must stay visible beside cue/sampler bank"
                );
            }
            let samples = ctx
                .data(|data| {
                    data.get_temp::<bool>(egui::Id::unique(("card-pad-bank-sampler", 0usize)))
                })
                .unwrap();
            if frame == 3 {
                assert!(samples, "Actual toggle must display sampler pads in place");
            }
            if frame == 0 || frame == 6 {
                assert!(!samples);
                let rect = |number: u16| {
                    ctx.data(|data| {
                        data.get_temp::<egui::Rect>(egui::Id::unique(("hot-cue-pad", number)))
                    })
                    .unwrap()
                };
                for number in 1..=4 {
                    assert_eq!(rect(number).top(), rect(1).top());
                }
                for number in 5..=8 {
                    assert_eq!(rect(number).top(), rect(5).top());
                }
                assert!(rect(5).top() > rect(1).bottom());
                let clip = ctx
                    .data(|data| {
                        data.get_temp::<egui::Rect>(
                            egui::Id::unique(("hot-cue-pad", 8u16)).with("clip"),
                        )
                    })
                    .unwrap();
                assert!(
                    clip.contains_rect(rect(1)) && clip.contains_rect(rect(8)),
                    "Both cue rows must fit with the mixer"
                );
            }
        }
        assert_eq!(player.sampler.snapshot(None), before);
        assert_eq!(
            serde_json::to_value(&player.loaded_snapshot[0].as_ref().unwrap().preparation).unwrap(),
            serde_json::to_value(&cues).unwrap()
        );
        assert_eq!(player.loaded, loaded);
        assert_eq!(player.fader, 0.37);
        assert!(player.audio.is_none());
        assert!(
            !ctx.data(|data| data.get_temp::<bool>(tool_key(0)))
                .unwrap_or(false)
        );
    }
}
