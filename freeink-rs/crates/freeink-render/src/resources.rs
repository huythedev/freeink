use crate::pdf_pages::PdfPictures;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use cosmic_text::{
    Attrs, Buffer, CacheKey, CacheKeyFlags, Color as CtColor, Command, Family, FontSystem,
    LayoutRun, Metrics, Shaping, SwashCache, Transform, Weight,
};
use freeink_core::parse_rgba8;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use tiny_skia::{ColorU8, Pixmap};

const MAX_CACHE_ENTRIES: usize = 8;
const MAX_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// Bounded LRU decoded-image cache (matches `Runtime.LruCache` limits in JS).
/// Keyed by address, which stays unique while the entry holds the `Arc`: hashing the data
/// itself reads megabytes on every draw.
pub struct ImageCache {
    map: HashMap<usize, (Pixmap, usize, Arc<str>)>,
    order: VecDeque<usize>,
    weight: usize,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageCache {
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
            weight: 0,
        }
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
        self.weight = 0;
    }

    pub fn get_or_decode(&mut self, src: &Arc<str>) -> Option<&Pixmap> {
        let key = src.as_ptr() as usize;
        if self.map.contains_key(&key) {
            self.order.retain(|k| *k != key);
            self.order.push_back(key);
            return self.map.get(&key).map(|(p, ..)| p);
        }
        let (_, b64) = src.split_once(',')?;
        let raw = BASE64.decode(b64).ok()?;
        let img = image::load_from_memory(&raw).ok()?.to_rgba8();
        let (w, h) = (img.width(), img.height());
        let mut pixmap = Pixmap::new(w, h)?;
        let dst = pixmap.data_mut();
        for (i, px) in img.pixels().enumerate() {
            let pre = ColorU8::from_rgba(px[0], px[1], px[2], px[3]).premultiply();
            let o = i * 4;
            dst[o] = pre.red();
            dst[o + 1] = pre.green();
            dst[o + 2] = pre.blue();
            dst[o + 3] = pre.alpha();
        }
        let bytes = (w as usize) * (h as usize) * 4;
        self.weight += bytes;
        self.map.insert(key, (pixmap, bytes, src.clone()));
        self.order.push_back(key);
        while self.map.len() > MAX_CACHE_ENTRIES
            || (self.weight > MAX_CACHE_BYTES && self.map.len() > 1)
        {
            if let Some(oldest) = self.order.pop_front() {
                if let Some((_, w_bytes, _)) = self.map.remove(&oldest) {
                    self.weight = self.weight.saturating_sub(w_bytes);
                }
            } else {
                break;
            }
        }
        self.map.get(&key).map(|(p, ..)| p)
    }
}

/// Font units per em of `TextCluster` outlines.
pub const TEXT_EM: f32 = 1000.0;

/// One visible character (a letter with its accents) laid out in a text box.
pub struct TextCluster {
    pub text: String,
    /// Left end of the baseline, from the corner of the text box.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    /// Y points up, `TEXT_EM` units per font size.
    pub outline: Vec<Command>,
}

/// Unicode/Vietnamese text shaping and rendering via `cosmic-text`.
pub struct TextEngine {
    pub font_system: FontSystem,
    pub swash_cache: SwashCache,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    pub fn new() -> Self {
        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
        }
    }

    fn layout(&mut self, text: &str, width: f32, size: f32, weight: u16) -> Buffer {
        let metrics = Metrics::new(size, (size * 1.44).max(6.0));
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        let mut borrowed = buffer.borrow_with(&mut self.font_system);
        borrowed.set_size(Some(width.max(20.0)), None);
        let attrs = Attrs::new()
            .family(Family::SansSerif)
            .weight(if weight >= 600 {
                Weight::SEMIBOLD
            } else {
                Weight::NORMAL
            });
        borrowed.set_text(text, attrs, Shaping::Advanced);
        borrowed.shape_until_scroll(true);
        buffer
    }

    /// The outlines `draw_text` fills, for vector output.
    /// shortcut: color emoji come out empty or in one color, draw them as images if missed.
    pub fn outlines(&mut self, text: &str, width: f64, size: f64, weight: u16) -> Vec<TextCluster> {
        let size = (size as f32).max(4.0);
        let buffer = self.layout(text, width as f32, size, weight);
        let mut out: Vec<TextCluster> = Vec::new();
        for LayoutRun {
            text,
            glyphs,
            line_y,
            ..
        } in buffer.layout_runs()
        {
            for cluster in glyphs.chunk_by(|a, b| a.start == b.start) {
                let origin = cluster[0].x;
                let mut outline = Vec::new();
                for g in cluster {
                    let (key, ..) = CacheKey::new(
                        g.font_id,
                        g.glyph_id,
                        TEXT_EM,
                        (0.0, 0.0),
                        CacheKeyFlags::empty(),
                    );
                    let commands = self
                        .swash_cache
                        .get_outline_commands(&mut self.font_system, key);
                    let shift = Transform::translation(
                        ((g.x - origin) / size + g.x_offset) * TEXT_EM,
                        (g.y_offset - g.y / size) * TEXT_EM,
                    );
                    outline.extend(commands.unwrap_or(&[]).iter().map(|c| c.transform(&shift)));
                }
                out.push(TextCluster {
                    text: text[cluster[0].start..cluster[0].end].into(),
                    x: origin,
                    y: line_y,
                    width: cluster.iter().map(|g| g.w).sum(),
                    outline,
                });
            }
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f64,
        y: f64,
        width: f64,
        size: f64,
        weight: u16,
        color_hex: &str,
        scale: f32,
    ) {
        let [cr, cg, cb, _] = parse_rgba8(color_hex);
        let scaled_size = (size as f32 * scale).max(4.0);
        let buffer = self.layout(text, width as f32 * scale, scaled_size, weight);

        let ox = (x as f32 * scale).round() as i32;
        let oy = (y as f32 * scale).round() as i32;
        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;
        let base_color = CtColor::rgb(cr, cg, cb);

        buffer.draw(
            &mut self.font_system,
            &mut self.swash_cache,
            base_color,
            |gx, gy, _w, _h, c| {
                let px = ox + gx;
                let py = oy + gy;
                if px < 0 || py < 0 || px >= pw || py >= ph {
                    return;
                }
                let a = c.a() as u32;
                if a == 0 {
                    return;
                }
                let idx = (py as usize) * (pw as usize) * 4 + (px as usize) * 4;
                let data = pixmap.data_mut();
                let inv = 255 - a;
                let sr = (c.r() as u32 * a + 127) / 255;
                let sg = (c.g() as u32 * a + 127) / 255;
                let sb = (c.b() as u32 * a + 127) / 255;
                data[idx] = (sr + (data[idx] as u32 * inv + 127) / 255).min(255) as u8;
                data[idx + 1] = (sg + (data[idx + 1] as u32 * inv + 127) / 255).min(255) as u8;
                data[idx + 2] = (sb + (data[idx + 2] as u32 * inv + 127) / 255).min(255) as u8;
                data[idx + 3] = (a + (data[idx + 3] as u32 * inv + 127) / 255).min(255) as u8;
            },
        );
    }
}

pub struct RenderResources {
    pub text: TextEngine,
    pub images: ImageCache,
    pub pdfs: PdfPictures,
}

impl Default for RenderResources {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderResources {
    pub fn new() -> Self {
        Self {
            text: TextEngine::new(),
            images: ImageCache::new(),
            pdfs: PdfPictures::default(),
        }
    }
}
