//! Writing one message: the text with its variables as blocks to click, suggestions while typing `{{`,
//! and how the result reads in VRChat.

use crate::blocks::{self, Block, Hide};
use crate::emoji::insert_at_cursor;
use crate::model::{MAX_CHARS, MAX_LINES, MIN_CLIP, Project, Settings};
use crate::palette::Palette;
use crate::template::{self, Source, Token, VarInfo};
use crate::extensions;
use crate::theme::{self, mix};
use eframe::egui::{
    self, Align, Area, Color32, DragValue, FontFamily, FontId, Frame, Id, Key, Layout, Margin, Modifiers, Order, Popup, Rect,
    RectAlign, Response, RichText, ScrollArea, Stroke, TextEdit,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat},
};

use std::ops::Range;
use std::sync::Arc;

const SUGGESTIONS: usize = 7;

#[derive(Default)]
pub struct Editor {
    /// The message with a selection and what it is, in characters. Kept when a button takes the focus, which clears the
    /// text box's own.
    selected: Option<(u64, Range<usize>)>,
    /// Give the text box keyboard focus on the next frame.
    pub focus: bool,
    highlighted: usize,
    /// Where the suggestion list was drawn last frame.
    popup: Option<Rect>,
}

pub enum Action {
    Delete,
    Duplicate,
    /// Choose when the selected text hides.
    HideSelected,
    LiveInfo,
    /// Change the block at this place in the text as it's edited, in characters.
    Block(usize),
    /// Show what this needs to work.
    SetUp(Source),
}

/// Everything you can do to a message besides writing it. Also the right-click menu on the timeline.
pub fn options(ui: &mut egui::Ui, project: &mut Project, id: u64, can_hide: bool) -> Option<Action> {
    let (lo, hi) = project.neighbour_bounds(id);
    let clip = project.get_mut(id)?;
    ui.horizontal(|ui| {
        ui.label(RichText::new("From").color(theme::MUTED));
        let latest = (hi - clip.duration).max(lo);
        ui.add(DragValue::new(&mut clip.start).range(lo..=latest).speed(0.05).max_decimals(2).suffix(" s"));
        ui.label(RichText::new("for").color(theme::MUTED));
        let longest = (hi - clip.start).max(MIN_CLIP);
        ui.add(DragValue::new(&mut clip.duration).range(MIN_CLIP..=longest).speed(0.05).max_decimals(2).suffix(" s"));
    });
    ui.separator();
    let mut action = None;
    if theme::menu_item(ui, can_hide, "Hide selected text\u{2026}", "") {
        action = Some(Action::HideSelected);
    }
    if theme::menu_item(ui, true, "Duplicate", "Ctrl+D") {
        action = Some(Action::Duplicate);
    }
    if theme::menu_item(ui, true, "Delete", "Del") {
        action = Some(Action::Delete);
    }
    action
}

/// Why a source has nothing to show.
fn missing(source: Source, settings: &Settings) -> String {
    if !settings.uses(source) {
        return format!("{} is turned off.", source.label());
    }
    let why = match source {
        Source::Music => "No song is playing.",
        Source::Weather if settings.weather_location.trim().is_empty() => "The weather needs your city.",
        Source::Weather => "There's no weather yet.",
        Source::Heart => "There's no heart rate yet.",
        Source::Trackers => "No SlimeVR trackers found.",
        Source::Headset => "There's no headset battery yet.",
        Source::Time | Source::Computer => "Your computer doesn't report all of this.",
        Source::Custom(id) => match extensions::report(id) {
            Some(r) if r.error.is_some() => return format!("{} has a problem.", source.label()),
            _ => return format!("{} has nothing to show right now.", source.label()),
        },
    };
    why.to_owned()
}

fn text_id(clip: u64) -> Id {
    Id::unique(("clip_text", clip))
}

/// The unfinished variable name before the cursor: where it starts (in characters) and what's typed so far.
fn unfinished(text: &str, cursor: usize) -> Option<(usize, String)> {
    let before: String = text.chars().take(cursor).collect();
    let open = before.rfind("{{")? + 2;
    let typed = &before[open..];
    typed.chars().all(char::is_alphanumeric).then(|| (before[..open].chars().count(), typed.to_owned()))
}

