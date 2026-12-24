//! A page on screen: finished items below, the stroke being drawn above.

use crate::draw::{
    draw_item, draw_item_with_resources, draw_page_background, draw_stroke_on_pixmap, item_rect,
    stroke_blend,
};
use crate::page_pixels;
use crate::resources::RenderResources;
use freeink_core::{stroke_bounds, BoxRect, Item, Page, PageTemplate, PAGE_H, PAGE_W};
use freeink_ink::{InkTool, RawSample, StrokeStyle};
use tiny_skia::{BlendMode, Pixmap};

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

    fn meets(self, other: Self) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    /// The pixels that something with these bounds can touch.
    pub(crate) fn around(b: BoxRect, scale: f32, pixmap: &Pixmap) -> Option<Self> {
        let pad = 24.0;
        let (w, h) = (b.w + pad * 2.0, b.h + pad * 2.0);
        let (max_w, max_h) = (pixmap.width(), pixmap.height());
        Self::from_page_box(b.x - pad, b.y - pad, w, h, scale, max_w, max_h)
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
pub(crate) fn stroke_rect(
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
        Self::with_size(scale, (PAGE_W, PAGE_H))
    }

    fn with_size(scale: f32, size: (f64, f64)) -> Self {
        let s = scale.clamp(0.4, 4.0);
        let (w, h) = page_pixels(size, s);
        Self {
            dry: Pixmap::new(w, h).expect("allocate dry pixmap"),
            wet: None,
            wet_blend: BlendMode::SourceOver,
            scale: s,
            last_wet_dirty: None,
        }
    }

    /// `page` is the width and height of the page.
    pub fn resize(&mut self, scale: f32, page: (f64, f64)) {
        let s = scale.clamp(0.4, 4.0);
        let size = (self.dry.width(), self.dry.height());
        if s != self.scale || size != page_pixels(page, s) {
            *self = Self::with_size(s, page);
        }
    }

    /// Take a page that was drawn elsewhere: opaque pixels, `width` in a row. What is missing
    /// stays white.
    pub fn show_pixels(&mut self, width: u32, pixels: &[u8]) {
        self.dry.fill(tiny_skia::Color::WHITE);
        let rows = self.dry.width() as usize * 4;
        let given = width.max(1) as usize * 4;
        let shared = rows.min(given);
        let to = self.dry.data_mut().chunks_exact_mut(rows);
        for (to, from) in to.zip(pixels.chunks_exact(given)) {
            to[..shared].copy_from_slice(&from[..shared]);
        }
        self.clear_wet();
    }

    /// Draw items above what is there.
    pub fn draw_over(&mut self, items: &[std::sync::Arc<Item>]) {
        for item in items {
            draw_item(&mut self.dry, item, PageTemplate::Blank, self.scale);
        }
    }

    /// Returns false when the PDF behind the page is still being drawn: rebuild again then.
    /// `wait` draws it at once instead.
    pub fn rebuild_dry(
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

    pub fn rect_around(&self, bounds: BoxRect) -> Option<DirtyRect> {
        DirtyRect::around(bounds, self.scale, &self.dry)
    }

    /// Draw a part of the page again, with only the items that reach into it.
    pub fn rebuild_part(&mut self, page: &Page, part: DirtyRect, resources: &mut RenderResources) {
        let (w, h) = (self.dry.width(), self.dry.height());
        let mut fresh = Pixmap::new(w, h).expect("allocate dry pixmap");
        draw_page_background(&mut fresh, page, self.scale, resources, true);
        for item in &page.items {
            let rect = item_rect(item, self.scale, &fresh, Some(resources));
            if rect.is_some_and(|r| r.meets(part)) {
                draw_item_with_resources(
                    &mut fresh,
                    item,
                    page.template,
                    self.scale,
                    Some(resources),
                );
            }
        }
        let stride = w as usize * 4;
        for y in part.y..part.y + part.h {
            let start = y as usize * stride + part.x as usize * 4;
            let row = start..start + part.w as usize * 4;
            self.dry.data_mut()[row.clone()].copy_from_slice(&fresh.data()[row]);
        }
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

    /// Show a stroke while it is drawn. Returns what to update on screen.
    pub fn paint_wet(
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

    /// The stroke is done: draw it with the finished items.
    pub fn commit_stroke(&mut self, item: &Item, template: PageTemplate) -> Option<DirtyRect> {
        draw_item(&mut self.dry, item, template, self.scale);
        let wet_dirty = self.clear_wet();
        let item_dirty = match item {
            Item::Stroke {
                points,
                width,
                tool,
                ..
            } => stroke_rect(points, *width, *tool, self.scale, &self.dry),
            _ => item_rect(item, self.scale, &self.dry, None),
        };
        match (wet_dirty, item_dirty) {
            (Some(a), Some(b)) => Some(a.union(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    pub fn clear_wet(&mut self) -> Option<DirtyRect> {
        let prev = self.last_wet_dirty.take();
        if let (Some(r), Some(wet)) = (prev, &mut self.wet) {
            Self::clear_rect_bytes(wet, r);
        }
        prev
    }
}
