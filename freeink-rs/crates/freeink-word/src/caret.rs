//! Where the caret goes.

use crate::session::{failed, Place, Session};
use crate::story::ink_key;
use crate::WordError;
use docx_edit::SegmentContent;
use unicode_segmentation::UnicodeSegmentation;

/// In the letters of a paragraph: a picture, a table and so on, and ink, where the caret does not
/// stop because it is seen elsewhere.
const OBJECT: char = '\u{FFFC}';
pub(crate) const INK: char = '\u{FFF9}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    LineStart,
    LineEnd,
    Start,
    End,
}

/// The UTF-16 units of the text before a letter.
fn units(text: &str) -> u32 {
    text.encode_utf16().count() as u32
}

/// The offsets between the letters or words of a text where the caret can stop. `from` is its
/// offset in the paragraph.
fn stops(text: &str, from: u32, words: bool) -> Vec<u32> {
    let mut all = vec![from];
    let parts: Vec<&str> = if words {
        text.split_word_bounds().collect()
    } else {
        text.graphemes(true).collect()
    };
    let mut at = from;
    for part in parts {
        at += units(part);
        if part.chars().all(|c| c == INK) || (words && part.trim().is_empty()) {
            // The space after a word belongs to it, and ink to what is after it.
            if words && all.len() > 1 {
                all.pop();
            } else {
                continue;
            }
        }
        all.push(at);
    }
    if all.last() != Some(&at) {
        all.push(at);
    }
    all
}

impl Session {
    /// The letters of a paragraph, and the offset of the first one after a table in front.
    pub(crate) fn letters(&self, place: &Place) -> Result<(String, u32), WordError> {
        let segments = self
            .doc()
            .paragraph_segments(&place.story, &place.paragraph);
        let segments = segments.map_err(failed)?.ok_or(WordError::Damaged)?;
        let (mut text, mut blocks) = (String::new(), 0);
        for segment in &segments {
            match &segment.content {
                SegmentContent::Text(part) => text += part,
                SegmentContent::Pilcrow(_) => break,
                SegmentContent::OtherEmbed { payload, .. } if ink_key(payload).is_some() => {
                    text.push(INK)
                }
                SegmentContent::OtherEmbed { kind, .. } if kind == "break" => text.push('\n'),
                SegmentContent::OtherEmbed { .. } => text.push(OBJECT),
            }
        }
        let start = self.in_text(&Place {
            offset: 0,
            ..place.clone()
        })?;
        for _ in 0..start.offset {
            text.remove(0);
            blocks += 1;
        }
        Ok((text, blocks))
    }

    /// How many letters are before a place in its paragraph. Other than its offset, this stays the
    /// same when ink comes or goes.
    pub fn letters_before(&self, place: &Place) -> Result<usize, WordError> {
        let (text, start) = self.letters(place)?;
        let before = text
            .encode_utf16()
            .take((place.offset.max(start) - start) as usize);
        Ok(before.filter(|u| *u != INK as u16).count())
    }

    /// The place behind so many letters of the same paragraph.
    pub fn behind_letters(&self, place: &Place, count: usize) -> Result<Place, WordError> {
        let (text, start) = self.letters(place)?;
        let letters = text.encode_utf16().enumerate();
        let mut letters = letters.filter(|(_, u)| *u != INK as u16);
        let last = count.checked_sub(1).and_then(|n| letters.nth(n));
        Ok(Place {
            offset: start + last.map_or(0, |(i, _)| i as u32 + 1),
            ..place.clone()
        })
    }

    /// The text between two places of a story, with a line for each paragraph.
    pub fn text(&self, from: &Place, to: &Place) -> Result<String, WordError> {
        let mut lines = Vec::new();
        for line in self.between(from, to)? {
            let (text, start) = self.letters(&line.0)?;
            let units: Vec<u16> = text.encode_utf16().collect();
            let end = units.len() as u32 + start;
            let [a, b] = [line.1, line.2].map(|o| (o.clamp(start, end) - start) as usize);
            let part = String::from_utf16_lossy(&units[a..b.max(a)]);
            lines.push(part.replace([INK, OBJECT], ""));
        }
        Ok(lines.join("\n"))
    }

