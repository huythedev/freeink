use crate::image_tools::{transform_image, BoxRect};
use crate::model::{Item, Page};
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

pub fn item_bounds(item: &Item) -> BoxRect {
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
            let pad = if matches!(shape, crate::model::ShapeKind::Arrow) {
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
            text,
            ..
        } => {
            let lines = text.lines().count().max(1) as f64;
            let est_h = lines * (*size) * 1.44;
            BoxRect {
                x: *x - 2.0,
                y: *y - 2.0,
                w: *w + 4.0,
                h: est_h.max(*size * 1.44) + 4.0,
            }
        }
    }
}

pub fn hit_item(item: &Item, px: f64, py: f64) -> bool {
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
        Item::Shape {
            shape: crate::model::ShapeKind::Line | crate::model::ShapeKind::Arrow,
            x,
            y,
            x2,
            y2,
            ..
        } => point_segment_distance(px, py, *x, *y, *x2, *y2) < 13.0,
        _ => {
            let b = item_bounds(item);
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
            erasures: vec![ErasureMask {
                width: 20.0,
                points: vec![MaskPoint { x: 50.0, y: 50.0 }],
                aspect: None,
            }],
        };
        assert!(hit_item(&stroke, 10.0, 50.0));
        assert!(!hit_item(&stroke, 50.0, 50.0), "erased hole must not hit");
    }
}
