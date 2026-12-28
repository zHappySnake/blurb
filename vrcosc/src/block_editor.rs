//! The dialog that opens when a block in a message is clicked: what it shows, and under "Advanced" when it hides.

use crate::blocks::{self, Block, Hide};
use crate::condition::{Condition, Test};
use crate::dialog::{Dialog, Page};
use crate::extensions;
use crate::model::{Project, Settings};
use crate::palette;
use crate::template::{self, Options, VarInfo};
use crate::theme;
use eframe::egui::{
    self, Align, Button, CollapsingHeader, Color32, ComboBox, Grid, Layout, Margin, PopupCloseBehavior, RichText, ScrollArea,
    Slider, TextEdit,
};
use std::time::{Duration, Instant};

/// Wait for a pause in typing before asking for the weather there.
const SETTLE: Duration = Duration::from_millis(800);
const DEFAULT_WIDTH: usize = 10;
const FIELD: f32 = 260.0;

/// What's changed is put into the message when the dialog closes.
pub struct BlockEditor {
    clip: u64,
    /// The block's place in the text to edit, in characters.
    at: usize,
    was: Block,
    now: Block,
    /// What the preview shows, and when something was typed last.
    preview: Block,
    typed: Option<Instant>,
    zones: SearchList,
    looked_at: SearchList,
    removed: bool,
}

/// A click on one of the handles around a part that hides together.
pub struct GroupEditor {
    clip: u64,
    at: usize,
    /// The first block in it, if there is one. Without, only a condition can hide it.
    first: Option<String>,
    was: Option<Condition>,
    now: Option<Condition>,
    looked_at: SearchList,
    show_always: bool,
}

pub enum Editor {
    Block(BlockEditor),
    Group(GroupEditor),
}

impl Editor {
    /// For the character at `at` in the text as it's edited, if there is something to edit.
    pub fn open(project: &Project, clip: u64, at: usize) -> Option<Self> {
        let display: Vec<char> = blocks::to_display(&project.get(clip)?.text).chars().collect();
        let c = *display.get(at)?;
        if blocks::is_open(c) || c == blocks::CLOSE {
            let (open, close) = blocks::group(&display, at)?;
            let was = blocks::condition(display[open]);
            let first = display[open..close].iter().find_map(|&c| Block::of(c)).map(|b| b.expr());
            let (now, looked_at) = (was.clone(), SearchList::default());
            return Some(Self::Group(GroupEditor { clip, at, first, was, now, looked_at, show_always: false }));
        }
        let block = Block::of(c)?;
        Some(Self::Block(BlockEditor {
            clip,
            at,
            was: block.clone(),
            now: block.clone(),
            preview: block,
            typed: None,
            zones: SearchList::default(),
            looked_at: SearchList::default(),
            removed: false,
        }))
    }

    pub fn title(&self) -> String {
        match self {
            Self::Block(b) => template::find(&b.now.name).map_or(b.now.name.clone(), |v| v.label.to_owned()),
            Self::Group(_) => "Hide this part".into(),
        }
    }

    /// Returns whether to close, and where to go then.
    pub fn show(&mut self, ui: &mut egui::Ui, project: &Project, settings: &mut Settings) -> (bool, Option<Dialog>) {
        match self {
            Self::Block(b) => b.show(ui, project, settings),
            Self::Group(g) => (g.show(ui), None),
        }
    }

    /// Put the changes into the message.
    pub fn finish(self, project: &mut Project) {
        let (clip, at) = match &self {
            Self::Block(b) => (b.clip, b.at),
            Self::Group(g) => (g.clip, g.at),
        };
        let Some(clip) = project.get_mut(clip) else { return };
        let mut display: Vec<char> = blocks::to_display(&clip.text).chars().collect();
        if at >= display.len() {
            return;
        }
        let text = |chars: &[char]| blocks::from_display(&chars.iter().collect::<String>());
        match self {
            Self::Group(g) => {
                let Some((open, close)) = blocks::group(&display, at) else { return };
                let condition = g.now.filter(|c| !c.unfinished());
                // Text alone has nothing else to hide for.
                if g.show_always || (condition.is_none() && g.first.is_none()) {
                    display.remove(close);
                    display.remove(open);
                } else if condition == g.was {
                    return;
                } else if let Some(c) = blocks::open_with(condition) {
                    display[open] = c;
                }
                clip.text = text(&display);
            }
            Self::Block(mut b) => {
                if let Some(hide) = &mut b.now.hide
                    && hide.condition.as_ref().is_some_and(Condition::unfinished)
                {
                    hide.condition = None;
                    if b.was.hide.is_none() && hide.before.is_empty() && hide.after.is_empty() {
                        b.now.hide = None;
                    }
                }
                if (b.now == b.was && !b.removed) || Block::of(display[at]).as_ref() != Some(&b.was) {
                    return;
                }
                let mut new = if b.removed { String::new() } else { b.now.text() };
                // Text that hid together with it stays when it doesn't hide any more.
                if !b.removed
                    && b.now.hide.is_none()
                    && let Some(Hide { before, after, .. }) = &b.was.hide
                {
                    new = format!("{before}{new}{after}");
                }
                let new: Vec<char> = blocks::to_display(&new).chars().collect();
                display.splice(at..=at, new);
                clip.text = text(&display);
            }
        }
    }
}

