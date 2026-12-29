//! The Insert popup: everything that can go into a message, with its value right now.

use crate::app::App;
use crate::bubble::Insert;
use crate::emoji::{self, Recent};
use crate::live;
use crate::model::Shared;
use crate::popup::{Kind, Next};
use crate::template::{self, Source, VarInfo};
use crate::theme::{self, RADIUS};
use crate::widgets::{self, Button, Field, RowLook, row, small_link};
use eframe::egui::{
    Align, Align2, FontId, Id, Key, Layout, Margin, Modifiers, Pos2, Rect, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    WidgetInfo,
};
use emojis::Emoji;

pub const HEIGHT: f32 = 352.0;
const CATEGORIES: f32 = 148.0;
const CELL: f32 = 40.0;

/// Shown first. The rest is one click away.
const COMMON: [&str; 9] = ["Time", "CurrentSong", "SongBar", "Temp", "Heartbeat", "TrackerBattery", "HMDBattery", "CPU", "GPU"];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Category {
    #[default]
    Common,
    Emoji,
    Source(Source),
}

#[derive(Clone, Copy)]
enum Found {
    Line,
    Info(&'static VarInfo),
    Emoji(&'static Emoji),
}

#[derive(Default)]
pub struct State {
    category: Category,
    query: String,
    /// What Enter would add.
    lit: usize,
    /// Scroll it into view on the next frame.
    moved: bool,
    focus: bool,
    show_all: bool,
    recent: Recent,
}

impl State {
    pub fn open(&mut self) {
        self.query.clear();
        (self.category, self.lit, self.moved, self.focus) = (Category::Common, 0, true, true);
    }

    fn go(&mut self, to: Category) {
        self.query.clear();
        (self.category, self.lit, self.moved, self.show_all) = (to, 0, true, false);
        self.focus = true;
    }
}

fn search(query: &str) -> Vec<Found> {
    let line = "new line".contains(query).then_some(Found::Line);
    let has = |text: &str| text.to_lowercase().contains(query);
    let vars = template::variables().into_iter().filter(|v| live::broken(v.source).is_none());
    let mut vars: Vec<_> = vars.filter(|v| has(v.name) || has(v.label) || has(v.short()) || has(v.source.label())).collect();
    vars.sort_by_key(|v| !v.label.to_lowercase().starts_with(query));
    line.into_iter().chain(vars.into_iter().map(Found::Info)).chain(emoji::search(query).into_iter().take(40).map(Found::Emoji)).collect()
}

impl App {
    pub fn show_insert(&mut self, ui: &mut Ui, s: &mut Shared) -> Next {
        let ctx = ui.ctx().clone();
        let p = theme::palette(&ctx);
        let state = &mut self.insert;
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let area = ui.available_rect_before_wrap();

        let usable = |s: &Source| live::broken(*s).is_none();
        let (on, off): (Vec<_>, Vec<_>) = live::sources().into_iter().filter(usable).partition(|&x| s.settings.uses(x));
        let mut categories = vec![Category::Common, Category::Emoji];
        categories.extend(on.iter().chain(&off).map(|&s| Category::Source(s)));

        let query = state.query.trim().to_lowercase();
        let grid = query.is_empty() && state.category == Category::Emoji;
        let groups = if grid { state.recent.groups() } else { Vec::new() };
        let found: Vec<Found> = match state.category {
            _ if !query.is_empty() => search(&query),
            Category::Emoji => groups.iter().flat_map(|g| &g.1).map(|e| Found::Emoji(e)).collect(),
            Category::Common => {
                let vars = COMMON.iter().filter_map(|name| template::built_in(name)).map(Found::Info);
                std::iter::once(Found::Line).chain(vars).collect()
            }
            Category::Source(source) => {
                template::of_source(source).into_iter().filter(|v| state.show_all || !live::rare(v)).map(Found::Info).collect()
            }
        };

        // ---- Keys, while typing in the search field ----
        let columns = if grid { (((area.width() - CATEGORIES - 16.0) / CELL) as usize).max(1) } else { 1 };
        let press = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let last = found.len().saturating_sub(1);
        let sideways = i32::from(press(Key::ArrowRight)) - i32::from(press(Key::ArrowLeft));
        let mut to = state.lit as i32;
        to += (i32::from(press(Key::ArrowDown)) - i32::from(press(Key::ArrowUp))) * columns as i32;
        if grid {
            to += sideways;
        } else if sideways != 0 && query.is_empty() {
            let at = categories.iter().position(|&c| c == state.category).unwrap_or(0) as i32 + sideways;
            if let Some(&category) = usize::try_from(at).ok().and_then(|at| categories.get(at)) {
                state.go(category);
                ctx.request_repaint();
                return Next::Stay;
            }
        }
        let to = to.clamp(0, last as i32) as usize;
        if to != state.lit {
            (state.lit, state.moved) = (to, true);
        }
        let enter = press(Key::Enter);

        // ---- Search ----
        let top = Rect::from_min_size(area.min, Vec2::new(area.width(), 52.0));
        let mut bar = ui.new_child(UiBuilder::new().max_rect(top.shrink2(Vec2::new(12.0, 0.0)).with_min_y(top.min.y + 12.0)));
        let field = bar.add(Field::new(&mut state.query).hint("Search, for example: song").id(Id::unique("insert search")));
        if std::mem::take(&mut state.focus) {
            field.request_focus();
        }
        if field.changed() {
            (state.lit, state.moved) = (0, true);
        }

        // ---- Categories ----
        let below = Rect::from_min_max(area.min + Vec2::new(0.0, 52.0), area.max);
        let left = Rect::from_min_size(below.min, Vec2::new(CATEGORIES, below.height()));
        let mut side = ui.new_child(UiBuilder::new().id_salt("categories").max_rect(left.shrink2(Vec2::new(4.0, 0.0)).with_min_x(left.min.x + 8.0)));
        let mut go = None;
        ScrollArea::vertical().id_salt("categories").auto_shrink(false).show(&mut side, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut choice = |ui: &mut Ui, category: Category, label: &str| {
                let current = query.is_empty() && state.category == category;
                let resp = row(ui, label, "", RowLook { current, ..RowLook::default() });
                if current && state.moved {
                    resp.scroll_to_me(None);
                }
                if resp.clicked() {
                    go = Some(category);
                }
            };
            choice(ui, Category::Common, "Common");
            choice(ui, Category::Emoji, "Emoji");
            for (name, sources) in [("Turned on", &on), ("Turned off", &off)] {
                if !sources.is_empty() {
                    widgets::group(ui, name);
                }
                for &source in sources {
                    choice(ui, Category::Source(source), source.label());
                }
            }
            ui.add_space(4.0);
        });

        // ---- What's found ----
        let right = Rect::from_min_max(Pos2::new(left.max.x, below.min.y), below.max).shrink(4.0);
        let mut side = ui.new_child(UiBuilder::new().id_salt("found").max_rect(right));
        let mut picked = enter.then(|| found.get(state.lit).copied()).flatten();
        let mut next = Next::Stay;
        let moved = std::mem::take(&mut state.moved);
        let scroll = ScrollArea::vertical().id_salt(("found", &query.is_empty(), label(state.category))).auto_shrink(false);
        if grid {
            // Labels take a row as high as the others, so only what's in view has to be drawn.
            let mut rows: Vec<Result<(usize, &[&'static Emoji]), &str>> = Vec::new();
            let mut at = 0;
            for (name, list) in &groups {
                rows.push(Err(name));
                for part in list.chunks(columns) {
                    rows.push(Ok((at, part)));
                    at += part.len();
                }
            }
            let lit_row = rows.iter().position(|r| matches!(r, Ok((at, part)) if (*at..at + part.len()).contains(&state.lit)));
            let mut scroll = scroll;
            if moved && let Some(at) = lit_row {
                let id = Id::unique("emoji offset");
                let offset: f32 = ctx.data(|d| d.get_temp(id)).unwrap_or(0.0);
                let (from, to) = (at as f32 * CELL, (at + 1) as f32 * CELL);
                let from = if at == 1 { 0.0 } else { from };
                scroll = scroll.vertical_scroll_offset(offset.max(to - right.height()).min(from));
            }
            let out = scroll.show_rows(&mut side, CELL, rows.len(), |ui, range| {
                for row in &rows[range] {
                    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), CELL), Sense::hover());
                    match row {
                        Err(name) => {
                            let at = line.left_bottom() + Vec2::new(10.0, -10.0);
                            ui.painter().text(at, Align2::LEFT_CENTER, name, FontId::proportional(13.0), p.muted);
                        }
                        Ok((start, part)) => {
                            for (i, e) in part.iter().enumerate() {
                                let cell = Rect::from_min_size(line.min + Vec2::new(i as f32 * CELL, 0.0), Vec2::splat(CELL));
                                if emoji_cell(ui, cell, e, start + i == state.lit) {
                                    picked = Some(Found::Emoji(e));
                                }
                            }
                        }
                    }
                }
            });
            ctx.data_mut(|d| d.insert_temp(Id::unique("emoji offset"), out.state.clamped_offset().y));
        } else {
            scroll.show(&mut side, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if let (Category::Source(source), true) = (state.category, query.is_empty()) {
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        eframe::egui::Frame::new().inner_margin(Margin { left: 10, right: 10, top: 4, bottom: 8 }).show(ui, |ui| {
                            let on = s.settings.uses(source);
                            let (text, problem) = if on { live::status(source) } else { (source.about().to_owned(), false) };
                            let set_up = on && live::has_settings(source);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if set_up && ui.add(Button::new("Set up")).clicked() {
                                    next = Next::Open(Kind::SetUp(source));
                                }
                                ui.with_layout(Layout::top_down(Align::Min), |ui| widgets::small_note(ui, &text, problem));
                            });
                        });
                    });
                }
                if found.is_empty() {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        widgets::muted(ui, &format!("No results for “{}”", state.query.trim()));
                    });
                }
                for (i, item) in found.iter().enumerate() {
                    let (name, value) = match item {
                        Found::Line => ("New line".to_owned(), "Enter".to_owned()),
                        Found::Emoji(e) => (format!("{}  {}", e.as_str(), e.name()), String::new()),
                        Found::Info(v) if !s.settings.uses(v.source) => (v.label.to_owned(), format!("Turns on {}", v.source.label())),
                        Found::Info(v) => (v.label.to_owned(), template::value(v.name).unwrap_or_else(|| "No value".into())),
                    };
                    let resp = row(ui, &name, &value, RowLook { lit: i == state.lit, ..RowLook::default() });
                    if moved && i == state.lit {
                        resp.scroll_to_me(None);
                    }
                    if resp.clicked() {
                        picked = Some(*item);
                    }
                }
                if let (Category::Source(source), true) = (state.category, query.is_empty()) {
                    let all = template::of_source(source);
                    if all.iter().any(|v| live::rare(v)) {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add_space(10.0);
                            let label = if state.show_all { "Show fewer".to_owned() } else { format!("Show all {}", all.len()) };
                            if small_link(ui, &label).clicked() {
                                state.show_all = !state.show_all;
                                state.focus = true;
                            }
                        });
                        ui.add_space(6.0);
                    }
                }
            });
        }
        ui.allocate_rect(area, Sense::hover());

        if let Some(category) = go {
            state.go(category);
        }
        let Some(picked) = picked else { return next };
        self.history.add_undo(&s.project);
        let what = match picked {
            Found::Line => Insert::Line,
            Found::Emoji(e) => {
                state.recent.add(e);
                Insert::Text(e.as_str().to_owned())
            }
            Found::Info(v) => {
                s.settings.set_uses(v.source, true);
                Insert::Info(v)
            }
        };
        // More than one emoji often goes in at once.
        let stay = matches!(picked, Found::Emoji(_));
        self.insert.focus = stay;
        self.bubble.insert(&mut s.project, what);
        if stay { Next::Stay } else { Next::Close }
    }
}

