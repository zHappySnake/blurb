//! The strip at the bottom of the window: every message as a card, in the order they play.

use crate::bubble::drag_label;
use crate::model::{Clip, Project};
use crate::template;
use crate::theme::{self, OUTLINE, RADIUS};
use crate::widgets::{self, short};
use eframe::egui::{
    Align2, Color32, EventFilter, FontId, Id, Painter, Pos2, Rect, Response, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo,
};

const CARD: Vec2 = Vec2::new(140.0, 80.0);
const TOP_CARD: f32 = 32.0;
const PAUSE: f32 = 64.0;
const GAP: f32 = 8.0;

/// The same in both views, so the keyboard stays on a message when they change.
pub fn card_id(clip: u64) -> Id {
    Id::unique(("message", clip))
}

pub fn pause_id(before: Option<u64>) -> Id {
    Id::unique(("pause", before))
}

pub fn seconds(t: f64) -> String {
    format!("{} s", short(t))
}

/// A time as minutes and seconds.
pub fn stamp(t: f64) -> String {
    let t = (t.max(0.0) * 100.0).round() / 100.0;
    let (m, s) = ((t / 60.0).floor(), short(t % 60.0));
    format!("{m}:{}{s}", if t % 60.0 < 9.995 { "0" } else { "" })
}

/// What a message says right now, and whether that's nothing.
pub fn said(clip: &Clip) -> (String, bool) {
    let text = template::render(&clip.text);
    match text.trim() {
        "" if clip.text.trim().is_empty() => ("Empty".into(), true),
        "" => ("No text to show".into(), true),
        text => (text.to_owned(), false),
    }
}

/// The number of a message, marked while it's the one that shows. Returns where it ends.
pub fn number(ui: &Ui, painter: &Painter, at: Pos2, n: usize, current: bool, sending: bool, selected: bool) -> f32 {
    let p = theme::palette(ui.ctx());
    let solid = current && sending;
    let font = if solid { theme::semibold(13.0) } else { FontId::proportional(13.0) };
    let color = match () {
        _ if solid => p.ground,
        _ if current || selected => p.ink,
        _ => p.muted,
    };
    let text = painter.layout_no_wrap(n.to_string(), font, color);
    let rect = Rect::from_min_size(at, Vec2::new((text.size().x + 8.0).max(20.0), 20.0));
    if solid {
        painter.rect_filled(rect, 4, p.ink);
    } else if current {
        painter.rect_stroke(rect, 4, Stroke::new(1.5, p.muted), StrokeKind::Inside);
    }
    painter.galley(rect.center() - text.size() / 2.0, text, color);
    rect.max.x
}

pub struct Look {
    pub selected: Option<u64>,
    pub current: Option<u64>,
    pub sending: bool,
}

#[derive(Default)]
pub struct Output {
    pub picked: Option<u64>,
    pub menu: Option<u64>,
    /// The pause before a message, or the one at the end.
    pub pause: Option<Option<u64>>,
    /// Put a message before another one, or at the end.
    pub moved: Option<(u64, Option<u64>)>,
}

#[derive(Default)]
pub struct Strip {
    drag: Option<u64>,
    /// Scroll the selected card into view on the next frame.
    pub reveal: bool,
}

enum Column<'a> {
    Message(&'a Clip),
    /// Before this message, or at the end.
    Pause(Option<u64>, f64),
}

pub fn height(project: &Project) -> f32 {
    if project.on_top().is_empty() { CARD.y } else { CARD.y + 4.0 + TOP_CARD }
}

