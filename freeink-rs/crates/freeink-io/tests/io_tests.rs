use freeink_core::{
    ErasureMask, Item, MaskPoint, Note, Page, PageTemplate, ShapeKind, ValidatedBackup,
};
use freeink_ink::{InkTool, RawSample};
use freeink_io::{
    create_vector_pdf, import_docx_file, load_freeink_file, sanitize_file_name,
    save_library_backup, save_note_file, NotebookStore, PdfExportOptions,
};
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

    let (loaded, current) = store.load_all().unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].0.title, "Welcome to FreeInk");
    assert_eq!(current.as_deref(), Some("n1"));

    store.delete_note("n1").unwrap();
    assert!(store.load_all().unwrap().0.is_empty());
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
        ValidatedBackup::Note(n) => assert_eq!(n.title, "Welcome to FreeInk"),
        _ => panic!("expected single note"),
    }

    let backup_path = dir.join("backup.freeink");
    save_library_backup(&backup_path, &[n1, n2]).unwrap();
    match load_freeink_file(&backup_path).unwrap() {
        ValidatedBackup::LibraryBackup(notes) => assert_eq!(notes.len(), 2),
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
        },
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
        },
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
        },
    ];

    let pdf = create_vector_pdf(
        &[page.clone()],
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
