//! Uses the app at random and checks that it neither fails nor loses anything.
//! `FREEINK_MONKEY=<first seed>-<last seed>` tries more than the one of a normal test run.

use super::*;
use crate::state::new_id;
use crate::state::tests::app;
use egui::{pos2, vec2, Event, Key, Modifiers, PointerButton, RawInput};
use freeink_core::{Item, Note, Page, PageTemplate, ValidatedBackup};
use freeink_io::{import_image_rgba, load_freeink_file, save_note_file};
use serde_json::Value;

pub(super) struct Random(pub u64);

impl Random {
    /// Below `n`.
    pub fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }

    pub fn within(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.next(10_000) as f32 / 10_000.
    }
}

/// Numbers in JSON may change in their last digit.
fn round(value: &mut Value) {
    match value {
        Value::Number(n) => *value = ((n.as_f64().unwrap() * 1e6).round() as i64).into(),
        Value::Array(all) => all.iter_mut().for_each(round),
        Value::Object(all) => all.values_mut().for_each(round),
        _ => {}
    }
}

/// What a user would miss. Ids of pages and of items without one are made up anew.
fn content(note: &Note) -> Value {
    let mut pages = serde_json::to_value(&note.pages).unwrap();
    for page in pages.as_array_mut().unwrap() {
        page.as_object_mut().unwrap().remove("id");
        for item in page["items"].as_array_mut().unwrap() {
            item.as_object_mut().unwrap().remove("id");
        }
    }
    round(&mut pages);
    serde_json::json!([note.title, pages])
}

struct Monkey {
    app: FreeInkApp,
    ctx: egui::Context,
    frame: eframe::Frame,
    random: Random,
    size: Vec2,
    time: f64,
    down: bool,
    copied: Vec<std::sync::Arc<Item>>,
    log: Vec<String>,
}

