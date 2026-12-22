//! Platform-neutral stabilized ink geometry for FreeInk.
//!
//! 1:1 port of `ink-engine.js`:
//! `geometry_points` -> `detect_corners` -> `one_euro_filter` -> `smooth_points`
//! (zero-phase arc-length Gaussian) -> `simplify_knots` (corner-preserving RDP)
//! -> `width_at` (non-linear pressure curve anchored at p=0.5 -> 1.0x)
//! -> `subdivide_spline` (Centripetal Catmull-Rom) -> `apply_taper`
//! -> `build_ribbons` (seamless round-capped strips).

use serde::{Deserialize, Serialize};

mod ribbon;
mod smooth;

pub use ribbon::width_at;
pub use smooth::{append_sample, detect_corners, geometry_points, smooth_points, visible_samples};

use ribbon::{apply_taper, build_ribbons, subdivide_spline};
use smooth::simplify_knots;

pub const STABILIZATION_MS: f64 = 24.0;
pub const PATH_BATCH_SIZE: usize = 64;
pub const MAX_RIBBON_SAMPLES: usize = 180;

#[inline]
pub fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    x.max(lo).min(hi)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InkTool {
    #[default]
    Pen,
    Pencil,
    Highlighter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SmoothingLevel {
    Off,
    #[default]
    Natural,
    Smooth,
}

#[derive(Debug, Clone, Copy)]
pub struct SmoothingPreset {
    pub sigma: f64,
    pub rdp: f64,
    pub p_sigma: f64,
}

impl SmoothingLevel {
    pub const fn preset(self) -> SmoothingPreset {
        match self {
            SmoothingLevel::Off => SmoothingPreset {
                sigma: 0.0,
                rdp: 0.0,
                p_sigma: 1.5,
            },
            SmoothingLevel::Natural => SmoothingPreset {
                sigma: 2.0,
                rdp: 0.35,
                p_sigma: 4.0,
            },
            SmoothingLevel::Smooth => SmoothingPreset {
                sigma: 3.6,
                rdp: 0.65,
                p_sigma: 6.0,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RawSample {
    pub x: f64,
    pub y: f64,
    #[serde(default = "default_pressure")]
    pub p: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tx: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ty: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub twist: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t: Option<f64>,
}

const fn default_pressure() -> f64 {
    0.5
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl RawSample {
    pub fn new(x: f64, y: f64, p: f64) -> Self {
        Self {
            x,
            y,
            p,
            tx: 0.0,
            ty: 0.0,
            twist: 0.0,
            t: None,
        }
    }

    /// Without the digits that no screen or printer can show, which make notes twice as large.
    pub fn rounded(self) -> Self {
        let round = |v: f64, steps: f64| (v * steps).round() / steps;
        Self {
            x: round(self.x, 1e3),
            y: round(self.y, 1e3),
            p: round(self.p, 1e4),
            ..self
        }
    }

    pub fn with_time(mut self, t: f64) -> Self {
        self.t = Some(t);
        self
    }

    /// A sample at `x`, `y` that is held as if it were `u` of the way from here to `next`.
    pub fn between(&self, next: &Self, u: f64, x: f64, y: f64) -> Self {
        let mix = |a: f64, b: f64| a + (b - a) * u;
        Self {
            x,
            y,
            p: mix(self.p, next.p),
            tx: mix(self.tx, next.tx),
            ty: mix(self.ty, next.ty),
            twist: self.twist,
            t: None,
        }
    }

    pub fn with_tilt(mut self, tx: f64, ty: f64) -> Self {
        self.tx = tx;
        self.ty = ty;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrokeStyle {
    #[serde(default)]
    pub tool: InkTool,
    #[serde(default = "default_width")]
    pub width: f64,
    #[serde(default)]
    pub smoothing: SmoothingLevel,
    /// Length of the ink that was cut away before the start and after the end. A cut end is
    /// straight, and it gets thin only as far as the whole stroke did there.
    #[serde(default)]
    pub cut: [f64; 2],
}

const fn default_width() -> f64 {
    3.0
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            tool: InkTool::Pen,
            width: 3.0,
            smoothing: SmoothingLevel::Natural,
            cut: [0.0; 2],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point2 {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplinePoint {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub corner: bool,
    /// Place among the points it was made from: 2.5 is halfway between 2 and 3.
    pub at: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ribbon {
    Dot {
        x: f64,
        y: f64,
        r: f64,
    },
    Strip {
        points: Vec<SplinePoint>,
        radii: Vec<f64>,
        left: Vec<Point2>,
        right: Vec<Point2>,
        end_left_angle: f64,
        end_right_angle: f64,
        start_right_angle: f64,
        start_left_angle: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StrokeOutline {
    pub points: Vec<SplinePoint>,
    pub left: Vec<Point2>,
    pub right: Vec<Point2>,
    pub radii: Vec<f64>,
    pub ribbons: Vec<Ribbon>,
}

/// The points a stroke is drawn through and which of them are corners.
fn knots(raw: &[RawSample], style: &StrokeStyle) -> (Vec<RawSample>, Vec<bool>) {
    let smoothed = smooth_points(raw, style.smoothing);
    let corners = detect_corners(&smoothed);
    simplify_knots(smoothed, corners, style.smoothing.preset().rdp)
}

fn knot_spline(knots: &[RawSample], corners: &[bool], style: &StrokeStyle) -> Vec<SplinePoint> {
    let radii: Vec<f64> = (0..knots.len())
        .map(|i| width_at(knots, i, style) * 0.5)
        .collect();
    subdivide_spline(knots, &radii, corners)
}

/// The middle of the ink as it is drawn, with the distance from there to its edge. As samples
/// without smoothing, it draws the same ink again.
pub fn middle_line(raw: &[RawSample], style: &StrokeStyle) -> Vec<(RawSample, f64)> {
    let (knots, corners) = knots(&geometry_points(raw, style), style);
    let line = knot_spline(&knots, &corners, style).into_iter().map(|p| {
        let a = knots[p.at as usize];
        let b = knots.get(p.at as usize + 1).copied().unwrap_or(a);
        (a.between(&b, p.at.fract(), p.x, p.y), p.r)
    });
    line.collect()
}

/// Build smooth spline ribbons from raw editable stroke samples.
pub fn outline(raw: &[RawSample], style: &StrokeStyle) -> StrokeOutline {
    let geom = geometry_points(raw, style);
    let raw_count = geom.len();
    let (knots, corners) = knots(&geom, style);
    if knots.is_empty() {
        return StrokeOutline::default();
    }
    let mut spline = knot_spline(&knots, &corners, style);
    apply_taper(&mut spline, style, raw_count);
    let mut ribbons = build_ribbons(&spline);
    // Without an angle between its sides, an end is straight.
    if let Some(Ribbon::Strip {
        start_right_angle,
        start_left_angle,
        ..
    }) = ribbons.first_mut().filter(|_| style.cut[0] > 0.0)
    {
        *start_right_angle = *start_left_angle;
    }
    if let Some(Ribbon::Strip {
        end_right_angle,
        end_left_angle,
        ..
    }) = ribbons.last_mut().filter(|_| style.cut[1] > 0.0)
    {
        *end_right_angle = *end_left_angle;
    }

    let mut left = Vec::with_capacity(spline.len());
    let mut right = Vec::with_capacity(spline.len());
    let mut radii = Vec::with_capacity(spline.len());
    for i in 0..spline.len() {
        let pt = spline[i];
        let prev = spline[i.saturating_sub(1)];
        let next = spline[(i + 1).min(spline.len() - 1)];
        let dx = next.x - prev.x;
        let dy = next.y - prev.y;
        let len = dx.hypot(dy).max(1e-12);
        let (nx, ny) = (-dy / len, dx / len);
        left.push(Point2 {
            x: pt.x + nx * pt.r,
            y: pt.y + ny * pt.r,
        });
        right.push(Point2 {
            x: pt.x - nx * pt.r,
            y: pt.y - ny * pt.r,
        });
        radii.push(pt.r);
    }

    StrokeOutline {
        points: spline,
        left,
        right,
        radii,
        ribbons,
    }
}
