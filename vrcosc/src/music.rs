//! Picks the current song from the places it can come from.

use crate::api::{self, Song};
use crate::ytmdesktop;
use std::sync::Mutex;

/// Where the user wants the song from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Player {
    /// Whichever is playing.
    #[default]
    Any,
    Spotify,
    YtmDesktop,
}

/// What the progress bar and the play or pause symbol are made of. Each can be any text, for example an emoji.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Symbols {
    pub playing: String,
    pub paused: String,
    /// The part of the bar that was played, and the rest. The usual one when empty.
    pub played: String,
    pub left: String,
    /// Between them. Can be empty.
    pub position: String,
}

impl Default for Symbols {
    fn default() -> Self {
        Self::new(["▶", "⏸"], ["━", "●", "─"])
    }
}

impl Symbols {
    fn new([playing, paused]: [&str; 2], [played, position, left]: [&str; 3]) -> Self {
        Self { playing: playing.into(), paused: paused.into(), played: played.into(), left: left.into(), position: position.into() }
    }

    /// `width` symbols long.
    pub fn bar(&self, pos: u64, dur: u64, width: usize) -> String {
        let usual = Self::default();
        let or = |symbol: &str, usual: &str| if symbol.is_empty() { usual.to_owned() } else { symbol.to_owned() };
        let cells = width - usize::from(!self.position.is_empty());
        let part = if dur == 0 { 0.0 } else { pos as f64 / dur as f64 };
        let played = ((part * cells as f64).round() as usize).min(cells);
        let (before, after) = (or(&self.played, &usual.played), or(&self.left, &usual.left));
        format!("{}{}{}", before.repeat(played), self.position, after.repeat(cells - played))
    }

    pub fn status(&self, playing: bool) -> &str {
        if playing { &self.playing } else { &self.paused }
    }
}

static PLAYER: Mutex<Player> = Mutex::new(Player::Any);
static SYMBOLS: Mutex<Option<Symbols>> = Mutex::new(None);

/// Called by the UI whenever settings may have changed.
pub fn configure(player: Player, symbols: &Symbols) {
    *PLAYER.lock().unwrap() = player;
    let mut current = SYMBOLS.lock().unwrap();
    if current.as_ref() != Some(symbols) {
        *current = Some(symbols.clone());
    }
}

pub fn symbols() -> Symbols {
    SYMBOLS.lock().unwrap().clone().unwrap_or_default()
}

pub fn player() -> Player {
    *PLAYER.lock().unwrap()
}

/// The current song from Spotify or YTMDesktop, or `None` if nothing is playing.
pub fn song() -> Option<Song> {
    pick(player(), api::song(), ytmdesktop::song())
}

/// With any player, a playing song beats a paused one.
fn pick(player: Player, spotify: Option<Song>, ytmdesktop: Option<Song>) -> Option<Song> {
    match (spotify, ytmdesktop) {
        (s, _) if player == Player::Spotify => s,
        (_, y) if player == Player::YtmDesktop => y,
        (Some(s), Some(y)) if y.update.playing && !s.update.playing => Some(y),
        (s, y) => s.or(y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::SongUpdate;

    #[test]
    fn bars() {
        let usual = Symbols::default();
        assert_eq!(usual.bar(0, 100, 5), "●────");
        assert_eq!(usual.bar(50, 100, 5), "━━●──");
        assert_eq!(usual.bar(100, 100, 5), "━━━━●");
        assert_eq!(usual.bar(5, 0, 3), "●──");
        // Longer than the song says it is.
        assert_eq!(usual.bar(300, 100, 3), "━━●");
        let emoji = Symbols::new(["🎶", ""], ["🟩", "", "⬜"]);
        assert_eq!(emoji.bar(50, 100, 4), "🟩🟩⬜⬜");
        assert_eq!(emoji.bar(100, 100, 2), "🟩🟩");
        assert_eq!(Symbols::new(["", ""], ["", "❤️", ""]).bar(50, 100, 3), "━❤️─");
        assert_eq!((emoji.status(true), emoji.status(false)), ("🎶", ""));
    }

    #[test]
    fn a_playing_song_wins() {
        let song = |title: &str, playing| {
            let update = SongUpdate { title: title.into(), playing, ..Default::default() };
            Some(Song { update, received_at: std::time::Instant::now() })
        };
        let title = |s, y| pick(Player::Any, s, y).map(|s| s.update.title);
        assert_eq!(title(song("s", false), song("y", true)).as_deref(), Some("y"));
        assert_eq!(title(song("s", true), song("y", false)).as_deref(), Some("s"));
        assert_eq!(title(song("s", true), song("y", true)).as_deref(), Some("s"));
        assert_eq!(title(None, song("y", false)).as_deref(), Some("y"));
        assert_eq!(title(None, None), None);
        // Only the chosen one counts, whatever the other does.
        let only = |player, s, y| pick(player, s, y).map(|s| s.update.title);
        assert_eq!(only(Player::Spotify, song("s", false), song("y", true)).as_deref(), Some("s"));
        assert_eq!(only(Player::Spotify, None, song("y", true)), None);
        assert_eq!(only(Player::YtmDesktop, song("s", true), song("y", false)).as_deref(), Some("y"));
        assert_eq!(only(Player::YtmDesktop, song("s", true), None), None);
    }
}
