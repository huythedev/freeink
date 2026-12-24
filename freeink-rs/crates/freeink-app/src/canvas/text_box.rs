//! The box for typing on a page. It is part of the page area: it lies on its text, scrolls with
//! it and ends where the page area ends.

use crate::state::{new_id, ActiveTool, FreeInkApp, TextEditSession};
use egui::text_edit::TextEditState;
use egui::{Color32, Event, Id, ImeEvent, Key, Rect, TextEdit, Vec2};
use freeink_core::{parse_rgba8, Item, PageTemplate, PAGE_W};

/// Between the edge of the box and its letters.
const MARGIN: Vec2 = Vec2::new(4., 2.);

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
        let mut items = self.current_page().items.iter().rev();
        let existing = items.find_map(|it| match &**it {
            Item::Text {
                id: Some(id),
                x,
                y,
                w,
                size,
                weight,
                color,
                text,
                ..
            } if self.hits(it, px, py) => Some(TextEditSession {
                item_id: id.clone(),
                x: *x,
                y: *y,
                w: *w,
                size: *size,
                weight: *weight,
                color: color.clone(),
                text: text.clone(),
                rect: Rect::NOTHING,
                link_was_saved,
                room: None,
                follow: false,
            }),
            _ => None,
        });
        if let Some(sess) = existing {
            self.set_color(&sess.color);
            self.width = sess.size;
            self.text_edit = Some(sess);
            self.rebuild_page(); // without the text that is being changed
            return;
        }
        let room = self.room_caret(px, py);
        let pdf = self.current_page().pdf.as_ref();
        if room.is_some() && pdf.is_some_and(|p| p.parts.is_empty()) {
            let hint = self.t("Press Enter for blank lines here, Backspace to remove them");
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
            color: self.color.clone(),
            text: String::new(),
            rect: Rect::NOTHING,
            link_was_saved,
            room,
            follow: false,
        });
        self.show_room_caret();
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
                typed |= match event {
                    Event::Text(text)
                    | Event::Paste(text)
                    | Event::Ime(ImeEvent::Preedit(text) | ImeEvent::Commit(text)) => {
                        !text.is_empty()
                    }
                    _ => false,
                };
                let Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                let undo = modifiers.command && matches!(key, Key::Z | Key::Y);
                let ours = matches!(
                    key,
                    Key::Enter | Key::Backspace | Key::ArrowUp | Key::ArrowDown
                );
                let taken = !typed && (undo || ours && modifiers.is_none());
                if taken {
                    pressed.push((*key, modifiers.shift));
                }
                !taken
            });
        });
        for (key, shift) in pressed {
            match key {
                Key::Enter => self.add_room_line(),
                Key::Backspace => self.remove_room_line(),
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
        let same = sess.color == self.color && sess.size == self.width;
        if self.tool == ActiveTool::Text && !same {
            sess.color.clone_from(&self.color);
            sess.size = self.width;
            changed = !sess.text.is_empty();
        }
        let [r, g, b, _] = parse_rgba8(&sess.color);
        let pos = page.min + Vec2::new(sess.x as f32, sess.y as f32) * self.zoom;
        // Only a caret, until something is typed: the text of the PDF stays in view.
        let bare = sess.room.is_some() && sess.text.is_empty();
        let width = match bare {
            true => 12.0,
            false => (sess.w as f32 * self.zoom).max(160.0),
        };
        let size = Vec2::new(width, view.height()) + MARGIN * 2.;
        let place = Rect::from_min_size(pos - MARGIN, size);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(place));
        let before = sess.text.clone();
        let edit = TextEdit::multiline(&mut sess.text)
            .id(id())
            .margin(MARGIN)
            .desired_width(width)
            .font(egui::FontId::proportional(sess.size as f32 * self.zoom))
            .text_color(Color32::from_rgb(r, g, b))
            .background_color(paper)
            .frame(!bare)
            .desired_rows(if bare { 1 } else { 4 })
            .hint_text(if bare { String::new() } else { hint })
            .show(&mut ui);
        let field = &edit.response;
        changed |= sess.text != before; // Backspace in an empty box counts as a change, too

        // Buttons give the keyboard back to the text. Other fields and dialogs keep it.
        let behind_dialog = !ui.memory(|m| m.allows_interaction(ui.layer_id()));
        if !behind_dialog && !crate::typing(ui.ctx()) {
            field.request_focus();
        }

        // Before its next frame the box is not yet as high as the new text.
        let text = Rect::from_min_size(edit.galley_pos, edit.galley.size());
        sess.rect = field.rect.union(text).expand2(MARGIN);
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
        if done {
            self.commit_text_edit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{app, has_text};
    use crate::state::LinkedFile;
    use egui::{pos2, vec2, Key, Modifiers, PointerButton, Pos2, RawInput};
    use freeink_core::{Note, Page};
    use std::time::Instant;

    struct Window {
        app: FreeInkApp,
        ctx: egui::Context,
        frame: eframe::Frame,
    }

    impl Window {
        fn new(app: FreeInkApp) -> Self {
            let ctx = egui::Context::default();
            crate::ui::configure(&ctx, &app.resources);
            let frame = eframe::Frame::_new_kittest();
            let mut window = Self { app, ctx, frame };
            window.show(vec![]);
            window.show(vec![]);
            window.app.tool = ActiveTool::Text;
            window
        }

        fn show(&mut self, events: Vec<Event>) {
            let modifiers = events.iter().find_map(|e| match e {
                Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
            });
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1420., 920.))),
                modifiers: modifiers.unwrap_or_default(),
                events,
                ..Default::default()
            };
            let Self { app, ctx, frame } = self;
            let _ = ctx.run(input, |ctx| eframe::App::update(app, ctx, frame));
        }

        fn click(&mut self, pos: Pos2) {
            self.show(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                self.show(vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
        }

        fn press(&mut self, key: Key, modifiers: Modifiers) {
            for pressed in [true, false] {
                self.show(vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                }]);
            }
        }

        /// As a keyboard does it: a key and its letter.
        fn write(&mut self, text: &str) {
            for c in text.chars() {
                self.show(vec![Event::Text(c.into())]);
                if let Some(key) = Key::from_name(&c.to_uppercase().to_string()) {
                    self.press(key, Modifiers::NONE);
                }
            }
        }

        fn typed(&self) -> &str {
            &self.app.text_edit.as_ref().expect("an open text box").text
        }

        /// The note as the next start finds it, after a pause in typing.
        fn saved(&mut self) -> Note {
            assert!(
                !self.app.unsaved.is_empty(),
                "the bar says that it is saved"
            );
            self.app.save_due = Some(Instant::now());
            self.show(vec![]);
            assert!(self.app.unsaved.is_empty());
            let saved = self.app.store.as_ref().unwrap().load_all().unwrap().notes;
            saved.into_iter().next().unwrap().0
        }

        fn canvas(&self) -> Rect {
            let size = self.app.view_size;
            Rect::from_min_size(pos2(1420. - size.x, 920. - 50. - size.y), size)
        }

        fn page(&self) -> Pos2 {
            let canvas = self.canvas();
            let left = canvas.center().x - PAGE_W as f32 * self.app.zoom / 2.;
            pos2(left, canvas.top() + crate::state::PAGE_MARGIN) + self.app.pan
        }

        /// Put a text on the page and click it.
        fn edit(&mut self, y: f64, lines: usize) {
            self.app.text_edit = crate::state::tests::typing(None, &"line\n".repeat(lines));
            let text = self.app.text_edit.as_mut().unwrap();
            (text.x, text.y) = (100., y);
            self.app.commit_text_edit();
            self.show(vec![]);
            let at = vec2(110., y as f32 + 10.) * self.app.zoom;
            self.click(self.page() + at);
            assert_eq!(self.typed().lines().count(), lines);
        }

        fn box_top(&self) -> f32 {
            let text = self.app.text_edit.as_ref().unwrap();
            let top = self.page().y + text.y as f32 * self.app.zoom;
            assert!((text.rect.top() - (top - MARGIN.y)).abs() < 1.5);
            text.rect.top()
        }
    }

    #[test]
    fn typed_text_is_saved_while_the_box_stays_open_and_only_once() {
        let mut app = app();
        let id = app.current_note().id.clone().unwrap();
        let link = LinkedFile {
            path: "linked.freeink".into(),
            dirty: false,
            seen: None,
        };
        app.linked_files.insert(id, link);
        let before = app.current_page().items.len();
        let mut window = Window::new(app);
        window.app.save_pending();
        window.click(pos2(800., 600.));
        window.show(vec![]);
        assert!(window.app.unsaved.is_empty(), "nothing typed yet");

        // Typed, saved and deleted again: the linked file misses nothing.
        window.write("x");
        window.saved();
        assert!(window.app.current_link().unwrap().dirty);
        window.press(Key::Backspace, Modifiers::NONE);
        assert_eq!(window.typed(), "");
        window.app.commit_text_edit();
        assert!(!window.app.current_link().unwrap().dirty);
        let library = window.app.store.as_ref().unwrap().load_all().unwrap();
        assert_eq!(library.notes[0].0.pages[0].items.len(), before);
        // But not if the title has changed meanwhile.
        window.click(pos2(800., 600.));
        window.write("x");
        window.app.touch_current();
        window.app.text_edit.as_mut().unwrap().text.clear();
        window.app.commit_text_edit();
        assert!(window.app.current_link().unwrap().dirty);
        let id = window.app.current_note().id.clone().unwrap();
        window.app.linked_files.get_mut(&id).unwrap().dirty = false;
        window.click(pos2(800., 600.));
        window.write("một");
        let note = window.saved();
        assert!(has_text(&note, "một"));
        assert!(window.app.current_link().unwrap().dirty);

        // The box is still there, and later saves write the same text, not another one.
        window.write(" hai");
        let note = window.saved();
        assert!(has_text(&note, "một hai") && note.pages[0].items.len() == before + 1);
        assert_eq!(window.typed(), "một hai");
        assert!(!window.app.history.can_undo());
        window.app.commit_text_edit();
        assert_eq!(window.saved().pages, note.pages);

        // All of it is one step.
        window.app.undo();
        assert_eq!(window.saved().pages[0].items.len(), before);
        window.app.redo();
        assert_eq!(window.saved().pages, note.pages);

        // Also a text that is changed, and one that is taken away again.
        window.app.save_pending();
        let id = note.pages[0].items[before].id().map(String::from);
        window.app.text_edit = crate::state::tests::typing(id, "một hai");
        window.show(vec![]);
        window.app.text_edit.as_mut().unwrap().text = "ba".into();
        window.write("x");
        let note = window.saved();
        assert!(has_text(&note, "bax") && note.pages[0].items.len() == before + 1);
        for _ in 0..3 {
            window.press(Key::Backspace, Modifiers::NONE);
        }
        assert_eq!(window.saved().pages[0].items.len(), before);
        window.app.commit_text_edit();
        window.app.undo();
        assert!(has_text(&window.saved(), "một hai"));
    }

    #[test]
    fn other_fields_get_the_letters_while_a_text_box_is_open() {
        let mut window = Window::new(app());
        window.click(pos2(800., 600.));
        window.write("bp");
        assert_eq!(window.app.tool, ActiveTool::Text, "letters are not tools");

        window.press(Key::N, Modifiers::COMMAND);
        window.show(vec![]);
        window.write("ab");
        assert_eq!(window.app.new_note_modal.title, "ab");
        window.press(Key::Escape, Modifiers::NONE);
        assert!(!window.app.new_note_modal.open);
        window.show(vec![]);
        window.write("c");
        assert_eq!(window.typed(), "bpc");

        window.app.show_shortcuts = true;
        window.show(vec![]);
        window.write("x");
        window.press(Key::Tab, Modifiers::NONE);
        let focused = |window: &Window| window.ctx.memory(|m| m.focused());
        assert!(focused(&window).is_some_and(|other| other != id()));
        window.app.show_shortcuts = false;
        window.show(vec![]);
        assert_eq!(window.typed(), "bpc", "it is behind the dialog");

        window.click(pos2(300., 30.));
        window.write("d");
        assert!(window.app.current_note().title.contains('d'));
        window.press(Key::Enter, Modifiers::NONE);
        window.write("e");
        assert_eq!(window.typed(), "bpce");

        window.click(pos2(130., 128.));
        window.write("fg");
        assert_eq!(window.app.search_query, "fg");
        assert_eq!(window.typed(), "bpce");
        assert_eq!(window.app.tool, ActiveTool::Text);

        // A color changes the text, which gets the next letter.
        let color = window.app.color.clone();
        let ribbon = window.canvas().top() - 38.;
        for x in (0..60).map(|i| 1000. + i as f32 * 6.) {
            if window.app.color == color {
                window.click(pos2(x, ribbon));
            }
        }
        assert_ne!(window.app.color, color, "no color found");
        window.press(Key::Tab, Modifiers::NONE);
        window.show(vec![]);
        window.write("h");
        assert_eq!(window.typed(), "bpceh");
        let text = window.app.text_edit.as_ref().unwrap();
        assert_eq!(text.color, window.app.color);

        // The number of the size can be typed, too.
        let mut x = 1410.;
        while focused(&window) == Some(id()) {
            window.click(pos2(x, ribbon));
            x -= 6.;
        }
        window.write("40");
        window.press(Key::Enter, Modifiers::NONE);
        window.write("i");
        assert_eq!(window.typed(), "bpcehi");
        assert_eq!(window.app.text_edit.as_ref().unwrap().size, 40.);
    }

    #[test]
    fn undo_in_a_new_text_box_does_not_bring_back_the_text_before() {
        let mut window = Window::new(app());
        window.click(pos2(800., 600.));
        window.write("first");
        for _ in 0..80 {
            window.show(vec![]); // egui remembers a text after a pause
        }
        window.click(pos2(800., 300.));
        window.write("s");
        for _ in 0..3 {
            window.press(Key::Z, Modifiers::COMMAND);
            assert!(!window.typed().contains("first"));
        }
        assert!(has_text(window.app.current_note(), "first"));
    }

    #[test]
    fn the_box_lies_on_its_text_and_ends_with_the_page_area() {
        let mut window = Window::new(app());
        window.app.current_page_mut().items.clear();
        window.edit(600., 30);
        let canvas = window.canvas();
        window.box_top();
        assert!(window.app.text_edit.as_ref().unwrap().rect.bottom() > canvas.bottom());

        // The wheel also moves the page over the box, and the box stays below the ribbon.
        let over = pos2(window.page().x + 120., canvas.bottom() - 30.);
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -700.),
            modifiers: Modifiers::NONE,
        };
        window.show(vec![Event::PointerMoved(over)]);
        window.show(vec![wheel]);
        window.show(vec![]);
        assert!(window.box_top() < canvas.top());
        let shown = window.ctx.read_response(id()).unwrap().interact_rect;
        assert!(
            canvas.expand(1.).contains_rect(shown),
            "{shown} in {canvas}"
        );
        let (tool, text) = (window.app.tool, window.typed().to_string());
        window.click(pos2(over.x, canvas.top() - 4.));
        assert_eq!((window.app.tool, window.typed()), (tool, &*text));

        // A click in the box puts the cursor there, and typing goes on in view.
        window.click(pos2(window.page().x + 105., canvas.top() + 5.));
        window.write("a");
        assert!(window.typed().starts_with("line") && !window.typed().ends_with('a'));
        for _ in 0..60 {
            window.press(Key::ArrowDown, Modifiers::NONE);
        }
        for _ in 0..30 {
            window.press(Key::Enter, Modifiers::NONE);
            window.write("a");
        }
        window.show(vec![]);
        window.box_top();
        let end = window.app.text_edit.as_ref().unwrap().rect.bottom();
        assert!(
            (canvas.top() + 100. ..canvas.bottom()).contains(&end),
            "{end}"
        );
        assert_eq!(window.app.current_note().pages.len(), 1);
    }

    #[test]
    fn a_text_box_that_reaches_the_next_page_stays_open_when_it_is_clicked() {
        let mut window = Window::new(app());
        window.app.current_page_mut().items.clear();
        let next = Page::new(PageTemplate::Blank);
        window.app.current_note_mut().pages.push(next);
        window.app.set_zoom(0.4);
        window.show(vec![]);
        window.edit(900., 20);
        let rect = window.app.text_edit.as_ref().unwrap().rect;
        window.click(pos2(rect.left() + 20., rect.bottom() - 10.));
        assert_eq!(window.app.current_page_idx, 0);
        assert_eq!(window.typed().lines().count(), 20);
    }

    /// Programs for Vietnamese take the last letter back and type another one. After a slow frame
    /// all of that comes at once.
    #[test]
    fn a_letter_that_gets_its_accent_at_once_takes_no_room_away() {
        let mut app = app();
        crate::state::open_exam(&mut app);
        let mut window = Window::new(app);
        window.app.open_text_box(&window.ctx.clone(), 300.0, 212.0);
        window.press(Key::Enter, Modifiers::NONE);
        window.press(Key::Enter, Modifiers::NONE);
        let before = window.app.current_page().pdf.clone();
        window.show(vec![
            Event::Text("d".into()),
            Event::Key {
                key: Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
            Event::Text("đ".into()),
        ]);
        assert_eq!(window.typed(), "đ");
        assert!(window.app.current_page().pdf == before);
    }

    #[test]
    fn enter_on_a_pdf_page_makes_room_until_something_is_typed() {
        let mut app = app();
        crate::state::open_exam(&mut app);
        let mut window = Window::new(app);
        let page = window.app.page_size(0).0 as f32 * window.app.zoom;
        let left = (1420.0 + 260.0 - page) / 2.0; // beside the sidebar
        window.click(pos2(left + page * 0.4, 500.0));
        assert!(window.app.text_edit.as_ref().unwrap().room.is_some());
        let room = |w: &Window| {
            let pages = &w.app.current_note().pages;
            let parts = pages.iter().filter_map(|p| p.pdf.as_ref());
            let parts = parts.flat_map(|p| &p.parts).filter(|p| p.room);
            parts.map(|p| p.to - p.at).sum::<f64>()
        };
        for _ in 0..3 {
            window.press(Key::Enter, Modifiers::NONE);
        }
        window.press(Key::Backspace, Modifiers::NONE);
        assert_eq!(room(&window), 64.0);
        window.press(Key::Z, Modifiers::COMMAND);
        assert_eq!(room(&window), 0.0);
        window.press(Key::Y, Modifiers::COMMAND);
        assert_eq!(room(&window), 64.0);
        window.click(pos2(left + page * 0.4, 500.0));
        window.show(vec![Event::Text("a".into())]);
        window.press(Key::Enter, Modifiers::NONE);
        assert_eq!(room(&window), 64.0);
        assert_eq!(window.app.text_edit.as_ref().unwrap().text, "a\n");
    }
}
