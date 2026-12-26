//! Empty lines on a page of a PDF: Enter makes room below a line of text, and what stood there
//! moves down, on to extra pages if needed.

use freeink_core::room::{
    make_room, original_place, pages_of_original, rooms, shown_place, Area, PdfPart, Room,
};
use freeink_core::words::WordLine;
use freeink_core::{move_item, Item, Page};
use freeink_render::pdf_rows::TextLine;
use std::ops::Range;
use std::sync::Arc;

use super::{new_id, FreeInkApp};

/// As high as the lines of ruled paper.
pub const ROOM_LINE: f64 = 32.0;

/// Where Enter makes room: behind a line of the original page, or in the room there.
pub struct RoomCaret {
    area: Area,
    lines: Vec<TextLine>,
    line: usize,
    /// How much of the room is above the caret, its own line included. 0 on the line of text.
    above: f64,
    /// The click, while the caret is still there.
    click: Option<(f64, f64)>,
    /// These changes have their step in the history.
    stepped: bool,
}

/// An item with its middle, and the place of that on the original page.
struct Placed {
    page: usize,
    item: Arc<Item>,
    middle: (f64, f64),
    height: f64,
    place: Option<(f64, Option<f64>)>,
}

fn parts(pages: &[Page]) -> Vec<&[PdfPart]> {
    let parts = pages.iter().filter_map(|p| p.pdf.as_ref());
    parts.map(|pdf| pdf.parts.as_slice()).collect()
}

fn holds(area: &Area, x: f64, row: f64) -> bool {
    (area.left..area.right).contains(&x) && (area.top..=area.bottom).contains(&row)
}

fn overlap(a: &Area, b: &Area) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

impl FreeInkApp {
    fn pages_here(&self) -> Range<usize> {
        pages_of_original(&self.current_note().pages, self.current_page_idx)
    }

    /// The lines of the PDF that are on the current page, where they are shown.
    pub fn shown_lines(&mut self) -> Vec<WordLine> {
        let here = self.pages_here();
        let n = self.current_page_idx - here.start;
        let pages = &self.notes[self.current_note_idx].pages[here];
        let Some(pdf) = &pages[0].pdf else {
            return Vec::new();
        };
        let parts = parts(pages);
        let shown = self.resources.pdfs.text(pdf).iter().filter_map(|line| {
            let x = (line.left() + line.right()) / 2.0;
            let row = (line.top + line.bottom) / 2.0;
            let (_, y) = shown_place(&parts, x, row, None).filter(|(page, _)| *page == n)?;
            Some(WordLine {
                top: line.top + y - row,
                bottom: line.bottom + y - row,
                words: line.words.clone(),
            })
        });
        shown.collect()
    }

    /// The areas that have room already, and the one at this place of the original page. `None`
    /// if nothing can move there.
    fn areas_at(&mut self, pages: Range<usize>, x: f64, row: f64) -> Option<(Vec<Area>, usize)> {
        let pages = &self.notes[self.current_note_idx].pages[pages];
        let pdf = pages[0].pdf.as_ref()?;
        let made = rooms(&parts(pages));
        let rows = self.resources.pdfs.rows(pdf)?;
        let mut areas: Vec<Area> = Vec::new();
        for room in made {
            if !areas.iter().any(|a| holds(a, room.x, room.row)) {
                areas.push(rows.area_at(room.x, room.row));
            }
        }
        if let Some(i) = areas.iter().position(|a| holds(a, x, row)) {
            return Some((areas, i));
        }
        let area = rows.area_at(x, row);
        if areas.iter().any(|a| overlap(a, &area)) {
            return None;
        }
        areas.push(area);
        let last = areas.len() - 1;
        Some((areas, last))
    }

