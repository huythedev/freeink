use crate::state::{doc_stem, new_id, FreeInkApp};
use crate::ui::{bar, muted, primary};
use egui::{vec2, Color32, RichText};
use freeink_core::{duplicate_page, tr, tr_message, Language};
use freeink_ink::SmoothingLevel;

pub const MOD: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

pub fn draw_topbar(app: &mut FreeInkApp, ctx: &egui::Context) {
    egui::TopBottomPanel::top("freeink_topbar")
        .exact_height(60.)
        .frame(bar(ctx))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let wide = ui.available_width() >= 940.;
                let logo = app.logo.get_or_insert_with(|| {
                    let img = image::load_from_memory(include_bytes!("../../../../assets/app.png"))
                        .expect("bundled FreeInk logo")
                        .thumbnail(96, 96)
                        .to_rgba8();
                    ctx.load_texture(
                        "logo",
                        egui::ColorImage::from_rgba_unmultiplied(
                            [img.width() as _, img.height() as _],
                            &img,
                        ),
                        Default::default(),
                    )
                });
                ui.image((logo.id(), vec2(34., 34.)));
                if wide {
                    ui.label(RichText::new("FreeInk").font(crate::ui::bold(21.)));
                    ui.add_space(if app.sidebar_open { 60. } else { 14. });
                }
                let toggle = ui.add(
                    egui::Button::new("")
                        .min_size(vec2(34., 34.))
                        .selected(app.sidebar_open)
                        .corner_radius(8),
                );
                let icon = egui::Rect::from_center_size(toggle.rect.center(), vec2(18., 16.));
                let stroke = egui::Stroke::new(1.5_f32, ui.visuals().text_color());
                ui.painter()
                    .rect_stroke(icon, 3., stroke, egui::StrokeKind::Middle);
                ui.painter().vline(icon.left() + 6., icon.y_range(), stroke);
                toggle.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, app.t("My notes"))
                });
                if toggle.on_hover_text(app.t("My notes")).clicked() {
                    app.sidebar_open = !app.sidebar_open;
                }
                if !app.sidebar_open && ui.button("+").on_hover_text(app.t("New note")).clicked() {
                    app.new_note_modal.title.clear();
                    app.new_note_modal.open = true;
                }
                ui.separator();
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
                    (text_width + 10.).clamp(92., (ui.available_width() - 526.).clamp(92., 360.));
                let mut title = app.current_note().title.clone();
                let title_resp = ui
                    .add(
                        egui::TextEdit::singleline(&mut title)
                            .hint_text(app.t("Untitled note"))
                            .frame(false)
                            .font(crate::ui::bold(17.))
                            .desired_width(title_width),
                    )
                    .on_hover_text(app.t("Rename"));
                if title_resp.hovered() || title_resp.has_focus() {
                    ui.painter().hline(
                        title_resp.rect.x_range(),
                        title_resp.rect.bottom(),
                        ui.visuals().selection.stroke,
                    );
                }
                if title_resp.changed() {
                    app.current_note_mut().title = title;
                    app.touch_current();
                    app.export_modal.filename = doc_stem(&app.current_note().title);
                }
                if title_resp.lost_focus() {
                    app.save_pending();
                }
                let link = app.current_link();
                let (status, color) = if app.save_error.is_some() || app.store.is_err() {
                    ("Save failed", ui.visuals().error_fg_color)
                } else if link.is_some_and(|l| l.dirty) {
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
                    .or_else(|| link.map(|l| l.path.display().to_string()))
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
                        .add(primary(app.t("Export")))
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
                    ui.separator();
                    history_buttons(app, ui);
                });
            });
        });
}

