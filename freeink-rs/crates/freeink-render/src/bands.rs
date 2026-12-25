//! Many strokes at once: each processor core draws one band of the page.

use crate::draw::{stroke_style, StrokeShape};
use crate::eraser::EraserMarks;
use crate::surface::stroke_rect;
use freeink_core::{Item, PageTemplate};
use rayon::current_num_threads;
use rayon::prelude::*;
use std::ops::Range;
use std::sync::{Arc, Mutex};
use tiny_skia::{Pixmap, PixmapMut};

/// With fewer strokes, waking the other cores takes longer than they save.
const WORTH_IT: usize = 12;

/// Pencil, highlighter and erased ink need a layer each. The layers of one go have at most this many
/// pixels, or 64 MB.
const MOST_PIXELS: usize = 16_000_000;

/// How many of the first items can be drawn together: strokes, as nothing else can be drawn in
/// bands. 0 if that is not worth it.
pub(crate) fn strokes_together(items: &[&Arc<Item>], scale: f32, page: (u32, u32)) -> usize {
    let mut pixels = 0;
    let fits = |item: &&&Arc<Item>| {
        let Some((points, style, _)) = stroke_style(item) else {
            return false;
        };
        if !StrokeShape::is_plain(&style, item.erasures()) {
            let rect = stroke_rect(points, style.width, style.tool, scale, page);
            pixels += rect.map_or(0, |r| r.w as usize * r.h as usize);
        }
        pixels < MOST_PIXELS
    };
    let count = items.iter().take_while(fits).count();
    if count < WORTH_IT {
        0
    } else {
        count
    }
}

/// Draws `strokes_together` in their order, on these rows of the page and no others. The edges of a
/// few curves differ by a shade from strokes that are drawn one by one.
pub(crate) fn draw_strokes(
    pixmap: &mut Pixmap,
    strokes: &[&Arc<Item>],
    template: PageTemplate,
    scale: f32,
    marks: &mut EraserMarks,
    rows: Range<u32>,
) {
    let page = (pixmap.width(), pixmap.height());
    let marks = &Mutex::new(marks);
    let shape = |item: &&Arc<Item>| StrokeShape::new(item, template, scale, page, marks);
    let shapes: Vec<_> = strokes.par_iter().filter_map(shape).collect();
    // Writing goes from line to line, so strokes that follow each other often share a few rows: only
    // the rows with ink are cut, and into more bands than cores, as some have more ink.
    let top = shapes.iter().map(|s| s.rows.0).min().unwrap_or(0);
    let bottom = shapes.iter().map(|s| s.rows.1).max().unwrap_or(0);
    let (top, bottom) = (top.max(rows.start), bottom.min(rows.end));
    if top >= bottom {
        return;
    }
    let high = (bottom - top).div_ceil(current_num_threads() as u32 * 3);
    let high = high.max(16);
    let row = page.0 as usize * 4;
    let ink = &mut pixmap.data_mut()[top as usize * row..bottom as usize * row];
    let bands = ink.par_chunks_mut(high as usize * row).enumerate();
    bands.with_max_len(1).for_each(|(i, band)| {
        let top = top + i as u32 * high;
        let bottom = top + (band.len() / row) as u32;
        let mut band = PixmapMut::from_bytes(band, page.0, bottom - top).expect("a band");
        let near = |s: &&StrokeShape| s.rows.0 < bottom && s.rows.1 > top;
        for shape in shapes.iter().filter(near) {
            shape.draw(&mut band, top);
        }
    });
}
