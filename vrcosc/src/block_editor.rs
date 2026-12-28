//! The dialog that opens when a block in a message is clicked: what it shows, and how.

use crate::blocks::{self, Block};
use crate::dialog::{Dialog, Page};
use crate::model::{Project, Settings};
use crate::palette;
use crate::template::{self, Options, VarInfo};
use crate::theme;
use eframe::egui::{
    self, Align, Button, ComboBox, Grid, Layout, Margin, PopupCloseBehavior, RichText, ScrollArea, Slider, TextEdit,
};
use std::time::{Duration, Instant};

/// Wait for a pause in typing before asking for the weather there.
const SETTLE: Duration = Duration::from_millis(800);
const DEFAULT_WIDTH: usize = 10;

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
    zone_search: String,
    zones_open: bool,
    removed: bool,
}

/// A click on one of the handles around a part that hides together.
pub struct GroupEditor {
    clip: u64,
    at: usize,
    show_always: bool,
}

pub enum Editor {
    Block(BlockEditor),
    Group(GroupEditor),
}

impl Editor {
    /// For the character at `at` in the text as it's edited, if there is something to edit.
    pub fn open(project: &Project, clip: u64, at: usize) -> Option<Self> {
        let c = blocks::to_display(&project.get(clip)?.text).chars().nth(at)?;
        if c == blocks::OPEN || c == blocks::CLOSE {
            return Some(Self::Group(GroupEditor { clip, at, show_always: false }));
        }
        let block = Block::of(c)?;
        Some(Self::Block(BlockEditor {
            clip,
            at,
            was: block.clone(),
            now: block.clone(),
            preview: block,
            typed: None,
            zone_search: String::new(),
            zones_open: false,
            removed: false,
        }))
    }

    pub fn title(&self) -> String {
        match self {
            Self::Block(b) => template::find(&b.now.name).map_or(b.now.name.clone(), |v| v.label.to_owned()),
            Self::Group(_) => "Hidden together".into(),
        }
    }

