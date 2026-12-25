//! The pages of an open Word file: where everything is, and pictures of them.

use crate::fonts::{Chains, Fonts};
use crate::painter::{Desk, Order, Painted, Painter};
use crate::story::INK;
use crate::{Place, WordError};
use docx_edit::{layout_request, EngineSession, GeometryRead};
use docx_layout::display_list::{DecoKind, DisplayList, DisplayPage, ImagePrimitive, Primitive};
use docx_layout::hit::{caret_rect, hit_test, range_rects, vertical_move, VerticalDirection};
use docx_layout::MeasureFonts;
use freeink_core::BoxRect;
use freeink_render::fontdb::Database;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

/// Of the engine: the space between its pages. This app places the pages itself.
const PAGE_GAP: f64 = 24.0;

pub struct View {
    request: Value,
    /// The fonts for measuring; the engine keeps them for the thread that this lives on.
    store: MeasureFonts,
    fonts: Fonts,
    chains: Arc<Chains>,
    /// Letters of the document that a font was looked for.
    letters: BTreeSet<char>,
    /// What is on the pages, without the ink.
    list: DisplayList,
    inks: Vec<Drawn>,
    /// The pages whose content is in `list`.
    shown: Range<usize>,
    lines: Vec<Span>,
    painter: Painter,
    /// How many pictures of pages were ordered.
    orders: u64,
}

/// Ink among the other things on a page.
struct Drawn {
    page: usize,
    index: usize,
    /// As the engine placed it.
    image: ImagePrimitive,
    seen: Shown,
}

/// Where a paragraph is in the positions of the whole document.
struct Span {
    story: String,
    paragraph: String,
    start: i64,
    length: i64,
    /// Tables and breaks in front, which count in a `Place` only.
    leading: u32,
    /// Objects that are wider in positions than in a `Place`: where, and how wide.
    wide: Vec<[u64; 2]>,
}

/// Where the caret stands on a page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caret {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub height: f64,
}

/// Ink on a page: its key and the box of its picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub key: String,
    pub area: BoxRect,
}

impl Span {
    fn place(&self, position: i64) -> Place {
        Place {
            story: self.story.clone(),
            paragraph: self.paragraph.clone(),
            offset: self.offset(position),
        }
    }

    fn position(&self, offset: u32) -> i64 {
        let offset = u64::from(offset.saturating_sub(self.leading));
        let wider = self.wide.iter().filter(|[at, _]| *at < offset);
        let wider: u64 = wider.map(|[_, size]| size - 1).sum();
        self.start + ((offset + wider) as i64).min(self.length)
    }

    fn offset(&self, position: i64) -> u32 {
        let mut offset = (position - self.start).clamp(0, self.length) as u64;
        for [at, size] in &self.wide {
            if offset > *at {
                offset = (offset + 1).saturating_sub(*size).max(at + 1);
            }
        }
        self.leading + offset as u32
    }
}

impl View {
    /// `file` is what the engine was opened with, and `ready` is called on another thread when a
    /// page was drawn.
    pub fn new(
        file: &[u8],
        db: Database,
        ready: impl Fn() + Send + 'static,
    ) -> Result<Self, WordError> {
        let options = docx_parse::S9ParseOptions {
            detect_variables: false,
            source_ordinals: true,
            ..Default::default()
        };
        let limits = docx_parse::ParseLimits::default();
        let (parsed, ..) =
            docx_parse::s9::parse_docx_s9_wire_parts_with_depth(file, options, &limits)
                .map_err(|e| WordError::Engine(format!("{e:?}")))?;
        let package = serde_json::to_value(&parsed.document.package)
            .map_err(|e| WordError::Engine(e.to_string()))?;
        let mut request = layout_request::region_layout_request(&package, PAGE_GAP);
        request["measurement"] = layout_request::measurement(&package);
        // Also the letters in text boxes, which are not in the text that is edited.
        let all = package.to_string();
        let letters = all.chars().filter(|c| !c.is_ascii()).collect();
        Ok(Self {
            request,
            store: MeasureFonts::default(),
            fonts: Fonts::new(db),
            chains: Arc::default(),
            letters,
            list: DisplayList {
                contract_version: None,
                pages: Vec::new(),
            },
            inks: Vec::new(),
            shown: 0..2,
            lines: Vec::new(),
            painter: Painter::new(ready),
            orders: 0,
        })
    }

