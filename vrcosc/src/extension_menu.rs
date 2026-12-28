//! The Extensions dialog: turning live info on and off, both what's built in and custom extensions, and setting it up.

use crate::dialog::{self, Dialog, Page};
use crate::extensions::{self, Extension};
use crate::model::Settings;
use crate::palette;
use crate::template::{self, Source};
use crate::theme;
use eframe::egui::{self, Align, FontId, Id, Layout, OpenUrl, RichText, ScrollArea, TextEdit, text::{LayoutJob, TextFormat}};

const GUIDE: &str = "https://github.com/zHappySnake/vrcosctextthingymabob/blob/master/docs/extensions.md";

pub struct Menu {
    pub selected: Source,
    /// Why the last button didn't work.
    error: Option<String>,
}

impl Default for Menu {
    fn default() -> Self {
        Self { selected: Source::Time, error: None }
    }
}

impl Menu {
    /// Returns the dialog to go to, if another one was asked for.
    pub fn show(&mut self, ui: &mut egui::Ui, settings: &mut Settings) -> Option<Dialog> {
        let custom = extensions::loaded();
        // It may have been removed.
        if let Source::Custom(id) = self.selected
            && !custom.iter().any(|e| e.id == id)
        {
            self.selected = Source::Time;
        }
        let mut selected = self.selected;
        let bottom = if self.error.is_some() { 66.0 } else { 42.0 };
        let shared = std::cell::RefCell::new(settings);
        let (_, set_up) = dialog::columns(
            ui,
            bottom,
            |s: &Source| Id::unique(("extension", s.label())),
            |ui| {
                let settings = &mut **shared.borrow_mut();
                dialog::heading(ui, "Built in");
                for source in Source::ALL {
                    row(ui, source, true, &mut selected, settings);
                }
                ui.add_space(10.0);
                dialog::heading(ui, "Custom");
                if custom.is_empty() {
                    ui.label(RichText::new("None yet. Make one, or put one you downloaded into the folder.").small().color(theme::MUTED));
                }
                for ext in &custom {
                    row(ui, Source::Custom(ext.id), ext.problem.is_none(), &mut selected, settings);
                }
                selected
            },
            |ui, &source| {
                let settings = &mut **shared.borrow_mut();
                ui.push_id(source.label(), |ui| details(ui, source, settings)).inner
            },
        );
        self.selected = selected;

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Make one").on_hover_text("Adds a small custom one to change, and shows its files").clicked() {
                let made = extensions::create().and_then(|dir| {
                    extensions::reload();
                    if let Some(id) = dir.file_name().and_then(|n| n.to_str()) {
                        self.selected = Source::Custom(extensions::intern(id));
                    }
                    extensions::open_folder(&dir)
                });
                self.error = made.err().map(|e| format!("Can't make an extension: {e}"));
            }
            if ui.button("Open folder").on_hover_text("Where custom extensions go").clicked() {
                let opened = extensions::folder().map_or(Ok(()), |f| extensions::open_folder(&f));
                self.error = opened.err().map(|e| format!("Can't open the folder: {e}"));
            }
            if ui.button("Reload").on_hover_text("After adding or changing a custom one").clicked() {
                extensions::reload();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.link("How to make extensions").clicked() {
                    ui.ctx().open_url(OpenUrl::new_tab(GUIDE));
                }
            });
        });
        if let Some(e) = &self.error {
            ui.label(RichText::new(e).small().color(theme::WARN));
        }
        set_up.then_some(Dialog::Settings(Page::Extension(selected)))
    }
}

/// The switch, and the name to see more about it.
fn row(ui: &mut egui::Ui, source: Source, works: bool, selected: &mut Source, settings: &mut Settings) {
    let line = egui::Vec2::new(ui.available_width(), 30.0);
    ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.set_min_height(line.y);
        let mut on = settings.uses(source) && works;
        let switch = ui.add_enabled(works, theme::Switch::bare(&mut on, source.label()));
        if switch.changed() {
            settings.set_uses(source, on);
            *selected = source;
        }
        let color = if works { theme::source(source) } else { theme::WARN };
        if dialog::choice(ui, *selected == source, source.label(), color) {
            *selected = source;
        }
    });
}

