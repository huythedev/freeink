use crate::state::{ActiveTool, FreeInkApp, PALETTE};
use crate::ui::bar;
use egui::{vec2, Align2, Button, Color32, FontId, Pos2, Sense, Stroke, Ui, Vec2};
use freeink_core::{parse_rgba8, tr, ShapeKind};

pub fn draw_ribbon(app: &mut FreeInkApp, ctx: &egui::Context) {
    let lang = app.lang;
    let width = ctx.available_rect().width();
    let stacked = width < 815.;
    let labels = width >= 1090.;
    let height = if stacked {
        92.
    } else if labels {
        76.
    } else {
        58.
    };
    egui::TopBottomPanel::top("freeink_ribbon")
        .exact_height(height)
        .frame(bar(ctx))
        .show(ctx, |ui| {
            if stacked {
                ui.add_space(4.);
                ui.spacing_mut().item_spacing.y = 4.;
                ui.horizontal(|ui| tools(app, ui, false));
                ui.horizontal(|ui| ink_controls(app, ui));
            } else {
                ui.horizontal_centered(|ui| {
                    tools(app, ui, labels);
                    ui.separator();
                    ink_controls(app, ui);
                });
            }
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
                            .show_value(false)
                            .text(tr(lang, "Hue")),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut app.color_picker.s, 0.0..=1.0)
                            .show_value(false)
                            .text(tr(lang, "Saturation")),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut app.color_picker.v, 0.0..=1.0)
                            .show_value(false)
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

fn tools(app: &mut FreeInkApp, ui: &mut Ui, labels: bool) {
    use ActiveTool::*;
    let eraser = app.last_eraser;
    let lang = app.lang;
    ui.spacing_mut().item_spacing.x = 3.;
    ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    let height = if labels { 58. } else { 38. };
    let font = FontId::proportional(12.);
    for (tool, name, shortcut) in [
        (Some(Pen), "Pen", "P"),
        (Some(Pencil), "Pencil", "K"),
        (Some(Highlighter), "Highlighter", "H"),
        (Some(eraser), "Eraser", "E"),
        (Some(Lasso), "Lasso", "L"),
        (Some(Shape), "Shapes", "S"),
        (Some(Text), "Text", "T"),
        (Some(Hand), "Pan", "V"),
        (None, "Ruler", ""),
    ] {
        let label = app.t(name);
        let width = if labels {
            let size = ui
                .painter()
                .layout_no_wrap(label.clone(), font.clone(), Color32::WHITE)
                .size();
            (size.x + 16.).max(55.)
        } else {
            38.
        };
        let selected = tool.map_or(app.ruler, |t| t == app.tool);
        let mut button = Button::new("")
            .min_size(vec2(width, height))
            .corner_radius(9)
            .stroke(Stroke::NONE);
        if selected {
            button = button.fill(ui.visuals().selection.bg_fill);
        }
        let resp = match tool {
            Some(ObjectEraser | PixelEraser) => {
                egui::menu::menu_custom_button(ui, button, |ui| {
                    for (kind, name) in [
                        (ObjectEraser, "Object eraser"),
                        (PixelEraser, "Pixel eraser"),
                    ] {
                        if ui
                            .selectable_label(app.last_eraser == kind, tr(lang, name))
                            .clicked()
                        {
                            app.last_eraser = kind;
                            app.tool = kind;
                            app.selection.clear();
                            ui.close_menu();
                        }
                    }
                })
                .response
            }
            Some(Shape) => {
                egui::menu::menu_custom_button(ui, button, |ui| {
                    for (kind, name) in [
                        (ShapeKind::Line, "Line"),
                        (ShapeKind::Arrow, "Arrow"),
                        (ShapeKind::Rect, "Rectangle"),
                        (ShapeKind::Ellipse, "Ellipse"),
                        (ShapeKind::Triangle, "Triangle"),
                    ] {
                        if ui
                            .selectable_label(app.shape_kind == kind, tr(lang, name))
                            .clicked()
                        {
                            app.shape_kind = kind;
                            app.tool = Shape;
                            app.selection.clear();
                            ui.close_menu();
                        }
                    }
                })
                .response
            }
            _ => {
                let resp = ui.add(button);
                if resp.clicked() {
                    if let Some(tool) = tool {
                        app.tool = tool;
                        if tool != Lasso {
                            app.selection.clear();
                        }
                    } else {
                        app.ruler = !app.ruler;
                    }
                }
                resp
            }
        };
        let color = if selected || resp.hovered() {
            ui.visuals().hyperlink_color
        } else {
            ui.visuals().text_color()
        };
        let center = resp.rect.center();
        let origin = center - vec2(12., if labels { 21. } else { 12. });
        tool_icon(ui.painter(), origin, tool, color);
        if labels {
            ui.painter().text(
                center + vec2(0., 14.),
                Align2::CENTER_CENTER,
                &label,
                font.clone(),
                color,
            );
        }
        if matches!(tool, Some(Shape | ObjectEraser | PixelEraser)) {
            let c = resp.rect.right_top() + vec2(-6., 9.);
            ui.painter().add(egui::Shape::line(
                vec![c - vec2(3., 1.), c + vec2(0., 2.), c + vec2(3., -1.)],
                Stroke::new(1.4_f32, color),
            ));
        }
        let name = match tool {
            Some(ObjectEraser) => app.t("Object eraser"),
            Some(PixelEraser) => app.t("Pixel eraser"),
            None => app.t("Ruler: draw straight lines"),
            _ => label,
        };
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &name)
        });
        resp.on_hover_text(if shortcut.is_empty() {
            name
        } else {
            format!("{name}   {shortcut}")
        });
    }
}

