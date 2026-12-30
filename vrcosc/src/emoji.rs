//! Every Unicode emoji, to browse and search. VRChat's chatbox font doesn't have all of them.

use emojis::{Emoji, Group, SkinTone};

const RECENT_MAX: usize = 24;

/// Skip skin-tone variants; the base emoji stands in for them.
fn is_base(e: &Emoji) -> bool {
    matches!(e.skin_tone(), None | Some(SkinTone::Default))
}

fn matches(e: &Emoji, query: &str) -> bool {
    e.name().to_lowercase().contains(query) || e.shortcodes().any(|s| s.contains(query))
}

/// The ones that match a lowercase query. What starts with it goes first.
pub fn search(query: &str) -> Vec<&'static Emoji> {
    let mut found: Vec<_> = emojis::iter().filter(|e| is_base(e) && matches(e, query)).collect();
    found.sort_by_key(|e| !e.name().starts_with(query) && !e.shortcodes().any(|s| s == query));
    found
}

#[derive(Default)]
pub struct Recent(Vec<&'static Emoji>);

impl Recent {
    pub fn add(&mut self, emoji: &'static Emoji) {
        self.0.retain(|r| r.as_str() != emoji.as_str());
        self.0.insert(0, emoji);
        self.0.truncate(RECENT_MAX);
    }

    /// All emoji by group, with the recent ones first.
    pub fn groups(&self) -> Vec<(&'static str, Vec<&'static Emoji>)> {
        let recent = Some(("Recent", self.0.clone())).filter(|r| !r.1.is_empty());
        let all = Group::iter().map(|g| (label(g), g.emojis().filter(|e| is_base(e)).collect()));
        recent.into_iter().chain(all).collect()
    }
}

fn label(g: Group) -> &'static str {
    match g {
        Group::SmileysAndEmotion => "Smileys and emotion",
        Group::PeopleAndBody => "People and body",
        Group::AnimalsAndNature => "Animals and nature",
        Group::FoodAndDrink => "Food and drink",
        Group::TravelAndPlaces => "Travel and places",
        Group::Activities => "Activities",
        Group::Objects => "Objects",
        Group::Symbols => "Symbols",
        Group::Flags => "Flags",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_by_name_and_shortcode() {
        assert!(!search("cat face").is_empty() && !search("thumbsup").is_empty());
        assert_eq!(search("cat")[0].name().split(' ').next(), Some("cat"));
        assert!(!emojis::iter().any(|e| e.skin_tone() == Some(SkinTone::Dark) && is_base(e)));
    }

    #[test]
    fn keeps_recent_ones_first() {
        let mut recent = Recent::default();
        assert_eq!(recent.groups()[0].0, "Smileys and emotion");
        let (a, b) = (search("cat")[0], search("dog")[0]);
        for e in [a, b, a] {
            recent.add(e);
        }
        assert_eq!(recent.groups()[0].1, [a, b]);
    }
}
