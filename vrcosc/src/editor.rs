//! Writing one message: its lines, each made of text to type and live info to click or drag, and how the result reads
//! in VRChat.

use crate::extensions;
use crate::messages::{Icon, icon};
use crate::model::{MAX_CHARS, MAX_LINES, MIN_CLIP, Project, Settings};
use crate::palette::Palette;
use crate::piece_editor::Target;
use crate::pieces::{self, Info, Line, Piece};
use crate::template::{self, Source, Token};
use crate::theme::{self, mix};
use eframe::egui::{
    self, Align, Button, Color32, CursorIcon, DragValue, FontId, Frame, Id, Key, Layout, Margin, Modifiers, Popup, Pos2, Rect,
    Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, UiBuilder, Vec2,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat, TextWrapping},
};
use std::sync::Arc;

/// Height of a piece.
const PIECE: f32 = 28.0;
const TEXT_SIZE: f32 = 16.0;

/// The message being written, taken apart. It's read again when the message changes in another way, like undo.
#[derive(Default)]
pub struct Editor {
    /// Start typing at the end of the message on the next frame.
    pub focus: bool,
    clip: Option<u64>,
    saved: String,
    lines: Vec<Line>,
    /// The text to go on typing in: its line, its place there, and the cursor in characters.
    go: Option<(usize, usize, usize)>,
    /// The line that was used last, where live info from the dialog goes.
    line: usize,
    /// The live info being dragged: its line and its place there.
    drag: Option<(usize, usize)>,
    /// The menu to add something shows the emoji.
    emoji: bool,
}

pub enum Action {
    Delete,
    Duplicate,
    LiveInfo,
    /// Change live info, or when something hides.
    Edit(Target),
    /// Show what this needs to work.
    SetUp(Source),
}

/// What was done to the lines, for after they're drawn.
enum Edit {
    /// Break the line at the cursor.
    Split(usize, usize, usize),
    /// Backspace at the start of a text.
    Back(usize, usize),
    /// Go to the text before or after this one.
    Left(usize, usize),
    Right(usize, usize),
    /// Go on typing at the end of a line.
    Type(usize),
    Emoji(usize, String),
    Remove(usize),
    /// Something was typed that has to be read again.
    Read(usize),
}

/// Everything you can do to a message besides writing it. Also the right-click menu on the timeline.
pub fn options(ui: &mut egui::Ui, project: &mut Project, id: u64) -> Option<Action> {
    let (lo, hi) = project.neighbour_bounds(id);
    let clip = project.get_mut(id)?;
    ui.horizontal(|ui| {
        ui.label(RichText::new("From").color(theme::MUTED));
        let latest = (hi - clip.duration).max(lo);
        ui.add(DragValue::new(&mut clip.start).range(lo..=latest).speed(0.05).max_decimals(2).suffix(" s"));
        ui.label(RichText::new("for").color(theme::MUTED));
        let longest = (hi - clip.start).max(MIN_CLIP);
        ui.add(DragValue::new(&mut clip.duration).range(MIN_CLIP..=longest).speed(0.05).max_decimals(2).suffix(" s"));
    });
    ui.separator();
    let mut action = None;
    if theme::menu_item(ui, true, "Duplicate", "Ctrl+D") {
        action = Some(Action::Duplicate);
    }
    if theme::menu_item(ui, true, "Delete", "Del") {
        action = Some(Action::Delete);
    }
    action
}

/// Why a source has nothing to show.
fn missing(source: Source, settings: &Settings) -> String {
    if !settings.uses(source) {
        return format!("{} is turned off.", source.label());
    }
    let why = match source {
        Source::Music => "No song is playing.",
        Source::Weather if settings.weather_location.trim().is_empty() => "The weather needs your city.",
        Source::Weather => "There's no weather yet.",
        Source::Heart => "There's no heart rate yet.",
        Source::Trackers => "No SlimeVR trackers found.",
        Source::Headset => "There's no headset battery yet.",
        Source::Time | Source::Computer => "Your computer doesn't report all of this.",
        Source::Custom(id) => match extensions::report(id) {
            Some(r) if r.error.is_some() => return format!("{} has a problem.", source.label()),
            _ => return format!("{} has nothing to show right now.", source.label()),
        },
    };
    why.to_owned()
}

/// What a piece of live info says, and its colour.
fn label(ui: &egui::Ui, piece: &Piece, width: f32) -> (Arc<egui::Galley>, Color32) {
    let mut job = LayoutJob::default();
    let color = match piece {
        Piece::Info(info) => info_label(info, &mut job),
        Piece::Group(g) => {
            for (i, line) in pieces::parse(&g.text).iter().enumerate() {
                if i > 0 {
                    job.append(" / ", 0.0, format(theme::MUTED));
                }
                for piece in &line.pieces {
                    match piece {
                        Piece::Text(t) => job.append(t, 0.0, format(theme::TEXT)),
                        Piece::Info(info) => _ = info_label(info, &mut job),
                        Piece::Group(g) => job.append(&g.text, 0.0, format(theme::TEXT)),
                    }
                }
            }
            theme::MUTED
        }
        Piece::Text(_) => theme::TEXT,
    };
    job.wrap = TextWrapping::truncate_at_width(width.max(40.0));
    (ui.painter().layout_job(job), color)
}

