use egui::{vec2, Button, Color32, FontId, Frame, Margin, RichText, Stroke, TextStyle, Ui};
use freeink_core::PageTemplate;

pub const BLUE: Color32 = Color32::from_rgb(38, 101, 211);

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
            if let Some(data) = db.with_face_data(face.id, |bytes, index| {
                let mut data = egui::FontData::from_owned(bytes.to_vec());
                data.index = index;
                data
            }) {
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
        style.spacing.item_spacing = vec2(8., 7.);
        style.spacing.button_padding = vec2(11., 6.);
        style.spacing.interact_size.y = 32.;
        style.spacing.window_margin = Margin::same(18);
        style.spacing.menu_margin = Margin::same(6);
        style.spacing.menu_spacing = 5.;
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
            widget.bg_stroke = Stroke::new(1_f32, line);
            widget.bg_fill = line;
            widget.weak_bg_fill = v.extreme_bg_color;
        }
        for widget in [&mut w.hovered, &mut w.active, &mut w.open] {
            widget.weak_bg_fill = v.selection.bg_fill;
            widget.bg_stroke.color = accent;
        }
    });
}

pub fn bar(ctx: &egui::Context) -> Frame {
    Frame::NONE
        .fill(ctx.style().visuals.panel_fill)
        .inner_margin(Margin::symmetric(14, 0))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("bold".into()))
}

pub fn primary(text: String) -> Button<'static> {
    Button::new(RichText::new(text).color(Color32::WHITE).font(bold(14.)))
        .fill(BLUE)
        .stroke(Stroke::NONE)
        .min_size(vec2(84., 35.))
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
