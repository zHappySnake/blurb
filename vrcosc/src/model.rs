use crate::template::{self, Source};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Instant;

/// Shortest allowed clip. VRChat throttles chatbox spam, so very short clips wouldn't show anyway.
pub const MIN_CLIP: f64 = 1.5;
pub const MIN_LENGTH: f64 = 2.0;
/// Longest a message can stay, and all of them together.
pub const MAX_SECONDS: f64 = 3600.0;
/// How long a new message stays.
pub const NEW_SECONDS: f64 = 10.0;
/// VRChat chatbox limits.
pub const MAX_CHARS: usize = 144;
pub const MAX_LINES: usize = 9;

/// The least that's saved as the number of layers, for versions that had empty ones.
const LAYERS: usize = 2;

fn default_layers() -> usize {
    LAYERS
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Clip {
    pub id: u64,
    /// 0 is the bottom layer, which is also where clips from older project files go.
    #[serde(default)]
    pub layer: usize,
    pub start: f64,
    pub duration: f64,
    pub text: String,
}

impl Clip {
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Project {
    /// Loop length in seconds.
    pub length: f64,
    pub clips: Vec<Clip>,
    pub next_id: u64,
    /// Only for older versions, which could have empty layers.
    #[serde(default = "default_layers")]
    pub layers: usize,
}

impl Default for Project {
    fn default() -> Self {
        let mut p = Self { length: NEW_SECONDS, clips: Vec::new(), next_id: 1, layers: LAYERS };
        p.add_clip(0, 0.0, NEW_SECONDS, String::new());
        p
    }
}

impl Project {
    pub fn add_clip(&mut self, layer: usize, start: f64, duration: f64, text: String) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.clips.push(Clip { id, layer, start, duration, text });
        self.sort();
        id
    }

    pub fn sort(&mut self) {
        self.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    }

    pub fn get(&self, id: u64) -> Option<&Clip> {
        self.clips.iter().find(|c| c.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Clip> {
        self.clips.iter_mut().find(|c| c.id == id)
    }

    pub fn remove(&mut self, id: u64) {
        self.clips.retain(|c| c.id != id);
    }

    pub fn clip_at(&self, layer: usize, t: f64) -> Option<&Clip> {
        self.clips.iter().find(|c| c.layer == layer && t >= c.start && t < c.end())
    }

    /// Texts of the clips at time `t`, top layer first.
    pub fn texts_at(&self, t: f64) -> Vec<String> {
        let mut clips: Vec<_> = self.clips.iter().filter(|c| t >= c.start && t < c.end()).collect();
        clips.sort_by_key(|c| std::cmp::Reverse(c.layer));
        clips.into_iter().map(|c| c.text.clone()).collect()
    }

    /// At least one, and enough for every clip.
    pub fn layer_count(&self) -> usize {
        self.clips.iter().map(|c| c.layer + 1).max().unwrap_or(1)
    }

    /// Close up layers that have become empty, except for the bottom one: what's there plays in order.
    pub fn tidy_layers(&mut self) {
        let mut used: Vec<_> = self.clips.iter().map(|c| c.layer).filter(|&l| l > 0).collect();
        used.sort_unstable();
        used.dedup();
        for c in self.clips.iter_mut().filter(|c| c.layer > 0) {
            c.layer = used.iter().position(|&l| l == c.layer).map_or(c.layer, |at| at + 1);
        }
        self.layers = self.layer_count().max(LAYERS);
    }

    /// Move a clip to another layer, starting at `start`. Does nothing if it would overlap there.
    pub fn move_to_layer(&mut self, id: u64, layer: usize, start: f64) -> bool {
        let Some(duration) = self.get(id).map(|c| c.duration) else { return false };
        let start = start.clamp(0.0, (self.length - duration).max(0.0));
        let end = start + duration;
        if self.clips.iter().any(|c| c.id != id && c.layer == layer && c.start < end && start < c.end()) {
            return false;
        }
        if let Some(c) = self.get_mut(id) {
            (c.layer, c.start) = (layer, start);
        }
        true
    }

    pub fn last_end(&self) -> f64 {
        self.clips.iter().map(Clip::end).fold(0.0, f64::max)
    }

    /// The free range a clip may occupy without overlapping neighbours on its layer: (prev_end, next_start).
    pub fn neighbour_bounds(&self, id: u64) -> (f64, f64) {
        let Some(me) = self.get(id) else { return (0.0, self.length) };
        let mut lo: f64 = 0.0;
        let mut hi = self.length;
        for c in &self.clips {
            if c.id == id || c.layer != me.layer {
                continue;
            }
            if c.start < me.start {
                lo = lo.max(c.end());
            } else {
                hi = hi.min(c.start);
            }
        }
        (lo, hi)
    }

    /// The empty gap on a layer containing time `t`, if any.
    pub fn gap_at(&self, layer: usize, t: f64) -> Option<(f64, f64)> {
        if t < 0.0 || t >= self.length || self.clip_at(layer, t).is_some() {
            return None;
        }
        let clips = || self.clips.iter().filter(|c| c.layer == layer);
        let lo = clips().map(Clip::end).filter(|&e| e <= t).fold(0.0, f64::max);
        let hi = clips().map(|c| c.start).filter(|&s| s > t).fold(self.length, f64::min);
        Some((lo, hi))
    }
}

/// Editing messages by their order. The ones on the bottom layer follow each other, with pauses between them where
/// there's room. The others are on top of them at a time of their own.
impl Project {
    /// Every message, by when it starts. Their numbers in the app are places in this.
    pub fn order(&self) -> Vec<&Clip> {
        let mut clips: Vec<_> = self.clips.iter().collect();
        clips.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.layer.cmp(&b.layer)));
        clips
    }

    /// The messages that follow each other.
    pub fn in_order(&self) -> Vec<&Clip> {
        self.order().into_iter().filter(|c| c.layer == 0).collect()
    }

    pub fn on_top(&self) -> Vec<&Clip> {
        self.order().into_iter().filter(|c| c.layer > 0).collect()
    }

    /// Change the messages that follow each other. Each comes with the pause before it, which moves along, and
    /// what's on top keeps its time.
    fn change_order(&mut self, change: impl FnOnce(&mut Vec<(f64, Clip)>)) {
        self.sort();
        let (bottom, top): (Vec<_>, Vec<_>) = std::mem::take(&mut self.clips).into_iter().partition(|c| c.layer == 0);
        let mut at = 0.0;
        let mut list = Vec::new();
        for c in bottom {
            let pause = (c.start - at).max(0.0);
            at = c.end();
            list.push((pause, c));
        }
        let top_end = top.iter().map(Clip::end).fold(0.0, f64::max);
        // What's on top may be the reason for the time after the last one.
        // It's also there when everything is shorter than it can be.
        let unwanted = list.is_empty() || top_end > at && top_end >= self.length - 1e-6 || self.length <= MIN_LENGTH;
        let after = if unwanted { 0.0 } else { (self.length - at).max(0.0) };
        change(&mut list);
        at = 0.0;
        for (pause, c) in &mut list {
            c.start = round(at + *pause);
            at = c.end();
        }
        let after = if list.is_empty() { 0.0 } else { after };
        self.length = round(at + after).max(top_end).max(MIN_LENGTH);
        self.clips = list.into_iter().map(|(_, c)| c).chain(top).collect();
        self.sort();
        self.tidy_layers();
    }

    /// Add a message after all others.
    pub fn append(&mut self, duration: f64, text: String) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        // The new one goes where the pause at the end was.
        self.set_end_pause(0.0);
        self.change_order(|list| list.push((0.0, Clip { id, layer: 0, start: 0.0, duration, text })));
        id
    }

    /// A copy right after the message.
    pub fn duplicate(&mut self, id: u64) -> Option<u64> {
        let mut copy = self.get(id)?.clone();
        copy.id = self.next_id;
        self.next_id += 1;
        let new = copy.id;
        if copy.layer == 0 {
            self.change_order(|list| {
                let at = list.iter().position(|(_, c)| c.id == id).map_or(list.len(), |i| i + 1);
                list.insert(at, (0.0, copy));
            });
        } else {
            copy.start = copy.end();
            copy.layer = self.free_layer(copy.layer, new, copy.start, copy.end());
            self.length = self.length.max(copy.end());
            self.clips.push(copy);
            self.sort();
            self.tidy_layers();
        }
        Some(new)
    }

    /// Remove a message. The ones after it move up, unless they `stay` at their times.
    pub fn delete(&mut self, id: u64, stay: bool) {
        if stay || self.get(id).is_some_and(|c| c.layer > 0) {
            self.remove(id);
            self.tidy_layers();
        } else {
            self.change_order(|list| list.retain(|(_, c)| c.id != id));
        }
        if self.clips.is_empty() {
            self.length = MIN_LENGTH;
        }
    }

    /// Where the message is among those that follow each other, and how many there are.
    pub fn place(&self, id: u64) -> Option<(usize, usize)> {
        let list = self.in_order();
        list.iter().position(|c| c.id == id).map(|at| (at, list.len()))
    }

    /// Put a message before another one, or after all of them.
    pub fn move_before(&mut self, id: u64, next: Option<u64>) {
        if next == Some(id) {
            return;
        }
        self.change_order(|list| {
            let Some(from) = list.iter().position(|(_, c)| c.id == id) else { return };
            let moved = list.remove(from);
            let to = next.and_then(|n| list.iter().position(|(_, c)| c.id == n)).unwrap_or(list.len());
            list.insert(to, moved);
        });
    }

    /// Swap a message with the one before or after it.
    pub fn move_by_one(&mut self, id: u64, later: bool) {
        self.change_order(|list| {
            let Some(from) = list.iter().position(|(_, c)| c.id == id) else { return };
            let to = if later { from + 1 } else { from.wrapping_sub(1) };
            if to < list.len() {
                list.swap(from, to);
            }
        });
    }

    pub fn set_duration(&mut self, id: u64, duration: f64) {
        let duration = duration.clamp(MIN_CLIP, MAX_SECONDS);
        let Some(clip) = self.get(id).cloned() else { return };
        if clip.layer == 0 {
            self.change_order(|list| {
                if let Some((_, c)) = list.iter_mut().find(|(_, c)| c.id == id) {
                    c.duration = duration;
                }
            });
            return;
        }
        let next = self.clips.iter().filter(|c| c.layer == clip.layer && c.start > clip.start).map(|c| c.start).fold(f64::INFINITY, f64::min);
        let duration = duration.min(next - clip.start).max(MIN_CLIP);
        if let Some(c) = self.get_mut(id) {
            c.duration = duration;
        }
        self.length = self.length.max(clip.start + duration);
    }

    /// How long there's nothing between this message and the one before it.
    pub fn pause_before(&self, id: u64) -> f64 {
        let list = self.in_order();
        let Some(at) = list.iter().position(|c| c.id == id) else { return 0.0 };
        round((list[at].start - if at > 0 { list[at - 1].end() } else { 0.0 }).max(0.0))
    }

    pub fn set_pause_before(&mut self, id: u64, pause: f64) {
        self.change_order(|list| {
            if let Some((before, _)) = list.iter_mut().find(|(_, c)| c.id == id) {
                *before = pause.max(0.0);
            }
        });
    }

    pub fn end_pause(&self) -> f64 {
        round((self.length - self.last_end()).max(0.0))
    }

    pub fn set_end_pause(&mut self, pause: f64) {
        self.length = round(self.last_end() + pause.max(0.0)).max(MIN_LENGTH);
    }

    /// Show a message at a set time, on top of the others.
    pub fn put_on_top(&mut self, id: u64, start: f64) {
        let Some(mut clip) = self.get(id).cloned() else { return };
        if clip.layer == 0 {
            self.change_order(|list| list.retain(|(_, c)| c.id != id));
        } else {
            self.remove(id);
        }
        clip.start = round(start.clamp(0.0, MAX_SECONDS));
        clip.layer = self.free_layer(1, id, clip.start, clip.end());
        self.length = self.length.max(clip.end());
        self.clips.push(clip);
        self.sort();
        self.tidy_layers();
    }

    /// Let a message that's on top take its turn with the others.
    pub fn put_in_order(&mut self, id: u64) {
        let Some(mut clip) = self.get(id).filter(|c| c.layer > 0).cloned() else { return };
        self.remove(id);
        clip.layer = 0;
        self.change_order(|list| {
            // After the one it was on top of.
            let at = list.iter().position(|(_, c)| c.end() > clip.start + 1e-6).map_or(list.len(), |i| i + 1);
            list.insert(at, (0.0, clip));
        });
    }

    fn is_free(&self, layer: usize, id: u64, start: f64, end: f64) -> bool {
        !self.clips.iter().any(|c| c.id != id && c.layer == layer && c.start < end - 1e-6 && start < c.end() - 1e-6)
    }

    /// The first layer from this one up with nothing else at that time.
    fn free_layer(&self, from: usize, id: u64, start: f64, end: f64) -> usize {
        (from..).find(|&l| self.is_free(l, id, start, end)).unwrap_or(from)
    }

    /// Move a message in time without touching the others.
    pub fn nudge(&mut self, id: u64, by: f64) {
        let (lo, hi) = self.neighbour_bounds(id);
        if let Some(c) = self.get_mut(id) {
            c.start = round((c.start + by).clamp(lo, (hi - c.duration).max(lo)));
        }
        self.sort();
    }

    /// Move a message to the layer above or below. Returns whether there was room.
    pub fn change_layer(&mut self, id: u64, up: bool) -> bool {
        let top = self.layer_count();
        let Some(c) = self.get(id) else { return true };
        let (start, end, layer) = (c.start, c.end(), c.layer);
        if up && layer >= top || !up && layer == 0 {
            return true;
        }
        let to = if up { layer + 1 } else { layer - 1 };
        if !self.is_free(to, id, start, end) {
            return false;
        }
        if let Some(c) = self.get_mut(id) {
            c.layer = to;
        }
        self.tidy_layers();
        true
    }

    /// Whether every message follows the one before it, without pauses.
    pub fn is_plain(&self) -> bool {
        let same = |a: f64, b: f64| (a - b).abs() < 1e-2;
        let mut at = 0.0;
        for c in self.order() {
            if c.layer != 0 || !same(c.start, at) {
                return false;
            }
            at = c.end();
        }
        self.clips.is_empty() || same(self.length, at.max(MIN_LENGTH))
    }

    /// Remove pauses, and let what's on top take turns with the others.
    pub fn line_up(&mut self) {
        self.clips.sort_by(|a, b| a.start.total_cmp(&b.start).then(b.layer.cmp(&a.layer)));
        let mut at = 0.0;
        for c in &mut self.clips {
            (c.layer, c.start) = (0, round(at));
            at = c.end();
        }
        self.length = at.max(MIN_LENGTH);
        self.tidy_layers();
    }

    /// The message that shows at `t`: the highest one with something to say.
    pub fn shown_at(&self, t: f64) -> Option<&Clip> {
        let mut clips: Vec<_> = self.clips.iter().filter(|c| t >= c.start && t < c.end()).collect();
        clips.sort_by_key(|c| std::cmp::Reverse(c.layer));
        clips.into_iter().find(|c| !template::render(&c.text).trim().is_empty())
    }
}