fn format(color: Color32) -> TextFormat {
    TextFormat::simple(FontId::proportional(14.0), color)
}

fn info_label(info: &Info, job: &mut LayoutJob) -> Color32 {
    let known = template::find(&info.name);
    let works = known.is_some() && template::exists(&info.expr());
    let color = match known {
        Some(v) if works && !extensions::on(v.source) => theme::MUTED,
        Some(v) if works => theme::source(v.source),
        _ => theme::WARN,
    };
    let around = info.hide.clone().unwrap_or_default();
    job.append(&around.before, 0.0, format(theme::TEXT));
    job.append(known.map_or(info.name.as_str(), |v| v.short()), 0.0, format(color));
    if let Some(arg) = &info.arg {
        let arg = arg.rsplit('/').next().unwrap_or(arg).replace('_', " ");
        job.append(&format!(" \u{b7} {arg}"), 0.0, format(mix(color, theme::WELL, 0.25)));
    }
    if !works {
        job.append("?", 0.0, format(color));
    }
    job.append(&around.after, 0.0, format(theme::TEXT));
    color
}

/// What live info says when the pointer is on it.
fn hint(ui: &mut egui::Ui, piece: &Piece) {
    let rule = match piece {
        Piece::Text(_) => return,
        Piece::Group(g) => {
            ui.label("This part hides together.");
            g.rule.clone()
        }
        Piece::Info(info) => {
            ui.label(match template::find(&info.name) {
                None => "vrcosc doesn't know this one".into(),
                Some(v) if !extensions::on(v.source) => format!("{} is turned off", v.source.label()),
                Some(v) => {
                    let now = template::value(&info.expr()).unwrap_or_else(|| "nothing right now".into());
                    format!("{}: {now}", v.label)
                }
            });
            info.hide.clone().and_then(|h| h.condition)
        }
    };
    if let Some(condition) = rule {
        ui.label(format!("Hides if {}", condition.describe()));
    }
    ui.label(RichText::new("Click to change it, drag to move it").small().color(theme::MUTED));
}

