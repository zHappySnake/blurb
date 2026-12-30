//! The one popup that can be open: options next to the button they belong to.

use crate::app::{App, Page};
use crate::bubble::{self, Target};
use crate::condition::{Condition, Test};
use crate::model::{MAX_SECONDS, MIN_CLIP, Settings, Shared};
use crate::pieces::{self, Hide, Info, Piece, Rule};
use crate::strip::{seconds, stamp};
use crate::template::{self, Options, Source, VarInfo};
use crate::theme::{self, CONTROL};
use crate::update::{self, RELEASES_PAGE};
use crate::widgets::{self, Button, Field, Item, Number, button, dropdown, form_row, link, menu_row, note, separator, small_muted};
use crate::{extensions, live};
use eframe::egui::{
    Align, Area, Context, Event, Id, Key, Layout, Modifiers, Order, Pos2, Rect, ScrollArea, Sense, Ui, Vec2,
};
use std::time::{Duration, Instant};

/// Wait for a pause in typing before asking for the weather there.
const SETTLE: Duration = Duration::from_millis(800);
const DEFAULT_WIDTH: f64 = 10.0;
/// Between a popup and what it belongs to.
const APART: f32 = 6.0;
const EDGE: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Insert,
    Timing(u64),
    EndPause,
    /// What to do with the selected message.
    Message,
    /// What to do with all of them.
    Messages,
    /// Something in the message.
    Part(Target),
    SetUp(Source),
    CheckConnection,
    TurnOnOsc,
    UpdateFailed,
    Notes,
}

pub struct Popup {
    pub kind: Kind,
    /// The widget it's placed at, and where that was last.
    pub anchor: Id,
    at: Option<Rect>,
    /// How large its content wants to be. Unknown until it was drawn once.
    size: Option<Vec2>,
    /// It was opened with the keyboard, which goes to its first control and back to the button after.
    keyboard: bool,
    focused: bool,
    /// How the bubble's pieces were numbered.
    generation: u64,
}

/// A city that's still being typed: for which piece, the text, and since when.
pub struct PlaceEdit {
    piece: usize,
    text: String,
    typed: Instant,
}

impl App {
    pub fn is_open(&self, kind: Kind) -> bool {
        self.popup.as_ref().is_some_and(|p| p.kind == kind)
    }

    pub fn open(&mut self, ctx: &Context, kind: Kind, anchor: Id) {
        let keyboard = !ctx.input(|i| i.pointer.any_click() || i.pointer.any_released());
        let at = ctx.read_response(anchor).map(|r| r.rect);
        if kind == Kind::Insert {
            self.insert.open();
        }
        self.popup = Some(Popup { kind, anchor, at, size: None, keyboard, focused: false, generation: self.bubble.generation });
        ctx.request_repaint();
    }

    /// For the button that opens it.
    pub fn toggle(&mut self, ctx: &Context, kind: Kind, anchor: Id) {
        if self.popup.as_ref().is_some_and(|p| p.kind == kind && p.anchor == anchor) {
            self.popup = None;
        } else {
            self.open(ctx, kind, anchor);
        }
    }

    pub fn close_popup(&mut self, ctx: &Context) {
        let Some(popup) = self.popup.take() else { return };
        if popup.kind == Kind::Insert {
            self.bubble.resume();
        } else if popup.keyboard {
            ctx.memory_mut(|m| m.request_focus(popup.anchor));
        }
        ctx.request_repaint();
    }

    /// Close it with Escape or a click elsewhere. Call before everything else is drawn.
    pub fn popup_input(&mut self, ctx: &Context, s: &mut Shared) {
        self.settle_place(s);
        let Some(popup) = &self.popup else { return };
        // A list that's open in it goes first.
        if eframe::egui::Popup::is_any_open(ctx) {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            return self.close_popup(ctx);
        }
        let pressed = ctx.input(|i| i.events.iter().find_map(|e| if let Event::PointerButton { pos, pressed: true, .. } = e { Some(*pos) } else { None }));
        let Some(pos) = pressed else { return };
        let inside = ctx.memory(|m| m.area_rect(area_id())).is_some_and(|r| r.contains(pos));
        let on_button = popup.at.is_some_and(|r| r.contains(pos));
        if !inside && !on_button {
            self.popup = None;
            self.pressed_away = true;
            self.settle_place(s);
        }
    }

