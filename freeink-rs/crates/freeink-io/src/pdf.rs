//! Pure-Rust vector `%PDF-1.4` exporter matching `vector-pdf.js`.
//!
//! Emits smooth cubic-Bézier spline ribbons inside isolated transparency Form
//! XObjects, `/BM /Multiply` highlighters on light paper, `/SMask /Luminosity`
//! pixel-eraser masks, aligned paper templates, and deduplicated JPEG images.

use crate::pdf_import::add_original_pages;
use crate::IoError;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use flate2::{write::ZlibEncoder, Compression};
use freeink_core::{ErasureMask, Face, Item, Page, PageTemplate};
use freeink_ink::{InkTool, StrokeStyle};
use freeink_render::TextEngine;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::Arc;

mod content;

use content::{fmt, paper_stream, pressure_stroke_stream, shape_stream, PdfText};

#[derive(Debug, Clone, Copy)]
pub struct PdfExportOptions {
    pub include_background: bool,
}

impl Default for PdfExportOptions {
    fn default() -> Self {
        Self {
            include_background: true,
        }
    }
}

struct PdfObj {
    dict: String,
    bytes: Option<Vec<u8>>,
}

struct PdfWriter {
    objects: Vec<Option<PdfObj>>,
}

impl PdfWriter {
    fn new() -> Self {
        Self {
            objects: vec![None],
        }
    }
    fn alloc(&mut self) -> usize {
        let id = self.objects.len();
        self.objects.push(None);
        id
    }
    fn put(&mut self, id: usize, dict: String, bytes: Option<Vec<u8>>) {
        self.objects[id] = Some(PdfObj { dict, bytes });
    }
    /// A stream object with its own new number.
    fn put_new(&mut self, content: String) -> usize {
        let id = self.alloc();
        let bytes = content.into_bytes();
        self.put(id, format!("<</Length {}>>", bytes.len()), Some(bytes));
        id
    }
    /// Pack the drawings, which are text and take most of the file. Nothing is lost.
    fn pack_streams(&mut self) {
        let objects = &mut self.objects[..];
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let share = objects.len().div_ceil(threads);
        std::thread::scope(|scope| {
            for objects in objects.chunks_mut(share) {
                scope.spawn(move || {
                    for obj in objects.iter_mut().flatten() {
                        let Some(bytes) = obj.bytes.as_mut() else {
                            continue;
                        };
                        if obj.dict.contains("/Filter ") {
                            continue;
                        }
                        let packed = pack(bytes);
                        obj.dict = obj.dict.replace(
                            &format!("/Length {}", bytes.len()),
                            &format!("/Filter /FlateDecode /Length {}", packed.len()),
                        );
                        *bytes = packed;
                    }
                });
            }
        });
    }
    fn finish(mut self) -> Vec<u8> {
        self.pack_streams();
        let mut out = Vec::new();
        let mut offsets = vec![0usize; self.objects.len()];
        out.extend_from_slice(b"%PDF-1.4\n%FreeInk vector\n");
        for id in 1..self.objects.len() {
            let obj = self.objects[id].as_ref().expect("all PDF objects written");
            offsets[id] = out.len();
            out.extend_from_slice(format!("{id} 0 obj\n{}", obj.dict).as_bytes());
            if let Some(bytes) = &obj.bytes {
                out.extend_from_slice(b"\nstream\n");
                out.extend_from_slice(bytes);
                out.extend_from_slice(b"\nendstream");
            }
            out.extend_from_slice(b"\nendobj\n");
        }
        let start = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", self.objects.len()).as_bytes(),
        );
        for off in offsets.iter().skip(1) {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<</Size {} /Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n",
                self.objects.len()
            )
            .as_bytes(),
        );
        out
    }
}

fn pack(bytes: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    let written = z.write_all(bytes).and_then(|()| z.finish());
    written.expect("writing to memory cannot fail")
}

