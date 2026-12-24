//! Ink as a picture of its own, for documents that keep it as one.

use crate::draw::{build_ribbon_path, draw_item, opacity};
use freeink_core::{normalize_hex, BoxRect, Item, PageTemplate};
use freeink_ink::{outline, StrokeStyle};
use std::fmt::Write;
use tiny_skia::{PathSegment, Pixmap};

const MAX_SIDE: f32 = 4096.0;

/// The strokes as an SVG that is sharp at every size, and the box that it fills.
pub fn strokes_svg(strokes: &[Item]) -> Option<(String, BoxRect)> {
    let mut drawing = String::new();
    let mut edges: Option<tiny_skia::Rect> = None;
    for item in strokes {
        let Item::Stroke {
            tool,
            color,
            width,
            smoothing,
            points,
            cut,
            ..
        } = item
        else {
            continue;
        };
        let style = StrokeStyle {
            tool: *tool,
            width: *width,
            smoothing: smoothing.unwrap_or_default(),
            cut: *cut,
        };
        let mut data = String::new();
        for path in outline(points, &style)
            .ribbons
            .iter()
            .filter_map(build_ribbon_path)
        {
            let b = path.bounds();
            edges = match edges {
                Some(all) => tiny_skia::Rect::from_ltrb(
                    all.left().min(b.left()),
                    all.top().min(b.top()),
                    all.right().max(b.right()),
                    all.bottom().max(b.bottom()),
                ),
                None => Some(b),
            };
            for segment in path.segments() {
                let _ = match segment {
                    PathSegment::MoveTo(p) => write!(data, "M{:.2} {:.2}", p.x, p.y),
                    PathSegment::LineTo(p) => write!(data, "L{:.2} {:.2}", p.x, p.y),
                    PathSegment::QuadTo(a, p) => {
                        write!(data, "Q{:.2} {:.2} {:.2} {:.2}", a.x, a.y, p.x, p.y)
                    }
                    PathSegment::CubicTo(a, b, p) => write!(
                        data,
                        "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                        a.x, a.y, b.x, b.y, p.x, p.y
                    ),
                    PathSegment::Close => write!(data, "Z"),
                };
            }
        }
        let color = normalize_hex(color).unwrap_or("#000000".into());
        let _ = write!(
            drawing,
            r#"<path fill="{color}" fill-opacity="{}" d="{data}"/>"#,
            opacity(style.tool)
        );
    }
    let edges = edges?;
    // Soft edges reach a little over the outline.
    let (x, y) = (edges.left().floor() - 1.0, edges.top().floor() - 1.0);
    let (w, h) = (
        edges.right().ceil() + 1.0 - x,
        edges.bottom().ceil() + 1.0 - y,
    );
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}">{drawing}</svg>"#
    );
    let [x, y, w, h] = [x, y, w, h].map(f64::from);
    Some((svg, BoxRect { x, y, w, h }))
}

/// The same box as a PNG with a clear background, `scale` pixels for each dot.
pub fn strokes_png(strokes: &[Item], area: BoxRect, scale: f32) -> Option<Vec<u8>> {
    let longest = area.w.max(area.h) as f32;
    let scale = scale.min(MAX_SIDE / longest.max(1.0));
    let side = |v: f64| ((v as f32 * scale).ceil() as u32).max(1);
    let mut pixmap = Pixmap::new(side(area.w), side(area.h))?;
    for item in strokes {
        let mut item = item.clone();
        if let Item::Stroke { points, .. } = &mut item {
            for p in points {
                p.x -= area.x;
                p.y -= area.y;
            }
        }
        // As on a dark page, the highlighter does not look for paper to darken.
        draw_item(&mut pixmap, &item, PageTemplate::Dark, scale);
    }
    pixmap.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stroke_becomes_a_picture_around_its_edges() {
        let item: Item = serde_json::from_str(
            r##"{"kind":"stroke","tool":"highlighter","color":"#ffee00","width":4,"points":[[10,10,0.5],[60,12,0.5],[90,40,0.5]]}"##,
        )
        .unwrap();
        let (svg, area) = strokes_svg(std::slice::from_ref(&item)).unwrap();
        // The highlighter is five times as wide as its number.
        assert!(area.x < 1.0 && area.x > -6.0 && area.w > 95.0, "{area:?}");
        assert!(
            svg.contains(r##"fill="#ffee00" fill-opacity="0.28""##),
            "{svg}"
        );
        assert!(!svg.contains("NaN"));
        let png = strokes_png(&[item], area, 2.0).unwrap();
        let picture = Pixmap::decode_png(&png).unwrap();
        assert_eq!(picture.width(), (area.w * 2.0) as u32);
        let middle = picture
            .pixel(picture.width() / 2, 22 - 2 * area.y as u32)
            .unwrap();
        assert!(middle.alpha() > 60 && middle.alpha() < 80, "{middle:?}");
        assert!(strokes_svg(&[]).is_none());
    }
}
