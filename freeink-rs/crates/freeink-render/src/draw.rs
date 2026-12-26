//! Draws paper, ink, shapes, text and pictures into a pixmap.

use crate::bands::{draw_strokes, strokes_together};
use crate::eraser::{erase, EraserMarks};
use crate::pdf_rows::arrange;
use crate::resources::RenderResources;
use crate::surface::{stroke_rect, DirtyRect};
use freeink_core::{
    item_bounds, parse_rgba8, ErasureMask, Face, Item, Page, PageTemplate, ShapeKind, PAGE_H,
    PAGE_W,
};
use freeink_ink::{outline, InkTool, RawSample, Ribbon, StrokeStyle};
use std::f64::consts::PI;
use std::ops::Range;
use std::sync::{Arc, Mutex};
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    PixmapMut, PixmapPaint, Rect, Stroke, Transform,
};

pub fn color_from_hex(hex: &str, alpha: f32) -> Color {
    let [r, g, b, _] = parse_rgba8(hex);
    Color::from_rgba8(r, g, b, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn push_arc_cubics(pb: &mut PathBuilder, cx: f64, cy: f64, r: f64, a0: f64, a1: f64) {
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
        pb.cubic_to(
            c1x as f32, c1y as f32, c2x as f32, c2y as f32, x3 as f32, y3 as f32,
        );
    }
}

pub fn build_ribbon_path(ribbon: &Ribbon) -> Option<Path> {
    let mut pb = PathBuilder::new();
    match ribbon {
        Ribbon::Dot { x, y, r } => {
            pb.push_circle(*x as f32, *y as f32, (*r as f32).max(0.2));
        }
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
            if left.is_empty() || right.is_empty() {
                return None;
            }
            pb.move_to(left[0].x as f32, left[0].y as f32);
            if left.len() > 2 {
                for i in 1..(left.len() - 1) {
                    let mx = (left[i].x + left[i + 1].x) * 0.5;
                    let my = (left[i].y + left[i + 1].y) * 0.5;
                    pb.quad_to(left[i].x as f32, left[i].y as f32, mx as f32, my as f32);
                }
            }
            let last_l = *left.last().unwrap();
            pb.line_to(last_l.x as f32, last_l.y as f32);
            push_arc_cubics(
                &mut pb,
                end.x,
                end.y,
                end.r,
                *end_left_angle,
                *end_right_angle,
            );
            let last_r = *right.last().unwrap();
            pb.line_to(last_r.x as f32, last_r.y as f32);
            if right.len() > 2 {
                for i in (1..(right.len() - 1)).rev() {
                    let mx = (right[i].x + right[i - 1].x) * 0.5;
                    let my = (right[i].y + right[i - 1].y) * 0.5;
                    pb.quad_to(right[i].x as f32, right[i].y as f32, mx as f32, my as f32);
                }
            }
            pb.line_to(right[0].x as f32, right[0].y as f32);
            push_arc_cubics(
                &mut pb,
                start.x,
                start.y,
                start.r,
                *start_right_angle,
                *start_left_angle,
            );
            pb.close();
        }
    }
    pb.finish()
}

