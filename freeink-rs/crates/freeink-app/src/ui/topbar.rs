use crate::state::{doc_stem, FreeInkApp};
use crate::ui::{
    bar, checkbox, choices, divider, draw_lines, icon_button, menu_arrow, menu_title, muted,
    primary, right_menu, HEAD_HEIGHT,
};
use egui::{vec2, Button, Color32, RichText, Stroke};
use freeink_core::{tr, tr_message, Language};
use freeink_ink::SmoothingLevel;

pub const MOD: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

pub fn logo(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    let logo = app.logo.get_or_insert_with(|| {
        let img = image::load_from_memory(include_bytes!("../../../../../assets/app.png"))
            .expect("bundled FreeInk logo")
            .thumbnail(96, 96)
            .to_rgba8();
        ui.ctx().load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied([img.width() as _, img.height() as _], &img),
            Default::default(),
        )
    });
    ui.image((logo.id(), vec2(32., 32.)));
}

pub fn sidebar_button(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    let clicked = icon_button(ui, true, app.t("My notes"), |p, c, stroke| {
        let icon = egui::Rect::from_center_size(c, vec2(18., 16.));
        p.rect_stroke(icon, 3., stroke, egui::StrokeKind::Middle);
        p.vline(icon.left() + 6., icon.y_range(), stroke);
    })
    .clicked();
    if clicked {
        app.sidebar_open = !app.sidebar_open;
    }
}

pub fn draw_topbar(app: &mut FreeInkApp, ctx: &egui::Context) {
    egui::TopBottomPanel::top("freeink_topbar")
        .exact_height(HEAD_HEIGHT)
        .frame(bar(ctx))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let wide = ui.available_width() >= 780.;
                if !app.sidebar_open {
                    logo(app, ui);
                    sidebar_button(app, ui);
                    let plus: &[&[[f32; 2]]] = &[&[[-6., 0.], [6., 0.]], &[[0., -6.], [0., 6.]]];
                    if icon_button(ui, true, app.t("New note"), |p, c, s| {
                        draw_lines(p, c, s, plus)
                    })
                    .clicked()
                    {
                        app.new_note_modal.title.clear();
                        app.new_note_modal.open = true;
                    }
                    divider(ui);
                }
                let text_width = ui
                    .painter()
                    .layout_no_wrap(
                        app.current_note().title.clone(),
                        crate::ui::bold(17.),
                        Color32::WHITE,
                    )
                    .size()
                    .x;
                let title_width =
                    (text_width + 4.).clamp(92., (ui.available_width() - 530.).clamp(92., 360.));
                let mut title = app.current_note().title.clone();
                let title_resp = ui
                    .add(
                        egui::TextEdit::singleline(&mut title)
                            .char_limit(freeink_core::LIMITS.title)
                            .hint_text(app.t("Untitled note"))
                            // The name of a Word file is that of the file.
                            .interactive(app.word.is_none())
                            .frame(false)
                            .margin(vec2(0., 4.))
                            .font(crate::ui::bold(17.))
                            .desired_width(title_width),
                    )
                    .on_hover_text(match &app.word {
                        Some(word) => word.path.display().to_string(),
                        None => app.t("Rename"),
                    });
                if app.word.is_some() {
                    // Not to be changed here.
                } else if title_resp.hovered() || title_resp.has_focus() {
                    ui.painter().hline(
                        title_resp.rect.x_range(),
                        title_resp.rect.bottom(),
                        ui.visuals().selection.stroke,
                    );
                }
                if title_resp.changed() {
                    // A pasted text may have more than one line.
                    app.current_note_mut().title = title.lines().collect::<Vec<_>>().join(" ");
                    app.touch_current();
                    app.export_modal.filename = doc_stem(&app.current_note().title);
                }
                if title_resp.lost_focus() {
                    app.save_pending();
                }
                let link = app.current_link();
                let file = match &app.word {
                    Some(word) => Some((&word.path, word.dirty)),
                    None => link.map(|l| (&l.path, l.dirty)),
                };
                let (status, color) = if app.save_error.is_some() || app.store.is_err() {
                    ("Save failed", ui.visuals().error_fg_color)
                } else if file.is_some_and(|(_, dirty)| dirty) {
                    ("Unsaved", ui.visuals().warn_fg_color)
                } else if !app.unsaved.is_empty() {
                    ("Saving…", muted(ui))
                } else {
                    (
                        "Saved",
                        if ui.visuals().dark_mode {
                            Color32::from_rgb(95, 218, 176)
                        } else {
                            Color32::from_rgb(19, 127, 96)
                        },
                    )
                };
                let tip = app
                    .save_error
                    .as_ref()
                    .or(app.store.as_ref().err())
                    .map(|e| tr_message(app.lang, e))
                    .or_else(|| file.map(|(path, _)| path.display().to_string()))
                    .unwrap_or_else(|| app.t("Saved locally on this device"));
                let label = if wide || status != "Saved" {
                    format!("   {}", app.t(status))
                } else {
                    "  ".into()
                };
                let clickable = matches!(status, "Unsaved" | "Save failed");
                let sense = if clickable {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                };
                let indicator = ui
                    .add(egui::Label::new(RichText::new(label).size(13.).color(color)).sense(sense))
                    .on_hover_text(tip);
                ui.painter()
                    .circle_filled(indicator.rect.left_center() + vec2(3., 0.), 3.5, color);
                if clickable && indicator.clicked() {
                    app.smart_save();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    options_menu(app, ui);
                    if ui
                        .add_enabled(app.word.is_none(), primary(app.t("Export")))
                        .on_hover_text(format!("{MOD}+E"))
                        .clicked()
                    {
                        app.open_export_modal();
                    }
                    if ui
                        .button(app.t("Import"))
                        .on_hover_text(format!("{MOD}+O"))
                        .clicked()
                    {
                        app.open_file_dialog();
                    }
                    save_menu(app, ui);
                    divider(ui);
                    history_buttons(app, ui);
                });
            });
        });
}

