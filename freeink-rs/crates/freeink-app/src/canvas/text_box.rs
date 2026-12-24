//! The box for typing on a page. It is part of the page area: it lies on its text, scrolls with
//! it and ends where the page area ends.

use super::selection::SELECTED;
use crate::state::{handles, new_id, ActiveTool, FreeInkApp, TextEditSession};
use egui::text::LayoutJob;
use egui::text_edit::TextEditState;
use egui::{Color32, Event, Id, ImeEvent, Key, Margin, Pos2, Rect, TextEdit, Vec2};
use freeink_core::{parse_rgba8, BoxRect, Item, PageTemplate, ResizeHandle, PAGE_W};
use std::sync::Arc;

/// Between the edge of the box and its letters.
const MARGIN: Vec2 = Vec2::new(4., 2.);

/// The handles of a text: the corners change its size, the sides the length of its lines.
fn text_handles(frame: Rect) -> impl Iterator<Item = (ResizeHandle, Pos2)> {
    let (min, size) = (frame.min, frame.size());
    let frame = BoxRect {
        x: min.x.into(),
        y: min.y.into(),
        w: size.x.into(),
        h: size.y.into(),
    };
    let of_text = |h| !matches!(h, ResizeHandle::N | ResizeHandle::S);
    let handles = handles(frame)
        .into_iter()
        .filter(move |(h, ..)| of_text(*h));
    handles.map(|(handle, x, y)| (handle, Pos2::new(x as f32, y as f32)))
}

/// Whether this puts something into a text.
fn writes(event: &Event) -> bool {
    match event {
        Event::Text(text)
        | Event::Paste(text)
        | Event::Ime(ImeEvent::Preedit(text) | ImeEvent::Commit(text)) => !text.is_empty(),
        _ => false,
    }
}

fn id() -> Id {
    Id::new("inline_text_edit")
}

impl FreeInkApp {
    /// Change the text at this place of the page, or start a new one.
    pub(crate) fn open_text_box(&mut self, ctx: &egui::Context, px: f64, py: f64) {
        self.commit_text_edit();
        // Ctrl+Z in the box must not bring back the text of the box before.
        TextEditState::default().store(ctx, id());
        let link_was_saved = self.current_link().is_some_and(|l| !l.dirty);
        self.selection.clear();
        let existing = self
            .text_at(self.current_page_idx, px, py)
            .and_then(|it| match &**it {
                Item::Text {
                    id: Some(id),
                    x,
                    y,
                    w,
                    size,
                    weight,
                    font,
                    color,
                    text,
                    ..
                } => Some(TextEditSession {
                    item_id: id.clone(),
                    x: *x,
                    y: *y,
                    w: *w,
                    size: *size,
                    weight: *weight,
                    font: font.clone(),
                    color: color.clone(),
                    text: text.clone(),
                    rect: Rect::NOTHING,
                    link_was_saved,
                    room: None,
                    follow: false,
                    click: Some((px, py)),
                }),
                _ => None,
            });
        if let Some(sess) = existing {
            self.set_color(&sess.color);
            self.width = sess.size;
            self.font.clone_from(&sess.font);
            self.text_edit = Some(sess);
            self.rebuild_page(); // without the text that is being changed
            return;
        }
        let room = self.room_caret(px, py);
        let pdf = self.current_page().pdf.as_ref();
        if room.is_some() && pdf.is_some_and(|p| p.parts.is_empty()) {
            let hint = self.t("Press Enter for blank lines here, Delete to remove them");
            self.show_toast(hint, None, None);
        }
        let x = px.min(PAGE_W - 180.0);
        self.text_edit = Some(TextEditSession {
            item_id: new_id(),
            x,
            y: py.min((self.current_page().height() - 60.0).max(0.0)),
            w: 280.0_f64.min(PAGE_W - x),
            size: self.width,
            weight: 400,
            font: self.font.clone(),
            color: self.color.clone(),
            text: String::new(),
            rect: Rect::NOTHING,
            link_was_saved,
            room,
            follow: false,
            click: None,
        });
        self.show_room_caret();
    }

    /// The top text at a place of this page.
    fn text_at(&self, page: usize, x: f64, y: f64) -> Option<&Arc<Item>> {
        let mut items = self.current_note().pages[page].items.iter().rev();
        items.find(|it| matches!(***it, Item::Text { .. }) && self.hits(it, x, y))
    }

    /// The frame around the text that is being typed, on screen.
    fn typing_frame(&self) -> Option<Rect> {
        let text = self.text_edit.as_ref()?;
        (!text.text.trim().is_empty()).then(|| text.rect.expand(4.))
    }

