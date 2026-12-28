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

static PLAYER: Mutex<Player> = Mutex::new(Player::Any);

/// Called by the UI whenever settings may have changed.
pub fn configure(player: Player) {
    *PLAYER.lock().unwrap() = player;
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
