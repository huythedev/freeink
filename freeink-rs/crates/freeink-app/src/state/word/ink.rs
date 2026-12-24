//! The ink of a Word file: between the tools, the document and the screen.

use super::{guarded, WordDoc};
use crate::canvas::WordText;
use crate::state::pages::PageView;
use crate::state::{is_selected, new_id, FreeInkApp};
use eframe::egui;
use freeink_core::{cut_ink, shape_stroke, Item, Page, PageTemplate};
use freeink_word::{Place, WordError, NO_TEXT};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Lines go into the document when the pen has rested for so long. That takes time in a long
/// document, and must not hold up the next line.
const INK_AFTER: Duration = Duration::from_millis(600);

/// The pages and items that are new in their place, and why something was left out.
type NewInk = (Vec<(usize, Arc<Item>)>, Option<String>);

/// The parts of a line that the pixel eraser cut. Their ids begin with that of the line.
pub(in crate::state) fn cut_line(line: &Item) -> Option<Vec<Item>> {
    let mut parts = cut_ink(line, new_id)?;
    let id = line.id().unwrap_or_default();
    for part in &mut parts {
        part.set_id(Some(format!("{id}/{}", new_id())));
    }
    Some(parts)
}

impl WordDoc {
    /// Takes the pages anew from the document.
    pub(super) fn read_pages(&mut self) {
        let drawn: Vec<_> = (0..self.known.len()).map(|p| self.drawn(p)).collect();
        let count = self.session.view().map_or(1, |v| v.page_count().max(1));
        let pages = &mut self.note.pages;
        pages.resize_with(count, || Page::new(PageTemplate::Blank));
        self.owners.clear();
        for (i, page) in pages.iter_mut().enumerate() {
            page.items.clear();
            for (key, strokes) in self.session.ink_on(i) {
                let ids = self.ids.entry(key.clone()).or_default();
                while ids.len() < strokes.len() {
                    ids.push(new_id());
                }
                for (mut stroke, id) in strokes.into_iter().zip(ids) {
                    stroke.set_id(Some(id.clone()));
                    self.owners.insert(id.clone(), key.clone());
                    page.items.push(Arc::new(stroke));
                }
            }
        }
        self.known = pages.iter().map(|p| p.items.clone()).collect();
        for (page, items) in pages.iter_mut().zip(drawn) {
            page.items.extend(items);
        }
    }

    /// The ink object that an item is in or, for the parts of a cut line, was cut from.
    fn owner(&self, item: &Item) -> Option<&String> {
        let id = item.id()?;
        let whole = || self.owners.get(id.rsplit_once('/')?.0);
        self.owners.get(id).or_else(whole)
    }

    fn is_changed(&self, page: usize) -> bool {
        let (now, before) = (&self.note.pages[page].items, &self.known[page]);
        now.len() != before.len() || now.iter().zip(before).any(|(a, b)| !Arc::ptr_eq(a, b))
    }

