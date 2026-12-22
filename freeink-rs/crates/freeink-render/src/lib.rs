//! Headless `tiny-skia` Wet/Dry page renderer for FreeInk v1.0.0.
//!
//! Renders smooth quadratic-edge spline ribbons from `freeink-ink`,
//! `BlendMode::Multiply` highlighters, pixel-eraser `DestinationOut` masks
//! (including elliptical `aspect` support on all item kinds), `cosmic-text`
//! Unicode/Vietnamese text, cached raster images, and PNG/JPEG exports.

pub mod pdf_pages;
pub mod resources;

pub use cosmic_text::Command as OutlineCommand;
pub use pdf_pages::{guarded, pdf_page_infos, PdfPageInfo, PdfPictures};
pub use resources::{ImageCache, RenderResources, TextCluster, TextEngine, TEXT_EM};

use freeink_core::{
    parse_rgba8, stroke_bounds, ErasureMask, Item, Page, PageTemplate, ShapeKind, PAGE_H, PAGE_W,
};
use freeink_ink::{outline, InkTool, RawSample, Ribbon, StrokeStyle};
use image::{ColorType, ImageFormat};
use std::f64::consts::PI;
use std::io::Cursor;
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Rect, Stroke, Transform,
};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl DirtyRect {
    pub fn union(self, other: Self) -> Self {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.w).max(other.x + other.w);
        let y1 = (self.y + self.h).max(other.y + other.h);
        Self {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }

    pub fn from_page_box(
        bx: f64,
        by: f64,
        bw: f64,
        bh: f64,
        scale: f32,
        max_w: u32,
        max_h: u32,
    ) -> Option<Self> {
        let s = scale as f64;
        let x0 = (bx * s).floor().max(0.0) as u32;
        let y0 = (by * s).floor().max(0.0) as u32;
        let x1 = ((bx + bw) * s).ceil().max(0.0).min(max_w as f64) as u32;
        let y1 = ((by + bh) * s).ceil().max(0.0).min(max_h as f64) as u32;
        if x1 > x0 && y1 > y0 {
            Some(Self {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
            })
        } else {
            None
        }
    }
}

/// Pixels a stroke can touch, with room for anti-aliasing.
fn stroke_rect(
    points: &[RawSample],
    width: f64,
    tool: InkTool,
    scale: f32,
    pixmap: &Pixmap,
) -> Option<DirtyRect> {
    let b = stroke_bounds(points, width, tool);
    let pad = (width * 3.0).max(12.0);
    DirtyRect::from_page_box(
        b.x - pad,
        b.y - pad,
        b.w + pad * 2.0,
        b.h + pad * 2.0,
        scale,
        pixmap.width(),
        pixmap.height(),
    )
}

/// Backend-agnostic rendering seam so a future GPU-compute `Vello` backend
/// can replace `tiny-skia` without changing app or input logic.
pub trait PageRenderer {
    fn rebuild_dry(&mut self, page: &Page);
    fn paint_wet(
        &mut self,
        points: &[RawSample],
        style: StrokeStyle,
        color_hex: &str,
        template: PageTemplate,
    ) -> Option<DirtyRect>;
    fn commit_stroke(&mut self, item: &Item, template: PageTemplate) -> Option<DirtyRect>;
    fn clear_wet(&mut self) -> Option<DirtyRect>;
}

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
fn draw_page_background(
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
    }
    done
}

