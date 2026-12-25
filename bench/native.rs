//! Measures one native version. `run.mjs` puts this file into the source of that version as the
//! test module `state::bench`, without the parts between `@since x` and `@end` that it is too old
//! for. It uses only what every version since 1.1.0 has: input events, frames and the library.
//! Every line it prints is `BENCH {"id", "x", "unit", "value"}`.

use super::*;
use eframe::egui::{pos2, vec2, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect};
use freeink_io::{create_vector_pdf, save_library_backup, save_note_file, PdfExportOptions};
use std::path::PathBuf as File;
use std::time::Instant as Clock;

const SIZE: (f32, f32) = (1420., 920.);

fn tell(id: &str, x: usize, unit: &str, value: f64) {
    println!("BENCH {{\"id\":\"{id}\",\"x\":{x},\"unit\":\"{unit}\",\"value\":{value:.4}}}");
}

fn ms(since: Clock) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

fn at(part: usize, mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all[(all.len() * part / 100).min(all.len() - 1)]
}

/// The same handwriting as `workload.mjs` makes for the web versions: lines of 25 strokes with 40
/// samples each.
pub(crate) fn note(id: &str, pages: usize, strokes: usize) -> Note {
    let r = |v: f64| (v * 100.).round() / 100.;
    let line = (960. / (strokes as f64 / 25.).ceil()).min(60.);
    let stroke = |p: usize, s: usize| {
        let points = (0..40).map(|i| {
            let a = i as f64 / 6.;
            let x = 60. + (s % 25) as f64 * 28. + a * 3.137 + (p % 7) as f64;
            let y = 60. + (s / 25) as f64 * line + (a * 1.7).sin() * line.min(11.3);
            serde_json::json!({"x": r(x), "y": r(y), "p": r(0.5 + (a * 0.7).cos() * 0.21)})
        });
        serde_json::json!({"kind": "stroke", "id": format!("{id}-{p}-{s}"), "inkVersion": 2,
            "tool": "pen", "color": "#262e3a", "width": 3.0, "points": points.collect::<Vec<_>>()})
    };
    let page = |p: usize| {
        let items: Vec<_> = (0..strokes).map(|s| stroke(p, s)).collect();
        serde_json::json!({"id": format!("{id}-{p}"), "template": "ruled", "items": items})
    };
    let pages: Vec<_> = (0..pages).map(page).collect();
    let note = serde_json::json!({"id": id, "title": id, "created": 1_760_000_000_000_i64,
        "modified": 1_760_000_000_000_i64, "pages": pages});
    serde_json::from_value(note).unwrap()
}

struct Bench {
    app: FreeInkApp,
    ctx: egui::Context,
    frame: eframe::Frame,
    time: f64,
}

impl Bench {
    fn new(store: NotebookStore) -> Self {
        let mut app = FreeInkApp::with_store(Ok(store), Vec::new());
        app.sidebar_open = false;
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        // @since 1.5.0
        let wake = ctx.clone();
        app.resources.pdfs.wake = Some(std::sync::Arc::new(move || wake.request_repaint()));
        // @end
        let frame = eframe::Frame::_new_kittest();
        let mut bench = Self { app, ctx, frame, time: 0. };
        bench.show(vec![Event::PointerMoved(pos2(710., 500.))]);
        bench.rest();
        bench
    }

    fn with(notes: &[Note]) -> Self {
        let store = NotebookStore::open_in_memory().unwrap();
        notes.iter().for_each(|n| store.save_note(n, None).unwrap());
        Self::new(store)
    }

