//! The message bubble, which is also where messages are written. It's one text field in which every piece of live info is
//! a single blank character, as wide as the piece that's painted over it. That way typing, selecting, copying and the
//! cursor treat a piece like any other character.

use crate::condition::Condition;
use crate::model::{MAX_CHARS, MAX_LINES, Project};
use crate::pieces::{self, Hide, Info, Line, Piece, Rule};
use crate::template::{self, Source};
use crate::theme::{self, OUTLINE, Palette, RADIUS, RADIUS_BUBBLE};
use crate::widgets::{self, Button, Icon};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Event, EventFilter, Frame, Galley, Id, Key, Margin, Modifiers, OutputCommand, Pos2, Rect,
    Role, Sense, Shape, Stroke, StrokeKind, TextBuffer, TextEdit, TextFormat, Ui, UiBuilder, Vec2, WidgetInfo,
    text::{ByteIndex, CCursor, CCursorRange, LayoutJob, LayoutSection},
};
use std::sync::Arc;

const TEXT: f32 = 20.0;
const LINE: f32 = 30.0;
const PIECE: f32 = 26.0;
const PIECE_PADDING: f32 = 7.0;
const WIDE: f32 = 480.0;
const NARROW: f32 = 260.0;
const PADDING: Vec2 = Vec2::new(16.0, 10.0);
/// Kept free on each side of the bubble, for the button beside a line.
const SIDES: f32 = 58.0;

/// Pieces are the characters from here on. These have no meaning of their own, so nobody types them.
const FIRST: u32 = 0xE000;
const COUNT: u32 = 0x1900;

fn piece_char(index: usize) -> char {
    char::from_u32(FIRST + index as u32).unwrap_or(theme::BLANK)
}

fn piece_index(c: char) -> Option<usize> {
    let at = (c as u32).checked_sub(FIRST)?;
    (at < COUNT).then_some(at as usize)
}

/// Something in the message with options of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Piece(usize),
    Line(usize),
}

pub enum Insert {
    Info(&'static template::VarInfo),
    Text(String),
    Line,
}

/// The text field.
pub fn text_id() -> Id {
    Id::unique("message text")
}

/// The button beside a line.
pub fn line_id(line: usize) -> Id {
    Id::unique(("line options", line))
}

#[derive(Default)]
pub struct Bubble {
    clip: Option<u64>,
    /// The message as it was read or stored last, to notice when something else changes it.
    saved: String,
    text: String,
    /// What each piece character stands for. Ones no longer in the text stay, so undoing inside the field works.
    pieces: Vec<Piece>,
    /// When each line hides.
    hides: Vec<Option<Rule>>,
    /// Where the next thing goes, in characters.
    cursor: usize,
    /// Start typing on the next frame.
    focus: bool,
    /// It had the keyboard in the last frame.
    focused: bool,
    /// Also place the cursor.
    place: bool,
    drag: Option<usize>,
    /// Raised whenever the pieces are numbered anew.
    pub generation: u64,
}

pub struct Look {
    /// Filled, while messages are being sent.
    pub solid: bool,
    /// Space below it.
    pub lift: f32,
    /// Of what's visible. A higher bubble scrolls.
    pub height: f32,
    /// Show where the next thing goes, while the Insert popup is open.
    pub mark: bool,
    /// Whose options are open.
    pub open: Option<Target>,
}

#[derive(Default)]
pub struct Output {
    /// Something was clicked: what, and the id to place its options at.
    pub clicked: Option<(Target, Id)>,
    pub rect: Option<Rect>,
    /// Escape was pressed.
    pub left: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Normal,
    /// In a line that hides right now.
    Hidden,
    /// Over VRChat's limit.
    Cut,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Normal,
    /// Nothing to show right now.
    Missing,
    /// No live info has that name.
    Unknown,
}

/// What a piece says in the editor.
pub fn label(piece: &Piece) -> (String, State) {
    let clean = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    match piece {
        Piece::Text(t) => (t.clone(), State::Normal),
        Piece::Info(info) => {
            let Some(v) = template::find(&info.name).filter(|_| template::exists(&info.expr())) else {
                return (format!("{} ?", info.name), State::Unknown);
            };
            let hidden = info.hide.as_ref().and_then(|h| h.condition.as_ref()).is_some_and(Condition::met);
            match template::value(&info.expr()).filter(|_| !hidden) {
                Some(value) => {
                    let Hide { before, after, .. } = info.hide.clone().unwrap_or_default();
                    (format!("{before}{}{after}", value.replace('\n', " ")), State::Normal)
                }
                None => (v.short().to_owned(), State::Missing),
            }
        }
        Piece::Group(g) => {
            let said = clean(&template::render(&g.text()));
            if !said.is_empty() {
                return (said, State::Normal);
            }
            let lines = pieces::parse(&g.text);
            let words = lines.iter().flat_map(|l| &l.pieces).map(|p| match p {
                Piece::Text(t) => t.clone(),
                Piece::Info(i) => template::find(&i.name).map_or(i.name.clone(), |v| v.short().to_owned()),
                Piece::Group(g) => g.text.clone(),
            });
            (clean(&words.collect::<String>()), State::Missing)
        }
    }
}

/// What a piece is, for on hover and screen readers.
fn describe(piece: &Piece) -> String {
    let Piece::Info(info) = piece else { return "Grouped part".into() };
    let Some(v) = template::find(&info.name) else { return "Unknown live info".into() };
    let mut out = v.label.to_owned();
    if let Some(arg) = &info.arg {
        out += &format!(" \u{b7} {}", arg.rsplit('/').next().unwrap_or(arg).replace('_', " "));
    }
    match &info.hide {
        Some(Hide { condition: Some(c), .. }) => out + ". Hides if " + &c.describe(),
        Some(_) => out + ". Hides when empty",
        None => out,
    }
}

fn describe_rule(hide: &Option<Rule>) -> String {
    match hide {
        None => "Line options".into(),
        Some(None) => "Hides when empty".into(),
        Some(Some(c)) => format!("Hides if {}", c.describe()),
    }
}

/// Whether a line shows right now.
fn shows(line: &Line) -> bool {
    let Some(rule) = &line.hide else { return true };
    let has_value = |p: &Piece| match p {
        Piece::Info(i) => !template::exists(&i.expr()) || template::value(&i.expr()).is_some(),
        _ => true,
    };
    !rule.as_ref().is_some_and(Condition::met) && line.pieces.iter().all(has_value)
}

struct Painted {
    text: Arc<Galley>,
    fill: Color32,
    color: Color32,
    /// Whole pixels, so the font for the blank characters only comes in so many sizes.
    width: f32,
    /// In characters, once it's sent.
    length: usize,
    state: State,
}

impl Bubble {
    fn read(&mut self, clip: u64, saved: &str) {
        let before = self.text.chars().count();
        let same = self.clip == Some(clip);
        (self.clip, self.saved) = (Some(clip), saved.to_owned());
        self.load(&pieces::parse(saved));
        let now = self.text.chars().count();
        // Undo keeps the place counted from the end, where typing usually is.
        self.cursor = if same { now.saturating_sub(before.saturating_sub(self.cursor)) } else { now };
        self.place = true;
        self.drag = None;
    }