    /// Returns whether to close, and where to go then.
    pub fn show(&mut self, ui: &mut egui::Ui, project: &Project, settings: &mut Settings) -> (bool, Option<Dialog>) {
        match self {
            Self::Block(b) => b.show(ui, project, settings),
            Self::Group(g) => {
                let text = "The part between the two handles hides while something in it has nothing to show. For example, no \
                            song is playing.";
                theme::paragraph(ui, RichText::new(text));
                ui.add_space(8.0);
                let done = ui.horizontal(|ui| {
                    let done = Button::new(RichText::new("Done").color(theme::WELL)).fill(theme::TEXT);
                    let done = ui.add(done).clicked();
                    g.show_always = ui.button("Always show it").clicked();
                    done
                });
                (done.inner || g.show_always, None)
            }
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
                if g.show_always
                    && let Some((open, close)) = blocks::group(&display, at)
                {
                    display.remove(close);
                    display.remove(open);
                    clip.text = text(&display);
                }
            }
            Self::Block(b) => {
                if (b.now == b.was && !b.removed) || Block::of(display[at]).as_ref() != Some(&b.was) {
                    return;
                }
                let mut new = if b.removed { String::new() } else { b.now.text() };
                // Text that hid together with it stays when it doesn't hide any more.
                if !b.removed
                    && b.now.hide.is_none()
                    && let Some((before, after)) = &b.was.hide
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

impl BlockEditor {
    fn show(&mut self, ui: &mut egui::Ui, project: &Project, settings: &mut Settings) -> (bool, Option<Dialog>) {
        let (mut close, mut next) = (false, None);
        let known = template::find(&self.now.name);
        match known {
            Some(v) => self.fields(ui, v, project, settings),
            None => {
                let text = format!(
                    "vrcosc doesn't know \u{201c}{}\u{201d}, so it's sent just like that. It may belong to a custom extension that's missing.",
                    self.now.name
                );
                theme::paragraph(ui, RichText::new(text).color(theme::WARN));
            }
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let done = Button::new(RichText::new("Done").color(theme::WELL)).fill(theme::TEXT);
            close = ui.add(done).clicked();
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
            if off || nothing {
                let why = if off { format!("{} is turned off", v.source.label()) } else { "Nothing to show right now".into() };
                ui.label(RichText::new(why).color(theme::MUTED));
            } else {
                ui.label(RichText::new(shown).size(15.0));
            }
        });
        if off && ui.button("Turn on").clicked() {
            settings.set_uses(v.source, true);
        }
        ui.add_space(8.0);

        Grid::new("block").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
            let siblings: Vec<_> = template::of_source(v.source);
            if siblings.len() > 1 {
                ui.label("Shows");
                ComboBox::from_id_salt("shows").selected_text(v.label).width(260.0).height(280.0).show_ui(ui, |ui| {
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
                Options::None => {}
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
                    if ui.add(TextEdit::singleline(&mut place).hint_text(hint).desired_width(260.0)).changed() {
                        place.retain(|c| !"{}[]|".contains(c));
                        self.now.arg = Some(place).filter(|p| !p.trim().is_empty());
                        self.typed = Some(Instant::now());
                    }
                    ui.end_row();
                }
                Options::Width => {
                    ui.label("Length");
                    let mut width = self.now.arg.as_ref().and_then(|a| a.parse().ok()).unwrap_or(DEFAULT_WIDTH);
                    if ui.add(Slider::new(&mut width, 2..=40)).changed() {
                        self.now.arg = (width != DEFAULT_WIDTH).then(|| width.to_string());
                    }
                    ui.end_row();
                }
            }
        });

        ui.add_space(6.0);
        let display: Vec<char> = project.get(self.clip).map(|c| blocks::to_display(&c.text).chars().collect()).unwrap_or_default();
        if self.at < display.len() && blocks::group(&display, self.at).is_some() {
            theme::paragraph(ui, RichText::new("Hides together with the text between the two handles.").small().color(theme::MUTED));
            return;
        }
        let mut hide = self.now.hide.is_some();
        if ui.add(theme::Switch::new(&mut hide, "Hide while there's nothing to show")).changed() {
            // Turning it off and on again brings the text back.
            self.now.hide = hide.then(|| self.was.hide.clone().unwrap_or_default());
        }
        if let Some((before, after)) = &mut self.now.hide {
            theme::paragraph(ui, RichText::new("This text hides with it:").small().color(theme::MUTED));
            Grid::new("around").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                for (label, hint, text) in [("Before", "Text before it", before), ("After", "Text after it", after)] {
                    ui.label(label);
                    if ui.add(TextEdit::singleline(text).hint_text(hint).desired_width(260.0)).changed() {
                        // These would end it early.
                        for marks in ["[[", "]]", "{{", "}}"] {
                            *text = text.replace(marks, "");
                        }
                    }
                    ui.end_row();
                }
            });
        }
    }

    fn zone(&mut self, ui: &mut egui::Ui) {
        const USUAL: &str = "Same as this computer";
        let current = self.now.arg.as_deref().map_or(USUAL.to_owned(), |z| z.replace('_', " "));
        let combo = ComboBox::from_id_salt("zone").selected_text(current).width(260.0).height(300.0);
        let was_open = self.zones_open;
        let list = combo.close_behavior(PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
            ui.set_min_width(250.0);
            let search = ui.add(TextEdit::singleline(&mut self.zone_search).hint_text("Search, for example: Berlin").desired_width(f32::INFINITY));
            if !was_open {
                search.request_focus();
            }
            let query = self.zone_search.trim().to_lowercase().replace(' ', "_");
            ScrollArea::vertical().max_height(220.0).min_scrolled_height(220.0).auto_shrink(false).show(ui, |ui| {
                if query.is_empty() && ui.selectable_label(self.now.arg.is_none(), USUAL).clicked() {
                    self.now.arg = None;
                    ui.close();
                }
                for zone in template::zones().filter(|z| z.to_lowercase().contains(&query)) {
                    if ui.selectable_label(self.now.arg.as_deref() == Some(zone), zone.replace('_', " ")).clicked() {
                        self.now.arg = Some(zone.to_owned());
                        self.zone_search.clear();
                        ui.close();
                    }
                }
            });
        });
        self.zones_open = list.inner.is_some();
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
        assert_eq!(edit(text, 2, |b| b.now.hide = Some(("x".into(), String::new()))), "a [[x{{Time}}]] {{Time}}");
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
        Editor::Group(GroupEditor { clip: id, at: 5, show_always: true }).finish(&mut p);
        assert_eq!(p.clips[0].text, "a{{Song}} {{Artist}}");
    }
}
