//! Unified low-latency pointer input pipeline for FreeInk.
//!
//! Provides mouse/touch velocity-pressure simulation, transient wet-layer
//! stroke prediction, palm rejection, and (on Windows) direct `WM_POINTER`
//! history retrieval at 240Hz+.

use freeink_ink::{append_sample, clamp, InkTool, RawSample};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
pub mod win32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputSource {
    Pen,
    Mouse,
    Touch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerPhase {
    /// In range of the tablet but not touching.
    Hover,
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerEvent {
    pub pointer_id: u32,
    pub source: InputSource,
    pub phase: PointerPhase,
    pub x: f64,
    pub y: f64,
    pub pressure: f64,
    pub tilt_x: f64,
    pub tilt_y: f64,
    pub twist: f64,
    pub eraser_tip: bool,
    pub time_ms: f64,
}

/// Pen samples in physical window pixels, filled by the platform hook (Windows only).
pub type PenQueue = Arc<Mutex<Vec<PointerEvent>>>;

/// EMA velocity-to-pressure curve for mouse/touch so strokes feel organic
/// instead of uniform plastic tubes.
#[derive(Debug, Default)]
pub struct VelocityPressureSim;

impl VelocityPressureSim {
    /// `ms` is the time since `last`.
    pub fn compute(last: Option<&RawSample>, x: f64, y: f64, ms: f64) -> f64 {
        let Some(prev) = last else {
            return 0.48;
        };
        let dt = ms.max(4.0);
        let (dx, dy) = (x - prev.x, y - prev.y);
        let dist = (dx * dx + dy * dy).sqrt();
        let speed = dist / dt;
        let target = clamp(0.60 - speed * 0.14, 0.30, 0.62);
        prev.p * 0.72 + target * 0.28
    }
}

fn write_predicted_wet_points(points: &[RawSample], max_distance: f64, out: &mut Vec<RawSample>) {
    if points.len() < 2 {
        return;
    }
    let b = points[points.len() - 1];
    let a = points[points.len() - 2];
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let step = (dx * dx + dy * dy).sqrt();
    if step < 0.25 || step > max_distance {
        return;
    }
    let scale = (max_distance / step).min(1.0);
    out.push(RawSample {
        x: b.x + dx * 0.55 * scale,
        y: b.y + dy * 0.55 * scale,
        p: b.p,
        tx: b.tx,
        ty: b.ty,
        twist: b.twist,
    });
}

/// Generates 1-2 short transient predicted samples for the wet ink overlay.
/// Predicted points are NEVER persisted into the finalized stroke.
pub fn predict_wet_points(points: &[RawSample], max_distance: f64) -> Vec<RawSample> {
    let mut out = Vec::new();
    write_predicted_wet_points(points, max_distance, &mut out);
    out
}

/// Rejects incidental palm touch while a stylus is actively touching or within
/// the recent grace window.
#[derive(Debug, Default)]
pub struct PalmRejector {
    pen_down: bool,
    last_pen_ms: f64,
    grace_ms: f64,
}

impl PalmRejector {
    pub fn new(grace_ms: f64) -> Self {
        Self {
            pen_down: false,
            last_pen_ms: f64::NEG_INFINITY,
            grace_ms,
        }
    }

    pub fn should_accept(&mut self, ev: &PointerEvent) -> bool {
        match ev.source {
            InputSource::Pen => {
                self.last_pen_ms = ev.time_ms;
                self.pen_down = matches!(ev.phase, PointerPhase::Down | PointerPhase::Move);
                true
            }
            InputSource::Touch => self.accepts_touch(ev.time_ms),
            // Some tablet drivers send mouse clicks along with the pen.
            InputSource::Mouse => ev.time_ms - self.last_pen_ms >= self.grace_ms,
        }
    }

    /// Whether a touch that began then is a finger. A pen that came later makes it a palm.
    pub fn accepts_touch(&self, began_ms: f64) -> bool {
        !self.pen_down && began_ms - self.last_pen_ms >= self.grace_ms
    }
}

/// Collects real samples at full input rate and tracks transient predicted tips.
#[derive(Debug, Default)]
pub struct LiveStrokeBuffer {
    pub points: Vec<RawSample>,
    pub predicted: Vec<RawSample>,
    /// When the last of `points` was there.
    last_ms: f64,
    simulate_velocity: bool,
    /// Off draws every stroke at one width, whatever the pen reports.
    use_pressure: bool,
    /// Draw one straight line from the first sample to the newest one.
    ruler: bool,
}

impl LiveStrokeBuffer {
    pub fn start(tool: InkTool, use_pressure: bool, ruler: bool) -> Self {
        Self {
            points: Vec::new(),
            predicted: Vec::new(),
            last_ms: f64::NEG_INFINITY,
            simulate_velocity: tool != InkTool::Highlighter,
            use_pressure,
            ruler,
        }
    }

    pub fn push(&mut self, ev: &PointerEvent) -> bool {
        // The speed of a mouse says nothing about a ruled line, and a highlighter has one width.
        let even = self.ruler && (ev.source != InputSource::Pen || !self.simulate_velocity);
        let use_pressure = self.use_pressure && !even;
        let mut p = if !use_pressure {
            0.5
        } else if ev.source == InputSource::Pen {
            clamp(
                if ev.pressure.is_finite() {
                    ev.pressure
                } else {
                    0.5
                },
                0.03,
                1.0,
            )
        } else if self.simulate_velocity {
            let since = ev.time_ms - self.last_ms;
            VelocityPressureSim::compute(self.points.last(), ev.x, ev.y, since)
        } else {
            0.5
        };

        let tilt = use_pressure && ev.source == InputSource::Pen;
        let mut tx = if tilt {
            clamp(ev.tilt_x, -90.0, 90.0) as f32
        } else {
            0.0
        };
        let mut ty = if tilt {
            clamp(ev.tilt_y, -90.0, 90.0) as f32
        } else {
            0.0
        };
        let mut twist = if ev.source == InputSource::Pen {
            clamp(ev.twist, 0.0, 360.0) as f32
        } else {
            0.0
        };

        if let Some(last) = self.points.last() {
            // Pen-lift reports 0 pressure after contact ends; preserve last width.
            if ev.phase == PointerPhase::Up && ev.source == InputSource::Pen && ev.pressure == 0.0 {
                p = last.p;
                tx = last.tx;
                ty = last.ty;
                twist = last.twist;
            }
        }

        let added = append_sample(
            &mut self.points,
            RawSample {
                x: ev.x,
                y: ev.y,
                p,
                tx,
                ty,
                twist,
            },
        );
        if added {
            self.last_ms = self.last_ms.max(ev.time_ms);
        }
        self.predicted.clear();
        if ev.phase == PointerPhase::Move && !self.ruler {
            write_predicted_wet_points(&self.points, 24.0, &mut self.predicted);
        }
        added
    }

    /// One straight line to the newest sample, exactly level or upright when it nearly is. Each
    /// place on it keeps the pressure with which the pen last passed there.
    fn ruled(&self) -> Vec<RawSample> {
        let (Some(from), Some(to)) = (self.points.first(), self.points.last()) else {
            return Vec::new();
        };
        let (mut dx, mut dy) = (to.x - from.x, to.y - from.y);
        if dx.abs() < dy.abs() * 0.05 {
            dx = 0.0;
        } else if dy.abs() < dx.abs() * 0.05 {
            dy = 0.0;
        }
        let length = dx.hypot(dy);
        let at = |way: f64, sample: &RawSample| RawSample {
            x: from.x + dx * way / length.max(1e-9),
            y: from.y + dy * way / length.max(1e-9),
            ..*sample
        };
        let mut line = vec![at(length, to)];
        let mut last = length;
        for sample in self.points.iter().rev() {
            let way = ((sample.x - from.x) * dx + (sample.y - from.y) * dy) / length.max(1e-9);
            if way <= 0.0 {
                if length > 0.0 {
                    line.push(at(0.0, sample));
                }
                break;
            }
            // Closer ones would make steps in the width.
            if way < last - 1.0 {
                line.push(at(way, sample));
                last = way;
            }
        }
        line.reverse();
        let force = |s: &RawSample| (s.p, s.tx, s.ty);
        if line.iter().all(|s| force(s) == force(to)) {
            let ends = 1..line.len().max(2) - 1;
            line.drain(ends);
        }
        line
    }

    /// Samples to draw while the pen is down.
    pub fn wet_points(&self) -> Vec<RawSample> {
        if self.ruler {
            return self.ruled();
        }
        let mut points = Vec::with_capacity(self.points.len() + self.predicted.len());
        points.extend_from_slice(&self.points);
        points.extend_from_slice(&self.predicted);
        points
    }

    /// The stroke to keep, with no spare capacity.
    pub fn finalize(self) -> Vec<RawSample> {
        let mut pts = if self.ruler {
            self.ruled()
        } else if self.points.len() == self.points.capacity() {
            self.points
        } else {
            return self.points.iter().map(|s| s.rounded()).collect();
        };
        for s in &mut pts {
            *s = s.rounded();
        }
        if pts.len() == pts.capacity() {
            pts
        } else {
            pts.into_boxed_slice().into_vec()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the ruler makes of samples with a place and a pressure.
    fn ruled(source: InputSource, tool: InkTool, samples: &[(f64, f64, f64)]) -> Vec<RawSample> {
        let mut buf = LiveStrokeBuffer::start(tool, true, true);
        for (i, &(x, y, pressure)) in samples.iter().enumerate() {
            buf.push(&PointerEvent {
                pointer_id: 1,
                source,
                phase: PointerPhase::Move,
                x,
                y,
                pressure,
                tilt_x: 0.0,
                tilt_y: 0.0,
                twist: 0.0,
                eraser_tip: false,
                time_ms: i as f64 * 5.0,
            });
        }
        let wet = buf.wet_points();
        let kept = buf.finalize();
        assert_eq!(
            wet.len(),
            kept.len(),
            "the line changes when the pen is lifted"
        );
        kept
    }

    #[test]
    fn the_ruler_makes_one_straight_line_and_keeps_the_pressure() {
        let line = |points: &[(f64, f64, f64)]| -> Vec<RawSample> {
            let points = points.iter().map(|&(x, y, p)| RawSample::new(x, y, p));
            points.collect()
        };
        // Too far, back again, and nearly level.
        let way = [
            (10., 10., 0.2),
            (60., 14., 0.8),
            (110., 5., 0.4),
            (300., 9., 1.0),
            (210., 14., 0.6),
        ];
        let wanted = [
            (10., 10., 0.2),
            (60., 10., 0.8),
            (110., 10., 0.4),
            (210., 10., 0.6),
        ];
        assert_eq!(ruled(InputSource::Pen, InkTool::Pen, &way), line(&wanted));
        // A mouse has no pressure, and a highlighter does not show it.
        let even = line(&[(10., 10., 0.5), (210., 10., 0.5)]);
        assert_eq!(ruled(InputSource::Mouse, InkTool::Pen, &way), even);
        assert_eq!(ruled(InputSource::Pen, InkTool::Highlighter, &way), even);
        // The line turns to the other side: what is behind its start is gone.
        let turned = [
            (100., 50., 0.3),
            (200., 50., 0.9),
            (100., 50., 0.5),
            (0., 50., 0.7),
        ];
        let wanted = [(100., 50., 0.5), (0., 50., 0.7)];
        assert_eq!(
            ruled(InputSource::Pen, InkTool::Pen, &turned),
            line(&wanted)
        );
        // Slanted, and a dot.
        let slanted = ruled(
            InputSource::Pen,
            InkTool::Pen,
            &[(0., 0., 0.2), (40., 20., 0.9), (60., 80., 0.4)],
        );
        assert_eq!(
            slanted,
            line(&[(0., 0., 0.2), (24., 32., 0.9), (60., 80., 0.4)])
        );
        let dot = ruled(
            InputSource::Pen,
            InkTool::Pen,
            &[(5., 5., 0.2), (5., 5., 0.8)],
        );
        assert_eq!(dot, line(&[(5., 5., 0.8)]));
    }

    #[test]
    fn palm_rejector_blocks_touch_during_and_after_pen() {
        let mut pr = PalmRejector::new(250.0);
        let pen_down = PointerEvent {
            pointer_id: 1,
            source: InputSource::Pen,
            phase: PointerPhase::Down,
            x: 10.0,
            y: 10.0,
            pressure: 0.6,
            tilt_x: 0.0,
            tilt_y: 0.0,
            twist: 0.0,
            eraser_tip: false,
            time_ms: 100.0,
        };
        let touch = PointerEvent {
            source: InputSource::Touch,
            pointer_id: 2,
            time_ms: 110.0,
            ..pen_down
        };
        let pen_up = PointerEvent {
            phase: PointerPhase::Up,
            time_ms: 120.0,
            ..pen_down
        };
        let late_touch = PointerEvent {
            source: InputSource::Touch,
            pointer_id: 2,
            time_ms: 500.0,
            ..pen_down
        };
        assert!(pr.should_accept(&pen_down));
        assert!(!pr.should_accept(&touch));
        assert!(pr.should_accept(&pen_up));
        assert!(!pr.should_accept(&PointerEvent {
            time_ms: 200.0,
            ..touch
        }));
        let mouse = |time_ms| PointerEvent {
            source: InputSource::Mouse,
            time_ms,
            ..pen_down
        };
        assert!(
            !pr.should_accept(&mouse(130.0)),
            "click repeated by the driver"
        );
        assert!(pr.should_accept(&mouse(500.0)));
        assert!(pr.should_accept(&late_touch));
        // A hovering pen keeps the palm out, but not for ever after it leaves.
        assert!(pr.should_accept(&PointerEvent {
            phase: PointerPhase::Hover,
            time_ms: 600.0,
            ..pen_down
        }));
        assert!(!pr.should_accept(&PointerEvent {
            time_ms: 700.0,
            ..touch
        }));
        assert!(pr.should_accept(&PointerEvent {
            time_ms: 900.0,
            ..touch
        }));
    }

    #[test]
    fn live_buffer_preserves_pen_lift_pressure_and_strips_time() {
        let mut buf = LiveStrokeBuffer::start(InkTool::Pen, true, false);
        buf.push(&PointerEvent {
            pointer_id: 1,
            source: InputSource::Pen,
            phase: PointerPhase::Down,
            x: 10.0,
            y: 10.0,
            pressure: 0.8,
            tilt_x: 10.0,
            tilt_y: 20.0,
            twist: 3600.0, // from an odd driver
            eraser_tip: false,
            time_ms: 10.0,
        });
        buf.push(&PointerEvent {
            pointer_id: 1,
            source: InputSource::Pen,
            phase: PointerPhase::Up,
            x: 14.0,
            y: 10.0,
            pressure: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            twist: 0.0,
            eraser_tip: false,
            time_ms: 20.0,
        });
        let saved = buf.finalize();
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[1].p, 0.8);
        assert_eq!(saved[0].twist, 360.0, "a note with more does not open");
    }

    #[test]
    fn drawn_ink_stays_still_while_the_stroke_grows() {
        use freeink_ink::{outline, SplinePoint, StrokeStyle};
        fn offset(p: &SplinePoint, line: &[SplinePoint]) -> f64 {
            line.windows(2)
                .map(|w| {
                    let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
                    let len = (dx * dx + dy * dy).max(1e-12);
                    let u = clamp(((p.x - w[0].x) * dx + (p.y - w[0].y) * dy) / len, 0.0, 1.0);
                    (p.x - w[0].x - u * dx).hypot(p.y - w[0].y - u * dy)
                })
                .fold(f64::INFINITY, f64::min)
        }
        let mut buf = LiveStrokeBuffer::start(InkTool::Pen, true, false);
        let mut previous: Vec<SplinePoint> = Vec::new();
        for i in 0..400 {
            let s = i as f64;
            buf.push(&PointerEvent {
                pointer_id: 1,
                source: InputSource::Mouse,
                phase: PointerPhase::Move,
                x: (60.0 + s * 0.9 + 18.0 * (s * 0.11).sin()).round(),
                y: (300.0 + 30.0 * (s * 0.17).sin()).round(),
                pressure: 0.5,
                tilt_x: 0.0,
                tilt_y: 0.0,
                twist: 0.0,
                eraser_tip: false,
                time_ms: s * 8.3,
            });
            let now = outline(&buf.wet_points(), &StrokeStyle::default()).points;
            let tip = *buf.points.last().unwrap();
            for p in &previous {
                if (p.x - tip.x).hypot(p.y - tip.y) > 60.0 {
                    let moved = offset(p, &now);
                    assert!(moved < 0.05, "sample {i}: drawn ink moved {moved:.2}px");
                }
            }
            previous = now;
        }
    }

    #[test]
    fn pressure_off_ignores_force_tilt_and_speed() {
        for source in [InputSource::Pen, InputSource::Mouse] {
            let mut buf = LiveStrokeBuffer::start(InkTool::Pen, false, false);
            for i in 0..5 {
                buf.push(&PointerEvent {
                    pointer_id: 1,
                    source,
                    phase: PointerPhase::Move,
                    x: (i * i) as f64,
                    y: 0.0,
                    pressure: i as f64 * 0.2,
                    tilt_x: 40.0,
                    tilt_y: 10.0,
                    twist: 0.0,
                    eraser_tip: false,
                    time_ms: i as f64 * 8.0,
                });
            }
            assert_eq!(buf.points.len(), 5);
            assert!(buf
                .points
                .iter()
                .all(|s| (s.p, s.tx, s.ty) == (0.5, 0.0, 0.0)));
        }
    }

    #[test]
    fn mouse_velocity_pressure_thins_fast_strokes() {
        let mut buf = LiveStrokeBuffer::start(InkTool::Pen, true, false);
        buf.push(&PointerEvent {
            pointer_id: 1,
            source: InputSource::Mouse,
            phase: PointerPhase::Down,
            x: 0.0,
            y: 0.0,
            pressure: 0.5,
            tilt_x: 0.0,
            tilt_y: 0.0,
            twist: 0.0,
            eraser_tip: false,
            time_ms: 0.0,
        });
        buf.push(&PointerEvent {
            pointer_id: 1,
            source: InputSource::Mouse,
            phase: PointerPhase::Move,
            x: 20.0,
            y: 0.0,
            pressure: 0.5,
            tilt_x: 0.0,
            tilt_y: 0.0,
            twist: 0.0,
            eraser_tip: false,
            time_ms: 8.0,
        });
        assert!(buf.points[1].p < buf.points[0].p);
        assert!(!buf.predicted.is_empty());
    }
}
