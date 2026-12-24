//! Typing, deleting and formatting text.

use crate::caret::{Move, INK};
use crate::look::{Look, Values};
use crate::session::{failed, local, Place, Session};
use crate::story::{self, is_symbol, Source, PAGE_BREAKS, SECTION};
use crate::WordError;
use docx_edit::{
    ColorPatch, FontFamilyPatch, FormatPolicy, InlineFormatDelta, ParaAttrDelta, ParaSelector,
    Patch, SegmentContent, StoryRange, UnderlinePatch,
};
use std::collections::HashMap;
use std::ops::Range;
use yrs::Any;

/// One change of how text looks.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Bold(bool),
    Italic(bool),
    Underline(bool),
    /// In points.
    Size(f64),
    /// As `#rrggbb`.
    Color(String),
    Font(String),
    /// The color behind the letters, as `#rrggbb`.
    Highlight(Option<String>),
    /// `left`, `center`, `right` or `both`, for whole paragraphs.
    Align(&'static str),
}

/// How text looks, as far as all of it looks the same.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub size: Option<f64>,
    pub color: Option<String>,
    pub font: Option<String>,
    pub highlight: Option<String>,
    pub align: &'static str,
}

fn is_ink(letters: &[u16]) -> bool {
    letters.iter().all(|u| *u == INK as u16)
}

impl Session {
    /// The nearest place where letters can be: there is no paragraph in front of a table.
    pub(crate) fn in_text(&self, place: &Place) -> Result<Place, WordError> {
        let segments = self
            .doc()
            .paragraph_segments(&place.story, &place.paragraph);
        let paragraph = story::read(segments.map_err(failed)?.unwrap_or_default());
        let paragraph = paragraph.first().ok_or(WordError::Damaged)?;
        let offset = place.offset.clamp(paragraph.blocks(), paragraph.length);
        Ok(Place {
            offset,
            ..place.clone()
        })
    }

    /// The place, or that in front of the ink when there is only ink before it: the ink of a
    /// paragraph goes with its text, not with what is put in front.
    fn before_ink(&self, at: &Place) -> Result<Place, WordError> {
        let mut at = self.in_text(at)?;
        let (letters, start) = self.letters(&at)?;
        let units: Vec<u16> = letters.encode_utf16().collect();
        if is_ink(&units[..(at.offset - start) as usize]) {
            at.offset = start;
        }
        Ok(at)
    }

    /// Types `text` at a place. A line break in it starts a new paragraph.
    pub fn insert_text(&self, at: &Place, text: &str) -> Result<Place, WordError> {
        if self.is_locked(at) {
            return Err(WordError::Locked);
        }
        let mut at = self.before_ink(at)?;
        for (i, line) in text.replace("\r\n", "\n").split(['\n', '\r']).enumerate() {
            if i > 0 {
                at = self.split(&at)?;
            }
            // XML has no place for other control letters.
            let allowed = |c: &char| !c.is_control() && !matches!(c, '\u{FFFE}' | '\u{FFFF}');
            let line: String = line.chars().filter(|c| *c == '\t' || allowed(c)).collect();
            if !line.is_empty() {
                let position = self.position(&at)?;
                let policy = match self.look_at(&at)? {
                    (true, _) => FormatPolicy::Inherit,
                    (false, look) => FormatPolicy::Explicit(look),
                };
                self.doc()
                    .insert_text(&local(), position, &line, policy)
                    .map_err(failed)?;
                at.offset += line.encode_utf16().count() as u32;
            }
        }
        Ok(at)
    }

