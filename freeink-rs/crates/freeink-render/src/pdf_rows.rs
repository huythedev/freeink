//! Where the picture of a PDF page can be cut to make room: at rows that equal their neighbours,
//! so that only paper and the vertical lines of tables cross the cut.

use freeink_core::room::{Area, PdfPart};
use freeink_core::PAGE_W;
use tiny_skia::Pixmap;

/// Pixels for one page unit. All rows found are multiples of `1 / SCALE`.
pub(crate) const SCALE: f64 = 2.0;

/// Page units to pixels.
const fn px(units: usize) -> usize {
    units * SCALE as usize
}

/// Neighbouring rows `top..bottom` that look the same.
#[derive(Debug, Clone, Copy)]
struct Run {
    top: usize,
    bottom: usize,
    /// One color, without a line that crosses it.
    plain: bool,
}

impl Run {
    /// Cut close to the text above, so that the space before the next text stays with that one.
    fn cut(&self) -> usize {
        self.top + ((self.bottom - self.top) / 2).clamp(1, px(4))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Piece {
    Whole,
    /// Of a fraction, or under a word: goes with both neighbours.
    Bar,
    /// An accent or a dot: goes with the nearer neighbour.
    Mark,
}

/// A line of text, formula or picture: the rows `top..bottom`, and the run below it.
#[derive(Debug, Clone, Copy)]
struct Line {
    top: usize,
    bottom: usize,
    below: Run,
}

/// A line of text on the original page, and the row to cut at for room behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextLine {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    pub cut: f64,
}

pub struct PdfRows {
    picture: Pixmap,
    w: usize,
    h: usize,
}

type Rgba = [u8; 4];

#[inline]
fn pixel_alike(a: Rgba, b: Rgba) -> bool {
    a == b
        || (a[0].abs_diff(b[0]) <= 3
            && a[1].abs_diff(b[1]) <= 3
            && a[2].abs_diff(b[2]) <= 3
            && a[3].abs_diff(b[3]) <= 3)
}

fn alike(a: &[Rgba], b: &[Rgba]) -> bool {
    a == b
        || a.iter()
            .copied()
            .zip(b.iter().copied())
            .all(|(x, y)| pixel_alike(x, y))
}

impl PdfRows {
    /// `picture` is the original page, `PAGE_W * SCALE` pixels wide.
    pub fn new(picture: Pixmap) -> Self {
        let (w, h) = (picture.width() as usize, picture.height() as usize);
        Self { picture, w, h }
    }

    fn row(&self, y: usize, left: usize, right: usize) -> &[Rgba] {
        let (pixels, _) = self.picture.data().as_chunks::<4>();
        &pixels[y * self.w + left..y * self.w + right]
    }

    /// The rows around `y` where `left..right` never changes.
    fn steady(&self, y: usize, left: usize, right: usize) -> (usize, usize) {
        let row = self.row(y, left, right);
        let same = |y: &usize| alike(self.row(*y, left, right), row);
        let up = (0..y).rev().take_while(same).count();
        let down = (y + 1..self.h).take_while(same).count();
        (y - up, y + 1 + down)
    }

    /// A row may cross the sides of a table or a shaded box, but not a letter such as "l": what
    /// crosses must be long, or end at a horizontal line.
    fn only_lines_cross(&self, y: usize, left: usize, right: usize) -> bool {
        let row = self.row(y, left, right);
        let first = row[0];
        let mut x = 0;
        while x < row.len() {
            let cur = row[x];
            let end = x + row[x..]
                .iter()
                .take_while(|p| pixel_alike(**p, cur))
                .count();
            let paper = pixel_alike(cur, first);
            let long = |x: usize| {
                let x = left + x;
                let (top, bottom) = self.steady(y, x, x + 1);
                let ends = (top.saturating_sub(4)..top).chain(bottom..(bottom + 4).min(self.h));
                // The corner of a table may be drawn on its own, so look beside it, too.
                let line = |y: usize| {
                    let row = self.row(y, x.saturating_sub(px(30)), (x + px(30)).min(self.w));
                    let mut pieces = row.chunk_by(|a, b| pixel_alike(*a, *b));
                    let paper = self.row(y, left, left + 1)[0];
                    pieces.any(|p| p.len() >= px(20) && !pixel_alike(p[0], paper))
                };
                bottom - top >= px(100)
                    || bottom - top >= px(16)
                        && (end - (x - left) >= px(30) || ends.into_iter().any(line))
            };
            if !paper && !(x..end).step_by(px(4)).any(long) {
                return false;
            }
            x = end;
        }
        true
    }