/// Returns whether its settings were asked for.
fn details(ui: &mut egui::Ui, source: Source, settings: &mut Settings) -> bool {
    let ext = if let Source::Custom(id) = source { extensions::get(id) } else { None };
    ui.label(RichText::new(source.label()).font(theme::medium(17.0)).color(theme::source(source)));
    if !source.about().is_empty() {
        theme::paragraph(ui, RichText::new(source.about()));
    }
    if let Some(ext) = &ext {
        about(ui, ext);
        if let Some(problem) = &ext.problem {
            theme::paragraph(ui, RichText::new(problem).color(theme::WARN));
            return false;
        }
    }
    ui.add_space(6.0);
    let on = settings.uses(source);
    let mut set_up = false;
    if on {
        set_up = palette::state(ui, source);
    } else {
        theme::paragraph(ui, RichText::new("It's off, so it does nothing and stays empty in your messages.").color(theme::MUTED));
        let button = egui::Button::new(RichText::new("Turn on").color(theme::WELL)).fill(theme::TEXT);
        if ui.add(button).clicked() {
            settings.set_uses(source, true);
        }
    }
    ui.add_space(8.0);
    dialog::heading(ui, if on { "Shows right now" } else { "Can show" });
    let builtin = template::VARIABLES.iter().filter(|v| v.source == source);
    let custom = ext.iter().flat_map(|e| e.variables.iter().copied());
    palette::rows(ui, builtin.chain(custom), false);

    let Some(report) = ext.filter(|_| on).and_then(|e| extensions::report(e.id)).filter(|r| !r.log.is_empty()) else {
        return set_up;
    };
    ui.add_space(8.0);
    dialog::heading(ui, "Log");
    egui::Frame::new().fill(theme::WELL).corner_radius(theme::RADIUS).inner_margin(8.0).show(ui, |ui| {
        ScrollArea::vertical().id_salt("log").max_height(130.0).auto_shrink([false, true]).stick_to_bottom(true).show(ui, |ui| {
            for line in &report.log {
                theme::paragraph(ui, RichText::new(line).small());
            }
        });
    });
    set_up
}

fn about(ui: &mut egui::Ui, ext: &Extension) {
    let m = &ext.manifest;
    let version = Some(&m.version).filter(|v| !v.is_empty()).map(|v| format!("Version {v}"));
    let author = Some(&m.author).filter(|a| !a.is_empty()).map(|a| format!("by {a}"));
    let made: Vec<_> = version.into_iter().chain(author).collect();
    if !made.is_empty() {
        theme::paragraph(ui, RichText::new(made.join(" ")).small().color(theme::MUTED));
    }
    if ext.problem.is_none() {
        // Shown before it's turned on, as that's all it can reach outside of the app.
        let reach = if m.hosts.is_empty() { "Doesn't use the internet".into() } else { format!("Connects to {}", m.hosts.join(", ")) };
        theme::paragraph(ui, RichText::new(reach).small().color(theme::MUTED));
    }
}

/// A switch for each built-in source, for the tour.
pub fn built_in(ui: &mut egui::Ui, settings: &mut Settings) {
    for source in Source::ALL {
        let mut on = settings.uses(source);
        let mut label = LayoutJob::default();
        label.append(source.label(), 0.0, TextFormat::simple(FontId::proportional(14.0), theme::source(source)));
        label.append(&format!("\n{}", source.about()), 0.0, TextFormat::simple(FontId::proportional(12.0), theme::MUTED));
        if ui.add(theme::Switch::new(&mut on, label)).changed() {
            settings.set_uses(source, on);
        }
    }
}

/// The text fields a custom extension asks for.
pub fn fields(ui: &mut egui::Ui, id: &str, settings: &mut Settings) {
    let Some(ext) = extensions::get(id) else { return };
    egui::Grid::new(("fields", id)).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        for field in &ext.manifest.settings {
            let set = settings.extension_settings.get(id).and_then(|v| v.get(&field.key));
            let mut value = set.unwrap_or(&field.default).clone();
            ui.label(if field.label.is_empty() { &field.key } else { &field.label });
            let edit = TextEdit::singleline(&mut value).hint_text(&field.hint).password(field.secret);
            if ui.add(edit.desired_width(300.0)).changed() {
                settings.extension_settings.entry(id.to_owned()).or_default().insert(field.key.clone(), value);
            }
            ui.end_row();
        }
    });
}
