//! What eraser marks take away. One mark goes over many lines, so its picture is kept: drawing it
//! again for each of them made a full page wait for a second.

use crate::draw::build_ribbon_path;
use crate::surface::DirtyRect;
use freeink_core::ErasureMask;
use freeink_ink::outline;
use std::sync::{Arc, Mutex};
use tiny_skia::{FillRule, Mask, Path, Pixmap, Transform};

/// Pictures of more pixels than this together are drawn anew: about 60 whole pages.
const MOST_PIXELS: usize = 50_000_000;

/// Where a mark is on the page, and how much it takes away there.
type Picture = Arc<(DirtyRect, Mask)>;

/// Pictures of eraser marks on pages of one size.
#[derive(Default)]
pub(crate) struct EraserMarks {
    scale: f32,
    page: (u32, u32),
    /// Nothing for a mark beside the page.
    all: Vec<(ErasureMask, Option<Picture>)>,
    pixels: usize,
}

impl EraserMarks {
    fn picture(&mut self, mark: &ErasureMask, scale: f32, page: (u32, u32)) -> Option<Picture> {
        if (self.scale, self.page) != (scale, page) {
            *self = Self {
                scale,
                page,
                ..Self::default()
            };
        }
        let known = self.all.iter().rposition(|(known, _)| known == mark);
        let at = known.unwrap_or_else(|| {
            if self.pixels > MOST_PIXELS {
                self.all.clear();
                self.pixels = 0;
            }
            let picture = draw(mark, scale, page).map(Arc::new);
            let pixels = picture.as_ref().map(|p| p.1.data().len());
            self.pixels += pixels.unwrap_or(0);
            self.all.push((mark.clone(), picture));
            self.all.len() - 1
        });
        self.all[at].1.clone()
    }
}

/// Erase from `layer`, which is this part of a page.
pub(crate) fn erase(
    marks: &Mutex<&mut EraserMarks>,
    layer: &mut Pixmap,
    part: DirtyRect,
    erasures: &[ErasureMask],
    scale: f32,
    page: (u32, u32),
) {
    for mark in erasures {
        let picture = marks
            .lock()
            .expect("eraser marks")
            .picture(mark, scale, page);
        if let Some((area, mask)) = picture.as_deref() {
            take_away(layer, part, *area, mask);
        }
    }
}

fn draw(mark: &ErasureMask, scale: f32, (width, height): (u32, u32)) -> Option<(DirtyRect, Mask)> {
    let (points, style) = mark.stroke();
    let stretch = Transform::from_scale(scale, scale * mark.aspect.unwrap_or(1.0) as f32);
    let outline = outline(&points, &style);
    let paths = outline.ribbons.iter().filter_map(build_ribbon_path);
    let paths: Vec<Path> = paths.filter_map(|p| p.transform(stretch)).collect();
    let bounds = paths.iter().map(|p| p.bounds());
    let area = bounds.filter_map(|b| {
        let (x, y) = (f64::from(b.x()), f64::from(b.y()));
        let (w, h) = (f64::from(b.width()), f64::from(b.height()));
        DirtyRect::from_page_box(x, y, w, h, 1.0, width, height)
    });
    let area = area.reduce(DirtyRect::union)?;
    let mut mask = Mask::new(area.w, area.h)?;
    let corner = Transform::from_translate(-(area.x as f32), -(area.y as f32));
    for path in &paths {
        mask.fill_path(path, FillRule::Winding, true, corner);
    }
    Some((area, mask))
}

fn take_away(layer: &mut Pixmap, part: DirtyRect, area: DirtyRect, mask: &Mask) {
    let (left, right) = (part.x.max(area.x), (part.x + part.w).min(area.x + area.w));
    let (top, bottom) = (part.y.max(area.y), (part.y + part.h).min(area.y + area.h));
    if left >= right {
        return;
    }
    for y in top..bottom {
        let row = |of: DirtyRect| {
            let start = ((y - of.y) * of.w) as usize;
            start + (left - of.x) as usize..start + (right - of.x) as usize
        };
        let ink = row(part);
        let (ink, _) = layer.data_mut()[ink.start * 4..ink.end * 4].as_chunks_mut::<4>();
        for (pixel, gone) in ink.iter_mut().zip(&mask.data()[row(area)]) {
            if *gone == 255 {
                *pixel = [0, 0, 0, 0];
            } else if *gone > 0 {
                let left = 255 - u32::from(*gone);
                for v in pixel {
                    *v = ((u32::from(*v) * left + 127) / 255) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeink_core::model::MaskPoint;

    #[test]
    fn a_kept_picture_erases_the_same_at_every_size() {
        let at = |x, y| MaskPoint { x, y };
        let mark = |points, aspect| ErasureMask {
            width: 20.0,
            points,
            aspect,
            even: true,
        };
        let marks = [
            mark(vec![at(-30.0, 20.0), at(60.0, 50.0)], None), // from outside the page
            mark(vec![at(70.0, 70.0)], Some(2.0)),
            mark(vec![at(500.0, 500.0)], None), // beside it
        ];
        let erased = |known: &mut EraserMarks, scale: f32| {
            let part = DirtyRect {
                x: 10,
                y: 5,
                w: 90,
                h: 95,
            };
            let mut layer = Pixmap::new(part.w, part.h).unwrap();
            layer.fill(tiny_skia::Color::BLACK);
            let known = &Mutex::new(known);
            erase(known, &mut layer, part, &marks, scale, (120, 110));
            layer
        };
        let mut kept = EraserMarks::default();
        let first = erased(&mut kept, 1.0);
        let alpha = |x: u32, y: u32| first.pixel(x - 10, y - 5).unwrap().alpha();
        assert_eq!((alpha(20, 36), alpha(70, 70), alpha(70, 85)), (0, 0, 0));
        assert_eq!((alpha(90, 20), alpha(85, 70)), (255, 255));
        assert_eq!(erased(&mut kept, 1.0), first);
        assert_eq!(erased(&mut kept, 1.3), erased(&mut Default::default(), 1.3));
        assert_eq!(erased(&mut kept, 1.0), first);
    }
}
