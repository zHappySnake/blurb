//! Main window: puts its parts together, and handles keys, undo and saving.

use crate::bubble::{self, Bubble};
use crate::insert;
use crate::model::{Clip, MAX_SECONDS, MIN_LENGTH, NEW_SECONDS, Project, SaveFile, Shared};
use crate::popup::{Kind, PlaceEdit, Popup};
use crate::strip::{self, Strip, card_id};
use crate::template::Source;
use crate::theme::{self, CONTROL};
use crate::timeline::{self, Timeline};
use crate::widgets::{self, Button, Icon, Number};
use crate::{extensions, headset, heart, music, name, update, weather, whats_new};
use eframe::egui::{
    self, Align, CentralPanel, Context, FontId, Frame, Id, Key, Layout, Margin, Modifiers, Panel, Pos2, Sense, Ui, Vec2,
    ViewportCommand, util::undoer::Undoer,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long it says what just happened.
const SAID: Duration = Duration::from_secs(8);
const STATUS: Duration = Duration::from_secs(6);
/// What older versions keep as the version of their welcome tour. They'd show it again for less.
const TOUR: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Live,
    VrChat,
    Updates,
    Help,
}

impl Page {
    pub fn label(self) -> &'static str {
        match self {
            Self::Live => "Live info",
            Self::VrChat => "VRChat",
            Self::Updates => "Updates",
            Self::Help => "Help",
        }
    }
}

pub struct App {
    shared: Arc<Mutex<Shared>>,
    save_path: Option<PathBuf>,
    last_saved: String,
    last_save_check: Instant,
    pub history: Undoer<Project>,

    /// The message that's being edited. There's always one, unless there are none.
    pub selected: Option<u64>,
    pub bubble: Bubble,
    pub strip: Strip,
    pub timeline: Timeline,
    /// While playing, show what's playing instead of the selected message.
    pub follow: bool,

    /// The settings are open instead of the messages.
    pub page_open: bool,
    pub page: Page,
    /// The live info source whose page is open.
    pub source: Option<Source>,
    pub focus_address: bool,
    /// A test message was sent.
    pub tested: bool,
    /// Why a button for extensions didn't work.
    pub problem: Option<String>,

    pub popup: Option<Popup>,
    pub insert: insert::State,
    pub place: Option<PlaceEdit>,
    /// The mouse button that's down closed a popup, and should do nothing else on the timeline.
    pub pressed_away: bool,
    pub insert_button: Option<Id>,
    pub set_up_button: Option<Id>,
    pub start_button: Option<Id>,

    said: Option<(String, Instant)>,
    pub status: Option<(&'static str, Instant)>,
    /// What's new, for the Updates page, and whether that wasn't opened since the last update.
    pub news: &'static [whats_new::Notes],
    pub news_due: bool,
    /// Whether a text field had the keyboard in the last frame.
    typing: bool,
    title: &'static str,
    /// Location text and when it last changed, so typing doesn't geocode every prefix.
    weather_edit: (String, Instant),
}

fn save_path() -> Option<PathBuf> {
    crate::name::config_dir().map(|d| d.join("project.json"))
}

pub fn load() -> SaveFile {
    let mut file: SaveFile = save_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    file.settings.guess_uses(&file.project);
    file
}

impl App {
    pub fn new(shared: Arc<Mutex<Shared>>) -> Self {
        let (last_saved, news) = {
            let mut s = shared.lock().unwrap();
            let last_saved = serialize(&s);
            let news = whats_new::after_update(&s.settings);
            let settings = &mut s.settings;
            // Whoever used an older version has been told already.
            settings.osc_shown.get_or_insert(settings.tour_seen > 0);
            settings.tour_seen = settings.tour_seen.max(TOUR);
            if news.is_empty() {
                settings.version_seen = update::Version::current().to_string();
            }
            (last_saved, news)
        };
        Self {
            shared,
            save_path: save_path(),
            last_saved,
            last_save_check: Instant::now(),
            history: Undoer::default(),
            selected: None,
            bubble: Bubble::default(),
            strip: Strip::default(),
            timeline: Timeline::default(),
            follow: false,
            page_open: false,
            page: Page::Live,
            source: None,
            focus_address: false,
            tested: false,
            problem: None,
            popup: None,
            insert: insert::State::default(),
            place: None,
            pressed_away: false,
            insert_button: None,
            set_up_button: None,
            start_button: None,
            said: None,
            status: None,
            news: if news.is_empty() { whats_new::latest() } else { news },
            news_due: !news.is_empty(),
            typing: false,
            title: name::NAME,
            weather_edit: (String::new(), Instant::now()),
        }
    }