    /// Places all text anew after an edit. `text` is all of it.
    pub fn layout(&mut self, engine: &EngineSession, text: &str) -> Result<(), WordError> {
        let _scope = self.store.enter();
        let new: Vec<char> = text.chars().filter(|c| !self.letters.contains(c)).collect();
        self.letters.extend(new.iter());
        let need = engine
            .layout_font_requirements_json(&self.request.to_string())
            .map_err(WordError::Engine)?;
        let need: Vec<Value> = serde_json::from_str(&need).unwrap_or_default();
        let mut chains = (*self.chains).clone();
        let letters: Vec<char> = self.letters.iter().copied().collect();
        for font in &need {
            let family = font["family"].as_str().unwrap_or_default();
            let (bold, italic) = (font["bold"] == true, font["italic"] == true);
            let known = font["key"].as_str().is_some_and(|k| chains.contains_key(k));
            if !known || !new.is_empty() {
                self.fonts
                    .add(&mut chains, (family, bold, italic), &letters);
            }
        }
        if chains != *self.chains {
            self.request["measurement"]["fontChains"] = json!(chains);
            self.chains = Arc::new(chains);
        }
        engine
            .layout_document_with_regions_retained(&self.request.to_string())
            .map_err(WordError::Engine)?;
        self.find_lines(engine);
        self.build(engine, 0..0)
    }

    fn find_lines(&mut self, engine: &EngineSession) {
        self.lines.clear();
        if let GeometryRead::Value(stories) = engine.doc().geometry_position_outline("body") {
            for (story, outline) in stories {
                for p in outline.paragraphs {
                    self.lines.push(Span {
                        story: story.clone(),
                        paragraph: p.para_id,
                        start: (outline.content_start + p.display_start) as i64 + 1,
                        length: p.length as i64,
                        leading: p.leading as u32,
                        wide: p.controls,
                    });
                }
            }
        }
    }

    /// Reads the content of the pages that are shown, but for those in `ready`.
    fn build(&mut self, engine: &EngineSession, ready: Range<usize>) -> Result<(), WordError> {
        let shown = self.shown.clone();
        let is_new = |page: &usize| shown.contains(page) && !ready.contains(page);
        let (list, _) = engine
            .retained_pages_display_list(&self.chains, &|page| is_new(&page))
            .map_err(WordError::Engine)?;
        let old = std::mem::replace(&mut self.list, list);
        let kept = |page: &usize| shown.contains(page) && ready.contains(page);
        for (page, content) in old.pages.into_iter().enumerate().filter(|(p, _)| kept(p)) {
            self.list.pages[page] = content;
        }
        self.inks.retain(|ink| kept(&ink.page));
        let pages = self.list.pages.iter_mut().enumerate();
        for (page, content) in pages.filter(|(p, _)| is_new(p)) {
            let all = std::mem::take(&mut content.primitives).into_iter();
            for (index, primitive) in all.enumerate() {
                match (ink_of(&primitive), primitive) {
                    (Some(seen), Primitive::Image(image)) => self.inks.push(Drawn {
                        page,
                        index,
                        image,
                        seen,
                    }),
                    (_, other) => content.primitives.push(other),
                }
            }
        }
        Ok(())
    }

    /// Moves the ink from where the engine has it to where it is seen: `seen` tells how far that
    /// is, and in which size.
    pub fn see_inks(&mut self, seen: impl Fn(&str) -> Option<BoxRect>) {
        for ink in &mut self.inks {
            if let Some(to) = seen(&ink.seen.key) {
                ink.seen.area = BoxRect {
                    x: side(&ink.image.x) + to.x,
                    y: side(&ink.image.y) + to.y,
                    ..to
                };
            }
        }
    }

    /// Makes the content of these pages ready. Returns whether some of it was not.
    pub fn show(&mut self, engine: &EngineSession, pages: Range<usize>) -> Result<bool, WordError> {
        let pages = pages.start..pages.end.min(self.list.pages.len());
        if pages.clone().all(|p| self.shown.contains(&p)) {
            return Ok(false);
        }
        let _scope = self.store.enter();
        let ready = std::mem::replace(&mut self.shown, pages);
        self.build(engine, ready)?;
        Ok(true)
    }

