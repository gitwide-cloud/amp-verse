use super::*;

pub(crate) const CATEGORIES: &[&str] = &[
    "Appearance",
    "About",
    "Player",
    "Library & sync",
    "DJ / Auto Mix",
    "Lab",
    "Casting & receiver",
    "Remote & passwords",
    "Add-ons & updates",
    "Podcasts",
];
impl Player {
    pub(super) fn open_quick_settings(&self, ctx: &egui::Context, category: &str) {
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("quick-settings-category"),
                category.to_owned(),
            )
        });
    }
    pub(super) fn quick_settings_window(&mut self, ctx: &egui::Context) {
        let id = egui::Id::unique("quick-settings-category");
        let Some(mut category) = ctx.data(|d| d.get_temp::<String>(id)) else {
            return;
        };
        let mut open = true;
        egui::Window::new("Settings")
            .id(egui::Id::unique("quick-settings-window"))
            .open(&mut open)
            .default_width(640.)
            .default_height(600.)
            .max_width((ctx.viewport_rect().width() - 24.).max(240.))
            .resizable(true)
            .vscroll(true)
            .max_height((ctx.viewport_rect().height() - 60.).max(180.))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for name in CATEGORIES {
                        ui.selectable_value(&mut category, (*name).to_owned(), *name);
                    }
                });
                ui.separator();
                match category.as_str() {
                    "About" => {
                        ui.heading(format!("AMP Verse {}", env!("CARGO_PKG_VERSION")));
                        if let Some(bytes) = amp_core::memory::resident_bytes() {
                            ui.label(format!("App memory · {} MiB", bytes >> 20));
                        }
                    }
                    "Appearance" => {
                        ui.heading("Appearance");
                        theme::selector(ui);
                        section_colors::settings(ui);
                        if ui.button("Separate module windows").clicked() {
                            self.workspace.enabled = false;
                        }
                    }
                    "Casting & receiver" => {
                        self.cast.receiver_controls(ui, &self.root);
                        ui.separator();
                        if ui.button("Cast my current Player / DJ audio…").clicked() {
                            ctx.data_mut(|d| {
                                d.insert_temp(egui::Id::unique("quick-cast-open"), true)
                            });
                        }
                    }
                    "Remote & passwords" => self.remote_access_controls(ui),
                    "DJ / Auto Mix" => {
                        ui.heading("DJ / Auto Mix");
                        loudness_settings::show(ui, &self.root);
                        ui.separator();
                        let mut enabled = self.run.auto;
                        if ui.checkbox(&mut enabled, "Auto Mix").changed()
                            && let Err(error) =
                                self.execute_control(control::Action::AutoDj { enabled })
                        {
                            self.status = error;
                        }
                        if ui
                            .button("Mixing, tempo, stems and deck settings…")
                            .clicked()
                        {
                            self.open_dj_settings(ctx);
                        }
                    }
                    "Library & sync" => {
                        ui.heading("Library & sync");
                        crate::device_pairing::name_controls(ui);
                        ui.separator();
                        egui::CollapsingHeader::new("Genius API & lyrics")
                            .show(ui, |ui| self.genius_api_settings(ui));
                        if ui.button("Server playlists & sync…").clicked() {
                            self.workspace.pane = 1;
                            self.library_page = 12;
                            open_page(ctx);
                        }
                        if ui.button("Music folders…").clicked() {
                            self.workspace.pane = 1;
                            self.library_page = 5;
                            open_page(ctx);
                        }
                    }
                    "Add-ons & updates" => {
                        ui.heading("Add-ons & updates");
                        ui.label(self.addons.settings_summary());
                        if ui.button("Open add-ons & updates…").clicked() {
                            self.workspace.pane = 5;
                            open_page(ctx);
                        }
                    }
                    "Podcasts" => {
                        ui.heading("Podcasts");
                        ui.label(self.podcasts.get().map_or_else(
                            || "Open Podcasts to check subscriptions and new episodes".into(),
                            |p| p.settings_summary(),
                        ));
                        if ui.button("Open podcasts…").clicked() {
                            self.workspace.pane = 6;
                            open_page(ctx);
                        }
                    }
                    "Lab" => {
                        ui.heading("Lab");
                        if ui.button("Open audio editors and downloads…").clicked() {
                            self.workspace.pane = 3;
                            self.lab_open = true;
                            open_page(ctx);
                        }
                    }
                    _ => {
                        ui.heading("Player");
                        loudness_settings::show(ui, &self.root);
                        ui.separator();
                        if ui.button("Open Player and audio controls…").clicked() {
                            self.workspace.pane = 0;
                            open_page(ctx);
                        }
                    }
                }
            });
        let navigate = ctx
            .data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("quick-settings-navigate")))
            .unwrap_or(false);
        if navigate {
            self.lab_open = self.workspace.pane == 3;
            if self.workspace.pane != 5 {
                self.addons.plugins.hide();
            }
        }
        ctx.data_mut(|d| {
            if open && !navigate {
                d.insert_temp(id, category);
            } else {
                d.remove::<String>(id);
            }
        });
    }
}

fn open_page(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("quick-settings-navigate"), true));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_category_opens_without_changing_audio_or_instantiating_cast() {
        let ctx = egui::Context::default();
        let mut player = Player::default();
        let owner = player.playback_owner;
        let auto = player.run.auto;
        // Opening settings and the neutral categories must not start a receiver,
        // discover devices, change the source or toggle Auto Mix.
        for category in [
            "Appearance",
            "About",
            "Player",
            "Library & sync",
            "DJ / Auto Mix",
            "Lab",
            "Podcasts",
        ] {
            player.open_quick_settings(&ctx, category);
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                player.quick_settings_window(ui.ctx())
            });
            output.textures_delta.clear();
            assert_eq!(player.playback_owner, owner);
            assert_eq!(player.run.auto, auto);
            assert!(player.cast.get().is_none());
        }
        assert_eq!(CATEGORIES.len(), 10);
    }
}
