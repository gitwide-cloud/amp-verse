//! Compact live mixer controls. Values affect the playback snapshot only.
use super::*;
use std::sync::atomic::Ordering::Relaxed;
pub struct Panel {
    gain: [f32; 6],
    kill: [[bool; 3]; 6],
    sweep: [f32; 6],
    cue: [bool; 6],
    phones_only: [bool; 6],
    cue_mix: f32,
    cue_volume: f32,
    output: Option<String>,
    devices: Vec<String>,
    scanned: bool,
    status: String,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            gain: [0.; 6],
            kill: [[false; 3]; 6],
            sweep: [0.; 6],
            cue: [false; 6],
            phones_only: [false; 6],
            cue_mix: 0.,
            cue_volume: 0.5,
            output: None,
            devices: Vec::new(),
            scanned: false,
            status: String::new(),
        }
    }
}
impl Panel {
    pub fn deck_tools(&mut self, ui: &mut egui::Ui, deck: usize, accent: egui::Color32) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            changed |= dial(ui, "Gain dB", &mut self.gain[deck], -12. ..=12., accent).changed();
            ui.label("Gain");
            changed |= dial(
                ui,
                "Filter (left low-pass; right high-pass)",
                &mut self.sweep[deck],
                -1. ..=1.,
                accent,
            )
            .changed();
            ui.label("Filter");
        });
        changed |= ui
            .toggle_value(&mut self.cue[deck], "Headphone cue")
            .on_hover_text(
                "Private pre-fader monitoring; select a headphone output in the center mixer.",
            )
            .changed();
        changed
    }
    pub fn filter_fader(&mut self, ui: &mut egui::Ui, deck: usize, accent: egui::Color32) -> bool {
        fader(
            ui,
            "FILTER",
            &mut self.sweep[deck],
            -1. ..=1.,
            0.,
            "",
            accent,
        )
        .on_hover_text("Filter: negative = low-pass; positive = high-pass; zero = off")
        .changed()
    }
    /// Per-channel input trim (dB) for the centre mixer GAIN knob.
    pub fn gain_knob(&mut self, ui: &mut egui::Ui, deck: usize, accent: egui::Color32) -> bool {
        let value = self.gain[deck];
        knob(
            ui,
            "GAIN",
            &mut self.gain[deck],
            -12. ..=12.,
            0.,
            accent,
            34.,
        )
        .on_hover_text(format!(
            "Gain {value:+.1} dB · input trim for this channel. Right-click resets."
        ))
        .changed()
    }
    /// Shared private headphone level for the centre mixer Phones knob.
    pub fn phones_knob(&mut self, ui: &mut egui::Ui, accent: egui::Color32) -> bool {
        let value = self.cue_volume;
        knob(
            ui,
            "PHONES",
            &mut self.cue_volume,
            0. ..=1.,
            0.5,
            accent,
            36.,
        )
        .on_hover_text(format!(
            "Phones {:.0}% · private headphone level; speakers and cast are unchanged",
            value * 100.
        ))
        .changed()
    }
    pub fn phones_fader(&mut self, ui: &mut egui::Ui, accent: egui::Color32) -> bool {
        fader(
            ui,
            "PHONES",
            &mut self.cue_volume,
            0. ..=1.,
            0.5,
            "%",
            accent,
        )
        .on_hover_text("Shared private headphone level; does not change speakers or live cast")
        .changed()
    }
    pub fn set_filter(&mut self, deck: usize, value: f32) {
        self.sweep[deck] = value;
    }
    pub fn toggle_cue(&mut self, deck: usize) {
        self.cue[deck] = !self.cue[deck];
    }
    pub fn apply(&self, engine: &mixer::Engine) {
        let controls = &engine.controls;
        for d in 0..6 {
            controls.trim_db[d].store(self.gain[d].to_bits(), Relaxed);
            controls.sweep[d].store(self.sweep[d].to_bits(), Relaxed);
            controls.cue[d].store(self.cue[d], Relaxed);
            controls.phones_only[d].store(self.phones_only[d], Relaxed);
            for b in 0..3 {
                controls.eq_kill[d][b].store(self.kill[d][b], Relaxed);
            }
        }
        controls.cue_blend.store(self.cue_mix.to_bits(), Relaxed);
        controls
            .cue_volume
            .store(self.cue_volume.to_bits(), Relaxed);
    }
}
/// Mixer strip: one real parameter, live units, keyboard control and explicit reset.
pub(super) fn fader(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    neutral: f32,
    unit: &str,
    accent: egui::Color32,
) -> egui::Response {
    let slim = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(slim_faders_key()))
        .unwrap_or(false);
    fader_styled(ui, label, value, range, neutral, unit, accent, slim)
}
/// While set, `fader` draws slim faders (no readout/Reset) — used by the
/// full deck card so its stems strip matches the centre mixer.
pub(super) fn slim_faders_key() -> egui::Id {
    egui::Id::unique("dj-slim-faders")
}
/// `slim` hides the value readout and Reset button (the centre mixer); the
/// value stays in the tooltip and right-click/double-click still reset.
#[allow(clippy::too_many_arguments)]
pub(super) fn fader_styled(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    neutral: f32,
    unit: &str,
    accent: egui::Color32,
    slim: bool,
) -> egui::Response {
    ui.small(label);
    let display = if unit == "%" {
        format!("{:.0}%", *value * 100.)
    } else {
        format!("{value:.1} {unit}")
    };
    // Bright deck accents identify the controls, but wash out numeric values
    // on light surfaces. Use the theme's foreground for those values instead.
    let value_color = if ui.visuals().dark_mode {
        accent
    } else {
        ui.visuals().text_color()
    };
    if !slim {
        ui.label(
            egui::RichText::new(display.clone())
                .small()
                .color(value_color),
        );
    }
    let neutral_fraction = (neutral - range.start()) / (range.end() - range.start());
    let knobs = crate::theme::control_style(ui.ctx()) == crate::theme::ControlStyle::Knobs;
    let mut response = if knobs {
        let size = ui.spacing().slider_width.clamp(30., 46.);
        knob(ui, label, value, range.clone(), neutral, accent, size)
    } else {
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = ui.spacing().slider_width.max(24.);
            ui.visuals_mut().selection.bg_fill = accent;
            ui.add(egui::Slider::new(value, range).vertical().show_value(false))
        })
        .inner
    };
    #[cfg(test)]
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            egui::Id::unique(("visible-mixer-fader", label)),
            (response.rect, ui.clip_rect()),
        );
    });
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, response.enabled(), label));
    let marker = egui::lerp(
        response.rect.bottom()..=response.rect.top(),
        neutral_fraction,
    );
    if !knobs {
        ui.painter().line_segment(
            [
                egui::pos2(response.rect.left() - 3., marker),
                egui::pos2(response.rect.right() + 3., marker),
            ],
            egui::Stroke::new(1., accent.gamma_multiply(0.45)),
        );
    }
    let reset = (!slim).then(|| {
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = 20.;
            ui.spacing_mut().button_padding.y = 1.;
            ui.spacing_mut().button_padding.x = 2.;
            ui.add_sized(
                [ui.available_width().min(42.), 20.],
                egui::Button::new(egui::RichText::new("Reset").small()),
            )
        })
        .inner
        .on_hover_text(format!("Reset {label}"))
    });
    if reset.is_some_and(|r| r.clicked())
        || response.hovered()
            && ui.input(|input| {
                input.pointer.button_down(egui::PointerButton::Secondary)
                    || input
                        .pointer
                        .button_released(egui::PointerButton::Secondary)
            })
        || response.double_clicked()
        || response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Home))
    {
        *value = neutral;
        response.mark_changed();
    }
    response.on_hover_text(format!(
        "{label} {display}: drag or use arrow keys. Right-click, double-click or Home resets."
    ))
}
/// Rotary control with a neutral detent. Drag up/down or scroll; arrows
/// step; right-click, double-click or Home return to `neutral`.
pub(super) fn knob(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    neutral: f32,
    accent: egui::Color32,
    size: f32,
) -> egui::Response {
    let (rect, mut response) =
        ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click_and_drag());
    if response.clicked() {
        response.request_focus();
    }
    let old = *value;
    let extent = range.end() - range.start();
    if response.dragged() {
        *value -= ui.input(|i| i.pointer.delta().y) * extent / 160.;
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0. {
            *value += scroll * extent / 1000.;
            ui.input_mut(|i| i.smooth_scroll_delta.y = 0.);
        }
    }
    if response.has_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::ArrowRight)) {
            *value += extent / 100.;
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::ArrowLeft))
        {
            *value -= extent / 100.;
        }
    }
    if response.secondary_clicked() || response.double_clicked() {
        *value = neutral;
    }
    *value = value.clamp(*range.start(), *range.end());
    if old != *value {
        response.mark_changed();
    }
    let center = rect.center();
    let radius = size * 0.46;
    let fraction = |v: f32| ((v - range.start()) / extent).clamp(0., 1.);
    let angle = |f: f32| std::f32::consts::PI * (0.75 + 1.5 * f);
    let painter = ui.painter();
    painter.circle_filled(center, radius, egui::Color32::from_rgb(16, 16, 22));
    // Value arc from the neutral detent to the current value.
    let (from, to) = {
        let a = fraction(neutral);
        let b = fraction(*value);
        (a.min(b), a.max(b))
    };
    let steps = 24;
    let points: Vec<egui::Pos2> = (0..=steps)
        .map(|i| {
            let f = from + (to - from) * i as f32 / steps as f32;
            let a = angle(f);
            center + egui::vec2(a.cos(), a.sin()) * (radius - 1.5)
        })
        .collect();
    painter.circle_stroke(
        center,
        radius - 1.5,
        egui::Stroke::new(2., ui.visuals().widgets.inactive.bg_stroke.color),
    );
    if to > from {
        painter.add(egui::Shape::line(points, egui::Stroke::new(3., accent)));
    }
    let a = angle(fraction(*value));
    painter.line_segment(
        [
            center + egui::vec2(a.cos(), a.sin()) * radius * 0.25,
            center + egui::vec2(a.cos(), a.sin()) * (radius - 4.),
        ],
        egui::Stroke::new(2.5, egui::Color32::from_rgb(232, 234, 237)),
    );
    if response.has_focus() {
        painter.circle_stroke(center, radius + 1.5, egui::Stroke::new(1., accent));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, label));
    response
}
pub(super) fn dial(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    accent: egui::Color32,
) -> egui::Response {
    let dial_size = ui.spacing().interact_size.y.clamp(32., 64.);
    let (rect, mut response) = ui.allocate_exact_size(
        egui::vec2(dial_size + 4., dial_size),
        egui::Sense::click_and_drag(),
    );
    if response.clicked() {
        response.request_focus();
    }
    let old = *value;
    let extent = range.end() - range.start();
    if response.dragged() {
        *value -= ui.input(|i| i.pointer.delta().y) * extent / 160.;
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0. {
            *value += scroll * extent / 1000.;
            ui.input_mut(|i| i.smooth_scroll_delta.y = 0.);
        }
    }
    if response.has_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::ArrowRight)) {
            *value += extent / 100.;
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::ArrowLeft))
        {
            *value -= extent / 100.;
        }
    }
    if response.secondary_clicked()
        || response.double_clicked()
        || (response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Home)))
    {
        *value = 0.;
    }
    *value = value.clamp(*range.start(), *range.end());
    if old != *value {
        response.mark_changed();
    }
    let center = rect.center();
    let radius = dial_size * 0.42;
    ui.painter()
        .circle_filled(center, radius, ui.visuals().widgets.inactive.bg_fill);
    ui.painter().circle_stroke(
        center,
        radius,
        egui::Stroke::new(
            1.5,
            if response.has_focus() {
                accent
            } else {
                ui.visuals().widgets.inactive.bg_stroke.color
            },
        ),
    );
    let fraction = if *value < 0. {
        0.5 * (*value - range.start()) / -range.start()
    } else {
        0.5 + 0.5 * *value / range.end()
    };
    let angle = std::f32::consts::PI * (0.75 + 1.5 * fraction);
    ui.painter().line_segment(
        [
            center,
            center + egui::vec2(angle.cos(), angle.sin()) * (radius - 3.),
        ],
        egui::Stroke::new(2., accent),
    );
    response.on_hover_text(format!("{label}: {value:.1}\nDrag up/down or scroll; double-click resets. Arrow keys adjust; Home resets."))
}
impl Player {
    pub(super) fn deck_monitor_controls(
        &mut self,
        ui: &mut egui::Ui,
        deck: usize,
        accent: egui::Color32,
        width: f32,
    ) {
        if !deck.is_multiple_of(2) {
            self.deck_headphones_button(ui, deck);
        }
        let cue = skin::deck_button(ui, "CUE", accent, width, false)
            .on_hover_text("Return to the prepared cue IN and pause");
        #[cfg(test)]
        {
            let rect = ui
                .ctx()
                .layer_transform_to_global(ui.layer_id())
                .unwrap_or_default()
                * cue.rect;
            ui.ctx().data_mut(|data| {
                data.insert_temp(egui::Id::unique(("deck-cue-bounds", deck)), rect)
            });
        }
        if cue.clicked() {
            self.recue_deck(deck);
        }
        if deck.is_multiple_of(2) {
            self.deck_headphones_button(ui, deck);
        }
    }
    pub(super) fn deck_headphones_button(&mut self, ui: &mut egui::Ui, deck: usize) {
        let selected = self.mixer_panel.phones_only[deck];
        let (rect, button) = ui.allocate_exact_size(egui::vec2(32., 38.), egui::Sense::click());
        #[cfg(test)]
        {
            let rect = ui
                .ctx()
                .layer_transform_to_global(ui.layer_id())
                .unwrap_or_default()
                * rect;
            ui.ctx().data_mut(|data| {
                data.insert_temp(egui::Id::unique(("deck-phones-bounds", deck)), rect)
            });
        }
        let color = if selected {
            if deck.is_multiple_of(2) {
                skin::ORANGE
            } else {
                skin::CYAN
            }
        } else {
            ui.visuals().text_color()
        };
        ui.painter().rect_filled(
            rect,
            4.,
            if selected {
                color.gamma_multiply(0.22)
            } else {
                ui.visuals().widgets.inactive.bg_fill
            },
        );
        let center = rect.center();
        let points = (0..=12)
            .map(|n| {
                let angle = std::f32::consts::PI + n as f32 / 12. * std::f32::consts::PI;
                center + egui::vec2(angle.cos() * 8., angle.sin() * 8. - 1.)
            })
            .collect();
        ui.painter()
            .add(egui::Shape::line(points, egui::Stroke::new(2., color)));
        for x in [-8., 8.] {
            ui.painter().rect_filled(
                egui::Rect::from_center_size(center + egui::vec2(x, 3.), egui::vec2(4., 9.)),
                1.,
                color,
            );
        }
        let button=button.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Headphones only: this deck goes to headphones, not speakers or broadcast. Click again to restore speaker routing.");
        if button.clicked() {
            if selected || self.mixer_panel.output.is_some() {
                self.mixer_panel.phones_only[deck] = !selected;
                if !selected {
                    self.mixer_panel.cue_mix = 0.;
                }
                if let Some(audio) = &self.audio {
                    self.mixer_panel.apply(audio);
                }
                self.status = if selected {
                    "Deck returned to speaker mix"
                } else {
                    "Deck routed to headphones only"
                }
                .into();
            } else {
                self.status = "Choose a separate headphone output below, then press Phones".into();
                egui::Popup::open_id(ui.ctx(), button.id.with("output"));
            }
        }
        egui::Popup::from_response(&button)
            .id(button.id.with("output"))
            .open_memory(None)
            .show(|ui| {
                self.headphone_output(ui);
            });
    }
    pub(super) fn headphone_output(&mut self, ui: &mut egui::Ui) {
        ui.set_max_width(340.);
        if !self.mixer_panel.scanned || ui.button("Refresh outputs").clicked() {
            self.mixer_panel.devices = mixer::Engine::output_names();
            self.mixer_panel.scanned = true;
        }
        let previous = self.mixer_panel.output.clone();
        egui::ComboBox::from_id_salt("dj-headphone-device")
            .width(230.)
            .truncate()
            .selected_text(previous.as_deref().unwrap_or("Headphone output: off"))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.mixer_panel.output, None, "Off");
                for device in &self.mixer_panel.devices {
                    ui.selectable_value(&mut self.mixer_panel.output, Some(device.clone()), device);
                }
            });
        if previous != self.mixer_panel.output {
            let result = self.ensure_audio().and_then(|()| {
                self.audio
                    .as_mut()
                    .unwrap()
                    .configure_monitor(self.mixer_panel.output.as_deref())
            });
            if let Err(error) = result {
                self.mixer_panel.output = previous;
                self.mixer_panel.status = error;
            } else {
                self.mixer_panel.status = "Live headphone output connected. Use a different device from the speakers for private monitoring.".into();
            }
        }
        ui.add(egui::Slider::new(&mut self.mixer_panel.cue_mix, 0. ..=1.).text("Cue / Master"));
        ui.add(egui::Slider::new(&mut self.mixer_panel.cue_volume, 0. ..=1.).text("Phones"));
        ui.label(&self.mixer_panel.status);
        ui.horizontal(|ui| {
            if ui.button("Expanded EQ").clicked() {
                self.eq_open = true;
            }
            if ui.button("Filter FX").clicked() {
                self.fx_open = true;
            }
        });
        if let Some(audio) = &self.audio {
            self.mixer_panel.apply(audio);
            if let Some(error) = audio
                .controls
                .monitor_error
                .lock()
                .ok()
                .and_then(|mut value| value.take())
            {
                self.mixer_panel.status = error;
            }
        }
    }
}

