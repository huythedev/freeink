//! Turns the points of a stroke into its shape: width, curve and rounded ends.

use super::{
    clamp, dist, InkTool, Point2, RawSample, Ribbon, SplinePoint, StrokeStyle, MAX_RIBBON_SAMPLES,
};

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
    let tx = clamp(pt.tx.into(), -90.0, 90.0);
    let ty = clamp(pt.ty.into(), -90.0, 90.0);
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

/// The curve from `p1` to `p2`, by the way from 0 to 1.
fn catmull_rom(p0: Point2, p1: Point2, p2: Point2, p3: Point2) -> impl Fn(f64) -> Point2 {
    let d01 = dist(p1.x - p0.x, p1.y - p0.y).max(1e-4).sqrt();
    let d12 = dist(p2.x - p1.x, p2.y - p1.y).max(1e-4).sqrt();
    let d23 = dist(p3.x - p2.x, p3.y - p2.y).max(1e-4).sqrt();
    let t1 = d01;
    let t2 = t1 + d12;
    let t3 = t2 + d23;
    move |u| {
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
}

pub(crate) fn subdivide_spline(
    points: &[RawSample],
    radii: &[f64],
    corners: &[bool],
) -> Vec<SplinePoint> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(points.len() * 2);
    out.push(SplinePoint {
        x: points[0].x,
        y: points[0].y,
        r: radii[0],
        corner: false,
        at: 0.0,
    });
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
        let len = dist(p2.x - p1.x, p2.y - p1.y);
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
        let curve = catmull_rom(p0, p1, p2, p3);
        let mid = curve(0.5);
        let dev = dist(mid.x - (p1.x + p2.x) * 0.5, mid.y - (p1.y + p2.y) * 0.5);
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
            let pt = if s == steps { p2 } else { curve(u) };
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

pub(crate) fn apply_taper(spline: &mut [SplinePoint], style: &StrokeStyle, raw_count: usize) {
    let whole = style.cut == [0.0; 2];
    if style.tool == InkTool::Highlighter || (whole && (raw_count < 3 || spline.len() < 4)) {
        return;
    }
    let n = spline.len();
    let mut s = vec![style.cut[0]; n];
    for i in 1..n {
        s[i] = s[i - 1] + dist(spline[i].x - spline[i - 1].x, spline[i].y - spline[i - 1].y);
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
    let mut clean: Vec<SplinePoint> = Vec::with_capacity(run.len());
    clean.push(run[0]);
    for i in 1..run.len() {
        let cur = run[i];
        let prev = *clean.last().unwrap();
        let d = dist(cur.x - prev.x, cur.y - prev.y);
        if i < run.len() - 1 && d + cur.r <= prev.r + 1e-4 {
            continue;
        }
        if d < 1e-4 {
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
    for i in 0..m {
        let pt = clean[i];
        let prev = clean[i.saturating_sub(1)];
        let next = clean[(i + 1).min(m - 1)];
        let dx = next.x - prev.x;
        let dy = next.y - prev.y;
        let span = dist(dx, dy).max(1e-12);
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
    }
    let start = clean[0];
    let end = clean[m - 1];
    Ribbon::Strip {
        end_left_angle: (left[m - 1].y - end.y).atan2(left[m - 1].x - end.x),
        end_right_angle: (right[m - 1].y - end.y).atan2(right[m - 1].x - end.x),
        start_right_angle: (right[0].y - start.y).atan2(right[0].x - start.x),
        start_left_angle: (left[0].y - start.y).atan2(left[0].x - start.x),
        start,
        end,
        left,
        right,
    }
}

pub(crate) fn build_ribbons(samples: &[SplinePoint]) -> Vec<Ribbon> {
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
    let mut run = Vec::with_capacity(samples.len().min(MAX_RIBBON_SAMPLES));
    run.push(samples[0]);
    for i in 1..samples.len() {
        let cur = samples[i];
        run.push(cur);
        let mut split = cur.corner || run.len() >= MAX_RIBBON_SAMPLES;
        if !split && i < samples.len() - 1 {
            let prev = samples[i - 1];
            let next = samples[i + 1];
            let l1 = dist(cur.x - prev.x, cur.y - prev.y);
            let l2 = dist(next.x - cur.x, next.y - cur.y);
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
            run.clear();
            run.push(cur);
        }
    }
    if !run.is_empty() {
        ribbons.push(make_ribbon(&run));
    }
    ribbons
}