/// To a thousandth of a second, so adding up doesn't leave tiny gaps.
fn round(seconds: f64) -> f64 {
    (seconds * 1000.0).round() / 1000.0
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub host: String,
    pub port: u16,
    /// Play VRChat's notification sound when the text changes.
    pub notify_sound: bool,
    /// Minimum seconds between messages (VRChat spam protection).
    pub min_interval: f64,
    /// Re-send the current text this often so the bubble doesn't time out.
    pub keepalive: f64,
    /// Default place for weather variables ("Berlin", "Paris, US", "52.52, 13.41").
    pub weather_location: String,
    pub weather_units: crate::weather::Units,
    pub music_player: crate::music::Player,
    pub music_symbols: crate::music::Symbols,
    pub headset_charging: crate::headset::ChargingText,
    /// The built-in extensions that are on. `None` in files from before there was a choice.
    pub uses: Option<Vec<Source>>,
    /// The custom extensions that are on, by folder name. Separate, so older versions can still read the file.
    pub extensions: Vec<String>,
    /// What was entered in the settings of custom extensions, by folder name.
    pub extension_settings: BTreeMap<String, BTreeMap<String, String>>,
    /// Whether `uses` really turns things off. In older files it only hid them, so messages may need more than it says.
    uses_checked: bool,
    /// Only read from older files, which had a switch for it.
    #[serde(skip_serializing)]
    heart_rate: bool,
    /// Look for a new version on start and once a day.
    pub check_updates: bool,
    /// Show the messages by their times instead of their order.
    pub timeline: bool,
    pub look: crate::theme::Look,
    /// Above 0 once the app has been used. It's what older versions keep about their welcome tour.
    pub tour_seen: u32,
    /// Whether the steps to turn on OSC were shown, or aren't needed. `None` in files from before they existed.
    pub osc_shown: Option<bool>,
    /// The version that ran last, to tell what's new after an update. Empty in files from before this was kept.
    pub version_seen: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 9000,
            notify_sound: false,
            min_interval: 1.5,
            keepalive: 10.0,
            weather_location: String::new(),
            weather_units: crate::weather::Units::Metric,
            music_player: Default::default(),
            music_symbols: Default::default(),
            headset_charging: Default::default(),
            uses: None,
            extensions: Vec::new(),
            extension_settings: BTreeMap::new(),
            uses_checked: false,
            heart_rate: true,
            check_updates: true,
            timeline: false,
            look: Default::default(),
            tour_seen: 0,
            osc_shown: None,
            version_seen: String::new(),
        }
    }
}