    /// Whether these rows are a thick horizontal line, such as the border of a table: unlike the
    /// paper, and unlike what is above and below. Stretched, it would be a black box.
    fn is_ruler(&self, (top, bottom): (usize, usize), left: usize, right: usize) -> bool {
        if bottom - top >= px(6) || top < 3 || bottom + 3 > self.h {
            return false;
        }
        let [above, row, below] = [top - 3, top, bottom + 2].map(|y| self.row(y, left, right));
        let first = row[0];
        let mut start = 0;
        row.chunk_by(|a, b| pixel_alike(*a, *b)).any(|piece| {
            let dots = (start..start + piece.len()).step_by(px(4));
            start += piece.len();
            if piece.len() < px(20) || pixel_alike(piece[0], first) {
                return false;
            }
            let count = dots.len();
            let other =
                |x: &usize| !pixel_alike(above[*x], row[*x]) && !pixel_alike(below[*x], row[*x]);
            dots.filter(other).count() * 4 >= count * 3 // sides of the table go on
        })
    }

    /// All runs from the top, at least two rows each.
    fn runs(&self, left: usize, right: usize) -> Vec<Run> {
        let mut runs = Vec::new();
        let mut top = 0;
        while top < self.h {
            let row = self.row(top, left, right);
            let same = |y: &usize| alike(self.row(*y, left, right), row);
            let bottom = top + 1 + (top + 1..self.h).take_while(same).count();
            let first = row[0];
            let plain = row.iter().all(|p| pixel_alike(*p, first));
            if bottom - top >= 2
                && (plain || self.only_lines_cross(top, left, right))
                && !self.is_ruler((top, bottom), left, right)
            {
                runs.push(Run { top, bottom, plain });
            }
            top = bottom;
        }
        runs
    }

    /// Lines from the top. What belongs together is one line: a letter and its accent, a
    /// fraction, text and the line under it.
    fn lines(&self, left: usize, right: usize) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let mut top = 0;
        for run in self.runs(left, right) {
            if run.top > top {
                lines.push(Line {
                    top,
                    bottom: run.top,
                    below: run,
                });
            }
            top = run.bottom;
        }
        if top < self.h {
            let end = Run {
                top: self.h - 1,
                bottom: self.h,
                plain: true,
            };
            lines.push(Line {
                top,
                bottom: self.h - 1,
                below: end,
            });
        }
        let mut heights: Vec<usize> = lines.iter().map(|l| l.bottom - l.top).collect();
        heights.retain(|h| (px(6)..px(40)).contains(h));
        heights.sort_unstable();
        let usual = heights.get(heights.len() / 2).map_or(px(14), |h| *h);
        let gap = |n: usize| lines[n + 1].top - lines[n].bottom;
        let kind = |l: &Line| self.piece(l, usual, left, right);
        let kinds: Vec<Piece> = lines.iter().map(kind).collect();
        // Whether line `n` goes with the next one, as far as line `small` of the two is concerned.
        let with = |n: usize, small: usize| {
            let other = if small == n {
                n.checked_sub(1)
            } else {
                Some(n + 1)
            };
            let other = other
                .filter(|o| *o + 1 < lines.len())
                .map_or(usize::MAX, gap);
            match kinds[small] {
                Piece::Whole => false,
                Piece::Bar => true,
                Piece::Mark => gap(n) * 5 <= other.saturating_mul(8),
            }
        };
        let mut whole: Vec<Line> = Vec::new();
        for (n, line) in lines.iter().enumerate() {
            let joined = n > 0
                && lines[n - 1].below.plain
                && gap(n - 1) * 9 < usual * 4
                && (with(n - 1, n - 1) || with(n - 1, n));
            match whole.last_mut() {
                Some(last) if joined => {
                    let top = last.top;
                    *last = Line { top, ..*line };
                }
                _ => whole.push(*line),
            }
        }
        whole
    }

