//! The controls every screen is made of.

use crate::theme::{self, CONTROL, OUTLINE, RADIUS};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, DragValue, EventFilter, FontId, Frame, Id, Key, Label, Layout, Margin, Painter, Pos2,
    Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextStyle, Ui, UiBuilder, Vec2, Widget,
    WidgetInfo, text::LayoutJob,
};
use std::ops::RangeInclusive;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    Plus,
    Minus,
    Down,
    Right,
    Back,
    Undo,
    Dots,
    Hide,
    Warn,
    Check,
}

const ICON: f32 = 16.0;

impl Icon {
    pub fn paint(self, painter: &Painter, center: Pos2, color: Color32) {
        let at = |x: f32, y: f32| center + Vec2::new(x - 8.0, y - 8.0);
        let stroke = Stroke::new(1.6, color);
        let line = |points: &[(f32, f32)]| {
            painter.line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke);
        };
        let curve = |points: [(f32, f32); 4]| {
            let points = points.map(|(x, y)| at(x, y));
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, stroke));
        };
        match self {
            Self::Plus => {
                line(&[(8.0, 3.0), (8.0, 13.0)]);
                line(&[(3.0, 8.0), (13.0, 8.0)]);
            }
            Self::Minus => line(&[(3.0, 8.0), (13.0, 8.0)]),
            Self::Down => line(&[(4.0, 6.0), (8.0, 10.0), (12.0, 6.0)]),
            Self::Right => line(&[(6.0, 4.0), (10.0, 8.0), (6.0, 12.0)]),
            Self::Back => line(&[(10.0, 3.5), (5.5, 8.0), (10.0, 12.5)]),
            Self::Undo => {
                line(&[(6.0, 3.0), (2.5, 6.5), (6.0, 10.0)]);
                let arc = (0..=8).map(|i| {
                    let a = (f32::from(i as u8) / 8.0 - 0.5) * std::f32::consts::PI;
                    (9.5 + 3.5 * a.cos(), 10.0 + 3.5 * a.sin())
                });
                line(&std::iter::once((3.0, 6.5)).chain(arc).chain([(6.0, 13.5)]).collect::<Vec<_>>());
            }
            Self::Dots => {
                for x in [3.0, 8.0, 13.0] {
                    painter.circle_filled(at(x, 8.0), 1.4, color);
                }
            }
            Self::Hide => {
                curve([(1.5, 8.0), (1.5, 8.0), (3.9, 4.0), (8.0, 4.0)]);
                curve([(8.0, 4.0), (12.1, 4.0), (14.5, 8.0), (14.5, 8.0)]);
                curve([(14.5, 8.0), (14.5, 8.0), (12.1, 12.0), (8.0, 12.0)]);
                curve([(8.0, 12.0), (3.9, 12.0), (1.5, 8.0), (1.5, 8.0)]);
                line(&[(3.0, 13.5), (13.0, 2.5)]);
            }
            Self::Warn => {
                line(&[(8.0, 2.0), (14.5, 13.5), (1.5, 13.5), (8.0, 2.0), (8.6, 3.0)]);
                line(&[(8.0, 6.5), (8.0, 9.7)]);
                painter.circle_filled(at(8.0, 11.6), 0.9, color);
            }
            Self::Check => line(&[(3.0, 8.5), (6.2, 11.7), (13.0, 4.8)]),
        }
    }
}

/// Around whatever the keyboard is on. It's the only strong line there is.
pub fn focus_ring(ui: &Ui, rect: Rect, radius: u8) {
    let stroke = Stroke::new(OUTLINE, theme::palette(ui.ctx()).ink);
    ui.painter().rect_stroke(rect.expand(2.0), radius + 2, stroke, StrokeKind::Outside);
}

/// Text on one line, cut off with "…" where there's no more room.
pub fn one_line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<egui::Galley> {
    lines(ui, &text.split_whitespace().collect::<Vec<_>>().join(" "), font, color, width, 1)
}

pub fn lines(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32, rows: usize) -> Arc<egui::Galley> {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, width.max(8.0));
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = rows == 1;
    ui.painter().layout_job(job)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Normal,
    /// The one filled with the accent colour.
    Main,
    /// Without a fill until the pointer is on it.
    Quiet,
}

