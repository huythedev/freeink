//! Empty lines on a page of a PDF: Enter makes room below a line of text, and what stood there
//! moves down, on to extra pages if needed.

use freeink_core::room::{
    make_room, original_place, pages_of_original, rooms, shown_place, Area, PdfPart, Room,
};
use freeink_core::{move_item, Item, Page};
use freeink_render::pdf_rows::TextLine;
use std::ops::Range;
use std::sync::Arc;

use super::FreeInkApp;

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
        let place = if caret.above > 0.0 {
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
            session.w = 280.0_f64.min(freeink_core::PAGE_W - x);
            session.follow = true;
        }
    }

    /// Moves the caret to the line above or below.
    pub fn move_room_caret(&mut self, down: bool) {
        let here = self.pages_here();
        let made = rooms(&parts(&self.current_note().pages[here]));
        let Some(caret) = self.text_edit.as_mut().and_then(|t| t.room.as_mut()) else {
            return;
        };
        let height = |line: usize| {
            let (area, cut) = (&caret.area, caret.lines[line].cut);
            let room = made
                .iter()
                .find(|r| r.row == cut && holds(area, r.x, r.row));
            room.map_or(0.0, |r| r.height)
        };
        let whole = |height: f64| (height / ROOM_LINE).floor() * ROOM_LINE;
        if down && caret.above + ROOM_LINE <= height(caret.line) {
            caret.above += ROOM_LINE;
        } else if down && caret.line + 1 < caret.lines.len() {
            (caret.line, caret.above) = (caret.line + 1, 0.0);
        } else if !down && caret.above > 0.0 {
            caret.above = (caret.above - ROOM_LINE).max(0.0);
        } else if !down && caret.line > 0 {
            (caret.line, caret.above) = (caret.line - 1, whole(height(caret.line - 1)));
        } else {
            return;
        }
        caret.click = None;
        self.show_room_caret();
    }

    /// Enter: one more empty line behind the caret, which goes there.
    pub fn add_room_line(&mut self) {
        self.change_room(ROOM_LINE);
    }

    /// Backspace: takes the empty line of the caret away. One with ink stays.
    pub fn remove_room_line(&mut self) {
        self.change_room(-ROOM_LINE);
    }

    fn change_room(&mut self, more: f64) {
        let here = self.pages_here();
        let Some(caret) = self.text_edit.as_ref().and_then(|t| t.room.as_ref()) else {
            return;
        };
        let (cut, above, stepped) = (caret.lines[caret.line].cut, caret.above, caret.stepped);
        if more < 0.0 && above <= 0.0 {
            return;
        }
        let x = (caret.area.left + caret.area.right) / 2.0;
        let Some((mut areas, of_caret)) = self.areas_at(here.clone(), x, cut) else {
            return;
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
                return self.move_room_caret(false);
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
                id: pages.get(n).and_then(|p| p.id.clone()),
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
            caret.above = (above + more).max(0.0);
            caret.click = None;
            caret.stepped = true;
        }
        self.show_room_caret();
        self.mark_changed();
        self.rebuild_all_pages();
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
