use crate::image_tools::BoxRect;
use crate::model::{Item, Page, ShapeKind};
use crate::runtime::{stroke_bounds, translate_erasures};
use freeink_ink::{InkTool, RawSample};
use std::sync::Arc;

#[inline]
pub(crate) fn point_segment_distance_sq(
    px: f64,
    py: f64,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ex = px - (ax + t * dx);
    let ey = py - (ay + t * dy);
    ex * ex + ey * ey
}

pub fn point_segment_distance(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    point_segment_distance_sq(px, py, ax, ay, bx, by).sqrt()
}

pub fn point_in_polygon(px: f64, py: f64, poly: &[(f64, f64)]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (ax, ay) = poly[i];
        let (bx, by) = poly[j];
        if ((ay > py) != (by > py)) && (px < (bx - ax) * (py - ay) / (by - ay) + ax) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// The font of a text.
#[derive(Debug, Clone, Copy, PartialEq, Hash)]
pub struct Face<'a> {
    /// Empty for the usual one.
    pub family: &'a str,
    pub weight: u16,
}

impl Default for Face<'_> {
    fn default() -> Self {
        Self {
            family: "",
            weight: 400,
        }
    }
}

/// Height of a wrapped text of some width, size and font. Only the app knows the fonts.
pub type TextHeight<'a> = &'a dyn Fn(&str, f64, f64, Face) -> f64;

pub fn item_bounds(item: &Item, text_height: TextHeight) -> BoxRect {
    match item {
        Item::Stroke {
            points,
            width,
            tool,
            ..
        } => stroke_bounds(points, *width, *tool),
        Item::Shape {
            x,
            y,
            x2,
            y2,
            width,
            shape,
            ..
        } => {
            let pad = if matches!(shape, ShapeKind::Arrow) {
                (width * 5.0).max(8.0)
            } else {
                (*width).max(8.0)
            };
            BoxRect {
                x: x.min(*x2) - pad,
                y: y.min(*y2) - pad,
                w: (x2 - x).abs() + pad * 2.0,
                h: (y2 - y).abs() + pad * 2.0,
            }
        }
        Item::Image { x, y, w, h, .. } => BoxRect {
            x: *x,
            y: *y,
            w: *w,
            h: *h,
        },
        Item::Text {
            x,
            y,
            w,
            size,
            weight,
            font: family,
            text,
            ..
        } => BoxRect {
            x: *x - 2.0,
            y: *y - 2.0,
            w: *w + 4.0,
            h: {
                let weight = *weight;
                text_height(text, *w, *size, Face { family, weight }).max(*size * 1.44) + 4.0
            },
        },
    }
}

/// The line a shape is drawn with, as points to connect.
pub(crate) fn shape_line(item: &Item) -> Option<Vec<(f64, f64)>> {
    let Item::Shape {
        shape,
        x,
        y,
        x2,
        y2,
        width,
        ..
    } = item
    else {
        return None;
    };
    let (x, y, x2, y2) = (*x, *y, *x2, *y2);
    Some(match shape {
        ShapeKind::Line => vec![(x, y), (x2, y2)],
        ShapeKind::Arrow => {
            let angle = (y2 - y).atan2(x2 - x);
            let r = (width * 5.0).max(12.0);
            let side = |turn: f64| {
                let (sin, cos) = (angle + turn).sin_cos();
                (x2 - r * cos, y2 - r * sin)
            };
            vec![(x, y), (x2, y2), side(-0.45), (x2, y2), side(0.45)]
        }
        ShapeKind::Rect => vec![(x, y), (x2, y), (x2, y2), (x, y2), (x, y)],
        ShapeKind::Triangle => {
            let top = ((x + x2) / 2.0, y);
            vec![top, (x2, y2), (x, y2), top]
        }
        ShapeKind::Ellipse => (0..=96)
            .map(|i| {
                let (sin, cos) = (f64::from(i) * std::f64::consts::PI / 48.0).sin_cos();
                (
                    (x + x2) / 2.0 + (x2 - x) / 2.0 * cos,
                    (y + y2) / 2.0 + (y2 - y) / 2.0 * sin,
                )
            })
            .collect(),
    })
}