pub struct Button<'a> {
    label: &'a str,
    icon: Option<Icon>,
    end: Option<Icon>,
    kind: Kind,
    open: bool,
    corners: CornerRadius,
    size: Vec2,
    /// What screen readers say when there's no label.
    name: &'a str,
    id: Option<Id>,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        let corners = CornerRadius::same(RADIUS);
        Self { label, icon: None, end: None, kind: Kind::Normal, open: false, corners, size: Vec2::new(0.0, CONTROL), name: label, id: None }
    }

    pub fn main(label: &'a str) -> Self {
        Self { kind: Kind::Main, size: Vec2::new(0.0, 40.0), ..Self::new(label) }
    }

    /// Only an icon. Show its name on hover too.
    pub fn icon_only(icon: Icon, name: &'a str) -> Self {
        Self { icon: Some(icon), name, size: Vec2::splat(CONTROL), ..Self::new("") }
    }

    pub fn icon(self, icon: Icon) -> Self {
        Self { icon: Some(icon), ..self }
    }

    pub fn end(self, icon: Icon) -> Self {
        Self { end: Some(icon), ..self }
    }

    /// While what it opens is showing.
    pub fn open(self, open: bool) -> Self {
        Self { open, ..self }
    }

    pub fn quiet(self) -> Self {
        Self { kind: Kind::Quiet, ..self }
    }

    pub fn id(self, id: Id) -> Self {
        Self { id: Some(id), ..self }
    }

    fn corners(self, corners: CornerRadius) -> Self {
        Self { corners, ..self }
    }

    pub fn size(self, size: Vec2) -> Self {
        Self { size, ..self }
    }
}

impl Widget for Button<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = theme::palette(ui.ctx());
        let main = self.kind == Kind::Main;
        let (font, color) = if main { (theme::semibold(15.0), p.on_accent) } else { (FontId::proportional(15.0), p.ink) };
        let text = ui.painter().layout_no_wrap(self.label.to_owned(), font, color);
        let icons = [self.icon, self.end].into_iter().flatten().count() as f32;
        let gap = 6.0;
        let content = text.size().x + icons * ICON + if self.label.is_empty() { 0.0 } else { icons * gap };
        let padding = if main { 16.0 } else { 12.0 };
        let width = if self.label.is_empty() { self.size.x } else { (content + 2.0 * padding).max(self.size.x) };
        let size = Vec2::new(width, self.size.y);
        let (rect, resp) = match self.id {
            Some(id) => {
                let rect = ui.allocate_exact_size(size, Sense::hover()).0;
                (rect, ui.interact(rect, id, Sense::click()))
            }
            None => ui.allocate_exact_size(size, Sense::click()),
        };
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), self.name));

        let w = &ui.visuals().widgets;
        let (rest, hover, press) = match self.kind {
            Kind::Main => (p.accent, p.accent_hover, p.accent_press),
            Kind::Normal => (w.inactive.bg_fill, w.hovered.bg_fill, w.active.bg_fill),
            Kind::Quiet => (Color32::TRANSPARENT, w.hovered.bg_fill, w.active.bg_fill),
        };
        let fill = if self.open || resp.is_pointer_button_down_on() {
            press
        } else {
            let on = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && ui.is_enabled(), theme::FEEDBACK);
            rest.lerp_to_gamma(hover, on)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, self.corners, fill);
        let mut x = rect.center().x - content / 2.0;
        if let Some(icon) = self.icon {
            icon.paint(painter, Pos2::new(x + ICON / 2.0, rect.center().y), color);
            x += ICON + gap;
        }
        painter.galley(Pos2::new(x, rect.center().y - text.size().y / 2.0), text.clone(), color);
        if let Some(icon) = self.end {
            icon.paint(painter, Pos2::new(x + text.size().x + gap + ICON / 2.0, rect.center().y), color);
        }
        if resp.has_focus() {
            focus_ring(ui, rect, RADIUS);
        }
        resp
    }
}

pub fn button(ui: &mut Ui, label: &str) -> bool {
    ui.add(Button::new(label)).clicked()
}

/// Opens a website or another page. Never changes anything.
pub fn link(ui: &mut Ui, label: &str) -> Response {
    link_in(ui, label, FontId::proportional(15.0))
}

pub fn small_link(ui: &mut Ui, label: &str) -> Response {
    link_in(ui, label, FontId::proportional(13.0))
}

fn link_in(ui: &mut Ui, label: &str, font: FontId) -> Response {
    let p = theme::palette(ui.ctx());
    let text = ui.painter().layout_no_wrap(label.to_owned(), font, p.accent_line);
    let (rect, resp) = ui.allocate_exact_size(text.size(), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Link, ui.is_enabled(), label));
    let thick = if resp.hovered() { 2.0 } else { 1.0 };
    ui.painter().hline(rect.x_range(), rect.max.y - 1.0, Stroke::new(thick, p.accent_line));
    ui.painter().galley(rect.min, text, p.accent_line);
    if resp.has_focus() {
        focus_ring(ui, rect, 2);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn web_link(ui: &mut Ui, label: &str, url: &str) {
    if link(ui, label).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
}

/// A switch with a label after it. Clicking either one flips it.
pub struct Switch<'a> {
    on: &'a mut bool,
    label: &'a str,
    name: &'a str,
}

