//! The ☰ menu used across the Library: one button per song, playlist or
//! screen opens a menu over a slightly darkened window. Click outside, press
//! ✕ or Esc, or pick an item to close it. The DJ view keeps direct buttons.

use eframe::egui;
use egui::{Color32, Id, RichText};

const OPEN: &str = "menu-sheet-open";
const DANGER: Color32 = Color32::from_rgb(0xfc, 0xa5, 0xa5);

pub struct Header {
    pub title: String,
    pub subtitle: String,
    pub swatch: Color32,
}

#[derive(Clone)]
pub struct Item {
    pub label: String,
    pub hint: String,
    pub divider: bool,
    pub danger: bool,
    pub enabled: bool,
    pub disabled_reason: &'static str,
}

impl Item {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            hint: String::new(),
            divider: false,
            danger: false,
            enabled: true,
            disabled_reason: "",
        }
    }
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
    /// A thin line above this item, to group the menu.
    pub fn divider(mut self) -> Self {
        self.divider = true;
        self
    }
    /// Shown in red: removes or deletes something.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn enabled(mut self, enabled: bool, reason: &'static str) -> Self {
        self.enabled = enabled;
        self.disabled_reason = reason;
        self
    }
}

fn open_id(ctx: &egui::Context) -> Option<Id> {
    ctx.data(|d| d.get_temp::<Id>(Id::unique(OPEN)))
}

pub fn open(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.insert_temp(Id::unique(OPEN), id));
}

pub fn close(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Id>(Id::unique(OPEN)));
}

pub fn is_open(ctx: &egui::Context, id: Id) -> bool {
    open_id(ctx) == Some(id)
}

/// The ☰ button. `what` names the thing for screen readers, e.g. "Options for Levels".
pub fn button(ui: &mut egui::Ui, id: Id, what: &str, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, what));
    let visuals = ui.style().interact(&response);
    let open_now = is_open(ui.ctx(), id);
    if response.hovered() || open_now {
        ui.painter()
            .rect_filled(rect, 8., visuals.weak_bg_fill.gamma_multiply(1.4));
    }
    let stroke = egui::Stroke::new(2., visuals.fg_stroke.color);
    let half = size * 0.25;
    for dy in [-size * 0.18, 0., size * 0.18] {
        let y = rect.center().y + dy;
        ui.painter().line_segment(
            [
                egui::pos2(rect.center().x - half, y),
                egui::pos2(rect.center().x + half, y),
            ],
            stroke,
        );
    }
    if response.clicked() {
        open(ui.ctx(), id);
    }
    response.on_hover_text(what)
}

/// Shows the menu when `id` is the open one. Returns the picked item's index.
pub fn show(ctx: &egui::Context, id: Id, header: &Header, items: &[Item]) -> Option<usize> {
    if !is_open(ctx, id) {
        ctx.animate_bool_with_time(id.with("pop"), false, 0.);
        return None;
    }
    let grow = ctx.animate_bool_with_time(id.with("pop"), true, 0.22);
    let mut picked = None;
    let mut closing = false;
    let dark = ctx.global_style().visuals.dark_mode;
    let frame = egui::Frame::new()
        .fill(if dark {
            Color32::from_rgb(0x10, 0x14, 0x1b)
        } else {
            ctx.global_style().visuals.window_fill
        })
        .stroke(egui::Stroke::new(
            1.,
            if dark {
                Color32::from_rgb(0x2a, 0x32, 0x40)
            } else {
                ctx.global_style()
                    .visuals
                    .widgets
                    .noninteractive
                    .bg_stroke
                    .color
            },
        ))
        .corner_radius(18)
        .inner_margin(egui::Margin::same(8));
    let response = egui::Modal::new(id.with("modal"))
        .backdrop_color(Color32::from_black_alpha((115. * grow) as u8))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_opacity(grow);
            ui.set_width(384.);
            ui.horizontal(|ui| {
                let (swatch, _) =
                    ui.allocate_exact_size(egui::vec2(52., 52.), egui::Sense::hover());
                ui.painter().rect_filled(swatch, 10., header.swatch);
                ui.vertical(|ui| {
                    ui.set_width(250.);
                    ui.label(RichText::new(&header.title).size(19.).strong());
                    if !header.subtitle.is_empty() {
                        ui.label(RichText::new(&header.subtitle).size(13.).weak());
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_sized([40., 40.], egui::Button::new(RichText::new("✕").size(16.)))
                        .on_hover_text("Close")
                        .clicked()
                    {
                        closing = true;
                    }
                });
            });
            ui.separator();
            for (index, item) in items.iter().enumerate() {
                if item.divider && index > 0 {
                    ui.separator();
                }
                let text = RichText::new(&item.label).size(15.);
                let text = if item.danger {
                    text.color(DANGER)
                } else {
                    text
                };
                let row = ui.add_enabled(
                    item.enabled,
                    egui::Button::new(text)
                        .right_text(RichText::new(&item.hint).size(13.).weak())
                        .frame_when_inactive(false)
                        .min_size(egui::vec2(ui.available_width(), 40.)),
                );
                let row = if item.enabled || item.disabled_reason.is_empty() {
                    row
                } else {
                    row.on_disabled_hover_text(item.disabled_reason)
                };
                #[cfg(test)]
                ui.ctx()
                    .data_mut(|d| d.insert_temp(Id::unique(("menu-sheet-item", index)), row.rect));
                if row.clicked() {
                    picked = Some(index);
                }
            }
        });
    #[cfg(test)]
    ctx.data_mut(|d| d.insert_temp(Id::unique("menu-sheet-panel"), response.response.rect));
    if picked.is_some() || closing || response.should_close() {
        close(ctx);
    }
    picked
}