/// Draw live info, which is a box to click and drag.
fn chip(ui: &mut egui::Ui, piece: &Piece) -> Response {
    let (text, color) = label(ui, piece, (ui.max_rect().width() - 24.0).min(340.0));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(text.size().x + 18.0, PIECE), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text.text()));
    let over = resp.hovered() || resp.has_focus();
    ui.painter().rect_filled(rect, 7.0, mix(theme::WELL, color, if over { 0.36 } else { 0.22 }));
    // An outline for the ones that hide.
    if resp.has_focus() || !matches!(piece, Piece::Info(Info { hide: None, .. })) {
        ui.painter().rect_stroke(rect, 7.0, Stroke::new(1.0, mix(theme::WELL, color, 0.6)), StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - text.size() / 2.0, text, theme::TEXT);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Where something dropped at `at` goes: a line, the place in it, and a mark to draw there.
fn drop_place(rects: &[(usize, usize, Rect)], rows: &[Rect], at: Pos2) -> Option<(usize, usize, Rect)> {
    let off = |r: egui::Rangef| (r.min - at.y).max(at.y - r.max).max(0.0);
    let line = (0..rows.len()).min_by(|&a, &b| off(rows[a].y_range()).total_cmp(&off(rows[b].y_range())))?;
    let own: Vec<_> = rects.iter().filter(|r| r.0 == line).collect();
    // A long line takes several rows.
    let row = own.iter().map(|r| r.2.y_range()).min_by(|a, b| off(*a).total_cmp(&off(*b)))?;
    let before = |r: &Rect| r.center().y < row.min || (row.contains(r.center().y) && r.center().x < at.x);
    let place = own.iter().filter(|r| before(&r.2)).count();
    let in_row = |r: &&&(usize, usize, Rect)| row.contains(r.2.center().y);
    let x = match own.get(place).filter(|r| in_row(&r)) {
        Some(next) => next.2.min.x - 2.0,
        None => own.get(place.checked_sub(1)?)?.2.max.x + 2.0,
    };
    Some((line, place, Rect::from_x_y_ranges(x - 1.0..=x + 1.0, row)))
}

impl Editor {
    /// Take the message apart if it isn't the one that's here.
    fn read(&mut self, clip: u64, text: &str) {
        if self.clip != Some(clip) {
            self.line = usize::MAX;
        } else if self.saved == text && !self.lines.is_empty() {
            return;
        }
        self.clip = Some(clip);
        self.saved = text.to_owned();
        self.lines = pieces::parse(text);
        self.go = None;
        self.drag = None;
        self.line = self.line.min(self.lines.len() - 1);
    }

    fn write(&mut self, text: &mut String) {
        let new = pieces::to_text(&self.lines);
        if new != self.saved {
            self.saved = new.clone();
            *text = new;
        }
    }

    /// Add live info to the line that was used last, and go on typing after it.
    pub fn insert(&mut self, project: &mut Project, clip: u64, live_info: &str) {
        let Some(c) = project.get_mut(clip) else { return };
        self.read(clip, &c.text);
        let line = self.line.min(self.lines.len() - 1);
        for piece in pieces::parse(live_info).remove(0).pieces {
            self.lines[line].add_info(piece);
        }
        self.type_at_end(line);
        self.write(&mut c.text);
    }

    /// Whether the cursor is in the message.
    pub fn typing(&self, ctx: &egui::Context) -> bool {
        let focused = ctx.memory(|m| m.focused());
        self.clip.is_some_and(|clip| self.texts().any(|(l, p)| focused == Some(text_id(clip, l, p))))
    }

    fn type_at_end(&mut self, line: usize) {
        let Some(l) = self.lines.get_mut(line) else { return };
        if !matches!(l.pieces.last(), Some(Piece::Text(_))) {
            l.pieces.push(Piece::Text(String::new()));
        }
        let last = l.pieces.len() - 1;
        self.go_to(line, last, usize::MAX);
    }

    fn go_to(&mut self, line: usize, place: usize, cursor: usize) {
        if let Some(Piece::Text(t)) = self.lines.get(line).and_then(|l| l.pieces.get(place)) {
            self.go = Some((line, place, cursor.min(t.chars().count())));
            self.line = line;
        }
    }

    /// Join a line's text, and go on at `cursor` characters from the start of it, counting live info as none.
    fn tidy_at(&mut self, line: usize, cursor: usize) {
        self.lines[line].tidy();
        let mut left = cursor;
        let mut place = None;
        for (i, piece) in self.lines[line].pieces.iter().enumerate() {
            if let Piece::Text(t) = piece {
                let count = t.chars().count();
                if left <= count {
                    place = Some((i, left));
                    break;
                }
                left -= count;
            }
        }
        match place {
            Some((i, at)) => self.go_to(line, i, at),
            None => self.type_at_end(line),
        }
    }

    fn chars_before(&self, line: usize, place: usize) -> usize {
        let count = |p: &Piece| if let Piece::Text(t) = p { t.chars().count() } else { 0 };
        self.lines[line].pieces[..place].iter().map(count).sum()
    }

    fn apply(&mut self, edit: Edit) {
        match edit {
            Edit::Split(l, p, at) => {
                let Piece::Text(t) = &mut self.lines[l].pieces[p] else { return };
                let byte = t.char_indices().nth(at).map_or(t.len(), |(b, _)| b);
                let after = Piece::Text(t.split_off(byte));
                let mut rest = self.lines[l].pieces.split_off(p + 1);
                rest.insert(0, after);
                self.lines.insert(l + 1, Line { hide: None, pieces: rest });
                self.lines[l].tidy();
                if !matches!(self.lines[l + 1].pieces.first(), Some(Piece::Text(t)) if !t.is_empty()) {
                    // Stays while it's typed in, so the cursor is before what follows.
                    self.go_to(l + 1, 0, 0);
                } else {
                    self.tidy_at(l + 1, 0);
                }
            }
            Edit::Back(l, 0) if l > 0 => {
                let cursor = self.chars_before(l - 1, self.lines[l - 1].pieces.len());
                let ends_with_info = !matches!(self.lines[l - 1].pieces.last(), Some(Piece::Text(t)) if !t.is_empty());
                let line = self.lines.remove(l);
                let place = self.lines[l - 1].pieces.len();
                self.lines[l - 1].pieces.extend(line.pieces);
                if ends_with_info {
                    self.go_to(l - 1, place, 0);
                } else {
                    self.tidy_at(l - 1, cursor);
                }
            }
            Edit::Back(l, p) if p > 0 => {
                let cursor = self.chars_before(l, p);
                self.lines[l].pieces.remove(p - 1);
                if p >= 2 && matches!(self.lines[l].pieces[p - 2], Piece::Text(_)) {
                    self.tidy_at(l, cursor);
                } else {
                    self.go_to(l, p - 1, 0);
                }
            }
            Edit::Back(..) => {}
            Edit::Left(l, p) => {
                let before = |&(i, j): &(usize, usize)| (i, j) < (l, p);
                let last = self.texts().filter(before).last();
                if let Some((l, p)) = last {
                    self.go_to(l, p, usize::MAX);
                }
            }
            Edit::Right(l, p) => {
                let next = self.texts().find(|&at| at > (l, p));
                if let Some((l, p)) = next {
                    self.go_to(l, p, 0);
                }
            }
            Edit::Type(l) => self.type_at_end(l),
            Edit::Emoji(l, emoji) => {
                match self.lines[l].pieces.last_mut() {
                    Some(Piece::Text(t)) => t.push_str(&emoji),
                    _ => self.lines[l].pieces.push(Piece::Text(emoji)),
                }
                self.line = l;
            }
            Edit::Remove(l) => {
                self.lines.remove(l);
                self.line = l.min(self.lines.len() - 1);
            }
            Edit::Read(l) => {
                let after = self.lines.len() - l;
                self.lines = pieces::parse(&pieces::to_text(&self.lines));
                self.type_at_end(self.lines.len().saturating_sub(after));
            }
        }
    }

    /// Every text there is, as its line and place.
    fn texts(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let of = |(l, line): (usize, &'_ Line)| -> Vec<(usize, usize)> {
            line.pieces.iter().enumerate().filter(|(_, p)| matches!(p, Piece::Text(_))).map(|(p, _)| (l, p)).collect()
        };
        self.lines.iter().enumerate().flat_map(of)
    }

    /// Move live info to another place, counted before it's taken out.
    fn move_piece(&mut self, (l, p): (usize, usize), (to, mut place): (usize, usize)) {
        if (to, place) == (l, p) || (to, place) == (l, p + 1) {
            return;
        }
        let piece = self.lines[l].pieces.remove(p);
        if to == l && place > p {
            place -= 1;
        }
        // Only the space between what's left on both sides stays.
        let rest = &mut self.lines[l].pieces;
        let space_before = p == 0 || matches!(&rest[p - 1], Piece::Text(t) if t.ends_with(' '));
        if p == rest.len() {
            if let Some(Piece::Text(before)) = rest.last_mut() {
                before.truncate(before.trim_end_matches(' ').len());
            }
        } else if let Piece::Text(after) = &mut rest[p]
            && space_before
            && after.starts_with(' ')
        {
            after.remove(0);
        }
        self.line = to;
        if place >= self.lines[to].pieces.len() {
            self.lines[to].add_info(piece);
            self.lines[l].tidy();
            return;
        }
        let pieces = &mut self.lines[to].pieces;
        let info = |p: Option<&Piece>| p.is_some_and(|p| !matches!(p, Piece::Text(_)));
        let (before, after) = (place > 0 && info(pieces.get(place - 1)), info(pieces.get(place)));
        // Never right against other live info.
        let space = |wanted: bool| wanted.then(|| Piece::Text(" ".into()));
        pieces.splice(place..place, space(before).into_iter().chain([piece]).chain(space(after)));
        self.lines[l].tidy();
        self.lines[to].tidy();
    }

    /// `number` is the message's place in the list, or `None` with the timeline, which has the message's options in a
    /// menu here. `on_stage` is the text the preview shows, so it isn't repeated.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        settings: &mut Settings,
        palette: &mut Palette,
        id: u64,
        number: Option<usize>,
        on_stage: &str,
    ) -> Option<Action> {
        if let Some(number) = number {
            ui.label(RichText::new(format!("Write message {number}")).font(theme::medium(14.0)));
        }
        // A long message scrolls, so what's under it stays in view.
        let height = (ui.available_height() - 66.0).max(84.0);
        let clip = project.get_mut(id)?;
        self.read(id, &clip.text);
        let mut action = ScrollArea::vertical().id_salt(("lines", id)).max_height(height).show(ui, |ui| self.show_lines(ui, id, palette)).inner;
        self.write(&mut clip.text);

        let rendered = template::render(&clip.text);
        let kept = template::clamp_to_chatbox(&rendered);
        let (chars, lines) = (rendered.chars().count(), rendered.lines().count());
        let over = chars > MAX_CHARS || lines > MAX_LINES;
        let text = clip.text.clone();

        ui.horizontal(|ui| {
            if ui.add_enabled(self.lines.len() < MAX_LINES, Button::new("Add line")).on_hover_text("Or press Enter while typing").clicked() {
                self.lines.push(Line::default());
                self.type_at_end(self.lines.len() - 1);
                if let Some(c) = project.get_mut(id) {
                    self.write(&mut c.text);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if number.is_none() {
                    let button = ui.button("Options");
                    let picked = theme::menu(Popup::from_toggle_button_response(&button)).show(|ui| options(ui, project, id));
                    action = picked.and_then(|r| r.inner).or(action.take());
                }
                let mut count = format!("{chars} of {MAX_CHARS} characters");
                if lines + 1 >= MAX_LINES {
                    count += &format!(", {lines} of {MAX_LINES} lines");
                }
                ui.label(RichText::new(count).small().color(if over { theme::WARN } else { theme::MUTED }));
            });
        });

        ScrollArea::vertical().id_salt("result").auto_shrink([false, false]).show(ui, |ui| {
            for source in without_data(&text) {
                ui.horizontal_wrapped(|ui| {
                    let hide = template::hide_missing(&text, source);
                    let mut why = missing(source, settings);
                    if hide.is_none() {
                        why += " That part stays hidden until there is.";
                    }
                    ui.label(RichText::new(why).small().color(theme::WARN));
                    let off = !settings.uses(source);
                    let label = if off { "Turn on" } else { "Set up" };
                    if (off || source != Source::Computer) && ui.small_button(label).clicked() {
                        settings.set_uses(source, true);
                        if !matches!(source, Source::Time | Source::Computer) {
                            action = Some(Action::SetUp(source));
                        }
                    }
                    if let Some(hidden) = hide
                        && ui.small_button("Hide this line when empty").clicked()
                        && let Some(c) = project.get_mut(id)
                    {
                        c.text = hidden;
                    }
                });
            }
            // Only when the preview shows something else, or part of it gets lost.
            if rendered.trim().is_empty() || (kept == on_stage && !over) {
                return;
            }
            let title = if over { "VRChat cuts off the crossed-out part" } else { "This message will say" };
            ui.label(RichText::new(title).small().color(if over { theme::WARN } else { theme::MUTED }));
            Frame::new().fill(theme::BUBBLE).corner_radius(12.0).inner_margin(Margin::symmetric(16, 9)).show(ui, |ui| {
                let mut job = LayoutJob::default();
                let format = |color| TextFormat::simple(FontId::proportional(15.0), color);
                job.append(&kept, 0.0, format(Color32::WHITE));
                let mut cut = format(theme::WARN);
                cut.strikethrough = Stroke::new(1.0, theme::WARN);
                job.append(rendered.strip_prefix(kept.as_str()).unwrap_or_default(), 0.0, cut);
                ui.label(job);
            });
        });
        action
    }

    fn show_lines(&mut self, ui: &mut egui::Ui, clip: u64, palette: &mut Palette) -> Option<Action> {
        ui.spacing_mut().item_spacing.y = 4.0;
        if std::mem::take(&mut self.focus) {
            let last = self.lines.len() - 1;
            if self.lines[last].is_empty() || matches!(self.lines[last].pieces.last(), Some(Piece::Text(_))) {
                self.type_at_end(last);
            }
        }
        let (mut action, mut edit) = (None, None);
        let (mut rects, mut rows) = (Vec::new(), Vec::new());
        let only = self.lines.len() == 1;
        for l in 0..self.lines.len() {
            let line = Frame::new().fill(theme::WELL).corner_radius(theme::RADIUS).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
                ui.push_id(("line", clip, l), |ui| {
                    ui.horizontal_top(|ui| self.show_line(ui, clip, l, only, palette, &mut rects, &mut edit)).inner
                })
                .inner
            });
            rows.push(line.response.rect);
            action = line.inner.or(action);
        }
        self.show_drag(ui, &rects, &rows);

        // What was asked for is done now, unless an edit asks for something else.
        self.go = None;
        if let Some(edit) = edit {
            self.apply(edit);
            ui.ctx().request_repaint();
        }
        if self.go.is_none() && self.drag.is_none() {
            // Text that was left empty goes away.
            for (l, line) in self.lines.iter_mut().enumerate() {
                let typing = (0..line.pieces.len()).any(|p| ui.memory(|m| m.has_focus(text_id(clip, l, p))));
                if !typing && line.pieces.len() > 1 {
                    line.tidy();
                }
            }
        }
        action
    }

    fn show_line(
        &mut self,
        ui: &mut egui::Ui,
        clip: u64,
        l: usize,
        only: bool,
        palette: &mut Palette,
        rects: &mut Vec<(usize, usize, Rect)>,
        edit: &mut Option<Edit>,
    ) -> Option<Action> {
        let mut action = None;
        if self.lines[l].pieces.is_empty() {
            self.lines[l].pieces.push(Piece::Text(String::new()));
        }
        let empty = self.lines[l].is_empty();
        let hides = match &self.lines[l].hide {
            None => "Hide\u{2026}".into(),
            Some(None) => "Hides when empty".into(),
            Some(Some(c)) => format!("Hides if {}", c.describe()),
        };
        let mut job = LayoutJob::simple(hides.clone(), FontId::proportional(12.0), theme::MUTED, f32::INFINITY);
        job.wrap = TextWrapping::truncate_at_width(190.0);
        let hides_text = ui.painter().layout_job(job);
        let hide_width = if empty && self.lines[l].hide.is_none() { 0.0 } else { hides_text.size().x + 30.0 };
        let room = (ui.available_width() - hide_width - if only { 0.0 } else { 34.0 }).max(120.0);

        // A click next to the pieces goes on typing at the end.
        let wrapped = UiBuilder::new()
            .sense(Sense::click())
            .max_rect(Rect::from_min_size(ui.cursor().min, Vec2::new(room, PIECE)))
            .layout(Layout::left_to_right(Align::Center).with_main_wrap(true));
        let area = ui.scope_builder(wrapped, |ui| {
            ui.set_min_size(Vec2::new(room, PIECE));
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            let mut chips = 0;
            for p in 0..self.lines[l].pieces.len() {
                let rect = if let Piece::Text(_) = &self.lines[l].pieces[p] {
                    self.show_text(ui, clip, (l, p), edit)
                } else {
                    let resp = chip(ui, &self.lines[l].pieces[p]);
                    if resp.clicked() {
                        action = Some(Action::Edit(Target::Chip(l, chips)));
                    }
                    if resp.drag_started() {
                        self.drag = Some((l, p));
                    }
                    chips += 1;
                    let rect = resp.rect;
                    if self.drag.is_none() {
                        resp.on_hover_ui(|ui| hint(ui, &self.lines[l].pieces[p]));
                    }
                    rect
                };
                rects.push((l, p, rect));
            }
            self.add_menu(ui, l, palette, edit).or(action.take())
        });
        action = area.inner;
        if area.response.clicked() && edit.is_none() {
            *edit = Some(Edit::Type(l));
        }

        if hide_width > 0.0 {
            let set = self.lines[l].hide.is_some();
            let text = RichText::new(hides.clone()).small().color(if set { theme::SKY } else { theme::MUTED });
            let button = Button::new(text).truncate().frame_when_inactive(set);
            let button = ui.add_sized(Vec2::new(hide_width - 8.0, PIECE), button);
            let tip = if set { hides + ". Click to change it" } else { "Choose when to leave this line out".into() };
            if button.on_hover_text(tip).clicked() {
                action = Some(Action::Edit(Target::Line(l)));
            }
        }
        if !only {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if icon(ui, Icon::Delete, true, "Remove this line").clicked() {
                    *edit = Some(Edit::Remove(l));
                }
            });
        }
        action
    }

    /// The button at the end of a line that adds something to it.
    fn add_menu(&mut self, ui: &mut egui::Ui, l: usize, palette: &mut Palette, edit: &mut Option<Edit>) -> Option<Action> {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(PIECE), Sense::hover());
        // The same one when pieces are added before it, so its menu stays open.
        let button = ui.interact(rect, Id::unique(("add to line", self.clip, l)), Sense::click());
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Add to this line"));
        let over = button.hovered() || button.has_focus();
        ui.painter().rect_filled(rect, 7.0, if over { theme::RAISED_HOVER } else { theme::RAISED });
        let (c, stroke) = (rect.center(), Stroke::new(1.5, if over { Color32::WHITE } else { theme::TEXT }));
        ui.painter().hline(c.x - 5.0..=c.x + 5.0, c.y, stroke);
        ui.painter().vline(c.x, c.y - 5.0..=c.y + 5.0, stroke);
        let button = button.on_hover_text("Add live info, emoji or text");
        if button.clicked() {
            self.emoji = false;
        }
        let mut action = None;
        theme::menu(Popup::from_toggle_button_response(&button)).width(if self.emoji { 400.0 } else { 170.0 }).layout(Layout::top_down(Align::Min).with_cross_justify(!self.emoji)).show(|ui| {
            if self.emoji {
                ui.set_width(400.0);
                ui.set_height(270.0);
                // They often come in twos and threes, so this stays open.
                if let Some(emoji) = palette.emoji(ui) {
                    *edit = Some(Edit::Emoji(l, emoji));
                }
                return;
            }
            ui.set_width(170.0);
            if theme::menu_item(ui, true, "Live info\u{2026}", "") {
                self.line = l;
                action = Some(Action::LiveInfo);
            }
            if ui.add(Button::new("Emoji\u{2026}").shortcut_text("").frame_when_inactive(false)).clicked() {
                // The menu stays open, and shows them instead.
                self.emoji = true;
            }
            if theme::menu_item(ui, true, "Text", "") {
                *edit = Some(Edit::Type(l));
            }
        });
        action
    }

    fn show_text(&mut self, ui: &mut egui::Ui, clip: u64, (l, p): (usize, usize), edit: &mut Option<Edit>) -> Rect {
        let id = text_id(clip, l, p);
        let ctx = ui.ctx().clone();
        let alone = self.lines[l].pieces.len() == 1;
        let count = self.lines.len();
        let first = count == 1;
        let Piece::Text(text) = &mut self.lines[l].pieces[p] else { return Rect::NOTHING };

        let go = self.go.filter(|g| (g.0, g.1) == (l, p));
        if let Some((.., cursor)) = go {
            let mut state = egui::text_edit::TextEditState::default();
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(cursor))));
            state.store(&ctx, id);
        }
        let mut typing = ctx.memory(|m| m.has_focus(id));
        if typing {
            let range = TextEdit::load_state(&ctx, id).and_then(|s| s.cursor.char_range());
            let cursor = range.filter(|r| r.is_empty()).map(|r| r.primary.index.0);
            let key = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
            let end = text.chars().count();
            let asked = match cursor {
                Some(at) if key(Key::Enter) => Some(Edit::Split(l, p, at)),
                Some(0) if (l, p) != (0, 0) && key(Key::Backspace) => Some(Edit::Back(l, p)),
                Some(0) if key(Key::ArrowLeft) => Some(Edit::Left(l, p)),
                Some(at) if at == end && key(Key::ArrowRight) => Some(Edit::Right(l, p)),
                _ => None,
            };
            if asked.is_some() {
                *edit = asked;
                ctx.memory_mut(|m| m.surrender_focus(id));
                typing = false;
            }
        }

        let hint = match (alone, first) {
            (true, true) => "Type here, or press + for live info",
            (true, _) => "Type here, or press +",
            _ => "",
        };
        let font = FontId::proportional(TEXT_SIZE);
        let shown = if text.is_empty() { hint } else { text.as_str() };
        let wanted = ui.painter().layout_no_wrap(shown.to_owned(), font.clone(), theme::TEXT).size().x + 3.0;
        // Only a space is hard to see, and to click.
        let space = !text.is_empty() && text.trim().is_empty();
        let wanted = if space || text.is_empty() { wanted.max(14.0) } else { wanted };
        let full = ui.max_rect().width() - 14.0;
        let width = wanted.min(full - if alone { 34.0 } else { 0.0 });
        if width + 14.0 > ui.available_size_before_wrap().x {
            ui.end_row();
        }
        let fill = if alone { Color32::TRANSPARENT } else { mix(theme::WELL, theme::RAISED, 0.75) };
        // One row is exactly as high as the other pieces.
        let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
            let mut job = LayoutJob::simple(buf.as_str().to_owned(), font.clone(), theme::TEXT, wrap);
            job.sections.iter_mut().for_each(|s| s.format.line_height = Some(PIECE));
            ui.painter().layout_job(job)
        };
        let rows = layouter(ui, text, width).rows.len().max(1);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width + 14.0, PIECE * rows as f32), Sense::hover());
        ui.painter().rect_filled(rect, 7.0, fill);
        let inside = UiBuilder::new().max_rect(rect.shrink2(Vec2::new(7.0, 0.0))).layout(Layout::top_down(Align::Min));
        let field = TextEdit::multiline(text).id(id).font(font.clone()).frame(Frame::NONE).margin(Margin::ZERO);
        let field = field.hint_text(hint).desired_rows(1).desired_width(width).clip_text(false).layouter(&mut layouter);
        let out = field.show(&mut ui.new_child(inside));
        if go.is_some() {
            out.response.request_focus();
            ui.scroll_to_rect(rect.expand(6.0), None);
            typing = true;
        }
        if out.response.gained_focus() && go.is_none() {
            // What was typed in another text with this place isn't something to undo here.
            let mut state = out.state.clone();
            state.clear_undoer();
            state.store(&ctx, id);
        }
        if typing || out.response.has_focus() {
            self.line = l;
            ui.painter().rect_stroke(rect, 7.0, Stroke::new(1.0, theme::SKY), StrokeKind::Inside);
        } else if space {
            // The usual sign for a space.
            let (y, x) = (rect.center().y + 5.0, rect.center().x);
            let points = [(x - 4.0, y - 3.0), (x - 4.0, y), (x + 4.0, y), (x + 4.0, y - 3.0)];
            ui.painter().line(points.map(|(x, y)| Pos2::new(x, y)).to_vec(), Stroke::new(1.0, theme::MUTED));
        }
        if typing && edit.is_none() && rows == 1 {
            let pressed = |key| ctx.input(|i| i.modifiers.is_none() && i.key_pressed(key));
            if pressed(Key::ArrowUp) && l > 0 {
                *edit = Some(Edit::Type(l - 1));
            } else if pressed(Key::ArrowDown) && l + 1 < count {
                *edit = Some(Edit::Type(l + 1));
            }
        }
        // Pasted lines, and live info in its saved form.
        let finished = out.response.changed() && (text.contains('\n') || pieces::has_variable(text));
        if finished {
            *edit = Some(Edit::Read(l));
        }
        rect
    }

    fn show_drag(&mut self, ui: &egui::Ui, rects: &[(usize, usize, Rect)], rows: &[Rect]) {
        let Some((l, p)) = self.drag else { return };
        let (at, released) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.any_released() || !i.pointer.any_down()));
        let place = at.and_then(|at| drop_place(rects, rows, at));
        if released {
            self.drag = None;
            if let Some((to, place, _)) = place {
                self.move_piece((l, p), (to, place));
            }
            return;
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let Some((.., mark)) = place {
            ui.painter().rect_filled(mark.expand2(Vec2::new(0.5, 1.0)), 1.0, theme::SKY);
        }
        if let (Some(at), Some(piece)) = (at, self.lines.get(l).and_then(|line| line.pieces.get(p))) {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("dragged piece")));
            let (text, color) = label(ui, piece, 340.0);
            let rect = Rect::from_center_size(at + Vec2::new(16.0 + text.size().x / 2.0, 24.0), text.size() + Vec2::new(18.0, 8.0));
            painter.rect_filled(rect, 7.0, mix(theme::WELL, color, 0.4));
            painter.galley(rect.center() - text.size() / 2.0, text, theme::TEXT);
        }
    }
}

