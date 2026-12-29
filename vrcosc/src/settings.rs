//! The settings: live info sources, the connection to VRChat, updates and help.

use crate::app::{App, Page};
use crate::extensions;
use crate::live;
use crate::model::{Settings, Shared};
use crate::popup::right;
use crate::template::Source;
use crate::theme::{self, CONTROL};
use crate::update::{self, RELEASES_PAGE};
use crate::widgets::{self, Button, Field, Icon, Number, RowLook, Switch, button, form_row_wide, link, note, small_muted};
use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Id, Label, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2,
};
use std::time::Duration;

const EXTENSION_GUIDE: &str = "https://github.com/zHappySnake/vrcosctextthingymabob/blob/master/docs/extensions.md";
const GUIDE: &str = "https://github.com/zHappySnake/vrcosctextthingymabob#readme";
const HELLO: &str = "Hello from Blurb";
const WIDTH: f32 = 560.0;
const NAVIGATION: f32 = 160.0;

const KEYS: [(&str, &str); 12] = [
    ("Space", "Start or stop sending, outside text fields"),
    ("Ctrl+Enter", "Start or stop sending"),
    ("Ctrl+K", "Insert live info, emoji or a new line"),
    ("Enter / Esc", "Edit the selected message / leave the text"),
    ("Left, Right", "Select another message"),
    ("Alt+Left, Alt+Right", "Move the message. In Timing: by 0.25 s, with Shift by 0.05 s"),
    ("Alt+Up, Alt+Down", "In Timing: move the message to another layer"),
    ("Ctrl+N", "Add message"),
    ("Ctrl+D", "Duplicate message"),
    ("Delete", "Delete message"),
    ("Ctrl+Z, Ctrl+Shift+Z", "Undo, redo"),
    ("Home", "Go to the first message"),
];