    fn load(&mut self, lines: &[Line]) {
        self.text.clear();
        self.pieces.clear();
        self.generation += 1;
        self.hides = lines.iter().map(|l| l.hide.clone()).collect();
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                self.text.push('\n');
            }
            for piece in &line.pieces {
                self.push(piece);
            }
        }
    }

    fn push(&mut self, piece: &Piece) {
        if let Piece::Text(t) = piece {
            for c in t.chars() {
                if piece_index(c).is_some() {
                    self.push_piece(Piece::Text(c.into()));
                } else {
                    self.text.push(c);
                }
            }
        } else {
            self.push_piece(piece.clone());
        }
    }

    fn push_piece(&mut self, piece: Piece) {
        if let Some(c) = self.add_piece(piece) {
            self.text.push(c);
        }
    }

    fn add_piece(&mut self, piece: Piece) -> Option<char> {
        if self.pieces.len() >= COUNT as usize {
            return None;
        }
        self.pieces.push(piece);
        Some(piece_char(self.pieces.len() - 1))
    }

    fn line(&self, hide: Option<Rule>, text: &str) -> Line {
        let mut line = Line { hide, pieces: Vec::new() };
        for c in text.chars() {
            match piece_index(c) {
                Some(i) => line.pieces.extend(self.pieces.get(i).cloned()),
                None => line.pieces.push(Piece::Text(c.into())),
            }
        }
        line.tidy();
        line
    }

    fn lines_of(&self, text: &str) -> Vec<Line> {
        text.split('\n').enumerate().map(|(i, t)| self.line(self.hides.get(i).cloned().flatten(), t)).collect()
    }

    pub fn lines(&self) -> Vec<Line> {
        self.lines_of(&self.text)
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// Put what's here into the message.
    fn store(&mut self, project: &mut Project) {
        let lines = self.lines();
        // Without live info there's nothing that could be empty.
        for (hide, line) in self.hides.iter_mut().zip(&lines) {
            if *hide == Some(None) && !line.has_info() {
                *hide = None;
            }
        }
        self.saved = pieces::to_text(&lines);
        if let Some(clip) = self.clip.and_then(|id| project.get_mut(id)) {
            clip.text.clone_from(&self.saved);
        }
    }

    /// Follow what was typed, pasted or removed, which was `before`.
    fn changed(&mut self, before: &str) {
        self.follow_lines(before);
        // Live info that was typed or pasted in its saved form.
        if self.text.contains("{{") || self.text.contains("[[") {
            let after: usize = self.text.chars().skip(self.cursor).count();
            let old = self.text.clone();
            let lines = pieces::parse(&pieces::to_text(&self.lines()));
            let pieces = self.pieces.clone();
            self.load(&lines);
            let same = self.text.chars().map(|c| piece_index(c).is_some()).eq(old.chars().map(|c| piece_index(c).is_some()));
            if same {
                (self.text, self.pieces) = (old, pieces);
                self.generation -= 1;
            } else {
                self.cursor = self.text.chars().count().saturating_sub(after);
                self.place = true;
            }
        }
    }

    /// Keep the rules with their lines as lines come and go.
    fn follow_lines(&mut self, before: &str) {
        let count = |text: &str| text.matches('\n').count();
        let (old, new) = (count(before) + 1, count(&self.text) + 1);
        let same_start = before.chars().zip(self.text.chars()).take_while(|(a, b)| a == b).count();
        let room = before.chars().count().min(self.text.chars().count()) - same_start;
        let same_end = before.chars().rev().zip(self.text.chars().rev()).take(room).take_while(|(a, b)| a == b).count();
        let above = before.chars().take(same_start).filter(|&c| c == '\n').count();
        let below = before.chars().rev().take(same_end).filter(|&c| c == '\n').count();
        self.hides.resize(old, None);
        if old == new {
            return;
        }
        let empty = |text: &str, line: usize| text.split('\n').nth(line).is_none_or(str::is_empty);
        let mut hides = vec![None; new];
        hides[..=above].clone_from_slice(&self.hides[..=above]);
        hides[new - below..].clone_from_slice(&self.hides[old - below..]);
        let (last_old, last_new) = (old - 1 - below, new - 1 - below);
        if new > old && empty(&self.text, above) && last_new > above {
            // Enter at the start of a line moves it down as a whole.
            hides.swap(above, last_new);
        } else if new < old && empty(before, above) && last_old > above {
            hides[above].clone_from(&self.hides[last_old]);
        }
        self.hides = hides;
    }

    /// The line a character is in.
    fn line_at(&self, at: usize) -> usize {
        self.text.chars().take(at).filter(|&c| c == '\n').count()
    }

    fn byte(&self, at: usize) -> usize {
        self.text.char_indices().nth(at).map_or(self.text.len(), |(i, _)| i)
    }

    fn insert_at(&mut self, at: usize, text: &str) {
        let byte = self.byte(at);
        self.text.insert_str(byte, text);
        self.cursor = at + text.chars().count();
        self.place = true;
    }

    fn remove_at(&mut self, at: usize) {
        let byte = self.byte(at);
        if byte < self.text.len() {
            self.text.remove(byte);
        }
    }

    /// Put a piece somewhere, with spaces around it unless it belongs right next to what's there.
    fn insert_piece(&mut self, at: usize, piece: char) {
        let before = at.checked_sub(1).and_then(|i| self.text.chars().nth(i));
        let after = self.text.chars().nth(at);
        let mut text = String::new();
        if before.is_some_and(|c| !c.is_whitespace() && !"([/\\\"'#$€£+-~".contains(c)) {
            text.push(' ');
        }
        text.push(piece);
        let end = at + text.chars().count();
        if after.is_some_and(|c| c.is_alphanumeric() || piece_index(c).is_some()) {
            text.push(' ');
        }
        self.insert_at(at, &text);
        self.cursor = end;
    }

    pub fn insert(&mut self, project: &mut Project, what: Insert) {
        let before = self.text.clone();
        self.cursor = self.cursor.min(self.text.chars().count());
        match what {
            Insert::Text(text) => self.insert_at(self.cursor, &text),
            Insert::Line => {
                self.insert_at(self.cursor, "\n");
                self.follow_lines(&before);
            }
            Insert::Info(v) => {
                let line = self.line_at(self.cursor);
                let others = self.lines().get(line).is_some_and(Line::has_info);
                let mut info = Info { name: v.name.to_owned(), arg: None, hide: None };
                self.hides.resize(self.hides.len().max(line + 1), None);
                // What comes and goes takes its line with it, instead of leaving something half empty.
                if !matches!(v.source, Source::Time | Source::Computer) && self.hides[line].is_none() {
                    if others {
                        info.hide = Some(Hide::default());
                    } else {
                        self.hides[line] = Some(None);
                    }
                }
                if let Some(c) = self.add_piece(Piece::Info(info)) {
                    self.insert_piece(self.cursor, c);
                }
            }
        }
        self.store(project);
    }

    /// Start typing at the end.
    pub fn write(&mut self) {
        (self.focus, self.place) = (true, true);
        self.cursor = usize::MAX;
    }

    /// Go on typing where the cursor was.
    pub fn resume(&mut self) {
        (self.focus, self.place) = (true, true);
    }

    pub fn piece(&self, index: usize) -> Option<&Piece> {
        self.text.contains(piece_char(index)).then(|| self.pieces.get(index)).flatten()
    }

    fn position(&self, index: usize) -> Option<usize> {
        self.text.chars().position(|c| c == piece_char(index))
    }

    /// Whether the whole line this piece is in hides.
    pub fn line_hides(&self, index: usize) -> bool {
        let line = self.position(index).map(|at| self.line_at(at));
        line.and_then(|l| self.hides.get(l)).is_some_and(Option::is_some)
    }

    pub fn change_info(&mut self, project: &mut Project, index: usize, info: Info) {
        let Some(at) = self.position(index) else { return };
        let Some(Piece::Info(was)) = self.pieces.get(index).cloned() else { return };
        let shown = was.hide.filter(|_| info.hide.is_none());
        self.pieces[index] = Piece::Info(info);
        if let Some(Hide { before, after, .. }) = shown {
            // Text that hid with it stays.
            let (line, cursor) = (self.line_at(at), self.cursor);
            let keep = self.hides.get(line).cloned();
            self.insert_at(at + 1, &after);
            self.insert_at(at, &before);
            self.cursor = cursor;
            if let (Some(hide), Some(keep)) = (self.hides.get_mut(line), keep) {
                *hide = keep;
            }
        }
        self.store(project);
    }

    /// Change when a grouped part hides. Without a rule it's taken apart.
    pub fn change_group(&mut self, project: &mut Project, index: usize, rule: Option<Rule>) {
        let Some(at) = self.position(index) else { return };
        let Some(Piece::Group(g)) = self.pieces.get_mut(index) else { return };
        match rule {
            Some(rule) => g.rule = rule,
            None => {
                let text = std::mem::take(&mut g.text);
                self.remove_at(at);
                let cursor = self.cursor;
                self.insert_at(at, &text);
                self.cursor = cursor;
                self.changed(&self.text.clone());
            }
        }
        self.store(project);
    }

    pub fn remove_piece(&mut self, project: &mut Project, index: usize) {
        let Some(at) = self.position(index) else { return };
        self.remove_at(at);
        // Not two spaces where it was.
        let near = |at: Option<usize>| at.and_then(|i| self.text.chars().nth(i)) == Some(' ');
        if near(at.checked_sub(1)) && near(Some(at)) {
            self.remove_at(at);
        }
        (self.cursor, self.place) = (at, true);
        self.store(project);
    }

    pub fn change_hide(&mut self, project: &mut Project, line: usize, hide: Option<Rule>) {
        if line >= self.hides.len() {
            return;
        }
        if hide.is_some() {
            // What hides by itself now goes along with its line.
            let text = self.text.split('\n').nth(line).unwrap_or_default().to_owned();
            for index in text.chars().filter_map(piece_index) {
                if let Some(Piece::Info(info)) = self.pieces.get(index).cloned()
                    && info.hide.is_some()
                {
                    self.change_info(project, index, Info { hide: None, ..info });
                }
            }
        }
        self.hides[line] = hide;
        self.store(project);
    }

    /// Hide the lines with this source's live info while there's nothing to show.
    pub fn hide_missing(&mut self, project: &mut Project, source: Source) {
        for (i, line) in self.lines().iter().enumerate() {
            if line.hide.is_none() && line.pieces.iter().any(|p| misses(p, source)) {
                self.change_hide(project, i, Some(None));
            }
        }
    }

    fn change_lines(&mut self, project: &mut Project, change: impl FnOnce(&mut Vec<(Option<Rule>, String)>)) {
        let mut lines: Vec<_> = self.hides.drain(..).zip(self.text.split('\n').map(str::to_owned)).collect();
        change(&mut lines);
        if lines.is_empty() {
            lines.push((None, String::new()));
        }
        let (hides, texts): (Vec<_>, Vec<_>) = lines.into_iter().unzip();
        (self.hides, self.text) = (hides, texts.join("\n"));
        self.cursor = usize::MAX;
        self.place = true;
        self.store(project);
    }

    pub fn swap_lines(&mut self, project: &mut Project, a: usize, b: usize) {
        self.change_lines(project, |lines| {
            if a < lines.len() && b < lines.len() {
                lines.swap(a, b);
            }
        });
    }

    pub fn remove_line(&mut self, project: &mut Project, line: usize) {
        self.change_lines(project, |lines| {
            if line < lines.len() {
                lines.remove(line);
            }
        });
    }

    /// The first live info nothing is known about, to remove it.
    pub fn first_unknown(&self) -> Option<usize> {
        let unknown = |i: &usize| matches!(self.pieces.get(*i), Some(p @ Piece::Info(_)) if label(p).1 == State::Unknown);
        self.text.chars().filter_map(piece_index).find(unknown)
    }

    /// Move a piece to before the character at `to`.
    fn move_piece(&mut self, project: &mut Project, index: usize, mut to: usize) {
        let Some(from) = self.position(index) else { return };
        if to == from || to == from + 1 {
            return;
        }
        self.remove_at(from);
        to -= usize::from(to > from);
        let at = |i: Option<usize>, text: &str| i.and_then(|i| text.chars().nth(i));
        if at(from.checked_sub(1), &self.text) == Some(' ') && at(Some(from), &self.text) == Some(' ') {
            self.remove_at(from);
            to -= usize::from(to > from);
        }
        self.insert_piece(to, piece_char(index));
        // Something that hides by itself can't in a line that does.
        if self.line_hides(index)
            && let Some(Piece::Info(info)) = self.pieces.get(index).cloned()
            && info.hide.is_some()
        {
            self.change_info(project, index, Info { hide: None, ..info });
        }
        self.focus = true;
        self.store(project);
    }

    /// How each character of `text` shows, in the order of its characters.
    fn marks(&self, text: &str, lengths: &[usize]) -> Vec<Mark> {
        let mut out = Vec::new();
        let (mut count, mut shown) = (0, 0);
        for (i, line) in self.lines_of(text).iter().enumerate() {
            if i > 0 {
                out.push(Mark::Normal);
            }
            let raw = text.split('\n').nth(i).unwrap_or_default();
            if !shows(line) {
                out.extend(raw.chars().map(|_| Mark::Hidden));
                continue;
            }
            count += usize::from(shown > 0);
            shown += 1;
            for c in raw.chars() {
                count += piece_index(c).map_or(1, |i| lengths.get(i).copied().unwrap_or(0));
                out.push(if shown > MAX_LINES || count > MAX_CHARS { Mark::Cut } else { Mark::Normal });
            }
        }
        out
    }

    fn paint_pieces(&self, ui: &Ui, p: &Palette, width: f32) -> Vec<Painted> {
        let paint = |(i, piece): (usize, &Piece)| {
            let (text, state) = label(piece);
            let (fill, color) = match state {
                State::Normal => (p.accent_tint, p.ink),
                State::Missing => (p.control, p.muted),
                State::Unknown => (p.control, p.problem),
            };
            // Nothing to work out for the ones that are gone.
            let used = self.text.contains(piece_char(i));
            let text = widgets::one_line(ui, if used { &text } else { "" }, theme::message(TEXT), Color32::PLACEHOLDER, width - 2.0 * PIECE_PADDING);
            let length = if used { template::render(&piece_text(piece)).chars().count() } else { 0 };
            let width = (text.size().x + 2.0 * PIECE_PADDING).ceil();
            Painted { text, fill, color, width, length, state }
        };
        self.pieces.iter().enumerate().map(paint).collect()
    }

    /// Lay the text out, with room for the pieces.
    fn layout(&self, ui: &Ui, text: &str, p: &Palette, pieces: &[Painted], wrap: f32) -> Arc<Galley> {
        let lengths: Vec<_> = pieces.iter().map(|p| p.length).collect();
        let marks = self.marks(text, &lengths);
        let mut job = LayoutJob { halign: Align::Center, ..LayoutJob::default() };
        job.wrap.max_width = wrap;
        job.break_on_newline = true;
        for (c, mark) in text.chars().zip(marks) {
            let from = job.text.len();
            let color = if mark == Mark::Normal { p.ink } else { p.muted };
            let font = match piece_index(c) {
                Some(i) => {
                    job.text.push(theme::BLANK);
                    theme::blank(pieces.get(i).map_or(20.0, |p| p.width))
                }
                None => {
                    job.text.push(c);
                    theme::message(TEXT)
                }
            };
            let mut format = TextFormat { line_height: Some(LINE), valign: Align::Center, ..TextFormat::simple(font, color) };
            if mark == Mark::Cut && piece_index(c).is_none() {
                format.strikethrough = Stroke::new(1.5, p.muted);
            }
            match job.sections.last_mut() {
                Some(last) if last.format == format => last.byte_range.end = ByteIndex(job.text.len()),
                _ => job.sections.push(LayoutSection::new(ByteIndex(from)..ByteIndex(job.text.len()), format)),
            }
        }
        if job.sections.is_empty() {
            let format = TextFormat { line_height: Some(LINE), ..TextFormat::simple(theme::message(TEXT), p.ink) };
            job.sections.push(LayoutSection::new(ByteIndex(0)..ByteIndex(0), format));
        }
        let mut galley = Arc::unwrap_or_clone(ui.painter().layout_job(job));
        // Centred rows start left of 0. The text field gets along better with a galley that starts there.
        let by = Vec2::new(-galley.rect.min.x, 0.0);
        for row in &mut galley.rows {
            row.pos += by;
        }
        galley.rect = galley.rect.translate(by);
        galley.mesh_bounds = galley.mesh_bounds.translate(by);
        Arc::new(galley)
    }

    /// The editor, at the lower end of what's available.
    pub fn show(&mut self, ui: &mut Ui, project: &mut Project, clip: u64, look: &Look) -> Output {
        let Some(saved) = project.get(clip).map(|c| c.text.clone()) else { return Output::default() };
        if self.clip != Some(clip) || self.saved != saved {
            self.read(clip, &saved);
        }
        let ctx = ui.ctx().clone();
        let (outside, inside) = (theme::palette(&ctx), if look.solid { theme::inside_solid(&ctx) } else { theme::palette(&ctx) });
        let widest = (ui.available_width() - 2.0 * SIDES).min(WIDE);
        let wrap = widest - 2.0 * PADDING.x;
        let painted = self.paint_pieces(ui, inside, wrap);
        let galley = self.layout(ui, &self.text, inside, &painted, wrap);

        let size = (galley.size() + 2.0 * PADDING).max(Vec2::new(NARROW.min(widest), LINE + 2.0 * PADDING.y));
        let height = (size.y + look.lift + 4.0).max(look.height);
        let (room, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let bottom = room.max.y - look.lift;
        let left = (room.center().x - size.x / 2.0).round();
        let rect = Rect::from_min_max(Pos2::new(left, bottom - size.y), Pos2::new(left + size.x, bottom));
        let solid = ctx.animate_bool_with_time(Id::unique("bubble solid"), look.solid, theme::CHANGE);
        let fill = outside.surface.lerp_to_gamma(outside.ink, solid);
        let edge = outside.edge.lerp_to_gamma(outside.ink, solid);
        ui.painter().rect(rect, RADIUS_BUBBLE, fill, Stroke::new(OUTLINE, edge), StrokeKind::Inside);
        let line_fill = ui.painter().add(Shape::Noop);

        // ---- The text ----
        let id = text_id();
        // Space beside the text belongs to it as well.
        let field = rect.shrink2(PADDING);
        let mut inner = ui.new_child(UiBuilder::new().id_salt("text").max_rect(field));
        let v = inner.visuals_mut();
        v.selection.bg_fill = inside.accent_tint;
        v.text_cursor.stroke.color = inside.accent_line;
        let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap_or_default();
        let end = self.text.chars().count();
        self.cursor = self.cursor.min(end);
        if std::mem::take(&mut self.place) {
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(self.cursor))));
            state.clear_undoer();
            state.store(&ctx, id);
        }
        let focus = std::mem::take(&mut self.focus);
        if focus {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        // egui takes the focus away on Escape before anything is shown.
        let escape = self.focused && ctx.input(|i| i.key_pressed(Key::Escape));
        let before = self.text.clone();
        let mut text = std::mem::take(&mut self.text);
        let mut layouter = |ui: &Ui, buffer: &dyn TextBuffer, _: f32| self.layout(ui, buffer.as_str(), inside, &painted, wrap);
        let out = TextEdit::multiline(&mut text)
            .id(id)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .align(Align2::CENTER_TOP)
            .min_size(field.size())
            .desired_width(field.width())
            .desired_rows(1)
            .layouter(&mut layouter)
            .show(&mut inner);
        self.text = text;
        out.response.widget_info(|| WidgetInfo::text_edit(true, &self.saved, &self.saved, "Type a message"));
        let focused = out.response.has_focus();
        self.focused = focused;
        if self.text.is_empty() {
            let at = Pos2::new(rect.center().x, rect.min.y + PADDING.y + LINE / 2.0);
            ui.painter().text(at, Align2::CENTER_CENTER, "Type a message", theme::message(TEXT), inside.muted);
        }
        if let Some(range) = out.cursor_range.filter(|_| focused && !focus) {
            self.cursor = range.primary.index.0;
        }
        self.copy_as_text(&ctx, focused);
        if self.text != before {
            // Characters that would be pieces, but aren't any.
            if self.text.chars().filter_map(piece_index).any(|i| i >= self.pieces.len()) {
                let count = self.pieces.len();
                self.text.retain(|c| piece_index(c).is_none_or(|i| i < count));
            }
            let generation = self.generation;
            self.changed(&before);
            self.store(project);
            if self.place || self.generation != generation {
                ctx.request_repaint();
                return Output { rect: Some(rect), ..Output::default() };
            }
        }

        // ---- What's on top of it ----
        let origin = out.galley_pos - Vec2::new(out.galley.rect.min.x, 0.0);
        let marks = self.marks(&self.text, &painted.iter().map(|p| p.length).collect::<Vec<_>>());
        let selected = out.cursor_range.filter(|r| focused && !r.is_empty()).map(|r| {
            let [a, b] = r.sorted_cursors();
            a.index.0..b.index.0
        });
        let mut result = Output { rect: Some(rect), left: escape, ..Output::default() };
        let mut line_rects: Vec<Rect> = Vec::new();
        let mut asked = None;
        let (mut at, mut new_line) = (0, true);
        for row in &out.galley.rows {
            let area = Rect::from_min_size(Pos2::new(field.min.x, origin.y + row.pos.y), Vec2::new(field.width(), row.size.y));
            match line_rects.last_mut() {
                Some(last) if !new_line => *last = last.union(area),
                _ => line_rects.push(area),
            }
            for glyph in &row.glyphs {
                if let Some(index) = self.text.chars().nth(at).and_then(piece_index)
                    && let Some(piece) = painted.get(index)
                {
                    let min = Pos2::new(origin.x + row.pos.x + glyph.pos.x, area.center().y - PIECE / 2.0);
                    let place = Rect::from_min_size(min, Vec2::new(glyph.advance_width, PIECE));
                    let mark = marks.get(at).copied().unwrap_or(Mark::Normal);
                    let lit = selected.as_ref().is_some_and(|s| s.contains(&at));
                    if let Some(a) = self.show_piece(ui, inside, index, piece, place, mark, lit, look.open, &mut result) {
                        asked = Some((index, a));
                    }
                }
                at += 1;
            }
            new_line = row.ends_with_newline;
            at += usize::from(row.ends_with_newline);
        }

        // ---- Lines ----
        let line = self.line_at(self.cursor);
        if let Some(rect) = line_rects.get(line).filter(|_| focused) {
            ui.painter().set(line_fill, Shape::rect_filled(rect.expand2(Vec2::new(4.0, 0.0)), RADIUS, inside.hover));
        }
        let pointer = ctx.pointer_hover_pos().filter(|_| ui.ui_contains_pointer());
        for (i, area) in line_rects.iter().enumerate() {
            let hides = self.hides.get(i).is_some_and(Option::is_some);
            let near = Rect::from_x_y_ranges(rect.min.x..=rect.max.x + 48.0, area.y_range());
            let button_id = line_id(i);
            let open = look.open == Some(Target::Line(i));
            let here = focused && line == i || open || pointer.is_some_and(|p| near.contains(p));
            if !hides && !here && !ctx.memory(|m| m.has_focus(button_id)) {
                continue;
            }
            let place = Rect::from_min_size(Pos2::new(rect.max.x + 10.0, area.min.y), Vec2::splat(LINE));
            let tip = describe_rule(&self.hides.get(i).cloned().flatten());
            let icon = if hides { Icon::Hide } else { Icon::Dots };
            let builder = UiBuilder::new().max_rect(place);
            let resp = ui
                .scope_builder(builder, |ui| ui.add(Button::icon_only(icon, &format!("Line {}: {tip}", i + 1)).id(button_id).quiet().open(open).size(place.size())))
                .inner;
            if resp.clicked() {
                result.clicked = Some((Target::Line(i), resp.id));
            }
            if !open {
                resp.on_hover_text(tip);
            }
        }

        if look.mark {
            let at = out.galley.pos_from_cursor(CCursor::new(self.cursor)).translate(origin.to_vec2());
            let mark = Rect::from_center_size(Pos2::new(at.min.x, at.center().y), Vec2::new(3.0, PIECE));
            ui.painter().rect_filled(mark, 1, inside.picked);
        }

        // ---- Moving a piece ----
        if let Some(index) = self.drag {
            self.show_drag(ui, project, inside, index, &out.galley, origin, rect);
        }
        match asked {
            Some((index, Asked::Remove)) => self.remove_piece(project, index),
            Some((index, Asked::Move(by))) => {
                if let Some(at) = self.position(index) {
                    let to = if by < 0 { at.checked_sub(1) } else { Some(at + 2) };
                    if let Some(to) = to.filter(|&to| to <= end) {
                        let byte = self.byte(at);
                        self.text.remove(byte);
                        let to = if by < 0 { to } else { to - 1 };
                        let byte = self.byte(to);
                        self.text.insert(byte, piece_char(index));
                        self.changed(&before);
                        self.store(project);
                    }
                }
            }
            None => {}
        }
        result
    }

    /// Other apps get the message in its saved form instead of characters that mean nothing to them.
    fn copy_as_text(&self, ctx: &egui::Context, focused: bool) {
        if !focused || !ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy | Event::Cut))) {
            return;
        }
        ctx.output_mut(|o| {
            for command in &mut o.commands {
                if let OutputCommand::CopyText(text) = command {
                    let lines: Vec<_> = text.split('\n').map(|t| self.line(None, t)).collect();
                    *text = pieces::to_text(&lines);
                }
            }
        });
    }

    #[expect(clippy::too_many_arguments)]
    fn show_piece(
        &mut self,
        ui: &Ui,
        p: &Palette,
        index: usize,
        piece: &Painted,
        rect: Rect,
        mark: Mark,
        lit: bool,
        open: Option<Target>,
        out: &mut Output,
    ) -> Option<Asked> {
        let id = Id::unique(("piece", self.generation, index));
        let resp = ui.interact(rect, id, Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
        let what = describe(self.pieces.get(index)?);
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), format!("{what}: {}", piece.text.text())));
        let (fill, color) = match mark {
            Mark::Hidden if piece.state != State::Unknown => (p.control, p.muted),
            Mark::Cut => (piece.fill, p.muted),
            _ => (piece.fill, piece.color),
        };
        let painter = ui.painter();
        let faint = if self.drag == Some(index) { 0.45 } else { 1.0 };
        painter.rect_filled(rect, RADIUS, fill.gamma_multiply(faint));
        let at = rect.center() - piece.text.size() / 2.0;
        painter.galley(at, piece.text.clone(), color.gamma_multiply(faint));
        if mark == Mark::Cut {
            painter.hline(rect.x_range().shrink(PIECE_PADDING), rect.center().y + 1.0, Stroke::new(1.5, p.muted));
        }
        if open == Some(Target::Piece(index)) || lit {
            painter.rect_stroke(rect, RADIUS, Stroke::new(OUTLINE, p.picked), StrokeKind::Inside);
        } else if resp.hovered() {
            painter.rect_stroke(rect, RADIUS, Stroke::new(1.0, p.picked), StrokeKind::Inside);
        }
        let mut asked = None;
        if resp.has_focus() {
            painter.rect_stroke(rect.expand(1.0), RADIUS, Stroke::new(OUTLINE, p.ink), StrokeKind::Outside);
            let arrows = EventFilter { horizontal_arrows: true, ..EventFilter::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
            let pressed = |modifiers, key| ui.input_mut(|i| i.consume_key(modifiers, key));
            if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
                asked = Some(Asked::Remove);
            } else if pressed(Modifiers::ALT, Key::ArrowLeft) {
                asked = Some(Asked::Move(-1));
            } else if pressed(Modifiers::ALT, Key::ArrowRight) {
                asked = Some(Asked::Move(1));
            }
        }
        if resp.drag_started() {
            self.drag = Some(index);
        }
        if resp.clicked() {
            out.clicked = Some((Target::Piece(index), id));
        }
        if open.is_none() && self.drag.is_none() {
            resp.on_hover_text(what);
        }
        asked
    }

    #[expect(clippy::too_many_arguments)]
    fn show_drag(&mut self, ui: &Ui, project: &mut Project, p: &Palette, index: usize, galley: &Galley, origin: Pos2, rect: Rect) {
        let (at, released) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.any_released() || !i.pointer.any_down()));
        let to = at.filter(|at| rect.expand(40.0).contains(*at)).map(|at| {
            let to = galley.cursor_from_pos(at - origin);
            (to.index.0, galley.pos_from_cursor(to).translate(origin.to_vec2()))
        });
        if released {
            self.drag = None;
            if let Some((to, _)) = to {
                self.move_piece(project, index, to);
            }
            return;
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let Some((_, mark)) = to {
            let mark = Rect::from_center_size(Pos2::new(mark.min.x, mark.center().y), Vec2::new(3.0, PIECE));
            ui.painter().rect_filled(mark, 1, p.picked);
        }
        if let (Some(at), Some(piece)) = (at, self.pieces.get(index)) {
            drag_label(ui, at, &label(piece).0);
        }
    }
}

