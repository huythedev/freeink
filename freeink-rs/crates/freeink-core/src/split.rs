//! The pixel eraser only covers ink. Where a mark goes right across a line, the line is cut
//! here into separate items, so that tools can take one part and leave the other.

use crate::hit::shape_line;
use crate::image_tools::BoxRect;
use crate::model::{ErasureMask, Item};
use crate::runtime::stroke_bounds;
use freeink_ink::{
    middle_line, outline, InkTool, RawSample, SmoothingLevel, SplinePoint, StrokeStyle,
};

/// A part goes on this far under the mark that cut it, so that its end looks as before.
const HIDDEN: f64 = 8.0;
/// A damaged library may hold any number, and cutting such a line would take forever. A line that is
/// longer than a thousand pages, or wider than one, stays whole: the marks still cover it.
const LONGEST: f64 = 1e6;
const WIDEST: f64 = 1e3;
/// Far from an end of the pen: never thin.
const SHAPE_ENDS: [f64; 2] = [1e4; 2];

/// One eraser mark, as it is drawn.
struct Mark<'a> {
    mask: &'a ErasureMask,
    lines: Vec<(SplinePoint, SplinePoint)>,
    aspect: f64,
    bbox: (f64, f64, f64, f64),
}

impl<'a> Mark<'a> {
    fn new(mask: &'a ErasureMask) -> Self {
        let (points, style) = mask.stroke();
        let line = outline(&points, &style).points;
        // A dot is a line, too.
        let dot = line.first().map(|p| (*p, *p));
        let mut mark = Self {
            mask,
            lines: line.windows(2).map(|l| (l[0], l[1])).chain(dot).collect(),
            aspect: mask.aspect.unwrap_or(1.0),
            bbox: (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ),
        };
        mark.update_bbox();
        mark
    }

    fn update_bbox(&mut self) {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        for &(a, b) in &self.lines {
            let r = a.r.max(b.r);
            min_x = min_x.min(a.x.min(b.x) - r);
            min_y = min_y.min(a.y.min(b.y) - r);
            max_x = max_x.max(a.x.max(b.x) + r);
            max_y = max_y.max(a.y.max(b.y) + r);
        }
        self.bbox = (min_x, min_y, max_x, max_y);
    }