fn done(ui: &mut egui::Ui) -> bool {
    ui.add(Button::new(RichText::new("Done").color(theme::WELL)).fill(theme::TEXT)).clicked()
}

/// What's between the title and the buttons. It scrolls when the window is too small for it.
fn body(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let height = (ui.ctx().content_rect().height() - 170.0).max(120.0);
    ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, content);
    ui.add_space(12.0);
}

impl GroupEditor {
    fn show(&mut self, ui: &mut egui::Ui) -> bool {
        body(ui, |ui| {
            theme::paragraph(ui, RichText::new("This is for everything between the two handles in your message.").color(theme::MUTED));
            ui.add_space(6.0);
            Grid::new("group").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                if let Some(first) = &self.first {
                    ui.label("Hide");
                    let selected = if self.now.is_some() { IF } else { EMPTY };
                    ComboBox::from_id_salt("hide").selected_text(selected).width(FIELD).show_ui(ui, |ui| {
                        if ui.selectable_label(self.now.is_none(), EMPTY).clicked() {
                            self.now = None;
                        }
                        if ui.selectable_label(self.now.is_some(), IF).clicked() && self.now.is_none() {
                            self.now = Some(self.was.clone().unwrap_or_else(|| Condition::new(first, Test::Above)));
                        }
                    });
                    ui.end_row();
                }
                if let Some(condition) = &mut self.now {
                    condition_fields(ui, if self.first.is_some() { "If" } else { "Hide if" }, condition, &mut self.looked_at);
                }
            });
            if let Some(condition) = &self.now {
                outcome(ui, condition, self.first.is_some());
            }
        });
        ui.horizontal(|ui| {
            let done = done(ui);
            self.show_always = ui.button("Always show it").clicked();
            done || self.show_always
        })
        .inner
    }
}

const NEVER: &str = "Never";
const EMPTY: &str = "While there's nothing to show";
const IF: &str = "If\u{2026}";

/// Two rows of a grid: what to look at, and what it has to be.
fn condition_fields(ui: &mut egui::Ui, label: &str, condition: &mut Condition, list: &mut SearchList) {
    ui.label(label);
    let name = condition.expr.split('|').next().unwrap_or_default().trim().to_owned();
    let current = template::find(&name);
    let mut text = current.map_or(name.clone(), |v| v.label.to_owned());
    if let Some((_, arg)) = condition.expr.split_once('|') {
        text += &format!(" \u{b7} {}", arg.rsplit('/').next().unwrap_or(arg).replace('_', " "));
    }
    let text = RichText::new(text).color(current.map_or(theme::WARN, |v| theme::source(v.source)));
    let items = template::variables().into_iter().map(|v| (v.name, v.label.to_owned(), theme::source(v.source)));
    if let Some(picked) = list.show(ui, "looked at", text, "Search, for example: song", &name, items)
        && picked != name
    {
        condition.expr = picked.to_owned();
        condition.value.clear();
    }
    ui.end_row();

    ui.label("");
    ui.horizontal(|ui| {
        let width = if condition.test.compares() { 130.0 } else { FIELD };
        ComboBox::from_id_salt("test").selected_text(condition.test.label(&condition.expr)).width(width).height(300.0).show_ui(ui, |ui| {
            for test in Test::ALL {
                ui.selectable_value(&mut condition.test, test, test.label(&condition.expr));
            }
        });
        if condition.test.compares() {
            let now = template::value(&condition.expr).unwrap_or_default();
            let width = (FIELD - 130.0 - ui.spacing().item_spacing.x).max(60.0);
            if ui.add(TextEdit::singleline(&mut condition.value).hint_text(now).desired_width(width)).changed() {
                condition.clean();
            }
        }
    });
    ui.end_row();
}