    /// Put a typed city into the message once typing pauses, or its options are closed.
    fn settle_place(&mut self, s: &mut Shared) {
        let Some(edit) = &self.place else { return };
        let open = self.is_open(Kind::Part(Target::Piece(edit.piece)));
        if open && edit.typed.elapsed() < SETTLE {
            return;
        }
        let PlaceEdit { piece, text, .. } = self.place.take().unwrap();
        if let Some(Piece::Info(info)) = self.bubble.piece(piece).cloned()
            && template::find(&info.name).is_some_and(|v| v.options() == Options::Place)
        {
            let arg = Some(text).filter(|t| !t.trim().is_empty());
            if arg != info.arg {
                self.bubble.change_info(&mut s.project, piece, Info { arg, ..info });
            }
        }
    }

    pub fn show_popup(&mut self, ctx: &Context, s: &mut Shared, bubble: Option<Rect>) {
        let Some(popup) = &mut self.popup else { return };
        let gone = matches!(popup.kind, Kind::Part(Target::Piece(_))) && popup.generation != self.bubble.generation
            || matches!(popup.kind, Kind::Part(_) | Kind::Message | Kind::Insert) && self.selected.is_none()
            || matches!(popup.kind, Kind::Timing(id) if s.project.get(id).is_none());
        if gone {
            self.popup = None;
            return;
        }
        if let Some(r) = ctx.read_response(popup.anchor) {
            popup.at = Some(r.rect);
        }
        let (kind, size) = (popup.kind, popup.size);
        let window = ctx.content_rect();
        let anchor = popup.at.unwrap_or(Rect::from_center_size(window.center(), Vec2::ZERO));
        let menu = matches!(kind, Kind::Message | Kind::Messages);
        let (width, padding) = match kind {
            Kind::Insert => (480.0, 0.0),
            Kind::CheckConnection => (420.0, 16.0),
            _ if menu => (252.0, 4.0),
            _ => (360.0, 16.0),
        };
        let width = f32::min(width, window.width() - 2.0 * EDGE);
        let wanted = if kind == Kind::Insert { crate::insert::HEIGHT } else { size.map_or(300.0, |s| s.y) };

        // Above the bubble, so the message stays in view, or else wherever there's more room.
        let mut at = anchor;
        let over = bubble.map(|b| b.min.y - window.min.y).filter(|_| bubble.is_some_and(|b| anchor.min.y >= b.min.y));
        let mut height = wanted;
        if let (Some(top), Some(b)) = (over, bubble) {
            let fits = match kind {
                Kind::Insert => top >= 234.0,
                Kind::SetUp(_) | Kind::Part(Target::Line(_)) => wanted <= top - EDGE - APART,
                _ => false,
            };
            if fits {
                at.min.y = b.min.y;
                height = height.min(top - EDGE - APART);
            }
        }
        let (above, below) = (at.min.y - window.min.y - EDGE - APART, window.max.y - at.max.y - EDGE - APART);
        let lifted = at.min.y < anchor.min.y;
        let up = lifted || height > below && above > below;
        // Where neither has enough room, it covers what it belongs to.
        let height = height.min((if up { above } else { below }).max(height.min(window.height() - 2.0 * EDGE)));
        let y = if up { at.min.y - APART - height } else { at.max.y + APART };
        let y = y.clamp(window.min.y + EDGE, (window.max.y - EDGE - height).max(window.min.y + EDGE));
        let x = (at.center().x - width / 2.0).clamp(window.min.x + EDGE, (window.max.x - EDGE - width).max(window.min.x + EDGE));

        let mut next = Next::Stay;
        let mut content = Vec2::ZERO;
        let area = Area::new(area_id()).order(Order::Foreground).fixed_pos(Pos2::new(x.round(), y.round())).constrain(false);
        let shown = area.sense(Sense::click()).show(ctx, |ui| {
            if size.is_none() && kind != Kind::Insert {
                // Its height decides where it goes.
                ui.set_invisible();
            }
            // Or else it can't get higher than the last popup was.
            ui.set_max_height(height);
            theme::popup_frame(ctx, padding as i8).show(ui, |ui| {
                let border = 2.0;
                ui.set_width(width - 2.0 * padding - border);
                if kind == Kind::Insert {
                    ui.set_height(height - border);
                    next = self.show_insert(ui, s);
                    return;
                }
                let room = height - 2.0 * padding - border;
                let scroll = ScrollArea::vertical().max_height(room).min_scrolled_height(room.min(60.0)).auto_shrink([false, true]);
                let out = scroll.show(ui, |ui| {
                    if menu {
                        ui.spacing_mut().item_spacing.y = 0.0;
                    }
                    next = self.popup_content(ui, s, kind);
                });
                content = out.content_size + Vec2::splat(2.0 * padding + border);
            });
        });
        let layer = shown.response.layer_id;
        if let Some(popup) = self.popup.as_mut().filter(|p| p.kind == kind) {
            if popup.size.is_none_or(|s| (s.y - content.y).abs() > 0.5) {
                popup.size = Some(content);
                ctx.request_discard("place the popup");
                // In case there were too many passes already.
                ctx.request_repaint();
            } else if popup.keyboard && !std::mem::replace(&mut popup.focused, true) && kind != Kind::Insert {
                let first = ctx.viewport(|v| {
                    let mut all = v.this_pass.widgets.get_layer(layer);
                    all.find(|w| w.enabled && w.sense.is_focusable()).map(|w| w.id)
                });
                if let Some(first) = first {
                    ctx.memory_mut(|m| m.request_focus(first));
                }
            }
            if menu {
                menu_keys(ctx, layer);
            }
        }
        match next {
            Next::Stay => {}
            Next::Close => self.close_popup(ctx),
            Next::Open(kind) => {
                let (anchor, keyboard) = self.popup.as_ref().map_or((area_id(), false), |p| (p.anchor, p.keyboard));
                let at = self.popup.as_ref().and_then(|p| p.at);
                self.open(ctx, kind, anchor);
                if let Some(p) = &mut self.popup {
                    (p.keyboard, p.at) = (keyboard, at);
                }
            }
            Next::Source(source) => {
                self.popup = None;
                self.go_to(Page::Live, Some(source));
            }
        }
    }

