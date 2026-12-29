//! Live info sources as the app shows them: how each is doing, what it needs to be set up, and its values.

use crate::extensions::{self, Extension};
use crate::headset::ChargingText;
use crate::model::{MAX_CHARS, Settings};
use crate::music::{Player, Symbols};
use crate::template::{self, Source, VarInfo};
use crate::theme;
use crate::widgets::{self, Button, Field, button, form_row, link, note, small_muted};
use crate::{api, headset, heart, music, slimevr, weather, ytmdesktop};
use eframe::egui::{Align2, FontId, Pos2, Sense, Stroke, Ui, Vec2, WidgetInfo, Role};

const SPOTIFY_GUIDE: &str = "https://github.com/zHappySnake/vrcosctextthingymabob#show-your-spotify-song";

/// Longest text for one symbol. Some emoji are ten characters.
const SYMBOL_MAX: usize = 12;

/// Shown only after "Show all", so the usual ones are easy to find.
const RARE: [&str; 28] = [
    "Condition", "FeelsLike", "TempHigh", "TempLow", "Humidity", "Wind", "Sunrise", "Sunset", "WeatherPlace", "Album",
    "SongElapsed", "SongLength", "SongRemaining", "SongProgress", "SongStatus", "CPUName", "RAMUsed", "RAMFree", "RAMTotal",
    "SwapUsed", "SwapTotal", "SwapPercent", "GPUName", "VRAMUsed", "VRAMFree", "VRAMTotal", "VRAMPercent", "TrackersTotal",
];

pub fn rare(v: &VarInfo) -> bool {
    RARE.contains(&v.name)
}

/// Every source: built in, then extensions.
pub fn sources() -> Vec<Source> {
    let custom = extensions::loaded().into_iter().map(|e| Source::Custom(e.id));
    Source::ALL.into_iter().chain(custom).collect()
}

fn extension(source: Source) -> Option<std::sync::Arc<Extension>> {
    if let Source::Custom(id) = source { extensions::get(id) } else { None }
}

/// Why an extension can't be used at all.
pub fn broken(source: Source) -> Option<String> {
    extension(source)?.problem.clone()
}

pub fn has_settings(source: Source) -> bool {
    match source {
        Source::Weather | Source::Music | Source::Headset => true,
        Source::Custom(_) => extension(source).is_some_and(|e| e.problem.is_none() && !e.manifest.settings.is_empty()),
        _ => false,
    }
}

/// How a source is doing, and whether that's a problem.
pub fn status(source: Source) -> (String, bool) {
    let fine = |s: &str| (s.to_owned(), false);
    match source {
        Source::Time | Source::Computer => fine("Ready"),
        Source::Custom(id) => match extensions::report(id) {
            Some(r) if !r.ready => fine("Starting…"),
            Some(r) => r.error.map_or(fine("Ready"), |e| (e, true)),
            None => fine("Ready"),
        },
        Source::Weather => match weather::get(None) {
            None => fine("No city set. Enter a city to show the weather."),
            Some(weather::Entry::Loading) => fine("Loading the weather…"),
            Some(weather::Entry::Ready(w)) => (format!("Weather for {}", w.place), false),
            Some(weather::Entry::Failed(e)) if e.contains("not found") => ("City not found. Check the spelling.".into(), true),
            Some(weather::Entry::Failed(e)) => (e, true),
        },
        Source::Music => match (music::song(), api::listening(), ytmdesktop::status()) {
            (Some(song), ..) => (playing(&song), false),
            (_, _, ytmdesktop::Status::Failed(e)) if music::player() != Player::Spotify => (e, true),
            (_, Some(Err(e)), _) if music::player() != Player::YtmDesktop => (port_taken(&e), true),
            _ => fine("No song playing"),
        },
        Source::Heart => match heart::status() {
            heart::Status::Off => fine("Off"),
            heart::Status::Searching => fine("No sensor connected. Apple Watch: start broadcasting in HeartCast."),
            heart::Status::Connecting(name) => (format!("Connecting to {name}…"), false),
            heart::Status::Connected(name) if heart::bpm().is_none() => (format!("Connected to {name}. No heart rate yet."), false),
            heart::Status::Connected(name) => (format!("Connected to {name}"), false),
            heart::Status::Failed(e) => (e, true),
        },
        Source::Trackers => match slimevr::trackers() {
            Some(t) => (format!("{} of {} trackers active", t.active, t.total), false),
            None => fine("SlimeVR Server not found on this computer"),
        },
        Source::Headset => match headset::headset() {
            Some(headset::Headset { runtime, battery: Some(_), .. }) => (format!("Connected to {runtime}"), false),
            Some(headset::Headset { runtime, .. }) => (format!("Connected to {runtime}. No battery level from the headset."), false),
            None if cfg!(target_os = "linux") => fine("Start SteamVR, WiVRn or Monado to connect the headset."),
            None => fine("Start SteamVR to connect the headset."),
        },
    }
}