    fn piece(&self, line: &Line, usual: usize, left: usize, right: usize) -> Piece {
        let height = line.bottom - line.top;
        if height * 2 >= usual {
            return Piece::Whole;
        }
        let paper = &self.row(line.below.top, left, left + 1)[0];
        let row = self.row(line.top + height / 2, left, right);
        let dark = row.chunk_by(|a, b| (a == paper) == (b == paper));
        let dark = dark.filter(|p| p[0] != *paper).map(<[_]>::len);
        let (sum, longest) = dark.fold((0, 0), |(sum, max), n| (sum + n, max.max(n)));
        if sum * 2 > right - left {
            Piece::Whole // a line across the page stands for itself
        } else if height <= px(2) && longest >= px(8) {
            Piece::Bar
        } else {
            Piece::Mark
        }
    }

    /// The edge of what stands in the margin beside the text and would block every cut, such as
    /// the turned date on papers from arXiv.
    fn margin(&self, tall: &[Line], outer: usize, inner: usize) -> usize {
        let blocked = tall.iter().filter(|l| l.bottom - l.top > px(60));
        let blocked: Vec<_> = blocked.collect();
        let step = if outer < inner {
            px(1) as isize
        } else {
            -(px(1) as isize)
        };
        for n in (outer.abs_diff(inner) / px(8))..(outer.abs_diff(inner) / px(1)) {
            let x = outer.wrapping_add_signed(step * n as isize);
            let strip = (x.saturating_sub(px(3)), (x + px(3)).min(self.w));
            let (a, b) = (outer.min(x), outer.max(x));
            let free = |l: &&Line| {
                let (top, bottom) = self.steady(l.top, strip.0, strip.1);
                top <= l.top && bottom >= l.bottom
            };
            // Letters must follow each other downwards out there, unlike numbers of questions, and
            // the free strip must pass everything that is blocked.
            let marks = self.lines(a, b);
            let ink: usize = marks.iter().map(|l| l.bottom - l.top).sum();
            let (Some(first), Some(last)) = (marks.first(), marks.last()) else {
                continue;
            };
            let tall = last.bottom - first.top;
            if tall > px(100) && ink * 10 > tall * 6 && blocked.iter().all(free) {
                return x;
            }
        }
        outer
    }

    /// Two columns at `y`: the middle of the space between them and the rows they share.
    fn columns(&self, y: usize, left: usize, right: usize) -> Option<(usize, usize, usize)> {
        let third = (right - left) * 3 / 10;
        let strips = (left + third..right - third).step_by(px(1));
        let strips = strips.map(|x| (x, self.steady(y, x - px(3), x + px(3))));
        let strips: Vec<_> = strips.collect();
        let longest = strips.iter().map(|(_, (a, b))| b - a).max()?;
        // The widest group of neighbours that are about as long.
        let long = |s: &&(usize, (usize, usize))| s.1 .1 - s.1 .0 + px(8) >= longest;
        let good: Vec<_> = strips.iter().filter(long).collect();
        let group = good
            .chunk_by(|a, b| b.0 - a.0 == px(1))
            .max_by_key(|g| g.len())?;
        if group.len() < 5 {
            return None; // as narrow as between the dots of a table of contents
        }
        let (x, (top, bottom)) = *group[group.len() / 2];
        // Text on both sides at the same height, enough of it, and lines that fill their column.
        let paper = self.row(y, x - px(3), x - px(3) + 1)[0];
        let ink = |y: usize, a, b| self.row(y, a, b).iter().any(|p| !pixel_alike(*p, paper));
        let both = (top..bottom).filter(|&y| ink(y, left, x - px(3)) && ink(y, x + px(3), right));
        let full = |a: usize, b: usize| {
            let lines = self.lines(a, b);
            let lines = lines.iter().filter(|l| l.top >= top && l.bottom <= bottom);
            let wide = |l: &&Line| {
                let used = |x: &usize| (l.top..l.bottom).step_by(2).any(|y| ink(y, *x, *x + 1));
                let first = (a..b).find(used).unwrap_or(b);
                let last = (a..b).rev().find(used).unwrap_or(a);
                last.saturating_sub(first) * 10 > (b - a) * 6
            };
            lines.filter(wide).count() >= 4
        };
        let two = both.count() >= px(100) && full(left, x - px(3)) && full(x + px(3), right);
        two.then_some((x, top, bottom))
    }