    /// One frame on a display with two pixels a point: input, drawing and the shapes for the
    /// graphics card, all of which happen on the thread that also reads the pen.
    fn show_with(&mut self, events: Vec<Event>, modifiers: Modifiers) -> f64 {
        self.time += 1. / 60.;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(SIZE.0, SIZE.1))),
            time: Some(self.time),
            events,
            modifiers,
            max_texture_side: Some(16384),
            ..Default::default()
        };
        let view = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        view.native_pixels_per_point = Some(2.);
        let start = Clock::now();
        let Self { app, ctx, frame, .. } = self;
        let out = ctx.run(input, |ctx| eframe::App::update(app, ctx, frame));
        std::hint::black_box(ctx.tessellate(out.shapes, out.pixels_per_point));
        ms(start)
    }

    fn show(&mut self, events: Vec<Event>) -> f64 {
        self.show_with(events, Modifiers::NONE)
    }

    /// Until nothing is left to draw or to save.
    fn rest(&mut self) {
        std::thread::sleep(std::time::Duration::from_millis(160));
        (0..12).for_each(|_| drop(self.show(vec![])));
        self.app.save_pending();
    }

    /// Where the first page lies on the screen. The bars around it differ between the versions, so
    /// this is read from where a stroke gets to.
    fn corner(&mut self) -> Pos2 {
        let middle = pos2(800., 420.);
        self.gesture(ActiveTool::Pen, |u| middle + vec2(u * 60., u * 10.));
        let item = serde_json::to_value(self.app.current_page().items.last().unwrap()).unwrap();
        let of = |axis: &str| item["points"][0][axis].as_f64().unwrap() as f32;
        let corner = middle - vec2(of("x"), of("y"));
        self.key(Key::Z, false);
        self.rest();
        corner
    }

    fn wheel(&mut self, y: f32) -> f64 {
        self.show(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0., y),
            modifiers: Modifiers::NONE,
        }])
    }

    fn button(&mut self, pos: Pos2, pressed: bool) -> f64 {
        let button = PointerButton::Primary;
        let modifiers = Modifiers::NONE;
        let press = Event::PointerButton { pos, button, pressed, modifiers };
        self.show(vec![Event::PointerMoved(pos), press])
    }

    /// Down, 40 frames with 4 samples each along `path` from 0 to 1, up: times of the moves and
    /// of the last frame.
    fn gesture(&mut self, tool: ActiveTool, path: impl Fn(f32) -> Pos2) -> (Vec<f64>, f64) {
        self.app.tool = tool;
        self.button(path(0.), true);
        let moves = (0..40).map(|i| {
            let part = |k| path((i * 4 + k) as f32 / 160.);
            let samples = (1..=4).map(|k| Event::PointerMoved(part(k)));
            self.show(samples.collect())
        });
        let moves = moves.collect();
        (moves, self.button(path(1.), false))
    }

    fn key(&mut self, key: Key, shift: bool) -> f64 {
        let modifiers = Modifiers { ctrl: true, command: true, shift, ..Modifiers::NONE };
        let physical_key = None;
        let press = |pressed| Event::Key { key, physical_key, pressed, repeat: false, modifiers };
        let time = self.show_with(vec![press(true)], modifiers);
        time + self.show_with(vec![press(false)], modifiers)
    }

    /// A normal end. Without it newer versions go past the note that they opened last.
    fn close(self) {
        // @since 1.5.2
        self.app.forget_opening();
        // @end
    }

    fn count(&self) -> usize {
        self.app.current_page().items.len()
    }
}