fn tool_icon(p: &egui::Painter, origin: Pos2, tool: Option<ActiveTool>, color: Color32) {
    use ActiveTool::*;
    let stroke = Stroke::new(1.65_f32, color);
    let line = |path: &[[i8; 2]]| {
        p.add(egui::Shape::line(
            path.iter()
                .map(|[x, y]| origin + vec2(*x as f32, *y as f32))
                .collect(),
            stroke,
        ));
    };
    match tool {
        Some(Pen) => {
            line(&[
                [3, 21],
                [6, 9],
                [14, 5],
                [19, 10],
                [15, 18],
                [3, 21],
                [10, 14],
            ]);
            line(&[[14, 5], [17, 2], [22, 7], [19, 10]]);
            p.circle_stroke(origin + vec2(11., 13.), 2., stroke);
        }
        Some(Pencil) => {
            line(&[[3, 21], [4, 16], [17, 3], [21, 7], [8, 20], [3, 21]]);
            line(&[[14, 6], [18, 10]]);
            line(&[[4, 16], [8, 20]]);
        }
        Some(Highlighter) => {
            line(&[[15, 2], [5, 12], [12, 19], [22, 9]]);
            line(&[[7, 14], [3, 18], [8, 18], [10, 17]]);
            line(&[[2, 21], [16, 21]]);
        }
        Some(ObjectEraser | PixelEraser) => {
            line(&[[7, 20], [2, 15], [14, 3], [21, 10], [11, 20], [7, 20]]);
            line(&[[7, 10], [14, 17]]);
            line(&[[11, 20], [22, 20]]);
        }
        Some(Lasso) => {
            p.add(egui::Shape::ellipse_stroke(
                origin + vec2(12., 10.),
                vec2(9., 6.),
                stroke,
            ));
            p.circle_stroke(origin + vec2(6., 16.), 2.5, stroke);
            line(&[[8, 17], [11, 21], [16, 21], [18, 19]]);
        }
        Some(Shape) => {
            p.circle_stroke(origin + vec2(8., 8.), 5., stroke);
            line(&[[11, 11], [21, 11], [21, 21], [11, 21], [11, 11]]);
        }
        Some(Text) => {
            line(&[[4, 8], [4, 4], [20, 4], [20, 8]]);
            line(&[[12, 4], [12, 20]]);
            line(&[[8, 20], [16, 20]]);
        }
        Some(Hand) => {
            line(&[
                [7, 13],
                [7, 6],
                [9, 5],
                [10, 6],
                [10, 11],
                [10, 3],
                [12, 2],
                [13, 3],
                [13, 11],
                [13, 5],
                [15, 4],
                [16, 5],
                [16, 12],
                [16, 8],
                [18, 7],
                [19, 8],
                [19, 17],
                [16, 21],
                [10, 21],
                [3, 13],
                [4, 11],
                [7, 13],
            ]);
        }
        None => {
            line(&[[2, 16], [16, 2], [22, 8], [8, 22], [2, 16]]);
            for i in [5, 8, 11, 14] {
                line(&[[i, 18 - i], [i + 2, 20 - i]]);
            }
        }
    }
}