    /// How letters typed here look. The engine copies what is in front of them, also when that is
    /// a picture or ink, which have no look; then it is that of the nearest letters.
    /// The first value tells whether the engine finds it itself.
    fn look_at(&self, at: &Place) -> Result<(bool, Values), WordError> {
        let segments = self.doc().paragraph_segments(&at.story, &at.paragraph);
        let segments = segments.map_err(failed)?.unwrap_or_default();
        let (mut place, mut before, mut mark) = (0, None, None);
        for segment in &segments {
            let (length, look) = match &segment.content {
                // A symbol has a font that other letters cannot be read in.
                SegmentContent::Text(text) => (
                    text.encode_utf16().count() as u32,
                    (!text.chars().all(is_symbol)).then_some(&segment.attributes),
                ),
                SegmentContent::Pilcrow(end) => {
                    mark = end.values.get("defaultTextFormatting");
                    break;
                }
                SegmentContent::OtherEmbed { .. } => (1, None),
            };
            if look.is_some() && (at.offset > place || before.is_none()) {
                if at.offset > place && at.offset <= place + length {
                    return Ok((true, segment.attributes.clone()));
                }
                before = look;
            }
            place += length;
        }
        if before.is_none() && mark.is_none() {
            // The engine gives no look to a new paragraph: it is that of the one before.
            let all = self.paragraphs(&at.story)?;
            let index = all.iter().position(|p| p.id == at.paragraph).unwrap_or(0);
            if let Some(line) = index.checked_sub(1).map(|i| &all[i]) {
                return self.look_at(&Place {
                    story: at.story.clone(),
                    paragraph: line.id.clone(),
                    offset: u32::MAX,
                });
            }
        }
        let mut look = match (before, mark) {
            (Some(look), _) => look.clone(),
            (None, Some(Any::Map(mark))) => {
                let size = |k: &str, v: &Any| match (k, v) {
                    ("fontSize", Any::Number(_) | Any::BigInt(_)) => {
                        Any::from(HashMap::from([("size".to_owned(), v.clone())]))
                    }
                    _ => v.clone(),
                };
                mark.iter().map(|(k, v)| (k.clone(), size(k, v))).collect()
            }
            _ => Default::default(),
        };
        for gone in ["hyperlink", "fieldResult", "ins", "del"] {
            look.remove(gone);
        }
        Ok((false, look))
    }

    /// Ends the paragraph here, and returns the start of the next one.
    pub fn split(&self, at: &Place) -> Result<Place, WordError> {
        if self.is_locked(at) || self.has_break_inside(at) {
            return Err(WordError::Locked);
        }
        let mut at = self.before_ink(at)?;
        let (letters, start) = self.letters(&at)?;
        let split = (at.offset - start) as usize;
        let units: Vec<u16> = letters.encode_utf16().collect();
        if split > 0 && is_ink(&units[split..]) {
            at.offset = start + units.len() as u32; // ink behind the last letter stays, too
        }
        let position = self.position(&at)?;
        let mut look = self.look_at(&at)?.1;
        look.remove("hidden"); // a new line behind hidden text is there to be seen
        let halves = self
            .doc()
            .split_paragraph(&local(), position, None)
            .map_err(failed)?;
        let next = Place {
            story: at.story.clone(),
            paragraph: halves.second_para_id,
            offset: 0,
        };
        self.move_marks(&at, &next)?;
        for half in [&at, &next] {
            if self.letters(half)?.0.is_empty() {
                self.set_mark(half, &look)?;
            }
        }
        Ok(next)
    }

    /// After a split: the end of a section goes with the second half, and only one of the two
    /// starts a page.
    fn move_marks(&self, first: &Place, second: &Place) -> Result<(), WordError> {
        let values = self.values(first)?;
        let mut deltas = [ParaAttrDelta::default(), ParaAttrDelta::default()];
        for key in SECTION {
            if let Some(value) = values.get(key) {
                deltas[0].other.insert(key.into(), None);
                deltas[1].other.insert(key.into(), Some(value.clone()));
            }
        }
        // A break in front of the letters stays there. One in the properties stays with these.
        let letters_moved = self.letters_before(&Place {
            offset: u32::MAX,
            ..first.clone()
        })? == 0;
        for (n, key) in PAGE_BREAKS.into_iter().enumerate() {
            let loser = usize::from(n == 0 || !letters_moved);
            if values.contains_key(key) {
                deltas[loser].other.insert(key.into(), None);
            }
        }
        for (place, delta) in [first, second].into_iter().zip(deltas) {
            if !delta.other.is_empty() {
                let paragraph = ParaSelector::One(place.paragraph.as_str().into());
                self.doc()
                    .set_paragraph_attrs(&local(), &paragraph, &delta)
                    .map_err(failed)?;
            }
        }
        Ok(())
    }