impl Monkey {
    fn new(app: FreeInkApp, seed: u64) -> Self {
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        Self {
            app,
            ctx,
            frame: eframe::Frame::_new_kittest(),
            random: Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)),
            size: vec2(1420., 920.),
            time: 0.,
            down: false,
            copied: Vec::new(),
            log: Vec::new(),
        }
    }

    fn show(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        self.time += 0.02;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            modifiers,
            ..Default::default()
        };
        let Self {
            app, ctx, frame, ..
        } = self;
        let _ = ctx.run(input, |ctx| eframe::App::update(app, ctx, frame));
    }

    fn press(&mut self, key: Key, modifiers: Modifiers) {
        self.log.push(format!("key {key:?} {modifiers:?}"));
        for pressed in [true, false] {
            let event = Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            };
            self.show(vec![event], modifiers);
        }
    }

    fn button(&mut self, pos: Pos2, pressed: bool, button: PointerButton) {
        self.down = pressed;
        let event = Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.show(vec![Event::PointerMoved(pos), event], Modifiers::NONE);
    }

    /// Anywhere but the right of the top bar, whose buttons open windows of the system.
    fn place(&mut self) -> Pos2 {
        loop {
            let (w, h) = (self.size.x, self.size.y);
            let pos = pos2(self.random.within(0., w), self.random.within(0., h));
            if pos.y > 56. || pos.x < w - 560. {
                return pos;
            }
        }
    }

    fn draw(&mut self) {
        let mut pos = self.place();
        pos.y = pos.y.max(180.);
        let steps = self.random.next(12);
        self.log.push(format!(
            "draw from {pos:?}, {steps} steps, {:?}",
            self.app.tool
        ));
        self.button(pos, true, PointerButton::Primary);
        for _ in 0..steps {
            pos += vec2(self.random.within(-60., 60.), self.random.within(-60., 60.));
            self.show(vec![Event::PointerMoved(pos)], Modifiers::NONE);
        }
        self.button(pos, false, PointerButton::Primary);
    }

    fn finger(&mut self, id: u64, phase: egui::TouchPhase, pos: Pos2) {
        let touch = Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(id),
            phase,
            pos,
            force: None,
        };
        let mut events = vec![touch];
        // The first finger is the pointer, too.
        if id == 0 {
            events.push(Event::PointerMoved(pos));
            if phase != egui::TouchPhase::Move {
                self.down = phase == egui::TouchPhase::Start;
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: self.down,
                    modifiers: Modifiers::NONE,
                });
            }
        }
        self.show(events, Modifiers::NONE);
    }

    /// Two fingers, of which the second comes sooner or later.
    fn pinch(&mut self) {
        use egui::TouchPhase::{End, Move, Start};
        let mut at = [self.place(), self.place()];
        let (alone, together) = (self.random.next(25), self.random.next(10));
        self.log.push(format!(
            "fingers {at:?}, {alone} steps alone, {together} together, {:?}",
            self.app.tool
        ));
        self.finger(0, Start, at[0]);
        for step in 0..alone + together {
            if step == alone {
                self.finger(1, Start, at[1]);
            }
            let id = if step < alone { 0 } else { self.random.next(2) };
            at[id] += vec2(self.random.within(-40., 40.), self.random.within(-40., 40.));
            self.finger(id as u64, Move, at[id]);
        }
        let first = self.random.next(2);
        for id in [first, 1 - first] {
            self.finger(id as u64, End, at[id]);
        }
    }

    /// Move something, or resize it by a handle, a few times and also far beyond the page.
    fn take(&mut self) {
        self.app.commit_text_edit();
        let items = &self.app.current_page().items;
        if items.is_empty() {
            return;
        }
        let item = &items[self.random.next(items.len())];
        if self.app.selection.is_empty() && !item.is_locked() {
            self.app.selection = item.id().map(String::from).into_iter().collect();
        }
        for _ in 0..3 {
            let Some(b) = self.app.selection_bounds() else {
                return;
            };
            let b = self.app.frame_of(&self.app.selected_items(), b);
            let (_, x, y) = crate::state::handles(b)[self.random.next(8)];
            let inside = (b.x + b.w / 2., b.y + b.h / 2.);
            let from = [(x, y), inside][self.random.next(2)];
            let far = [30., 3000.][self.random.next(2)];
            let (dx, dy) = (self.random.within(-far, far), self.random.within(-far, far));
            let free = self.random.next(2) == 0;
            let how = format!("take {from:?} of {b:?} by {dx}, {dy}, {free}");
            self.log.push(how);
            if self.app.start_drag(from, 1.) {
                let drag = self.app.drag.as_mut().unwrap();
                drag.to = (from.0 + f64::from(dx), from.1 + f64::from(dy));
                (drag.free, drag.moved) = (free, true);
                self.app.finish_drag();
            }
        }
        let page = serde_json::to_string(self.app.current_page()).unwrap();
        freeink_core::validate_page(&page).expect("a page that opens again");
    }

    fn step(&mut self) {
        use Modifiers as M;
        match self.random.next(37) {
            0..=8 => self.draw(),
            9 => self.pinch(),
            10..=12 => {
                let pos = self.place();
                let right = self.random.next(6) == 0;
                self.log.push(format!("click {pos:?} right {right}"));
                let button = if right {
                    PointerButton::Secondary
                } else {
                    PointerButton::Primary
                };
                self.button(pos, true, button);
                self.button(pos, false, button);
            }
            13..=16 => {
                let keys = [
                    Key::P,
                    Key::K,
                    Key::H,
                    Key::E,
                    Key::L,
                    Key::L,
                    Key::S,
                    Key::T,
                    Key::V,
                    Key::Delete,
                    Key::Escape,
                    Key::Home,
                    Key::End,
                    Key::PageDown,
                    Key::PageUp,
                    Key::Enter,
                    Key::Tab,
                    Key::Backspace,
                    Key::OpenBracket,
                    Key::CloseBracket,
                ];
                let key = keys[self.random.next(keys.len())];
                let shift = self.random.next(4) == 0;
                self.press(key, if shift { M::SHIFT } else { M::NONE });
            }
            17..=21 => {
                let keys = [
                    (Key::Z, M::COMMAND),
                    (Key::Z, M::COMMAND),
                    (Key::Z, M::COMMAND | M::SHIFT),
                    (Key::Y, M::COMMAND),
                    (Key::A, M::COMMAND),
                    (Key::D, M::COMMAND),
                    (Key::Plus, M::COMMAND),
                    (Key::Minus, M::COMMAND),
                    (Key::Num0, M::COMMAND),
                    (Key::Enter, M::COMMAND),
                    (Key::N, M::COMMAND),
                ];
                let (key, modifiers) = keys[self.random.next(keys.len())];
                self.press(key, modifiers);
            }
            22 => {
                self.log.push("type".into());
                self.show(vec![Event::Text("Tiếng Việt ".into())], M::NONE);
            }
            23 | 24 => {
                let delta = vec2(
                    self.random.within(-200., 200.),
                    self.random.within(-900., 900.),
                );
                let modifiers = if self.random.next(3) == 0 {
                    M::COMMAND
                } else {
                    M::NONE
                };
                self.log.push(format!("wheel {delta:?} {modifiers:?}"));
                let unit = egui::MouseWheelUnit::Point;
                let wheel = Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                };
                self.show(vec![wheel], modifiers);
            }
            25 => {
                let size = self.random.next(300) + 1;
                let height = [1, 40, 40, 2000][self.random.next(4)];
                self.log.push(format!("picture {size} x {height}"));
                let pixels = vec![90; size * height * 4];
                let picture = import_image_rgba(size, height, pixels).unwrap();
                self.app.insert_image(picture);
                self.take();
            }
            26 => {
                self.size = vec2(
                    self.random.within(760., 1600.),
                    self.random.within(440., 1000.),
                );
                self.log.push(format!("window {:?}", self.size));
                self.show(vec![], M::NONE);
            }
            27 => {
                let n = self.app.notes.len();
                match self.random.next(4) {
                    0 if n > 3 => {
                        let i = self.random.next(n);
                        self.log.push(format!("delete note {i} of {n}"));
                        self.app.delete_note(i);
                    }
                    1 => {
                        self.log.push("new note".into());
                        self.app.create_note("new".into(), PageTemplate::Dots);
                    }
                    _ => {
                        let i = self.random.next(n);
                        self.log.push(format!("open note {i} of {n}"));
                        self.app.switch_note(i);
                    }
                }
            }
            29 | 30 => {
                let action = self.random.next(7);
                self.log.push(format!("page action {action}"));
                match action {
                    0 => self.app.duplicate_page(),
                    1 => self.app.clear_page(),
                    2 => self.app.delete_page(),
                    3 => self.copied = self.app.selected_items(),
                    4 | 5 => self.app.paste_items(&self.copied),
                    _ => self.app.push_history(), // nothing changes after it
                }
            }
            28 => {
                self.log.push("ruler, color, width".into());
                self.app.ruler = !self.app.ruler;
                self.app.width = f64::from(self.random.within(1., 24.));
                self.app.eraser_width = f64::from(self.random.within(2., 100.));
                self.app.pressure = !self.app.pressure;
            }
            31 => self.take(),
            32 => {
                self.log.push("long text".into());
                self.press(Key::T, M::NONE);
                self.app.width = 96.;
                let pos = self.place();
                self.button(pos, true, PointerButton::Primary);
                self.button(pos, false, PointerButton::Primary);
                self.show(vec![Event::Paste("một dòng\n".repeat(170))], M::NONE);
                self.press(Key::Enter, M::COMMAND);
                let last = self.app.current_page().items.last();
                let id = last.and_then(|it| it.id()).map(String::from);
                self.app.selection = id.into_iter().collect();
                self.take();
            }
            33 => self.restart(),
            34 => {
                self.log.push("undo and redo, several".into());
                for _ in 0..self.random.next(8) {
                    self.app.undo();
                }
                for _ in 0..self.random.next(8) {
                    self.app.redo();
                }
            }
            35 => {
                self.log.push("change a text".into());
                let texts = self.app.current_page().items.iter();
                let texts = texts.filter(|it| matches!(***it, Item::Text { .. }));
                let places: Vec<_> = texts.map(|it| self.app.bounds(it)).collect();
                if !places.is_empty() {
                    let b = places[self.random.next(places.len())];
                    let ctx = self.ctx.clone();
                    self.app.open_text_box(&ctx, b.x + 6., b.y + 6.);
                    let what = [" thêm", "\n\n", "x\u{85}ع", "\u{2029}", "🇻🇳 ∫"];
                    let what = what[self.random.next(what.len())];
                    self.show(vec![Event::Paste(what.into())], M::NONE);
                }
            }
            _ => {
                self.log.push("layers".into());
                if !self.app.selection.is_empty() {
                    let front = self.random.next(2) == 0;
                    self.app.layer_selection(front);
                }
            }
        }
        // These windows lead to windows of the system.
        self.app.export_modal.open = false;
        self.app.backup.dialog_open = false;
        self.show(vec![], M::NONE);
    }

    fn open_pdf(&mut self) {
        let mut pages = vec![Page::new(PageTemplate::Dots); 3];
        pages[1].items = self.app.current_page().items.clone();
        let text = self.app.resources.text.get_mut();
        let pdf = freeink_io::create_vector_pdf(&pages, text, Default::default()).unwrap();
        let path = std::env::temp_dir().join(format!("freeink-monkey-{}.pdf", new_id()));
        std::fs::write(&path, pdf).unwrap();
        self.app.import_path(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(self.app.current_page().pdf.is_some());
    }

    fn tell(&self, seed: u64) {
        let from = self.log.len().saturating_sub(25);
        eprintln!("Seed {seed}, step {}. The last ones:", self.log.len());
        eprintln!("{}", self.log[from..].join("\n"));
    }

    /// Sends and gets all changes.
    fn look(&mut self) {
        self.app.commit_text_edit();
        self.app.save_pending();
        self.wait();
        self.app.cloud.hurry();
        self.show(vec![], Modifiers::NONE);
        self.wait();
        assert!(
            !self.app.cloud.has_failed(),
            "{:?}",
            self.app.cloud.problems
        );
    }

    fn wait(&mut self) {
        while self.app.cloud.is_working() {
            self.show(vec![], Modifiers::NONE);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Every note that went to the cloud.
    fn all(&self) -> std::collections::BTreeMap<String, Value> {
        let notes = 0..self.app.notes.len();
        let notes = notes.map(|i| self.app.complete_note(i).unwrap());
        let notes = notes.filter(|n| !n.title.starts_with("Welcome"));
        notes
            .map(|n| (n.id.clone().unwrap(), content(&n)))
            .collect()
    }

    /// The app ends without a warning, right after it saved.
    fn restart(&mut self) {
        self.log.push("restart".into());
        self.show(vec![], Modifiers::NONE); // the open note was shown
        self.app.save_pending();
        assert_eq!(self.app.save_error, None);
        let (open, count) = (self.app.current_note().id.clone(), self.app.notes.len());
        let typed = self
            .app
            .text_edit
            .as_ref()
            .map(|t| t.text.trim().to_string());
        self.app.cloud.crash();
        let store = std::mem::replace(&mut self.app.store, Err("gone".into()));
        self.app = FreeInkApp::with_store(store.map_err(freeink_io::IoError::Invalid), vec![]);
        self.ctx = egui::Context::default();
        crate::ui::configure(&self.ctx, &self.app.resources);
        assert_eq!(self.app.current_note().id, open);
        // Another computer may just have made or deleted one.
        assert!(self.app.notes.len() == count || self.app.cloud.is_on());
        let mut texts = self.app.current_note().pages.iter().flat_map(|p| &p.items);
        if let Some(typed) = typed.filter(|t| !t.is_empty()) {
            let has = |it: &std::sync::Arc<Item>| matches!(&**it, Item::Text { text, .. } if text.trim() == typed);
            assert!(texts.any(has), "text that was being typed");
        }
    }

    fn check(&mut self) {
        let app = &mut self.app;
        let pages = app.current_note().pages.len();
        assert!(app.current_page_idx < pages);
        assert!(app.drawing.is_none(), "a lifted pointer ends every gesture");
        for note in &app.notes {
            let ids: Vec<_> = note.pages.iter().flat_map(|p| &p.items).collect();
            let unique: std::collections::HashSet<_> = ids.iter().map(|it| it.id()).collect();
            assert_eq!(ids.len(), unique.len(), "every item has its own id");
        }

        // What is on the screen is what a new drawing of the page would show.
        app.commit_text_edit();
        self.show(vec![], Modifiers::NONE);
        let idx = self.app.current_page_idx;
        while self.app.views[&idx].waiting {
            std::thread::sleep(std::time::Duration::from_millis(5)); // a PDF page is being drawn
            self.show(vec![], Modifiers::NONE);
        }
        let app = &mut self.app;
        let page = app.current_page().clone();
        let view = app.views.get_mut(&idx).unwrap();
        let shown = view.surface.dry.clone();
        let resources = &mut app.resources;
        view.surface.rebuild_dry(&page, resources, true);
        let bytes = shown.data().iter().zip(view.surface.dry.data());
        let wrong = |shade| {
            bytes
                .clone()
                .filter(|(a, b)| a.abs_diff(**b) > shade)
                .count()
        };
        // Many strokes are drawn in bands, where the edges of a few curves differ by a shade.
        let few = if page.items.len() < 12 { 0 } else { 1000 };
        let wrong = wrong(80) + wrong(2).saturating_sub(few);
        assert_eq!(wrong, 0, "bytes of the page picture are out of date");

        // From here on, no other thread writes into the library.
        self.wait();
        let app = &mut self.app;

        // Undo and redo lead back to the same note.
        let now = content(app.current_note());
        if app.history.can_undo() {
            app.undo();
            app.redo();
            assert!(content(app.current_note()) == now, "undo and redo");
        }

        // Saved notes are the same in the library and in a file.
        app.save_pending();
        assert_eq!(app.save_error, None);
        let saved = app.store.as_ref().unwrap().load_all().unwrap();
        assert_eq!((saved.skipped, saved.notes.len()), (0, app.notes.len()));
        for (note, _) in &saved.notes {
            let idx = app.notes.iter().position(|n| n.id == note.id).unwrap();
            let open = app.complete_note(idx).unwrap();
            assert!(content(note) == content(&open), "the library");
        }
        let path = std::env::temp_dir().join(format!("freeink-monkey-{}.freeink", new_id()));
        save_note_file(&path, app.current_note()).unwrap();
        let file = load_freeink_file(&path);
        std::fs::remove_file(&path).unwrap();
        let ValidatedBackup::Note(file) = file.unwrap() else {
            panic!("not a note");
        };
        assert!(content(&file) == now, "the .freeink file");
        let options = freeink_io::PdfExportOptions {
            include_background: true,
        };
        let text = app.resources.text.get_mut();
        freeink_io::create_vector_pdf(&page_of(&file, idx), text, options).unwrap();
    }
}

fn page_of(note: &Note, idx: usize) -> Vec<Page> {
    vec![note.pages[idx].clone()]
}

#[test]
fn random_use_neither_fails_nor_loses_anything() {
    use_at_random(false);
}

#[test]
fn random_use_of_a_pdf_neither_fails_nor_loses_anything() {
    use_at_random(true);
}

fn use_at_random(on_pdf: bool) {
    let seeds = std::env::var("FREEINK_MONKEY").unwrap_or("1-1".into());
    let (first, last) = seeds.split_once('-').expect("such as 1-100");
    for seed in first.parse::<u64>().unwrap()..=last.parse().unwrap() {
        let mut monkey = Monkey::new(app(), seed);
        if on_pdf {
            monkey.open_pdf();
        }
        monkey.show(vec![], Modifiers::NONE);
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for step in 1..=300 {
                monkey.step();
                if step % 50 == 0 {
                    monkey.check();
                }
            }
        }));
        if let Err(problem) = done {
            monkey.tell(seed);
            std::panic::resume_unwind(problem);
        }
    }
}