fn port_taken(e: &str) -> String {
    format!("The Chrome extension can’t connect to Blurb: {e}")
}

fn playing(song: &api::Song) -> String {
    format!("{}: {}", if song.update.playing { "Playing" } else { "Paused" }, song.update.title)
}

/// Why a source has no value for something in a message. `None` while that's normal.
pub fn missing(source: Source, settings: &Settings, names: &[String]) -> Option<String> {
    Some(match source {
        Source::Music if music::song().is_none() => "No song playing".into(),
        Source::Weather => match weather::get(None) {
            None => "No city set".into(),
            Some(weather::Entry::Loading) => return None,
            Some(weather::Entry::Failed(e)) if e.contains("not found") => "City not found".into(),
            _ => format!("No weather for {}", settings.weather_location.trim()),
        },
        Source::Heart if matches!(heart::status(), heart::Status::Connected(_)) => "No heart rate yet".into(),
        Source::Heart => "No heart rate sensor connected".into(),
        Source::Trackers => "No SlimeVR trackers found".into(),
        // Their own text for it may be empty.
        Source::Headset if names.iter().all(|n| template::compared_value(n).is_some()) => return None,
        Source::Headset if names.iter().any(|n| n == "HMDBattery") => "No headset battery level".into(),
        Source::Headset => "No charging status from the headset".into(),
        Source::Computer => "Value not available on this computer".into(),
        _ => format!("{}: no value", source.label()),
    })
}

/// What there is to set up for a source, the same everywhere it's shown.
pub fn form(ui: &mut Ui, source: Source, settings: &mut Settings) {
    ui.push_id(source.label(), |ui| form_in(ui, source, settings));
}

fn form_in(ui: &mut Ui, source: Source, settings: &mut Settings) {
    let line = |ui: &mut Ui| {
        let (text, problem) = status(source);
        note(ui, &text, problem);
    };
    match source {
        Source::Weather => {
            let bad = status(source).1;
            form_row(ui, "City", |ui| ui.add(Field::new(&mut settings.weather_location).hint("City, or City, Country").bad(bad)));
            let units = [(weather::Units::Metric, "°C, km/h", ""), (weather::Units::Imperial, "°F, mph", "")];
            if let Some(new) = form_row(ui, "Units", |ui| widgets::segments(ui, settings.weather_units, &units)) {
                settings.weather_units = new;
            }
            ui.add_space(4.0);
            line(ui);
            small_muted(ui, "Source: Open-Meteo.com, every 10 minutes");
        }
        Source::Music => music_form(ui, settings),
        Source::Headset => {
            ui.label("Text for “Headset is charging”");
            let ChargingText { charging, not_charging } = &mut settings.headset_charging;
            for (label, text) in [("Charging", charging), ("Not charging", not_charging)] {
                form_row(ui, label, |ui| ui.add(Field::new(text).hint("No text").limit(MAX_CHARS)));
            }
            small_muted(ui, "Conditions always use Yes and No.");
            ui.add_space(4.0);
            line(ui);
        }
        Source::Custom(id) => {
            fields(ui, id, settings);
            line(ui);
        }
        Source::Time => widgets::muted(ui, "Select the time in a message to set a time zone."),
        Source::Computer => widgets::muted(ui, "Values are plain numbers. Type % or GB after a value."),
        _ => line(ui),
    }
}

/// The text fields an extension asks for.
fn fields(ui: &mut Ui, id: &str, settings: &mut Settings) {
    let Some(ext) = extensions::get(id) else { return };
    for field in &ext.manifest.settings {
        let set = settings.extension_settings.get(id).and_then(|v| v.get(&field.key));
        let mut value = set.unwrap_or(&field.default).clone();
        let label = if field.label.is_empty() { &field.key } else { &field.label };
        let edit = Field::new(&mut value).hint(&field.hint).secret(field.secret);
        if form_row(ui, label, |ui| ui.add(edit)).changed() {
            settings.extension_settings.entry(id.to_owned()).or_default().insert(field.key.clone(), value);
        }
    }
}