    /// The caret for a click on the current page.
    pub fn room_caret(&mut self, x: f64, y: f64) -> Option<RoomCaret> {
        let here = self.pages_here();
        let pages = &self.current_note().pages[here.clone()];
        pages[0].pdf.as_ref()?;
        let n = self.current_page_idx - here.start;
        let (row, inside) = original_place(&parts(pages), n, x, y)?;
        let (mut areas, i) = self.areas_at(here.clone(), x, row)?;
        let mut area = areas.swap_remove(i);
        let pdf = self.notes[self.current_note_idx].pages[here.start]
            .pdf
            .as_ref()?;
        let lines = self.resources.pdfs.rows(pdf)?.text_lines(&area);
        area.breaks.dedup();
        let line = match inside {
            Some(_) => lines.iter().rposition(|l| l.cut <= row),
            None => lines.iter().rposition(|l| l.top <= row),
        }?;
        Some(RoomCaret {
            area,
            lines,
            line,
            above: inside.map_or(0.0, |y| ((y / ROOM_LINE).floor() + 1.0) * ROOM_LINE),
            click: Some((x, y)),
            stepped: false,
        })
    }

    /// Where the open text box is, as long as nothing was typed.
    pub fn show_room_caret(&mut self) {
        let here = self.pages_here();
        let Some(session) = &self.text_edit else {
            return;
        };
        let Some(caret) = &session.room else {
            return;
        };
        let line = caret.lines[caret.line];
        let shown = parts(&self.current_note().pages[here.clone()]);
        let middle = |inside: Option<f64>, row: f64, height: f64| {
            let x = (caret.area.left + caret.area.right) / 2.0;
            let (n, y) = shown_place(&shown, x, row, inside)?;
            Some((n, y + height / 2.0))
        };
        let height = line.bottom - line.top;
        let on_line = middle(None, line.top, height);
        let mut width = 280.0_f64;
        let place = if caret.above > 0.0 {
            // As wide as the text of the page.
            let right = caret.lines.iter().map(|l| l.right).fold(0.0, f64::max);
            width = width.max(right - line.left);
            middle(Some(caret.above - ROOM_LINE), line.cut, ROOM_LINE).map(|at| (at, line.left))
        } else if let Some((x, y)) = caret.click {
            // Beside the line it stands where the user clicked: there may be a blank to fill in.
            let n = self.current_page_idx - here.start;
            let y = on_line.filter(|(m, at)| *m == n && (at - y).abs() <= height / 2.0 + 2.0);
            Some(((n, y.map_or(caret.click.unwrap().1, |y| y.1)), x))
        } else {
            on_line.map(|at| (at, line.right + 3.0))
        };
        let Some(((n, y), x)) = place else {
            return;
        };
        self.current_page_idx = here.start + n;
        if let Some(session) = &mut self.text_edit {
            session.x = x;
            session.y = y - session.size * 0.62; // the middle of its first line
            session.w = width.min(freeink_core::PAGE_W - x);
            session.follow = true;
        }
    }

    /// The line of text that the caret is behind, and how much of the room there is above it.
    fn room_place(&self) -> Option<(usize, f64)> {
        let caret = self.text_edit.as_ref()?.room.as_ref()?;
        Some((caret.line, caret.above))
    }

    /// How high the empty lines behind a line of text are together.
    fn empty_lines(&self, line: usize) -> f64 {
        let caret = self.text_edit.as_ref().and_then(|t| t.room.as_ref());
        let Some((caret, cut)) = caret.and_then(|c| Some((c, c.lines.get(line)?.cut))) else {
            return 0.0;
        };
        let made = rooms(&parts(&self.current_note().pages[self.pages_here()]));
        let mut made = made.iter();
        let room = made.find(|r| r.row == cut && holds(&caret.area, r.x, r.row));
        room.map_or(0.0, |r| (r.height / ROOM_LINE).floor() * ROOM_LINE)
    }

    /// Moves the caret to the line above or below.
    pub fn move_room_caret(&mut self, down: bool) {
        let Some((line, above)) = self.room_place() else {
            return;
        };
        let (below, before) = (
            self.empty_lines(line),
            self.empty_lines(line.wrapping_sub(1)),
        );
        let Some(caret) = self.text_edit.as_mut().and_then(|t| t.room.as_mut()) else {
            return;
        };
        if down && above + ROOM_LINE <= below {
            caret.above += ROOM_LINE;
        } else if down && line + 1 < caret.lines.len() {
            (caret.line, caret.above) = (line + 1, 0.0);
        } else if !down && above > 0.0 {
            caret.above = (above - ROOM_LINE).max(0.0);
        } else if !down && line > 0 {
            (caret.line, caret.above) = (line - 1, before);
        } else {
            return;
        }
        caret.click = None;
        self.show_room_caret();
    }