/// Size and number of colors of a JPEG, from its frame header.
fn jpeg_shape(data: &[u8]) -> Option<(u32, u32, u8)> {
    let mut at = 2;
    loop {
        let head = data.get(at..at + 10)?;
        if head[0] != 0xff {
            return None;
        }
        let two = |i: usize| u32::from(head[i]) << 8 | u32::from(head[i + 1]);
        match head[1] {
            0xff => at += 1,
            0xc4 | 0xc8 | 0xcc => at += 2 + two(2) as usize,
            0xc0..=0xcf => return Some((two(7), two(5), head[9])),
            _ => at += 2 + two(2) as usize,
        }
    }
}

/// Embed an image without losing quality: a JPEG as it is, others packed like a PNG.
fn write_image(w: &mut PdfWriter, src: &str) -> Result<usize, IoError> {
    let (_, b64) = src
        .split_once(',')
        .ok_or_else(|| IoError::Invalid("Unsupported embedded image".into()))?;
    let raw = BASE64
        .decode(b64)
        .map_err(|e| IoError::Image(e.to_string()))?;
    let mut put = |width: u32, height: u32, color: &str, filter: &str, bytes: Vec<u8>| {
        let id = w.alloc();
        w.put(
            id,
            format!(
                "<</Type /XObject /Subtype /Image /Width {width} /Height {height} \
                 /ColorSpace /{color} /BitsPerComponent 8 /Filter /{filter} /Length {}>>",
                bytes.len()
            ),
            Some(bytes),
        );
        id
    };
    if raw.starts_with(&[0xff, 0xd8]) {
        match jpeg_shape(&raw) {
            Some((width, height, 1)) => {
                return Ok(put(width, height, "DeviceGray", "DCTDecode", raw))
            }
            Some((width, height, 3)) => {
                return Ok(put(width, height, "DeviceRGB", "DCTDecode", raw))
            }
            _ => {} // print colors (CMYK): converted below
        }
    }
    let img = image::load_from_memory(&raw)
        .map_err(|e| IoError::Image(e.to_string()))?
        .to_rgba8();
    let (width, height) = img.dimensions();
    let rgb: Vec<u8> = img.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let rgb = pack(&rgb);
    if img.pixels().all(|p| p[3] == 255) {
        return Ok(put(width, height, "DeviceRGB", "FlateDecode", rgb));
    }
    let alpha = pack(&img.pixels().map(|p| p[3]).collect::<Vec<_>>());
    let alpha = put(width, height, "DeviceGray", "FlateDecode", alpha);
    let color = format!("DeviceRGB /SMask {alpha} 0 R");
    Ok(put(width, height, &color, "FlateDecode", rgb))
}

#[allow(clippy::too_many_arguments)]
fn wrap_masked(
    cmd: String,
    erasures: &[ErasureMask],
    w: &mut PdfWriter,
    xrefs: &mut Vec<(String, usize)>,
    mask_states: &mut Vec<(String, usize)>,
    fonts_id: usize,
    gs100: usize,
    gs72: usize,
    gs28: usize,
    gs28m: usize,
    height: f64,
) -> String {
    if cmd.is_empty() || erasures.is_empty() {
        return cmd;
    }
    let mut mask_path = format!("q 1 g 0 0 816 {height} re f Q\n");
    for m in erasures {
        let aspect = m.aspect.unwrap_or(1.0);
        let (points, style) = m.stroke();
        let _ = writeln!(mask_path, "q 1 0 0 {aspect:.12} 0 0 cm");
        mask_path.push_str(&pressure_stroke_stream(&points, style, "#000000"));
        mask_path.push_str("Q\n");
    }
    let mask_id = w.alloc();
    let mask_bytes = mask_path.into_bytes();
    w.put(
        mask_id,
        format!("<</Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 816 {height}] /Group <</S /Transparency /CS /DeviceGray /I true>> /Resources <</ExtGState <</GS100 {gs100} 0 R>>>> /Length {}>>", mask_bytes.len()),
        Some(mask_bytes),
    );
    let gs_id = w.alloc();
    let gs_name = format!("Erase{}", mask_states.len());
    // Inside its own group a highlighter has nothing to blend with: blend the whole group.
    let blend = if cmd.contains("/GS28M") {
        " /BM /Multiply"
    } else {
        ""
    };
    w.put(
        gs_id,
        format!("<</Type /ExtGState /SMask <</S /Luminosity /G {mask_id} 0 R /BC [1]>>{blend}>>"),
        None,
    );
    mask_states.push((gs_name.clone(), gs_id));

    let item_id = w.alloc();
    let item_name = format!("Item{}", xrefs.len());
    let item_bytes = cmd.into_bytes();
    // `cmd` shows at most one object, the newest. Listing all of them made huge files.
    let xobj_refs = xrefs
        .last()
        .map_or(String::new(), |(n, id)| format!("/{n} {id} 0 R"));
    w.put(
        item_id,
        format!("<</Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 816 {height}] /Group <</S /Transparency /CS /DeviceRGB /I true>> /Resources <</Font {fonts_id} 0 R /ExtGState <</GS100 {gs100} 0 R /GS72 {gs72} 0 R /GS28 {gs28} 0 R /GS28M {gs28m} 0 R>> /XObject <<{xobj_refs}>>>> /Length {}>>", item_bytes.len()),
        Some(item_bytes),
    );
    xrefs.push((item_name.clone(), item_id));
    format!("q /{gs_name} gs /{item_name} Do Q\n")
}

