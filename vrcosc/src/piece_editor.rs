//! The dialog that opens when a piece of a message is clicked: what it shows, and under "Advanced" when it hides. Also
//! the one to choose when a whole line hides.

use crate::condition::{Condition, Test};
use crate::dialog::{Dialog, Page};
use crate::extensions;
use crate::model::{Project, Settings};
use crate::palette;
use crate::pieces::{self, Hide, Info, Line, Piece, Rule};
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

/// What was clicked in a message.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// When a line hides.
    Line(usize),
    /// Something in a line, counted without the text.
    Chip(usize, usize),
}

/// What's changed is put into the message when the dialog closes.
pub struct InfoEditor {
    was: Info,
    now: Info,
    /// The whole line hides, so this can't by itself.
    line_hides: bool,
    /// What the preview shows, and when something was typed last.
    preview: Info,
    typed: Option<Instant>,
    zones: SearchList,
    looked_at: SearchList,
    removed: bool,
}

/// When a line or a part of it hides.
pub struct RuleEditor {
    /// The first live info in it, if there is some. Without, only a condition can hide it.
    first: Option<String>,
    was: Option<Rule>,
    now: Option<Rule>,
    looked_at: SearchList,
}

enum Content {
    Info(InfoEditor),
    Rule(RuleEditor),
}

pub struct Editor {
    clip: u64,
    target: Target,
    content: Content,
}

fn find(lines: &[Line], line: usize, chip: usize) -> Option<usize> {
    let chips = lines.get(line)?.pieces.iter().enumerate().filter(|(_, p)| !matches!(p, Piece::Text(_)));
    chips.map(|(i, _)| i).nth(chip)
}

fn first_info(lines: &[Line]) -> Option<String> {
    lines.iter().flat_map(Line::chips).find_map(|p| match p {
        Piece::Info(i) => Some(i.expr()),
        Piece::Group(g) => first_info(&pieces::parse(&g.text)),
        Piece::Text(_) => None,
    })
}

impl Editor {
    pub fn open(project: &Project, clip: u64, target: Target) -> Option<Self> {
        let lines = pieces::parse(&project.get(clip)?.text);
        let rule = |first, was: Option<Rule>| Content::Rule(RuleEditor { first, now: was.clone(), was, looked_at: SearchList::default() });
        let content = match target {
            Target::Line(l) => {
                let line = lines.get(l)?;
                rule(first_info(std::slice::from_ref(line)), line.hide.clone())
            }
            Target::Chip(l, chip) => match &lines[l].pieces[find(&lines, l, chip)?] {
                Piece::Text(_) => return None,
                Piece::Group(g) => rule(first_info(&pieces::parse(&g.text)), Some(g.rule.clone())),
                Piece::Info(info) => Content::Info(InfoEditor {
                    was: info.clone(),
                    now: info.clone(),
                    line_hides: lines[l].hide.is_some(),
                    preview: info.clone(),
                    typed: None,
                    zones: SearchList::default(),
                    looked_at: SearchList::default(),
                    removed: false,
                }),
            },
        };
        Some(Self { clip, target, content })
    }

    pub fn title(&self) -> String {
        match (&self.content, self.target) {
            (Content::Info(b), _) => template::find(&b.now.name).map_or(b.now.name.clone(), |v| v.label.to_owned()),
            (_, Target::Line(_)) => "Hide this line".into(),
            _ => "Hide this part".into(),
        }
    }

    /// Returns whether to close, and where to go then.
    pub fn show(&mut self, ui: &mut egui::Ui, settings: &mut Settings) -> (bool, Option<Dialog>) {
        match &mut self.content {
            Content::Info(b) => b.show(ui, settings),
            Content::Rule(r) => (r.show(ui), None),
        }
    }

