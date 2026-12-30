//! The messages by their times: drag one to move it in time or to another layer, drag its edges to resize it, drag the ruler
//! to look around, drag the end to change when everything repeats, and click empty space to add one. Everything fits the
//! window until you zoom in with Ctrl+scroll. Hold Shift to not snap to quarters of a second.

use crate::model::{MIN_CLIP, MIN_LENGTH, Project};
use crate::strip::{card_id, number, said, stamp};
use crate::theme::{self, OUTLINE, RADIUS};
use crate::widgets;
use eframe::egui::{
    Align2, Color32, CornerRadius, CursorIcon, EventFilter, FontId, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo,
};

const RULER_H: f32 = 24.0;
/// The row at the top that takes messages to a new layer.
const TOP_H: f32 = 24.0;
const LAYER_H: f32 = 48.0;
/// How close to the edge a dragged message scrolls the layers, and how fast, in pixels per second.
const AUTO_SCROLL_PX: f32 = 14.0;
const AUTO_SCROLL_SPEED: f32 = 260.0;
/// Room kept after the end, for its handle.
const END_PAD: f32 = 28.0;
const EDGE_PX: f32 = 8.0;
const SNAP: f64 = 0.25;
const NEW_SECONDS: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum DragKind {
    Move { grab_offset: f64 },
    ResizeLeft,
    ResizeRight,
    Playhead,
    End,
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    kind: DragKind,
    clip: Option<u64>,
}

pub struct Timeline {
    px_per_sec: f32,
    /// Horizontal scroll, in seconds.
    scroll: f64,
    /// Keep everything in view.
    pub fit: bool,
    /// Vertical scroll in pixels, from the top row.
    layer_scroll: f32,
    /// The selected message that was scrolled into view.
    revealed: Option<u64>,
    drag: Option<Drag>,
    /// How many layers there were when the drag started. They hold still until it ends.
    layers: usize,
}

impl Default for Timeline {
    fn default() -> Self {
        Self { px_per_sec: 30.0, scroll: 0.0, fit: true, layer_scroll: 0.0, revealed: None, drag: None, layers: 1 }
    }
}

pub struct Look {
    pub playhead: f64,
    /// Whose edge is marked.
    pub selected: Option<u64>,
    /// The message that shows right now, while playing.
    pub current: Option<u64>,
    pub sending: bool,
    pub room: f32,
    /// A click only closes what's open.
    pub ignore_click: bool,
}

#[derive(Default)]
pub struct Output {
    pub seek: Option<f64>,
    pub picked: Option<u64>,
    /// It was added and should be written next.
    pub added: Option<u64>,
    /// It was right-clicked.
    pub menu: Option<u64>,
    /// Something started to change. Undo goes back to before it.
    pub changing: bool,
    #[cfg(test)]
    height: f32,
}

impl Timeline {
    /// Make everything larger or smaller around the middle.
    pub fn zoom(&mut self, by: f32) {
        self.scroll += f64::from(300.0 / self.px_per_sec) * f64::from(1.0 - 1.0 / by);
        self.px_per_sec = (self.px_per_sec * by).min(400.0);
        self.fit = false;
    }

    pub fn reveal(&mut self) {
        self.revealed = None;
    }

