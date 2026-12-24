//! Formatting the text of a Word file, in the ribbon while the text tool is used.

use crate::state::FreeInkApp;
use crate::ui::{divider, draw_lines, ribbon::palette};
use egui::{vec2, Button, Color32, RichText, Stroke, Ui};
use freeink_word::Change;

/// The sides that lines of text can keep to, and how that looks: where each of four lines begins
/// and ends.
const SIDES: [(&str, &str, [[f32; 2]; 4]); 4] = [
    (
        "left",
        "Align left",
        [[-7., 7.], [-7., 2.], [-7., 7.], [-7., 0.]],
    ),
    (
        "center",
        "Center",
        [[-7., 7.], [-4., 4.], [-7., 7.], [-3., 3.]],
    ),
    (
        "right",
        "Align right",
        [[-7., 7.], [-2., 7.], [-7., 7.], [0., 7.]],
    ),
    ("both", "Justify", [[-7., 7.]; 4]),
];

pub fn word_controls(app: &mut FreeInkApp, ui: &mut Ui) {
    let text = app.word.as_ref().and_then(|w| w.text.as_ref());
    let Some(style) = text.map(|t| t.style.clone()) else {
        ui.label(app.t("Click in the text to type"));
        return;
    };
    ui.spacing_mut().item_spacing.x = 3.;
    let mut change = None;
    let on = ui.visuals().selection.bg_fill;
    let button = |ui: &mut Ui, text: RichText, selected: bool, name: String| {
        let fill = if selected { on } else { Color32::TRANSPARENT };
        let button = Button::new(text.size(15.))
            .min_size(vec2(32., 32.))
            .stroke(Stroke::NONE)
            .fill(fill);
        let response = ui.add(button);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &name)
        });
        response.on_hover_text(name)
    };
    let keys = |name: &str, key: &str| format!("{}   {}+{key}", app.t(name), super::topbar::MOD);
    let bold = RichText::new("B").font(crate::ui::bold(15.));
    if button(ui, bold, style.bold, keys("Bold", "B")).clicked() {
        change = Some(Change::Bold(!style.bold));
    }
    let italic = RichText::new("I").italics();
    if button(ui, italic, style.italic, keys("Italic", "I")).clicked() {
        change = Some(Change::Italic(!style.italic));
    }
    let underline = RichText::new("U").underline();
    if button(ui, underline, style.underline, keys("Underline", "U")).clicked() {
        change = Some(Change::Underline(!style.underline));
    }
    divider(ui);
    for (side, name, lines) in SIDES {
        let icon = button(ui, RichText::new(""), style.align == side, app.t(name));
        let stroke = Stroke::new(1.5_f32, ui.visuals().text_color());
        for (i, [from, to]) in lines.into_iter().enumerate() {
            let y = i as f32 * 4. - 6.;
            draw_lines(
                ui.painter(),
                icon.rect.center(),
                stroke,
                &[&[[from, y], [to, y]]],
            );
        }
        if icon.clicked() {
            change = Some(Change::Align(side));
        }
    }
    divider(ui);
    let font = crate::ui::fonts::font_menu(app, ui, style.font.as_deref(), false, 120.);
    if let Some(font) = font {
        change = Some(Change::Font(font));
    }
    let mut size = style.size.unwrap_or(0.0);
    let field = egui::DragValue::new(&mut size)
        .range(1.0..=400.0)
        .speed(0.25)
        .fixed_decimals(0)
        .max_decimals(1)
        .suffix(" pt")
        // Letters of several sizes are selected.
        .custom_formatter(|size, _| {
            if size < 1.0 {
                "–".into()
            } else {
                format!("{size}")
            }
        })
        .clamp_existing_to_range(false);
    if ui.add(field).on_hover_text(app.t("Size")).changed() && size >= 1.0 {
        change = Some(Change::Size((size * 2.0).round() / 2.0)); // Word knows only half points
    }
    ui.add_space(6.);
    let color = style.color.unwrap_or_default();
    if let Some(hex) = palette(app, ui, &color) {
        change = Some(Change::Color(hex.into()));
    }
    if let Some(change) = change {
        app.format_word(change);
    }
}