    /// Puts what the tools changed into the document, as one step or, for lines that were `drawn`
    /// one after the other, as one for each. Returns the pages and items that are new
    /// in their place, and why something was left out.
    fn write_ink(&mut self, drawn: bool) -> Result<NewInk, WordError> {
        let mut new = Vec::new();
        let mut left_out = None;
        for page in 0..self.known.len() {
            if !self.is_changed(page) {
                continue;
            }
            let before = std::mem::take(&mut self.known[page]);
            let now = std::mem::take(&mut self.note.pages[page].items);
            // What stays where it is, by ink object, and what comes to a place.
            let mut keys: Vec<(String, usize)> = Vec::new();
            for item in &before {
                let key = self.owner(item).ok_or(WordError::Damaged)?;
                match keys.iter_mut().find(|(k, _)| k == key) {
                    Some((_, count)) => *count += 1,
                    None => keys.push((key.clone(), 1)),
                }
            }
            let mut stay: HashMap<String, (usize, Vec<Arc<Item>>)> = HashMap::new();
            let mut come: Vec<(Option<String>, Vec<Arc<Item>>)> = Vec::new();
            for item in now {
                let key = self.owner(&item).cloned();
                let old = before.iter().find(|b| b.id() == item.id());
                let same = old.is_some_and(|old| Arc::ptr_eq(old, &item));
                // Ink of Word has no eraser marks: a line that was not cut through stays whole.
                let whole = old.filter(|_| !item.erasures().is_empty());
                let part = key.is_some() && old.is_none();
                match key {
                    Some(key) if same || part || whole.is_some() => {
                        let (count, items) = stay.entry(key).or_default();
                        *count += usize::from(!part);
                        items.push(whole.cloned().unwrap_or(item));
                    }
                    key => {
                        let parts = cut_ink(&item, new_id).or_else(|| match &*item {
                            Item::Stroke { .. } => Some(vec![Item::clone(&item)]),
                            other => shape_stroke(other).map(|stroke| vec![stroke]),
                        });
                        if parts.is_none() {
                            left_out = Some("A Word file takes only ink here".to_owned());
                        }
                        for item in parts.into_iter().flatten().map(Arc::new) {
                            new.push((page, item.clone()));
                            match come.iter_mut().find(|(k, _)| *k == key && !drawn) {
                                Some((_, items)) => items.push(item),
                                None => come.push((key.clone(), vec![item])),
                            }
                        }
                    }
                }
            }
            let bare = |items: &[Arc<Item>]| -> Vec<Item> {
                let strokes = items.iter().map(|it| {
                    let mut stroke = Item::clone(it);
                    stroke.set_id(None);
                    stroke
                });
                strokes.collect()
            };
            let ids = |items: &[Arc<Item>]| -> Vec<String> {
                let known = items.iter().map(|it| {
                    let id = it.id().filter(|id| !id.contains('/'));
                    id.map_or_else(new_id, String::from)
                });
                known.collect()
            };
            for (key, count) in keys {
                let (kept, items) = stay.remove(&key).unwrap_or_default();
                if kept == count && items.len() == count {
                    continue;
                }
                self.session.redraw(page, &key, bare(&items))?;
                if !items.is_empty() {
                    let key = self.session.last_ink().to_owned();
                    self.ids.insert(key, ids(&items));
                }
            }
            let mut joined = self.session.last_ink().to_owned();
            let groups: Vec<_> = come.iter().map(|(_, items)| bare(items)).collect();
            let keys = if drawn {
                self.session.draw(page, &groups)?
            } else {
                let each = groups.chunks(1).map(|group| self.session.draw(page, group));
                each.collect::<Result<Vec<_>, _>>()?.concat()
            };
            for ((_, items), key) in come.iter().zip(keys) {
                let Some(key) = key else {
                    if !drawn {
                        return Err(NO_TEXT); // it stays where it was
                    }
                    left_out = Some(NO_TEXT.to_string());
                    continue;
                };
                let count = self.session.strokes(&key).map_or(0, <[Item]>::len);
                let mut all = Vec::new();
                if count > items.len() {
                    all = self.ids.get(&joined).cloned().unwrap_or_default();
                    all.resize_with(count - items.len(), new_id);
                }
                all.extend(ids(items));
                self.ids.insert(key.clone(), all);
                joined = key;
            }
        }
        Ok((new, left_out))
    }

    /// The ink objects of which something is being erased or moved right now, and their other
    /// strokes.
    fn unfinished(
        &self,
        page: usize,
        moved: Option<&HashSet<String>>,
    ) -> (Vec<String>, Vec<Arc<Item>>) {
        if moved.is_none() && !self.is_changed(page) {
            return Default::default();
        }
        let now: HashSet<_> = self.note.pages[page]
            .items
            .iter()
            .map(Arc::as_ptr)
            .collect();
        let stays = |it: &Arc<Item>| {
            now.contains(&Arc::as_ptr(it)) && !moved.is_some_and(|ids| is_selected(ids, it))
        };
        let gone = self.known[page].iter().filter(|it| !stays(it));
        let hidden: HashSet<&String> = gone.filter_map(|it| self.owner(it)).collect();
        let rest = self.known[page]
            .iter()
            .filter(|it| stays(it) && self.owner(it).is_some_and(|key| hidden.contains(key)));
        let rest = rest.cloned().collect();
        (hidden.into_iter().cloned().collect(), rest)
    }

    /// The lines of a page that the document does not have yet.
    pub(super) fn drawn(&self, page: usize) -> Vec<Arc<Item>> {
        // The picture of a page can come when an edit took the page away.
        let is_gone = page >= self.known.len();
        if self.ink_due.is_none() || is_gone || !self.is_changed(page) {
            return Vec::new();
        }
        self.note.pages[page].items[self.known[page].len()..].to_vec()
    }
}

impl FreeInkApp {
    /// Adds a line to the current page of the Word file. It is shown already.
    pub fn add_word_ink(&mut self, item: Arc<Item>) {
        let page = self.current_page_idx;
        let word = self.word.as_ref();
        if word.is_some_and(|w| w.ink_due.is_some() && !w.is_changed(page)) {
            self.write_drawn_ink(); // on another page
        }
        if let Some(word) = &mut self.word {
            word.note.pages[page].items.push(item);
            word.ink_due = Some(Instant::now() + INK_AFTER);
            self.touch_word();
        }
    }

    /// Puts the lines into the document that were just drawn. Anything else that is done to the
    /// document comes after that.
    pub fn write_drawn_ink(&mut self) {
        if self.word.as_ref().is_some_and(|w| w.ink_due.is_some()) {
            self.save_word_ink();
        }
    }