/// The strokes of the first page, at 100 %.
fn on_a_page(strokes: usize, all: bool) {
    let mut b = Bench::with(&[note("a", 3, strokes), note("b", 3, strokes)]);
    let opened = (0..6).map(|i| {
        let _ = b.app.switch_note(i % 2);
        let time = b.show(vec![]);
        b.rest();
        time
    });
    let opened = opened.collect();
    tell("open_page", strokes, "ms", at(50, opened));

    let Pos2 { x: left, y: top } = b.corner();
    let mark = |b: &mut Bench, tool, y: f32| {
        // Along a line of writing, up and down through it.
        b.gesture(tool, |u| pos2(left + 80. + u * 420., top + y + (u * 40.).sin() * 9.))
    };
    let before = b.count();
    let (mut moves, mut ups) = (vec![], vec![]);
    for i in 0..8 {
        let (m, up) = mark(&mut b, ActiveTool::Pen, 90. + i as f32 * 50.);
        moves.extend(m);
        ups.push(up);
    }
    assert_eq!(b.count(), before + 8, "every stroke is there");
    tell("pen_move", strokes, "ms", at(50, moves.clone()));
    tell("pen_move_p95", strokes, "ms", at(95, moves));
    tell("pen_up", strokes, "ms", at(50, ups));
    b.rest();

    let (mut undos, mut redos) = (vec![], vec![]);
    for _ in 0..4 {
        undos.push(b.key(Key::Z, false));
    }
    assert_eq!(b.count(), before + 4, "undo takes four strokes back");
    for _ in 0..4 {
        redos.push(b.key(Key::Z, true));
    }
    assert_eq!(b.count(), before + 8, "redo brings them again");
    tell("undo", strokes, "ms", at(50, undos));
    tell("redo", strokes, "ms", at(50, redos));
    b.rest();

    // One line of writing goes, then comes back.
    let (mut worst, mut ups) = (vec![], vec![]);
    for i in 0..5 {
        let (m, up) = mark(&mut b, ActiveTool::ObjectEraser, 63. + (i % 4) as f32 * 60.);
        worst.push(at(95, m));
        ups.push(up);
        assert!(b.count() < before + 8, "strokes are gone");
        b.rest();
        b.key(Key::Z, false);
        assert_eq!(b.count(), before + 8);
        b.rest();
    }
    tell("erase_strokes", strokes, "ms", at(50, worst));

    let mut ups = vec![];
    for i in 0..5 {
        ups.push(mark(&mut b, ActiveTool::PixelEraser, 63. + (i % 4) as f32 * 60.).1);
        b.rest();
    }
    let gone = b.app.current_page().items.iter().filter(|i| !i.erasures().is_empty());
    assert!(gone.count() > 20, "ink is erased");
    tell("erase_parts", strokes, "ms", at(50, ups));
    (0..5).for_each(|_| drop(b.key(Key::Z, false)));
    b.rest();

    let round = |u: f32| {
        let a = u * std::f32::consts::TAU;
        pos2(left + 260. + a.cos() * 180., top + 250. + a.sin() * 120.)
    };
    let mut picks = vec![];
    for _ in 0..4 {
        // Or the next one would drag what this one selected.
        b.app.selection.clear();
        b.show(vec![]);
        picks.push(b.gesture(ActiveTool::Lasso, round).1);
        assert!(b.app.selection.len() >= strokes / 25, "the lasso caught strokes");
    }
    tell("lasso_select", strokes, "ms", at(50, picks));
    let drag = |u: f32| pos2(left + 260. + u * 90., top + 250. + u * 60.);
    let (moves, up) = b.gesture(ActiveTool::Lasso, drag);
    tell("lasso_move", strokes, "ms", at(50, moves));
    tell("lasso_drop", strokes, "ms", up);
    b.rest();

    if all {
        let mut sharp = vec![];
        for i in 0..5 {
            b.app.set_zoom(if i % 2 == 0 { 1.1 } else { 1. });
            b.show(vec![]);
            std::thread::sleep(std::time::Duration::from_millis(170));
            sharp.push((0..4).map(|_| b.show(vec![])).fold(0., f64::max));
            b.rest();
        }
        tell("zoom_sharp", strokes, "ms", at(50, sharp));
    }
}

fn scrolling() {
    let mut b = Bench::with(&[note("a", 12, 400)]);
    let slow: Vec<f64> = (0..280).map(|_| b.wheel(-40.)).collect();
    assert!(b.app.current_page_idx >= 8, "it scrolled");
    (0..40).for_each(|_| drop(b.wheel(300.)));
    b.rest();
    let late = |limit: f64| slow.iter().filter(|t| **t > limit).count() as f64 / 2.8;
    tell("scroll", 400, "ms", at(50, slow.clone()));
    tell("scroll_p95", 400, "ms", at(95, slow.clone()));
    tell("scroll_worst", 400, "ms", at(100, slow.clone()));
    tell("scroll_late", 400, "%", late(1000. / 60.));
}

