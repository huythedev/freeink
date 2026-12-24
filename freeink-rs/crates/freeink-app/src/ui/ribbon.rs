use crate::state::{ActiveTool, FreeInkApp, PALETTE};
use crate::ui::tour::mark;
use crate::ui::{bar, chevron, divider, field, motion};
use egui::{vec2, Align2, Button, Color32, FontId, Pos2, Sense, Stroke, Ui};
use freeink_core::{hsv_to_hex, parse_rgba8, tr, ShapeKind};

pub fn draw_ribbon(app: &mut FreeInkApp, ctx: &egui::Context) {
    // The row for the text of a Word file is longer. All tools keep one height, or the page would
    // jump.
    let more = if app.word.is_some() { 300. } else { 0. };
    let width = ctx.available_rect().width() - more;
    let stacked = width < 815.;
    let labels = width >= 1150.;
    let height = if stacked {
        98.
    } else if labels {
        78.
    } else {
        60.
    };
    egui::TopBottomPanel::top("freeink_ribbon")
        .exact_height(height)
        .frame(bar(ctx))
        .show(ctx, |ui| {
            if stacked {
                ui.add_space(8.);
                ui.spacing_mut().item_spacing.y = 6.;
                ui.horizontal(|ui| tools(app, ui, false));
                let ink = ui.horizontal(|ui| ink_controls(app, ui));
                mark(ui, "Colors", ink.response.rect);
            } else {
                ui.horizontal_centered(|ui| {
                    ui.scope(|ui| tools(app, ui, labels));
                    divider(ui);
                    let ink = ui.scope(|ui| ink_controls(app, ui));
                    mark(ui, "Colors", ink.response.rect);
                });
            }
        });
}

/// Under the `+` button that opens it. Each slider shows the colors it leads to.
fn color_window(app: &mut FreeInkApp, ctx: &egui::Context, button: egui::Rect) {
    let mut keep_open = true;
    let title = egui::RichText::new(app.t("Custom color")).font(crate::ui::bold(15.));
    egui::Window::new(title)
        .id(egui::Id::new("custom_color"))
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::CENTER_TOP)
        .default_pos(button.center_bottom() + vec2(0., 36.))
        .default_width(260.)
        .show(ctx, |ui| {
            let color = |h: f32, s: f32, v: f32| {
                let [r, g, b, _] = parse_rgba8(&hsv_to_hex(h.into(), s.into(), v.into()));
                Color32::from_rgb(r, g, b)
            };
            let names = [app.t("Hue"), app.t("Saturation"), app.t("Brightness")];
            let hex_name = app.t("Hex color");
            let picker = &mut app.color_picker;
            let (h, s, v) = (picker.h, picker.s, picker.v);
            let mut changed = false;
            let mut typed = false;
            egui::Grid::new("custom_color")
                .num_columns(2)
                .spacing([14., 10.])
                .show(ui, |ui| {
                    let [hue, saturation, brightness] = names;
                    ui.label(hue);
                    changed |= color_slider(ui, &mut picker.h, 359., |t| color(t * 359., 1., 1.));
                    ui.end_row();
                    ui.label(saturation);
                    changed |= color_slider(ui, &mut picker.s, 1., |t| color(h, t, v.max(0.4)));
                    ui.end_row();
                    ui.label(brightness);
                    changed |= color_slider(ui, &mut picker.v, 1., |t| color(h, s, t));
                    ui.end_row();
                    ui.label(hex_name);
                    ui.horizontal(|ui| {
                        let hex = egui::TextEdit::singleline(&mut picker.hex_input);
                        typed = field(ui, hex.desired_width(96.)).changed();
                        let size = vec2(ui.available_width(), 34.);
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        let line = ui.visuals().window_stroke;
                        let fill = color(picker.h, picker.s, picker.v);
                        let inside = egui::StrokeKind::Inside;
                        ui.painter().rect(rect, 8., fill, line, inside);
                    });
                    ui.end_row();
                });
            if changed {
                app.sync_picker_hex();
            }
            if typed {
                let typed = app.color_picker.hex_input.clone();
                app.set_color(&typed);
            }
        });
    if !keep_open {
        app.color_picker.open = false;
    }
}