/// What a line of the message is about, next to the pointer while something is being dragged.
pub fn drag_label(ui: &Ui, at: Pos2, text: &str) {
    let p = theme::palette(ui.ctx());
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("dragged")));
    let text = widgets::one_line(ui, text, theme::message(15.0), p.ink, 220.0);
    let rect = Rect::from_min_size(at + Vec2::new(10.0, 8.0), text.size() + Vec2::new(18.0, 6.0));
    painter.rect(rect, RADIUS, p.surface, Stroke::new(1.0, p.line), StrokeKind::Inside);
    painter.galley(rect.min + Vec2::new(9.0, 3.0), text, p.ink);
}

enum Asked {
    Remove,
    Move(i32),
}

fn piece_text(piece: &Piece) -> String {
    match piece {
        Piece::Text(t) => t.clone(),
        Piece::Info(i) => i.text(),
        Piece::Group(g) => g.text(),
    }
}

/// Whether a piece is this source's, isn't hidden by itself and has nothing to show.
fn misses(piece: &Piece, source: Source) -> bool {
    match piece {
        Piece::Info(i) => {
            i.hide.is_none() && template::find(&i.name).is_some_and(|v| v.source == source) && template::value(&i.expr()).is_none()
        }
        _ => false,
    }
}

/// The finished text while messages play, without editing. Returns whether it was clicked.
pub fn finished(ui: &mut Ui, text: &str, solid: bool, lift: f32, height: f32) -> bool {
    let ctx = ui.ctx().clone();
    let (outside, inside) = (theme::palette(&ctx), if solid { theme::inside_solid(&ctx) } else { theme::palette(&ctx) });
    let empty = text.trim().is_empty();
    let widest = (ui.available_width() - 2.0 * SIDES).min(WIDE);
    let mut job = LayoutJob { halign: Align::Center, ..LayoutJob::default() };
    job.wrap.max_width = widest - 2.0 * PADDING.x;
    let color = if empty { outside.muted } else { inside.ink };
    let format = TextFormat { line_height: Some(LINE), valign: Align::Center, ..TextFormat::simple(theme::message(TEXT), color) };
    job.append(if empty { "Pause" } else { text }, 0.0, format);
    let galley = ui.painter().layout_job(job);
    let size = (galley.size() + 2.0 * PADDING).max(Vec2::new(120.0, 0.0));
    let height = (size.y + lift + 4.0).max(height);
    let (room, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let bottom = room.max.y - lift;
    let left = (room.center().x - size.x / 2.0).round();
    let rect = Rect::from_min_max(Pos2::new(left, bottom - size.y), Pos2::new(left + size.x, bottom));
    let resp = ui.interact(rect, Id::unique("finished message"), if empty { Sense::hover() } else { Sense::click() });
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, if empty { "Pause".into() } else { format!("{text}. Edit message") }));
    let (fill, edge) = match (empty, solid) {
        (true, _) => (Color32::TRANSPARENT, outside.edge),
        (_, true) => (outside.ink, outside.ink),
        _ => (outside.surface, outside.edge),
    };
    ui.painter().rect(rect, RADIUS_BUBBLE, fill, Stroke::new(OUTLINE, edge), StrokeKind::Inside);
    ui.painter().galley(Pos2::new(rect.center().x, rect.min.y + PADDING.y), galley, color);
    if resp.has_focus() {
        widgets::focus_ring(ui, rect, RADIUS_BUBBLE);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::condition::Test;

    fn open(text: &str) -> (Bubble, Project, u64) {
        let mut p = Project { length: 5.0, clips: vec![], next_id: 1, layers: 1 };
        let id = p.add_clip(0, 0.0, 5.0, text.into());
        let mut b = Bubble::default();
        b.read(id, text);
        (b, p, id)
    }

    /// The saved message after a change.
    fn after(text: &str, change: impl FnOnce(&mut Bubble, &mut Project)) -> String {
        let (mut b, mut p, id) = open(text);
        change(&mut b, &mut p);
        p.get(id).unwrap().text.clone()
    }

    /// The saved message after the text field was changed to something else, with `#` for the first piece.
    fn typed(text: &str, now: &str, cursor: usize) -> (String, usize) {
        let (mut b, mut p, id) = open(text);
        let before = b.text.clone();
        b.text = now.replace('#', &piece_char(0).to_string());
        b.cursor = cursor;
        b.changed(&before);
        b.store(&mut p);
        (p.get(id).unwrap().text.clone(), b.cursor)
    }

    #[test]
    fn messages_stay_as_they_are() {
        for text in [
            "",
            "hi {{Time}}!\n\n{{Nope}} x",
            "x\n[[❤ {{Heartbeat}} bpm]]\n[[hide if Song is empty: hi]]",
            "a[[ ❤ {{Heartbeat}}]]b [[{{Song}} by {{Artist}}]]",
            "[[x\n{{Song}}]] \u{E001}\u{F000} [[b]]",
            "{{Time|Europe/Berlin}}{{Date}}",
        ] {
            assert_eq!(pieces::to_text(&open(text).0.lines()), text);
        }
    }

    #[test]
    fn typing_keeps_live_info_and_rules() {
        assert_eq!(typed("It's {{Time}}", "It's # now", 10).0, "It's {{Time}} now");
        // A new line below, and then above.
        assert_eq!(typed("[[{{Song}} ab]]\nc", "# a\nb\nc", 4).0, "[[{{Song}} a]]\nb\nc");
        assert_eq!(typed("a\n[[{{Song}}]]", "a\n\n#", 3).0, "a\n\n[[{{Song}}]]");
        // Joined with an empty line above, and with one that isn't.
        assert_eq!(typed("\n[[{{Song}}]]", "#", 0).0, "[[{{Song}}]]");
        assert_eq!(typed("a\n[[{{Song}}]]", "a#", 1).0, "a{{Song}}");
        // Nothing left to be empty.
        assert_eq!(typed("[[x {{Song}}]]", "x ", 2).0, "x ");
    }

    #[test]
    fn typed_live_info_becomes_a_piece() {
        assert_eq!(typed("ab", "a {{Time}} b", 10), ("a {{Time}} b".into(), 3));
        assert_eq!(typed("ab", "a {{Tim", 7), ("a {{Tim".into(), 7));
        let (mut b, ..) = open("x");
        b.text = "[[🎵 {{Song}}]]\nx".into();
        b.cursor = 14;
        b.changed("x");
        assert_eq!((b.pieces.len(), b.hides.clone(), b.cursor), (1, vec![Some(None), None], 3));
    }

    #[test]
    fn inserts_with_spaces() {
        let time = template::built_in("Time").unwrap();
        let song = template::built_in("Song").unwrap();
        let add = |text: &str, at: usize, v| {
            after(text, |b, p| {
                b.cursor = at;
                b.insert(p, Insert::Info(v));
            })
        };
        assert_eq!(add("", 0, time), "{{Time}}");
        assert_eq!(add("now", 3, time), "now {{Time}}");
        assert_eq!(add("now ", 4, time), "now {{Time}}");
        assert_eq!(add("(", 1, time), "({{Time}}");
        assert_eq!(add("now", 0, time), "{{Time}} now");
        assert_eq!(add("a, b", 1, time), "a {{Time}}, b");
        // What isn't always there hides its line, or itself where there's more live info.
        assert_eq!(add("🎵 ", 2, song), "[[🎵 {{Song}}]]");
        assert_eq!(add("{{Time}}", 1, song), "{{Time}} [[{{Song}}]]");
        assert_eq!(add("[[{{Artist}}]]", 1, song), "[[{{Artist}} {{Song}}]]");
        assert_eq!(after("ab", |b, p| b.insert(p, Insert::Text("🐱".into()))), "ab🐱");
        assert_eq!(after("ab", |b, p| b.insert(p, Insert::Line)), "ab\n");
    }

    #[test]
    fn moves_live_info() {
        let moved = |text: &str, index, to| after(text, |b, p| b.move_piece(p, index, to));
        assert_eq!(moved("a{{Time}}b", 0, 0), "{{Time}} ab");
        assert_eq!(moved("a{{Time}}b", 0, 3), "ab {{Time}}");
        assert_eq!(moved("a{{Time}}b", 0, 2), "a{{Time}}b");
        assert_eq!(moved("a {{Time}} b\nc", 0, 7), "a b\nc {{Time}}");
        assert_eq!(moved("a[[ {{Song}}]]\n[[{{Artist}}]]", 0, 4), "a\n[[{{Artist}}  {{Song}}]]");
    }

    #[test]
    fn changes_and_removes_pieces() {
        let text = "a[[ ❤ {{Heartbeat}} bpm]]!";
        let change = |text: &str, f: fn(&mut Info)| {
            after(text, |b, p| {
                let Some(Piece::Info(mut info)) = b.piece(0).cloned() else { panic!() };
                f(&mut info);
                b.change_info(p, 0, info);
            })
        };
        assert_eq!(change("a {{Time}}", |i| i.arg = Some("UTC".into())), "a {{Time|UTC}}");
        assert_eq!(change(text, |i| i.hide = None), "a ❤ {{Heartbeat}} bpm!");
        assert_eq!(after(text, |b, p| b.remove_piece(p, 0)), "a!");
        assert_eq!(after("a {{Time}} b", |b, p| b.remove_piece(p, 0)), "a b");
        let part = "a [[{{Song}} by {{Artist}}]]";
        assert_eq!(after(part, |b, p| b.change_group(p, 0, None)), "a {{Song}} by {{Artist}}");
        let hot = Some(Condition { expr: "CPU".into(), test: Test::Above, value: "80".into() });
        assert_eq!(after(part, |b, p| b.change_group(p, 0, Some(hot))), "a [[hide if CPU above \"80\": {{Song}} by {{Artist}}]]");
    }

    #[test]
    fn changes_lines() {
        let hide = |text: &str, line, rule| after(text, |b, p| b.change_hide(p, line, rule));
        assert_eq!(hide("x\n❤ {{Heartbeat}}", 1, Some(None)), "x\n[[❤ {{Heartbeat}}]]");
        assert_eq!(hide("[[❤ {{Heartbeat}}]]", 0, None), "❤ {{Heartbeat}}");
        assert_eq!(hide("a[[ {{Song}}]]", 0, Some(None)), "[[a {{Song}}]]");
        assert_eq!(after("a\n[[{{Song}}]]", |b, p| b.swap_lines(p, 0, 1)), "[[{{Song}}]]\na");
        assert_eq!(after("a\nb", |b, p| b.remove_line(p, 0)), "b");
        assert_eq!(after("a", |b, p| b.remove_line(p, 0)), "");
        assert_eq!(after("hi\n{{Heartbeat}}", |b, p| b.hide_missing(p, Source::Heart)), "hi\n[[{{Heartbeat}}]]");
    }

    #[test]
    fn crosses_out_what_does_not_fit() {
        let cut = |text: &str| {
            let (b, ..) = open(text);
            let lengths: Vec<_> = b.pieces.iter().map(|p| template::render(&piece_text(p)).chars().count()).collect();
            b.marks(&b.text, &lengths).iter().filter(|m| **m == Mark::Cut).count()
        };
        assert_eq!(cut(&"a".repeat(144)), 0);
        assert_eq!(cut(&"a".repeat(150)), 6);
        assert_eq!(cut(&format!("{}\nab", "a".repeat(142))), 1);
        // Ten lines, of which one hides.
        assert_eq!(cut(&format!("[[{{{{Heartbeat}}}}]]{}", "\nab".repeat(9))), 0);
        assert_eq!(cut(&"ab\n".repeat(10)), 2);
    }
}