/// Variables matching what's typed, names starting with it first. Kinds that aren't used only show up when nothing else
/// matches.
fn suggestions(typed: &str, uses: impl Fn(Source) -> bool) -> Vec<&'static VarInfo> {
    let typed = typed.to_lowercase();
    let mut found: Vec<_> = template::variables().into_iter().filter(|v| v.name.to_lowercase().contains(&typed) || v.label.to_lowercase().contains(&typed)).collect();
    if found.iter().any(|v| uses(v.source)) {
        found.retain(|v| uses(v.source));
    }
    found.sort_by_key(|v| !v.name.to_lowercase().starts_with(&typed));
    found.truncate(SUGGESTIONS);
    found
}

/// Replace the unfinished name with the whole variable, reusing a `}}` that's already there.
fn complete(ctx: &egui::Context, id: Id, text: &mut String, start: usize, typed: &str, name: &str) {
    let byte = |text: &str, i: usize| text.char_indices().nth(i).map_or(text.len(), |(b, _)| b);
    let (from, to) = (byte(text, start), byte(text, start + typed.chars().count()));
    let close = if text[to..].starts_with("}}") { "" } else { "}}" };
    text.replace_range(from..to, &format!("{name}{close}"));
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    let after = CCursor::new(start + name.chars().count() + 2);
    state.cursor.set_char_range(Some(CCursorRange::one(after)));
    state.store(ctx, id);
}

/// Save an edited text, keeping the cursor where it is when something in it becomes a block.
fn save(ctx: &egui::Context, id: Id, display: &mut String, text: &mut String) {
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    let range = state.cursor.char_range();
    let (new, cursor) = blocks::tidy(display, range.map_or(0, |r| r.primary.index.0));
    *text = blocks::from_display(&new);
    if new != *display {
        if range.is_some() {
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(cursor))));
            state.store(ctx, id);
        }
        *display = new;
    }
}

/// Height of a line, with room for blocks.
const LINE: f32 = 28.0;

/// What's written on a block, and its colour.
fn label(ui: &egui::Ui, c: char, width: f32) -> Option<(Arc<egui::Galley>, Color32)> {
    let block = Block::of(c)?;
    let known = template::find(&block.name);
    let works = known.is_some() && template::exists(&block.expr());
    let on = known.is_none_or(|v| extensions::on(v.source));
    let color = match known {
        Some(_) if works && !on => theme::MUTED,
        Some(v) if works => theme::source(v.source),
        _ => theme::WARN,
    };
    let format = |color| TextFormat::simple(FontId::proportional(14.0), color);
    let mut job = LayoutJob::default();
    let Hide { before, after, .. } = block.hide.clone().unwrap_or_default();
    job.append(&before, 0.0, format(theme::TEXT));
    let name = known.map_or(block.name.as_str(), |v| v.label);
    job.append(name, 0.0, format(color));
    if let Some(arg) = &block.arg {
        let arg = arg.rsplit('/').next().unwrap_or(arg).replace('_', " ");
        job.append(&format!(" · {arg}"), 0.0, format(mix(color, theme::WELL, 0.25)));
    }
    if !works {
        job.append("?", 0.0, format(color));
    }
    job.append(&after, 0.0, format(theme::TEXT));
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.clamp(40.0, 340.0));
    Some((ui.painter().layout_job(job), color))
}

/// The text with room for each block, which [`draw_blocks`] fills in.
fn layout(ui: &egui::Ui, text: &str, width: f32) -> Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    let mut plain = TextFormat::simple(FontId::proportional(16.0), theme::TEXT);
    plain.line_height = Some(LINE);
    let mut from = 0;
    for (at, c) in text.char_indices().filter(|(_, c)| blocks::is_special(*c)) {
        job.append(&text[from..at], 0.0, plain.clone());
        from = at + c.len_utf8();
        let room = label(ui, c, width - 24.0).map_or(HANDLE, |(l, _)| l.size().x + 20.0);
        // These characters are as wide as their font size.
        let mut format = TextFormat::simple(FontId::new(room, FontFamily::Name("blocks".into())), Color32::TRANSPARENT);
        format.line_height = Some(LINE);
        job.append(&text[at..from], 0.0, format);
    }
    job.append(&text[from..], 0.0, plain);
    job.wrap.max_width = width;
    ui.painter().layout_job(job)
}

/// Width of the handles around a part that hides together.
const HANDLE: f32 = 12.0;