    pub fn show(&mut self, ui: &mut Ui, project: &mut Project, look: &Look) -> Output {
        let p = theme::palette(ui.ctx());
        if self.drag.is_none() {
            self.layers = project.layer_count();
        }
        let layers = self.layers.max(project.layer_count());
        let layers_h = TOP_H + layers as f32 * LAYER_H;
        let track_h = layers_h.min((look.room - RULER_H).max(TOP_H + LAYER_H));
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, RULER_H + track_h), Sense::click_and_drag());
        let mut out = Output::default();
        #[cfg(test)]
        {
            out.height = rect.height();
        }
        let ruler = Rect::from_min_size(rect.min, Vec2::new(width, RULER_H));
        let track = Rect::from_min_max(Pos2::new(rect.min.x, ruler.max.y), rect.max);

        let x_of = |t: f64, scroll: f64, pps: f32| rect.min.x + ((t - scroll) as f32) * pps;
        let t_of = |x: f32, scroll: f64, pps: f32| scroll + ((x - rect.min.x) / pps) as f64;

        // ---- Pan and zoom ----
        let fit_pps = (width - END_PAD) / project.length as f32;
        // The scale holds still during a drag, or the end would run from the pointer.
        if self.fit && self.drag.is_none() {
            self.px_per_sec = fit_pps;
            self.scroll = 0.0;
        } else if self.px_per_sec < fit_pps && self.drag.is_none() {
            self.fit = true;
        }
        if resp.contains_pointer() {
            let (zoom, scroll_delta, pointer) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos()));
            if zoom != 1.0 {
                let anchor_x = pointer.map(|p| p.x).unwrap_or(rect.center().x);
                let anchor_t = t_of(anchor_x, self.scroll, self.px_per_sec);
                self.px_per_sec = (self.px_per_sec * zoom).clamp(fit_pps.min(400.0), 400.0);
                self.fit = self.px_per_sec <= fit_pps;
                self.scroll = anchor_t - ((anchor_x - rect.min.x) / self.px_per_sec) as f64;
            }
            // Up and down is for the layers when they don't all fit, and otherwise pans too.
            let sideways = scroll_delta.x.abs() > scroll_delta.y.abs();
            if !sideways && layers_h > track_h {
                self.layer_scroll -= scroll_delta.y;
            } else {
                let d = if sideways { scroll_delta.x } else { scroll_delta.y };
                self.scroll -= (d / self.px_per_sec) as f64;
            }
        }
        let visible = (width / self.px_per_sec) as f64;
        let max_scroll = (project.length + (END_PAD / self.px_per_sec) as f64 - visible).max(0.0);

        // ---- Layers ----
        if let (Some(Drag { kind: DragKind::Move { .. }, .. }), Some(p)) = (self.drag, resp.interact_pointer_pos())
            && layers_h > track_h
        {
            // Take a dragged message to layers that are out of view.
            let step = AUTO_SCROLL_SPEED * ui.input(|i| i.stable_dt).min(0.1);
            if p.y < track.min.y + AUTO_SCROLL_PX {
                self.layer_scroll -= step;
                ui.ctx().request_repaint();
            } else if p.y > track.max.y - AUTO_SCROLL_PX {
                self.layer_scroll += step;
                ui.ctx().request_repaint();
            }
        } else if self.drag.is_none() && self.revealed != look.selected {
            self.revealed = look.selected;
            if let Some(c) = look.selected.and_then(|id| project.get(id)) {
                let top = TOP_H + (layers - 1 - c.layer) as f32 * LAYER_H;
                self.layer_scroll = self.layer_scroll.max(top + LAYER_H - track_h).min(top);
                let (from, to) = (c.end() - visible + (END_PAD / self.px_per_sec) as f64, c.start);
                self.scroll = self.scroll.max(from).min(to);
            }
        }
        self.scroll = self.scroll.clamp(0.0, max_scroll);
        self.layer_scroll = self.layer_scroll.clamp(0.0, layers_h - track_h);
        let layers_top = track.min.y - self.layer_scroll + TOP_H;
        // The top layer is drawn first.
        let layer_top = |layer: usize| layers_top + (layers - 1).saturating_sub(layer) as f32 * LAYER_H;
        let newest = self.layers;
        let layer_at = |y: f32| {
            let y = y.clamp(track.min.y, track.max.y - 1.0);
            if y < layers_top {
                return newest;
            }
            (layers - 1 - (((y - layers_top) / LAYER_H) as usize).min(layers - 1)).min(newest)
        };

        let (scroll, pps) = (self.scroll, self.px_per_sec);
        let snap_on = !ui.input(|i| i.modifiers.shift);
        let snap = |t: f64| if snap_on { (t / SNAP).round() * SNAP } else { t };

        // ---- What's under the pointer ----
        let hit = |p: Pos2| -> Option<Drag> {
            let end_x = x_of(project.length, scroll, pps);
            if (p.x - end_x).abs() <= EDGE_PX {
                return Some(Drag { kind: DragKind::End, clip: None });
            }
            if ruler.contains(p) {
                return Some(Drag { kind: DragKind::Playhead, clip: None });
            }
            if !track.contains(p) || p.y < layers_top {
                return None;
            }
            let t = t_of(p.x, scroll, pps);
            for c in project.clips.iter().filter(|c| c.layer == layer_at(p.y)) {
                let (x0, x1) = (x_of(c.start, scroll, pps), x_of(c.end(), scroll, pps));
                if p.x < x0 - 1.0 || p.x > x1 + 1.0 {
                    continue;
                }
                let edge = EDGE_PX.min((x1 - x0) / 3.0);
                let kind = if p.x - x0 <= edge {
                    DragKind::ResizeLeft
                } else if x1 - p.x <= edge {
                    DragKind::ResizeRight
                } else {
                    DragKind::Move { grab_offset: t - c.start }
                };
                return Some(Drag { kind, clip: Some(c.id) });
            }
            None
        };

        let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
        let hovered = pointer.and_then(hit);
        if resp.hovered() || self.drag.is_some() {
            match self.drag.or(hovered).map(|d| d.kind) {
                Some(DragKind::ResizeLeft | DragKind::ResizeRight | DragKind::End) => {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                }
                Some(DragKind::Move { .. }) => {
                    ui.ctx().set_cursor_icon(if self.drag.is_some() { CursorIcon::Grabbing } else { CursorIcon::Grab });
                }
                Some(DragKind::Playhead) => ui.ctx().set_cursor_icon(CursorIcon::PointingHand),
                None => {}
            }
        }

        // ---- Click and drag ----
        if resp.drag_started() {
            // From where it was pressed, so a fast drag still grabs what was under the pointer.
            let origin = ui.input(|i| i.pointer.press_origin()).or(pointer);
            self.drag = origin.and_then(hit);
            if let Some(drag) = self.drag {
                out.picked = drag.clip;
                out.changing = drag.kind != DragKind::Playhead;
            }
        }
        if let (Some(drag), Some(at)) = (self.drag, pointer.filter(|_| resp.dragged())) {
            let t = t_of(at.x, scroll, pps);
            match (drag.kind, drag.clip) {
                (DragKind::Playhead, _) => out.seek = Some(t.clamp(0.0, project.length - 1e-3)),
                (DragKind::End, _) => project.length = snap(t).max(project.last_end()).max(MIN_LENGTH),
                (kind, Some(id)) => {
                    if let DragKind::Move { grab_offset } = kind
                        && project.get(id).is_some_and(|c| c.layer != layer_at(at.y))
                    {
                        project.move_to_layer(id, layer_at(at.y), snap(t - grab_offset));
                    }
                    let (lo, hi) = project.neighbour_bounds(id);
                    if let Some(c) = project.get_mut(id) {
                        match kind {
                            DragKind::Move { grab_offset } => c.start = snap(t - grab_offset).clamp(lo, (hi - c.duration).max(lo)),
                            DragKind::ResizeLeft => {
                                let end = c.end();
                                c.start = snap(t).clamp(lo, (end - MIN_CLIP).max(lo));
                                c.duration = end - c.start;
                            }
                            DragKind::ResizeRight => c.duration = snap(t).clamp(c.start + MIN_CLIP, hi.max(c.start + MIN_CLIP)) - c.start,
                            _ => {}
                        }
                    }
                    project.sort();
                }
                _ => {}
            }
        }
        if resp.drag_stopped() {
            self.drag = None;
            project.tidy_layers();
        }
        if resp.secondary_clicked() {
            out.menu = hovered.and_then(|h| h.clip);
        }
        if resp.clicked() && !look.ignore_click {
            match (hovered, pointer) {
                (Some(Drag { clip: Some(id), .. }), _) => out.picked = Some(id),
                (Some(Drag { kind: DragKind::Playhead, .. }), Some(at)) => {
                    out.seek = Some(t_of(at.x, scroll, pps).clamp(0.0, project.length - 1e-3));
                }
                (None, Some(at)) if track.contains(at) => {
                    let (layer, t) = (layer_at(at.y), snap(t_of(at.x, scroll, pps)));
                    let gap = project.gap_at(layer, t).filter(|(lo, hi)| NEW_SECONDS.min(hi - lo) >= MIN_CLIP);
                    if let Some((lo, hi)) = gap {
                        out.changing = true;
                        let seconds = NEW_SECONDS.min(hi - lo);
                        out.added = Some(project.add_clip(layer, t.clamp(lo, hi - seconds), seconds, String::new()));
                    }
                }
                _ => {}
            }
        }

        // ---- Layers and messages ----
        ui.painter().rect_filled(rect, RADIUS, p.well);
        let painter = ui.painter_at(track);
        let line = Stroke::new(1.0, p.line);
        painter.text(
            Pos2::new(rect.min.x + 10.0, layers_top - TOP_H / 2.0),
            Align2::LEFT_CENTER,
            "Drag a message here to cover the messages below",
            FontId::proportional(13.0),
            p.muted,
        );
        for layer in 0..layers {
            painter.hline(rect.x_range(), layer_top(layer), line);
        }
        let clip_rect = |layer: usize, start: f64, end: f64| {
            Rect::from_min_max(
                Pos2::new(x_of(start, scroll, pps) + 1.0, layer_top(layer) + 3.0),
                Pos2::new(x_of(end, scroll, pps) - 1.0, layer_top(layer) + LAYER_H - 3.0),
            )
        };
        // One that says nothing doesn't cover what's below.
        let texts: Vec<_> = project.clips.iter().map(said).collect();
        let order: Vec<u64> = project.order().iter().map(|c| c.id).collect();
        for (c, (text, blank)) in project.clips.iter().zip(&texts) {
            let r = clip_rect(c.layer, c.start, c.end());
            let id = card_id(c.id);
            let shown = r.intersect(track);
            let selected = look.selected == Some(c.id);
            let hot = hovered.is_some_and(|h| h.clip == Some(c.id));
            if shown.is_positive() {
                let fill = if hot && !selected { p.hover } else { p.surface };
                painter.rect_filled(r, RADIUS, fill);
                let inside = ui.painter_at(shown.shrink(1.0));
                let mut x = r.min.x + 9.0;
                let current = look.current == Some(c.id);
                if r.width() >= 64.0 || current {
                    let n = order.iter().position(|&i| i == c.id).map_or(0, |i| i + 1);
                    x = number(ui, &inside, Pos2::new(x - 4.0, r.min.y + 4.0), n, current, look.sending, selected) + 4.0;
                }
                let (font, color) = if *blank { (FontId::proportional(13.0), p.muted) } else { (theme::message(13.0), p.ink) };
                let galley = widgets::lines(ui, text, font, color, r.max.x - 9.0 - x, if *blank { 1 } else { 2 });
                inside.galley(Pos2::new(x, r.min.y + 4.0), galley, color);
                // The parts that others cover.
                for (o, _) in project.clips.iter().zip(&texts).filter(|(o, (_, empty))| o.layer > c.layer && !empty && !blank) {
                    let (from, to) = (o.start.max(c.start), o.end().min(c.end()));
                    if from < to {
                        painter.rect_filled(clip_rect(c.layer, from, to).intersect(r), 0, p.well.gamma_multiply(0.8));
                    }
                }
                if selected {
                    painter.rect_stroke(r, RADIUS, Stroke::new(OUTLINE, p.picked), StrokeKind::Inside);
                }
                if hot || selected {
                    for x in [r.min.x + 5.0, r.max.x - 5.0] {
                        painter.vline(x, r.y_range().shrink(12.0), Stroke::new(2.0, p.picked));
                    }
                }
            }
            // For the keyboard. The pointer is handled above.
            let place = if shown.is_positive() { shown } else { Rect::from_min_size(track.min, Vec2::ZERO) };
            let part = ui.interact(place, id, Sense::focusable_noninteractive());
            let what = format!("{text}. From {} to {}", stamp(c.start), stamp(c.end()));
            part.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &what));
            if part.has_focus() {
                ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
                painter.rect_stroke(r.expand(1.0), RADIUS + 1, Stroke::new(OUTLINE, p.ink), StrokeKind::Outside);
            }
        }

        // How far the layers are scrolled.
        if layers_h > track_h {
            let y = |at: f32| track.min.y + at / layers_h * track_h;
            let bar = Rect::from_min_max(
                Pos2::new(track.max.x - 7.0, y(self.layer_scroll) + 2.0),
                Pos2::new(track.max.x - 1.0, y(self.layer_scroll + track_h) - 2.0),
            );
            painter.rect_filled(bar, 3, p.edge);
        }

        // ---- The ruler ----
        let painter = ui.painter_at(rect);
        painter.rect_filled(ruler, CornerRadius { nw: RADIUS, ne: RADIUS, sw: 0, se: 0 }, p.control);
        let end_x = x_of(project.length, scroll, pps);
        let steps = [0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0];
        let step = *steps.iter().find(|&&s| s as f32 * pps >= 64.0).unwrap_or(&600.0);
        let mut n = (scroll / step).floor().max(0.0);
        while n * step <= (scroll + visible).min(project.length - 0.01) {
            let x = x_of(n * step, scroll, pps);
            // The end needs the space for its handle.
            if x + 40.0 < end_x || n == 0.0 {
                painter.vline(x + 0.5, ruler.y_range(), Stroke::new(1.0, p.edge));
                painter.text(Pos2::new(x + 6.0, ruler.center().y), Align2::LEFT_CENTER, stamp(n * step), FontId::proportional(13.0), p.muted);
            }
            n += 1.0;
        }
        painter.vline(end_x, rect.y_range(), Stroke::new(2.0, p.edge));
        let handle = Rect::from_center_size(Pos2::new(end_x, ruler.center().y), Vec2::new(8.0, 18.0));
        let hot = matches!(self.drag.or(hovered), Some(Drag { kind: DragKind::End, .. }));
        painter.rect_filled(handle, 3, if hot { p.ink } else { p.muted });

        // ---- Where it's playing ----
        let x = x_of(look.playhead, scroll, pps);
        let color: Color32 = p.picked;
        painter.vline(x, rect.y_range(), Stroke::new(2.0, color));
        // At the very start, half of the handle is outside.
        let painter = ui.painter().with_clip_rect(if x > rect.min.x - 1.0 { rect.expand2(Vec2::new(8.0, 0.0)) } else { rect });
        let head = Rect::from_min_size(Pos2::new(x - 6.0, rect.min.y), Vec2::splat(12.0));
        painter.rect_filled(head, CornerRadius { nw: 0, ne: 0, sw: 6, se: 6 }, color);

        if self.drag.is_none() {
            let tip = hovered.and_then(|h| match (h.kind, h.clip) {
                (DragKind::End, _) => Some("Drag to change the repeat time".to_owned()),
                (_, Some(id)) => project.get(id).map(|c| format!("{} to {}", stamp(c.start), stamp(c.end()))),
                _ => None,
            });
            if let Some(tip) = tip {
                resp.on_hover_text_at_pointer(tip);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Event, Modifiers, PointerButton, RawInput};

    fn look(room: f32, selected: Option<u64>) -> Look {
        Look { playhead: 0.0, selected, current: None, sending: false, room, ignore_click: false }
    }

    /// Press at one place, move to another and let go. Returns what came of it.
    fn drag(timeline: &mut Timeline, project: &mut Project, from: Vec2, to: Vec2) -> Vec<Output> {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let (mut origin, mut time) = (Pos2::ZERO, 0.0);
        let mut frame = |events: Vec<Event>| {
            time += 0.1;
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 400.0));
            let input = RawInput { screen_rect: Some(screen), time: Some(time), events, ..Default::default() };
            let mut result = None;
            let mut output = ctx.run_ui(input, |ui| {
                origin = ui.next_widget_position();
                result = Some(timeline.show(ui, project, &look(400.0, None)));
            });
            output.textures_delta.clear();
            (origin, result.unwrap())
        };
        let origin = frame(vec![]).0;
        let (from, to) = (origin + from, origin + to);
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let mut out = vec![frame(vec![Event::PointerMoved(from)]).1, frame(vec![button(from, true)]).1];
        if from != to {
            out.push(frame(vec![Event::PointerMoved(from.lerp(to, 0.5))]).1);
            out.push(frame(vec![Event::PointerMoved(to)]).1);
            out.push(frame(vec![Event::PointerMoved(to)]).1);
        }
        out.push(frame(vec![button(to, false)]).1);
        out
    }

    fn row(from_top: f32) -> f32 {
        RULER_H + TOP_H + LAYER_H * (from_top + 0.5)
    }

    #[test]
    fn drags_a_message_in_time_and_to_other_layers() {
        // Just wide enough to need scrolling, so the scale stays.
        let zoomed = || Timeline { fit: false, px_per_sec: 40.0, ..Default::default() };
        let mut project = Project { length: 30.0, clips: vec![], next_id: 1, layers: 2 };
        let id = project.add_clip(0, 0.0, 5.0, "a".into());
        project.add_clip(1, 20.0, 5.0, "b".into());
        let out = drag(&mut zoomed(), &mut project, Vec2::new(80.0, row(1.0)), Vec2::new(480.0, row(0.0)));
        let place = |p: &Project| p.get(id).map(|c| (c.layer, c.start)).unwrap();
        assert_eq!(place(&project), (1, 10.0));
        assert_eq!(out.iter().filter(|o| o.changing).count(), 1);
        // To the row at the top, which makes just one new layer.
        drag(&mut zoomed(), &mut project, Vec2::new(480.0, row(0.0)), Vec2::new(480.0, RULER_H + 5.0));
        assert_eq!((place(&project), project.layer_count()), ((2, 10.0), 3));
        // The layer it leaves closes up again.
        drag(&mut zoomed(), &mut project, Vec2::new(480.0, row(0.0)), Vec2::new(480.0, RULER_H + 5.0));
        assert_eq!((place(&project), project.layer_count()), ((2, 10.0), 3));
    }

    #[test]
    fn click_on_empty_space_adds_a_message() {
        let mut project = Project { length: 30.0, clips: vec![], next_id: 1, layers: 2 };
        project.add_clip(0, 0.0, 5.0, "a".into());
        let at = |t: f32, y: f32| Vec2::new(t * (900.0 - END_PAD) / 30.0, y);
        let out = drag(&mut Timeline::default(), &mut project, at(10.0, row(0.0)), at(10.0, row(0.0)));
        let added = out.iter().find_map(|o| o.added).and_then(|id| project.get(id)).unwrap();
        assert_eq!((added.layer, added.start, added.duration), (0, 10.0, 5.0));
        let picked = drag(&mut Timeline::default(), &mut project, at(2.0, row(0.0)), at(2.0, row(0.0)));
        assert_eq!(picked.iter().find_map(|o| o.picked), Some(1));
    }

    /// More layers than there's room for keep to it, and the selected message is in view.
    #[test]
    fn scrolls_layers_that_do_not_fit() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut project = Project { length: 30.0, clips: vec![], next_id: 1, layers: 10 };
        let ids: Vec<_> = (0..10).map(|layer| project.add_clip(layer, 0.0, 5.0, "a".into())).collect();
        let mut timeline = Timeline::default();
        let mut show = |timeline: &mut Timeline, room: f32, selected| {
            let mut height = 0.0;
            let mut output = ctx.run_ui(RawInput::default(), |ui| height = timeline.show(ui, &mut project, &look(room, Some(selected))).height);
            output.textures_delta.clear();
            height
        };
        assert_eq!(show(&mut timeline, 178.0, ids[0]), 178.0);
        assert_eq!(timeline.layer_scroll, TOP_H + LAYER_H * 10.0 - 154.0);
        show(&mut timeline, 178.0, ids[9]);
        assert_eq!(timeline.layer_scroll, TOP_H);
        assert_eq!(show(&mut timeline, 0.0, ids[9]), RULER_H + TOP_H + LAYER_H);
        assert_eq!(show(&mut timeline, 5000.0, ids[9]), RULER_H + TOP_H + LAYER_H * 10.0);
    }
}
