use crate::eraser::EraserMarks;
use crate::pdf_pages::PdfPictures;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use cosmic_text::fontdb::{self, Query, ID};
use cosmic_text::{
    ttf_parser, Attrs, AttrsList, Buffer, BufferLine, CacheKey, CacheKeyFlags, Color as CtColor,
    Command, Family, FontSystem, LayoutGlyph, LayoutRun, Metrics, Shaping, SwashCache, Transform,
    Weight, Wrap,
};
use freeink_core::{parse_rgba8, Face};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::{catch_unwind, AssertUnwindSafe};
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

/// cosmic-text panics at a line that holds paragraphs of both directions, and cuts lines only at
/// `\r` and `\n`. These blanks do not end a paragraph, and are as long, so positions stay right.
fn without_paragraph_ends(c: char) -> char {
    match c {
        '\u{1c}'..='\u{1e}' => ' ',
        '\u{85}' => '\u{a0}',
        '\u{2029}' => '\u{2028}',
        c => c,
    }
}

/// Only Latin letters and their punctuation. Signs of the same length stand for the rest, and
/// nothing for the marks that change the direction of a text.
fn only_latin(c: char) -> char {
    match c {
        '\0'..='\u{24f}' | '\u{1e00}'..='\u{1eff}' | '\u{2010}'..='\u{2027}' => {
            without_paragraph_ends(c)
        }
        '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '\u{2060}',
        c if c.len_utf8() == 2 => '¤',
        c if c.len_utf8() == 3 => '\u{fffd}',
        _ => '\u{1f532}',
    }
}

/// cosmic-text loses letters of a word that is wider than the box and runs against the direction
/// of its paragraph, such as a long Latin word in a Hebrew text.
fn lost_letters(line: &BufferLine) -> bool {
    let visible = |start: usize| !line.text()[start..].starts_with(char::is_whitespace);
    let shaped = line.shape_opt().iter().flat_map(|shape| &shape.spans);
    let shaped = shaped.flat_map(|span| &span.words).flat_map(|w| &w.glyphs);
    let shown = line.layout_opt().iter().flatten().flat_map(|l| &l.glyphs);
    shaped.filter(|g| visible(g.start)).count() != shown.filter(|g| visible(g.start)).count()
}