pub fn draw_paper_template(pixmap: &mut Pixmap, template: PageTemplate, scale: f32) {
    let bg = if template == PageTemplate::Dark {
        Color::from_rgba8(0x24, 0x33, 0x40, 0xff)
    } else {
        Color::WHITE
    };
    pixmap.fill(bg);
    let tf = Transform::from_scale(scale, scale);
    let stroke = Stroke {
        width: 1.0,
        ..Stroke::default()
    };
    let mut line_paint = Paint::default();
    line_paint.set_color_rgba8(0xd8, 0xe6, 0xf7, 0xff);
    line_paint.anti_alias = true;

    match template {
        PageTemplate::Blank | PageTemplate::Dark => {}
        PageTemplate::Ruled => {
            let mut pb = PathBuilder::new();
            let mut y = 31.5_f32;
            while y < PAGE_H as f32 {
                pb.move_to(0.0, y);
                pb.line_to(PAGE_W as f32, y);
                y += 32.0;
            }
            if let Some(p) = pb.finish() {
                pixmap.stroke_path(&p, &line_paint, &stroke, tf, None);
            }
            let mut margin_pb = PathBuilder::new();
            margin_pb.move_to(72.0, 0.0);
            margin_pb.line_to(72.0, PAGE_H as f32);
            let mut margin_paint = Paint::default();
            margin_paint.set_color_rgba8(0xff, 0xce, 0xd0, 0xff);
            if let Some(p) = margin_pb.finish() {
                pixmap.stroke_path(&p, &margin_paint, &stroke, tf, None);
            }
        }
        PageTemplate::Graph => {
            let mut pb = PathBuilder::new();
            let mut x = 0.5_f32;
            while x < PAGE_W as f32 {
                pb.move_to(x, 0.0);
                pb.line_to(x, PAGE_H as f32);
                x += 32.0;
            }
            let mut y = 0.5_f32;
            while y < PAGE_H as f32 {
                pb.move_to(0.0, y);
                pb.line_to(PAGE_W as f32, y);
                y += 32.0;
            }
            if let Some(p) = pb.finish() {
                pixmap.stroke_path(&p, &line_paint, &stroke, tf, None);
            }
        }
        PageTemplate::Dots => {
            let mut dot_paint = Paint::default();
            dot_paint.set_color_rgba8(0xb8, 0xcd, 0xe5, 0xff);
            dot_paint.anti_alias = true;
            let mut pb = PathBuilder::new();
            let mut y = 12.0_f32;
            while y < PAGE_H as f32 {
                let mut x = 12.0_f32;
                while x < PAGE_W as f32 {
                    pb.push_circle(x, y, 1.15);
                    x += 24.0;
                }
                y += 24.0;
            }
            if let Some(p) = pb.finish() {
                pixmap.fill_path(&p, &dot_paint, FillRule::Winding, tf, None);
            }
        }
        PageTemplate::Music => {
            let mut pb = PathBuilder::new();
            let mut y0 = 19.5_f32;
            while y0 < PAGE_H as f32 {
                for t in 0..5 {
                    let y = y0 + t as f32 * 12.0;
                    pb.move_to(0.0, y);
                    pb.line_to(PAGE_W as f32, y);
                }
                y0 += 168.0;
            }
            if let Some(p) = pb.finish() {
                pixmap.stroke_path(&p, &line_paint, &stroke, tf, None);
            }
        }
    }
}

/// The paper, or the original PDF page. Returns false while a better picture is on its way.
pub(crate) fn draw_page_background(
    pixmap: &mut Pixmap,
    page: &Page,
    scale: f32,
    resources: &mut RenderResources,
    wait: bool,
) -> bool {
    let Some(pdf) = &page.pdf else {
        draw_paper_template(pixmap, page.template, scale);
        return true;
    };
    pixmap.fill(Color::WHITE);
    let (w, h) = (pixmap.width(), pixmap.height());
    let (picture, done) = resources.pdfs.get(pdf, w, h, wait);
    if let Some(p) = picture {
        if !pdf.parts.is_empty() && (p.width(), p.height()) == (w, h) {
            arrange(p, &pdf.parts, pixmap);
        } else {
            if (p.width(), p.height()) == (w, h) {
                pixmap.data_mut().copy_from_slice(p.data());
            } else {
                let tf = Transform::from_scale(
                    w as f32 / p.width() as f32,
                    h as f32 / p.height() as f32,
                );
                let paint = PixmapPaint {
                    quality: FilterQuality::Bilinear,
                    ..PixmapPaint::default()
                };
                pixmap.draw_pixmap(0, 0, p.as_ref(), &paint, tf, None);
            }
            if !pdf.parts.is_empty() {
                arrange(&pixmap.clone(), &pdf.parts, pixmap);
            }
        }
    }
    done
}

pub(crate) fn opacity(tool: InkTool) -> f32 {
    match tool {
        InkTool::Highlighter => 0.28,
        InkTool::Pencil => 0.72,
        InkTool::Pen => 1.0,
    }
}

