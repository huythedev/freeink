use crate::model::{ErasureMask, Item, MAX_ITEM_SIZE, PAGE_W};
use serde::{Deserialize, Serialize};

#[inline]
fn clamp(n: f64, lo: f64, hi: f64) -> f64 {
    n.max(lo).min(hi)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoxRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResizeHandle {
    Nw,
    N,
    Ne,
    E,
    Se,
    S,
    Sw,
    W,
}

impl ResizeHandle {
    fn west(self) -> bool {
        matches!(self, Self::Nw | Self::W | Self::Sw)
    }
    fn east(self) -> bool {
        matches!(self, Self::Ne | Self::E | Self::Se)
    }
    fn north(self) -> bool {
        matches!(self, Self::Nw | Self::N | Self::Ne)
    }
    fn south(self) -> bool {
        matches!(self, Self::Sw | Self::S | Self::Se)
    }
    pub fn is_corner(self) -> bool {
        matches!(self, Self::Nw | Self::Ne | Self::Se | Self::Sw)
    }
}

/// Up to 1.5.0 a picture could be saved without a width or height. Files read that as 1, too.
fn with_size(b: BoxRect) -> BoxRect {
    BoxRect {
        w: b.w.max(1.0),
        h: b.h.max(1.0),
        ..b
    }
}

/// The box after its `handle` was moved by `dx` and `dy`. It stays in the page, or as far outside
/// as it was, and small enough for a file.
#[allow(clippy::too_many_arguments)]
pub fn resize_box(
    b: BoxRect,
    handle: ResizeHandle,
    dx: f64,
    dy: f64,
    width: f64,
    height: f64,
    keep_aspect: bool,
    min_size: f64,
) -> BoxRect {
    let b = with_size(b);
    let west = handle.west();
    let east = handle.east();
    let north = handle.north();
    let south = handle.south();
    let right = b.x + b.w;
    let bottom = b.y + b.h;
    let min_w = min_size.min(b.w);
    let min_h = min_size.min(b.h);

    if keep_aspect {
        let sx = 1.0 + (if west { -dx } else { dx }) / b.w;
        let sy = 1.0 + (if north { -dy } else { dy }) / b.h;
        let desired = if handle.is_corner() {
            if (sx - 1.0).abs() > (sy - 1.0).abs() {
                sx
            } else {
                sy
            }
        } else if west || east {
            sx
        } else {
            sy
        };
        let cx = b.x + b.w / 2.0;
        let cy = b.y + b.h / 2.0;
        let max_x = if west {
            right / b.w
        } else if east {
            (width - b.x) / b.w
        } else {
            2.0 * cx.min(width - cx) / b.w
        };
        let max_y = if north {
            bottom / b.h
        } else if south {
            (height - b.y) / b.h
        } else {
            2.0 * cy.min(height - cy) / b.h
        };
        // A picture that is partly off the page may keep its size.
        let largest = MAX_ITEM_SIZE / b.w.max(b.h);
        let max = max_x.min(max_y).max(1.0).min(largest);
        let scale = clamp(desired, (min_w / b.w).max(min_h / b.h), max);
        let w = (b.w * scale).min(MAX_ITEM_SIZE);
        let h = (b.h * scale).min(MAX_ITEM_SIZE);
        return BoxRect {
            x: if west {
                right - w
            } else if east {
                b.x
            } else {
                cx - w / 2.0
            },
            y: if north {
                bottom - h
            } else if south {
                b.y
            } else {
                cy - h / 2.0
            },
            w,
            h,
        };
    }

    let x = if west {
        let far = b.x.min(0.0).max(right - MAX_ITEM_SIZE);
        clamp(b.x + dx, far, right - min_w)
    } else {
        b.x
    };
    let y = if north {
        let far = b.y.min(0.0).max(bottom - MAX_ITEM_SIZE);
        clamp(b.y + dy, far, bottom - min_h)
    } else {
        b.y
    };
    let new_right = if east {
        clamp(right + dx, x + min_w, width.max(right))
    } else {
        right
    };
    let new_bottom = if south {
        clamp(bottom + dy, y + min_h, height.max(bottom))
    } else {
        bottom
    };
    BoxRect {
        x,
        y,
        w: (new_right - x).min(MAX_ITEM_SIZE),
        h: (new_bottom - y).min(MAX_ITEM_SIZE),
    }
}

/// Where a new picture goes: in the middle of `view`, `offset` away from an earlier one.
pub fn place_image(
    size_w: f64,
    size_h: f64,
    view: BoxRect,
    page_height: f64,
    offset: f64,
) -> BoxRect {
    let scale = (1.0_f64)
        .min(640.0 / size_w)
        .min(750.0 / size_h)
        .min((view.w * 0.85).max(40.0) / size_w)
        .min((view.h * 0.75).max(40.0) / size_h);
    let w = (size_w * scale).max(1.0);
    let h = (size_h * scale).max(1.0);
    let (cx, cy) = (view.x + view.w / 2.0, view.y + view.h / 2.0);
    BoxRect {
        x: clamp(cx - w / 2.0 + offset, 0.0, PAGE_W - w),
        y: clamp(cy - h / 2.0 + offset, 0.0, page_height - h),
        w,
        h,
    }
}

pub fn transform_image(current: &mut BoxRect, erasures: &mut [ErasureMask], next: BoxRect) {
    *current = with_size(*current);
    let sx = next.w / current.w;
    let sy = next.h / current.h;
    for mask in erasures {
        mask.width *= sx;
        let aspect = mask.aspect.unwrap_or(1.0) * sy / sx;
        mask.aspect = if (aspect - 1.0).abs() < 1e-10 {
            None
        } else {
            Some(aspect)
        };
        for p in &mut mask.points {
            p.x = next.x + (p.x - current.x) * sx;
            p.y = next.y + (p.y - current.y) * sy;
        }
    }
    *current = next;
}

/// Stretches an item as the box `from` around it, and maybe around others, is stretched to `to`.
/// Handwriting looks the same in another size, a shape keeps the width of its lines, and letters
/// grow as the box gets wider.
pub fn stretch_item(item: &mut Item, from: BoxRect, to: BoxRect) {
    let mut from = with_size(from);
    let start = from;
    transform_image(&mut from, item.erasures_mut(), to);
    let (sx, sy) = (to.w / start.w, to.h / start.h);
    let place = |x: &mut f64, y: &mut f64| {
        *x = to.x + (*x - start.x) * sx;
        *y = to.y + (*y - start.y) * sy;
    };
    match item {
        Item::Stroke {
            points, width, cut, ..
        } => {
            for p in points {
                place(&mut p.x, &mut p.y);
                *p = p.rounded();
            }
            let scale = (sx * sy).sqrt();
            *width = clamp(*width * scale, 0.1, 100.0);
            *cut = cut.map(|cut| (cut * scale).min(1e9));
        }
        Item::Shape { x, y, x2, y2, .. } => {
            place(x, y);
            place(x2, y2);
        }
        Item::Image { x, y, w, h, .. } => {
            place(x, y);
            *w = clamp(w.max(1.0) * sx, 1.0, MAX_ITEM_SIZE);
            *h = clamp(h.max(1.0) * sy, 1.0, MAX_ITEM_SIZE);
        }
        Item::Text { x, y, w, size, .. } => {
            place(x, y);
            *w = clamp(*w * sx, 1.0, MAX_ITEM_SIZE);
            *size = clamp(*size * sx, 1.0, 200.0);
        }
    }
}