    /// Put the changes into the message.
    pub fn finish(self, project: &mut Project) {
        let Some(clip) = project.get_mut(self.clip) else { return };
        let mut lines = pieces::parse(&clip.text);
        match (self.content, self.target) {
            (Content::Rule(r), Target::Line(l)) => {
                let now = r.result();
                let Some(line) = lines.get_mut(l).filter(|_| now != r.was) else { return };
                line.hide = now;
            }
            (Content::Rule(r), Target::Chip(l, chip)) => {
                let now = r.result();
                let Some(at) = find(&lines, l, chip).filter(|_| now != r.was) else { return };
                let Piece::Group(g) = &mut lines[l].pieces[at] else { return };
                match now {
                    Some(rule) => g.rule = rule,
                    // As plain text it's taken apart when it's read again.
                    None => lines[l].pieces[at] = Piece::Text(std::mem::take(&mut g.text)),
                }
            }
            (Content::Info(mut b), Target::Chip(l, chip)) => {
                b.drop_unfinished();
                let Some(at) = find(&lines, l, chip).filter(|_| b.removed || b.now != b.was) else { return };
                if lines[l].pieces[at] != Piece::Info(b.was.clone()) {
                    return;
                }
                let mut new = b.now;
                // Text that hid together with it stays when it doesn't hide any more.
                let around = b.was.hide.filter(|_| new.hide.is_none() && !b.removed).unwrap_or_default();
                new.hide = new.hide.filter(|_| !b.line_hides);
                let mut new = vec![Piece::Text(around.before), Piece::Info(new), Piece::Text(around.after)];
                if b.removed {
                    new.clear();
                }
                lines[l].pieces.splice(at..=at, new);
                lines[l].tidy();
            }
            (Content::Info(_), Target::Line(_)) => return,
        }
        clip.text = pieces::to_text(&lines);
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

impl RuleEditor {
    /// What was chosen, or how it was if that isn't finished.
    fn result(&self) -> Option<Rule> {
        let unfinished = matches!(&self.now, Some(Some(c)) if c.unfinished());
        if unfinished { self.was.clone() } else { self.now.clone() }
    }

    fn show(&mut self, ui: &mut egui::Ui) -> bool {
        body(ui, |ui| {
            Grid::new("rule").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                ui.label("Hide");
                let was = self.was.clone().flatten();
                hide_choice(ui, &mut self.now, self.first.is_some(), was, || self.first.clone().unwrap_or_else(|| "Time".into()));
                ui.end_row();
                if let Some(Some(condition)) = &mut self.now {
                    condition_fields(ui, "If", condition, &mut self.looked_at);
                }
            });
            if let Some(Some(condition)) = &self.now {
                outcome(ui, condition, self.first.is_some());
            }
        });
        done(ui)
    }
}