pub fn draw_stroke_on_pixmap(
    pixmap: &mut Pixmap,
    points: &[RawSample],
    style: StrokeStyle,
    color_hex: &str,
    template: PageTemplate,
    scale: f32,
) {
    let mut marks = EraserMarks::default();
    let marks = &Mutex::new(&mut marks);
    let page = (pixmap.width(), pixmap.height());
    let ink = (points, style, color_hex);
    if let Some(shape) = StrokeShape::of(ink, &[], template, scale, page, marks) {
        shape.draw(&mut pixmap.as_mut(), 0);
    }
}

/// Points, looks and color of a stroke.
type Ink<'a> = (&'a [RawSample], StrokeStyle, &'a str);

pub(crate) fn stroke_style(item: &Item) -> Option<Ink<'_>> {
    let Item::Stroke {
        tool,
        color,
        width,
        smoothing,
        points,
        cut,
        ..
    } = item
    else {
        return None;
    };
    let style = StrokeStyle {
        tool: *tool,
        width: *width,
        smoothing: smoothing.unwrap_or_default(),
        cut: *cut,
    };
    Some((points, style, color))
}

/// A stroke, ready to be put on a page or on a band of it.
pub(crate) struct StrokeShape {
    /// The first row of the page with ink, and the one after the last.
    pub rows: (u32, u32),
    ink: ShapeInk,
}

enum ShapeInk {
    Paths(Vec<Path>, Paint<'static>, Transform),
    /// It blends with what is below it, or parts of it are gone.
    Layer(DirtyRect, Pixmap, PixmapPaint),
}

impl StrokeShape {
    /// Whether it needs no layer.
    pub fn is_plain(style: &StrokeStyle, erasures: &[ErasureMask]) -> bool {
        opacity(style.tool) == 1.0 && erasures.is_empty()
    }

    /// `page` is the size of the page in pixels.
    pub fn new(
        item: &Item,
        template: PageTemplate,
        scale: f32,
        page: (u32, u32),
        marks: &Mutex<&mut EraserMarks>,
    ) -> Option<Self> {
        let ink = stroke_style(item)?;
        Self::of(ink, item.erasures(), template, scale, page, marks)
    }

    fn of(
        (points, style, color): Ink,
        erasures: &[ErasureMask],
        template: PageTemplate,
        scale: f32,
        page: (u32, u32),
        marks: &Mutex<&mut EraserMarks>,
    ) -> Option<Self> {
        let outline = outline(points, &style);
        let paths = outline.ribbons.iter().filter_map(build_ribbon_path);
        let paths: Vec<Path> = paths.collect();
        let mut paint = Paint::default();
        paint.set_color(color_from_hex(color, 1.0));
        paint.anti_alias = true;
        let place = Transform::from_scale(scale, scale);
        if Self::is_plain(&style, erasures) {
            let bounds = paths.iter().map(|path| path.bounds());
            let rows = |b: Rect| {
                let (top, bottom) = (b.top() * scale - 1.0, b.bottom() * scale + 2.0);
                (top.max(0.0) as u32, bottom.max(0.0) as u32)
            };
            let rows = bounds.map(rows);
            return Some(Self {
                rows: rows.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?,
                ink: ShapeInk::Paths(paths, paint, place),
            });
        }
        // The layer covers only the stroke: a full-page one made pages of pencil take seconds.
        let rect = stroke_rect(points, style.width, style.tool, scale, page)?;
        let mut layer = Pixmap::new(rect.w, rect.h)?;
        let place = place.post_translate(-(rect.x as f32), -(rect.y as f32));
        for path in &paths {
            layer.fill_path(path, &paint, FillRule::Winding, place, None);
        }
        erase(marks, &mut layer, rect, erasures, scale, page);
        let blend = PixmapPaint {
            opacity: opacity(style.tool),
            blend_mode: stroke_blend(style.tool, template),
            quality: FilterQuality::Nearest,
        };
        Some(Self {
            rows: (rect.y, rect.y + rect.h),
            ink: ShapeInk::Layer(rect, layer, blend),
        })
    }

