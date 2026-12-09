//! Centre mixer from the approved DJ mockup:
//! `[GAIN · HIGH MID LOW · VOL | meter] || [meter | VOL · LOW MID HIGH · GAIN]`,
//! crossfader, then Tempo · Phones · Energy. Deck B mirrors deck A.
use super::*;

/// Wide windows get the full centre mixer; the deck cards then only carry
/// stems and filter. Narrower windows keep the per-deck EQ/volume pages.
pub(super) const CENTER_MIXER_MIN_WIDTH: f32 = 1480.;
pub(super) fn center_mixer_key() -> egui::Id {
    egui::Id::unique("dj-center-mixer-active")
}
pub(super) fn center_mixer_active(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(center_mixer_key()))
        .unwrap_or(false)
}
/// Test hook: the centre mixer's fader bounds per deck and label.
#[cfg(test)]
fn record_fader(ui: &egui::Ui, d: usize, label: &str) {
    ui.ctx().data_mut(|data| {
        if let Some((rect, clip)) = data
            .get_temp::<(egui::Rect, egui::Rect)>(egui::Id::unique(("visible-mixer-fader", label)))
        {
            data.insert_temp(
                egui::Id::unique(("startup-mixer-fader", d, label.to_owned())),
                (rect, clip, ui.layer_id()),
            );
        }
    });
}
fn lcd<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .fill(skin::BLACK)
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(4, 6))
        .show(ui, |ui| {
            // Black LCD panels keep light text in every theme.
            ui.visuals_mut().override_text_color = Some(egui::Color32::from_rgb(200, 200, 220));
            body(ui)
        })
}
impl Player {
    fn center_eq_fader(&mut self, ui: &mut egui::Ui, d: usize, band: usize, height: f32) {
        let label = ["LOW", "MID", "HIGH"][band];
        ui.spacing_mut().slider_width = height;
        if dj_mixer::fader_styled(
            ui,
            label,
            &mut self.eq[d][band],
            -24. ..=12.,
            0.,
            "dB",
            accent(d),
            true,
        )
        .changed()
            && let Some(audio) = &self.audio
        {
            if self.pair().contains(&d) {
                self.run.cancel_effects(audio);
            }
            audio.set_eq(d, band, self.eq[d][band]);
        }
        #[cfg(test)]
        record_fader(ui, d, label);
    }
    fn center_volume_fader(&mut self, ui: &mut egui::Ui, d: usize, height: f32) {
        ui.spacing_mut().slider_width = height;
        if dj_mixer::fader_styled(
            ui,
            "VOL",
            &mut self.channel_gain[d],
            0. ..=1.,
            1.,
            "%",
            accent(d),
            true,
        )
        .changed()
            && let Some(audio) = &self.audio
        {
            audio.set_gain(d, self.channel_gain[d]);
        }
        #[cfg(test)]
        record_fader(ui, d, "VOL");
    }
    fn center_channel(&mut self, ui: &mut egui::Ui, side: usize, d: usize, sizes: (f32, f32)) {
        let (eq_height, volume_height) = sizes;
        let mirror = side == 1;
        lcd(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(2., 2.);
            ui.vertical_centered(|ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(
                        spectrum_color(d, self.rack.spectrum_palette),
                        egui::RichText::new(NAMES[d]).monospace().strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.small("GAIN");
                        if self.mixer_panel.gain_knob(ui, d, accent(d))
                            && let Some(audio) = &self.audio
                        {
                            self.mixer_panel.apply(audio);
                        }
                    });
                });
                ui.columns(3, |columns| {
                    for (slot, column) in columns.iter_mut().enumerate() {
                        // A: HIGH MID LOW toward the centre; B mirrors.
                        let band = if mirror { slot } else { 2 - slot };
                        column.vertical_centered(|ui| self.center_eq_fader(ui, d, band, eq_height));
                    }
                });
                ui.add_space(4.);
                let row = if mirror {
                    egui::Layout::left_to_right(egui::Align::Max)
                } else {
                    egui::Layout::right_to_left(egui::Align::Max)
                };
                let size = egui::vec2(ui.available_width(), volume_height + 22.);
                ui.allocate_ui_with_layout(size, row, |ui| {
                    ui.add_space(6.);
                    skin::meter(
                        ui,
                        self.audio.as_ref().map_or(0., |a| a.peak(d)),
                        egui::vec2(10., volume_height),
                    );
                    ui.add_space(6.);
                    ui.vertical_centered(|ui| self.center_volume_fader(ui, d, volume_height));
                });
            });
        });
    }
    pub(super) fn card_center_mixer(&mut self, ui: &mut egui::Ui, width: f32, height: f32) {
        let pair = self.pair();
        ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .stroke(egui::Stroke::new(
                        1.,
                        ui.visuals().widgets.noninteractive.bg_stroke.color,
                    ))
                    .corner_radius(4)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_width(width - 16.);
                        ui.set_min_height(height - 16.);
                        ui.spacing_mut().item_spacing.y = 4.;
                        let key = |d: usize| {
                            self.loaded_track(d)
                                .and_then(|t| t.preparation.harmonic_key.clone())
                                .unwrap_or_else(|| "--".into())
                        };
                        ui.horizontal(|ui| {
                            ui.small("MIXER");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Keys {} → {}",
                                            key(pair[0]),
                                            key(pair[1])
                                        ))
                                        .monospace()
                                        .small()
                                        .color(skin::signal(ui)),
                                    );
                                },
                            );
                        });
                        // Fixed rows below the channels: crossfader block,
                        // tempo/phones/energy row and the output button.
                        let fixed = 18. + 186. + 8.;
                        // Channel overhead: name/gain row, labels, frame, spacing.
                        let channel_fixed = 92.;
                        let room = (height - 16. - fixed - channel_fixed).max(80.);
                        let eq_height = (room * 0.38).clamp(36., 120.);
                        let volume_height = (room - eq_height).clamp(44., 240.);
                        ui.columns(2, |columns| {
                            for (side, d) in pair.into_iter().enumerate() {
                                columns[side].push_id(("center-channel", d), |ui| {
                                    self.center_channel(ui, side, d, (eq_height, volume_height))
                                });
                            }
                        });
                        // The rack sits in a vertical scroll area (unbounded
                        // height), so push the lower block down explicitly
                        // rather than using a bottom-up layout.
                        let bottom_block = 186.;
                        let used = ui.cursor().top() - ui.min_rect().top();
                        ui.add_space((height - 16. - used - bottom_block).max(0.));
                        ui.vertical_centered(|ui| {
                            self.center_crossfader(ui, pair, width - 16.);
                            self.center_tempo_phones_energy(ui, pair);
                            self.center_headphones_output(ui, width - 16.);
                        });
                    });
            },
        );
        self.card_headphones_window_center(ui.ctx());
    }
    fn center_crossfader(&mut self, ui: &mut egui::Ui, pair: [usize; 2], width: f32) {
        let fade = ui.add_sized(
            [width, 32.],
            egui::Button::new(
                egui::RichText::new("Auto crossfade")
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
            .on_hover_text("Crossfade to the other live deck using the duration below")
            .clicked()
        {
            self.auto_crossfade();
        }
        ui.horizontal(|ui| {
            ui.colored_label(
                spectrum_color(pair[0], self.rack.spectrum_palette),
                NAMES[pair[0]],
            );
            ui.spacing_mut().slider_width = (width - 80.).max(60.);
            if ui
                .add(egui::Slider::new(&mut self.fader, 0. ..=1.).show_value(false))
                .on_hover_text("Crossfader")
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
        });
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
    }
    fn center_tempo_phones_energy(&mut self, ui: &mut egui::Ui, pair: [usize; 2]) {
        let bpm = |d: usize| {
            self.loaded_track(d)
                .and_then(|t| t.preparation.bpm)
                .map(|b| b * self.deck_rate(d))
        };
        let energy = |d: usize| {
            self.loaded_track(d)
                .and_then(|t| amp_core::energy_profile::read(&t.preparation))
                .map(|p| {
                    let max = p.curve.iter().copied().fold(0f64, f64::max).max(1e-9);
                    let mean = p.curve.iter().sum::<f64>() / p.curve.len().max(1) as f64;
                    ((mean / max) * 10.).round().clamp(1., 10.) as u8
                })
        };
        let tempo = match (bpm(pair[0]), bpm(pair[1])) {
            (Some(a), Some(b)) => format!("{:+.1} BPM", b - a),
            _ => "-- BPM".into(),
        };
        let energy = match (energy(pair[0]), energy(pair[1])) {
            (Some(a), Some(b)) => format!("{a} → {b}"),
            (Some(a), None) => format!("{a} → -"),
            (None, Some(b)) => format!("- → {b}"),
            _ => "- → -".into(),
        };
        ui.columns(3, |columns| {
            columns[0].vertical_centered(|ui| {
                ui.small("Tempo");
                ui.label(
                    egui::RichText::new(tempo)
                        .monospace()
                        .color(skin::signal(ui)),
                );
            });
            columns[1].vertical_centered(|ui| {
                if self
                    .mixer_panel
                    .phones_knob(ui, egui::Color32::from_rgb(200, 200, 220))
                    && let Some(audio) = &self.audio
                {
                    self.mixer_panel.apply(audio);
                }
                ui.small("Phones");
            });
            columns[2].vertical_centered(|ui| {
                ui.small("Energy");
                ui.label(
                    egui::RichText::new(energy)
                        .monospace()
                        .color(skin::signal(ui)),
                );
            });
        });
    }
    fn center_headphones_output(&mut self, ui: &mut egui::Ui, width: f32) {
        let headphones = ui.add_sized([width, 30.], egui::Button::new(""));
        icons::draw(
            ui,
            egui::Rect::from_center_size(headphones.rect.center(), egui::vec2(20., 20.)),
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
            ui.ctx()
                .data_mut(|data| data.insert_temp(egui::Id::unique("card-headphones-open"), true));
        }
    }
    fn card_headphones_window_center(&mut self, ctx: &egui::Context) {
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
