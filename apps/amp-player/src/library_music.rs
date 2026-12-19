//! Library › Music: one list of every song, device chips on top, a ☰ menu on
//! each row and a side panel for the selected song. Replaces the old browser
//! with its rows of buttons, check boxes and folder tree.

use crate::library_transport::Command;
use crate::menu_sheet::{self, Header, Item};
use crate::{Player, skin, track_columns};
use eframe::egui;
use egui::{Color32, RichText};

const PAD_COLORS: [Color32; 8] = [
    Color32::from_rgb(0xef, 0x44, 0x44),
    Color32::from_rgb(0xf5, 0x9e, 0x0b),
    Color32::from_rgb(0xfa, 0xcc, 0x15),
    Color32::from_rgb(0x3d, 0xdc, 0x84),
    Color32::from_rgb(0x22, 0xd3, 0xee),
    Color32::from_rgb(0x3b, 0x82, 0xf6),
    Color32::from_rgb(0xa7, 0x8b, 0xfa),
    Color32::from_rgb(0xf4, 0x72, 0xb6),
];
const ART: [Color32; 6] = [
    Color32::from_rgb(0x7c, 0x3a, 0xed),
    Color32::from_rgb(0x0e, 0x74, 0x90),
    Color32::from_rgb(0xb4, 0x53, 0x09),
    Color32::from_rgb(0xbe, 0x12, 0x3c),
    Color32::from_rgb(0x33, 0x41, 0x55),
    Color32::from_rgb(0x15, 0x80, 0x3d),
];
const ROW: f32 = 48.;

/// A stable colour square for songs without cover art in the list.
pub(crate) fn art_color(path: &std::path::Path) -> Color32 {
    let hash = path
        .to_string_lossy()
        .bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    ART[hash as usize % ART.len()]
}

/// Energy on a 0–10 scale from the analysis, if it has one.
pub(crate) fn energy10(track: &amp_core::Track) -> Option<u8> {
    track
        .preparation
        .extensions
        .get("energy")
        .and_then(|v| v.as_f64())
        .map(|e| (e.clamp(0., 1.) * 10.).round() as u8)
}

/// What the analysis column says, and its colours (text, fill).
pub(crate) fn analysis_state(track: &amp_core::Track) -> (&'static str, Color32, Color32) {
    let p = &track.preparation;
    if p.analysis.is_none() {
        (
            "Waiting",
            Color32::from_rgb(0xfc, 0xd3, 0x4d),
            Color32::from_rgb(0x3a, 0x2a, 0x0c),
        )
    } else if p.manual_override {
        (
            "Your cues",
            Color32::from_rgb(0x93, 0xc5, 0xfd),
            Color32::from_rgb(0x1e, 0x2a, 0x3d),
        )
    } else {
        (
            "Analysed",
            Color32::from_rgb(0x86, 0xef, 0xac),
            Color32::from_rgb(0x14, 0x30, 0x1f),
        )
    }
}

fn energy_bars(ui: &mut egui::Ui, energy: Option<u8>) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(70., 16.), egui::Sense::hover());
    for bar in 0..10u8 {
        let x = rect.left() + bar as f32 * 7.;
        let color = match energy {
            Some(e) if bar < e => match bar {
                0..=3 => Color32::from_rgb(0x3b, 0x82, 0xf6),
                4..=6 => Color32::from_rgb(0xf5, 0x9e, 0x0b),
                _ => Color32::from_rgb(0xef, 0x44, 0x44),
            },
            _ => ui.visuals().faint_bg_color,
        };
        ui.painter().rect_filled(
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(5., 16.)),
            1.5,
            color,
        );
    }
}

fn pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(if ui.visuals().dark_mode {
            bg
        } else {
            bg.gamma_multiply(0.25)
        })
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .size(12.)
                    .strong()
                    .color(if ui.visuals().dark_mode {
                        fg
                    } else {
                        fg.linear_multiply(0.6)
                    }),
            )
        });
}