/// How far the ink of a stroke or shape reaches from its middle, at most.
pub(crate) fn ink_reach(item: &Item) -> f64 {
    match item {
        Item::Stroke { tool, width, .. } if *tool == InkTool::Highlighter => width * 2.5,
        Item::Stroke { width, .. } => width * 1.1,
        Item::Shape { width, .. } => width * 0.5,
        _ => 0.0,
    }
}

/// Distance from the edge of the ink of a stroke or shape, 0 on the ink.
pub fn ink_distance(item: &Item, x: f64, y: f64) -> Option<f64> {
    let gap = match item {
        Item::Stroke { points, .. } => {
            if points.is_empty() {
                f64::INFINITY
            } else if points.len() == 1 {
                let (dx, dy) = (x - points[0].x, y - points[0].y);
                (dx * dx + dy * dy).sqrt()
            } else {
                let mut min_sq = f64::INFINITY;
                let mut min_d = f64::INFINITY;
                for win in points.windows(2) {
                    let (a, b) = (win[0], win[1]);
                    if x < a.x.min(b.x) - min_d
                        || x > a.x.max(b.x) + min_d
                        || y < a.y.min(b.y) - min_d
                        || y > a.y.max(b.y) + min_d
                    {
                        continue;
                    }
                    let d_sq = point_segment_distance_sq(x, y, a.x, a.y, b.x, b.y);
                    if d_sq < min_sq {
                        min_sq = d_sq;
                        min_d = d_sq.sqrt();
                    }
                }
                min_d
            }
        }
        _ => line_gap(&shape_line(item)?, &[(x, y)]),
    };
    Some((gap - ink_reach(item)).max(0.0))
}

#[inline]
fn segment_pair_gap(
    a: (f64, f64),
    b: (f64, f64),
    c: (f64, f64),
    d: (f64, f64),
    gap: &mut f64,
    gap_sq: &mut f64,
) -> bool {
    if a.0.min(b.0) - c.0.max(d.0) > *gap
        || c.0.min(d.0) - a.0.max(b.0) > *gap
        || a.1.min(b.1) - c.1.max(d.1) > *gap
        || c.1.min(d.1) - a.1.max(b.1) > *gap
    {
        return false;
    }
    let side = |u: (f64, f64), v: (f64, f64), p: (f64, f64)| {
        (v.0 - u.0) * (p.1 - u.1) - (v.1 - u.1) * (p.0 - u.0)
    };
    if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
        *gap = 0.0;
        *gap_sq = 0.0;
        return true;
    }
    let best_sq = point_segment_distance_sq(a.0, a.1, c.0, c.1, d.0, d.1)
        .min(point_segment_distance_sq(b.0, b.1, c.0, c.1, d.0, d.1))
        .min(point_segment_distance_sq(c.0, c.1, a.0, a.1, b.0, b.1))
        .min(point_segment_distance_sq(d.0, d.1, a.0, a.1, b.0, b.1));
    if best_sq < *gap_sq {
        *gap_sq = best_sq;
        *gap = best_sq.sqrt();
    }
    false
}

/// Shortest distance between two lines of connected points, 0 where they cross.
pub(crate) fn line_gap(one: &[(f64, f64)], two: &[(f64, f64)]) -> f64 {
    if one.is_empty() || two.is_empty() {
        return f64::INFINITY;
    }
    let mut gap = f64::INFINITY;
    let mut gap_sq = f64::INFINITY;
    let one_seg_count = if one.len() == 1 { 1 } else { one.len() - 1 };
    let two_seg_count = if two.len() == 1 { 1 } else { two.len() - 1 };
    for i in 0..one_seg_count {
        let a = one[i];
        let b = if one.len() == 1 { a } else { one[i + 1] };
        for j in 0..two_seg_count {
            let c = two[j];
            let d = if two.len() == 1 { c } else { two[j + 1] };
            if segment_pair_gap(a, b, c, d, &mut gap, &mut gap_sq) {
                return 0.0;
            }
        }
    }
    gap
}