impl<'a> Switch<'a> {
    pub fn new(on: &'a mut bool, label: &'a str) -> Self {
        Self { on, label, name: label }
    }

    /// Without a visible label, for when it's right next to what it's about.
    pub fn bare(on: &'a mut bool, name: &'a str) -> Self {
        Self { on, label: "", name }
    }
}

impl Widget for Switch<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        const TRACK: Vec2 = Vec2::new(36.0, 20.0);
        const GAP: f32 = 10.0;
        let p = theme::palette(ui.ctx());
        let room = (ui.available_width() - TRACK.x - GAP).max(20.0);
        let label = (!self.label.is_empty())
            .then(|| ui.painter().layout(self.label.to_owned(), FontId::proportional(15.0), p.ink, room));
        let text = label.as_ref().map_or(Vec2::ZERO, |l| l.size() + Vec2::new(GAP, 0.0));
        let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(TRACK.x + text.x, CONTROL.max(text.y)), Sense::click());
        if resp.clicked() {
            *self.on = !*self.on;
            resp.mark_changed();
        }
        let on = *self.on;
        resp.widget_info(|| WidgetInfo::selected(Role::Switch, ui.is_enabled(), on, self.name));

        let slide = ui.ctx().animate_bool_with_time(resp.id, on, theme::FEEDBACK);
        let (off, lit) = if resp.hovered() { (p.edge.lerp_to_gamma(p.ink, 0.2), p.accent_hover) } else { (p.edge, p.accent) };
        let knob = if ui.visuals().dark_mode { p.ink } else { p.surface };
        let track = Align2::LEFT_CENTER.anchor_size(rect.left_center(), TRACK);
        ui.painter().rect_filled(track, TRACK.y / 2.0, off.lerp_to_gamma(lit, slide));
        let x = egui::lerp(track.min.x + 10.0..=track.max.x - 10.0, slide);
        ui.painter().circle_filled(Pos2::new(x, track.center().y), 7.0, knob.lerp_to_gamma(p.on_accent, slide));
        if resp.has_focus() {
            focus_ring(ui, track, 10);
        }
        if let Some(label) = label {
            ui.painter().galley(Pos2::new(track.max.x + GAP, rect.center().y - label.size().y / 2.0), label, p.ink);
        }
        resp
    }
}

/// One of a few options that are sentences.
pub fn radio(ui: &mut Ui, on: bool, label: &str) -> bool {
    let p = theme::palette(ui.ctx());
    let text = ui.painter().layout(label.to_owned(), FontId::proportional(15.0), p.ink, (ui.available_width() - 28.0).max(20.0));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0 + text.size().x, CONTROL.max(text.size().y + 10.0)), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), on, label));
    let center = Pos2::new(rect.min.x + 9.0, rect.center().y);
    let painter = ui.painter();
    if on {
        painter.circle_filled(center, 9.0, p.accent);
        painter.circle_filled(center, 4.0, p.on_accent);
    } else {
        painter.circle_filled(center, 9.0, if resp.hovered() { p.muted } else { p.edge });
        painter.circle_filled(center, 7.0, p.surface);
    }
    painter.galley(Pos2::new(rect.min.x + 28.0, rect.center().y - text.size().y / 2.0), text, p.ink);
    if resp.has_focus() {
        focus_ring(ui, Rect::from_center_size(center, Vec2::splat(18.0)), 9);
    }
    resp.clicked() && !on
}