impl Settings {
    pub fn target(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    pub fn uses(&self, source: Source) -> bool {
        match source {
            Source::Custom(id) => self.extensions.iter().any(|e| e == id),
            _ => self.uses.as_ref().is_some_and(|u| u.contains(&source)),
        }
    }

    pub fn set_uses(&mut self, source: Source, on: bool) {
        if let Source::Custom(id) = source {
            self.extensions.retain(|e| e != id);
            if on {
                self.extensions.push(id.to_owned());
            }
            return;
        }
        let uses = self.uses.get_or_insert_default();
        uses.retain(|&s| s != source);
        if on {
            uses.push(source);
        }
    }

    /// Without a choice yet, start with the time and whatever is set up or in a message already.
    pub fn guess_uses(&mut self, project: &Project) {
        let checked = std::mem::replace(&mut self.uses_checked, true);
        if self.uses.is_some() && checked {
            return;
        }
        let in_messages: Vec<_> = project.clips.iter().flat_map(|c| template::sources(&c.text)).collect();
        if self.uses.is_some() {
            // Heart rate already was off without it.
            for source in Source::ALL.into_iter().filter(|s| *s != Source::Heart && in_messages.contains(s)) {
                self.set_uses(source, true);
            }
            return;
        }
        let used = |s: &Source| match s {
            Source::Time => true,
            Source::Heart => self.heart_rate && in_messages.contains(s),
            Source::Weather => !self.weather_location.trim().is_empty() || in_messages.contains(s),
            _ => in_messages.contains(s),
        };
        self.uses = Some(Source::ALL.into_iter().filter(used).collect());
    }
}

/// Playback clock. Position is derived from an anchor so it's exact regardless of tick rate.
pub struct Playback {
    pub playing: bool,
    /// Send to VRChat while playing. Otherwise it's a preview that only the app shows.
    pub live: bool,
    anchor: Instant,
    anchor_pos: f64,
}

impl Default for Playback {
    fn default() -> Self {
        Self { playing: false, live: false, anchor: Instant::now(), anchor_pos: 0.0 }
    }
}

impl Playback {
    pub fn position(&self, length: f64) -> f64 {
        let raw = if self.playing {
            self.anchor_pos + self.anchor.elapsed().as_secs_f64()
        } else {
            self.anchor_pos
        };
        raw.rem_euclid(length.max(MIN_LENGTH))
    }

