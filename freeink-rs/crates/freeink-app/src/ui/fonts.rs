//! The fonts of this computer: the list to choose from, and the chosen one in the text box.

use crate::state::FreeInkApp;
use crate::ui::{field, hint, muted, roomy_menu};
use egui::{
    pos2, vec2, Align2, ColorImage, Context, FontFamily, FontId, Rect, Sense, TextureHandle, Ui,
};
use freeink_core::{Face, Item, PageTemplate};
use freeink_render::{render_items, RenderResources};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
pub struct FontList {
    /// The name of each font, and whether it has all letters of Vietnamese. Empty until the list
    /// is opened for the first time.
    families: Vec<(String, bool)>,
    filter: String,
    /// The names in their own fonts, while the list is open.
    names: HashMap<String, Option<TextureHandle>>,
}

const ROW: f32 = 30.;
const WIDTH: f32 = 250.;

/// A name written in its own font, as white letters.
fn picture(ctx: &Context, resources: &mut RenderResources, family: &str) -> Option<TextureHandle> {
    let text = Item::Text {
        id: None,
        text: family.into(),
        x: 0.,
        y: 3.,
        w: 4000., // one line, however long the name is
        size: 16.,
        weight: 400,
        font: family.into(),
        color: "#ffffff".into(),
        erasures: Vec::new(),
    };
    let size = (f64::from(WIDTH), f64::from(ROW));
    let scale = ctx.pixels_per_point();
    let letters = render_items(&[text.into()], PageTemplate::Blank, size, scale, resources)?;
    let size = [letters.width() as usize, letters.height() as usize];
    let letters = ColorImage::from_rgba_premultiplied(size, letters.data());
    Some(ctx.load_texture("font", letters, Default::default()))
}

/// The list of fonts under a button with the `current` one. Returns the one that was chosen,
/// which is empty for the usual font. `usual` is offered only where a text can have none.
pub fn font_menu(
    app: &mut FreeInkApp,
    ui: &mut Ui,
    current: Option<&str>,
    usual: bool,
    width: f32,
) -> Option<String> {
    let name = |family: &str| match family {
        "" => app.t("Usual font"),
        family => family.to_owned(),
    };
    let shown = current.map_or("–".into(), name);
    let (search, plain, title) = (
        app.t("Search fonts…"),
        app.t("Usual font"),
        app.t("Without Vietnamese letters"),
    );
    let (fonts, resources) = (&mut app.fonts, &mut app.resources);
    let mut chosen = None;
    let list = egui::ComboBox::from_id_salt("font")
        .width(width)
        .truncate()
        .height(400.)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .selected_text(shown);
    let contents = |ui: &mut Ui| {
        roomy_menu(ui);
        ui.set_width(WIDTH + 24.);
        if fonts.families.is_empty() {
            fonts.families = resources.text.borrow().families();
        }
        let id = ui.id().with("search");
        let first = ui.ctx().read_response(id).is_none();
        let search = hint(ui, search);
        let edit = egui::TextEdit::singleline(&mut fonts.filter).id(id);
        let edit = edit.hint_text(search).desired_width(f32::INFINITY);
        let search = field(ui, edit);
        if first {
            search.request_focus();
        }
        ui.add_space(4.);

        let wanted = fonts.filter.trim().to_lowercase();
        let fits = |name: &str| name.to_lowercase().contains(&wanted);
        // None is the line above the fonts that lack letters.
        let mut rows: Vec<Option<&str>> = Vec::new();
        if usual && fits(&plain) {
            rows.push(Some(""));
        }
        for vietnamese in [true, false] {
            let of_kind = fonts.families.iter().filter(|(_, all)| *all == vietnamese);
            let mut found = of_kind
                .map(|(name, _)| &**name)
                .filter(|n| fits(n))
                .peekable();
            if !vietnamese && found.peek().is_some() {
                rows.push(None);
            }
            rows.extend(found.map(Some));
        }
        ui.spacing_mut().item_spacing.y = 0.;
        let mut list = egui::ScrollArea::vertical().max_height(300.);
        if first {
            let at = rows.iter().position(|row| row.is_some() && *row == current);
            list = list.vertical_scroll_offset(at.unwrap_or(0).saturating_sub(3) as f32 * ROW);
        }
        list.auto_shrink([false, true])
            .show_rows(ui, ROW, rows.len(), |ui, visible| {
                for row in &rows[visible] {
                    let size = vec2(ui.available_width(), ROW);
                    let Some(family) = row else {
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        let (at, font) = (
                            rect.left_center() + vec2(8., 2.),
                            FontId::proportional(12.5),
                        );
                        let color = muted(ui);
                        ui.painter()
                            .text(at, Align2::LEFT_CENTER, &title, font, color);
                        continue;
                    };
                    let (rect, row) = ui.allocate_exact_size(size, Sense::click());
                    let selected = current == Some(family);
                    let label = if family.is_empty() { &plain } else { *family };
                    row.widget_info(|| {
                        let kind = egui::WidgetType::SelectableLabel;
                        egui::WidgetInfo::selected(kind, true, selected, label)
                    });
                    let look = ui.style().interact_selectable(&row, selected);
                    if selected || row.hovered() || row.has_focus() {
                        ui.painter()
                            .rect_filled(rect, look.corner_radius, look.weak_bg_fill);
                    }
                    let (left, color) = (rect.left() + 8., look.text_color());
                    if family.is_empty() {
                        let at = pos2(left, rect.center().y);
                        let font = FontId::proportional(14.);
                        ui.painter()
                            .text(at, Align2::LEFT_CENTER, label, font, color);
                    } else {
                        let picture = fonts
                            .names
                            .entry((*family).to_owned())
                            .or_insert_with(|| picture(ui.ctx(), &mut *resources, family));
                        if let Some(name) = picture {
                            let place =
                                Rect::from_min_size(pos2(left, rect.top()), vec2(WIDTH, ROW));
                            let all = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
                            ui.painter().image(name.id(), place, all, color);
                        }
                    }
                    if row.clicked() {
                        chosen = Some((*family).to_owned());
                    }
                }
            });
        if chosen.is_some() {
            ui.memory_mut(|m| m.close_popup());
        }
    };
    // A long name takes all the width there is.
    let size = vec2(width, ui.spacing().interact_size.y);
    let menu = ui.allocate_ui(size, |ui| list.show_ui(ui, contents)).inner;
    if menu.inner.is_none() {
        fonts.filter.clear();
        fonts.names.clear();
    }
    menu.response.on_hover_text(app.t("Font"));
    chosen
}

