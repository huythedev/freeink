//! Ink on the pages: which paragraph it belongs to, and where it is seen.

use crate::caret::INK as INK_LETTER;
use crate::ink::Ink;
use crate::object::InkObject;
use crate::session::{failed, local, Place, Session};
use crate::story::{ink_key, INK};
use crate::WordError;
use docx_edit::{Position, SegmentContent, StoryRange};
use freeink_core::{move_item, stroke_bounds, BoxRect, Item};

/// Strokes that are drawn this near to each other become one object, as in Word.
const NEAR: f64 = 48.0;
const MOST_STROKES: usize = 40;
pub const NO_TEXT: WordError = WordError::Ink("There is no text here that ink could belong to");

const NO_STROKES: WordError = WordError::Ink("ink without strokes");

/// Where an ink object is in the text.
#[derive(Clone)]
struct Found {
    story: String,
    paragraph: String,
    index: u32,
}

/// An ink object on a page, with its strokes where they are on the page.
#[derive(Clone)]
struct Put {
    key: String,
    found: Found,
    strokes: Vec<Item>,
    area: BoxRect,
    /// The corner of the box around the points.
    corner: (f64, f64),
    order: u32,
    /// Whether it was taken out again and became a part of the next one.
    joined: bool,
}

impl Put {
    /// Whether these strokes shall become a part of it.
    fn takes(&self, place: &Place, strokes: &[Item]) -> bool {
        self.found.story == place.story
            && self.found.paragraph == place.paragraph
            && self.strokes.len() + strokes.len() <= MOST_STROKES
            && strokes
                .iter()
                .filter_map(bounds)
                .all(|b| are_near(&self.area, &b))
    }
}

fn bounds(item: &Item) -> Option<BoxRect> {
    let Item::Stroke {
        points,
        width,
        tool,
        ..
    } = item
    else {
        return None;
    };
    Some(stroke_bounds(points, *width, *tool))
}

fn are_near(a: &BoxRect, b: &BoxRect) -> bool {
    let gap = |a: f64, aw: f64, b: f64, bw: f64| (b - a - aw).max(a - b - bw);
    gap(a.x, a.w, b.x, b.w) < NEAR && gap(a.y, a.h, b.y, b.h) < NEAR
}

impl Session {
    /// The strokes of an ink object, from the corner of the box around their points.
    pub fn strokes(&self, key: &str) -> Option<&[Item]> {
        self.inks.get(key).map(|o| &o.ink.strokes[..])
    }

    /// The key of the ink that was drawn or changed last.
    pub fn last_ink(&self) -> &str {
        &self.last_ink
    }

    /// The ink objects of a page, from the lowest to the highest, with their strokes where they
    /// are on the page.
    pub fn ink_on(&self, page: usize) -> Vec<(String, Vec<Item>)> {
        let shown = self.view.iter().flat_map(|v| v.inks(page));
        let inks = shown.filter_map(|shown| {
            let object = self.inks.get(&shown.key)?;
            let mut strokes = object.ink.strokes.clone();
            for item in &mut strokes {
                let (x, y) = (shown.area.x - object.area.x, shown.area.y - object.area.y);
                move_item(item, x, y);
            }
            Some((shown.key, strokes))
        });
        inks.collect()
    }

    /// Puts new strokes on a page, each group as its own step of the history. A group belongs to
    /// the paragraph that is nearest to its start. Returns the ink objects that the groups are in,
    /// or nothing for one that no text is there for.
    pub fn draw(
        &mut self,
        page: usize,
        groups: &[Vec<Item>],
    ) -> Result<Vec<Option<String>>, WordError> {
        let mut keys = Vec::new();
        while keys.len() < groups.len() {
            if !keys.is_empty() {
                self.step();
            }
            // One layout for all, because it takes long.
            let put = self.put_all(page, &groups[keys.len()..])?;
            let good = self.settle(page, &put)?;
            keys.extend(put[..good].iter().map(|put| Some(put.key.clone())));
            if good < put.len() {
                // The engine does not show ink in this paragraph.
                for _ in good + 1..put.len() {
                    self.undo();
                }
                self.take_out(&put[good].found)?;
                keys.push(self.draw_elsewhere(page, &groups[keys.len()])?);
            } else if put.is_empty() {
                keys.push(None);
            }
        }
        Ok(keys)
    }

