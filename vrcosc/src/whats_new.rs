//! What changed for users in each version, shown on the Updates page.

use crate::model::Settings;
use crate::update::Version;

pub struct Notes {
    pub version: Version,
    pub changes: &'static [&'static str],
}

/// Newest first. Every release needs an entry, in words that make sense to someone who only uses the app.
const NOTES: &[Notes] = &[
    Notes {
        version: Version::new(0, 5, 0),
        changes: &[
            "vrcosc is now called Blurb and has a new icon.",
            "New window: click the bubble to edit a message. All messages are in a strip below it.",
            "Insert: live info, emoji and new lines in one list with a search (Ctrl+K)",
            "Order and Timing: play messages one after another, or at exact times with overlaps",
            "Timing: any number of layers",
            "Headset: your own text for charging and not charging",
            "Light and dark theme under Settings, Help",
            "Spotify extension: new popup. Blurb doesn’t update the extension. The new version is under Releases on GitHub.",
        ],
    },
    Notes {
        version: Version::new(0, 4, 1),
        changes: &[
            "Headset: charging status",
            "Settings: release notes under Updates",
        ],
    },
    Notes {
        version: Version::new(0, 4, 0),
        changes: &[
            "Messages are now made of lines. Type your text and press + to add live info, emoji or more text.",
            "Click a piece of live info to change it, such as its time zone or city.",
            "Hide a line when there's nothing to show, or on a condition such as the CPU use being below 50.",
            "The new Extensions window turns each kind of live info on and off. You can also add extensions made by others.",
            "Choose whether songs come from Spotify, YTMDesktop or whichever is playing, and pick your own symbols for the progress bar.",
        ],
    },
];

/// The versions since the last one that ran, or nothing.
pub fn after_update(settings: &Settings) -> &'static [Notes] {
    // To someone new, everything is.
    if settings.tour_seen == 0 {
        return &[];
    }
    match Version::parse(&settings.version_seen) {
        Some(seen) => since(NOTES, seen),
        // It was a version from before this was kept, so there's no telling which.
        None => latest(),
    }
}

pub fn latest() -> &'static [Notes] {
    &NOTES[..1]
}

fn since(notes: &[Notes], seen: Version) -> &[Notes] {
    &notes[..notes.iter().take_while(|n| n.version > seen).count()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_version_has_notes() {
        assert_eq!(NOTES[0].version, Version::current(), "add what's new in this version to NOTES");
        assert!(NOTES.iter().all(|n| !n.changes.is_empty()));
        assert!(NOTES.windows(2).all(|n| n[0].version > n[1].version), "newest first");
    }

    #[test]
    fn lists_every_version_since_the_last_one() {
        let notes = [3, 2, 1].map(|minor| Notes { version: Version::new(0, minor, 0), changes: &["x"] });
        let count = |minor, patch| since(&notes, Version::new(0, minor, patch)).len();
        assert_eq!([count(3, 0), count(2, 1), count(2, 0), count(1, 0), count(0, 9)], [0, 1, 1, 2, 3]);
        // After going back to an older version.
        assert_eq!(count(4, 0), 0);
    }

    #[test]
    fn only_after_an_update() {
        let shown = |tour_seen, version_seen: &str| {
            let mut settings = Settings::default();
            settings.tour_seen = tour_seen;
            settings.version_seen = version_seen.into();
            !after_update(&settings).is_empty()
        };
        assert!(!shown(0, ""));
        assert!(shown(1, "") && shown(1, "0.0.1") && shown(1, "nonsense"));
        assert!(!shown(1, &Version::current().to_string()));
    }
}