    fn autosave(&mut self, force: bool) {
        if !force && self.last_save_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_save_check = Instant::now();
        let json = serialize(&self.shared.lock().unwrap());
        if json == self.last_saved {
            return;
        }
        if let Some(path) = &self.save_path {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            // Write-then-rename so a crash never leaves a truncated file.
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, &json).is_ok() && std::fs::rename(&tmp, path).is_ok() {
                self.last_saved = json;
            }
        }
    }

    /// Open a page of the settings.
    pub fn go_to(&mut self, page: Page, source: Option<Source>) {
        (self.page_open, self.page, self.source) = (true, page, source);
        self.tested = false;
        self.problem = None;
    }

    /// Say what just happened, next to the button to undo it.
    pub fn say(&mut self, text: &str) {
        self.said = Some((text.to_owned(), Instant::now()));
    }

    pub fn said(&self) -> &str {
        self.said.as_ref().map_or("", |s| &s.0)
    }
}

/// Playing.
impl App {
    pub fn play(&mut self, s: &mut Shared, send: bool) {
        s.playback.seek(0.0);
        s.playback.start(send, s.project.length);
        self.follow = true;
        self.popup = None;
    }

    pub fn stop(&mut self, s: &mut Shared) {
        s.playback.set_playing(false, s.project.length);
        self.follow = false;
        self.rest_at_selected(s);
    }

    pub fn start_or_stop(&mut self, ctx: &Context, s: &mut Shared) {
        if s.playback.sending() {
            return self.stop(s);
        }
        if s.project.clips.iter().all(|c| c.text.trim().is_empty()) {
            self.status = Some(("All messages are empty.", Instant::now()));
            self.page_open = false;
            self.popup = None;
            if s.project.clips.is_empty() {
                self.add(s);
            } else {
                self.bubble.write();
            }
            return;
        }
        if s.settings.osc_shown != Some(true) {
            return self.open(ctx, Kind::TurnOnOsc, self.start_button.unwrap_or(Id::unique("start")));
        }
        self.play(s, true);
    }

    /// While stopped, the position stays within the message that's selected.
    fn rest_at_selected(&self, s: &mut Shared) {
        let pos = s.playback.position(s.project.length);
        if !s.playback.playing
            && let Some(c) = self.selected.and_then(|id| s.project.get(id))
            && !(c.start..c.end()).contains(&pos)
        {
            s.playback.seek(c.start);
        }
    }

    pub fn edit_current(&mut self, s: &Shared, pos: f64) {
        if let Some(c) = s.project.shown_at(pos) {
            self.selected = Some(c.id);
        }
        self.follow = false;
        self.bubble.write();
    }

    pub fn go_to_start(&mut self, s: &mut Shared) {
        s.playback.seek(0.0);
        if !s.playback.playing {
            self.selected = s.project.order().first().map(|c| c.id);
            self.reveal();
        }
    }
}

/// Changing messages.
impl App {
    fn reveal(&mut self) {
        self.strip.reveal = true;
        self.timeline.reveal();
    }

    pub fn select(&mut self, s: &mut Shared, id: u64) {
        self.selected = Some(id);
        self.follow = false;
        self.rest_at_selected(s);
        self.reveal();
    }

    pub fn undo(&mut self, project: &mut Project) {
        if let Some(p) = self.history.undo(project).cloned() {
            self.restore(project, p);
        }
    }

    pub fn redo(&mut self, project: &mut Project) {
        if let Some(p) = self.history.redo(project).cloned() {
            self.restore(project, p);
        }
    }

    /// Go to another state of the project and select the message that changed.
    fn restore(&mut self, project: &mut Project, to: Project) {
        if let Some(c) = to.clips.iter().find(|c| project.get(c.id) != Some(*c)) {
            self.selected = Some(c.id);
        }
        *project = to;
        self.popup = None;
        self.place = None;
        self.said = None;
        self.reveal();
    }

    pub fn add(&mut self, s: &mut Shared) {
        self.history.add_undo(&s.project);
        let id = s.project.append(NEW_SECONDS, String::new());
        self.page_open = false;
        self.popup = None;
        self.select(s, id);
        self.bubble.write();
    }