/// With a server between them, see `state/cloud/tests.rs`. They write while changes come and go.
#[test]
fn random_use_on_two_computers_ends_with_the_same_notes() {
    let seeds = std::env::var("FREEINK_MONKEY").unwrap_or("1-2".into());
    let (first, last) = seeds.split_once('-').expect("such as 1-100");
    for seed in first.parse::<u64>().unwrap()..=last.parse().unwrap() {
        let Some((_server, computers)) = crate::state::cloud_tests::two_computers() else {
            return;
        };
        let folders = computers.each_ref().map(|c| c.folder.clone());
        let mut n = 0;
        let mut both = folders.map(|folder| {
            n += 1;
            Monkey::new(crate::state::cloud_tests::open(&folder), 2 * seed + n)
        });
        if seed % 2 == 0 {
            both[0].open_pdf();
        }
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            both.iter_mut()
                .for_each(|m| m.show(vec![], Modifiers::NONE));
            for step in 1..=200 {
                for monkey in &mut both {
                    monkey.step();
                    if monkey.random.next(6) == 0 {
                        monkey.log.push("look for changes".into());
                        monkey.app.cloud.hurry();
                    }
                    if step % 50 == 0 {
                        monkey.look();
                        monkey.check();
                    }
                }
            }
            for round in 0..6 {
                both[round % 2].look();
            }
            let [first, second] = both.each_ref().map(Monkey::all);
            assert!(first == second, "both computers");
        }));
        if let Err(problem) = done {
            both.iter().for_each(|monkey| monkey.tell(seed));
            std::panic::resume_unwind(problem);
        }
    }
}