#[cfg(test)]
mod right_click_reset_tests {
    use super::*;
    #[test]
    fn right_click_resets_a_stem_dial_to_neutral() {
        let ctx = egui::Context::default();
        let mut value = -0.7;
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
                        egui::vec2(400., 300.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    point = dial(ui, "VOC", &mut value, -1. ..=1., egui::Color32::YELLOW)
                        .rect
                        .center();
                },
            );
            output.textures_delta.clear();
        }
        assert_eq!(value, 0.);
        assert_eq!(amp_core::stem_mix::gains([value, 0., 0.]), [1.; 3]);
    }
}

#[cfg(test)]
mod fader_interaction_tests {
    use super::*;
    #[test]
    fn fader_secondary_reset_uses_each_parameters_neutral() {
        for knobs in [false, true] {
            for (range, neutral, initial, unit) in [
                (-24. ..=12., 0., -12., "dB"),
                (-1. ..=1., 0., -0.7, "%"),
                (0. ..=1., 1., 0.2, "%"),
                (0. ..=1., 0.5, 0.9, "%"),
            ] {
                let ctx = egui::Context::default();
                if knobs {
                    crate::theme::set_control_style(&ctx, crate::theme::ControlStyle::Knobs);
                }
                let mut value = initial;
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
                                egui::vec2(300., 240.),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            point = fader(
                                ui,
                                "Control",
                                &mut value,
                                range.clone(),
                                neutral,
                                unit,
                                egui::Color32::CYAN,
                            )
                            .rect
                            .center();
                        },
                    );
                    output.textures_delta.clear();
                }
                assert_eq!(
                    value, neutral,
                    "Reset must restore the actual DSP parameter's neutral (knobs: {knobs})"
                );
            }
        }
    }
}