impl App {
    pub fn show_settings(&mut self, ui: &mut Ui, s: &mut Shared) {
        let p = theme::palette(ui.ctx());
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let left = Rect::from_min_size(area.min, Vec2::new(NAVIGATION, area.height()));
        let mut side = ui.new_child(UiBuilder::new().id_salt("pages").max_rect(left.shrink2(Vec2::new(8.0, 12.0))));
        side.spacing_mut().item_spacing.y = 0.0;
        for page in [Page::Live, Page::VrChat, Page::Updates, Page::Help] {
            let current = self.page == page;
            if widgets::row(&mut side, page.label(), "", RowLook { current, ..RowLook::default() }).clicked() {
                self.go_to(page, None);
            }
        }

        let pane = Rect::from_min_max(Pos2::new(left.max.x, area.min.y), area.max);
        ui.painter().rect_filled(pane, CornerRadius { nw: theme::RADIUS, ..CornerRadius::ZERO }, p.surface);
        let source = self.source.filter(|&source| source_exists(source));
        let salt = (self.page.label(), source.map(Source::label));
        let mut pane = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(pane));
        ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(&mut pane, |ui| {
            Frame::new().inner_margin(Margin { left: 24, right: 24, top: 16, bottom: 24 }).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(WIDTH));
                match (self.page, source) {
                    (Page::Live, Some(source)) => self.source_page(ui, s, source),
                    (Page::Live, None) => self.live_page(ui, &mut s.settings),
                    (Page::VrChat, _) => self.vrchat_page(ui, s),
                    (Page::Updates, _) => self.updates_page(ui, &mut s.settings),
                    (Page::Help, _) => help_page(ui, s),
                }
            });
        });
    }

    fn live_page(&mut self, ui: &mut Ui, settings: &mut Settings) {
        widgets::title(ui, "Live info");
        widgets::muted(ui, "Adding live info to a message turns the source on.");
        ui.add_space(4.0);
        let mut open = None;
        let mut list = |ui: &mut Ui, settings: &mut Settings, sources: &[Source]| {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, &source) in sources.iter().enumerate() {
                    if live::switch_row(ui, source, settings, i + 1 == sources.len()) {
                        open = Some(source);
                    }
                }
            });
        };
        list(ui, settings, &Source::ALL);
        section(ui, "Extensions");
        widgets::muted(ui, "Custom live info from the extensions folder");
        let custom: Vec<_> = extensions::loaded().into_iter().map(|e| Source::Custom(e.id)).collect();
        list(ui, settings, &custom);
        if custom.is_empty() {
            ui.label("No extensions");
        }
        if open.is_some() {
            self.source = open;
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui.add(Button::new("Create extension")).on_hover_text("Adds an example extension and opens the folder").clicked() {
                let made = extensions::create().and_then(|dir| {
                    extensions::reload();
                    if let Some(id) = dir.file_name().and_then(|n| n.to_str()) {
                        self.source = Some(Source::Custom(extensions::intern(id)));
                    }
                    extensions::open_folder(&dir)
                });
                if let Err(e) = made {
                    self.problem = Some(format!("Can’t create an extension: {e}"));
                }
            }
            if button(ui, "Open folder") {
                match extensions::folder().map_or(Ok(()), |f| extensions::open_folder(&f)) {
                    Ok(()) => self.say("Folder opened"),
                    Err(e) => self.problem = Some(format!("Can’t open the folder: {e}")),
                }
            }
            if button(ui, "Reload extensions") {
                extensions::reload();
                self.problem = None;
                let count = extensions::loaded().len();
                self.say(&format!("{count} {} loaded", if count == 1 { "extension" } else { "extensions" }));
            }
        });
        if let Some(e) = &self.problem {
            note(ui, e, true);
        } else {
            small_muted(ui, self.said());
        }
        widgets::web_link(ui, "Extension guide", EXTENSION_GUIDE);
    }

    fn source_page(&mut self, ui: &mut Ui, s: &mut Shared, source: Source) {
        let settings = &mut s.settings;
        if ui.add(Button::new("Live info").icon(Icon::Back).quiet()).clicked() {
            self.source = None;
        }
        let problem = live::broken(source);
        let mut on = settings.uses(source) && problem.is_none();
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL);
            widgets::title(ui, source.label());
            if problem.is_none() {
                let label = if on { "On" } else { "Off" };
                let changed = right(ui, |ui| {
                    ui.allocate_ui_with_layout(Vec2::new(76.0, CONTROL), eframe::egui::Layout::left_to_right(eframe::egui::Align::Center), |ui| {
                        ui.add(Switch::new(&mut on, label)).changed()
                    })
                    .inner
                });
                if changed {
                    settings.set_uses(source, on);
                }
            }
        });
        if !source.about().is_empty() {
            widgets::paragraph(ui, source.about());
        }
        live::about(ui, source);
        if let Some(problem) = problem {
            ui.add_space(4.0);
            return note(ui, &problem, true);
        }
        if on {
            ui.add_space(4.0);
            live::form(ui, source, settings);
        }
        section(ui, if on { "Current values" } else { "Available values" });
        live::values(ui, source, on);

        let Source::Custom(id) = source else { return };
        let Some(report) = extensions::report(id).filter(|r| on && !r.log.is_empty()) else { return };
        section(ui, "Log");
        let p = theme::palette(ui.ctx());
        Frame::new().fill(p.well).corner_radius(theme::RADIUS).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
            ScrollArea::vertical().id_salt("log").max_height(160.0).auto_shrink([false, true]).stick_to_bottom(true).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for line in &report.log {
                    ui.add(Label::new(RichText::new(line).monospace()).wrap().selectable(true));
                }
            });
        });
    }

    fn vrchat_page(&mut self, ui: &mut Ui, s: &mut Shared) {
        widgets::title(ui, "VRChat");
        ui.add(Switch::new(&mut s.settings.notify_sound, "Play the VRChat sound for each message"));
        section(ui, "Connection");
        const LABELS: f32 = 160.0;
        let failed = s.status.error.is_some();
        let settings = &mut s.settings;
        let before = settings.target();
        let host = form_row_wide(ui, LABELS, "IP address", |ui| {
            ui.add(Field::new(&mut settings.host).hint("127.0.0.1").width(220.0).bad(failed))
        });
        if std::mem::take(&mut self.focus_address) {
            host.request_focus();
            host.scroll_to_me(Some(eframe::egui::Align::Center));
        }
        host.on_hover_text("Device running VRChat. 127.0.0.1 is the computer running Blurb.");
        let mut port = f64::from(settings.port);
        if form_row_wide(ui, LABELS, "Port", |ui| ui.add(Number::new(&mut port, 1.0..=65535.0, 1.0))).changed() {
            settings.port = port.round() as u16;
        }
        let wait = Number::new(&mut settings.min_interval, 1.0..=30.0, 0.5).unit("s");
        form_row_wide(ui, LABELS, "Wait between updates", |ui| ui.add(wait));
        let repeat = Number::new(&mut settings.keepalive, 2.0..=60.0, 0.5).unit("s");
        form_row_wide(ui, LABELS, "Repeat text every", |ui| ui.add(repeat));
        small_muted(ui, "Regular sending keeps the bubble visible in VRChat.");
        if button(ui, "Reset connection") {
            let usual = Settings::default();
            (settings.host, settings.port) = (usual.host, usual.port);
            (settings.min_interval, settings.keepalive) = (usual.min_interval, usual.keepalive);
        }
        if settings.target() != before {
            s.status.error = None;
        }
        section(ui, "Check connection");
        if self.connection_checks(ui, s) {
            self.focus_address = true;
        }
    }

    /// What to look at when nothing shows up in VRChat. Returns whether to go to the field for the address.
    pub fn connection_checks(&mut self, ui: &mut Ui, s: &mut Shared) -> bool {
        #[derive(PartialEq)]
        enum State {
            Fine,
            Wrong,
            ToDo,
        }
        let mut address = false;
        let item = |ui: &mut Ui, state: State, title: &str, detail: &mut dyn FnMut(&mut Ui)| {
            let p = theme::palette(ui.ctx());
            ui.horizontal_top(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(20.0, 22.0), Sense::hover());
                match state {
                    State::Fine => Icon::Check.paint(ui.painter(), rect.center(), p.ink),
                    State::Wrong => Icon::Warn.paint(ui.painter(), rect.center(), p.problem),
                    State::ToDo => {
                        ui.painter().circle_stroke(rect.center(), 5.0, Stroke::new(1.6, p.muted));
                    }
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let color = if state == State::Wrong { p.problem } else { p.ink };
                    widgets::paragraph(ui, RichText::new(title).font(theme::semibold(15.0)).color(color));
                    detail(ui);
                });
            });
            ui.add_space(4.0);
        };
        let usual = Settings::default().target();
        let target = s.settings.target();
        let error = s.status.error.clone();
        let title = match &error {
            Some(e) => format!("Sending failed: {e}"),
            None if s.playback.sending() => "No sending errors".into(),
            None => "Address".into(),
        };
        let mut reset = false;
        item(ui, if error.is_some() { State::Wrong } else { State::Fine }, &title, &mut |ui| {
            ui.horizontal_wrapped(|ui| {
                if target == usual {
                    ui.label(format!("{target}, the default address"));
                } else {
                    ui.label(&target);
                    reset = link(ui, "Use the default address").clicked();
                }
            });
        });
        if reset {
            let usual = Settings::default();
            (s.settings.host, s.settings.port) = (usual.host, usual.port);
            s.status.error = None;
        }
        let any = s.project.clips.iter().any(|c| !crate::strip::said(c).1);
        let (state, title) = if any { (State::Fine, "Messages contain text") } else { (State::Wrong, "All messages are empty") };
        item(ui, state, title, &mut |_| {});
        for (title, text) in [
            ("Turn on OSC in VRChat", "Open the Action Menu, then Options, OSC, Enabled."),
            ("OSC already on", "Turn OSC off and on again in the same menu."),
            ("Close other chatbox apps", "Only one app can write to the chatbox at a time."),
        ] {
            item(ui, State::ToDo, title, &mut |ui| widgets::paragraph(ui, text));
        }
        item(ui, State::ToDo, "VRChat on another device, such as a Quest", &mut |ui| {
            address = link(ui, "Enter the IP address of the device").clicked();
        });
        ui.horizontal(|ui| {
            if button(ui, "Send test message") {
                let sent = crate::osc::Sender::new().and_then(|sender| sender.chatbox(&s.settings.target(), HELLO, true));
                self.tested = sent.is_ok();
                s.status.error = sent.err().map(|e| e.to_string());
            }
            if self.tested {
                small_muted(ui, &format!("Sent: “{HELLO}”"));
            }
        });
        address
    }

    fn updates_page(&mut self, ui: &mut Ui, settings: &mut Settings) {
        use update::{Install, Status};
        let current = update::Version::current();
        widgets::title(ui, "Updates");
        ui.label(format!("Version {current}"));
        let (status, install) = (update::status(), update::install_status());
        let mut again = false;
        match (&install, &status) {
            (Install::Running(done), _) => {
                widgets::muted(ui, &format!("Downloading the update: {done}%"));
                let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(320.0), 4.0), Sense::hover());
                widgets::progress(ui, rect, Some(*done as f32 / 100.0));
            }
            (Install::Failed(e), _) => {
                note(ui, &format!("{e} Version {current} is still installed."), true);
                again = true;
            }
            (Install::Done, _) => widgets::muted(ui, "Blurb restarts to finish the update."),
            (_, Status::Available(release)) => widgets::muted(ui, &format!("Version {} is available.", release.version)),
            (_, Status::Checking) => widgets::muted(ui, "Checking…"),
            (_, Status::Failed(_)) => note(ui, "Can’t check for updates. Check the internet connection.", true),
            (_, Status::UpToDate) => widgets::muted(ui, "Blurb is up to date."),
            (_, Status::Unknown) => widgets::muted(ui, "No check for updates yet"),
        }
        ui.horizontal(|ui| {
            if again || matches!(status, Status::Available(_)) {
                let busy = matches!(install, Install::Running(_) | Install::Done);
                if ui.add_enabled(!busy, Button::new(if again { "Try again" } else { "Install update" })).clicked() {
                    update::install();
                }
            } else if ui.add_enabled(status != Status::Checking, Button::new("Check for updates")).clicked() {
                update::check_now();
            }
            widgets::web_link(ui, "Releases on GitHub", RELEASES_PAGE);
        });
        if ui.add(Switch::new(&mut settings.check_updates, "Check for updates automatically")).changed() {
            update::set_automatic(settings.check_updates);
        }
        for notes in self.news {
            section(ui, &format!("What’s new in {}", notes.version));
            for change in notes.changes {
                bullet(ui, change);
            }
        }
    }
}

