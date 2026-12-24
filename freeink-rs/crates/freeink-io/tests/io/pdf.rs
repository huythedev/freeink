//! PDFs in and out.

use super::*;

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
            font: String::new(),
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
        let clusters = engine.outlines("Tiếng Việt đường", 700.0, 26.0, Face::default());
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

/// `sample_pdf` as other programs protect it: with old and new encryption.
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
            font: String::new(),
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