/// Draw the blocks into the space the text left for them. Returns the one under the pointer, counted in characters.
fn draw_blocks(ui: &egui::Ui, out: &egui::text_edit::TextEditOutput) -> Option<(usize, char)> {
    let painter = ui.painter().with_clip_rect(out.text_clip_rect);
    let pointer = out.response.hover_pos().filter(|p| out.text_clip_rect.contains(*p));
    let selected = out.cursor_range.map(|r| r.as_sorted_char_range());
    let mut hovered = None;
    let mut at = 0;
    for row in &out.galley.rows {
        for glyph in &row.glyphs {
            let i = at;
            at += 1;
            if !blocks::is_special(glyph.chr) {
                continue;
            }
            let left = out.galley_pos + row.pos.to_vec2() + egui::vec2(glyph.pos.x, 0.0);
            let rect = Rect::from_min_size(left, egui::vec2(glyph.advance_width, LINE)).shrink2(egui::vec2(1.5, 2.0));
            let over = pointer.is_some_and(|p| rect.contains(p));
            if over {
                hovered = Some((i, glyph.chr));
            }
            let picked = selected.as_ref().is_some_and(|r| r.contains(&egui::text::CharIndex(i)));
            let Some((text, color)) = label(ui, glyph.chr, out.text_clip_rect.width() - 24.0) else {
                // A handle: a bracket with rounded corners.
                let color = if over || picked { theme::TEXT } else { theme::MUTED };
                let side = if blocks::is_open(glyph.chr) { 1.0 } else { -1.0 };
                let (x, y) = (rect.center().x, rect.shrink(2.0).y_range());
                let tip = x + 4.0 * side;
                let back = x - 2.0 * side;
                let points = [(tip, y.min), (back, y.min + 2.0), (back, y.max - 2.0), (tip, y.max)];
                painter.line(points.map(|(x, y)| egui::pos2(x, y)).to_vec(), Stroke::new(2.0, color));
                continue;
            };
            let strength = if over { 0.34 } else { 0.2 };
            painter.rect_filled(rect, 7.0, mix(theme::WELL, color, strength));
            // An outline for the ones that hide.
            let hides = Block::of(glyph.chr).is_some_and(|b| b.hide.is_some());
            if picked {
                painter.rect_stroke(rect, 7.0, Stroke::new(1.5, theme::SKY), egui::StrokeKind::Inside);
            } else if hides {
                painter.rect_stroke(rect, 7.0, Stroke::new(1.0, mix(theme::WELL, color, 0.6)), egui::StrokeKind::Inside);
            }
            painter.galley(rect.center() - text.size() / 2.0, text, theme::TEXT);
        }
        at += usize::from(row.ends_with_newline);
    }
    hovered
}

/// What a block says when the pointer is on it.
fn hint(ui: &mut egui::Ui, c: char) {
    let Some(block) = Block::of(c) else {
        let when = blocks::condition(c).map_or("while something in it is empty".into(), |c| format!("if {}", c.describe()));
        ui.label(format!("What's between these hides {when}."));
        ui.label(RichText::new("Click to change it").small().color(theme::MUTED));
        return;
    };
    let value = match template::find(&block.name) {
        None => "vrcosc doesn't know this one".into(),
        Some(v) if !extensions::on(v.source) => format!("{} is turned off", v.source.label()),
        Some(_) => template::value(&block.expr()).map_or("Nothing to show right now".into(), |v| format!("Now: {v}")),
    };
    ui.label(value);
    if let Some(condition) = block.hide.and_then(|h| h.condition) {
        ui.label(format!("Hides if {}", condition.describe()));
    }
    ui.label(RichText::new("Click to change it").small().color(theme::MUTED));
}

impl Editor {
    /// Insert into a clip's text at the cursor and keep typing after it.
    pub fn insert(&mut self, ctx: &egui::Context, project: &mut Project, clip: u64, s: &str) {
        if let Some(c) = project.get_mut(clip) {
            let mut display = blocks::to_display(&c.text);
            insert_at_cursor(ctx, text_id(clip), &mut display, &blocks::to_display(s));
            save(ctx, text_id(clip), &mut display, &mut c.text);
            self.focus = true;
        }
    }

