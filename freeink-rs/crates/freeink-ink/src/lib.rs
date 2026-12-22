//! Platform-neutral stabilized ink geometry for FreeInk.
//!
//! 1:1 port of `ink-engine.js`:
//! `geometry_points` -> `detect_corners` -> `one_euro_filter` -> `smooth_points`
//! (zero-phase arc-length Gaussian) -> `simplify_knots` (corner-preserving RDP)
//! -> `width_at` (non-linear pressure curve anchored at p=0.5 -> 1.0x)
//! -> `subdivide_spline` (Centripetal Catmull-Rom) -> `apply_taper`
//! -> `build_ribbons` (seamless round-capped strips).

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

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
    #[serde(default)]
    pub tx: f64,
    #[serde(default)]
    pub ty: f64,
    #[serde(default)]
    pub twist: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t: Option<f64>,
}

const fn default_pressure() -> f64 {
    0.5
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

/// Space geometry points in page units rather than raw input event counts.
pub fn geometry_points(raw: &[RawSample], style: &StrokeStyle) -> Vec<RawSample> {
    let base_w = if style.width.is_finite() && style.width > 0.0 {
        style.width
    } else {
        3.0
    };
    let spacing = clamp(base_w * 0.2, 0.35, 1.25);
    let mut points: Vec<RawSample> = Vec::new();
    let mut tip: Option<RawSample> = None;

    for sample in raw {
        if !sample.x.is_finite() || !sample.y.is_finite() {
            continue;
        }
        tip = Some(*sample);
        if let Some(last) = points.last_mut() {
            if (sample.x - last.x).hypot(sample.y - last.y) >= spacing {
                points.push(*sample);
            } else if sample.p > last.p {
                // Pressure-only samples at rest retain the widest impression.
                last.p = sample.p;
            }
        } else {
            points.push(*sample);
        }
    }

    if let (Some(last), Some(tip)) = (points.last(), tip) {
        if tip.x != last.x || tip.y != last.y {
            points.push(tip);
        }
    }
    points
}

pub fn append_sample(points: &mut Vec<RawSample>, point: RawSample) -> bool {
    if !point.x.is_finite() || !point.y.is_finite() {
        return false;
    }
    if let Some(prev) = points.last() {
        if point.x == prev.x
            && point.y == prev.y
            && point.p == prev.p
            && point.tx == prev.tx
            && point.ty == prev.ty
            && point.twist == prev.twist
        {
            return false;
        }
    }
    points.push(point);
    true
}

/// Display an interpolated delayed tip when trailing stabilization delay is active.
pub fn visible_samples(points: &[RawSample], now: f64, delay: f64) -> Vec<RawSample> {
    if points.is_empty() {
        return Vec::new();
    }
    if delay == 0.0 {
        return points.to_vec();
    }
    let end = now - delay;
    if end < points[0].t.unwrap_or(0.0) {
        return vec![points[0]];
    }
    let mut i = 0;
    while i < points.len() && points[i].t.unwrap_or(0.0) <= end {
        i += 1;
    }
    if i >= points.len() {
        return points.to_vec();
    }
    let mut result = points[..i].to_vec();
    let a = points[i - 1];
    let b = points[i];
    let ta = a.t.unwrap_or(0.0);
    let tb = b.t.unwrap_or(0.0);
    let span = tb - ta;
    if span > 0.0 {
        let w = clamp((end - ta) / span, 0.0, 1.0);
        if w > 0.0 && w < 1.0 {
            result.push(RawSample {
                x: a.x + (b.x - a.x) * w,
                y: a.y + (b.y - a.y) * w,
                p: a.p + (b.p - a.p) * w,
                tx: a.tx + (b.tx - a.tx) * w,
                ty: a.ty + (b.ty - a.ty) * w,
                twist: a.twist + (b.twist - a.twist) * w,
                t: Some(end),
            });
        }
    }
    result
}

/// Detect genuine sharp corners over a >= 5px chord so 1px staircases smooth out
/// while deliberate corners (V, M, A, cusps) stay crisp.
pub fn detect_corners(points: &[RawSample]) -> Vec<bool> {
    let n = points.len();
    let mut corners = vec![false; n];
    if n < 3 {
        return corners;
    }
    for i in 1..(n - 1) {
        let p = points[i];
        let prev = points[i - 1];
        let next = points[i + 1];
        let ab = (p.x - prev.x).hypot(p.y - prev.y);
        let bc = (next.x - p.x).hypot(next.y - p.y);
        if ab > 0.2 && bc > 0.2 {
            let local_dot =
                ((p.x - prev.x) * (next.x - p.x) + (p.y - prev.y) * (next.y - p.y)) / (ab * bc);
            if local_dot < -0.5 {
                corners[i] = true;
                continue;
            }
        }
        let mut b = i - 1;
        while b > 0 && (p.x - points[b].x).hypot(p.y - points[b].y) < 5.0 {
            b -= 1;
        }
        let mut f = i + 1;
        while f < n - 1 && (points[f].x - p.x).hypot(points[f].y - p.y) < 5.0 {
            f += 1;
        }
        let l1 = (p.x - points[b].x).hypot(p.y - points[b].y);
        let l2 = (points[f].x - p.x).hypot(points[f].y - p.y);
        if l1 > 1e-4 && l2 > 1e-4 {
            let dot = ((p.x - points[b].x) * (points[f].x - p.x)
                + (p.y - points[b].y) * (points[f].y - p.y))
                / (l1 * l2);
            if dot < 0.32 {
                corners[i] = true;
            }
        }
    }
    corners
}

fn one_euro_alpha(cutoff: f64, dt: f64) -> f64 {
    let tau = 1.0 / (2.0 * PI * cutoff);
    1.0 / (1.0 + tau / dt)
}

/// Speed-adaptive One-Euro Filter for live timestamped input.
fn one_euro_filter(points: &[RawSample], corners: &[bool]) -> Vec<RawSample> {
    if points.len() < 4 {
        return points.to_vec();
    }
    let mut has_time = true;
    for i in 1..points.len() {
        match (points[i].t, points[i - 1].t) {
            (Some(t1), Some(t0)) if t1.is_finite() && t0.is_finite() && t1 > t0 => {}
            _ => {
                has_time = false;
                break;
            }
        }
    }
    if !has_time {
        return points.to_vec();
    }
    let min_cutoff = 1.6;
    let beta = 0.012;
    let d_cutoff = 1.0;
    let mut out = points.to_vec();
    let mut x_hat = out[0].x;
    let mut y_hat = out[0].y;
    let mut dx_hat = 0.0;
    let mut dy_hat = 0.0;
    let last = out.len() - 1;
    for i in 1..last {
        if corners[i] {
            x_hat = out[i].x;
            y_hat = out[i].y;
            dx_hat = 0.0;
            dy_hat = 0.0;
            continue;
        }
        let dt = clamp(
            (out[i].t.unwrap_or(0.0) - out[i - 1].t.unwrap_or(0.0)) / 1000.0,
            0.001,
            0.1,
        );
        let a_d = one_euro_alpha(d_cutoff, dt);
        let dx = (out[i].x - x_hat) / dt;
        let dy = (out[i].y - y_hat) / dt;
        dx_hat = a_d * dx + (1.0 - a_d) * dx_hat;
        dy_hat = a_d * dy + (1.0 - a_d) * dy_hat;
        let speed = dx_hat.hypot(dy_hat);
        let a = one_euro_alpha(min_cutoff + beta * speed, dt);
        x_hat = a * out[i].x + (1.0 - a) * x_hat;
        y_hat = a * out[i].y + (1.0 - a) * y_hat;
        out[i].x = x_hat;
        out[i].y = y_hat;
    }
    out
}

/// Zero-phase arc-length Gaussian smoothing that never bleeds across corners.
pub fn smooth_points(points: &[RawSample], level: SmoothingLevel) -> Vec<RawSample> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let preset = level.preset();
    let corners = detect_corners(points);
    let src = if preset.sigma > 0.0 {
        one_euro_filter(points, &corners)
    } else {
        points.to_vec()
    };
    let n = src.len();
    let mut s = vec![0.0; n];
    for i in 1..n {
        s[i] = s[i - 1] + (src[i].x - src[i - 1].x).hypot(src[i].y - src[i - 1].y);
    }
    let mut seg_w = vec![0.0; n];
    for i in 0..n {
        let dl = if i > 0 { s[i] - s[i - 1] } else { 0.0 };
        let dr = if i < n - 1 { s[i + 1] - s[i] } else { 0.0 };
        seg_w[i] = (0.5 * (dl + dr)).max(0.2);
    }
    let mut out = src.clone();
    let sigma = preset.sigma;
    let p_sigma = preset.p_sigma;

    for i in 1..(n - 1) {
        if sigma > 0.0 && !corners[i] {
            let max_adj = (s[i] - s[i - 1]).max(s[i + 1] - s[i]);
            let pull = if max_adj >= 14.0 {
                0.0
            } else if max_adj <= 8.0 {
                1.0
            } else {
                (14.0 - max_adj) / 6.0
            };
            if pull > 0.0 {
                let reach = sigma * 3.0;
                let inv2s2 = 0.5 / (sigma * sigma);
                let (mut wx, mut wy, mut w_sum) = (0.0, 0.0, 0.0);
                for j in (0..=i).rev() {
                    let ds = s[i] - s[j];
                    if ds > reach {
                        break;
                    }
                    let w = (-ds * ds * inv2s2).exp() * seg_w[j];
                    wx += src[j].x * w;
                    wy += src[j].y * w;
                    w_sum += w;
                    if j < i && corners[j] {
                        break;
                    }
                }
                for j in (i + 1)..n {
                    let ds = s[j] - s[i];
                    if ds > reach {
                        break;
                    }
                    let w = (-ds * ds * inv2s2).exp() * seg_w[j];
                    wx += src[j].x * w;
                    wy += src[j].y * w;
                    w_sum += w;
                    if corners[j] {
                        break;
                    }
                }
                if w_sum > 0.0 {
                    out[i].x = src[i].x * (1.0 - pull) + (wx / w_sum) * pull;
                    out[i].y = src[i].y * (1.0 - pull) + (wy / w_sum) * pull;
                }
            }
        }
        if p_sigma > 0.0 {
            let reach = p_sigma * 3.0;
            let inv2s2 = 0.5 / (p_sigma * p_sigma);
            let (mut wp, mut wtx, mut wty, mut w_sum) = (0.0, 0.0, 0.0, 0.0);
            for j in (0..=i).rev() {
                let ds = s[i] - s[j];
                if ds > reach {
                    break;
                }
                let w = (-ds * ds * inv2s2).exp() * seg_w[j];
                wp += src[j].p * w;
                wtx += src[j].tx * w;
                wty += src[j].ty * w;
                w_sum += w;
            }
            for j in (i + 1)..n {
                let ds = s[j] - s[i];
                if ds > reach {
                    break;
                }
                let w = (-ds * ds * inv2s2).exp() * seg_w[j];
                wp += src[j].p * w;
                wtx += src[j].tx * w;
                wty += src[j].ty * w;
                w_sum += w;
            }
            if w_sum > 0.0 {
                out[i].p = clamp(wp / w_sum, 0.03, 1.0);
                out[i].tx = wtx / w_sum;
                out[i].ty = wty / w_sum;
            }
        }
    }
    out
}

