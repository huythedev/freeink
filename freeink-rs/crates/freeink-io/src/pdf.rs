//! Pure-Rust vector `%PDF-1.4` exporter matching `vector-pdf.js`.
//!
//! Emits smooth cubic-Bézier spline ribbons inside isolated transparency Form
//! XObjects, `/BM /Multiply` highlighters on light paper, `/SMask /Luminosity`
//! pixel-eraser masks, aligned paper templates, and deduplicated JPEG images.

use crate::files::decode_data_url_jpeg;
use crate::IoError;
use freeink_core::{parse_rgba8, ErasureMask, Item, Page, PageTemplate, ShapeKind, PAGE_H, PAGE_W};
use freeink_ink::{
    outline, InkTool, Point2, RawSample, Ribbon, SmoothingLevel, StrokeStyle, PATH_BATCH_SIZE,
};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt::Write as _;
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

fn pdf_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('(');
    for ch in s.chars() {
        let code = ch as u32;
        if code == 10 || code == 13 {
            out.push(' ');
            continue;
        }
        if code > 255 || (code < 32 && code != 9) {
            out.push('?');
            continue;
        }
        if matches!(ch, '(' | ')' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push(')');
    out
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

fn text_stream(text: &str, x: f64, y: f64, w: f64, size: f64, color: &str) -> String {
    let mut s = format!("q {} rg\n", rgb(color));
    let mut line_idx = 0usize;
    for raw in text.split('\n') {
        let mut acc = String::new();
        for part in raw.split_whitespace() {
            let candidate = if acc.is_empty() {
                part.to_string()
            } else {
                format!("{acc} {part}")
            };
            if !acc.is_empty() && candidate.chars().count() as f64 * size * 0.55 > w {
                let ty = y + line_idx as f64 * size * 1.44 + size;
                let _ = writeln!(
                    s,
                    "BT /F1 {} Tf 1 0 0 -1 {} {} Tm {} Tj ET",
                    fmt(size),
                    fmt(x),
                    fmt(ty),
                    pdf_literal(&acc)
                );
                line_idx += 1;
                acc = part.to_string();
            } else {
                acc = candidate;
            }
        }
        let ty = y + line_idx as f64 * size * 1.44 + size;
        let _ = writeln!(
            s,
            "BT /F1 {} Tf 1 0 0 -1 {} {} Tm {} Tj ET",
            fmt(size),
            fmt(x),
            fmt(ty),
            pdf_literal(&acc)
        );
        line_idx += 1;
    }
    s.push_str("Q\n");
    s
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

#[allow(clippy::too_many_arguments)]
fn wrap_masked(
    cmd: String,
    erasures: &[ErasureMask],
    w: &mut PdfWriter,
    xrefs: &mut Vec<(String, usize)>,
    mask_states: &mut Vec<(String, usize)>,
    font_id: usize,
    gs100: usize,
    gs72: usize,
    gs28: usize,
    gs28m: usize,
) -> String {
    if cmd.is_empty() || erasures.is_empty() {
        return cmd;
    }
    let mut mask_path = "q 1 g 0 0 816 1056 re f Q\n".to_string();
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
        format!("<</Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 816 1056] /Group <</S /Transparency /CS /DeviceGray /I true>> /Resources <</ExtGState <</GS100 {gs100} 0 R>>>> /Length {}>>", mask_bytes.len()),
        Some(mask_bytes),
    );
    let gs_id = w.alloc();
    let gs_name = format!("Erase{}", mask_states.len());
    w.put(
        gs_id,
        format!("<</Type /ExtGState /SMask <</S /Luminosity /G {mask_id} 0 R /BC [1]>>>>"),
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
        format!("<</Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 816 1056] /Group <</S /Transparency /CS /DeviceRGB /I true>> /Resources <</Font <</F1 {font_id} 0 R>> /ExtGState <</GS100 {gs100} 0 R /GS72 {gs72} 0 R /GS28 {gs28} 0 R /GS28M {gs28m} 0 R>> /XObject <<{xobj_refs}>>>> /Length {}>>", item_bytes.len()),
        Some(item_bytes),
    );
    xrefs.push((item_name.clone(), item_id));
    format!("q /{gs_name} gs /{item_name} Do Q\n")
}

pub fn create_vector_pdf(pages: &[Page], options: PdfExportOptions) -> Result<Vec<u8>, IoError> {
    if pages.is_empty() {
        return Err(IoError::Invalid("No pages to export".into()));
    }
    let mut w = PdfWriter::new();
    let root_id = w.alloc();
    let pages_id = w.alloc();
    let font_id = w.alloc();
    let gs100 = w.alloc();
    let gs72 = w.alloc();
    let gs28 = w.alloc();
    let gs28m = w.alloc();
    w.put(
        font_id,
        "<</Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding>>".into(),
        None,
    );
    w.put(gs100, "<</Type /ExtGState /CA 1 /ca 1>>".into(), None);
    w.put(gs72, "<</Type /ExtGState /CA .72 /ca .72>>".into(), None);
    w.put(gs28, "<</Type /ExtGState /CA .28 /ca .28>>".into(), None);
    w.put(
        gs28m,
        "<</Type /ExtGState /CA .28 /ca .28 /BM /Multiply>>".into(),
        None,
    );

    let mut kids = Vec::with_capacity(pages.len());
    let mut image_objects: HashMap<Arc<str>, usize> = HashMap::new();

    for page in pages {
        let page_id = w.alloc();
        let content_id = w.alloc();
        let mut xrefs: Vec<(String, usize)> = Vec::new();
        let mut mask_states: Vec<(String, usize)> = Vec::new();
        let mut stream = format!(
            "q .75 0 0 -.75 0 792 cm\n{}",
            paper_stream(page.template, options.include_background)
        );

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
                        format!("<</Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 816 1056] /Group <</S /Transparency /CS /DeviceRGB /I true>> /Resources <</ExtGState <</GS100 {gs100} 0 R>>>> /Length {}>>", bytes.len()),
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
                        font_id,
                        gs100,
                        gs72,
                        gs28,
                        gs28m,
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
                        font_id,
                        gs100,
                        gs72,
                        gs28,
                        gs28m,
                    ));
                }
                Item::Text {
                    text,
                    x,
                    y,
                    w: tw,
                    size,
                    color,
                    erasures,
                    ..
                } => {
                    let cmd = text_stream(text, *x, *y, *tw, *size, color);
                    stream.push_str(&wrap_masked(
                        cmd,
                        erasures,
                        &mut w,
                        &mut xrefs,
                        &mut mask_states,
                        font_id,
                        gs100,
                        gs72,
                        gs28,
                        gs28m,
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
                        let (jpeg, jw, jh) = decode_data_url_jpeg(src)?;
                        let id = w.alloc();
                        w.put(
                            id,
                            format!("<</Type /XObject /Subtype /Image /Width {jw} /Height {jh} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {}>>", jpeg.len()),
                            Some(jpeg),
                        );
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
                        font_id,
                        gs100,
                        gs72,
                        gs28,
                        gs28m,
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
            format!("<</Type /Page /Parent {pages_id} 0 R /MediaBox [0 0 612 792] /Resources <</Font <</F1 {font_id} 0 R>> /ExtGState <</GS100 {gs100} 0 R /GS72 {gs72} 0 R /GS28 {gs28} 0 R /GS28M {gs28m} 0 R {gs_extra}>> /XObject <<{xobj_str}>>>> /Contents {content_id} 0 R>>"),
            None,
        );
        kids.push(format!("{page_id} 0 R"));
    }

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
    Ok(w.finish())
}