    fn hidden(&self, project: &Project, clip: u64) -> Option<(usize, String)> {
        let (_, range) = self.selected.as_ref().filter(|s| s.0 == clip)?;
        let display = blocks::to_display(&project.get(clip)?.text);
        Some((range.start, blocks::wrap(&display, range.start, range.end)?))
    }

    /// Whether there's a selection that can be made to hide.
    pub fn can_hide(&self, project: &Project, clip: u64) -> bool {
        self.hidden(project, clip).is_some()
    }

    /// Make the selected part of a clip's text hide. Returns where the block or handle to edit is.
    pub fn hide_selected(&mut self, ctx: &egui::Context, project: &mut Project, clip: u64) -> Option<usize> {
        let (at, mut display) = self.hidden(project, clip)?;
        self.selected = None;
        save(ctx, text_id(clip), &mut display, &mut project.get_mut(clip)?.text);
        Some(at)
    }

    /// `number` is the message's place in the list, or `None` with the timeline, which has the message's options in a
    /// menu here. `on_stage` is the text the preview shows, so it isn't repeated.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        project: &mut Project,
        settings: &mut Settings,
        palette: &mut Palette,
        id: u64,
        number: Option<usize>,
        on_stage: &str,
    ) -> Option<Action> {
        if let Some(number) = number {
            ui.label(RichText::new(format!("Write message {number}")).font(theme::medium(14.0)));
        }
        // A long message scrolls, so what's under it stays in view.
        let height = (ui.available_height() * 0.6).max(84.0);
        let clip = project.get_mut(id)?;
        let text_area = ScrollArea::vertical()
            .id_salt(("text", id))
            .max_height(height)
            .show(ui, |ui| self.text_box(ui, id, &mut clip.text, settings));
        let (text_rect, clicked) = (text_area.inner_rect, text_area.inner);

        let rendered = template::render(&clip.text);
        let kept = template::clamp_to_chatbox(&rendered);
        let (chars, lines) = (rendered.chars().count(), rendered.lines().count());
        let over = chars > MAX_CHARS || lines > MAX_LINES;
        let text = clip.text.clone();

        let can_hide = self.can_hide(project, id);
        let row = ui.horizontal(|ui| {
            let live = ui.button("Add live info").on_hover_text("The time, your song, the weather and more");
            let emoji = ui.button("Emoji");
            // In the timeline it's under Options.
            let hide = number.is_some() && can_hide && ui.button("Hide selected\u{2026}").clicked();
            // Above the text, so you can see what you're adding to.
            let above = |button: &Response| {
                theme::menu(Popup::from_toggle_button_response(button))
                    .anchor(text_rect)
                    .align(RectAlign::TOP_START)
                    .layout(Layout::top_down(Align::Min))
                    .width(400.0)
            };
            let size = |ui: &mut egui::Ui| {
                ui.set_width(400.0);
                ui.set_height(290.0);
            };
            // Emoji often come in twos and threes, so those leave it open.
            let face = above(&emoji).show(|ui| {
                size(ui);
                palette.emoji(ui)
            });
            let picked = face.and_then(|r| r.inner);

            let action = ui
                .with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let action = if number.is_none() {
                        let button = ui.button("Options");
                        theme::menu(Popup::from_toggle_button_response(&button)).show(|ui| options(ui, project, id, can_hide)).and_then(|r| r.inner)
                    } else {
                        None
                    };
                    let mut count = format!("{chars} of {MAX_CHARS} characters");
                    if lines + 1 >= MAX_LINES {
                        count += &format!(", {lines} of {MAX_LINES} lines");
                    }
                    ui.label(RichText::new(count).small().color(if over { theme::WARN } else { theme::MUTED }));
                    action
                })
                .inner;
            let action = match () {
                _ if live.clicked() => Some(Action::LiveInfo),
                _ if hide => Some(Action::HideSelected),
                _ => action,
            };
            (picked, action)
        });
        let (picked, mut action) = row.inner;
        if let Some(at) = clicked {
            action = Some(Action::Block(at));
        }
        if let Some(s) = picked {
            self.insert(ui.ctx(), project, id, &s);
        }

        ScrollArea::vertical().id_salt("result").auto_shrink([false, false]).show(ui, |ui| {
            for source in without_data(&text) {
                ui.horizontal_wrapped(|ui| {
                    let hide = template::hide_missing(&text, source);
                    let mut why = missing(source, settings);
                    if hide.is_none() {
                        why += " That part stays hidden until there is.";
                    }
                    ui.label(RichText::new(why).small().color(theme::WARN));
                    let off = !settings.uses(source);
                    let label = if off { "Turn on" } else { "Set up" };
                    if (off || source != Source::Computer) && ui.small_button(label).clicked() {
                        settings.set_uses(source, true);
                        if !matches!(source, Source::Time | Source::Computer) {
                            action = Some(Action::SetUp(source));
                        }
                    }
                    if let Some(hidden) = hide
                        && ui.small_button("Hide this line when empty").clicked()
                        && let Some(c) = project.get_mut(id)
                    {
                        c.text = hidden;
                    }
                });
            }
            // Only when the preview shows something else, or part of it gets lost.
            if rendered.trim().is_empty() || (kept == on_stage && !over) {
                return;
            }
            let title = if over { "VRChat cuts off the crossed-out part" } else { "This message will say" };
            ui.label(RichText::new(title).small().color(if over { theme::WARN } else { theme::MUTED }));
            Frame::new().fill(theme::BUBBLE).corner_radius(12.0).inner_margin(Margin::symmetric(16, 9)).show(ui, |ui| {
                let mut job = LayoutJob::default();
                let format = |color| TextFormat::simple(FontId::proportional(15.0), color);
                job.append(&kept, 0.0, format(Color32::WHITE));
                let mut cut = format(theme::WARN);
                cut.strikethrough = Stroke::new(1.0, theme::WARN);
                job.append(rendered.strip_prefix(kept.as_str()).unwrap_or_default(), 0.0, cut);
                ui.label(job);
            });
        });
        action
    }

    /// Returns the block that was clicked.
    fn text_box(&mut self, ui: &mut egui::Ui, clip: u64, saved: &mut String, settings: &mut Settings) -> Option<usize> {
        let mut display = blocks::to_display(saved);
        let text = &mut display;
        let id = text_id(clip);
        let ctx = ui.ctx().clone();

        // The list stays up while the pointer is on it, since pressing there takes focus from the text.
        let on_popup = self.popup.is_some_and(|r| ctx.pointer_latest_pos().is_some_and(|p| r.contains(p)));
        let focused = ctx.memory(|m| m.has_focus(id));
        let cursor = TextEdit::load_state(&ctx, id).and_then(|s| s.cursor.char_range()).filter(|r| r.is_empty());
        let open = cursor.filter(|_| focused || on_popup).and_then(|r| unfinished(text, r.primary.index.0));
        let found = open.as_ref().map(|(_, typed)| suggestions(typed, |s| settings.uses(s))).unwrap_or_default();
        if found.is_empty() {
            self.highlighted = 0;
            self.popup = None;
        } else {
            self.highlighted = self.highlighted.min(found.len() - 1);
            // Taken before the text box sees them.
            let key = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
            if key(Key::ArrowDown) {
                self.highlighted = (self.highlighted + 1) % found.len();
            }
            if key(Key::ArrowUp) {
                self.highlighted = (self.highlighted + found.len() - 1) % found.len();
            }
            if key(Key::Enter)
                && let Some((start, typed)) = &open
            {
                let v = found[self.highlighted];
                settings.set_uses(v.source, true);
                complete(&ctx, id, text, *start, typed, v.name);
                self.highlighted = 0;
                self.popup = None;
                save(&ctx, id, text, saved);
                return self.text_box(ui, clip, saved, settings);
            }
        }

        let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, width: f32| {
            layout(ui, buf.as_str(), width)
        };
        let out = TextEdit::multiline(text)
            .id(id)
            .desired_width(f32::INFINITY)
            .desired_rows(3)
            .margin(Margin::symmetric(12, 9))
            .hint_text("Type your message here")
            .layouter(&mut layouter)
            .show(ui);
        if std::mem::take(&mut self.focus) {
            out.response.request_focus();
        }
        // Other apps, and this one when pasting, get the saved form.
        ctx.output_mut(|o| {
            for command in &mut o.commands {
                if let egui::OutputCommand::CopyText(copied) = command {
                    *copied = blocks::from_display(copied);
                }
            }
        });
        let hovered = draw_blocks(ui, &out);
        let mut clicked = None;
        if out.response.has_focus() {
            let range = out.cursor_range.map(|r| r.as_sorted_char_range()).filter(|r| !r.is_empty());
            self.selected = range.map(|r| (clip, r.start.0..r.end.0));
        }
        if let Some((at, c)) = hovered {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            clicked = out.response.clicked().then_some(at);
            out.response.response.clone().on_hover_ui_at_pointer(|ui| hint(ui, c));
        }
        if out.response.changed() {
            save(&ctx, id, text, saved);
        }

        let (Some((start, typed)), false) = (open, found.is_empty()) else { return clicked };
        let at = out.galley_pos + out.galley.pos_from_cursor(CCursor::new(start)).left_bottom().to_vec2();
        let area = Area::new(id.with("suggestions")).order(Order::Foreground).fixed_pos(at + egui::vec2(-12.0, 6.0)).show(&ctx, |ui| {
            Frame::popup(ui.style()).inner_margin(5.0).show(ui, |ui| {
                ui.set_width(300.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                let mut picked = None;
                for (i, v) in found.iter().enumerate() {
                    let mut job = LayoutJob::default();
                    job.append(v.label, 0.0, TextFormat::simple(FontId::proportional(14.0), theme::source(v.source)));
                    let value = template::value(v.name).unwrap_or_else(|| {
                        if extensions::on(v.source) { "nothing right now".into() } else { format!("turns on {}", v.source.label()) }
                    });
                    job.append(&value, 12.0, TextFormat::simple(FontId::proportional(13.0), theme::MUTED));
                    let fill = if i == self.highlighted { theme::RAISED_HOVER } else { Color32::TRANSPARENT };
                    let row = ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                        ui.add(egui::Button::new(job).fill(fill).truncate())
                    });
                    if row.inner.on_hover_text(v.description).clicked() {
                        picked = Some(*v);
                    }
                }
                picked
            })
        });
        self.popup = Some(area.response.rect);
        if let Some(v) = area.inner.inner {
            settings.set_uses(v.source, true);
            complete(&ctx, id, text, start, &typed, v.name);
            save(&ctx, id, text, saved);
            self.focus = true;
            self.popup = None;
        }
        clicked
    }
}