    /// What the engine knows about a paragraph, apart from its letters.
    fn values(&self, place: &Place) -> Result<Values, WordError> {
        let segments = self
            .doc()
            .paragraph_segments(&place.story, &place.paragraph);
        let segments = segments.map_err(failed)?.unwrap_or_default();
        let end = segments.into_iter().find_map(|s| match s.content {
            SegmentContent::Pilcrow(end) => Some(end.values),
            _ => None,
        });
        let end = end.ok_or(WordError::Damaged)?;
        Ok(end.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
    }

    /// Sets how an empty paragraph looks, which has no letters to tell it.
    fn set_mark(&self, place: &Place, look: &Values) -> Result<(), WordError> {
        // Here the size is a number, and in letters it is a map.
        let mark = look.iter().map(|(k, v)| match (k.as_str(), v) {
            ("fontSize", Any::Map(size)) => {
                let size = size.get("size").cloned().unwrap_or(Any::Null);
                (k.clone(), size)
            }
            _ => (k.clone(), v.clone()),
        });
        let delta = ParaAttrDelta {
            default_text_formatting: Patch::Set(mark.filter(|(_, v)| *v != Any::Null).collect()),
            ..Default::default()
        };
        let paragraph = ParaSelector::One(place.paragraph.as_str().into());
        self.doc()
            .set_paragraph_attrs(&local(), &paragraph, &delta)
            .map_err(failed)?;
        Ok(())
    }

    /// Deletes the text between two places of the same story, with the ends of the paragraphs in
    /// it. Ink goes only with a whole paragraph, as in Word. Returns where the text was.
    pub fn delete(&self, from: &Place, to: &Place) -> Result<Place, WordError> {
        let all = self.read(&from.story)?;
        let index = |place: &Place| all.iter().position(|p| p.id == place.paragraph);
        let (Some(first), Some(last)) = (index(from), index(to)) else {
            return Err(WordError::Damaged);
        };
        let story = &from.story;
        for (i, paragraph) in all[first..=last].iter().enumerate() {
            let source = self.source(&Place {
                story: story.clone(),
                paragraph: paragraph.id.clone(),
                offset: 0,
            });
            let joined = first != last;
            let locked = source.is_some_and(Source::is_locked);
            // The end of a section can go back to the paragraph that Enter took it from.
            let back = i > 0 && first + i == last && source.is_none();
            let fixed = joined
                && (paragraph.ends_section && !back
                    || i > 0 && source.is_some_and(Source::ends_section));
            if locked || fixed || (i > 0 && paragraph.blocks() > 0) {
                return Err(WordError::Locked);
            }
        }
        // Without letters in front, the last paragraph keeps its number and indents.
        let ends_section = self.source(from).is_some_and(Source::ends_section);
        let whole = first > 0 && all[first].blocks() == 0 && from.offset == 0;
        if whole && first < last && !ends_section {
            let place = |i: usize, offset| Place {
                story: story.clone(),
                paragraph: all[i].id.clone(),
                offset,
            };
            let start = self
                .position(&place(first - 1, all[first - 1].length))?
                .index;
            let end = self.position(&place(last - 1, all[last - 1].length))?.index;
            let range = StoryRange::new(&**story, start, end);
            self.doc().delete_range(&local(), range).map_err(failed)?;
            return self.delete(&place(last, 0), to);
        }
        let section = self.values(to)?;
        let (from, to) = (self.in_text(from)?, self.in_text(to)?);
        let inks = |place: &Place, part: Range<u32>| -> Result<Vec<u32>, WordError> {
            let (letters, blocks) = self.letters(place)?;
            let start = self.position(place)?.index - place.offset;
            let units = letters.encode_utf16().zip(blocks..);
            let inks = units.filter(|(unit, at)| *unit == INK as u16 && part.contains(at));
            Ok(inks.map(|(_, at)| start + at).collect())
        };
        let kept = if first == last {
            inks(&from, from.offset..to.offset)?
        } else {
            let whole = self.letters_before(&from)? == 0;
            let part = if whole { 0..0 } else { from.offset..u32::MAX };
            [inks(&from, part)?, inks(&to, 0..to.offset)?].concat()
        };
        let mut end = self.position(&to)?.index;
        let mut starts = vec![self.position(&from)?.index];
        starts.extend(kept.iter().map(|ink| ink + 1));
        // From the end, so that the places in front stay the same.
        for start in starts.into_iter().rev() {
            if start < end {
                let range = StoryRange::new(&**story, start, end);
                self.doc().delete_range(&local(), range).map_err(failed)?;
            }
            end = start.saturating_sub(1);
        }
        if first != last && all[last].ends_section {
            let mut delta = ParaAttrDelta::default();
            for key in SECTION {
                if let Some(value) = section.get(key) {
                    delta.other.insert(key.into(), Some(value.clone()));
                }
            }
            let paragraph = ParaSelector::One(from.paragraph.as_str().into());
            self.doc()
                .set_paragraph_attrs(&local(), &paragraph, &delta)
                .map_err(failed)?;
        }
        Ok(from)
    }

    /// Deletes the letter, or with `word` the word, before a place or after it.
    pub fn erase(&self, at: &Place, back: bool, word: bool) -> Result<Place, WordError> {
        let way = match (back, word) {
            (true, false) => Move::Left,
            (true, true) => Move::WordLeft,
            (false, false) => Move::Right,
            (false, true) => Move::WordRight,
        };
        let other = self.moved(at, way, 0.0)?;
        // The first letter of a cell has nothing before it.
        if other.story != at.story || other == *at {
            return Ok(at.clone());
        }
        if back {
            return self.delete(&other, at);
        }
        let mut at = at.clone();
        if other.paragraph != at.paragraph {
            // Only ink can be between the caret and the end of its paragraph, and that stays.
            let (text, start) = self.letters(&at)?;
            at.offset = start + text.encode_utf16().count() as u32;
        }
        self.delete(&at, &other)
    }

    /// Changes how the text between two places of a story looks.
    pub fn format(&self, from: &Place, to: &Place, change: &Change) -> Result<(), WordError> {
        let parts = self.between(from, to)?;
        if parts.iter().any(|(place, ..)| self.is_locked(place)) {
            return Err(WordError::Locked);
        }
        let set = |on: bool| if on { Patch::Set(true) } else { Patch::Clear };
        let mut delta = InlineFormatDelta::default();
        match change {
            Change::Bold(on) => delta.bold = set(*on),
            Change::Italic(on) => delta.italic = set(*on),
            Change::Underline(true) => delta.underline = Patch::Set(UnderlinePatch::default()),
            Change::Underline(false) => delta.underline = Patch::Clear,
            Change::Size(points) => delta.font_size = Patch::Set(*points),
            Change::Color(color) => {
                let color = color.trim_start_matches('#').to_uppercase();
                delta.color = Patch::Set(ColorPatch::Rgb(color));
            }
            Change::Font(name) => {
                delta.font_family = Patch::Set(FontFamilyPatch {
                    ascii: name.clone(),
                    h_ansi: Some(name.clone()),
                });
            }
            Change::Highlight(Some(color)) => delta.highlight = Patch::Set(color.clone()),
            Change::Highlight(None) => delta.highlight = Patch::Clear,
            Change::Align(side) => {
                let side = if *side == "both" { "justify" } else { side };
                for (place, ..) in parts {
                    let paragraph = ParaSelector::One(place.paragraph);
                    let delta = ParaAttrDelta {
                        alignment: Patch::Set(side.to_owned()),
                        ..Default::default()
                    };
                    self.doc()
                        .set_paragraph_attrs(&local(), &paragraph, &delta)
                        .map_err(failed)?;
                }
                return Ok(());
            }
        }
        for (place, start, end) in parts {
            let to = |offset| {
                self.position(&Place {
                    offset,
                    ..place.clone()
                })
            };
            let (start, end) = (to(start)?.index, to(end)?.index);
            if start < end {
                let range = StoryRange::new(&*place.story, start, end);
                self.doc()
                    .format_range(&local(), range, &delta)
                    .map_err(failed)?;
            }
        }
        Ok(())
    }

    /// How the text between two places looks, or what is typed at one place.
    pub fn style(&self, from: &Place, to: &Place) -> Result<Style, WordError> {
        let mut looks = Vec::new();
        for (place, start, end) in self.between(from, to)? {
            let segments = self
                .doc()
                .paragraph_segments(&place.story, &place.paragraph);
            let mut at = 0;
            for segment in segments.map_err(failed)?.unwrap_or_default() {
                let from = at;
                at += match &segment.content {
                    SegmentContent::Text(text) => text.encode_utf16().count() as u32,
                    _ => 1,
                };
                let is_text = matches!(segment.content, SegmentContent::Text(_));
                if is_text && from < end && at > start {
                    looks.push(Look::of(&segment.attributes));
                }
            }
        }
        if looks.is_empty() {
            looks.push(Look::of(&self.look_at(to)?.1));
        }
        let segments = self.doc().paragraph_segments(&from.story, &from.paragraph);
        let paragraph = story::read(segments.map_err(failed)?.unwrap_or_default());
        let paragraph = paragraph.into_iter().next();
        let first = &looks[0];
        let same = |other: fn(&Look, &Look) -> bool| looks.iter().all(|l| other(l, first));
        let size = first.size.filter(|_| same(|a, b| a.size == b.size));
        let color = first
            .color
            .as_ref()
            .filter(|_| same(|a, b| a.color == b.color));
        let font = first
            .font
            .as_ref()
            .filter(|_| same(|a, b| a.font == b.font));
        let highlight = first
            .highlight
            .as_ref()
            .filter(|_| same(|a, b| a.highlight == b.highlight));
        Ok(Style {
            bold: looks.iter().all(|l| l.bold),
            italic: looks.iter().all(|l| l.italic),
            underline: looks.iter().all(|l| l.underline.is_some()),
            size: size.map(|half| half / 2.0),
            color: color.map(|c| format!("#{}", c.to_lowercase())),
            font: font.cloned(),
            highlight: highlight.cloned(),
            align: paragraph.map_or("left", |p| p.alignment),
        })
    }
}