/// Shortest distance between a stroke's points and a polyline, without allocating.
pub(crate) fn stroke_line_gap(points: &[RawSample], two: &[(f64, f64)]) -> f64 {
    if points.is_empty() || two.is_empty() {
        return f64::INFINITY;
    }
    let mut gap = f64::INFINITY;
    let mut gap_sq = f64::INFINITY;
    let one_seg_count = if points.len() == 1 {
        1
    } else {
        points.len() - 1
    };
    let two_seg_count = if two.len() == 1 { 1 } else { two.len() - 1 };
    for i in 0..one_seg_count {
        let a = (points[i].x, points[i].y);
        let b = if points.len() == 1 {
            a
        } else {
            (points[i + 1].x, points[i + 1].y)
        };
        for j in 0..two_seg_count {
            let c = two[j];
            let d = if two.len() == 1 { c } else { two[j + 1] };
            if segment_pair_gap(a, b, c, d, &mut gap, &mut gap_sq) {
                return 0.0;
            }
        }
    }
    gap
}

pub fn hit_item(item: &Item, px: f64, py: f64, text_height: TextHeight) -> bool {
    if item.is_locked() {
        return false;
    }
    for mask in item.erasures() {
        let aspect = mask.aspect.unwrap_or(1.0);
        let qy = py / aspect;
        let r = mask.width * 0.5;
        let r_sq = r * r;
        if mask.points.len() == 1 {
            let p0 = mask.points[0];
            let (dx, dy) = (px - p0.x, qy - p0.y / aspect);
            if dx * dx + dy * dy < r_sq {
                return false;
            }
        } else {
            for win in mask.points.windows(2) {
                let (ax, ay) = (win[0].x, win[0].y / aspect);
                let (bx, by) = (win[1].x, win[1].y / aspect);
                if px < ax.min(bx) - r
                    || px > ax.max(bx) + r
                    || qy < ay.min(by) - r
                    || qy > ay.max(by) + r
                {
                    continue;
                }
                if point_segment_distance_sq(px, qy, ax, ay, bx, by) < r_sq {
                    return false;
                }
            }
        }
    }
    match item {
        Item::Stroke {
            points,
            width,
            tool,
            ..
        } => {
            let rad = (width
                * if *tool == InkTool::Highlighter {
                    3.0
                } else {
                    1.8
                })
            .max(10.0);
            let rad_sq = rad * rad;
            if points.len() == 1 {
                let (dx, dy) = (px - points[0].x, py - points[0].y);
                return dx * dx + dy * dy < rad_sq;
            }
            for win in points.windows(2) {
                let (a, b) = (win[0], win[1]);
                if px < a.x.min(b.x) - rad
                    || px > a.x.max(b.x) + rad
                    || py < a.y.min(b.y) - rad
                    || py > a.y.max(b.y) + rad
                {
                    continue;
                }
                if point_segment_distance_sq(px, py, a.x, a.y, b.x, b.y) < rad_sq {
                    return true;
                }
            }
            false
        }
        // Not inside: a frame around words must not be in the way of the words.
        Item::Shape { .. } => shape_line(item)
            .unwrap_or_default()
            .windows(2)
            .any(|l| point_segment_distance_sq(px, py, l[0].0, l[0].1, l[1].0, l[1].1) < 169.0),
        _ => {
            let b = item_bounds(item, text_height);
            px >= b.x - 8.0 && py >= b.y - 8.0 && px <= b.x + b.w + 8.0 && py <= b.y + b.h + 8.0
        }
    }
}

