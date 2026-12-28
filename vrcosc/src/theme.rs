//! Colours, fonts and widget style. The ground colours come from Unity's default skybox, the sky
//! over every empty VRChat world; each data source has one colour everywhere it appears.

use crate::template::Source;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, TextStyle, Vec2,
};
use std::sync::Arc;

pub const GROUND: Color32 = Color32::from_rgb(0x24, 0x22, 0x20);
/// Recessed areas: the timeline track and text boxes.
pub const WELL: Color32 = Color32::from_rgb(0x19, 0x18, 0x17);
pub const RAISED: Color32 = Color32::from_rgb(0x38, 0x35, 0x31);
pub const RAISED_HOVER: Color32 = Color32::from_rgb(0x47, 0x43, 0x3E);
pub const LINE: Color32 = Color32::from_rgb(0x3E, 0x3A, 0x36);
pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xE7, 0xE0);
pub const MUTED: Color32 = Color32::from_rgb(0xAD, 0xA5, 0x9B);
pub const SKY: Color32 = Color32::from_rgb(0x8F, 0xBC, 0xE6);
pub const WARN: Color32 = Color32::from_rgb(0xF0, 0xA8, 0x58);
pub const OK: Color32 = Color32::from_rgb(0x8F, 0xCB, 0x8B);
/// VRChat's own bubble.
pub const BUBBLE: Color32 = Color32::from_rgb(0x1B, 0x1C, 0x1F);

pub const RADIUS: u8 = 5;

pub fn source(s: Source) -> Color32 {
    match s {
        Source::Time => Color32::from_rgb(0xE6, 0xC7, 0x7C),
        Source::Weather => SKY,
        Source::Music => OK,
        Source::Heart => Color32::from_rgb(0xF2, 0x8F, 0x86),
        Source::Trackers => Color32::from_rgb(0xD0, 0xA8, 0xDC),
        Source::Headset => Color32::from_rgb(0xA9, 0xB0, 0xF0),
        Source::Computer => Color32::from_rgb(0x7F, 0xCB, 0xC4),
        Source::Custom(_) => Color32::from_rgb(0xEC, 0x9F, 0xC6),
    }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let regular = FontData::from_static(include_bytes!("../fonts/NotoSans-Regular.ttf"));
    let medium = FontData::from_static(include_bytes!("../fonts/NotoSans-Medium.ttf"));
    fonts.font_data.insert("noto".into(), Arc::new(regular));
    fonts.font_data.insert("noto-medium".into(), Arc::new(medium));
    // Empty characters that hold the place of blocks in messages, see `blocks`.
    let blocks = FontData::from_static(include_bytes!("../fonts/blocks.ttf"));
    fonts.font_data.insert("blocks".into(), Arc::new(blocks));
    fonts.families.insert(FontFamily::Name("blocks".into()), vec!["blocks".into()]);
    // egui's own fonts stay behind these for symbols and emoji.
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with = |name: &str| std::iter::once(name.to_owned()).chain(fallback.iter().cloned()).collect::<Vec<_>>();
    fonts.families.insert(FontFamily::Name("medium".into()), with("noto-medium"));
    fonts.families.insert(FontFamily::Proportional, with("noto"));
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Heading, self::medium(16.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 4.0);
        style.spacing.interact_size = Vec2::new(40.0, 26.0);
        style.spacing.menu_margin = Margin::same(14);

        let v = &mut style.visuals;
        v.panel_fill = GROUND;
        v.window_fill = GROUND;
        v.window_stroke = Stroke::new(1.0, RAISED_HOVER);
        v.extreme_bg_color = WELL;
        v.faint_bg_color = RAISED;
        v.weak_text_color = Some(MUTED);
        v.warn_fg_color = WARN;
        v.hyperlink_color = SKY;
        v.selection.bg_fill = Color32::from_rgb(0x3B, 0x5F, 0x80);
        v.selection.stroke = Stroke::new(1.0, SKY);
        v.text_cursor.stroke = Stroke::new(2.0, SKY);

        let w = &mut v.widgets;
        for (state, fill, stroke, text) in [
            (&mut w.noninteractive, GROUND, LINE, TEXT),
            (&mut w.inactive, RAISED, Color32::TRANSPARENT, TEXT),
            (&mut w.hovered, RAISED_HOVER, Color32::TRANSPARENT, Color32::WHITE),
            (&mut w.active, LINE, SKY, Color32::WHITE),
            (&mut w.open, RAISED_HOVER, Color32::TRANSPARENT, Color32::WHITE),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, stroke);
            state.fg_stroke = Stroke::new(1.0, text);
            state.corner_radius = CornerRadius::same(RADIUS);
            state.expansion = 0.0;
        }
    });
}