/// One of a few options of one or two words, in a row. The third part of each is shown on hover. Returns a new pick.
pub fn segments<T: PartialEq + Copy>(ui: &mut Ui, current: T, options: &[(T, &str, &str)]) -> Option<T> {
    let p = theme::palette(ui.ctx());
    let text = |on: bool, label: &str| {
        let font = if on { theme::semibold(15.0) } else { FontId::proportional(15.0) };
        ui.painter().layout_no_wrap(label.to_owned(), font, p.ink)
    };
    // As wide as if each were picked, so nothing moves.
    let widths: Vec<_> = options.iter().map(|o| text(true, o.1).size().x + 22.0).collect();
    let texts: Vec<_> = options.iter().map(|o| text(o.0 == current, o.1)).collect();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(widths.iter().sum::<f32>() + 4.0, CONTROL), Sense::hover());
    ui.painter().rect_filled(rect, RADIUS, p.control);
    let (mut x, mut picked) = (rect.min.x + 2.0, None);
    for ((option, width), text) in options.iter().zip(widths).zip(texts) {
        let on = option.0 == current;
        let part = Rect::from_min_size(Pos2::new(x, rect.min.y + 2.0), Vec2::new(width, CONTROL - 4.0));
        let resp = ui.interact(part, ui.scope_id().with(("segment", option.1)), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), on, option.1));
        let fill = match () {
            _ if on => p.raised,
            _ if resp.is_pointer_button_down_on() => p.press,
            _ if resp.hovered() => p.control_hover,
            _ => Color32::TRANSPARENT,
        };
        ui.painter().rect_filled(part, 4, fill);
        ui.painter().galley(part.center() - text.size() / 2.0, text, p.ink);
        if resp.has_focus() {
            focus_ring(ui, part, 4);
        }
        if resp.clicked() && !on {
            picked = Some(option.0);
        }
        if !option.2.is_empty() {
            resp.on_hover_text(option.2);
        }
        x += width;
    }
    picked
}

pub struct Field<'a> {
    text: &'a mut String,
    hint: &'a str,
    width: f32,
    bad: bool,
    secret: bool,
    limit: usize,
    id: Option<Id>,
}

impl<'a> Field<'a> {
    pub fn new(text: &'a mut String) -> Self {
        Self { text, hint: "", width: f32::INFINITY, bad: false, secret: false, limit: usize::MAX, id: None }
    }

    pub fn hint(self, hint: &'a str) -> Self {
        Self { hint, ..self }
    }

    pub fn width(self, width: f32) -> Self {
        Self { width, ..self }
    }

    /// There's something wrong with what's in it. A note below says what.
    pub fn bad(self, bad: bool) -> Self {
        Self { bad, ..self }
    }

    pub fn secret(self, secret: bool) -> Self {
        Self { secret, ..self }
    }

    pub fn limit(self, limit: usize) -> Self {
        Self { limit, ..self }
    }

    pub fn id(self, id: Id) -> Self {
        Self { id: Some(id), ..self }
    }
}

impl Widget for Field<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = theme::palette(ui.ctx());
        let width = self.width.min(ui.available_width());
        let mut edit = TextEdit::singleline(self.text)
            .hint_text(RichText::new(self.hint).color(p.muted))
            .password(self.secret)
            .char_limit(self.limit)
            .frame(Frame::new().fill(p.well).corner_radius(RADIUS).inner_margin(Margin::symmetric(10, 0)))
            .margin(Margin::ZERO)
            .align(Align2::LEFT_CENTER)
            .min_size(Vec2::new(width, CONTROL))
            .desired_width(width - 20.0);
        if let Some(id) = self.id {
            edit = edit.id(id);
        }
        let resp = ui.add(edit);
        field_edge(ui, &resp, self.bad);
        resp
    }
}

fn field_edge(ui: &Ui, resp: &Response, bad: bool) {
    let p = theme::palette(ui.ctx());
    let edge = match () {
        _ if bad => p.problem,
        _ if resp.hovered() => p.muted,
        _ => p.edge,
    };
    ui.painter().rect_stroke(resp.rect, RADIUS, Stroke::new(1.0, edge), StrokeKind::Inside);
    if resp.has_focus() {
        focus_ring(ui, resp.rect, RADIUS);
    }
}

/// A number with buttons to change it, or without them where it's tight.
pub struct Number<'a> {
    value: &'a mut f64,
    range: RangeInclusive<f64>,
    step: f64,
    unit: &'a str,
    bare: bool,
}

impl<'a> Number<'a> {
    pub fn new(value: &'a mut f64, range: RangeInclusive<f64>, step: f64) -> Self {
        Self { value, range, step, unit: "", bare: false }
    }

    pub fn unit(self, unit: &'a str) -> Self {
        Self { unit, ..self }
    }

    pub fn bare(self) -> Self {
        Self { bare: true, ..self }
    }
}

/// Without needless zeros.
pub fn short(n: f64) -> String {
    ((n * 100.0).round() / 100.0).to_string()
}