    /// Puts groups of strokes into the text, up to the first that has no place there.
    fn put_all(&mut self, page: usize, groups: &[Vec<Item>]) -> Result<Vec<Put>, WordError> {
        let mut last = self.last_on(page);
        let mut put: Vec<Put> = Vec::new();
        for strokes in groups {
            let Some(place) = self.places_for(page, strokes)?.into_iter().next() else {
                break;
            };
            if !put.is_empty() {
                self.step();
            }
            let new = match last.take().filter(|last| last.takes(&place, strokes)) {
                Some(mut old) => {
                    self.take_out(&old.found)?;
                    old.strokes.extend_from_slice(strokes);
                    if let Some(last) = put.last_mut() {
                        last.joined = true;
                    }
                    self.put(old.found, old.strokes, old.order)?
                }
                None => self.put_at(place, strokes)?,
            };
            last = Some(new.clone());
            put.push(new);
        }
        Ok(put)
    }

    fn put_at(&mut self, place: Place, strokes: &[Item]) -> Result<Put, WordError> {
        self.order += 1;
        let found = self.behind_ink(place)?;
        self.put(found, strokes.to_vec(), self.order)
    }

    /// Tries all places for strokes that the engine did not show in the first one.
    fn draw_elsewhere(
        &mut self,
        page: usize,
        strokes: &[Item],
    ) -> Result<Option<String>, WordError> {
        self.layout()?;
        for place in self.places_for(page, strokes)? {
            let put = self.put_at(place, strokes)?;
            if self.settle(page, std::slice::from_ref(&put))? == 1 {
                return Ok(Some(put.key));
            }
            self.take_out(&put.found)?;
        }
        self.layout()?;
        Ok(None)
    }

    /// The places in the text that ink on a page can be tied to, the best one first.
    fn places_for(&self, page: usize, strokes: &[Item]) -> Result<Vec<Place>, WordError> {
        let Some(Item::Stroke { points, .. }) = strokes.first() else {
            return Err(NO_STROKES);
        };
        let start = points.first().ok_or(NO_STROKES)?;
        let view = self.view.as_ref().ok_or(WordError::Damaged)?;
        let near = view.place_at(page, start.x, start.y);
        let first = near.clone().map(|place| Place { offset: 0, ..place });
        // A long paragraph may start on another page, and its ink would be there. Then it is tied
        // to the next one, or to a line in the middle.
        let places = [first, view.first_on(page), near].into_iter().flatten();
        let places = places.filter(|p| view.caret(p).is_some_and(|c| c.page == page));
        places.map(|place| self.in_text(&place)).collect()
    }

    /// Later ink is above the ink that is there already, so it comes behind it in the text.
    fn behind_ink(&self, mut place: Place) -> Result<Found, WordError> {
        let (letters, start) = self.letters(&place)?;
        if place.offset == start {
            let inks = letters.chars().take_while(|c| *c == INK_LETTER);
            place.offset += inks.count() as u32;
        }
        Ok(Found {
            index: self.position(&place)?.index,
            story: place.story,
            paragraph: place.paragraph,
        })
    }

    /// The ink that was drawn last, if it is on this page: new strokes may become a part of it.
    fn last_on(&self, page: usize) -> Option<Put> {
        let shown = self.view.as_ref()?.inks(page).into_iter();
        let area = shown.rev().find(|i| i.key == self.last_ink)?.area;
        let mut inks = self.ink_on(page).into_iter();
        let (key, strokes) = inks.find(|(key, _)| *key == self.last_ink)?;
        Some(Put {
            found: self.find_ink(&key)?,
            order: self.inks.get(&key)?.order,
            key,
            strokes,
            area,
            corner: (0.0, 0.0),
            joined: false,
        })
    }

    /// Changes an ink object of a page to these strokes, which are where they are on the page. It
    /// is deleted when there are none.
    pub fn redraw(&mut self, page: usize, key: &str, strokes: Vec<Item>) -> Result<(), WordError> {
        let found = self.find_ink(key).ok_or(WordError::Damaged)?;
        self.take_out(&found)?;
        if strokes.is_empty() {
            return self.layout();
        }
        let order = self.inks.get(key).map_or(self.order, |o| o.order);
        let put = self.put(found, strokes, order)?;
        match self.settle(page, &[put])? {
            1 => Ok(()),
            _ => Err(NO_TEXT),
        }
    }

