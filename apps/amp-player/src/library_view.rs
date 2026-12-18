//! Library views: each add-on opens the Library in its own view, and the ☰
//! next to the view's name switches to any other. Switching never moves you
//! to another add-on; the view only changes the columns and filters.

use crate::menu_sheet::{self, Header, Item};
use eframe::egui;
use egui::{Color32, RichText};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum LibraryView {
    Basic,
    Full,
    Dj,
    Lab,
    NewMusic,
    PlayingOut,
    Managing,
}

pub const ALL: [LibraryView; 7] = [
    LibraryView::Basic,
    LibraryView::Full,
    LibraryView::Dj,
    LibraryView::Lab,
    LibraryView::NewMusic,
    LibraryView::PlayingOut,
    LibraryView::Managing,
];

impl LibraryView {
    pub fn name(self) -> &'static str {
        match self {
            Self::Basic => "Basic",
            Self::Full => "Full Library",
            Self::Dj => "DJ",
            Self::Lab => "Lab",
            Self::NewMusic => "New music",
            Self::PlayingOut => "Playing out",
            Self::Managing => "Managing",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::Basic => "Play, queue and playlists",
            Self::Full => "Everything on every device",
            Self::Dj => "Tempo, key, energy and cues",
            Self::Lab => "Analysis, cues, stems",
            Self::NewMusic => "Newest songs first",
            Self::PlayingOut => "Cast-ready playlists",
            Self::Managing => "Sync, sharing, sources",
        }
    }
    pub fn color(self) -> Color32 {
        match self {
            Self::Basic => Color32::from_rgb(0xe8, 0xeb, 0xf0),
            Self::Full => Color32::from_rgb(0xc3, 0xca, 0xd5),
            Self::Dj => Color32::from_rgb(0xff, 0xd2, 0x29),
            Self::Lab => Color32::from_rgb(0xa7, 0x8b, 0xfa),
            Self::NewMusic => Color32::from_rgb(0xf4, 0x72, 0xb6),
            Self::PlayingOut => Color32::from_rgb(0x22, 0xd3, 0xee),
            Self::Managing => Color32::from_rgb(0x3d, 0xdc, 0x84),
        }
    }
    /// The view an add-on opens in until the user picks another there.
    pub fn default_for(host: &str) -> Self {
        match host {
            "player" => Self::Basic,
            "dj" => Self::Dj,
            "lab" => Self::Lab,
            "downloader" => Self::NewMusic,
            "cast" => Self::PlayingOut,
            "manage" => Self::Managing,
            _ => Self::Full,
        }
    }
    pub fn host_name(host: &str) -> &'static str {
        match host {
            "player" => "Player",
            "dj" => "DJ",
            "lab" => "Lab",
            "downloader" => "Downloader",
            "cast" => "Cast & Remote",
            "manage" => "Server Manager",
            _ => "Library",
        }
    }
}

/// Columns the Music list shows in each view, after TITLE.
pub fn columns(view: LibraryView) -> &'static [&'static str] {
    match view {
        LibraryView::Basic | LibraryView::NewMusic => &["path"],
        LibraryView::PlayingOut | LibraryView::Managing => &["path", "analysis"],
        LibraryView::Dj => &["bpm", "key", "energy", "cues"],
        LibraryView::Lab => &["bpm", "key", "cues", "analysis"],
        LibraryView::Full => &["path", "bpm", "key", "energy", "cues", "analysis"],
    }
}

fn host_id() -> egui::Id {
    egui::Id::unique("library-view-host")
}

fn view_id(host: &str) -> egui::Id {
    egui::Id::unique(("library-view", host.to_string()))
}

/// Which add-on is drawing the Library this frame.
pub fn set_host(ctx: &egui::Context, host: &'static str) {
    ctx.data_mut(|d| d.insert_temp(host_id(), host));
}

pub fn host(ctx: &egui::Context) -> &'static str {
    ctx.data(|d| d.get_temp::<&'static str>(host_id()))
        .unwrap_or("library")
}

pub fn current(ctx: &egui::Context) -> LibraryView {
    let host = host(ctx);
    ctx.data_mut(|d| d.get_persisted::<LibraryView>(view_id(host)))
        .unwrap_or_else(|| LibraryView::default_for(host))
}

pub fn set(ctx: &egui::Context, view: LibraryView) {
    let host = host(ctx);
    ctx.data_mut(|d| d.insert_persisted(view_id(host), view));
}

/// The "{View} view" label and its ☰. Returns the newly picked view, if any.
pub fn header(ui: &mut egui::Ui) -> Option<LibraryView> {
    let view = current(ui.ctx());
    let menu = egui::Id::unique("library-view-menu");
    ui.horizontal(|ui| {
        egui::Frame::new()
            .stroke(egui::Stroke::new(1., view.color()))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{} view", view.name()))
                        .size(12.)
                        .strong()
                        .color(if ui.visuals().dark_mode {
                            view.color()
                        } else {
                            ui.visuals().text_color()
                        }),
                )
            });
        menu_sheet::button(ui, menu, "Switch Library view", 32.);
    });
    let items: Vec<Item> = ALL
        .iter()
        .map(|v| {
            Item::new(v.name()).hint(if *v == view {
                "✓ ".to_string() + v.hint()
            } else {
                v.hint().to_string()
            })
        })
        .collect();
    let picked = menu_sheet::show(
        ui.ctx(),
        menu,
        &Header {
            title: "Library view".into(),
            subtitle: format!(
                "Changes the Library here · you stay in {}",
                LibraryView::host_name(host(ui.ctx()))
            ),
            swatch: view.color(),
        },
        &items,
    )?;
    let chosen = ALL[picked];
    set(ui.ctx(), chosen);
    Some(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_add_on_has_its_own_default_and_choice() {
        let ctx = egui::Context::default();
        set_host(&ctx, "player");
        assert_eq!(current(&ctx), LibraryView::Basic);
        set(&ctx, LibraryView::Dj);
        assert_eq!(current(&ctx), LibraryView::Dj);
        set_host(&ctx, "library");
        assert_eq!(current(&ctx), LibraryView::Full);
        set_host(&ctx, "player");
        assert_eq!(
            current(&ctx),
            LibraryView::Dj,
            "the Player remembers its own view"
        );
        assert_eq!(
            LibraryView::default_for("downloader"),
            LibraryView::NewMusic
        );
    }
}
