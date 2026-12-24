//! Empty room inside a page of an imported PDF. The page keeps its original and shows it in parts:
//! what stood below a cut moves down, and what no longer fits goes to an extra page right behind.

use crate::model::{Page, PAGE_W};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// The rows `top..bottom` of the original page, shown at `at..to`, all in page units from the top.
/// With `top == bottom` that single row is stretched over `at..to`, so that the lines of a table
/// and colored paper go on there.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PdfPart {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    pub at: f64,
    pub to: f64,
    /// Made by the user. Other stretched rows only fill what is left of a page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub room: bool,
}

impl PdfPart {
    pub fn stretched(&self) -> bool {
        self.top == self.bottom
    }

    fn holds(&self, x: f64, y: f64) -> bool {
        (self.left..self.right).contains(&x) && (self.at..self.to).contains(&y)
    }
}

/// Where text flows on a page: between header and footer, or one column of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    /// A row that can be stretched to fill what stays empty.
    pub bottom: f64,
    /// The same on an extra page, where nothing stands above or below a column.
    pub start: f64,
    pub end: f64,
    /// Below this row the area is empty.
    pub last: f64,
    /// Rows where the page may be cut, from the top.
    pub breaks: Vec<f64>,
}

impl Area {
    /// Ink written on the original belongs to it: do not cut through it or leave it behind.
    pub fn keep_whole(&mut self, ink: &[(f64, f64)]) {
        self.breaks
            .retain(|row| !ink.iter().any(|(top, bottom)| top < row && row < bottom));
        let lowest = ink.iter().map(|i| i.1).fold(self.last, f64::max);
        self.last = lowest.min(self.bottom);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    /// Inside of the area it is in.
    pub x: f64,
    pub row: f64,
    pub height: f64,
}

/// What `area` shows on its page and on as many extra pages as needed.
fn flow(area: &Area, rooms: &[Room]) -> Vec<Vec<PdfPart>> {
    let part = |top, bottom, at, to, room| PdfPart {
        left: area.left,
        right: area.right,
        top,
        bottom,
        at,
        to,
        room,
    };
    let mut pages = vec![vec![]];
    let (mut from, mut y, mut end) = (area.top, area.top, area.bottom);
    let mut stops: Vec<(f64, f64)> = rooms.iter().map(|r| (r.row, r.height)).collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops.push((stops.last().map_or(0.0, |s| s.0).max(area.last), 0.0));
    for (row, mut height) in stops {
        while from < row || height > 0.0 {
            let free = end - y;
            let page = pages.last_mut().expect("starts with one");
            if from < row {
                let fits = |b: &&f64| **b > from && **b <= from + free;
                let to = if row - from <= free {
                    Some(row)
                } else {
                    area.breaks.iter().rev().find(fits).copied()
                };
                // Something taller than a whole page cannot come from one, but must not hang.
                let to = to.or((y == area.start && pages.len() > 1).then_some(row));
                if let Some(to) = to {
                    let page = pages.last_mut().expect("starts with one");
                    page.push(part(from, to, y, y + to - from, false));
                    y += to - from;
                    from = to;
                    continue;
                }
            } else if free > 0.0 {
                let used = height.min(free);
                page.push(part(row, row, y, y + used, true));
                y += used;
                height -= used;
                continue;
            }
            let page = pages.last_mut().expect("starts with one");
            if y < end {
                page.push(part(end, end, y, end, false));
            }
            pages.push(vec![]);
            (y, end) = (area.start, area.end);
        }
    }
    if y < end {
        let page = pages.last_mut().expect("starts with one");
        page.push(part(end, end, y, end, false));
    }
    pages
}

/// The parts of a page and of the extra pages behind it. Areas do not overlap; those beside each
/// other have the same rows. Without any room the page is whole again: one page, no parts.
pub fn make_room(height: f64, areas: &[Area], rooms: &[Room]) -> Vec<Vec<PdfPart>> {
    let mut used: Vec<(&Area, Vec<Room>)> = Vec::new();
    for room in rooms.iter().filter(|r| r.height > 0.0) {
        let holds = |a: &&Area| {
            (a.left..a.right).contains(&room.x) && (a.top..=a.bottom).contains(&room.row)
        };
        let Some(area) = areas.iter().find(holds) else {
            continue;
        };
        match used.iter_mut().find(|(a, _)| std::ptr::eq(*a, area)) {
            Some((_, rooms)) => rooms.push(*room),
            None => used.push((area, vec![*room])),
        }
    }
    if used.is_empty() {
        return vec![vec![]];
    }
    used.sort_by(|(a, _), (b, _)| a.top.total_cmp(&b.top).then(a.left.total_cmp(&b.left)));
    let flows: Vec<_> = used.iter().map(|(a, rooms)| flow(a, rooms)).collect();
    // Each area with its flow, and how many extra pages those above it have. Areas beside each
    // other share theirs.
    let (mut before, mut most, mut row) = (0, 0, f64::NEG_INFINITY);
    let mut shown = Vec::new();
    for ((area, _), flow) in used.iter().zip(&flows) {
        if area.top > row {
            (before, most, row) = (before + most, 0, area.top);
        }
        most = most.max(flow.len() - 1);
        shown.push((*area, flow, before));
    }
    let count = 1 + before + most;
    let part = |left, right, (top, bottom), (at, to)| PdfPart {
        left,
        right,
        top,
        bottom,
        at,
        to,
        room: false,
    };
    let mut pages = Vec::with_capacity(count);
    for n in 0..count {
        let mut parts = Vec::new();
        // The page around the areas: itself on the first page, a stretched row on the others.
        let around = |parts: &mut Vec<PdfPart>, left, right, at, to, row: f64| {
            if left < right && at < to {
                let rows = if n == 0 { (at, to) } else { (row, row) };
                parts.push(part(left, right, rows, (at, to)));
            }
        };
        let (mut x, mut above) = (0.0, None::<&Area>);
        let mut y = 0.0;
        for (area, flow, before) in &shown {
            let own = if n == 0 {
                flow.first()
            } else {
                // The page itself is the first of the flow.
                n.checked_sub(*before)
                    .filter(|n| *n > 0)
                    .and_then(|n| flow.get(n))
            };
            let Some(own) = own else {
                continue;
            };
            let rows = |a: &Area| {
                if n == 0 {
                    (a.top, a.bottom)
                } else {
                    (a.start, a.end)
                }
            };
            if above.is_none_or(|a| rows(a) != rows(area)) {
                if let Some(a) = above {
                    around(&mut parts, x, PAGE_W, rows(a).0, rows(a).1, a.end);
                }
                around(&mut parts, 0.0, PAGE_W, y, rows(area).0, area.end);
                (x, y) = (0.0, rows(area).1);
                above = Some(area);
            }
            around(
                &mut parts,
                x,
                area.left,
                rows(area).0,
                rows(area).1,
                area.end,
            );
            parts.extend(own);
            x = area.right;
        }
        if let Some(a) = above {
            let (top, bottom) = if n == 0 {
                (a.top, a.bottom)
            } else {
                (a.start, a.end)
            };
            around(&mut parts, x, PAGE_W, top, bottom, a.end);
            around(&mut parts, 0.0, PAGE_W, bottom, height, a.end);
        }
        pages.push(parts);
    }
    pages
}

/// The pages around `idx` that show the same page of a PDF: the first one, and the extra pages
/// behind it that room has made. A copy of one of them stands for itself.
pub fn pages_of_original(pages: &[Page], idx: usize) -> Range<usize> {
    let goes_on = |n: usize| {
        let (Some(before), Some(pdf)) = (&pages[n - 1].pdf, &pages[n].pdf) else {
            return false;
        };
        // The first page begins with the first row of the original.
        let extra = pdf
            .parts
            .first()
            .is_some_and(|p| p.stretched() || p.top > 0.0);
        let copy = before.parts == pdf.parts && pdf.parts.iter().any(|p| !p.stretched());
        extra && !copy && (&before.file, before.page) == (&pdf.file, pdf.page)
    };
    let start = (1..=idx).rev().find(|n| !goes_on(*n)).unwrap_or(0);
    let end = (idx + 1..pages.len()).find(|n| !goes_on(*n));
    start..end.unwrap_or(pages.len())
}

/// The rooms that `make_room` was given, from the parts of the page and its extra pages.
pub fn rooms(pages: &[&[PdfPart]]) -> Vec<Room> {
    let mut rooms: Vec<Room> = Vec::new();
    for part in pages.iter().copied().flatten().filter(|p| p.room) {
        let (x, height) = ((part.left + part.right) / 2.0, part.to - part.at);
        match rooms.iter_mut().find(|r| (r.x, r.row) == (x, part.top)) {
            Some(room) => room.height += height,
            None => rooms.push(Room {
                x,
                row: part.top,
                height,
            }),
        }
    }
    rooms
}

/// A place on the original page: its row, and how far into the room at that row if it is in one.
pub fn original_place(
    pages: &[&[PdfPart]],
    page: usize,
    x: f64,
    y: f64,
) -> Option<(f64, Option<f64>)> {
    let parts = pages.get(page)?;
    if parts.is_empty() {
        return Some((y, None));
    }
    let part = parts.iter().find(|p| p.holds(x, y))?;
    if !part.stretched() {
        return Some((part.top + y - part.at, None));
    }
    let before = pages[..page].iter().copied().flatten();
    let before = before.filter(|p| p.room && (p.left, p.top) == (part.left, part.top));
    let before: f64 = before.map(|p| p.to - p.at).sum();
    part.room.then_some((part.top, Some(before + y - part.at)))
}

/// Where `original_place` is shown: for moving ink when the rooms change.
pub fn shown_place(
    pages: &[&[PdfPart]],
    x: f64,
    row: f64,
    inside: Option<f64>,
) -> Option<(usize, f64)> {
    let mut left = inside.unwrap_or(0.0);
    let mut end = None;
    for (n, parts) in pages.iter().enumerate() {
        if parts.is_empty() {
            return Some((n, row));
        }
        for part in parts.iter().filter(|p| (p.left..p.right).contains(&x)) {
            if inside.is_some() && part.room && part.top == row {
                if left < part.to - part.at {
                    return Some((n, part.at + left));
                }
                left -= part.to - part.at;
                end = Some((n, part.to));
            } else if inside.is_none() && part.top <= row && row < part.bottom {
                return Some((n, part.at + row - part.top));
            }
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PageTemplate, PdfPage};

    fn area(left: f64, right: f64) -> Area {
        Area {
            left,
            right,
            top: 100.0,
            bottom: 900.0,
            start: 60.0,
            end: 950.0,
            last: 880.0,
            breaks: (1..44).map(|n| 20.0 * f64::from(n)).collect(),
        }
    }

    fn views(pages: &[Vec<PdfPart>]) -> Vec<&[PdfPart]> {
        pages.iter().map(Vec::as_slice).collect()
    }

    #[test]
    fn parts_cover_every_page_once_and_give_the_rooms_back() {
        let full = [area(0.0, PAGE_W)];
        let columns = [area(0.0, 400.0), area(400.0, PAGE_W)];
        let room = |x, row, height| Room { x, row, height };
        // Two blocks of columns, one below the other.
        let blocks = [
            Area {
                bottom: 480.0,
                last: 480.0,
                ..area(0.0, 400.0)
            },
            Area {
                bottom: 480.0,
                last: 480.0,
                ..area(400.0, PAGE_W)
            },
            Area {
                top: 500.0,
                ..area(0.0, 400.0)
            },
        ];
        let cases: [(&[Area], Vec<Room>, usize); 8] = [
            (
                &blocks,
                vec![room(200.0, 300.0, 100.0), room(200.0, 600.0, 100.0)],
                3,
            ),
            (
                &blocks,
                vec![
                    room(200.0, 300.0, 100.0),
                    room(608.0, 300.0, 1000.0),
                    room(200.0, 600.0, 900.0),
                ],
                4,
            ),
            (&full, vec![room(408.0, 300.0, 50.0)], 2),
            (&full, vec![room(408.0, 300.0, 15.0)], 1),
            (
                &full,
                vec![room(408.0, 120.0, 90.0), room(408.0, 300.0, 1700.0)],
                3,
            ),
            (&full, vec![room(408.0, 880.0, 100.0)], 2),
            (&columns, vec![room(200.0, 300.0, 900.0)], 2),
            (
                &columns,
                vec![room(200.0, 300.0, 100.0), room(608.0, 500.0, 1000.0)],
                3,
            ),
        ];
        for (areas, given, count) in cases {
            let pages = make_room(1056.0, areas, &given);
            assert_eq!(pages.len(), count, "{given:?}");
            for parts in &pages {
                let size = |p: &PdfPart| (p.right - p.left) * (p.to - p.at);
                let sum: f64 = parts.iter().map(size).sum();
                assert!((sum - PAGE_W * 1056.0).abs() < 1e-6, "{parts:#?}");
            }
            // Every row of the original is there once.
            let views = views(&pages);
            let same = |r: &Room| given.contains(r);
            assert!(rooms(&views).iter().all(same) && rooms(&views).len() == given.len());
            for y in 0..1056 {
                let y = f64::from(y);
                let row = |x: f64| {
                    let parts = pages.iter().flatten().filter(|p| !p.stretched());
                    let here = parts.filter(|p| (p.left..p.right).contains(&x));
                    here.filter(|p| (p.top..p.bottom).contains(&y)).count()
                };
                let empty = (880.0..900.0).contains(&y);
                assert!(empty || (row(200.0), row(608.0)) == (1, 1), "{y} {given:?}");
                if let Some((row, inside)) = original_place(&views, 0, 200.0, y) {
                    assert_eq!(shown_place(&views, 200.0, row, inside), Some((0, y)));
                }
            }
        }
        assert_eq!(make_room(1056.0, &full, &[]), vec![vec![]]);
    }

    #[test]
    fn a_copied_page_stands_for_itself() {
        let room = Room {
            x: 408.0,
            row: 300.0,
            height: 900.0,
        };
        let parts = make_room(1056.0, &[area(0.0, PAGE_W)], &[room]);
        let page = |parts: &Vec<PdfPart>| {
            let mut page = Page::new(PageTemplate::Blank);
            page.pdf = Some(PdfPage {
                file: "a".into(),
                page: 0,
                height: 1056.0,
                parts: parts.clone(),
                data: None,
            });
            page
        };
        let [first, extra] = [&parts[0], &parts[1]].map(page);
        let pages = [&first, &extra, &extra, &first, &extra].map(Clone::clone);
        let found: Vec<_> = (0..5).map(|n| pages_of_original(&pages, n)).collect();
        assert_eq!(found, [0..2, 0..2, 2..3, 3..5, 3..5]);
    }
}
