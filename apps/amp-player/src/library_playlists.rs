//! Library › Playlists: device chips on top, one group of cards per device,
//! and a ☰ bar on every card. "Edit songs" opens the playlist's own page.

use crate::library_music::art_color;
use crate::menu_sheet::{self, Header, Item};
use crate::{Player, skin};
use eframe::egui;
use egui::{Color32, RichText};
use std::path::PathBuf;
use std::sync::Arc;

const CARD_W: f32 = 220.;
const CARD_H: f32 = 168.;

#[derive(Clone)]
struct Card {
    kind: CardKind,
    name: String,
    count: String,
    pills: Vec<&'static str>,
    status: String,
    status_color: Color32,
    color: Color32,
}

#[derive(Clone)]
enum CardKind {
    /// Index into `dj_browser.playlists`.
    Saved(usize, PathBuf, Option<String>),
    /// Smart playlist id.
    Smart(String),
    /// A saved server: its playlists open under server playlists.
    Server,
}

fn editing_id() -> egui::Id {
    egui::Id::unique("playlists-editing")
}

impl Player {
    pub(super) fn library_playlists(&mut self, ui: &mut egui::Ui, height: f32) {
        if ui
            .ctx()
            .data(|d| d.get_temp::<bool>(editing_id()))
            .unwrap_or(false)
        {
            self.playlist_editor_page(ui, height);
            return;
        }
        if self.playlist_preview.root != self.root {
            self.playlist_preview = Default::default();
        }
        ui.horizontal(|ui| {
            let search = egui::Id::unique("playlists-search");
            let mut text = ui
                .ctx()
                .data(|d| d.get_temp::<String>(search))
                .unwrap_or_default();
            ui.add(
                egui::TextEdit::singleline(&mut text)
                    .hint_text("Search playlists")
                    .desired_width((ui.available_width() - 52.).max(160.)),
            );
            ui.ctx().data_mut(|d| d.insert_temp(search, text));
            menu_sheet::button(
                ui,
                egui::Id::unique("playlists-new"),
                "New or import a playlist",
                36.,
            );
        });
        self.new_playlist_prompt(ui);
        self.text_import_ui(ui);
        ui.add_space(6.);
        let chip_id = egui::Id::unique("playlists-device");
        let device = ui
            .ctx()
            .data_mut(|d| d.get_persisted::<String>(chip_id))
            .unwrap_or_else(|| "all".into());
        let servers = crate::library_music::saved_servers_cached(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            let mut chips = vec![
                ("all".to_string(), "All devices".to_string()),
                ("pc".into(), "This PC".into()),
            ];
            chips.extend(servers.iter().cloned());
            for (key, name) in chips {
                let on = device == key;
                let text = RichText::new(name).size(13.).strong();
                if ui
                    .add(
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
                    )
                    .clicked()
                {
                    ui.ctx().data_mut(|d| d.insert_persisted(chip_id, key));
                }
            }
        });
        let query = ui
            .ctx()
            .data(|d| d.get_temp::<String>(egui::Id::unique("playlists-search")))
            .unwrap_or_default()
            .to_lowercase();
        let mut groups: Vec<(String, String, Vec<Card>)> = Vec::new();
        if device == "all" || device == "pc" {
            let mut cards = Vec::new();
            for (index, (path, list)) in self.dj_browser.playlists.iter().enumerate() {
                let owner = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|stem| self.playlist_sync.other_owner(&format!("normal_{stem}")));
                cards.push(Card {
                    kind: CardKind::Saved(index, path.clone(), owner.clone()),
                    name: list.name.clone(),
                    count: format!("{} songs", list.tracks.len()),
                    pills: vec![if owner.is_some() {
                        "Shared"
                    } else {
                        "On this PC"
                    }],
                    status: owner.map_or_else(
                        || "Saved on this PC".into(),
                        |o| format!("Made on {o} · read only"),
                    ),
                    status_color: Color32::GRAY,
                    color: art_color(path),
                });
            }
            for list in self.show_editor.playlists(&self.run.settings) {
                cards.push(Card {
                    kind: CardKind::Smart(list.id.clone()),
                    name: list.name.clone(),
                    count: crate::show_editor::source_summary(&list),
                    pills: vec!["Smart"],
                    status: if self.show_editor.playlist_unsaved(&list.id) {
                        "Unsaved changes".into()
                    } else {
                        "Rules pick the songs".into()
                    },
                    status_color: Color32::GRAY,
                    color: art_color(std::path::Path::new(&list.id)),
                });
            }
            cards.retain(|c| query.is_empty() || c.name.to_lowercase().contains(&query));
            groups.push((
                "This PC".into(),
                format!("{} playlists", cards.len()),
                cards,
            ));
        }
        for (id, name) in &servers {
            if device == "all" || &device == id {
                groups.push((
                    name.clone(),
                    "Server playlists, sync and sharing".into(),
                    vec![Card {
                        kind: CardKind::Server,
                        name: format!("Open {name}"),
                        count: "Browse, play, save offline".into(),
                        pills: vec!["Server"],
                        status: String::new(),
                        status_color: Color32::GRAY,
                        color: Color32::from_rgb(0x33, 0x41, 0x55),
                    }],
                ));
            }
        }
        let mut action: Option<(Card, usize)> = None;
        egui::ScrollArea::vertical()
            .id_salt("playlist-groups")
            .max_height((height - 120.).max(200.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (name, note, cards) in &groups {
                    ui.add_space(10.);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(name).size(16.).strong());
                        ui.weak(note);
                    });
                    ui.add_space(6.);
                    if cards.is_empty() {
                        ui.weak("No playlists yet. Use ☰ to create or import one.");
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(12., 12.);
                        for card in cards {
                            if let Some(picked) = self.playlist_card(ui, card) {
                                action = Some((card.clone(), picked));
                            }
                        }
                    });
                }
            });
        self.playlist_menus(ui, &groups);
        if let Some((card, picked)) = action {
            self.open_playlist_card(ui, &card, picked);
        }
    }

    /// Draws one card. Returns Some(0) when the card itself is clicked; the
    /// bottom bar opens the card's ☰ menu.
    fn playlist_card(&mut self, ui: &mut egui::Ui, card: &Card) -> Option<usize> {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(CARD_W, CARD_H), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        let fill = ui.visuals().faint_bg_color;
        painter.rect_filled(rect, 14., fill);
        let band = egui::Rect::from_min_size(rect.min, egui::vec2(CARD_W, 64.));
        painter.rect_filled(
            band,
            egui::CornerRadius {
                nw: 14,
                ne: 14,
                sw: 0,
                se: 0,
            },
            card.color,
        );
        let mut x = band.left() + 10.;
        for pill in &card.pills {
            let galley = painter.layout_no_wrap(
                pill.to_string(),
                egui::FontId::proportional(11.),
                Color32::WHITE,
            );
            let pill_rect = egui::Rect::from_min_size(
                egui::pos2(x, band.bottom() - 26.),
                egui::vec2(galley.size().x + 16., 18.),
            );
            painter.rect_filled(pill_rect, 9., Color32::from_black_alpha(190));
            painter.galley(pill_rect.min + egui::vec2(8., 2.), galley, Color32::WHITE);
            x = pill_rect.right() + 6.;
        }
        let text = ui.visuals().text_color();
        painter.text(
            egui::pos2(rect.left() + 12., band.bottom() + 10.),
            egui::Align2::LEFT_TOP,
            &card.name,
            egui::FontId::proportional(15.),
            text,
        );
        painter.text(
            egui::pos2(rect.left() + 12., band.bottom() + 30.),
            egui::Align2::LEFT_TOP,
            &card.count,
            egui::FontId::proportional(13.),
            ui.visuals().weak_text_color(),
        );
        painter.text(
            egui::pos2(rect.left() + 12., band.bottom() + 52.),
            egui::Align2::LEFT_TOP,
            &card.status,
            egui::FontId::proportional(12.),
            card.status_color,
        );
        let top = egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.bottom() - 42.));
        let bar = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 42.), rect.max);
        let open = ui
            .interact(top, response.id.with("open"), egui::Sense::click())
            .on_hover_text("Open");
        let menu = ui
            .interact(bar, response.id.with("menu"), egui::Sense::click())
            .on_hover_text(format!("Options for {}", card.name));
        menu.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                format!("Options for {}", card.name),
            )
        });
        if menu.hovered() {
            painter.rect_filled(
                bar,
                egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 14,
                    se: 14,
                },
                ui.visuals().widgets.hovered.weak_bg_fill,
            );
        }
        painter.line_segment(
            [bar.left_top(), bar.right_top()],
            egui::Stroke::new(1., ui.visuals().widgets.noninteractive.bg_stroke.color),
        );
        for dy in [-5., 0., 5.] {
            let y = bar.center().y + dy;
            painter.line_segment(
                [
                    egui::pos2(bar.right() - 30., y),
                    egui::pos2(bar.right() - 14., y),
                ],
                egui::Stroke::new(2., text),
            );
        }
        #[cfg(test)]
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(("playlist-card-bar", card.name.clone())),
                bar,
            )
        });
        if menu.clicked() {
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique("playlist-menu-card"), card.name.clone())
            });
            menu_sheet::open(ui.ctx(), egui::Id::unique("playlist-menu"));
        }
        open.clicked().then_some(usize::MAX)
    }

    fn card_items(card: &Card) -> Vec<Item> {
        match &card.kind {
            CardKind::Saved(_, _, Some(_)) => vec![
                Item::new("Play"),
                Item::new("Send to Auto Mix"),
                Item::new("Add to queue"),
                Item::new("Copy to my playlists")
                    .divider()
                    .hint("Then you can change it"),
            ],
            CardKind::Saved(..) => vec![
                Item::new("Play"),
                Item::new("Send to Auto Mix").hint("Loads it into the DJ"),
                Item::new("Add to queue"),
                Item::new("Edit songs").divider(),
                Item::new("Find similar songs"),
                Item::new("Order for mixing"),
                Item::new("Save a copy"),
                Item::new("Prepare stems").divider(),
                Item::new("Sync & sharing").hint("Server playlists"),
                Item::new("Delete playlist").divider().danger(),
            ],
            CardKind::Smart(_) => vec![
                Item::new("Edit songs & rules"),
                Item::new("Duplicate"),
                Item::new("Resync sources & rules"),
                Item::new("Prepare stems").divider(),
                Item::new("Delete Smart playlist").divider().danger(),
            ],
            CardKind::Server => vec![Item::new("Open server playlists")],
        }
    }

    fn playlist_menus(&mut self, ui: &mut egui::Ui, groups: &[(String, String, Vec<Card>)]) {
        let ctx = ui.ctx().clone();
        if let Some(item) = menu_sheet::show(
            &ctx,
            egui::Id::unique("playlists-new"),
            &Header {
                title: "New playlist".into(),
                subtitle: "Saved on this PC".into(),
                swatch: skin::accent(ui),
            },
            &[
                Item::new("New playlist"),
                Item::new("New Smart playlist").hint("Rules pick the songs"),
                Item::new("Import playlist")
                    .divider()
                    .hint("Spotify CSV, M3U, text"),
                Item::new("Open AMP playlist (.json)"),
            ],
        ) {
            match item {
                0 => self.new_playlist_name = Some(String::new()),
                1 => {
                    self.show_editor
                        .new_playlist(&self.root, &self.run.settings);
                    self.library_page = 1;
                }
                2 => self.text_import = Some(crate::organized_library::TextImport::default()),
                _ => self.load_playlist(),
            }
        }
        let name = ctx.data(|d| d.get_temp::<String>(egui::Id::unique("playlist-menu-card")));
        let card = name.and_then(|n| {
            groups
                .iter()
                .flat_map(|g| g.2.iter())
                .find(|c| c.name == n)
                .cloned()
        });
        if let Some(card) = card {
            if let Some(item) = menu_sheet::show(
                &ctx,
                egui::Id::unique("playlist-menu"),
                &Header {
                    title: card.name.clone(),
                    subtitle: format!("{} · {}", card.count, card.status),
                    swatch: card.color,
                },
                &Self::card_items(&card),
            ) {
                self.open_playlist_card(ui, &card, item);
            }
            if let CardKind::Saved(_, path, _) = &card.kind {
                let confirm = egui::Id::unique("playlist-delete-confirm");
                if menu_sheet::show(
                    &ctx,
                    confirm,
                    &Header {
                        title: format!("Delete “{}”?", card.name),
                        subtitle: "Removed from this PC and every device that syncs it. Songs stay in the library.".into(),
                        swatch: Color32::from_rgb(0xef, 0x44, 0x44),
                    },
                    &[Item::new("Delete playlist").danger(), Item::new("Keep it")],
                ) == Some(0)
                {
                    self.status = match self.delete_saved_playlist(path) {
                        Ok(message) => {
                            self.playlist_preview = Default::default();
                            message
                        }
                        Err(error) => error,
                    };
                }
            }
        }
    }

    /// Runs a card's menu item. `usize::MAX` means the card itself was clicked.
    fn open_playlist_card(&mut self, ui: &mut egui::Ui, card: &Card, item: usize) {
        match &card.kind {
            CardKind::Server => self.library_page = 12,
            CardKind::Smart(id) => {
                use crate::show_editor::PlaylistAction as A;
                match item {
                    1 => self.smart_playlist_action(ui, id, A::Duplicate),
                    2 => self.smart_playlist_action(ui, id, A::Resync),
                    3 => self.offer_smart_playlist_stems(id),
                    4 => self.smart_playlist_action(ui, id, A::Delete),
                    _ => self.smart_playlist_action(ui, id, A::Edit),
                }
            }
            CardKind::Saved(index, path, owner) => {
                self.select_playlist_card(*index);
                if owner.is_some() {
                    match item {
                        0 if self.activate_playlist_preview() => self.play_playlist_queue(),
                        1 => self.send_preview_to_auto_mix(&card.name),
                        2 => self.queue_preview_playlist(),
                        3 => {
                            if let Some(owner) = owner {
                                self.status =
                                    self.copy_saved_playlist(path, owner).unwrap_or_else(|e| e);
                            }
                        }
                        _ => self.open_playlist_editor(ui.ctx()),
                    }
                    return;
                }
                match item {
                    0 if self.activate_playlist_preview() => self.play_playlist_queue(),
                    0 => {}
                    1 => self.send_preview_to_auto_mix(&card.name),
                    2 => self.queue_preview_playlist(),
                    4 => self.find_playlist_suggestions(),
                    5 => self.edit_playlist_preview(|p| p.curate_playlist()),
                    6 => self.edit_playlist_preview(|p| p.save_playlist_copy()),
                    7 => self.offer_preview_stems(&card.name),
                    8 => self.library_page = 12,
                    9 => menu_sheet::open(ui.ctx(), egui::Id::unique("playlist-delete-confirm")),
                    _ => self.open_playlist_editor(ui.ctx()),
                }
            }
        }
    }

    fn open_playlist_editor(&mut self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(editing_id(), true));
    }

    fn send_preview_to_auto_mix(&mut self, name: &str) {
        if !self.activate_playlist_preview() {
            return;
        }
        self.run.load_regular_playlist(name.to_string());
        self.player_sequence.smart = None;
        self.player_sequence.explicit_regular = true;
        self.status = match self.execute_control(crate::control::Action::PreloadNext) {
            Ok(()) => format!("{name} is next in Auto Mix"),
            Err(error) => error,
        };
    }

    pub(super) fn offer_preview_stems(&mut self, name: &str) {
        let paths = self
            .library
            .as_ref()
            .map(|lib| {
                self.playlist_preview
                    .queue
                    .iter()
                    .filter_map(|i| lib.tracks.get(*i).map(|t| t.path.clone()))
                    .collect()
            })
            .unwrap_or_default();
        self.offer_playlist_stems(name.to_string(), paths);
    }

    fn new_playlist_prompt(&mut self, ui: &mut egui::Ui) {
        let Some(mut name) = self.new_playlist_name.clone() else {
            return;
        };
        crate::organized_library::cards::panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("New playlist");
                let field = ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .hint_text("Playlist name")
                        .desired_width(240.),
                );
                self.new_playlist_name = Some(name.clone());
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui
                    .add_enabled(!name.trim().is_empty(), egui::Button::new("Create"))
                    .clicked()
                    || enter)
                    && !name.trim().is_empty()
                {
                    match self.create_preview_playlist(&name) {
                        Ok(()) => {
                            self.new_playlist_name = None;
                            self.open_playlist_editor(ui.ctx());
                        }
                        Err(error) => self.status = error,
                    }
                }
                if ui.button("Cancel").clicked() {
                    self.new_playlist_name = None;
                }
            });
        });
    }

    /// One playlist's page: its songs, a ☰ for everything else, and the
    /// Library below when adding songs.
    fn playlist_editor_page(&mut self, ui: &mut egui::Ui, height: f32) {
        self.download_requests_window(ui.ctx());
        self.refresh_playlist_preview();
        let name = self
            .playlist_preview
            .snapshot
            .as_ref()
            .map_or("Playlist".to_string(), |(_, p)| p.name.clone());
        ui.horizontal(|ui| {
            if ui.button("‹ Playlists").clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(editing_id(), false));
                self.library_builder_close();
            }
            ui.label(RichText::new(&name).size(24.).strong());
            let length = self.library.as_ref().and_then(|lib| {
                crate::organized_library::cards::duration(
                    self.playlist_preview
                        .queue
                        .iter()
                        .filter_map(|i| lib.tracks.get(*i)),
                )
            });
            ui.weak(format!(
                "{} songs{}",
                self.playlist_preview.queue.len(),
                length.map_or_else(String::new, |time| format!(" · {time}"))
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                menu_sheet::button(
                    ui,
                    egui::Id::unique("playlist-page-menu"),
                    &format!("Options for {name}"),
                    40.,
                );
            });
        });
        ui.add_space(6.);
        if self.playlist_preview.queue.len() != self.playlist_preview.paths.len() {
            ui.colored_label(
                skin::accent(ui),
                format!(
                    "Some songs aren't available. Reconnect the source or rescan; all {} saved songs are kept.",
                    self.playlist_preview.paths.len()
                ),
            );
        }
        let (ready, waiting) = self.wanted_versions(ui.ctx());
        if !ready.is_empty() {
            ui.colored_label(
                Color32::from_rgb(0x86, 0xef, 0xac),
                format!(
                    "The version you wanted is now in the Library: {}. Select the song, then ☰ Switch version.",
                    ready.join(", ")
                ),
            );
        }
        if waiting > 0 {
            ui.weak(format!(
                "{waiting} song{} waiting for another version · Library ☰ Add music › Songs to download",
                if waiting == 1 { "" } else { "s" }
            ));
        }
        let adding = self.library_builder_open();
        self.playlist_preview_table(
            ui,
            if adding {
                160.
            } else {
                (height - 120.).max(160.)
            },
        );
        if adding {
            ui.separator();
            self.music_browser(ui, (height - 260.).max(300.), true);
        }
        self.playlist_suggestions_ui(ui);
        let companion = self
            .playlist_preview
            .snapshot
            .as_ref()
            .is_some_and(|(_, p)| p.companion_available);
        let items = [
            Item::new("Play"),
            Item::new("Send to Auto Mix").hint("Loads it into the DJ"),
            Item::new("Add to queue"),
            Item::new(if adding {
                "Done adding songs"
            } else {
                "Add songs"
            })
            .divider(),
            Item::new("Save changes"),
            Item::new("Add the current queue"),
            Item::new("Find similar songs").divider(),
            Item::new("Order for mixing"),
            Item::new("Save a copy"),
            Item::new("Prepare stems"),
            Item::new("Move selected song up").divider().enabled(
                self.playlist_preview.selected.is_some(),
                "Pick a song in the list first",
            ),
            Item::new("Move selected song down").enabled(
                self.playlist_preview.selected.is_some(),
                "Pick a song in the list first",
            ),
            Item::new("Remove selected song").enabled(
                self.playlist_preview.selected.is_some(),
                "Pick a song in the list first",
            ),
            Item::new("Switch version of selected song")
                .hint("Live, music video, remix…")
                .enabled(
                    self.playlist_preview.selected.is_some(),
                    "Pick a song in the list first",
                ),
            Item::new("Available in Companion")
                .hint(if companion { "On" } else { "Off" })
                .divider(),
            Item::new("Imported positions & missing songs").enabled(
                self.playlist_preview.snapshot.is_some(),
                "Save the playlist first",
            ),
            Item::new("Clear playlist").divider().danger(),
        ];
        if let Some(item) = menu_sheet::show(
            ui.ctx(),
            egui::Id::unique("playlist-page-menu"),
            &Header {
                title: name.clone(),
                subtitle: format!("{} songs", self.playlist_preview.queue.len()),
                swatch: skin::accent(ui),
            },
            &items,
        ) {
            match item {
                0 if self.activate_playlist_preview() => self.play_playlist_queue(),
                0 => {}
                1 => self.send_preview_to_auto_mix(&name),
                2 => self.queue_preview_playlist(),
                3 => self.library_builder_toggle(),
                4 => self.edit_playlist_preview(|p| p.save_playlist()),
                5 => {
                    let queue = self.queue.clone();
                    self.playlist_preview.queue.extend(queue);
                }
                6 => self.find_playlist_suggestions(),
                7 => self.edit_playlist_preview(|p| p.curate_playlist()),
                8 => self.edit_playlist_preview(|p| p.save_playlist_copy()),
                9 => self.offer_preview_stems(&name),
                10 | 11 => {
                    let len = self.playlist_preview.queue.len();
                    if let Some(i) = self.playlist_preview.selected.filter(|i| *i < len) {
                        let next = if item == 10 {
                            i.saturating_sub(1)
                        } else {
                            (i + 1).min(len - 1)
                        };
                        self.playlist_preview.queue.swap(i, next);
                        self.playlist_preview.selected = Some(next);
                    }
                }
                12 => {
                    let len = self.playlist_preview.queue.len();
                    if let Some(i) = self.playlist_preview.selected.take().filter(|i| *i < len) {
                        self.playlist_preview.queue.remove(i);
                    }
                }
                13 => self.open_version_sheet(ui.ctx()),
                14 => {
                    if let Some((_, list)) = &mut self.playlist_preview.snapshot {
                        list.companion_available = !list.companion_available;
                    }
                }
                15 => {
                    if let Some((path, _)) = self.playlist_preview.snapshot.clone() {
                        self.addons.plugins.imports.source_view.open(
                            &self.root,
                            path,
                            ui.ctx().clone(),
                        );
                    }
                }
                _ => {
                    self.playlist_preview.queue.clear();
                    self.playlist_preview.selected = None;
                }
            }
            self.remember_playlist_preview_paths();
        }
        if self.version_sheet(ui) {
            self.remember_playlist_preview_paths();
        }
        self.addons
            .plugins
            .imports
            .source_view
            .show(ui.ctx(), &self.root, self.library.as_ref());
        if self.addons.plugins.imports.source_view.take_changed() {
            self.scan();
        }
    }
}