/// What the condition means right now.
fn outcome(ui: &mut egui::Ui, condition: &Condition, also_empty: bool) {
    let source = template::find(condition.expr.split('|').next().unwrap_or_default().trim()).map(|v| v.source);
    let (text, color) = match (source, template::value(&condition.expr)) {
        (None, _) => ("vrcosc doesn't know this one, so it can't check it.".into(), theme::WARN),
        (Some(s), _) if !extensions::on(s) => (format!("{} is turned off, so there's nothing to check.", s.label()), theme::WARN),
        (_, now) => {
            let now = now.map_or("It has nothing to show right now".into(), |now| format!("Right now it's {now}"));
            let so = match () {
                _ if condition.unfinished() => ". Fill in what to compare it with.",
                _ if condition.met() => ", so this hides.",
                _ => ", so this doesn't hide it.",
            };
            (now + so, theme::MUTED)
        }
    };
    theme::paragraph(ui, RichText::new(text).small().color(color));
    if also_empty {
        theme::paragraph(ui, RichText::new("It also hides while there's nothing to show.").small().color(theme::MUTED));
    }
}

impl BlockEditor {
    fn show(&mut self, ui: &mut egui::Ui, project: &Project, settings: &mut Settings) -> (bool, Option<Dialog>) {
        let (mut close, mut next) = (false, None);
        let known = template::find(&self.now.name);
        body(ui, |ui| match known {
            Some(v) => self.fields(ui, v, project, settings),
            None => {
                let text = format!(
                    "vrcosc doesn't know \u{201c}{}\u{201d}, so it's sent just like that. It may belong to a custom extension that's missing.",
                    self.now.name
                );
                theme::paragraph(ui, RichText::new(text).color(theme::WARN));
            }
        });

        ui.horizontal(|ui| {
            close = done(ui);
            if ui.button("Remove").clicked() {
                self.removed = true;
                close = true;
            }
            if let Some(v) = known.filter(|v| settings.uses(v.source) && palette::has_settings(v.source)) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link(format!("{} settings", v.source.label())).clicked() {
                        close = true;
                        next = Some(Dialog::Settings(Page::Extension(v.source)));
                    }
                });
            }
        });
        (close, next)
    }

    fn fields(&mut self, ui: &mut egui::Ui, v: &'static VarInfo, project: &Project, settings: &mut Settings) {
        if self.typed.is_none_or(|t| t.elapsed() >= SETTLE) {
            (self.preview, self.typed) = (self.now.clone(), None);
        }
        let off = !settings.uses(v.source);
        let shown = template::render(&self.preview.text());
        let nothing = template::value(&self.preview.expr()).is_none();
        egui::Frame::new().fill(theme::BUBBLE).corner_radius(12.0).inner_margin(Margin::symmetric(16, 9)).show(ui, |ui| {
            let why = match () {
                _ if off => format!("{} is turned off", v.source.label()),
                _ if nothing => "Nothing to show right now".into(),
                _ if shown.is_empty() => "Hidden right now".into(),
                _ => return ui.label(RichText::new(shown).size(15.0)),
            };
            ui.label(RichText::new(why).color(theme::MUTED))
        });
        if off && ui.button("Turn on").clicked() {
            settings.set_uses(v.source, true);
        }
        ui.add_space(8.0);

        Grid::new("block").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
            let siblings: Vec<_> = template::of_source(v.source);
            if siblings.len() > 1 {
                ui.label("Shows");
                ComboBox::from_id_salt("shows").selected_text(v.label).width(FIELD).height(280.0).show_ui(ui, |ui| {
                    for other in siblings {
                        if ui.selectable_label(other.name == v.name, other.label).clicked() {
                            self.now.name = other.name.to_owned();
                            if other.options() != v.options() {
                                self.now.arg = None;
                            }
                        }
                    }
                });
                ui.end_row();
            }
            match v.options() {
                Options::None | Options::Width => {}
                Options::Zone => {
                    ui.label("Time zone");
                    self.zone(ui);
                    ui.end_row();
                }
                Options::Place => {
                    ui.label("City");
                    let mut place = self.now.arg.clone().unwrap_or_default();
                    let usual = settings.weather_location.trim();
                    let hint = if usual.is_empty() { "Yours, from the settings" } else { usual };
                    if ui.add(TextEdit::singleline(&mut place).hint_text(hint).desired_width(FIELD)).changed() {
                        place.retain(|c| !"{}[]|\":".contains(c));
                        self.now.arg = Some(place).filter(|p| !p.trim().is_empty());
                        self.typed = Some(Instant::now());
                    }
                    ui.end_row();
                }
            }
        });

        ui.add_space(6.0);
        // Open if there's something set in it.
        let set = self.was.hide.is_some() || (v.options() == Options::Width && self.was.arg.is_some());
        let header = CollapsingHeader::new("Advanced").id_salt(("advanced", self.clip, self.at, set)).default_open(set);
        header.show_unindented(ui, |ui| self.advanced(ui, v, project));
    }

    fn advanced(&mut self, ui: &mut egui::Ui, v: &VarInfo, project: &Project) {
        let display: Vec<char> = project.get(self.clip).map(|c| blocks::to_display(&c.text).chars().collect()).unwrap_or_default();
        let grouped = self.at < display.len() && blocks::group(&display, self.at).is_some();
        Grid::new("advanced").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
            if v.options() == Options::Width {
                ui.label("Length");
                let mut width = self.now.arg.as_ref().and_then(|a| a.parse().ok()).unwrap_or(DEFAULT_WIDTH);
                if ui.add(Slider::new(&mut width, 2..=40)).changed() {
                    self.now.arg = (width != DEFAULT_WIDTH).then(|| width.to_string());
                }
                ui.end_row();
            }
            if grouped {
                return;
            }
            ui.label("Hide");
            self.hide_choice(ui);
            ui.end_row();
            if let Some(condition) = self.now.hide.as_mut().and_then(|h| h.condition.as_mut()) {
                condition_fields(ui, "If", condition, &mut self.looked_at);
            }
        });
        if grouped {
            let text = "It hides together with the text between the two handles. Click one of them to change when.";
            theme::paragraph(ui, RichText::new(text).small().color(theme::MUTED));
            return;
        }
        let Some(Hide { condition, before, after }) = &mut self.now.hide else { return };
        if let Some(condition) = condition {
            outcome(ui, condition, true);
        }
        ui.add_space(4.0);
        theme::paragraph(ui, RichText::new("Text that hides with it:").small().color(theme::MUTED));
        Grid::new("around").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
            for (label, hint, text) in [("Before", "Text before it", before), ("After", "Text after it", after)] {
                ui.label(label);
                if ui.add(TextEdit::singleline(text).hint_text(hint).desired_width(FIELD)).changed() {
                    // These would end it early.
                    for marks in ["[[", "]]", "{{", "}}"] {
                        *text = text.replace(marks, "");
                    }
                }
                ui.end_row();
            }
        });
    }

    fn hide_choice(&mut self, ui: &mut egui::Ui) {
        let hide = &mut self.now.hide;
        let selected = match hide {
            None => NEVER,
            Some(Hide { condition: None, .. }) => EMPTY,
            Some(_) => IF,
        };
        ComboBox::from_id_salt("hide").selected_text(selected).width(FIELD).show_ui(ui, |ui| {
            for choice in [NEVER, EMPTY, IF] {
                if !ui.selectable_label(selected == choice, choice).clicked() || selected == choice {
                    continue;
                }
                if choice == NEVER {
                    *hide = None;
                    continue;
                }
                // Going back to what it was brings the text back.
                let before = self.was.hide.clone().unwrap_or_default();
                let condition = before.condition.clone();
                let now = hide.get_or_insert(before);
                let own = Block { hide: None, name: self.now.name.clone(), arg: self.now.arg.clone() }.expr();
                now.condition = (choice == IF).then(|| condition.unwrap_or_else(|| Condition::new(own, Test::Above)));
            }
        });
    }

    fn zone(&mut self, ui: &mut egui::Ui) {
        const USUAL: &str = "Same as this computer";
        let name = |zone: &str| if zone.is_empty() { USUAL.to_owned() } else { zone.replace('_', " ") };
        let current = self.now.arg.clone().unwrap_or_default();
        let items = std::iter::once("").chain(template::zones()).map(|z| (z, name(z), theme::TEXT));
        if let Some(zone) = self.zones.show(ui, "zone", RichText::new(name(&current)), "Search, for example: Berlin", &current, items) {
            self.now.arg = Some(zone.to_owned()).filter(|z| !z.is_empty());
        }
    }
}