pub fn create_vector_pdf(
    pages: &[Page],
    engine: &mut TextEngine,
    options: PdfExportOptions,
) -> Result<Vec<u8>, IoError> {
    if pages.is_empty() {
        return Err(IoError::Invalid("No pages to export".into()));
    }
    let mut w = PdfWriter::new();
    let root_id = w.alloc();
    let pages_id = w.alloc();
    let fonts_id = w.alloc();
    let gs100 = w.alloc();
    let gs72 = w.alloc();
    let gs28 = w.alloc();
    let gs28m = w.alloc();
    w.put(gs100, "<</Type /ExtGState /CA 1 /ca 1>>".into(), None);
    w.put(gs72, "<</Type /ExtGState /CA .72 /ca .72>>".into(), None);
    w.put(gs28, "<</Type /ExtGState /CA .28 /ca .28>>".into(), None);
    w.put(
        gs28m,
        "<</Type /ExtGState /CA .28 /ca .28 /BM /Multiply>>".into(),
        None,
    );

    let mut kids = Vec::with_capacity(pages.len());
    let mut texts = PdfText::default();
    let mut image_objects: HashMap<Arc<str>, usize> = HashMap::new();

    for page in pages {
        let page_id = w.alloc();
        let content_id = w.alloc();
        let mut xrefs: Vec<(String, usize)> = Vec::new();
        let mut mask_states: Vec<(String, usize)> = Vec::new();
        let height = page.height();
        // On an imported page, `add_original_pages` places the ink.
        let mut stream = match page.pdf {
            Some(_) => "q\n".into(),
            None => format!(
                "q .75 0 0 -.75 0 792 cm\n{}",
                paper_stream(page.template, options.include_background)
            ),
        };

        for item in &page.items {
            match &**item {
                Item::Stroke {
                    tool,
                    color,
                    width,
                    smoothing,
                    points,
                    cut,
                    erasures,
                    ..
                } => {
                    let s = pressure_stroke_stream(
                        points,
                        StrokeStyle {
                            tool: *tool,
                            width: *width,
                            smoothing: smoothing.unwrap_or_default(),
                            cut: *cut,
                        },
                        color,
                    );
                    if s.is_empty() {
                        continue;
                    }
                    let id = w.alloc();
                    let name = format!("Ink{}", xrefs.len());
                    let bytes = s.into_bytes();
                    w.put(
                        id,
                        format!("<</Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 816 {height}] /Group <</S /Transparency /CS /DeviceRGB /I true>> /Resources <</ExtGState <</GS100 {gs100} 0 R>>>> /Length {}>>", bytes.len()),
                        Some(bytes),
                    );
                    xrefs.push((name.clone(), id));
                    let gs = match tool {
                        InkTool::Highlighter
                            if !(page.template == PageTemplate::Dark
                                && options.include_background) =>
                        {
                            "GS28M"
                        }
                        InkTool::Highlighter => "GS28",
                        InkTool::Pencil => "GS72",
                        InkTool::Pen => "GS100",
                    };
                    let cmd = format!("q /{gs} gs /{name} Do Q\n");
                    stream.push_str(&wrap_masked(
                        cmd,
                        erasures,
                        &mut w,
                        &mut xrefs,
                        &mut mask_states,
                        fonts_id,
                        gs100,
                        gs72,
                        gs28,
                        gs28m,
                        height,
                    ));
                }
                Item::Shape {
                    shape,
                    x,
                    y,
                    x2,
                    y2,
                    width,
                    color,
                    erasures,
                    ..
                } => {
                    let cmd = shape_stream(*shape, *x, *y, *x2, *y2, *width, color);
                    stream.push_str(&wrap_masked(
                        cmd,
                        erasures,
                        &mut w,
                        &mut xrefs,
                        &mut mask_states,
                        fonts_id,
                        gs100,
                        gs72,
                        gs28,
                        gs28m,
                        height,
                    ));
                }
                Item::Text {
                    text,
                    x,
                    y,
                    w: tw,
                    size,
                    weight,
                    font: family,
                    color,
                    erasures,
                    ..
                } => {
                    let weight = *weight;
                    let clusters = engine.outlines(text, *tw, *size, Face { family, weight });
                    let cmd = texts.stream(clusters, *x, *y, *size, color);
                    stream.push_str(&wrap_masked(
                        cmd,
                        erasures,
                        &mut w,
                        &mut xrefs,
                        &mut mask_states,
                        fonts_id,
                        gs100,
                        gs72,
                        gs28,
                        gs28m,
                        height,
                    ));
                }
                Item::Image {
                    src,
                    x,
                    y,
                    w: iw,
                    h: ih,
                    erasures,
                    ..
                } => {
                    let img_id = if let Some(&existing) = image_objects.get(src) {
                        existing
                    } else {
                        let id = write_image(&mut w, src)?;
                        image_objects.insert(src.clone(), id);
                        id
                    };
                    let name = format!("Im{}", xrefs.len());
                    xrefs.push((name.clone(), img_id));
                    let cmd = format!(
                        "q {} 0 0 {} {} {} cm /{name} Do Q\n",
                        fmt(*iw),
                        fmt(-ih),
                        fmt(*x),
                        fmt(y + ih)
                    );
                    stream.push_str(&wrap_masked(
                        cmd,
                        erasures,
                        &mut w,
                        &mut xrefs,
                        &mut mask_states,
                        fonts_id,
                        gs100,
                        gs72,
                        gs28,
                        gs28m,
                        height,
                    ));
                }
            }
        }

        stream.push_str("Q\n");
        let content_bytes = stream.into_bytes();
        w.put(
            content_id,
            format!("<</Length {}>>", content_bytes.len()),
            Some(content_bytes),
        );
        let gs_extra = mask_states
            .iter()
            .map(|(n, id)| format!("/{n} {id} 0 R"))
            .collect::<Vec<_>>()
            .join(" ");
        let xobj_str = xrefs
            .iter()
            .map(|(n, id)| format!("/{n} {id} 0 R"))
            .collect::<Vec<_>>()
            .join(" ");
        w.put(
            page_id,
            format!("<</Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 612 792] /Resources <</Font {fonts_id} 0 R /ExtGState <</GS100 {gs100} 0 R /GS72 {gs72} 0 R /GS28 {gs28} 0 R /GS28M {gs28m} 0 R {gs_extra}>> /XObject <<{xobj_str}>>>> /Contents {content_id} 0 R>>"),
            None,
        );
        kids.push(format!("{page_id} 0 R"));
    }

    texts.write_fonts(&mut w, fonts_id);
    w.put(
        pages_id,
        format!(
            "<</Type /Pages /Kids [{}] /Count {}>>",
            kids.join(" "),
            kids.len()
        ),
        None,
    );
    w.put(
        root_id,
        format!("<</Type /Catalog /Pages {pages_id} 0 R>>"),
        None,
    );
    let pdf = w.finish();
    if pages.iter().any(|p| p.pdf.is_some()) {
        return add_original_pages(&pdf, pages);
    }
    Ok(pdf)
}
