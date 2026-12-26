//! The window of FreeInk Cloud: signing in, and what goes on there.

use crate::cloud::Way;
use crate::state::{now_ms, FreeInkApp};
use crate::ui::{bold, choices, field, hint, modals::dialog, muted, primary, secondary};
use egui::{Align, Layout, RichText, ScrollArea, TextEdit, Ui};

pub fn draw_cloud(app: &mut FreeInkApp, ctx: &egui::Context) {
    if !app.cloud.dialog_open {
        return;
    }
    let mut done = false;
    let close = dialog(ctx, "FreeInk Cloud".into(), 480., |ui| {
        let error = if app.cloud.error.is_some() { 45. } else { 0. };
        let height = (ctx.screen_rect().height() - 190. - error).max(120.);
        let list = ScrollArea::vertical().max_height(height);
        list.show(ui, |ui| {
            if app.cloud.code.is_some() {
                recovery_code(app, ui);
            } else if app.cloud.is_on() {
                overview(app, ui);
            } else {
                entrance(app, ui);
            }
        });
        if let Some(error) = &app.cloud.error {
            ui.add_space(6.);
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        ui.add_space(14.);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            done = buttons(app, ui);
            if app.cloud.is_asking() {
                ui.spinner();
            }
        });
    });
    // The code is shown only once: a click beside the window must not take it away.
    if done || close && app.cloud.code.is_none() {
        app.cloud.dialog_open = false;
        app.cloud.code = None;
        app.cloud.error = None;
        app.cloud.entry.password.clear();
    }
}

fn heading(ui: &mut Ui, text: String) {
    ui.label(RichText::new(text).font(bold(14.)));
}

fn small(ui: &mut Ui, text: String) {
    ui.label(RichText::new(text).size(12.5).color(muted(ui)));
}

/// Returns whether the window is to be closed.
fn buttons(app: &mut FreeInkApp, ui: &mut Ui) -> bool {
    if app.cloud.code.is_some() {
        return ui.add(primary(app.t("I have written it down"))).clicked();
    }
    if !app.cloud.is_on() {
        let entry = &app.cloud.entry;
        let (text, ready) = match entry.way {
            Way::SignIn => ("Sign in", true),
            Way::Create => ("Create account", is_long(&entry.password)),
            Way::Recover => (
                "Sign in",
                is_long(&entry.password) && !entry.code.is_empty(),
            ),
        };
        let typed = ![&entry.server, &entry.user, &entry.password].contains(&&String::new());
        let ready = ready && typed && !app.cloud.is_asking();
        if ui.add_enabled(ready, primary(app.t(text))).clicked() {
            app.enter_cloud();
        }
    }
    ui.add(secondary(app.t("Close"))).clicked()
}

fn is_long(password: &str) -> bool {
    password.chars().count() >= 10
}

fn recovery_code(app: &mut FreeInkApp, ui: &mut Ui) {
    let code = app.cloud.code.clone().unwrap_or_default();
    heading(ui, app.t("Write down your recovery code"));
    ui.add_space(4.);
    ui.label(app.t("If you forget your password, only this code opens your notes in the cloud again. Nobody can send you a new one. Keep it on paper or in a password manager."));
    ui.add_space(12.);
    // Two lines are easier to copy by hand.
    let (first, second) = code.split_at(code.len() / 2);
    for line in [first.trim_end_matches('-'), second.trim_start_matches('-')] {
        ui.label(RichText::new(line).monospace().size(19.));
    }
    ui.add_space(10.);
    if ui.button(app.t("Copy")).clicked() {
        ui.ctx().copy_text(code);
    }
}

