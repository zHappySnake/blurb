//! The Add live info dialog and the Emoji menu: everything that can go into a message, with its value right now. Each source's
//! setup and connection state sits above its variables.

use crate::emoji::EmojiPicker;
use crate::headset::ChargingText;
use crate::model::{MAX_CHARS, Settings};
use crate::music::{Player, Symbols};
use crate::template::{self, Source, VarInfo};
use crate::{api, dialog, extension_menu, extensions, headset, heart, music, slimevr, theme, weather, ytmdesktop};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, RichText, Sense, TextEdit, Vec2, WidgetInfo,
    Role, text::LayoutJob,
};

const SPOTIFY_GUIDE: &str = "https://github.com/zHappySnake/vrcosctextthingymabob#show-your-spotify-song";

/// Longest text for one symbol. Some emoji are ten characters.
const SYMBOL_MAX: usize = 12;

const ROW_H: f32 = 27.0;

/// Shown only after "Show all", so the usual ones are easy to find.
const RARE: [&str; 28] = [
    "Condition", "FeelsLike", "TempHigh", "TempLow", "Humidity", "Wind", "Sunrise", "Sunset", "WeatherPlace", "Album",
    "SongElapsed", "SongLength", "SongRemaining", "SongProgress", "SongStatus", "CPUName", "RAMUsed", "RAMFree", "RAMTotal",
    "SwapUsed", "SwapTotal", "SwapPercent", "GPUName", "VRAMUsed", "VRAMFree", "VRAMTotal", "VRAMPercent", "TrackersTotal",
];

pub struct Palette {
    source: Source,
    show_all: bool,
    search: String,
    /// Give the search field keyboard focus on the next frame.
    focus: bool,
    emoji: EmojiPicker,
    emoji_search: String,
}

impl Default for Palette {
    fn default() -> Self {
        Self { source: Source::Time, show_all: false, search: String::new(), focus: false, emoji: EmojiPicker::default(), emoji_search: String::new() }
    }
}

pub enum Picked {
    /// To insert into the message.
    Text(String),
    /// They want to turn on something else.
    Extensions,
    /// They want to change the settings of this one.
    Settings(Source),
}

/// Connection state of a source: a line of text and its colour.
fn status(source: Source) -> Option<(String, Color32)> {
    let waiting = |s: &str| (s.to_owned(), theme::MUTED);
    Some(match source {
        Source::Custom(id) => match extensions::report(id)? {
            r if !r.ready => waiting("Starting…"),
            r => (r.error?, theme::WARN),
        },
        Source::Time | Source::Computer => return None,
        Source::Weather => match weather::get(None) {
            None => waiting("No city entered yet."),
            Some(weather::Entry::Loading) => waiting("Fetching the weather…"),
            Some(weather::Entry::Ready(w)) => (format!("Weather for {}", w.place), theme::OK),
            Some(weather::Entry::Failed(e)) => (e, theme::WARN),
        },
        Source::Music => match (music::song(), api::listening()) {
            (Some(song), _) => playing(&song),
            (None, Some(Err(e))) if music::player() != Player::YtmDesktop => (format!("Can't listen for the Spotify extension: {e}"), theme::WARN),
            (None, _) => waiting("Nothing playing. Choose and connect your player in its settings."),
        },
        Source::Heart => match heart::status() {
            heart::Status::Off => waiting("Off"),
            heart::Status::Searching => waiting("Looking for a sensor. With an Apple Watch, start broadcasting in HeartCast."),
            heart::Status::Connecting(name) => (format!("Connecting to {name}…"), theme::MUTED),
            heart::Status::Connected(name) => match heart::bpm() {
                Some(_) => (format!("Connected to {name}"), theme::OK),
                None => (format!("Connected to {name}, waiting for a reading…"), theme::MUTED),
            },
            heart::Status::Failed(e) => (e, theme::WARN),
        },
        Source::Trackers => match slimevr::trackers() {
            Some(t) => (format!("SlimeVR: {} of {} trackers active", t.active, t.total), theme::OK),
            None => waiting("Start SlimeVR Server on this computer. It connects by itself."),
        },
        Source::Headset => match headset::headset() {
            Some(headset::Headset { runtime, battery: Some(_), .. }) => (format!("Connected to {runtime}"), theme::OK),
            Some(headset::Headset { runtime, .. }) => {
                waiting(&format!("Connected to {runtime}, but this headset doesn't report its battery."))
            }
            None if cfg!(target_os = "linux") => waiting("Start SteamVR, WiVRn or Monado. It connects by itself."),
            None => waiting("Start SteamVR. It connects by itself."),
        },
    })
}