    /// What the Text tool holds at a place on the screen, which is `p` on this page: the frame
    /// of the text being typed, or a text on the page. With the handle to resize it by, if it is
    /// one.
    pub(super) fn text_hold(
        &self,
        page: usize,
        pos: Pos2,
        p: (f64, f64),
    ) -> Option<(String, Option<ResizeHandle>)> {
        if let (Some(frame), Some(text)) = (self.typing_frame(), &self.text_edit) {
            if text.rect.contains(pos) {
                return None;
            }
            let near = text_handles(frame).find(|(_, at)| at.distance(pos) <= 12.);
            if near.is_some() || frame.expand(6.).contains(pos) {
                return Some((text.item_id.clone(), near.map(|(handle, _)| handle)));
            }
        }
        let handle = self.handle_at(p, 12.0 / f64::from(self.zoom));
        if handle.is_some() && page == self.current_page_idx {
            return Some((self.selected_text_item()?.id()?.into(), handle));
        }
        Some((self.text_at(page, p.0, p.1)?.id()?.into(), None))
    }

    /// Takes hold of a text, to move or resize it. Returns whether one is there.
    pub(super) fn hold_text(&mut self, pos: Pos2, p: (f64, f64)) -> bool {
        let Some((id, handle)) = self.text_hold(self.current_page_idx, pos, p) else {
            return false;
        };
        self.commit_text_edit();
        self.selection = [id].into();
        // The toolbar shows and changes the color and size of this text.
        if let Some(Item::Text {
            color, size, font, ..
        }) = self.selected_text_item().as_deref()
        {
            self.set_color(color);
            self.width = *size;
            self.font.clone_from(font);
        }
        self.take_hold(handle, p);
        true
    }

