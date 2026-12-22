use crate::state::{handles, is_selected, ActiveTool, FreeInkApp, TextEditSession, PAGE_MARGIN};
use crate::ui::{bar, divider, draw_lines, icon_button, menu_arrow, menu_title, FOOT_HEIGHT};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};
use freeink_core::{parse_rgba8, BoxRect, Item, Page, ResizeHandle, ShapeKind, PAGE_W};
use freeink_ink::{RawSample, StrokeStyle};
use freeink_input::{InputSource, PointerEvent, PointerPhase};
use freeink_render::render_items;
use std::time::Instant;

mod gesture;

use gesture::pointer_events;

impl FreeInkApp {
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
                        if ui.button(self.t("Copy")).clicked() {
                            self.copy_selection();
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

            // Two fingers move and zoom the page. The first one may have begun to draw just before.
            let touches = ctx.multi_touch();
            let fingers = touches.filter(|t| {
                let pressed = ctx.input(|i| i.pointer.press_start_time());
                let together = pressed.is_none_or(|first| t.start_time - first < 0.3);
                app.palm.accepts_touch(t.start_time * 1000.0) && (app.drawing.is_none() || together)
            });
            if fingers.is_some() && app.drawing == Some(InputSource::Touch) {
                app.discard_gesture();
            }

            // The wheel scrolls. With Ctrl it zooms, and so do two fingers on a touchpad.
            let (scroll, zoom, space, pointer) = ctx.input(|i| {
                let ctrl = i.modifiers.ctrl || i.modifiers.command;
                let palm = touches.is_some() && fingers.is_none();
                (
                    if ctrl { Vec2::ZERO } else { i.raw_scroll_delta },
                    if palm { 1.0 } else { i.zoom_delta() },
                    i.key_down(egui::Key::Space),
                    i.pointer.hover_pos(),
                )
            });
            let panning = (app.tool == ActiveTool::Hand || space) && app.drawing.is_none();
            let before = (app.pan, app.zoom);
            if resp.hovered() {
                let center = fingers.map(|t| t.center_pos).or(pointer);
                app.zoom_at(
                    app.zoom * zoom,
                    center.unwrap_or(avail.center()) - avail.min,
                );
                app.pan += scroll + fingers.map_or(Vec2::ZERO, |t| t.translation_delta);
            }
            if panning && resp.dragged() && fingers.is_none() {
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
                    let moving = panning || fingers.is_some();
                    if (moving && !sample.eraser_tip) || popup_open || !on_canvas {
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

#[cfg(test)]
mod monkey;
#[cfg(test)]
mod tests;
