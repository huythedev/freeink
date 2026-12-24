//! Notes in and out of files. One program for all of them, so they are linked once.

mod docx;
mod library;
mod pdf;

use freeink_core::{
    ErasureMask, Face, Item, MaskPoint, Note, Page, PageTemplate, ShapeKind, ValidatedBackup,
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
            font: String::new(),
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