fn point_line_dist(p: RawSample, a: RawSample, b: RawSample) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-8 {
        return (p.x - a.x).hypot(p.y - a.y);
    }
    let t = clamp(((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq, 0.0, 1.0);
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// Drop redundant knots, scanning forward so a knot never changes once the pen has moved
/// on. A whole-stroke simplifier would re-pick old knots and make drawn ink twitch.
fn simplify_knots(
    points: Vec<RawSample>,
    corners: Vec<bool>,
    epsilon: f64,
) -> (Vec<RawSample>, Vec<bool>) {
    const MAX_SPAN: usize = 32;
    const MAX_PRESSURE_ERROR: f64 = 0.06;
    let n = points.len();
    if epsilon <= 0.0 || n <= 4 {
        return (points, corners);
    }
    let mut kept = vec![0usize];
    let mut start = 0;
    for end in 2..n {
        let (a, b) = (points[start], points[end]);
        let chord = (b.x - a.x).hypot(b.y - a.y).max(1e-9);
        let split = corners[end - 1]
            || end - start > MAX_SPAN
            || points[start + 1..end].iter().any(|p| {
                let u = ((p.x - a.x).hypot(p.y - a.y) / chord).min(1.0);
                point_line_dist(*p, a, b) > epsilon
                    || (p.p - (a.p + (b.p - a.p) * u)).abs() > MAX_PRESSURE_ERROR
            });
        if split {
            start = end - 1;
            kept.push(start);
        }
    }
    kept.push(n - 1);
    kept.iter().map(|&i| (points[i], corners[i])).unzip()
}

/// Expressive non-linear pressure + tilt width mapping anchored at p=0.5 -> 1.0x.
pub fn width_at(points: &[RawSample], index: usize, style: &StrokeStyle) -> f64 {
    let pt = points[index];
    let base = if style.width.is_finite() && style.width > 0.0 {
        style.width
    } else {
        3.0
    };
    let pressure = clamp(if pt.p.is_finite() { pt.p } else { 0.5 }, 0.03, 1.0);
    if style.tool == InkTool::Highlighter {
        return base * 5.0;
    }
    let p_factor = match style.tool {
        InkTool::Pencil => {
            if pressure <= 0.5 {
                0.28 + 0.72 * (pressure / 0.5).powf(0.85)
            } else {
                1.0 + 0.58 * ((pressure - 0.5) / 0.5).powf(0.9)
            }
        }
        _ => {
            if pressure <= 0.5 {
                0.22 + 0.78 * (pressure / 0.5).powf(0.8)
            } else {
                1.0 + 0.55 * ((pressure - 0.5) / 0.5).powf(0.9)
            }
        }
    };
    let tx = clamp(pt.tx, -90.0, 90.0);
    let ty = clamp(pt.ty, -90.0, 90.0);
    let magnitude = clamp(tx.hypot(ty) / 90.0, 0.0, 1.0);
    let mut cross = 0.0;
    if magnitude > 0.001 && points.len() > 1 {
        let before = points[index.saturating_sub(1)];
        let after = points[(index + 1).min(points.len() - 1)];
        let angle = (after.y - before.y).atan2(after.x - before.x);
        cross = (angle - ty.atan2(tx)).sin().abs();
    }
    let tilt_factor = 1.0
        + if style.tool == InkTool::Pencil {
            0.58
        } else {
            0.28
        } * magnitude
            * cross;
    clamp(base * p_factor * tilt_factor, base * 0.16, base * 2.2)
}

fn catmull_rom(p0: Point2, p1: Point2, p2: Point2, p3: Point2, u: f64) -> Point2 {
    let d01 = (p1.x - p0.x).hypot(p1.y - p0.y).max(1e-4).sqrt();
    let d12 = (p2.x - p1.x).hypot(p2.y - p1.y).max(1e-4).sqrt();
    let d23 = (p3.x - p2.x).hypot(p3.y - p2.y).max(1e-4).sqrt();
    let t1 = d01;
    let t2 = t1 + d12;
    let t3 = t2 + d23;
    let t = t1 + u * d12;
    let lerp = |a: Point2, b: Point2, ta: f64, tb: f64| -> Point2 {
        let s = tb - ta;
        if s < 1e-6 {
            return a;
        }
        let f = (t - ta) / s;
        Point2 {
            x: a.x + (b.x - a.x) * f,
            y: a.y + (b.y - a.y) * f,
        }
    };
    let a1 = lerp(p0, p1, 0.0, t1);
    let a2 = lerp(p1, p2, t1, t2);
    let a3 = lerp(p2, p3, t2, t3);
    let b1 = lerp(a1, a2, 0.0, t2);
    let b2 = lerp(a2, a3, t1, t3);
    lerp(b1, b2, t1, t2)
}

fn subdivide_spline(points: &[RawSample], radii: &[f64], corners: &[bool]) -> Vec<SplinePoint> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut out = vec![SplinePoint {
        x: points[0].x,
        y: points[0].y,
        r: radii[0],
        corner: false,
        at: 0.0,
    }];
    if points.len() == 1 {
        return out;
    }
    let last = points.len() - 1;
    for i in 0..last {
        let p1 = Point2 {
            x: points[i].x,
            y: points[i].y,
        };
        let p2 = Point2 {
            x: points[i + 1].x,
            y: points[i + 1].y,
        };
        let r1 = radii[i];
        let r2 = radii[i + 1];
        let len = (p2.x - p1.x).hypot(p2.y - p1.y);
        if len < 1e-4 {
            continue;
        }
        let p0 = if i == 0 || corners[i] {
            Point2 {
                x: 2.0 * p1.x - p2.x,
                y: 2.0 * p1.y - p2.y,
            }
        } else {
            Point2 {
                x: points[i - 1].x,
                y: points[i - 1].y,
            }
        };
        let p3 = if i + 1 == last || corners[i + 1] {
            Point2 {
                x: 2.0 * p2.x - p1.x,
                y: 2.0 * p2.y - p1.y,
            }
        } else {
            Point2 {
                x: points[i + 2].x,
                y: points[i + 2].y,
            }
        };
        let mid = catmull_rom(p0, p1, p2, p3, 0.5);
        let dev = (mid.x - (p1.x + p2.x) * 0.5).hypot(mid.y - (p1.y + p2.y) * 0.5);
        let dr = (r2 - r1).abs();
        let steps = if dev < 0.08 && dr < 0.15 {
            1usize
        } else {
            let a = (len / 2.2).ceil();
            let b = ((dev / 0.06).sqrt() * 2.0).ceil();
            let c = (dr / 0.35).ceil();
            clamp(a.max(b).max(c), 2.0, 16.0) as usize
        };
        for s in 1..=steps {
            let u = s as f64 / steps as f64;
            let pt = if s == steps {
                p2
            } else {
                catmull_rom(p0, p1, p2, p3, u)
            };
            out.push(SplinePoint {
                x: pt.x,
                y: pt.y,
                r: r1 + (r2 - r1) * u,
                corner: s == steps && corners[i + 1],
                at: i as f64 + u,
            });
        }
    }
    out
}

fn apply_taper(spline: &mut [SplinePoint], style: &StrokeStyle, raw_count: usize) {
    let whole = style.cut == [0.0; 2];
    if style.tool == InkTool::Highlighter || (whole && (raw_count < 3 || spline.len() < 4)) {
        return;
    }
    let n = spline.len();
    let mut s = vec![style.cut[0]; n];
    for i in 1..n {
        s[i] = s[i - 1] + (spline[i].x - spline[i - 1].x).hypot(spline[i].y - spline[i - 1].y);
    }
    let total = s[n - 1] + style.cut[1];
    if total < 16.0 {
        return;
    }
    let base = if style.width.is_finite() && style.width > 0.0 {
        style.width
    } else {
        3.0
    };
    let taper_in = (total * 0.10).min(base * 2.2);
    let taper_out = (total * 0.16).min(base * 3.8);
    let min_end = if style.tool == InkTool::Pen {
        0.38
    } else {
        0.55
    };
    let floor_r = (base * 0.12).max(0.25);
    let ease = |u: f64| {
        let v = 1.0 - clamp(u, 0.0, 1.0);
        1.0 - v * v * v
    };
    for i in 0..n {
        let in_mul = if style.tool == InkTool::Pen && taper_in > 0.0 && s[i] < taper_in {
            0.62 + 0.38 * ease(s[i] / taper_in)
        } else {
            1.0
        };
        let dist_end = total - s[i];
        let out_mul = if taper_out > 0.0 && dist_end < taper_out {
            min_end + (1.0 - min_end) * ease(dist_end / taper_out)
        } else {
            1.0
        };
        spline[i].r = (spline[i].r * in_mul.min(out_mul)).max(floor_r);
    }
}

fn make_ribbon(run: &[SplinePoint]) -> Ribbon {
    let mut clean: Vec<SplinePoint> = vec![run[0]];
    for i in 1..run.len() {
        let cur = run[i];
        let prev = *clean.last().unwrap();
        let dist = (cur.x - prev.x).hypot(cur.y - prev.y);
        if i < run.len() - 1 && dist + cur.r <= prev.r + 1e-4 {
            continue;
        }
        if dist < 1e-4 {
            if cur.r > prev.r {
                clean.last_mut().unwrap().r = cur.r;
            }
            continue;
        }
        clean.push(cur);
    }
    if clean.len() == 1 {
        return Ribbon::Dot {
            x: clean[0].x,
            y: clean[0].y,
            r: clean[0].r,
        };
    }
    let m = clean.len();
    let mut left = Vec::with_capacity(m);
    let mut right = Vec::with_capacity(m);
    let mut radii = Vec::with_capacity(m);
    for i in 0..m {
        let pt = clean[i];
        let prev = clean[i.saturating_sub(1)];
        let next = clean[(i + 1).min(m - 1)];
        let dx = next.x - prev.x;
        let dy = next.y - prev.y;
        let span = dx.hypot(dy).max(1e-12);
        let (tx, ty) = (dx / span, dy / span);
        let (nx, ny) = (-ty, tx);
        let dr_ds = clamp((next.r - prev.r) / span, -0.85, 0.85);
        let sin_a = -dr_ds;
        let cos_a = (1.0 - dr_ds * dr_ds).max(0.05).sqrt();
        left.push(Point2 {
            x: pt.x + pt.r * (sin_a * tx + cos_a * nx),
            y: pt.y + pt.r * (sin_a * ty + cos_a * ny),
        });
        right.push(Point2 {
            x: pt.x + pt.r * (sin_a * tx - cos_a * nx),
            y: pt.y + pt.r * (sin_a * ty - cos_a * ny),
        });
        radii.push(pt.r);
    }
    let start = clean[0];
    let end = clean[m - 1];
    Ribbon::Strip {
        end_left_angle: (left[m - 1].y - end.y).atan2(left[m - 1].x - end.x),
        end_right_angle: (right[m - 1].y - end.y).atan2(right[m - 1].x - end.x),
        start_right_angle: (right[0].y - start.y).atan2(right[0].x - start.x),
        start_left_angle: (left[0].y - start.y).atan2(left[0].x - start.x),
        points: clean,
        radii,
        left,
        right,
    }
}

fn build_ribbons(samples: &[SplinePoint]) -> Vec<Ribbon> {
    if samples.is_empty() {
        return Vec::new();
    }
    if samples.len() == 1 {
        return vec![Ribbon::Dot {
            x: samples[0].x,
            y: samples[0].y,
            r: samples[0].r,
        }];
    }
    let mut ribbons = Vec::new();
    let mut run = vec![samples[0]];
    for i in 1..samples.len() {
        let cur = samples[i];
        run.push(cur);
        let mut split = cur.corner || run.len() >= MAX_RIBBON_SAMPLES;
        if !split && i < samples.len() - 1 {
            let prev = samples[i - 1];
            let next = samples[i + 1];
            let l1 = (cur.x - prev.x).hypot(cur.y - prev.y);
            let l2 = (next.x - cur.x).hypot(next.y - cur.y);
            if l1 > 1e-4 && l2 > 1e-4 {
                let dot = clamp(
                    ((cur.x - prev.x) * (next.x - cur.x) + (cur.y - prev.y) * (next.y - cur.y))
                        / (l1 * l2),
                    -1.0,
                    1.0,
                );
                if dot < 0.2 || cur.r * dot.acos() > 0.7 * l1.min(l2) {
                    split = true;
                }
            }
        }
        if split && i < samples.len() - 1 {
            ribbons.push(make_ribbon(&run));
            run = vec![cur];
        }
    }
    if !run.is_empty() {
        ribbons.push(make_ribbon(&run));
    }
    ribbons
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