/// A ☰ whose items are collected while a page draws. Each `item` call
/// returns true on the frame after the user picked it, so existing code can
/// keep its `if more.item(..) { .. }` shape. Call `finish` once at the end.
pub struct More {
    id: Id,
    items: Vec<Item>,
    picked: Option<String>,
}

fn picked_id(id: Id) -> Id {
    Id::unique(("menu-sheet-picked", id))
}

impl More {
    pub fn new(ctx: &egui::Context, id: Id) -> Self {
        let picked = ctx.data_mut(|d| {
            let value = d.get_temp::<String>(picked_id(id));
            d.remove::<String>(picked_id(id));
            value
        });
        Self {
            id,
            items: Vec::new(),
            picked,
        }
    }
    pub fn item(&mut self, item: Item) -> bool {
        let hit = item.enabled && self.picked.as_deref() == Some(item.label.as_str());
        self.items.push(item);
        hit
    }
    pub fn finish(self, ctx: &egui::Context, header: &Header) {
        if let Some(index) = show(ctx, self.id, header, &self.items) {
            let label = self.items[index].label.clone();
            ctx.data_mut(|d| d.insert_temp(picked_id(self.id), label));
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, run: impl FnMut(&mut egui::Ui)) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280., 800.),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, run);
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

    fn items() -> Vec<Item> {
        vec![
            Item::new("Play now"),
            Item::new("Play next"),
            Item::new("Add to queue"),
            Item::new("Remove from library").divider().danger(),
        ]
    }

    #[test]
    fn picking_an_item_returns_it_and_closes() {
        let ctx = egui::Context::default();
        let id = Id::unique("song-menu");
        let header = Header {
            title: "Levels".into(),
            subtitle: "Avicii".into(),
            swatch: Color32::RED,
        };
        open(&ctx, id);
        let mut picked = None;
        for _ in 0..8 {
            frame(&ctx, vec![], |ui| {
                show(ui.ctx(), id, &header, &items());
            });
        }
        let row = ctx
            .data(|d| d.get_temp::<egui::Rect>(Id::unique(("menu-sheet-item", 2usize))))
            .expect("menu rows are drawn");
        frame(&ctx, click(row.center()), |ui| {
            picked = show(ui.ctx(), id, &header, &items()).or(picked);
        });
        assert_eq!(picked, Some(2));
        assert!(!is_open(&ctx, id));
    }

    #[test]
    fn clicking_outside_closes_without_picking() {
        let ctx = egui::Context::default();
        let id = Id::unique("playlist-menu");
        let header = Header {
            title: "Friday Night".into(),
            subtitle: String::new(),
            swatch: Color32::BLUE,
        };
        open(&ctx, id);
        for _ in 0..8 {
            frame(&ctx, vec![], |ui| {
                show(ui.ctx(), id, &header, &items());
            });
        }
        let panel = ctx
            .data(|d| d.get_temp::<egui::Rect>(Id::unique("menu-sheet-panel")))
            .unwrap();
        assert!(panel.width() >= 380.);
        let mut picked = None;
        frame(&ctx, click(egui::pos2(10., 10.)), |ui| {
            picked = show(ui.ctx(), id, &header, &items());
        });
        assert_eq!(picked, None);
        assert!(!is_open(&ctx, id));
    }

    #[test]
    fn the_button_opens_its_own_menu_only() {
        let ctx = egui::Context::default();
        let a = Id::unique("a");
        let b = Id::unique("b");
        let mut rect = egui::Rect::NOTHING;
        frame(&ctx, vec![], |ui| {
            rect = button(ui, a, "Options for A", 36.).rect;
        });
        frame(&ctx, click(rect.center()), |ui| {
            button(ui, a, "Options for A", 36.);
        });
        assert!(is_open(&ctx, a));
        assert!(!is_open(&ctx, b));
    }

    #[test]
    fn collected_menu_reports_the_pick_on_the_next_frame() {
        let ctx = egui::Context::default();
        let id = Id::unique("more-test");
        ctx.data_mut(|d| d.insert_temp(picked_id(id), "Uninstall".to_string()));
        let mut more = More::new(&ctx, id);
        assert!(!more.item(Item::new("Check for updates")));
        assert!(more.item(Item::new("Uninstall").danger()));
        let mut again = More::new(&ctx, id);
        assert!(!again.item(Item::new("Uninstall")), "a pick fires once");
        ctx.data_mut(|d| d.insert_temp(picked_id(id), "Open".to_string()));
        let mut disabled = More::new(&ctx, id);
        assert!(!disabled.item(Item::new("Open").enabled(false, "not ready")));
    }
}
