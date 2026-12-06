//! Event-completed library setting IO. Rendering never reads or writes the NAS.
use amp_core::loudness::settings::{self, Settings};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
#[derive(Clone)]
enum View {
    Loading,
    Ready { current: Settings, draft: f64 },
    Error(String),
}
type Shared = Arc<Mutex<View>>;
fn submit(root: PathBuf, state: Shared, ctx: egui::Context, edit: Option<(Settings, Settings)>) {
    if let Ok(mut view) = state.lock() {
        *view = View::Loading;
    }
    let destination = state.clone();
    let repaint = ctx.clone();
    let result = std::thread::Builder::new()
        .name("playback-setting".into())
        .spawn(move || {
            let loaded = match edit {
                Some((before, next)) => settings::save(&root, before, next),
                None => settings::load(&root),
            };
            if let Ok(mut view) = destination.lock() {
                *view = match loaded {
                    Ok(current) => View::Ready {
                        current,
                        draft: current.target_lufs,
                    },
                    Err(error) => View::Error(error),
                };
            }
            repaint.request_repaint();
        });
    if let Err(error) = result {
        if let Ok(mut view) = state.lock() {
            *view = View::Error(error.to_string());
        }
        ctx.request_repaint();
    }
}
pub(super) fn show(ui: &mut egui::Ui, root: &Path) {
    let id = egui::Id::unique(("library-loudness-target", root));
    let known = ui.ctx().data(|data| data.get_temp::<Shared>(id));
    let state = known.unwrap_or_else(|| {
        let state = Arc::new(Mutex::new(View::Loading));
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, state.clone()));
        submit(root.into(), state.clone(), ui.ctx().clone(), None);
        state
    });
    let view = match state.lock() {
        Ok(view) => view.clone(),
        Err(_) => {
            ui.label("Playback settings are unavailable");
            return;
        }
    };
    ui.heading("Music volume");
    ui.label("One loudness target for this library's Player, DJ and server. New loads use the saved level; current songs keep their gain.");
    match view {
        View::Loading => {
            ui.spinner();
            ui.label("Loading or saving playback level...");
        }
        View::Error(error) => {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
            if ui.button("Refresh playback level").clicked() {
                submit(root.into(), state, ui.ctx().clone(), None);
            }
        }
        View::Ready { current, mut draft } => {
            if ui
                .add(
                    egui::Slider::new(&mut draft, -24. ..=-9.)
                        .step_by(1.)
                        .text("LUFS"),
                )
                .changed()
                && let Ok(mut view) = state.lock()
            {
                *view = View::Ready { current, draft };
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        draft != current.target_lufs,
                        egui::Button::new("Save playback level"),
                    )
                    .clicked()
                {
                    submit(
                        root.into(),
                        state.clone(),
                        ui.ctx().clone(),
                        Some((
                            current,
                            Settings {
                                target_lufs: draft,
                                ..current
                            },
                        )),
                    );
                }
                if ui.button("Refresh").clicked() {
                    submit(root.into(), state.clone(), ui.ctx().clone(), None);
                }
                ui.small("Default: -14 LUFS");
            });
        }
    }
}
