//! The large windows over the app, for what needs more room than a menu. One is open at a time.

use crate::template::Source;
use crate::theme;
use eframe::egui::{
    self, Align, Button, Color32, Context, Frame, Id, Layout, Margin, Modal, Rect, RichText, ScrollArea, Ui, UiBuilder, Vec2,
};

const SIZE: Vec2 = Vec2::new(780.0, 520.0);
/// Kept free around it in a small window.
const EDGE: f32 = 40.0;
const PADDING: i8 = 18;
const SIDE: f32 = 210.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dialog {
    Settings(Page),
    /// With this one selected, or the last one.
    Extensions(Option<Source>),
    LiveInfo,
    /// A piece of a message. What it's about is in the app's `piece`.
    Piece,
    /// What changed in this version, after an update.
    WhatsNew,
}

/// Width of a dialog for one small thing. It's as high as it needs to be.
const SMALL: f32 = 420.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Messages,
    VrChat,
    Updates,
    Help,
    /// The settings of an extension.
    Extension(Source),
}

impl Page {
    /// The app's own.
    pub const ALL: [Self; 4] = [Self::Messages, Self::VrChat, Self::Updates, Self::Help];

    pub fn label(self) -> &'static str {
        match self {
            Self::Messages => "Messages",
            Self::VrChat => "VRChat",
            Self::Updates => "Updates",
            Self::Help => "Help",
            Self::Extension(source) => source.label(),
        }
    }
}

/// Whether a dialog covers the window, so keys aren't meant for what's behind it.
pub fn is_open(ctx: &Context) -> bool {
    ctx.memory(|m| m.top_modal_layer().is_some())
}

/// Returns what `content` does, and whether the dialog should close: by its button, Escape or a click next to it.
pub fn show<R>(ctx: &Context, title: &str, content: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let padding = Vec2::splat(2.0 * f32::from(PADDING));
    let size = SIZE.min(ctx.content_rect().size() - Vec2::splat(EDGE)) - padding;
    let modal = Modal::new(Id::unique(("dialog", title)))
        .backdrop_color(Color32::from_black_alpha(165))
        .frame(Frame::popup(&ctx.global_style()).inner_margin(Margin::same(PADDING)));
    let response = modal.show(ctx, |ui| {
        ui.set_min_size(size);
        ui.set_max_size(size);
        let mut close = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).font(theme::medium(18.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| close = ui.button("Close").clicked());
        });
        ui.add_space(8.0);
        (content(ui), close)
    });
    let closed = response.should_close();
    let (result, button) = response.inner;
    (result, closed || button)
}

/// Like [`show`], but only as large as it has to be. `content` has its own button to close it, and returns whether to.
pub fn small<R>(ctx: &Context, title: &str, content: impl FnOnce(&mut Ui) -> (bool, R)) -> (R, bool) {
    let frame = Frame::popup(&ctx.global_style()).inner_margin(Margin::same(PADDING));
    let modal = Modal::new(Id::unique("small dialog")).backdrop_color(Color32::from_black_alpha(165)).frame(frame);
    let response = modal.show(ctx, |ui| {
        ui.set_width(SMALL);
        ui.label(RichText::new(title).font(theme::medium(18.0)));
        ui.add_space(4.0);
        content(ui)
    });
    let closed = response.should_close();
    let (close, result) = response.inner;
    (result, closed || close)
}

/// A list to choose from on the left and what was chosen on the right, down to `bottom` above the lower edge. `id`
/// is for what's on the right, so each has its own scroll position.
pub fn columns<S, R>(
    ui: &mut Ui,
    bottom: f32,
    id: impl FnOnce(&S) -> Id,
    left: impl FnOnce(&mut Ui) -> S,
    right: impl FnOnce(&mut Ui, &S) -> R,
) -> (S, R) {
    let mut all = ui.available_rect_before_wrap();
    all.max.y -= bottom;
    let (side, main) = all.split_left_right_at_x(all.min.x + SIDE);
    let main = Rect::from_min_max(main.min + Vec2::new(18.0, 0.0), main.max);
    let column = |ui: &mut Ui, rect: Rect| ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));

    ui.painter().vline(side.max.x + 8.0, all.y_range(), egui::Stroke::new(1.0, theme::LINE));
    let mut ui_left = column(ui, side);
    let scroll = ScrollArea::vertical().id_salt("side").auto_shrink([false, false]);
    let chosen = scroll.show(&mut ui_left, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        left(ui)
    });
    let chosen = chosen.inner;
    let mut ui_right = column(ui, main);
    let scroll = ScrollArea::vertical().id_salt(id(&chosen)).auto_shrink([false, false]);
    let result = scroll.show(&mut ui_right, |ui| right(ui, &chosen)).inner;
    ui.allocate_rect(all, egui::Sense::hover());
    (chosen, result)
}

/// A line in the list on the left, as wide as there's room.
pub fn choice(ui: &mut Ui, selected: bool, label: &str, color: Color32) -> bool {
    let fill = if selected { theme::RAISED_HOVER } else { Color32::TRANSPARENT };
    let button = Button::new(RichText::new(label).color(color)).fill(fill).frame_when_inactive(selected).truncate();
    let row = Layout::left_to_right(Align::Center).with_main_justify(true).with_main_align(Align::Min);
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), row, |ui| ui.add(button.min_size(Vec2::new(0.0, 30.0)))).inner.clicked()
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::medium(15.5)));
}
