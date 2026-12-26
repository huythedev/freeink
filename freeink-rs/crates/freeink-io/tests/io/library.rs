//! The library, its copies and `.freeink` files.

use super::*;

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
fn one_copy_a_day_holds_every_note_and_old_ones_go() {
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
    std::fs::remove_dir_all(dir).unwrap();
}

/// The test starts itself a second time, as the program that gets killed while it saves.
#[test]
fn a_killed_program_keeps_every_saved_note() {
    use std::io::{BufRead, BufReader};
    let me = "library::a_killed_program_keeps_every_saved_note";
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
    assert_eq!(marks(), 3, "the page behind it moves");
    assert_eq!(reopened(), note);
    note.pages.insert(0, Page::new(PageTemplate::Dots));
    store.save_note(&note, None).unwrap();
    assert_eq!(marks(), 3, "all others move");
    // Every way to put pages in the place of others.
    let (first, new) = (note.pages.clone(), Page::new(PageTemplate::Music));
    for start in 0..=4 {
        for (old, count) in (start..=4).flat_map(|end| (0..=3).map(move |n| (start..end, n))) {
            note.pages.splice(old, vec![new.clone(); count]);
            if !note.pages.is_empty() {
                store.save_note(&note, None).unwrap();
                assert_eq!(reopened(), note);
            }
            note.pages.clone_from(&first);
            store.save_note(&note, None).unwrap();
            assert_eq!(reopened(), note);
        }
    }
    note.pages.remove(0);
    store.save_note(&note, None).unwrap();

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
