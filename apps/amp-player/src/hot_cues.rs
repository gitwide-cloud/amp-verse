use eframe::egui;
// Visible hot-cue slots shared by main and auxiliary decks.
use amp_core::{
    Preparation,
    preparation::{self, Cue},
};
use std::path::Path;
#[derive(Clone, Copy)]
pub enum Action {
    Jump(f64),
    Set(u16),
    Clear(u16),
}
pub fn slot(p: &Preparation, number: u16) -> Option<&Cue> {
    p.manual_cues
        .iter()
        .chain(&p.cues)
        .find(|c| c.number == Some(number))
}
/// A beat offset is not bar one; show bar positions only from an explicit anchor.
pub(super) fn bar_number(p: &Preparation, seconds: f64) -> Option<u64> {
    let bpm = p
        .bpm
        .filter(|bpm| bpm.is_finite() && (40. ..=300.).contains(bpm))?;
    let anchor = p
        .extensions
        .get("mix_bar_anchor")?
        .as_f64()
        .filter(|anchor| anchor.is_finite() && *anchor >= 0.)?;
    if !seconds.is_finite() || seconds < anchor {
        return None;
    }
    (((seconds - anchor) / (240. / bpm) + 1e-9).floor() as u64).checked_add(1)
}
pub fn pads(ui: &mut egui::Ui, p: Option<&Preparation>, accent: egui::Color32) -> Option<Action> {
    pads_count(ui, p, accent, 8)
}
pub fn pads_count(
    ui: &mut egui::Ui,
    p: Option<&Preparation>,
    accent: egui::Color32,
    count: usize,
) -> Option<Action> {
    pads_count_named(ui, p, accent, count, true)
}
pub fn pads_count_named(
    ui: &mut egui::Ui,
    p: Option<&Preparation>,
    accent: egui::Color32,
    count: usize,
    heading: bool,
) -> Option<Action> {
    pads_styled(
        ui,
        p,
        accent,
        count,
        heading,
        if count == 4 { 30. } else { 40. },
        false,
        false,
    )
}
/// Hot cue pads at a chosen height. Tall pads (the DJ deck cards) use the
/// Winamp LCD look; `mirror` lays pad 1 on the right for deck B.
#[allow(clippy::too_many_arguments)]
pub fn pads_styled(
    ui: &mut egui::Ui,
    p: Option<&Preparation>,
    accent: egui::Color32,
    count: usize,
    heading: bool,
    pad_height: f32,
    mirror: bool,
    lcd: bool,
) -> Option<Action> {
    let tall = lcd;
    let mut action = None;
    if count == 8 && heading {
        ui.label("HOT CUES");
    }
    let columns = if count == 8 || ui.available_width() >= 210. {
        4
    } else {
        2
    };
    let width = ((ui.available_width() - ui.spacing().item_spacing.x * (columns - 1) as f32)
        / columns as f32)
        .max(30.);
    for row in 0..count / columns {
        let layout = if mirror {
            egui::Layout::right_to_left(egui::Align::Center)
        } else {
            egui::Layout::left_to_right(egui::Align::Center)
        };
        let size = egui::vec2(ui.available_width(), pad_height);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            for col in 0..columns {
                let number = (row * columns + col + 1) as u16;
                let cue = p.and_then(|p| slot(p, number));
                let response = ui
                    .add_enabled_ui(p.is_some(), |ui| {
                        let mut button = egui::Button::new("").stroke(egui::Stroke::new(
                            if tall { 2. } else { 1. },
                            accent.gamma_multiply(if tall { 0.9 } else { 0.6 }),
                        ));
                        if tall {
                            button = button.fill(crate::skin::BLACK).corner_radius(3);
                        }
                        ui.add_sized(egui::vec2(width, pad_height), button)
                    })
                    .inner;
                #[cfg(test)]
                ui.ctx().data_mut(|data| {
                    data.insert_temp(egui::Id::unique(("hot-cue-pad", number)), response.rect)
                });
                #[cfg(test)]
                ui.ctx().data_mut(|data| {
                    data.insert_temp(
                        egui::Id::unique(("hot-cue-pad", number)).with("clip"),
                        ui.clip_rect(),
                    )
                });
                let painter = ui.painter().with_clip_rect(response.rect.shrink(2.));
                let color = if cue.is_some() {
                    accent
                } else {
                    ui.visuals().weak_text_color()
                };
                painter.text(
                    if count == 4 {
                        response.rect.center()
                    } else {
                        response.rect.center_top() + egui::vec2(0., 3.)
                    },
                    if count == 4 {
                        egui::Align2::CENTER_CENTER
                    } else {
                        egui::Align2::CENTER_TOP
                    },
                    format!("{number}"),
                    if tall {
                        egui::FontId::monospace((pad_height * 0.38).clamp(13., 20.))
                    } else {
                        egui::FontId::proportional(if count == 4 { 13. } else { 11. })
                    },
                    color,
                );
                let time = cue.map_or_else(
                    || "Set cue".into(),
                    |cue| {
                        p.and_then(|p| bar_number(p, cue.seconds)).map_or_else(
                            || format!("{:02}:{:05.2}", cue.seconds as u64 / 60, cue.seconds % 60.),
                            |bar| {
                                format!(
                                    "Bar{bar} {}:{:02}",
                                    cue.seconds as u64 / 60,
                                    cue.seconds as u64 % 60
                                )
                            },
                        )
                    },
                );
                // Short LCD pads: number on top, time below; the name moves
                // to the tooltip.
                let roomy = !tall || pad_height >= 46.;
                if count != 4 {
                    if let Some(cue) = cue.filter(|_| roomy) {
                        painter.text(
                            response.rect.center(),
                            egui::Align2::CENTER_CENTER,
                            &cue.label,
                            egui::FontId::proportional(10.),
                            color,
                        );
                    }
                    painter.text(
                        response.rect.center_bottom() - egui::vec2(0., 3.),
                        egui::Align2::CENTER_BOTTOM,
                        time,
                        egui::FontId::proportional(9.),
                        color,
                    );
                }
                let response = response.on_hover_text(cue.map_or(
                    "Click to save the current position. Right-click for cue options.".into(),
                    |cue| {
                        format!(
                            "{} · {:.3}s. Click to jump; right-click to edit.",
                            cue.label, cue.seconds
                        )
                    },
                ));
                if response.clicked() {
                    action = Some(cue.map_or(Action::Set(number), |c| Action::Jump(c.seconds)));
                }
                response.context_menu(|ui| {
                    if ui.button("Set at current position").clicked() {
                        action = Some(Action::Set(number));
                        ui.close();
                    }
                    if cue.is_some() && ui.button("Clear cue").clicked() {
                        action = Some(Action::Clear(number));
                        ui.close();
                    }
                });
            }
        });
    }
    // Tall deck-card pads have no room below; extra cues live in the
    // deck's cue tools ("···").
    if let Some(p) = p.filter(|_| !tall) {
        let extra: Vec<_> = p
            .manual_cues
            .iter()
            .chain(&p.cues)
            .filter(|cue| cue.number.is_none_or(|number| number > 8))
            .collect();
        if !extra.is_empty() {
            ui.menu_button("More saved / analysis cues", |ui| {
                for cue in extra {
                    if ui
                        .button(format!("{} · {:.2}s", cue.label, cue.seconds))
                        .clicked()
                    {
                        action = Some(Action::Jump(cue.seconds));
                        ui.close();
                    }
                }
            });
        }
    }
    action
}
pub fn edit(
    root: &Path,
    path: &Path,
    loaded: &Preparation,
    action: Action,
    position: f64,
) -> Result<Preparation, String> {
    let number = match action {
        Action::Set(n) | Action::Clear(n) => n,
        Action::Jump(_) => return Err("Jump does not edit metadata".into()),
    };
    let (mut current, revision) = preparation::load_with_revision(path)?;
    if slot(&current, number) != slot(loaded, number) {
        return Err(
            "This cue changed on another device. Reload the track before editing it.".into(),
        );
    }
    if !(1..=8).contains(&number) || !position.is_finite() || position < 0. {
        return Err("Invalid cue position or slot".into());
    }
    let previous = slot(&current, number).cloned();
    current.manual_cues.retain(|c| c.number != Some(number));
    current.cues.retain(|c| c.number != Some(number));
    if matches!(action, Action::Set(_)) {
        let mut cue = previous.unwrap_or_else(|| Cue {
            id: format!("manual-hot-cue-{number}"),
            label: format!("Cue {number}"),
            kind: "hot_cue".into(),
            number: Some(number),
            ..Default::default()
        });
        cue.seconds = position;
        current.manual_cues.push(cue);
    }
    current.manual_override = true;
    current.schema_version = Some(1);
    preparation::save_if_unchanged(
        root,
        &amp_core::relative_folder(path, root).ok_or("Track is outside the library")?,
        &current,
        revision.as_deref(),
    )?;
    Ok(current)
}
/// Keep the current playback analysis snapshot intact when a user edits pads.
pub fn update_snapshot(target: &mut Preparation, saved: Preparation) {
    target.manual_cues = saved.manual_cues;
    target.cues = saved.cues;
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistent_edits_merge_unrelated_fields_and_reject_stale_cues() {
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("song.wav");
        std::fs::write(&audio, b"original audio").unwrap();
        let original = Preparation::default();
        let first = edit(dir.path(), &audio, &original, Action::Set(1), 12.).unwrap();
        assert_eq!(
            preparation::load(&audio).unwrap().manual_cues[0].seconds,
            12.
        );
        assert!(edit(dir.path(), &audio, &original, Action::Set(1), 20.).is_err());
        let (mut other, revision) = preparation::load_with_revision(&audio).unwrap();
        other.bpm = Some(128.);
        preparation::save_if_unchanged(
            dir.path(),
            Path::new("song.wav"),
            &other,
            revision.as_deref(),
        )
        .unwrap();
        let second = edit(dir.path(), &audio, &first, Action::Set(2), 24.).unwrap();
        assert_eq!(second.bpm, Some(128.));
        assert_eq!(slot(&second, 1).unwrap().seconds, 12.);
        let cleared = edit(dir.path(), &audio, &second, Action::Clear(1), 24.).unwrap();
        assert!(slot(&cleared, 1).is_none());
        assert!(slot(&cleared, 2).is_some());
        assert_eq!(std::fs::read(&audio).unwrap(), b"original audio");
    }
    #[test]
    fn slots_use_saved_numbers_not_vector_order() {
        let mut p = Preparation::default();
        p.manual_cues.push(Cue {
            number: Some(7),
            seconds: 12.,
            ..Default::default()
        });
        assert!(slot(&p, 1).is_none());
        assert_eq!(slot(&p, 7).unwrap().seconds, 12.);
    }
    #[test]
    fn cue_updates_keep_loaded_tempo() {
        let mut loaded = Preparation {
            bpm: Some(120.),
            ..Default::default()
        };
        let saved = Preparation {
            bpm: Some(130.),
            ..Default::default()
        };
        update_snapshot(&mut loaded, saved);
        assert_eq!(loaded.bpm, Some(120.));
    }
}

#[cfg(test)]
mod bar_position_tests {
    use super::*;
    #[test]
    fn cue_bar_positions_require_a_real_bar_anchor() {
        let mut p = Preparation {
            bpm: Some(120.),
            beat_offset: Some(0.),
            ..Default::default()
        };
        assert_eq!(bar_number(&p, 18.), None);
        p.extensions
            .insert("mix_bar_anchor".into(), serde_json::json!(2.));
        assert_eq!(bar_number(&p, 18.), Some(9));
        assert_eq!(bar_number(&p, 1.99), None);
        assert_eq!(bar_number(&p, f64::NAN), None);
        assert_eq!(bar_number(&p, f64::MAX), None);
    }
}