    pub fn page_count(&self) -> usize {
        self.list.pages.len()
    }

    /// The width and height of a page in dots, 96 to an inch.
    pub fn page_size(&self, page: usize) -> (f64, f64) {
        let page = self.list.pages.get(page);
        page.map_or((816.0, 1056.0), |p| (side(&p.width), side(&p.height)))
    }

    /// Orders a picture of a page without some of its ink. It comes back from `finished` with the
    /// number that this returns.
    pub fn paint(
        &mut self,
        page: usize,
        scale: f32,
        pictures: Vec<(String, Vec<u8>)>,
        without: &[String],
    ) -> Option<u64> {
        let mut content = self.list.pages.get(page).filter(|p| !p.unbuilt)?.clone();
        // From the first to the last, so that each comes to its old place.
        for ink in self.inks.iter().filter(|i| i.page == page) {
            let mut image = ink.image.clone();
            let area = ink.seen.area;
            let hidden = without.contains(&ink.seen.key);
            let number = |v: f64| serde_json::Number::from_f64(v).unwrap_or(0.into());
            image.x = number(area.x);
            image.y = number(area.y);
            image.w = number(if hidden { 0.0 } else { area.w });
            image.h = number(if hidden { 0.0 } else { area.h });
            content
                .primitives
                .insert(ink.index, Primitive::Image(image));
        }
        join_highlights(&mut content.primitives);
        self.orders += 1;
        self.painter.order(Order {
            page,
            number: self.orders,
            scale,
            content,
            chains: self.chains.clone(),
            fonts: std::mem::take(&mut self.fonts.waiting),
            pictures,
        });
        Some(self.orders)
    }

    /// The pages that are shown, without the ink, as a PDF. Only for a view that never ordered a
    /// picture: its painter would lack the fonts.
    pub fn pdf(&mut self) -> Result<Vec<u8>, WordError> {
        let mut desk = Desk::default();
        desk.take(std::mem::take(&mut self.fonts.waiting));
        let mut pages = self.list.pages.clone();
        for page in &mut pages {
            join_highlights(&mut page.primitives);
        }
        desk.pdf(pages, self.chains.clone())
            .map_err(WordError::Engine)
    }

