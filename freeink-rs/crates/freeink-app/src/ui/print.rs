//! The print window: the paper on the left, the choices for the printer on the right.

use crate::print::{fit, picture, PrintDialog, Printer, Sides};
use crate::state::{FreeInkApp, PdfScope};
use crate::ui::{
    arrow_button, choices, field, hint, modals::dialog, muted, primary, secondary, sign_button,
};
use egui::{pos2, vec2, Align, Color32, ColorImage, Layout, Rect, RichText, ScrollArea, Sense, Ui};
use freeink_core::{tr, tr_message, Language, PAGE_W};

const CHOICES_WIDTH: f32 = 320.;

#[derive(PartialEq)]
enum Next {
    Stay,
    Close,
    Print,
    /// Look for a printer, or ask the shown one again.
    Ask(Option<String>),
    SystemWindow,
}

const SYSTEM_WINDOW: &str = if cfg!(windows) {
    "Printer settings…"
} else {
    "System print window…"
};

pub fn draw_print(app: &mut FreeInkApp, ctx: &egui::Context) {
    let pages = app.pages_to_print();
    let Some(mut state) = app.print_dialog.take() else {
        return;
    };
    let lang = app.lang;
    let screen = ctx.screen_rect().size();
    let width = (screen.x - 90.).min(840.);
    let height = (screen.y - 188.).clamp(240., 500.);
    let mut next = Next::Stay;
    let close = dialog(ctx, app.t("Print"), width, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 24.;
            let column = Layout::top_down(Align::Min);
            let size = vec2(width - CHOICES_WIDTH - 24., height);
            ui.allocate_ui_with_layout(size, column, |ui| {
                ui.set_min_size(size);
                ui.spacing_mut().item_spacing.x = 6.;
                preview(app, &mut state, pages.as_deref().unwrap_or_default(), ui);
            });
            ui.allocate_ui_with_layout(vec2(CHOICES_WIDTH, height), column, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.set_width(CHOICES_WIDTH - 12.); // room for the scroll bar
                    ui.spacing_mut().item_spacing = vec2(6., 6.);
                    let error = pages.as_ref().err();
                    next = printer_choices(lang, &mut state, error, ui);
                });
            });
        });
        ui.add_space(16.);
        ui.horizontal(|ui| {
            let has_pages = !state.pages.is_empty() && pages.is_ok();
            let ready = state.printer.is_some() && state.answer.is_none();
            let window = egui::Button::new(tr(lang, SYSTEM_WINDOW)).min_size(vec2(0., 34.));
            let can_open = if cfg!(windows) { ready } else { has_pages };
            if ui.add_enabled(can_open, window).clicked() {
                next = Next::SystemWindow;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ready = ready && has_pages;
                let print = ui.add_enabled(ready, primary(tr(lang, "Print"))).clicked();
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                let free = ui.memory(|m| m.focused().is_none());
                if print || ready && enter && free {
                    next = Next::Print;
                }
                if ui.add(secondary(tr(lang, "Cancel"))).clicked() {
                    next = Next::Close;
                }
                if let (Some(printer), Ok(pages)) = (&state.printer, &pages) {
                    let count = app.tf(
                        "Sheets of paper: {count}",
                        "count",
                        sheets(printer, pages.len()),
                    );
                    ui.label(RichText::new(count).size(12.5).color(muted(ui)));
                }
            });
        });
    });
    if close {
        next = Next::Close;
    }
    if next != Next::Close {
        app.print_dialog = Some(state);
    }
    match next {
        Next::Stay | Next::Close => {}
        Next::Print => app.run_print_dialog(ctx),
        Next::Ask(name) => app.ask_printer(ctx, name),
        Next::SystemWindow => app.open_system_window(),
    }
    if app.print_dialog.is_none() && app.word.is_some() {
        app.resources.pdfs.clear(); // the preview came from a PDF of its own
    }
}

