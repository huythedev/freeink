//! The help window: everything that helps somebody who is stuck, in one place.

use crate::state::FreeInkApp;
use crate::ui::{bold, modals::dialog, muted, secondary};
use egui::RichText;

/// What an entry of the window does.
#[derive(Clone, Copy)]
enum Help {
    Tour,
    /// A page of the website.
    Page(&'static str),
    Shortcuts,
    Message,
}

const ENTRIES: [(Help, &str, &str); 5] = [
    (
        Help::Tour,
        "Show me around",
        "FreeInk points at each button and says what it does.",
    ),
    (
        Help::Page("guide.html"),
        "How do I…?",
        "Writing, printing, space for answers: step by step, in your browser.",
    ),
    (
        Help::Page("report.html"),
        "Something does not work",
        "The pen, a lost note, the printer: what to do, in your browser.",
    ),
    (
        Help::Message,
        "Write to the developer",
        "Ask a question, report a problem or share an idea.",
    ),
    (
        Help::Shortcuts,
        "Keyboard shortcuts",
        "Faster ways for those who like keys.",
    ),
];

/// Shows a page of the website, from the place `at` on, such as `#install`.
pub fn open_page(app: &mut FreeInkApp, page: &str, at: &str) {
    let lang = app.lang.code();
    let url = format!("https://freeink.huythedev.com/{page}?lang={lang}{at}");
    if opener::open_browser(&url).is_err() {
        let text = app.tf("Open {page} in your browser", "page", url);
        app.show_toast(text, None, None);
    }
}

pub fn draw_help(app: &mut FreeInkApp, ctx: &egui::Context) {
    if !app.show_help {
        return;
    }
    let mut chosen = None;
    let mut done = false;
    let close = dialog(ctx, app.t("Help"), 440., |ui| {
        let height = (ctx.screen_rect().height() - 170.).max(120.);
        let list = egui::ScrollArea::vertical().max_height(height);
        list.show(ui, |ui| {
            ui.spacing_mut().button_padding = egui::vec2(14., 9.);
            for (help, title, about) in ENTRIES {
                let title = RichText::new(app.t(title)).font(bold(15.));
                let about = RichText::new(app.t(about)).size(13.).color(muted(ui));
                let mut text = egui::text::LayoutJob::default();
                let style = ui.style().clone();
                let align = egui::Align::LEFT;
                for part in [title, RichText::new("\n").size(13.), about] {
                    part.append_to(&mut text, &style, egui::FontSelection::Default, align);
                }
                let button = egui::Button::new(text).wrap();
                let row = egui::vec2(ui.available_width(), 0.);
                let layout = egui::Layout::left_to_right(egui::Align::Center)
                    .with_main_justify(true)
                    .with_main_align(align);
                if ui
                    .allocate_ui_with_layout(row, layout, |ui| ui.add(button))
                    .inner
                    .clicked()
                {
                    chosen = Some(help);
                }
            }
        });
        ui.add_space(14.);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            done = ui.add(secondary(app.t("Close"))).clicked();
        });
    });
    match chosen {
        Some(Help::Tour) => app.tour = Some(0),
        Some(Help::Page(page)) => open_page(app, page, ""),
        Some(Help::Shortcuts) => app.show_shortcuts = true,
        Some(Help::Message) => app.report.open = true,
        None => {}
    }
    app.show_help = !(close || done || chosen.is_some());
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeink_core::{tr, Language};

    #[test]
    fn help_fits_a_small_window_in_both_languages() {
        for lang in [Language::En, Language::Vi] {
            let mut app = crate::state::tests::app();
            app.lang = lang;
            let ctx = egui::Context::default();
            crate::ui::configure(&ctx, &app.resources);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600., 440.));
            for frame in 0..15 {
                let f1 = egui::Event::Key {
                    key: egui::Key::F1,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                };
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    events: Vec::from_iter((frame == 0).then_some(f1)),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| app.frame(ctx));
            }
            let window = egui::AreaState::load(&ctx, egui::Id::new(app.t("Help"))).unwrap();
            assert!(screen.contains_rect(window.rect()), "{:?}", window.rect());
            assert!(app.show_help && app.is_dialog_open());
            for text in ENTRIES.iter().flat_map(|(_, title, about)| [title, about]) {
                assert_eq!(tr(lang, text) == **text, lang == Language::En, "{text}");
            }
        }
    }
}
