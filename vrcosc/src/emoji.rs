//! Emoji grid for the insert panel. Lists every Unicode emoji; VRChat's chatbox font
//! doesn't have all of them, so some may show as boxes in game.

use eframe::egui::{self, RichText};
use emojis::{Emoji, Group, SkinTone};

const RECENT_MAX: usize = 24;

pub struct EmojiPicker {
    tab: Tab,
    recent: Vec<&'static Emoji>,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Recent,
    Group(Group),
}

impl Default for EmojiPicker {
    fn default() -> Self {
        Self { tab: Tab::Group(Group::SmileysAndEmotion), recent: Vec::new() }
    }
}

fn group_label(g: Group) -> (&'static str, &'static str) {
    match g {
        Group::SmileysAndEmotion => ("😀", "Smileys & emotion"),
        Group::PeopleAndBody => ("👋", "People & body"),
        Group::AnimalsAndNature => ("🐱", "Animals & nature"),
        Group::FoodAndDrink => ("🍕", "Food & drink"),
        Group::TravelAndPlaces => ("✈", "Travel & places"),
        Group::Activities => ("⚽", "Activities"),
        Group::Objects => ("💡", "Objects"),
        Group::Symbols => ("❤", "Symbols"),
        Group::Flags => ("🏁", "Flags"),
    }
}

/// Skip skin-tone variants; the base emoji stands in for them.
fn is_base(e: &Emoji) -> bool {
    matches!(e.skin_tone(), None | Some(SkinTone::Default))
}

fn matches(e: &Emoji, query: &str) -> bool {
    e.name().to_lowercase().contains(query) || e.shortcodes().any(|s| s.contains(query))
}

impl EmojiPicker {
    /// Browse by category. Returns the emoji the user clicked, if any.
    pub fn show(&mut self, ui: &mut egui::Ui) -> Option<&'static str> {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            ui.spacing_mut().button_padding.x = 6.0;
            if !self.recent.is_empty() {
                ui.selectable_value(&mut self.tab, Tab::Recent, "Recent");
            }
            for g in Group::iter() {
                let (icon, name) = group_label(g);
                ui.selectable_value(&mut self.tab, Tab::Group(g), RichText::new(icon).size(17.0)).on_hover_text(name);
            }
        });
        ui.label(RichText::new("VRChat's font lacks some of these. They show as boxes there.").small().weak());
        let list = match self.tab {
            Tab::Recent => self.recent.clone(),
            Tab::Group(g) => g.emojis().filter(|e| is_base(e)).collect(),
        };
        self.grid(ui, &list)
    }

    /// Emoji matching a lowercase query.
    pub fn search(&mut self, ui: &mut egui::Ui, query: &str) -> Option<&'static str> {
        let list: Vec<_> = emojis::iter().filter(|e| is_base(e) && matches(e, query)).collect();
        if list.is_empty() {
            ui.label(RichText::new("No emoji with that name.").small().weak());
            return None;
        }
        self.grid(ui, &list)
    }

    fn grid(&mut self, ui: &mut egui::Ui, list: &[&'static Emoji]) -> Option<&'static str> {
        const CELL: f32 = 34.0;
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.spacing_mut().button_padding = egui::Vec2::ZERO;
        let columns = ((ui.available_width() - 12.0) / CELL).max(1.0) as usize;
        let mut picked = None;
        egui::ScrollArea::vertical().id_salt("emoji").auto_shrink([false, false]).show_rows(
            ui,
            CELL,
            list.len().div_ceil(columns),
            |ui, rows| {
                for row in list.chunks(columns).skip(rows.start).take(rows.len()) {
                    ui.horizontal(|ui| {
                        for e in row {
                            let button = egui::Button::new(RichText::new(e.as_str()).size(21.0)).frame_when_inactive(false);
                            if ui.add_sized([CELL, CELL], button).on_hover_text(e.name()).clicked() {
                                picked = Some(*e);
                            }
                        }
                    });
                }
            },
        );

        let e = picked?;
        self.recent.retain(|r| r.as_str() != e.as_str());
        self.recent.insert(0, e);
        self.recent.truncate(RECENT_MAX);
        Some(e.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_by_name_and_shortcode() {
        assert!(emojis::iter().any(|e| is_base(e) && matches(e, "cat face")));
        assert!(emojis::iter().any(|e| is_base(e) && matches(e, "thumbsup")));
        assert!(!emojis::iter().any(|e| e.skin_tone() == Some(SkinTone::Dark) && is_base(e)));
    }
}