    pub fn seek(&mut self, pos: f64) {
        self.anchor_pos = pos;
        self.anchor = Instant::now();
    }

    pub fn sending(&self) -> bool {
        self.playing && self.live
    }

    pub fn start(&mut self, live: bool, length: f64) {
        self.live = live;
        self.set_playing(true, length);
    }

    pub fn set_playing(&mut self, playing: bool, length: f64) {
        let pos = self.position(length);
        self.playing = playing;
        self.seek(pos);
    }
}

#[derive(Default)]
pub struct Status {
    pub last_sent: Option<String>,
    pub last_sent_at: Option<Instant>,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SaveFile {
    pub project: Project,
    pub settings: Settings,
}

/// Everything shared between the UI thread and the OSC engine thread.
#[derive(Default)]
pub struct Shared {
    pub project: Project,
    pub settings: Settings,
    pub playback: Playback,
    pub status: Status,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proj() -> Project {
        let mut p = Project { length: 30.0, clips: vec![], next_id: 1, layers: LAYERS };
        p.add_clip(0, 0.0, 5.0, "a".into());
        p.add_clip(0, 10.0, 5.0, "b".into());
        p
    }

    #[test]
    fn clip_lookup_and_gaps() {
        let p = proj();
        assert_eq!(p.clip_at(0, 2.0).unwrap().text, "a");
        assert!(p.clip_at(0, 5.0).is_none());
        assert_eq!(p.gap_at(0, 7.0), Some((5.0, 10.0)));
        assert_eq!(p.gap_at(0, 20.0), Some((15.0, 30.0)));
        assert_eq!(p.gap_at(0, 2.0), None);
    }