/// Before somebody is signed in.
fn entrance(app: &mut FreeInkApp, ui: &mut Ui) {
    ui.label(app.t("Have the same notes on all your computers. FreeInk encrypts them before they leave this one, so nobody else can read them."));
    ui.add_space(6.);
    ui.label(app.t("The notes go through a server that you or somebody you know runs. FreeInk has none of its own."));
    if ui.link(app.t("How this works")).clicked() {
        crate::ui::help::open_page(app, "guide.html", "#cloud");
    }
    ui.add_space(10.);
    let (sign_in, create) = (app.t("Sign in"), app.t("New account"));
    let enabled = !app.cloud.is_asking();
    let texts = [
        "Address of the server",
        "User name",
        "Password",
        "New password, at least 10 letters",
        "Invitation, if you have one",
        "Recovery code",
    ];
    let [server, user, password, new_password, invite, code] = texts.map(|text| app.t(text));
    let forgotten = app.t("I forgot my password");
    let entry = &mut app.cloud.entry;
    ui.add_enabled_ui(enabled, |ui| {
        let mut tab = match entry.way {
            Way::Create => Way::Create,
            _ => Way::SignIn,
        };
        let before = tab;
        choices(
            ui,
            &mut tab,
            [(Way::SignIn, sign_in), (Way::Create, create)],
        );
        if tab != before {
            entry.way = tab;
        }
        let line = |ui: &mut Ui, name: String, text: &mut String, example: &str, secret| {
            ui.add_space(6.);
            let label = ui.label(name);
            let example = hint(ui, example.into());
            let edit = TextEdit::singleline(text)
                .hint_text(example)
                .password(secret);
            field(ui, edit.char_limit(256).desired_width(f32::INFINITY)).labelled_by(label.id);
        };
        let example = "notes.example.org";
        // Side by side, all of them are in view on a small screen.
        if entry.way == Way::Create {
            ui.columns(2, |ui| {
                line(&mut ui[0], server, &mut entry.server, example, false);
                line(&mut ui[1], invite, &mut entry.invite, "", false);
            });
        } else {
            line(ui, server, &mut entry.server, example, false);
        }
        let password = match entry.way {
            Way::SignIn => password,
            _ => new_password,
        };
        ui.columns(2, |ui| {
            line(&mut ui[0], user, &mut entry.user, "", false);
            line(&mut ui[1], password, &mut entry.password, "", true);
        });
        match entry.way {
            Way::SignIn => {
                ui.add_space(4.);
                if ui.link(forgotten).clicked() {
                    entry.way = Way::Recover;
                }
            }
            Way::Create => {}
            Way::Recover => line(ui, code, &mut entry.code, "", false),
        }
    });
    ui.add_space(8.);
    small(ui, app.t("All notes of this computer go to the cloud, and those of your other devices come here."));
}

