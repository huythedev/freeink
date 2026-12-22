use freeink_core::{
    ErasureMask, Item, MaskPoint, Note, Page, PageTemplate, ShapeKind, ValidatedBackup,
};
use freeink_ink::{InkTool, RawSample};
use freeink_io::{
    create_vector_pdf, import_docx_file, load_freeink_file, sanitize_file_name,
    save_library_backup, save_note_file, NotebookStore, PdfExportOptions,
};
use freeink_render::TextEngine;
use std::io::Write;
use zip::write::FileOptions;
use zip::ZipWriter;

#[test]
fn sanitize_matches_js_contract() {
    assert_eq!(
        sanitize_file_name("../../evil:name?.pdf", "x"),
        "evil_name_.pdf"
    );
    assert_eq!(sanitize_file_name("", "fallback"), "fallback");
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

#[test]
fn freeink_single_and_library_backup_round_trip() {
    let dir = std::env::temp_dir().join(format!("freeink-io-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let n1 = Note::welcome("n1".into(), 100);
    let n2 = Note::new("n2".into(), "Second", PageTemplate::Graph, 200);

    let single_path = dir.join("single.freeink");
    save_note_file(&single_path, &n1).unwrap();
    match load_freeink_file(&single_path).unwrap() {
        ValidatedBackup::Note(n) => {
            assert_eq!(n.title, "Welcome to FreeInk");
            assert!(n.pages[0].items.iter().all(|i| i.id().is_some()));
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
            erasures: vec![ErasureMask {
                width: 8.0,
                points: vec![MaskPoint { x: 100.0, y: 110.0 }],
                aspect: None,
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
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.starts_with("%PDF-1.4"));
    assert!(text.contains("/BM /Multiply"));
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
    assert!(!String::from_utf8_lossy(&no_bg).contains("72 0 m 72 1056 l S"));
}

#[test]
fn docx_importer_extracts_paragraphs_and_headings() {
    let dir = std::env::temp_dir().join(format!("freeink-docx-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let docx_path = dir.join("sample.docx");
    {
        let file = std::fs::File::create(&docx_path).unwrap();
        let mut zip = ZipWriter::new(file);
        zip.start_file("word/document.xml", FileOptions::default())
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
    let note = import_docx_file(&docx_path).unwrap();
    assert_eq!(note.title, "sample");
    assert_eq!(note.pages[0].items.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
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
    let pdf = String::from_utf8_lossy(&pdf);
    // "ế" (U+1EBF) can be copied and searched.
    assert!(pdf.contains("/Subtype /Type3") && pdf.contains("<1EBF> endbfchar"));
    // Every letter is there, and none is an empty drawing (machines without fonts have none).
    if engine.font_system.db().faces().next().is_some() {
        let clusters = engine.outlines("Tiếng Việt đường", 700.0, 26.0, 400);
        assert_eq!(clusters.len(), 16);
        assert!(clusters
            .iter()
            .all(|c| c.text == " " || !c.outline.is_empty()));
    }
}