    /// Onto the rows of the page from `top` on.
    pub fn draw(&self, band: &mut PixmapMut, top: u32) {
        match &self.ink {
            ShapeInk::Paths(paths, paint, place) => {
                let place = place.post_translate(0.0, -(top as f32));
                for path in paths {
                    band.fill_path(path, paint, FillRule::Winding, place, None);
                }
            }
            ShapeInk::Layer(rect, layer, blend) => {
                let y = rect.y as i32 - top as i32;
                let place = Transform::identity();
                band.draw_pixmap(rect.x as i32, y, layer.as_ref(), blend, place, None);
            }
        }
    }
}

pub(crate) fn stroke_blend(tool: InkTool, template: PageTemplate) -> BlendMode {
    if tool == InkTool::Highlighter && template != PageTemplate::Dark {
        BlendMode::Multiply
    } else {
        BlendMode::SourceOver
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_shape_on_pixmap(
    pixmap: &mut Pixmap,
    shape: ShapeKind,
    x: f64,
    y: f64,
    x2: f64,
    y2: f64,
    width: f64,
    color_hex: &str,
    scale: f32,
    (left, top): (u32, u32),
) {
    let mut pb = PathBuilder::new();
    let (xf, yf, x2f, y2f) = (x as f32, y as f32, x2 as f32, y2 as f32);
    let (w, h) = (x2f - xf, y2f - yf);
    match shape {
        ShapeKind::Rect => {
            if let Some(r) = Rect::from_ltrb(xf.min(x2f), yf.min(y2f), xf.max(x2f), yf.max(y2f)) {
                pb.push_rect(r);
            }
        }
        ShapeKind::Triangle => {
            pb.move_to(xf + w * 0.5, yf);
            pb.line_to(x2f, y2f);
            pb.line_to(xf, y2f);
            pb.close();
        }
        ShapeKind::Ellipse => {
            let rx = (w * 0.5).abs().max(1.0);
            let ry = (h * 0.5).abs().max(1.0);
            if let Some(r) = Rect::from_ltrb(
                xf + w * 0.5 - rx,
                yf + h * 0.5 - ry,
                xf + w * 0.5 + rx,
                yf + h * 0.5 + ry,
            ) {
                pb.push_oval(r);
            }
        }
        ShapeKind::Line | ShapeKind::Arrow => {
            pb.move_to(xf, yf);
            pb.line_to(x2f, y2f);
            if shape == ShapeKind::Arrow {
                let a = (h as f64).atan2(w as f64);
                let r = (width * 5.0).max(12.0);
                pb.move_to(
                    (x2 - r * (a - 0.45).cos()) as f32,
                    (y2 - r * (a - 0.45).sin()) as f32,
                );
                pb.line_to(x2f, y2f);
                pb.line_to(
                    (x2 - r * (a + 0.45).cos()) as f32,
                    (y2 - r * (a + 0.45).sin()) as f32,
                );
            }
        }
    }
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color_from_hex(color_hex, 1.0));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: width as f32,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            Transform::from_scale(scale, scale).post_translate(-(left as f32), -(top as f32)),
            None,
        );
    }
}

/// The pixels an item can touch, with room for letters and arrow heads that reach out.
pub(crate) fn item_rect(
    item: &Item,
    scale: f32,
    pixmap: &Pixmap,
    resources: Option<&RenderResources>,
) -> Option<DirtyRect> {
    if let Some((points, style, _)) = stroke_style(item) {
        let page = (pixmap.width(), pixmap.height());
        return stroke_rect(points, style.width, style.tool, scale, page);
    }
    // A text is never drawn with smaller letters or a shorter line than this, see `TextEngine`.
    let [least_size, least_width] = [4.2, 20.0].map(|pixels| pixels / f64::from(scale));
    let mut b = item_bounds(item, &|text, width, size, face| {
        let (width, size) = (width.max(least_width), size.max(least_size));
        resources.map_or(0.0, |r| r.text.borrow_mut().height(text, width, size, face))
    });
    if let Item::Text { size, .. } = item {
        // A letter may be wider than its line.
        b.w = b.w.max(least_width) + size.max(least_size) * 2.0;
    }
    DirtyRect::around(b, scale, pixmap)
}

