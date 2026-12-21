use crate::state::{ActiveTool, FreeInkApp, PALETTE};
use egui::{Color32, Sense, Stroke, Vec2};
use freeink_core::{parse_rgba8, tr, PageTemplate, ShapeKind};

pub fn draw_ribbon(app: &mut FreeInkApp, ctx: &egui::Context) {
    let lang = app.lang;
    egui::TopBottomPanel::top("freeink_ribbon")
        .exact_height(46.0)
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                for (tool, label) in [
                    (ActiveTool::Pen, "Pen"),
                    (ActiveTool::Pencil, "Pencil"),
                    (ActiveTool::Highlighter, "Highlighter"),
                ] {
                    if ui
                        .selectable_value(&mut app.tool, tool, tr(lang, label))
                        .clicked()
                    {
                        app.selection.clear();
                    }
                }

                let eraser_label = if app.last_eraser == ActiveTool::PixelEraser {
                    tr(lang, "Pixel eraser")
                } else {
                    tr(lang, "Object eraser")
                };
                ui.menu_button(eraser_label, |ui| {
                    if ui
                        .selectable_label(
                            app.last_eraser == ActiveTool::ObjectEraser,
                            tr(lang, "Object eraser"),
                        )
                        .clicked()
                    {
                        app.last_eraser = ActiveTool::ObjectEraser;
                        app.tool = ActiveTool::ObjectEraser;
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(
                            app.last_eraser == ActiveTool::PixelEraser,
                            tr(lang, "Pixel eraser"),
                        )
                        .clicked()
                    {
                        app.last_eraser = ActiveTool::PixelEraser;
                        app.tool = ActiveTool::PixelEraser;
                        ui.close_menu();
                    }
                });

                ui.separator();
                ui.selectable_value(&mut app.tool, ActiveTool::Lasso, tr(lang, "Lasso"));
                ui.menu_button(tr(lang, "Shapes"), |ui| {
                    for (kind, name) in [
                        (ShapeKind::Line, "Line"),
                        (ShapeKind::Arrow, "Arrow"),
                        (ShapeKind::Rect, "Rectangle"),
                        (ShapeKind::Ellipse, "Ellipse"),
                        (ShapeKind::Triangle, "Triangle"),
                    ] {
                        if ui
                            .selectable_label(
                                app.tool == ActiveTool::Shape && app.shape_kind == kind,
                                tr(lang, name),
                            )
                            .clicked()
                        {
                            app.shape_kind = kind;
                            app.tool = ActiveTool::Shape;
                            ui.close_menu();
                        }
                    }
                });
                ui.selectable_value(&mut app.tool, ActiveTool::Text, tr(lang, "Text"));
                ui.selectable_value(&mut app.tool, ActiveTool::Hand, tr(lang, "Pan"));
                ui.separator();
                ui.toggle_value(&mut app.ruler, tr(lang, "Ruler"));
                ui.separator();

                // Color swatches
                for hex in PALETTE {
                    let [r, g, b, _] = parse_rgba8(hex);
                    let selected = app.color.eq_ignore_ascii_case(hex);
                    let size = Vec2::splat(if selected { 22.0 } else { 18.0 });
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    let fill = Color32::from_rgb(r, g, b);
                    ui.painter().circle_filled(rect.center(), 8.0, fill);
                    if *hex == "#ffffff" {
                        ui.painter().circle_stroke(
                            rect.center(),
                            8.0,
                            Stroke::new(1.0_f32, Color32::from_rgb(0xca, 0xd1, 0xdb)),
                        );
                    }
                    if selected {
                        ui.painter().circle_stroke(
                            rect.center(),
                            10.5,
                            Stroke::new(2.0_f32, Color32::from_rgb(0x31, 0x79, 0xdb)),
                        );
                    }
                    if resp.clicked() {
                        app.set_color(hex);
                    }
                }

                // Custom HSV color picker trigger
                let [cr, cg, cb, _] = parse_rgba8(&app.color);
                if ui
                    .add(egui::Button::new("🎨").fill(Color32::from_rgb(cr, cg, cb)))
                    .on_hover_text(app.t("Custom color"))
                    .clicked()
                {
                    app.color_picker.open = !app.color_picker.open;
                }

                ui.separator();
                if app.tool == ActiveTool::PixelEraser {
                    ui.add(
                        egui::Slider::new(&mut app.eraser_width, 2.0..=100.0)
                            .text(tr(lang, "Width")),
                    );
                } else {
                    ui.add(egui::Slider::new(&mut app.width, 1.0..=24.0).text(tr(lang, "Width")));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let current_tpl = app.current_page().template;
                    ui.menu_button(app.t("Paper"), |ui| {
                        for (tpl, name) in [
                            (PageTemplate::Ruled, "Ruled paper"),
                            (PageTemplate::Blank, "Blank paper"),
                            (PageTemplate::Graph, "Graph paper"),
                            (PageTemplate::Dots, "Dot grid"),
                            (PageTemplate::Dark, "Blackboard"),
                            (PageTemplate::Music, "Music staff"),
                        ] {
                            if ui
                                .selectable_label(current_tpl == tpl, app.t(name))
                                .clicked()
                            {
                                app.push_history();
                                app.current_page_mut().template = tpl;
                                app.mark_changed();
                                app.rebuild_page();
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button(app.t("Apply to all pages")).clicked() {
                            app.push_history();
                            for p in &mut app.current_note_mut().pages {
                                p.template = current_tpl;
                            }
                            app.mark_changed();
                            app.rebuild_page();
                            ui.close_menu();
                        }
                    });
                });
            });
        });

    if app.color_picker.open {
        let mut keep_open = true;
        egui::Window::new(app.t("Custom color"))
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(false)
            .default_width(250.0)
            .show(ctx, |ui| {
                let mut changed = false;
                changed |= ui
                    .add(
                        egui::Slider::new(&mut app.color_picker.h, 0.0..=359.0)
                            .text(tr(lang, "Hue")),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut app.color_picker.s, 0.0..=1.0)
                            .text(tr(lang, "Saturation")),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut app.color_picker.v, 0.0..=1.0)
                            .text(tr(lang, "Brightness")),
                    )
                    .changed();
                if changed {
                    app.sync_picker_hex();
                }
                ui.horizontal(|ui| {
                    ui.label(app.t("Hex color"));
                    let resp = ui.text_edit_singleline(&mut app.color_picker.hex_input);
                    if resp.changed() {
                        let candidate = app.color_picker.hex_input.clone();
                        app.set_color(&candidate);
                    }
                });
                let [r, g, b, _] = parse_rgba8(&app.color);
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
                ui.painter()
                    .rect_filled(rect, 4.0, Color32::from_rgb(r, g, b));
            });
        if !keep_open {
            app.color_picker.open = false;
        }
    }
}