    fn popup_content(&mut self, ui: &mut Ui, s: &mut Shared, kind: Kind) -> Next {
        match kind {
            Kind::Insert => Next::Stay,
            Kind::Timing(id) => self.timing(ui, s, id),
            Kind::EndPause => {
                widgets::heading(ui, "Pause at the end");
                let mut pause = s.project.end_pause();
                if form_row(ui, "Pause", |ui| ui.add(Number::new(&mut pause, 0.0..=MAX_SECONDS, 0.5).unit("s"))).changed() {
                    s.project.set_end_pause(pause);
                }
                widgets::muted(ui, "All messages repeat after the pause.");
                Next::Stay
            }
            Kind::Message => self.message_menu(ui, s),
            Kind::Messages => self.messages_menu(ui, s),
            Kind::Part(Target::Line(line)) => self.line(ui, s, line),
            Kind::Part(Target::Piece(piece)) => self.piece(ui, s, piece),
            Kind::SetUp(source) => {
                widgets::heading(ui, &format!("Set up {}", source.label()));
                ui.add_space(4.0);
                live::form(ui, source, &mut s.settings);
                foot(ui, |ui| {
                    let close = button(ui, "Close");
                    right(ui, |ui| {
                        if link(ui, &format!("All {} settings", source.label())).clicked() {
                            return Next::Source(source);
                        }
                        if close { Next::Close } else { Next::Stay }
                    })
                })
            }
            Kind::CheckConnection => {
                widgets::heading(ui, "Check connection");
                if self.connection_checks(ui, s) {
                    self.popup = None;
                    self.go_to(Page::VrChat, None);
                    self.focus_address = true;
                }
                Next::Stay
            }
            Kind::TurnOnOsc => {
                widgets::heading(ui, "Turn on OSC in VRChat");
                widgets::paragraph(ui, "VRChat needs OSC to receive messages from Blurb.");
                for step in ["1.  Open the Action Menu.", "2.  Choose Options, then OSC.", "3.  Choose Enabled."] {
                    widgets::paragraph(ui, step);
                }
                foot(ui, |ui| {
                    let start = button(ui, "Start sending");
                    let cancel = right(ui, |ui| button(ui, "Cancel"));
                    if start {
                        s.settings.osc_shown = Some(true);
                        self.play(s, true);
                    }
                    if start || cancel { Next::Close } else { Next::Stay }
                })
            }
            Kind::UpdateFailed => {
                widgets::heading(ui, "Update failed");
                if let update::Install::Failed(e) = update::install_status() {
                    note(ui, &e, true);
                }
                widgets::paragraph(ui, format!("Version {} is still installed.", update::Version::current()));
                foot(ui, |ui| {
                    let again = button(ui, "Try again");
                    right(ui, |ui| widgets::web_link(ui, "Releases on GitHub", RELEASES_PAGE));
                    if again {
                        update::install();
                        return Next::Close;
                    }
                    Next::Stay
                })
            }
            Kind::Notes => {
                widgets::heading(ui, "Message notes");
                let notices = self.notices(s);
                if notices.is_empty() {
                    return Next::Close;
                }
                for (i, notice) in notices.iter().enumerate() {
                    if i > 0 {
                        separator(ui);
                    }
                    note(ui, &notice.text, notice.problem);
                    if !notice.has_buttons() {
                        continue;
                    }
                    let next = ui.horizontal_wrapped(|ui| self.notice_buttons(ui, s, notice)).inner;
                    if let Some(kind) = next {
                        return Next::Open(kind);
                    }
                }
                Next::Stay
            }
        }
    }