    /// The part of the page that moves when room is made at this place of the original page:
    /// between header and footer, and only its own column if there are two.
    pub fn area_at(&self, x: f64, y: f64) -> Area {
        let y = ((y * SCALE) as usize).min(self.h - 1);
        let click = (x * SCALE) as usize;
        let (mut left, mut right) = (0, self.w);
        let mut lines = self.lines(left, right);
        if lines.iter().any(|l| l.bottom - l.top > px(60)) {
            left = self.margin(&lines, 0, px(110));
            right = self.margin(&lines, self.w, self.w - px(110));
            if (left, right) != (0, self.w) {
                lines = self.lines(left, right);
            }
        }
        let (head, mut foot) = self.frame(&lines);
        // What reaches the end of the page has no empty row below it.
        if foot == lines.len() && lines.last().is_some_and(|l| l.below.top + 1 == self.h) {
            foot -= 1;
        }
        let body = &lines[head..foot.max(head)];
        let first = body.first().map_or(0, |l| l.top);
        let last = body.last().map_or(first, |l| l.below.cut());
        // Extra pages begin and end where this one does.
        let start = first.saturating_sub(px(2));
        let end = match lines.get(foot) {
            Some(footer) => footer.top.saturating_sub(px(10)),
            None => self.h - start.clamp(px(36), px(96)).min(self.h / 4),
        };
        let run = body
            .last()
            .map_or((0, self.h), |l| (last, l.below.bottom - 1));
        let end = end.clamp(run.0, run.1.max(run.0));

        let units = |px: usize| px as f64 / SCALE;
        let breaks = |lines: &[Line]| lines.iter().map(|l| units(l.below.cut())).collect();
        let mut area = Area {
            left: units(left),
            right: units(right),
            top: 0.0,
            bottom: units(end),
            start: units(start),
            end: units(end),
            last: units(last),
            breaks: breaks(&lines[..foot.max(head)]),
        };
        if let Some((middle, from, to)) = self.columns(y, left, right) {
            // Above and below, a row must be free over both columns.
            let cuts = lines[..foot.max(head)].iter().map(|l| l.below.cut());
            let cuts = cuts.chain([0]);
            let cuts = cuts.filter(|c| (from..=to).contains(c));
            let from = cuts.clone().filter(|c| *c <= y).min();
            let to = cuts.filter(|c| *c > y).max();
            if let (Some(from), Some(to)) = (from, to) {
                let to = if to == last { end } else { to };
                let side = if click < middle {
                    (left, middle)
                } else {
                    (middle, right)
                };
                let mut lines = self.lines(side.0, side.1);
                lines.retain(|l| l.top >= from && l.bottom <= to);
                area.left = units(side.0);
                area.right = units(side.1);
                (area.top, area.bottom) = (units(from), units(to));
                area.last = lines
                    .last()
                    .map_or(area.top, |l| units(l.below.cut().min(to)));
                area.breaks = breaks(&lines);
                area.breaks.retain(|b| *b < area.bottom);
            }
        }
        area
    }

    /// How many lines at the top are a header, and where the footer begins in `lines`: they stand
    /// close to the edge of the page, behind the widest gap there.
    fn frame(&self, lines: &[Line]) -> (usize, usize) {
        let gap = |n: usize| lines[n].top - lines[n - 1].bottom;
        let mut gaps: Vec<usize> = (1..lines.len()).map(gap).collect();
        gaps.sort_unstable();
        let usual = gaps.get(gaps.len() / 2).map_or(0, |g| *g);
        let edge = |n: usize, space: usize| {
            let wide = gap(n) >= px(20) && gap(n) * 2 >= usual * 3;
            wide || gap(n) >= px(12) && space < self.h / 25
        };
        let zone = self.h * 13 / 100;
        let head = (1..lines.len()).take_while(|n| lines[n - 1].bottom < zone);
        let head = head.max_by_key(|n| gap(*n));
        let head = head.filter(|n| edge(*n, lines[n - 1].bottom));
        let foot = (1..lines.len())
            .rev()
            .take_while(|n| lines[*n].top > self.h - zone);
        let foot = foot.max_by_key(|n| gap(*n));
        let foot = foot.filter(|n| edge(*n, self.h - lines[*n].top));
        (head.unwrap_or(0), foot.unwrap_or(lines.len()))
    }