    #[test]
    fn neighbour_bounds() {
        let p = proj();
        assert_eq!(p.neighbour_bounds(1), (0.0, 10.0));
        assert_eq!(p.neighbour_bounds(2), (5.0, 30.0));
    }

    #[test]
    fn layers_are_independent() {
        let mut p = proj();
        let top = p.add_clip(1, 3.0, 9.0, "top".into());
        assert_eq!(p.texts_at(2.0), ["a"]);
        assert_eq!(p.texts_at(4.0), ["top", "a"]);
        assert_eq!(p.texts_at(7.0), ["top"]);
        assert!(p.texts_at(20.0).is_empty());
        assert_eq!(p.neighbour_bounds(top), (0.0, 30.0));
        assert_eq!(p.neighbour_bounds(1), (0.0, 10.0));
        assert_eq!(p.gap_at(1, 2.0), Some((0.0, 3.0)));

        // Blocked by "b" at 10-15, fine after it, and kept inside the loop.
        assert!(!p.move_to_layer(top, 0, 5.0));
        assert_eq!((p.get(top).unwrap().layer, p.get(top).unwrap().start), (1, 3.0));
        assert!(p.move_to_layer(top, 0, 25.0));
        assert_eq!((p.get(top).unwrap().layer, p.get(top).unwrap().start), (0, 21.0));
    }