    fn timing(&mut self, ui: &mut Ui, s: &mut Shared, id: u64) -> Next {
        let project = &mut s.project;
        let Some(clip) = project.get(id).cloned() else { return Next::Close };
        widgets::heading(ui, "Timing");
        let mut time = clip.duration;
        if form_row(ui, "Show for", |ui| ui.add(Number::new(&mut time, MIN_CLIP..=MAX_SECONDS, 0.5).unit("s"))).changed() {
            project.set_duration(id, time);
        }
        ui.add_space(4.0);
        let top = clip.layer > 0;
        let indented = |ui: &mut Ui, label: &str, value: &mut f64| {
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                widgets::form_row_wide(ui, 100.0, label, |ui| ui.add(Number::new(value, 0.0..=MAX_SECONDS, 0.5).unit("s"))).changed()
            })
            .inner
        };
        let mut moved = false;
        if widgets::radio(ui, !top, "After the previous message") {
            self.history.add_undo(project);
            project.put_in_order(id);
            moved = true;
        }
        if !top {
            let mut pause = project.pause_before(id);
            if indented(ui, "Pause before", &mut pause) {
                project.set_pause_before(id, pause);
                moved = true;
            }
        }
        if widgets::radio(ui, top, "At a set time, on top of other messages") {
            self.history.add_undo(project);
            project.put_on_top(id, clip.start);
            moved = true;
        }
        if top {
            let mut start = clip.start;
            if indented(ui, "Start at", &mut start) {
                project.put_on_top(id, start);
                moved = true;
            }
        }
        let Some(clip) = project.get(id) else { return Next::Close };
        if moved && !s.playback.playing {
            s.playback.seek(clip.start);
        }
        ui.add_space(4.0);
        let (from, to, all) = (stamp(clip.start), stamp(clip.end()), seconds(project.length));
        small_muted(ui, &format!("From {from} to {to}. All messages repeat after {all}."));
        if !s.settings.timeline && link(ui, "Open in Timing").clicked() {
            s.settings.timeline = true;
            self.selected = Some(id);
            self.timeline.reveal();
            return Next::Close;
        }
        Next::Stay
    }

    fn message_menu(&mut self, ui: &mut Ui, s: &mut Shared) -> Next {
        let Some(id) = self.selected else { return Next::Close };
        let place = s.project.place(id);
        let mut next = Next::Stay;
        if menu_row(ui, true, "Duplicate message", "Ctrl+D") {
            self.duplicate(&mut s.project);
            next = Next::Close;
        }
        for (label, key, later) in [("Move earlier", "Alt+Left", false), ("Move later", "Alt+Right", true)] {
            let can = place.is_some_and(|(at, count)| if later { at + 1 < count } else { at > 0 });
            if menu_row(ui, can, label, key) {
                self.move_message(s, later);
                next = Next::Close;
            }
        }
        separator(ui);
        if menu_row(ui, true, "Delete message", "Delete") {
            self.delete(s);
            next = Next::Close;
        }
        next
    }

    fn messages_menu(&mut self, ui: &mut Ui, s: &mut Shared) -> Next {
        let mut next = Next::Stay;
        let mut close = |clicked: bool| {
            if clicked {
                next = Next::Close;
            }
            clicked
        };
        if close(menu_row(ui, self.history.has_undo(&s.project), "Undo", "Ctrl+Z")) {
            self.undo(&mut s.project);
        }
        if close(menu_row(ui, self.history.has_redo(&s.project), "Redo", "Ctrl+Shift+Z")) {
            self.redo(&mut s.project);
        }
        separator(ui);
        if close(menu_row(ui, !s.project.clips.is_empty(), "Go to the first message", "Home")) {
            self.go_to_start(s);
        }
        if s.settings.timeline {
            // Stays open to go further.
            if menu_row(ui, true, "Zoom in", "Ctrl+scroll") {
                self.timeline.zoom(1.5);
            }
            if menu_row(ui, !self.timeline.fit, "Zoom out", "") {
                self.timeline.zoom(1.0 / 1.5);
            }
        }
        separator(ui);
        if close(menu_row(ui, !s.project.is_plain(), "Remove pauses and overlaps", "")) {
            self.history.add_undo(&s.project);
            s.project.line_up();
            self.say("Pauses and overlaps removed");
        }
        next
    }

    fn line(&mut self, ui: &mut Ui, s: &mut Shared, at: usize) -> Next {
        let lines = self.bubble.lines();
        let Some(line) = lines.get(at) else { return Next::Close };
        widgets::heading(ui, "Line options");
        let mut hide = line.hide.clone();
        let first = first_info(std::slice::from_ref(line));
        if rule_fields(ui, &mut hide, line.has_info(), first.as_deref(), &s.settings) {
            self.history.add_undo(&s.project);
            self.bubble.change_hide(&mut s.project, at, hide);
        }
        let only = lines.len() == 1;
        foot(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (label, to, can) in [("Move up", at.wrapping_sub(1), at > 0), ("Move down", at + 1, at + 1 < lines.len())] {
                if ui.add_enabled(can, Button::new(label)).clicked() {
                    self.history.add_undo(&s.project);
                    self.bubble.swap_lines(&mut s.project, at, to);
                    if let Some(popup) = &mut self.popup {
                        (popup.kind, popup.anchor) = (Kind::Part(Target::Line(to)), bubble::line_id(to));
                    }
                }
            }
            let remove = right(ui, |ui| ui.add_enabled(!only || !line.is_empty(), Button::new("Remove line")).clicked());
            if remove {
                self.history.add_undo(&s.project);
                self.bubble.remove_line(&mut s.project, at);
                self.bubble.resume();
                return Next::Close;
            }
            Next::Stay
        })
    }

    fn piece(&mut self, ui: &mut Ui, s: &mut Shared, at: usize) -> Next {
        let Some(piece) = self.bubble.piece(at).cloned() else { return Next::Close };
        let mut remove = false;
        let next = match piece {
            Piece::Text(_) => return Next::Close,
            Piece::Group(g) => {
                widgets::heading(ui, "Grouped part");
                live::sample(ui, &bubble::label(&Piece::Group(g.clone())).0);
                let mut rule = Some(g.rule.clone());
                if rule_fields(ui, &mut rule, true, first_info(&pieces::parse(&g.text)).as_deref(), &s.settings) {
                    self.history.add_undo(&s.project);
                    self.bubble.change_group(&mut s.project, at, rule);
                }
                foot(ui, |ui| remove = button(ui, "Remove live info"));
                Next::Stay
            }
            Piece::Info(info) => match template::find(&info.name) {
                Some(v) => self.info(ui, s, at, info, v, &mut remove),
                None => {
                    widgets::heading(ui, &info.name);
                    let text = "Unknown live info. VRChat shows the name. Install the missing extension or remove the live info.";
                    note(ui, text, true);
                    foot(ui, |ui| remove = button(ui, "Remove live info"));
                    Next::Stay
                }
            },
        };
        if remove {
            self.place = None;
            self.history.add_undo(&s.project);
            self.bubble.remove_piece(&mut s.project, at);
            self.bubble.resume();
            self.popup = None;
            return Next::Stay;
        }
        next
    }

    fn info(&mut self, ui: &mut Ui, s: &mut Shared, at: usize, was: Info, v: &'static VarInfo, remove: &mut bool) -> Next {
        let settings = &mut s.settings;
        let source = v.source;
        let mut info = was.clone();
        widgets::heading(ui, v.label);
        let on = settings.uses(source);
        let state = match () {
            _ if !on => format!("{} is turned off.", source.label()),
            _ if template::value(&info.expr()).is_none() => "No value".into(),
            _ if template::render(&info.text()).is_empty() => "Hidden".into(),
            _ => String::new(),
        };
        if !state.is_empty() {
            widgets::muted(ui, &state);
        }
        if !on && button(ui, &format!("Turn on {}", source.label())) {
            settings.set_uses(source, true);
        }
        ui.add_space(4.0);

        let siblings = template::of_source(source);
        if siblings.len() > 1 {
            let items = || siblings.iter().map(|o| Item::new(o.name, o.label)).collect();
            let picked = form_row(ui, "Value", |ui| dropdown(ui, "value", f32::INFINITY, v.label, &v.name, items));
            if let Some(name) = picked {
                info.name = name.to_owned();
                if template::find(name).is_none_or(|o| o.options() != v.options()) {
                    info.arg = None;
                }
            }
        }
        match v.options() {
            Options::None => {}
            Options::Zone => {
                const USUAL: &str = "Time zone of the computer";
                let name = |zone: &str| if zone.is_empty() { USUAL.to_owned() } else { zone.replace('_', " ") };
                let current = info.arg.clone().unwrap_or_default();
                let items = || std::iter::once("").chain(template::zones()).map(|z| Item::new(z.to_owned(), name(z))).collect();
                let picked = form_row(ui, "Time zone", |ui| dropdown(ui, "zone", f32::INFINITY, &name(&current), &current, items));
                if let Some(zone) = picked {
                    info.arg = Some(zone).filter(|z| !z.is_empty());
                }
            }
            Options::Place => {
                let typed = self.place.as_ref().filter(|p| p.piece == at).map(|p| p.text.clone());
                let mut text = typed.or(info.arg.clone()).unwrap_or_default();
                let usual = settings.weather_location.trim();
                let hint = if usual.is_empty() { "City from Weather" } else { usual };
                if form_row(ui, "City", |ui| ui.add(Field::new(&mut text).hint(hint))).changed() {
                    text.retain(|c| !"{}[]|\":".contains(c));
                    self.place = Some(PlaceEdit { piece: at, text, typed: Instant::now() });
                }
            }
            Options::Width => {
                let mut width = info.arg.as_ref().and_then(|a| a.parse().ok()).unwrap_or(DEFAULT_WIDTH);
                if form_row(ui, "Length", |ui| ui.add(Number::new(&mut width, 2.0..=40.0, 1.0))).changed() {
                    let width = width.round();
                    info.arg = (width != DEFAULT_WIDTH).then(|| width.to_string());
                }
            }
        }

        if self.bubble.line_hides(at) {
            small_muted(ui, "The line options hide the whole line.");
        } else {
            let label = if info.hide.is_some() { "Hide separately: on" } else { "Hide separately" };
            widgets::fold(ui, "hide", label, info.hide.is_some(), |ui| hide_fields(ui, &mut info, settings));
        }
        let mut next = Next::Stay;
        foot(ui, |ui| {
            *remove = button(ui, "Remove live info");
            if on && live::has_settings(source) && right(ui, |ui| button(ui, &format!("Set up {}", source.label()))) {
                next = Next::Open(Kind::SetUp(source));
            }
        });
        if info != was && !*remove {
            self.bubble.change_info(&mut s.project, at, info);
        }
        next
    }
}