    /// Takes over what a tool did with the ink on the pages.
    pub(in crate::state) fn save_word_ink(&mut self) {
        let Some(word) = &mut self.word else {
            return;
        };
        let drawn = word.ink_due.take().is_some();
        if !(0..word.known.len()).any(|page| word.is_changed(page)) {
            return;
        }
        word.session.step();
        word.last_edit = None;
        // Ink counts as one letter, but the caret stays between the same ones.
        let places = |w: &WordDoc| w.text.as_ref().map_or(Vec::new(), WordText::places);
        let at = |p: &Place| word.session.letters_before(p).ok();
        let before: Vec<_> = places(word).iter().map(at).collect();
        let before_ink = word.session.revision();
        let done = guarded(|| word.write_ink(drawn));
        if done.is_err() {
            let session = &mut word.session;
            let _ = guarded(|| {
                session.take_back(before_ink);
                Ok(())
            });
        }
        if let Some(text) = &mut word.text {
            text.move_places(|i, place| word.session.behind_letters(place, before[i]?).ok());
        }
        self.touch_word();
        let Some((new, left_out)) = self.show_word_change(done) else {
            return;
        };
        // The engine draws the page again. Until then, the new ink is shown this way.
        for (page, item) in new {
            let Some(view) = self.views.get_mut(&page) else {
                continue;
            };
            view.orders.clear();
            if drawn {
                continue; // it is there already
            }
            let part = view.surface.commit_stroke(&item, PageTemplate::Blank);
            view.changed = match (view.changed, part) {
                (Some(a), Some(b)) => Some(a.union(b)),
                (a, b) => a.or(b),
            };
        }
        if let Some(reason) = left_out {
            self.show_toast(reason, None, None);
        }
    }

    /// Makes the pages in view ready.
    pub fn show_word_pages(&mut self, pages: Range<usize>) {
        // While ink is erased or moved, its page must stay as it is.
        if self.drawing.is_some() {
            return;
        }
        // Lines go into the document before their page is put away.
        let away = |w: &WordDoc| {
            let lines = |page| !pages.contains(&page) && w.is_changed(page);
            (0..w.known.len()).any(lines)
        };
        if self.word.as_ref().is_some_and(away) {
            self.write_drawn_ink();
        }
        let Some(word) = &mut self.word else {
            return;
        };
        let session = &mut word.session;
        match guarded(|| session.show(pages)) {
            Ok(false) => {}
            Ok(true) => word.read_pages(),
            Err(error) => self.word_failed(&error),
        }
    }

    /// Orders the picture of a page if it is needed. Returns whether it was.
    pub(in crate::state) fn prepare_word_page(&mut self, ctx: &egui::Context, idx: usize) -> bool {
        let size = self.page_size(idx);
        let scale = self.page_scale(ctx, idx);
        let settle = Duration::from_millis(150).saturating_sub(self.zoomed_at.elapsed());
        let moved = self.drag.as_ref().is_some_and(|d| d.moved);
        let Some(word) = &mut self.word else {
            return false;
        };
        let new = || PageView::new(scale);
        let view = self.views.entry(idx).or_insert_with(new);
        if view.texture.is_none() {
            view.surface.resize(scale, size);
            view.surface.show_pixels(1, &[]);
            view.upload(ctx, view.surface.full_rect());
        }
        if let Some(part) = view.changed.take() {
            view.upload(ctx, part);
        }
        let ordered = view.orders.last().map_or(view.surface.scale, |o| o.1);
        if !view.stale {
            if ordered == scale {
                return false;
            }
            if !settle.is_zero() {
                ctx.request_repaint_after(settle); // stretch the old picture meanwhile
                return false;
            }
        }
        let (hidden, rest) = if idx == self.current_page_idx {
            word.unfinished(idx, moved.then_some(&self.selection))
        } else {
            Default::default()
        };
        let Some(number) = word.session.paint(idx, scale, &hidden) else {
            return false;
        };
        view.orders.push((number, scale, rest));
        view.stale = false;
        true
    }

    /// Shows the pages that were drawn in the background.
    pub fn receive_word_pages(&mut self, ctx: &egui::Context) {
        // Never swap the page picture under a moving pen.
        if self.live_stroke.is_some() {
            return;
        }
        if let Some(due) = self.word.as_ref().and_then(|w| w.ink_due) {
            let wait = due.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                self.write_drawn_ink();
            } else {
                ctx.request_repaint_after(wait);
            }
        }
        let view = self.word.as_ref().and_then(|w| w.session.view());
        let done: Vec<_> = view.iter().flat_map(|v| v.finished()).collect();
        for page in done {
            let size = self.page_size(page.page);
            let drawn = self.word.as_ref().map(|w| w.drawn(page.page));
            let Some(view) = self.views.get_mut(&page.page) else {
                continue;
            };
            let Some(i) = view.orders.iter().position(|o| o.0 == page.number) else {
                continue; // something newer is there already
            };
            let (_, scale, rest) = view.orders.drain(..=i).next_back().expect("found above");
            if page.width == 0 {
                continue; // the engine could not draw it
            }
            view.surface.resize(scale, size);
            view.surface.show_pixels(page.width, &page.pixels);
            view.surface.draw_over(&rest);
            view.surface.draw_over(&drawn.unwrap_or_default());
            view.changed = None;
            view.upload(ctx, view.surface.full_rect());
        }
    }
}