/// Pixels of a page `height` tall.
fn page_pixels(height: f64, scale: f32) -> (u32, u32) {
    let pixels = |v: f64| (v as f32 * scale).round().max(1.0) as u32;
    (pixels(PAGE_W), pixels(height))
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
    let alpha = match style.tool {
        InkTool::Highlighter => 0.28,
        InkTool::Pencil => 0.72,
        InkTool::Pen => 1.0,
    };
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

fn stroke_blend(tool: InkTool, template: PageTemplate) -> BlendMode {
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
            Transform::from_scale(scale, scale),
            None,
        );
    }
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

    let draw_unmasked = |target: &mut Pixmap, res: Option<&mut RenderResources>| match item {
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
            draw_shape_on_pixmap(target, *shape, *x, *y, *x2, *y2, *width, color, scale);
        }
        Item::Text {
            text,
            x,
            y,
            w,
            size,
            weight,
            color,
            ..
        } => {
            if let Some(r) = res {
                r.text
                    .get_mut()
                    .draw_text(target, text, *x, *y, *w, *size, *weight, color, scale);
            }
        }
        Item::Image {
            src, x, y, w, h, ..
        } => {
            if let Some(r) = res {
                if let Some(img) = r.images.get_or_decode(src, *w as f32 * scale) {
                    let sx = (*w as f32 * scale) / img.width().max(1) as f32;
                    let sy = (*h as f32 * scale) / img.height().max(1) as f32;
                    let tf = Transform::from_scale(sx, sy)
                        .post_translate(*x as f32 * scale, *y as f32 * scale);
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
        draw_unmasked(pixmap, resources);
    } else if let Some(mut scratch) = Pixmap::new(pixmap.width(), pixmap.height()) {
        draw_unmasked(&mut scratch, resources);
        apply_erasures(&mut scratch, erasures, scale, 0.0, 0.0);
        pixmap.draw_pixmap(
            0,
            0,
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

/// Draw items on a transparent page, to show them above it while they are dragged.
pub fn render_items(
    items: &[std::sync::Arc<Item>],
    template: PageTemplate,
    height: f64,
    scale: f32,
    resources: &mut RenderResources,
) -> Option<Pixmap> {
    let (w, h) = page_pixels(height, scale);
    let mut pixmap = Pixmap::new(w, h)?;
    for item in items {
        draw_item_with_resources(&mut pixmap, item, template, scale, Some(resources));
    }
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
    let (w, h) = page_pixels(page.height(), s);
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
    for item in &page.items {
        draw_item_with_resources(&mut pixmap, item, page.template, s, Some(resources));
    }
    Ok(pixmap)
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
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for px in pixmap.pixels() {
                let d = px.demultiply();
                rgba.extend_from_slice(&[d.red(), d.green(), d.blue(), d.alpha()]);
            }
            image::write_buffer_with_format(
                &mut out,
                &rgba,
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

/// Dual-layer Wet/Dry surface mirroring DirectInk's compositor architecture.
pub struct WetDrySurface {
    pub dry: Pixmap,
    /// Allocated on first use: most pages on screen are never drawn on.
    wet: Option<Pixmap>,
    wet_blend: BlendMode,
    pub scale: f32,
    pub last_wet_dirty: Option<DirtyRect>,
}

impl WetDrySurface {
    pub fn new(scale: f32) -> Self {
        Self::with_height(scale, PAGE_H)
    }

    fn with_height(scale: f32, height: f64) -> Self {
        let s = scale.clamp(0.4, 4.0);
        let (w, h) = page_pixels(height, s);
        Self {
            dry: Pixmap::new(w, h).expect("allocate dry pixmap"),
            wet: None,
            wet_blend: BlendMode::SourceOver,
            scale: s,
            last_wet_dirty: None,
        }
    }

    pub fn resize(&mut self, scale: f32, height: f64) {
        let s = scale.clamp(0.4, 4.0);
        let size = (self.dry.width(), self.dry.height());
        if s != self.scale || size != page_pixels(height, s) {
            *self = Self::with_height(s, height);
        }
    }

    /// Returns false when the PDF behind the page is still being drawn: rebuild again then.
    /// `wait` draws it at once instead.
    pub fn rebuild_dry_with_resources(
        &mut self,
        page: &Page,
        resources: &mut RenderResources,
        wait: bool,
    ) -> bool {
        let done = draw_page_background(&mut self.dry, page, self.scale, resources, wait);
        for item in &page.items {
            draw_item_with_resources(
                &mut self.dry,
                item,
                page.template,
                self.scale,
                Some(resources),
            );
        }
        self.clear_wet();
        done
    }

    fn clear_rect_bytes(pixmap: &mut Pixmap, rect: DirtyRect) {
        let stride = pixmap.width() as usize * 4;
        let data = pixmap.data_mut();
        let row_start = rect.x as usize * 4;
        let row_bytes = rect.w as usize * 4;
        for y in rect.y..(rect.y + rect.h) {
            let offset = y as usize * stride + row_start;
            data[offset..offset + row_bytes].fill(0);
        }
    }

    pub fn composite_rgba_patch(&self, rect: DirtyRect) -> Vec<u8> {
        let mut out = Vec::with_capacity((rect.w * rect.h * 4) as usize);
        let stride = self.dry.width() as usize;
        let multiply = self.wet_blend == BlendMode::Multiply;
        // Without wet ink the paper is copied as it is: it is always opaque.
        let wet = self.wet.as_ref().filter(|_| self.last_wet_dirty.is_some());
        for y in rect.y..(rect.y + rect.h) {
            let start = y as usize * stride + rect.x as usize;
            let row = start..start + rect.w as usize;
            let Some(wet) = wet else {
                out.extend_from_slice(&self.dry.data()[row.start * 4..row.end * 4]);
                continue;
            };
            for (d, w) in self.dry.pixels()[row.clone()]
                .iter()
                .zip(&wet.pixels()[row])
            {
                let inv = 255 - w.alpha() as u32;
                let mix = |d: u8, w: u8| {
                    let (d, w) = (d as u32, w as u32);
                    let ink = if multiply { (w * d + 127) / 255 } else { w };
                    (ink + (d * inv + 127) / 255).min(255) as u8
                };
                out.extend_from_slice(&[
                    mix(d.red(), w.red()),
                    mix(d.green(), w.green()),
                    mix(d.blue(), w.blue()),
                    255,
                ]);
            }
        }
        out
    }

    pub fn full_rect(&self) -> DirtyRect {
        DirtyRect {
            x: 0,
            y: 0,
            w: self.dry.width(),
            h: self.dry.height(),
        }
    }
}

impl PageRenderer for WetDrySurface {
    fn rebuild_dry(&mut self, page: &Page) {
        draw_paper_template(&mut self.dry, page.template, self.scale);
        for item in &page.items {
            draw_item(&mut self.dry, item, page.template, self.scale);
        }
        self.clear_wet();
    }

    fn paint_wet(
        &mut self,
        points: &[RawSample],
        style: StrokeStyle,
        color_hex: &str,
        template: PageTemplate,
    ) -> Option<DirtyRect> {
        let prev = self.clear_wet();
        let next = if points.is_empty() {
            None
        } else {
            self.wet_blend = stroke_blend(style.tool, template);
            let (w, h) = (self.dry.width(), self.dry.height());
            let wet = self
                .wet
                .get_or_insert_with(|| Pixmap::new(w, h).expect("allocate wet pixmap"));
            // Drawn plainly here: the blend with the paper happens in `composite_rgba_patch`.
            draw_stroke_on_pixmap(
                wet,
                points,
                style,
                color_hex,
                PageTemplate::Dark,
                self.scale,
                &[],
            );
            stroke_rect(points, style.width, style.tool, self.scale, wet)
        };
        self.last_wet_dirty = next;
        match (prev, next) {
            (Some(a), Some(b)) => Some(a.union(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    fn commit_stroke(&mut self, item: &Item, template: PageTemplate) -> Option<DirtyRect> {
        draw_item(&mut self.dry, item, template, self.scale);
        let wet_dirty = self.clear_wet();
        let item_dirty = match item {
            Item::Stroke {
                points,
                width,
                tool,
                ..
            } => stroke_rect(points, *width, *tool, self.scale, &self.dry),
            _ => Some(self.full_rect()),
        };
        match (wet_dirty, item_dirty) {
            (Some(a), Some(b)) => Some(a.union(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    fn clear_wet(&mut self) -> Option<DirtyRect> {
        let prev = self.last_wet_dirty.take();
        if let (Some(r), Some(wet)) = (prev, &mut self.wet) {
            Self::clear_rect_bytes(wet, r);
        }
        prev
    }
}
