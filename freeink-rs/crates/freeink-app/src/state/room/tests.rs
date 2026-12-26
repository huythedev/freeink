//! Making room on PDF pages, in a made-up exam and in the PDFs of a folder.

use super::*;
use crate::state::tests::app;
use crate::state::{new_id, TextEditSession};
use freeink_core::{Note, PageTemplate, PdfPage, PAGE_W};
use freeink_ink::RawSample;
use freeink_io::{create_vector_pdf, import_pdf_file, PdfExportOptions};
use freeink_render::{render_page, ExportBackground};
use std::path::PathBuf;

fn text(x: f64, y: f64, text: &str) -> Arc<Item> {
    Arc::new(Item::Text {
        id: Some(new_id()),
        text: text.into(),
        x,
        y,
        w: 600.0,
        size: 20.0,
        weight: 400,
        font: String::new(),
        color: "#000000".into(),
        erasures: Vec::new(),
    })
}

/// A PDF with questions at 100, 200, … 900, and a page number.
fn exam(app: &mut FreeInkApp) -> PathBuf {
    let mut page = Page::new(PageTemplate::Blank);
    for n in 1..=9 {
        let question = format!("Question {n}: what is {n} and {n}?");
        page.items.push(text(90.0, f64::from(n) * 100.0, &question));
    }
    page.items.push(text(400.0, 1015.0, "7"));
    let engine = app.resources.text.get_mut();
    let options = PdfExportOptions {
        include_background: false,
    };
    let pdf = create_vector_pdf(&[page], engine, options).unwrap();
    let path = std::env::temp_dir().join(format!("freeink-room-{}.pdf", new_id()));
    std::fs::write(&path, pdf).unwrap();
    path
}

pub fn open(app: &mut FreeInkApp) {
    let path = exam(app);
    let note = import_pdf_file(&path, "").unwrap();
    std::fs::remove_file(path).unwrap();
    app.add_note(note);
}

fn click(app: &mut FreeInkApp, x: f64, y: f64) {
    app.open_text_box(&egui::Context::default(), x, y);
}

fn shown(app: &FreeInkApp) -> Vec<Vec<PdfPart>> {
    let pages = &app.current_note().pages;
    parts(pages).into_iter().map(<[_]>::to_vec).collect()
}

/// Where the row of the original page is now.
fn place(app: &FreeInkApp, row: f64) -> (usize, f64) {
    let shown = shown(app);
    let shown: Vec<_> = shown.iter().map(Vec::as_slice).collect();
    shown_place(&shown, 400.0, row, None).unwrap()
}

fn typing(app: &FreeInkApp) -> &TextEditSession {
    app.text_edit.as_ref().unwrap()
}