impl Palette {
    /// Call when the dialog opens.
    pub fn open(&mut self) {
        self.search.clear();
        self.focus = true;
    }

    /// Live info: the extensions that are on, and what the chosen one has.
    pub fn live(&mut self, ui: &mut egui::Ui, settings: &mut Settings) -> Option<Picked> {
        let field = TextEdit::singleline(&mut self.search).hint_text("Search, for example: song").desired_width(f32::INFINITY);
        let field = ui.add(field.margin(egui::Margin::symmetric(10, 6)));
        if std::mem::take(&mut self.focus) {
            field.request_focus();
        }
        ui.add_space(6.0);

        let query = self.search.trim().to_lowercase();
        let custom = extensions::loaded().into_iter().map(|e| Source::Custom(e.id));
        let used: Vec<_> = Source::ALL.into_iter().chain(custom).filter(|&s| settings.uses(s)).collect();
        if !used.contains(&self.source) {
            self.source = used.first().copied().unwrap_or(Source::Time);
        }
        let current = self.source;
        let show_all = &mut self.show_all;
        let (mut more, mut set_up) = (false, false);
        let (clicked, picked) = dialog::columns(
            ui,
            0.0,
            |s: &Option<Source>| Id::unique(("live", s.unwrap_or(current).label(), query.is_empty())),
            |ui| {
                let mut clicked = None;
                for &source in &used {
                    if dialog::choice(ui, query.is_empty() && source == current, source.label(), theme::source(source)) {
                        clicked = Some(source);
                    }
                }
                ui.add_space(6.0);
                more = dialog::choice(ui, false, "More extensions…", theme::MUTED);
                clicked
            },
            |ui, clicked| {
                if !query.is_empty() && clicked.is_none() {
                    let has = |text: &str| text.to_lowercase().contains(&query);
                    let found: Vec<_> =
                        template::variables().into_iter().filter(|v| has(v.name) || has(v.label) || has(v.description)).collect();
                    if found.is_empty() {
                        ui.label(RichText::new("Nothing with that name.").color(theme::MUTED));
                    }
                    return rows(ui, found.into_iter(), true);
                }
                if used.is_empty() {
                    ui.label(RichText::new("All extensions are off.").color(theme::MUTED));
                    return None;
                }
                let source = clicked.unwrap_or(current);
                set_up = state(ui, source);
                let variables = template::variables();
                let all = || variables.iter().copied().filter(|v| v.source == source);
                let rare = |v: &VarInfo| RARE.contains(&v.name);
                let picked = rows(ui, all().filter(|v| *show_all || !rare(v)), true);
                if all().any(rare) {
                    ui.add_space(6.0);
                    if ui.button(if *show_all { "Show fewer" } else { "Show all" }).clicked() {
                        *show_all = !*show_all;
                    }
                }
                picked
            },
        );
        if let Some(source) = clicked {
            self.source = source;
            self.search.clear();
        }
        if set_up {
            return Some(Picked::Settings(self.source));
        }
        if more {
            return Some(Picked::Extensions);
        }
        let picked = picked?;
        // Search finds everything built in, so picking something is also a way to start using it.
        settings.set_uses(picked.source, true);
        self.source = picked.source;
        Some(Picked::Text(format!("{{{{{}}}}}", picked.name)))
    }

