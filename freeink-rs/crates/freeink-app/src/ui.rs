use egui::{
    vec2, Button, Color32, FontId, Frame, Margin, Painter, Pos2, Response, RichText, Sense, Stroke,
    TextEdit, TextStyle, Ui,
};
use freeink_core::PageTemplate;
use freeink_render::fontdb;

pub mod backup;
pub mod cloud;
pub mod fonts;
pub mod help;
pub mod modals;
pub mod motion;
pub mod print;
pub mod report;
pub mod ribbon;
pub mod sidebar;
pub mod topbar;
pub mod tour;
pub mod update;
pub mod word_bar;

pub const BLUE: Color32 = Color32::from_rgb(38, 101, 211);
/// The sidebar's foot and the status bar share one top edge.
pub const FOOT_HEIGHT: f32 = 50.;
pub const HEAD_HEIGHT: f32 = 60.;

fn font_data(db: &fontdb::Database, font: fontdb::ID) -> Option<egui::FontData> {
    db.with_face_data(font, |bytes, index| {
        let mut data = egui::FontData::from_owned(bytes.to_vec());
        data.index = index;
        data
    })
}

pub fn configure(ctx: &egui::Context, resources: &freeink_render::RenderResources) {
    // The bundled egui fonts lack Vietnamese vowels with tone marks.
    let text = resources.text.borrow();
    let db = text.font_system.db();
    let mut fonts = egui::FontDefinitions::default();
    for (family, names) in [
        (
            egui::FontFamily::Proportional,
            [
                "SegoeUI",
                "HelveticaNeue",
                "ArialMT",
                "NotoSans-Regular",
                "DejaVuSans",
            ],
        ),
        (
            egui::FontFamily::Name("bold".into()),
            [
                "SegoeUI-Semibold",
                "HelveticaNeue-Bold",
                "Arial-BoldMT",
                "NotoSans-Bold",
                "DejaVuSans-Bold",
            ],
        ),
    ] {
        let mut fallback = fonts.families[&egui::FontFamily::Proportional].clone();
        if let Some(face) = names
            .iter()
            .find_map(|name| db.faces().find(|face| face.post_script_name == *name))
        {
            if let Some(data) = font_data(db, face.id) {
                fonts
                    .font_data
                    .insert(face.post_script_name.clone(), data.into());
                fallback.insert(0, face.post_script_name.clone());
            }
        }
        fonts.families.insert(family, fallback);
    }
    ctx.set_fonts(fonts);
    // Ctrl and + zooms the page, not the buttons.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.all_styles_mut(|style| {
        style.animation_time = motion::TIME;
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.button_padding = vec2(12., 6.);
        style.spacing.interact_size.y = 34.;
        style.spacing.window_margin = Margin::same(18);
        style.spacing.menu_margin = Margin::same(8);
        style.spacing.menu_spacing = 6.;
        for key in [TextStyle::Body, TextStyle::Button] {
            style.text_styles.insert(key, FontId::proportional(14.));
        }

        let v = &mut style.visuals;
        let dark = v.dark_mode;
        let tone = |light, night| if dark { night } else { light };
        let ink = tone(
            Color32::from_rgb(35, 49, 72),
            Color32::from_rgb(230, 236, 247),
        );
        let line = tone(
            Color32::from_rgb(220, 227, 237),
            Color32::from_rgb(61, 73, 91),
        );
        let accent = tone(BLUE, Color32::from_rgb(137, 185, 255));
        v.panel_fill = tone(Color32::WHITE, Color32::from_rgb(32, 39, 53));
        v.window_fill = v.panel_fill;
        v.window_stroke = Stroke::new(1_f32, line);
        v.window_corner_radius = 14.into();
        v.menu_corner_radius = 10.into();
        v.window_highlight_topmost = false;
        v.extreme_bg_color = tone(
            Color32::from_rgb(246, 248, 252),
            Color32::from_rgb(25, 31, 43),
        );
        v.faint_bg_color = tone(
            Color32::from_rgb(235, 240, 247),
            Color32::from_rgb(20, 25, 35),
        );
        v.selection.bg_fill = tone(
            Color32::from_rgb(227, 238, 255),
            Color32::from_rgb(42, 66, 104),
        );
        v.selection.stroke = Stroke::new(1.5_f32, accent);
        v.hyperlink_color = accent;
        v.interact_cursor = Some(egui::CursorIcon::PointingHand);
        v.error_fg_color = tone(
            Color32::from_rgb(190, 40, 54),
            Color32::from_rgb(255, 133, 138),
        );
        v.warn_fg_color = tone(
            Color32::from_rgb(154, 84, 0),
            Color32::from_rgb(245, 184, 96),
        );
        let shadow = |y, blur, light, night| egui::epaint::Shadow {
            offset: [0, y],
            blur,
            spread: 0,
            color: Color32::from_black_alpha(if dark { night } else { light }),
        };
        v.window_shadow = shadow(12, 40, 45, 120);
        v.popup_shadow = shadow(6, 20, 32, 100);
        let button = tone(
            Color32::from_rgb(238, 242, 248),
            Color32::from_rgb(45, 54, 72),
        );
        let hovered = tone(
            Color32::from_rgb(224, 231, 242),
            Color32::from_rgb(58, 69, 91),
        );
        let w = &mut v.widgets;
        for widget in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            widget.corner_radius = 8.into();
            widget.expansion = 0.;
            widget.fg_stroke.color = ink;
            widget.bg_stroke = Stroke::NONE;
            widget.bg_fill = line;
            widget.weak_bg_fill = button;
        }
        w.noninteractive.bg_stroke = Stroke::new(1_f32, line);
        w.hovered.weak_bg_fill = hovered;
        w.active.weak_bg_fill = v.selection.bg_fill;
        w.open.weak_bg_fill = v.selection.bg_fill;
    });
}