fn source_exists(source: Source) -> bool {
    if let Source::Custom(id) = source { extensions::get(id).is_some() } else { true }
}

fn section(ui: &mut Ui, name: &str) {
    ui.add_space(12.0);
    widgets::heading(ui, name);
}

fn bullet(ui: &mut Ui, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 20.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 2.5, theme::palette(ui.ctx()).muted);
        ui.vertical(|ui| widgets::paragraph(ui, text));
    });
}

fn help_page(ui: &mut Ui, s: &mut Shared) {
    widgets::title(ui, "Help");
    widgets::heading(ui, "Turn on OSC in VRChat");
    widgets::paragraph(ui, "Open the Action Menu, then Options, OSC, Enabled.");
    section(ui, "Limits");
    bullet(ui, "VRChat shows 144 characters and 9 lines.");
    bullet(ui, "Emoji missing from the VRChat chatbox font appear as boxes.");
    bullet(ui, "Stop sending or close Blurb to clear the bubble in VRChat.");
    section(ui, "Theme");
    let looks = theme::Look::ALL.map(|(look, label)| (look, label, ""));
    if let Some(look) = widgets::segments(ui, s.settings.look, &looks) {
        s.settings.look = look;
    }
    section(ui, "Keys");
    let p = theme::palette(ui.ctx());
    let names: Vec<_> = KEYS.map(|(key, _)| ui.painter().layout_no_wrap(key.into(), theme::semibold(15.0), Color32::PLACEHOLDER)).into();
    let left = names.iter().map(|n| n.size().x).fold(0.0, f32::max) + 20.0;
    for ((_, does), name) in KEYS.iter().zip(names) {
        let text = widgets::lines(ui, does, FontId::proportional(15.0), p.ink, ui.available_width() - left, 4);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), text.size().y), Sense::hover());
        ui.painter().galley(rect.min, name, p.ink);
        ui.painter().galley(rect.min + Vec2::new(left, 0.0), text, p.ink);
    }
    ui.add_space(8.0);
    widgets::web_link(ui, "Full guide", GUIDE);
}

