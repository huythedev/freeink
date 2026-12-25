//! A Word file as pages for the printer: a PDF of its text and pictures, with the ink on it.

use crate::painter::Painted;
use crate::{Session, WordError};
use docx_layout::display_list::DisplayPage;
use docx_layout::pdf::PdfPainter;
use docx_layout::text_placement::FontChains;
use docx_raster::PdfPictureRaster;
use freeink_core::{stretch_item, BoxRect, Item, Page, PageTemplate, PdfPage, PAGE_W};
use freeink_render::fontdb::Database;
use ooxml_pdf::{Document, ImageData, ImageId, ImageSource, Op, Rect};
use ooxml_text::FontStore;
use std::sync::Arc;

/// For pages that cannot be written as text: 288 dots per inch.
pub const PICTURE_SCALE: f32 = 3.0;

/// The pages of a Word file, as if they came from a PDF. `id` is a new one for that PDF.
pub fn pages_to_print(file: Vec<u8>, fonts: Database, id: &str) -> Result<Vec<Page>, WordError> {
    let mut session = Session::open(file)?;
    session.start_view(fonts, || {})?;
    let count = session.view().map_or(0, |v| v.page_count());
    session.show(0..count)?;
    let view = session.view.as_mut().ok_or(WordError::Damaged)?;
    let pdf = Arc::new(view.pdf()?);
    let pages = (0..count).map(|i| {
        let (w, h) = session.view().map_or((PAGE_W, 1.0), |v| v.page_size(i));
        let [from, to] = [(w, h), (PAGE_W, PAGE_W * h / w)].map(|(w, h)| BoxRect {
            x: 0.0,
            y: 0.0,
            w,
            h,
        });
        let mut page = Page::new(PageTemplate::Blank);
        let ink = session.ink_on(i).into_iter().flat_map(|(_, ink)| ink);
        page.items = ink
            .map(|mut item: Item| {
                stretch_item(&mut item, from, to);
                Arc::new(item)
            })
            .collect();
        page.pdf = Some(PdfPage {
            file: id.into(),
            page: i as u32,
            height: to.h,
            parts: Vec::new(),
            data: Some(pdf.clone()),
        });
        page
    });
    Ok(pages.collect())
}

/// Writes the letters as letters. This fails for a font whose maker forbids to put it into a file.
pub fn write(
    pages: &[DisplayPage],
    fonts: &FontStore,
    chains: &FontChains,
) -> Result<Vec<u8>, String> {
    let mut pictures = PdfPictureRaster::new();
    let mut painter = PdfPainter::new(None, None, Some(&mut pictures));
    for (i, page) in pages.iter().enumerate() {
        let painted = painter.paint_page(page, i as u32, fonts, chains);
        painted.map_err(|e| e.to_string())?;
    }
    finish(&painter.finish().0)
}

/// Writes pages that were drawn.
pub fn write_pictures(
    pages: impl Iterator<Item = (Painted, DisplayPage)>,
) -> Result<Vec<u8>, String> {
    let mut document = Document::default();
    for (painted, page) in pages {
        let points = |side: &serde_json::Number| side.as_f64().unwrap_or(1.0) as f32 * 0.75;
        let (width, height) = (points(&page.width), points(&page.height));
        if painted.width == 0 {
            return Err("it could not draw a page".into());
        }
        let image = ImageId(document.images.len() as u32);
        document.images.push(ImageData {
            source: ImageSource::Rgba8 {
                width: painted.width,
                height: painted.height,
                pixels: painted.pixels.into(),
            },
        });
        let rect = Rect {
            x: 0.0,
            y: 0.0,
            width,
            height,
        };
        document.pages.push(ooxml_pdf::Page {
            width,
            height,
            label: None,
            ops: vec![Op::Image {
                image,
                rect,
                opacity: 1.0,
                alt: None,
            }],
            artifacts: Vec::new(),
        });
    }
    finish(&document)
}

fn finish(document: &Document) -> Result<Vec<u8>, String> {
    let output = ooxml_pdf::write(document, &Default::default());
    output.map(|o| o.bytes).map_err(|e| e.to_string())
}