pub fn bar(ctx: &egui::Context) -> Frame {
    Frame::NONE
        .fill(ctx.style().visuals.panel_fill)
        .inner_margin(Margin::symmetric(16, 0))
}

/// A short line between two groups; one as tall as the bar would cut it into boxes.
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(13., 24.), Sense::hover());
    let line = ui.visuals().window_stroke;
    ui.painter().vline(rect.center().x, rect.y_range(), line);
}

/// A square button with a drawn icon; `name` is its tooltip and what a screen reader says.
pub fn icon_button(
    ui: &mut Ui,
    enabled: bool,
    name: String,
    icon: impl FnOnce(&Painter, Pos2, Stroke),
) -> Response {
    let button = Button::new("")
        .min_size(vec2(34., 34.))
        .stroke(Stroke::NONE);
    let r = ui
        .scope(|ui| {
            let w = &mut ui.visuals_mut().widgets;
            w.inactive.weak_bg_fill = Color32::TRANSPARENT;
            w.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
            ui.add_enabled(enabled, button)
        })
        .inner;
    let mut color = ui.visuals().text_color();
    if !enabled {
        color = color.gamma_multiply(0.38);
    }
    icon(ui.painter(), r.rect.center(), Stroke::new(1.7_f32, color));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, &name));
    r.on_hover_text(name)
}

/// Lines through points given relative to `center`.
pub fn draw_lines(p: &Painter, center: Pos2, stroke: Stroke, lines: &[&[[f32; 2]]]) {
    for line in lines {
        let points = line.iter().map(|[x, y]| center + vec2(*x, *y)).collect();
        p.add(egui::Shape::line(points, stroke));
    }
}

/// An arrow to the left (-1) or to the right (1).
pub fn arrow_button(ui: &mut Ui, side: f32, enabled: bool, name: String) -> bool {
    let line = [[-2.5 * side, -5.], [2.5 * side, 0.], [-2.5 * side, 5.]];
    icon_button(ui, enabled, name, |p, c, s| draw_lines(p, c, s, &[&line])).clicked()
}

