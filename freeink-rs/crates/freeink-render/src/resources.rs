use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use cosmic_text::{
    Attrs, Buffer, Color as CtColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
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
        let line_h = (scaled_size * 1.44).max(6.0);
        let metrics = Metrics::new(scaled_size, line_h);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        {
            let mut borrowed = buffer.borrow_with(&mut self.font_system);
            borrowed.set_size(Some((width as f32 * scale).max(20.0)), None);
            let attrs = Attrs::new()
                .family(Family::SansSerif)
                .weight(if weight >= 600 {
                    Weight::SEMIBOLD
                } else {
                    Weight::NORMAL
                });
            borrowed.set_text(text, attrs, Shaping::Advanced);
            borrowed.shape_until_scroll(true);
        }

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
        }
    }
}