    pub fn finished(&self) -> impl Iterator<Item = Painted> + '_ {
        self.painter.finished()
    }

    pub fn wait(&self) -> Option<Painted> {
        self.painter.wait()
    }

    fn span(&self, place: &Place) -> Option<&Span> {
        let mut all = self.lines.iter();
        all.find(|l| l.paragraph == place.paragraph && l.story == place.story)
    }

    /// The place of the letter that is nearest to a point on a page.
    pub fn place_at(&self, page: usize, x: f64, y: f64) -> Option<Place> {
        self.place_of(hit_test(&self.list, page, x, y)?)
    }

    fn place_of(&self, position: i64) -> Option<Place> {
        let distance = |l: &&Span| {
            let end = l.start + l.length;
            (l.start - position).max(position - end).max(0)
        };
        let line = self.lines.iter().min_by_key(distance)?;
        Some(line.place(position))
    }

    /// The first paragraph that starts on a page that is shown.
    pub fn first_on(&self, page: usize) -> Option<Place> {
        let (from, to) = span_of(self.list.pages.get(page)?)?;
        let mut lines: Vec<&Span> = self.lines.iter().collect();
        lines.retain(|l| (from..=to).contains(&l.start));
        lines.sort_by_key(|l| l.start);
        let mut places = lines.into_iter().map(|l| l.place(l.start));
        places.find(|p| self.caret(p).is_some_and(|c| c.page == page))
    }

    /// The paragraph before or after the one of a place, at its start.
    /// The start of the document, also when that is in a table.
    pub fn first(&self) -> Option<Place> {
        let first = self.lines.iter().min_by_key(|l| l.start)?;
        Some(first.place(first.start))
    }

    pub fn beside(&self, place: &Place, back: bool) -> Option<Place> {
        let here = self.span(place)?.start;
        let lines = self.lines.iter();
        let next = if back {
            let before = lines.filter(|l| l.start < here);
            before.max_by_key(|l| l.start)
        } else {
            let after = lines.filter(|l| l.start > here);
            after.min_by_key(|l| l.start)
        };
        next.map(|l| l.place(l.start))
    }

    /// The place in the line above or below, `goal` from the left of the page.
    pub fn above(&self, place: &Place, up: bool, goal: f64) -> Option<Place> {
        let way = if up {
            VerticalDirection::Up
        } else {
            VerticalDirection::Down
        };
        let position = self.span(place)?.position(place.offset);
        self.place_of(vertical_move(&self.list, position, way, Some(goal))?.position)
    }

    /// The page that a place is on. When it is not shown, and in a table that goes on over several
    /// pages, it may be one before.
    pub fn page_of(&self, place: &Place) -> Option<usize> {
        if let Some(caret) = self.caret(place) {
            return Some(caret.page);
        }
        let position = self.span(place)?.position(place.offset);
        self.list
            .pages
            .iter()
            .position(|page| span_of(page).is_some_and(|(a, b)| (a..=b).contains(&position)))
    }

    pub fn caret(&self, place: &Place) -> Option<Caret> {
        let line = self.span(place)?;
        let position = line.position(place.offset);
        // Ink and some other things have no place in the line: the next letter has it.
        let after = position..=line.start + line.length;
        let before = (line.start..position).rev();
        let rect = after.chain(before).find_map(|p| caret_rect(&self.list, p));
        rect.map(|rect| Caret {
            page: rect.page_index,
            x: rect.x,
            y: rect.y,
            height: rect.height,
        })
    }

    /// The boxes behind the letters between two places, with their pages.
    pub fn boxes(&self, from: &Place, to: &Place) -> Vec<(usize, BoxRect)> {
        let (Some(a), Some(b)) = (self.span(from), self.span(to)) else {
            return Vec::new();
        };
        let (a, b) = (a.position(from.offset), b.position(to.offset));
        let rects = range_rects(&self.list, a.min(b), a.max(b)).into_iter();
        let rects = rects.map(|r| {
            let area = BoxRect {
                x: r.x,
                y: r.y,
                w: r.width,
                h: r.height,
            };
            (r.page_index, area)
        });
        rects.collect()
    }

    /// The ink on a page, from the lowest to the highest.
    pub fn inks(&self, page: usize) -> Vec<Shown> {
        let inks = self.inks.iter().filter(|i| i.page == page);
        inks.map(|i| i.seen.clone()).collect()
    }
}

fn side(n: &serde_json::Number) -> f64 {
    n.as_f64().unwrap_or(0.0)
}

/// The first and the last position in the text of a page.
/// The engine colors each letter on its own, with a thin gap at places between two dots.
fn join_highlights(primitives: &mut Vec<Primitive>) {
    let number = |n: &serde_json::Number| n.as_f64().unwrap_or(0.0);
    let mut before: Option<usize> = None;
    for primitive in std::mem::take(primitives) {
        if let Primitive::Decoration(new) = &primitive {
            if matches!(new.deco, DecoKind::Highlight) {
                let last = before.and_then(|i| primitives.get_mut(i));
                if let Some(Primitive::Decoration(last)) = last {
                    let same = (&last.y, &last.h, &last.color) == (&new.y, &new.h, &new.color);
                    let gap = number(&new.x) - number(&last.x) - number(&last.w);
                    if same && gap.abs() < 0.1 {
                        let width = number(&new.x) + number(&new.w) - number(&last.x);
                        last.w = serde_json::Number::from_f64(width).unwrap_or(0.into());
                        continue;
                    }
                }
                before = Some(primitives.len());
            }
        }
        primitives.push(primitive);
    }
}

fn span_of(page: &DisplayPage) -> Option<(i64, i64)> {
    match page.position_span {
        Some([from, to]) => Some((from, to)),
        None => docx_layout::hit::body_range_span(page),
    }
}

/// The ink that this shows.
fn ink_of(primitive: &Primitive) -> Option<Shown> {
    let Primitive::Image(image) = primitive else {
        return None;
    };
    let key = image.alt_text.as_deref()?.strip_prefix(INK)?;
    let area = BoxRect {
        x: side(&image.x),
        y: side(&image.y),
        w: side(&image.w),
        h: side(&image.h),
    };
    Some(Shown {
        key: key.to_owned(),
        area,
    })
}
