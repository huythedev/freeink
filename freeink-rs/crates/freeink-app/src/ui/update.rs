//! The button in the top bar that is there while a new version comes, and its entry in the menu.

use crate::state::FreeInkApp;
use crate::ui::{bold, motion, muted};
use crate::updater::{UpdateStage, CURRENT_VERSION};
use egui::{vec2, Align2, Color32, Id, Rect, RichText, Sense, Shape, Stroke, Ui};
use freeink_core::{tr, tr_message, Language};

const READY: Color32 = Color32::from_rgb(19, 127, 96);
/// The button without its text: the ring and the room around it.
const SMALL: f32 = 34.;

struct Look {
    text: String,
    tip: String,
    /// How much of the ring is there; without a number it turns.
    done: Option<f32>,
    /// What a click does something in.
    works: bool,
}

fn look(stage: &UpdateStage, lang: Language) -> Option<Look> {
    let version = |v: &str| format!("FreeInk {v}");
    Some(match stage {
        UpdateStage::Idle | UpdateStage::UpToDate => return None,
        UpdateStage::Checking => Look {
            text: tr(lang, "Checking…"),
            tip: version(CURRENT_VERSION),
            done: None,
            works: false,
        },
        UpdateStage::Downloading { offer, percent } => {
            let mb = |bytes: u64| bytes as f64 / 1_000_000.;
            let size = mb(offer.size);
            let here = size * f64::from(*percent) / 100.;
            Look {
                text: format!("{} {percent}%", tr(lang, "Downloading…")),
                tip: format!("{}   {here:.1} / {size:.1} MB", version(&offer.version)),
                done: Some(f32::from(*percent) / 100.),
                works: false,
            }
        }
        UpdateStage::ReadyToInstall { offer, .. } => Look {
            text: tr(lang, "Restart to update"),
            tip: version(&offer.version),
            done: Some(1.),
            works: true,
        },
        UpdateStage::InStore => Look {
            text: tr(lang, "Open the Store to update"),
            tip: tr(lang, "There is a new FreeInk in the Microsoft Store."),
            done: Some(1.),
            works: true,
        },
        UpdateStage::Installing => Look {
            text: tr(lang, "Installing…"),
            tip: version(CURRENT_VERSION),
            done: None,
            works: false,
        },
        UpdateStage::Error(message) => Look {
            text: tr(lang, "Update failed"),
            tip: format!(
                "{}\n{}",
                tr_message(lang, message),
                tr(lang, "Click to try again")
            ),
            done: Some(1.),
            works: true,
        },
    })
}

/// Grows out of the bar when there is something to tell. `room` is what the title can spare.
pub fn update_button(app: &mut FreeInkApp, ui: &mut Ui, room: f32) {
    let look = look(&app.updater.stage, app.lang).filter(|_| app.updater.shown);
    let ready = matches!(
        app.updater.stage,
        UpdateStage::ReadyToInstall { .. } | UpdateStage::InStore
    );
    let failed = matches!(app.updater.stage, UpdateStage::Error(_));
    let color = if ready {
        Color32::WHITE
    } else if failed {
        ui.visuals().error_fg_color
    } else {
        ui.visuals().text_color()
    };
    let text = look.as_ref().map(|look| {
        let text = |text: &str| ui.painter().layout_no_wrap(text.into(), bold(13.), color);
        // The button keeps its width while the number grows.
        let widest = look
            .text
            .replace(char::is_numeric, "0")
            .replace(" 0%", " 00%");
        (text(&look.text), text(&widest).size().x)
    });
    let labeled = text.as_ref().is_some_and(|(_, width)| width + 48. <= room);
    let width = match &text {
        Some((_, width)) if labeled => width + 46.,
        Some(_) => SMALL,
        None => 0.,
    };
    let time = ui.style().animation_time;
    let id = Id::new("update_button");
    let width = ui.ctx().animate_value_with_time(id, width, time);
    if width < 1. {
        return;
    }
    let works = look.as_ref().is_some_and(|look| look.works);
    let sense = if works {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (_, rect) = ui.allocate_space(vec2(width, SMALL));
    let button = ui.interact(rect, id, sense);
    let widgets = &ui.visuals().widgets;
    let fill = if ready {
        READY.gamma_multiply(if button.hovered() { 0.88 } else { 1. })
    } else if works && button.hovered() {
        widgets.hovered.weak_bg_fill
    } else {
        widgets.inactive.weak_bg_fill
    };
    ui.painter().rect_filled(rect, SMALL / 2., fill);
    let (Some(look), Some((text, _))) = (look, text) else {
        return;
    };
    let painter = ui.painter().with_clip_rect(rect);
    let ring = Rect::from_min_size(rect.min, vec2(SMALL, SMALL)).center();
    if ready || failed {
        let mark: &[&[[f32; 2]]] = if ready {
            &[
                &[[0., -5.5], [0., 3.]],
                &[[-3.5, -0.5], [0., 3.], [3.5, -0.5]],
                &[[-5., 6.], [5., 6.]],
            ]
        } else {
            &[&[[0., -5.], [0., 1.5]], &[[0., 4.6], [0., 5.2]]]
        };
        crate::ui::draw_lines(&painter, ring, Stroke::new(1.8_f32, color), mark);
    } else {
        let accent = ui.visuals().hyperlink_color;
        let track = Stroke::new(2.5_f32, muted(ui).gamma_multiply(0.3));
        painter.circle_stroke(ring, 7.5, track);
        let (from, part) = match look.done {
            Some(done) => (
                0.,
                ui.ctx()
                    .animate_value_with_time(id.with("done"), done, time * 2.),
            ),
            None if time > 0. => {
                ui.ctx().request_repaint();
                (ui.input(|i| i.time * 0.9).fract() as f32, 0.28)
            }
            None => (0., 0.28),
        };
        let points = (0..=32).map(|i| {
            let turn = from + part * i as f32 / 32. - 0.25;
            ring + 7.5 * egui::Vec2::angled(turn * std::f32::consts::TAU)
        });
        if part > 0. {
            painter.add(Shape::line(points.collect(), Stroke::new(2.5_f32, accent)));
        }
    }
    if labeled {
        let left = rect.left_center() + vec2(SMALL, 0.);
        let place = Align2::LEFT_CENTER.anchor_size(left, text.size());
        let shown = motion::appear(ui.ctx(), id.with(works));
        painter.galley(place.min, text, color.gamma_multiply(shown));
    }
    let name = look.text;
    let kind = egui::WidgetType::Button;
    button.widget_info(|| egui::WidgetInfo::labeled(kind, works, &name));
    let tip = if labeled {
        look.tip
    } else {
        format!("{name}\n{}", look.tip)
    };
    if button.on_hover_text(tip).clicked() {
        app.handle_update_click();
    }
}

/// The entry in the menu: looks for a new version, and tells how far it is.
pub fn update_entry(app: &mut FreeInkApp, ui: &mut Ui) {
    let look = look(&app.updater.stage, app.lang).filter(|_| app.updater.shown);
    let works = look.as_ref().is_none_or(|look| look.works);
    let text = look.map_or_else(|| app.t("Check for updates"), |look| look.text);
    let version = RichText::new(format!("v{CURRENT_VERSION}")).color(muted(ui));
    let entry = egui::Button::new(text)
        .stroke(Stroke::NONE)
        .shortcut_text(version);
    if ui.add_enabled(works, entry).clicked() {
        app.handle_update_click();
        ui.memory_mut(|m| m.close_popup());
    }
}