#[test]
fn enter_makes_room_and_ink_moves_with_its_text() {
    let mut app = app();
    open(&mut app);
    let ink = |y: f64| text(500.0, y, "ink");
    let page = app.current_page_mut();
    page.items = vec![ink(200.0), ink(300.0), ink(1015.0)];
    let before = app.snapshot().pages;
    click(&mut app, 300.0, 212.0);
    assert_eq!((typing(&app).x, app.current_note().pages.len()), (300.0, 1));
    for _ in 0..3 {
        app.add_room_line();
    }
    let room = 3.0 * ROOM_LINE;
    assert_eq!(place(&app, 212.0), (0, 212.0));
    assert_eq!(place(&app, 312.0), (0, 312.0 + room));
    assert_eq!(place(&app, 1027.0), (0, 1027.0), "the page number stays");
    let items = |app: &FreeInkApp, page: usize| -> Vec<f64> {
        let page = &app.current_note().pages[page];
        page.items.iter().map(|i| app.bounds(i).y).collect()
    };
    let [first, second, last] = [200.0, 300.0, 1015.0].map(|y| app.bounds(&ink(y)).y);
    assert_eq!(items(&app, 0), [first, second + room, last]);
    // The caret is in the third line, at the left of the text.
    let caret = typing(&app);
    assert!((80.0..100.0).contains(&caret.x), "{}", caret.x);
    assert!((212.0 + 2.0 * ROOM_LINE..212.0 + 4.0 * ROOM_LINE).contains(&caret.y));

    // Ink in the room stays with its line, and that line is not taken away.
    app.commit_text_edit();
    app.current_page_mut()
        .items
        .push(ink(212.0 + 2.1 * ROOM_LINE));
    click(&mut app, 300.0, 212.0 + 3.0 * ROOM_LINE);
    let more = app.current_page().items.last().unwrap().clone();
    for _ in 0..20 {
        app.add_room_line();
    }
    assert_eq!(app.current_note().pages.len(), 2);
    assert_eq!(app.current_note().pages[0].items.last().unwrap(), &more);
    assert_eq!(place(&app, 912.0).0, 1);
    for _ in 0..40 {
        app.remove_room_line(true);
    }
    assert_eq!(app.current_note().pages.len(), 1, "back on one page");
    assert_eq!(app.current_page().items.len(), 4);
    assert_eq!(
        place(&app, 312.0),
        (0, 312.0 + 2.0 * ROOM_LINE),
        "the line with ink stays"
    );

    // Every visit of the caret is one step.
    app.undo();
    app.undo();
    let after = app.snapshot().pages;
    assert!(before
        .iter()
        .zip(&after)
        .all(|(a, b)| a.pdf == b.pdf && a.items.len() == b.items.len()));
    assert_eq!(items(&app, 0), [first, second, last]);
}

#[test]
fn ink_behind_the_text_moves_too_and_rooms_do_not_mix() {
    let mut app = app();
    open(&mut app);
    click(&mut app, 300.0, 812.0);
    for _ in 0..4 {
        app.add_room_line();
    }
    // Question 9 is on an extra page now, with empty paper behind it.
    assert_eq!(app.current_note().pages.len(), 2);
    let (page, y) = place(&app, 912.0);
    assert_eq!(page, 1);
    app.commit_text_edit();
    app.go_to_page(1);
    let ink = text(300.0, y + 200.0, "ink");
    let at = app.bounds(&ink).y;
    app.current_page_mut().items.push(ink);
    click(&mut app, 300.0, y);
    app.add_room_line();
    assert_eq!(app.bounds(&app.current_page().items[0]).y, at + ROOM_LINE);
    // Another room, above both.
    app.commit_text_edit();
    app.go_to_page(0);
    click(&mut app, 300.0, 112.0);
    app.add_room_line();
    let made = rooms(&parts(&app.current_note().pages));
    assert_eq!(made.len(), 3);
    // The arrows go through lines and rooms.
    app.move_room_caret(false);
    app.move_room_caret(false);
    assert_eq!(app.current_page_idx, 0);
    for _ in 0..30 {
        app.move_room_caret(true);
    }
    assert_eq!(app.current_page_idx, 1);
    // Saved and opened again it is the same.
    app.commit_text_edit();
    app.persist_current_note();
    let kept = shown(&app);
    let store = app.store.as_ref().unwrap();
    let note: Note = store.load_all().unwrap().notes.remove(0).0;
    let saved: Vec<_> = note.pages.iter().map(|p| p.pdf.clone().unwrap()).collect();
    assert_eq!(
        saved
            .iter()
            .map(|p: &PdfPage| p.parts.clone())
            .collect::<Vec<_>>(),
        kept
    );
    assert!(kept.iter().flatten().all(|p| p.right <= PAGE_W));
}