    /// The parts of the paragraphs between two places of a story.
    pub(crate) fn between(
        &self,
        from: &Place,
        to: &Place,
    ) -> Result<Vec<(Place, u32, u32)>, WordError> {
        if from.paragraph == to.paragraph {
            let place = Place {
                offset: 0,
                ..from.clone()
            };
            return Ok(vec![(place, from.offset, to.offset)]);
        }
        let all = self.paragraphs(&from.story)?;
        let index = |p: &Place| all.iter().position(|l| l.id == p.paragraph);
        let (Some(first), Some(last)) = (index(from), index(to)) else {
            return Err(WordError::Damaged);
        };
        let parts = (first..=last).map(|i| {
            let place = Place {
                story: from.story.clone(),
                paragraph: all[i].id.clone(),
                offset: 0,
            };
            let start = if i == first {
                from.offset
            } else {
                all[i].start
            };
            let end = if i == last { to.offset } else { all[i].end };
            (place, start, end)
        });
        Ok(parts.collect())
    }

    /// Two places of one story, the first one first.
    pub fn in_order(&self, a: &Place, b: &Place) -> Option<(Place, Place)> {
        if a.story == b.story && a.paragraph == b.paragraph {
            let (from, to) = if a.offset <= b.offset { (a, b) } else { (b, a) };
            return Some((from.clone(), to.clone()));
        }
        let all = self.paragraphs(&a.story).ok()?;
        let index = |p: &Place| {
            let i = all.iter().position(|l| l.id == p.paragraph)?;
            Some((i, p.offset))
        };
        if a.story != b.story {
            return None;
        }
        let ordered = index(a)? <= index(b)?;
        let (from, to) = if ordered { (a, b) } else { (b, a) };
        Some((from.clone(), to.clone()))
    }

    /// The start and the letters of every paragraph, to find what an undo changes.
    pub fn letters_of_all(&self) -> Result<Vec<(Place, String)>, WordError> {
        let mut all = Vec::new();
        for story in self.stories() {
            for line in self.paragraphs(&story)? {
                let place = Place {
                    story: story.clone(),
                    paragraph: line.id,
                    offset: line.start,
                };
                let letters = self.letters(&place)?.0;
                all.push((place, letters));
            }
        }
        Ok(all)
    }

    /// The end of what is not as it was `before`.
    pub fn changed_at(&self, before: &[(Place, String)]) -> Option<Place> {
        let now = self.letters_of_all().ok()?;
        let shorter = now.len().min(before.len());
        let same = now.iter().zip(before).take_while(|(a, b)| a == b).count();
        if same == now.len() && same == before.len() {
            return None;
        }
        let rest = now.iter().rev().zip(before.iter().rev());
        let same_after = rest.take_while(|(a, b)| a == b).count();
        let after = same_after.min(shorter - same);
        let Some((place, text)) = now[same..now.len() - after].last() else {
            // Only paragraphs are gone.
            let (place, text) = &now[same.saturating_sub(1)];
            let end = if same > 0 { units(text) } else { 0 };
            return Some(Place {
                offset: place.offset + end,
                ..place.clone()
            });
        };
        let mut offset = units(text);
        if let Some((old_place, old)) = before[same..before.len() - after].last() {
            let one = old_place.paragraph == place.paragraph;
            let both = text.chars().zip(old.chars());
            let first = both.take_while(|(a, b)| a == b).count();
            let first = if one { first } else { 0 };
            let most = text.chars().count().min(old.chars().count()) - first;
            let back = text.chars().rev().zip(old.chars().rev()).take(most);
            let end: String = back.take_while(|(a, b)| a == b).map(|(a, _)| a).collect();
            offset -= units(&end);
        }
        Some(Place {
            offset: place.offset + offset,
            ..place.clone()
        })
    }

    /// The word around a place.
    pub fn word(&self, place: &Place) -> Result<(Place, Place), WordError> {
        let (text, start) = self.letters(place)?;
        let mut at = start;
        for part in text.split_word_bounds() {
            let end = at + units(part);
            if place.offset < end || end == start + units(&text) {
                let to = |offset| Place {
                    offset,
                    ..place.clone()
                };
                return Ok((to(at), to(end)));
            }
            at = end;
        }
        Ok((place.clone(), place.clone()))
    }

