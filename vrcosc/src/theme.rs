//! Colours, fonts and widget style, in a light and a dark theme. Pink fills are for live info alone, and the main button.

use eframe::egui::{
    self, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Shadow, Stroke, TextStyle,
    Theme, ThemePreference, Vec2, Visuals,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub struct Palette {
    pub ground: Color32,
    /// Popups, cards and the bubble.
    pub surface: Color32,
    /// Recessed: behind the bubble, the timeline and text fields.
    pub well: Color32,
    pub control: Color32,
    /// Controls on `well`.
    pub raised: Color32,
    pub line: Color32,
    pub edge: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    /// Links and the text cursor.
    pub accent_line: Color32,
    /// Behind live info.
    pub accent_tint: Color32,
    /// Around what's picked, and where things are: the playhead, progress and drop marks.
    pub picked: Color32,
    pub problem: Color32,
    pub hover: Color32,
    pub control_hover: Color32,
    pub press: Color32,
    pub accent_hover: Color32,
    pub accent_press: Color32,
    pub shadow: Color32,
}

const LIGHT: Palette = Palette {
    ground: Color32::from_rgb(0xFB, 0xEF, 0xF3),
    surface: Color32::from_rgb(0xFF, 0xFC, 0xFD),
    well: Color32::from_rgb(0xF9, 0xE0, 0xE8),
    control: Color32::from_rgb(0xF2, 0xDA, 0xE2),
    raised: Color32::from_rgb(0xFF, 0xFC, 0xFD),
    line: Color32::from_rgb(0xF0, 0xD9, 0xE1),
    edge: Color32::from_rgb(0xDF, 0xBB, 0xC7),
    ink: Color32::from_rgb(0x3B, 0x2D, 0x33),
    muted: Color32::from_rgb(0x70, 0x5A, 0x62),
    accent: Color32::from_rgb(0xFF, 0x5C, 0x8D),
    on_accent: Color32::from_rgb(0x3A, 0x15, 0x22),
    accent_line: Color32::from_rgb(0xB0, 0x2E, 0x5C),
    accent_tint: Color32::from_rgb(0xFF, 0xC4, 0xD5),
    picked: Color32::from_rgb(0xE5, 0x48, 0x7B),
    problem: Color32::from_rgb(0x7A, 0x52, 0x00),
    hover: Color32::from_rgb(0xF8, 0xE9, 0xEE),
    control_hover: Color32::from_rgb(0xEB, 0xCD, 0xD8),
    press: Color32::from_rgb(0xE5, 0xC6, 0xD1),
    accent_hover: Color32::from_rgb(0xFF, 0x7D, 0xA4),
    accent_press: Color32::from_rgb(0xF0, 0x48, 0x7B),
    shadow: Color32::from_black_alpha(36),
};

const DARK: Palette = Palette {
    ground: Color32::from_rgb(0x2A, 0x20, 0x24),
    surface: Color32::from_rgb(0x35, 0x2A, 0x2E),
    well: Color32::from_rgb(0x22, 0x1A, 0x1D),
    control: Color32::from_rgb(0x46, 0x37, 0x3D),
    raised: Color32::from_rgb(0x5A, 0x48, 0x51),
    line: Color32::from_rgb(0x43, 0x35, 0x3B),
    edge: Color32::from_rgb(0x66, 0x51, 0x5A),
    ink: Color32::from_rgb(0xEB, 0xE1, 0xE4),
    muted: Color32::from_rgb(0xBF, 0xAA, 0xB2),
    accent: Color32::from_rgb(0xFF, 0x5C, 0x8D),
    on_accent: Color32::from_rgb(0x3A, 0x15, 0x22),
    accent_line: Color32::from_rgb(0xF7, 0x9A, 0xB5),
    accent_tint: Color32::from_rgb(0x6A, 0x3A, 0x4E),
    picked: Color32::from_rgb(0xE8, 0x62, 0x8C),
    problem: Color32::from_rgb(0xEB, 0xC0, 0x63),
    hover: Color32::from_rgb(0x3E, 0x31, 0x36),
    control_hover: Color32::from_rgb(0x52, 0x41, 0x4A),
    press: Color32::from_rgb(0x5E, 0x4A, 0x54),
    accent_hover: Color32::from_rgb(0xFF, 0x7D, 0xA4),
    accent_press: Color32::from_rgb(0xF0, 0x48, 0x7B),
    shadow: Color32::from_black_alpha(102),
};

pub const RADIUS: u8 = 6;
/// For the message bubble alone.
pub const RADIUS_BUBBLE: u8 = 12;
pub const CONTROL: f32 = 32.0;
/// Focus, the bubble and what's picked.
pub const OUTLINE: f32 = 2.0;
/// Seconds: buttons and switches, then the bubble.
pub const FEEDBACK: f32 = 0.12;
pub const CHANGE: f32 = 0.2;

/// The colours of the current theme.
pub fn palette(ctx: &Context) -> &'static Palette {
    of(ctx.theme())
}

fn of(theme: Theme) -> &'static Palette {
    match theme {
        Theme::Light => &LIGHT,
        Theme::Dark => &DARK,
    }
}

/// The colours inside the solid bubble: those of the other theme.
pub fn inside_solid(ctx: &Context) -> &'static Palette {
    match ctx.theme() {
        Theme::Light => &DARK,
        Theme::Dark => &LIGHT,
    }
}

/// What the user picked. Not every desktop tells which theme it uses, so it can be set too.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub enum Look {
    #[default]
    System,
    Light,
    Dark,
}

impl Look {
    pub const ALL: [(Self, &str); 3] = [(Self::System, "System"), (Self::Light, "Light"), (Self::Dark, "Dark")];