impl Widget for Number<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = theme::palette(ui.ctx());
        let Self { value, range, step, unit, bare } = self;
        let before = *value;
        // Its width is known, so it fits in rows from right to left too.
        let label = ui.painter().layout_no_wrap(unit.to_owned(), FontId::proportional(15.0), p.ink);
        let width = if bare { 60.0 } else { 116.0 } + if unit.is_empty() { 0.0 } else { 6.0 + label.size().x };
        let (place, _) = ui.allocate_exact_size(Vec2::new(width, CONTROL), Sense::hover());
        let row = Layout::left_to_right(Align::Center);
        let inner = ui.scope_builder(UiBuilder::new().max_rect(place).layout(row), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let mut by = 0.0;
            let side = Vec2::new(28.0, CONTROL);
            let r = RADIUS;
            if !bare {
                let less = Button::icon_only(Icon::Minus, "Less").size(side).corners(CornerRadius { nw: r, sw: r, ne: 0, se: 0 });
                by -= f64::from(u8::from(ui.add_enabled(*value > *range.start(), less).clicked()));
            }
            let field = ui
                .scope(|ui| {
                    let v = ui.visuals_mut();
                    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
                        (w.bg_fill, w.weak_bg_fill) = (p.well, p.well);
                        w.corner_radius = CornerRadius::same(if bare { r } else { 0 });
                    }
                    ui.spacing_mut().interact_size = Vec2::new(60.0, CONTROL);
                    ui.spacing_mut().button_padding = Vec2::new(4.0, 6.0);
                    let drag = DragValue::new(value)
                        .range(range.clone())
                        .speed(step / 8.0)
                        .max_decimals(2)
                        .custom_formatter(|n, _| short(n))
                        .update_while_editing(false);
                    ui.add_sized(Vec2::new(60.0, CONTROL), drag)
                })
                .inner;
            if bare {
                field_edge(ui, &field, false);
            } else if field.has_focus() {
                focus_ring(ui, field.rect, 4);
            }
            if field.has_focus() {
                // Up and down go by one step.
                let pressed = |key| ui.input(|i| i.key_pressed(key));
                by += f64::from(u8::from(pressed(Key::ArrowUp))) - f64::from(u8::from(pressed(Key::ArrowDown)));
            }
            if !bare {
                let more = Button::icon_only(Icon::Plus, "More").size(side).corners(CornerRadius { nw: 0, sw: 0, ne: r, se: r });
                by += f64::from(u8::from(ui.add_enabled(*value < *range.end(), more).clicked()));
            }
            if by != 0.0 {
                *value = (*value + by * step).clamp(*range.start(), *range.end());
                *value = (*value * 1000.0).round() / 1000.0;
            }
            if !unit.is_empty() {
                ui.painter().galley(Pos2::new(place.max.x - label.size().x, place.center().y - label.size().y / 2.0), label, p.ink);
            }
            field
        });
        let mut resp = inner.inner;
        if *value != before {
            resp.mark_changed();
        }
        resp
    }
}

#[derive(Clone, Copy, Default)]
pub struct RowLook {
    /// What Enter would pick.
    pub lit: bool,
    /// The page or category that's showing.
    pub current: bool,
    /// Shows a check mark in place of a value.
    pub check: bool,
    pub message_font: bool,
}

/// A line of a menu, list or search result: a name, and one short value.
pub fn row(ui: &mut Ui, name: &str, value: &str, look: RowLook) -> Response {
    let p = theme::palette(ui.ctx());
    let width = ui.available_width();
    let font = if look.current { theme::semibold(15.0) } else { FontId::proportional(15.0) };
    let name_text = ui.painter().layout(name.to_owned(), font, p.ink, (width - 20.0).max(20.0));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, CONTROL.max(name_text.size().y + 8.0)), Sense::click());
    resp.widget_info(|| {
        let label = if value.is_empty() { name.to_owned() } else { format!("{name}: {value}") };
        WidgetInfo::selected(Role::Button, ui.is_enabled(), look.current || look.check, label)
    });
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let fill = match () {
        _ if resp.is_pointer_button_down_on() => p.press,
        _ if look.lit || look.current => p.control,
        _ if resp.hovered() => p.hover,
        _ => Color32::TRANSPARENT,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, fill);
    let name_end = rect.min.x + 10.0 + name_text.size().x;
    painter.galley(Pos2::new(rect.min.x + 10.0, rect.center().y - name_text.size().y / 2.0), name_text, p.ink);
    let room = rect.max.x - 10.0 - name_end - 16.0;
    if look.check {
        Icon::Check.paint(painter, Pos2::new(rect.max.x - 18.0, rect.center().y), p.ink);
    } else if !value.is_empty() && room > 16.0 {
        let color = if look.lit { p.ink } else { p.muted };
        let font = if look.message_font { theme::message(15.0) } else { FontId::proportional(15.0) };
        let value = one_line(ui, value, font, color, room);
        painter.galley(Pos2::new(rect.max.x - 10.0 - value.size().x, rect.center().y - value.size().y / 2.0), value, color);
    }
    if resp.has_focus() {
        painter.rect_stroke(rect, RADIUS, Stroke::new(OUTLINE, p.ink), StrokeKind::Inside);
    }
    resp
}