impl Strip {
    pub fn show(&mut self, ui: &mut Ui, project: &Project, look: &Look) -> Output {
        let mut out = Output::default();
        let order = project.order();
        let place = |id: u64| order.iter().position(|c| c.id == id).map_or(0, |i| i + 1);
        let tops = project.on_top();

        // Everything in the order it plays: when it starts and ends, and what it is.
        let mut columns = Vec::new();
        let mut at = 0.0;
        for c in project.in_order() {
            if c.start - at > 0.01 {
                columns.push((at, c.start, Column::Pause(Some(c.id), c.start - at)));
            }
            columns.push((c.start, c.end(), Column::Message(c)));
            at = c.end();
        }
        if !project.clips.is_empty() && project.length - at > 0.01 {
            columns.push((at, project.length, Column::Pause(None, project.length - at)));
        }

        let full = height(project);
        let reveal = std::mem::take(&mut self.reveal);
        let outer = ui.available_rect_before_wrap();
        ui.scope(|ui| {
            ui.style_mut().always_scroll_the_only_direction = true;
            // Room for the focus ring, which would be cut off.
            let area = ScrollArea::horizontal().auto_shrink([false, true]).id_salt("messages");
            area.show(ui, |ui| {
                let mut x = ui.min_rect().min.x + 4.0;
                let top = ui.min_rect().min.y + 4.0;
                let mut places = Vec::new();
                for (from, to, column) in &columns {
                    let start = x;
                    let bottom = Pos2::new(x, top + full - CARD.y);
                    let width = match column {
                        Column::Message(c) => {
                            let rect = Rect::from_min_size(bottom, CARD);
                            let resp = self.card(ui, rect, c, place(c.id), look);
                            if resp.drag_started() && columns.len() > 1 {
                                self.drag = Some(c.id);
                            }
                            respond(&resp, c.id, &mut out);
                            if reveal && look.selected == Some(c.id) {
                                ui.scroll_to_rect(rect.expand(GAP), None);
                            }
                            CARD.x
                        }
                        Column::Pause(before, pause) => {
                            let rect = Rect::from_min_size(bottom, Vec2::new(PAUSE, CARD.y));
                            if pause_button(ui, rect, *before, *pause).clicked() {
                                out.pause = Some(*before);
                            }
                            PAUSE
                        }
                    };
                    x += width;
                    // What's on top starts during it.
                    let mut end = start;
                    for c in tops.iter().filter(|c| c.start >= from - 1e-6 && c.start < to - 1e-6) {
                        let (resp, right) = top_card(ui, Pos2::new(end, top), c, place(c.id), look);
                        respond(&resp, c.id, &mut out);
                        if reveal && look.selected == Some(c.id) {
                            ui.scroll_to_rect(resp.rect.expand(GAP), None);
                        }
                        end = right + 4.0;
                    }
                    x = x.max(end - 4.0);
                    places.push((start, x));
                    x += GAP;
                }
                ui.allocate_rect(Rect::from_min_max(Pos2::new(ui.min_rect().min.x, top - 4.0), Pos2::new(x, top + full + 4.0)), Sense::hover());

                // ---- Moving a card ----
                let Some(id) = self.drag else { return };
                let (at, released) = ui.input(|i| (i.pointer.interact_pos(), !i.pointer.any_down()));
                let Some(at) = at else { return };
                let to = places.iter().position(|(a, b)| at.x < (a + b) / 2.0).unwrap_or(places.len());
                if released {
                    self.drag = None;
                    let next = columns[to..].iter().find_map(|c| match &c.2 {
                        Column::Message(c) if c.id != id => Some(c.id),
                        _ => None,
                    });
                    out.moved = Some((id, next));
                    return;
                }
                let x = places.get(to).map_or(x - GAP / 2.0, |p| p.0 - GAP / 2.0);
                let mark = Rect::from_min_size(Pos2::new(x - 1.5, top + full - CARD.y), Vec2::new(3.0, CARD.y));
                ui.painter().rect_filled(mark, 0, theme::palette(ui.ctx()).picked);
                if let Some(c) = project.get(id) {
                    drag_label(ui, at, &said(c).0);
                }
                // Reach the ones that are out of view.
                let by = if at.x > outer.max.x - 24.0 { -12.0 } else if at.x < outer.min.x + 24.0 { 12.0 } else { 0.0 };
                if by != 0.0 {
                    ui.scroll_with_delta(Vec2::new(by, 0.0));
                    ui.ctx().request_repaint();
                }
            });
        });
        out
    }

    fn card(&self, ui: &mut Ui, rect: Rect, c: &Clip, n: usize, look: &Look) -> Response {
        let p = theme::palette(ui.ctx());
        let resp = ui.interact(rect, card_id(c.id), Sense::click_and_drag());
        let (text, blank) = said(c);
        let selected = look.selected == Some(c.id);
        resp.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, format!("Message {n}: {text}. {}", seconds(c.duration))));
        let faint = if self.drag == Some(c.id) { 0.45 } else { 1.0 };
        let shade = |color: Color32| color.gamma_multiply(faint);
        card_back(ui, rect, &resp, selected, faint);
        let inner = rect.shrink2(Vec2::new(9.0, 7.0));
        let (font, color) = if blank { (FontId::proportional(15.0), p.muted) } else { (theme::message(15.0), p.ink) };
        let galley = widgets::lines(ui, &text, font, shade(color), inner.width(), 2);
        ui.painter().with_clip_rect(rect.shrink(1.0).intersect(ui.clip_rect())).galley(inner.min, galley, color);
        let current = look.current == Some(c.id);
        number(ui, ui.painter(), Pos2::new(inner.min.x - 4.0, inner.max.y - 19.0), n, current, look.sending, selected);
        let color = shade(if selected { p.ink } else { p.muted });
        let at = Pos2::new(inner.max.x, inner.max.y - 9.0);
        ui.painter().text(at, Align2::RIGHT_CENTER, seconds(c.duration), FontId::proportional(13.0), color);
        card_focus(ui, rect, &resp);
        resp
    }
}