/// After somebody is signed in.
fn overview(app: &mut FreeInkApp, ui: &mut Ui) {
    let Some(account) = &app.cloud.account else {
        return;
    };
    heading(ui, account.user.clone());
    let server = account.server.trim_start_matches("https://").to_string();
    small(ui, server);
    ui.add_space(8.);
    ui.horizontal(|ui| {
        let state = if app.cloud.is_working() {
            ui.spinner();
            app.t("Your notes are on their way…")
        } else if let Some(problem) = app.cloud.problems.first() {
            problem.clone()
        } else if app.cloud.has_failed() {
            app.t("No connection. FreeInk tries again by itself.")
        } else if app.cloud.is_up_to_date() {
            app.t("All notes are in the cloud.")
        } else {
            app.t("The last changes go to the cloud soon.")
        };
        ui.add(egui::Label::new(state).wrap());
    });
    if !app.cloud.is_working() && ui.button(app.t("Check now")).clicked() {
        app.cloud.hurry();
    }
    ui.add_space(12.);
    let mut leaves = None;
    if let Some(details) = &app.cloud.details {
        heading(ui, app.t("Space"));
        let mb = |bytes: u64| (bytes as f64 / 1e6).ceil();
        let used = app.tf("{used} MB of {all} MB", "used", mb(details.bytes));
        ui.label(used.replace("{all}", &mb(details.quota).to_string()));
        ui.add_space(12.);
        heading(ui, app.t("Devices"));
        for session in &details.sessions {
            ui.horizontal(|ui| {
                ui.label(&session.device);
                let days = (now_ms() / 1000 - session.used) / (24 * 60 * 60);
                small(
                    ui,
                    match days {
                        _ if session.current => app.t("This computer"),
                        ..=0 => app.t("used today"),
                        _ => app.tf("used {days} days ago", "days", days),
                    },
                );
                if !session.current && ui.button(app.t("Sign out")).clicked() {
                    leaves = Some(session.id);
                }
            });
        }
        ui.add_space(12.);
    }
    if let Some(session) = leaves {
        app.sign_out_device(session);
    }
    if ui.button(app.t("Stop using it on this computer")).clicked() {
        app.turn_cloud_off();
    }
    small(ui, app.t("Your notes stay here and in the cloud."));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::app;
    use egui::{vec2, Pos2, Rect, Shape};
    use freeink_core::Language;
    use std::collections::HashSet;

    /// What the window shows in this state, without what is behind it.
    fn texts(lang: Language, size: egui::Vec2, state: usize) -> HashSet<String> {
        let mut app = app();
        app.lang = lang;
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let show = |app: &mut FreeInkApp| {
            let mut shown = HashSet::new();
            for _ in 0..15 {
                let screen_rect = Some(screen);
                let input = egui::RawInput {
                    screen_rect,
                    ..Default::default()
                };
                let shapes = ctx.run(input, |ctx| app.frame(ctx)).shapes;
                let text = shapes.iter().filter_map(|s| match &s.shape {
                    Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                });
                shown = text.collect();
            }
            shown
        };
        let behind = show(&mut app);
        let cloud = &mut app.cloud;
        cloud.dialog_open = true;
        let error = "The server cannot be reached. Check the address and the internet connection.";
        cloud.error = Some(freeink_core::tr(lang, error));
        cloud.entry.way = [Way::SignIn, Way::Create, Way::Recover][state % 3];
        if state > 2 {
            let account = serde_json::json!({
                "server": "https://notes.example.org", "user": "an", "key": "", "token": "a"
            });
            cloud.account = Some(serde_json::from_value(account).unwrap());
        }
        if state == 3 {
            cloud.code = Some(["AB2D"; 8].join("-"));
        }
        if state == 4 {
            let session = |id: i64, days: i64| {
                let used = now_ms() / 1000 - days * 24 * 60 * 60;
                serde_json::json!({
                    "id": id, "device": "Mac", "created": used, "used": used, "current": id == 0
                })
            };
            let details = serde_json::json!({
                "user": "an", "bytes": 3_100_000, "quota": 2_000_000_000,
                "sessions": [session(0, 0), session(1, 0), session(2, 9)]
            });
            cloud.details = Some(serde_json::from_value(details).unwrap());
        }
        let shown = show(&mut app);
        let window = egui::AreaState::load(&ctx, egui::Id::new("FreeInk Cloud")).unwrap();
        assert!(screen.contains_rect(window.rect()), "{:?}", window.rect());
        assert!(app.cloud.dialog_open && app.is_dialog_open());
        &shown - &behind
    }

    #[test]
    fn the_window_fits_a_small_screen_and_speaks_both_languages() {
        for state in 0..5 {
            for lang in [Language::En, Language::Vi] {
                let button = freeink_core::tr(
                    lang,
                    ["Close", "I have written it down"][usize::from(state == 3)],
                );
                assert!(texts(lang, vec2(745., 440.), state).contains(&button));
            }
            let all =
                [Language::En, Language::Vi].map(|lang| texts(lang, vec2(1420., 920.), state));
            let same = &all[0] & &all[1];
            let own = |text: &&String| {
                let names = ["FreeInk Cloud", "an", "notes.example.org", "Mac"];
                !names.contains(&text.as_str()) && !text.starts_with("AB2D")
            };
            assert_eq!(same.iter().filter(own).count(), 0, "{same:?}");
            assert!(all[0].len() > 4, "{all:?}");
        }
    }
}
