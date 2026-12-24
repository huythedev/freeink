use freeink_core::{
    ErasureMask, Item, MaskPoint, Note, Page, PageTemplate, ShapeKind, ValidatedBackup,
};
use freeink_ink::{InkTool, RawSample};
use freeink_io::{
    back_up_daily, backups, create_vector_pdf, import_docx_file, import_pdf_file, load_backup,
    load_freeink_file, open_library, sanitize_file_name, save_library_backup, save_note_file,
    NotebookStore, PdfExportOptions,
};
use freeink_render::TextEngine;
use std::io::Write;
use std::sync::Arc;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

#[test]
fn titles_become_valid_file_names() {
    assert_eq!(
        sanitize_file_name("../../evil:name?.pdf", "x"),
        "_.._evil_name_.pdf"
    );
    assert_eq!(sanitize_file_name("", "fallback"), "fallback");
    assert_eq!(sanitize_file_name("Toán 1/2", "x"), "Toán 1_2");
    assert_eq!(sanitize_file_name("con", "x"), "_con");
    assert_eq!(sanitize_file_name("Computer", "x"), "Computer");
}

#[test]
fn sqlite_store_round_trip() {
    let store = NotebookStore::open_in_memory().unwrap();
    let note = Note::welcome("n1".into(), 12345);
    store
        .save_note(&note, Some(std::path::Path::new("/tmp/a.freeink")))
        .unwrap();
    store.set_meta("current_note_id", "n1").unwrap();

    let loaded = store.load_all().unwrap();
    assert_eq!(loaded.notes.len(), 1);
    assert_eq!(loaded.notes[0].0.title, "Welcome to FreeInk");
    assert_eq!(loaded.current_id.as_deref(), Some("n1"));
    assert_eq!(loaded.skipped, 0);

    store.delete_note("n1").unwrap();
    assert!(store.load_all().unwrap().notes.is_empty());
}