    /// Returns the emoji that was clicked, if any.
    pub fn emoji(&mut self, ui: &mut egui::Ui) -> Option<String> {
        ui.add(TextEdit::singleline(&mut self.emoji_search).hint_text("Search emoji").desired_width(f32::INFINITY));
        ui.add_space(2.0);
        let query = self.emoji_search.trim().to_lowercase();
        let picked = if query.is_empty() { self.emoji.show(ui) } else { self.emoji.search(ui, &query) };
        picked.map(str::to_owned)
    }
}

/// Whether there's a page for it in Settings.
pub fn has_settings(source: Source) -> bool {
    match source {
        Source::Weather | Source::Music | Source::Headset => true,
        Source::Custom(id) => extensions::get(id).is_some_and(|e| e.problem.is_none() && !e.manifest.settings.is_empty()),
        _ => false,
    }
}

/// How a source is doing, and a button for its settings if it has any. Returns whether that was clicked.
pub fn state(ui: &mut egui::Ui, source: Source) -> bool {
    status_line(ui, source);
    let clicked = has_settings(source) && ui.button("Settings").clicked();
    ui.add_space(4.0);
    clicked
}

/// A source's page in Settings.
pub fn setup(ui: &mut egui::Ui, source: Source, settings: &mut Settings, palette: &mut Palette) {
    match source {
        Source::Weather => {
            ui.horizontal(|ui| {
                let field = TextEdit::singleline(&mut settings.weather_location).hint_text("City, or City, Country");
                ui.add(field.desired_width((ui.available_width() - 90.0).clamp(80.0, 300.0)))
                    .on_hover_text("Berlin, or Paris, US, or 52.52, 13.41. Data by Open-Meteo.com, refreshed every 10 minutes.");
                ui.selectable_value(&mut settings.weather_units, weather::Units::Metric, "°C").on_hover_text("°C and km/h");
                ui.selectable_value(&mut settings.weather_units, weather::Units::Imperial, "°F").on_hover_text("°F and mph");
            });
        }
        // Says how each player is doing by itself.
        Source::Music => return music_setup(ui, settings, palette),
        Source::Headset => charging_text(ui, &mut settings.headset_charging),
        Source::Custom(id) => extension_menu::fields(ui, id, settings),
        _ => {}
    }
    ui.add_space(4.0);
    status_line(ui, source);
}

/// What the headset charging info says.
fn charging_text(ui: &mut egui::Ui, text: &mut ChargingText) {
    dialog::heading(ui, "What \u{201c}Headset is charging\u{201d} says");
    egui::Grid::new("charging").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
        for (label, text) in [("Charging", &mut text.charging), ("Not charging", &mut text.not_charging)] {
            ui.label(label);
            ui.add(TextEdit::singleline(text).hint_text("Nothing").char_limit(MAX_CHARS).desired_width(220.0));
            ui.end_row();
        }
    });
    let note = "Leave one empty to show nothing then. Conditions still compare with Yes and No.";
    theme::paragraph(ui, RichText::new(note).small().color(theme::MUTED));
    let usual = ChargingText::default();
    if *text != usual && ui.button("Use Yes and No").clicked() {
        *text = usual;
    }
}

fn status_line(ui: &mut egui::Ui, source: Source) {
    let tip = match source {
        Source::Time => Some("For another time zone, add it to your message and click it there."),
        Source::Computer => Some("Only the number is added, so type % or GB after it yourself."),
        _ => None,
    };
    if let Some((text, color)) = status(source).or(tip.map(|t| (t.to_owned(), theme::MUTED))) {
        ui.add(egui::Label::new(RichText::new(text).small().color(color)).wrap());
    }
}