    pub fn apply(self, ctx: &Context) {
        let theme = match self {
            Self::System => ThemePreference::System,
            Self::Light => ThemePreference::Light,
            Self::Dark => ThemePreference::Dark,
        };
        if ctx.options(|o| o.theme_preference) != theme {
            ctx.set_theme(theme);
        }
    }
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// For what people write, and what it shows.
pub fn message(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("message".into()))
}

/// A font with one blank character that's as wide as the font is large. It keeps room for live info in a message.
pub fn blank(width: f32) -> FontId {
    FontId::new(width, FontFamily::Name("blank".into()))
}

/// The one character in [`blank`].
pub const BLANK: char = '\u{E000}';

/// Buttons on `well` stand out from it.
pub fn on_well(ui: &mut egui::Ui) {
    let p = palette(ui.ctx());
    let w = &mut ui.visuals_mut().widgets;
    for (w, fill) in [(&mut w.inactive, p.raised), (&mut w.hovered, p.control)] {
        (w.bg_fill, w.weak_bg_fill) = (fill, fill);
    }
}

pub fn popup_frame(ctx: &Context, padding: i8) -> Frame {
    let p = palette(ctx);
    Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(RADIUS)
        .shadow(shadow(p))
        .inner_margin(Margin::same(padding))
}

fn shadow(p: &Palette) -> Shadow {
    Shadow { offset: [0, 4], blur: 16, spread: 0, color: p.shadow }
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let own: [(&str, &'static [u8]); 4] = [
        ("commissioner", include_bytes!("../fonts/Commissioner-Regular.ttf")),
        ("commissioner-semibold", include_bytes!("../fonts/Commissioner-SemiBold.ttf")),
        ("noto", include_bytes!("../fonts/NotoSans-Regular.ttf")),
        ("blank", include_bytes!("../fonts/Piece.ttf")),
    ];
    for (name, data) in own {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
    }
    // Emoji come from the system, in colour. egui's own have no colours, and would be found first.
    let symbols = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).chain(["Hack".to_owned()]).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Proportional, symbols(&["commissioner", "noto"]));
    fonts.families.insert(FontFamily::Name("semibold".into()), symbols(&["commissioner-semibold", "noto"]));
    fonts.families.insert(FontFamily::Name("message".into()), symbols(&["noto"]));
    fonts.families.insert(FontFamily::Name("blank".into()), vec!["blank".into()]);
    fonts
}

pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, |style| {
            let p = of(theme);
            style.text_styles = [
                (TextStyle::Small, FontId::proportional(13.0)),
                (TextStyle::Body, FontId::proportional(15.0)),
                (TextStyle::Button, FontId::proportional(15.0)),
                (TextStyle::Heading, semibold(16.0)),
                (TextStyle::Monospace, FontId::monospace(13.0)),
            ]
            .into();
            style.animation_time = FEEDBACK;
            style.interaction.tooltip_delay = 0.5;
            style.interaction.selectable_labels = false;
            style.spacing.item_spacing = Vec2::splat(8.0);
            style.spacing.button_padding = Vec2::new(12.0, 6.0);
            style.spacing.interact_size = Vec2::new(CONTROL, CONTROL);
            style.spacing.menu_margin = Margin::symmetric(10, 6);
            style.spacing.tooltip_width = 260.0;
            style.spacing.scroll = egui::style::ScrollStyle::floating();
            style.spacing.scroll.floating_width = 6.0;
            style.spacing.scroll.bar_width = 10.0;

            let v: &mut Visuals = &mut style.visuals;
            v.panel_fill = p.ground;
            v.window_fill = p.surface;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.window_corner_radius = CornerRadius::same(RADIUS);
            v.menu_corner_radius = CornerRadius::same(RADIUS);
            v.popup_shadow = shadow(p);
            v.window_shadow = v.popup_shadow;
            v.extreme_bg_color = p.well;
            v.faint_bg_color = p.hover;
            v.weak_text_color = Some(p.muted);
            v.warn_fg_color = p.problem;
            v.hyperlink_color = p.accent_line;
            v.selection.bg_fill = p.accent_tint;
            v.selection.stroke = Stroke::new(OUTLINE, p.ink);
            v.text_cursor.stroke = Stroke::new(2.0, p.accent_line);
            v.disabled_alpha = 0.45;
            // Controls have a fill and no edge.
            for (w, fill, stroke) in [
                (&mut v.widgets.noninteractive, p.ground, Stroke::new(1.0, p.line)),
                (&mut v.widgets.inactive, p.control, Stroke::NONE),
                (&mut v.widgets.hovered, p.control_hover, Stroke::NONE),
                (&mut v.widgets.active, p.press, Stroke::NONE),
                (&mut v.widgets.open, p.press, Stroke::NONE),
            ] {
                (w.bg_fill, w.weak_bg_fill) = (fill, fill);
                w.bg_stroke = stroke;
                w.fg_stroke = Stroke::new(1.0, p.ink);
                w.corner_radius = CornerRadius::same(RADIUS);
                w.expansion = 0.0;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |c: Color32| {
            let part = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_is_readable_in_both_themes() {
        for p in [&LIGHT, &DARK] {
            for back in [p.ground, p.surface, p.well, p.control, p.raised, p.hover] {
                assert!(contrast(p.ink, back) >= 4.5);
            }
            for back in [p.ground, p.surface, p.well, p.control, p.hover] {
                assert!(contrast(p.muted, back) >= 4.5);
            }
            for back in [p.ground, p.surface, p.well] {
                assert!(contrast(p.accent_line, back) >= 4.5 && contrast(p.problem, back) >= 4.5);
            }
            assert!(contrast(p.on_accent, p.accent) >= 4.5 && contrast(p.ink, p.accent_tint) >= 4.5);
        }
    }
}