/// An action in a menu, with its key.
pub fn menu_row(ui: &mut Ui, enabled: bool, name: &str, key: &str) -> bool {
    ui.add_enabled_ui(enabled, |ui| row(ui, name, key, RowLook::default())).inner.clicked()
}

/// The name of a group of rows.
pub fn group(ui: &mut Ui, name: &str) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    let p = theme::palette(ui.ctx());
    ui.painter().text(rect.left_center() + Vec2::new(10.0, 2.0), Align2::LEFT_CENTER, name, FontId::proportional(13.0), p.muted);
}

pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, theme::palette(ui.ctx()).line));
}

pub struct Item<T> {
    /// `None` for the name of a group.
    pub value: Option<T>,
    pub label: String,
}

impl<T> Item<T> {
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self { value: Some(value), label: label.into() }
    }

    pub fn group(label: impl Into<String>) -> Self {
        Self { value: None, label: label.into() }
    }
}

/// Lists longer than this get a search field.
const SEARCH_FROM: usize = 60;

#[derive(Clone, Default)]
struct ListState {
    query: String,
    lit: Option<usize>,
    was_open: bool,
}

/// One of many options. `shown` is what the button says. Returns a new pick.
pub fn dropdown<T: PartialEq + Clone>(
    ui: &mut Ui,
    id: &str,
    width: f32,
    shown: &str,
    current: &T,
    items: impl FnOnce() -> Vec<Item<T>>,
) -> Option<T> {
    let p = theme::palette(ui.ctx());
    let id = ui.make_persistent_id(id);
    let width = width.min(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, CONTROL), Sense::hover());
    let button = ui.interact(rect, id, Sense::click());
    button.widget_info(|| WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), shown));
    let popup = egui::Popup::from_toggle_button_response(&button);
    let popup_id = popup.get_id();
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let fill = match () {
        _ if open || button.is_pointer_button_down_on() => p.press,
        _ if button.hovered() => p.control_hover,
        _ => p.control,
    };
    ui.painter().rect_filled(rect, RADIUS, fill);
    let text = one_line(ui, shown, FontId::proportional(15.0), p.ink, width - 44.0);
    ui.painter().galley(Pos2::new(rect.min.x + 12.0, rect.center().y - text.size().y / 2.0), text, p.ink);
    Icon::Down.paint(ui.painter(), Pos2::new(rect.max.x - 16.0, rect.center().y), p.ink);
    if button.has_focus() {
        focus_ring(ui, rect, RADIUS);
    }

    let mut state: ListState = ui.data_mut(|d| d.get_temp(popup_id)).unwrap_or_default();
    if !open && state.was_open {
        ui.data_mut(|d| d.insert_temp(popup_id, ListState::default()));
    }
    let (mut picked, mut by_key) = (None, false);
    if open {
        // The arrow keys are for the list.
        let arrows = EventFilter { vertical_arrows: true, ..EventFilter::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
    }
    let frame = theme::popup_frame(ui.ctx(), 4);
    let popup = popup.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).frame(frame).width(width.max(120.0) - 10.0);
    popup.show(|ui| {
        ui.set_width((width.max(120.0) - 10.0).min(310.0));
        ui.spacing_mut().item_spacing.y = 0.0;
        let items = items();
        if items.len() >= SEARCH_FROM {
            let search = ui.add(Field::new(&mut state.query).hint("Search").id(popup_id.with("search")));
            if !state.was_open {
                search.request_focus();
            }
            if search.changed() {
                state.lit = None;
            }
            ui.add_space(4.0);
        }
        let query = state.query.trim().to_lowercase();
        let mut found: Vec<_> = items.iter().filter(|i| if query.is_empty() { true } else { i.value.is_some() }).collect();
        if !query.is_empty() {
            found.retain(|i| i.label.to_lowercase().contains(&query));
            // What starts with it goes first, also after a slash or space.
            let rank = |label: &str| {
                let label = label.to_lowercase();
                let at = label.find(&query).unwrap_or(0);
                if at == 0 { 0 } else if label[..at].ends_with([' ', '/', '(']) { 1 } else { 2 }
            };
            found.sort_by_key(|i| rank(&i.label));
        }
        let real: Vec<_> = found.iter().enumerate().filter(|(_, i)| i.value.is_some()).map(|(at, _)| at).collect();
        let is_current = |i: &&Item<T>| i.value.as_ref() == Some(current);
        let mut lit = state.lit.or_else(|| found.iter().position(is_current)).or(real.first().copied());
        let mut moved = !state.was_open;
        let press = |ui: &mut Ui, key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        let place = lit.and_then(|l| real.iter().position(|&r| r == l));
        for (key, by) in [(Key::ArrowDown, 1), (Key::ArrowUp, -1)] {
            if press(ui, key) && !real.is_empty() {
                let to = place.map_or(0, |at| at.saturating_add_signed(by).min(real.len() - 1));
                (lit, moved) = (Some(real[to]), true);
            }
        }
        if items.len() < SEARCH_FROM {
            // A letter jumps to the next option that starts with it.
            let typed = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Text(t) if !t.trim().is_empty() => Some(t.to_lowercase()),
                    _ => None,
                })
            });
            if let Some(t) = typed {
                let starts = |at: &&usize| found[**at].label.to_lowercase().starts_with(&t);
                let after = place.map_or(0, |at| at + 1).min(real.len());
                if let Some(&at) = real[after..].iter().chain(&real[..after]).find(starts) {
                    (lit, moved) = (Some(at), true);
                }
            }
        }
        state.lit = lit;
        let enter = state.was_open && press(ui, Key::Enter);
        let scroll = ScrollArea::vertical().max_height(300.0).min_scrolled_height(120.0).auto_shrink([false, true]);
        let height = CONTROL;
        let show = |ui: &mut Ui, at: usize, picked: &mut Option<T>| {
            let item = found[at];
            let Some(value) = &item.value else { return group(ui, &item.label) };
            let resp = row(ui, &item.label, "", RowLook { lit: lit == Some(at), check: is_current(&item), ..RowLook::default() });
            if moved && lit == Some(at) {
                resp.scroll_to_me(None);
            }
            if resp.clicked() || enter && lit == Some(at) {
                *picked = Some(value.clone());
            }
        };
        if found.is_empty() {
            ui.label(RichText::new("No results").color(p.muted));
        } else if found.len() > 200 && !moved {
            // Time zones: only what's in view.
            scroll.show_rows(ui, height, found.len(), |ui, rows| rows.for_each(|at| show(ui, at, &mut picked)));
        } else {
            scroll.show(ui, |ui| (0..found.len()).for_each(|at| show(ui, at, &mut picked)));
        }
        state.was_open = true;
        if picked.is_some() {
            by_key = enter;
            state = ListState::default();
            ui.close();
        }
        ui.data_mut(|d| d.insert_temp(popup_id, state.clone()));
    });
    if picked.is_some() && by_key {
        button.request_focus();
    }
    picked.filter(|v| v != current)
}

