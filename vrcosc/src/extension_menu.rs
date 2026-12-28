//! The Extensions menu: turning live info on and off, both what's built in and custom extensions.

use crate::extensions::{self, Extension};
use crate::model::Settings;
use crate::template::Source;
use crate::theme;
use eframe::egui::{self, FontId, OpenUrl, RichText, ScrollArea, TextEdit, text::{LayoutJob, TextFormat}};

const GUIDE: &str = "https://github.com/zHappySnake/vrcosctextthingymabob/blob/master/docs/extensions.md";

#[derive(Default)]
pub struct Menu {
    /// Why the last button didn't work.
    error: Option<String>,
}

impl Menu {
    pub fn show(&mut self, ui: &mut egui::Ui, settings: &mut Settings) {
        theme::paragraph(ui, RichText::new("What's off does nothing, and stays empty in your messages.").color(theme::MUTED));
        ui.add_space(4.0);
        ui.label(RichText::new("Built in").font(theme::medium(14.0)));
        built_in(ui, settings);
        ui.separator();
        ui.label(RichText::new("Custom").font(theme::medium(14.0)));
        if extensions::loaded().is_empty() {
            let text = "Extensions add more live info. Put one you downloaded into the extensions folder, or make your own.";
            theme::paragraph(ui, RichText::new(text).color(theme::MUTED));
        }
        custom(ui, settings);
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open folder").clicked() {
                let opened = extensions::folder().map_or(Ok(()), |f| extensions::open_folder(&f));
                self.error = opened.err().map(|e| format!("Can't open the folder: {e}"));
            }
            if ui.button("Reload").on_hover_text("After adding or changing an extension").clicked() {
                extensions::reload();
            }
            if ui.button("Make one").on_hover_text("Adds a small one to change, and shows its files").clicked() {
                let made = extensions::create().and_then(|dir| {
                    extensions::reload();
                    extensions::open_folder(&dir)
                });
                self.error = made.err().map(|e| format!("Can't make an extension: {e}"));
            }
        });
        if ui.link("How to make extensions").clicked() {
            ui.ctx().open_url(OpenUrl::new_tab(GUIDE));
        }
        if let Some(e) = &self.error {
            theme::paragraph(ui, RichText::new(e).color(theme::WARN));
        }
    }
}

/// A checkbox for each built-in source.
pub fn built_in(ui: &mut egui::Ui, settings: &mut Settings) {
    for source in Source::ALL {
        toggle(ui, source, settings);
    }
}

/// The custom extensions with their settings and how they're doing.
pub fn custom(ui: &mut egui::Ui, settings: &mut Settings) {
    for ext in extensions::loaded() {
        ui.push_id(ext.id, |ui| match &ext.problem {
            Some(problem) => {
                ui.label(RichText::new(ext.id).color(theme::MUTED));
                theme::paragraph(ui, RichText::new(problem).small().color(theme::WARN));
            }
            None => one(ui, &ext, settings),
        });
    }
}

fn one(ui: &mut egui::Ui, ext: &Extension, settings: &mut Settings) {
    let source = Source::Custom(ext.id);
    toggle(ui, source, settings);
    ui.indent("details", |ui| {
        let m = &ext.manifest;
        let version = Some(&m.version).filter(|v| !v.is_empty()).map(|v| format!("Version {v}"));
        let author = Some(&m.author).filter(|a| !a.is_empty()).map(|a| format!("by {a}"));
        let mut about: Vec<_> = version.into_iter().chain(author).collect();
        // Shown before it's turned on, as that's all it can reach outside of the app.
        if !m.hosts.is_empty() {
            about.push(format!("connects to {}", m.hosts.join(", ")));
        }
        if !about.is_empty() {
            theme::paragraph(ui, RichText::new(about.join(" · ")).small().color(theme::MUTED));
        }
        if !settings.uses(source) {
            return;
        }
        fields(ui, ext.id, settings);
        let Some(report) = extensions::report(ext.id) else { return };
        if let Some(e) = report.error {
            theme::paragraph(ui, RichText::new(e).small().color(theme::WARN));
        }
        if !report.log.is_empty() {
            ui.collapsing("Log", |ui| {
                ScrollArea::vertical().max_height(120.0).stick_to_bottom(true).show(ui, |ui| {
                    for line in &report.log {
                        theme::paragraph(ui, RichText::new(line).small());
                    }
                });
            });
        }
    });
}

fn toggle(ui: &mut egui::Ui, source: Source, settings: &mut Settings) {
    let mut on = settings.uses(source);
    let mut label = LayoutJob::default();
    label.append(source.label(), 0.0, TextFormat::simple(FontId::proportional(14.0), theme::source(source)));
    if !source.about().is_empty() {
        label.append(&format!("\n{}", source.about()), 0.0, TextFormat::simple(FontId::proportional(12.0), theme::MUTED));
    }
    if ui.checkbox(&mut on, label).changed() {
        settings.set_uses(source, on);
    }
}

/// The text fields a custom extension asks for.
pub fn fields(ui: &mut egui::Ui, id: &str, settings: &mut Settings) {
    let Some(ext) = extensions::get(id) else { return };
    for field in &ext.manifest.settings {
        let set = settings.extension_settings.get(id).and_then(|v| v.get(&field.key));
        let mut value = set.unwrap_or(&field.default).clone();
        ui.horizontal(|ui| {
            ui.label(if field.label.is_empty() { &field.key } else { &field.label });
            let edit = TextEdit::singleline(&mut value).hint_text(&field.hint).password(field.secret);
            if ui.add(edit.desired_width(f32::INFINITY)).changed() {
                settings.extension_settings.entry(id.to_owned()).or_default().insert(field.key.clone(), value);
            }
        });
    }
}