fn color_slider(ui: &mut Ui, value: &mut f32, max: f32, color: impl Fn(f32) -> Color32) -> bool {
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = 170.;
        ui.spacing_mut().slider_rail_height = 0.;
        ui.spacing_mut().interact_size.y = 22.;
        let w = &mut ui.visuals_mut().widgets;
        for w in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            w.bg_fill = Color32::WHITE;
            w.fg_stroke = Stroke::new(1.5_f32, Color32::from_rgb(35, 49, 72));
        }
        let below = ui.painter().add(egui::Shape::Noop);
        let slider = ui.add(egui::Slider::new(value, 0.0..=max).show_value(false));
        let rail = slider
            .rect
            .shrink2(vec2(5., (slider.rect.height() - 10.) / 2.));
        let mut mesh = egui::Mesh::default();
        for i in 0..=24_u32 {
            let t = i as f32 / 24.;
            let x = rail.left() + rail.width() * t;
            mesh.colored_vertex(Pos2::new(x, rail.top()), color(t));
            mesh.colored_vertex(Pos2::new(x, rail.bottom()), color(t));
            if i > 0 {
                mesh.add_triangle(2 * i - 2, 2 * i - 1, 2 * i);
                mesh.add_triangle(2 * i - 1, 2 * i, 2 * i + 1);
            }
        }
        let end = |at, t| egui::Shape::circle_filled(at, 5., color(t));
        let shapes = vec![
            end(rail.left_center(), 0.),
            end(rail.right_center(), 1.),
            mesh.into(),
        ];
        ui.painter().set(below, egui::Shape::Vec(shapes));
        slider.changed()
    })
    .inner
}

