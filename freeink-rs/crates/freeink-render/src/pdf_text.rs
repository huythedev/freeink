//! Where the text of a PDF page is.

use freeink_core::words::{word_lines, Letter, LetterKind, WordLine};
use freeink_core::PAGE_W;
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image,
    ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask, TransformExt,
};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, BezPath, Point, Rect};

/// Looks only at the letters of a page, also at the hidden ones that lie on a scan.
struct Letters(Vec<Letter>);

impl<'a> Device<'a> for Letters {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let to_page = props.transform * glyph.transform();
            let advance = match &**glyph {
                Glyph::Outline(g) => g.advance_width(),
                Glyph::Type3(g) => g.advance_width(),
            };
            let at = |x: f64, y: f64| to_page * Point::new(x, y);
            let (start, end) = (at(0., 0.), at(advance.unwrap_or(500.).into(), 0.));
            let size = start.y - at(0., 1000.).y;
            let upright = (end.y - start.y).abs() < 0.05 * size && end.x > start.x;
            if !upright {
                continue;
            }
            let c = glyph.as_unicode().and_then(|text| match text {
                BfString::Char(c) => Some(c),
                BfString::String(text) => text.chars().next(),
            });
            self.0.push(Letter {
                left: start.x,
                right: end.x,
                y: start.y,
                size,
                kind: c.map_or(LetterKind::Letter, LetterKind::from),
            });
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// The lines of a page, in page units.
pub(crate) fn read_lines(pdf: &Pdf, page: u32) -> Option<Vec<WordLine>> {
    let page = pdf.pages().get(page as usize)?;
    let (width, height) = page.render_dimensions();
    let scale = PAGE_W / f64::from(width);
    let shown = Rect::new(0., 0., PAGE_W, f64::from(height) * scale);
    let to_page = Affine::scale(scale) * page.initial_transform(true).to_kurbo();
    let cache = InterpreterCache::new();
    let settings = InterpreterSettings::default();
    let mut context = Context::new(to_page, shown, &cache, page.xref(), settings);
    let mut letters = Letters(Vec::new());
    interpret_page(page, &mut context, &mut letters);
    let in_view = |l: &Letter| shown.contains(Point::new((l.left + l.right) / 2., l.y));
    Some(word_lines(letters.0.into_iter().filter(in_view)))
}
