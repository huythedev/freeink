use crate::model::{ErasureMask, PAGE_H, PAGE_W};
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
    fn is_corner(self) -> bool {
        matches!(self, Self::Nw | Self::Ne | Self::Se | Self::Sw)
    }
}

pub fn same_box(a: BoxRect, b: BoxRect) -> bool {
    (a.x - b.x).abs() < 1e-5
        && (a.y - b.y).abs() < 1e-5
        && (a.w - b.w).abs() < 1e-5
        && (a.h - b.h).abs() < 1e-5
}

pub fn move_box(b: BoxRect, dx: f64, dy: f64, width: f64, height: f64) -> BoxRect {
    BoxRect {
        x: clamp(b.x + dx, 0.0, (width - b.w).max(0.0)),
        y: clamp(b.y + dy, 0.0, (height - b.h).max(0.0)),
        w: b.w,
        h: b.h,
    }
}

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
        let scale = clamp(desired, (min_w / b.w).max(min_h / b.h), max_x.min(max_y));
        let w = b.w * scale;
        let h = b.h * scale;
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
        clamp(b.x + dx, 0.0, right - min_w)
    } else {
        b.x
    };
    let y = if north {
        clamp(b.y + dy, 0.0, bottom - min_h)
    } else {
        b.y
    };
    let new_right = if east {
        clamp(right + dx, x + min_w, width)
    } else {
        right
    };
    let new_bottom = if south {
        clamp(bottom + dy, y + min_h, height)
    } else {
        bottom
    };
    BoxRect {
        x,
        y,
        w: new_right - x,
        h: new_bottom - y,
    }
}

pub fn place_image(
    size_w: f64,
    size_h: f64,
    view: BoxRect,
    point: Option<(f64, f64)>,
    offset: f64,
) -> BoxRect {
    let scale = (1.0_f64)
        .min(640.0 / size_w)
        .min(750.0 / size_h)
        .min((view.w * 0.85).max(40.0) / size_w)
        .min((view.h * 0.75).max(40.0) / size_h);
    let w = (size_w * scale).max(1.0);
    let h = (size_h * scale).max(1.0);
    let (cx, cy) = point.unwrap_or((view.x + view.w / 2.0, view.y + view.h / 2.0));
    BoxRect {
        x: clamp(cx - w / 2.0 + offset, 0.0, PAGE_W - w),
        y: clamp(cy - h / 2.0 + offset, 0.0, PAGE_H - h),
        w,
        h,
    }
}

pub fn restore_proportions(b: BoxRect, ratio: f64) -> BoxRect {
    let w = b.w.min(PAGE_W).min(PAGE_H / ratio).max(1.0);
    let h = (w * ratio).clamp(1.0, PAGE_H);
    BoxRect {
        x: clamp(b.x + (b.w - w) / 2.0, 0.0, PAGE_W - w),
        y: clamp(b.y + (b.h - h) / 2.0, 0.0, PAGE_H - h),
        w,
        h,
    }
}

pub fn transform_image(current: &mut BoxRect, erasures: &mut [ErasureMask], next: BoxRect) {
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
