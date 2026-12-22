use crate::image_tools::{transform_image, BoxRect};
use crate::model::{Item, Page, ShapeKind};
use crate::runtime::{stroke_bounds, translate_erasures};
use freeink_ink::InkTool;
use std::sync::Arc;

pub fn point_segment_distance(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - (ax + t * dx)).hypot(py - (ay + t * dy))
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

/// Height of a wrapped text of some width, size and weight. Only the app knows the fonts.
pub type TextHeight<'a> = &'a dyn Fn(&str, f64, f64, u16) -> f64;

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
            text,
            ..
        } => BoxRect {
            x: *x - 2.0,
            y: *y - 2.0,
            w: *w + 4.0,
            h: text_height(text, *w, *size, *weight).max(*size * 1.44) + 4.0,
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

/// The middle of the ink of a stroke or shape, as points to connect.
pub(crate) fn ink_line(item: &Item) -> Option<Vec<(f64, f64)>> {
    match item {
        Item::Stroke { points, .. } => Some(points.iter().map(|p| (p.x, p.y)).collect()),
        _ => shape_line(item),
    }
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
    let gap = line_gap(&ink_line(item)?, &[(x, y)]);
    Some((gap - ink_reach(item)).max(0.0))
}

/// Shortest distance between two lines of connected points, 0 where they cross.
pub(crate) fn line_gap(one: &[(f64, f64)], two: &[(f64, f64)]) -> f64 {
    type P = (f64, f64);
    // A single point is a line, too.
    let parts = |line: &[P]| -> Vec<(P, P)> {
        match line {
            [dot] => vec![(*dot, *dot)],
            _ => line.windows(2).map(|l| (l[0], l[1])).collect(),
        }
    };
    let side = |a: P, b: P, p: P| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let to = |p: P, a: P, b: P| point_segment_distance(p.0, p.1, a.0, a.1, b.0, b.1);
    let two = parts(two);
    let mut gap = f64::INFINITY;
    for (a, b) in parts(one) {
        for &(c, d) in &two {
            let apart = |a: f64, b: f64, c: f64, d: f64| {
                a.min(b) - c.max(d) > gap || c.min(d) - a.max(b) > gap
            };
            if apart(a.0, b.0, c.0, d.0) || apart(a.1, b.1, c.1, d.1) {
                continue;
            }
            let cross = side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0;
            if cross {
                return 0.0;
            }
            gap = gap.min(
                to(a, c, d)
                    .min(to(b, c, d))
                    .min(to(c, a, b))
                    .min(to(d, a, b)),
            );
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
        if mask.points.len() == 1 {
            let p0 = mask.points[0];
            if (px - p0.x).hypot(qy - p0.y / aspect) < mask.width * 0.5 {
                return false;
            }
        } else {
            for win in mask.points.windows(2) {
                if point_segment_distance(
                    px,
                    qy,
                    win[0].x,
                    win[0].y / aspect,
                    win[1].x,
                    win[1].y / aspect,
                ) < mask.width * 0.5
                {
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
            if points.len() == 1 {
                return (px - points[0].x).hypot(py - points[0].y) < rad;
            }
            for win in points.windows(2) {
                if point_segment_distance(px, py, win[0].x, win[0].y, win[1].x, win[1].y) < rad {
                    return true;
                }
            }
            false
        }
        // Not inside: a frame around words must not be in the way of the words.
        Item::Shape { .. } => shape_line(item)
            .unwrap_or_default()
            .windows(2)
            .any(|l| point_segment_distance(px, py, l[0].0, l[0].1, l[1].0, l[1].1) < 13.0),
        _ => {
            let b = item_bounds(item, text_height);
            px >= b.x - 8.0 && py >= b.y - 8.0 && px <= b.x + b.w + 8.0 && py <= b.y + b.h + 8.0
        }
    }
}

pub fn hit_image(item: &Item, px: f64, py: f64) -> bool {
    match item {
        Item::Image {
            x, y, w, h, locked, ..
        } if !*locked => px >= *x && py >= *y && px <= *x + *w && py <= *y + *h,
        _ => false,
    }
}

pub fn move_item(item: &mut Item, dx: f64, dy: f64) {
    translate_erasures(item.erasures_mut(), dx, dy);
    match item {
        Item::Stroke { points, .. } => {
            for p in points {
                p.x += dx;
                p.y += dy;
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

pub fn duplicate_item(item: &Item, new_id: String, offset: f64) -> Item {
    let mut cloned = item.clone();
    cloned.set_id(Some(new_id));
    match &mut cloned {
        Item::Image {
            x,
            y,
            w,
            h,
            erasures,
            ..
        } => {
            let mut cur = BoxRect {
                x: *x,
                y: *y,
                w: *w,
                h: *h,
            };
            let next = crate::image_tools::move_box(
                cur,
                offset,
                offset,
                crate::model::PAGE_W,
                crate::model::PAGE_H,
            );
            transform_image(&mut cur, erasures, next);
            *x = cur.x;
            *y = cur.y;
            *w = cur.w;
            *h = cur.h;
        }
        _ => move_item(&mut cloned, offset, offset),
    }
    cloned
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
            color: "#000000".into(),
            erasures: Vec::new(),
        };
        assert!(hit(&text, 50.0, 95.0));
        assert!(!hit(&text, 50.0, 120.0));
    }
}