    pub fn duplicate(&mut self, project: &mut Project) {
        self.history.add_undo(project);
        if let Some(copy) = self.selected.and_then(|id| project.duplicate(id)) {
            self.selected = Some(copy);
            self.follow = false;
            self.reveal();
        }
    }

    pub fn delete(&mut self, s: &mut Shared) {
        let Some(id) = self.selected else { return };
        let order: Vec<_> = s.project.order().iter().map(|c| c.id).collect();
        let Some(at) = order.iter().position(|&i| i == id) else { return };
        // So that undo brings back exactly what there was, however recent the last change is.
        self.history.add_undo(&s.project);
        s.project.delete(id, s.settings.timeline);
        self.selected = order.get(at + 1).or(at.checked_sub(1).and_then(|i| order.get(i))).copied();
        self.say("Message deleted");
        self.rest_at_selected(s);
        self.reveal();
    }

    /// Swap the selected message with the one before or after it.
    pub fn move_message(&mut self, s: &mut Shared, later: bool) {
        let Some(id) = self.selected else { return };
        self.history.add_undo(&s.project);
        s.project.move_by_one(id, later);
        self.rest_at_selected(s);
        self.reveal();
    }
}

/// Keys.
impl App {
    fn keys(&mut self, ctx: &Context, s: &mut Shared) {
        let focused = ctx.memory(|m| m.focused());
        let writing = focused == Some(bubble::text_id());
        let typing = ctx.text_edit_focused();
        let was_typing = std::mem::replace(&mut self.typing, typing);
        let press = |modifiers: Modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        let open = self.popup.is_some() || egui::Popup::is_any_open(ctx);
        let messages = !self.page_open;

        if press(Modifiers::COMMAND, Key::Enter) {
            self.start_or_stop(ctx, s);
            return;
        }
        if open {
            return;
        }
        if !typing || writing {
            // The text field only knows its own changes, so undo is for all messages there too.
            let redo = press(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || press(Modifiers::COMMAND, Key::Y);
            if redo {
                self.redo(&mut s.project);
            } else if press(Modifiers::COMMAND, Key::Z) {
                self.undo(&mut s.project);
            }
            if messages && self.selected.is_some() && press(Modifiers::COMMAND, Key::K) {
                if s.playback.playing && self.follow {
                    self.edit_current(s, s.playback.position(s.project.length));
                }
                let anchor = self.insert_button.unwrap_or(bubble::text_id());
                self.open(ctx, Kind::Insert, anchor);
                return;
            }
        }
        if typing {
            return;
        }
        if !messages {
            if !was_typing && press(Modifiers::NONE, Key::Escape) {
                self.page_open = false;
            }
            return;
        }
        if press(Modifiers::COMMAND, Key::N) {
            return self.add(s);
        }
        let mut refocus = false;
        if self.selected.is_some() && press(Modifiers::COMMAND, Key::D) {
            self.duplicate(&mut s.project);
            refocus = true;
        }
        // The message the keyboard is on. Its other keys only work there.
        let on = s.project.clips.iter().map(|c| c.id).find(|&id| focused == Some(card_id(id)));
        if focused.is_none() || on.is_some() {
            if press(Modifiers::NONE, Key::Space) {
                return self.start_or_stop(ctx, s);
            }
            if self.selected.is_some() && press(Modifiers::NONE, Key::Delete) {
                self.delete(s);
                refocus = true;
            }
        }
        if press(Modifiers::NONE, Key::Home) {
            self.go_to_start(s);
            refocus = true;
        }
        if let Some(id) = on.filter(|&id| s.project.get(id).is_some()) {
            refocus |= self.card_keys(ctx, s, id);
        }
        if refocus
            && on.is_some()
            && !ctx.memory(|m| m.has_focus(bubble::text_id()))
            && let Some(id) = self.selected
        {
            ctx.memory_mut(|m| m.request_focus(card_id(id)));
        }
    }

    /// Keys for the message with this id. Returns whether the keyboard should follow the selection.
    fn card_keys(&mut self, ctx: &Context, s: &mut Shared, id: u64) -> bool {
        let press = |modifiers: Modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        if press(Modifiers::NONE, Key::Enter) {
            self.select(s, id);
            self.bubble.write();
            return false;
        }
        for (key, later) in [(Key::ArrowLeft, false), (Key::ArrowRight, true)] {
            let fine = press(Modifiers::ALT | Modifiers::SHIFT, key);
            if fine || press(Modifiers::ALT, key) {
                self.select(s, id);
                if s.settings.timeline {
                    let by = if fine { 0.05 } else { 0.25 };
                    s.project.nudge(id, if later { by } else { -by });
                    self.rest_at_selected(s);
                } else {
                    self.move_message(s, later);
                }
                return true;
            }
            if press(Modifiers::NONE, key) {
                let order: Vec<_> = s.project.order().iter().map(|c| c.id).collect();
                let at = order.iter().position(|&i| i == id).unwrap_or(0);
                let to = if later { at + 1 } else { at.wrapping_sub(1) };
                if let Some(&to) = order.get(to) {
                    self.select(s, to);
                }
                return true;
            }
        }
        if s.settings.timeline {
            for (key, up) in [(Key::ArrowUp, true), (Key::ArrowDown, false)] {
                if press(Modifiers::ALT, key) {
                    self.select(s, id);
                    self.history.add_undo(&s.project);
                    if !s.project.change_layer(id, up) {
                        self.say("The layer has a message at the same time.");
                    }
                    return true;
                }
            }
        }
        false
    }
}

/// The strip at the bottom.
impl App {
    fn show_strip(&mut self, ui: &mut Ui, s: &mut Shared, pos: f64) {
        let ctx = ui.ctx().clone();
        let tight = ui.available_width() < 760.0;
        let timing = s.settings.timeline;
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), CONTROL), Layout::left_to_right(Align::Center), |ui| {
            let menu = ui.add(Button::new("Messages").end(Icon::Down).open(self.is_open(Kind::Messages)));
            if menu.clicked() {
                self.toggle(&ctx, Kind::Messages, menu.id);
            }
            if ui.add(Button::new("Add message").icon(Icon::Plus)).clicked() {
                self.add(s);
            }
            let undo = if timing && tight { Button::icon_only(Icon::Undo, "Undo") } else { Button::new("Undo").icon(Icon::Undo) };
            if ui.add_enabled(self.history.has_undo(&s.project), undo).on_hover_text("Ctrl+Z").clicked() {
                self.undo(&mut s.project);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let views = [(false, "Order", "One message after another"), (true, "Timing", "Exact times and overlaps")];
                if let Some(view) = widgets::segments(ui, timing, &views) {
                    s.settings.timeline = view;
                    self.popup = None;
                    self.reveal();
                }
                if timing {
                    // From right to left.
                    if !self.timeline.fit && widgets::button(ui, "Show all") {
                        self.timeline.fit = true;
                    }
                    ui.label("s");
                    let shortest = s.project.last_end().max(MIN_LENGTH);
                    ui.add(Number::new(&mut s.project.length, shortest..=MAX_SECONDS.max(shortest), 0.5).bare());
                    ui.label(if tight { "Repeat" } else { "Repeat after" });
                }
                let room = ui.available_width();
                if room > 40.0 && !self.said().is_empty() {
                    let p = theme::palette(ui.ctx());
                    let text = widgets::one_line(ui, self.said(), FontId::proportional(13.0), p.muted, room - 8.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(room, CONTROL), Sense::hover());
                    ui.painter().galley(Pos2::new(rect.min.x, rect.center().y - text.size().y / 2.0), text, p.muted);
                }
            });
        });

        let playing = s.playback.playing;
        let current = if playing { s.project.shown_at(pos).map(|c| c.id) } else { None };
        let selected = self.selected.filter(|_| !(playing && self.follow));
        let sending = s.playback.sending();
        let mut menu = None;
        if timing {
            let room = if ui.ctx().content_rect().height() < 560.0 { 150.0 } else { 178.0 };
            let look = timeline::Look { playhead: pos, selected, current, sending, room, ignore_click: self.pressed_away };
            let before = s.project.clone();
            let out = self.timeline.show(ui, &mut s.project, &look);
            if out.changing {
                self.history.add_undo(&before);
            }
            if let Some(t) = out.seek {
                s.playback.seek(t);
                self.follow = playing;
                if !playing && let Some(c) = s.project.shown_at(t) {
                    self.selected = Some(c.id);
                }
            }
            if let Some(id) = out.picked.or(out.added) {
                self.selected = Some(id);
                self.follow = false;
            }
            if out.added.is_some() {
                self.bubble.write();
            }
            menu = out.menu;
        } else {
            let look = strip::Look { selected, current, sending };
            let out = self.strip.show(ui, &s.project, &look);
            if let Some(id) = out.picked {
                self.select(s, id);
            }
            if let Some(pause) = out.pause {
                self.toggle(&ctx, pause.map_or(Kind::EndPause, Kind::Timing), strip::pause_id(pause));
            }
            if let Some((id, next)) = out.moved {
                self.history.add_undo(&s.project);
                s.project.move_before(id, next);
                self.select(s, id);
            }
            menu = menu.or(out.menu);
        }
        if let Some(id) = menu {
            self.select(s, id);
            self.open(&ctx, Kind::Message, card_id(id));
        }
        self.rest_at_selected(s);
    }
}

