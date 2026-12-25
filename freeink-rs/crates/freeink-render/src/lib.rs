//! Headless `tiny-skia` Wet/Dry page renderer for FreeInk v1.0.0.
//!
//! Renders smooth quadratic-edge spline ribbons from `freeink-ink`,
//! `BlendMode::Multiply` highlighters, pixel-eraser `DestinationOut` masks
//! (including elliptical `aspect` support on all item kinds), `cosmic-text`
//! Unicode/Vietnamese text, cached raster images, and PNG/JPEG exports.

mod bands;
mod draw;
mod eraser;
pub mod pdf_pages;
pub mod pdf_rows;
mod pdf_text;
mod picture;
pub mod resources;
mod surface;

pub use cosmic_text::{fontdb, Command as OutlineCommand};
pub use draw::{
    build_ribbon_path, color_from_hex, draw_item, draw_item_with_resources, draw_paper_template,
    draw_stroke_on_pixmap,
};
pub use pdf_pages::{guarded, pdf_page_infos, PdfPageInfo, PdfPictures, PROTECTED};
pub use picture::{strokes_png, strokes_svg};
pub use resources::{ImageCache, RenderResources, TextCluster, TextEngine, TEXT_EM};
pub use surface::{DirtyRect, Missing, WetDrySurface};

use freeink_core::{Item, Page, PageTemplate, PAGE_W};
use image::{ColorType, ImageFormat};
use std::io::Cursor;
use tiny_skia::{Color, Pixmap};

use draw::{draw_items, draw_page_background};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportBackground {
    Paper,
    White,
    Transparent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportImageFormat {
    Png,
    Jpeg,
}

/// Pixels of a page of this width and height.
fn page_pixels((width, height): (f64, f64), scale: f32) -> (u32, u32) {
    let pixels = |v: f64| (v as f32 * scale).round().max(1.0) as u32;
    (pixels(width), pixels(height))
}

/// Draw items on a transparent page, to show them above it while they are dragged.
pub fn render_items(
    items: &[std::sync::Arc<Item>],
    template: PageTemplate,
    size: (f64, f64),
    scale: f32,
    resources: &mut RenderResources,
) -> Option<Pixmap> {
    let (w, h) = page_pixels(size, scale);
    let mut pixmap = Pixmap::new(w, h)?;
    let items: Vec<_> = items.iter().collect();
    draw_items(&mut pixmap, &items, template, scale, resources, 0..h);
    Some(pixmap)
}

/// A whole page with its ink, for files and printing.
pub fn render_page(
    page: &Page,
    scale: f32,
    background: ExportBackground,
    resources: &mut RenderResources,
) -> Result<Pixmap, String> {
    let s = scale.clamp(0.5, 4.0);
    let (w, h) = page_pixels((PAGE_W, page.height()), s);
    let mut pixmap =
        Pixmap::new(w, h).ok_or_else(|| "Failed to allocate export canvas".to_string())?;
    match background {
        // The PDF is what was written on, not decoration.
        _ if page.pdf.is_some() => {
            draw_page_background(&mut pixmap, page, s, resources, true);
        }
        ExportBackground::Paper => draw_paper_template(&mut pixmap, page.template, s),
        ExportBackground::White => pixmap.fill(Color::WHITE),
        ExportBackground::Transparent => pixmap.fill(Color::TRANSPARENT),
    }
    let items: Vec<_> = page.items.iter().collect();
    draw_items(&mut pixmap, &items, page.template, s, resources, 0..h);
    Ok(pixmap)
}

/// Red, green, blue and alpha of every dot, as other programs want them.
pub fn pixels(pixmap: &Pixmap) -> Vec<u8> {
    let dots = pixmap.pixels().iter().map(|dot| dot.demultiply());
    dots.flat_map(|d| [d.red(), d.green(), d.blue(), d.alpha()])
        .collect()
}

/// Export a page as PNG or JPEG bytes with selectable background (`Paper` / `White` / `Transparent`).
pub fn render_page_export(
    page: &Page,
    scale: f32,
    background: ExportBackground,
    format: ExportImageFormat,
    resources: &mut RenderResources,
) -> Result<Vec<u8>, String> {
    let background = match background {
        ExportBackground::Transparent if format == ExportImageFormat::Jpeg => {
            ExportBackground::White
        }
        other => other,
    };
    let pixmap = render_page(page, scale, background, resources)?;
    let (w, h) = (pixmap.width(), pixmap.height());
    let mut out = Cursor::new(Vec::new());
    match format {
        ExportImageFormat::Png => {
            image::write_buffer_with_format(
                &mut out,
                &pixels(&pixmap),
                w,
                h,
                ColorType::Rgba8,
                ImageFormat::Png,
            )
            .map_err(|e| e.to_string())?;
        }
        ExportImageFormat::Jpeg => {
            let mut rgb = Vec::with_capacity((w * h * 3) as usize);
            for px in pixmap.pixels() {
                rgb.extend_from_slice(&[px.red(), px.green(), px.blue()]);
            }
            image::write_buffer_with_format(
                &mut out,
                &rgb,
                w,
                h,
                ColorType::Rgb8,
                ImageFormat::Jpeg,
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(out.into_inner())
}