/// Plus or minus.
pub fn sign_button(ui: &mut Ui, plus: bool, enabled: bool, name: String) -> bool {
    let lines: [&[[f32; 2]]; 2] = [&[[-5.5, 0.], [5.5, 0.]], &[[0., -5.5], [0., 5.5]]];
    let lines = &lines[..1 + usize::from(plus)];
    icon_button(ui, enabled, name, |p, c, s| draw_lines(p, c, s, lines)).clicked()
}

pub fn chevron(p: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    draw_lines(p, center, stroke, &[&[[-3.5, -1.5], [0., 2.], [3.5, -1.5]]]);
}

/// Text for a button that opens a menu, with room for the arrow `menu_arrow` draws.
pub fn menu_title(text: String) -> String {
    format!("{text}      ")
}

pub fn menu_arrow(ui: &Ui, button: &Response) {
    let center = button.rect.right_center() - vec2(16., 0.);
    chevron(ui.painter(), center, muted(ui));
}

/// egui leaves almost no room around the entries of a menu.
pub fn roomy_menu(ui: &mut Ui) {
    ui.spacing_mut().button_padding = vec2(10., 6.);
    ui.spacing_mut().item_spacing.y = 2.;
    // An entry that cannot be used fades to this color. A transparent one would hide it.
    let menu = ui.visuals().window_fill;
    ui.visuals_mut().widgets.noninteractive.weak_bg_fill = menu;
}

/// A menu under `button`, with their right edges in line: egui's own menus open to the right,
/// where they would touch the edge of the window. Close it with `Memory::close_popup`.
pub fn right_menu(ui: &Ui, button: &Response, contents: impl FnOnce(&mut Ui)) {
    let id = button.id.with("menu");
    if button.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    if !ui.memory(|m| m.is_popup_open(id)) {
        return;
    }
    // A long menu scrolls in a low window.
    let room = ui.ctx().screen_rect().bottom() - button.rect.bottom() - 28.;
    let menu = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(button.rect.right_bottom() + vec2(0., 8. * motion::appear(ui.ctx(), id) - 2.))
        .show(ui.ctx(), |ui| {
            Frame::menu(ui.style()).show(ui, |ui| {
                let layout = egui::Layout::top_down_justified(egui::Align::LEFT);
                ui.set_max_height(room); // or it stays at the usual height of a new area
                let scroll = egui::ScrollArea::vertical();
                scroll.show(ui, |ui| {
                    ui.with_layout(layout, |ui| {
                        roomy_menu(ui);
                        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                        contents(ui);
                    });
                });
            });
        });
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    if escape || (!button.clicked() && menu.response.clicked_elsewhere()) {
        ui.memory_mut(|m| m.close_popup());
    }
}

/// A row of choices in one track, the current one highlighted. In a menu it fills the width.
pub fn choices<T: PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    options: impl IntoIterator<Item = (T, String), IntoIter: ExactSizeIterator>,
) {
    let options = options.into_iter();
    let gaps = 2. * (options.len() + 2) as f32; // the frame around them included
    let width = if ui.layout().horizontal_justify() {
        (ui.available_width() - gaps) / options.len() as f32
    } else {
        0.
    };
    Frame::NONE
        .fill(ui.visuals().extreme_bg_color)
        .stroke(ui.visuals().window_stroke)
        .corner_radius(9)
        .inner_margin(2)
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 28.;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                ui.spacing_mut().button_padding = vec2(11., 4.);
                let below = ui.painter().add(egui::Shape::Noop);
                let mut first = None;
                for (option, text) in options {
                    let chosen = *value == option;
                    let label = egui::SelectableLabel::new(chosen, text);
                    let fill = ui.visuals().selection.bg_fill;
                    ui.visuals_mut().selection.bg_fill = Color32::TRANSPARENT; // the mark shows it
                    let choice = if width > 0. {
                        ui.add_sized([width, 28.], label)
                    } else {
                        ui.add(label)
                    };
                    ui.visuals_mut().selection.bg_fill = fill;
                    let (id, start) = *first.get_or_insert((choice.id, choice.rect));
                    if chosen {
                        motion::slide_mark(ui, id, below, start, choice.rect);
                    }
                    if choice.clicked() {
                        *value = option;
                    }
                }
            });
        });
}