    /// Enter: one more empty line behind the caret, which goes there.
    pub fn add_room_line(&mut self) {
        if let Some((line, above)) = self.room_place() {
            self.change_room(line, above, ROOM_LINE, above + ROOM_LINE);
        }
    }

    /// Backspace: takes the empty line of the caret away, or the one above a line of text. One
    /// with ink stays. A `held` key stops at the text, or it would go on in the room above.
    pub fn remove_room_line(&mut self, held: bool) {
        let Some((line, above)) = self.room_place() else {
            return;
        };
        if above > 0.0 {
            if !self.change_room(line, above, -ROOM_LINE, above - ROOM_LINE) {
                self.move_room_caret(false);
            }
        } else if line > 0 && !held {
            let above = self.empty_lines(line - 1);
            self.change_room(line - 1, above, -ROOM_LINE, 0.0);
        }
    }

    /// Delete: takes the empty line of the caret away, or the one below a line of text, and what
    /// is below comes to the caret.
    pub fn delete_room_line(&mut self) {
        let Some((line, above)) = self.room_place() else {
            return;
        };
        let more_below = above + ROOM_LINE <= self.empty_lines(line);
        if above > 0.0 {
            let caret = if more_below { above } else { above - ROOM_LINE };
            self.change_room(line, above, -ROOM_LINE, caret);
        } else if more_below {
            self.change_room(line, ROOM_LINE, -ROOM_LINE, 0.0);
        }
    }

    /// What is typed on an empty line pushes the text of the page down when it needs more lines.
    pub fn grow_room(&mut self) {
        let (Some((line, above)), Some(text)) = (self.room_place(), &self.text_edit) else {
            return;
        };
        if above <= 0.0 || text.text.is_empty() {
            return;
        }
        let mut fonts = self.resources.text.borrow_mut();
        // With a letter on the line that was just begun.
        let begun = format!("{}.", text.text);
        let height = fonts.height(&begun, text.w, text.size, text.face());
        drop(fonts);
        // The last line may stick out a little: below the letters it is empty.
        let end = above - ROOM_LINE + height - text.size * 0.4;
        while self.empty_lines(line) < end {
            let last = self.empty_lines(line);
            if !self.change_room(line, last, ROOM_LINE, above) {
                break;
            }
        }
    }

    /// Adds an empty line at this height of the room behind a line of text, or takes the one away
    /// that ends there. Then the caret has `caret_above` of its room above it. Returns whether that was possible.
    fn change_room(&mut self, line: usize, above: f64, more: f64, caret_above: f64) -> bool {
        if more < 0.0 && above <= 0.0 {
            return false;
        }
        let here = self.pages_here();
        let Some(caret) = self.text_edit.as_ref().and_then(|t| t.room.as_ref()) else {
            return false;
        };
        let (cut, stepped) = (caret.lines[line].cut, caret.stepped);
        let x = (caret.area.left + caret.area.right) / 2.0;
        let Some((mut areas, of_caret)) = self.areas_at(here.clone(), x, cut) else {
            return false;
        };
        let pages = &self.current_note().pages[here.clone()];
        let old = parts(pages);
        let mut made = rooms(&old);
        let mut items = self.placed_items(pages);
        self.count_ink_below(&old, &mut made, &mut items);
        let in_room = |i: &Placed| match i.place {
            Some((row, Some(inside))) if row == cut && holds(&areas[of_caret], i.middle.0, row) => {
                Some(inside)
            }
            _ => None,
        };
        if more < 0.0 {
            let line = above + more..above;
            let on_it = |i: &Placed| {
                let half = i.height / 2.0;
                in_room(i).is_some_and(|y| y - half < line.end && y + half > line.start)
            };
            if items.iter().any(on_it) {
                return false;
            }
        }
        let below: Vec<bool> = items
            .iter()
            .map(|i| in_room(i).is_some_and(|y| y >= above))
            .collect();
        match made
            .iter_mut()
            .find(|r| r.row == cut && holds(&areas[of_caret], r.x, r.row))
        {
            Some(room) => room.height += more,
            None => made.push(Room {
                x,
                row: cut,
                height: more,
            }),
        }
        // Ink on the original page is not cut through.
        for area in &mut areas {
            let on_page = items.iter().filter_map(|i| match i.place {
                Some((row, None)) if holds(area, i.middle.0, row) => {
                    Some((row - i.height / 2.0, row + i.height / 2.0))
                }
                _ => None,
            });
            let on_page: Vec<_> = on_page.collect();
            area.keep_whole(&on_page);
        }
        let first = &pages[0];
        let new = make_room(first.height(), &areas, &made);
        let new_pages = new.into_iter().enumerate().map(|(n, parts)| {
            let mut pdf = first.pdf.clone();
            if let Some(pdf) = &mut pdf {
                pdf.parts = parts;
            }
            Page {
                id: pages
                    .get(n)
                    .map_or_else(|| Some(new_id()), |p| p.id.clone()),
                template: first.template,
                items: Vec::new(),
                pdf,
            }
        });
        let mut new_pages: Vec<Page> = new_pages.collect();
        let mut placed = Vec::new();
        {
            let shown = parts(&new_pages);
            for (mut i, below) in items.into_iter().zip(below) {
                let place = i.place.and_then(|(row, inside)| {
                    let inside = inside.map(|y| if below { y + more } else { y });
                    shown_place(&shown, i.middle.0, row, inside)
                });
                let (n, y) = place.unwrap_or((i.page.min(shown.len() - 1), i.middle.1));
                if (y - i.middle.1).abs() > 1e-6 {
                    move_item(Arc::make_mut(&mut i.item), 0.0, y - i.middle.1);
                }
                placed.push((n, i.item));
            }
        }
        for (n, item) in placed {
            new_pages[n].items.push(item);
        }
        if !stepped {
            self.push_history();
        }
        self.current_note_mut()
            .pages
            .splice(here.clone(), new_pages);
        self.current_page_idx = here.start;
        if let Some(caret) = self.text_edit.as_mut().and_then(|t| t.room.as_mut()) {
            caret.above = caret_above.max(0.0);
            caret.click = None;
            caret.stepped = true;
        }
        self.show_room_caret();
        self.mark_changed();
        self.rebuild_all_pages();
        true
    }

