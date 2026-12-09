use eframe::egui::{self, Color32 as C};
use std::{fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Classic,
    ModernLight,
    ModernDark,
    MaterialDark,
    MaterialLight,
}
impl Theme {
    pub const ALL: [Self; 5] = [
        Self::Classic,
        Self::ModernLight,
        Self::ModernDark,
        Self::MaterialDark,
        Self::MaterialLight,
    ];
    pub fn material(self) -> bool {
        matches!(self, Self::MaterialDark | Self::MaterialLight)
    }
    pub fn light(self) -> bool {
        matches!(self, Self::ModernLight | Self::MaterialLight)
    }
    pub fn primary_container(self) -> C {
        if self == Self::MaterialLight {
            C::from_rgb(255, 224, 157)
        } else {
            C::from_rgb(87, 66, 0)
        }
    }
    pub fn on_primary(self) -> C {
        if self.light() {
            C::WHITE
        } else {
            C::from_rgb(63, 46, 0)
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::ModernLight => "modern-light",
            Self::ModernDark => "modern-dark",
            Self::MaterialDark => "material-3-dark",
            Self::MaterialLight => "material-3-light",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic (Winamp)",
            Self::ModernLight => "Modern Light",
            Self::ModernDark => "Modern Dark",
            Self::MaterialDark => "Material 3 Dark",
            Self::MaterialLight => "Material 3 Light",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id() == value.trim())
    }
}

pub struct Palette {
    pub background: C,
    pub surface: C,
    pub elevated: C,
    pub border: C,
    pub text: C,
    pub accent: C,
    pub signal: C,
    pub muted: C,
}
impl Theme {
    pub fn palette(self) -> Palette {
        match self {
            Self::MaterialDark => Palette {
                background: C::from_rgb(22, 20, 15),
                surface: C::from_rgb(34, 31, 25),
                elevated: C::from_rgb(49, 46, 39),
                border: C::from_rgb(79, 70, 57),
                text: C::from_rgb(233, 225, 212),
                accent: C::from_rgb(233, 194, 108),
                signal: C::from_rgb(173, 208, 164),
                muted: C::from_rgb(206, 197, 180),
            },
            Self::MaterialLight => Palette {
                background: C::from_rgb(255, 248, 239),
                surface: C::from_rgb(249, 242, 230),
                elevated: C::from_rgb(237, 230, 219),
                border: C::from_rgb(130, 118, 100),
                text: C::from_rgb(32, 27, 19),
                accent: C::from_rgb(114, 85, 0),
                signal: C::from_rgb(54, 100, 51),
                muted: C::from_rgb(79, 70, 57),
            },
            // Winamp-inspired classic skin: metallic grey panels, light bevel
            // edges and bright green LCD readouts.
            Self::Classic => Palette {
                background: C::from_rgb(28, 28, 38),
                surface: C::from_rgb(46, 46, 60),
                elevated: C::from_rgb(74, 74, 94),
                border: C::from_rgb(122, 122, 150),
                text: C::from_rgb(232, 234, 237),
                accent: C::from_rgb(245, 183, 0),
                signal: C::from_rgb(60, 255, 60),
                muted: C::from_rgb(200, 200, 220),
            },
            Self::ModernLight => Palette {
                background: C::from_rgb(241, 243, 247),
                surface: C::WHITE,
                elevated: C::from_rgb(230, 234, 240),
                border: C::from_rgb(171, 180, 193),
                text: C::from_rgb(25, 33, 46),
                accent: C::from_rgb(132, 85, 0),
                signal: C::from_rgb(29, 109, 48),
                muted: C::from_rgb(84, 96, 111),
            },
            Self::ModernDark => Palette {
                background: C::from_rgb(6, 13, 18),
                surface: C::from_rgb(14, 23, 29),
                elevated: C::from_rgb(30, 38, 44),
                border: C::from_rgb(60, 75, 84),
                text: C::from_rgb(245, 247, 249),
                accent: C::from_rgb(255, 211, 0),
                signal: C::from_rgb(63, 224, 101),
                muted: C::from_rgb(170, 185, 198),
            },
        }
    }
}