fn text_id(clip: u64, line: usize, place: usize) -> Id {
    Id::unique(("piece", clip, line, place))
}

/// Sources of the variables in this text that have nothing to show right now.
fn without_data(text: &str) -> Vec<Source> {
    let mut out = Vec::new();
    for (range, token) in template::tokens(text) {
        if let Token::Variable(source) = token
            && !out.contains(&source)
            && template::value(text[range].trim_matches(['{', '}']).trim()).is_none()
        {
            out.push(source);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(text: &str) -> Editor {
        let mut e = Editor::default();
        e.read(1, text);
        e
    }

    /// The message after an edit, and where typing goes on.
    fn after(text: &str, edit: Edit) -> (String, Option<(usize, usize, usize)>) {
        let mut e = editor(text);
        e.apply(edit);
        (pieces::to_text(&e.lines), e.go)
    }

    #[test]
    fn enter_breaks_a_line() {
        assert_eq!(after("héllo {{Time}} x", Edit::Split(0, 0, 2)), ("hé\nllo {{Time}} x".into(), Some((1, 0, 0))));
        assert_eq!(after("a {{Time}}", Edit::Split(0, 0, 2)), ("a \n{{Time}}".into(), Some((1, 0, 0))));
        assert_eq!(after("a", Edit::Split(0, 0, 1)), ("a\n".into(), Some((1, 0, 0))));
        // Only the first part keeps hiding.
        assert_eq!(after("[[{{Song}} ab]]", Edit::Split(0, 1, 2)).0, "[[{{Song}} a]]\nb");
    }

    #[test]
    fn backspace_joins() {
        assert_eq!(after("ab\ncd", Edit::Back(1, 0)), ("abcd".into(), Some((0, 0, 2))));
        assert_eq!(after("{{Time}}\ncd", Edit::Back(1, 0)), ("{{Time}}cd".into(), Some((0, 1, 0))));
        assert_eq!(after("a{{Time}}b", Edit::Back(0, 2)), ("ab".into(), Some((0, 0, 1))));
        assert_eq!(after("{{Time}}b", Edit::Back(0, 1)), ("b".into(), Some((0, 0, 0))));
        assert_eq!(after("{{Date}}{{Time}}b", Edit::Back(0, 2)), ("{{Date}}b".into(), Some((0, 1, 0))));
        assert_eq!(after("a", Edit::Back(0, 0)).0, "a");
    }

    #[test]
    fn arrows_go_to_the_next_text() {
        let text = "a{{Time}}bc\nd";
        assert_eq!(after(text, Edit::Left(0, 2)).1, Some((0, 0, 1)));
        assert_eq!(after(text, Edit::Left(1, 0)).1, Some((0, 2, 2)));
        assert_eq!(after(text, Edit::Right(0, 0)).1, Some((0, 2, 0)));
        assert_eq!(after(text, Edit::Right(1, 0)).1, None);
    }

    #[test]
    fn adds_and_removes() {
        assert_eq!(after("{{Time}}", Edit::Type(0)), ("{{Time}}".into(), Some((0, 1, 0))));
        assert_eq!(after("{{Time}}", Edit::Emoji(0, "🐱".into())).0, "{{Time}}🐱");
        assert_eq!(after("a\nb", Edit::Remove(0)).0, "b");

        let mut p = Project { length: 5.0, clips: vec![], next_id: 1, layers: 1 };
        let id = p.add_clip(0, 0.0, 5.0, "a\nCPU".into());
        let mut e = Editor::default();
        e.insert(&mut p, id, "{{CPU}}");
        assert_eq!(p.clips[0].text, "a\nCPU {{CPU}}");
        assert_eq!(e.go, Some((1, 2, 0)));
        // To the line that was used last.
        e.line = 0;
        e.insert(&mut p, id, "{{Time}}");
        assert_eq!(p.clips[0].text, "a {{Time}}\nCPU {{CPU}}");
    }

    #[test]
    fn typed_live_info_becomes_a_piece() {
        let mut e = editor("x\ny");
        e.lines[0].pieces = vec![Piece::Text("a\nb {{Time}}".into())];
        e.apply(Edit::Read(0));
        assert_eq!(e.lines.iter().map(|l| l.pieces.len()).collect::<Vec<_>>(), [1, 3, 1]);
        assert_eq!(e.go, Some((1, 2, 0)));
    }

    #[test]
    fn moves_live_info() {
        let moved = |text: &str, from, to| {
            let mut e = editor(text);
            e.move_piece(from, to);
            pieces::to_text(&e.lines)
        };
        assert_eq!(moved("a{{Time}}b", (0, 1), (0, 0)), "{{Time}}ab");
        assert_eq!(moved("a{{Time}}b", (0, 1), (0, 3)), "ab {{Time}}");
        assert_eq!(moved("a{{Time}}b", (0, 1), (0, 2)), "a{{Time}}b");
        assert_eq!(moved("a{{Time}}\nb", (0, 1), (1, 1)), "a\nb {{Time}}");
        // Spaces around it stay sensible.
        assert_eq!(moved("a {{Time}} b\n{{Date}}{{Song}}", (0, 1), (1, 1)), "a b\n{{Date}} {{Time}} {{Song}}");
        assert_eq!(moved("{{Time}} {{Date}}", (0, 2), (0, 0)), "{{Date}} {{Time}}");
        assert_eq!(moved("{{Time}} {{Date}}\nx", (0, 0), (1, 0)), "{{Date}}\n{{Time}}x");
    }

    #[test]
    fn finds_where_to_drop() {
        let rect = |x: f32, y: f32| Rect::from_min_size(Pos2::new(x, y), Vec2::new(20.0, 20.0));
        // Two rows in the first line, one in the second.
        let rects = [(0, 0, rect(0.0, 0.0)), (0, 1, rect(30.0, 0.0)), (0, 2, rect(0.0, 30.0)), (1, 0, rect(0.0, 70.0))];
        let rows = [Rect::from_min_max(Pos2::ZERO, Pos2::new(100.0, 50.0)), Rect::from_min_max(Pos2::new(0.0, 65.0), Pos2::new(100.0, 95.0))];
        let at = |x: f32, y: f32| drop_place(&rects, &rows, Pos2::new(x, y)).map(|(l, p, _)| (l, p));
        assert_eq!(at(5.0, 10.0), Some((0, 0)));
        assert_eq!(at(25.0, 10.0), Some((0, 1)));
        assert_eq!(at(90.0, 10.0), Some((0, 2)));
        assert_eq!(at(90.0, 40.0), Some((0, 3)));
        assert_eq!(at(90.0, 300.0), Some((1, 1)));
    }

    #[test]
    fn names_sources_without_data_once() {
        assert_eq!(without_data("{{Weekday}} {{Heartbeat}} {{Heartbeat}}"), [Source::Heart]);
    }
}