fn music_form(ui: &mut Ui, settings: &mut Settings) {
    let choice = &mut settings.music_player;
    widgets::muted(ui, "Player");
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let players =
            [(Player::Any, "Any player"), (Player::Spotify, "Spotify in Chrome"), (Player::YtmDesktop, "YTMDesktop, for YouTube Music")];
        for (player, label) in players {
            if widgets::radio(ui, *choice == player, label) {
                *choice = player;
            }
        }
    });
    let choice = *choice;
    if choice != Player::YtmDesktop {
        ui.add_space(8.0);
        widgets::heading(ui, "Spotify");
        match (api::song(), api::listening()) {
            (Some(song), _) => note(ui, &playing(&song), false),
            (None, Some(Err(e))) => note(ui, &port_taken(&e), true),
            (None, _) => widgets::paragraph(
                ui,
                "No song playing. Add the Blurb extension to Chrome, then play a song on open.spotify.com. The Spotify desktop app \
                 isn’t supported.",
            ),
        }
        widgets::web_link(ui, "Chrome extension guide", SPOTIFY_GUIDE);
    }
    if choice != Player::Spotify {
        ui.add_space(8.0);
        widgets::heading(ui, "YTMDesktop");
        ytmdesktop_connection(ui);
    }
    widgets::fold(ui, "symbols", "Symbols and song bar", false, |ui| symbols(ui, &mut settings.music_symbols));
}

fn ytmdesktop_connection(ui: &mut Ui) {
    use ytmdesktop::Status;
    let status = ytmdesktop::status();
    let (text, problem) = match &status {
        Status::Off => (
            "In the YTMDesktop settings, under Integrations, turn on Companion server and Enable companion authorization.".into(),
            false,
        ),
        Status::Waiting => ("YTMDesktop isn’t running, or the companion server is off.".into(), false),
        Status::Asking(None) => ("Connecting to YTMDesktop…".into(), false),
        Status::Asking(Some(code)) => (format!("Allow access in YTMDesktop. Code: {code}"), false),
        Status::Connected => (ytmdesktop::song().map_or("Connected to YTMDesktop".into(), |s| playing(&s)), false),
        Status::Failed(e) => (e.clone(), true),
    };
    note(ui, &text, problem);
    ui.horizontal_wrapped(|ui| match status {
        Status::Off | Status::Failed(_) => {
            if button(ui, "Connect YTMDesktop") {
                ytmdesktop::connect();
            }
            if matches!(status, Status::Failed(_)) && button(ui, "Remove connection") {
                ytmdesktop::disconnect();
            }
        }
        Status::Asking(_) => {
            if button(ui, "Cancel") {
                ytmdesktop::disconnect();
            }
        }
        Status::Waiting | Status::Connected => {
            if button(ui, "Disconnect YTMDesktop") {
                ytmdesktop::disconnect();
            }
        }
    });
}

/// Played, position and left.
const BARS: [[&str; 3]; 6] =
    [["━", "●", "─"], ["▰", "", "▱"], ["█", "", "░"], ["🟩", "", "⬜"], ["❤️", "", "🤍"], ["➖", "🎵", "➖"]];

fn symbols(ui: &mut Ui, symbols: &mut Symbols) {
    sample(ui, format!("{} {}", symbols.playing, symbols.bar(2, 5, 10)).trim());
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for [played, position, left] in BARS {
            let now = [&symbols.played, &symbols.position, &symbols.left] == [played, position, left];
            let style = Symbols { played: played.into(), position: position.into(), left: left.into(), ..symbols.clone() };
            if ui.add(Button::new(&style.bar(2, 5, 5)).open(now)).clicked() {
                *symbols = style;
            }
        }
    });
    ui.add_space(4.0);
    let usual = Symbols::default();
    for (label, symbol) in [
        ("Playing", &mut symbols.playing),
        ("Paused", &mut symbols.paused),
        ("Bar, played", &mut symbols.played),
        ("Bar, position", &mut symbols.position),
        ("Bar, left", &mut symbols.left),
    ] {
        form_row(ui, label, |ui| ui.add(Field::new(symbol).hint("No symbol").limit(SYMBOL_MAX)));
    }
    if *symbols != usual && link(ui, "Reset symbols").clicked() {
        *symbols = usual;
    }
}

/// Text as it's going to show in a message.
pub fn sample(ui: &mut Ui, text: &str) {
    let p = theme::palette(ui.ctx());
    let frame = eframe::egui::Frame::new().fill(p.well).corner_radius(theme::RADIUS).inner_margin(eframe::egui::Margin::symmetric(10, 6));
    frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        widgets::paragraph(ui, eframe::egui::RichText::new(text).font(theme::message(15.0)));
    });
}