/// Saved servers as (id, name), read from disk at most every 10 seconds.
pub(crate) fn saved_servers_cached(ctx: &egui::Context) -> Vec<(String, String)> {
    let id = egui::Id::unique("library-saved-servers");
    if let Some((when, list)) =
        ctx.data(|d| d.get_temp::<(std::time::Instant, Vec<(String, String)>)>(id))
        && when.elapsed() < std::time::Duration::from_secs(10)
    {
        return list;
    }
    let list: Vec<(String, String)> = crate::saved_servers::all()
        .unwrap_or_default()
        .into_iter()
        .map(|s| (s.id, if s.alias.is_empty() { s.name } else { s.alias }))
        .collect();
    ctx.data_mut(|d| d.insert_temp(id, (std::time::Instant::now(), list.clone())));
    list
}

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Song(usize),
    Add,
    Playlist(usize),
}

impl Player {
    pub(super) fn library_music(&mut self, ui: &mut egui::Ui, height: f32) {
        self.download_requests_window(ui.ctx());
        self.ensure_library_builder(false);
        if let Some((when, message)) = &self.library_builder.added {
            if let Some(left) = std::time::Duration::from_secs(10).checked_sub(when.elapsed()) {
                ui.strong(message);
                ui.ctx().request_repaint_after(left);
            } else {
                self.library_builder.added = None;
            }
        }
        if self.selected.is_none() && self.library.as_ref().is_some_and(|l| !l.tracks.is_empty()) {
            self.selected = Some(0);
        }
        // The song panel needs room; narrow hosts (the Player's Library
        // beside its queue, phones) show the list alone.
        let with_side = ui.available_width() >= 900.;
        let side = if with_side {
            (ui.available_width() * 0.27).clamp(300., 380.)
        } else {
            0.
        };
        let main = if with_side {
            (ui.available_width() - side - 16.).max(420.)
        } else {
            ui.available_width()
        };
        let mut picked: Option<(Pick, usize)> = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(main, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.music_top(ui, &mut picked);
                    let chip = ui
                        .ctx()
                        .data_mut(|d| d.get_persisted::<String>(egui::Id::unique("music-device")))
                        .unwrap_or_default();
                    let remote = chip.strip_prefix("device:").and_then(|id| {
                        crate::library_devices::devices(ui.ctx(), None)
                            .into_iter()
                            .find(|r| r.id == id)
                    });
                    match remote {
                        Some(device) => self.remote_device_songs(ui, &device),
                        None => self.music_list(ui, (height - 120.).max(160.), &mut picked),
                    }
                },
            );
            if with_side {
                ui.allocate_ui_with_layout(
                    egui::vec2(side, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| self.music_side(ui, height, &mut picked),
                );
            }
        });
        self.playlist_suggestions_ui(ui);
        self.music_menus(ui.ctx(), &mut picked);
        if let Some((pick, item)) = picked {
            self.music_action(ui.ctx(), pick, item);
        }
    }

    fn music_top(&mut self, ui: &mut egui::Ui, picked: &mut Option<(Pick, usize)>) {
        let _ = picked;
        ui.horizontal(|ui| {
            crate::library_view::header(ui);
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search songs, artists, playlists")
                    .desired_width((ui.available_width() - 52.).max(160.)),
            );
            menu_sheet::button(
                ui,
                egui::Id::unique("music-add"),
                "Add music and import",
                36.,
            );
        });
        ui.add_space(6.);
        // Devices this computer can list songs for: itself, then each saved
        // server (its songs open under Playlists › server for now).
        let servers = saved_servers_cached(ui.ctx());
        let chip = egui::Id::unique("music-device");
        let current = ui
            .ctx()
            .data_mut(|d| d.get_persisted::<String>(chip))
            .unwrap_or_else(|| "all".into());
        ui.horizontal_wrapped(|ui| {
            let choose = |ui: &mut egui::Ui, key: &str, name: &str, online: Option<bool>| {
                let on = current == key;
                let dot = match online {
                    Some(true) => Color32::from_rgb(0x3d, 0xdc, 0x84),
                    Some(false) => Color32::from_rgb(0xf8, 0x71, 0x71),
                    None => ui.visuals().weak_text_color(),
                };
                let text = RichText::new(format!("●  {name}")).size(13.).strong();
                let response = ui.add(
                    egui::Button::new(if on {
                        text.color(ui.visuals().panel_fill)
                    } else {
                        text
                    })
                    .fill(if on {
                        ui.visuals().text_color()
                    } else {
                        Color32::TRANSPARENT
                    })
                    .corner_radius(16)
                    .min_size(egui::vec2(0., 32.)),
                );
                if !on {
                    ui.painter().circle_filled(
                        response.rect.left_center() + egui::vec2(14., 0.),
                        4.,
                        dot,
                    );
                }
                response.clicked()
            };
            if choose(ui, "all", "All devices", Some(true)) {
                ui.ctx()
                    .data_mut(|d| d.insert_persisted(chip, "all".to_string()));
            }
            if choose(ui, "pc", "This PC", Some(true)) {
                ui.ctx()
                    .data_mut(|d| d.insert_persisted(chip, "pc".to_string()));
            }
            // Phones, TVs and other PCs that share their song list with the server.
            let remotes =
                crate::library_devices::devices(ui.ctx(), self.server_library.online_authority());
            for remote in &remotes {
                let key = format!("device:{}", remote.id);
                if choose(
                    ui,
                    &key,
                    &format!("{} · {}", remote.name, remote.songs),
                    Some(true),
                ) {
                    ui.ctx().data_mut(|d| d.insert_persisted(chip, key));
                }
            }
            for (id, name) in &servers {
                if choose(ui, id, name, None) {
                    self.library_page = 12;
                }
            }
        });
        if !self.folder.as_os_str().is_empty() {
            ui.horizontal(|ui| {
                ui.weak(format!("Folder: {}", self.folder.display()));
                if ui
                    .small_button("✕")
                    .on_hover_text("Show all music")
                    .clicked()
                {
                    self.folder = std::path::PathBuf::new();
                }
            });
        }
        let (total, analysed) = self.library.as_ref().map_or((0, 0), |l| {
            (
                l.tracks.len(),
                l.tracks
                    .iter()
                    .filter(|t| t.preparation.analysis.is_some())
                    .count(),
            )
        });
        ui.horizontal(|ui| {
            ui.weak(format!(
                "{total} songs across {} devices · {analysed} analysed ·",
                1 + servers.len()
            ));
            ui.label(
                RichText::new(format!("{} waiting for analysis", total - analysed))
                    .color(skin::signal(ui)),
            );
        });
        ui.add_space(4.);
    }

    fn music_list(&mut self, ui: &mut egui::Ui, height: f32, picked: &mut Option<(Pick, usize)>) {
        let mut filtered = self.library_browser_results();
        let width = ui.available_width();
        let view = crate::library_view::current(ui.ctx());
        let shown = crate::library_view::columns(view);
        let show = |key: &str| shown.contains(&key);
        let extra: f32 = COLUMNS
            .iter()
            .filter(|(k, _, _)| show(k))
            .map(|(_, _, w)| *w)
            .sum();
        let title_w = (width - extra - 44.).max(180.);
        if view == crate::library_view::LibraryView::NewMusic {
            newest_first(ui.ctx(), &self.root, self.library.as_ref(), &mut filtered);
        }
        ui.horizontal(|ui| {
            crate::track_sort::button(ui, "library-music", "title", "TITLE", title_w);
            for (key, label, w) in COLUMNS.iter().copied().filter(|(k, _, _)| show(k)) {
                crate::track_sort::button(ui, "library-music", key, label, w);
            }
        });
        if let Some(lib) = &self.library {
            let order = crate::track_sort::rows(
                ui.ctx(),
                "library-music",
                self.library_generation,
                lib,
                &filtered,
            );
            filtered = order.iter().map(|row| filtered[*row]).collect();
        }
        let mut rows = egui::ScrollArea::vertical()
            .id_salt("library-music-rows")
            .max_height(height)
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.library_builder.scroll_to_download)
            && let Some(position) = filtered.iter().position(|&i| Some(i) == self.selected)
        {
            rows =
                rows.vertical_scroll_offset(position as f32 * (ROW + ui.spacing().item_spacing.y));
        }
        let mut select = None;
        let mut play = None;
        rows.show_rows(ui, ROW, filtered.len(), |ui, range| {
            let Some(lib) = &self.library else { return };
            for position in range {
                let index = filtered[position];
                let track = &lib.tracks[index];
                let selected = self.selected == Some(index);
                let row = ui
                    .horizontal(|ui| {
                        ui.set_height(ROW);
                        let title = ui.allocate_ui(egui::vec2(title_w, ROW), |ui| {
                            ui.horizontal(|ui| {
                                let (square, _) = ui.allocate_exact_size(
                                    egui::vec2(36., 36.),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(square, 6., art_color(&track.path));
                                ui.vertical(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(track_columns::cell(track, "title"))
                                                .strong(),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(track_columns::cell(track, "artist"))
                                                .weak()
                                                .size(13.),
                                        )
                                        .truncate(),
                                    );
                                });
                            });
                        });
                        let _ = title;
                        if show("path") {
                            ui.allocate_ui(egui::vec2(60., ROW), |ui| {
                                ui.centered_and_justified(|ui| {
                                    ui.label(RichText::new("PC").size(11.).strong())
                                        .on_hover_text("This PC")
                                });
                            });
                        }
                        for (key, w) in [("bpm", 58.), ("key", 46.)] {
                            if !show(key) {
                                continue;
                            }
                            ui.add_sized(
                                [w, ROW],
                                egui::Label::new(track_columns::cell(track, key)),
                            );
                        }
                        if show("energy") {
                            ui.allocate_ui(egui::vec2(80., ROW), |ui| {
                                ui.centered_and_justified(|ui| energy_bars(ui, energy10(track)))
                            });
                        }
                        let cues = if track.preparation.manual_override {
                            format!("{} · yours", track.preparation.manual_cues.len())
                        } else if track.preparation.cues.is_empty() {
                            "—".into()
                        } else {
                            track.preparation.cues.len().to_string()
                        };
                        if show("cues") {
                            ui.add_sized([70., ROW], egui::Label::new(RichText::new(cues).weak()));
                        }
                        if show("analysis") {
                            ui.allocate_ui(egui::vec2(96., ROW), |ui| {
                                ui.horizontal_centered(|ui| {
                                    let (text, fg, bg) = analysis_state(track);
                                    pill(ui, text, fg, bg);
                                });
                            });
                        }
                        if menu_sheet::button(
                            ui,
                            egui::Id::unique("music-song-menu"),
                            &format!("Options for {}", track.title),
                            34.,
                        )
                        .clicked()
                        {
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(egui::Id::unique("music-song-menu-index"), index)
                            });
                        }
                    })
                    .response;
                let hit = egui::Rect::from_min_max(
                    row.rect.min,
                    egui::pos2(row.rect.max.x - 44., row.rect.max.y),
                );
                let row = ui.interact(
                    hit,
                    egui::Id::unique(("music-row", index)),
                    egui::Sense::click_and_drag(),
                );
                if selected {
                    ui.painter().rect_stroke(
                        row.rect.expand(1.),
                        6.,
                        egui::Stroke::new(1.5, skin::signal(ui)),
                        egui::StrokeKind::Inside,
                    );
                }
                #[cfg(test)]
                if position == 0 {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::unique("library-first-track"), row.rect)
                    });
                }
                crate::dragdrop::source(
                    &row,
                    amp_core::music_sources::audio_path(&self.root, &track.path),
                );
                if row.clicked() {
                    select = Some(index);
                }
                if row.double_clicked() {
                    play = Some(index);
                }
                let _ = picked;
            }
        });
        if let Some(index) = select {
            self.selected = Some(index);
        }
        if let Some(index) = play {
            self.library_command(Command::Now(
                index,
                self.queue.iter().position(|&i| i == index),
            ));
        }
    }

    fn music_side(&mut self, ui: &mut egui::Ui, height: f32, picked: &mut Option<(Pick, usize)>) {
        let _ = picked;
        let Some(index) = self.selected else {
            ui.weak("Pick a song to see its sections, cues and where it is.");
            return;
        };
        let Some(track) = self
            .library
            .as_ref()
            .and_then(|l| l.tracks.get(index))
            .cloned()
        else {
            return;
        };
        crate::organized_library::cards::panel(ui, |ui| {
            ui.set_min_height((height - 30.).max(240.));
            ui.horizontal(|ui| {
                let (square, _) =
                    ui.allocate_exact_size(egui::vec2(64., 64.), egui::Sense::hover());
                ui.painter()
                    .rect_filled(square, 10., art_color(&track.path));
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 50.).max(120.));
                    ui.add(
                        egui::Label::new(RichText::new(&track.title).size(19.).strong()).truncate(),
                    );
                    ui.weak(format!(
                        "{} · {} BPM · {}",
                        track_columns::cell(&track, "artist"),
                        track_columns::cell(&track, "bpm"),
                        track_columns::cell(&track, "key")
                    ));
                });
                if menu_sheet::button(
                    ui,
                    egui::Id::unique("music-song-menu"),
                    &format!("Options for {}", track.title),
                    40.,
                )
                .clicked()
                {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::unique("music-song-menu-index"), index)
                    });
                }
            });
            ui.add_space(8.);
            self.lookup.cover(ui, &self.root, &track);
            if let Some(profile) = amp_core::energy_profile::read(&track.preparation) {
                let width = ui.available_width();
                let (strip, _) =
                    ui.allocate_exact_size(egui::vec2(width, 10.), egui::Sense::hover());
                let length = profile.duration.max(1.);
                for section in &profile.sections {
                    let a = strip.left() + (section.start / length) as f32 * width;
                    let b = strip.left() + (section.end / length) as f32 * width;
                    ui.painter().rect_filled(
                        egui::Rect::from_x_y_ranges(a..=b, strip.y_range()),
                        0.,
                        crate::section_colors::color(ui.ctx(), section, Color32::GRAY),
                    );
                }
                let (curve, _) =
                    ui.allocate_exact_size(egui::vec2(width, 44.), egui::Sense::hover());
                let points: Vec<_> = profile
                    .curve
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        egui::pos2(
                            curve.left() + i as f32 / profile.curve.len().max(2) as f32 * width,
                            curve.bottom() - (*v as f32).clamp(0., 1.) * curve.height(),
                        )
                    })
                    .collect();
                ui.painter().add(egui::Shape::line(
                    points,
                    egui::Stroke::new(2.5, skin::signal(ui)),
                ));
                ui.horizontal_wrapped(|ui| {
                    for section in &profile.sections {
                        ui.small(section.display_name());
                    }
                });
            }
            ui.add_space(6.);
            ui.horizontal(|ui| {
                let cues = if track.preparation.manual_override {
                    &track.preparation.manual_cues
                } else {
                    &track.preparation.cues
                };
                for (slot, color) in PAD_COLORS.iter().enumerate() {
                    let set = cues.iter().any(|c| c.number == Some(slot as u16 + 1));
                    let (pad, _) =
                        ui.allocate_exact_size(egui::vec2(28., 28.), egui::Sense::hover());
                    ui.painter().rect_filled(
                        pad,
                        6.,
                        if set {
                            *color
                        } else {
                            ui.visuals().faint_bg_color
                        },
                    );
                    ui.painter().text(
                        pad.center(),
                        egui::Align2::CENTER_CENTER,
                        (slot + 1).to_string(),
                        egui::FontId::proportional(12.),
                        if set {
                            Color32::BLACK
                        } else {
                            ui.visuals().weak_text_color()
                        },
                    );
                }
            });
            ui.add_space(10.);
            ui.label(RichText::new("WHERE IT IS").small().strong().weak());
            let format = track
                .path
                .extension()
                .map(|e| e.to_string_lossy().to_uppercase())
                .unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label("This PC");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(format!("{format} · original file"));
                });
            });
            if self.server_library.owns(&track.path) {
                ui.horizontal(|ui| {
                    ui.label("Home server");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.weak("Streams to all devices");
                    });
                });
            }
        });
    }

    fn song_items(&self) -> Vec<Item> {
        vec![
            Item::new("Play now"),
            Item::new("Play next").hint("After the current song"),
            Item::new("Add to queue"),
            Item::new("Send to Auto Mix"),
            Item::new("Add to playlist…").divider(),
            Item::new("Find similar songs"),
            Item::new("Edit cues & energy").divider(),
            Item::new("Re-analyze").hint("Uses Genius"),
            Item::new("Find tags & artwork"),
            Item::new("Transcribe"),
            Item::new("Copy file location").divider(),
        ]
    }

    fn music_menus(&mut self, ctx: &egui::Context, picked: &mut Option<(Pick, usize)>) {
        let add = egui::Id::unique("music-add");
        if let Some(item) = menu_sheet::show(
            ctx,
            add,
            &Header {
                title: "Add music".into(),
                subtitle: "To the library on this PC".into(),
                swatch: ctx.global_style().visuals.selection.bg_fill,
            },
            &[
                Item::new("Add music folder"),
                Item::new("Import playlist").hint("Spotify CSV, M3U, text"),
                Item::new("Open AMP playlist (.json)"),
                Item::new("Rescan all sources")
                    .divider()
                    .enabled(self.scan.is_none(), "A scan is already running"),
                Item::new("Analyze waiting songs"),
                Item::new("Songs to download")
                    .hint("Versions picked in playlists")
                    .divider(),
            ],
        ) {
            *picked = Some((Pick::Add, item));
        }
        let menu = egui::Id::unique("music-song-menu");
        let open = ctx.data(|d| d.get_temp::<usize>(egui::Id::unique("music-song-menu-index")));
        let Some(index) = open.or(self.selected) else {
            return;
        };
        let Some(track) = self
            .library
            .as_ref()
            .and_then(|l| l.tracks.get(index))
            .cloned()
        else {
            return;
        };
        let header = Header {
            title: track.title.clone(),
            subtitle: format!(
                "{} · {} BPM · {}",
                track_columns::cell(&track, "artist"),
                track_columns::cell(&track, "bpm"),
                track_columns::cell(&track, "key")
            ),
            swatch: art_color(&track.path),
        };
        if let Some(item) = menu_sheet::show(ctx, menu, &header, &self.song_items()) {
            *picked = Some((Pick::Song(index), item));
        }
        let lists = egui::Id::unique("music-add-to-playlist");
        let names: Vec<Item> = self
            .dj_browser
            .playlists
            .iter()
            .map(|(_, p)| Item::new(p.name.clone()))
            .chain(std::iter::once(Item::new("New playlist…").divider()))
            .collect();
        if let Some(item) = menu_sheet::show(
            ctx,
            lists,
            &Header {
                title: "Add to playlist".into(),
                subtitle: track.title.clone(),
                swatch: art_color(&track.path),
            },
            &names,
        ) {
            *picked = Some((Pick::Playlist(index), item));
        }
    }

    fn music_action(&mut self, ctx: &egui::Context, pick: Pick, item: usize) {
        match pick {
            Pick::Add => match item {
                0 => self.library_page = 5,
                1 => {
                    self.library_page = 2;
                    self.text_import = Some(crate::organized_library::TextImport::default());
                }
                2 => self.load_playlist(),
                3 => self.scan(),
                5 => crate::download_requests::open(ctx),
                _ => self.library_page = 6,
            },
            Pick::Playlist(index) => {
                let count = self.dj_browser.playlists.len();
                if item < count {
                    self.select_playlist_card(item);
                    self.add_indices_to_playlist(&[index]);
                } else {
                    self.library_page = 2;
                    self.new_playlist_name = Some(String::new());
                }
            }
            Pick::Song(index) => {
                self.selected = Some(index);
                let slot = self.queue.iter().position(|&i| i == index);
                let Some(track) = self
                    .library
                    .as_ref()
                    .and_then(|l| l.tracks.get(index))
                    .cloned()
                else {
                    return;
                };
                match item {
                    0 => self.library_command(Command::Now(index, slot)),
                    1 => self.library_command(Command::Next(index, slot)),
                    2 => self.library_command(Command::Append(index)),
                    3 => {
                        if let Err(error) = self.execute_control(crate::control::Action::CallSong {
                            song: amp_core::show::song_id(&track),
                            cue: None,
                            deck: crate::control::Deck::Auto,
                            execution: crate::control::Execution::AutoFade,
                        }) {
                            self.status = error;
                        }
                    }
                    4 => menu_sheet::open(ctx, egui::Id::unique("music-add-to-playlist")),
                    5 => self.find_suggestions(vec![index], false),
                    6 => self.preparer.edit(&self.root, &track),
                    7 => self
                        .preparer
                        .reanalyze(&self.root, vec![track.path.clone()]),
                    8 => {
                        self.library_page = 9;
                        self.lookup.query.clear();
                    }
                    9 => {
                        self.transcription.select_library(&self.root, &track);
                        self.library_page = 11;
                    }
                    _ => {
                        let path = amp_core::music_sources::audio_path(&self.root, &track.path);
                        ctx.copy_text(path.display().to_string());
                        self.status = "File location copied".into();
                    }
                }
            }
        }
    }
}