    /// The first and the last place of the text or a cell.
    pub fn ends(&self, story: &str) -> Result<(Place, Place), WordError> {
        let all = self.paragraphs(story)?;
        let (Some(first), Some(last)) = (all.first(), all.last()) else {
            return Err(WordError::Damaged);
        };
        let place = |id: &str, offset| Place {
            story: story.to_owned(),
            paragraph: id.to_owned(),
            offset,
        };
        Ok((place(&first.id, first.start), place(&last.id, last.end)))
    }

    /// Where the caret comes to from `place`. `goal` is the way from the left that moves up and
    /// down keep.
    pub fn moved(&self, place: &Place, way: Move, goal: f64) -> Result<Place, WordError> {
        let view = self.view.as_ref().ok_or(WordError::Damaged)?;
        let to = |offset| Place {
            offset,
            ..place.clone()
        };
        let found = match way {
            Move::Left | Move::Right | Move::WordLeft | Move::WordRight => {
                let words = matches!(way, Move::WordLeft | Move::WordRight);
                let back = matches!(way, Move::Left | Move::WordLeft);
                let (text, start) = self.letters(place)?;
                let stops = stops(&text, start, words);
                let next = if back {
                    stops.iter().rev().find(|s| **s < place.offset)
                } else {
                    stops.iter().find(|s| **s > place.offset)
                };
                // Only ink in front of the caret is no way to go.
                let letters = |offset: u32| {
                    let units: Vec<u16> = text.encode_utf16().collect();
                    let [a, b] = [offset, place.offset].map(|o| (o.max(start) - start) as usize);
                    let part = &units[a.min(b)..a.max(b).min(units.len())];
                    part.iter().any(|u| *u != INK as u16)
                };
                match next {
                    Some(&offset) if letters(offset) => Some(to(offset)),
                    _ => self.beside(place, back)?,
                }
            }
            Move::Up | Move::Down => {
                let up = way == Move::Up;
                let goes_on = |to: &Place| {
                    let ends = view.caret(place).zip(view.caret(to));
                    ends.is_none_or(|(a, b)| {
                        let (a, b) = ((a.page, a.y), (b.page, b.y));
                        if up {
                            b < a
                        } else {
                            b > a
                        }
                    })
                };
                match view.above(place, up, goal).filter(goes_on) {
                    Some(to) => Some(to),
                    // The engine finds no way out of a table row that goes over two pages.
                    None => {
                        let (side, on) = if up {
                            (Move::LineStart, Move::Left)
                        } else {
                            (Move::LineEnd, Move::Right)
                        };
                        let end = self.moved(place, side, goal)?;
                        Some(self.moved(&end, on, goal)?).filter(|to| *to != end)
                    }
                }
            }
            Move::LineStart | Move::LineEnd => {
                let (text, start) = self.letters(place)?;
                let caret = view.caret(place);
                let same = |offset: &u32| {
                    let (a, b) = (caret, view.caret(&to(*offset)));
                    let near = |a: crate::Caret, b: crate::Caret| {
                        a.page == b.page && (a.y + a.height - b.y - b.height).abs() < a.height / 2.0
                    };
                    a.zip(b).is_none_or(|(a, b)| near(a, b))
                };
                let mut stops = stops(&text, start, false);
                if way == Move::LineStart {
                    stops.reverse();
                    stops.retain(|s| *s <= place.offset);
                } else {
                    stops.retain(|s| *s >= place.offset);
                }
                stops.into_iter().take_while(same).last().map(to)
            }
            Move::Start => view.first(),
            Move::End => Some(self.ends("body")?.1),
        };
        Ok(found.unwrap_or_else(|| place.clone()))
    }

    /// The end of the paragraph before, or the start of the one after.
    fn beside(&self, place: &Place, back: bool) -> Result<Option<Place>, WordError> {
        let view = self.view.as_ref().ok_or(WordError::Damaged)?;
        let Some(next) = view.beside(place, back) else {
            return Ok(None);
        };
        let (text, start) = self.letters(&next)?;
        let offset = if back { start + units(&text) } else { start };
        Ok(Some(Place { offset, ..next }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caret_stops_between_letters_and_not_at_ink() {
        let text = format!("{INK}ế e\u{301}😀");
        assert_eq!(stops(&text, 1, false), [1, 3, 4, 6, 8]);
        assert_eq!(stops("một hai, ba", 0, true), [0, 4, 7, 9, 11]);
        assert_eq!(stops("", 2, true), [2]);
    }
}
