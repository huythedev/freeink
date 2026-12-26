//! What the pen, the mouse and fingers do to the page.

use crate::state::{new_id, ActiveTool, Drag, FreeInkApp};
use freeink_core::{point_in_polygon, Item};
use freeink_ink::{InkTool, RawSample};
use freeink_input::{InputSource, LiveStrokeBuffer, PenQueue, PointerEvent, PointerPhase};
use std::sync::Arc;

/// Pointer samples of this frame in window points, with times in ms spread over the frame.
/// Pen samples come from the platform hook. egui repeats them as touches, which the palm
/// rejector drops because the pen was just seen.
/// egui's drag and click states are not used for drawing: a drag only starts after 6 points
/// or 0.8 s, which loses dots and slow strokes, and they merge everything within a frame.
pub(super) fn pointer_events(ctx: &egui::Context, pen: &PenQueue) -> Vec<PointerEvent> {
    let ppp = f64::from(ctx.pixels_per_point());
    let mut pen = pen.lock().map(|mut q| q.split_off(0)).unwrap_or_default();
    for e in &mut pen {
        e.x /= ppp;
        e.y /= ppp;
    }
    ctx.input(|i| {
        let touch = |e: &egui::Event| matches!(e, egui::Event::Touch { .. });
        let source = if i.events.iter().any(touch) {
            InputSource::Touch
        } else {
            InputSource::Mouse
        };
        let mut other: Vec<_> = i
            .events
            .iter()
            .filter_map(|e| {
                let (phase, pos) = match *e {
                    egui::Event::PointerMoved(pos) => (PointerPhase::Move, pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        ..
                    } => (PointerPhase::Down, pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        ..
                    } => (PointerPhase::Up, pos),
                    // The system took the finger away, as Windows does with a palm. After a
                    // normal lift this comes too, when the gesture has ended.
                    egui::Event::PointerGone if source == InputSource::Touch => {
                        (PointerPhase::Cancel, egui::Pos2::ZERO)
                    }
                    _ => return None,
                };
                Some(PointerEvent {
                    pointer_id: 0,
                    source,
                    phase,
                    x: f64::from(pos.x),
                    y: f64::from(pos.y),
                    pressure: 0.5,
                    tilt_x: 0.0,
                    tilt_y: 0.0,
                    twist: 0.0,
                    eraser_tip: false,
                    time_ms: 0.0,
                })
            })
            .collect();
        let span = f64::from(i.unstable_dt.min(0.05));
        for list in [&mut pen, &mut other] {
            let n = list.len() as f64;
            for (k, e) in list.iter_mut().enumerate() {
                e.time_ms = (i.time - span * (n - 1.0 - k as f64) / n) * 1000.0;
            }
        }
        pen.append(&mut other);
        pen
    })
}