/// The selected entry's song path and its versions, while the sheet is open.
type VersionSheet = (
    PathBuf,
    amp_core::playlist_versions::Song,
    Vec<amp_core::playlist_versions::Choice>,
);

fn version_sheet_id() -> egui::Id {
    egui::Id::unique("playlist-version-sheet")
}

/// Cached wanted-version notes for the open playlist: when they were
/// worked out, the ready entries' labels, and how many are still waiting.
type WantedNotes = (PathBuf, std::time::Instant, Vec<String>, usize);

impl Player {
    /// Entries of the open playlist waiting for a version: labels of those
    /// whose version is now in the Library, and how many still wait.
    fn wanted_versions(&self, ctx: &egui::Context) -> (Vec<String>, usize) {
        let (Some((doc, _)), Some(lib)) = (&self.playlist_preview.snapshot, &self.library) else {
            return (Vec::new(), 0);
        };
        let id = egui::Id::unique("playlist-wanted-notes");
        if let Some(cached) = ctx.data(|d| d.get_temp::<Arc<WantedNotes>>(id))
            && &cached.0 == doc
            && cached.1.elapsed() < std::time::Duration::from_secs(5)
        {
            return (cached.2.clone(), cached.3);
        }
        let mut ready = Vec::new();
        let mut waiting = 0;
        for wanted in amp_core::playlist_versions::wanted(&self.root, doc).into_values() {
            let song = amp_core::playlist_versions::Song {
                artist: wanted.artist.clone(),
                title: wanted.title.clone(),
                version: wanted.version.clone(),
            };
            let have = amp_core::playlist_versions::versions(lib, &song, Some(&wanted.version))
                .iter()
                .any(|c| c.version == wanted.version && c.path.is_some());
            if have {
                ready.push(format!(
                    "{} ({})",
                    wanted.title,
                    amp_core::playlist_versions::display(&wanted.version)
                ));
            } else {
                waiting += 1;
            }
        }
        let notes: WantedNotes = (
            doc.clone(),
            std::time::Instant::now(),
            ready.clone(),
            waiting,
        );
        ctx.data_mut(|d| d.insert_temp(id, Arc::new(notes)));
        (ready, waiting)
    }