/// Which player the song comes from, connecting to it, and what the progress bar looks like.
fn music_setup(ui: &mut egui::Ui, settings: &mut Settings, palette: &mut Palette) {
    let choice = &mut settings.music_player;
    dialog::heading(ui, "Where your song comes from");
    ui.radio_value(choice, Player::Any, "Whichever is playing");
    ui.radio_value(choice, Player::Spotify, "Spotify in Chrome");
    ui.radio_value(choice, Player::YtmDesktop, "YTMDesktop, for YouTube Music");
    let choice = *choice;

    if choice != Player::YtmDesktop {
        ui.add_space(10.0);
        dialog::heading(ui, "Spotify");
        let (text, color) = match (api::song(), api::listening()) {
            (Some(song), _) => playing(&song),
            (None, Some(Err(e))) => (format!("Can't listen for the Chrome extension: {e}"), theme::WARN),
            (None, _) => (
                "Nothing playing. Add the vrcosc extension to Chrome, then play something on open.spotify.com. The Spotify desktop \
                 app doesn't work."
                    .into(),
                theme::MUTED,
            ),
        };
        theme::paragraph(ui, RichText::new(text).color(color));
        ui.hyperlink_to("How to add the Chrome extension", SPOTIFY_GUIDE);
    }
    if choice != Player::Spotify {
        ui.add_space(10.0);
        dialog::heading(ui, "YTMDesktop");
        ytmdesktop_connection(ui, ytmdesktop::status());
        if let Some(song) = ytmdesktop::song() {
            let (text, color) = playing(&song);
            theme::paragraph(ui, RichText::new(text).color(color));
        }
    }

    ui.add_space(10.0);
    dialog::heading(ui, "Symbols");
    symbols(ui, &mut settings.music_symbols, palette);
}

/// Played, position and left.
const BARS: [[&str; 3]; 6] =
    [["━", "●", "─"], ["▰", "", "▱"], ["█", "", "░"], ["🟩", "", "⬜"], ["❤️", "", "🤍"], ["➖", "🎵", "➖"]];

fn symbols(ui: &mut egui::Ui, symbols: &mut Symbols, palette: &mut Palette) {
    egui::Frame::new().fill(theme::BUBBLE).corner_radius(12.0).inner_margin(egui::Margin::symmetric(16, 9)).show(ui, |ui| {
        ui.label(RichText::new(format!("{} {}", symbols.playing, symbols.bar(2, 5, 10)).trim()).size(15.0));
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for [played, position, left] in BARS {
            let now = [&symbols.played, &symbols.position, &symbols.left] == [played, position, left];
            let style = Symbols { played: played.into(), position: position.into(), left: left.into(), ..symbols.clone() };
            if ui.selectable_label(now, style.bar(2, 5, 5)).clicked() {
                *symbols = style;
            }
        }
    });
    ui.add_space(4.0);
    let usual = Symbols::default();
    egui::Grid::new("symbols").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
        for (label, hint, symbol) in [
            ("Playing", "Nothing", &mut symbols.playing),
            ("Paused", "Nothing", &mut symbols.paused),
            ("Bar, played", usual.played.as_str(), &mut symbols.played),
            ("Bar, position", "Nothing", &mut symbols.position),
            ("Bar, left", usual.left.as_str(), &mut symbols.left),
        ] {
            ui.label(label);
            ui.horizontal(|ui| {
                ui.add(TextEdit::singleline(symbol).hint_text(hint).char_limit(SYMBOL_MAX).desired_width(110.0));
                let button = ui.push_id(label, |ui| ui.button("Emoji")).inner;
                let popup = theme::menu(egui::Popup::from_toggle_button_response(&button)).width(360.0);
                let picked = popup.show(|ui| {
                    ui.set_width(360.0);
                    ui.set_height(240.0);
                    let picked = palette.emoji(ui);
                    if picked.is_some() {
                        ui.close();
                    }
                    picked
                });
                if let Some(emoji) = picked.and_then(|r| r.inner) {
                    *symbol = emoji;
                }
            });
            ui.end_row();
        }
    });
    theme::paragraph(ui, RichText::new("Emoji are wider, and some count as several characters.").small().color(theme::MUTED));
    if *symbols != usual && ui.button("Use the usual symbols").clicked() {
        *symbols = usual;
    }
}