/// Sources of the variables in this text that have nothing to show right now.
fn without_data(text: &str) -> Vec<Source> {
    let mut out = Vec::new();
    for (range, token) in template::tokens(text) {
        if let Token::Variable(source) = token
            && !out.contains(&source)
            && template::value(text[range].trim_matches(['{', '}']).trim()).is_none()
        {
            out.push(source);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_only_inside_an_open_variable() {
        assert_eq!(unfinished("é {{Ti", 6), Some((4, "Ti".into())));
        assert_eq!(unfinished("{{", 2), Some((2, String::new())));
        assert_eq!(unfinished("{{Time}} x", 10), None);
        assert_eq!(unfinished("plain", 5), None);
        // Cursor before the braces.
        assert_eq!(unfinished("ab {{Ti", 2), None);
    }

    #[test]
    fn best_match_comes_first() {
        assert_eq!(suggestions("temp", |_| true)[0].name, "Temp");
        assert_eq!(suggestions("song", |_| true)[0].name, "Song");
        assert_eq!(suggestions("processor", |_| true)[0].name, "CPU");
        assert!(suggestions("zzz", |_| true).is_empty());
        // Only what's used, unless nothing used matches.
        let time_only = |s| s == Source::Time;
        assert!(suggestions("", time_only).iter().all(|v| v.source == Source::Time));
        assert_eq!(suggestions("gpu", time_only)[0].name, "GPU");
    }

    #[test]
    fn completing_closes_the_variable_once() {
        let ctx = egui::Context::default();
        let id = Id::unique("complete");
        let mut text = String::from("é {{Ti now");
        complete(&ctx, id, &mut text, 4, "Ti", "Time");
        assert_eq!(text, "é {{Time}} now");
        let mut text = String::from("{{Ti}}");
        complete(&ctx, id, &mut text, 2, "Ti", "Time12");
        insert_at_cursor(&ctx, id, &mut text, "!");
        assert_eq!(text, "{{Time12}}!");
    }

    #[test]
    fn names_sources_without_data_once() {
        assert_eq!(without_data("{{Weekday}} {{Heartbeat}} {{Heartbeat}}"), [Source::Heart]);
    }
}