/// The front sides are printed. The user puts the sheets back, and says how they lie: that differs
/// from printer to printer.
pub fn draw_print_backs(app: &mut FreeInkApp, ctx: &egui::Context) {
    if !app.asks_for_backs() {
        return;
    }
    let Some([first, last]) = app.print_backs.as_ref().map(|backs| backs.ends) else {
        return;
    };
    let (mut print, mut cancel) = (false, false);
    let close = dialog(ctx, app.t("Turn the sheets over"), 460., |ui| {
        ui.spacing_mut().item_spacing.y = 10.;
        let steps = [
            "1. Wait until all sheets have come out.",
            "2. Put the stack back so that the empty sides get printed. The edge that came out first goes in first again.",
            "3. Look at the sheet on top of the stack. Which page is printed on it?",
        ];
        for step in &steps[..if first == last { 2 } else { 3 }] {
            ui.label(app.t(step));
        }
        if first != last {
            let page = |text, page| app.tf(text, "page", page);
            let tops = [
                (false, page("The first one: page {page}", first)),
                (true, page("The last one: page {page}", last)),
            ];
            let mut top = app.last_sheet_on_top;
            ui.vertical_centered_justified(|ui| choices(ui, &mut top, tops));
            app.last_sheet_on_top = top;
        }
        let hint =
            app.t("Not sure how your printer takes the paper? Try it with two sheets first.");
        ui.label(RichText::new(hint).size(12.5).color(muted(ui)));
        ui.add_space(6.);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            print = ui.add(primary(app.t("Print the back sides"))).clicked();
            cancel = ui.add(secondary(app.t("Cancel"))).clicked();
        });
    });
    if print {
        app.run_print_backs(ctx);
    } else if close || cancel {
        app.print_backs = None;
    }
}

fn sheets(printer: &Printer, pages: usize) -> usize {
    let one = if printer.sides == Sides::One {
        pages
    } else {
        pages.div_ceil(2)
    };
    one * usize::from(printer.copies)
}

/// The page on its paper, with the edges that the printer cannot reach, and arrows to the others.
fn preview(app: &mut FreeInkApp, state: &mut PrintDialog, pages: &[usize], ui: &mut Ui) {
    let size = ui.available_size() - vec2(0., 42.);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(
        rect,
        12.,
        ui.visuals().extreme_bg_color.lerp_to_gamma(muted(ui), 0.14),
    );
    state.shown = state.shown.min(pages.len().saturating_sub(1));
    let Some(&index) = pages.get(state.shown) else {
        if state.word.is_some() {
            let spinner = Rect::from_center_size(rect.center(), vec2(28., 28.));
            ui.put(spinner, egui::Spinner::new());
        }
        return;
    };
    let page = &state.pages[index];
    // Until the printer answers: A4.
    let printer = state.printer.as_ref();
    let (sheet, area) = match printer {
        Some(printer) => (printer.sheet, printer.area),
        None if PAGE_W > page.height() => ([297., 210.], [4., 4., 289., 202.]),
        None => ([210., 297.], [4., 4., 202., 289.]),
    };
    let gray = printer.is_some_and(|p| !p.color);
    let room = rect.shrink(18.).size();
    let scale = (room.x / sheet[0]).min(room.y / sheet[1]);
    let paper = Rect::from_center_size(rect.center(), vec2(sheet[0], sheet[1]) * scale);
    let [left, top, w, h] = area.map(|side| side * scale);
    let area = Rect::from_min_size(paper.min + vec2(left, top), vec2(w, h));

    let (zoom, turn) = fit(page, w, h);
    let dots = ui.ctx().pixels_per_point();
    let key = (
        index,
        [(w * dots) as usize, (h * dots) as usize],
        turn,
        gray,
    );
    if state.preview.as_ref().is_none_or(|(old, _)| *old != key) {
        if let Ok((size, dots)) = picture(page, zoom * dots, turn, gray, &mut app.resources) {
            let image = ColorImage::from_rgba_unmultiplied(size, &dots);
            let texture = ui
                .ctx()
                .load_texture("print", image, egui::TextureOptions::LINEAR);
            state.preview = Some((key, texture));
        }
    }
    let shadow = egui::Shadow {
        offset: [0, 6],
        blur: 22,
        spread: 0,
        color: Color32::from_black_alpha(46),
    };
    ui.painter().add(shadow.as_shape(paper, 0.));
    ui.painter().rect_filled(paper, 0., Color32::WHITE);
    if let Some((_, texture)) = &state.preview {
        let (long, short) = (PAGE_W as f32 * zoom, page.height() as f32 * zoom);
        let size = if turn {
            vec2(short, long)
        } else {
            vec2(long, short)
        };
        let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        let place = Rect::from_center_size(area.center(), size);
        ui.painter()
            .image(texture.id(), place, whole, Color32::WHITE);
    }

    ui.add_space(8.);
    ui.horizontal(|ui| {
        let (shown, total) = (state.shown + 1, pages.len());
        let text = format!("{shown} / {total}");
        ui.add_space((size.x - 126.) / 2.); // two arrows and the number
        if arrow_button(ui, -1., shown > 1, app.t("Previous page")) {
            state.shown -= 1;
        }
        ui.add_sized(vec2(46., 34.), egui::Label::new(text));
        if arrow_button(ui, 1., shown < total, app.t("Next page")) {
            state.shown += 1;
        }
    });
}