fn label(category: Category) -> &'static str {
    match category {
        Category::Common => "common",
        Category::Emoji => "emoji",
        Category::Source(s) => s.label(),
    }
}

fn emoji_cell(ui: &mut Ui, rect: Rect, emoji: &Emoji, lit: bool) -> bool {
    let p = theme::palette(ui.ctx());
    let resp = ui.interact(rect, ui.scope_id().with((rect.min.y as i32, emoji.as_str())), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, emoji.name()));
    if lit || resp.hovered() {
        ui.painter().rect_filled(rect, RADIUS, if lit { p.control } else { p.hover });
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, emoji.as_str(), theme::message(20.0), p.ink);
    if resp.has_focus() {
        ui.painter().rect_stroke(rect, RADIUS, Stroke::new(theme::OUTLINE, p.ink), StrokeKind::Inside);
    }
    let clicked = resp.clicked();
    resp.on_hover_text(emoji.name());
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_ones_exist() {
        assert!(COMMON.iter().all(|name| template::built_in(name).is_some()));
    }

    #[test]
    fn finds_live_info_before_emoji() {
        let found = search("song");
        assert!(matches!(found[0], Found::Info(v) if v.label.starts_with("Song")));
        assert!(matches!(search("line")[0], Found::Line));
        assert!(search("cat").iter().any(|f| matches!(f, Found::Emoji(_))));
        assert!(search("zzzz").is_empty());
    }
}
