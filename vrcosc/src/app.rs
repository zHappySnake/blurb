//! Main window: puts the preview, messages, editor and settings together, plus shortcuts, undo and autosave.

use crate::dialog::{self, Dialog, Page};
use crate::editor::{self, Editor};
use crate::messages::{self, Messages};
use crate::model::{Clip, MIN_LENGTH, Project, SaveFile, Shared};
use crate::palette::{self, Palette};
use crate::template::Source;
use crate::timeline::{NEW_CLIP_LEN, Timeline};
use crate::tour::{self, Places, Progress, Tour};
use crate::{extension_menu, extensions, headset, heart, music, piece_editor, stage, template, theme, update, weather, whats_new};
use eframe::egui::{self, Align2, Area, Frame, Margin, Order, Popup, util::undoer::Undoer};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const KEYS: [(&str, &str); 6] = [
    ("Space", "Start sending, or stop"),
    ("Home", "Back to the start"),
    ("Delete", "Delete the message"),
    ("Ctrl+D", "Duplicate it"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Shift+Z", "Redo"),
];

/// How long the note after deleting a message stays.
const DELETED_NOTE: Duration = Duration::from_secs(8);

pub struct App {
    shared: Arc<Mutex<Shared>>,
    /// Also keeps which message is selected when the list is showing.
    timeline: Timeline,
    messages: Messages,
    /// When a message was deleted, and the project right after. The note goes away once anything else changes.
    deleted: Option<(Instant, Project)>,
    /// Asking before a project that needs the timeline is turned into a list.
    ask_line_up: bool,
    save_path: Option<PathBuf>,
    last_saved: String,
    last_save_check: Instant,
    editor: Editor,
    palette: Palette,
    extension_menu: extension_menu::Menu,
    dialog: Option<Dialog>,
    /// What the dialog about a piece of a message is editing.
    piece: Option<piece_editor::Editor>,
    history: Undoer<Project>,
    tour: Tour,
    /// What the dialog about new versions lists.
    news: &'static [whats_new::Notes],
    /// It still has to be shown after an update.
    news_due: bool,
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
        let mut tour = Tour::default();
        let (last_saved, news) = {
            let s = shared.lock().unwrap();
            if s.settings.tour_seen < tour::VERSION {
                tour.start();
            }
            (serialize(&s), whats_new::after_update(&s.settings))
        };
        Self {
            shared,
            timeline: Timeline::default(),
            messages: Messages::default(),
            deleted: None,
            ask_line_up: false,
            save_path: save_path(),
            last_saved,
            last_save_check: Instant::now(),
            editor: Editor::default(),
            palette: Palette::default(),
            extension_menu: extension_menu::Menu::default(),
            dialog: None,
            piece: None,
            history: Undoer::default(),
            tour,
            news,
            news_due: !news.is_empty(),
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
}

impl App {
    fn open(&mut self, dialog: Dialog) {
        match dialog {
            Dialog::LiveInfo => self.palette.open(),
            Dialog::Extensions(Some(source)) => self.extension_menu.selected = source,
            _ => {}
        }
        self.ask_line_up = false;
        self.dialog = Some(dialog);
    }

    fn show_dialog(&mut self, ctx: &egui::Context, s: &mut Shared) {
        let Some(dialog) = self.dialog else { return };
        if dialog == Dialog::Piece {
            let Some(mut piece) = self.piece.take() else {
                self.dialog = None;
                return;
            };
            let title = piece.title();
            let (next, closed) = dialog::small(ctx, &title, |ui| piece.show(ui, &mut s.settings));
            if closed {
                piece.finish(&mut s.project);
                self.dialog = next;
                ctx.request_repaint();
            } else {
                self.piece = Some(piece);
            }
            return;
        }
        let (next, closed) = match dialog {
            Dialog::Piece => return,
            Dialog::WhatsNew => dialog::small(ctx, "What's new", |ui| (whats_new::show(ui, self.news), Some(dialog))),
            Dialog::Settings(page) => dialog::show(ctx, "Settings", |ui| self.settings(ui, s, page)),
            Dialog::Extensions(_) => dialog::show(ctx, "Extensions", |ui| {
                self.extension_menu.show(ui, &mut s.settings).or(Some(dialog))
            }),
            Dialog::LiveInfo => dialog::show(ctx, "Add live info", |ui| match self.palette.live(ui, &mut s.settings) {
                Some(palette::Picked::Text(text)) => {
                    if let Some(id) = self.timeline.selected {
                        self.editor.insert(&mut s.project, id, &text);
                    }
                    None
                }
                Some(palette::Picked::Extensions) => Some(Dialog::Extensions(None)),
                Some(palette::Picked::Settings(source)) => Some(Dialog::Settings(Page::Extension(source))),
                None => Some(dialog),
            }),
        };
        self.dialog = next.filter(|_| !closed);
        if self.dialog != Some(dialog) {
            // What's behind it may look different now.
            ctx.request_repaint();
        }
    }

    /// Returns the page to show next, or `None` to close.
    fn settings(&mut self, ui: &mut egui::Ui, s: &mut Shared, page: Page) -> Option<Dialog> {
        let mut next = None;
        let mut news = false;
        let mut stay = true;
        let custom = extensions::loaded().into_iter().map(|e| Source::Custom(e.id));
        let own: Vec<_> = Source::ALL.into_iter().chain(custom).filter(|&x| s.settings.uses(x) && palette::has_settings(x)).collect();
        // It may have been removed or turned off.
        let page = match page {
            Page::Extension(source) if !own.contains(&source) => Page::Messages,
            page => page,
        };
        let (page, ()) = dialog::columns(
            ui,
            0.0,
            |page: &Page| egui::Id::unique(("settings", page.label())),
            |ui| {
                let mut chosen = page;
                for p in Page::ALL {
                    if dialog::choice(ui, p == page, p.label(), theme::TEXT) {
                        chosen = p;
                    }
                }
                if !own.is_empty() {
                    ui.add_space(10.0);
                    dialog::heading(ui, "Extensions");
                }
                for &source in &own {
                    let p = Page::Extension(source);
                    if dialog::choice(ui, p == page, p.label(), theme::source(source)) {
                        chosen = p;
                    }
                }
                chosen
            },
            |ui, page| match page {
                Page::Messages => self.message_settings(ui, s),
                Page::VrChat => {
                    dialog::heading(ui, "Nothing showing up in VRChat?");
                    stage::troubleshooting(ui, &mut s.settings);
                    ui.add_space(10.0);
                    dialog::heading(ui, "Connection");
                    stage::connection_settings(ui, &mut s.settings);
                }
                &Page::Extension(source) => {
                    ui.label(egui::RichText::new(source.label()).font(theme::medium(17.0)).color(theme::source(source)));
                    ui.add_space(4.0);
                    ui.push_id(source.label(), |ui| palette::setup(ui, source, &mut s.settings, &mut self.palette));
                    ui.add_space(10.0);
                    if ui.link("What it can show").clicked() {
                        next = Some(source);
                    }
                }
                Page::Updates => {
                    stage::update_settings(ui, &mut s.settings);
                    news = ui.link("What's new in this version").clicked();
                }
                Page::Help => {
                    if ui.button("Show the welcome tour").clicked() {
                        self.tour.start();
                        stay = false;
                    }
                    ui.add_space(10.0);
                    dialog::heading(ui, "Keys");
                    egui::Grid::new("keys").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                        for (key, does) in KEYS {
                            ui.label(egui::RichText::new(key).color(theme::MUTED));
                            ui.label(does);
                            ui.end_row();
                        }
                    });
                }
            },
        );
        if news {
            self.news = whats_new::latest();
            return Some(Dialog::WhatsNew);
        }
        if let Some(source) = next {
            self.extension_menu.selected = source;
            return Some(Dialog::Extensions(Some(source)));
        }
        stay.then_some(Dialog::Settings(page))
    }

    fn message_settings(&mut self, ui: &mut egui::Ui, s: &mut Shared) {
        dialog::heading(ui, "How to arrange them");
        let list = ui.radio(!s.settings.timeline, "List: one after another");
        theme::paragraph(ui, egui::RichText::new("Enough for most.").small().color(theme::MUTED));
        ui.add_space(2.0);
        let timeline = ui.radio(s.settings.timeline, "Timeline: free placement");
        theme::paragraph(ui, egui::RichText::new("For messages that overlap, pauses and exact times.").small().color(theme::MUTED));
        if timeline.clicked() {
            s.settings.timeline = true;
            self.ask_line_up = false;
        } else if list.clicked() && s.settings.timeline {
            // Only asks when the list can't show everything.
            self.ask_line_up = !s.project.is_list();
            s.settings.timeline = self.ask_line_up;
        }
        if self.ask_line_up {
            let question = "The list plays messages one after another. Pauses go away, and messages that overlap take turns instead.";
            theme::paragraph(ui, egui::RichText::new(question).color(theme::WARN));
            ui.horizontal(|ui| {
                if ui.button("Switch to the list").clicked() {
                    self.history.add_undo(&s.project);
                    s.project.line_up();
                    s.settings.timeline = false;
                    self.ask_line_up = false;
                }
                if ui.button("Cancel").clicked() {
                    self.ask_line_up = false;
                }
            });
        }
        ui.add_space(10.0);
        dialog::heading(ui, "Sound");
        ui.add(theme::Switch::new(&mut s.settings.notify_sound, "Play VRChat's sound for each message"));
    }

    fn undo_items(&mut self, ui: &mut egui::Ui, project: &mut Project) {
        if theme::menu_item(ui, self.history.has_undo(project), "Undo", "Ctrl+Z") {
            self.undo(project);
        }
        if theme::menu_item(ui, self.history.has_redo(project), "Redo", "Ctrl+Shift+Z") {
            self.redo(project);
        }
    }

    /// The right-click menu on empty space in the timeline.
    fn loop_items(&mut self, ui: &mut egui::Ui, s: &mut Shared, pos: f64) {
        let project = &mut s.project;
        if theme::menu_item(ui, true, "Add message", "") {
            self.add(project, pos, true);
        }
        if theme::menu_item(ui, true, "Add layer", "") {
            self.add_layer(project);
        }
        if let Some(layer) = self.timeline.menu_layer
            && theme::menu_item(ui, project.can_remove_layer(layer), "Remove this layer", "")
        {
            project.remove_layer(layer);
        }
        self.undo_items(ui, project);
        if theme::menu_item(ui, true, "Back to the start", "Home") {
            s.playback.seek(0.0);
        }
        if theme::menu_item(ui, !self.timeline.fit, "Show whole loop", "Ctrl+scroll") {
            self.timeline.fit = true;
        }
    }

    /// The buttons above the timeline.
    fn timeline_bar(&mut self, ui: &mut egui::Ui, project: &mut Project, pos: f64) {
        ui.horizontal(|ui| {
            // In a small window, the button to zoom out takes the place of the label.
            let label = self.timeline.fit || ui.available_width() >= 690.0;
            if ui.button("Add message").clicked() {
                self.add(project, pos, true);
            }
            if ui.button("Add layer").on_hover_text("Messages on higher layers cover the ones below").clicked() {
                self.add_layer(project);
            }
            ui.add_space(8.0);
            if label {
                ui.label("Starts over after");
            }
            let shortest = project.last_end().max(MIN_LENGTH);
            let length = theme::seconds(&mut project.length).range(shortest..=3600.0).speed(0.25);
            ui.add(length).on_hover_text("How long until the messages start over");
            if !self.timeline.fit && ui.button("Show everything").clicked() {
                self.timeline.fit = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                match messages::undo_buttons(ui, (self.history.has_undo(project), self.history.has_redo(project))) {
                    Some(messages::Action::Undo) => self.undo(project),
                    Some(_) => self.redo(project),
                    None => {}
                }
            });
        });
    }

    fn list_action(&mut self, s: &mut Shared, action: messages::Action) {
        use messages::Action;
        let project = &mut s.project;
        match action {
            Action::Add => self.add(project, 0.0, false),
            Action::Undo => self.undo(project),
            Action::Redo => self.redo(project),
            Action::Select(id) => {
                self.timeline.selected = Some(id);
                self.editor.focus = true;
            }
            Action::Move { id, down } => {
                self.timeline.selected = Some(id);
                project.list_move(id, down);
            }
            Action::Seconds(id, seconds) => project.list_set_duration(id, seconds),
            Action::Duplicate(id) => {
                self.timeline.selected = Some(id);
                self.duplicate(project, false);
            }
            Action::Delete(id) => {
                let keep = self.timeline.selected.filter(|&selected| selected != id);
                self.timeline.selected = Some(id);
                self.delete(project, false);
                self.timeline.selected = keep.or(self.timeline.selected);
            }
        }
    }

    /// Says a message was deleted and offers to bring it back.
    fn deleted_note(&mut self, ctx: &egui::Context, project: &mut Project) {
        if self.deleted.as_ref().is_some_and(|(at, after)| at.elapsed() > DELETED_NOTE || after != project) {
            self.deleted = None;
        }
        if self.deleted.is_none() {
            return;
        }
        let at = ctx.content_rect().center_bottom() - egui::vec2(0.0, 14.0);
        let note = Area::new(egui::Id::unique("deleted")).order(Order::Foreground).pivot(Align2::CENTER_BOTTOM).fixed_pos(at);
        let undo = note.show(ctx, |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Message deleted");
                    ui.button("Undo").clicked()
                })
                .inner
            })
            .inner
        });
        if undo.inner {
            self.undo(project);
        }
    }

    fn act(&mut self, project: &mut Project, action: Option<editor::Action>) {
        match action {
            Some(editor::Action::Delete) => self.delete(project, true),
            Some(editor::Action::Duplicate) => self.duplicate(project, true),
            Some(editor::Action::Edit(target)) => self.edit_piece(project, target),
            Some(editor::Action::LiveInfo) => self.open(Dialog::LiveInfo),
            // Straight to what there is to fill in.
            Some(editor::Action::SetUp(source)) if palette::has_settings(source) => self.open(Dialog::Settings(Page::Extension(source))),
            Some(editor::Action::SetUp(source)) => self.open(Dialog::Extensions(Some(source))),
            None => {}
        }
    }

    fn edit_piece(&mut self, project: &Project, target: piece_editor::Target) {
        self.piece = self.timeline.selected.and_then(|id| piece_editor::Editor::open(project, id, target));
        if self.piece.is_some() {
            self.open(Dialog::Piece);
        }
    }

    fn undo(&mut self, project: &mut Project) {
        if let Some(p) = self.history.undo(project).cloned() {
            self.restore(project, p);
        }
    }

    fn redo(&mut self, project: &mut Project) {
        if let Some(p) = self.history.redo(project).cloned() {
            self.restore(project, p);
        }
    }

    /// Go to another state of the project and select the message that changed.
    fn restore(&mut self, project: &mut Project, to: Project) {
        if let Some(c) = to.clips.iter().find(|c| project.get(c.id) != Some(*c)) {
            self.timeline.selected = Some(c.id);
        }
        *project = to;
    }

    /// Add an empty message: near `pos` on the timeline, or at the end of the list.
    fn add(&mut self, project: &mut Project, pos: f64, timeline: bool) {
        self.timeline.selected = Some(if timeline {
            let near = (pos * 4.0).ceil() / 4.0;
            project.add_clip_near(0, near, NEW_CLIP_LEN, String::new())
        } else {
            project.list_add(project.clips.len(), messages::NEW_SECONDS, String::new())
        });
        self.editor.focus = true;
    }

    fn add_layer(&mut self, project: &mut Project) {
        project.add_layer();
        self.timeline.show_top_layer();
    }

    fn duplicate(&mut self, project: &mut Project, timeline: bool) {
        if let Some(c) = self.timeline.selected.and_then(|id| project.get(id)).cloned() {
            self.timeline.selected = Some(if timeline {
                project.add_clip_near(c.layer, c.end(), c.duration, c.text)
            } else {
                project.list_add(project.index(c.id).map_or(usize::MAX, |i| i + 1), c.duration, c.text)
            });
        }
    }

    fn delete(&mut self, project: &mut Project, timeline: bool) {
        let Some(id) = self.timeline.selected.take() else { return };
        let Some(index) = project.index(id) else { return };
        // So that undo brings back exactly this, however recent the last change was.
        self.history.add_undo(project);
        if timeline {
            project.remove(id);
        } else {
            project.list_remove(id);
            // The one that took its place, or the last one.
            self.timeline.selected = project.clips.get(index).or(project.clips.last()).map(|c| c.id);
        }
        self.deleted = Some((Instant::now(), project.clone()));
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let shared = self.shared.clone();
        let mut guard = shared.lock().unwrap();
        let s = &mut *guard;
        let pos = s.playback.position(s.project.length);

        if self.weather_edit.0 != s.settings.weather_location {
            self.weather_edit = (s.settings.weather_location.clone(), Instant::now());
        }
        if self.weather_edit.1.elapsed() >= Duration::from_millis(800) {
            weather::configure(&s.settings.weather_location, s.settings.weather_units);
        }

        // Undo and older files can bring back something the list can't show.
        s.settings.timeline |= !s.project.is_list();
        let timeline_view = s.settings.timeline;

        heart::set_enabled(s.settings.uses(Source::Heart));

        let touring = self.tour.running();
        self.tour.keys(&ctx);

        // ---- Keyboard shortcuts (only when not typing) ----
        let command = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key));
        let shortcuts = !touring && self.dialog.is_none();
        // Each text in a message only knows its own changes, so undo is for the whole message there too.
        if shortcuts && (!ctx.egui_wants_keyboard_input() || self.editor.typing(&ctx)) {
            let redo = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z));
            if redo || command(egui::Key::Y) {
                self.redo(&mut s.project);
            }
            if command(egui::Key::Z) {
                self.undo(&mut s.project);
            }
        }
        if shortcuts && !ctx.egui_wants_keyboard_input() {
            if command(egui::Key::D) {
                self.duplicate(&mut s.project, timeline_view);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                if s.playback.playing {
                    s.playback.set_playing(false, s.project.length);
                } else {
                    s.playback.start(true, s.project.length);
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                self.delete(&mut s.project, timeline_view);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Home)) {
                s.playback.seek(0.0);
            }
        }

        let height = ui.available_height();
        let stage = if timeline_view { (height * 0.33).clamp(150.0, 300.0) } else { (height * 0.32).clamp(150.0, 280.0) };
        let stage = egui::Panel::top("stage").exact_size(stage).frame(Frame::new()).show_separator_line(false);
        let stage = stage.show(ui, |ui| stage::show(ui, s, pos)).inner;
        if let Some(dialog) = stage.open {
            self.open(dialog);
        }

        // ---- The messages ----
        let frame = Frame::new().fill(theme::GROUND).inner_margin(Margin { left: 18, right: 18, top: 6, bottom: 4 });
        let before = self.timeline.selected;
        if timeline_view {
            // Leaves room to write below, after the buttons above the timeline.
            let room = ui.available_height() - 184.0 - 42.0;
            egui::Panel::top("loop").frame(frame).show_separator_line(false).show(ui, |ui| {
                self.timeline_bar(ui, &mut s.project, pos);
                let out = self.timeline.show(ui, &mut s.project, pos, room);
                if let Some(t) = out.seek {
                    s.playback.seek(t);
                }
                self.editor.focus |= out.added;
                theme::menu(Popup::context_menu(&out.response)).show(|ui| match self.timeline.menu_clip {
                    Some(id) => {
                        let action = editor::options(ui, &mut s.project, id);
                        self.act(&mut s.project, action);
                    }
                    None => self.loop_items(ui, s, pos),
                });
            });
        } else {
            // Leaves room to write, and scrolls when there are more messages than fit.
            let room = ui.available_height();
            let list = (messages::full_height(s.project.clips.len()) + 10.0).min((room - 184.0).min(room * 0.6)).max(96.0);
            egui::Panel::top("messages").exact_size(list).frame(frame).show_separator_line(false).show(ui, |ui| {
                let can = (self.history.has_undo(&s.project), self.history.has_redo(&s.project));
                let playhead = s.playback.playing.then_some(pos);
                if let Some(action) = self.messages.show(ui, &s.project, self.timeline.selected, playhead, can) {
                    self.list_action(s, action);
                }
            });
        }

        // There is always something to edit: what you picked, else what's nearest the playhead.
        if self.timeline.selected.is_none_or(|id| s.project.get(id).is_none()) {
            let distance = |c: &Clip| (c.start - pos).max(pos - c.end()).max(0.0);
            let nearest = s.project.clips.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)));
            self.timeline.selected = nearest.map(|c| c.id);
        }
        // While stopped, the preview follows what you pick. The list has no other way to choose what it shows.
        if (!timeline_view || self.timeline.selected != before && before.is_some())
            && !s.playback.playing
            && let Some(c) = self.timeline.selected.and_then(|id| s.project.get(id))
            && !(c.start..c.end()).contains(&pos)
        {
            s.playback.seek(c.start);
        }

        // ---- Writing ----
        let frame = Frame::new().fill(theme::GROUND).inner_margin(Margin { left: 18, right: 18, top: 8, bottom: 10 });
        let writing = egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            let Some(id) = self.timeline.selected else {
                ui.label("Add a message to start writing.");
                return;
            };
            let number = if timeline_view { None } else { s.project.index(id).map(|i| i + 1) };
            let on_stage = template::render_layers(&s.project.texts_at(pos));
            let action = self.editor.show(ui, &mut s.project, &mut s.settings, &mut self.palette, id, number, &on_stage);
            self.act(&mut s.project, action);
            if timeline_view {
                s.project.sort();
            }
        });
        self.deleted_note(&ctx, &mut s.project);
        self.show_dialog(&ctx, s);
        // After everything that changes the settings.
        music::configure(s.settings.music_player, &s.settings.music_symbols);
        headset::configure(&s.settings.headset_charging);
        extensions::configure(&s.settings);

        // Without the empty space at the bottom.
        let mut text = writing.response.rect.shrink(6.0);
        text.max.y = text.max.y.min(text.min.y + 190.0);
        let places = Places { text, start: stage.start };
        let progress = Progress::of(s);
        self.tour.show(&ctx, &places, progress, &mut s.settings);
        if touring && !self.tour.running() {
            s.settings.tour_seen = tour::VERSION;
        }
        // One at a time: the tour goes first.
        if !self.tour.running() {
            if self.news_due && self.dialog.is_none() {
                self.news_due = false;
                self.open(Dialog::WhatsNew);
                ctx.request_repaint();
            }
            if !self.news_due {
                s.settings.version_seen = update::Version::current().to_string();
            }
        }

        self.history.feed_state(ctx.input(|i| i.time), &s.project);
        drop(guard);
        self.autosave(false);

        // `main` starts the new version once the window is closed.
        if update::install_status() == update::Install::Done {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Keep the UI ticking: smooth while playing, once a second otherwise (for clock vars).
        let playing = self.shared.lock().unwrap().playback.playing;
        ctx.request_repaint_after(if playing { Duration::from_millis(33) } else { Duration::from_secs(1) });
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
        if s.playback.sending() {
            if let Ok(sender) = crate::osc::Sender::new() {
                let _ = sender.chatbox(&s.settings.target(), "", false);
            }
        }
    }
}
