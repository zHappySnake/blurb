//! The middle of the window: the bubble as it's going to look, what there is to know about it, and what can be done with it.

use crate::app::App;
use crate::bubble::{self, Look};
use crate::live;
use crate::model::{MAX_CHARS, MAX_LINES, Shared};
use crate::pieces::{self, Info, Line, Piece};
use crate::popup::Kind;
use crate::strip::seconds;
use crate::template::{self, Source};
use crate::theme;
use crate::widgets::{self, Button, Icon, button, small_link};
use eframe::egui::{Align2, FontId, Id, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2};

/// The count of characters shows from here on.
const COUNT_FROM: usize = 120;

/// What to start an empty message with: the button, if it isn't the message itself, and the message.
const EXAMPLES: [(&str, &str); 4] = [
    ("", "Hey, come say hi! 👋"),
    ("", "It’s {{Time}} for me"),
    ("🎵 Song", "[[🎵 {{CurrentSong}}]]\n[[{{SongElapsed}} {{SongBar}} {{SongLength}}]]"),
    ("⛅ Weather", "[[{{WeatherIcon}} {{Temp}} in {{WeatherPlace}}]]"),
];

/// Something to know about the message, and what to do about it.
pub struct Notice {
    pub text: String,
    pub problem: bool,
    /// Offer to hide the lines with nothing to show for this one.
    hide: Option<Source>,
    fix: Option<Fix>,
}

impl Notice {
    pub fn has_buttons(&self) -> bool {
        self.hide.is_some() || self.fix.is_some()
    }
}

#[derive(Clone, Copy)]
enum Fix {
    RemoveUnknown,
    TurnOn(Source),
    SetUp(Source),
    Open(Source),
}

/// All live info in a message, also in groups and conditions.
fn infos(lines: &[Line]) -> Vec<Info> {
    let mut out = Vec::new();
    let looked_at = |c: &Option<crate::condition::Condition>| {
        c.as_ref().map(|c| {
            let (name, arg) = c.expr.split_once('|').map_or((c.expr.as_str(), None), |(n, a)| (n, Some(a.to_owned())));
            Info { name: name.trim().to_owned(), arg, hide: None }
        })
    };
    for line in lines {
        out.extend(line.hide.as_ref().and_then(looked_at));
        for piece in &line.pieces {
            match piece {
                Piece::Text(_) => {}
                Piece::Info(i) => {
                    out.push(i.clone());
                    out.extend(i.hide.as_ref().and_then(|h| looked_at(&h.condition)));
                }
                Piece::Group(g) => {
                    out.extend(looked_at(&g.rule));
                    out.extend(infos(&pieces::parse(&g.text)));
                }
            }
        }
    }
    out
}