#[test]
fn delete_and_backspace_take_empty_lines_away_wherever_the_caret_is() {
    let mut app = app();
    open(&mut app);
    let lines = |app: &FreeInkApp| (place(app, 312.0).1 - 312.0) / ROOM_LINE;
    click(&mut app, 300.0, 212.0);
    for _ in 0..6 {
        app.add_room_line();
    }
    // On the text above, Delete takes the lines below.
    app.commit_text_edit();
    click(&mut app, 300.0, 212.0);
    app.remove_room_line(true);
    assert_eq!(lines(&app), 6.0, "a held key does not go on above");
    app.delete_room_line();
    assert_eq!(lines(&app), 5.0);
    // On an empty line it takes that one, and the caret stays until it is the last.
    app.move_room_caret(true);
    app.move_room_caret(true);
    let y = typing(&app).y;
    app.delete_room_line();
    assert_eq!((lines(&app), typing(&app).y), (4.0, y));
    // On the text below, Backspace takes the lines above.
    app.commit_text_edit();
    click(&mut app, 300.0, 312.0 + 4.0 * ROOM_LINE);
    app.remove_room_line(false);
    assert_eq!(lines(&app), 3.0);
    let on_line = |app: &FreeInkApp| (typing(app).y - place(app, 300.0).1).abs() < 15.0;
    assert!(on_line(&app), "the caret goes up with its text");
    for _ in 0..9 {
        app.remove_room_line(false);
    }
    assert_eq!(app.current_page().pdf.as_ref().unwrap().parts, []);
}

#[test]
fn a_page_without_a_pdf_has_no_room() {
    let mut app = app();
    click(&mut app, 300.0, 300.0);
    assert!(typing(&app).room.is_none());
    app.add_room_line();
    assert_eq!(app.current_note().pages.len(), 1);
}

/// The pixels that differ between the pages of the open note and those of its export, in 1000.
fn differences(app: &mut FreeInkApp) -> Vec<usize> {
    let pages = app.current_note().pages.clone();
    let options = PdfExportOptions {
        include_background: true,
    };
    let pdf = create_vector_pdf(&pages, app.resources.text.get_mut(), options).unwrap();
    let path = std::env::temp_dir().join(format!("freeink-room-{}.pdf", new_id()));
    std::fs::write(&path, pdf).unwrap();
    let exported = import_pdf_file(&path, "").unwrap();
    if let Ok(folder) = std::env::var("FREEINK_KEEP") {
        let name = app.current_note().title.clone();
        std::fs::copy(&path, format!("{folder}/{name}.pdf")).unwrap();
    }
    std::fs::remove_file(path).unwrap();
    assert_eq!(exported.pages.len(), pages.len());
    let both = pages.iter().zip(&exported.pages);
    both.map(|(page, exported)| {
        // Cuts are at half units: whole dots at this size.
        let mut picture = |page: &Page| {
            render_page(page, 2.0, ExportBackground::White, &mut app.resources).unwrap()
        };
        let (a, b) = (picture(page), picture(exported));
        if let Ok(folder) = std::env::var("FREEINK_KEEP") {
            let name = new_id();
            a.save_png(format!("{folder}/{name}-screen.png")).unwrap();
            b.save_png(format!("{folder}/{name}-file.png")).unwrap();
        }
        let pixels = a.data().chunks(4).zip(b.data().chunks(4));
        let far = pixels.filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 60));
        far.count() * 1000 / (a.width() * a.height()) as usize
    })
    .collect()
}

#[test]
fn an_exported_page_shows_the_same_room() {
    let mut app = app();
    open(&mut app);
    click(&mut app, 300.0, 512.0);
    for _ in 0..6 {
        app.add_room_line();
    }
    app.commit_text_edit();
    app.current_page_mut().items.push(text(200.0, 580.0, "ink"));
    assert_eq!(differences(&mut app), [0, 0]);
}