/// Rare settings, one click away.
pub fn fold<R>(ui: &mut Ui, id: &str, label: &str, open: bool, body: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let p = theme::palette(ui.ctx());
    let id = ui.make_persistent_id(id);
    ui.add_space(4.0);
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), CONTROL), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, ui.is_enabled(), state.is_open(), label));
    if resp.clicked() {
        state.toggle(ui);
    }
    if resp.hovered() {
        ui.painter().rect_filled(rect, RADIUS, p.hover);
    }
    let icon = if state.is_open() { Icon::Down } else { Icon::Right };
    icon.paint(ui.painter(), Pos2::new(rect.min.x + 8.0, rect.center().y), p.ink);
    ui.painter().text(Pos2::new(rect.min.x + 24.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(15.0), p.ink);
    if resp.has_focus() {
        focus_ring(ui, rect.shrink(2.0), RADIUS);
    }
    let shown = state.show_body_unindented(ui, body).map(|r| r.inner);
    state.store(ui.ctx());
    shown
}

/// One sentence beside what it's about. A problem gets a triangle and its own colour.
pub fn note(ui: &mut Ui, text: &str, problem: bool) {
    note_in(ui, text, problem, TextStyle::Body);
}

pub fn small_note(ui: &mut Ui, text: &str, problem: bool) {
    note_in(ui, text, problem, TextStyle::Small);
}

fn note_in(ui: &mut Ui, text: &str, problem: bool, style: TextStyle) {
    let p = theme::palette(ui.ctx());
    if !problem {
        paragraph(ui, RichText::new(text).text_style(style).color(p.muted));
        return;
    }
    let font = style.resolve(ui.style());
    let galley = ui.painter().layout(text.to_owned(), font, p.problem, (ui.available_width() - 24.0).max(40.0));
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(24.0, 0.0), Sense::hover());
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    let row = galley.rows.first().map_or(16.0, |r| r.size.y);
    Icon::Warn.paint(ui.painter(), rect.min + Vec2::new(8.0, row / 2.0), p.problem);
    ui.painter().galley(rect.min + Vec2::new(24.0, 0.0), galley, p.problem);
}