    fn find_ink(&self, key: &str) -> Option<Found> {
        for story in self.stories() {
            let (mut at, mut index) = (0, None);
            for segment in self.doc().story_segments(&story).ok()? {
                match &segment.content {
                    SegmentContent::Text(text) => at += text.encode_utf16().count() as u32,
                    SegmentContent::Pilcrow(end) => {
                        if let Some(index) = index {
                            return Some(Found {
                                story,
                                paragraph: end.para_id.to_string(),
                                index,
                            });
                        }
                        at += 1;
                    }
                    SegmentContent::OtherEmbed { payload, .. } => {
                        if ink_key(payload) == Some(key) {
                            index = Some(at);
                        }
                        at += 1;
                    }
                }
            }
        }
        None
    }

    fn take_out(&self, found: &Found) -> Result<(), WordError> {
        let range = StoryRange::new(&*found.story, found.index, found.index + 1);
        self.doc().delete_range(&local(), range).map_err(failed)?;
        Ok(())
    }

    /// Puts ink into the text. Where it is seen is not known before `settle`.
    fn put(&mut self, found: Found, strokes: Vec<Item>, order: u32) -> Result<Put, WordError> {
        let (ink, corner) = Ink::gather(strokes.clone());
        let mut object = InkObject::new(ink, None).ok_or(NO_STROKES)?;
        object.order = order;
        object.tie((0.0, 0.0));
        let area = BoxRect {
            x: corner.0 + object.area.x,
            y: corner.1 + object.area.y,
            ..object.area
        };
        let key = self.insert_object(Position::new(&*found.story, found.index), object)?;
        Ok(Put {
            key,
            found,
            strokes,
            area,
            corner,
            order,
            joined: false,
        })
    }

    /// Ties new ink to its paragraphs so that it is seen where its strokes are on the page. Returns
    /// how many of them there are before the first that the engine does not show.
    fn settle(&mut self, page: usize, put: &[Put]) -> Result<usize, WordError> {
        self.layout()?;
        // Only the engine knows where a paragraph is, and only for ink that is there now. What
        // became a part of the next one was in the same paragraph.
        let mut good = put.len();
        let mut paragraph = None;
        for (i, put) in put.iter().enumerate().rev() {
            if !put.joined {
                let shown = self.view.iter().flat_map(|v| v.inks(page));
                let shown = shown.into_iter().find(|i| i.key == put.key);
                let area = self.inks[&put.key].area;
                paragraph = shown.map(|shown| (shown.area.x - area.x, shown.area.y - area.y));
            }
            match (paragraph, self.inks.get_mut(&put.key)) {
                (Some((x, y)), Some(object)) => object.tie((put.corner.0 - x, put.corner.1 - y)),
                _ => good = i,
            }
        }
        self.see_inks();
        if let Some(last) = put[..good].last() {
            self.last_ink = last.key.clone();
        }
        Ok(good)
    }

    /// Ties strokes to the start of a paragraph. `at` is where the corner of their points is, from
    /// the left of the column and the top of the paragraph.
    pub fn insert_ink(
        &mut self,
        place: &Place,
        strokes: Vec<Item>,
        at: (f64, f64),
    ) -> Result<String, WordError> {
        let (ink, _) = Ink::gather(strokes);
        let mut object = InkObject::new(ink, None).ok_or(NO_STROKES)?;
        object.tie(at);
        let start = Place {
            offset: 0,
            ..place.clone()
        };
        let position = self.position(&self.in_text(&start)?)?;
        self.order += 1;
        object.order = self.order;
        self.insert_object(position, object)
    }

    fn insert_object(&mut self, at: Position, object: InkObject) -> Result<String, WordError> {
        let key = format!("n{}", self.made);
        let payload = object.payload(&key)?;
        self.doc()
            .insert_embed(&local(), at, "image", payload)
            .map_err(failed)?;
        self.made += 1;
        self.inks.insert(key.clone(), object);
        self.unsent.push(format!("{INK}{key}"));
        Ok(key)
    }
}