impl App {
    /// What there is to know about the selected message, most important first.
    pub fn notices(&self, s: &Shared) -> Vec<Notice> {
        let mut out = Vec::new();
        let Some(clip) = self.selected.and_then(|id| s.project.get(id)) else { return out };
        let text = template::render(&clip.text);
        let (count, rows) = (text.chars().count(), text.split('\n').count());
        let problem = |text: String, fix| Notice { text, problem: true, hide: None, fix };
        if count > MAX_CHARS {
            let over = count - MAX_CHARS;
            let characters = if over == 1 { "character" } else { "characters" };
            out.push(problem(format!("{over} {characters} over the limit. VRChat cuts off the crossed-out text."), None));
        }
        if rows > MAX_LINES {
            let over = rows - MAX_LINES;
            let lines = if over == 1 { "line" } else { "lines" };
            out.push(problem(format!("{over} {lines} over the limit of {MAX_LINES}. VRChat cuts off the crossed-out text."), None));
        }
        let lines = pieces::parse(&clip.text);
        let infos = infos(&lines);
        if let Some(info) = infos.iter().find(|i| template::find(&i.name).is_none()) {
            let fix = self.bubble.first_unknown().map(|_| Fix::RemoveUnknown);
            out.push(problem(format!("Unknown live info: “{}”. VRChat shows the name.", info.name), fix));
        }
        let mut sources: Vec<Source> = Vec::new();
        for source in infos.iter().filter_map(|i| template::find(&i.name)).map(|v| v.source) {
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        for source in sources {
            let name = source.label();
            if !s.settings.uses(source) {
                out.push(problem(format!("{name} is turned off."), Some(Fix::TurnOn(source))));
                continue;
            }
            let is_missing = |i: &Info| {
                template::find(&i.name).is_some_and(|v| v.source == source) && template::value(&i.expr()).is_none()
            };
            let missing_in = |l: &Line| -> Vec<Info> {
                l.pieces.iter().filter_map(|p| if let Piece::Info(i) = p { Some(i.clone()) } else { None }).filter(is_missing).collect()
            };
            let missing: Vec<_> = lines.iter().map(|l| (l, missing_in(l))).filter(|m| !m.1.is_empty()).collect();
            if missing.is_empty() {
                continue;
            }
            let names: Vec<_> = missing.iter().flat_map(|m| &m.1).map(|i| i.name.clone()).collect();
            let Some(why) = live::missing(source, &s.settings, &names) else { continue };
            let open = missing.iter().any(|(l, infos)| l.hide.is_none() && infos.iter().any(|i| i.hide.is_none()));
            let so = match () {
                _ if open => ".",
                _ if missing.iter().any(|(l, _)| l.hide.is_none()) => ". The live info is hidden.",
                _ if missing.len() > 1 => ". The lines are hidden.",
                _ => ". The line is hidden.",
            };
            let fix = match source {
                Source::Computer => None,
                _ if live::has_settings(source) => Some(Fix::SetUp(source)),
                _ => Some(Fix::Open(source)),
            };
            // A city has to be entered either way.
            let hide = (open && source != Source::Weather).then_some(source);
            out.push(Notice { text: why + so, problem: false, hide, fix });
        }
        out
    }

    /// Returns the popup to open, if one was asked for.
    pub fn notice_buttons(&mut self, ui: &mut Ui, s: &mut Shared, notice: &Notice) -> Option<Kind> {
        if let Some(source) = notice.hide
            && button(ui, "Hide line when empty")
        {
            self.history.add_undo(&s.project);
            self.bubble.hide_missing(&mut s.project, source);
        }
        match notice.fix? {
            Fix::RemoveUnknown => {
                if button(ui, "Remove live info")
                    && let Some(piece) = self.bubble.first_unknown()
                {
                    self.history.add_undo(&s.project);
                    self.bubble.remove_piece(&mut s.project, piece);
                }
            }
            Fix::TurnOn(source) => {
                if button(ui, &format!("Turn on {}", source.label())) {
                    s.settings.set_uses(source, true);
                }
            }
            Fix::Open(source) => {
                if button(ui, &format!("Open {}", source.label())) {
                    self.popup = None;
                    self.go_to(crate::app::Page::Live, Some(source));
                }
            }
            Fix::SetUp(source) => {
                let open = self.is_open(Kind::SetUp(source));
                let resp = ui.add(Button::new(&format!("Set up {}", source.label())).open(open));
                self.set_up_button = Some(resp.id);
                if resp.clicked() {
                    return Some(Kind::SetUp(source));
                }
            }
        }
        None
    }

    /// Returns where the bubble is while it can be edited.
    pub fn show_stage(&mut self, ui: &mut Ui, s: &mut Shared, pos: f64) -> Option<Rect> {
        let ctx = ui.ctx().clone();
        let p = theme::palette(&ctx);
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        ui.painter().rect_filled(area, 0, p.well);
        theme::on_well(ui);

        let Some(selected) = self.selected else {
            let middle = area.center();
            ui.painter().text(middle - Vec2::new(0.0, 28.0), Align2::CENTER_CENTER, "No messages", FontId::proportional(15.0), p.ink);
            let row = Rect::from_min_size(Pos2::new(area.min.x, middle.y - 6.0), Vec2::new(area.width(), theme::CONTROL));
            widgets::centered(ui, "add first", row, |ui| {
                if ui.add(Button::new("Add message").icon(Icon::Plus)).clicked() {
                    self.add(s);
                }
            });
            return None;
        };

        let playing = s.playback.playing;
        let follow = playing && self.follow;
        let solid = s.playback.sending() && s.status.error.is_none();
        let current = if playing { s.project.shown_at(pos).cloned() } else { None };

        // ---- From the bottom up: buttons, notes, progress ----
        let bar = Rect::from_min_max(Pos2::new(area.min.x, area.max.y - 44.0), area.max);
        let notes_id = Id::unique("notes height");
        let notes_height: f32 = ctx.data(|d| d.get_temp(notes_id)).unwrap_or(12.0);
        let notes = Rect::from_min_max(Pos2::new(area.min.x + 16.0, bar.min.y - notes_height), Pos2::new(area.max.x - 16.0, bar.min.y));
        let line = Rect::from_min_max(Pos2::new(area.min.x, notes.min.y - 4.0), Pos2::new(area.max.x, notes.min.y));
        let done = current.as_ref().map(|c| ((pos - c.start) / c.duration) as f32).or(playing.then_some(0.0));
        widgets::progress(ui, line, done);

        // ---- What's being shown ----
        if playing {
            let caption = match &current {
                None => "Pause",
                Some(c) if follow || c.id == selected => "Current message",
                Some(_) => "Another message is current",
            };
            let row = Rect::from_min_size(area.min + Vec2::new(0.0, 8.0), Vec2::new(area.width(), 20.0));
            widgets::centered(ui, "caption", row, |ui| {
                widgets::small_muted_line(ui, caption);
                if !follow && small_link(ui, "Follow playback").clicked() {
                    self.follow = true;
                }
            });
        }

        // ---- The bubble ----
        let sky = Rect::from_min_max(Pos2::new(area.min.x, area.min.y + 32.0), Pos2::new(area.max.x, line.min.y));
        let raised = playing && s.status.error.is_none();
        let lift = 8.0 + 24.0 * ctx.animate_bool_with_time(Id::unique("bubble raised"), raised, theme::CHANGE);
        let mut inner = ui.new_child(UiBuilder::new().id_salt("bubble").max_rect(sky));
        let mut place = None;
        let mut out = bubble::Output::default();
        ScrollArea::vertical().id_salt(("bubble", selected)).auto_shrink(false).stick_to_bottom(true).show(&mut inner, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if follow {
                let text = current.as_ref().map(|c| template::render_layers(std::slice::from_ref(&c.text))).unwrap_or_default();
                if bubble::finished(ui, &text, solid, lift, sky.height()) {
                    self.edit_current(s, pos);
                }
                return;
            }
            let open = match self.popup.as_ref().map(|p| p.kind) {
                Some(Kind::Part(target)) => Some(target),
                _ => None,
            };
            let look = Look { solid, lift, height: sky.height(), mark: self.is_open(Kind::Insert), open };
            out = self.bubble.show(ui, &mut s.project, selected, &look);
            place = out.rect;
        });
        if let Some((target, anchor)) = out.clicked {
            self.toggle(&ctx, Kind::Part(target), anchor);
        }
        if out.left {
            ctx.memory_mut(|m| m.request_focus(crate::strip::card_id(selected)));
        }

        // ---- Notes ----
        let mut height = 12.0;
        if !follow {
            let row = notes.shrink2(Vec2::new(0.0, 6.0));
            let all = self.notices(s);
            if self.bubble.is_empty() {
                height = 12.0 + widgets::centered(ui, "examples", row, |ui| {
                    widgets::muted_line(ui, "Examples");
                    for (label, text) in EXAMPLES {
                        let shown = if label.is_empty() { template::render(text) } else { label.to_owned() };
                        if button(ui, &shown) {
                            self.use_example(s, text);
                        }
                    }
                });
            } else if let Some(notice) = all.first() {
                let mut open = None;
                height = 12.0 + widgets::centered(ui, "note", row, |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    widgets::note_line(ui, &notice.text, notice.problem);
                    open = self.notice_buttons(ui, s, notice);
                    if all.len() > 1 {
                        let more = widgets::link(ui, &format!("{} more", all.len() - 1));
                        if more.clicked() {
                            self.toggle(&ctx, Kind::Notes, more.id);
                        }
                    }
                });
                if let (Some(kind), Some(anchor)) = (open, self.set_up_button) {
                    self.toggle(&ctx, kind, anchor);
                }
            }
        }
        let height = if height > 12.0 { height.max(44.0) } else { height };
        if (height - notes_height).abs() > 0.5 {
            ctx.data_mut(|d| d.insert_temp(notes_id, height));
            ctx.request_discard("notes");
            ctx.request_repaint();
        }