fn options_menu(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    let lang = app.lang;
    let options = icon_button(ui, true, app.t("Options"), |p, c, stroke| {
        for x in [-6., 0., 6.] {
            p.circle_filled(c + vec2(x, 0.), 1.8, stroke.color);
        }
    });
    right_menu(ui, &options, |ui| {
        ui.set_width(272.);
        let setting = |ui: &mut egui::Ui, name: String| {
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.add_space(10.);
                ui.label(RichText::new(name).size(12.5).color(muted(ui)));
            });
        };
        setting(ui, app.t("Theme"));
        let themes = [
            (None, app.t("System")),
            (Some(false), app.t("Light")),
            (Some(true), app.t("Dark")),
        ];
        choices(ui, &mut app.dark, themes);
        setting(ui, app.t("Language"));
        let languages = [
            (Language::Vi, "Tiếng Việt".into()),
            (Language::En, "English".into()),
        ];
        choices(ui, &mut app.lang, languages);
        setting(ui, app.t("Ink smoothing"));
        let levels = [
            (SmoothingLevel::Off, app.t("Off")),
            (SmoothingLevel::Natural, app.t("Natural")),
            (SmoothingLevel::Smooth, app.t("Smooth")),
        ];
        choices(ui, &mut app.smoothing, levels);
        ui.add_space(4.);
        let toggle = |ui: &mut egui::Ui, on: &mut bool, text| {
            ui.horizontal(|ui| {
                ui.add_space(10.);
                checkbox(ui, on, text)
            })
            .inner
        };
        toggle(ui, &mut app.pressure, tr(lang, "Pen pressure"))
            .on_hover_text(tr(lang, "Off draws every stroke at one width"));
        toggle(ui, &mut app.show_hud, tr(lang, "Performance HUD"));
        ui.separator();
        if app.word.is_none() {
            page_actions(app, ui);
        }
        if ui.button(app.t("Keyboard shortcuts")).clicked() {
            app.show_shortcuts = true;
            ui.memory_mut(|m| m.close_popup());
        }
        let (upd_label, upd_fill, upd_text, upd_tip, upd_enabled) = match &app.updater.stage {
            crate::updater::UpdateStage::Idle | crate::updater::UpdateStage::UpToDate => (
                tr(lang, "Updates"),
                None,
                None,
                format!(
                    "FreeInk v{} · {}",
                    crate::updater::CURRENT_VERSION,
                    tr(lang, "Updates")
                ),
                true,
            ),
            crate::updater::UpdateStage::Checking => (
                tr(lang, "Checking…"),
                None,
                None,
                format!("FreeInk v{}", crate::updater::CURRENT_VERSION),
                false,
            ),
            crate::updater::UpdateStage::Downloading { percent, .. } => (
                format!("{} {percent}%", tr(lang, "Downloading…")),
                None,
                None,
                format!("{} {percent}%", tr(lang, "Downloading…")),
                false,
            ),
            crate::updater::UpdateStage::ReadyToInstall { offer, .. } => (
                tr(lang, "Restart to update"),
                Some(Color32::from_rgb(0x2e, 0x8b, 0x57)),
                Some(Color32::WHITE),
                format!("FreeInk v{}", offer.version),
                true,
            ),
            crate::updater::UpdateStage::Installing => (
                tr(lang, "Restart to update"),
                None,
                None,
                tr(lang, "Restart to update"),
                false,
            ),
            crate::updater::UpdateStage::Error(msg) => (
                tr(lang, "Updates"),
                None,
                Some(ui.visuals().error_fg_color),
                tr_message(lang, &format!("Update failed: {msg}")),
                true,
            ),
        };
        let mut rt = RichText::new(upd_label);
        if let Some(c) = upd_text {
            rt = rt.color(c).strong();
        }
        let version = format!("v{}", crate::updater::CURRENT_VERSION);
        let shortcut = RichText::new(version).color(muted(ui));
        let mut upd_btn = Button::new(rt).stroke(Stroke::NONE).shortcut_text(shortcut);
        if let Some(fill) = upd_fill {
            upd_btn = upd_btn.fill(fill);
        }
        if ui
            .add_enabled(upd_enabled, upd_btn)
            .on_hover_text(upd_tip)
            .clicked()
        {
            app.handle_update_click();
            ui.memory_mut(|m| m.close_popup());
        }
    });
    if matches!(
        app.updater.stage,
        crate::updater::UpdateStage::ReadyToInstall { .. }
    ) {
        ui.painter().circle_filled(
            options.rect.right_top() + vec2(-5., 5.),
            4.,
            ui.visuals().hyperlink_color,
        );
    }
}