/// Where each line of `buffer` begins in its text, in bytes.
fn line_starts(buffer: &Buffer) -> Vec<usize> {
    let mut at = 0;
    let lines = buffer.lines.iter().map(|line| {
        let start = at;
        at += line.text().len() + line.ending().as_str().len();
        start
    });
    lines.collect()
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

    /// The font that was chosen for a text, if it is on this computer.
    pub fn font_of(&self, face: Face) -> Option<ID> {
        self.font_system.db().query(&Query {
            families: &[fontdb::Family::Name(face.family)],
            weight: Weight(face.weight),
            ..Query::default()
        })
    }

    fn has_letter(&mut self, font: ID, c: char) -> bool {
        let font = self.font_system.get_font(font);
        font.is_some_and(|font| font.rustybuzz().glyph_index(c).is_some())
    }

    /// The families that a text can have, by name, and whether each has all letters of Vietnamese.
    pub fn families(&self) -> Vec<(String, bool)> {
        let db = self.font_system.db();
        // Names with a point are fonts of the system, those with an @ are for vertical lines.
        let names = db
            .faces()
            .filter_map(|face| Some(&face.families.first()?.0));
        let names: BTreeSet<&String> = names.filter(|n| !n.starts_with(['.', '@'])).collect();
        let letters = |family: &&String| {
            let has = |data: &[u8], index| {
                let face = ttf_parser::Face::parse(data, index).ok()?;
                let has = |c: char| face.glyph_index(c).is_some();
                // Symbols have no letters to type with.
                has('a').then(|| "ăâđêôơưệựỹ".chars().all(has))
            };
            let family = family.as_str();
            let weight = Face::default().weight;
            db.with_face_data(self.font_of(Face { family, weight })?, has)?
        };
        let known = names
            .iter()
            .filter_map(|name| Some((String::clone(name), letters(name)?)));
        let mut known: Vec<_> = known.collect();
        known.sort_by_cached_key(|(name, _)| name.to_lowercase());
        known
    }

    /// The lines of `text`. A text that the library cannot handle must not end the app, which
    /// draws the note again at every start: it is shown with signs for its rare letters.
    fn layout(&mut self, text: &str, width: f32, size: f32, face: Face) -> Buffer {
        let first: std::borrow::Cow<'_, str> = if text
            .chars()
            .any(|c| matches!(c, '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2029}'))
        {
            std::borrow::Cow::Owned(text.chars().map(without_paragraph_ends).collect())
        } else {
            std::borrow::Cow::Borrowed(text)
        };
        if let Ok(buffer) = catch_unwind(AssertUnwindSafe(|| self.shape(&first, width, size, face)))
        {
            return buffer;
        }
        let latin: String = text.chars().map(only_latin).collect();
        if let Ok(buffer) = catch_unwind(AssertUnwindSafe(|| self.shape(&latin, width, size, face)))
        {
            return buffer;
        }
        self.shape("", width, size, face)
    }

    fn shape(&mut self, text: &str, width: f32, size: f32, face: Face) -> Buffer {
        let metrics = Metrics::new(size, (size * 1.44).max(6.0));
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        let mut borrowed = buffer.borrow_with(&mut self.font_system);
        borrowed.set_size(Some(width.max(20.0)), None);
        let usual = Attrs::new()
            .family(Family::SansSerif)
            .weight(if face.weight >= 600 {
                Weight::SEMIBOLD
            } else {
                Weight::NORMAL
            });
        borrowed.set_text(text, usual, Shaping::Advanced);
        if let Some(font) = self.font_of(face) {
            self.set_font(&mut buffer, face.family, font, usual);
        }
        let mut borrowed = buffer.borrow_with(&mut self.font_system);
        borrowed.shape_until_scroll(true);
        for line in buffer.lines.iter_mut().filter(|line| lost_letters(line)) {
            // This paragraph keeps them all if its lines may end inside a word.
            line.reset_layout();
            let width = Some(width.max(20.0));
            line.layout(&mut self.font_system, size, width, Wrap::Glyph, None, 8);
        }
        buffer
    }

    /// A word that has a letter which the font lacks keeps the usual one. The library would take
    /// only letters from fonts of the same weight, and may find none.
    fn set_font(&mut self, buffer: &mut Buffer, family: &str, font: ID, usual: Attrs) {
        let Some(info) = self.font_system.db().face(font) else {
            return;
        };
        // The library wants to know exactly what the font is like.
        let chosen = Attrs::new()
            .family(Family::Name(family))
            .weight(info.weight)
            .style(info.style)
            .stretch(info.stretch);
        for line in &mut buffer.lines {
            let mut attrs = AttrsList::new(usual);
            let mut at = 0;
            for word in line.text().split_inclusive(char::is_whitespace) {
                let has = |c| self.has_letter(font, c);
                if word.trim_end().chars().all(has) {
                    attrs.add_span(at..at + word.len(), chosen);
                }
                at += word.len();
            }
            line.set_attrs_list(attrs);
        }
    }

    /// How much of `text` fits into `limit`: its length in bytes, and its height. Always at
    /// least one line, or one letter where a line has less than that.
    pub fn fit(
        &mut self,
        text: &str,
        width: f64,
        size: f64,
        face: Face,
        limit: f64,
    ) -> (usize, f64) {
        let buffer = self.layout(text, width as f32, (size as f32).max(4.0), face);
        let lines = line_starts(&buffer);
        let mut height = 0.0;
        for run in buffer.layout_runs() {
            let bottom = f64::from(run.line_top + run.line_height);
            if bottom > limit && height > 0.0 {
                let start = run.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
                let start = lines[run.line_i] + start;
                // The accents of a letter may be on the next line.
                if start > 0 {
                    return (start, height);
                }
            }
            height = bottom;
        }
        (text.len(), height)
    }

    pub fn height(&mut self, text: &str, width: f64, size: f64, face: Face) -> f64 {
        let mut hash = DefaultHasher::new();
        (text, width.to_bits(), size.to_bits(), face).hash(&mut hash);
        let key = hash.finish();
        if let Some(height) = self.heights.get(&key) {
            return *height;
        }
        let (_, height) = self.fit(text, width, size, face, f64::INFINITY);
        if self.heights.len() > 10_000 {
            self.heights.clear();
        }
        self.heights.insert(key, height);
        height
    }

    /// The outlines `draw_text` fills, for vector output.
    /// shortcut: color emoji come out empty or in one color, draw them as images if missed.
    pub fn outlines(&mut self, text: &str, width: f64, size: f64, face: Face) -> Vec<TextCluster> {
        let size = (size as f32).max(4.0);
        let buffer = self.layout(text, width as f32, size, face);
        let lines = line_starts(&buffer);
        let mut starts: Vec<usize> = Vec::new();
        for run in buffer.layout_runs() {
            starts.extend(run.glyphs.iter().map(|g| lines[run.line_i] + g.start));
        }
        starts.sort_unstable();
        let mut out: Vec<TextCluster> = Vec::new();
        for LayoutRun {
            line_i,
            text: line,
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
                // The library mixes up the ends in a text with a forced direction, so a letter
                // ends at the latest where the next one starts.
                let LayoutGlyph { start, end, .. } = cluster[0];
                let end = if end > start { end } else { line.len() };
                let (start, mut end) = (lines[line_i] + start, lines[line_i] + end);
                if let Some(next) = starts.get(starts.partition_point(|s| *s <= start)) {
                    end = end.min(*next);
                }
                out.push(TextCluster {
                    text: text[start..end].into(),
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
        face: Face,
        color_hex: &str,
        scale: f32,
        (left, top): (u32, u32),
    ) {
        let [cr, cg, cb, _] = parse_rgba8(color_hex);
        let scaled_size = (size as f32 * scale).max(4.0);
        let buffer = self.layout(text, width as f32 * scale, scaled_size, face);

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
                if a == 255 {
                    data[idx] = c.r();
                    data[idx + 1] = c.g();
                    data[idx + 2] = c.b();
                    data[idx + 3] = 255;
                    return;
                }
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
    pub(crate) marks: EraserMarks,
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
            marks: EraserMarks::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_word_of_the_other_direction_keeps_its_letters() {
        let mut engine = TextEngine::new();
        let letters = |text: &str| {
            let mut letters: Vec<_> = text.chars().filter(|c| !c.is_whitespace()).collect();
            letters.sort_unstable();
            letters
        };
        for text in [
            "\u{5d0}\u{5d1}\u{5d2} short extraordinarily long \u{5d3}\u{5d4}",
            "one \u{5d0}\u{5d1} \u{5d2}\u{5d3}\u{5d4}\u{5d5}\u{5d6}\u{5d7}\u{5d8} two",
            "\u{627}\u{644}\u{633}\u{644}\u{627}\u{645} FreeInk handwriting 2026 \u{645}",
        ] {
            for width in (20..400).step_by(7) {
                let clusters = engine.outlines(text, f64::from(width), 22.0, Face::default());
                let shown: String = clusters.iter().map(|c| &*c.text).collect();
                assert_eq!(letters(&shown), letters(text), "{text:?} {width}");
            }
        }
        // The other paragraphs still end their lines between words.
        let (long, plain) = ("\u{5d0} extraordinarily", "one two three four five six");
        let mut lines = |text: &str| {
            let buffer = engine.layout(text, 80.0, 22.0, Face::default());
            let last = buffer.lines.last().unwrap().layout_opt().as_ref().unwrap();
            last.iter().map(|l| l.glyphs.len()).collect::<Vec<_>>()
        };
        assert_eq!(lines(&format!("{long}\n{plain}")), lines(plain));
    }

    #[test]
    fn no_text_stops_the_app_and_every_letter_can_be_copied() {
        let deep = "\u{202b}\u{202a}".repeat(62) + "\u{202b}abc \u{5d0}";
        let mut engine = TextEngine::new();
        for text in [
            // Paragraphs of both directions in one line.
            "\u{5d0}\u{5d1}\u{2029}abc",
            "\u{627}\u{85}2026",
            "abc\u{1c}\u{5d0}\u{1d}\u{5d1}\u{1e}abc",
            // Marks that change the direction.
            "\u{202e}abc",
            "a\u{202e}Vi\u{1ec7}t Nam",
            &deep,
            // A letter with loose accents before a rare one.
            "e\u{302}\u{301}\u{1d538}",
        ] {
            let clusters = engine.outlines(text, 700.0, 22.0, Face::default());
            let letters = |text: &str| {
                let mut letters: Vec<_> = text.chars().filter(|c| c.is_alphabetic()).collect();
                letters.sort_unstable();
                letters
            };
            let copied: String = clusters.iter().map(|c| &*c.text).collect();
            assert_eq!(letters(&copied), letters(text), "{text:?}");

            // Narrow, so that a line may consist of the deepest part only.
            engine.outlines(text, 20.0, 22.0, Face::default());
            assert!(engine.height(text, 20.0, 22.0, Face::default()) > 0.0);
            let (mut paper, black) = (Pixmap::new(80, 80).unwrap(), "#000000");
            let corner = (0, 0);
            engine.draw_text(
                &mut paper,
                text,
                0.0,
                0.0,
                20.0,
                22.0,
                Face::default(),
                black,
                1.0,
                corner,
            );
            assert!(paper.data().iter().any(|part| *part > 0), "{text:?}");
        }
        // The engine still works after a text it could not handle.
        let copied = engine.outlines("Ti\u{1ebf}ng Vi\u{1ec7}t", 700.0, 22.0, Face::default());
        assert_eq!(copied.len(), 10);
    }

    #[test]
    fn a_text_is_in_its_font_except_for_words_with_letters_that_it_lacks() {
        let mut engine = TextEngine::new();
        let weight = 400;
        for (family, vietnamese) in engine.families() {
            let family = family.as_str();
            let face = Face { family, weight };
            let font = engine.font_of(face).unwrap();
            let buffer = engine.layout("abc \u{1ec7}a \u{5d0}", 700.0, 22.0, face);
            let runs: Vec<_> = buffer.layout_runs().collect();
            let own = |at: usize| {
                let glyphs = runs.iter().flat_map(|run| run.glyphs);
                let letter = glyphs.filter(|g| g.start == at);
                letter.map(|g| g.font_id == font).next().unwrap()
            };
            assert!(own(0) && own(1) && own(2), "{family}");
            // One word is not a mix of two fonts.
            assert!(own(4) == own(7) && (own(4) || !vietnamese), "{family}");
        }
        // A font of another computer.
        let family = "No Such Font";
        let other = engine.height("abc", 700.0, 22.0, Face { family, weight });
        assert_eq!(other, engine.height("abc", 700.0, 22.0, Face::default()));
    }

    #[test]
    fn a_text_is_cut_between_its_lines() {
        let mut engine = TextEngine::new();
        let mut first_line = |text| engine.fit(text, 280.0, 22.0, Face::default(), 40.0).0;
        assert_eq!(first_line("one\ntwo"), 4);
        assert_eq!(first_line("one\rtwo"), 4);
        assert_eq!(first_line("one\r\ntwo three"), 5);
        // A letter wider than the box, with its accent on the next line.
        assert!(engine.fit("x\u{301}", 1.0, 96.0, Face::default(), 1.0).0 > 0);
    }
}