pub fn draw_item_with_resources(
    pixmap: &mut Pixmap,
    item: &Item,
    template: PageTemplate,
    scale: f32,
    mut resources: Option<&mut RenderResources>,
) {
    let erasures = item.erasures();
    let page = (pixmap.width(), pixmap.height());
    let mut own = EraserMarks::default();
    if matches!(item, Item::Stroke { .. }) {
        let marks = &Mutex::new(resources.map_or(&mut own, |r| &mut r.marks));
        if let Some(shape) = StrokeShape::new(item, template, scale, page, marks) {
            shape.draw(&mut pixmap.as_mut(), 0);
        }
        return;
    }

    // `corner` is where `target` starts on the page, in pixels.
    let draw_unmasked =
        |target: &mut Pixmap, res: Option<&mut RenderResources>, corner: (u32, u32)| match item {
            Item::Shape {
                shape,
                x,
                y,
                x2,
                y2,
                width,
                color,
                ..
            } => {
                draw_shape_on_pixmap(
                    target, *shape, *x, *y, *x2, *y2, *width, color, scale, corner,
                );
            }
            Item::Text {
                text,
                x,
                y,
                w,
                size,
                weight,
                font: family,
                color,
                ..
            } => {
                if let Some(r) = res {
                    let weight = *weight;
                    let face = Face { family, weight };
                    r.text
                        .get_mut()
                        .draw_text(target, text, *x, *y, *w, *size, face, color, scale, corner);
                }
            }
            Item::Image {
                src, x, y, w, h, ..
            } => {
                if let Some(r) = res {
                    if let Some(img) = r.images.get_or_decode(src, *w as f32 * scale) {
                        let sx = (*w as f32 * scale) / img.width().max(1) as f32;
                        let sy = (*h as f32 * scale) / img.height().max(1) as f32;
                        let tf = Transform::from_scale(sx, sy).post_translate(
                            *x as f32 * scale - corner.0 as f32,
                            *y as f32 * scale - corner.1 as f32,
                        );
                        let paint = PixmapPaint {
                            opacity: 1.0,
                            blend_mode: BlendMode::SourceOver,
                            quality: FilterQuality::Bilinear,
                        };
                        target.draw_pixmap(0, 0, img.as_ref(), &paint, tf, None);
                    }
                }
            }
            Item::Stroke { .. } => {}
        };

    if erasures.is_empty() {
        draw_unmasked(pixmap, resources, (0, 0));
        return;
    }
    let part = item_rect(item, scale, pixmap, resources.as_deref());
    let layer = part.and_then(|part| Some((part, Pixmap::new(part.w, part.h)?)));
    if let Some((part, mut scratch)) = layer {
        draw_unmasked(&mut scratch, resources.as_deref_mut(), (part.x, part.y));
        let marks = &Mutex::new(resources.map_or(&mut own, |r| &mut r.marks));
        erase(marks, &mut scratch, part, erasures, scale, page);
        pixmap.draw_pixmap(
            part.x as i32,
            part.y as i32,
            scratch.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
}

/// Draws the first of these items, or many strokes at once. Returns how many it were. Only `rows` of the
/// page are needed.
pub(crate) fn draw_first(
    pixmap: &mut Pixmap,
    items: &[&Arc<Item>],
    template: PageTemplate,
    scale: f32,
    resources: &mut RenderResources,
    rows: Range<u32>,
) -> usize {
    let page = (pixmap.width(), pixmap.height());
    let strokes = strokes_together(items, scale, page);
    if strokes > 0 {
        let marks = &mut resources.marks;
        draw_strokes(pixmap, &items[..strokes], template, scale, marks, rows);
        return strokes;
    }
    draw_item_with_resources(pixmap, items[0], template, scale, Some(resources));
    1
}

pub(crate) fn draw_items(
    pixmap: &mut Pixmap,
    items: &[&Arc<Item>],
    template: PageTemplate,
    scale: f32,
    resources: &mut RenderResources,
    rows: Range<u32>,
) {
    let mut drawn = 0;
    while drawn < items.len() {
        drawn += draw_first(
            pixmap,
            &items[drawn..],
            template,
            scale,
            resources,
            rows.clone(),
        );
    }
}

pub fn draw_item(pixmap: &mut Pixmap, item: &Item, template: PageTemplate, scale: f32) {
    draw_item_with_resources(pixmap, item, template, scale, None);
}