    /// Each message as its text and start, and how long everything takes.
    fn times(p: &Project) -> (Vec<(&str, f64)>, f64) {
        (p.order().iter().map(|c| (c.text.as_str(), c.start)).collect(), p.length)
    }

    #[test]
    fn layers_come_and_go_with_their_messages() {
        let mut p = proj();
        let top = p.add_clip(4, 0.0, 5.0, "top".into());
        p.add_clip(2, 0.0, 5.0, "middle".into());
        assert_eq!(p.texts_at(1.0), ["top", "middle", "a"]);
        p.tidy_layers();
        assert_eq!((p.layer_count(), p.get(top).unwrap().layer), (3, 2));
        // Blocked by "middle" at the same time.
        assert!(!p.change_layer(top, false));
        assert!(p.change_layer(top, true));
        assert_eq!(p.get(top).unwrap().layer, 2);
        p.delete(top, true);
        assert_eq!((p.layer_count(), p.layers), (2, 2));
        // Nothing at the bottom keeps the others on top.
        p.delete(1, true);
        p.delete(2, true);
        assert_eq!((p.layer_count(), times(&p)), (2, (vec![("middle", 0.0)], 30.0)));
    }

    #[test]
    fn older_files_load_unchanged() {
        let json = r#"{"length":30.0,"next_id":4,"clips":[{"id":1,"layer":0,"start":2.5,"duration":5.0,"text":"a"},
            {"id":2,"layer":3,"start":3.0,"duration":5.0,"text":"b"}],"layers":6}"#;
        let p: Project = serde_json::from_str(json).unwrap();
        assert_eq!((p.layers, p.layer_count(), p.clips.len()), (6, 4, 2));
        let again: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(again, p);
        let old: Project = serde_json::from_str(r#"{"length":5.0,"next_id":1,"clips":[]}"#).unwrap();
        assert_eq!(old.layers, 2);
    }