fn tools(app: &mut FreeInkApp, ui: &mut Ui, labels: bool) {
    use ActiveTool::*;
    let eraser = app.last_eraser;
    let lang = app.lang;
    ui.spacing_mut().item_spacing.x = 4.;
    ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    let height = if labels { 58. } else { 38. };
    let font = FontId::proportional(12.);
    let below = ui.painter().add(egui::Shape::Noop);
    let mut first = None;
    for (tool, name, shortcut) in [
        (Some(Pen), "Pen", "P"),
        (Some(Pencil), "Pencil", "K"),
        (Some(Highlighter), "Highlighter", "H"),
        (Some(eraser), "Eraser", "E"),
        (Some(Lasso), "Lasso", "L"),
        (Some(Shape), "Shapes", "S"),
        (Some(Text), "Text", "T"),
        (Some(Hand), "Pan", "V"),
        (None, "Ruler", "R"),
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
            // The mark slides from tool to tool. The ruler can be on beside them.
            let ruler = ui.visuals().selection.bg_fill;
            button = button.fill(tool.map_or(ruler, |_| Color32::TRANSPARENT));
        }
        let resp = match tool {
            Some(ObjectEraser | PixelEraser) => {
                egui::menu::menu_custom_button(ui, button, |ui| {
                    crate::ui::roomy_menu(ui);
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
            // The first click takes it, another one opens its menu.
            Some(Highlighter) if app.tool == Highlighter => {
                egui::menu::menu_custom_button(ui, button, |ui| {
                    crate::ui::roomy_menu(ui);
                    for (follow, name) in [(true, "Along the text"), (false, "Freely")] {
                        if ui
                            .selectable_label(app.follow_text == follow, tr(lang, name))
                            .clicked()
                        {
                            app.follow_text = follow;
                            ui.close_menu();
                        }
                    }
                })
                .response
            }
            Some(Shape) => {
                egui::menu::menu_custom_button(ui, button, |ui| {
                    crate::ui::roomy_menu(ui);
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
        mark(ui, name, resp.rect);
        let start = *first.get_or_insert(resp.rect);
        if selected && tool.is_some() {
            motion::slide_mark(ui, egui::Id::new("tool"), below, start, resp.rect);
        }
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
        if matches!(tool, Some(Highlighter | Shape | ObjectEraser | PixelEraser)) {
            let x = if labels {
                center.x + 21.
            } else {
                resp.rect.right() - 6.
            };
            chevron(ui.painter(), Pos2::new(x, origin.y + 3.), color);
        }
        let name = match tool {
            Some(ObjectEraser) => app.t("Object eraser"),
            Some(PixelEraser) => app.t("Pixel eraser"),
            Some(Highlighter) if app.follow_text => app.t("Highlighter: along the text"),
            None => app.t("Ruler: draw straight lines"),
            _ => label,
        };
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &name)
        });
        resp.on_hover_text(format!("{name}   {shortcut}"));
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

/// The eight colors. Returns the one that was chosen.
pub fn palette(app: &FreeInkApp, ui: &mut Ui, current: &str) -> Option<&'static str> {
    ui.spacing_mut().item_spacing.x = 3.;
    let size = if ui.available_width() >= 432. {
        29.
    } else {
        25.
    };
    let mut chosen = None;
    let names = [
        "Black", "Red", "Orange", "Green", "Blue", "Purple", "Pink", "White",
    ];
    for (hex, name) in PALETTE.iter().zip(names) {
        let name = app.t(name);
        let [r, g, b, _] = parse_rgba8(hex);
        let selected = current.eq_ignore_ascii_case(hex);
        let (rect, resp) = ui.allocate_exact_size(vec2(size, 36.), Sense::click());
        let fill = Color32::from_rgb(r, g, b);
        let radius = size * 0.35;
        // Visible around black ink in the dark theme and white ink in the light one.
        let edge = if ui.visuals().dark_mode {
            Color32::from_white_alpha(70)
        } else {
            Color32::from_black_alpha(55)
        };
        ui.painter()
            .circle(rect.center(), radius, fill, Stroke::new(1_f32, edge));
        let around = selected || resp.hovered();
        let around = ui.ctx().animate_bool_responsive(resp.id, around);
        if around > 0. {
            let line = ui.visuals().hyperlink_color.gamma_multiply(around);
            let line = Stroke::new(2_f32, line);
            ui.painter()
                .circle_stroke(rect.center(), radius + 2.5 * around, line);
        }
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &name)
        });
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(name)
            .clicked()
        {
            chosen = Some(*hex);
        }
    }
    chosen
}

fn ink_controls(app: &mut FreeInkApp, ui: &mut Ui) {
    if app.word.is_some() && app.tool == ActiveTool::Text {
        return crate::ui::word_bar::word_controls(app, ui);
    }
    if let Some(hex) = palette(app, ui, &app.color) {
        app.set_color(hex);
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
    let response = ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 30.;
        ui.spacing_mut().button_padding = vec2(0., 0.);
        ui.add(button)
    });
    let response = response.inner;
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, app.t("Custom color"))
    });
    let button = response.rect;
    if response.on_hover_text(app.t("Custom color")).clicked() {
        app.color_picker.open = !app.color_picker.open;
    }
    if app.color_picker.open {
        color_window(app, ui.ctx(), button);
    }
    divider(ui);
    if app.tool == ActiveTool::Text {
        let (current, width) = (app.font.clone(), ui.available_width() - 74.);
        let width = width.clamp(70., 150.);
        if let Some(font) = crate::ui::fonts::font_menu(app, ui, Some(&current), true, width) {
            app.font = font;
        }
        let label = app.t("Size");
        let (size, limits) = app.tool_size();
        let field = egui::DragValue::new(size)
            .range(limits)
            .speed(0.25)
            .fixed_decimals(0)
            .suffix(" px")
            // An opened file may hold larger letters; showing them must not shrink them.
            .clamp_existing_to_range(false);
        ui.add(field).on_hover_text(label);
        return;
    }
    let label = app.t("Width");
    if ui.available_width() > 218. {
        ui.label(&label);
        ui.add_space(6.);
    }
    ui.spacing_mut().slider_width = (ui.available_width() - 84.).clamp(54., 145.);
    ui.spacing_mut().interact_size.y = 20.;
    ui.spacing_mut().button_padding.y = 1.;
    let accent = ui.visuals().hyperlink_color;
    ui.spacing_mut().slider_rail_height = 5.;
    ui.visuals_mut().widgets.inactive.fg_stroke = Stroke::new(2_f32, accent);
    ui.visuals_mut().selection.bg_fill = accent;
    let (size, limits) = app.tool_size();
    let slider = egui::Slider::new(size, limits);
    ui.add(slider.suffix(" px").trailing_fill(true))
        .on_hover_text(label);
}