pub fn move_item(item: &mut Item, dx: f64, dy: f64) {
    translate_erasures(item.erasures_mut(), dx, dy);
    match item {
        Item::Stroke { points, .. } => {
            for p in points {
                p.x += dx;
                p.y += dy;
                *p = p.rounded();
            }
        }
        Item::Shape { x, y, x2, y2, .. } => {
            *x += dx;
            *y += dy;
            *x2 += dx;
            *y2 += dy;
        }
        Item::Text { x, y, .. } | Item::Image { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
    }
}

pub fn duplicate_page<F>(page: &Page, mut next_id: F) -> Page
where
    F: FnMut() -> String,
{
    Page {
        id: Some(next_id()),
        template: page.template,
        pdf: page.pdf.clone(),
        items: page
            .items
            .iter()
            .map(|it| {
                let mut copy = it.clone();
                Arc::make_mut(&mut copy).set_id(Some(next_id()));
                copy
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ErasureMask, MaskPoint};
    use freeink_ink::RawSample;

    #[test]
    fn polygon_and_erasure_mask_hit_testing() {
        let sq = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
        assert!(point_in_polygon(50.0, 50.0, &sq));
        assert!(!point_in_polygon(150.0, 50.0, &sq));

        let stroke = Item::Stroke {
            id: Some("s1".into()),
            ink_version: 2,
            tool: InkTool::Pen,
            color: "#000000".into(),
            width: 10.0,
            smoothing: None,
            points: vec![
                RawSample::new(0.0, 50.0, 0.5),
                RawSample::new(100.0, 50.0, 0.5),
            ],
            cut: [0.0; 2],
            erasures: vec![ErasureMask {
                width: 20.0,
                points: vec![MaskPoint { x: 50.0, y: 50.0 }],
                aspect: None,
                even: true,
            }],
        };
        let hit = |item: &Item, x, y| hit_item(item, x, y, &|_, _, _, _| 90.0);
        assert!(hit(&stroke, 10.0, 50.0));
        assert!(!hit(&stroke, 50.0, 50.0), "erased hole must not hit");
    }

    #[test]
    fn a_frame_is_hit_on_its_line_and_a_text_down_to_its_last_line() {
        let hit = |item: &Item, x, y| hit_item(item, x, y, &|_, _, _, _| 90.0);
        for shape in [ShapeKind::Rect, ShapeKind::Ellipse, ShapeKind::Triangle] {
            let frame = Item::Shape {
                id: None,
                shape,
                x: 300.0,
                y: 200.0,
                x2: 100.0,
                y2: 100.0,
                width: 3.0,
                color: "#000000".into(),
                erasures: Vec::new(),
            };
            assert!(hit(&frame, 200.0, 200.0), "{shape:?}: on its line");
            assert!(!hit(&frame, 200.0, 150.0), "{shape:?}: inside");
        }
        let text = Item::Text {
            id: None,
            text: "One long paragraph that wraps".into(),
            x: 10.0,
            y: 10.0,
            w: 100.0,
            size: 20.0,
            weight: 400,
            font: String::new(),
            color: "#000000".into(),
            erasures: Vec::new(),
        };
        assert!(hit(&text, 50.0, 95.0));
        assert!(!hit(&text, 50.0, 120.0));
    }

    #[test]
    fn ink_distance_and_line_gap_match_geometry() {
        let dot = Item::Stroke {
            id: None,
            ink_version: 2,
            tool: InkTool::Pen,
            color: "#000000".into(),
            width: 4.0,
            smoothing: None,
            points: vec![RawSample::new(10.0, 20.0, 0.5)],
            cut: [0.0; 2],
            erasures: Vec::new(),
        };
        assert_eq!(ink_distance(&dot, 10.0, 20.0), Some(0.0));
        assert!((ink_distance(&dot, 20.0, 20.0).unwrap() - (10.0 - 4.4)).abs() < 1e-9);

        let stroke = Item::Stroke {
            id: None,
            ink_version: 2,
            tool: InkTool::Pen,
            color: "#000000".into(),
            width: 4.0,
            smoothing: None,
            points: vec![
                RawSample::new(0.0, 0.0, 0.5),
                RawSample::new(100.0, 0.0, 0.5),
            ],
            cut: [0.0; 2],
            erasures: Vec::new(),
        };
        assert!((ink_distance(&stroke, 50.0, 10.0).unwrap() - (10.0 - 4.4)).abs() < 1e-9);
        assert_eq!(
            line_gap(&[(0.0, 0.0), (10.0, 10.0)], &[(0.0, 10.0), (10.0, 0.0)]),
            0.0
        );
        assert!((line_gap(&[(0.0, 0.0)], &[(3.0, 4.0)]) - 5.0).abs() < 1e-9);
    }
}
