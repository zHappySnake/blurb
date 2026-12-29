// Don't open a console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod condition;
mod dialog;
mod editor;
mod emoji;
mod engine;
mod extension_menu;
mod extensions;
mod headset;
mod heart;
mod install;
mod messages;
mod model;
mod music;
mod name;
mod osc;
mod palette;
mod piece_editor;
mod pieces;
mod script;
mod slimevr;
mod stage;
mod sysstats;
mod template;
mod theme;
mod timeline;
mod tour;
mod update;
mod weather;
mod whats_new;
mod ytmdesktop;

use eframe::egui;
use std::sync::{Arc, Mutex};

fn main() -> eframe::Result {
    #[cfg(windows)]
    if std::env::args().any(|a| a == "--uninstall") {
        if let Err(e) = name::uninstall(std::env::args().any(|a| a == "/S")) {
            eprintln!("can't start the uninstaller: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    name::update_install();
    extensions::reload();
    let saved = app::load();
    extensions::configure(&saved.settings);
    weather::configure(&saved.settings.weather_location, saved.settings.weather_units);
    music::configure(saved.settings.music_player, &saved.settings.music_symbols);
    headset::configure(&saved.settings.headset_charging);
    heart::set_enabled(saved.settings.uses(template::Source::Heart));
    update::set_automatic(saved.settings.check_updates);
    let shared = Arc::new(Mutex::new(model::Shared {
        project: saved.project,
        settings: saved.settings,
        ..Default::default()
    }));
    sysstats::start();
    api::spawn();
    heart::spawn();
    slimevr::spawn();
    headset::spawn();
    ytmdesktop::spawn();
    update::spawn();
    engine::spawn(shared.clone());

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(name::NAME)
            .with_app_id(name::app_id())
            .with_inner_size([900.0, 600.0])
            .with_min_inner_size([640.0, 500.0]),
        ..Default::default()
    };
    let result = eframe::run_native(name::NAME, options, Box::new(|cc| {
        theme::install(&cc.egui_ctx);
        Ok(Box::new(app::App::new(shared)))
    }));
    update::restart_if_installed();
    result
}
