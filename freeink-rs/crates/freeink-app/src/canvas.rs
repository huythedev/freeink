use crate::state::{
    handles, is_selected, new_id, ActiveTool, FreeInkApp, TextEditSession, PAGE_MARGIN,
};
use crate::ui::{bar, divider, draw_lines, icon_button, menu_arrow, menu_title, FOOT_HEIGHT};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};
use freeink_core::{
    parse_rgba8, point_in_polygon, BoxRect, Item, Page, ResizeHandle, ShapeKind, PAGE_W,
};
use freeink_ink::{InkTool, RawSample, StrokeStyle};
use freeink_input::{InputSource, LiveStrokeBuffer, PenQueue, PointerEvent, PointerPhase};
use freeink_render::{render_items, PageRenderer};
use std::sync::Arc;
use std::time::Instant;

/// Pointer samples of this frame in window points, with times in ms spread over the frame.
/// Pen samples come from the platform hook. egui repeats them as touches, which the palm
/// rejector drops because the pen was just seen.
/// egui's drag and click states are not used for drawing: a drag only starts after 6 points
/// or 0.8 s, which loses dots and slow strokes, and they merge everything within a frame.
fn pointer_events(ctx: &egui::Context, pen: &PenQueue) -> Vec<PointerEvent> {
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
        let p = (
            px.clamp(0.0, PAGE_W),
            py.clamp(0.0, self.current_page().height()),
        );
        let down = phase == PointerPhase::Down;
        match self.gesture_tool {
            ActiveTool::Pen | ActiveTool::Pencil | ActiveTool::Highlighter => {
                if down && p == (px, py) {
                    self.live_tool = match self.gesture_tool {
                        ActiveTool::Pencil => InkTool::Pencil,
                        ActiveTool::Highlighter => InkTool::Highlighter,
                        _ => InkTool::Pen,
                    };
                    self.live_stroke = Some(LiveStrokeBuffer::start(self.live_tool, self.pressure));
                }
                if let Some(buf) = &mut self.live_stroke {
                    buf.push(&PointerEvent {
                        x: p.0,
                        y: p.1,
                        ..sample
                    });
                    if self.ruler {
                        buf.straighten();
                    }
                    self.input_count_window += 1;
                }
            }
            // Not on lift: one tap must not take two stacked items.
            ActiveTool::ObjectEraser if phase == PointerPhase::Up => {}
            ActiveTool::ObjectEraser => {
                if down {
                    self.erased = false;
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
            ActiveTool::Lasso if down => {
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

    fn draw_selection(&mut self, ctx: &egui::Context, painter: &egui::Painter, page: Rect) {
        let Some(bounds) = self.selection_bounds() else {
            return;
        };
        let zoom = self.zoom;
        let at = |x: f64, y: f64| page.min + Vec2::new(x as f32, y as f32) * zoom;
        let on_screen = |b: BoxRect| Rect::from_min_max(at(b.x, b.y), at(b.x + b.w, b.y + b.h));
        let blue = Color32::from_rgb(0x34, 0x85, 0xed);
        let line = Stroke::new(1.5_f32, blue);
        let outline = |b| painter.rect_stroke(on_screen(b), 0.0, line, egui::StrokeKind::Outside);

        let mut shown = bounds;
        let template = self.current_page().template;
        let height = self.current_page().height();
        if let Some(drag) = self.drag.as_ref().filter(|d| d.moved) {
            shown = drag.target();
            if drag.picture.is_none() {
                let mut items = self.current_page().items.clone();
                items.retain(|it| is_selected(&self.selection, it));
                let scale = self.views[&self.current_page_idx].surface.scale;
                let picture = render_items(&items, template, height, scale, &mut self.resources);
                let picture = picture.map(|p| {
                    let size = [p.width() as usize, p.height() as usize];
                    let img = egui::ColorImage::from_rgba_premultiplied(size, p.data());
                    ctx.load_texture("freeink_drag", img, egui::TextureOptions::LINEAR)
                });
                if let Some(drag) = &mut self.drag {
                    drag.picture = picture;
                }
            }
            if let Some(tex) = self.drag.as_ref().and_then(|d| d.picture.as_ref()) {
                let uv = |x: f64, y: f64| Pos2::new((x / PAGE_W) as f32, (y / height) as f32);
                let b = bounds;
                let uv = Rect::from_min_max(uv(b.x, b.y), uv(b.x + b.w, b.y + b.h));
                painter.image(tex.id(), on_screen(shown), uv, Color32::WHITE);
            }
            outline(shown);
        } else {
            for it in &self.current_page().items {
                if is_selected(&self.selection, it) {
                    outline(self.bounds(it));
                }
            }
        }
        if self.image_selected() && self.tool == ActiveTool::Lasso {
            for (_, x, y) in handles(shown) {
                painter.circle(at(x, y), 5.0, Color32::WHITE, line);
            }
        }
        if self.drawing.is_some() {
            return;
        }

        let clip = painter.clip_rect();
        let anchor = on_screen(shown);
        let pos = Pos2::new(
            anchor.left().clamp(
                clip.left() + 8.,
                (clip.right() - 420.).max(clip.left() + 8.),
            ),
            (anchor.top() - 52.).clamp(clip.top() + 8., (clip.bottom() - 52.).max(clip.top() + 8.)),
        );
        egui::Area::new(egui::Id::new("selection_actions"))
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button(self.t("To front")).clicked() {
                            self.layer_selection(true);
                        }
                        if ui.button(self.t("To back")).clicked() {
                            self.layer_selection(false);
                        }
                        if ui.button(self.t("Duplicate")).clicked() {
                            self.duplicate_selection();
                        }
                        if ui.button(self.t("Delete")).clicked() {
                            self.delete_selection();
                        }
                    });
                });
            });
    }

    /// Drop the gesture in progress, such as what a palm drew before the pen arrived.
    pub fn discard_gesture(&mut self) {
        self.drawing = None;
        self.live_stroke = None;
        self.live_erase_pts.clear();
        self.live_shape = None;
        self.live_lasso.clear();
        self.drag = None;
        self.rebuild_page();
    }

    /// The pointer was lifted: turn the live gesture into page content.
    pub(crate) fn finish_gesture(&mut self, ctx: &egui::Context) {
        self.drawing = None;
        if let Some(mut buf) = self.live_stroke.take() {
            let pts = buf.finalize();
            if !pts.is_empty() {
                self.push_history();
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
                let tpl = self.current_page().template;
                if let Some(view) = self.views.get_mut(&self.current_page_idx) {
                    if let Some(rect) = view.surface.commit_stroke(&item, tpl) {
                        view.upload(ctx, rect);
                    }
                }
                self.current_page_mut().items.push(Arc::new(item));
                self.mark_changed();
            }
        }
        if !self.live_erase_pts.is_empty() {
            let pts = std::mem::take(&mut self.live_erase_pts);
            self.apply_pixel_eraser(pts);
        }
        if let Some(((x, y), (x2, y2))) = self.live_shape.take() {
            if (x2 - x).hypot(y2 - y) > 4.0 {
                self.push_history();
                let shape_kind = self.shape_kind;
                let width = self.width;
                let color = self.color.clone();
                self.current_page_mut().items.push(Arc::new(Item::Shape {
                    id: Some(new_id()),
                    shape: shape_kind,
                    x,
                    y,
                    x2,
                    y2,
                    width,
                    color,
                    erasures: Vec::new(),
                }));
                self.mark_changed();
                self.rebuild_page();
            }
        }
        self.finish_drag();
        if !self.live_lasso.is_empty() {
            let poly = std::mem::take(&mut self.live_lasso);
            let (x, y) = poly[0];
            let reach = 4.0 / f64::from(self.zoom);
            // A tap selects the item under it.
            let tap = poly.iter().all(|p| (p.0 - x).hypot(p.1 - y) <= reach);
            let caught = |app: &Self, it: &Item| match it {
                _ if tap => app.hits(it, x, y),
                _ if it.is_locked() => false,
                Item::Stroke { points, .. } => {
                    let (first, last) = (&points[..1], &points[points.len() - 1..]);
                    let mut parts = first.iter().chain(points).zip(points.iter().chain(last));
                    parts.any(|(a, b)| {
                        // Also between the points: a ruled line has only two.
                        let steps = ((b.x - a.x).hypot(b.y - a.y) / 8.0).ceil().max(1.0);
                        (0..steps as i32).any(|k| {
                            let u = f64::from(k) / steps;
                            let (x, y) = (a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u);
                            point_in_polygon(x, y, &poly)
                        })
                    })
                }
                _ => {
                    let b = app.bounds(it);
                    point_in_polygon(b.x + b.w * 0.5, b.y + b.h * 0.5, &poly)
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

pub fn draw_canvas_and_status(app: &mut FreeInkApp, ctx: &egui::Context) {
    let mut fit = false;
    egui::TopBottomPanel::bottom("freeink_statusbar")
        .exact_height(FOOT_HEIGHT)
        .frame(bar(ctx))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let compact = ui.available_width() < 630.;
                if compact {
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.spacing_mut().button_padding.x = 7.;
                }
                let total = app.current_note().pages.len();
                let cur = app.current_page_idx + 1;
                let arrow = |ui: &mut egui::Ui, side: f32, enabled, name| {
                    icon_button(ui, enabled, name, |p, c, stroke| {
                        let side = [[-2.5 * side, -5.], [2.5 * side, 0.], [-2.5 * side, 5.]];
                        draw_lines(p, c, stroke, &[&side]);
                    })
                    .clicked()
                };
                if arrow(ui, -1., cur > 1, app.t("Previous page")) {
                    app.go_to_page(app.current_page_idx - 1);
                }
                ui.label(if compact {
                    format!("{cur} / {total}")
                } else {
                    format!("{}  {cur} / {total}", app.t("Page"))
                });
                if arrow(ui, 1., cur < total, app.t("Next page")) {
                    app.go_to_page(app.current_page_idx + 1);
                }
                if ui
                    .button(if compact {
                        "+".into()
                    } else {
                        format!("+  {}", app.t("Add page"))
                    })
                    .on_hover_text(app.t("Add page"))
                    .clicked()
                {
                    app.commit_text_edit();
                    app.push_history();
                    let tpl = app.current_page().template;
                    let n = app.current_note_mut();
                    n.pages.push(Page::new(tpl));
                    let last = n.pages.len() - 1;
                    app.go_to_page(last);
                    app.mark_changed();
                }

                divider(ui);
                let current_tpl = app.current_page().template;
                let paper_label = menu_title(app.t("Paper"));
                let has_paper = app.current_page().pdf.is_none();
                let paper = |ui: &mut egui::Ui| {
                    crate::ui::roomy_menu(ui);
                    for (tpl, name) in crate::ui::PAPERS {
                        if ui
                            .selectable_label(current_tpl == tpl, app.t(name))
                            .clicked()
                        {
                            if current_tpl != tpl {
                                app.push_history();
                                app.current_page_mut().template = tpl;
                                app.mark_changed();
                                app.rebuild_page();
                            }
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button(app.t("Apply to all pages")).clicked() {
                        app.push_history();
                        let pages = app.current_note_mut().pages.iter_mut();
                        for p in pages.filter(|p| p.pdf.is_none()) {
                            p.template = current_tpl;
                        }
                        app.mark_changed();
                        app.rebuild_all_pages();
                        ui.close_menu();
                    }
                };
                ui.add_enabled_ui(has_paper, |ui| {
                    let button = egui::Button::new(paper_label).stroke(Stroke::NONE);
                    let menu = egui::menu::menu_custom_button(ui, button, paper);
                    menu_arrow(ui, &menu.response);
                });

                if ui.available_width() > 400. {
                    ui.colored_label(
                        crate::ui::muted(ui),
                        format!("{}  {}", app.t("Items"), app.current_page().items.len()),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    fit = ui.button(app.t("Fit")).clicked();
                    let minus: &[[f32; 2]] = &[[-5.5, 0.], [5.5, 0.]];
                    let plus: &[&[[f32; 2]]] = &[minus, &[[0., -5.5], [0., 5.5]]];
                    if icon_button(ui, true, app.t("Zoom in"), |p, c, s| {
                        draw_lines(p, c, s, plus)
                    })
                    .clicked()
                    {
                        app.set_zoom(app.zoom + 0.15);
                    }
                    if ui
                        .add(egui::Button::new(format!("{:.0}%", app.zoom * 100.)).frame(false))
                        .on_hover_text("100%")
                        .clicked()
                    {
                        app.set_zoom(1.);
                        app.pan.x = 0.;
                    }
                    if icon_button(ui, true, app.t("Zoom out"), |p, c, s| {
                        draw_lines(p, c, s, &[minus])
                    })
                    .clicked()
                    {
                        app.set_zoom(app.zoom - 0.15);
                    }
                });
            });
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(ctx.style().visuals.faint_bg_color))
        .show(ctx, |ui| {
            let avail = ui.available_rect_before_wrap();
            app.view_size = avail.size();
            if fit {
                app.set_zoom(
                    ((avail.width() - 44.) / PAGE_W as f32)
                        .min((avail.height() - 44.) / app.current_page().height() as f32),
                );
                app.pan.x = 0.;
                app.go_to_page(app.current_page_idx);
            }
            let resp = ui.allocate_rect(avail, Sense::click_and_drag());

            // Scroll / Ctrl+Scroll zoom
            let (scroll, ctrl, space, pointer) = ctx.input(|i| {
                (
                    i.raw_scroll_delta,
                    i.modifiers.command,
                    i.key_down(egui::Key::Space),
                    i.pointer.hover_pos(),
                )
            });
            let panning = (app.tool == ActiveTool::Hand || space) && app.drawing.is_none();
            let before = (app.pan, app.zoom);
            if resp.hovered() && ctrl && scroll.y != 0.0 {
                let anchor = pointer.unwrap_or(avail.center()) - avail.min;
                let factor = if scroll.y > 0.0 { 1.1 } else { 0.9 };
                app.zoom_at(app.zoom * factor, anchor);
            } else if resp.hovered() && scroll != Vec2::ZERO {
                app.pan += scroll;
            }
            if panning && resp.dragged() {
                app.pan += resp.drag_delta();
            }
            let moved = before != (app.pan, app.zoom);
            app.clamp_pan();
            // The current page follows scrolling, but never while something is in progress on it.
            if moved && app.drawing.is_none() && app.text_edit.is_none() {
                app.select_page(app.page_at(avail.height() / 2.0));
                ctx.request_repaint();
            }
            app.receive_pdf_pages();
            let page_width = PAGE_W as f32 * app.zoom;
            let origin = Pos2::new(
                avail.center().x - page_width * 0.5 + app.pan.x,
                avail.top() + PAGE_MARGIN + app.pan.y,
            );
            // Whole screen pixels keep the page texture sharp.
            let snap = |v: f32| (v * ctx.pixels_per_point()).round() / ctx.pixels_per_point();
            let rect_of = |app: &FreeInkApp, idx: usize| {
                let min = Pos2::new(snap(origin.x), snap(origin.y + app.page_top(idx)));
                let height = app.current_note().pages[idx].height() as f32 * app.zoom;
                Rect::from_min_size(min, Vec2::new(page_width, height))
            };

            // Pointer handling. A press that closes a menu or dialog must not draw.
            let popup_open = ctx.memory(|m| {
                m.areas()
                    .visible_layer_ids()
                    .iter()
                    .any(|l| l.order == egui::Order::Foreground)
            });
            let mut sampled = false;
            for sample in pointer_events(ctx, &app.pen_queue) {
                let accepted = app.palm.should_accept(&sample);
                let pos = Pos2::new(sample.x as f32, sample.y as f32);
                if sample.phase == PointerPhase::Down {
                    if !accepted {
                        continue;
                    }
                    if app.drawing == Some(InputSource::Touch) && sample.source == InputSource::Pen
                    {
                        app.discard_gesture();
                    }
                    if app.drawing.is_some() {
                        app.finish_gesture(ctx); // its release never arrived
                    }
                    let on_canvas = avail.contains(pos)
                        && ctx
                            .layer_id_at(pos)
                            .is_none_or(|layer| layer == ui.layer_id());
                    if (panning && !sample.eraser_tip) || popup_open || !on_canvas {
                        continue;
                    }
                    // Drawing goes to the page that was pressed.
                    app.select_page(app.page_at(pos.y - avail.top()));
                    app.gesture_tool = if sample.eraser_tip {
                        app.last_eraser
                    } else {
                        app.tool
                    };
                    if app.gesture_tool == ActiveTool::Text {
                        continue;
                    }
                    app.commit_text_edit();
                    app.drawing = Some(sample.source);
                }
                if app.drawing != Some(sample.source) {
                    continue;
                }
                if sample.phase == PointerPhase::Hover {
                    app.finish_gesture(ctx); // the pen left without a release
                    continue;
                }
                app.prepare_page(ctx, app.current_page_idx);
                if let Some(drag) = &mut app.drag {
                    let corner = !matches!(
                        drag.handle,
                        Some(ResizeHandle::N | ResizeHandle::E | ResizeHandle::S | ResizeHandle::W)
                    );
                    drag.keep_aspect = corner && !ctx.input(|i| i.modifiers.shift);
                }
                let page = rect_of(app, app.current_page_idx).min;
                app.tool_sample(PointerEvent {
                    x: (sample.x - f64::from(page.x)) / f64::from(app.zoom),
                    y: (sample.y - f64::from(page.y)) / f64::from(app.zoom),
                    ..sample
                });
                app.last_sample = Some(sample);
                sampled = true;
                if sample.phase == PointerPhase::Up {
                    app.finish_gesture(ctx);
                }
            }
            app.prepare_page(ctx, app.current_page_idx);
            if let Some(buf) = app.live_stroke.as_ref().filter(|_| sampled) {
                let w_start = Instant::now();
                let pts = buf.wet_points();
                let style = StrokeStyle {
                    tool: app.live_tool,
                    width: app.width,
                    smoothing: app.smoothing,
                    ..StrokeStyle::default()
                };
                let tpl = app.current_page().template;
                if let Some(view) = app.views.get_mut(&app.current_page_idx) {
                    if let Some(rect) = view.surface.paint_wet(&pts, style, &app.color, tpl) {
                        view.upload(ctx, rect);
                    }
                }
                app.wet_draw_us = w_start.elapsed().as_micros();
            }
            let page_rect = rect_of(app, app.current_page_idx);

            if resp.hovered() {
                ctx.set_cursor_icon(match app.tool {
                    _ if panning => egui::CursorIcon::Grab,
                    ActiveTool::Text => egui::CursorIcon::Text,
                    _ => egui::CursorIcon::Crosshair,
                });
            }

            if let Some(pos) = resp
                .interact_pointer_pos()
                .filter(|_| app.tool == ActiveTool::Text && !panning && !sampled && resp.clicked())
            {
                let px = ((pos.x - page_rect.left()) / app.zoom) as f64;
                let py = ((pos.y - page_rect.top()) / app.zoom) as f64;
                let height = app.current_page().height();
                if (0.0..=PAGE_W).contains(&px) && (0.0..=height).contains(&py) {
                    app.commit_text_edit();
                    if let Some(existing) = app
                        .current_page()
                        .items
                        .iter()
                        .rev()
                        .find(|it| matches!(***it, Item::Text { .. }) && app.hits(it, px, py))
                    {
                        if let Item::Text {
                            id,
                            x,
                            y,
                            w,
                            size,
                            weight,
                            color,
                            text,
                            ..
                        } = &**existing
                        {
                            let (size, color) = (*size, color.clone());
                            app.text_edit = Some(TextEditSession {
                                item_id: id.clone(),
                                x: *x,
                                y: *y,
                                w: *w,
                                size,
                                weight: *weight,
                                color: color.clone(),
                                text: text.clone(),
                            });
                            app.set_color(&color);
                            app.width = size;
                            app.rebuild_page(); // without the text that is being changed
                        }
                    } else {
                        let x = px.min(PAGE_W - 180.0);
                        app.text_edit = Some(TextEditSession {
                            item_id: None,
                            x,
                            y: py.min((height - 60.0).max(0.0)),
                            w: 280.0_f64.min(PAGE_W - x),
                            size: app.width,
                            weight: 400,
                            color: app.color.clone(),
                            text: String::new(),
                        });
                    }
                }
            }

            // Render the pages in view, keep one more ready on each side, free the rest
            let first = app.page_at(0.);
            let last = app.page_at(avail.height());
            // Not when zoomed in: a spare page takes over 100 MB there, and scrolling is slower.
            let spare = usize::from(app.zoom * ctx.pixels_per_point() <= 2.0);
            let end = (last + spare).min(app.current_note().pages.len() - 1);
            let near = first.saturating_sub(spare)..=end;
            let current = app.current_page_idx;
            app.views
                .retain(|idx, _| near.contains(idx) || *idx == current);
            let painter = ui.painter();
            let shadow = egui::epaint::Shadow {
                offset: [0, 4],
                blur: 18,
                spread: 1,
                color: Color32::from_black_alpha(30),
            };
            for idx in first..=last {
                app.prepare_page(ctx, idx);
                let rect = rect_of(app, idx);
                painter.add(shadow.as_shape(rect, 2.));
                let view = &app.views[&idx];
                if let Some(tex) = &view.texture {
                    let exact = tex.size_vec2() / ctx.pixels_per_point();
                    let same = (exact - rect.size()).abs().max_elem() < 1.0;
                    painter.image(
                        tex.id(),
                        Rect::from_min_size(rect.min, if same { exact } else { rect.size() }),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            }
            // One spare page per frame, and never while the pen is down.
            if !resp.is_pointer_button_down_on()
                && near.into_iter().any(|i| app.prepare_page(ctx, i))
            {
                ctx.request_repaint();
            }

            // What the pixel eraser will take away
            if let Some(last) = app.live_erase_pts.last() {
                let at = |p: &RawSample| {
                    page_rect.left_top() + Vec2::new(p.x as f32, p.y as f32) * app.zoom
                };
                let size = app.eraser_width as f32 * app.zoom;
                let path: Vec<Pos2> = app.live_erase_pts.iter().map(at).collect();
                let shade = Color32::from_rgba_premultiplied(60, 67, 80, 110);
                painter.add(egui::Shape::line(path, Stroke::new(size, shade)));
                let edge = Stroke::new(1.5_f32, Color32::from_rgb(91, 108, 134));
                painter.circle_stroke(at(last), size / 2.0, edge);
            }

            // Live shape preview
            if let Some(((x, y), (x2, y2))) = app.live_shape {
                let at = |x: f64, y: f64| {
                    page_rect.left_top() + Vec2::new(x as f32, y as f32) * app.zoom
                };
                let (a, b) = (at(x, y), at(x2, y2));
                let [red, green, blue, _] = parse_rgba8(&app.color);
                let color = Color32::from_rgb(red, green, blue);
                let stroke = Stroke::new(app.width as f32 * app.zoom, color);
                let frame = Rect::from_two_pos(a, b);
                match app.shape_kind {
                    ShapeKind::Rect => {
                        painter.rect_stroke(frame, 0.0, stroke, egui::StrokeKind::Middle);
                    }
                    ShapeKind::Ellipse => {
                        let edge = (0..90).map(|i| {
                            let turn = i as f32 * std::f32::consts::TAU / 90.0;
                            frame.center() + frame.size() / 2.0 * Vec2::angled(turn)
                        });
                        painter.add(egui::Shape::closed_line(edge.collect(), stroke));
                    }
                    ShapeKind::Triangle => {
                        let corners = vec![at((x + x2) / 2.0, y), b, at(x, y2)];
                        painter.add(egui::Shape::closed_line(corners, stroke));
                    }
                    ShapeKind::Line | ShapeKind::Arrow => {
                        painter.line_segment([a, b], stroke);
                        if app.shape_kind == ShapeKind::Arrow {
                            let angle = (y2 - y).atan2(x2 - x);
                            let r = (app.width * 5.0).max(12.0);
                            let end = |turn: f64| {
                                at(x2 - r * (angle + turn).cos(), y2 - r * (angle + turn).sin())
                            };
                            painter.add(egui::Shape::line(vec![end(-0.45), b, end(0.45)], stroke));
                        }
                    }
                };
            }

            if !matches!(app.tool, ActiveTool::Lasso | ActiveTool::Hand) {
                app.selection.clear();
            }
            app.draw_selection(ctx, &painter.with_clip_rect(avail), page_rect);

            // Lasso preview
            if app.live_lasso.len() >= 2 {
                let pts: Vec<Pos2> = app
                    .live_lasso
                    .iter()
                    .map(|(x, y)| page_rect.left_top() + Vec2::new(*x as f32, *y as f32) * app.zoom)
                    .collect();
                painter.add(egui::Shape::line(
                    pts,
                    Stroke::new(1.5_f32, Color32::from_rgb(0x32, 0x79, 0xd9)),
                ));
            }

            // Inline Text Editor (native egui TextEdit -> full Vietnamese IME via winit!)
            let hint = app.t("Type your note…");
            let dark = app.current_page().template == freeink_core::PageTemplate::Dark;
            let paper = if dark {
                Color32::from_rgb(36, 51, 64)
            } else {
                Color32::WHITE
            };
            if let Some(sess) = &mut app.text_edit {
                if app.tool == ActiveTool::Text {
                    // The color and size controls change the text being typed.
                    sess.color.clone_from(&app.color);
                    sess.size = app.width;
                }
                let [r, g, b, _] = parse_rgba8(&sess.color);
                let pos = page_rect.left_top() + Vec2::new(sess.x as f32, sess.y as f32) * app.zoom;
                let width = (sess.w as f32 * app.zoom).max(160.0);
                let mut done = false;
                egui::Area::new(egui::Id::new("inline_text_edit"))
                    .fixed_pos(pos - Vec2::new(4., 2.)) // its inner margin
                    .show(ctx, |ui| {
                        let te = ui.add(
                            egui::TextEdit::multiline(&mut sess.text)
                                .desired_width(width)
                                .font(egui::FontId::proportional(sess.size as f32 * app.zoom))
                                .text_color(Color32::from_rgb(r, g, b))
                                .background_color(paper)
                                .hint_text(hint),
                        );
                        te.request_focus();
                        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter)) {
                            done = true;
                        }
                    });
                if done {
                    app.commit_text_edit();
                }
            }

            // Performance HUD
            if app.show_hud {
                egui::Area::new(egui::Id::new("perf_hud"))
                    .fixed_pos(avail.left_top() + Vec2::new(14.0, 14.0))
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.monospace(format!("Frame: {:5.2} ms", app.frame_ms));
                            ui.monospace(format!("Wet:   {:5} us", app.wet_draw_us));
                            ui.monospace(format!("Input: {:5.1} Hz", app.input_hz));
                            ui.monospace(format!("Pages: {:5}", app.views.len()));
                            if let Some(s) = app.last_sample {
                                let tip = if s.eraser_tip { " eraser" } else { "" };
                                ui.monospace(format!("From:  {:?}{tip}", s.source));
                                ui.monospace(format!("Force: {:5.2}", s.pressure));
                                ui.monospace(format!("Tilt:  {:.0}, {:.0}", s.tilt_x, s.tilt_y));
                            }
                        });
                    });
            }
        });
}