    #[test]
    fn messages_follow_each_other() {
        // "a" from 0 to 5, a pause, "b" from 10 to 15, and a pause until 30.
        let mut p = proj();
        assert!(!p.is_plain());
        assert_eq!((p.pause_before(2), p.end_pause()), (5.0, 15.0));
        p.set_duration(1, 7.0);
        assert_eq!(times(&p), (vec![("a", 0.0), ("b", 12.0)], 32.0));
        p.set_pause_before(2, 1.5);
        assert_eq!(times(&p), (vec![("a", 0.0), ("b", 8.5)], 28.5));
        // A pause moves along with the message after it.
        p.move_by_one(2, false);
        assert_eq!(times(&p), (vec![("b", 1.5), ("a", 6.5)], 28.5));
        p.move_by_one(2, false);
        p.move_before(2, None);
        assert_eq!(times(&p), (vec![("a", 0.0), ("b", 8.5)], 28.5));
        p.move_before(2, Some(1));
        p.append(4.0, "c".into());
        assert_eq!(times(&p), (vec![("b", 1.5), ("a", 6.5), ("c", 13.5)], 17.5));
        let copy = p.duplicate(1).unwrap();
        assert_eq!(times(&p), (vec![("b", 1.5), ("a", 6.5), ("a", 13.5), ("c", 20.5)], 24.5));
        p.delete(copy, false);
        p.delete(2, false);
        assert_eq!(times(&p), (vec![("a", 0.0), ("c", 7.0)], 11.0));
        assert!(p.is_plain());
        p.delete(1, true);
        assert_eq!(times(&p), (vec![("c", 7.0)], 11.0));
        p.delete(3, false);
        assert_eq!(times(&p), (vec![], MIN_LENGTH));
        assert!(p.is_plain());
        p.append(0.0, "d".into());
        p.set_duration(5, 0.0);
        assert_eq!((p.clips[0].duration, p.length), (MIN_CLIP, MIN_LENGTH));
    }

    #[test]
    fn messages_go_on_top_and_back() {
        let mut p = Project { length: 10.0, clips: vec![], next_id: 1, layers: LAYERS };
        let (a, b) = (p.append(5.0, "a".into()), p.append(5.0, "b".into()));
        p.put_on_top(b, 2.0);
        assert_eq!((times(&p), p.on_top().len()), ((vec![("a", 0.0), ("b", 2.0)], 7.0), 1));
        // Changing what's below doesn't move it, nor cut the time it needs.
        p.set_duration(a, 3.0);
        assert_eq!(times(&p), (vec![("a", 0.0), ("b", 2.0)], 7.0));
        let copy = p.duplicate(b).unwrap();
        assert_eq!((p.get(copy).unwrap().start, p.get(copy).unwrap().layer, p.length), (7.0, 1, 12.0));
        // Not into the copy.
        p.set_duration(b, 60.0);
        assert_eq!(p.get(b).unwrap().duration, 5.0);
        p.put_on_top(copy, 4.0);
        assert_eq!(p.get(copy).unwrap().layer, 2);
        p.put_in_order(b);
        assert_eq!((p.get(b).unwrap().layer, p.get(b).unwrap().start, p.get(copy).unwrap().layer), (0, 3.0, 1));
        p.nudge(copy, -100.0);
        assert_eq!(p.get(copy).unwrap().start, 0.0);
        p.line_up();
        assert!(p.is_plain());
        assert_eq!(p.clips.len(), 3);
    }