/// What to do after a popup was drawn.
pub enum Next {
    Stay,
    Close,
    /// Something else in its place.
    Open(Kind),
    /// Its page in the settings.
    Source(Source),
}

fn area_id() -> Id {
    Id::unique("popup")
}

/// Up and down go through a menu, as they do in others.
fn menu_keys(ctx: &Context, layer: eframe::egui::LayerId) {
    let by = ctx.input_mut(|i| {
        let mut pressed = |key| i.consume_key(Modifiers::NONE, key);
        i32::from(pressed(Key::ArrowDown)) - i32::from(pressed(Key::ArrowUp))
    });
    if by == 0 {
        return;
    }
    let all: Vec<_> = ctx.viewport(|v| {
        let all = v.this_pass.widgets.get_layer(layer);
        all.filter(|w| w.enabled && w.sense.is_focusable()).map(|w| w.id).collect()
    });
    let now = ctx.memory(|m| m.focused()).and_then(|id| all.iter().position(|&w| w == id));
    let to = match now {
        Some(at) => (at as i32 + by).rem_euclid(all.len() as i32) as usize,
        None if by < 0 => all.len().saturating_sub(1),
        None => 0,
    };
    if let Some(&id) = all.get(to) {
        ctx.memory_mut(|m| m.request_focus(id));
    }
}