fn page_actions(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    let mut action = None;
    if ui.button(app.t("Duplicate page")).clicked() {
        action = Some(FreeInkApp::duplicate_page as fn(&mut _));
    }
    if ui.button(app.t("Clear page")).clicked() {
        action = Some(FreeInkApp::clear_page);
    }
    let delete = Button::new(app.t("Delete page")).stroke(Stroke::NONE);
    let several = app.current_note().pages.len() > 1;
    if ui.add_enabled(several, delete).clicked() {
        action = Some(FreeInkApp::delete_page);
    }
    if let Some(action) = action {
        action(app);
        ui.memory_mut(|m| m.close_popup());
    }
    ui.separator();
}

fn save_menu(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    let button = ui.button(menu_title(app.t("Save")));
    menu_arrow(ui, &button);
    right_menu(ui, &button, |ui| {
        ui.set_width(290.);
        let entry = |ui: &mut egui::Ui, text: String, keys: &str| {
            let keys = if keys.is_empty() {
                String::new()
            } else {
                format!("{MOD}+{keys}")
            };
            let keys = RichText::new(keys).color(muted(ui));
            ui.add(Button::new(text).shortcut_text(keys)).clicked()
        };
        if app.word.is_some() {
            return word_file_menu(app, ui, entry);
        }
        let link_name = app
            .current_link()
            .and_then(|l| l.path.file_name())
            .and_then(|s| s.to_str())
            .map(String::from);
        let primary_label = match &link_name {
            Some(name) => format!("{} · {name}", app.t("Save")),
            None => app.t("Save now"),
        };
        if entry(ui, primary_label, "S") {
            app.smart_save();
            ui.memory_mut(|m| m.close_popup());
        }
        let copy_label = if link_name.is_some() {
            app.t("Save a copy as…")
        } else {
            app.t("Save to .freeink file…")
        };
        if entry(ui, copy_label, "Shift+S") {
            let is_linked = link_name.is_some();
            app.save_as_freeink(!is_linked);
            ui.memory_mut(|m| m.close_popup());
        }
        if let Some(link) = app.current_link().cloned() {
            if entry(ui, app.t("Show in folder"), "") {
                let _ = opener::reveal(&link.path);
                ui.memory_mut(|m| m.close_popup());
            }
            if entry(ui, app.t("Unlink file"), "") {
                if let Some(id) = app.current_note().id.clone() {
                    app.linked_files.remove(&id);
                    app.persist_current_note();
                }
                app.show_toast(
                    app.t("File unlinked · note remains saved in FreeInk"),
                    None,
                    None,
                );
                ui.memory_mut(|m| m.close_popup());
            }
        }
        ui.separator();
        if entry(ui, app.t("Open .freeink file…"), "O") {
            app.open_file_dialog();
            ui.memory_mut(|m| m.close_popup());
        }
        if entry(ui, app.t("Back up all notes…"), "") {
            app.backup_all_notes();
            ui.memory_mut(|m| m.close_popup());
        }
        if app.library_path().is_some() && entry(ui, app.t("Automatic backup…"), "") {
            app.open_backup_dialog();
            ui.memory_mut(|m| m.close_popup());
        }
        ui.separator();
        if entry(ui, app.t("Print…"), "P") {
            ui.memory_mut(|m| m.close_popup());
            app.print(ui.ctx());
        }
    });
}