fn respond(resp: &Response, id: u64, out: &mut Output) {
    if resp.clicked() {
        out.picked = Some(id);
    }
    if resp.secondary_clicked() {
        out.menu = Some(id);
    }
}

fn card_back(ui: &Ui, rect: Rect, resp: &Response, selected: bool, faint: f32) {
    let p = theme::palette(ui.ctx());
    let fill = if resp.hovered() && !selected { p.hover } else { p.surface };
    let edge = if selected { Stroke::new(OUTLINE, p.picked) } else { Stroke::new(1.0, p.line) };
    ui.painter().rect(rect, RADIUS, fill.gamma_multiply(faint), edge, StrokeKind::Inside);
}

fn card_focus(ui: &Ui, rect: Rect, resp: &Response) {
    if resp.has_focus() {
        let arrows = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, arrows));
        let stroke = Stroke::new(OUTLINE, theme::palette(ui.ctx()).ink);
        ui.painter().rect_stroke(rect.expand(1.0), RADIUS + 1, stroke, StrokeKind::Outside);
        if resp.gained_focus() {
            ui.scroll_to_rect(rect.expand(GAP), None);
        }
    }
}

/// A message on top of the others, with when it starts. Returns where it ends.
fn top_card(ui: &mut Ui, at: Pos2, c: &Clip, n: usize, look: &Look) -> (Response, f32) {
    let p = theme::palette(ui.ctx());
    let (text, blank) = said(c);
    let time = ui.painter().layout_no_wrap(format!("at {}", stamp(c.start)), FontId::proportional(13.0), p.muted);
    let (font, color) = if blank { (FontId::proportional(15.0), p.muted) } else { (theme::message(15.0), p.ink) };
    let room = 210.0 - 18.0 - 20.0 - 16.0 - time.size().x;
    let galley = widgets::one_line(ui, &text, font, color, room);
    let width = 18.0 + 16.0 + 8.0 + galley.size().x + 8.0 + time.size().x;
    let rect = Rect::from_min_size(at, Vec2::new(width, TOP_CARD));
    let resp = ui.interact(rect, card_id(c.id), Sense::click());
    let selected = look.selected == Some(c.id);
    let what = format!("Message {n}: {text}. {}, on top at {}", seconds(c.duration), stamp(c.start));
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &what));
    card_back(ui, rect, &resp, selected, 1.0);
    let y = rect.center().y;
    number(ui, ui.painter(), Pos2::new(at.x + 5.0, y - 10.0), n, look.current == Some(c.id), look.sending, selected);
    ui.painter().galley(Pos2::new(at.x + 9.0 + 16.0 + 8.0, y - galley.size().y / 2.0), galley, color);
    ui.painter().galley(Pos2::new(rect.max.x - 9.0 - time.size().x, y - time.size().y / 2.0), time, p.muted);
    card_focus(ui, rect, &resp);
    (resp, rect.max.x)
}

fn pause_button(ui: &mut Ui, rect: Rect, before: Option<u64>, pause: f64) -> Response {
    let p = theme::palette(ui.ctx());
    let resp = ui.interact(rect, pause_id(before), Sense::click());
    let time = seconds(pause);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Pause, {time}")));
    let color = if resp.hovered() { p.ink } else { p.muted };
    if resp.hovered() {
        ui.painter().rect_filled(rect, RADIUS, p.hover);
    }
    let font = FontId::proportional(13.0);
    ui.painter().text(rect.center() - Vec2::new(0.0, 9.0), Align2::CENTER_CENTER, "Pause", font.clone(), color);
    ui.painter().text(rect.center() + Vec2::new(0.0, 9.0), Align2::CENTER_CENTER, time, font, color);
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.shrink(1.0), RADIUS, Stroke::new(OUTLINE, p.ink), StrokeKind::Inside);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_times() {
        assert_eq!([0.0, 5.0, 9.5, 65.25, 600.0].map(stamp), ["0:00", "0:05", "0:09.5", "1:05.25", "10:00"]);
        assert_eq!([12.0, 1.5].map(seconds), ["12 s", "1.5 s"]);
    }
}
