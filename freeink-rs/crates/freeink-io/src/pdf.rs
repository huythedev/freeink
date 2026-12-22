//! Pure-Rust vector `%PDF-1.4` exporter matching `vector-pdf.js`.
//!
//! Emits smooth cubic-Bézier spline ribbons inside isolated transparency Form
//! XObjects, `/BM /Multiply` highlighters on light paper, `/SMask /Luminosity`
//! pixel-eraser masks, aligned paper templates, and deduplicated JPEG images.

use crate::pdf_import::add_original_pages;
use crate::IoError;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use flate2::{write::ZlibEncoder, Compression};
use freeink_core::{parse_rgba8, ErasureMask, Item, Page, PageTemplate, ShapeKind, PAGE_H, PAGE_W};
use freeink_ink::{
    outline, InkTool, Point2, RawSample, Ribbon, SmoothingLevel, StrokeStyle, PATH_BATCH_SIZE,
};
use freeink_render::{OutlineCommand, TextCluster, TextEngine, TEXT_EM};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::Arc;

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

fn fmt(x: f64) -> String {
    if !x.is_finite() {
        return "0".into();
    }
    let s = format!("{x:.3}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" || trimmed.is_empty() {
        "0".into()
    } else {
        trimmed.into()
    }
}

fn rgb(hex: &str) -> String {
    let [r, g, b, _] = parse_rgba8(hex);
    format!(
        "{} {} {}",
        fmt(r as f64 / 255.0),
        fmt(g as f64 / 255.0),
        fmt(b as f64 / 255.0)
    )
}

fn arc_bezier(cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> String {
    let mut delta = a1 - a0;
    while delta > 0.0 {
        delta -= 2.0 * PI;
    }
    while delta <= -2.0 * PI {
        delta += 2.0 * PI;
    }
    if delta.abs() < 1e-4 {
        return String::new();
    }
    let steps = (delta.abs() / (PI * 0.5)).ceil().max(1.0) as usize;
    let step = delta / steps as f64;
    let k = (4.0 / 3.0) * (step * 0.25).tan();
    let mut s = String::new();
    for i in 0..steps {
        let t0 = a0 + i as f64 * step;
        let t1 = t0 + step;
        let (sin0, cos0) = t0.sin_cos();
        let (sin1, cos1) = t1.sin_cos();
        let x0 = cx + r * cos0;
        let y0 = cy + r * sin0;
        let x3 = cx + r * cos1;
        let y3 = cy + r * sin1;
        let c1x = x0 - k * r * sin0;
        let c1y = y0 + k * r * cos0;
        let c2x = x3 + k * r * sin1;
        let c2y = y3 - k * r * cos1;
        let _ = writeln!(
            s,
            "{} {} {} {} {} {} c",
            fmt(c1x),
            fmt(c1y),
            fmt(c2x),
            fmt(c2y),
            fmt(x3),
            fmt(y3)
        );
    }
    s
}

fn trace_quad_edge(pts: &[Point2], reverse: bool) -> String {
    let n = pts.len();
    if n < 2 {
        return String::new();
    }
    let at = |i: usize| if reverse { pts[n - 1 - i] } else { pts[i] };
    if n == 2 {
        let p = at(1);
        return format!("{} {} l\n", fmt(p.x), fmt(p.y));
    }
    let mut s = String::new();
    let mut prev = at(0);
    for i in 1..(n - 1) {
        let ctrl = at(i);
        let next = at(i + 1);
        let end = Point2 {
            x: (ctrl.x + next.x) * 0.5,
            y: (ctrl.y + next.y) * 0.5,
        };
        let c1x = prev.x + (ctrl.x - prev.x) * (2.0 / 3.0);
        let c1y = prev.y + (ctrl.y - prev.y) * (2.0 / 3.0);
        let c2x = end.x + (ctrl.x - end.x) * (2.0 / 3.0);
        let c2y = end.y + (ctrl.y - end.y) * (2.0 / 3.0);
        let _ = writeln!(
            s,
            "{} {} {} {} {} {} c",
            fmt(c1x),
            fmt(c1y),
            fmt(c2x),
            fmt(c2y),
            fmt(end.x),
            fmt(end.y)
        );
        prev = end;
    }
    let last = at(n - 1);
    let _ = writeln!(s, "{} {} l", fmt(last.x), fmt(last.y));
    s
}

fn filled_circle(cx: f64, cy: f64, r: f64) -> String {
    let k = 0.552_284_749_8;
    let mut s = format!("{} {} m\n", fmt(cx + r), fmt(cy));
    for c in [
        [cx + r, cy + k * r, cx + k * r, cy + r, cx, cy + r],
        [cx - k * r, cy + r, cx - r, cy + k * r, cx - r, cy],
        [cx - r, cy - k * r, cx - k * r, cy - r, cx, cy - r],
        [cx + k * r, cy - r, cx + r, cy - k * r, cx + r, cy],
    ] {
        let _ = writeln!(
            s,
            "{} {} {} {} {} {} c",
            fmt(c[0]),
            fmt(c[1]),
            fmt(c[2]),
            fmt(c[3]),
            fmt(c[4]),
            fmt(c[5])
        );
    }
    s.push_str("h\n");
    s
}

fn pressure_stroke_stream(points: &[RawSample], style: StrokeStyle, color_hex: &str) -> String {
    let o = outline(points, &style);
    if o.ribbons.is_empty() {
        return String::new();
    }
    let mut s = format!("q /GS100 gs {} rg\n", rgb(color_hex));
    let mut parts = 0usize;
    for ribbon in &o.ribbons {
        match ribbon {
            Ribbon::Dot { x, y, r } => s.push_str(&filled_circle(*x, *y, *r)),
            Ribbon::Strip {
                points,
                left,
                right,
                end_left_angle,
                end_right_angle,
                start_right_angle,
                start_left_angle,
                ..
            } => {
                let _ = writeln!(s, "{} {} m", fmt(left[0].x), fmt(left[0].y));
                s.push_str(&trace_quad_edge(left, false));
                let end = points.last().unwrap();
                s.push_str(&arc_bezier(
                    end.x,
                    end.y,
                    end.r,
                    *end_left_angle,
                    *end_right_angle,
                ));
                let lr = right.last().unwrap();
                let _ = writeln!(s, "{} {} l", fmt(lr.x), fmt(lr.y));
                s.push_str(&trace_quad_edge(right, true));
                let start = points[0];
                s.push_str(&arc_bezier(
                    start.x,
                    start.y,
                    start.r,
                    *start_right_angle,
                    *start_left_angle,
                ));
                s.push_str("h\n");
            }
        }
        parts += 1;
        if parts == PATH_BATCH_SIZE {
            s.push_str("f\n");
            parts = 0;
        }
    }
    if parts > 0 {
        s.push_str("f\n");
    }
    s.push_str("Q\n");
    s
}

fn paper_stream(template: PageTemplate, include_bg: bool) -> String {
    if !include_bg {
        return "q 1 1 1 rg 0 0 816 1056 re f\nQ\n".into();
    }
    let mut s = if template == PageTemplate::Dark {
        "q .141 .2 .251 rg 0 0 816 1056 re f\n".to_string()
    } else {
        "q 1 1 1 rg 0 0 816 1056 re f\n".to_string()
    };
    match template {
        PageTemplate::Blank | PageTemplate::Dark => {}
        PageTemplate::Ruled => {
            s.push_str(".847 .902 .969 RG .75 w\n");
            let mut y = 31.5;
            while y < PAGE_H {
                let _ = writeln!(s, "0 {} m 816 {} l S", fmt(y), fmt(y));
                y += 32.0;
            }
            s.push_str("1 .808 .816 RG .75 w 72 0 m 72 1056 l S\n");
        }
        PageTemplate::Graph => {
            s.push_str(".875 .91 .961 RG .75 w\n");
            let mut x = 0.5;
            while x < PAGE_W {
                let _ = writeln!(s, "{} 0 m {} 1056 l S", fmt(x), fmt(x));
                x += 32.0;
            }
            let mut y = 0.5;
            while y < PAGE_H {
                let _ = writeln!(s, "0 {} m 816 {} l S", fmt(y), fmt(y));
                y += 32.0;
            }
        }
        PageTemplate::Dots => {
            s.push_str(".722 .804 .898 rg\n");
            let mut y = 12.0;
            while y < PAGE_H {
                let mut x = 12.0;
                while x < PAGE_W {
                    let _ = writeln!(s, "{} {} 2.2 2.2 re f", fmt(x - 1.1), fmt(y - 1.1));
                    x += 24.0;
                }
                y += 24.0;
            }
        }
        PageTemplate::Music => {
            s.push_str(".847 .902 .969 RG .75 w\n");
            let mut y0 = 19.5;
            while y0 < PAGE_H {
                for k in 0..5 {
                    let y = y0 + k as f64 * 12.0;
                    let _ = writeln!(s, "0 {} m 816 {} l S", fmt(y), fmt(y));
                }
                y0 += 168.0;
            }
        }
    }
    s.push_str("Q\n");
    s
}

fn shape_stream(
    shape: ShapeKind,
    x: f64,
    y: f64,
    x2: f64,
    y2: f64,
    width: f64,
    color: &str,
) -> String {
    let (dx, dy) = (x2 - x, y2 - y);
    let mut s = format!("q {} RG {} w 1 J 1 j\n", rgb(color), fmt(width.max(0.1)));
    match shape {
        ShapeKind::Rect => {
            let _ = writeln!(s, "{} {} {} {} re S", fmt(x), fmt(y), fmt(dx), fmt(dy));
        }
        ShapeKind::Triangle => {
            let _ = writeln!(
                s,
                "{} {} m {} {} l {} {} l h S",
                fmt(x + dx * 0.5),
                fmt(y),
                fmt(x2),
                fmt(y2),
                fmt(x),
                fmt(y2)
            );
        }
        ShapeKind::Ellipse => {
            let rx = (dx * 0.5).abs().max(1.0);
            let ry = (dy * 0.5).abs().max(1.0);
            let cx = x + dx * 0.5;
            let cy = y + dy * 0.5;
            let k = 0.552_284_749_8;
            let _ = writeln!(s, "{} {} m", fmt(cx + rx), fmt(cy));
            for c in [
                [cx + rx, cy + k * ry, cx + k * rx, cy + ry, cx, cy + ry],
                [cx - k * rx, cy + ry, cx - rx, cy + k * ry, cx - rx, cy],
                [cx - rx, cy - k * ry, cx - k * rx, cy - ry, cx, cy - ry],
                [cx + k * rx, cy - ry, cx + rx, cy - k * ry, cx + rx, cy],
            ] {
                let _ = writeln!(
                    s,
                    "{} {} {} {} {} {} c",
                    fmt(c[0]),
                    fmt(c[1]),
                    fmt(c[2]),
                    fmt(c[3]),
                    fmt(c[4]),
                    fmt(c[5])
                );
            }
            s.push_str("h S\n");
        }
        ShapeKind::Line | ShapeKind::Arrow => {
            let _ = writeln!(s, "{} {} m {} {} l S", fmt(x), fmt(y), fmt(x2), fmt(y2));
            if shape == ShapeKind::Arrow {
                let a = dy.atan2(dx);
                let r = (width * 5.0).max(12.0);
                let _ = writeln!(
                    s,
                    "{} {} m {} {} l {} {} l S",
                    fmt(x2 - r * (a - 0.45).cos()),
                    fmt(y2 - r * (a - 0.45).sin()),
                    fmt(x2),
                    fmt(y2),
                    fmt(x2 - r * (a + 0.45).cos()),
                    fmt(y2 - r * (a + 0.45).sin())
                );
            }
        }
    }
    s.push_str("Q\n");
    s
}

/// Text drawn as sharp outlines that can still be selected and searched. PDF calls this a
/// "Type 3" font: each character is a small drawing, plus a table saying which text it means.
/// Every font needs its own 256 characters, so there may be several.
#[derive(Default)]
struct PdfText {
    codes: HashMap<(String, String), usize>,
    /// Width, meaning and drawing, by code.
    chars: Vec<(f64, String, String)>,
}

impl PdfText {
    fn stream(
        &mut self,
        clusters: Vec<TextCluster>,
        x: f64,
        y: f64,
        size: f64,
        color: &str,
    ) -> String {
        let mut s = format!("q {} rg BT\n", rgb(color));
        for c in clusters {
            let drawing = outline_path(&c.outline);
            let code =
                *self
                    .codes
                    .entry((c.text, drawing))
                    .or_insert_with_key(|(text, drawing)| {
                        let width = (c.width / size as f32 * TEXT_EM) as f64;
                        self.chars.push((width, text.clone(), drawing.clone()));
                        self.chars.len() - 1
                    });
            let _ = writeln!(
                s,
                "/T{} {} Tf 1 0 0 -1 {} {} Tm <{:02X}> Tj",
                code / 256,
                fmt(size),
                fmt(x + c.x as f64),
                fmt(y + c.y as f64),
                code % 256
            );
        }
        s.push_str("ET Q\n");
        s
    }

    fn write_fonts(&self, w: &mut PdfWriter, fonts_id: usize) {
        let mut fonts = String::from("<<");
        for (k, chars) in self.chars.chunks(256).enumerate() {
            let (mut procs, mut names) = (String::new(), String::new());
            let (mut widths, mut meanings) = (String::new(), String::new());
            for (code, (width, text, drawing)) in chars.iter().enumerate() {
                let id = w.put_new(format!("{} 0 {drawing}", fmt(*width)));
                let _ = write!(procs, "/c{code} {id} 0 R ");
                let _ = write!(names, "/c{code} ");
                let _ = write!(widths, "{} ", fmt(*width));
                let _ = write!(meanings, "1 beginbfchar <{code:02X}> <");
                for unit in text.encode_utf16() {
                    let _ = write!(meanings, "{unit:04X}");
                }
                meanings.push_str("> endbfchar\n");
            }
            let map = w.put_new(format!(
                "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
                     /CMapName /T{k} def /CMapType 2 def\n\
                     1 begincodespacerange <00> <FF> endcodespacerange\n\
                     {meanings}endcmap CMapName currentdict /CMap defineresource pop end end\n"
            ));
            let font = w.alloc();
            w.put(
                font,
                format!(
                    "<</Type /Font /Subtype /Type3 /FontBBox [0 0 0 0] \
                     /FontMatrix [.001 0 0 .001 0 0] /Resources <<>> /CharProcs <<{procs}>> \
                     /Encoding <</Type /Encoding /Differences [0 {names}]>> /FirstChar 0 \
                     /LastChar {} /Widths [{widths}] /ToUnicode {map} 0 R>>",
                    chars.len() - 1
                ),
                None,
            );
            let _ = write!(fonts, "/T{k} {font} 0 R ");
        }
        fonts.push_str(">>");
        w.put(fonts_id, fonts, None);
    }
}

/// The bounding box and filled path of a character, as a Type 3 font wants them.
fn outline_path(commands: &[OutlineCommand]) -> String {
    use OutlineCommand::*;
    let mut path = String::new();
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut last = (0.0, 0.0);
    for command in commands {
        // PDF has no quadratic curves; the same curve has cubic handles 2/3 of the way.
        let toward = |a: (f32, f32), b: (f32, f32)| {
            (a.0 + (b.0 - a.0) * 2.0 / 3.0, a.1 + (b.1 - a.1) * 2.0 / 3.0)
        };
        let (points, op) = match command {
            MoveTo(p) => (vec![(p.x, p.y)], "m"),
            LineTo(p) => (vec![(p.x, p.y)], "l"),
            CurveTo(a, b, p) => (vec![(a.x, a.y), (b.x, b.y), (p.x, p.y)], "c"),
            QuadTo(c, p) => {
                let (c, p) = ((c.x, c.y), (p.x, p.y));
                (vec![toward(last, c), toward(p, c), p], "c")
            }
            Close => (vec![], "h"),
        };
        for &(x, y) in &points {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            let _ = write!(path, "{} {} ", fmt(x as f64), fmt(y as f64));
            last = (x, y);
        }
        let _ = writeln!(path, "{op}");
    }
    if path.is_empty() {
        return "0 0 0 0 d1\n".into();
    }
    let [x0, y0, x1, y1] = [x0, y0, x1, y1].map(|v| fmt(v as f64));
    format!("{x0} {y0} {x1} {y1} d1\n{path}f\n")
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
    fn finish(self) -> Vec<u8> {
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
    let pack = |bytes: Vec<u8>| {
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(&bytes)?;
        z.finish()
    };
    let (width, height) = img.dimensions();
    let rgb = pack(img.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect())?;
    if img.pixels().all(|p| p[3] == 255) {
        return Ok(put(width, height, "DeviceRGB", "FlateDecode", rgb));
    }
    let alpha = pack(img.pixels().map(|p| p[3]).collect())?;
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
        let pts: Vec<RawSample> = m
            .points
            .iter()
            .map(|p| RawSample::new(p.x, p.y / aspect, 0.5))
            .collect();
        let _ = writeln!(mask_path, "q 1 0 0 {aspect:.12} 0 0 cm");
        mask_path.push_str(&pressure_stroke_stream(
            &pts,
            StrokeStyle {
                tool: InkTool::Pen,
                width: m.width,
                smoothing: SmoothingLevel::Off,
            },
            "#000000",
        ));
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
    let xobj_refs = xrefs
        .iter()
        .map(|(n, id)| format!("/{n} {id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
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
                    erasures,
                    ..
                } => {
                    let s = pressure_stroke_stream(
                        points,
                        StrokeStyle {
                            tool: *tool,
                            width: *width,
                            smoothing: smoothing.unwrap_or_default(),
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
                    color,
                    erasures,
                    ..
                } => {
                    let clusters = engine.outlines(text, *tw, *size, *weight);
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