fn printer_choices(
    lang: Language,
    state: &mut PrintDialog,
    range_error: Option<&String>,
    ui: &mut Ui,
) -> Next {
    let mut next = Next::Stay;
    let title = |ui: &mut Ui, text| {
        ui.add_space(6.);
        ui.label(RichText::new(tr(lang, text)).size(12.5).color(muted(ui)));
    };
    let error = |ui: &mut Ui, text: &str| {
        ui.colored_label(ui.visuals().error_fg_color, tr_message(lang, text));
    };

    title(ui, "Printer");
    match &mut state.printer {
        None if state.answer.is_some() => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr(lang, "Looking for printers…"));
            });
        }
        None => {}
        Some(printer) => {
            let mut name = printer.name.clone();
            let names = state.names.iter().map(|name| (name.clone(), name.clone()));
            if choose(ui, "printer", &mut name, names) {
                next = Next::Ask(Some(name));
            }
        }
    }
    if let Some(e) = &state.error {
        error(ui, e);
    }

    let total = state.pages.len();
    if total > 1 {
        title(ui, "Pages to print");
        let before = (state.scope, state.range.clone());
        ui.vertical_centered_justified(|ui| {
            let scopes = [
                (PdfScope::All, tr(lang, "All")),
                (PdfScope::Current, tr(lang, "This page")),
                (PdfScope::Custom, tr(lang, "Choose")),
            ];
            choices(ui, &mut state.scope, scopes);
        });
        if state.scope == PdfScope::Custom {
            let hint = hint(ui, "1-3, 5".into());
            let edit = egui::TextEdit::singleline(&mut state.range).hint_text(hint);
            field(ui, edit.desired_width(f32::INFINITY));
            if let Some(e) = range_error {
                error(ui, e);
            }
        }
        if before != (state.scope, state.range.clone()) && state.printer.is_some() {
            next = Next::Ask(None); // the first page may lie on its side now
        }
    }

    let Some(printer) = &mut state.printer else {
        return next;
    };
    if printer.max_copies > 1 {
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.label(tr(lang, "Copies"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let more = printer.copies < printer.max_copies;
                if sign_button(ui, true, more, tr(lang, "One copy more")) {
                    printer.copies += 1;
                }
                let copies =
                    egui::DragValue::new(&mut printer.copies).range(1..=printer.max_copies);
                ui.add_sized(vec2(46., 34.), copies);
                if sign_button(ui, false, printer.copies > 1, tr(lang, "One copy less")) {
                    printer.copies -= 1;
                }
            });
        });
    }
    if printer.papers.len() > 1 {
        title(ui, "Paper size");
        let papers = printer.papers.iter().cloned();
        if choose(ui, "paper", &mut printer.paper, papers) {
            next = Next::Ask(None);
        }
    }
    if printer.can_color {
        title(ui, "Color");
        let colors = [
            (true, tr(lang, "In color")),
            (false, tr(lang, "Black and white")),
        ];
        ui.vertical_centered_justified(|ui| choices(ui, &mut printer.color, colors));
    }
    title(ui, "Print on both sides");
    // The way to turn the pages: the long edge is at the side of a page, but on top of a wide one.
    let (long, short) = if printer.wide {
        ("Like a calendar", "Like a book")
    } else {
        ("Like a book", "Like a calendar")
    };
    let sides = [
        (Sides::One, tr(lang, "No")),
        (Sides::Long, tr(lang, long)),
        (Sides::Short, tr(lang, short)),
    ];
    ui.vertical_centered_justified(|ui| choices(ui, &mut printer.sides, sides));
    if printer.sides != Sides::One && !printer.can_duplex {
        let text = tr(lang, "This printer prints one side at a time. FreeInk prints the front sides, then shows how to put the sheets back for the others.");
        ui.label(RichText::new(text).size(12.5).color(muted(ui)));
    }
    next
}