#[test]
fn a_damaged_library_is_replaced_by_its_newest_copy() {
    let dir = temp_file("library");
    std::fs::create_dir(&dir).unwrap();
    let library = dir.join("freeink.db");
    let names = |dir: &std::path::Path| {
        let files = std::fs::read_dir(dir).unwrap();
        let mut names: Vec<_> = files
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let pdf = temp_file("in-library.pdf");
    std::fs::write(&pdf, sample_pdf()).unwrap();
    let mut note = import_pdf_file(&pdf, "").unwrap();
    std::fs::remove_file(pdf).unwrap();
    note.pages[0].items.push(stroke(3.0, 9));
    note.ensure_item_ids(|| "id".into());

    // Copied while the library is open. Old copies go, but only once there is a new one.
    let store = open_library(&library).unwrap().store;
    store.save_note(&note, None).unwrap();
    let copies = dir.join("backups");
    std::fs::create_dir(&copies).unwrap();
    for day in ["2020-01-01", "2020-01-02", "2020-01-03", "2020-01-04"] {
        std::fs::write(copies.join(format!("freeink-{day}.db")), "old").unwrap();
    }
    back_up_daily(&library).unwrap();
    assert_eq!(names(&copies).len(), 3);
    assert_eq!(names(&copies)[1], "freeink-2020-01-04.db");
    let copy = backups(&library).remove(0);
    assert_eq!(load_backup(&copy).unwrap(), (vec![note.clone()], 0));
    let written = std::fs::metadata(&copy).unwrap().modified().unwrap();
    back_up_daily(&library).unwrap();
    let after = std::fs::metadata(&copy).unwrap().modified().unwrap();
    assert_eq!(after, written, "once a day");
    drop(store);

    // Damaged in its first bytes, and in the middle.
    let size = std::fs::metadata(&library).unwrap().len() as usize;
    for damage in [0..4096, 4096..size] {
        let mut bytes = std::fs::read(&library).unwrap();
        bytes[damage].fill(7);
        std::fs::write(&library, &bytes).unwrap();
        assert!(back_up_daily(&library).is_err() || backups(&library)[0] == copy);
        let opened = open_library(&library).unwrap();
        let (from, damaged) = opened.replaced.unwrap();
        let damaged = damaged.unwrap();
        assert!(copy.ends_with(format!("freeink-{from}.db")));
        assert_eq!(std::fs::read(damaged.clone()).unwrap(), bytes, "it is kept");
        assert_eq!(opened.library.notes.len(), 1);
        std::fs::remove_file(damaged).unwrap();
        // Only the library itself may stand in the folder now.
        drop(opened.store);
        assert_eq!(names(&dir), ["backups", "freeink.db"]);
    }
    assert!(open_library(&library).unwrap().replaced.is_none());

    // Without a copy, the damaged library stays where it is.
    std::fs::remove_dir_all(&copies).unwrap();
    std::fs::write(&library, "damaged beyond repair, and longer than nothing").unwrap();
    assert!(open_library(&library).is_err());
    assert!(load_backup(&library).is_err());
    assert_eq!(names(&dir), ["freeink.db"]);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The test starts itself a second time, as the program that gets killed while it saves.
#[test]
fn a_killed_program_keeps_every_saved_note() {
    use std::io::{BufRead, BufReader};
    let me = "a_killed_program_keeps_every_saved_note";
    if let Ok(path) = std::env::var("FREEINK_TEST_KILLED") {
        let store = NotebookStore::open_path(path).unwrap();
        let mut note = Note::new("n".into(), "", PageTemplate::Ruled, 0);
        note.pages[0].items = vec![stroke(1.0, 20_000)];
        loop {
            note.modified += 1;
            store.save_note(&note, None).unwrap();
            println!("\nsaved {}", note.modified);
        }
    }
    let path = temp_file("killed.db");
    for round in 1..=5 {
        let mut program = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", me, "--nocapture"])
            .env("FREEINK_TEST_KILLED", &path)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(program.stdout.take().unwrap()).lines();
        let mut saved =
            lines.filter_map(|l| l.unwrap().strip_prefix("saved ")?.parse::<i64>().ok());
        let last = saved.nth(round * 3).unwrap();
        program.kill().unwrap();
        program.wait().unwrap();
        // It may have saved more before it ended.
        let last = saved.last().unwrap_or(last);

        let library = NotebookStore::open_path(&path).unwrap().load_all().unwrap();
        assert_eq!((library.notes.len(), library.skipped), (1, 0));
        assert!(library.notes[0].0.modified >= last);
        let db = rusqlite::Connection::open(&path).unwrap();
        let check = db.query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0));
        assert_eq!(check.unwrap(), "ok");
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_save_writes_only_the_pages_that_changed() {
    let path = temp_file("pages.db");
    let raw = rusqlite::Connection::open(&path).unwrap();
    let store = NotebookStore::open_path(&path).unwrap();
    // A note of FreeInk 1.2, with its pages inside.
    let mut note = Note::new("n".into(), "Old", PageTemplate::Ruled, 1);
    note.pages = (0..4).map(|_| Page::new(PageTemplate::Ruled)).collect();
    for (n, page) in note.pages.iter_mut().enumerate() {
        page.items = vec![stroke(n as f64, 3)];
    }
    note.ensure_item_ids(|| uuid::Uuid::new_v4().to_string());
    let json = serde_json::to_string(&note).unwrap();
    raw.execute(
        "INSERT INTO notes VALUES ('n', 'Old', 1, 1, ?1, NULL)",
        [json],
    )
    .unwrap();
    let load = |store: &NotebookStore| store.load_all().unwrap().notes.remove(0).0;
    assert_eq!(load(&store), note);
    // It gets a new name while it is closed.
    let (mut closed, _) = store.list().unwrap().notes.remove(0);
    assert_eq!(closed.closed, Some((4, PageTemplate::Ruled)));
    assert!(closed.pages.is_empty());
    closed.title = "New name".into();
    note.title = "New name".into();
    store.save_note(&closed, None).unwrap();
    store.open_note(&mut closed).unwrap();
    assert_eq!(closed, note);
    let mut note = closed;
    let reopened = || load(&NotebookStore::open_path(&path).unwrap());
    assert_eq!(reopened(), note);

    // The marks show which pages the next saves write.
    let marks = || -> i64 {
        let marked = "SELECT count(*) FROM pages WHERE json LIKE '{ %'";
        let count = raw.query_row(marked, [], |r| r.get(0)).unwrap();
        raw.execute(
            "UPDATE pages SET json = '{ ' || substr(ltrim(json, '{ '), 1)",
            [],
        )
        .unwrap();
        count
    };
    marks();
    let Item::Stroke { width, .. } = Arc::make_mut(&mut note.pages[1].items[0]) else {
        unreachable!()
    };
    *width = 9.0;
    store.save_note(&note, None).unwrap();
    assert_eq!(marks(), 3, "one page changed");
    assert_eq!(reopened(), note);

    note.pages[3].template = PageTemplate::Dark;
    note.pages.swap(0, 1);
    store.save_note(&note, None).unwrap();
    assert_eq!(marks(), 1, "three pages changed");
    assert_eq!(reopened(), note);

    note.pages.remove(2);
    store.save_note(&note, None).unwrap();
    assert_eq!(reopened(), note);

    // After a start, too, only the changed page is written.
    drop(store);
    let store = NotebookStore::open_path(&path).unwrap();
    let mut note = load(&store);
    marks();
    note.pages[2].items.push(stroke(5.0, 3));
    store.save_note(&note, None).unwrap();
    assert_eq!(marks(), 2);
    raw.execute("UPDATE pages SET json = 'x' WHERE n = 1", [])
        .unwrap();
    assert_eq!(store.load_all().unwrap().skipped, 1, "a damaged page");
    store.delete_note("n").unwrap();
    let left = raw.query_row("SELECT count(*) FROM pages", [], |r| r.get::<_, i64>(0));
    assert_eq!(left.unwrap(), 0);
    drop((raw, store));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn damaged_rows_are_skipped_and_kept() {
    let path = std::env::temp_dir().join(format!("freeink-db-{}.db", uuid::Uuid::new_v4()));
    let store = NotebookStore::open_path(&path).unwrap();
    let mut good = Note::welcome("good".into(), 1);
    std::sync::Arc::make_mut(&mut good.pages[0].items[0]).set_id(None);
    store.save_note(&good, None).unwrap();
    let raw = rusqlite::Connection::open(&path).unwrap();
    for (id, json) in [("broken", "{broken"), ("no-pages", r#"{"pages":[]}"#)] {
        raw.execute(
            "INSERT INTO notes VALUES (?1, 't', 1, 1, ?2, NULL)",
            [id, json],
        )
        .unwrap();
    }
    raw.execute(
        "INSERT INTO notes VALUES ('blob', 't', 1, 1, x'ff', NULL)",
        [],
    )
    .unwrap();

    let loaded = store.load_all().unwrap();
    assert_eq!((loaded.notes.len(), loaded.skipped), (1, 3));
    // One that still has a name is in the list, so that it can be deleted.
    let mut listed = store.list().unwrap();
    assert_eq!((listed.notes.len(), listed.skipped), (2, 2));
    for (note, _) in &mut listed.notes {
        note.title = "New name".into();
        store.save_note(note, None).unwrap();
    }
    assert!(loaded.notes[0].0.pages[0]
        .items
        .iter()
        .all(|i| i.id().is_some()));
    let rows: i64 = raw
        .query_row("SELECT count(*) FROM notes", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 4);
    drop((raw, store));
    let _ = std::fs::remove_file(&path);
}

/// Up to 1.5.0 resizing a picture at the edge of the page could end like this.
#[test]
fn a_note_opens_without_a_picture_that_lost_its_size() {
    let store = NotebookStore::open_in_memory().unwrap();
    let mut note = Note::welcome("n".into(), 1);
    let whole = note.pages[0].items.clone();
    note.pages[0].items.push(std::sync::Arc::new(Item::Image {
        id: Some("lost".into()),
        src: "data:image/png;base64,".into(),
        x: f64::NAN,
        y: f64::NAN,
        w: f64::NAN,
        h: f64::NAN,
        locked: false,
        erasures: Vec::new(),
    }));
    store.save_note(&note, None).unwrap();
    let mut loaded = store.load_all().unwrap();
    assert_eq!((loaded.notes.len(), loaded.skipped), (1, 0));
    assert_eq!(loaded.notes.remove(0).0.pages[0].items, whole);

    // Up to 1.5.1 a picture without a width kept its place, but not the marks of the eraser.
    let mark = |width| ErasureMask {
        width,
        points: vec![MaskPoint { x: 1.0, y: 1.0 }],
        aspect: None,
        even: true,
    };
    let picture = |erasures| Item::Image {
        id: Some("narrow".into()),
        src: "data:image/png;base64,".into(),
        x: 1.0,
        y: 1.0,
        w: 0.0,
        h: 50.0,
        locked: false,
        erasures,
    };
    note.pages[0].items = vec![picture(vec![mark(f64::NAN), mark(20.0)]).into()];
    store.save_note(&note, None).unwrap();
    let mut loaded = store.load_all().unwrap();
    assert_eq!((loaded.notes.len(), loaded.skipped), (1, 0));
    let items = loaded.notes.remove(0).0.pages.remove(0).items;
    assert_eq!(items, [picture(vec![mark(20.0)]).into()]);
}

#[test]
fn a_lost_number_takes_only_its_item_and_a_newer_item_is_not_touched() {
    let path = temp_file("lost.db");
    let store = NotebookStore::open_path(&path).unwrap();
    let mut note = Note::welcome("n".into(), 1);
    note.pages = vec![note.pages[0].clone(); 3];
    store.save_note(&note, None).unwrap();
    let raw = rusqlite::Connection::open(&path).unwrap();
    let put = |item: &str| {
        let good = r#"{"kind":"text","text":"null","x":1.0,"y":1.0}"#;
        let page = format!(r#"{{"template":"dots","items":[{good},{item}]}}"#);
        raw.execute("UPDATE pages SET json = ?1 WHERE n = 1", [&page])
            .unwrap();
        page
    };
    let open = || store.load_all().unwrap().notes.pop().map(|(note, _)| note);
    for lost in [
        r#"{"kind":"stroke","points":[{"x":null,"y":1.0}]}"#,
        r#"{"kind":"shape","x":1.0,"y":1.0,"x2":1.0,"y2":null}"#,
        r#"{"kind":"text","text":"a","x":1.0,"y":null}"#,
        r#"{"kind":"image","src":"","x":1.0,"y":1.0,"w":5.0,"h":null}"#,
    ] {
        put(lost);
        let pages = open().expect(lost).pages;
        assert_eq!((pages.len(), pages[1].items.len()), (3, 1), "{lost}");
    }
    // Only the mark is lost, not the picture.
    put(
        r#"{"kind":"image","src":"","x":1.0,"y":1.0,"w":5.0,"h":5.0,"erasures":[
        {"width":null,"points":[{"x":1.0,"y":1.0}]},{"width":2.0,"points":[{"x":1.0,"y":1.0}]}]}"#,
    );
    let pages = open().unwrap().pages;
    assert_eq!(pages[1].items[1].erasures().len(), 1);

    for newer in [
        r#"{"kind":"sticker","x":null,"y":1.0}"#,
        r#"{"kind":"stroke","tool":"brush","points":[{"x":null,"y":1.0}]}"#,
    ] {
        let page = put(newer);
        assert!(open().is_none(), "{newer}");
        let mut closed = store.list().unwrap().notes.remove(0).0;
        closed.title = "New name".into();
        store.save_note(&closed, None).unwrap();
        let kept = "SELECT json FROM pages WHERE n = 1";
        let kept: String = raw.query_row(kept, [], |row| row.get(0)).unwrap();
        assert_eq!(kept, page);
    }
    drop((raw, store));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn one_odd_note_does_not_stop_the_others_and_is_counted() {
    let dir = temp_file("odd");
    std::fs::create_dir(&dir).unwrap();
    let mut odd = Note::welcome("odd".into(), 1);
    odd.pages[0].items.push(stroke(1e7, 2));
    let good = |i| Note::welcome(format!("good{i}"), 1);
    let notes = [good(1), odd.clone(), good(2)];

    let file = dir.join("all.freeink");
    assert_eq!(save_library_backup(&file, &notes).unwrap(), 1);
    let Ok(ValidatedBackup::LibraryBackup(saved)) = load_freeink_file(&file) else {
        panic!("the backup must open");
    };
    assert_eq!(saved.len(), 2);
    // With no good note there is nothing to save, and the file stays.
    assert!(save_library_backup(&file, std::slice::from_ref(&odd)).is_err());
    assert!(save_library_backup(&file, &[]).is_err());
    assert!(load_freeink_file(&file).is_ok());

    let copy = dir.join("copy.db");
    let store = NotebookStore::open_path(&copy).unwrap();
    for note in &notes {
        store.save_note(note, None).unwrap();
    }
    let mut without_pdf = Note::welcome("pdf".into(), 1);
    without_pdf.pages[0].pdf = Some(freeink_core::PdfPage {
        file: "gone".into(),
        page: 0,
        height: 1000.0,
        parts: Vec::new(),
        data: None,
    });
    store.save_note(&without_pdf, None).unwrap();
    store
        .save_note(&Note::welcome("damaged".into(), 1), None)
        .unwrap();
    let raw = rusqlite::Connection::open(&copy).unwrap();
    raw.execute("UPDATE pages SET json = 'x' WHERE note_id = 'damaged'", [])
        .unwrap();
    let (restored, left_out) = load_backup(&copy).unwrap();
    assert_eq!((restored.len(), left_out), (2, 3));
    raw.execute("DELETE FROM notes WHERE id LIKE 'good%'", [])
        .unwrap();
    assert!(load_backup(&copy).is_err());
    drop((raw, store));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn freeink_single_and_library_backup_round_trip() {
    let dir = std::env::temp_dir().join(format!("freeink-io-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut n1 = Note::welcome("n1".into(), 100);
    let ink = n1.pages[0]
        .items
        .iter_mut()
        .find_map(|it| match Arc::make_mut(it) {
            Item::Stroke { cut, .. } => Some(cut),
            _ => None,
        });
    ink.unwrap()[..].copy_from_slice(&[12.5, 3.0]);
    let n2 = Note::new("n2".into(), "Second", PageTemplate::Graph, 200);

    let single_path = dir.join("single.freeink");
    save_note_file(&single_path, &n1).unwrap();
    match load_freeink_file(&single_path).unwrap() {
        ValidatedBackup::Note(n) => {
            assert_eq!(n.title, "Welcome to FreeInk");
            assert!(n.pages[0].items.iter().all(|i| i.id().is_some()));
            let cuts = n.pages[0].items.iter().filter_map(|it| match &**it {
                Item::Stroke { cut, .. } => Some(*cut),
                _ => None,
            });
            assert_eq!(cuts.collect::<Vec<_>>()[0], [12.5, 3.0]);
        }
        _ => panic!("expected single note"),
    }

    let backup_path = dir.join("backup.freeink");
    save_library_backup(&backup_path, &[n1, n2]).unwrap();
    match load_freeink_file(&backup_path).unwrap() {
        ValidatedBackup::LibraryBackup(notes) => {
            assert_eq!(notes.len(), 2);
            assert!(notes[0].pages[0].items.iter().all(|i| i.id().is_some()));
        }
        _ => panic!("expected library backup"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn vector_pdf_exports_multiply_smask_and_background_toggle() {
    let mut page = Page::new(PageTemplate::Ruled);
    page.items = vec![
        Item::Stroke {
            id: Some("s1".into()),
            ink_version: 2,
            tool: InkTool::Pen,
            color: "#1260a5".into(),
            width: 5.0,
            smoothing: None,
            points: vec![
                RawSample::new(50.0, 100.0, 0.5),
                RawSample::new(200.0, 130.0, 0.7),
            ],
            cut: [0.0; 2],
            erasures: vec![ErasureMask {
                width: 8.0,
                points: vec![MaskPoint { x: 100.0, y: 110.0 }],
                aspect: None,
                even: false,
            }],
        }
        .into(),
        Item::Stroke {
            id: Some("h1".into()),
            ink_version: 2,
            tool: InkTool::Highlighter,
            color: "#f0a829".into(),
            width: 6.0,
            smoothing: None,
            points: vec![
                RawSample::new(50.0, 150.0, 0.5),
                RawSample::new(200.0, 150.0, 0.5),
            ],
            cut: [0.0; 2],
            erasures: Vec::new(),
        }
        .into(),
        Item::Shape {
            id: Some("sh1".into()),
            shape: ShapeKind::Ellipse,
            x: 100.0,
            y: 200.0,
            x2: 260.0,
            y2: 300.0,
            width: 2.0,
            color: "#db464c".into(),
            erasures: Vec::new(),
        }
        .into(),
    ];

    let pdf = create_vector_pdf(
        &[page.clone()],
        &mut TextEngine::new(),
        PdfExportOptions {
            include_background: true,
        },
    )
    .unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4"));
    let text = unpacked(&pdf);
    assert!(text.contains("/BM/Multiply"));
    assert!(text.contains("/SMask"));
    assert!(text.contains("72 0 m 72 1056 l S"));

    let no_bg = create_vector_pdf(
        &[page],
        &mut TextEngine::new(),
        PdfExportOptions {
            include_background: false,
        },
    )
    .unwrap();
    assert!(!unpacked(&no_bg).contains("72 0 m 72 1056 l S"));
}

#[test]
fn docx_importer_extracts_paragraphs_and_headings() {
    let dir = std::env::temp_dir().join(format!("freeink-docx-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let docx_path = dir.join("sample.docx");
    {
        let file = std::fs::File::create(&docx_path).unwrap();
        let mut zip = ZipWriter::new(file);
        zip.start_file("word/document.xml", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(
            br#"<w:document><w:body>
              <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Hello FreeInk</w:t></w:r></w:p>
              <w:p><w:r><w:t>Paragraph body text.</w:t></w:r></w:p>
            </w:body></w:document>"#,
        )
        .unwrap();
        zip.finish().unwrap();
    }
    let (note, _) = import_docx_file(&docx_path, &mut TextEngine::new()).unwrap();
    assert_eq!(note.title, "sample");
    assert_eq!(note.pages[0].items.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// As Word Online and the Vietnamese Word write it: with another name for the main part, and
/// with translated names for the styles.
#[test]
fn docx_pictures_stay_between_their_paragraphs() {
    let path = temp_file("pictures.docx");
    let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
    let png = |w, h| {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(w, h)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        png.into_inner()
    };
    let relation = |id: &str, kind: &str, target: &str| {
        format!(r#"<Relationship Id="{id}" Type="http://x/{kind}" Target="{target}"/>"#)
    };
    let picture = |id: &str, dots: u32| {
        format!(
            r#"<w:drawing><wp:inline><wp:extent cx="{}" cy="1"/><a:blip r:embed="{id}"/></wp:inline></w:drawing>"#,
            dots * 9525
        )
    };
    let document = format!(
        r#"<w:document><w:body>
        <w:p><w:pPr><w:pStyle w:val="u1"/></w:pPr><w:r><w:t>Đầu đề</w:t></w:r></w:p>
        <w:p><w:r><w:t>before</w:t>{}<w:t>after</w:t></w:r></w:p>
        <w:p><w:r><mc:AlternateContent><mc:Choice>{}</mc:Choice><mc:Fallback>{}</mc:Fallback>
          </mc:AlternateContent></w:r></w:p>
        <w:p><w:r><w:pict><v:imagedata r:id="p1"/></w:pict>{}{}</w:r></w:p>
        <w:p><w:r>{}{}</w:r></w:p>
        </w:body></w:document>"#,
        picture("p1", 400),
        picture("p2", 9000),
        picture("p2", 9000),
        picture("emf", 100),
        picture("gone", 100),
        picture("thin", 1),
        picture("flat", 400),
    );
    let main = relation("a", "officeDocument", "/word/document2.xml");
    let parts = [
        relation("s", "styles", "styles.xml"),
        relation("p1", "image", "media/1.png"),
        relation("p2", "image", "/word/media/1.png"),
        relation("emf", "image", "media/2.emf"),
        relation("thin", "image", "media/3.png"),
        relation("flat", "image", "media/4.png"),
    ];
    let styles = r#"<w:styles><w:style w:styleId="Binhthng"><w:name w:val="Normal"/></w:style>
        <w:style w:styleId="u1"><w:name w:val="heading 1"/></w:style></w:styles>"#;
    for (name, content) in [
        ("_rels/.rels", main.as_bytes()),
        ("word/_rels/document2.xml.rels", parts.concat().as_bytes()),
        ("word/document2.xml", document.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/media/1.png", &png(200, 100)),
        ("word/media/2.emf", b"not a picture"),
        ("word/media/3.png", &png(1, 4000)),
        ("word/media/4.png", &png(4000, 1)),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap();
    let (note, missing) = import_docx_file(&path, &mut TextEngine::new()).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(missing, 2);
    let items = note.pages.iter().flat_map(|p| &p.items);
    let seen: Vec<_> = items
        .map(|item| match &**item {
            Item::Text { text, weight, .. } => format!("{text} {weight}"),
            Item::Image { w, h, .. } => format!("{w} x {h}"),
            _ => unreachable!(),
        })
        .collect();
    let expected = [
        "Đầu đề 600",
        "before 400",
        "400 x 200",
        "after 400",
        "706 x 353", // never wider than the page
        "200 x 100",
        "1 x 926", // a line as a picture is never thinner than a saved note may have it
        "400 x 1",
    ];
    assert_eq!(seen, expected);
}

#[test]
fn docx_lists_keep_their_numbers_and_tables_their_rows() {
    let path = temp_file("lists.docx");
    let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
    let level = |i: u32, start: u32, format: &str, text: &str| {
        format!(
            r#"<w:lvl w:ilvl="{i}"><w:start w:val="{start}"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/></w:lvl>"#
        )
    };
    let numbering = format!(
        r#"<w:numbering><w:abstractNum w:abstractNumId="7">{}{}{}</w:abstractNum>
        <w:abstractNum w:abstractNumId="8">{}{}{}</w:abstractNum>
        <w:num w:numId="1"><w:abstractNumId w:val="7"/></w:num>
        <w:num w:numId="2"><w:abstractNumId w:val="7"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num>
        <w:num w:numId="3"><w:abstractNumId w:val="8"/></w:num></w:numbering>"#,
        level(0, 4, "decimal", "%1."),
        level(1, 1, "lowerLetter", "%1.%2)"),
        level(2, 9, "upperRoman", "%3 -"),
        level(0, 1, "bullet", "\u{f0b7}"),
        level(1, 1, "bullet", "–"),
        level(2, 1, "none", ""),
    );
    let in_list = |list: u32, level: u32, text: &str| {
        format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{list}"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let styled = |more: &str, text: &str| {
        format!(
            r#"<w:p><w:pPr><w:pStyle w:val="gach"/>{more}</w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    // Not the order that Word uses, but some programs do.
    let style_last = |more: &str, text: &str| {
        format!(
            r#"<w:p><w:pPr>{more}<w:pStyle w:val="gach"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
        )
    };
    let long = "layout ".repeat(50);
    let old_list =
        r#"<w:pPrChange><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:pPrChange>"#;
    let moved = in_list(1, 0, "").replace("</w:pPr>", "<w:rPr><w:moveFrom/></w:rPr></w:pPr>");
    let body = [
        in_list(1, 0, "four"),
        in_list(1, 1, "a"),
        in_list(1, 1, "b"),
        in_list(1, 2, "nine"),
        in_list(1, 0, ""), // takes the five
        moved,
        in_list(1, 0, "six"),
        in_list(1, 1, "again"),
        in_list(2, 0, "one"),
        in_list(1, 0, "two"),
        in_list(3, 0, "dot"),
        styled("", "dash"),
        styled(r#"<w:numPr><w:numId w:val="0"/></w:numPr>"#, "no list"),
        styled(old_list, "still a dash"),
        style_last(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr>"#, "own list"),
        style_last(r#"<w:numPr><w:numId w:val="0"/></w:numPr>"#, "again no list"),
        in_list(3, 2, "nothing"),
        in_list(99, 0, "unknown"),
        "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc>\
         <w:tc><w:p/></w:tc><w:tc><w:tbl><w:tr><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:tc></w:tr>\
         <w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p><w:r><w:t>after</w:t></w:r></w:p>".into(),
        format!(
            "<w:tbl><w:tr><w:tc>{}{}</w:tc></w:tr></w:tbl>",
            in_list(1, 0, "x"),
            in_list(1, 0, &long)
        ),
    ];
    let document = format!(
        "<w:document><w:body>{}</w:body></w:document>",
        body.concat()
    );
    let styles = r#"<w:styles><w:style w:styleId="gach"><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="3"/></w:numPr></w:pPr></w:style></w:styles>"#;
    let relations = r#"<Relationship Id="n" Type="http://x/numbering" Target="numbering.xml"/><Relationship Id="s" Type="http://x/styles" Target="styles.xml"/>"#;
    for (name, content) in [
        ("word/document.xml", document.as_str()),
        ("word/_rels/document.xml.rels", relations),
        ("word/numbering.xml", numbering.as_str()),
        ("word/styles.xml", styles),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let (note, _) = import_docx_file(&path, &mut TextEngine::new()).unwrap();
    std::fs::remove_file(&path).unwrap();
    let items = note.pages.iter().flat_map(|p| &p.items);
    let seen: Vec<_> = items
        .map(|item| match &**item {
            Item::Text { text, x, .. } => format!("{}{text}", " ".repeat((x - 55.0) as usize / 26)),
            _ => unreachable!(),
        })
        .collect();
    let expected = [
        "4. four",
        " 4.a) a",
        " 4.b) b",
        "  IX - nine",
        "6. six",
        " 6.a) again",
        "1. one",
        "2. two",
        "• dot",
        " – dash",
        "no list",
        " – still a dash",
        "• own list",
        "again no list",
        "  nothing",
        "unknown",
        "A B |  | C",
        "after",
        "3. x",
        &format!("4. {}", long.trim()),
    ];
    assert_eq!(seen, expected);
}

/// Looking for names that are there twice took a minute for a tag like this one.
#[test]
fn docx_formulas_become_text() {
    let run = |text: &str| format!("<m:r><m:rPr/><m:t>{text}</m:t></m:r>");
    let part = |name: &str, inside: &str| format!("<m:{name}>{inside}</m:{name}>");
    let look = |name: &str, value: &str| format!(r#"<m:{name} m:val="{value}"/>"#);
    let e = |text: &str| part("e", &run(text));
    let power = |base: &str, n: &str| part("sSup", &(e(base) + &part("sup", &run(n))));
    let root = part("rad", &(part("deg", "") + &e("x + 1")));
    let fraction = |top: &str, bottom: &str| part("f", &(part("num", top) + &part("den", bottom)));
    let limit = part("limLow", &(e("lim") + &part("lim", &run("x→0"))));
    let sum = [
        part("naryPr", &look("chr", "∑")),
        part("sub", &run("i=1")),
        part("sup", &run("n")),
        e("i"),
    ];
    let lines = part("eqArr", &(e("x+y=1") + &e("x−y=2")));
    let ends = part("dPr", &(look("begChr", "{") + &look("endChr", "")));
    let index = part("sSub", &(e("H") + &part("sub", &run("2"))));
    let deep = "<m:e>".repeat(70_000) + &run("deep") + &"</m:e>".repeat(70_000);
    let half = fraction(&run("1"), &run("2"));
    let power_of = |base: &str, n: &str| part("sSup", &(part("e", base) + &part("sup", &run(n))));
    let root_of = |inside: &str| part("rad", &part("e", inside));
    let bar = part("barPr", &look("pos", "top")) + &e("A");
    let arrow = part("groupChrPr", &look("chr", "→")) + &e("Δ");
    let choice = part("eqArr", &(e("−x, &amp;x&lt;0") + &e("x, &amp;x≥0")));
    let new_line = "<m:r><w:br/></m:r>";
    let was = format!("<w:del>{}</w:del><w:ins>{}</w:ins>", run("2"), run("3"));
    let function =
        |name: &str, inside: &str| part("func", &(part("fName", &run(name)) + &part("e", inside)));
    let before = |sup: &str, sub: &str, text: &str| {
        let small = part("sub", &run(sub)) + &part("sup", &run(sup));
        part("sPre", &(small + &e(text)))
    };
    let third = part("rad", &(part("deg", &run("3")) + &e("x")));
    let bars = "<m:bar><m:e>".repeat(24) + &run("AB") + &"</m:e></m:bar>".repeat(24);
    let word = r#"<m:r><w:t>x</w:t><w:noBreakHyphen/><w:t>1</w:t></m:r>"#;
    let cases = [
        (run("3") + &before("1", "0", "n"), "3 ¹₀n"),
        (before("A", "Z", "X"), "^A_Z X"),
        (part("d", &e("x+1")) + &third, "(x+1) ³√x"),
        (run("x·") + &third, "x·³√x"),
        (
            run("x") + &function("sin", &run("x")) + &function("cos", &run("y")),
            "x sin x cos y",
        ),
        (function("cos²", &half) + &run("/3"), "cos² (1/2)/3"),
        (run("1/") + &half + &run("/3"), "1/(1/2)/3"),
        (half.clone() + &run("!"), "(1/2)!"),
        (bars, "A\u{332}B\u{332}"),
        (word.into(), "x-1"),
        // What would look like other numbers or another formula.
        (run("2") + &half, "2 1/2"),
        (half.clone() + &half + &run("5"), "1/2 1/2 5"),
        (half.clone() + &run("x"), "1/2 x"),
        (half.clone() + &run("(x+1)"), "1/2 (x+1)"),
        (fraction(&run("1"), &run("2x")), "1/(2x)"),
        (power_of(&half, "2"), "(1/2)²"),
        (power_of(&root_of(&run("x")), "2"), "(√x)²"),
        (root_of(&power("x", "2")), "√(x²)"),
        (root_of(&run("2")) + &run("x"), "√2 x"),
        (power_of(&power("x", "2"), "3"), "(x²)³"),
        (power("e", "x") + &run("y"), "e^x y"),
        (run("P(") + &part("bar", &bar) + &run(")"), "P(A\u{305})"),
        (run("A") + &part("groupChr", &arrow) + &run("B"), "A →(Δ) B"),
        (choice, "−x, x<0; x, x≥0"),
        (run("x=1") + new_line + &run("2y=3"), "x=1\n2y=3"),
        (part("sSup", &(e("x") + &part("sup", &was))), "x³"),
        (
            run("y = ") + &power("x", "3") + &run(" − 3x &lt; 1"),
            "y = x³ − 3x < 1",
        ),
        (fraction(&run("a+b"), &run("2")), "(a+b)/2"),
        (fraction(&root, &power("x", "n+1")), "(√(x + 1))/(x^(n+1))"),
        (part("nary", &sum.concat()), "∑_(i=1)^n i"),
        (
            part("func", &(part("fName", &limit) + &e("x"))),
            "lim_(x→0) x",
        ),
        (part("d", &(ends + &part("e", &lines))), "{x+y=1; x−y=2"),
        (index + &run("O"), "H₂O"),
        (part("d", &e("a, b")), "(a, b)"),
        (deep, "deep"),
    ];
    let body = cases.iter().map(|(formula, _)| {
        format!("<w:p><w:r><w:t>Cho </w:t></w:r><m:oMath>{formula}</m:oMath><w:r><w:t> nhé</w:t></w:r></w:p>")
    });
    let path = temp_file("formulas.docx");
    let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.start_file("word/document.xml", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(body.collect::<String>().as_bytes()).unwrap();
    zip.finish().unwrap();
    let (note, _) = import_docx_file(&path, &mut TextEngine::new()).unwrap();
    std::fs::remove_file(&path).unwrap();
    let items = note.pages.iter().flat_map(|p| &p.items);
    let texts = items.map(|item| match &**item {
        Item::Text { text, .. } => text.to_string(),
        _ => String::new(),
    });
    let wanted = cases.iter().map(|(_, text)| format!("Cho {text} nhé"));
    assert_eq!(texts.collect::<Vec<_>>(), wanted.collect::<Vec<_>>());
}

#[test]
fn docx_formulas_keep_their_lines_and_pictures() {
    let run = |text: &str| format!("<m:r><m:t>{text}</m:t></m:r>");
    let formula = |inside: &str| format!("<m:oMath>{inside}</m:oMath>");
    let picture = r#"<m:r><w:drawing><a:blip r:embed="gone"/></w:drawing></m:r>"#;
    let body = [
        "<m:oMathPara>".into(),
        formula(&run("x=1")),
        formula(&(run("y=") + picture)),
        "</m:oMathPara>".into(),
        format!("<w:del>{}</w:del>", formula(&run("old"))),
        "<w:moveFrom><w:r><w:t>moved</w:t></w:r></w:moveFrom>".into(),
    ];
    let path = temp_file("formula-lines.docx");
    let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.start_file("word/document.xml", SimpleFileOptions::default())
        .unwrap();
    // The last one is in no paragraph.
    let body = format!("<w:p>{}</w:p>{}", body.concat(), formula(&run("z=2")));
    zip.write_all(body.as_bytes()).unwrap();
    zip.finish().unwrap();
    let (note, missing) = import_docx_file(&path, &mut TextEngine::new()).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!((note.pages[0].items.len(), missing), (2, 1));
    for (item, wanted) in note.pages[0].items.iter().zip(["x=1\ny=", "z=2"]) {
        assert!(matches!(&**item, Item::Text { text, .. } if text == wanted));
    }
}

#[test]
fn docx_footnotes_follow_the_text() {
    let path = temp_file("footnotes.docx");
    let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
    let relation = |kind: &str, target: &str| {
        format!(r#"<Relationship Id="{target}" Type="http://x/{kind}" Target="{target}.xml"/>"#)
    };
    let note = |kind: &str, id: i32, inside: &str| {
        format!(r#"<w:{kind} w:id="{id}"><w:p><w:r><w:{kind}Ref/>{inside}</w:r></w:p></w:{kind}>"#)
    };
    let named = |kind: &str, id: i32| format!(r#"<w:{kind}Reference w:id="{id}"/>"#);
    let text = |text: &str| format!("<w:t>{text}</w:t>");
    let document = [
        "<w:p><w:r>".into(),
        text("Hai"),
        named("footnote", 7),
        text(", ba"),
        named("endnote", 7),
        text(", hai"),
        named("footnote", 7),
        text(", mất"),
        named("footnote", 99),
        "</w:r></w:p>".into(),
        // Named only in what was deleted.
        format!("<w:p><w:del>{}</w:del></w:p>", named("footnote", 8)),
    ];
    let again = text(" chú &amp; thích") + &named("footnote", 7) + &named("footnote", 9);
    let picture = r#"<a:blip r:embed="p1"/>"#;
    let footnotes = [
        note("footnote", -1, "<w:separator/>"),
        note("footnote", 7, &again) + "<w:footnote/>",
        note("footnote", 8, &text("deleted")),
        note("footnote", 9, picture),
    ];
    let more = "</w:t></w:r></w:p><w:p><w:r><w:t>hai đoạn";
    let endnotes = note("endnote", 7, &text(&format!("cuối{more}")));
    let parts = relation("footnotes", "foot") + &relation("endnotes", "end");
    for (name, content) in [
        ("word/document.xml", document.concat()),
        ("word/_rels/document.xml.rels", parts),
        ("word/foot.xml", footnotes.concat()),
        ("word/end.xml", endnotes),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let (note, missing) = import_docx_file(&path, &mut TextEngine::new()).unwrap();
    std::fs::remove_file(&path).unwrap();
    let texts = note.pages[0].items.iter().map(|item| match &**item {
        Item::Text { text, .. } => text.to_string(),
        _ => String::new(),
    });
    let wanted = [
        "Hai¹, ba², hai¹, mất",
        "¹ chú & thích¹³",
        "² cuối",
        "hai đoạn",
        "³",
    ];
    assert_eq!(
        (texts.collect::<Vec<_>>(), missing),
        (wanted.map(String::from).to_vec(), 1)
    );
}

#[test]
fn a_hostile_docx_does_not_hang_the_import() {
    let path = temp_file("hostile.docx");
    let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = SimpleFileOptions::default();
    zip.start_file("word/document.xml", options).unwrap();
    let attributes: String = (0..100_000).map(|n| format!(" a{n}='1'")).collect();
    let text = "<w:t>Still here</w:t>";
    write!(
        zip,
        "<w:document><w:p><w:pStyle{attributes}/>{text}</w:p></w:document>"
    )
    .unwrap();
    zip.finish().unwrap();
    let start = std::time::Instant::now();
    import_docx_file(&path, &mut TextEngine::new()).unwrap();
    assert!(start.elapsed().as_secs() < 5);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn docx_paragraphs_do_not_overlap_or_leave_the_page() {
    let path = temp_file("long.docx");
    let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.start_file("word/document.xml", SimpleFileOptions::default())
        .unwrap();
    let words = "lorem ipsum dolor ".repeat(8); // a little more than one line
    let long = "sit amet elit ".repeat(500); // more than a page
    let xml = format!(
        "<w:document><w:body><w:p><w:r><w:t>{words}</w:t></w:r></w:p>\
         <w:p><w:r><w:t>one</w:t><w:tab/><w:t>t&#7915; &amp; &lt;b&gt; & c&amp;</w:t><w:br/><w:t>three</w:t></w:r></w:p>\
         <w:p><w:r><w:t>before </w:t><w:txbxContent><w:p><w:r><w:t>box</w:t></w:r></w:p>\
         </w:txbxContent><mc:Fallback><w:p><w:r><w:t>box</w:t></w:r></w:p></mc:Fallback>\
         <w:t>after</w:t></w:r></w:p>\
         <w:p><w:r><w:t>A</w:t><w:sym w:font=\"Wingdings\" w:char=\"F0E0\"/><w:t>B</w:t><w:ptab/>\
         <w:sym w:font=\"Symbol\" w:char=\"F061\"/><w:sym w:font=\"Symbol\" w:char=\"F0FE\"/>\
         <w:sym w:font=\"Arial\" w:char=\"2264\"/><w:sym w:font=\"Webdings\" w:char=\"F021\"/></w:r></w:p>\
         <w:p><w:r><w:t>{long}</w:t></w:r></w:p></w:body></w:document>"
    );
    zip.write_all(xml.as_bytes()).unwrap();
    zip.finish().unwrap();
    let mut engine = TextEngine::new();
    let (note, _) = import_docx_file(&path, &mut engine).unwrap();
    std::fs::remove_file(&path).unwrap();

    let mut texts = Vec::new();
    for page in &note.pages {
        let mut below = 0.0;
        for item in &page.items {
            let Item::Text {
                text,
                y,
                w,
                size,
                weight,
                ..
            } = &**item
            else {
                panic!("only text");
            };
            assert!(*y >= below, "{text:.20} overlaps");
            below = y + engine.height(text, *w, *size, *weight);
            assert!(below < 1000.0, "{text:.20} leaves the page");
            texts.push(text.clone());
        }
    }
    assert_eq!(
        texts[1..6],
        [
            "one từ & <b> & c&\nthree",
            "before",
            "box",
            "after",
            "A→B α⎭≤\u{fffd}"
        ]
    );
    assert_eq!(texts[6..].join(" "), long.trim(), "no words are lost");
    assert!(note.pages.len() > 1);
}

fn temp_file(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{}-{name}", uuid::Uuid::new_v4()))
}

fn stroke(x: f64, points: usize) -> std::sync::Arc<Item> {
    let points = (0..points).map(|i| RawSample::new(x, (i % 1000) as f64 + 0.123, 0.5));
    Item::Stroke {
        id: None,
        ink_version: 2,
        tool: InkTool::Pen,
        color: "#112233".into(),
        width: 3.0,
        smoothing: None,
        points: points.collect(),
        cut: [0.0; 2],
        erasures: Vec::new(),
    }
    .into()
}

#[test]
fn big_files_open_again_and_bad_ones_are_never_written() {
    let path = temp_file("big.freeink");
    let mut note = Note::new("n".into(), "Big", PageTemplate::Ruled, 1);
    note.pages = vec![note.pages[0].clone(); 201];
    note.pages[0].items = vec![stroke(1.0, 1); 20_001];
    save_note_file(&path, &note).unwrap();
    let Ok(ValidatedBackup::Note(back)) = load_freeink_file(&path) else {
        panic!("the note must open");
    };
    assert_eq!(back.pages.len(), 201);
    assert_eq!(back.pages[0].items.len(), 20_001);

    let small = Note::new("n".into(), "Small", PageTemplate::Ruled, 1);
    save_library_backup(&path, &vec![small; 201]).unwrap();
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(
        load_freeink_file(&path).unwrap(),
        ValidatedBackup::LibraryBackup(notes) if notes.len() == 201
    ));

    // A note that would not open again leaves the old file alone.
    note.pages.truncate(1);
    note.pages[0].items = vec![stroke(f64::NAN, 2)];
    assert!(save_note_file(&path, &note).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn pdf_text_keeps_vietnamese_letters() {
    let mut page = Page::new(PageTemplate::Blank);
    page.items.push(
        Item::Text {
            id: None,
            text: "Tiếng Việt: Ghi chú của tôi, đường nước ngữ. Xin chào các bạn, đây là một đoạn dài.\nTie\u{302}\u{301}ng (combined)".into(),
            x: 60.0,
            y: 60.0,
            w: 420.0,
            size: 26.0,
            weight: 400,
            color: "#205090".into(),
            erasures: Vec::new(),
        }
        .into(),
    );
    let mut engine = TextEngine::new();
    let pdf = create_vector_pdf(&[page.clone()], &mut engine, PdfExportOptions::default()).unwrap();
    if let Ok(out) = std::env::var("PDF_OUT") {
        std::fs::write(&out, &pdf).unwrap();
    }
    let pdf = unpacked(&pdf);
    // "ế" (U+1EBF) can be copied and searched.
    assert!(pdf.contains("/Subtype/Type3") && pdf.contains("<1EBF> endbfchar"));
    // Every letter is there, and none is an empty drawing (machines without fonts have none).
    if engine.font_system.db().faces().next().is_some() {
        let clusters = engine.outlines("Tiếng Việt đường", 700.0, 26.0, 400);
        assert_eq!(clusters.len(), 16);
        assert!(clusters
            .iter()
            .all(|c| c.text == " " || !c.outline.is_empty()));
    }
}

/// Everything in a PDF as text, with its drawings.
fn unpacked(pdf: &[u8]) -> String {
    let mut doc = lopdf::Document::load_mem(pdf).unwrap();
    doc.decompress();
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    assert!(pdf.len() < out.len(), "exported files are packed");
    String::from_utf8_lossy(&out).into_owned()
}

/// Three pages of text: plain, turned with an offset crop, and a wide slide.
fn sample_pdf() -> Vec<u8> {
    let mut page = Page::new(PageTemplate::Blank);
    page.items.push(
        Item::Text {
            id: None,
            text: "Original text".into(),
            x: 100.0,
            y: 100.0,
            w: 500.0,
            size: 30.0,
            weight: 400,
            color: "#000000".into(),
            erasures: Vec::new(),
        }
        .into(),
    );
    let pages = vec![page; 3];
    let pdf = create_vector_pdf(&pages, &mut TextEngine::new(), PdfExportOptions::default());
    let mut doc = lopdf::Document::load_mem(&pdf.unwrap()).unwrap();
    let ids: Vec<_> = doc.page_iter().collect();
    let boxed = |v: [i64; 4]| v.map(lopdf::Object::from).to_vec();
    let turned = doc.get_dictionary_mut(ids[1]).unwrap();
    turned.set("CropBox", boxed([50, 100, 450, 700]));
    turned.set("Rotate", 90);
    let slide = doc.get_dictionary_mut(ids[2]).unwrap();
    slide.set("MediaBox", boxed([0, 400, 612, 792]));
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

/// The middle of everything red on a page, as a share of its size.
fn red_spot(page: &Page) -> (f64, f64) {
    let png = freeink_render::render_page_export(
        page,
        1.0,
        freeink_render::ExportBackground::Paper,
        freeink_render::ExportImageFormat::Png,
        &mut freeink_render::RenderResources::new(),
    );
    let img = image::load_from_memory(&png.unwrap()).unwrap().to_rgb8();
    let red = |p: &image::Rgb<u8>| p[0] > 200 && p[1] < 60 && p[2] < 60;
    let spots = img.enumerate_pixels().filter(|(.., p)| red(p));
    let (mut n, mut sx, mut sy) = (0.0, 0.0, 0.0);
    for (x, y, _) in spots {
        (n, sx, sy) = (n + 1.0, sx + f64::from(x), sy + f64::from(y));
    }
    assert!(n > 100.0, "the ink is missing");
    let (w, h) = img.dimensions();
    (sx / n / f64::from(w), sy / n / f64::from(h))
}

#[test]
fn ink_on_an_imported_pdf_is_exported_in_place_over_the_original() {
    let path = temp_file("source.pdf");
    std::fs::write(&path, sample_pdf()).unwrap();
    let mut note = import_pdf_file(&path, "").unwrap();
    let heights: Vec<_> = note.pages.iter().map(|p| p.height().round()).collect();
    assert_eq!(heights, [1056.0, 544.0, 523.0]); // turned: 600 x 400 points
    for page in &mut note.pages {
        let Item::Stroke { mut points, .. } = (*stroke(0.0, 60)).clone() else {
            unreachable!()
        };
        for (i, p) in points.iter_mut().enumerate() {
            (p.x, p.y) = (600.0 + i as f64, 150.0);
        }
        page.items.push(
            Item::Stroke {
                id: None,
                ink_version: 2,
                tool: InkTool::Pen,
                color: "#ff0000".into(),
                width: 20.0,
                smoothing: None,
                points,
                cut: [0.0; 2],
                erasures: Vec::new(),
            }
            .into(),
        );
    }
    // A repeated page and one of our own pages in between, and the turned page left out.
    let own = Page::new(PageTemplate::Ruled);
    let mut mixed = vec![note.pages[2].clone(), own, note.pages[0].clone()];
    mixed.push(note.pages[0].clone());
    mixed[3].items.clear();

    let mut engine = TextEngine::new();
    for (pages, inked) in [(&note.pages, vec![0, 1, 2]), (&mixed, vec![0, 2])] {
        let pdf = create_vector_pdf(pages, &mut engine, PdfExportOptions::default()).unwrap();
        std::fs::write(&path, &pdf).unwrap();
        let again = import_pdf_file(&path, "").unwrap();
        assert_eq!(again.pages.len(), pages.len());
        for i in inked {
            let (want, got) = (red_spot(&pages[i]), red_spot(&again.pages[i]));
            let far = (want.0 - got.0).hypot(want.1 - got.1);
            assert!(far < 0.004, "page {i}: {want:?} became {got:?}");
        }
        let doc = lopdf::Document::load_mem(&pdf).unwrap();
        let source = lopdf::Document::load_mem(&sample_pdf()).unwrap();
        let original = source.get_page_content(source.page_iter().next().unwrap());
        let id = doc.page_iter().nth(if pages.len() == 3 { 0 } else { 3 });
        let content = doc.get_page_content(id.unwrap());
        assert!(
            content.windows(original.len()).any(|w| w == original),
            "the original drawing commands must be unchanged"
        );
    }
    let _ = std::fs::remove_file(&path);
}

/// `sample_pdf` as other programs protect it: with old and new encryption.
#[test]
fn every_export_keeps_the_ink_of_the_exports_before() {
    let path = temp_file("again.pdf");
    let mut engine = TextEngine::new();
    let mut page = Page::new(PageTemplate::Blank);
    page.items.push(stroke(700.0, 100));
    let first = create_vector_pdf(&vec![page; 2], &mut engine, PdfExportOptions::default());
    // Many programs keep one list of drawings for all pages.
    let mut doc = lopdf::Document::load_mem(&first.unwrap()).unwrap();
    let ids: Vec<_> = doc.page_iter().collect();
    let resources = doc.get_dictionary(ids[0]).unwrap().get(b"Resources");
    let mut resources = resources.unwrap().as_dict().unwrap().clone();
    let drawings = doc.add_object(resources.get(b"XObject").unwrap().clone());
    resources.set("XObject", drawings);
    let resources = doc.add_object(resources);
    for id in ids {
        let page = doc.get_dictionary_mut(id).unwrap();
        page.set("Resources", resources);
    }
    doc.save(&path).unwrap();

    // Ink for each round and page, and a copy of the first page without the ink of its round.
    let place = |round: usize, page: usize| (round * 100 + page * 40) as u32;
    for round in 1..=3 {
        let mut pages = import_pdf_file(&path, "").unwrap().pages;
        pages.truncate(2);
        pages.push(pages[0].clone());
        for (i, page) in pages[..2].iter_mut().enumerate() {
            page.items.push(stroke(f64::from(place(round, i)), 100));
        }
        let pdf = create_vector_pdf(&pages, &mut engine, PdfExportOptions::default());
        std::fs::write(&path, pdf.unwrap()).unwrap();
    }
    let shown = import_pdf_file(&path, "").unwrap().pages;
    std::fs::remove_file(&path).unwrap();
    let mut resources = freeink_render::RenderResources::new();
    let paper = freeink_render::ExportBackground::Paper;
    let wanted = [
        vec![place(1, 0), place(2, 0), place(3, 0), 700],
        vec![place(1, 1), place(2, 1), place(3, 1), 700],
        vec![place(1, 0), place(2, 0), 700],
    ];
    for (page, wanted) in shown.iter().zip(wanted) {
        let picture = freeink_render::render_page(page, 1.0, paper, &mut resources).unwrap();
        let ink = |x: &u32| picture.pixel(*x, 50).unwrap().green() < 128;
        let places = (1..=3).flat_map(|round| [place(round, 0), place(round, 1)]);
        let seen: Vec<_> = places.chain([700]).filter(ink).collect();
        assert_eq!(seen, wanted);
    }
}

fn protected_pdfs(user_password: &str) -> Vec<Vec<u8>> {
    use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
    use lopdf::{EncryptionState, EncryptionVersion, Permissions};
    let aes: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let protect = |new: bool| {
        let mut doc = lopdf::Document::load_mem(&sample_pdf()).unwrap();
        let id = lopdf::Object::string_literal("0123456789abcdef");
        doc.trailer.set("ID", vec![id.clone(), id]);
        let (owner_password, permissions) = ("owner", Permissions::all());
        let version = if new {
            EncryptionVersion::V5 {
                encrypt_metadata: true,
                crypt_filters: [(b"StdCF".to_vec(), aes.clone())].into(),
                file_encryption_key: &[7; 32],
                stream_filter: b"StdCF".to_vec(),
                string_filter: b"StdCF".to_vec(),
                owner_password,
                user_password,
                permissions,
            }
        } else {
            EncryptionVersion::V2 {
                document: &doc,
                owner_password,
                user_password,
                key_length: 128,
                permissions,
            }
        };
        let state = EncryptionState::try_from(version).unwrap();
        doc.encrypt(&state).unwrap();
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    };
    vec![protect(false), protect(true)]
}

#[test]
fn a_pdf_opens_with_its_password_and_the_note_needs_none() {
    let path = temp_file("protected.pdf");
    // The second kind opens for everybody. Its password only forbids changes.
    for user_password in ["m4t khau", ""] {
        for pdf in protected_pdfs(user_password) {
            std::fs::write(&path, pdf).unwrap();
            if !user_password.is_empty() {
                for wrong in ["", "m4t"] {
                    let error = import_pdf_file(&path, wrong).unwrap_err();
                    assert!(matches!(error, freeink_io::IoError::Password), "{error}");
                }
            }
            for password in [user_password, "owner"] {
                let mut note = import_pdf_file(&path, password).unwrap();
                note.pages[0].items.push(stroke(100.0, 9));
                let options = PdfExportOptions::default();
                let out = create_vector_pdf(&note.pages, &mut TextEngine::new(), options).unwrap();
                let doc = lopdf::Document::load_mem(&out).unwrap();
                assert!(!doc.is_encrypted() && !doc.was_encrypted());
                let source = lopdf::Document::load_mem(&sample_pdf()).unwrap();
                for (page, original) in doc.page_iter().zip(source.page_iter()) {
                    let original = source.get_page_content(original);
                    let content = doc.get_page_content(page);
                    assert!(content.windows(original.len()).any(|w| w == original));
                }
            }
        }
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn pdfs_are_stored_once_and_travel_in_freeink_files() {
    let path = temp_file("source.pdf");
    std::fs::write(&path, sample_pdf()).unwrap();
    let mut note = import_pdf_file(&path, "").unwrap();
    let id = note.id.clone().unwrap();
    let store = NotebookStore::open_in_memory().unwrap();
    store.save_note(&note, None).unwrap();
    store.save_note(&note, None).unwrap();
    let (mut closed, _) = store.load_all().unwrap().notes.remove(0);
    assert!(closed.pages[0].pdf.as_ref().unwrap().data.is_none());

    // Saving a closed note keeps its PDF, but its file would lack it.
    store.save_note(&closed, None).unwrap();
    assert!(save_note_file(&path, &closed).is_err());
    store.load_files(&mut closed).unwrap();
    assert_eq!(closed.pages, note.pages);

    save_library_backup(&path, &[closed.clone(), closed]).unwrap();
    let Ok(ValidatedBackup::LibraryBackup(notes)) = load_freeink_file(&path) else {
        panic!("the backup must open");
    };
    assert_eq!(notes[1].pages[2].pdf, note.pages[2].pdf);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("JVBERi0").count(), 1, "one copy of the PDF");

    // Without its PDF pages, or deleted, a note needs no PDF.
    let lost = |id: &str| {
        let mut n = Note::new(id.into(), "x", PageTemplate::Blank, 1);
        n.pages[0].pdf = notes[0].pages[0].pdf.clone();
        n.set_files(&Default::default());
        store.load_files(&mut n).unwrap();
        n.files().is_empty()
    };
    assert!(!lost(&id));
    note.pages = vec![Page::new(PageTemplate::Blank)];
    store.save_note(&note, None).unwrap();
    assert!(lost(&id));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn damaged_pdfs_are_refused_and_images_keep_their_quality() {
    let path = temp_file("bad.pdf");
    for bytes in [&b"hello"[..], b"%PDF-1.4\n1 0 obj <</Type /Catalog", b""] {
        std::fs::write(&path, bytes).unwrap();
        assert!(import_pdf_file(&path, "").is_err());
    }
    // A damaged list of what a page uses: the page can be shown, but the export would fail.
    let mut broken = sample_pdf();
    let list = b"/ExtGState<<";
    let page = broken.windows(11).rposition(|w| w == b"/Type/Page/");
    let page = page.unwrap();
    let at = broken[page..].windows(list.len()).position(|w| w == list);
    let at = page + at.unwrap();
    broken[at..at + list.len()].copy_from_slice(b"/ExtGState R");
    std::fs::write(&path, broken).unwrap();
    assert!(import_pdf_file(&path, "").is_err());

    // Without stream lengths it can be shown, but the export would lose the pages.
    let mut broken = sample_pdf();
    while let Some(at) = broken.windows(7).position(|w| w == b"/Length") {
        broken[at + 1] = b'X';
    }
    std::fs::write(&path, broken).unwrap();
    assert!(import_pdf_file(&path, "").is_err());

    let photo = image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8 * 6, y as u8 * 8, 90]));
    let file = temp_file("photo.jpg");
    photo.save(&file).unwrap();
    let raw = std::fs::read(&file).unwrap();
    let img = freeink_io::import_image_file(&file).unwrap();
    let mut page = Page::new(PageTemplate::Blank);
    page.items.push(
        Item::Image {
            id: None,
            src: img.data_url.into(),
            x: 0.0,
            y: 0.0,
            w: 40.0,
            h: 30.0,
            locked: false,
            erasures: Vec::new(),
        }
        .into(),
    );
    let pdf = create_vector_pdf(&[page], &mut TextEngine::new(), PdfExportOptions::default());
    let pdf = pdf.unwrap();
    assert!(pdf.windows(raw.len()).any(|w| w == raw), "same JPEG bytes");
    let _ = (std::fs::remove_file(&path), std::fs::remove_file(&file));
}

#[test]
fn everything_drawn_on_a_turned_pdf_page_looks_the_same_after_export() {
    let path = temp_file("source.pdf");
    std::fs::write(&path, sample_pdf()).unwrap();
    let mut note = import_pdf_file(&path, "").unwrap();
    let mask = ErasureMask {
        width: 30.0,
        points: vec![
            MaskPoint { x: 300.0, y: 100.0 },
            MaskPoint { x: 320.0, y: 500.0 },
        ],
        aspect: None,
        even: false,
    };
    let mut dots = image::RgbaImage::from_pixel(200, 200, image::Rgba([0, 90, 200, 255]));
    for i in 0..200 * 40 {
        dots.put_pixel(80 + i % 40, i / 40, image::Rgba([0, 0, 0, 0]));
    }
    let png = freeink_io::import_image_rgba(200, 200, dots.into_raw()).unwrap();
    let points = (0..100).map(|i| RawSample::new(100.0 + 5.0 * i as f64, 180.0, 0.5));
    note.pages[1].items = vec![
        Item::Image {
            id: None,
            src: png.data_url.into(),
            x: 500.0,
            y: 220.0,
            w: 200.0,
            h: 200.0,
            locked: false,
            erasures: Vec::new(),
        }
        .into(),
        Item::Stroke {
            id: None,
            ink_version: 2,
            tool: InkTool::Highlighter,
            color: "#ffcc00".into(),
            width: 40.0,
            smoothing: None,
            points: points.collect(),
            cut: [0.0; 2],
            erasures: vec![mask.clone()],
        }
        .into(),
        Item::Shape {
            id: None,
            shape: ShapeKind::Ellipse,
            x: 200.0,
            y: 250.0,
            x2: 450.0,
            y2: 480.0,
            width: 12.0,
            color: "#208040".into(),
            erasures: vec![mask],
        }
        .into(),
        Item::Text {
            id: None,
            text: "Tiếng Việt".into(),
            x: 60.0,
            y: 300.0,
            w: 400.0,
            size: 40.0,
            weight: 400,
            color: "#802020".into(),
            erasures: Vec::new(),
        }
        .into(),
    ];
    let pages = [note.pages[1].clone()];
    let pdf = create_vector_pdf(&pages, &mut TextEngine::new(), PdfExportOptions::default());
    std::fs::write(&path, pdf.unwrap()).unwrap();
    let again = import_pdf_file(&path, "").unwrap();
    let picture = |page: &Page| {
        let png = freeink_render::render_page_export(
            page,
            1.0,
            freeink_render::ExportBackground::Paper,
            freeink_render::ExportImageFormat::Png,
            &mut freeink_render::RenderResources::new(),
        );
        let img = image::load_from_memory(&png.unwrap()).unwrap();
        // Blur away differences at the edges of lines.
        img.resize_exact(136, 91, image::imageops::FilterType::Triangle)
            .to_rgb8()
    };
    let (want, got) = (picture(&pages[0]), picture(&again.pages[0]));
    if let Ok(dir) = std::env::var("PICTURES") {
        want.save(format!("{dir}/want.png")).unwrap();
        got.save(format!("{dir}/got.png")).unwrap();
    }
    let far =
        |(a, b): &(&image::Rgb<u8>, &image::Rgb<u8>)| (0..3).any(|c| a[c].abs_diff(b[c]) > 40);
    let bad = want.pixels().zip(got.pixels()).filter(far).count();
    assert!(bad < 60, "{bad} of {} spots differ", want.pixels().len());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn phone_photos_are_turned_upright() {
    let path = temp_file("photo.jpg");
    image::RgbImage::from_pixel(40, 20, image::Rgb([200, 40, 40]))
        .save(&path)
        .unwrap();
    let plain = std::fs::read(&path).unwrap();
    // The smallest EXIF block that says "turn right".
    let mut exif = b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01".to_vec();
    exif.extend(b"\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0");
    std::fs::write(&path, [&plain[..2], &exif, &plain[2..]].concat()).unwrap();
    let img = freeink_io::import_image_file(&path).unwrap();
    assert_eq!((img.w, img.h), (20, 40));
    let _ = std::fs::remove_file(&path);
}