    #[test]
    fn shows_the_highest_message_with_something_to_say() {
        let mut p = proj();
        let top = p.add_clip(1, 0.0, 3.0, "[[{{Heartbeat}}]]".into());
        assert_eq!(p.shown_at(1.0).map(|c| c.id), Some(1));
        p.get_mut(top).unwrap().text = "top".into();
        assert_eq!(p.shown_at(1.0).map(|c| c.id), Some(top));
        assert!(p.shown_at(7.0).is_none());
    }

    #[test]
    fn clips_without_a_layer_load_at_the_bottom() {
        let clip: Clip = serde_json::from_str(r#"{"id":1,"start":0.0,"duration":5.0,"text":"a"}"#).unwrap();
        assert_eq!(clip.layer, 0);
    }

    #[test]
    fn playback_loops_and_pauses() {
        let mut p = Playback::default();
        p.seek(35.0);
        assert_eq!(p.position(30.0), 5.0);
        p.set_playing(true, 30.0);
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(p.position(30.0) > 5.0);
        p.set_playing(false, 30.0);
        assert_eq!(p.position(30.0), p.position(30.0));
    }

    #[test]
    fn guesses_what_an_older_file_uses() {
        let guess = |json: &str| {
            let mut file: SaveFile = serde_json::from_str(json).unwrap();
            file.settings.guess_uses(&file.project);
            file.settings.uses.unwrap()
        };
        assert_eq!(guess("{}"), [Source::Time]);
        let clips = r#"{"length":5.0,"next_id":2,"clips":[{"id":1,"start":0.0,"duration":5.0,"text":"{{Heartbeat}} {{GPU}}"}]}"#;
        let with = |settings: &str| guess(&format!(r#"{{"project":{clips},"settings":{settings}}}"#));
        assert_eq!(with(r#"{"weather_location":"Berlin"}"#), [Source::Time, Source::Weather, Source::Heart, Source::Computer]);
        // Bluetooth stays off for someone who turned it off.
        assert_eq!(with(r#"{"heart_rate":false}"#), [Source::Time, Source::Computer]);
        // A choice is never overruled.
        assert!(with(r#"{"uses":[],"uses_checked":true}"#).is_empty());
        // It used to only hide things, so what messages have stays on.
        assert_eq!(with(r#"{"uses":["Time"]}"#), [Source::Time, Source::Computer]);
    }

    #[test]
    fn custom_extensions_are_kept_apart() {
        let mut s = Settings::default();
        for source in [Source::Music, Source::Custom("x")] {
            s.set_uses(source, true);
            s.set_uses(source, true);
            assert!(s.uses(source));
        }
        assert_eq!((s.uses.as_deref(), s.extensions.len()), (Some(&[Source::Music][..]), 1));
        let loaded: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert!(loaded.uses(Source::Custom("x")));
        s.set_uses(Source::Custom("x"), false);
        assert!(!s.uses(Source::Custom("x")));
    }

    #[test]
    fn save_file_round_trip_and_defaults() {
        let saved = serde_json::to_string(&SaveFile { project: proj(), settings: Settings::default() }).unwrap();
        let loaded: SaveFile = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded.project.clips.len(), 2);
        // Settings missing from an older file get their defaults.
        let old: SaveFile = serde_json::from_str(r#"{"settings":{"port":9001,"enabled":false,"tour_done":true}}"#).unwrap();
        assert_eq!(old.settings.target(), "127.0.0.1:9001");
        assert_eq!(old.settings.min_interval, 1.5);
    }
}