fn options_menu(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    let lang = app.lang;
    let options = ui
        .menu_button("•••", |ui| {
            ui.horizontal(|ui| {
                ui.strong(format!("FreeInk v{}", crate::updater::CURRENT_VERSION));
                egui::ComboBox::from_id_salt("lang_sel")
                    .width(46.0)
                    .selected_text(app.lang.code().to_uppercase())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.lang, Language::En, "EN");
                        ui.selectable_value(&mut app.lang, Language::Vi, "VI");
                    });
            });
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
                crate::updater::UpdateStage::Available(offer) => (
                    format!("↓ v{}", offer.version),
                    Some(Color32::from_rgb(0x28, 0x6a, 0xc4)),
                    Some(Color32::WHITE),
                    format!("{} · v{}", tr(lang, "Download update"), offer.version),
                    true,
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
                    Some(Color32::from_rgb(0xd9, 0x4b, 0x54)),
                    tr_message(lang, &format!("Update failed: {msg}")),
                    true,
                ),
            };
            let mut rt = RichText::new(upd_label);
            if let Some(c) = upd_text {
                rt = rt.color(c).strong();
            }
            let mut upd_btn = egui::Button::new(rt);
            if let Some(fill) = upd_fill {
                upd_btn = upd_btn.fill(fill);
            }
            if ui
                .add_enabled(upd_enabled, upd_btn)
                .on_hover_text(upd_tip)
                .clicked()
            {
                app.handle_update_click();
                ui.close_menu();
            }
            ui.separator();
            ui.menu_button(app.t("Ink smoothing"), |ui| {
                for (value, key) in [
                    (SmoothingLevel::Off, "Off"),
                    (SmoothingLevel::Natural, "Natural"),
                    (SmoothingLevel::Smooth, "Smooth"),
                ] {
                    if ui
                        .selectable_value(&mut app.smoothing, value, tr(lang, key))
                        .clicked()
                    {
                        ui.close_menu();
                    }
                }
            });
            ui.checkbox(&mut app.pressure, tr(lang, "Pen pressure"))
                .on_hover_text(tr(lang, "Off draws every stroke at one width"));
            ui.separator();
            if ui.button(app.t("Duplicate page")).clicked() {
                app.commit_text_edit();
                app.push_history();
                let copy = duplicate_page(app.current_page(), new_id);
                let ins = app.current_page_idx + 1;
                app.current_note_mut().pages.insert(ins, copy);
                app.go_to_page(ins);
                app.mark_changed();
                app.rebuild_all_pages();
                ui.close_menu();
            }
            if ui.button(app.t("Clear page")).clicked() {
                app.commit_text_edit();
                app.push_history();
                app.current_page_mut().items.clear();
                app.selection.clear();
                app.mark_changed();
                app.rebuild_page();
                ui.close_menu();
            }
            if ui
                .add_enabled(
                    app.current_note().pages.len() > 1,
                    egui::Button::new(app.t("Delete page")),
                )
                .clicked()
            {
                app.commit_text_edit();
                app.push_history();
                let idx = app.current_page_idx;
                app.current_note_mut().pages.remove(idx);
                app.selection.clear();
                app.go_to_page(idx.min(app.current_note().pages.len() - 1));
                app.mark_changed();
                app.rebuild_all_pages();
                ui.close_menu();
            }
            ui.separator();
            ui.checkbox(&mut app.show_hud, tr(lang, "Performance HUD"));
            if ui.button(app.t("Keyboard shortcuts")).clicked() {
                app.show_shortcuts = true;
                ui.close_menu();
            }
        })
        .response
        .on_hover_text(app.t("Options"));
    if matches!(
        app.updater.stage,
        crate::updater::UpdateStage::Available(_)
            | crate::updater::UpdateStage::ReadyToInstall { .. }
    ) {
        ui.painter()
            .circle_filled(options.rect.right_top(), 4., ui.visuals().hyperlink_color);
    }
}

fn save_menu(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    ui.menu_button(format!("{}  ˅", app.t("Save")), |ui| {
        let link_name = app
            .current_link()
            .and_then(|l| l.path.file_name())
            .and_then(|s| s.to_str())
            .map(String::from);
        let primary_label = match &link_name {
            Some(name) => format!("{} · {name} ({MOD}+S)", app.t("Save")),
            None => format!("{} ({MOD}+S)", app.t("Save now")),
        };
        if ui.button(primary_label).clicked() {
            app.smart_save();
            ui.close_menu();
        }
        let copy_label = if link_name.is_some() {
            app.t("Save a copy as…")
        } else {
            app.t("Save to .freeink file…")
        };
        if ui.button(format!("{copy_label} ({MOD}+Shift+S)")).clicked() {
            let is_linked = link_name.is_some();
            app.save_as_freeink(!is_linked);
            ui.close_menu();
        }
        if let Some(link) = app.current_link().cloned() {
            if ui.button(app.t("Show in folder")).clicked() {
                let _ = opener::reveal(&link.path);
                ui.close_menu();
            }
            if ui.button(app.t("Unlink file")).clicked() {
                if let Some(id) = app.current_note().id.clone() {
                    app.linked_files.remove(&id);
                    app.persist_current_note();
                }
                app.show_toast(
                    app.t("File unlinked · note remains saved in FreeInk"),
                    None,
                    None,
                );
                ui.close_menu();
            }
        }
        ui.separator();
        if ui
            .button(format!("{} ({MOD}+O)", app.t("Open .freeink file…")))
            .clicked()
        {
            app.open_file_dialog();
            ui.close_menu();
        }
        if ui.button(app.t("Back up all notes…")).clicked() {
            app.backup_all_notes();
            ui.close_menu();
        }
    });
}

fn history_buttons(app: &mut FreeInkApp, ui: &mut egui::Ui) {
    for (redo, enabled, name) in [
        (true, app.history.can_redo(), "Redo"),
        (false, app.history.can_undo(), "Undo"),
    ] {
        let response = ui.add_enabled(
            enabled,
            egui::Button::new("").min_size(vec2(32., 32.)).frame(false),
        );
        let c = response.rect.center();
        let sign: f32 = if redo { -1. } else { 1. };
        let at = |x, y| c + vec2(sign * x, y);
        let mut color = ui.visuals().text_color();
        if !enabled {
            color = color.gamma_multiply(0.38);
        }
        if response.hovered() {
            color = ui.visuals().hyperlink_color;
        }
        let stroke = egui::Stroke::new(1.8_f32, color);
        ui.painter().add(egui::Shape::line(
            vec![at(-3., -9.), at(-8., -4.), at(-3., 1.)],
            stroke,
        ));
        ui.painter().add(egui::Shape::line(
            vec![
                at(-8., -4.),
                at(2., -4.),
                at(6., -3.),
                at(8., 0.),
                at(8., 4.),
                at(6., 7.),
                at(3., 8.),
                at(-3., 8.),
            ],
            stroke,
        ));
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, app.t(name))
        });
        if response.on_hover_text(app.t(name)).clicked() {
            if redo {
                app.redo();
            } else {
                app.undo();
            }
        }
    }
}