/// What can be done with an open Word file.
fn word_file_menu(
    app: &mut FreeInkApp,
    ui: &mut egui::Ui,
    entry: impl Fn(&mut egui::Ui, String, &str) -> bool,
) {
    let mut action: Option<fn(&mut FreeInkApp)> = None;
    if entry(ui, app.t("Save"), "S") {
        action = Some(FreeInkApp::smart_save);
    }
    if entry(ui, app.t("Save as another Word file…"), "Shift+S") {
        action = Some(FreeInkApp::save_word_as);
    }
    if entry(ui, app.t("Show in folder"), "") {
        action = Some(|app| {
            if let Some(word) = &app.word {
                let _ = opener::reveal(&word.path);
            }
        });
    }
    ui.separator();
    if entry(ui, app.t("Close the Word file"), "") {
        action = Some(|app| {
            app.leave_word();
        });
    }
    if let Some(action) = action {
        ui.memory_mut(|m| m.close_popup());
        action(app);
    }
}

fn history_buttons(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    for (redo, enabled, name) in [
        (true, app.can_redo(), "Redo"),
        (false, app.can_undo(), "Undo"),
    ] {
        let sign: f32 = if redo { -1. } else { 1. };
        let clicked = icon_button(ui, enabled, app.t(name), |p, c, stroke| {
            let at = |[x, y]: [f32; 2]| c + vec2(sign * x, y);
            let head = [[-3., -9.], [-8., -4.], [-3., 1.]];
            let tail = [
                [-8., -4.],
                [2., -4.],
                [6., -3.],
                [8., 0.],
                [8., 4.],
                [6., 7.],
                [3., 8.],
                [-3., 8.],
            ];
            p.add(egui::Shape::line(head.map(at).to_vec(), stroke));
            p.add(egui::Shape::line(tail.map(at).to_vec(), stroke));
        })
        .clicked();
        if clicked {
            if redo {
                app.redo();
            } else {
                app.undo();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::state::tests::app;
    use egui::{pos2, vec2, Event, PointerButton, Pos2, RawInput, Rect};

    #[test]
    fn a_pasted_title_stays_on_one_line_and_is_not_endless() {
        let mut app = app();
        let ctx = egui::Context::default();
        crate::ui::configure(&ctx, &app.resources);
        let title = pos2(300., 30.);
        let button = |pressed| Event::PointerButton {
            pos: title,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let paste = Event::Paste("\r\nmore words".repeat(100));
        for event in [
            Event::PointerMoved(title),
            button(true),
            button(false),
            paste,
        ] {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1420., 920.))),
                events: vec![event],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.draw_workspace(ctx));
        }
        let title = &app.current_note().title;
        assert!(title.contains(" more words more"), "{title}");
        assert!(title.chars().count() <= freeink_core::LIMITS.title);
    }
}