/// The buttons at the bottom.
fn foot<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(8.0);
    ui.horizontal(content).inner
}

/// The rest of a row, from its right end.
pub fn right<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    let size = Vec2::new(ui.available_width(), CONTROL);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), content).inner
}

fn first_info(lines: &[pieces::Line]) -> Option<String> {
    lines.iter().flat_map(pieces::Line::chips).find_map(|p| match p {
        Piece::Info(i) => Some(i.expr()),
        Piece::Group(g) => first_info(&pieces::parse(&g.text)),
        Piece::Text(_) => None,
    })
}

/// When something hides. `can_empty` says whether it has something that may be empty, and `first` what a new condition
/// looks at. Returns whether it changed.
fn rule_fields(ui: &mut Ui, hide: &mut Option<Rule>, can_empty: bool, first: Option<&str>, settings: &Settings) -> bool {
    #[derive(Clone, Copy, PartialEq)]
    enum When {
        Never,
        Empty,
        If,
    }
    let was = hide.clone();
    let (now, label) = match hide {
        None => (When::Never, "Never"),
        Some(None) => (When::Empty, "When empty"),
        Some(Some(_)) => (When::If, "On a condition"),
    };
    let items = || {
        let empty = can_empty.then(|| Item::new(When::Empty, "When empty"));
        std::iter::once(Item::new(When::Never, "Never")).chain(empty).chain([Item::new(When::If, "On a condition")]).collect()
    };
    match form_row(ui, "Hide", |ui| dropdown(ui, "hide", f32::INFINITY, label, &now, items)) {
        Some(When::Never) => *hide = None,
        Some(When::Empty) => *hide = Some(None),
        Some(When::If) => *hide = Some(Some(Condition::new(first.unwrap_or("Time"), Test::Above))),
        None => {}
    }
    if let Some(Some(condition)) = hide {
        condition_fields(ui, condition, settings);
    }
    *hide != was
}