    /// The lines of the mark around `ink`.
    fn near(&self, ink: BoxRect) -> impl Iterator<Item = (SplinePoint, SplinePoint)> + '_ {
        self.lines.iter().copied().filter(move |(a, b)| {
            let r = a.r.max(b.r);
            a.x.min(b.x) - r < ink.x + ink.w
                && a.x.max(b.x) + r > ink.x
                && (a.y.min(b.y) - r) * self.aspect < ink.y + ink.h
                && (a.y.max(b.y) + r) * self.aspect > ink.y
        })
    }

    fn covers(&self, x: f64, y: f64) -> bool {
        let y = y / self.aspect;
        if x < self.bbox.0 || x > self.bbox.2 || y < self.bbox.1 || y > self.bbox.3 {
            return false;
        }
        self.lines.iter().any(|(a, b)| {
            let r = a.r.max(b.r);
            if x < a.x.min(b.x) - r
                || x > a.x.max(b.x) + r
                || y < a.y.min(b.y) - r
                || y > a.y.max(b.y) + r
            {
                return false;
            }
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len_sq = (dx * dx + dy * dy).max(1e-12);
            let t = (((x - a.x) * dx + (y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
            let (dx, dy, r) = (x - a.x - t * dx, y - a.y - t * dy, a.r + (b.r - a.r) * t);
            dx * dx + dy * dy < r * r
        })
    }
}

/// A place on the middle line of the ink.
struct Step {
    /// Distance from the start.
    s: f64,
    sample: RawSample,
    /// The line itself has a point here, so it may turn.
    point: bool,
    gone: bool,
}

/// The middle line in steps of half a pixel or less, with what the marks took away.
fn steps(points: &[RawSample], style: &StrokeStyle, marks: &[Mark]) -> Vec<Step> {
    // Is the ink gone from one side to the other?
    // shortcut: straight across only, a slanted cut narrower than the ink does not count.
    let gone = |x: f64, y: f64, r: f64, nx: f64, ny: f64| {
        let r = r + 0.25; // the soft edge
        let sides = r.ceil();
        let covered = |k: f64| {
            let d = r * k / sides;
            marks.iter().any(|m| m.covers(x + nx * d, y + ny * d))
        };
        covered(0.0) && (1..=sides as i32).all(|k| covered(k.into()) && covered((-k).into()))
    };
    let line = middle_line(points, style);
    let length = |l: &[(RawSample, f64)]| (l[1].0.x - l[0].0.x).hypot(l[1].0.y - l[0].0.y);
    let possible =
        line.windows(2).map(length).sum::<f64>() < LONGEST && line.iter().all(|(_, r)| *r < WIDEST);
    let Some((first, r)) = line.first().filter(|_| possible) else {
        return Vec::new();
    };
    let side = |a: &RawSample, b: &RawSample| {
        let len = (b.x - a.x).hypot(b.y - a.y).max(1e-9);
        ((a.y - b.y) / len, (b.x - a.x) / len)
    };
    let first_gone = match line.get(1) {
        Some((next, _)) => {
            let (nx, ny) = side(first, next);
            gone(first.x, first.y, *r, nx, ny)
        }
        None => gone(first.x, first.y, *r, 1.0, 0.0) && gone(first.x, first.y, *r, 0.0, 1.0),
    };
    let mut out = Vec::with_capacity(line.len() * 4);
    out.push(Step {
        s: 0.0,
        sample: *first,
        point: true,
        gone: first_gone,
    });
    for pair in line.windows(2) {
        let ((a, ra), (b, rb)) = (&pair[0], &pair[1]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = dx.hypot(dy);
        let start = out.last().map_or(0.0, |p| p.s);
        let n = (len * 2.0).ceil().max(1.0) as usize;
        let (nx, ny) = side(a, b);
        for k in 1..=n {
            let u = k as f64 / n as f64;
            let (x, y) = (a.x + dx * u, a.y + dy * u);
            out.push(Step {
                s: start + len * u,
                sample: a.between(b, u, x, y),
                point: k == n,
                gone: gone(x, y, ra + (rb - ra) * u, nx, ny),
            });
        }
    }
    out
}

/// The outline of a shape as pen samples. Its ends are doubled back: there a line stays round.
fn shape_points(item: &Item) -> Option<Vec<RawSample>> {
    let mut line = shape_line(item)?;
    let n = line.len();
    if line[0] != line[n - 1] {
        let inside = |(ax, ay): (f64, f64), (bx, by): (f64, f64)| {
            let len = (bx - ax).hypot(by - ay).max(1e-9);
            let d = len.min(2.0) / len;
            (ax + (bx - ax) * d, ay + (by - ay) * d)
        };
        let (start, end) = (inside(line[0], line[1]), inside(line[n - 1], line[n - 2]));
        line.insert(0, start);
        line.push(end);
    }
    let points = line.into_iter().map(|(x, y)| RawSample::new(x, y, 0.5));
    Some(points.collect())
}

/// A shape as ink, for files that know only that.
pub fn shape_stroke(item: &Item) -> Option<Item> {
    let Item::Shape { width, color, .. } = item else {
        return None;
    };
    Some(Item::Stroke {
        id: item.id().map(Into::into),
        ink_version: 2,
        tool: InkTool::Pen,
        color: color.clone(),
        width: *width,
        smoothing: Some(SmoothingLevel::Off),
        points: shape_points(item)?,
        cut: SHAPE_ENDS,
        erasures: Vec::new(),
    })
}

/// The parts that eraser marks left of a line, or `None` when it is still in one piece.
/// Ink that is all gone has no parts.
pub fn split_ink(item: &Item, next_id: impl FnMut() -> String) -> Option<Vec<Item>> {
    split(item, HIDDEN, next_id)
}

/// The same for files that cannot keep eraser marks: the parts end where the ink is seen to end.
pub fn cut_ink(item: &Item, next_id: impl FnMut() -> String) -> Option<Vec<Item>> {
    let mut parts = split(item, 0.0, next_id)?;
    for part in &mut parts {
        if let Item::Stroke { erasures, .. } = part {
            erasures.clear();
        }
    }
    Some(parts)
}

/// `hidden` is how far a part goes on under the mark that cut it.
fn split(item: &Item, hidden: f64, mut next_id: impl FnMut() -> String) -> Option<Vec<Item>> {
    if item.erasures().is_empty() {
        return None;
    }
    let shape = shape_points(item);
    let (samples, ink, style) = match (item, &shape) {
        (
            Item::Stroke {
                tool,
                color,
                width,
                smoothing,
                points,
                cut,
                ..
            },
            _,
        ) => {
            let style = StrokeStyle {
                tool: *tool,
                width: *width,
                smoothing: smoothing.unwrap_or_default(),
                cut: *cut,
            };
            (points, color, style)
        }
        (Item::Shape { width, color, .. }, Some(points)) => {
            let style = StrokeStyle {
                tool: InkTool::Pen,
                width: *width,
                smoothing: SmoothingLevel::Off,
                cut: SHAPE_ENDS,
            };
            (points, color, style)
        }
        _ => return None,
    };
    let area = |points: &[RawSample]| stroke_bounds(points, style.width, style.tool);
    let mut marks: Vec<Mark> = item.erasures().iter().map(Mark::new).collect();
    for mark in &mut marks {
        mark.lines = mark.near(area(samples)).collect();
        mark.update_bbox();
    }
    let steps = steps(samples, &style, &marks);
    let last = steps.len().checked_sub(1)?;

    // What still shows, from step to step.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, _) in steps.iter().enumerate().filter(|(_, step)| !step.gone) {
        match runs.last_mut() {
            Some((_, end)) if *end + 1 == i => *end = i,
            _ => runs.push((i, i)),
        }
    }
    let shown = runs.clone();
    for (k, (start, end)) in runs.iter_mut().enumerate() {
        let before = if k == 0 { 0.0 } else { steps[shown[k - 1].1].s };
        let after = shown.get(k + 1).map_or(steps[last].s, |n| steps[n.0].s);
        let (from, to) = (steps[*start].s, steps[*end].s);
        let least = if k == 0 { 0.0 } else { (before + from) / 2.0 };
        let most = if k + 1 == shown.len() {
            after
        } else {
            (to + after) / 2.0
        };
        while *start > 0 && steps[*start - 1].s >= least.max(from - hidden) {
            *start -= 1;
        }
        while *end < last && steps[*end + 1].s <= most.min(to + hidden) {
            *end += 1;
        }
    }

    let part = |&(start, end): &(usize, usize)| {
        let points = steps[start..=end].iter().enumerate();
        let points = points.filter(|(i, step)| step.point || *i == 0 || start + i == end);
        let points: Vec<_> = points.map(|(_, step)| step.sample).collect();
        (points, [steps[start].s, steps[last].s - steps[end].s])
    };
    let mut parts: Vec<_> = runs.iter().map(part).collect();
    if shape.is_some() {
        let closed = samples.len() > 2 && samples.first() == samples.last();
        let (first, end) = (shown.first(), shown.last());
        // A frame has no ends: the parts on both sides of its first corner are one.
        if closed && parts.len() > 1 && first?.0 == 0 && end?.1 == last {
            let (points, _) = parts.remove(0);
            parts.last_mut()?.0.extend(points.into_iter().skip(1));
        }
    }
    if let [(_, [before, after])] = parts[..] {
        if shape.is_some() || before + after <= hidden {
            return None;
        }
    }

    let mut id = item.id().map(String::from);
    let parts = parts.into_iter().map(|(points, [before, after])| {
        let cut = [style.cut[0] + before, style.cut[1] + after];
        let area = area(&points);
        let over = marks.iter().filter(|m| m.near(area).next().is_some());
        let erasures = over.map(|m| m.mask.clone()).collect();
        Item::Stroke {
            id: Some(id.take().unwrap_or_else(&mut next_id)),
            ink_version: 2,
            tool: style.tool,
            color: ink.clone(),
            width: style.width,
            smoothing: Some(SmoothingLevel::Off), // the points are the smooth line already
            points,
            cut,
            erasures,
        }
    });
    Some(parts.collect())
}