impl FreeInkApp {
    /// Feed one pointer sample, in page coordinates, to the active tool.
    pub(crate) fn tool_sample(&mut self, sample: PointerEvent) {
        let PointerEvent {
            phase,
            x: px,
            y: py,
            ..
        } = sample;
        let (width, height) = self.page_size(self.current_page_idx);
        let p = (px.clamp(0.0, width), py.clamp(0.0, height));
        let down = phase == PointerPhase::Down;
        use ActiveTool::{Lasso, ObjectEraser, PixelEraser};
        if down && matches!(self.gesture_tool, Lasso | ObjectEraser | PixelEraser) {
            self.write_drawn_ink();
        }
        match self.gesture_tool {
            ActiveTool::Pen | ActiveTool::Pencil | ActiveTool::Highlighter => {
                let marks = self.gesture_tool == ActiveTool::Highlighter;
                if self.marking.is_some() {
                    self.mark_to((px, py));
                } else if down && marks && p == (px, py) && self.start_marking(p) {
                    // It marks the text.
                } else if down && p == (px, py) {
                    self.live_tool = match self.gesture_tool {
                        ActiveTool::Pencil => InkTool::Pencil,
                        ActiveTool::Highlighter => InkTool::Highlighter,
                        _ => InkTool::Pen,
                    };
                    let stroke = LiveStrokeBuffer::start(self.live_tool, self.pressure, self.ruler);
                    self.live_stroke = Some(stroke);
                }
                if let Some(buf) = &mut self.live_stroke {
                    buf.push(&PointerEvent {
                        x: p.0,
                        y: p.1,
                        ..sample
                    });
                    self.input_count_window += 1;
                }
            }
            // Not on lift: one tap must not take two stacked items.
            ActiveTool::ObjectEraser if phase == PointerPhase::Up => {}
            ActiveTool::ObjectEraser => {
                if down {
                    self.erase_from = (px, py);
                    self.erase_object((px, py), false);
                    return;
                }
                let (x, y) = self.erase_from;
                let way = (px - x).hypot(py - y);
                // A tap takes one thing, however much the hand shakes.
                if way * f64::from(self.zoom) < 4.0 {
                    return;
                }
                let steps = (way / 4.0).ceil();
                for k in 1..=steps as i32 {
                    let u = f64::from(k) / steps;
                    self.erase_object((x + (px - x) * u, y + (py - y) * u), true);
                }
                self.erase_from = (px, py);
            }
            ActiveTool::PixelEraser => {
                if down || !self.live_erase_pts.is_empty() {
                    self.live_erase_pts.push(RawSample::new(p.0, p.1, 0.5));
                }
            }
            ActiveTool::Shape => {
                if down {
                    self.live_shape = Some((p, p));
                } else if let Some((_, end)) = &mut self.live_shape {
                    *end = p;
                }
            }
            ActiveTool::Lasso if down && self.drag.is_none() => {
                let reach = 12.0 / f64::from(self.zoom);
                if !self.start_drag((px, py), reach) {
                    self.selection.clear();
                    self.live_lasso = vec![p];
                }
            }
            ActiveTool::Lasso => {
                if let Some(drag) = &mut self.drag {
                    drag.to = (px, py);
                    // A small jitter while tapping is not a move.
                    let far = (px - drag.from.0).hypot(py - drag.from.1) * f64::from(self.zoom);
                    if !drag.moved && far > 2.0 {
                        drag.moved = true;
                        self.rebuild_page();
                    }
                } else if !self.live_lasso.is_empty() {
                    self.live_lasso.push(p);
                }
            }
            ActiveTool::Text | ActiveTool::Hand => {}
        }
    }

    /// Drop the gesture in progress, such as what a palm drew before the pen arrived.
    pub fn discard_gesture(&mut self) {
        self.drawing = None;
        if let Some(before) = self.before_erasing.take() {
            self.restore_snapshot(before);
        }
        self.live_stroke = None;
        self.live_erase_pts.clear();
        self.live_shape = None;
        self.marking = None;
        self.live_lasso.clear();
        self.drag = None;
        self.rebuild_page();
    }

    /// Put what was just drawn on the page.
    pub(super) fn add_drawn(&mut self, ctx: &egui::Context, items: Vec<Item>) {
        let items: Vec<_> = items.into_iter().map(Arc::new).collect();
        let tpl = self.current_page().template;
        if let Some(view) = self.views.get_mut(&self.current_page_idx) {
            for item in &items {
                if let Some(rect) = view.surface.commit_stroke(item, tpl) {
                    view.upload(ctx, rect);
                }
            }
        }
        if self.word.is_some() {
            return items.into_iter().for_each(|item| self.add_word_ink(item));
        }
        self.push_history();
        self.current_page_mut().items.extend(items);
        self.mark_changed();
    }