/// A text field: the only control with a border, so it does not look like a button.
pub fn field(ui: &mut Ui, edit: TextEdit) -> Response {
    let line = ui.visuals().window_stroke;
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.bg_stroke = line;
        w.hovered.bg_stroke = line;
        ui.add(edit.margin(Margin::symmetric(10, 9)))
    })
    .inner
}

/// egui's hint text is too pale to read.
pub fn hint(ui: &Ui, text: String) -> RichText {
    RichText::new(text).color(muted(ui))
}

pub fn checkbox(ui: &mut Ui, on: &mut bool, text: String) -> Response {
    let text = RichText::new(text).color(ui.visuals().text_color());
    let line = Stroke::new(1_f32, muted(ui));
    let checked = *on;
    ui.scope(|ui| {
        ui.spacing_mut().icon_width = 18.;
        ui.spacing_mut().icon_spacing = 8.;
        let field = ui.visuals().extreme_bg_color;
        let w = &mut ui.visuals_mut().widgets;
        for w in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            w.corner_radius = 5.into();
            w.bg_fill = if checked { BLUE } else { field };
            w.bg_stroke = if checked { Stroke::NONE } else { line };
            w.fg_stroke = Stroke::new(2_f32, Color32::WHITE);
        }
        ui.checkbox(on, text)
    })
    .inner
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("bold".into()))
}

pub fn primary(text: String) -> Button<'static> {
    Button::new(RichText::new(text).color(Color32::WHITE).font(bold(14.)))
        .fill(BLUE)
        .stroke(Stroke::NONE)
        .min_size(vec2(88., 34.))
}

/// Cancel and Close: as large as the button beside it.
pub fn secondary(text: String) -> Button<'static> {
    Button::new(text).min_size(vec2(88., 34.))
}

pub fn muted(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(165, 181, 203)
    } else {
        Color32::from_rgb(91, 108, 134)
    }
}

pub const PAPERS: [(PageTemplate, &str); 6] = [
    (PageTemplate::Ruled, "Ruled paper"),
    (PageTemplate::Blank, "Blank paper"),
    (PageTemplate::Graph, "Graph paper"),
    (PageTemplate::Dots, "Dot grid"),
    (PageTemplate::Dark, "Blackboard"),
    (PageTemplate::Music, "Music staff"),
];