/// The font of a text for a field of egui, which gets only the one that is in use. It has a new
/// one from the next frame on.
pub fn in_window(ctx: &Context, resources: &RenderResources, face: Face) -> FontFamily {
    let family = face.family;
    match (family, face.weight) {
        ("", 600..) => return FontFamily::Name("bold".into()),
        ("", _) => return FontFamily::Proportional,
        _ => {}
    }
    let key = format!("text {} {family}", face.weight);
    let named = FontFamily::Name(key.as_str().into());
    let mut fonts = ctx.fonts(|fonts| fonts.lock().fonts.definitions().clone());
    if fonts.families.contains_key(&named) {
        return named;
    }
    let text = resources.text.borrow();
    let id = text.font_of(face);
    let Some(data) = id.and_then(|id| super::font_data(text.font_system.db(), id)) else {
        return FontFamily::Proportional;
    };
    // The one before is not needed any more. Some fonts have tens of megabytes.
    fonts.font_data.retain(|name, _| !name.starts_with("text "));
    let is_text = |f: &FontFamily| matches!(f, FontFamily::Name(name) if name.starts_with("text "));
    fonts.families.retain(|family, _| !is_text(family));
    let mut order = fonts.families[&FontFamily::Proportional].clone();
    order.insert(0, key.clone());
    fonts.font_data.insert(key, Arc::new(data));
    fonts.families.insert(named, order);
    ctx.set_fonts(fonts);
    ctx.request_repaint();
    FontFamily::Proportional
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fonts_of_this_computer_can_be_typed_with() {
        let resources = RenderResources::new();
        let ctx = Context::default();
        crate::ui::configure(&ctx, &resources);
        let weight = 400;
        let families = resources.text.borrow().families();
        for (family, _) in &families {
            let mut fonts = Vec::new();
            for _ in 0..2 {
                let _ = ctx.run(Default::default(), |ctx| {
                    let font = in_window(ctx, &resources, Face { family, weight });
                    let id = FontId::new(20., font.clone());
                    ctx.fonts(|f| f.layout_no_wrap("aệ".into(), id, Default::default()));
                    fonts.push(font);
                });
            }
            assert_eq!(fonts[0], FontFamily::Proportional);
            assert_ne!(fonts[1], fonts[0], "{family}");
        }
        let kept = ctx.fonts(|f| f.lock().fonts.definitions().families.len());
        assert!(kept <= 4, "{kept}: the fonts before are gone");
    }
}
