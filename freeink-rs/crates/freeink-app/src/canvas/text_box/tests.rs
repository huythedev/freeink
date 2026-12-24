//! The box for typing, in the whole window.

use super::*;
use crate::state::tests::{app, has_text};
use crate::state::LinkedFile;
use egui::{pos2, vec2, Key, Modifiers, PointerButton, RawInput};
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
    window.app.font = "Georgia".into(); // the toolbar is for the text being typed, too
    window.show(vec![]);
    let note = window.saved();
    let fonts = |note: &Note| match &*note.pages[0].items[before] {
        Item::Text { font, .. } => font.clone(),
        _ => String::new(),
    };
    assert_eq!(fonts(&note), "Georgia");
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

#[test]
fn a_typed_text_is_moved_resized_and_changed_again_with_the_text_tool() {
    let mut window = Window::new(app());
    window.app.current_page_mut().items.clear();
    window.click(pos2(700., 400.));
    window.write("some words");
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let drag = |window: &mut Window, from: Pos2, by: Vec2| {
        window.show(vec![Event::PointerMoved(from)]);
        window.show(vec![button(from, true)]);
        window.show(vec![Event::PointerMoved(from + by / 2.)]);
        window.show(vec![Event::PointerMoved(from + by)]);
        window.show(vec![button(from + by, false)]);
        window.show(vec![]);
    };
    let text = |window: &Window| match &*window.app.current_page().items[0] {
        Item::Text { x, y, w, size, .. } => [*x, *y, *w, *size],
        _ => unreachable!(),
    };
    let frame = |window: &Window| {
        let b = window.app.selection_bounds().unwrap();
        let at = |x: f64, y: f64| window.page() + vec2(x as f32, y as f32) * window.app.zoom;
        Rect::from_min_max(at(b.x, b.y), at(b.x + b.w, b.y + b.h))
    };
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.6, "{a} is not {b}");

    // By its frame while it is typed.
    let session = window.app.text_edit.as_ref().unwrap();
    let (rect, start) = (session.rect, [session.x, session.y]);
    drag(
        &mut window,
        rect.center_top() - vec2(0., 5.),
        vec2(60., 90.),
    );
    assert!(window.app.text_edit.is_none());
    let zoom = f64::from(window.app.zoom);
    let [x, y, w, size] = text(&window);
    near(x, start[0] + 60. / zoom);
    near(y, start[1] + 90. / zoom);

    // A corner makes the letters larger, a side only the lines longer.
    let at = frame(&window);
    drag(&mut window, at.right_bottom(), at.size() / 2.);
    let larger = text(&window);
    near(larger[3], size * 1.5);
    near(larger[2] / larger[3], w / size);
    near(larger[0], x);
    let at = frame(&window);
    drag(&mut window, at.left_center(), vec2(30., 0.));
    let shorter = text(&window);
    near(shorter[0], larger[0] + 30. / zoom);
    near(shorter[2], larger[2] - 30. / zoom);
    assert_eq!(shorter[3], larger[3]);

    // It is moved without a frame, too, and a click puts the caret where it is.
    window.click(pos2(700., 800.));
    assert!(window.app.selection.is_empty() && window.typed().is_empty());
    window.app.commit_text_edit();
    window.show(vec![]);
    let start = window.page() + vec2(shorter[0] as f32, shorter[1] as f32) * window.app.zoom;
    drag(&mut window, start + vec2(4., 12.), vec2(-40., 0.));
    near(text(&window)[0], shorter[0] - 40. / zoom);
    window.click(start + vec2(4. - 40., 12.));
    window.show(vec![]);
    window.write("a");
    assert_eq!(window.typed(), "asome words");

    // Escape leaves it selected. The toolbar changes it, and Delete takes it away.
    window.press(Key::Escape, Modifiers::NONE);
    assert!(window.app.text_edit.is_none());
    window.press(Key::CloseBracket, Modifiers::NONE);
    assert_eq!(text(&window)[3], window.app.width);
    assert!(window.app.width > larger[3]);
    window.app.undo();
    window.app.selection = [window.app.current_page().items[0].id().unwrap().into()].into();
    (window.app.font, window.app.restyle.font) = ("Georgia".into(), true);
    window.app.restyle_selection();
    let item = window.app.selected_text_item().unwrap();
    assert!(matches!(&*item, Item::Text { font, .. } if font == "Georgia"));
    window.app.undo();
    window.show(vec![]);
    // With the Lasso a tap selects it, and another one goes into it.
    window.app.tool = ActiveTool::Lasso;
    window.click(start + vec2(4. - 40., 12.));
    window.click(start + vec2(4. - 40., 12.));
    assert_eq!(window.typed(), "asome words");
    assert_eq!(window.app.width, larger[3]);
    window.press(Key::Escape, Modifiers::NONE);
    // Each of these was one step.
    window.press(Key::Delete, Modifiers::NONE);
    assert!(window.app.current_page().items.is_empty());
    for _ in 0..7 {
        assert!(window.app.history.can_undo());
        window.app.undo();
    }
    assert!(window.app.current_page().items.is_empty() && !window.app.history.can_undo());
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

    // On an empty line, more lines push the text below down.
    window.app.commit_text_edit();
    window.click(pos2(left + page * 0.8, 500.0));
    window.press(Key::ArrowDown, Modifiers::NONE);
    let pan = window.app.pan;
    window.show(vec![Event::Paste("1 one two three four".into())]);
    assert_eq!(window.app.pan, pan, "it fits, so nothing scrolls");
    let y = window.app.text_edit.as_ref().unwrap().y;
    assert_eq!(room(&window), 64.0);
    window.show(vec![Event::Paste("\n2\n3".into())]);
    assert_eq!(room(&window), 128.0);
    assert_eq!(window.app.text_edit.as_ref().unwrap().y, y);
    window.app.commit_text_edit();
    window.app.undo();
    window.app.undo();
    assert_eq!(room(&window), 64.0);
}