    fn placed_items(&self, pages: &[Page]) -> Vec<Placed> {
        let old = parts(pages);
        let mut placed = Vec::new();
        for (page, items) in pages.iter().map(|p| &p.items).enumerate() {
            for item in items {
                let b = self.bounds(item);
                let middle = (b.x + b.w / 2.0, b.y + b.h / 2.0);
                placed.push(Placed {
                    page,
                    item: item.clone(),
                    middle,
                    height: b.h,
                    place: original_place(&old, page, middle.0, middle.1),
                });
            }
        }
        placed
    }

    /// Where a page ends early, there is empty paper behind the text. Ink on it is in a room, too:
    /// it moves with the text in front of it.
    fn count_ink_below(&self, old: &[&[PdfPart]], made: &mut Vec<Room>, items: &mut [Placed]) {
        for (n, parts) in old.iter().enumerate() {
            for (i, rest) in parts.iter().enumerate().skip(1) {
                let before = &parts[i - 1];
                let goes_on =
                    (before.left, before.right, before.to) == (rest.left, rest.right, rest.at);
                if !rest.stretched() || rest.room || !goes_on || before.stretched() && !before.room
                {
                    continue;
                }
                let on_it = items.iter_mut().filter(|i| {
                    let (x, y) = i.middle;
                    i.page == n
                        && (rest.left..rest.right).contains(&x)
                        && (rest.at..rest.to).contains(&y)
                });
                let on_it: Vec<_> = on_it.collect();
                let Some(end) = on_it
                    .iter()
                    .map(|i| i.middle.1 + i.height / 2.0)
                    .reduce(f64::max)
                else {
                    continue;
                };
                let (x, row) = ((rest.left + rest.right) / 2.0, before.bottom);
                let more = end.min(rest.to) - rest.at;
                let room = made.iter_mut().find(|r| (r.x, r.row) == (x, row));
                let height = room.as_ref().map_or(0.0, |r| r.height);
                for i in on_it {
                    i.place = Some((row, Some(height + i.middle.1 - rest.at)));
                }
                match room {
                    Some(room) => room.height += more,
                    None => made.push(Room {
                        x,
                        row,
                        height: more,
                    }),
                }
            }
        }
    }
}

#[cfg(test)]
pub mod tests;
