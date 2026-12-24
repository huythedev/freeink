//! Draws paper, ink, shapes, text and pictures into a pixmap.

use crate::pdf_rows::arrange;
use crate::resources::RenderResources;
use crate::surface::{stroke_rect, DirtyRect};
use freeink_core::{
    item_bounds, parse_rgba8, ErasureMask, Face, Item, Page, PageTemplate, ShapeKind, PAGE_H,
    PAGE_W,
};
use freeink_ink::{outline, InkTool, RawSample, Ribbon, StrokeStyle};
use std::f64::consts::PI;
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Rect, Stroke, Transform,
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
            points,
            left,
            right,
            end_left_angle,
            end_right_angle,
            start_right_angle,
            start_left_angle,
            ..
        } => {
            if left.is_empty() || right.is_empty() || points.is_empty() {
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
            let end = *points.last().unwrap();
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
            let start = points[0];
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
        if (p.width(), p.height()) == (w, h) {
            pixmap.data_mut().copy_from_slice(p.data());
        } else {
            let tf =
                Transform::from_scale(w as f32 / p.width() as f32, h as f32 / p.height() as f32);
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
    done
}

/// `x` and `y` are where `pixmap` starts on the page, in pixels.
fn apply_erasures(pixmap: &mut Pixmap, erasures: &[ErasureMask], scale: f32, x: f32, y: f32) {
    if erasures.is_empty() {
        return;
    }
    let mut erase_paint = Paint::default();
    erase_paint.set_color(Color::BLACK);
    erase_paint.blend_mode = BlendMode::DestinationOut;
    erase_paint.anti_alias = true;
    for mask in erasures {
        let aspect = mask.aspect.unwrap_or(1.0);
        let (points, style) = mask.stroke();
        let mo = outline(&points, &style);
        let tf = Transform::from_scale(scale, scale * aspect as f32).post_translate(-x, -y);
        for ribbon in &mo.ribbons {
            if let Some(path) = build_ribbon_path(ribbon) {
                pixmap.fill_path(&path, &erase_paint, FillRule::Winding, tf, None);
            }
        }
    }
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
    erasures: &[ErasureMask],
) {
    let o = outline(points, &style);
    if o.ribbons.is_empty() {
        return;
    }
    let alpha = opacity(style.tool);
    let tf = Transform::from_scale(scale, scale);

    if alpha == 1.0 && erasures.is_empty() {
        let mut paint = Paint::default();
        paint.set_color(color_from_hex(color_hex, 1.0));
        paint.anti_alias = true;
        for path in o.ribbons.iter().filter_map(build_ribbon_path) {
            pixmap.fill_path(&path, &paint, FillRule::Winding, tf, None);
        }
        return;
    }

    // The layer covers only the stroke: a full-page one made pages of pencil take seconds.
    let Some(rect) = stroke_rect(points, style.width, style.tool, scale, pixmap) else {
        return;
    };
    let Some(mut scratch) = Pixmap::new(rect.w, rect.h) else {
        return;
    };
    let (x, y) = (rect.x as f32, rect.y as f32);
    let tf = tf.post_translate(-x, -y);
    let mut opaque = Paint::default();
    opaque.set_color(color_from_hex(color_hex, 1.0));
    opaque.anti_alias = true;
    for ribbon in &o.ribbons {
        if let Some(path) = build_ribbon_path(ribbon) {
            scratch.fill_path(&path, &opaque, FillRule::Winding, tf, None);
        }
    }
    apply_erasures(&mut scratch, erasures, scale, x, y);
    let comp = PixmapPaint {
        opacity: alpha,
        blend_mode: stroke_blend(style.tool, template),
        quality: FilterQuality::Nearest,
    };
    pixmap.draw_pixmap(
        rect.x as i32,
        rect.y as i32,
        scratch.as_ref(),
        &comp,
        Transform::identity(),
        None,
    );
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
    let mut b = item_bounds(item, &|text, width, size, face| {
        resources.map_or(0.0, |r| r.text.borrow_mut().height(text, width, size, face))
    });
    if let Item::Text { size, .. } = item {
        b.w += size * 2.0; // a letter may be wider than its line
    }
    DirtyRect::around(b, scale, pixmap)
}

pub fn draw_item_with_resources(
    pixmap: &mut Pixmap,
    item: &Item,
    template: PageTemplate,
    scale: f32,
    resources: Option<&mut RenderResources>,
) {
    let erasures = item.erasures();
    if let Item::Stroke {
        tool,
        color,
        width,
        smoothing,
        points,
        cut,
        ..
    } = item
    {
        draw_stroke_on_pixmap(
            pixmap,
            points,
            StrokeStyle {
                tool: *tool,
                width: *width,
                smoothing: smoothing.unwrap_or_default(),
                cut: *cut,
            },
            color,
            template,
            scale,
            erasures,
        );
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
        draw_unmasked(&mut scratch, resources, (part.x, part.y));
        apply_erasures(&mut scratch, erasures, scale, part.x as f32, part.y as f32);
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

pub fn draw_item(pixmap: &mut Pixmap, item: &Item, template: PageTemplate, scale: f32) {
    draw_item_with_resources(pixmap, item, template, scale, None);
}