/// Every value of a source right now, or only their names while it's off.
pub fn values(ui: &mut Ui, source: Source, on: bool) {
    let p = theme::palette(ui.ctx());
    let vars = template::of_source(source);
    let last = vars.len().saturating_sub(1);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, v) in vars.into_iter().enumerate() {
            let value = if on { template::value(v.name).unwrap_or_else(|| "No value".into()) } else { String::new() };
            let width = ui.available_width();
            let name = ui.painter().layout_no_wrap(v.label.to_owned(), FontId::proportional(15.0), p.ink);
            let room = (width - 24.0 - name.size().x).max(60.0);
            let text = widgets::lines(ui, &value, theme::message(15.0), p.muted, room, 3);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, name.size().y.max(text.size().y) + 12.0), Sense::hover());
            resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{}: {value}", v.label)));
            if !v.description.is_empty() {
                resp.on_hover_text(v.description);
            }
            ui.painter().galley(rect.min + Vec2::new(4.0, 6.0), name, p.ink);
            ui.painter().galley(Pos2::new(rect.max.x - 4.0 - text.size().x, rect.min.y + 6.0), text, p.muted);
            if i < last {
                ui.painter().hline(rect.x_range(), rect.max.y, Stroke::new(1.0, p.line));
            }
        }
    });
}

/// Version, author and what an extension can reach, shown before it's turned on.
pub fn about(ui: &mut Ui, source: Source) {
    let Some(ext) = extension(source) else { return };
    let m = &ext.manifest;
    let mut made = Vec::new();
    if !m.version.is_empty() {
        made.push(format!("Version {}", m.version));
    }
    if !m.author.is_empty() {
        made.push(format!("By {}", m.author));
    }
    if ext.problem.is_none() {
        made.push(if m.hosts.is_empty() { "No internet connection".into() } else { format!("Connects to {}", m.hosts.join(", ")) });
    }
    if !made.is_empty() {
        small_muted(ui, &made.join(". "));
    }
}

/// A line of a settings page: name and status, and a switch. Returns whether the name was clicked.
pub fn switch_row(ui: &mut Ui, source: Source, settings: &mut Settings, last: bool) -> bool {
    let p = theme::palette(ui.ctx());
    let problem = broken(source);
    let mut on = settings.uses(source) && problem.is_none();
    let (text, bad) = match &problem {
        Some(e) => (e.clone(), true),
        None if on => status(source),
        None => (source.about().to_owned(), false),
    };
    let width = ui.available_width();
    let left = width - 56.0;
    let color = if bad { p.problem } else { p.muted };
    let indent = if bad { 22.0 } else { 0.0 };
    let name = ui.painter().layout_no_wrap(source.label().to_owned(), theme::semibold(15.0), p.ink);
    let status = widgets::lines(ui, &text, FontId::proportional(13.0), color, left - 8.0 - indent, 3);
    let height = (name.size().y + status.size().y + 16.0).max(56.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let button = eframe::egui::Rect::from_min_size(rect.min, Vec2::new(left, height - 1.0));
    let resp = ui.interact(button, ui.scope_id().with(("open", source.label())), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}. {text}", source.label())));
    if resp.hovered() {
        ui.painter().rect_filled(button, theme::RADIUS, p.hover);
    }
    let top = rect.center().y - (name.size().y + status.size().y) / 2.0;
    ui.painter().galley(Pos2::new(rect.min.x + 4.0, top), name.clone(), p.ink);
    let below = Pos2::new(rect.min.x + 4.0 + indent, top + name.size().y);
    if bad {
        widgets::Icon::Warn.paint(ui.painter(), below + Vec2::new(-14.0, 9.0), color);
    }
    ui.painter().galley(below, status, color);
    if resp.has_focus() {
        widgets::focus_ring(ui, button.shrink(2.0), theme::RADIUS);
    }
    if !last {
        ui.painter().hline(rect.x_range(), rect.max.y, Stroke::new(1.0, p.line));
    }
    let place = Align2::RIGHT_CENTER.anchor_size(rect.right_center() - Vec2::new(4.0, 0.0), Vec2::new(36.0, 32.0));
    let mut side = ui.new_child(eframe::egui::UiBuilder::new().id_salt(source.label()).max_rect(place));
    if side.add_enabled(problem.is_none(), widgets::Switch::bare(&mut on, source.label())).changed() {
        settings.set_uses(source, on);
    }
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rare_ones_exist() {
        assert!(RARE.iter().all(|name| template::built_in(name).is_some()));
    }
}