    /// The pointer was lifted: turn the live gesture into page content.
    pub(crate) fn finish_gesture(&mut self, ctx: &egui::Context) {
        self.drawing = None;
        if let Some(before) = self.before_erasing.take() {
            match self.word {
                Some(_) => self.mark_changed(),
                None => self.history.push(before),
            }
        }
        self.finish_marking(ctx);
        if let Some(buf) = self.live_stroke.take() {
            let pts = buf.finalize();
            if !pts.is_empty() {
                let item = Item::Stroke {
                    id: Some(new_id()),
                    ink_version: 2,
                    tool: self.live_tool,
                    color: self.color.clone(),
                    width: self.width,
                    smoothing: Some(self.smoothing),
                    points: pts,
                    cut: [0.0; 2],
                    erasures: Vec::new(),
                };
                self.add_drawn(ctx, vec![item]);
            }
        }
        if !self.live_erase_pts.is_empty() {
            let pts = std::mem::take(&mut self.live_erase_pts);
            self.apply_pixel_eraser(pts);
        }
        if let Some(((x, y), (x2, y2))) = self.live_shape.take() {
            if (x2 - x).hypot(y2 - y) > 4.0 {
                let shape_kind = self.shape_kind;
                let width = self.width;
                let color = self.color.clone();
                let item = Item::Shape {
                    id: Some(new_id()),
                    shape: shape_kind,
                    x,
                    y,
                    x2,
                    y2,
                    width,
                    color,
                    erasures: Vec::new(),
                };
                self.add_drawn(ctx, vec![item]);
            }
        }
        // A tap on the selected text goes into it.
        let still = |d: &&Drag| !d.moved && d.resize.is_none();
        if let Some((x, y)) = self.drag.as_ref().filter(still).map(|d| d.from) {
            let text = self.selected_text_item();
            if text.is_some_and(|it| self.hits(&it, x, y)) {
                self.drag = None;
                self.tool = ActiveTool::Text;
                self.use_tool_ink();
                self.open_text_box(ctx, x, y);
            }
        }
        self.finish_drag();
        if !self.live_lasso.is_empty() {
            let poly = std::mem::take(&mut self.live_lasso);
            let (x, y) = poly[0];
            let reach = 4.0 / f64::from(self.zoom);
            // A tap selects the item under it.
            let tap = poly.iter().all(|p| (p.0 - x).hypot(p.1 - y) <= reach);
            let (mut min_x, mut max_x, mut min_y, mut max_y) = (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            );
            for &(px, py) in &poly {
                min_x = min_x.min(px);
                max_x = max_x.max(px);
                min_y = min_y.min(py);
                max_y = max_y.max(py);
            }
            let caught = |app: &Self, it: &Item| match it {
                _ if tap => app.hits(it, x, y),
                _ if it.is_locked() => false,
                Item::Stroke { points, .. } => {
                    let (first, last) = (&points[..1], &points[points.len() - 1..]);
                    let mut parts = first.iter().chain(points).zip(points.iter().chain(last));
                    parts.any(|(a, b)| {
                        if a.x.max(b.x) < min_x
                            || a.x.min(b.x) > max_x
                            || a.y.max(b.y) < min_y
                            || a.y.min(b.y) > max_y
                        {
                            return false;
                        }
                        // Also between the points: a ruled line has only two.
                        let steps = ((b.x - a.x).hypot(b.y - a.y) / 8.0).ceil().max(1.0);
                        (0..steps as i32).any(|k| {
                            let u = f64::from(k) / steps;
                            let (x, y) = (a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u);
                            x >= min_x
                                && x <= max_x
                                && y >= min_y
                                && y <= max_y
                                && point_in_polygon(x, y, &poly)
                        })
                    })
                }
                _ => {
                    let b = app.bounds(it);
                    let (cx, cy) = (b.x + b.w * 0.5, b.y + b.h * 0.5);
                    cx >= min_x
                        && cx <= max_x
                        && cy >= min_y
                        && cy <= max_y
                        && point_in_polygon(cx, cy, &poly)
                }
            };
            self.part_ink(caught);
            let items = &self.current_page().items;
            let picked: Vec<_> = if tap {
                self.item_at(|it| self.hits(it, x, y), x, y)
                    .map(|i| &items[i])
                    .into_iter()
                    .collect()
            } else {
                items.iter().filter(|it| caught(self, it)).collect()
            };
            let picked = picked.iter().filter_map(|it| it.id());
            self.selection = picked.map(String::from).collect();
        }
    }
}