pub fn settings_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("AMP_VERSE_CONFIG_DIR").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(path).join("theme.txt"));
    }
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("AMPVerse/theme.txt"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
            .map(|p| p.join("amp-verse/theme.txt"))
    }
}
pub fn load() -> Theme {
    std::env::var("AMP_THEME")
        .ok()
        .and_then(|v| Theme::parse(&v))
        .or_else(|| {
            settings_path()
                .and_then(|p| fs::read_to_string(p).ok())
                .and_then(|v| Theme::parse(&v))
        })
        .unwrap_or_default()
}
pub fn save(path: &std::path::Path, theme: Theme) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("Theme settings folder unavailable"))?;
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(".theme-{}.tmp", std::process::id()));
    let result = (|| {
        fs::write(&temp, theme.id())?;
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
pub fn current(ctx: &egui::Context) -> Theme {
    ctx.data_mut(|d| d.get_temp::<Theme>(egui::Id::unique("amp-theme")))
        .unwrap_or_default()
}
pub fn apply(ctx: &egui::Context, theme: Theme) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("amp-theme"), theme));
    let p = theme.palette();
    let light = theme.light();
    ctx.set_theme(if light {
        egui::ThemePreference::Light
    } else {
        egui::ThemePreference::Dark
    });
    let mut style = (*ctx.global_style()).clone();
    style.text_styles = egui::Style::default().text_styles;
    style.visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    style.visuals.panel_fill = p.background;
    style.visuals.window_fill = p.surface;
    style.visuals.selection.bg_fill = if theme.material() {
        theme.primary_container()
    } else if light {
        C::from_rgb(255, 226, 143)
    } else {
        C::from_rgb(103, 72, 9)
    };
    style.visuals.selection.stroke = egui::Stroke::new(1., p.accent);
    style.visuals.override_text_color = Some(p.text);
    style.visuals.weak_text_color = Some(p.muted);
    style.visuals.widgets.inactive.bg_fill = p.elevated;
    style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1., p.border);
    style.visuals.widgets.hovered.bg_fill = if light {
        C::from_rgb(255, 235, 186)
    } else {
        p.elevated
    };
    style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1., p.accent);
    style.visuals.hyperlink_color = p.accent;
    let radius = if theme.material() {
        20
    } else if theme == Theme::Classic {
        2
    } else {
        8
    };
    style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(radius);
    style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(radius);
    style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(radius);
    style.visuals.widgets.active.bg_fill = style.visuals.selection.bg_fill;
    style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1., p.accent);
    style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1., p.text);
    style.spacing.button_padding = egui::vec2(10., 6.);
    style.spacing.item_spacing = egui::vec2(6., 5.);
    if theme.material() {
        style.visuals.extreme_bg_color = p.background;
        style.visuals.text_edit_bg_color = Some(p.elevated);
        style.visuals.faint_bg_color = p.surface;
        style.visuals.window_corner_radius = egui::CornerRadius::same(24);
        style.visuals.menu_corner_radius = egui::CornerRadius::same(16);
        style.visuals.window_stroke = egui::Stroke::new(1., p.border);
        style.visuals.widgets.noninteractive.bg_fill = p.surface;
        style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1., p.border);
        style.visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(12);
        style.visuals.widgets.inactive.weak_bg_fill = p.elevated;
        style.visuals.widgets.hovered.weak_bg_fill = theme.primary_container();
        style.visuals.widgets.hovered.bg_fill = theme.primary_container();
        style.visuals.widgets.active.weak_bg_fill = theme.primary_container();
        style.visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        style.visuals.slider_trailing_fill = true;
        style.spacing.button_padding = egui::vec2(10., 6.);
        style.spacing.item_spacing = egui::vec2(6., 5.);
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(16.));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(24.));
    }
    if theme == Theme::ModernDark {
        // Let egui use the black selection stroke for text on the gold fill.
        // A global white override also recolors selected labels and loses contrast.
        style.visuals.override_text_color = None;
        style.visuals.widgets.noninteractive.fg_stroke.color = p.text;
        style.visuals.widgets.inactive.fg_stroke.color = p.text;
        style.visuals.widgets.hovered.fg_stroke.color = p.text;
        // egui also uses the active foreground for ordinary strong labels.
        style.visuals.widgets.active.bg_fill = p.elevated;
        style.visuals.widgets.active.fg_stroke.color = p.text;
        let display_family = if ctx
            .data(|data| data.get_temp::<bool>(egui::Id::unique("amp-brand-fonts")))
            .unwrap_or(false)
        {
            egui::FontFamily::Name("AMP Display".into())
        } else {
            egui::FontFamily::Proportional
        };
        style.visuals.extreme_bg_color = p.background;
        style.visuals.faint_bg_color = p.surface;
        style.visuals.text_edit_bg_color = Some(p.background);
        style.visuals.window_corner_radius = egui::CornerRadius::same(14);
        style.visuals.menu_corner_radius = egui::CornerRadius::same(12);
        style.visuals.widgets.noninteractive.bg_fill = p.surface;
        style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1., p.border);
        style.visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(12);
        style.visuals.widgets.inactive.weak_bg_fill = p.elevated;
        style.visuals.slider_trailing_fill = true;
        style.visuals.selection.bg_fill = p.accent;
        style.visuals.selection.stroke = egui::Stroke::new(1., p.background);
        style.spacing.button_padding = egui::vec2(14., 9.);
        style.spacing.item_spacing = egui::vec2(9., 8.);
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::new(27., display_family.clone()),
        );
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(16.));
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::new(17., display_family),
        );
    }
    ctx.set_global_style(style);
    for id in [
        egui::ViewportId::ROOT,
        egui::ViewportId::from_hash_of("amp-library"),
        egui::ViewportId::from_hash_of("amp-dj"),
        egui::ViewportId::from_hash_of("amp-addons"),
        egui::ViewportId::from_hash_of("amp-cast"),
    ] {
        ctx.request_repaint_of(id);
    }
}
/// How the DJ mixer draws its EQ, stem, filter and volume controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlStyle {
    #[default]
    Faders,
    Knobs,
}
impl ControlStyle {
    fn id(self) -> &'static str {
        match self {
            Self::Faders => "faders",
            Self::Knobs => "knobs",
        }
    }
}
fn control_style_path() -> Option<PathBuf> {
    settings_path().map(|p| p.with_file_name("dj-controls.txt"))
}
pub fn control_style(ctx: &egui::Context) -> ControlStyle {
    let key = egui::Id::unique("amp-control-style");
    if let Some(style) = ctx.data(|d| d.get_temp::<ControlStyle>(key)) {
        return style;
    }
    let style = if cfg!(test) {
        ControlStyle::Faders
    } else {
        control_style_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .map_or(ControlStyle::Faders, |v| {
                if v.trim() == "knobs" {
                    ControlStyle::Knobs
                } else {
                    ControlStyle::Faders
                }
            })
    };
    ctx.data_mut(|d| d.insert_temp(key, style));
    style
}
pub fn set_control_style(ctx: &egui::Context, style: ControlStyle) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("amp-control-style"), style));
    if !cfg!(test)
        && let Some(path) = control_style_path()
    {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, style.id());
    }
}
fn control_style_selector(ui: &mut egui::Ui) {
    let current = control_style(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.label("DJ mixer controls:");
        for (style, label) in [
            (ControlStyle::Faders, "Faders"),
            (ControlStyle::Knobs, "Knobs"),
        ] {
            if ui
                .selectable_label(current == style, label)
                .on_hover_text("Draw EQ, stem, filter and volume controls as faders or knobs")
                .clicked()
            {
                set_control_style(ui.ctx(), style);
            }
        }
    });
}
pub fn selector(ui: &mut egui::Ui) {
    let previous = current(ui.ctx());
    let mut selected = previous;
    for theme in Theme::ALL {
        let response = ui.selectable_label(selected == theme, theme.label());
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(
                egui::Id::unique(("theme-choice", theme.id())),
                (response.rect, ui.clip_rect(), ui.layer_id()),
            )
        });
        if response.clicked() {
            selected = theme;
        }
    }
    if selected != previous {
        apply(ui.ctx(), selected);
        let result = if cfg!(test) {
            Ok(())
        } else {
            settings_path()
                .ok_or_else(|| io::Error::other("Settings folder unavailable"))
                .and_then(|p| save(&p, selected))
        };
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("theme-save-error"),
                result.err().map(|e| e.to_string()).unwrap_or_default(),
            )
        });
    }
    if let Some(error) = ui
        .ctx()
        .data_mut(|d| d.get_temp::<String>(egui::Id::unique("theme-save-error")))
        && !error.is_empty()
    {
        ui.label(format!("Theme active; could not save: {error}"));
    }
    control_style_selector(ui);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_headings_and_selected_controls_keep_readable_contrast() {
        fn luminance(color: C) -> f32 {
            let linear = |v: u8| {
                let v = f32::from(v) / 255.;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
        }
        let contrast = |a: C, b: C| {
            let a = luminance(a);
            let b = luminance(b);
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        let ctx = egui::Context::default();
        apply(&ctx, Theme::ModernDark);
        let style = ctx.global_style();
        let visuals = &style.visuals;
        assert!(
            contrast(
                visuals.strong_text_color(),
                Theme::ModernDark.palette().surface
            ) >= 7.,
            "Normal strong card text must remain readable"
        );
        assert!(
            contrast(
                visuals.widgets.active.text_color(),
                visuals.widgets.active.bg_fill
            ) >= 7.,
            "Pressed controls need readable labels"
        );
        assert!(
            contrast(visuals.selection.stroke.color, visuals.selection.bg_fill) >= 7.,
            "Selected gold controls need dark text"
        );
    }
    #[test]
    fn preferences_replace_and_round_trip_all_themes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings/theme.txt");
        for theme in Theme::ALL {
            save(&path, theme).unwrap();
            assert_eq!(
                Theme::parse(&fs::read_to_string(&path).unwrap()),
                Some(theme)
            );
        }
        assert_eq!(Theme::parse("unknown"), None);
        assert_eq!(Theme::parse(" modern-light\n"), Some(Theme::ModernLight));
    }
}