    /// Whether a stretched row is only white paper.
    pub fn is_white(&self, part: &PdfPart) -> bool {
        let [left, right, y] = [part.left, part.right, part.top].map(|v| (v * SCALE) as usize);
        let row = self.row(y.min(self.h - 1), left, right.min(self.w));
        row.iter().all(|p| *p == [255; 4])
    }

    /// The lines of text in an area, from the top.
    pub fn text_lines(&self, area: &Area) -> Vec<TextLine> {
        let [left, right] = [area.left, area.right].map(|v| (v * SCALE) as usize);
        let units = |px: usize| px as f64 / SCALE;
        let line = |l: Line| {
            // What crosses the cut below is no text.
            let below = self.row(l.below.top, left, right);
            let ends = (l.top..l.bottom).filter_map(|y| {
                let mut row = self.row(y, left, right).iter().zip(below);
                let dark = |(a, b): (&Rgba, &Rgba)| !pixel_alike(*a, *b);
                Some((row.clone().position(dark)?, row.rposition(dark)?))
            });
            let (from, to) = ends.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
            Some(TextLine {
                left: units(left + from),
                right: units(left + to + 1),
                top: units(l.top),
                bottom: units(l.bottom),
                cut: units(l.below.cut()),
            })
        };
        let lines = self.lines(left, right).into_iter().filter_map(line);
        lines
            .filter(|l| l.top >= area.top && l.cut <= area.last)
            .collect()
    }
}

/// The page with its parts, from the picture of the original page at the same size.
pub(crate) fn arrange(original: &Pixmap, parts: &[PdfPart], page: &mut Pixmap) {
    let (w, h) = (original.width() as usize, original.height() as usize);
    let scale = w as f64 / PAGE_W;
    let place = |v: f64, max| ((v * scale).round() as usize).min(max);
    for part in parts {
        let (left, right) = (place(part.left, w) * 4, place(part.right, w) * 4);
        let (at, to) = (place(part.at, h), place(part.to, h));
        let top = place(part.top, h - 1);
        for y in at..to {
            let shown = if part.stretched() { top } else { top + y - at };
            let row = shown.min(h - 1) * w * 4;
            page.data_mut()[y * w * 4 + left..y * w * 4 + right]
                .copy_from_slice(&original.data()[row + left..row + right]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::{Color, Paint, Rect, Transform};

    /// Black boxes on white paper: left, top, width and height in page units.
    fn page(boxes: &[[f32; 4]]) -> PdfRows {
        let mut picture = Pixmap::new((PAGE_W * SCALE) as u32, 2000).unwrap();
        picture.fill(Color::WHITE);
        let to_dots = Transform::from_scale(SCALE as f32, SCALE as f32);
        for [x, y, w, h] in boxes {
            let place = Rect::from_xywh(*x, *y, *w, *h).unwrap();
            picture.fill_rect(place, &Paint::default(), to_dots, None);
        }
        PdfRows::new(picture)
    }

    #[test]
    fn the_thick_border_of_a_table_is_no_place_to_cut() {
        // Words, and a table with one word and two thick lines across.
        let word = |y: f32| (0..8).map(move |n| [100.0 + 20.0 * n as f32, y, 9.0, 12.0]);
        let border = [[90.0, 200.0, 600.0, 2.0], [90.0, 260.0, 600.0, 2.0]];
        let sides = [90.0, 390.0, 688.0].map(|x| [x, 200.0, 2.0, 62.0]);
        let mut boxes: Vec<_> = [100.0, 224.0, 300.0, 400.0]
            .into_iter()
            .flat_map(word)
            .collect();
        boxes.extend(border.iter().chain(&sides));
        let rows = page(&boxes);
        for y in [100.0, 201.0, 230.0, 261.0, 280.0, 310.0] {
            let area = rows.area_at(200.0, y);
            let lines = rows.text_lines(&area);
            assert!(!lines.is_empty());
            let cuts = area.breaks.iter().chain(lines.iter().map(|l| &l.cut));
            for cut in cuts {
                let on_it = |[_, top, _, high]: &[f32; 4]| {
                    (f64::from(*top)..=f64::from(top + high)).contains(cut)
                };
                assert!(!border.iter().any(on_it), "{cut} is in a line");
            }
        }
    }
}