/// A switch with a label after it. Clicking either one flips it.
pub struct Switch<'a> {
    on: &'a mut bool,
    label: egui::WidgetText,
    /// What screen readers say, when there's no label to read.
    name: String,
}

impl<'a> Switch<'a> {
    pub fn new(on: &'a mut bool, label: impl Into<egui::WidgetText>) -> Self {
        let label = label.into();
        Self { on, name: label.text().to_owned(), label }
    }

    /// Without a visible label, for when it's right next to what it's about.
    pub fn bare(on: &'a mut bool, name: &str) -> Self {
        Self { on, label: "".into(), name: name.to_owned() }
    }
}

impl egui::Widget for Switch<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        const TRACK: Vec2 = Vec2::new(32.0, 18.0);
        const GAP: f32 = 10.0;
        let room = (ui.available_width() - TRACK.x - GAP).max(20.0);
        let label = (!self.label.is_empty()).then(|| self.label.into_galley(ui, None, room, TextStyle::Body));
        let text = label.as_ref().map_or(Vec2::ZERO, |l| l.size() + Vec2::new(GAP, 0.0));
        let size = Vec2::new(TRACK.x + text.x, TRACK.y.max(text.y).max(ui.spacing().interact_size.y));
        let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
        if response.clicked() {
            *self.on = !*self.on;
            response.mark_changed();
        }
        let on = *self.on;
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), on, &self.name));

        let slide = ui.ctx().animate_bool_responsive(response.id, on);
        let hovered = response.hovered();
        let off = if hovered { mix(RAISED_HOVER, MUTED, 0.3) } else { RAISED_HOVER };
        let track = egui::Align2::LEFT_CENTER.anchor_size(rect.left_center(), TRACK);
        let radius = TRACK.y / 2.0;
        let painter = ui.painter();
        painter.rect_filled(track, radius, mix(off, if hovered { mix(SKY, Color32::WHITE, 0.2) } else { SKY }, slide));
        let x = egui::lerp(track.min.x + radius..=track.max.x - radius, slide);
        painter.circle_filled(egui::pos2(x, track.center().y), radius - 3.0, mix(TEXT, WELL, slide));
        if response.has_focus() {
            painter.rect_stroke(track.expand(2.0), radius + 2.0, Stroke::new(1.5, TEXT), egui::StrokeKind::Outside);
        }
        if let Some(label) = label {
            let at = egui::pos2(track.max.x + GAP, rect.center().y - label.size().y / 2.0);
            painter.galley(at, label, TEXT);
        }
        response
    }
}

/// A flat, full-width menu line. Closes the menu when clicked.
pub fn menu_item(ui: &mut egui::Ui, enabled: bool, label: &str, shortcut: &str) -> bool {
    let button = egui::Button::new(label).shortcut_text(shortcut).frame_when_inactive(false);
    let clicked = ui.add_enabled(enabled, button).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// Wrapped text for menus, whose own layout would stretch every line to the full width.
pub fn paragraph(ui: &mut egui::Ui, text: egui::RichText) {
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| ui.add(egui::Label::new(text).wrap()));
}

/// A field for a number of seconds, without needless zeros.
pub fn seconds(value: &mut f64) -> egui::DragValue<'_> {
    let short = |n: f64, _| ((n * 100.0).round() / 100.0).to_string();
    egui::DragValue::new(value).max_decimals(2).custom_formatter(short).suffix(" seconds")
}

/// Popup settings shared by all menus: they hold fields, so only clicks outside close them.
pub fn menu(popup: egui::Popup<'_>) -> egui::Popup<'_> {
    popup
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .style(egui::style::StyleModifier::default())
        .width(270.0)
}
