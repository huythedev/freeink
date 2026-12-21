use crate::state::{new_id, ActiveTool, FreeInkApp, TextEditSession};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};
use freeink_core::{
    hit_item, item_bounds, move_item, point_in_polygon, Item, ShapeKind, PAGE_H, PAGE_W,
};
use freeink_ink::{InkTool, RawSample, StrokeStyle};
use freeink_input::{InputSource, LiveStrokeBuffer, PointerEvent, PointerPhase};
use freeink_render::{DirtyRect, PageRenderer};
use std::time::Instant;

pub fn draw_canvas_and_status(app: &mut FreeInkApp, ctx: &egui::Context) {
    // Bottom status bar with page navigation & zoom controls
    egui::TopBottomPanel::bottom("freeink_statusbar")
        .exact_height(34.0)
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let total = app.current_note().pages.len();
                let cur = app.current_page_idx + 1;
                ui.label(format!("● Page {cur} / {total}"));
                if total > 1 {
                    if ui
                        .add_enabled(app.current_page_idx > 0, egui::Button::new("◀"))
                        .clicked()
                    {
                        app.commit_text_edit();
                        app.current_page_idx -= 1;
                        app.rebuild_page();
                    }
                    if ui
                        .add_enabled(app.current_page_idx + 1 < total, egui::Button::new("▶"))
                        .clicked()
                    {
                        app.commit_text_edit();
                        app.current_page_idx += 1;
                        app.rebuild_page();
                    }
                }
                ui.separator();
                ui.label(format!("Items: {}", app.current_page().items.len()));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(app.t("Fit")).clicked() {
                        app.pan = Vec2::ZERO;
                        app.set_zoom(1.0);
                    }
                    if ui.button("+").clicked() {
                        app.set_zoom(app.zoom + 0.15);
                    }
                    ui.label(format!("{:.0}%", app.zoom * 100.0));
                    if ui.button("−").clicked() {
                        app.set_zoom(app.zoom - 0.15);
                    }
                });
            });
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(Color32::from_rgb(0xef, 0xf1, 0xf5)))
        .show(ctx, |ui| {
            let avail = ui.available_rect_before_wrap();
            let page_size = Vec2::new(PAGE_W as f32 * app.zoom, PAGE_H as f32 * app.zoom);
            let top_left = Pos2::new(
                avail.center().x - page_size.x * 0.5 + app.pan.x,
                avail.top() + 22.0 + app.pan.y,
            );
            let page_rect = Rect::from_min_size(top_left, page_size);
            let resp = ui.allocate_rect(avail, Sense::click_and_drag());

            // Scroll / Ctrl+Scroll zoom
            let (scroll, ctrl, space, shift) = ctx.input(|i| {
                (
                    i.raw_scroll_delta,
                    i.modifiers.command,
                    i.key_down(egui::Key::Space),
                    i.modifiers.shift,
                )
            });
            if ctrl && scroll.y != 0.0 {
                app.set_zoom(app.zoom * if scroll.y > 0.0 { 1.1 } else { 0.9 });
            } else if scroll != Vec2::ZERO {
                app.pan += scroll;
            }

            let mut dirty: Option<DirtyRect> = None;

            // Pointer handling
            if app.tool == ActiveTool::Hand || space {
                if resp.dragged() {
                    app.pan += resp.drag_delta();
                }
            } else if let Some(pos) = resp.interact_pointer_pos() {
                let px = ((pos.x - page_rect.left()) / app.zoom) as f64;
                let py = ((pos.y - page_rect.top()) / app.zoom) as f64;
                let in_page = (0.0..=PAGE_W).contains(&px) && (0.0..=PAGE_H).contains(&py);

                match app.tool {
                    ActiveTool::Pen | ActiveTool::Pencil | ActiveTool::Highlighter => {
                        if in_page || app.live_stroke.is_some() {
                            let cx = px.clamp(0.0, PAGE_W);
                            let cy = py.clamp(0.0, PAGE_H);
                            let t_ms = app.stroke_started.elapsed().as_secs_f64() * 1000.0;
                            let ink_tool = match app.tool {
                                ActiveTool::Pencil => InkTool::Pencil,
                                ActiveTool::Highlighter => InkTool::Highlighter,
                                _ => InkTool::Pen,
                            };
                            if resp.drag_started() {
                                app.commit_text_edit();
                                app.stroke_started = Instant::now();
                                app.live_tool = ink_tool;
                                let mut buf = LiveStrokeBuffer::start(ink_tool);
                                buf.push(&PointerEvent {
                                    pointer_id: 0,
                                    source: InputSource::Mouse,
                                    phase: PointerPhase::Down,
                                    x: cx,
                                    y: cy,
                                    pressure: 0.5,
                                    tilt_x: 0.0,
                                    tilt_y: 0.0,
                                    twist: 0.0,
                                    eraser_tip: false,
                                    time_ms: 0.0,
                                });
                                app.live_stroke = Some(buf);
                                app.input_count_window += 1;
                            } else if resp.dragged() {
                                if let Some(buf) = &mut app.live_stroke {
                                    buf.push(&PointerEvent {
                                        pointer_id: 0,
                                        source: InputSource::Mouse,
                                        phase: PointerPhase::Move,
                                        x: cx,
                                        y: cy,
                                        pressure: 0.5,
                                        tilt_x: 0.0,
                                        tilt_y: 0.0,
                                        twist: 0.0,
                                        eraser_tip: false,
                                        time_ms: t_ms,
                                    });
                                    app.input_count_window += 1;
                                }
                            }
                            if let Some(buf) = &app.live_stroke {
                                let w_start = Instant::now();
                                let mut pts = buf.points.clone();
                                pts.extend_from_slice(&buf.predicted);
                                let style = StrokeStyle {
                                    tool: app.live_tool,
                                    width: app.width,
                                    smoothing: app.smoothing,
                                };
                                dirty = app.surface.paint_wet(
                                    &pts,
                                    style,
                                    &app.color,
                                    app.current_page().template,
                                );
                                app.wet_draw_us = w_start.elapsed().as_micros();
                            }
                        }
                    }
                    ActiveTool::ObjectEraser => {
                        if resp.drag_started() || resp.dragged() || resp.clicked() {
                            if let Some(idx) = app
                                .current_page()
                                .items
                                .iter()
                                .rposition(|it| hit_item(it, px, py))
                            {
                                app.push_history();
                                app.current_page_mut().items.remove(idx);
                                app.mark_changed();
                                app.rebuild_page();
                            }
                        }
                    }
                    ActiveTool::PixelEraser => {
                        if resp.drag_started() {
                            app.live_erase_pts = vec![RawSample::new(
                                px.clamp(0.0, PAGE_W),
                                py.clamp(0.0, PAGE_H),
                                0.5,
                            )];
                        } else if resp.dragged() {
                            app.live_erase_pts.push(RawSample::new(
                                px.clamp(0.0, PAGE_W),
                                py.clamp(0.0, PAGE_H),
                                0.5,
                            ));
                        }
                    }
                    ActiveTool::Shape => {
                        let p = (px.clamp(0.0, PAGE_W), py.clamp(0.0, PAGE_H));
                        if resp.drag_started() {
                            app.live_shape = Some((p, p));
                        } else if resp.dragged() {
                            if let Some((start, _)) = app.live_shape {
                                app.live_shape = Some((start, p));
                            }
                        }
                    }
                    ActiveTool::Lasso => {
                        let p = (px.clamp(0.0, PAGE_W), py.clamp(0.0, PAGE_H));
                        if resp.drag_started() {
                            if !app.selection.is_empty()
                                && app.current_page().items.iter().any(|it| {
                                    it.id()
                                        .is_some_and(|id| app.selection.iter().any(|s| s == id))
                                        && hit_item(it, px, py)
                                })
                            {
                                app.drag_move_last = Some(p);
                                app.drag_move_recorded = false;
                            } else {
                                app.selection.clear();
                                app.live_lasso = vec![p];
                            }
                        } else if resp.dragged() {
                            if let Some((lx, ly)) = app.drag_move_last {
                                let (dx, dy) = (p.0 - lx, p.1 - ly);
                                if dx.abs() > 0.1 || dy.abs() > 0.1 {
                                    if !app.drag_move_recorded {
                                        app.push_history();
                                        app.drag_move_recorded = true;
                                    }
                                    let sel = app.selection.clone();
                                    for it in &mut app.current_page_mut().items {
                                        if it.id().is_some_and(|id| sel.iter().any(|s| s == id)) {
                                            move_item(it, dx, dy);
                                        }
                                    }
                                    app.drag_move_last = Some(p);
                                    app.rebuild_page();
                                }
                            } else {
                                app.live_lasso.push(p);
                            }
                        }
                    }
                    ActiveTool::Text => {
                        if resp.clicked() && in_page {
                            if let Some(existing) =
                                app.current_page().items.iter().rev().find(|it| {
                                    matches!(it, Item::Text { .. }) && hit_item(it, px, py)
                                })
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
                                } = existing
                                {
                                    app.text_edit = Some(TextEditSession {
                                        item_id: id.clone(),
                                        x: *x,
                                        y: *y,
                                        w: *w,
                                        size: *size,
                                        weight: *weight,
                                        color: color.clone(),
                                        text: text.clone(),
                                    });
                                }
                            } else {
                                app.commit_text_edit();
                                app.text_edit = Some(TextEditSession {
                                    item_id: None,
                                    x: px.min(PAGE_W - 180.0),
                                    y: py.min(PAGE_H - 60.0),
                                    w: 280.0_f64.min(PAGE_W - px),
                                    size: 22.0,
                                    weight: 400,
                                    color: app.color.clone(),
                                    text: String::new(),
                                });
                            }
                        }
                    }
                    ActiveTool::Hand => {}
                }
            }

            // Finish gestures
            if resp.drag_stopped() {
                if let Some(mut buf) = app.live_stroke.take() {
                    let pts = buf.finalize();
                    if !pts.is_empty() {
                        app.push_history();
                        let item = Item::Stroke {
                            id: Some(new_id()),
                            ink_version: 2,
                            tool: app.live_tool,
                            color: app.color.clone(),
                            width: app.width,
                            smoothing: Some(app.smoothing),
                            points: pts,
                            erasures: Vec::new(),
                        };
                        let tpl = app.current_page().template;
                        dirty = app.surface.commit_stroke(&item, tpl);
                        app.current_page_mut().items.push(item);
                        app.mark_changed();
                    }
                }
                if !app.live_erase_pts.is_empty() {
                    let pts = std::mem::take(&mut app.live_erase_pts);
                    app.apply_pixel_eraser(pts);
                }
                if let Some(((x, y), (x2, y2))) = app.live_shape.take() {
                    if (x2 - x).hypot(y2 - y) > 4.0 {
                        app.push_history();
                        let shape_kind = app.shape_kind;
                        let width = app.width;
                        let color = app.color.clone();
                        app.current_page_mut().items.push(Item::Shape {
                            id: Some(new_id()),
                            shape: shape_kind,
                            x,
                            y,
                            x2,
                            y2,
                            width,
                            color,
                            erasures: Vec::new(),
                        });
                        app.mark_changed();
                        app.rebuild_page();
                    }
                }
                if app.drag_move_last.take().is_some() {
                    if app.drag_move_recorded {
                        app.mark_changed();
                    }
                    app.drag_move_recorded = false;
                }
                if !app.live_lasso.is_empty() {
                    let poly = std::mem::take(&mut app.live_lasso);
                    let mut picked = Vec::new();
                    for it in &app.current_page().items {
                        if it.is_locked() {
                            continue;
                        }
                        let hit = match it {
                            Item::Stroke { points, .. } => {
                                points.iter().any(|p| point_in_polygon(p.x, p.y, &poly))
                            }
                            _ => {
                                let b = item_bounds(it);
                                point_in_polygon(b.x + b.w * 0.5, b.y + b.h * 0.5, &poly)
                            }
                        };
                        if hit {
                            if let Some(id) = it.id() {
                                picked.push(id.to_string());
                            }
                        }
                    }
                    app.selection = picked;
                }
            }

            let _ = shift;
            app.upload_dirty(ctx, dirty);

            // Render shadow + page image
            let painter = ui.painter();
            painter.rect_filled(
                page_rect.translate(Vec2::new(0.0, 4.0)),
                2.0,
                Color32::from_rgba_unmultiplied(30, 50, 80, 28),
            );
            if let Some(tex) = &app.texture {
                painter.image(
                    tex.id(),
                    page_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }

            // Ruler visual guide
            if app.ruler {
                let r_rect = Rect::from_min_size(
                    page_rect.left_top() + Vec2::new(140.0, 170.0) * app.zoom,
                    Vec2::new(430.0, 48.0) * app.zoom,
                );
                painter.rect_filled(
                    r_rect,
                    2.0,
                    Color32::from_rgba_unmultiplied(182, 224, 248, 95),
                );
                painter.rect_stroke(
                    r_rect,
                    2.0,
                    Stroke::new(1.0_f32, Color32::from_rgb(0x61, 0x80, 0xa6)),
                    egui::StrokeKind::Inside,
                );
            }

            // Live shape preview
            if let Some(((x, y), (x2, y2))) = app.live_shape {
                let a = page_rect.left_top() + Vec2::new(x as f32, y as f32) * app.zoom;
                let b = page_rect.left_top() + Vec2::new(x2 as f32, y2 as f32) * app.zoom;
                let stroke = Stroke::new(
                    app.width as f32 * app.zoom,
                    Color32::from_rgb(0x31, 0x79, 0xdb),
                );
                match app.shape_kind {
                    ShapeKind::Rect => painter.rect_stroke(
                        Rect::from_two_pos(a, b),
                        0.0,
                        stroke,
                        egui::StrokeKind::Middle,
                    ),
                    _ => painter.line_segment([a, b], stroke),
                };
            }

            // Selection outlines
            for it in &app.current_page().items {
                if it
                    .id()
                    .is_some_and(|id| app.selection.iter().any(|s| s == id))
                {
                    let b = item_bounds(it);
                    let r = Rect::from_min_size(
                        page_rect.left_top() + Vec2::new(b.x as f32, b.y as f32) * app.zoom,
                        Vec2::new(b.w as f32, b.h as f32) * app.zoom,
                    );
                    painter.rect_stroke(
                        r,
                        0.0,
                        Stroke::new(1.5_f32, Color32::from_rgb(0x34, 0x85, 0xed)),
                        egui::StrokeKind::Outside,
                    );
                }
            }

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
            if let Some(sess) = &mut app.text_edit {
                let pos = page_rect.left_top() + Vec2::new(sess.x as f32, sess.y as f32) * app.zoom;
                let width = (sess.w as f32 * app.zoom).max(160.0);
                let mut done = false;
                egui::Area::new(egui::Id::new("inline_text_edit"))
                    .fixed_pos(pos)
                    .show(ctx, |ui| {
                        let te = ui.add(
                            egui::TextEdit::multiline(&mut sess.text)
                                .desired_width(width)
                                .hint_text("Type your note…"),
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
                            ui.monospace(format!("Scale: {:5.2} x", app.surface.scale));
                        });
                    });
            }
        });
}
