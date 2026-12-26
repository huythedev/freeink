//! Writes ink, shapes, paper and text as PDF drawing commands.

use super::PdfWriter;
use freeink_core::{parse_rgba8, PageTemplate, ShapeKind, PAGE_H, PAGE_W};
use freeink_ink::{outline, Point2, RawSample, Ribbon, StrokeStyle, PATH_BATCH_SIZE};
use freeink_render::{OutlineCommand, TextCluster, TEXT_EM};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt::{Display, Formatter, Write as _};

/// A number in thousandths, written without zeros at its end. A page of ink has 100,000 of them.
pub(super) struct Thousandths(i64);

pub(super) fn fmt(x: f64) -> Thousandths {
    let finite = if x.is_finite() { x } else { 0.0 };
    Thousandths((finite * 1000.0).round() as i64)
}

/// A place in ink: a hundredth of a dot is finer than any printer.
fn ink(x: f64) -> Thousandths {
    fmt((x * 100.0).round() / 100.0)
}

impl Display for Thousandths {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        if self.0 < 0 {
            f.write_char('-')?;
        }
        let (whole, rest) = (self.0.unsigned_abs() / 1000, self.0.unsigned_abs() % 1000);
        write!(f, "{whole}")?;
        match (rest / 100, rest / 10 % 10, rest % 10) {
            (0, 0, 0) => Ok(()),
            (a, 0, 0) => write!(f, ".{a}"),
            (a, b, 0) => write!(f, ".{a}{b}"),
            (a, b, c) => write!(f, ".{a}{b}{c}"),
        }
    }
}

pub(super) fn rgb(hex: &str) -> String {
    let [r, g, b, _] = parse_rgba8(hex);
    format!(
        "{} {} {}",
        fmt(r as f64 / 255.0),
        fmt(g as f64 / 255.0),
        fmt(b as f64 / 255.0)
    )
}

fn write_arc_bezier(s: &mut String, cx: f64, cy: f64, r: f64, a0: f64, a1: f64) {
    let mut delta = a1 - a0;
    while delta > 0.0 {
        delta -= 2.0 * PI;
    }
    while delta <= -2.0 * PI {
        delta += 2.0 * PI;
    }
    if delta.abs() < 1e-4 {
        return;
    }
    let steps = (delta.abs() / (PI * 0.5)).ceil().max(1.0) as usize;
    let step = delta / steps as f64;
    let k = (4.0 / 3.0) * (step * 0.25).tan();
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
            ink(c1x),
            ink(c1y),
            ink(c2x),
            ink(c2y),
            ink(x3),
            ink(y3)
        );
    }
}

fn write_quad_edge(s: &mut String, pts: &[Point2], reverse: bool) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let at = |i: usize| if reverse { pts[n - 1 - i] } else { pts[i] };
    if n == 2 {
        let p = at(1);
        let _ = writeln!(s, "{} {} l", ink(p.x), ink(p.y));
        return;
    }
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
            ink(c1x),
            ink(c1y),
            ink(c2x),
            ink(c2y),
            ink(end.x),
            ink(end.y)
        );
        prev = end;
    }
    let last = at(n - 1);
    let _ = writeln!(s, "{} {} l", ink(last.x), ink(last.y));
}

fn write_filled_circle(s: &mut String, cx: f64, cy: f64, r: f64) {
    let k = 0.552_284_749_8;
    let _ = writeln!(s, "{} {} m", ink(cx + r), ink(cy));
    for c in [
        [cx + r, cy + k * r, cx + k * r, cy + r, cx, cy + r],
        [cx - k * r, cy + r, cx - r, cy + k * r, cx - r, cy],
        [cx - r, cy - k * r, cx - k * r, cy - r, cx, cy - r],
        [cx + k * r, cy - r, cx + r, cy - k * r, cx + r, cy],
    ] {
        let _ = writeln!(
            s,
            "{} {} {} {} {} {} c",
            ink(c[0]),
            ink(c[1]),
            ink(c[2]),
            ink(c[3]),
            ink(c[4]),
            ink(c[5])
        );
    }
    s.push_str("h\n");
}

pub(super) fn pressure_stroke_stream(
    points: &[RawSample],
    style: StrokeStyle,
    color_hex: &str,
) -> String {
    let o = outline(points, &style);
    if o.ribbons.is_empty() {
        return String::new();
    }
    let mut s = String::with_capacity(o.points.len() * 80 + 64);
    let _ = writeln!(s, "q /GS100 gs {} rg", rgb(color_hex));
    let mut parts = 0usize;
    for ribbon in &o.ribbons {
        match ribbon {
            Ribbon::Dot { x, y, r } => write_filled_circle(&mut s, *x, *y, *r),
            Ribbon::Strip {
                start,
                end,
                left,
                right,
                end_left_angle,
                end_right_angle,
                start_right_angle,
                start_left_angle,
            } => {
                let _ = writeln!(s, "{} {} m", ink(left[0].x), ink(left[0].y));
                write_quad_edge(&mut s, left, false);
                write_arc_bezier(
                    &mut s,
                    end.x,
                    end.y,
                    end.r,
                    *end_left_angle,
                    *end_right_angle,
                );
                let lr = right.last().unwrap();
                let _ = writeln!(s, "{} {} l", ink(lr.x), ink(lr.y));
                write_quad_edge(&mut s, right, true);
                write_arc_bezier(
                    &mut s,
                    start.x,
                    start.y,
                    start.r,
                    *start_right_angle,
                    *start_left_angle,
                );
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

pub(super) fn paper_stream(template: PageTemplate, include_bg: bool) -> String {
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

pub(super) fn shape_stream(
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
pub(super) struct PdfText {
    codes: HashMap<(String, String), usize>,
    /// Width, meaning and drawing, by code.
    chars: Vec<(f64, String, String)>,
}

impl PdfText {
    pub(super) fn stream(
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

    pub(super) fn write_fonts(&self, w: &mut PdfWriter, fonts_id: usize) {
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
    let mut path = String::with_capacity(commands.len() * 24);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut last = (0.0, 0.0);
    for command in commands {
        // PDF has no quadratic curves; the same curve has cubic handles 2/3 of the way.
        let toward = |a: (f32, f32), b: (f32, f32)| {
            (a.0 + (b.0 - a.0) * 2.0 / 3.0, a.1 + (b.1 - a.1) * 2.0 / 3.0)
        };
        let (pts, count, op) = match command {
            MoveTo(p) => ([(p.x, p.y), (0.0, 0.0), (0.0, 0.0)], 1, "m"),
            LineTo(p) => ([(p.x, p.y), (0.0, 0.0), (0.0, 0.0)], 1, "l"),
            CurveTo(a, b, p) => ([(a.x, a.y), (b.x, b.y), (p.x, p.y)], 3, "c"),
            QuadTo(c, p) => {
                let (c, p) = ((c.x, c.y), (p.x, p.y));
                ([toward(last, c), toward(p, c), p], 3, "c")
            }
            Close => ([(0.0, 0.0); 3], 0, "h"),
        };
        for &(x, y) in &pts[..count] {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short_and_never_exponents() {
        let all = [0.0, -0.0004, 12.0, -3.5, 0.07, 816.1236, 1e6, f64::NAN];
        let text = all.map(|x| fmt(x).to_string());
        let expected = ["0", "0", "12", "-3.5", "0.07", "816.124", "1000000", "0"];
        assert_eq!(text, expected);
        assert_eq!(ink(-8.126).to_string(), "-8.13");
    }
}
