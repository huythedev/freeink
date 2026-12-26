//! Takes the shake out of a stroke and keeps its corners.

use super::{clamp, dist, RawSample, SmoothingLevel, StrokeStyle};

/// Space geometry points in page units rather than raw input event counts.
pub fn geometry_points(raw: &[RawSample], style: &StrokeStyle) -> Vec<RawSample> {
    let base_w = if style.width.is_finite() && style.width > 0.0 {
        style.width
    } else {
        3.0
    };
    let spacing = clamp(base_w * 0.2, 0.35, 1.25);
    let spacing_sq = spacing * spacing;
    let mut points: Vec<RawSample> = Vec::with_capacity(raw.len());
    let mut tip: Option<RawSample> = None;

    for sample in raw {
        if !sample.x.is_finite() || !sample.y.is_finite() {
            continue;
        }
        tip = Some(*sample);
        if let Some(last) = points.last_mut() {
            let dx = sample.x - last.x;
            let dy = sample.y - last.y;
            if dx * dx + dy * dy >= spacing_sq {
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

/// Detect genuine sharp corners over a >= 5px chord so 1px staircases smooth out
/// while deliberate corners (V, M, A, cusps) stay crisp.
pub fn detect_corners(points: &[RawSample]) -> Vec<bool> {
    let n = points.len();
    let mut corners = vec![false; n];
    if n < 3 {
        return corners;
    }
    // Filling in a dot stays inside the chord for good: without an end this takes n * n steps.
    const FAR: usize = 64;
    for i in 1..(n - 1) {
        let p = points[i];
        let prev = points[i - 1];
        let next = points[i + 1];
        let ab = dist(p.x - prev.x, p.y - prev.y);
        let bc = dist(next.x - p.x, next.y - p.y);
        if ab > 0.2 && bc > 0.2 {
            let local_dot =
                ((p.x - prev.x) * (next.x - p.x) + (p.y - prev.y) * (next.y - p.y)) / (ab * bc);
            if local_dot < -0.5 {
                corners[i] = true;
                continue;
            }
        }
        let mut b = i - 1;
        while b > 0 && i - b < FAR {
            let (dx, dy) = (p.x - points[b].x, p.y - points[b].y);
            if dx * dx + dy * dy >= 25.0 {
                break;
            }
            b -= 1;
        }
        let mut f = i + 1;
        while f < n - 1 && f - i < FAR {
            let (dx, dy) = (points[f].x - p.x, points[f].y - p.y);
            if dx * dx + dy * dy >= 25.0 {
                break;
            }
            f += 1;
        }
        let l1 = dist(p.x - points[b].x, p.y - points[b].y);
        let l2 = dist(points[f].x - p.x, points[f].y - p.y);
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

/// Zero-phase arc-length Gaussian smoothing that never bleeds across corners.
pub fn smooth_points(points: &[RawSample], level: SmoothingLevel) -> Vec<RawSample> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let preset = level.preset();
    let corners = if preset.sigma > 0.0 {
        detect_corners(points)
    } else {
        Vec::new()
    };
    let src = points;
    let n = src.len();
    let mut s = vec![0.0; n];
    for i in 1..n {
        s[i] = s[i - 1] + dist(src[i].x - src[i - 1].x, src[i].y - src[i - 1].y);
    }
    let mut seg_w = vec![0.0; n];
    for i in 0..n {
        let dl = if i > 0 { s[i] - s[i - 1] } else { 0.0 };
        let dr = if i < n - 1 { s[i + 1] - s[i] } else { 0.0 };
        seg_w[i] = (0.5 * (dl + dr)).max(0.2);
    }
    let mut out = src.to_vec();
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
                wtx += f64::from(src[j].tx) * w;
                wty += f64::from(src[j].ty) * w;
                w_sum += w;
            }
            for j in (i + 1)..n {
                let ds = s[j] - s[i];
                if ds > reach {
                    break;
                }
                let w = (-ds * ds * inv2s2).exp() * seg_w[j];
                wp += src[j].p * w;
                wtx += f64::from(src[j].tx) * w;
                wty += f64::from(src[j].ty) * w;
                w_sum += w;
            }
            if w_sum > 0.0 {
                out[i].p = clamp(wp / w_sum, 0.03, 1.0);
                out[i].tx = (wtx / w_sum) as f32;
                out[i].ty = (wty / w_sum) as f32;
            }
        }
    }
    out
}

fn point_line_dist_sq(p: RawSample, a: RawSample, b: RawSample) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 1e-8 {
        let (ex, ey) = (p.x - a.x, p.y - a.y);
        return ex * ex + ey * ey;
    }
    let t = clamp(((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq, 0.0, 1.0);
    let (ex, ey) = (p.x - (a.x + t * dx), p.y - (a.y + t * dy));
    ex * ex + ey * ey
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
    let eps_sq = epsilon * epsilon;
    let mut kept = Vec::with_capacity(n / 2 + 2);
    kept.push(0usize);
    let mut start = 0;
    for end in 2..n {
        let (a, b) = (points[start], points[end]);
        let chord = dist(b.x - a.x, b.y - a.y).max(1e-9);
        let split = corners[end - 1]
            || end - start > MAX_SPAN
            || points[start + 1..end].iter().any(|p| {
                let u = (dist(p.x - a.x, p.y - a.y) / chord).min(1.0);
                point_line_dist_sq(*p, a, b) > eps_sq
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