        // ---- What to do with the message ----
        let row = Rect::from_min_size(bar.min, Vec2::new(bar.width(), theme::CONTROL));
        widgets::centered(ui, if follow { "follow bar" } else { "bar" }, row, |ui| {
            if follow {
                if ui.add_enabled(current.is_some(), Button::new("Edit message")).clicked() {
                    self.edit_current(s, pos);
                }
                return;
            }
            let insert = ui.add(Button::new("Insert").icon(Icon::Plus).open(self.is_open(Kind::Insert)));
            self.insert_button = Some(insert.id);
            if insert.clicked() {
                self.toggle(&ctx, Kind::Insert, insert.id);
            }
            insert.on_hover_text("Live info, emoji or a new line (Ctrl+K)");
            let Some(clip) = s.project.get(selected) else { return };
            let kind = Kind::Timing(selected);
            let time = ui.add(Button::new(&format!("Show for {}", seconds(clip.duration))).open(self.is_open(kind)));
            if time.clicked() {
                self.toggle(&ctx, kind, time.id);
            }
            time.on_hover_text("Duration, pause and start time");
            let more = ui.add(Button::icon_only(Icon::Dots, "Message options").open(self.is_open(Kind::Message)));
            if more.clicked() {
                self.toggle(&ctx, Kind::Message, more.id);
            }
            more.on_hover_text("Message options");
            let count = template::render(&clip.text).chars().count();
            if count >= COUNT_FROM {
                widgets::small_muted_line(ui, &format!("{count} of {MAX_CHARS} characters"));
            }
        });
        place
    }

    fn use_example(&mut self, s: &mut Shared, text: &str) {
        self.history.add_undo(&s.project);
        for source in template::sources(text) {
            s.settings.set_uses(source, true);
        }
        if let Some(clip) = self.selected.and_then(|id| s.project.get_mut(id)) {
            clip.text = text.to_owned();
        }
        self.bubble.write();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_only_use_what_exists() {
        for (_, text) in EXAMPLES {
            assert!(infos(&pieces::parse(text)).iter().all(|i| template::built_in(&i.name).is_some()));
        }
        assert_eq!(template::render(EXAMPLES[0].1), EXAMPLES[0].1);
    }

    #[test]
    fn finds_all_live_info() {
        let text = "[[hide if CPU above \"80\": {{Time}}]]\na [[hide if GPU is empty: {{Song}}]] [[{{Artist}} by {{Album}}]]";
        let names: Vec<_> = infos(&pieces::parse(text)).into_iter().map(|i| i.name).collect();
        assert_eq!(names, ["CPU", "Time", "Song", "GPU", "Artist", "Album"]);
    }
}