    /// The keys that make room on a PDF, before the text box gets them.
    pub(super) fn room_keys(&mut self, ui: &egui::Ui) {
        let caret = |t: &TextEditSession| t.room.is_some() && t.text.is_empty();
        if !self.text_edit.as_ref().is_some_and(caret) || !crate::typing(ui.ctx()) {
            return;
        }
        let mut pressed = Vec::new();
        let mut typed = false;
        ui.input_mut(|i| {
            i.events.retain(|event| {
                // What comes behind a letter is for the text, also in the same frame.
                typed |= writes(event);
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } = event
                else {
                    return true;
                };
                let undo = modifiers.command && matches!(key, Key::Z | Key::Y);
                let ours = matches!(
                    key,
                    Key::Enter | Key::Backspace | Key::Delete | Key::ArrowUp | Key::ArrowDown
                );
                let taken = !typed && (undo || ours && modifiers.is_none());
                if taken {
                    pressed.push((*key, modifiers.shift, *repeat));
                }
                !taken
            });
        });
        for (key, shift, held) in pressed {
            match key {
                Key::Enter => self.add_room_line(),
                Key::Backspace => self.remove_room_line(held),
                Key::Delete => self.delete_room_line(),
                Key::ArrowUp | Key::ArrowDown => self.move_room_caret(key == Key::ArrowDown),
                Key::Z if !shift => return self.undo(),
                _ => return self.redo(),
            }
        }
    }

    /// A native egui field, so typing Vietnamese works as in other programs.
    pub(super) fn show_text_box(&mut self, ui: &mut egui::Ui, view: Rect, page: Rect) {
        let hint = self.t("Type your note…");
        let paper = if self.current_page().template == PageTemplate::Dark {
            Color32::from_rgb(36, 51, 64)
        } else {
            Color32::WHITE
        };
        let Some(sess) = &mut self.text_edit else {
            return;
        };
        let mut changed = false;
        // The color and size controls change the text being typed.
        let same = sess.color == self.color && sess.size == self.width && sess.font == self.font;
        if self.tool == ActiveTool::Text && !same {
            sess.color.clone_from(&self.color);
            sess.font.clone_from(&self.font);
            sess.size = self.width;
            changed = !sess.text.is_empty();
        }
        let [r, g, b, _] = parse_rgba8(&sess.color);
        let on_screen = |x: f64, y: f64| page.min + Vec2::new(x as f32, y as f32) * self.zoom;
        let pos = on_screen(sess.x, sess.y);
        // Only a caret, until something is typed: the text of the PDF stays in view.
        // It has its full width before the first letters are laid out in it.
        let written = ui.input(|i| i.events.iter().any(writes));
        let bare = sess.room.is_some() && sess.text.is_empty() && !written;
        let width = match bare {
            true => 12.0,
            false => sess.w as f32 * self.zoom,
        };
        let size = Vec2::new(width, view.height()) + MARGIN * 2.;
        let place = Rect::from_min_size(pos - MARGIN, size);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(place));
        // The paper is white in the dark look, too.
        ui.visuals_mut().text_cursor.stroke.color = SELECTED;
        if !sess.text.trim().is_empty() {
            // It gets the frame with the handles instead.
            ui.visuals_mut().selection.stroke = egui::Stroke::NONE;
        }
        let before = sess.text.clone();
        let family = crate::ui::fonts::in_window(ui.ctx(), &self.resources, sess.face());
        // Lines as high as on the page.
        let font = egui::FontId::new(sess.size as f32 * self.zoom, family);
        let line_height = font.size * 1.44;
        let color = Color32::from_rgb(r, g, b);
        let mut layouter = |ui: &egui::Ui, text: &str, width: f32| {
            let mut job = LayoutJob::simple(text.into(), font.clone(), color, width);
            job.sections[0].format.line_height = Some(line_height);
            ui.fonts(|fonts| fonts.layout_job(job))
        };
        // egui has the letters at the top of their line, the page in the middle.
        let above = (line_height - ui.fonts(|fonts| fonts.row_height(&font))) / 2.;
        let mut margin = Margin::from(MARGIN);
        margin.top = (MARGIN.y + above).round().max(0.) as i8;
        let above = f32::from(margin.top) - MARGIN.y;
        let edit = TextEdit::multiline(&mut sess.text)
            .id(id())
            .margin(margin)
            .desired_width(width)
            .layouter(&mut layouter)
            .background_color(paper)
            .frame(!bare)
            .desired_rows(1)
            .hint_text(if bare { String::new() } else { hint })
            .show(&mut ui);
        let field = &edit.response;
        changed |= sess.text != before; // Backspace in an empty box counts as a change, too

        // The caret starts where the text was clicked.
        if let Some((x, y)) = sess.click.take() {
            let place = edit
                .galley
                .cursor_from_pos(on_screen(x, y) - edit.galley_pos);
            let mut state = edit.state.clone();
            let caret = egui::text::CCursorRange::one(place.ccursor);
            state.cursor.set_char_range(Some(caret));
            state.store(ui.ctx(), id());
            ui.ctx().request_repaint();
        }

        // Buttons give the keyboard back to the text. Other fields and dialogs keep it.
        let behind_dialog = !ui.memory(|m| m.allows_interaction(ui.layer_id()));
        if !behind_dialog && !crate::typing(ui.ctx()) {
            field.request_focus();
        }

        // Before its next frame the box is not yet as high as the new text.
        let text = Rect::from_min_size(edit.galley_pos, edit.galley.size());
        let all = field.rect.union(text).expand2(MARGIN);
        sess.rect = all.translate(Vec2::new(0., -above));
        // Typing and the arrow keys keep the cursor in view. The wheel may leave it.
        let key = |e: &Event| matches!(e, Event::Key { pressed: true, .. });
        let moved = std::mem::take(&mut sess.follow);
        let follow = moved || field.changed() || ui.input(|i| i.events.iter().any(key));
        if let Some(cursor) = edit.cursor_range.filter(|_| follow) {
            let cursor = edit.galley.pos_from_cursor(&cursor.primary);
            let cursor = cursor.translate(edit.galley_pos.to_vec2());
            let inside = view.shrink(12.);
            let hidden = (inside.min - cursor.min).max(Vec2::ZERO)
                - (cursor.max - inside.max).max(Vec2::ZERO);
            if hidden != Vec2::ZERO {
                self.pan += hidden;
                ui.ctx().request_repaint();
            }
        }

        let enter = |i: &egui::InputState| i.modifiers.command && i.key_pressed(egui::Key::Enter);
        let done = field.has_focus() && ui.input(enter);
        if changed {
            let link_was_saved = sess.link_was_saved;
            self.touch_current();
            if let Some(sess) = &mut self.text_edit {
                sess.link_was_saved = link_was_saved;
            }
        }
        if changed {
            self.grow_room();
        }
        if done {
            self.finish_text();
        }
        if let Some(frame) = self.typing_frame() {
            let line = egui::Stroke::new(1.5_f32, SELECTED);
            let painter = ui.painter();
            painter.rect_stroke(frame, 0., line, egui::StrokeKind::Middle);
            for (_, at) in text_handles(frame) {
                painter.circle(at, 5., Color32::WHITE, line);
            }
        }
    }
}

#[cfg(test)]
mod tests;