fn condition_fields(ui: &mut Ui, condition: &mut Condition, settings: &Settings) {
    let (name, arg) = condition.expr.split_once('|').map_or((condition.expr.trim(), None), |(n, a)| (n.trim(), Some(a)));
    let name = name.to_owned();
    let known = template::find(&name);
    let mut shown = known.map_or(name.clone(), |v| v.label.to_owned());
    if let Some(arg) = arg {
        shown += &format!(" \u{b7} {}", arg.rsplit('/').next().unwrap_or(arg).replace('_', " "));
    }
    let items = || {
        let used = live::sources().into_iter().filter(|&s| settings.uses(s) || known.is_some_and(|v| v.source == s));
        let mut out = Vec::new();
        for source in used {
            out.push(Item::group(source.label()));
            out.extend(template::of_source(source).into_iter().map(|v| Item::new(v.name.to_owned(), v.label)));
        }
        out
    };
    if let Some(picked) = form_row(ui, "If", |ui| dropdown(ui, "if", f32::INFINITY, &shown, &name, items)) {
        condition.expr = picked;
        condition.value.clear();
    }
    form_row(ui, "", |ui| {
        let compares = condition.test.compares();
        let width = if compares { ui.available_width() - 92.0 } else { f32::INFINITY };
        let expr = condition.expr.clone();
        let items = || Test::ALL.into_iter().map(|t| Item::new(t, t.label(&expr))).collect();
        if let Some(test) = dropdown(ui, "test", width, condition.test.label(&expr), &condition.test, items) {
            condition.test = test;
        }
        if compares {
            let now = condition.now().unwrap_or_default();
            if ui.add(Field::new(&mut condition.value).hint(&now).width(84.0)).changed() {
                condition.clean();
            }
        }
    });
    let source = template::find(condition.expr.split('|').next().unwrap_or_default().trim()).map(|v| v.source);
    let text = match (source, condition.now()) {
        (None, _) => "Unknown live info. Blurb can’t check the condition.".to_owned(),
        (Some(s), _) if !extensions::on(s) => format!("{} is turned off.", s.label()),
        (_, now) => {
            let now = now.map_or("No value".into(), |now| format!("Current value: {now}"));
            now + match () {
                _ if condition.unfinished() => ". Enter a value to compare.",
                _ if condition.met() => ". Hidden.",
                _ => ". Visible.",
            }
        }
    };
    small_muted(ui, &text);
}

/// When live info hides by itself, and which text goes with it.
fn hide_fields(ui: &mut Ui, info: &mut Info, settings: &Settings) {
    let mut rule = info.hide.as_ref().map(|h| h.condition.clone());
    let own = Info { hide: None, ..info.clone() }.expr();
    if rule_fields(ui, &mut rule, true, Some(&own), settings) {
        info.hide = rule.map(|condition| Hide { condition, ..info.hide.take().unwrap_or_default() });
    }
    let Some(Hide { before, after, .. }) = &mut info.hide else { return };
    for (label, text) in [("Text before", before), ("Text after", after)] {
        if form_row(ui, label, |ui| ui.add(Field::new(text).hint("Also hidden"))).changed() {
            // These would end it early.
            for marks in ["[[", "]]", "{{", "}}"] {
                *text = text.replace(marks, "");
            }
        }
    }
}