fn ink_controls(app: &mut FreeInkApp, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 3.;
    let size = if ui.available_width() >= 432. {
        29.
    } else {
        25.
    };
    let names = [
        "Black", "Red", "Orange", "Green", "Blue", "Purple", "Pink", "White",
    ];
    for (hex, name) in PALETTE.iter().zip(names) {
        let name = app.t(name);
        let [r, g, b, _] = parse_rgba8(hex);
        let selected = app.color.eq_ignore_ascii_case(hex);
        let (rect, resp) = ui.allocate_exact_size(vec2(size, 36.), Sense::click());
        let fill = Color32::from_rgb(r, g, b);
        let radius = size * 0.35;
        ui.painter().circle_filled(rect.center(), radius, fill);
        ui.painter()
            .circle_stroke(rect.center(), radius, ui.visuals().window_stroke);
        if selected || resp.hovered() {
            ui.painter().circle_stroke(
                rect.center(),
                radius + 2.5,
                Stroke::new(2_f32, ui.visuals().hyperlink_color),
            );
        }
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &name)
        });
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(name)
            .clicked()
        {
            app.set_color(hex);
        }
    }
    let custom = !PALETTE.contains(&app.color.as_str());
    let [r, g, b, _] = parse_rgba8(&app.color);
    let button = Button::new(if custom { "" } else { "+" })
        .corner_radius(16)
        .min_size(vec2(30., 30.));
    let button = if custom {
        button
            .fill(Color32::from_rgb(r, g, b))
            .stroke(ui.visuals().selection.stroke)
    } else {
        button
    };
    let response = ui.add(button);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, app.t("Custom color"))
    });
    if response.on_hover_text(app.t("Custom color")).clicked() {
        app.color_picker.open = !app.color_picker.open;
    }
    ui.separator();
    let is_text = app.tool == ActiveTool::Text;
    let label = app.t(if is_text { "Size" } else { "Width" });
    if ui.available_width() > 218. {
        ui.label(&label);
    }
    ui.spacing_mut().slider_width = (ui.available_width() - 84.).clamp(54., 145.);
    ui.spacing_mut().interact_size.y = 20.;
    ui.spacing_mut().button_padding.y = 1.;
    let accent = ui.visuals().hyperlink_color;
    ui.spacing_mut().slider_rail_height = 5.;
    ui.visuals_mut().widgets.inactive.fg_stroke = Stroke::new(2_f32, accent);
    ui.visuals_mut().selection.bg_fill = accent;
    let slider = if app.tool == ActiveTool::PixelEraser {
        egui::Slider::new(&mut app.eraser_width, 2.0..=100.)
    } else if is_text {
        // An opened file may hold larger letters; showing them must not shrink them.
        egui::Slider::new(&mut app.width, 8.0..=96.)
            .step_by(1.)
            .clamping(egui::SliderClamping::Edits)
    } else {
        egui::Slider::new(&mut app.width, 1.0..=24.)
    };
    ui.add(slider.suffix(" px").trailing_fill(true))
        .on_hover_text(label);
}