/// The buttons at the top: back or settings, news, how sending is going, and the two that play the messages.
impl App {
    pub fn top_bar(&mut self, ui: &mut Ui, s: &mut Shared) {
        let ctx = ui.ctx().clone();
        let p = theme::palette(&ctx);
        let area = ui.available_rect_before_wrap();
        ui.allocate_rect(area, Sense::hover());
        let inner = area.shrink2(Vec2::new(12.0, 0.0));
        let layout = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
        let mut left = ui.new_child(UiBuilder::new().id_salt("left").max_rect(inner).layout(layout));
        let settings = self.page_open;
        let back = if settings { Button::new("Messages").icon(Icon::Back) } else { Button::new("Settings") };
        if left.add(back).clicked() {
            self.popup = None;
            self.page_open = !settings;
        }
        self.update_button(&mut left, s);

        let layout = eframe::egui::Layout::right_to_left(eframe::egui::Align::Center);
        let mut right = ui.new_child(UiBuilder::new().id_salt("right").max_rect(inner).layout(layout));
        let (sending, playing) = (s.playback.sending(), s.playback.playing);
        let start = right.add(Button::main(if sending { "Stop sending" } else { "Start sending" }));
        self.start_button = Some(start.id);
        if start.clicked() {
            self.start_or_stop(&ctx, s);
        }
        start.on_hover_text("Ctrl+Enter");
        if sending {
            let open = self.is_open(crate::popup::Kind::CheckConnection);
            let check = right.add(Button::new("Check connection").open(open));
            if check.clicked() {
                self.tested = false;
                self.toggle(&ctx, crate::popup::Kind::CheckConnection, check.id);
            }
        } else if playing {
            if button(&mut right, "Stop preview") {
                self.stop(s);
            }
        } else if right.add(Button::new("Preview")).on_hover_text("Play messages in Blurb without sending").clicked() {
            self.page_open = false;
            self.play(s, false);
        }

        // ---- The status, in what's left ----
        let failed = sending && s.status.error.is_some();
        let text = match &self.status {
            Some((text, _)) if !sending => *text,
            _ if failed => "Can’t send messages",
            _ if sending => "Sending to VRChat",
            _ if playing => "Preview: only visible to you",
            _ => "Not sending",
        };
        let color = if failed { p.problem } else { p.ink };
        let (from, to) = (left.min_rect().max.x + 16.0, right.min_rect().min.x - 12.0);
        let galley = widgets::one_line(ui, text, FontId::proportional(15.0), color, to - from - 18.0);
        let rect = Align2::RIGHT_CENTER.anchor_size(Pos2::new(to, inner.center().y), Vec2::new(galley.size().x + 18.0, 32.0));
        if to - from > 40.0 {
            let resp = ui.interact(rect, Id::unique("status"), Sense::hover());
            resp.widget_info(|| eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Status, true, text));
            let dot = Pos2::new(rect.min.x + 5.0, rect.center().y);
            match () {
                _ if failed => Icon::Warn.paint(ui.painter(), dot, p.problem),
                _ if sending => {
                    ui.painter().circle_filled(dot, 5.0, p.ink);
                }
                _ if playing => {
                    ui.painter().circle_stroke(dot, 4.25, Stroke::new(1.5, p.ink));
                }
                _ => {
                    ui.painter().circle_stroke(dot, 4.25, Stroke::new(1.5, p.muted));
                }
            }
            ui.painter().galley(Pos2::new(rect.min.x + 18.0, rect.center().y - galley.size().y / 2.0), galley, color);
        }
    }

    fn update_button(&mut self, ui: &mut Ui, s: &mut Shared) {
        use update::{Install, Status};
        match (update::install_status(), update::status()) {
            (Install::Running(done), _) => {
                ui.add_enabled(false, Button::new(&format!("Updating: {done}%")));
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            }
            (Install::Failed(_), _) => {
                let kind = crate::popup::Kind::UpdateFailed;
                let resp = ui.add(Button::new("Update failed").open(self.is_open(kind)));
                if resp.clicked() {
                    self.toggle(ui.ctx(), kind, resp.id);
                }
            }
            (Install::No, Status::Available(release)) => {
                let tip = format!("Install version {} and restart Blurb", release.version);
                if ui.add(Button::new("Update")).on_hover_text(tip).clicked() {
                    update::install();
                }
            }
            _ if self.news_due => {
                if button(ui, "What’s new") {
                    self.news_due = false;
                    s.settings.version_seen = update::Version::current().to_string();
                    self.go_to(Page::Updates, None);
                }
            }
            _ => {}
        }
    }
}