/// Text that wraps instead of making what it's in wider.
pub fn paragraph(ui: &mut Ui, text: impl Into<RichText>) {
    let text: RichText = text.into();
    let label = Label::new(text).wrap();
    if ui.layout().main_dir().is_horizontal() {
        ui.add(label);
    } else {
        ui.with_layout(Layout::top_down(Align::Min), |ui| ui.add(label));
    }
}

pub fn muted(ui: &mut Ui, text: &str) {
    note(ui, text, false);
}

pub fn small_muted(ui: &mut Ui, text: &str) {
    small_note(ui, text, false);
}

/// Without wrapping, for in a row.
pub fn muted_line(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).color(theme::palette(ui.ctx()).muted)).extend());
}

pub fn small_muted_line(ui: &mut Ui, text: &str) {
    ui.add(Label::new(RichText::new(text).size(13.0).color(theme::palette(ui.ctx()).muted)).extend());
}

/// A note among other things in a row. It wraps when the whole row is too short for it.
pub fn note_line(ui: &mut Ui, text: &str, problem: bool) {
    let p = theme::palette(ui.ctx());
    let (color, left) = if problem { (p.problem, 24.0) } else { (p.muted, 0.0) };
    let room = ui.max_rect().width() - left;
    let galley = ui.painter().layout(text.to_owned(), FontId::proportional(15.0), color, room);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(left, 0.0), Sense::hover());
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    if problem {
        Icon::Warn.paint(ui.painter(), rect.min + Vec2::new(8.0, 9.0), color);
    }
    ui.painter().galley(rect.min + Vec2::new(left, 0.0), galley, color);
}

/// The title of a page.
pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::semibold(20.0)));
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::semibold(16.0)));
}

/// Width of the labels in a form.
pub const LABELS: f32 = 96.0;

/// A label, and what it's for on its right.
pub fn form_row<R>(ui: &mut Ui, label: &str, content: impl FnOnce(&mut Ui) -> R) -> R {
    form_row_wide(ui, LABELS, label, content)
}

pub fn form_row_wide<R>(ui: &mut Ui, labels: f32, label: &str, content: impl FnOnce(&mut Ui) -> R) -> R {
    let p = theme::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let text = ui.painter().layout(label.to_owned(), FontId::proportional(15.0), p.muted, labels);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(labels + 12.0, CONTROL.max(text.size().y)), Sense::hover());
        ui.painter().galley(Pos2::new(rect.min.x, rect.center().y - text.size().y / 2.0), text, p.muted);
        ui.spacing_mut().item_spacing.x = 8.0;
        content(ui)
    })
    .inner
}

/// How far something is, from 0 to 1.
pub fn progress(ui: &Ui, rect: Rect, done: Option<f32>) {
    let p = theme::palette(ui.ctx());
    ui.painter().rect_filled(rect, 0, p.edge);
    if let Some(done) = done {
        let end = egui::lerp(rect.x_range(), done.clamp(0.0, 1.0));
        ui.painter().rect_filled(Rect::from_min_max(rect.min, Pos2::new(end, rect.max.y)), 0, p.picked);
    }
}

/// Content in the middle of `rect`, side by side, wrapping where it doesn't fit. Returns its height.
pub fn centered(ui: &mut Ui, id: &str, rect: Rect, content: impl FnOnce(&mut Ui)) -> f32 {
    let id = ui.scope_id().with(id);
    let last: Option<f32> = ui.data(|d| d.get_temp(id));
    let room = rect.width();
    let width = last.unwrap_or(room).min(room);
    let start = Pos2::new((rect.center().x - width / 2.0).round(), rect.min.y);
    let place = Rect::from_min_size(start, Vec2::new(room - (start.x - rect.min.x), rect.height()));
    let layout = Layout::left_to_right(Align::Center).with_main_wrap(true);
    // The whole room is there while measuring, so it never wraps too early.
    let place = Rect::from_min_max(place.min, Pos2::new(start.x + room, rect.max.y));
    let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(place).layout(layout));
    if last.is_none() {
        child.set_invisible();
    }
    child.set_clip_rect(ui.clip_rect());
    content(&mut child);
    let size = child.min_rect().size();
    let now = child.min_rect().width().min(room);
    if last.is_none_or(|w| (w - now).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_discard("centre");
    }
    size.y
}