/// `FREEINK_PDFS` names a folder. Its files go through random work.
#[test]
fn room_in_the_pdfs_of_a_folder() {
    let Ok(folder) = std::env::var("FREEINK_PDFS") else {
        return;
    };
    let files = std::fs::read_dir(folder)
        .unwrap()
        .map(|f| f.unwrap().path());
    let mut files: Vec<_> = files
        .filter(|f| f.extension().is_some_and(|e| e == "pdf"))
        .collect();
    files.sort();
    let share = files.len().div_ceil(6);
    std::thread::scope(|scope| {
        for files in files.chunks(share) {
            scope.spawn(move || files.iter().for_each(|f| random_room(f)));
        }
    });
}

fn random_room(path: &std::path::Path) {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let mut app = app();
    let Ok(mut note) = import_pdf_file(path, "") else {
        return println!("{name}: cannot be opened");
    };
    note.pages.truncate(3);
    let before = note.pages.clone();
    app.add_note(note);
    let more = std::env::var("FREEINK_SEED")
        .ok()
        .and_then(|s| s.parse().ok());
    let mut seed = name.bytes().map(u64::from).sum::<u64>() + more.unwrap_or(0);
    let mut random = |end: f64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 40) as f64 / (1u64 << 24) as f64 * end
    };
    let (mut clicks, mut carets, mut slowest_click, mut slowest_line) = (0, 0, 0, 0);
    for _ in 0..10 {
        let last = app.current_note().pages.len() - 1;
        app.go_to_page((random(last as f64 + 1.0) as usize).min(last));
        let height = app.current_page().height();
        let (x, y) = (100.0 + random(600.0), random(height));
        let start = std::time::Instant::now();
        click(&mut app, x, y);
        slowest_click = slowest_click.max(start.elapsed().as_millis());
        clicks += 1;
        carets += usize::from(typing(&app).room.is_some());
        for _ in 0..random(12.0) as usize {
            let start = std::time::Instant::now();
            match random(8.0) as usize {
                0 => app.remove_room_line(true),
                1 => app.move_room_caret(true),
                _ => app.add_room_line(),
            }
            slowest_line = slowest_line.max(start.elapsed().as_millis());
        }
        app.commit_text_edit();
        let (x, y) = (random(700.0), random(height - 30.0));
        app.push_history();
        app.current_page_mut().items.push(text(x, y, "ink"));
    }
    let items: usize = app.current_note().pages.iter().map(|p| p.items.len()).sum();
    assert_eq!(items, 10, "{name}: ink is lost");
    let differ = differences(&mut app);
    // Undoing everything gives the pages back as they came.
    while app.can_undo() {
        app.undo();
    }
    assert!(app.current_note().pages == before, "{name}: undo differs");
    println!("{name}: {carets}/{clicks} carets, click {slowest_click} ms, line {slowest_line} ms, differ {differ:?}");
}

#[test]
fn parts_of_a_line_on_two_pages_have_their_own_ids() {
    let mut app = app();
    open(&mut app);
    let points = (0..90).map(|i| RawSample::new(600.0, 100.0 + f64::from(i) * 10.0, 0.5));
    let line = Item::Stroke {
        id: Some("a".into()),
        ink_version: 2,
        tool: Default::default(),
        color: "#000000".into(),
        width: 3.0,
        smoothing: None,
        points: points.collect(),
        cut: [0.0; 2],
        erasures: Vec::new(),
    };
    app.current_page_mut().items = vec![line.into()];
    let erase = |app: &mut FreeInkApp, y| {
        app.apply_pixel_eraser([500.0, 700.0].map(|x| RawSample::new(x, y, 0.5)).to_vec());
    };
    erase(&mut app, 850.0);
    click(&mut app, 300.0, 812.0);
    for _ in 0..8 {
        app.add_room_line();
    }
    app.commit_text_edit();
    app.go_to_page(0);
    erase(&mut app, 400.0);
    let ids = |page: &Page| -> Vec<_> {
        let items = page.items.iter();
        items.map(|it| it.id().unwrap().to_string()).collect()
    };
    let ids: Vec<_> = app.current_note().pages.iter().map(ids).collect();
    assert_eq!(ids, [vec!["a", "a/2"], vec!["a/1"]]);
}
