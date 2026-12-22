//! Takes the shake out of a stroke and keeps its corners.

use super::{clamp, RawSample, SmoothingLevel, StrokeStyle};
use std::f64::consts::PI;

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
pub(crate) fn simplify_knots(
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