fn folder() -> File {
    let folder = std::env::temp_dir().join(format!("freeink-bench-{}", new_id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn size(folder: &std::path::Path) -> f64 {
    let files = std::fs::read_dir(folder).unwrap().flatten();
    files.map(|f| f.metadata().unwrap().len()).sum::<u64>() as f64 / 1e6
}

/// A library on the disk: until its open note is on the screen, one stroke more, its size.
fn library(id: &str, x: usize, notes: Vec<Note>) {
    let folder = folder();
    let path = folder.join("freeink.db");
    let store = NotebookStore::open_path(&path).unwrap();
    notes.iter().for_each(|n| store.save_note(n, None).unwrap());
    drop(store);
    tell(&format!("{id}_size"), x, "MB", size(&folder));
    let opens = (0..3).map(|_| {
        let start = Clock::now();
        let b = Bench::opened(&path);
        let time = ms(start);
        assert_eq!(b.app.notes.len(), notes.len());
        b.close();
        time
    });
    let opens = opens.collect();
    tell(&format!("{id}_open"), x, "ms", at(50, opens));
    let mut b = Bench::opened(&path);
    b.rest();
    let corner = b.corner();
    let mut saves = vec![];
    for i in 0..7 {
        b.gesture(ActiveTool::Pen, |u| corner + vec2(100. + u * 90., 500. + i as f32 * 5.));
        assert!(!b.app.unsaved.is_empty(), "{id} {x} {i} {corner}");
        let start = Clock::now();
        b.app.save_pending();
        saves.push(ms(start));
    }
    tell(&format!("{id}_save"), x, "ms", at(50, saves));
    b.close();
    // @since 1.3.0
    if id == "pages" {
        let start = Clock::now();
        freeink_io::back_up_daily(&path).unwrap();
        tell("daily_backup", x, "ms", ms(start));
        // The library is damaged: the app must come back with the copy.
        std::fs::write(&path, vec![7; 40_000]).unwrap();
        let _ = std::fs::remove_file(folder.join("freeink.db-wal"));
        let start = Clock::now();
        let opened = freeink_io::open_library(&path).unwrap();
        let back = opened.store.load_all().unwrap().notes.len();
        tell("recovery", x, "ms", ms(start));
        assert_eq!(back, notes.len());
    }
    // @end
    std::fs::remove_dir_all(folder).unwrap();
}

impl Bench {
    fn opened(path: &std::path::Path) -> Self {
        let store = NotebookStore::open_path(path).unwrap();
        let mut app = FreeInkApp::with_store(Ok(store), Vec::new());
        app.sidebar_open = false;
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let frame = eframe::Frame::_new_kittest();
        let mut bench = Self { app, ctx, frame, time: 0. };
        bench.show(vec![]);
        bench
    }
}

fn files() {
    let folder = folder();
    let big = note("big", 50, 250);
    let path = folder.join("big.freeink");
    let start = Clock::now();
    save_note_file(&path, &big).unwrap();
    tell("note_save", 50, "ms", ms(start));
    tell("note_size", 50, "MB", std::fs::metadata(&path).unwrap().len() as f64 / 1e6);
    let mut b = Bench::with(&[]);
    let start = Clock::now();
    b.app.import_path(&path);
    b.show(vec![]);
    tell("note_open", 50, "ms", ms(start));
    assert_eq!(b.app.current_note().pages.len(), 50);
    let both = [big.clone(), note("c", 50, 250)];
    let start = Clock::now();
    save_library_backup(&folder.join("all.freeink"), &both).unwrap();
    tell("backup", 100, "ms", ms(start));
    let start = Clock::now();
    b.app.import_path(&folder.join("all.freeink"));
    b.show(vec![]);
    tell("restore", 100, "ms", ms(start));
    b.export("ink_export", &big.pages);
    std::fs::remove_dir_all(folder).unwrap();
}

impl Bench {
    fn export(&mut self, id: &str, pages: &[Page]) {
        let options = PdfExportOptions { include_background: true };
        let start = Clock::now();
        let text = self.app.resources.text.get_mut();
        let pdf = create_vector_pdf(pages, text, options).unwrap();
        tell(id, pages.len(), "ms", ms(start));
        tell(&format!("{id}_size"), pages.len(), "MB", pdf.len() as f64 / 1e6);
        let out = std::env::var("BENCH_OUT").unwrap();
        std::fs::write(format!("{out}/{id}-{}.pdf", pages.len()), pdf).unwrap();
    }

    fn open_document(&mut self, id: &str, path: &str) -> usize {
        let before = self.app.notes.len();
        let start = Clock::now();
        self.app.import_path(std::path::Path::new(path));
        let mut longest = ms(start);
        #[allow(unused_mut)]
        let mut opened = self.app.notes.len() == before + 1;
        // @since 1.7.0
        opened |= self.app.word.is_some();
        // @end
        assert!(opened, "{path} opened");
        loop {
            longest = longest.max(self.show(vec![]));
            // @since 1.5.0
            if self.app.views.get(&0).is_none_or(|v| v.waiting) {
                std::thread::sleep(std::time::Duration::from_micros(500));
                continue;
            }
            // @end
            break;
        }
        // Until the page is there, and how long the app could not answer meanwhile.
        let pages = self.app.current_note().pages.len();
        tell(id, pages, "ms", ms(start));
        tell(&format!("{id}_blocked"), pages, "ms", longest);
        pages
    }
}

fn documents() {
    let given = std::env::var("BENCH_FILES").unwrap();
    for name in ["short", "long"] {
        let mut b = Bench::with(&[]);
        let count = b.open_document("pdf_open", &format!("{given}/{name}.pdf"));
        let frames = (0..200).map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(2));
            b.wheel(-60.)
        });
        let frames = frames.collect();
        tell("pdf_scroll_p95", count, "ms", at(95, frames));
        b.app.go_to_page(0);
        b.rest();
        let corner = b.corner();
        b.gesture(ActiveTool::Pen, |u| corner + vec2(200. + u * 200., 300. + u * 30.));
        let pages = b.app.current_note().pages.clone();
        b.export(&format!("pdf_export_{name}"), &pages);
    }
    let mut b = Bench::with(&[]);
    b.open_document("word_open", &format!("{given}/document.docx"));
    // @since 1.7.0
    let word = b.app.word.as_ref().expect("a Word note");
    let start = Clock::now();
    let file = word.session.save().unwrap();
    tell("word_save", 1, "ms", ms(start));
    std::fs::write(format!("{}/word.docx", std::env::var("BENCH_OUT").unwrap()), file).unwrap();
    // @end
}

#[test]
fn bench() {
    match std::env::var("BENCH_PART").unwrap().as_str() {
        "page" => {
            on_a_page(100, false);
            on_a_page(400, true);
            on_a_page(1600, false);
        }
        "scroll" => scrolling(),
        "library" => {
            for pages in [1, 10, 50, 200] {
                library("pages", pages, vec![note("a", pages, 250)]);
            }
            for count in [1, 10, 50, 200] {
                let notes = (0..count).map(|i| note(&format!("n{i}"), 4, 100));
                library("notes", count, notes.collect());
            }
        }
        "files" => files(),
        "documents" => documents(),
        // A library for the released app.
        "fill" => {
            let path = std::env::var("BENCH_DB").unwrap();
            let store = NotebookStore::open_path(path).unwrap();
            let [notes, pages, strokes] = ["NOTES", "PAGES", "STROKES"]
                .map(|n| std::env::var(format!("BENCH_{n}")).unwrap().parse::<usize>().unwrap());
            for i in 0..notes {
                store.save_note(&note(&format!("n{i}"), pages, strokes), None).unwrap();
            }
        }
        part => panic!("{part}?"),
    }
}