/// A long list to pick from, with a search.
#[derive(Default)]
struct SearchList {
    query: String,
    open: bool,
}

impl SearchList {
    /// `items` are what to return, what to show for it, and its colour.
    fn show<'a>(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        text: RichText,
        hint: &str,
        current: &str,
        items: impl Iterator<Item = (&'a str, String, Color32)>,
    ) -> Option<&'a str> {
        let was_open = self.open;
        let mut picked = None;
        let combo = ComboBox::from_id_salt(id).selected_text(text).width(FIELD).height(300.0);
        let list = combo.close_behavior(PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
            ui.set_min_width(FIELD - 10.0);
            let search = ui.add(TextEdit::singleline(&mut self.query).hint_text(hint).desired_width(f32::INFINITY));
            if !was_open {
                search.request_focus();
            }
            let query = self.query.trim().to_lowercase();
            // Always as high, so it doesn't jump to the other side of the button while typing.
            ScrollArea::vertical().max_height(220.0).min_scrolled_height(220.0).auto_shrink(false).show(ui, |ui| {
                for (item, label, color) in items.filter(|i| i.1.to_lowercase().contains(&query)) {
                    if ui.selectable_label(item == current, RichText::new(label).color(color)).clicked() {
                        picked = Some(item);
                        ui.close();
                    }
                }
            });
        });
        self.open = list.inner.is_some();
        if picked.is_some() {
            self.query.clear();
        }
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str, at: usize, change: impl FnOnce(&mut BlockEditor)) -> String {
        let mut p = Project { length: 5.0, clips: vec![], next_id: 1 };
        let id = p.add_clip(0, 0.0, 5.0, text.into());
        let Some(Editor::Block(mut b)) = Editor::open(&p, id, at) else { panic!("no block at {at} in {text}") };
        change(&mut b);
        Editor::Block(b).finish(&mut p);
        p.clips[0].text.clone()
    }

    #[test]
    fn changes_just_that_block() {
        let text = "a {{Time}} {{Time}}";
        assert_eq!(edit(text, 2, |_| {}), text);
        assert_eq!(edit(text, 4, |b| b.now.arg = Some("UTC".into())), "a {{Time}} {{Time|UTC}}");
        assert_eq!(edit(text, 2, |b| b.removed = true), "a  {{Time}}");
        assert_eq!(edit(text, 2, |b| b.now.hide = Some(Hide { before: "x".into(), ..Default::default() })), "a [[x{{Time}}]] {{Time}}");
    }

    #[test]
    fn text_stays_when_it_no_longer_hides() {
        assert_eq!(edit("[[❤ {{Heartbeat}} bpm]]!", 0, |b| b.now.hide = None), "❤ {{Heartbeat}} bpm!");
        assert_eq!(edit("[[❤ {{Heartbeat}} bpm]]!", 0, |b| b.removed = true), "!");
    }

    #[test]
    fn ungroups() {
        let mut p = Project { length: 5.0, clips: vec![], next_id: 1 };
        let id = p.add_clip(0, 0.0, 5.0, "a[[{{Song}} {{Artist}}]]".into());
        assert!(Editor::open(&p, id, 0).is_none());
        for at in [1, 5] {
            assert!(matches!(Editor::open(&p, id, at), Some(Editor::Group(_))));
        }
        let Some(Editor::Group(mut g)) = Editor::open(&p, id, 5) else { panic!() };
        g.show_always = true;
        Editor::Group(g).finish(&mut p);
        assert_eq!(p.clips[0].text, "a{{Song}} {{Artist}}");
    }

    #[test]
    fn sets_a_condition() {
        let hot = |value: &str| Some(Condition { expr: "CPU".into(), test: Test::Above, value: value.into() });
        let with = |value: &str| Some(Hide { condition: hot(value), ..Default::default() });
        assert_eq!(edit("{{Time}}", 0, |b| b.now.hide = with("80")), "[[hide if CPU above \"80\": {{Time}}]]");
        // Nothing filled in, so nothing changes.
        assert_eq!(edit("{{Time}}", 0, |b| b.now.hide = with("")), "{{Time}}");
        assert_eq!(edit("[[hide if CPU above \"80\": a{{Time}}]]", 0, |b| b.now.hide = None), "a{{Time}}");

        let group = |text: &str, now: Option<Condition>| {
            let mut p = Project { length: 5.0, clips: vec![], next_id: 1 };
            let id = p.add_clip(0, 0.0, 5.0, text.into());
            let Some(Editor::Group(mut g)) = Editor::open(&p, id, 0) else { panic!("no group in {text}") };
            g.now = now;
            Editor::Group(g).finish(&mut p);
            p.clips[0].text.clone()
        };
        assert_eq!(group("[[{{Song}} {{Artist}}]]", hot("80")), "[[hide if CPU above \"80\": {{Song}} {{Artist}}]]");
        assert_eq!(group("[[hide if CPU above \"80\": {{Song}} {{Artist}}]]", None), "[[{{Song}} {{Artist}}]]");
        assert_eq!(group("[[hide if Time above \"\": hi]]", hot("80")), "[[hide if CPU above \"80\": hi]]");
        assert_eq!(group("[[hide if Time above \"\": hi]]", hot("")), "hi");
    }
}