fn serialize(s: &Shared) -> String {
    #[derive(serde::Serialize)]
    struct Ref<'a> {
        project: &'a crate::model::Project,
        settings: &'a crate::model::Settings,
    }
    serde_json::to_string_pretty(&Ref { project: &s.project, settings: &s.settings }).unwrap_or_default()
}

impl App {
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let shared = self.shared.clone();
        let mut guard = shared.lock().unwrap();
        let s = &mut *guard;
        s.settings.look.apply(&ctx);

        if self.weather_edit.0 != s.settings.weather_location {
            self.weather_edit = (s.settings.weather_location.clone(), Instant::now());
        }
        if self.weather_edit.1.elapsed() >= Duration::from_millis(800) {
            weather::configure(&s.settings.weather_location, s.settings.weather_units);
        }
        heart::set_enabled(s.settings.uses(Source::Heart));
        self.said.take_if(|(_, at)| at.elapsed() > SAID);
        self.status.take_if(|(_, at)| at.elapsed() > STATUS);
        if !ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            self.pressed_away = false;
        }

        self.popup_input(&ctx, s);
        self.keys(&ctx, s);

        // There is always something to edit: what was picked, else what's nearest the playhead.
        let pos = s.playback.position(s.project.length);
        if self.selected.is_none_or(|id| s.project.get(id).is_none()) {
            let distance = |c: &Clip| (c.start - pos).max(pos - c.end()).max(0.0);
            let nearest = s.project.clips.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)));
            self.selected = nearest.map(|c| c.id);
        }
        self.rest_at_selected(s);
        let pos = s.playback.position(s.project.length);

        // ---- The window ----
        let plain = Frame::new().fill(theme::palette(&ctx).ground);
        Panel::top("top").exact_size(56.0).frame(plain).show_separator_line(false).show(ui, |ui| self.top_bar(ui, s));
        let mut bubble = None;
        if self.page_open {
            CentralPanel::default().frame(plain).show(ui, |ui| self.show_settings(ui, s));
        } else {
            let frame = plain.inner_margin(Margin { left: 12, right: 12, top: 8, bottom: 12 });
            Panel::bottom("strip").resizable(false).frame(frame).show_separator_line(false).show(ui, |ui| self.show_strip(ui, s, pos));
            CentralPanel::default().frame(plain).show(ui, |ui| bubble = self.show_stage(ui, s, pos));
        }
        self.show_popup(&ctx, s, bubble);

        // After everything that changes the settings.
        music::configure(s.settings.music_player, &s.settings.music_symbols);
        headset::configure(&s.settings.headset_charging);
        extensions::configure(&s.settings);

        let title = if s.playback.sending() { "Blurb: sending" } else { name::NAME };
        if title != self.title {
            self.title = title;
            ctx.send_viewport_cmd(ViewportCommand::Title(title.into()));
        }
        self.history.feed_state(ctx.input(|i| i.time), &s.project);
        let playing = s.playback.playing;
        drop(guard);
        // Keep going: smooth while playing, once a second otherwise, for the time and other values.
        let busy = playing || self.place.is_some();
        ctx.request_repaint_after(if busy { Duration::from_millis(33) } else { Duration::from_secs(1) });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
        self.autosave(false);
        // `main` starts the new version once the window is closed.
        if update::install_status() == update::Install::Done {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.autosave(true);
        heart::shutdown();
        // After an update, the new version does this when it quits.
        #[cfg(target_os = "macos")]
        if update::install_status() != update::Install::Done {
            crate::install::rename_app();
        }
        // Clear the bubble on exit.
        let s = self.shared.lock().unwrap();
        if s.playback.sending()
            && let Ok(sender) = crate::osc::Sender::new()
        {
            let _ = sender.chatbox(&s.settings.target(), "", false);
        }
    }
}
