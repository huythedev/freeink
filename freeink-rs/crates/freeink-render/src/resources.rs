use crate::pdf_pages::PdfPictures;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use cosmic_text::{
    Attrs, Buffer, CacheKey, CacheKeyFlags, Color as CtColor, Command, Family, FontSystem,
    LayoutRun, Metrics, Shaping, SwashCache, Transform, Weight,
};
use freeink_core::parse_rgba8;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use tiny_skia::{BlendMode, ColorU8, FilterQuality, Pixmap, PixmapPaint, Transform as Placement};

const MAX_CACHE_BYTES: usize = 192 * 1024 * 1024;

/// A picture of half the size. Shrinking by more than that at once leaves jagged edges.
fn halve(p: &Pixmap) -> Option<Pixmap> {
    let (w, h) = ((p.width() / 2).max(1), (p.height() / 2).max(1));
    let mut half = Pixmap::new(w, h)?;
    let paint = PixmapPaint {
        opacity: 1.0,
        blend_mode: BlendMode::Source,
        quality: FilterQuality::Bilinear,
    };
    let scale = Placement::from_scale(w as f32 / p.width() as f32, h as f32 / p.height() as f32);
    half.draw_pixmap(0, 0, p.as_ref(), &paint, scale, None);
    Some(half)
}

/// The picture, its size in bytes and its source. There is no picture for damaged data, so
/// that it is not tried again on every draw.
type CachedImage = (Option<Pixmap>, usize, Arc<str>);

/// Decoded pictures, the longest unused ones dropped first.
/// Keyed by address, which stays unique while the entry holds the `Arc`: hashing the data
/// itself reads megabytes on every draw. The second part counts how often it was halved.
pub struct ImageCache {
    map: HashMap<(usize, u32), CachedImage>,
    order: VecDeque<(usize, u32)>,
    /// Full width of each picture, by address.
    widths: HashMap<usize, u32>,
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
            widths: HashMap::new(),
            weight: 0,
        }
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
        self.widths.clear();
        self.weight = 0;
    }

    /// The picture, at most twice as wide as the `width` in pixels it is drawn with.
    pub fn get_or_decode(&mut self, src: &Arc<str>, width: f32) -> Option<&Pixmap> {
        let at = src.as_ptr() as usize;
        let halvings = |full: u32| (full as f32 / width.max(1.0)).log2().max(0.0) as u32;
        let mut key = (at, halvings(self.widths.get(&at).copied().unwrap_or(0)));
        if self.map.contains_key(&key) {
            self.order.retain(|k| *k != key);
        } else {
            let mut picture = decode(src);
            if let Some(full) = &picture {
                self.widths.insert(at, full.width());
                key.1 = halvings(full.width());
            }
            for _ in 0..key.1 {
                picture = picture.and_then(|p| halve(&p));
            }
            let bytes = picture.as_ref().map_or(0, |p| p.data().len());
            self.weight += bytes;
            self.map.insert(key, (picture, bytes, src.clone()));
        }
        self.order.push_back(key);
        while self.weight > MAX_CACHE_BYTES && self.map.len() > 1 {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some((_, bytes, _)) = self.map.remove(&oldest) {
                self.weight -= bytes;
            }
        }
        self.map.get(&key)?.0.as_ref()
    }
}

fn decode(src: &str) -> Option<Pixmap> {
    let (_, b64) = src.split_once(',')?;
    let raw = BASE64.decode(b64).ok()?;
    let img = image::load_from_memory(&raw).ok()?.to_rgba8();
    let mut pixmap = Pixmap::new(img.width(), img.height())?;
    for (dst, px) in pixmap.pixels_mut().iter_mut().zip(img.pixels()) {
        *dst = ColorU8::from_rgba(px[0], px[1], px[2], px[3]).premultiply();
    }
    Some(pixmap)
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
    /// Heights already measured, by a hash of what was asked.
    heights: HashMap<u64, f64>,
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
            heights: HashMap::new(),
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

    /// How much of `text` fits into `limit`: its length in bytes, and its height. Always at
    /// least one line.
    pub fn fit(
        &mut self,
        text: &str,
        width: f64,
        size: f64,
        weight: u16,
        limit: f64,
    ) -> (usize, f64) {
        let buffer = self.layout(text, width as f32, (size as f32).max(4.0), weight);
        let mut height = 0.0;
        for run in buffer.layout_runs() {
            let bottom = f64::from(run.line_top + run.line_height);
            if bottom > limit && height > 0.0 {
                let before = text.split_inclusive('\n').take(run.line_i);
                let start = run.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
                return (before.map(str::len).sum::<usize>() + start, height);
            }
            height = bottom;
        }
        (text.len(), height)
    }

    pub fn height(&mut self, text: &str, width: f64, size: f64, weight: u16) -> f64 {
        let mut hash = DefaultHasher::new();
        (text, width.to_bits(), size.to_bits(), weight).hash(&mut hash);
        let key = hash.finish();
        if let Some(height) = self.heights.get(&key) {
            return *height;
        }
        let (_, height) = self.fit(text, width, size, weight, f64::INFINITY);
        if self.heights.len() > 10_000 {
            self.heights.clear();
        }
        self.heights.insert(key, height);
        height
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
        (left, top): (u32, u32),
    ) {
        let [cr, cg, cb, _] = parse_rgba8(color_hex);
        let scaled_size = (size as f32 * scale).max(4.0);
        let buffer = self.layout(text, width as f32 * scale, scaled_size, weight);

        let ox = (x as f32 * scale).round() as i32 - left as i32;
        let oy = (y as f32 * scale).round() as i32 - top as i32;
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
    /// In a cell because measuring a text changes the font caches.
    pub text: RefCell<TextEngine>,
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
            text: RefCell::new(TextEngine::new()),
            images: ImageCache::new(),
            pdfs: PdfPictures::default(),
        }
    }
}