const COLUMNS: [(&str, &str, f32); 6] = [
    ("path", "ON", 60.),
    ("bpm", "BPM", 58.),
    ("key", "KEY", 46.),
    ("energy", "ENERGY", 80.),
    ("cues", "CUES", 70.),
    ("analysis", "ANALYSIS", 96.),
];

/// New music view: newest files first. File times are read once per
/// library size, not every frame.
fn newest_first(
    ctx: &egui::Context,
    root: &std::path::Path,
    library: Option<&amp_core::Library>,
    rows: &mut [usize],
) {
    let Some(library) = library else { return };
    let id = egui::Id::unique("library-new-music-times");
    let times = ctx.data_mut(|d| {
        d.get_temp::<std::sync::Arc<(usize, Vec<u64>)>>(id)
            .filter(|t| t.0 == library.tracks.len())
    });
    let times = times.unwrap_or_else(|| {
        let list = library
            .tracks
            .iter()
            .map(|t| {
                std::fs::metadata(root.join(&t.path))
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs())
            })
            .collect();
        let made = std::sync::Arc::new((library.tracks.len(), list));
        ctx.data_mut(|d| d.insert_temp(id, made.clone()));
        made
    });
    rows.sort_by_key(|i| std::cmp::Reverse(times.1.get(*i).copied().unwrap_or(0)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Player) {
        let dir = tempfile::tempdir().unwrap();
        for index in 0..4 {
            std::fs::write(dir.path().join(format!("song-{index}.mp3")), b"fixture").unwrap();
        }
        let mut library = amp_core::scan(dir.path()).unwrap();
        for (index, track) in library.tracks.iter_mut().enumerate() {
            track.title = format!("Track {}", index + 1);
            track.preparation.bpm = Some(120. + index as f64);
        }
        let player = Player {
            root: dir.path().into(),
            library: Some(library),
            library_page: 0,
            ..Default::default()
        };
        (dir, player)
    }

    fn run(ctx: &egui::Context, player: &mut Player, events: Vec<egui::Event>) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440., 900.),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| player.library_ui(ui));
        output.textures_delta.clear();
    }

    fn click(pos: egui::Pos2) -> Vec<egui::Event> {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(pos), button(true), button(false)]
    }

    #[test]
    fn row_menu_queues_the_song_without_starting_playback() {
        let ctx = egui::Context::default();
        let (_dir, mut player) = fixture();
        for _ in 0..3 {
            run(&ctx, &mut player, vec![]);
        }
        let row = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("library-first-track")))
            .expect("the Music page lists songs");
        // The ☰ sits just right of the row's click area.
        let burger = egui::pos2(row.right() + 22., row.center().y);
        run(&ctx, &mut player, click(burger));
        assert!(menu_sheet::is_open(
            &ctx,
            egui::Id::unique("music-song-menu")
        ));
        for _ in 0..8 {
            run(&ctx, &mut player, vec![]);
        }
        let add_to_queue = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("menu-sheet-item", 2usize))))
            .expect("the song menu is drawn");
        run(&ctx, &mut player, click(add_to_queue.center()));
        assert_eq!(player.queue.len(), 1);
        assert!(player.playing.iter().all(|p| !p));
        assert!(!menu_sheet::is_open(
            &ctx,
            egui::Id::unique("music-song-menu")
        ));
    }

    #[test]
    fn energy_and_analysis_labels() {
        let (_dir, player) = fixture();
        let mut track = player.library.unwrap().tracks[0].clone();
        assert_eq!(energy10(&track), None);
        track
            .preparation
            .extensions
            .insert("energy".into(), serde_json::json!(0.74));
        assert_eq!(energy10(&track), Some(7));
        assert_eq!(analysis_state(&track).0, "Waiting");
        track.preparation.manual_override = true;
        track.preparation.analysis = Some(amp_core::preparation::AnalysisInfo {
            engine: "test".into(),
            duration: 100.,
            tempo_confidence: 1.,
            key_confidence: 1.,
            reviewed: false,
        });
        assert_eq!(analysis_state(&track).0, "Your cues");
    }
}