pub fn paper_preview(ui: &Ui, rect: egui::Rect, template: PageTemplate) {
    let p = ui.painter();
    let fill = if template == PageTemplate::Dark {
        Color32::from_rgb(36, 51, 64)
    } else {
        Color32::WHITE
    };
    p.rect(
        rect,
        3.,
        fill,
        Stroke::new(1_f32, Color32::from_rgb(183, 199, 222)),
        egui::StrokeKind::Outside,
    );
    let line = Stroke::new(1_f32, Color32::from_rgb(183, 207, 239));
    let r = rect.shrink(2.);
    for i in 1..=5 {
        let t = i as f32 / 6.;
        let y = r.top() + r.height() * t;
        let x = r.left() + r.width() * t;
        match template {
            PageTemplate::Blank | PageTemplate::Dark => break,
            PageTemplate::Dots => {
                for j in 1..=5 {
                    p.circle_filled(
                        egui::pos2(r.left() + r.width() * j as f32 / 6., y),
                        1.,
                        line.color,
                    );
                }
            }
            PageTemplate::Music => {
                p.hline(r.x_range(), r.center().y + (i - 3) as f32 * 2.5, line);
            }
            _ => {
                p.hline(r.x_range(), y, line);
                if template == PageTemplate::Graph {
                    p.vline(x, r.y_range(), line);
                }
            }
        }
    }
    if template == PageTemplate::Ruled {
        p.vline(
            r.left() + r.width() * 0.18,
            r.y_range(),
            Stroke::new(1_f32, Color32::from_rgb(246, 168, 178)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::app;
    use crate::state::FreeInkApp;
    use egui::Vec2;
    use freeink_core::Language;

    #[test]
    fn workspace_controls_work_at_desktop_and_minimum_sizes() {
        use egui::{Event, PointerButton, RawInput, Rect, Shape};
        for (size, lang, sidebar) in [
            (Vec2::new(1420., 920.), Language::En, true),
            (Vec2::new(760., 440.), Language::Vi, false),
        ] {
            let mut app = app();
            app.lang = lang;
            let ctx = egui::Context::default();
            crate::ui::configure(&ctx, &app.resources);
            let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
            let frame = |app: &mut FreeInkApp, events| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ctx| app.draw_workspace(ctx),
                )
            };
            let press = |app: &mut FreeInkApp, pos| {
                for pressed in [true, false] {
                    frame(
                        app,
                        vec![
                            Event::PointerMoved(pos),
                            Event::PointerButton {
                                pos,
                                button: PointerButton::Primary,
                                pressed,
                                modifiers: Default::default(),
                            },
                        ],
                    );
                }
            };
            let click = |app: &mut FreeInkApp, key: &str| {
                let label = app.t(key);
                let output = frame(app, vec![]);
                let pos = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        Shape::Text(t) if t.galley.text().contains(&label) => {
                            Some(t.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {label}"));
                assert!(screen.contains(pos));
                press(app, pos);
            };
            frame(&mut app, vec![]);
            assert_eq!(app.sidebar_open, sidebar);
            for (choice, theme) in [("Light", egui::Theme::Light), ("Dark", egui::Theme::Dark)] {
                app.dark = Some(theme == egui::Theme::Light);
                let options = egui::pos2(size.x - 33., 30.);
                press(&mut app, options);
                click(&mut app, choice);
                let entries = frame(&mut app, vec![]).shapes;
                // "Delete page" is gray: there is only one.
                for name in ["Delete page", "Check for updates"] {
                    let is_seen = |shape: &Shape| matches!(shape, Shape::Text(t) if t.galley.text() == app.t(name));
                    let scrolls = size.y < 600.;
                    assert!(
                        scrolls || entries.iter().any(|s| is_seen(&s.shape)),
                        "{name}"
                    );
                }
                assert_eq!((ctx.theme(), app.dark), (theme, Some(choice == "Dark")));
                press(&mut app, options); // closes the menu again
            }
            app.sidebar_open = true;
            for _ in 0..15 {
                frame(&mut app, vec![]); // it slides in
            }
            // The lines around the panels meet: one edge from top to bottom, one above the feet.
            let panel = |id: &'static str| {
                let state = egui::containers::panel::PanelState::load(&ctx, egui::Id::new(id));
                state.unwrap().rect
            };
            let side = panel("freeink_sidebar");
            assert_eq!(side.y_range(), screen.y_range());
            for bar in ["freeink_topbar", "freeink_ribbon", "freeink_statusbar"] {
                assert_eq!(panel(bar).left(), side.right(), "{bar}");
            }
            assert_eq!(
                panel("sidebar_foot").top(),
                panel("freeink_statusbar").top()
            );
            click(&mut app, "New note");
            assert!(app.new_note_modal.open);
            frame(&mut app, vec![]);
            click(&mut app, "Graph paper");
            click(&mut app, "Create note");
            assert_eq!(app.notes.len(), 2);
            assert_eq!(app.current_page().template, PageTemplate::Graph);
            click(&mut app, "Fit");
            assert!(freeink_core::PAGE_H as f32 * app.zoom < size.y - 170.);
        }
    }
}