    fn open_version_sheet(&mut self, ctx: &egui::Context) {
        let Some(lib) = self.library.as_ref() else {
            return;
        };
        let Some(track) = self
            .playlist_preview
            .selected
            .and_then(|i| self.playlist_preview.queue.get(i))
            .and_then(|i| lib.tracks.get(*i))
        else {
            return;
        };
        let song = amp_core::playlist_versions::of(track);
        let wanted = self
            .playlist_preview
            .snapshot
            .as_ref()
            .and_then(|(doc, _)| {
                amp_core::playlist_versions::wanted(&self.root, doc)
                    .remove(&track.path.to_string_lossy().replace('\\', "/"))
            })
            .map(|w| w.version);
        let choices = amp_core::playlist_versions::versions(lib, &song, wanted.as_deref());
        let sheet: VersionSheet = (track.path.clone(), song, choices);
        ctx.data_mut(|d| d.insert_temp(version_sheet_id(), Arc::new(sheet)));
        menu_sheet::open(ctx, version_sheet_id());
    }

    /// Shows the versions sheet; true when the playlist changed.
    fn version_sheet(&mut self, ui: &egui::Ui) -> bool {
        let ctx = &ui.ctx().clone();
        let Some(sheet) = ctx.data(|d| d.get_temp::<Arc<VersionSheet>>(version_sheet_id())) else {
            return false;
        };
        let (old, song, choices) = sheet.as_ref();
        let items: Vec<Item> = choices
            .iter()
            .map(|c| {
                let current = c.version == song.version && c.path.is_some();
                let item = Item::new(if current {
                    format!("{} · playing now", c.label)
                } else {
                    c.label.clone()
                })
                .hint(if c.path.is_some() {
                    "In the Library"
                } else {
                    "Missing · send to the Downloader"
                });
                let item = if c.path.is_none() {
                    item.danger()
                } else {
                    item
                };
                item.enabled(!current, "This entry already plays it")
            })
            .collect();
        let header = Header {
            title: format!("{} · versions", song.title),
            subtitle: format!("{} · red ones are missing", song.artist),
            swatch: skin::accent(ui),
        };
        let Some(pick) = menu_sheet::show(ctx, version_sheet_id(), &header, &items) else {
            if !menu_sheet::is_open(ctx, version_sheet_id()) {
                ctx.data_mut(|d| d.remove::<Arc<VersionSheet>>(version_sheet_id()));
            }
            return false;
        };
        ctx.data_mut(|d| d.remove::<Arc<VersionSheet>>(version_sheet_id()));
        let Some(choice) = choices.get(pick) else {
            return false;
        };
        let document = self
            .playlist_preview
            .snapshot
            .as_ref()
            .map(|(d, _)| d.clone());
        match &choice.path {
            Some(new) => {
                let (Some(lib), Some(from)) = (
                    self.library.as_ref(),
                    self.library
                        .as_ref()
                        .and_then(|l| l.tracks.iter().position(|t| &t.path == old)),
                ) else {
                    return false;
                };
                let Some(to) = lib.tracks.iter().position(|t| &t.path == new) else {
                    return false;
                };
                for entry in &mut self.playlist_preview.queue {
                    if *entry == from {
                        *entry = to;
                    }
                }
                if let Some(doc) = &document {
                    let _ = amp_core::playlist_versions::forget(&self.root, doc, old);
                }
                self.status = format!(
                    "Switched to {}. Choose Save changes to keep it.",
                    choice.label
                );
                true
            }
            None => {
                let want = amp_core::playlist_versions::Song {
                    version: choice.version.clone(),
                    ..song.clone()
                };
                let sent = match &document {
                    Some(doc) => amp_core::playlist_versions::want(&self.root, doc, old, &want),
                    None => amp_core::playlist_versions::request(&self.root, &want),
                };
                if sent.is_ok() {
                    crate::download_requests::open(ctx);
                }
                self.status = match sent {
                    Ok(r) => format!(
                        "{} isn't in the Library yet. Sent to the Downloader: \"{}\". The playlist keeps the current version until it's imported.",
                        choice.label, r.search
                    ),
                    Err(e) => format!("Couldn't send it to the Downloader: {e}"),
                };
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Player) {
        let dir = tempfile::tempdir().unwrap();
        for index in 0..4 {
            std::fs::write(dir.path().join(format!("song-{index}.mp3")), b"fixture").unwrap();
        }
        let library = amp_core::scan(dir.path()).unwrap();
        let paths: Vec<_> = library.tracks.iter().map(|t| t.path.clone()).collect();
        let mut player = Player {
            root: dir.path().into(),
            library: Some(library),
            library_page: 2,
            ..Default::default()
        };
        player.dj_browser.playlists.push((
            dir.path().join("Friday Night.json"),
            amp_core::Playlist {
                song_references: Vec::new(),
                version: 1,
                name: "Friday Night".into(),
                tracks: paths,
                companion_available: false,
                sync: None,
            },
        ));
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
    fn card_menu_queues_the_playlist_without_playing() {
        let ctx = egui::Context::default();
        let (_dir, mut player) = fixture();
        for _ in 0..3 {
            run(&ctx, &mut player, vec![]);
        }
        let bar = ctx
            .data(|d| {
                d.get_temp::<egui::Rect>(egui::Id::unique((
                    "playlist-card-bar",
                    "Friday Night".to_string(),
                )))
            })
            .expect("the playlist card is drawn");
        run(&ctx, &mut player, click(bar.center()));
        assert!(menu_sheet::is_open(&ctx, egui::Id::unique("playlist-menu")));
        for _ in 0..8 {
            run(&ctx, &mut player, vec![]);
        }
        let add_to_queue = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(("menu-sheet-item", 2usize))))
            .expect("the playlist menu is drawn");
        run(&ctx, &mut player, click(add_to_queue.center()));
        assert_eq!(player.queue.len(), 4);
        assert!(player.playing.iter().all(|p| !p));
        assert!(!menu_sheet::is_open(
            &ctx,
            egui::Id::unique("playlist-menu")
        ));
    }

    #[test]
    fn edit_songs_opens_the_playlist_page() {
        let ctx = egui::Context::default();
        let (_dir, mut player) = fixture();
        run(&ctx, &mut player, vec![]);
        player.select_playlist_card(0);
        player.open_playlist_editor(&ctx);
        run(&ctx, &mut player, vec![]);
        assert!(
            ctx.data(|d| d.get_temp::<bool>(editing_id()))
                .unwrap_or(false)
        );
        assert_eq!(player.playlist_preview.queue.len(), 4);
    }
}
