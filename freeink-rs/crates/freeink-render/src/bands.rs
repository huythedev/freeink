//! Many pen strokes at once: each processor core draws one band of the page.

use crate::draw::{build_ribbon_path, color_from_hex};
use freeink_core::Item;
use freeink_ink::{outline, InkTool, StrokeStyle};
use std::sync::{Arc, Mutex};
use std::thread::{available_parallelism, scope, ScopedJoinHandle};
use tiny_skia::{FillRule, Paint, Path, Pixmap, PixmapMut, Transform};

/// With fewer strokes, starting the threads takes longer than they save.
const WORTH_IT: usize = 24;

/// How many of the first items can be drawn together: pen strokes that nothing was erased from. The
/// others blend with what is below them. 0 if that is not worth it.
pub(crate) fn plain_strokes(items: &[&Arc<Item>]) -> usize {
    let plain = |item: &&&Arc<Item>| {
        let pen = matches!(
            &****item,
            Item::Stroke {
                tool: InkTool::Pen,
                ..
            }
        );
        pen && item.erasures().is_empty()
    };
    let count = items.iter().take_while(plain).count();
    if count < WORTH_IT {
        0
    } else {
        count
    }
}

fn paths(item: &Item) -> Vec<Path> {
    let Item::Stroke {
        tool,
        width,
        smoothing,
        points,
        cut,
        ..
    } = item
    else {
        return Vec::new();
    };
    let style = StrokeStyle {
        tool: *tool,
        width: *width,
        smoothing: smoothing.unwrap_or_default(),
        cut: *cut,
    };
    let outline = outline(points, &style);
    outline
        .ribbons
        .iter()
        .filter_map(build_ribbon_path)
        .collect()
}

/// Draws `plain_strokes` in their order. The edges of a few curves differ by a shade from strokes that
/// are drawn one by one.
pub(crate) fn draw_strokes<'a>(pixmap: &mut Pixmap, strokes: &'a [&'a Arc<Item>], scale: f32) {
    let threads = available_parallelism().map_or(1, |n| n.get()).min(8);
    let share = strokes.len().div_ceil(threads).max(1);
    let shapes: Vec<Vec<Path>> = scope(|scope| {
        let part = |part: &'a [&'a Arc<Item>]| {
            scope.spawn(move || part.iter().map(|item| paths(item)).collect::<Vec<_>>())
        };
        let parts: Vec<_> = strokes.chunks(share).map(part).collect();
        let done = |part: ScopedJoinHandle<_>| part.join().expect("draw strokes");
        parts.into_iter().flat_map(done).collect()
    });
    // Writing goes from line to line, so strokes that follow each other often share a few rows: only
    // the rows with ink are cut, and into more bands than threads, as some have more ink.
    let bounds = || shapes.iter().flatten().map(|path| path.bounds());
    let (width, height) = (pixmap.width(), pixmap.height());
    let top = bounds().map(|b| b.top()).fold(f32::MAX, f32::min) * scale - 1.;
    let bottom = bounds().map(|b| b.bottom()).fold(0., f32::max) * scale + 2.;
    let (top, bottom) = (top.max(0.) as u32, (bottom as u32).min(height));
    if top >= bottom {
        return;
    }
    let rows = (bottom - top).div_ceil(threads as u32 * 3).max(16);
    let row = width as usize * 4;
    let ink = &mut pixmap.data_mut()[top as usize * row..bottom as usize * row];
    let bands = Mutex::new(ink.chunks_mut(rows as usize * row).enumerate());
    let next = || bands.lock().expect("the bands").next();
    scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some((i, band)) = next() {
                    draw_band(band, width, top + i as u32 * rows, strokes, &shapes, scale);
                }
            });
        }
    });
}

/// The strokes in the rows from `top` on.
fn draw_band(
    band: &mut [u8],
    width: u32,
    top: u32,
    strokes: &[&Arc<Item>],
    shapes: &[Vec<Path>],
    scale: f32,
) {
    let high = band.len() as u32 / 4 / width;
    let mut band = PixmapMut::from_bytes(band, width, high).expect("a band of the page");
    let (from, to) = (top as f32 - 1., (top + high) as f32 + 1.);
    let place = Transform::from_scale(scale, scale).post_translate(0., -(top as f32));
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    let near = |path: &&Path| {
        let bounds = path.bounds();
        bounds.bottom() * scale >= from && bounds.top() * scale <= to
    };
    for (item, paths) in strokes.iter().zip(shapes) {
        let Item::Stroke { color, .. } = &***item else {
            continue;
        };
        paint.set_color(color_from_hex(color, 1.));
        for path in paths.iter().filter(near) {
            band.fill_path(path, &paint, FillRule::Winding, place, None);
        }
    }
}