fn playing(song: &api::Song) -> (String, Color32) {
    let state = if song.update.playing { "Playing" } else { "Paused" };
    (format!("{state}: {}", song.update.title), theme::OK)
}

fn ytmdesktop_connection(ui: &mut egui::Ui, status: ytmdesktop::Status) {
    use ytmdesktop::Status;
    let (text, color) = match &status {
        Status::Off => (
            "In YTMDesktop's settings, under Integrations, turn on Companion server and Enable companion authorization.".into(),
            theme::MUTED,
        ),
        Status::Waiting => ("YTMDesktop: not running, or its companion server is off.".into(), theme::MUTED),
        Status::Asking(None) => ("Asking YTMDesktop…".into(), theme::MUTED),
        Status::Asking(Some(code)) => (format!("Allow access in YTMDesktop if it shows the code {code}."), theme::TEXT),
        Status::Connected => ("Connected to YTMDesktop".into(), theme::OK),
        Status::Failed(e) => (e.clone(), theme::WARN),
    };
    ui.horizontal(|ui| match status {
        Status::Off => {
            if ui.button("Connect YTMDesktop").clicked() {
                ytmdesktop::connect();
            }
        }
        Status::Failed(_) => {
            if ui.button("Connect YTMDesktop").clicked() {
                ytmdesktop::connect();
            }
            if ui.button("Forget").clicked() {
                ytmdesktop::disconnect();
            }
        }
        Status::Asking(_) => {
            if ui.button("Cancel").clicked() {
                ytmdesktop::disconnect();
            }
        }
        Status::Waiting | Status::Connected => {
            if ui.button("Disconnect YTMDesktop").clicked() {
                ytmdesktop::disconnect();
            }
        }
    });
    theme::paragraph(ui, RichText::new(text).color(color));
}

/// One line per variable: its name, and what it would show now. Returns the one that was clicked, if they are for picking.
pub fn rows(ui: &mut egui::Ui, vars: impl Iterator<Item = &'static VarInfo>, pick: bool) -> Option<&'static VarInfo> {
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    for v in vars {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), if pick { Sense::click() } else { Sense::hover() });
        if pick {
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), format!("Add {}", v.label)));
        }
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let painter = ui.painter_at(rect);
        if pick && (resp.hovered() || resp.has_focus()) {
            painter.rect_filled(rect, CornerRadius::same(theme::RADIUS), theme::RAISED);
        }
        let y = rect.center().y;
        let name =
            painter.text(Pos2::new(rect.min.x + 8.0, y), Align2::LEFT_CENTER, v.label, FontId::proportional(14.0), theme::source(v.source));
        let (value, color) = match template::value(v.name) {
            Some(value) => (value, theme::TEXT),
            None if !extensions::on(v.source) && !pick => (v.description.to_owned(), theme::MUTED),
            None if !extensions::on(v.source) => (format!("turns on {}", v.source.label()), theme::MUTED),
            None => ("nothing right now".to_owned(), theme::MUTED),
        };
        let room = Rect::from_min_max(Pos2::new(name.max.x + 16.0, rect.min.y), rect.max - Vec2::new(8.0, 0.0));
        let galley = one_line(ui, &value, color, room.width());
        painter.galley(Pos2::new(room.max.x - galley.size().x, y - galley.size().y / 2.0), galley, color);
        if resp.on_hover_text(v.description).clicked() {
            picked = Some(v);
        }
    }
    picked
}

fn one_line(ui: &egui::Ui, text: &str, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple(text.to_owned(), FontId::proportional(13.0), color, width.max(20.0));
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rare_ones_exist() {
        assert!(RARE.iter().all(|name| template::built_in(name).is_some()));
    }
}