/// A list that opens. Returns whether another entry was chosen.
fn choose<T: PartialEq + Clone>(
    ui: &mut Ui,
    id: &str,
    value: &mut T,
    entries: impl Iterator<Item = (T, String)>,
) -> bool {
    let entries: Vec<_> = entries.collect();
    let shown = entries.iter().find(|(entry, _)| entry == value);
    let shown = shown.map_or_else(String::new, |(_, name)| name.clone());
    let before = value.clone();
    ui.spacing_mut().interact_size.y = 34.;
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .truncate()
        .selected_text(shown)
        .show_ui(ui, |ui| {
            crate::ui::roomy_menu(ui);
            for (entry, name) in entries {
                ui.selectable_value(value, entry, name);
            }
        });
    *value != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::tests::{printer, slide, TEST_PRINTER};

    #[test]
    fn the_print_window_fits_shows_the_page_and_prints_on_enter() {
        for lang in [Language::En, Language::Vi] {
            for size in [vec2(760., 440.), vec2(1420., 920.)] {
                let mut app = crate::state::tests::app();
                app.lang = lang;
                app.current_note_mut().pages.push(slide());
                app.open_print_dialog(None);
                let ctx = egui::Context::default();
                crate::ui::configure(&ctx, &app.resources);
                let show = |app: &mut FreeInkApp, key: Option<egui::Key>| {
                    let press = |key| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Default::default(),
                    };
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Default::default(), size)),
                        events: key.map(press).into_iter().collect(),
                        ..Default::default()
                    };
                    let _ = ctx.run(input, |ctx| draw_print(app, ctx));
                };
                // The page is there before the printer answers, but nothing prints.
                show(&mut app, Some(egui::Key::Enter));
                let first = app
                    .print_dialog
                    .as_ref()
                    .unwrap()
                    .preview
                    .as_ref()
                    .unwrap()
                    .0;
                assert!(first.0 == 0 && !first.2);

                let dialog = app.print_dialog.as_mut().unwrap();
                // The most that the window has to show.
                let printer = Printer {
                    can_duplex: false,
                    sides: Sides::Short,
                    ..printer()
                };
                (dialog.names, dialog.printer) = (vec![printer.name.clone()], Some(printer));
                dialog.shown = 1;
                show(&mut app, None);
                show(&mut app, None);
                let window = egui::Id::new(app.t("Print"));
                let window = ctx.memory(|m| m.area_rect(window)).unwrap().size();
                assert!(
                    window.y <= size.y - 20. && window.x <= size.x - 20.,
                    "{window:?}"
                );
                let slide = app
                    .print_dialog
                    .as_ref()
                    .unwrap()
                    .preview
                    .as_ref()
                    .unwrap()
                    .0;
                assert!(slide.0 == 1 && slide.2, "turned on an upright paper");

                show(&mut app, Some(egui::Key::Enter));
                assert!(app.print_dialog.is_none());
                assert_eq!(app.last_printer.as_deref(), Some(TEST_PRINTER));
            }
        }
    }

    #[test]
    fn sheets_are_counted_with_both_sides_and_copies() {
        let both = Printer {
            sides: Sides::Long,
            copies: 3,
            ..printer()
        };
        assert_eq!((sheets(&printer(), 5), sheets(&both, 5)), (5, 9));
    }
}