/// When something hides. `empty` says whether it can have nothing to show, and `own` what a new condition looks at first.
fn hide_choice(ui: &mut egui::Ui, now: &mut Option<Rule>, empty: bool, was: Rule, own: impl Fn() -> String) {
    let selected = match now {
        None => NEVER,
        Some(None) => EMPTY,
        Some(_) => IF,
    };
    ComboBox::from_id_salt("hide").selected_text(selected).width(FIELD).show_ui(ui, |ui| {
        for choice in [NEVER, EMPTY, IF] {
            if (choice == EMPTY && !empty) || !ui.selectable_label(selected == choice, choice).clicked() || selected == choice {
                continue;
            }
            *now = match choice {
                NEVER => None,
                EMPTY => Some(None),
                _ => Some(Some(was.clone().unwrap_or_else(|| Condition::new(own(), Test::Above)))),
            };
        }
    });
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

impl InfoEditor {
    /// Leave out a condition without anything to compare with.
    fn drop_unfinished(&mut self) {
        if let Some(hide) = &mut self.now.hide
            && hide.condition.as_ref().is_some_and(Condition::unfinished)
        {
            hide.condition = None;
            if self.was.hide.is_none() && hide.before.is_empty() && hide.after.is_empty() {
                self.now.hide = None;
            }
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, settings: &mut Settings) -> (bool, Option<Dialog>) {
        let (mut close, mut next) = (false, None);
        let known = template::find(&self.now.name);
        body(ui, |ui| match known {
            Some(v) => self.fields(ui, v, settings),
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

    fn fields(&mut self, ui: &mut egui::Ui, v: &'static VarInfo, settings: &mut Settings) {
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
        let header = CollapsingHeader::new("Advanced").id_salt(("advanced", self.was.text())).default_open(set);
        header.show_unindented(ui, |ui| self.advanced(ui, v));
    }

    fn advanced(&mut self, ui: &mut egui::Ui, v: &VarInfo) {
        Grid::new("advanced").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
            if v.options() == Options::Width {
                ui.label("Length");
                let mut width = self.now.arg.as_ref().and_then(|a| a.parse().ok()).unwrap_or(DEFAULT_WIDTH);
                if ui.add(Slider::new(&mut width, 2..=40)).changed() {
                    self.now.arg = (width != DEFAULT_WIDTH).then(|| width.to_string());
                }
                ui.end_row();
            }
            if self.line_hides {
                return;
            }
            ui.label("Hide");
            let mut rule = self.now.hide.as_ref().map(|h| h.condition.clone());
            let was = self.was.hide.clone().unwrap_or_default();
            hide_choice(ui, &mut rule, true, was.condition.clone(), || self.now.expr());
            self.now.hide = rule.map(|condition| {
                // Going back to what it was brings the text back.
                let Hide { before, after, .. } = self.now.hide.take().unwrap_or(was);
                Hide { condition, before, after }
            });
            ui.end_row();
            if let Some(condition) = self.now.hide.as_mut().and_then(|h| h.condition.as_mut()) {
                condition_fields(ui, "If", condition, &mut self.looked_at);
            }
        });
        if self.line_hides {
            let text = "The whole line hides together. The button at the end of the line changes when.";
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

    /// Open something in a message, change it, and return the message.
    fn edit(text: &str, target: Target, change: impl FnOnce(&mut Content)) -> String {
        let mut p = Project { length: 5.0, clips: vec![], next_id: 1, layers: 1 };
        let id = p.add_clip(0, 0.0, 5.0, text.into());
        let mut editor = Editor::open(&p, id, target).unwrap_or_else(|| panic!("nothing at {target:?} in {text}"));
        change(&mut editor.content);
        editor.finish(&mut p);
        p.clips[0].text.clone()
    }

    fn info(text: &str, chip: usize, change: impl FnOnce(&mut InfoEditor)) -> String {
        edit(text, Target::Chip(0, chip), |c| match c {
            Content::Info(b) => change(b),
            Content::Rule(_) => panic!("not live info"),
        })
    }

    fn rule(text: &str, target: Target, now: Option<Rule>) -> String {
        edit(text, target, |c| match c {
            Content::Rule(r) => r.now = now,
            Content::Info(_) => panic!("live info"),
        })
    }

    fn hot(value: &str) -> Rule {
        Some(Condition { expr: "CPU".into(), test: Test::Above, value: value.into() })
    }

    #[test]
    fn changes_just_that_piece() {
        let text = "a {{Time}} {{Time}}";
        assert_eq!(info(text, 0, |_| {}), text);
        assert_eq!(info(text, 1, |b| b.now.arg = Some("UTC".into())), "a {{Time}} {{Time|UTC}}");
        assert_eq!(info(text, 0, |b| b.removed = true), "a  {{Time}}");
        let hide = |condition| Some(Hide { condition, before: "x".into(), after: String::new() });
        assert_eq!(info(text, 0, |b| b.now.hide = hide(None)), "a [[x{{Time}}]] {{Time}}");
        assert_eq!(info(text, 0, |b| b.now.hide = hide(hot("80"))), "a [[hide if CPU above \"80\": x{{Time}}]] {{Time}}");
        // Nothing filled in, so nothing changes.
        assert_eq!(info(text, 0, |b| b.now.hide = Some(Hide { condition: hot(""), ..Default::default() })), text);
    }

    #[test]
    fn text_stays_when_it_no_longer_hides() {
        let text = "a[[ ❤ {{Heartbeat}} bpm]]!";
        assert_eq!(info(text, 0, |b| b.now.hide = None), "a ❤ {{Heartbeat}} bpm!");
        assert_eq!(info(text, 0, |b| b.removed = true), "a!");
    }

    #[test]
    fn sets_when_lines_and_parts_hide() {
        let text = "x\n❤ {{Heartbeat}}";
        assert_eq!(rule(text, Target::Line(1), Some(None)), "x\n[[❤ {{Heartbeat}}]]");
        assert_eq!(rule(text, Target::Line(0), Some(hot("80"))), "[[hide if CPU above \"80\": x]]\n❤ {{Heartbeat}}");
        assert_eq!(rule(text, Target::Line(0), Some(hot(""))), text);
        assert_eq!(rule("[[❤ {{Heartbeat}}]]", Target::Line(0), None), "❤ {{Heartbeat}}");
        // Something that hides by itself goes along with its line.
        assert_eq!(rule("a[[ {{Song}}]]", Target::Line(0), Some(None)), "[[a {{Song}}]]");

        let part = "a [[{{Song}} by {{Artist}}]]";
        assert_eq!(rule(part, Target::Chip(0, 0), None), "a {{Song}} by {{Artist}}");
        assert_eq!(rule(part, Target::Chip(0, 0), Some(hot("80"))), "a [[hide if CPU above \"80\": {{Song}} by {{Artist}}]]");
    }
}
